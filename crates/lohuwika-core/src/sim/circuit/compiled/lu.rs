// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Symbolic LU of one netlist: a fixed pivot order and the list of operations, each in the
//! earliest program it can run in.
//!
//! A matrix entry is a sum of `coefficient * symbol`. A symbol is constant, fixed for one step
//! size and switch state, fixed for one step, or new in every Newton iteration.

use super::super::basis::Basis;
use super::super::leakage::Group;
use super::code::{Finish, Slot, Stmt};
use std::collections::BTreeMap;

/// When a value is known. The index of the program that computes it.
pub(super) type Level = usize;
pub(super) const CONST: Level = 0;
/// Step size or a switch changed.
pub(super) const PREP: Level = 1;
/// New time step.
pub(super) const STEP: Level = 2;
/// New Newton iteration.
pub(super) const ITER: Level = 3;

/// Numeric samples per entry that a pivot must hold in.
pub(super) const SAMPLES: usize = 6;

/// A sum of `coefficient * symbol`.
pub(super) type Terms = BTreeMap<Slot, f64>;

/// Matrix and right-hand side as sums of symbols.
#[derive(Default)]
pub(super) struct Stamps {
    pub a: BTreeMap<(usize, usize), Terms>,
    pub b: BTreeMap<usize, Terms>,
    /// Other unknowns for the nodes (LoHuWiKa#325); unknowns above `nodes` are currents.
    pub basis: Option<Basis>,
    pub nodes: usize,
}

impl Stamps {
    /// Add to entry (`r`, `c`); 0 is ground, others are unknown + 1.
    pub(super) fn mat(&mut self, r: usize, c: usize, s: Slot, v: f64) {
        if self.basis.is_none() {
            return self.put(r, c, s, v);
        }
        for r in self.unknowns(r) {
            for c in self.unknowns(c) {
                self.put(r, c, s, v);
            }
        }
    }
    /// The unknowns (+ 1) whose sum is the voltage of node `k`, or the current `k`.
    fn unknowns(&self, k: usize) -> Vec<usize> {
        match &self.basis {
            Some(basis) if k <= self.nodes => basis.path(k).map(|u| u + 1).collect(),
            _ => vec![k],
        }
    }
    /// The unknowns (+ 1) of the voltage from `p` to `m` with their signs, and nothing that cancels.
    fn difference(&self, p: usize, m: usize) -> Vec<(usize, f64)> {
        match &self.basis {
            Some(basis) => (basis.difference(p, m).into_iter())
                .map(|(u, sign)| (u + 1, sign))
                .collect(),
            None => vec![(p, 1.0), (m, -1.0)],
        }
    }
    fn put(&mut self, r: usize, c: usize, s: Slot, v: f64) {
        if r > 0 && c > 0 {
            let terms = self.a.entry((r - 1, c - 1)).or_default();
            *terms.entry(s).or_insert(0.0) += v;
        }
    }
    pub(super) fn conduct(&mut self, p: usize, m: usize, s: Slot, v: f64) {
        let ends = self.difference(p, m);
        for &(r, x) in &ends {
            for &(c, y) in &ends {
                self.put(r, c, s, x * y * v);
            }
        }
    }
    pub(super) fn rhs(&mut self, r: usize, s: Slot, v: f64) {
        if r > 0 {
            let terms = self.b.entry(r - 1).or_default();
            *terms.entry(s).or_insert(0.0) += v;
        }
    }
    pub(super) fn inject(&mut self, p: usize, m: usize, s: Slot, v: f64) {
        for (r, sign) in self.difference(p, m) {
            self.rhs(r, s, sign * v);
        }
    }
    /// Terms of the sum of all entries between the nodes of `g`, without the helper conductance of
    /// the operating point.
    pub(super) fn sum_inside(&self, g: &Group) -> Terms {
        let mut out = Terms::new();
        for (_, terms) in (g.nodes.iter())
            .flat_map(|&k| self.a.range((k - 1, 0)..(k - 1, self.nodes)))
            .filter(|(&(_, c), _)| g.inside[c + 1])
        {
            for (&s, &v) in terms.iter().filter(|t| *t.0 != super::GOP) {
                *out.entry(s).or_insert(0.0) += v;
            }
        }
        out
    }
    pub(super) fn branch(&mut self, a: usize, b: usize, br: usize) {
        for (n, v) in self.difference(a, b) {
            self.put(n, br, 0, v);
            self.put(br, n, 0, v);
        }
    }
}

