// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Small dense linear algebra for fits (LoHuWiKa#079): least squares by Householder QR,
//! least squares with limits, eigenvalues of a real matrix. Only basic operations and `sqrt`,
//! so the result bits are the same on every system.
//!
//! Methods, written from the books: G. H. Golub, C. F. Van Loan, "Matrix Computations"
//! (Householder QR with column pivoting, balancing, Francis QR steps); C. L. Lawson,
//! R. J. Hanson, "Solving Least Squares Problems" (NNLS, LDP).

use std::ops::{Add, Div, Mul, Neg, Sub};

/// Complex number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Magnitude, without overflow in between.
    pub fn abs(self) -> f64 {
        let size = self.re.abs().max(self.im.abs());
        if size == 0.0 || !size.is_finite() {
            return size;
        }
        let (a, b) = (self.re / size, self.im / size);
        size * (a * a + b * b).sqrt()
    }

    pub fn conj(self) -> Self {
        Self::new(self.re, -self.im)
    }

    pub fn scale(self, k: f64) -> Self {
        Self::new(self.re * k, self.im * k)
    }
}

impl Add for Complex {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self::new(self.re + b.re, self.im + b.im)
    }
}

impl Sub for Complex {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        Self::new(self.re - b.re, self.im - b.im)
    }
}

impl Neg for Complex {
    type Output = Self;
    fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    fn mul(self, b: Self) -> Self {
        Self::new(
            self.re * b.re - self.im * b.im,
            self.re * b.im + self.im * b.re,
        )
    }
}

impl Div for Complex {
    type Output = Self;
    fn div(self, b: Self) -> Self {
        let size = b.re.abs().max(b.im.abs());
        let (c, d) = (b.re / size, b.im / size);
        let q = (c * c + d * d) * size;
        Self::new(
            (self.re * c + self.im * d) / q,
            (self.im * c - self.re * d) / q,
        )
    }
}

fn norm(v: &[f64]) -> f64 {
    let size = v.iter().fold(0.0_f64, |m, x| m.max(x.abs()));
    if size == 0.0 || !size.is_finite() {
        return size;
    }
    size * v
        .iter()
        .map(|x| (x / size) * (x / size))
        .sum::<f64>()
        .sqrt()
}

/// Turns `v` into the Householder vector that maps it onto its first axis. Returns that
/// component, and `beta` of `I - beta v v^T`.
fn reflector(v: &mut [f64]) -> (f64, f64) {
    let size = norm(v);
    if size == 0.0 {
        return (0.0, 0.0);
    }
    // Away from the first component: no cancellation.
    let alpha = if v[0] > 0.0 { -size } else { size };
    v[0] -= alpha;
    let head = v[0];
    for x in v.iter_mut() {
        *x /= head;
    }
    (alpha, -head / alpha)
}

/// `x -= beta v (v^T x)`
fn reflect(v: &[f64], beta: f64, x: &mut [f64]) {
    let dot: f64 = v.iter().zip(&*x).map(|(a, b)| a * b).sum();
    for (x, a) in x.iter_mut().zip(v) {
        *x -= beta * dot * a;
    }
}

/// Least squares `min |A x - b|` with rows that come one by one: only the triangle of the QR
/// decomposition and a block of rows stay in memory.
#[derive(Clone, Debug)]
pub struct LeastSquares {
    n: usize,
    /// Columns of `[A b]`, each with `rows` values.
    columns: Vec<Vec<f64>>,
}

impl LeastSquares {
    /// `n` unknowns.
    pub fn new(n: usize) -> Self {
        Self {
            n,
            columns: vec![Vec::new(); n + 1],
        }
    }

    /// One equation; `row` has the `n` coefficients.
    pub fn push(&mut self, row: &[f64], b: f64) {
        for (c, v) in self.columns.iter_mut().zip(row.iter().chain([&b])) {
            c.push(*v);
        }
        if self.columns[0].len() >= 4 * (self.n + 1) + 64 {
            self.reduce();
        }
    }

