// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Other unknowns for circuits where a small resistor hides a leakage (LoHuWiKa#281).

use super::transient::Matrix;
use super::{Circuit, Device, Kind};

/// Unknowns of the nodes for a circuit with small resistors (LoHuWiKa#281): the voltage across a
/// resistor to the node before it, not the voltage to ground.
///
/// A blocked diode with `rs=10m` puts `100 S + 1e-12 S` on the diagonal of its inner node. The last
/// bit of 100 S is 1.4e-14 S, so 1 % of the leakage is lost before the matrix is solved, and with it
/// volts at nodes that only leakage holds. No solver gets that back. With the voltage across the
/// resistor as unknown, 100 S and 1e-12 S meet in no equation of the outer nodes: the equation of a
/// node is the sum of the currents of all nodes behind its resistors, and their currents cancel
/// before they are rounded. The equations are the same, only their sums and unknowns differ.
#[derive(Clone, Debug)]
pub(super) struct Basis {
    /// Per node: the node before it, itself at a root. Ground is always a root.
    before: Vec<usize>,
    /// Per node: resistors up to its root.
    depth: Vec<usize>,
    /// All nodes, every node after the one before it.
    order: Vec<usize>,
}

impl Basis {
    /// The largest conductances that join all nodes without a loop; `None` if that changes no
    /// unknown (no resistor between two nodes off ground).
    pub(super) fn of(c: &Circuit) -> Option<Self> {
        let nodes = c.names.len();
        let mut resistors: Vec<&Device> = c
            .devices
            .iter()
            .filter(|d| d.kind() == Kind::R && d.a != d.b)
            .collect();
        resistors.sort_by(|x, y| x.v.total_cmp(&y.v));
        let mut group: Vec<usize> = (0..nodes).collect();
        let mut joined = vec![Vec::new(); nodes];
        for d in resistors {
            let (keep, drop) = (group[d.a], group[d.b]);
            if keep != drop {
                group
                    .iter_mut()
                    .filter(|g| **g == drop)
                    .for_each(|g| *g = keep);
                joined[d.a].push(d.b);
                joined[d.b].push(d.a);
            }
        }
        let mut basis = Self {
            before: (0..nodes).collect(),
            depth: vec![0; nodes],
            order: Vec::with_capacity(nodes),
        };
        let mut seen = vec![false; nodes];
        for root in 0..nodes {
            if seen[root] {
                continue;
            }
            seen[root] = true;
            let mut next = basis.order.len();
            basis.order.push(root);
            while let Some(&k) = basis.order.get(next) {
                next += 1;
                for &j in joined[k].iter().filter(|&&j| !seen[j]) {
                    basis.before[j] = k;
                    basis.depth[j] = basis.depth[k] + 1;
                    basis.order.push(j);
                }
                joined[k].iter().for_each(|&j| seen[j] = true);
            }
        }
        let changed = (0..nodes).any(|k| basis.before[k] != k && basis.before[k] != 0);
        changed.then_some(basis)
    }

    /// Unknowns whose sum is the voltage of node `k`.
    pub(super) fn path(&self, mut k: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::from_fn(move || {
            let here = k;
            k = if self.before[k] == k {
                0
            } else {
                self.before[k]
            };
            here.checked_sub(1)
        })
    }

    /// Unknowns and signs of the voltage from node `p` to node `m`, without those that cancel.
    pub(super) fn difference(&self, mut p: usize, mut m: usize) -> Vec<(usize, f64)> {
        let mut out = Vec::new();
        while p != m {
            let (deep, sign) = if self.depth[p] >= self.depth[m] {
                (&mut p, 1.0)
            } else {
                (&mut m, -1.0)
            };
            let k = *deep;
            if k > 0 {
                out.push((k - 1, sign));
            }
            if self.before[k] != k {
                *deep = self.before[k];
            } else if k > 0 {
                *deep = 0;
            } else {
                // `p` is ground: go on with `m`.
                out.extend(self.path(m).map(|j| (j, -1.0)));
                break;
            }
        }
        out
    }