#[derive(Clone)]
struct Entry {
    col: usize,
    v: [f64; SAMPLES],
    newton: bool,
}

/// Pivots in elimination order with the filled pattern.
#[derive(PartialEq)]
pub(super) struct Order {
    row: Vec<usize>,
    col: Vec<usize>,
    /// Per step: rows of the L column, columns of the U row (without the pivot).
    lower: Vec<Vec<usize>>,
    upper: Vec<Vec<usize>>,
}

/// Markowitz order with threshold pivoting on all samples. `weight`: extra cost of
/// eliminating a Newton entry early (large: linear part first). `None`: singular.
pub(super) fn order(
    st: &Stamps,
    n: usize,
    sample: &dyn Fn(Slot) -> [f64; SAMPLES],
    newton: &dyn Fn(Slot) -> bool,
    weight: usize,
) -> Option<Order> {
    let mut rows: Vec<Vec<Entry>> = vec![Vec::new(); n];
    let mut cols: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (&(r, c), terms) in &st.a {
        let mut v = [0.0; SAMPLES];
        for (&s, &coef) in terms {
            for (v, x) in v.iter_mut().zip(sample(s)) {
                *v += coef * x;
            }
        }
        rows[r].push(Entry {
            col: c,
            v,
            newton: terms.keys().any(|&s| newton(s)),
        });
        cols[c].push(r);
    }
    let mut out = Order {
        row: Vec::with_capacity(n),
        col: Vec::with_capacity(n),
        lower: Vec::with_capacity(n),
        upper: Vec::with_capacity(n),
    };
    let mut alive = vec![true; n];
    let mut live_rows: Vec<usize> = (0..n).collect();
    // Largest value per column and sample; `None` after a change.
    let mut top: Vec<Option<[f64; SAMPLES]>> = vec![None; n];
    let mut place = vec![usize::MAX; n];
    for _ in 0..n {
        let mut best: Option<(usize, usize, usize)> = None;
        for tau in [1e-2, 1e-5, 1e-9, 0.0] {
            for &r in &live_rows {
                let len = rows[r].len();
                for e in &rows[r] {
                    // Twice the Markowitz count, so that a tie prefers the diagonal.
                    let cost = 2
                        * ((len - 1) * (cols[e.col].len() - 1) + usize::from(e.newton) * weight)
                        + usize::from(r != e.col);
                    if best.is_some_and(|b| cost >= b.0) {
                        continue;
                    }
                    let max = *top[e.col].get_or_insert_with(|| {
                        let mut max = [0.0_f64; SAMPLES];
                        for &i in &cols[e.col] {
                            if let Some(x) = rows[i].iter().find(|x| x.col == e.col) {
                                for (m, v) in max.iter_mut().zip(x.v) {
                                    *m = m.max(v.abs());
                                }
                            }
                        }
                        max
                    });
                    let good = |(v, m): (&f64, f64)| v.abs() > 0.0 && v.abs() >= tau * m;
                    if e.v.iter().zip(max).all(good) {
                        best = Some((cost, r, e.col));
                    }
                }
            }
            if best.is_some() {
                break;
            }
        }
        let (_, pr, pc) = best?;
        let pivot_row = std::mem::take(&mut rows[pr]);
        alive[pr] = false;
        live_rows.retain(|&r| r != pr);
        for e in &pivot_row {
            cols[e.col].retain(|&r| r != pr);
            top[e.col] = None;
        }
        let p = pivot_row.iter().find(|e| e.col == pc)?.clone();
        let lower = std::mem::take(&mut cols[pc]);
        for &r in &lower {
            let at = rows[r].iter().position(|e| e.col == pc)?;
            let l = rows[r].swap_remove(at);
            for (i, e) in rows[r].iter().enumerate() {
                place[e.col] = i;
            }
            for u in pivot_row.iter().filter(|u| u.col != pc) {
                let i = if place[u.col] == usize::MAX {
                    rows[r].push(Entry {
                        col: u.col,
                        v: [0.0; SAMPLES],
                        newton: false,
                    });
                    cols[u.col].push(r);
                    place[u.col] = rows[r].len() - 1;
                    rows[r].len() - 1
                } else {
                    place[u.col]
                };
                let e = &mut rows[r][i];
                for k in 0..SAMPLES {
                    e.v[k] -= l.v[k] / p.v[k] * u.v[k];
                }
                e.newton |= l.newton | u.newton | p.newton;
            }
            for e in &rows[r] {
                place[e.col] = usize::MAX;
            }
        }
        out.row.push(pr);
        out.col.push(pc);
        out.lower.push(lower);
        let upper = pivot_row.iter().map(|e| e.col).filter(|&c| c != pc);
        out.upper.push(upper.collect());
    }
    Some(out)
}

