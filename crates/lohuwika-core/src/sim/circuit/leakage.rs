// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Finds nodes whose leakage is lost beside a small resistor (LoHuWiKa#325).
//!
//! Two blocked diodes in series hold the net between them with 1e-12 S each. With `rs=1m` the
//! diagonal of the matrix is `1000 S + 1e-12 S`, and the last bit of 1000 S is 1.1e-13 S. The rounded
//! matrix has another solution, up to 7 % away, and Newton converges to it: neither the tolerances
//! nor the residual show it. With other values the last bit changes from iteration to iteration,
//! and Newton never converges. So the matrix itself is asked, and [`Basis`] solves the same
//! equations without the loss.

use super::basis::Basis;
use super::device::junction_charge;
use super::transient::smax;
use super::{Circuit, Kind, Settings};

/// Part of the relative tolerance that the rounding of a small resistor may take.
const SHARE: f64 = 0.1;
/// Voltage in V at which a junction capacitance counts for the largest step: it is smaller only
/// further in reverse.
const FAR_REVERSE: f64 = -1e3;

/// Nodes joined by resistors that only leakage can hold.
#[derive(Clone, Debug)]
pub(super) struct Group {
    /// Per node, ground first: part of the group.
    pub(super) inside: Vec<bool>,
    /// The nodes of the group, ascending.
    pub(super) nodes: Vec<usize>,
    /// The rounding of the largest conductance inside hides less than this, in S.
    pub(super) limit: f64,
}

impl Group {
    /// `sum`: all matrix entries between nodes of the group, so the conductance that holds it.
    /// Its own rounding is far below the limit.
    pub(super) fn is_lost(&self, sum: f64) -> bool {
        sum.abs() < self.limit
    }
}

/// The groups of `c` that no resistor, capacitor, switch or source holds firmly enough in every
/// step up to the largest one. Empty for nearly every circuit, so the check costs nothing there.
pub(super) fn groups(c: &Circuit, cfg: &Settings) -> Vec<Group> {
    let count = c.names.len();
    let mut resistors: Vec<(usize, usize, f64)> = Vec::new();
    // Per node: other end and conductance of what holds it, a lower bound.
    let mut held: Vec<Vec<(usize, f64)>> = vec![Vec::new(); count];
    let mut hold = |a: usize, b: usize, siemens: f64| {
        held[a].push((b, siemens));
        held[b].push((a, siemens));
    };
    let mut sets = Sets {
        of: (0..count).collect(),
        nodes: (0..count).map(|k| vec![k]).collect(),
    };
    for d in c.devices.iter() {
        match d.kind() {
            Kind::R => {
                resistors.push((d.a, d.b, 1.0 / d.v));
                hold(d.a, d.b, 1.0 / d.v);
            }
            Kind::C => hold(d.a, d.b, d.v / cfg.max_step),
            Kind::Sw => hold(d.a, d.b, 1.0 / smax(d.p, d.v)),
            // One side of the output is always closed.
            Kind::Drv => hold(d.c, 0, 1.0 / smax(d.p, d.v)),
            // Sources and inductors join their nodes without a loss.
            Kind::V | Kind::L | Kind::Bv => {
                sets.join(d.a, d.b);
            }
            _ => {}
        }
    }
    if resistors.is_empty() {
        return Vec::new();
    }
    for j in &c.junctions {
        let farads = junction_charge(j, FAR_REVERSE).1;
        hold(j.a, j.b, smax(farads, 0.0) / cfg.max_step);
    }
    // From the largest conductance on: every group is held by the smaller ones around it.
    resistors.sort_by(|x, y| y.2.total_cmp(&x.2));
    let mut largest = vec![0.0_f64; count];
    let mut out = Vec::new();
    for &(a, b, siemens) in &resistors {
        let top = smax(smax(largest[sets.of[a]], largest[sets.of[b]]), siemens);
        if !sets.join(a, b) {
            continue;
        }
        let own = sets.of[a];
        largest[own] = top;
        if own == sets.of[0] {
            continue;
        }
        let limit = f64::EPSILON * top / (SHARE * cfg.rel_tol);
        let mut sum = 0.0;
        let firm = sets.nodes[own].iter().any(|&k| {
            let around = held[k].iter().filter(|e| sets.of[e.0] != own);
            sum += around.map(|e| e.1).sum::<f64>();
            sum >= limit
        });
        if !firm {
            let mut nodes = sets.nodes[own].clone();
            nodes.sort_unstable();
            out.push(Group {
                inside: sets.of.iter().map(|&s| s == own).collect(),
                nodes,
                limit,
            });
        }
    }
    // Without other unknowns nothing can be done.
    if !out.is_empty() && Basis::of(c).is_none() {
        out.clear();
    }
    out
}