    /// The rows become a triangle with the same solution.
    fn reduce(&mut self) {
        let rows = self.columns[0].len();
        for k in 0..=self.n {
            if k >= rows {
                break;
            }
            let (left, right) = self.columns.split_at_mut(k + 1);
            let v = &mut left[k][k..];
            let (alpha, beta) = reflector(v);
            for c in right {
                reflect(v, beta, &mut c[k..]);
            }
            v.fill(0.0);
            v[0] = alpha;
        }
        for c in &mut self.columns {
            c.truncate(self.n + 1);
        }
    }

    /// The triangle `R` row by row, `n` rows with `n` values, zeros where rows are missing.
    pub fn triangle(mut self) -> Vec<Vec<f64>> {
        self.reduce();
        let at = |r: usize, c: usize| self.columns[c].get(r).copied().unwrap_or(0.0);
        (0..self.n)
            .map(|r| (0..self.n).map(|c| at(r, c)).collect())
            .collect()
    }

    /// The solution. Directions weaker than `tolerance` (after every column has size 1) stay 0,
    /// so columns that depend on each other are no problem.
    pub fn solve(mut self, tolerance: f64) -> Vec<f64> {
        self.reduce();
        let mut b = self.columns.pop().unwrap_or_default();
        let mut columns = self.columns;
        let rows = b.len();
        let size: Vec<f64> = columns.iter().map(|c| norm(c)).collect();
        for (c, &s) in columns.iter_mut().zip(&size) {
            if s > 0.0 {
                c.iter_mut().for_each(|x| *x /= s);
            }
        }
        let mut order: Vec<usize> = (0..self.n).collect();
        let mut rank = 0;
        for k in 0..self.n.min(rows) {
            // The column with the largest rest comes next.
            let rest: Vec<f64> = columns[k..].iter().map(|c| norm(&c[k..])).collect();
            let mut best = 0;
            for (j, r) in rest.iter().enumerate() {
                if *r > rest[best] {
                    best = j;
                }
            }
            if rest[best].is_nan() || rest[best] <= tolerance {
                break;
            }
            columns.swap(k, k + best);
            order.swap(k, k + best);
            let (left, right) = columns.split_at_mut(k + 1);
            let v = &mut left[k][k..];
            let (alpha, beta) = reflector(v);
            for c in right.iter_mut().chain([&mut b]) {
                reflect(v, beta, &mut c[k..]);
            }
            v[0] = alpha;
            rank += 1;
        }
        let mut x = vec![0.0; self.n];
        for k in (0..rank).rev() {
            let known: f64 = (k + 1..rank).map(|j| columns[j][k] * x[order[j]]).sum();
            x[order[k]] = (b[k] - known) / columns[k][k];
        }
        for (x, s) in x.iter_mut().zip(&size) {
            if *s > 0.0 {
                *x /= s;
            }
        }
        x
    }
}

/// `min |A x - b|` with every `x >= 0` (NNLS); `columns` are the columns of `A`.
pub fn nonnegative(columns: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    let n = columns.len();
    let mut x = vec![0.0; n];
    let mut free = vec![false; n];
    let scale = norm(b);
    for _ in 0..3 * n + 30 {
        let mut rest = b.to_vec();
        for (c, &v) in columns.iter().zip(&x) {
            for (r, a) in rest.iter_mut().zip(c) {
                *r -= a * v;
            }
        }
        // The variable that lowers the error most.
        let mut next: Option<(usize, f64)> = None;
        for j in (0..n).filter(|&j| !free[j]) {
            let slope: f64 = columns[j].iter().zip(&rest).map(|(a, r)| a * r).sum();
            if slope > 1e-13 * scale * norm(&columns[j]) && next.map_or(true, |(_, s)| slope > s) {
                next = Some((j, slope));
            }
        }
        let Some((j, _)) = next else { break };
        free[j] = true;
        loop {
            let set: Vec<usize> = (0..n).filter(|&j| free[j]).collect();
            let mut system = LeastSquares::new(set.len());
            for (r, &b) in b.iter().enumerate() {
                let row: Vec<f64> = set.iter().map(|&j| columns[j][r]).collect();
                system.push(&row, b);
            }
            let z = system.solve(1e-14);
            // As far as every value stays above 0.
            let mut step = 1.0_f64;
            for (&j, &z) in set.iter().zip(&z) {
                if z <= 0.0 {
                    step = step.min(x[j] / (x[j] - z));
                }
            }
            if step.is_nan() {
                step = 0.0;
            }
            let mut left = false;
            for (&j, &z) in set.iter().zip(&z) {
                let blocked = z <= 0.0 && (x[j] == 0.0 || x[j] / (x[j] - z) <= step);
                x[j] += step * (z - x[j]);
                if blocked {
                    x[j] = 0.0;
                    free[j] = false;
                    left = true;
                }
            }
            if !left {
                break;
            }
        }
    }
    x
}