/// The four programs and their memory.
pub(super) struct Plan {
    pub code: [Vec<Stmt>; 4],
    /// Start values of the memory; symbols and results are 0.
    pub memory: Vec<f64>,
}

impl Plan {
    /// Multiplications per Newton iteration, step and change of the step size.
    pub(super) fn ops(&self, level: Level) -> usize {
        let s = self.code[level].iter();
        s.map(|s| s.lin.len() + s.prod.len() + 1).sum()
    }
}

/// Slots for numbers and results behind the symbols.
struct Memory {
    value: Vec<f64>,
    /// Equal numbers get one place.
    share: bool,
    numbers: BTreeMap<u64, Slot>,
}

impl Memory {
    fn new_slot(&mut self) -> Slot {
        self.value.push(0.0);
        self.value.len() as Slot - 1
    }
    fn number(&mut self, v: f64) -> Slot {
        if v == 1.0 {
            return 0;
        }
        if !self.share {
            self.value.push(v);
            return self.value.len() as Slot - 1;
        }
        let value = &mut self.value;
        *self.numbers.entry(v.to_bits()).or_insert_with(|| {
            value.push(v);
            value.len() as Slot - 1
        })
    }
}

/// A sum under construction: summands with the level they are known at.
#[derive(Default, Clone)]
struct Sum {
    lin: Vec<(Level, Slot, Slot)>,
    prod: Vec<(Level, Slot, Slot)>,
}

impl Sum {
    /// Write the sum: one statement per level that has summands, the last one to `dst` (or a
    /// new slot) with `finish`. `None`: the sum is empty.
    fn emit(
        self,
        code: &mut [Vec<Stmt>; 4],
        mem: &mut Memory,
        finish: Finish,
        finish_level: Level,
        dst: Option<Slot>,
    ) -> Option<(Slot, Level)> {
        let last = (self.lin.iter().chain(&self.prod)).map(|s| s.0).max()?;
        let mut so_far: Option<Slot> = None;
        let target = last.max(finish_level);
        for (level, code) in code.iter_mut().enumerate().take(target + 1) {
            let pick = |v: &[(Level, Slot, Slot)]| -> Vec<(Slot, Slot)> {
                let at = v.iter().filter(|s| s.0 == level);
                at.map(|s| (s.1, s.2)).collect()
            };
            let (mut lin, prod) = (pick(&self.lin), pick(&self.prod));
            let end = level == target;
            if lin.is_empty() && prod.is_empty() && !end {
                continue;
            }
            // A single plain symbol needs no copy.
            if !end && so_far.is_none() && prod.is_empty() && lin.len() == 1 && lin[0].0 == 0 {
                so_far = Some(lin[0].1);
                continue;
            }
            if let Some(s) = so_far {
                lin.insert(0, (0, s));
            }
            let to = if end { dst } else { None };
            let to = to.unwrap_or_else(|| mem.new_slot());
            code.push(Stmt {
                dst: to,
                finish: if end { finish } else { Finish::Plain },
                lin,
                prod,
            });
            so_far = Some(to);
        }
        so_far.map(|s| (s, target))
    }
}