/// Disjoint sets of nodes.
struct Sets {
    /// Set of every node.
    of: Vec<usize>,
    nodes: Vec<Vec<usize>>,
}

impl Sets {
    /// Join the sets of `a` and `b`; `false` if they were one.
    fn join(&mut self, a: usize, b: usize) -> bool {
        let (mut keep, mut drop) = (self.of[a], self.of[b]);
        if keep == drop {
            return false;
        }
        if self.nodes[keep].len() < self.nodes[drop].len() {
            std::mem::swap(&mut keep, &mut drop);
        }
        let moved = std::mem::take(&mut self.nodes[drop]);
        moved.iter().for_each(|&k| self.of[k] = keep);
        self.nodes[keep].extend(moved);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Circuit, Settings, Waveform};
    use super::groups;

    /// Two diodes in series from `a`, 1 GOhm to ground, `ohms` before the second junction.
    fn chain(ohms: f64) -> Circuit {
        let mut c = Circuit::new();
        let wave = Waveform {
            high: -325.0,
            ..Waveform::default()
        };
        c.voltage("a", "0", wave, "").expect("source");
        c.diode("a", "b", 1e-12, 0.02585).expect("d1");
        c.resistor("b", "i", ohms).expect("rs");
        c.diode("i", "c", 1e-12, 0.02585).expect("d2");
        c.resistor("c", "0", 1e9).expect("load");
        c
    }

    fn found(c: &Circuit) -> Vec<Vec<usize>> {
        let s = Settings {
            max_step: 1e-4,
            rel_tol: 1e-4,
            ..Settings::default()
        };
        groups(c, &s).into_iter().map(|g| g.nodes).collect()
    }

    #[test]
    fn a_node_between_blocked_diodes_is_a_group() {
        // Nodes in the order of the names: a = 1, b = 2, i = 3, c = 4.
        assert_eq!(found(&chain(1e-3)), [[2, 3]]);
        let all = groups(&chain(1e-3), &Settings::default());
        // 1e-12 S per diode are lost beside 1000 S, a conducting diode is not.
        assert!(all[0].is_lost(2e-12));
        assert!(!all[0].is_lost(1e-3));
    }

    /// Negative: whatever holds the net at every step keeps it out of the check.
    #[test]
    fn a_held_net_is_no_group() {
        let with = |add: &dyn Fn(&mut Circuit)| {
            let mut c = chain(1e-3);
            add(&mut c);
            found(&c)
        };
        let none: Vec<Vec<usize>> = Vec::new();
        assert_eq!(with(&|c| c.resistor("i", "0", 1e6).expect("r")), none);
        assert_eq!(with(&|c| c.capacitor("b", "0", 1e-9).expect("c")), none);
        assert_eq!(with(&|c| c.inductor("b", "0", 1e-3, "").expect("l")), none);
        // 100 TOhm hold nothing, and a net without a resistor has no loss.
        assert_eq!(with(&|c| c.resistor("i", "0", 1e14).expect("r")), [[2, 3]]);
        let mut c = Circuit::new();
        c.capacitor("x", "0", 1e-9).expect("c");
        assert_eq!(found(&c), none);
    }
}
