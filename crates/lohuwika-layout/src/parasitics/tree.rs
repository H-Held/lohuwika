// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! A tree of resistances between the terminals of a net, from the resistance between each two of
//! them (LoHuWiKa#360).
//!
//! In copper without loops these resistances add up along the ways of a tree. Neighbour joining
//! (Saitou and Nei, 1987) finds that tree and its branches from the resistances alone; it
//! needs no search for junctions in the drawing. With loops the result is the nearest tree of its
//! kind, and [`Tree::error`] says how far it is off.

/// Part of the largest resistance below which a branch is no branch: the current spreads at a
/// junction, and a pad in the middle of a track has no branch of its own.
const NONE: f64 = 1e-3;

/// Between two nodes; the nodes 0 to n - 1 are the terminals, the others junctions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Edge {
    pub a: usize,
    pub b: usize,
    pub ohms: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tree {
    pub terminals: usize,
    pub nodes: usize,
    pub edges: Vec<Edge>,
}

impl Tree {
    /// The tree for the resistances `d` between `n` terminals (`d[i * n + j]`, symmetric).
    pub fn new(n: usize, d: &[f64]) -> Self {
        let mut size = n;
        let mut edges = Vec::new();
        let mut active: Vec<usize> = (0..n).collect();
        // Rows of the nodes in `active`, in their order.
        let mut far: Vec<Vec<f64>> = d.chunks(n.max(1)).map(<[f64]>::to_vec).collect();
        while active.len() > 2 {
            let r = active.len();
            let sums: Vec<f64> = far.iter().map(|row| row.iter().sum()).collect();
            let (mut best, mut at) = (f64::INFINITY, (0, 1));
            for i in 0..r {
                for j in i + 1..r {
                    let q = (r - 2) as f64 * far[i][j] - sums[i] - sums[j];
                    if q < best {
                        (best, at) = (q, (i, j));
                    }
                }
            }
            let (i, j) = at;
            let whole = far[i][j];
            let first =
                (whole / 2.0 + (sums[i] - sums[j]) / (2.0 * (r - 2) as f64)).clamp(0.0, whole);
            let new: Vec<f64> = (0..r)
                .map(|k| ((far[i][k] + far[j][k] - whole) / 2.0).max(0.0))
                .collect();
            for (k, ohms) in [(i, first), (j, whole - first)] {
                edges.push(Edge {
                    a: active[k],
                    b: size,
                    ohms,
                });
            }
            for (row, x) in far.iter_mut().zip(&new) {
                row.push(*x);
            }
            far.push(new.into_iter().chain([0.0]).collect());
            active.push(size);
            size += 1;
            for k in [j, i] {
                active.remove(k);
                far.remove(k);
                for row in &mut far {
                    row.remove(k);
                }
            }
        }
        if let [a, b] = active[..] {
            edges.push(Edge {
                a,
                b,
                ohms: far[0][1],
            });
        }
        let largest = d.iter().copied().fold(0.0, f64::max);
        Self {
            terminals: n,
            nodes: size,
            edges,
        }
        .joined(NONE * largest)
        .direct(NONE * largest, d)
    }

    /// Between two terminals the branches up to `limit` get their resistance in `d`: a joined junction may have
    /// taken it (LoHuWiKa#408).
    fn direct(mut self, limit: f64, d: &[f64]) -> Self {
        let n = self.terminals;
        for e in &mut self.edges {
            if e.ohms <= limit && e.a.max(e.b) < n {
                e.ohms = d[e.a * n + e.b];
            }
        }
        self
    }

    /// Without the branches up to `limit`; terminals stay apart.
    fn joined(self, limit: f64) -> Self {
        let mut name: Vec<usize> = (0..self.nodes).collect();
        let mut kept = vec![true; self.edges.len()];
        // The shortest ones first: a junction belongs to its nearest terminal (LoHuWiKa#408).
        let mut order: Vec<usize> = (0..self.edges.len()).collect();
        order.sort_by(|a, b| self.edges[*a].ohms.total_cmp(&self.edges[*b].ohms));
        for i in order {
            let e = self.edges[i];
            let (a, b) = (name[e.a], name[e.b]);
            // The lower number stays: a terminal, if there is one.
            let (low, high) = (a.min(b), a.max(b));
            if e.ohms > limit || high < self.terminals {
                continue;
            }
            kept[i] = false;
            for k in &mut name {
                if *k == high {
                    *k = low;
                }
            }
        }
        // Numbers without gaps.
        let mut used: Vec<usize> = name.clone();
        used.extend(0..self.terminals);
        used.sort_unstable();
        used.dedup();
        let number = |k: usize| used.partition_point(|u| *u < name[k]);
        Self {
            terminals: self.terminals,
            nodes: used.len(),
            edges: (self.edges.into_iter().zip(kept))
                .filter(|(_, kept)| *kept)
                .map(|(e, _)| Edge {
                    a: number(e.a),
                    b: number(e.b),
                    ohms: e.ohms,
                })
                .collect(),
        }
    }

    fn ends(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.edges.iter().map(|e| (e.a, e.b))
    }

    /// Per terminal: it is on the side `a` of branch `k`.
    pub fn side(&self, k: usize) -> Vec<bool> {
        let a = self.edges[k].a;
        // Without branch `k` only that side is reached.
        let others = self.ends().enumerate().filter(|(i, _)| *i != k);
        let from = reach(self.nodes, others, a);
        (0..self.terminals)
            .map(|t| t == a || from[t].is_some())
            .collect()
    }