/// Plan factorization and solution for `ord`. `memory` holds the symbols, `level` tells when
/// each is known, `x` is the slot of unknown 0. With `newton` the solution is computed in every
/// iteration, else once per step. Without `share` every number has a place of its own, in the
/// order of the entries, so that a run with other values can fill them in ([`super::reuse`]).
pub(super) fn plan(
    st: &Stamps,
    ord: &Order,
    memory: Vec<f64>,
    level: &dyn Fn(Slot) -> Level,
    x: Slot,
    newton: bool,
    share: bool,
) -> Plan {
    let n = ord.row.len();
    let mut mem = Memory {
        value: memory,
        share,
        numbers: BTreeMap::new(),
    };
    let mut code: [Vec<Stmt>; 4] = Default::default();
    let sum = |terms: &Terms, mem: &mut Memory| Sum {
        lin: (terms.iter().filter(|t| *t.1 != 0.0))
            .map(|(&s, &c)| (level(s), mem.number(c), s))
            .collect(),
        prod: Vec::new(),
    };
    let mut rows: Vec<Vec<(usize, Sum)>> = vec![Vec::new(); n];
    for (&(r, c), terms) in &st.a {
        let s = sum(terms, &mut mem);
        rows[r].push((c, s));
    }
    let mut rhs: Vec<Sum> = vec![Sum::default(); n];
    for (&r, terms) in &st.b {
        rhs[r] = sum(terms, &mut mem);
    }
    let mut pivots = Vec::with_capacity(n);
    let mut known: Vec<Vec<(usize, Slot, Level)>> = Vec::with_capacity(n);
    let mut y: Vec<Option<(Slot, Level)>> = Vec::with_capacity(n);
    let mut place = vec![usize::MAX; n];
    for k in 0..n {
        let (pr, pc) = (ord.row[k], ord.col[k]);
        let mut own = std::mem::take(&mut rows[pr]);
        let at = own.iter().position(|e| e.0 == pc);
        let pivot = at.map(|i| own.swap_remove(i).1).unwrap_or_default();
        let plain = Finish::Plain;
        // An entry that cancels to nothing leaves the pivot at 1 / 0: reported as bad.
        let (p, pl) = pivot
            .emit(&mut code, &mut mem, Finish::Recip, CONST, None)
            .unwrap_or_else(|| {
                mem.value.push(f64::INFINITY);
                (mem.value.len() as Slot - 1, CONST)
            });
        pivots.push(p);
        let upper: Vec<(usize, Slot, Level)> = own
            .into_iter()
            .filter_map(|(c, s)| {
                let (slot, l) = s.emit(&mut code, &mut mem, plain, CONST, None)?;
                Some((c, slot, l))
            })
            .collect();
        let yk = std::mem::take(&mut rhs[pr]).emit(&mut code, &mut mem, plain, CONST, None);
        for &r in &ord.lower[k] {
            let Some(at) = rows[r].iter().position(|e| e.0 == pc) else {
                continue;
            };
            let l = rows[r].swap_remove(at).1;
            let Some((l, ll)) = l.emit(&mut code, &mut mem, Finish::Times(p), pl, None) else {
                continue;
            };
            for (i, e) in rows[r].iter().enumerate() {
                place[e.0] = i;
            }
            for &(c, u, ul) in &upper {
                if place[c] == usize::MAX {
                    place[c] = rows[r].len();
                    rows[r].push((c, Sum::default()));
                }
                rows[r][place[c]].1.prod.push((ll.max(ul), l, u));
            }
            for e in &rows[r] {
                place[e.0] = usize::MAX;
            }
            if let Some((v, vl)) = yk {
                rhs[r].prod.push((ll.max(vl), l, v));
            }
        }
        y.push(yk);
        known.push(upper);
    }
    // Back substitution, all of it in one program: the solution is read as a whole.
    let target = if newton { ITER } else { STEP };
    for k in (0..n).rev() {
        code[target].push(Stmt {
            dst: x + ord.col[k] as Slot,
            finish: Finish::Times(pivots[k]),
            lin: y[k].iter().map(|v| (0, v.0)).collect(),
            prod: known[k].iter().map(|u| (u.1, x + u.0 as Slot)).collect(),
        });
    }
    Plan {
        code,
        memory: mem.value,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Stamps with the value of slot `k + 1` at entry `k` of `at`.
    fn stamps(at: &[(usize, usize)]) -> Stamps {
        let mut st = Stamps::default();
        for (k, &(r, c)) in at.iter().enumerate() {
            st.mat(r + 1, c + 1, k as Slot + 1, 1.0);
        }
        st
    }

    fn pivots(
        st: &Stamps,
        value: impl Fn(Slot) -> f64,
        newton: Slot,
    ) -> Option<Vec<(usize, usize)>> {
        let sample = |s| [value(s); SAMPLES];
        let o = order(st, 2, &sample, &|s| s == newton, 1000)?;
        Some(o.row.into_iter().zip(o.col).collect())
    }

    #[test]
    fn a_conductance_stamps_both_nodes_and_skips_ground() {
        let mut st = Stamps::default();
        st.conduct(1, 2, 7, 2.0);
        let got: Vec<_> = st.a.iter().map(|(&at, t)| (at, t[&7])).collect();
        assert_eq!(
            got,
            [((0, 0), 2.0), ((0, 1), -2.0), ((1, 0), -2.0), ((1, 1), 2.0)]
        );
        let mut st = Stamps::default();
        st.conduct(1, 0, 7, 2.0);
        st.inject(0, 1, 8, 3.0);
        assert_eq!(st.a.keys().collect::<Vec<_>>(), [&(0, 0)]);
        assert_eq!(st.b[&0][&8], -3.0);
        assert_eq!(st.b.len(), 1);
    }

    #[test]
    fn a_zero_diagonal_is_ordered_across() {
        let st = stamps(&[(0, 1), (1, 0)]);
        assert_eq!(pivots(&st, |_| 1.0, 0), Some(vec![(0, 1), (1, 0)]));
    }

    #[test]
    fn a_tie_in_fill_prefers_the_diagonal() {
        let st = stamps(&[(0, 0), (0, 1), (1, 0), (1, 1)]);
        // (0, 0) is below the pivot threshold (1e-3 < 1e-2 of its column), so (0, 1) is seen
        // before (1, 1). All entries have the same fill: the diagonal one wins.
        let value = |s| if s == 1 { 1e-3 } else { 1.0 };
        assert_eq!(pivots(&st, value, 0), Some(vec![(1, 1), (0, 0)]));
    }

    #[test]
    fn a_newton_entry_is_eliminated_after_the_linear_one() {
        let st = stamps(&[(0, 0), (1, 1)]);
        assert_eq!(pivots(&st, |_| 1.0, 0), Some(vec![(0, 0), (1, 1)]));
        assert_eq!(pivots(&st, |_| 1.0, 1), Some(vec![(1, 1), (0, 0)]));
    }

    #[test]
    fn a_singular_matrix_has_no_order() {
        // All ones: the second pivot cancels to 0. Then an empty column.
        let st = stamps(&[(0, 0), (0, 1), (1, 0), (1, 1)]);
        assert_eq!(pivots(&st, |_| 1.0, 0), None);
        assert_eq!(pivots(&stamps(&[(0, 0), (1, 0)]), |_| 1.0, 0), None);
    }

    #[test]
    fn equal_numbers_share_a_slot_only_when_asked() {
        let mut mem = Memory {
            value: vec![1.0],
            share: true,
            numbers: BTreeMap::new(),
        };
        // 1 is always slot 0.
        assert_eq!(mem.number(1.0), 0);
        assert_eq!((mem.number(2.5), mem.number(2.5)), (1, 1));
        mem.share = false;
        assert_eq!((mem.number(2.5), mem.number(2.5)), (2, 3));
        assert_eq!(mem.value, [1.0, 2.5, 2.5, 2.5]);
    }
}