/// The shortest `y` with `rows[i] . y >= limits[i]` for every `i` (LDP), `None` when there is none.
pub fn shortest(rows: &[Vec<f64>], limits: &[f64]) -> Option<Vec<f64>> {
    let n = rows.first()?.len();
    let mut columns = Vec::with_capacity(rows.len());
    let size: Vec<f64> = rows.iter().map(|r| norm(r)).collect();
    let limits: Vec<f64> = limits.iter().zip(&size).map(|(l, s)| l / s).collect();
    let far = limits.iter().fold(0.0_f64, |m, l| m.max(l.abs()));
    if far == 0.0 {
        return Some(vec![0.0; n]);
    }
    for ((r, s), l) in rows.iter().zip(&size).zip(&limits) {
        let mut c: Vec<f64> = r.iter().map(|v| v / s).collect();
        c.push(l / far);
        columns.push(c);
    }
    let mut unit = vec![0.0; n + 1];
    unit[n] = 1.0;
    let u = nonnegative(&columns, &unit);
    let rest = |k: usize| columns.iter().zip(&u).map(|(c, u)| c[k] * u).sum::<f64>() - unit[k];
    let last = rest(n);
    if last.is_nan() || last >= -1e-13 {
        return None;
    }
    Some((0..n).map(|k| -rest(k) / last * far).collect())
}

/// The eigenvalues of the matrix with these rows. A complex pair stands together, the one with the
/// positive imaginary part first. `None`: no convergence, or a value that is not finite.
pub fn eigenvalues(rows: &[Vec<f64>]) -> Option<Vec<Complex>> {
    let mut a = rows.to_vec();
    if a.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    balance(&mut a);
    hessenberg(&mut a);
    let mut found = Vec::new();
    let mut end = a.len();
    let mut steps = 0;
    while end > 0 {
        let hi = end - 1;
        // The block below the last side value that is 0 within rounding.
        let mut lo = hi;
        while lo > 0 {
            let mut size = a[lo][lo].abs() + a[lo - 1][lo - 1].abs();
            if size == 0.0 {
                size = a[lo..end].iter().flatten().fold(0.0, |m, v| v.abs().max(m));
            }
            if a[lo][lo - 1].abs() <= f64::EPSILON * size {
                a[lo][lo - 1] = 0.0;
                break;
            }
            lo -= 1;
        }
        if lo == hi {
            found.push(Complex::new(a[hi][hi], 0.0));
            end -= 1;
            steps = 0;
        } else if lo + 1 == hi {
            found.extend(pair(a[lo][lo], a[lo][hi], a[hi][lo], a[hi][hi]));
            end -= 2;
            steps = 0;
        } else {
            steps += 1;
            if steps > 100 {
                return None;
            }
            francis(&mut a, lo, hi, steps % 10 == 0);
        }
    }
    let finite = |z: &Complex| z.re.is_finite() && z.im.is_finite();
    found.iter().all(finite).then_some(found)
}

/// Eigenvalues of `[a b; c d]`.
fn pair(a: f64, b: f64, c: f64, d: f64) -> [Complex; 2] {
    let half = (a - d) / 2.0;
    let under = half * half + b * c;
    if under < 0.0 {
        let z = Complex::new(d + half, (-under).sqrt());
        return [z, z.conj()];
    }
    let far = half + under.sqrt().copysign(half);
    let other = if far == 0.0 { 0.0 } else { b * c / far };
    [Complex::new(d + far, 0.0), Complex::new(d - other, 0.0)]
}

