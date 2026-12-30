// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Roots of `det(G + s C)` for the pole-zero analysis (LoHuWiKa#067).
//!
//! 1. The matrix is split into its irreducible blocks (matching, then strong components). The
//!    determinant is the product of theirs, so equal stages one behind the other stay exact.
//! 2. In a block, unknowns without `s` are eliminated until `C` is regular, then the same with
//!    `G` and `C` exchanged. What goes are the roots at infinity and the roots at 0. Every value
//!    carries an estimate of its rounding error: a value within this error is 0.
//! 3. The eigenvalues of `-C^-1 G` that is left are the first guesses of the other roots.
//! 4. Each guess is improved on the sparse block itself by the method of Ehrlich and Aberth, with
//!    the logarithmic derivative of the determinant from the LU factors. The condition of the
//!    root gives the error that the rounding of the values can make.
//! 5. The logarithmic derivative at other places confirms that no root is missing or invented
//!    between [`LOWEST`] and [`HIGHEST`]. If not, 2 to 4 run again with another limit for "is 0".
//!
//! Methods, written from the books: G. H. Golub, C. F. Van Loan, "Matrix Computations"; O. Aberth,
//! "Iteration methods for finding all zeros of a polynomial simultaneously" (1973).

use std::f64::consts::PI;

use lohuwika_math::complex::Complex;
use lohuwika_math::linalg;

use super::complex_lu::ComplexLu;
use crate::error::Result;

const NONE: usize = usize::MAX;
/// Rounding of one operation, with a reserve.
const EPS: f64 = 2.0 * f64::EPSILON;
/// Limits for "this value is only rounding", in parts of [`EPS`]; the next one is used when the
/// roots are not confirmed.
const LIMITS: [f64; 4] = [4.0, 1.0, 32.0, 1024.0];
/// A pivot below this part of the terms it is the sum of is only their rounding.
const CANCELLED: f64 = 1e-13;
/// Rounds of the iteration, and how often a root may change between real and complex.
const ROUNDS: usize = 80;
const TURN: usize = 12;
/// Range in rad/s where the list of the roots is checked: 1 uHz to 1 PHz.
const LOWEST: f64 = 2.0 * PI * 1e-6;
const HIGHEST: f64 = 2.0 * PI * 1e15;
/// A larger error by the null vectors is looked at again.
const SURE: f64 = 1e-6;
/// A root with a larger relative error is a reason to try the next limit.
const CERTAIN: f64 = 1e-3;
/// Largest difference of the logarithmic derivative that confirms the roots.
const CONFIRMED: f64 = 1e-2;

/// One entry `g + s c` of the matrix, with the sizes of the terms that `g` and `c` are sums of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Entry {
    pub row: usize,
    pub column: usize,
    pub g: f64,
    pub c: f64,
    pub g_size: f64,
    pub c_size: f64,
}

impl Entry {
    fn at(&self, s: Complex) -> Complex {
        Complex::from(self.g) + s * self.c
    }
}

/// A root in rad/s and its largest relative error from rounding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Root {
    pub at: Complex,
    pub error: f64,
}

/// The roots of a determinant.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Roots {
    pub roots: Vec<Root>,
    /// The check of the list succeeded from below the smallest to above the largest root.
    pub confirmed: bool,
    /// Below the first and above the second size in rad/s the check failed: a root there can be
    /// missing, or be shown at 0.
    pub blind: [Option<f64>; 2],
}

impl Roots {
    fn good(&self) -> bool {
        self.confirmed && self.blind == [None; 2] && self.roots.iter().all(|r| r.error <= CERTAIN)
    }
}

/// The entries that are not 0. A sum that cancels is 0.
fn without_cancelled(entries: &[Entry]) -> Vec<Entry> {
    let value = |v: f64, size: f64| if v.abs() <= EPS * size { 0.0 } else { v };
    let kept = entries.iter().map(|e| Entry {
        g: value(e.g, e.g_size),
        c: value(e.c, e.c_size),
        ..*e
    });
    kept.filter(|e| e.g != 0.0 || e.c != 0.0).collect()
}

/// All finite roots of the determinant of the matrix of size `n`; `None`: it is 0 for every `s`.
pub(crate) fn roots(n: usize, entries: &[Entry]) -> Result<Option<Roots>> {
    let entries = without_cancelled(entries);
    let mut all = Roots {
        confirmed: true,
        ..Roots::default()
    };
    let Some(blocks) = blocks(n, &entries) else {
        return Ok(None);
    };
    for (size, block) in blocks {
        if let [e] = block[..] {
            if e.c != 0.0 {
                let by_g = if e.g == 0.0 {
                    0.0
                } else {
                    e.g_size / e.g.abs()
                };
                all.roots.push(Root {
                    at: Complex::from(0.0 - e.g / e.c),
                    error: EPS * (by_g + e.c_size / e.c.abs()),
                });
            }
            continue;
        }
        let Some(found) = block_roots(size, &block)? else {
            return Ok(None);
        };
        all.roots.extend(found.roots);
        all.confirmed &= found.confirmed;
        let larger = |a: Option<f64>, b: Option<f64>, sign: f64| match (a, b) {
            (Some(a), Some(b)) => Some(if (a - b) * sign > 0.0 { a } else { b }),
            _ => a.or(b),
        };
        all.blind = [
            larger(all.blind[0], found.blind[0], 1.0),
            larger(all.blind[1], found.blind[1], -1.0),
        ];
    }
    Ok(Some(all))
}