    /// Largest difference to the resistances `d`, as part of the largest of them.
    pub fn error(&self, d: &[f64]) -> f64 {
        let n = self.terminals;
        let (mut off, mut largest) = (0.0_f64, 0.0_f64);
        for a in 0..n {
            let from = reach(self.nodes, self.ends().enumerate(), a);
            for b in a + 1..n {
                let ohms: f64 = back(&from, b).iter().map(|k| self.edges[*k].ohms).sum();
                off = off.max((ohms - d[a * n + b]).abs());
                largest = largest.max(d[a * n + b]);
            }
        }
        off / largest.max(f64::MIN_POSITIVE)
    }
}

/// The branches from node `a` to node `b` of a tree with these ends of its branches.
pub(crate) fn way(
    nodes: usize,
    ends: impl Iterator<Item = (usize, usize)>,
    a: usize,
    b: usize,
) -> Vec<usize> {
    back(&reach(nodes, ends.enumerate(), a), b)
}

/// Per node the branch over which it is reached from `a`, and the node before it.
fn reach(
    nodes: usize,
    ends: impl Iterator<Item = (usize, (usize, usize))>,
    a: usize,
) -> Vec<Option<(usize, usize)>> {
    let mut at: Vec<Vec<(usize, usize)>> = vec![Vec::new(); nodes];
    for (k, (p, q)) in ends {
        at[p].push((k, q));
        at[q].push((k, p));
    }
    let mut from = vec![None; nodes];
    let mut open = vec![a];
    while let Some(n) = open.pop() {
        for &(k, next) in &at[n] {
            if next != a && from[next].is_none() {
                from[next] = Some((k, n));
                open.push(next);
            }
        }
    }
    from
}

/// The branches to `b` out of [`reach`], from its start on.
fn back(from: &[Option<(usize, usize)>], mut b: usize) -> Vec<usize> {
    let mut way = Vec::new();
    while let Some((k, before)) = from[b] {
        way.push(k);
        b = before;
    }
    way.reverse();
    way
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Tree {
        fn way(&self, a: usize, b: usize) -> Vec<usize> {
            way(self.nodes, self.ends(), a, b)
        }
    }

    /// Resistances between the first `n` nodes of a tree.
    fn far(n: usize, edges: &[(usize, usize, f64)]) -> Vec<f64> {
        let t = Tree {
            terminals: n,
            nodes: edges.iter().map(|e| e.0.max(e.1)).max().unwrap_or(0) + 1,
            edges: edges
                .iter()
                .map(|&(a, b, ohms)| Edge { a, b, ohms })
                .collect(),
        };
        let mut d = vec![0.0; n * n];
        for a in 0..n {
            for b in 0..n {
                d[a * n + b] = t.way(a, b).iter().map(|k| t.edges[*k].ohms).sum();
            }
        }
        d
    }

    #[test]
    fn a_tree_is_found_from_its_resistances() {
        // Two junctions (5, 6); terminal 4 lies in the middle of the way from 3 to 6.
        let d = far(
            5,
            &[
                (0, 5, 3.0),
                (1, 5, 1.0),
                (5, 6, 2.0),
                (2, 6, 4.0),
                (6, 4, 5.0),
                (4, 3, 6.0),
            ],
        );
        let t = Tree::new(5, &d);
        assert_eq!((t.nodes, t.edges.len()), (7, 6));
        assert!(t.error(&d) < 1e-12);
        let mut ohms: Vec<f64> = t.edges.iter().map(|e| e.ohms).collect();
        ohms.sort_by(f64::total_cmp);
        for (got, want) in ohms.iter().zip([1.0, 2.0, 3.0, 4.0, 5.0, 6.0]) {
            assert!((got - want).abs() < 1e-12, "{ohms:?}");
        }
        assert_eq!(t.way(3, 4).len(), 1);
        assert_eq!(t.way(0, 3).len(), 4);
        // The branch at terminal 3 has only that terminal on one side.
        let side = t.side(t.way(3, 4)[0]);
        assert!([1, 4].contains(&side.iter().filter(|s| **s).count()));
    }

    #[test]
    fn four_arms_have_one_junction() {
        let d = far(4, &[(0, 4, 1.0), (1, 4, 2.0), (2, 4, 3.0), (3, 4, 4.0)]);
        assert_eq!(Tree::new(4, &d).nodes, 5);
    }

    /// A ring has no tree: its error is seen.
    #[test]
    fn a_loop_is_no_tree() {
        // Four terminals on a ring of four times 1 ohm: 3/4 and 1 ohm.
        let at = |a: usize, b: usize| [0.0, 0.75, 1.0, 0.75][a.abs_diff(b)];
        let d: Vec<f64> = (0..16).map(|k| at(k / 4, k % 4)).collect();
        assert!(Tree::new(4, &d).error(&d) > 0.05);
        let three = [0.0, 1.0, 2.0, 1.0, 0.0, 1.0, 2.0, 1.0, 0.0];
        let t = Tree::new(3, &three);
        assert_eq!((t.nodes, t.edges.len()), (3, 2));
        assert_eq!(Tree::new(1, &[0.0]).edges.len(), 0);
    }
}