/// Rows and columns of similar size, by powers of 2 (no rounding).
fn balance(a: &mut [Vec<f64>]) {
    let n = a.len();
    for _ in 0..100 {
        let mut done = true;
        for i in 0..n {
            let others = || (0..n).filter(|&j| j != i);
            let mut column: f64 = others().map(|j| a[j][i].abs()).sum();
            let row: f64 = others().map(|j| a[i][j].abs()).sum();
            if column == 0.0 || row == 0.0 {
                continue;
            }
            let before = column + row;
            let mut f = 1.0;
            while column < row / 4.0 && f < 1e150 {
                f *= 2.0;
                column *= 4.0;
            }
            while column >= row * 4.0 && f > 1e-150 {
                f /= 2.0;
                column /= 4.0;
            }
            if (column + row) / f < 0.95 * before {
                done = false;
                a[i].iter_mut().for_each(|v| *v /= f);
                a.iter_mut().for_each(|r| r[i] *= f);
            }
        }
        if done {
            break;
        }
    }
}

/// Zeros below the first side diagonal, same eigenvalues.
fn hessenberg(a: &mut [Vec<f64>]) {
    let n = a.len();
    for k in 0..n.saturating_sub(2) {
        let mut v: Vec<f64> = a[k + 1..].iter().map(|r| r[k]).collect();
        let (_, beta) = reflector(&mut v);
        both_sides(a, &v, beta, k + 1, k, n);
        for r in &mut a[k + 2..] {
            r[k] = 0.0;
        }
    }
}

/// `P A P` with the reflection `P` on the rows and columns from `at` on: rows in the columns from
/// `left` on, columns in the rows above `end`.
fn both_sides(a: &mut [Vec<f64>], v: &[f64], beta: f64, at: usize, left: usize, end: usize) {
    if beta == 0.0 {
        return;
    }
    // Row by row for the cache; every column gets its sum in the same order.
    let mut factors = vec![0.0; a.len() - left];
    for (x, r) in v.iter().zip(&a[at..]) {
        for (sum, y) in factors.iter_mut().zip(&r[left..]) {
            *sum += x * y;
        }
    }
    factors.iter_mut().for_each(|f| *f *= beta);
    for (x, r) in v.iter().zip(&mut a[at..]) {
        for (y, f) in r[left..].iter_mut().zip(&factors) {
            *y -= f * x;
        }
    }
    for r in &mut a[..end] {
        reflect(v, beta, &mut r[at..at + v.len()]);
    }
}