/// The irreducible blocks on the diagonal of the matrix with exchanged rows, each with its size
/// and its entries; `None`: the pattern alone makes the determinant 0.
fn blocks(n: usize, entries: &[Entry]) -> Option<Vec<(usize, Vec<Entry>)>> {
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); n];
    for e in entries {
        rows[e.row].push(e.column);
    }
    // Row of each column, by augmenting ways.
    let mut row_of = vec![NONE; n];
    let mut seen = vec![NONE; n];
    for start in 0..n {
        let mut stack = vec![(start, 0)];
        let mut free = NONE;
        while let Some(top) = stack.last_mut() {
            let row = top.0;
            let Some(&column) = rows[row].get(top.1) else {
                stack.pop();
                continue;
            };
            top.1 += 1;
            if seen[column] == start {
                continue;
            }
            seen[column] = start;
            if row_of[column] == NONE {
                free = column;
                break;
            }
            stack.push((row_of[column], 0));
        }
        if free == NONE {
            return None;
        }
        // The rows of the way are on the stack, each takes the column it went to.
        while let Some((row, _)) = stack.pop() {
            let before = row_of.iter().position(|&r| r == row);
            row_of[free] = row;
            match before {
                Some(column) => free = column,
                None => break,
            }
        }
    }
    let ways: Vec<Vec<usize>> = rows
        .iter()
        .map(|columns| columns.iter().map(|&c| row_of[c]).collect())
        .collect();
    let part = components(&ways);
    let count = part.iter().max().map_or(0, |m| m + 1);
    let mut size = vec![0; count];
    let mut place = vec![0; n];
    for (row, &p) in part.iter().enumerate() {
        place[row] = size[p];
        size[p] += 1;
    }
    let mut found: Vec<(usize, Vec<Entry>)> = size.iter().map(|&s| (s, Vec::new())).collect();
    for e in entries {
        let partner = row_of[e.column];
        if part[e.row] == part[partner] {
            found[part[e.row]].1.push(Entry {
                row: place[e.row],
                column: place[partner],
                ..*e
            });
        }
    }
    Some(found)
}

/// Number of the strong component of every node of the graph (method of Tarjan, own stack).
fn components(ways: &[Vec<usize>]) -> Vec<usize> {
    let n = ways.len();
    let mut part = vec![NONE; n];
    let mut index = vec![NONE; n];
    let mut low = vec![0; n];
    let (mut open, mut stack) = (Vec::new(), Vec::new());
    let (mut next, mut parts) = (0, 0);
    for start in 0..n {
        if index[start] != NONE {
            continue;
        }
        stack.push((start, 0));
        while let Some(&mut (k, ref mut at)) = stack.last_mut() {
            if *at == 0 && index[k] == NONE {
                index[k] = next;
                low[k] = next;
                next += 1;
                open.push(k);
            }
            if let Some(&to) = ways[k].get(*at) {
                *at += 1;
                if index[to] == NONE {
                    stack.push((to, 0));
                } else if part[to] == NONE {
                    low[k] = low[k].min(index[to]);
                }
                continue;
            }
            stack.pop();
            if let Some(&(parent, _)) = stack.last() {
                low[parent] = low[parent].min(low[k]);
            }
            if low[k] == index[k] {
                while let Some(member) = open.pop() {
                    part[member] = parts;
                    if member == k {
                        break;
                    }
                }
                parts += 1;
            }
        }
    }
    part
}

/// A value and the size of its error.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Rounded {
    v: f64,
    e: f64,
}

impl Rounded {
    /// `v`, or 0 within the error.
    fn new(v: f64, e: f64) -> Self {
        if v.abs() <= e {
            Self::default()
        } else {
            Self { v, e }
        }
    }

    fn over(self, b: Self, eps: f64) -> Self {
        let v = self.v / b.v;
        let relative = (self.e / self.v.abs()).max(b.e / b.v.abs()).max(eps);
        Self {
            v,
            e: v.abs() * relative,
        }
    }

    /// `self - a b`. The largest error counts, not the sum: a sum of bounds doubles with every
    /// step and soon hides every value.
    fn less(self, a: Self, b: Self, eps: f64) -> Self {
        let part = a.v * b.v;
        let e = (a.v.abs() * b.e).max(a.e * b.v.abs());
        let e = e.max(self.e).max(eps * self.v.abs().max(part.abs()));
        Self::new(self.v - part, e)
    }
}

type Rows = Vec<Vec<Rounded>>;

fn transposed(a: &Rows) -> Rows {
    let n = a.len();
    (0..n).map(|c| a.iter().map(|r| r[c]).collect()).collect()
}

fn is_zero(row: &[Rounded]) -> bool {
    row.iter().all(|x| x.v == 0.0)
}

/// `G + s C`, dense.
#[derive(Clone, Debug)]
struct Pencil {
    g: Rows,
    c: Rows,
    /// Relative rounding of one operation.
    eps: f64,
}