    /// Coefficient `val` in the row of the unknown `r` and the column of the voltage or current `c`.
    fn mat_row(&self, a: &mut Matrix, r: usize, c: isize, val: f64) {
        let nodes = self.before.len() - 1;
        let n = a.n;
        match usize::try_from(c) {
            Ok(c) if c < nodes => self.path(c + 1).for_each(|c| a.add(r * n + c, val)),
            Ok(c) => a.add(r * n + c, val),
            Err(_) => {}
        }
    }

    /// Coefficient `val` in the equation `r` and the column of the voltage or current `c`.
    #[cold]
    pub(super) fn mat(&self, a: &mut Matrix, r: isize, c: isize, val: f64) {
        let nodes = self.before.len() - 1;
        match usize::try_from(r) {
            Ok(r) if r < nodes => {
                for r in self.path(r + 1) {
                    self.mat_row(a, r, c, val);
                }
            }
            Ok(r) => self.mat_row(a, r, c, val),
            Err(_) => {}
        }
    }

    /// Current `current` into node `p` from node `m`.
    #[cold]
    pub(super) fn inject(&self, rhs: &mut [f64], p: usize, m: usize, current: f64) {
        for (k, sign) in self.difference(p, m) {
            rhs[k] += sign * current;
        }
    }

    /// Current `g` times the voltage or current `c` from node `p` to node `m`.
    #[cold]
    pub(super) fn transfer(&self, a: &mut Matrix, p: usize, m: usize, c: isize, g: f64) {
        for (r, sign) in self.difference(p, m) {
            self.mat_row(a, r, c, sign * g);
        }
    }

    /// Conductance `g` between two nodes.
    #[cold]
    pub(super) fn conduct(&self, a: &mut Matrix, p: usize, m: usize, g: f64) {
        let ends = self.difference(p, m);
        for &(r, x) in &ends {
            for &(c, y) in &ends {
                a.add(r * a.n + c, x * y * g);
            }
        }
    }

    /// Node voltages from the unknowns, in place.
    pub(super) fn to_nodes(&self, x: &mut [f64]) {
        for &k in &self.order {
            let j = self.before[k];
            if j != k && j > 0 {
                x[k - 1] += x[j - 1];
            }
        }
    }

    /// Unknowns from the node voltages, in place.
    pub(super) fn of_nodes(&self, x: &mut [f64]) {
        for &k in self.order.iter().rev() {
            let j = self.before[k];
            if j != k && j > 0 {
                x[k - 1] -= x[j - 1];
            }
        }
    }

    /// Bytes held on the heap.
    pub(super) fn heap_bytes(&self) -> usize {
        (self.before.len() + self.depth.len() + self.order.len()) * std::mem::size_of::<usize>()
    }
}

#[cfg(test)]
mod tests {
    use super::super::transient::Matrix;
    use super::super::Circuit;
    use super::Basis;
    use crate::sim::linear_solver::{LinearBackend, LinearSolver};

    /// Node voltages for the conductances `(p, m, siemens)` and the current `amps` into node 1.
    fn solve(
        basis: Option<&Basis>,
        nodes: usize,
        parts: &[(usize, usize, f64)],
        amps: f64,
    ) -> Vec<f64> {
        let ground = Basis {
            before: (0..=nodes).collect(),
            depth: vec![0; nodes + 1],
            order: (0..=nodes).collect(),
        };
        let basis = basis.unwrap_or(&ground);
        let mut a = Matrix::new(nodes, (0..nodes * nodes).collect());
        for &(p, m, g) in parts {
            basis.conduct(&mut a, p, m, g);
        }
        let mut x = vec![0.0; nodes];
        basis.inject(&mut x, 1, 0, amps);
        let mut lu = LinearSolver::new();
        lu.factor(
            &a.value,
            nodes,
            &vec![true; nodes * nodes],
            LinearBackend::Dense,
        )
        .expect("factor");
        lu.solve_in_place(&mut x).expect("solve");
        basis.to_nodes(&mut x);
        x
    }