/// One double step of the QR method in the block from `lo` to `hi` (at least 3 rows).
fn francis(a: &mut [Vec<f64>], lo: usize, hi: usize, odd: bool) {
    // Sum and product of the two shifts: eigenvalues of the last 2 x 2 block.
    let (w, x, y, z) = (a[hi - 1][hi - 1], a[hi - 1][hi], a[hi][hi - 1], a[hi][hi]);
    let (sum, product) = if odd {
        // Other shifts against a cycle.
        let s = y.abs() + a[hi - 1][hi - 2].abs();
        (1.5 * s, s * s)
    } else {
        (w + z, w * z - x * y)
    };
    let (p, q) = (a[lo][lo], a[lo + 1][lo]);
    let mut v = vec![
        p * p + a[lo][lo + 1] * q - sum * p + product,
        q * (p + a[lo + 1][lo + 1] - sum),
        q * a[lo + 2][lo + 1],
    ];
    for k in lo..hi {
        let (_, beta) = reflector(&mut v);
        let left = if k > lo { k - 1 } else { lo };
        let end = (k + 4).min(hi + 1);
        both_sides(a, &v, beta, k, left, end);
        if k > lo {
            for r in &mut a[k + 1..(k + 3).min(hi + 1)] {
                r[k - 1] = 0.0;
            }
        }
        v = a[k + 1..(k + 4).min(hi + 1)].iter().map(|r| r[k]).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Same numbers in every run, from -1 to 1.
    fn numbers(seed: u64) -> impl FnMut() -> f64 {
        let mut r = crate::random::Random::new(seed);
        move || 2.0 * r.uniform() - 1.0
    }

    #[test]
    fn complex_numbers() {
        let (a, b) = (Complex::new(3.0, -4.0), Complex::new(1.0, 2.0));
        assert_eq!(a * b, Complex::new(11.0, 2.0));
        assert_eq!(a * b / b, a);
        assert_eq!((a - b) + b, a);
        assert_eq!((-a).conj().scale(2.0), Complex::new(-6.0, -8.0));
        assert_eq!(a.scale(1e200).abs() / 1e200, 5.0);
        assert_eq!(Complex::default().abs(), 0.0);
        assert!((a / Complex::default()).re.is_nan());
    }

    #[test]
    fn least_squares_with_many_rows() {
        // A polynomial with 4 coefficients and an error that no polynomial of this order takes:
        // the solution is where the error is orthogonal to every column.
        let mut next = numbers(1);
        let mut system = LeastSquares::new(4);
        let mut all = Vec::new();
        for k in 0..500 {
            let t = f64::from(k) / 250.0 - 1.0;
            let row = [1.0, t, t * t, t * t * t];
            let b = 1.0 - 2.0 * t + 0.5 * t * t * t + 0.1 * next();
            system.push(&row, b);
            all.push((row, b));
        }
        let x = system.solve(1e-13);
        for j in 0..4 {
            let dot = |(row, b): &([f64; 4], f64)| {
                let error: f64 = row.iter().zip(&x).map(|(a, x)| a * x).sum::<f64>() - b;
                error * row[j]
            };
            let sum: f64 = all.iter().map(dot).sum();
            assert!(sum.abs() < 1e-11, "{j}: {sum}");
        }
        assert!((x[1] + 2.0).abs() < 0.1);
    }

    #[test]
    fn least_squares_with_dependent_columns() {
        let mut system = LeastSquares::new(3);
        for k in 0..10 {
            let t = f64::from(k);
            // Third column = first + second, sizes far apart.
            system.push(&[1.0, t * 1e9, 1.0 + t * 1e9], 5.0 + 2.0 * t);
        }
        let x = system.clone().solve(1e-13);
        assert_eq!(x.iter().filter(|v| **v == 0.0).count(), 1, "{x:?}");
        for k in 0..10 {
            let t = f64::from(k);
            let y = x[0] + x[1] * t * 1e9 + x[2] * (1.0 + t * 1e9);
            assert!((y - 5.0 - 2.0 * t).abs() < 1e-7, "{y}");
        }
        assert_eq!(system.triangle().len(), 3);
        // Nothing known: nothing but zeros.
        assert_eq!(LeastSquares::new(2).solve(1e-13), [0.0, 0.0]);
    }

    #[test]
    fn nonnegative_and_shortest() {
        // Free solution (2, -1): the best with x >= 0 is on the edge.
        let columns = vec![vec![1.0, 0.0, 1.0], vec![0.0, 1.0, 1.0]];
        let x = nonnegative(&columns, &[2.0, -1.0, 1.0]);
        assert!((x[0] - 1.5).abs() < 1e-14 && x[1] == 0.0, "{x:?}");
        let x = nonnegative(&columns, &[2.0, 1.0, 3.0]);
        assert!((x[0] - 2.0).abs() < 1e-14 && (x[1] - 1.0).abs() < 1e-14);
        // y0 + y1 >= 2, y0 >= -5: (1, 1).
        let y = shortest(&[vec![1.0, 1.0], vec![1.0, 0.0]], &[2.0, -5.0]).expect("possible");
        assert!((y[0] - 1.0).abs() < 1e-12 && (y[1] - 1.0).abs() < 1e-12);
        let y = shortest(&[vec![1.0, 1.0], vec![1.0, 0.0]], &[2.0, 3e6]).expect("possible");
        assert!((y[0] - 3e6).abs() < 1e-5 && y[1].abs() < 1e-5, "{y:?}");
        // y0 >= 1 and y0 <= -1.
        assert_eq!(shortest(&[vec![1.0], vec![-1.0]], &[1.0, 1.0]), None);
        assert_eq!(shortest(&[], &[]), None);
    }

    /// Eigenvalues sorted by real, then imaginary part.
    fn sorted(rows: &[Vec<f64>]) -> Vec<Complex> {
        let mut z = eigenvalues(rows).expect("converges");
        z.sort_by(|a, b| a.re.total_cmp(&b.re).then(a.im.total_cmp(&b.im)));
        z
    }

    #[test]
    fn eigenvalues_of_known_matrices() {
        // Companion matrix of (x - 1)(x - 2)(x - 3)(x^2 + 4).
        let c = [-6.0, 11.0, -6.0]; // x^3 - 6 x^2 + 11 x - 6
        let p = [4.0 * c[2], 4.0 * c[1], c[2] + 4.0 * c[0], c[1] + 4.0, c[0]];
        let mut a = vec![vec![0.0; 5]; 5];
        for k in 0..5 {
            a[0][k] = -p[4 - k];
            if k > 0 {
                a[k][k - 1] = 1.0;
            }
        }
        let want = [(0.0, -2.0), (0.0, 2.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)];
        let z = eigenvalues(&a).expect("converges");
        for (re, im) in want {
            let near = |z: &&Complex| (**z - Complex::new(re, im)).abs() < 1e-12;
            assert_eq!(z.iter().filter(near).count(), 1, "{re} {im}: {z:?}");
        }
        // A cycle needs the other shifts.
        let cycle = vec![
            vec![0.0, 0.0, 1.0],
            vec![1.0, 0.0, 0.0],
            vec![0.0, 1.0, 0.0],
        ];
        for z in sorted(&cycle) {
            assert!((z * z * z - Complex::new(1.0, 0.0)).abs() < 1e-13);
        }
        assert_eq!(eigenvalues(&[]), Some(Vec::new()));
        assert_eq!(eigenvalues(&[vec![f64::NAN]]), None);
    }

    #[test]
    fn eigenvalues_survive_a_change_of_the_basis() {
        // Blocks of known poles over 9 decades, then A = Q D Q with a reflection Q, or a rank one
        // change as in vector fitting.
        let n = 12;
        let mut a = vec![vec![0.0; n]; n];
        let mut want = Vec::new();
        let mut size = 1.0;
        for k in (0..n).step_by(2) {
            let (re, im) = (-0.1 * size, size);
            (a[k][k], a[k][k + 1], a[k + 1][k], a[k + 1][k + 1]) = (re, im, -im, re);
            want.extend([Complex::new(re, im), Complex::new(re, -im)]);
            size *= 50.0;
        }
        let mut next = numbers(7);
        let mut v: Vec<f64> = (0..n).map(|_| next()).collect();
        let (_, beta) = reflector(&mut v);
        both_sides(&mut a, &v, beta, 0, 0, n);
        let largest = size / 50.0;
        for z in eigenvalues(&a).expect("converges") {
            let off = want.iter().map(|w| (*w - z).abs()).fold(1e300, f64::min);
            assert!(off < 1e-13 * largest, "{z:?} {off}");
        }
        // Random matrices: sum and sum of squares are the traces of A and A^2.
        for seed in 0..50 {
            let mut next = numbers(seed);
            let n = 3 + (seed as usize) % 20;
            let a: Vec<Vec<f64>> = (0..n).map(|_| (0..n).map(|_| next()).collect()).collect();
            let z = eigenvalues(&a).expect("converges");
            assert_eq!(z.len(), n);
            let sum = z.iter().fold(Complex::default(), |s, z| s + *z);
            let squares = z.iter().fold(Complex::default(), |s, z| s + *z * *z);
            let trace: f64 = (0..n).map(|k| a[k][k]).sum();
            let of = |i: usize| (0..n).map(|k| a[i][k] * a[k][i]).sum::<f64>();
            let trace2: f64 = (0..n).map(of).sum();
            assert!((sum - Complex::new(trace, 0.0)).abs() < 1e-11, "{seed}");
            assert!(
                (squares - Complex::new(trace2, 0.0)).abs() < 1e-11,
                "{seed}"
            );
        }
    }
}