impl Pencil {
    /// Eliminate an unknown with every row that has no `s`; `None`: a row is 0.
    fn eliminate_rows(&mut self) -> Option<bool> {
        let eps = self.eps;
        let mut changed = false;
        while let Some(row) = self.c.iter().position(|r| is_zero(r)) {
            let line = self.g.swap_remove(row);
            self.c.swap_remove(row);
            let size = |k: &usize| line[*k].v.abs();
            let column = (0..line.len()).max_by(|a, b| size(a).total_cmp(&size(b)))?;
            let pivot = line[column];
            if pivot.v == 0.0 {
                return None;
            }
            let others: Vec<(usize, Rounded)> = line
                .iter()
                .enumerate()
                .filter(|&(k, x)| k != column && x.v != 0.0)
                .map(|(k, x)| (k, x.over(pivot, eps)))
                .collect();
            for r in self.g.iter_mut().chain(&mut self.c) {
                let own = r[column];
                if own.v != 0.0 {
                    for &(k, factor) in &others {
                        r[k] = r[k].less(factor, own, eps);
                    }
                }
                r.swap_remove(column);
            }
            changed = true;
        }
        Some(changed)
    }

    fn transpose(&mut self) {
        self.g = transposed(&self.g);
        self.c = transposed(&self.c);
    }

    /// Without the roots at infinity: `C` is regular afterwards. `None`: the determinant is 0.
    fn finite(mut self) -> Option<Self> {
        loop {
            self.eliminate_rows()?;
            self.transpose();
            let changed = self.eliminate_rows()?;
            self.transpose();
            if changed {
                continue;
            }
            let regular = self.clone();
            if self.triangle() {
                return Some(regular);
            }
        }
    }

    /// Row operations that make `C` triangular with exchanged rows and columns, largest pivot
    /// first; whether it is regular. Otherwise rows of `C` are 0 now.
    fn triangle(&mut self) -> bool {
        let (n, eps) = (self.c.len(), self.eps);
        let largest = |row: &[Rounded]| {
            let sizes = row.iter().enumerate().map(|(k, x)| (k, x.v.abs()));
            sizes.fold((0, 0.0), |m, x| if x.1 > m.1 { x } else { m })
        };
        let mut best: Vec<(usize, f64)> = self.c.iter().map(|r| largest(r)).collect();
        let mut done = vec![false; n];
        for _ in 0..n {
            let open = (0..n).filter(|&r| !done[r]);
            let Some(p) = open.max_by(|&a, &b| best[a].1.total_cmp(&best[b].1)) else {
                break;
            };
            let (column, size) = best[p];
            if size == 0.0 {
                return false;
            }
            done[p] = true;
            let (pivot_c, pivot_g) = (self.c[p].clone(), self.g[p].clone());
            for r in (0..n).filter(|&r| !done[r]) {
                if self.c[r][column].v == 0.0 {
                    continue;
                }
                let factor = self.c[r][column].over(pivot_c[column], eps);
                for (x, &y) in self.c[r].iter_mut().zip(&pivot_c) {
                    if y.v != 0.0 {
                        *x = x.less(factor, y, eps);
                    }
                }
                self.c[r][column] = Rounded::default();
                for (x, &y) in self.g[r].iter_mut().zip(&pivot_g) {
                    if y.v != 0.0 {
                        *x = x.less(factor, y, eps);
                    }
                }
                best[r] = largest(&self.c[r]);
            }
        }
        true
    }

    /// `-C^-1 G`
    fn matrix(self) -> Option<Vec<Vec<f64>>> {
        let plain = |a: Rows| -> Vec<Vec<f64>> {
            a.iter().map(|r| r.iter().map(|x| x.v).collect()).collect()
        };
        let (mut c, mut g) = (plain(self.c), plain(self.g));
        let n = c.len();
        for k in 0..n {
            let p = (k..n).max_by(|&a, &b| c[a][k].abs().total_cmp(&c[b][k].abs()))?;
            c.swap(k, p);
            g.swap(k, p);
            if c[k][k] == 0.0 {
                return None;
            }
            let (head, tail) = c.split_at_mut(k + 1);
            let (g_head, g_tail) = g.split_at_mut(k + 1);
            for (row, g_row) in tail.iter_mut().zip(g_tail) {
                let f = row[k] / head[k][k];
                if f != 0.0 {
                    row[k..]
                        .iter_mut()
                        .zip(&head[k][k..])
                        .for_each(|(x, y)| *x -= f * y);
                    g_row
                        .iter_mut()
                        .zip(&g_head[k])
                        .for_each(|(x, y)| *x -= f * y);
                }
            }
        }
        for k in (0..n).rev() {
            let (head, tail) = g.split_at_mut(k + 1);
            let own = &mut head[k];
            for (x, row) in c[k][k + 1..].iter().zip(tail.iter()) {
                if *x != 0.0 {
                    own.iter_mut().zip(row).for_each(|(a, b)| *a -= x * b);
                }
            }
            own.iter_mut().for_each(|a| *a /= c[k][k]);
        }
        g.iter_mut().flatten().for_each(|v| *v = -*v);
        Some(g)
    }
}