    /// Resistors between nodes `n<k>`, node 0 is ground.
    fn circuit(resistors: &[(usize, usize, f64)]) -> Circuit {
        let name = |k: usize| if k == 0 { "0".into() } else { format!("n{k}") };
        let mut c = Circuit::new();
        for &(p, m, ohms) in resistors {
            c.resistor(&name(p), &name(m), ohms).expect("resistor");
        }
        c
    }

    /// 200 V, 1e-12 S to node 2, 10 mOhm to node 3, 3e-12 S to ground: 50 V by hand.
    #[test]
    fn leakage_behind_a_small_resistor_keeps_its_value() {
        let parts = [(1, 0, 1.0), (1, 2, 1e-12), (2, 3, 100.0), (3, 0, 3e-12)];
        // Nodes in the order of the names; only the 10 mOhm join two of them.
        let mut c = circuit(&[(1, 0, 1.0)]);
        c.resistor("n2", "n3", 0.01).expect("resistor");
        let basis = Basis::of(&c).expect("basis");
        let x = solve(Some(&basis), 3, &parts, 200.0);
        assert!((x[1] - 50.0).abs() < 1e-9, "{x:?}");
        assert!((x[2] - 50.0).abs() < 1e-9, "{x:?}");
        // Negative: with node voltages as unknowns the last bit of 100 S spoils the leakage.
        let x = solve(None, 3, &parts, 200.0);
        assert!((x[1] - 50.0).abs() > 0.01, "{x:?}");
    }

    #[test]
    fn both_kinds_of_unknowns_give_the_same_voltages() {
        let ohms = [
            (1, 2, 2.0),
            (2, 3, 5.0),
            (3, 0, 10.0),
            (4, 2, 1.0),
            (4, 5, 4.0),
            (5, 0, 8.0),
            (1, 5, 3.0),
        ];
        let basis = Basis::of(&circuit(&ohms)).expect("basis");
        let parts = ohms.map(|(p, m, r)| (p, m, 1.0 / r));
        let (x, y) = (
            solve(Some(&basis), 5, &parts, 2.0),
            solve(None, 5, &parts, 2.0),
        );
        for (a, b) in x.iter().zip(&y) {
            assert!((a - b).abs() < 1e-12, "{x:?} {y:?}");
        }
        let mut back = x.clone();
        basis.of_nodes(&mut back);
        basis.to_nodes(&mut back);
        for (a, b) in x.iter().zip(&back) {
            assert!((a - b).abs() < 1e-12, "{x:?} {back:?}");
        }
    }

    /// Entries of a source or a controlled current: row and column of nodes, and branch unknowns.
    #[test]
    fn mat_equals_the_transformed_matrix() {
        let basis = Basis::of(&circuit(&[(1, 0, 4.0), (1, 2, 1.0), (2, 3, 1.0)])).expect("basis");
        // One branch unknown (3) after the three nodes.
        for (r, c) in [(1, 2), (2, 0), (2, 3), (3, 1), (3, 3)] {
            let mut a = Matrix::new(4, (0..16).collect());
            basis.mat(&mut a, r, c, 7.0);
            for k in 0..4_usize {
                // Voltages for the unknown `k` = 1, and the row sums that belong to it.
                let mut unit = vec![0.0; 4];
                unit[k] = 1.0;
                basis.to_nodes(&mut unit);
                for j in 0..4_usize {
                    let mut other = vec![0.0; 4];
                    other[j] = 1.0;
                    basis.to_nodes(&mut other);
                    let want = 7.0 * unit[r as usize] * other[c as usize];
                    assert_eq!(a.value[k * 4 + j], want, "({r}, {c}) at ({k}, {j})");
                }
            }
        }
    }

    /// Negative: resistors to ground, or none, change no unknown.
    #[test]
    fn no_basis_without_a_resistor_between_nodes() {
        assert!(Basis::of(&circuit(&[(1, 0, 1.0), (2, 0, 0.01)])).is_none());
        assert!(Basis::of(&Circuit::new()).is_none());
    }
}