/// `2^k` near `x > 0`.
fn power_of_two(x: f64) -> f64 {
    let k = (lohuwika_math::ln(x) * std::f64::consts::LOG2_E).round();
    lohuwika_math::powf(2.0, k.clamp(-1000.0, 1000.0))
}

/// Frequency where `G` and `s C` have the same size, and the scales of the rows and columns that
/// bring the values near 1. All are powers of 2: no rounding.
fn scales(n: usize, entries: &[Entry]) -> (f64, Vec<f64>, Vec<f64>) {
    let ln = |x: f64| lohuwika_math::ln(x.abs());
    let (mut rows, mut columns) = (vec![1.0; n], vec![1.0; n]);
    let mut w = 1.0;
    for _ in 0..4 {
        for by_row in [true, false] {
            let mut size = vec![0.0_f64; n];
            for e in entries {
                let v = e.g.abs().max(e.c.abs() * w) * rows[e.row] * columns[e.column];
                let k = if by_row { e.row } else { e.column };
                size[k] = size[k].max(v);
            }
            let scale = if by_row { &mut rows } else { &mut columns };
            for (s, v) in scale.iter_mut().zip(size) {
                if v > 0.0 && v.is_finite() {
                    *s /= power_of_two(v);
                }
            }
        }
        let (mut sums, mut counts) = ([0.0; 2], [0.0; 2]);
        for e in entries {
            let scale = rows[e.row] * columns[e.column];
            for (k, v) in [e.g, e.c].into_iter().enumerate() {
                if v != 0.0 {
                    sums[k] += ln(v * scale);
                    counts[k] += 1.0;
                }
            }
        }
        if counts[0] > 0.0 && counts[1] > 0.0 {
            w = power_of_two(lohuwika_math::exp(
                sums[0] / counts[0] - sums[1] / counts[1],
            ));
        }
    }
    (w, rows, columns)
}

/// The roots of one irreducible block with more than one row.
fn block_roots(n: usize, entries: &[Entry]) -> Result<Option<Roots>> {
    let scale = scales(n, entries);
    let mut first = None;
    let mut tried = Vec::new();
    for limit in LIMITS {
        let Some((at_zero, rest)) = reduced(n, entries, &scale, limit * EPS) else {
            if is_singular(n, entries)? {
                return Ok(None);
            }
            continue;
        };
        // The same numbers of roots lead to the same result.
        let numbers = (at_zero, rest.c.len());
        if tried.contains(&numbers) {
            continue;
        }
        tried.push(numbers);
        let mut search = Search::new(n, entries, at_zero)?;
        for z in guesses(rest, scale.0) {
            search.add(z);
        }
        search.improve();
        let found = search.result(scale.0);
        if found.good() {
            return Ok(Some(found));
        }
        first.get_or_insert(found);
    }
    // Without any result the list is empty and not confirmed.
    Ok(Some(first.unwrap_or_default()))
}

/// Whether the determinant of the matrix of size `n` is 0 for every `s`, as [`roots`] sees it.
pub(crate) fn singular(n: usize, entries: &[Entry]) -> Result<bool> {
    let Some(blocks) = blocks(n, &without_cancelled(entries)) else {
        return Ok(true);
    };
    for (size, block) in blocks {
        // One element that is not 0 is no zero determinant.
        if block.len() > 1 && is_singular(size, &block)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The pivots of the matrix itself say at every size of `s` that the determinant is 0.
fn is_singular(n: usize, entries: &[Entry]) -> Result<bool> {
    let at: Vec<(usize, usize)> = entries.iter().map(|e| (e.row, e.column)).collect();
    let mut lu = ComplexLu::new(n, &at)?;
    let mut size = LOWEST;
    while size <= HIGHEST {
        let s = Complex::polar(size, 50.0);
        let values: Vec<Complex> = entries.iter().map(|e| e.at(s)).collect();
        if lu.factor(&values).is_ok_and(|least| least > CANCELLED) {
            return Ok(false);
        }
        size *= 10.0;
    }
    Ok(true)
}

/// Number of roots at 0, and the matrix of the others, both of its parts regular. `None`: the
/// determinant is 0.
fn reduced(
    n: usize,
    entries: &[Entry],
    (w, rows, columns): &(f64, Vec<f64>, Vec<f64>),
    eps: f64,
) -> Option<(usize, Pencil)> {
    let empty = || vec![vec![Rounded::default(); n]; n];
    let (mut g, mut c) = (empty(), empty());
    for e in entries {
        let k = rows[e.row] * columns[e.column];
        g[e.row][e.column] = Rounded::new(e.g * k, eps * e.g_size * k);
        c[e.row][e.column] = Rounded::new(e.c * k * w, eps * e.c_size * k * w);
    }
    let p = Pencil { g, c, eps }.finite()?;
    let degree = p.c.len();
    // The roots at 0 are at infinity for 1/s.
    let (g, c) = (p.c, p.g);
    let p = Pencil { g, c, eps }.finite()?;
    let (g, c) = (p.c, p.g);
    Some((degree - c.len(), Pencil { g, c, eps }))
}

/// First guesses in rad/s for the roots of the reduced matrix with the frequency scale `w`, only
/// the ones with an imaginary part that is not negative.
fn guesses(p: Pencil, w: f64) -> Vec<Complex> {
    let count = p.c.len();
    if let Some(all) = p.matrix().and_then(|a| linalg::eigenvalues(&a)) {
        let upper = all.iter().filter(|z| z.im >= 0.0);
        return upper.map(|z| Complex::new(z.re * w, z.im * w)).collect();
    }
    // Any places: the iteration finds the way.
    let angle = |k: usize| 180.0 * (k as f64 + 0.3) / (count / 2) as f64;
    let pairs = (0..count / 2).map(|k| Complex::polar(w, angle(k)));
    let single = (count % 2 == 1).then(|| Complex::from(-w));
    pairs.chain(single).collect()
}

fn conjugate(z: Complex) -> Complex {
    Complex::new(z.re, -z.im)
}

/// A root on the way, with a positive imaginary part for a pair.
#[derive(Clone, Copy, Debug)]
struct Guess {
    at: Complex,
    error: f64,
    done: bool,
}

/// All roots of one block at the same time.
struct Search<'a> {
    entries: &'a [Entry],
    lu: ComplexLu,
    c: Vec<f64>,
    values: Vec<Complex>,
    x: Vec<Complex>,
    y: Vec<Complex>,
    at_zero: usize,
    guesses: Vec<Guess>,
}

/// The determinant at one place.
struct Local {
    /// Logarithmic derivative.
    slope: Complex,
    /// Distance that the rounding can move a root near this place.
    noise: f64,
    /// Step to the root by the Rayleigh quotient of the null vectors, from the entries
    /// themselves: without the errors of the factors.
    quotient: Complex,
}

impl<'a> Search<'a> {
    fn new(n: usize, entries: &'a [Entry], at_zero: usize) -> Result<Self> {
        let at: Vec<(usize, usize)> = entries.iter().map(|e| (e.row, e.column)).collect();
        Ok(Self {
            entries,
            lu: ComplexLu::new(n, &at)?,
            c: entries.iter().map(|e| e.c).collect(),
            values: Vec::new(),
            x: vec![Complex::ZERO; n],
            y: vec![Complex::ZERO; n],
            at_zero,
            guesses: Vec::new(),
        })
    }

    /// Add a first guess; equal ones are moved apart.
    fn add(&mut self, mut at: Complex) {
        if at.size() == 0.0 {
            at.re = -f64::MIN_POSITIVE.sqrt();
        }
        while self.guesses.iter().any(|g| g.at == at) {
            at = at * (1.0 + 1e-7 * (1.0 + self.guesses.len() as f64));
        }
        self.guesses.push(Guess {
            at,
            error: f64::INFINITY,
            done: false,
        });
    }

    fn slope(&mut self, s: Complex) -> Option<Complex> {
        self.values.clear();
        let entries = self.entries.iter();
        self.values.extend(entries.map(|e| e.at(s)));
        self.lu.factor(&self.values).ok()?;
        let slope = self.lu.log_derivative(&self.c);
        slope.is_finite().then_some(slope)
    }

    /// `None`: `s` is a root without any rounding.
    fn local(&mut self, s: Complex) -> Option<Local> {
        let slope = self.slope(s)?;
        // Right and left null vector by inverse iteration.
        for (k, (x, y)) in self.x.iter_mut().zip(&mut self.y).enumerate() {
            let v = 1.0 + 0.37 * ((k * 7919 % 101) as f64 / 101.0);
            (*x, *y) = (Complex::from(v), Complex::from(2.4 - v));
        }
        for _ in 0..2 {
            self.lu.solve(&mut self.x);
            self.lu.solve_transposed(&mut self.y);
            for v in [&mut self.x, &mut self.y] {
                let size = v.iter().map(|v| v.size()).fold(0.0, f64::max);
                if !(size > 0.0 && size.is_finite()) {
                    return None;
                }
                v.iter_mut().for_each(|v| *v = *v * (1.0 / size));
            }
        }
        let (mut by_s, mut rest, mut moved) = (Complex::ZERO, Complex::ZERO, 0.0);
        let size = s.abs();
        for e in self.entries {
            let (x, y) = (self.x[e.column], self.y[e.row]);
            by_s += y * x * e.c;
            rest += y * x * e.at(s);
            moved += y.abs() * x.abs() * (e.g_size + size * e.c_size);
        }
        Some(Local {
            slope,
            noise: f64::EPSILON * moved / by_s.abs(),
            quotient: rest / by_s,
        })
    }

    /// Smallest relative distance from the root `at` where the determinant is larger than its
    /// rounding. Right at a multiple root the null vectors say nothing, beside it they do.
    fn radius(&mut self, at: Complex) -> Option<f64> {
        (4..32)
            .map(|k| 1e-16 * lohuwika_math::powf(10.0, 0.5 * f64::from(k)))
            .find(|&far| {
                let beside = self.local(at * (1.0 + far));
                beside.is_some_and(|l| l.noise <= far * at.abs())
            })
    }

    /// Sum of `1 / (s - root)` over all roots but number `own`.
    fn pull(&self, s: Complex, own: usize) -> Complex {
        let mut sum = Complex::ZERO;
        if self.at_zero > 0 {
            sum += Complex::from(self.at_zero as f64) / s;
        }
        for (k, g) in self.guesses.iter().enumerate() {
            if k != own {
                sum += Complex::ONE / (s - g.at);
            }
            if g.at.im != 0.0 {
                sum += Complex::ONE / (s - conjugate(g.at));
            }
        }
        sum
    }

    fn improve(&mut self) {
        for round in 1..=ROUNDS {
            for k in 0..self.guesses.len() {
                let Guess { at, done, .. } = self.guesses[k];
                if done {
                    continue;
                }
                let Some(local) = self.local(at) else {
                    // A pivot is 0: a root of the rounded matrix.
                    let error = self.radius(at).unwrap_or(f64::INFINITY);
                    (self.guesses[k].error, self.guesses[k].done) = (error, true);
                    continue;
                };
                let step = Complex::ONE / (local.slope - self.pull(at, k));
                if !step.is_finite() {
                    continue;
                }
                let mut next = at - step;
                if at.im == 0.0 {
                    next.im = 0.0;
                } else if next.im <= 0.0 {
                    // Never over the real axis: the pair would change its places.
                    next.im = at.im / 8.0;
                }
                let size = next.abs().max(f64::MIN_POSITIVE);
                let moved = (next - at).abs();
                let g = &mut self.guesses[k];
                g.at = next;
                g.done = moved <= 2.0 * local.noise || moved <= 1e-12 * size;
                // The two ways to the root must agree too.
                let apart = (step - local.quotient).abs();
                let open = if g.done { 0.0 } else { moved };
                g.error = (local.noise + open.max(apart)) / size;
                if g.done && (g.error > SURE || g.error.is_nan()) {
                    let error = g.error;
                    let radius = self.radius(next).unwrap_or(f64::INFINITY);
                    self.guesses[k].error = if error <= radius { error } else { radius };
                }
            }
            if self.guesses.iter().all(|g| g.done) {
                return;
            }
            if round % TURN == 0 {
                self.turn();
            }
        }
    }

    /// The roots in the order they were found, and whether they are confirmed; `w`: any frequency
    /// of the block.
    fn result(mut self, w: f64) -> Roots {
        let (confirmed, blind) = self.confirm(w);
        let zero = Root {
            at: Complex::ZERO,
            error: 0.0,
        };
        let mut roots = vec![zero; self.at_zero];
        for &Guess { at, error, .. } in &self.guesses {
            roots.push(Root { at, error });
            if at.im != 0.0 {
                let at = conjugate(at);
                roots.push(Root { at, error });
            }
        }
        Roots {
            roots,
            confirmed,
            blind,
        }
    }

    /// Two real roots that do not settle become a pair, a pair becomes two real roots.
    fn turn(&mut self) {
        let mut real: Vec<Guess> = Vec::new();
        let mut kept: Vec<Guess> = Vec::new();
        for g in std::mem::take(&mut self.guesses) {
            if g.done {
                kept.push(g);
            } else if g.at.im == 0.0 {
                real.push(g);
            } else if g.at.im < 1e-2 * g.at.abs() {
                for re in [g.at.re - g.at.im, g.at.re + g.at.im] {
                    let at = Complex::from(re);
                    kept.push(Guess { at, ..g });
                }
            } else {
                kept.push(g);
            }
        }
        real.sort_by(|a, b| a.at.re.total_cmp(&b.at.re));
        for two in real.chunks(2) {
            if let [a, b] = two {
                let middle = (a.at.re + b.at.re) / 2.0;
                let half = ((b.at.re - a.at.re) / 2.0).max(1e-4 * middle.abs());
                let at = Complex::new(middle, half);
                kept.push(Guess { at, ..*a });
            } else {
                kept.extend(two);
            }
        }
        self.guesses = kept;
    }

    /// Whether `s` times the logarithmic derivative is the sum over the roots at a place with the
    /// size `size`. `turn` changes the angle.
    fn fits(&mut self, size: f64, turn: usize) -> bool {
        let s = Complex::polar(size, 40.0 + 10.0 * (turn % 3) as f64);
        let want = s * self.pull(s, NONE);
        let slope = self.slope(s);
        slope.is_some_and(|slope| (s * slope - want).abs() <= CONFIRMED)
    }

    /// The check from below the smallest to above the largest root, and the first sizes outside of
    /// it where it fails, down to [`LOWEST`] and up to [`HIGHEST`]; `w`: any frequency of the block.
    fn confirm(&mut self, w: f64) -> (bool, [Option<f64>; 2]) {
        let sizes = || self.guesses.iter().map(|g| g.at.abs());
        let any = if self.guesses.is_empty() { w } else { f64::NAN };
        let low = sizes().fold(f64::INFINITY, f64::min).min(any) / 4.0;
        let high = sizes().fold(0.0, f64::max).max(any) * 4.0;
        let decades = lohuwika_math::ln(high / low) / std::f64::consts::LN_10;
        // At most 48: no loss of the fraction or the sign.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let count = (decades * 3.0).clamp(3.0, 48.0).ceil() as usize;
        let place = |k: usize| low * lohuwika_math::powf(high / low, k as f64 / count as f64);
        let inside = (0..=count).all(|k| self.fits(place(k), k));
        let mut outside = |mut size: f64, factor: f64| {
            for k in 0.. {
                size *= factor;
                if !(LOWEST..=HIGHEST).contains(&size) {
                    break;
                }
                if !self.fits(size, k) {
                    return Some(size / factor);
                }
            }
            None
        };
        let blind = if inside {
            [outside(low, 0.2), outside(high, 5.0)]
        } else {
            [None; 2]
        };
        (inside, blind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_math::random::Random;

    fn entries(g: &[Vec<f64>], c: &[Vec<f64>]) -> Vec<Entry> {
        let mut found = Vec::new();
        for (row, (g, c)) in g.iter().zip(c).enumerate() {
            for (column, (&g, &c)) in g.iter().zip(c).enumerate() {
                if g != 0.0 || c != 0.0 {
                    let (g_size, c_size) = (g.abs(), c.abs());
                    found.push(Entry {
                        row,
                        column,
                        g,
                        c,
                        g_size,
                        c_size,
                    });
                }
            }
        }
        found
    }

    fn times(a: &[Vec<f64>], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let n = a.len();
        let cell = |i: usize, j: usize| (0..n).map(|k| a[i][k] * b[k][j]).sum();
        (0..n)
            .map(|i| (0..n).map(|j| cell(i, j)).collect())
            .collect()
    }

    /// `P (G + s C) Q` with random full matrices, so that no pattern is left.
    fn hidden(random: &mut Random, g: &[Vec<f64>], c: &[Vec<f64>]) -> Vec<Entry> {
        let n = g.len();
        let mut full = || -> Vec<Vec<f64>> {
            (0..n)
                .map(|_| (0..n).map(|_| random.uniform() - 0.5).collect())
                .collect()
        };
        let (p, q) = (full(), full());
        let of = |a: &[Vec<f64>]| times(&times(&p, a), &q);
        let mut found = entries(&of(g), &of(c));
        // The values are sums with terms of about this size.
        for e in &mut found {
            (e.g_size, e.c_size) = (16.0 * e.g_size.max(1.0), 16.0 * e.c_size.max(1.0));
        }
        found
    }

    /// LoHuWiKa#344: [`singular`] says the same as [`roots`].
    #[test]
    fn singular_as_the_roots_see_it() {
        let mut random = Random::new(344);
        for rank in 0..=3 {
            let (mut g, mut c) = (zeros(3), zeros(3));
            for k in 0..rank {
                (g[k][k], c[k][k]) = (1.0 + k as f64, 1.0);
            }
            for e in [entries(&g, &c), hidden(&mut random, &g, &c)] {
                assert_eq!(singular(3, &e).expect("pivots"), rank < 3, "{rank}");
                assert_eq!(roots(3, &e).expect("roots").is_none(), rank < 3, "{rank}");
            }
        }
    }

    fn zeros(n: usize) -> Vec<Vec<f64>> {
        vec![vec![0.0; n]; n]
    }

    fn found(n: usize, e: &[Entry]) -> Roots {
        roots(n, e).expect("sizes").expect("regular")
    }

    /// Largest relative distance of the roots to the places `want`, each used once.
    fn distance(got: &Roots, want: &[Complex]) -> f64 {
        assert_eq!(got.roots.len(), want.len(), "{got:?}");
        let mut left = want.to_vec();
        let mut worst = 0.0_f64;
        for r in &got.roots {
            let far = |w: &Complex| {
                let d = (r.at - *w).abs();
                if d == 0.0 {
                    0.0
                } else {
                    d / w.abs()
                }
            };
            let k = (0..left.len())
                .min_by(|&a, &b| far(&left[a]).total_cmp(&far(&left[b])))
                .expect("one left");
            worst = worst.max(far(&left.swap_remove(k)));
        }
        worst
    }

    #[test]
    fn roots_with_infinity_and_zero_in_full_matrices() {
        let mut random = Random::new(67);
        // Real roots, a pair, a chain of length 3 at infinity, one of length 2 at 0.
        let n = 12;
        let (mut g, mut c) = (zeros(n), zeros(n));
        let mut want = Vec::new();
        for (k, r) in [-1.0, -3.0, 5.0, -0.2, -20.0].into_iter().enumerate() {
            (g[k][k], c[k][k]) = (-r, 1.0);
            want.push(Complex::from(r));
        }
        (g[5][6], g[6][5]) = (4.0, -4.0);
        // [s + 0.5, 4; -4, s + 0.5]
        for k in [5, 6] {
            (g[k][k], c[k][k]) = (0.5, 1.0);
        }
        want.extend([4.0, -4.0].map(|im| Complex::new(-0.5, im)));
        [7, 8, 9_usize].into_iter().for_each(|k| g[k][k] = 1.0);
        (c[7][8], c[8][9]) = (1.0, 1.0);
        [10, 11_usize].into_iter().for_each(|k| c[k][k] = 1.0);
        g[10][11] = 1.0;
        want.extend([Complex::ZERO; 2]);
        for _ in 0..20 {
            let e = hidden(&mut random, &g, &c);
            let got = found(n, &e);
            // The chain at infinity is hidden in rounding: far outside nothing can be said.
            assert!(got.confirmed && got.blind[0].is_none(), "{got:?}");
            assert!(distance(&got, &want) < 1e-9, "{got:?}");
            assert!(got.roots.iter().all(|r| r.error < 1e-9), "{got:?}");
        }
    }

    #[test]
    fn a_wrong_list_is_not_confirmed() {
        let mut random = Random::new(5);
        let n = 4;
        let (mut g, mut c) = (zeros(n), zeros(n));
        for k in 0..n {
            (g[k][k], c[k][k]) = (1.0 + k as f64, 1.0);
        }
        let e = hidden(&mut random, &g, &c);
        let want = |roots: &[f64]| {
            let mut s = Search::new(n, &e, 0).expect("sizes");
            roots.iter().for_each(|&r| s.add(Complex::from(r)));
            s.confirm(1.0) == (true, [None; 2])
        };
        assert!(want(&[-1.0, -2.0, -3.0, -4.0]));
        for bad in [
            &[-1.0, -2.0, -3.0][..],
            &[-1.0, -2.0, -3.0, -4.0, -30.0],
            &[-1.0, -2.0, -2.0, -4.0],
            &[-1.0, -2.0, -3.0, -4.5],
        ] {
            assert!(!want(bad), "{bad:?}");
        }
    }

    /// `det = (g + d) (g + d + s) - g (g + s) = d (2 g + d + s)`: only the rest `d` of terms with
    /// the size `g` is left.
    fn far(g: f64, d: f64) -> Vec<Entry> {
        entries(
            &[vec![g + d, g], vec![g, g + d]],
            &[vec![0.0, 1.0], vec![0.0, 1.0]],
        )
    }

    #[test]
    fn a_root_far_away_is_found_or_told() {
        for k in 1..=18 {
            let d = lohuwika_math::powf(10.0, -f64::from(k));
            let Some(got) = roots(2, &far(1.0, d)).expect("sizes") else {
                assert!(k > 12, "{k}: a rest above 1e-13 counts");
                continue;
            };
            let one = got.roots.len() == 1 && (got.roots[0].at.re + 2.0 + d).abs() < 0.02;
            assert!(one || !got.good(), "{k}: {got:?}");
            assert!(one || k > 11, "{k}: {got:?}");
        }
        // det = 1 + s e with e as the rest of 1 + e - 1: from 1e3 to 1e18 rad/s.
        let mut told = 0;
        for k in 3..=18 {
            let e = lohuwika_math::powf(10.0, -f64::from(k));
            let block = entries(
                &[vec![1.0, 1.0], vec![0.0, 1.0]],
                &[vec![1.0 + e, 1.0], vec![1.0, 1.0]],
            );
            // (1 + s + s e) (1 + s) - (1 + s) s = (1 + s) (1 + s e)
            let got = roots(2, &block).expect("sizes").expect("regular");
            let near = |want: f64| {
                let hit = |r: &Root| (r.at.re / want - 1.0).abs() < 0.02 && r.at.im == 0.0;
                got.roots.iter().any(hit)
            };
            assert!(near(-1.0), "{k}: {got:?}");
            let both = got.roots.len() == 2 && near(-1.0 / e);
            // 1 PHz is 6e15 rad/s: beyond it nothing is promised.
            assert!(both || !got.good() || k > 15, "{k}: {got:?}");
            assert!(both || k > 12, "{k}: {got:?}");
            told += usize::from(!got.good());
        }
        assert!(told > 0, "some of them are lost in the rounding");
    }

    #[test]
    fn a_determinant_that_is_zero() {
        // By its pattern.
        let e = entries(
            &[vec![1.0, 2.0], vec![0.0, 0.0]],
            &[vec![0.0, 1.0], vec![0.0, 0.0]],
        );
        assert_eq!(roots(2, &e).expect("sizes"), None);
        // By its values: row 2 = 3 * row 1, also with rounding.
        for k in [3.0, 0.1] {
            let row = [0.3, 0.7];
            let by = |f: f64| row.map(|v| v * f).to_vec();
            let e = entries(&[by(1.0), by(k)], &[by(0.7), by(0.7 * k)]);
            assert_eq!(roots(2, &e).expect("sizes"), None, "{k}");
        }
    }

    #[test]
    fn multiple_roots_know_their_error() {
        // Five times -1 in one chain, hidden: rounding moves them by about 1e-16^(1/5).
        let mut random = Random::new(9);
        let n = 5;
        let (mut g, mut c) = (zeros(n), zeros(n));
        for k in 0..n {
            (g[k][k], c[k][k]) = (1.0, 1.0);
            if k > 0 {
                g[k - 1][k] = 1.0;
            }
        }
        let e = hidden(&mut random, &g, &c);
        let got = found(n, &e);
        assert_eq!(got.roots.len(), n);
        let far = distance(&got, &[Complex::from(-1.0); 5]);
        assert!(far > 1e-6 && far < 0.1, "{got:?}");
        let error = got.roots.iter().map(|r| r.error).fold(0.0, f64::max);
        assert!(error > far / 20.0, "{far} {got:?}");
        // The same chain without the disguise: five blocks, exact.
        let got = found(n, &entries(&g, &c));
        assert_eq!(distance(&got, &[Complex::from(-1.0); 5]), 0.0);
    }
}
