// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Smaller equivalent circuit for a transient (LoHuWiKa#358, `.options reduce=1`): resistors
//! in series, resistors in parallel and capacitors in parallel become one element.
//!
//! The pass reads the element values of one run and changes nothing in the [`Circuit`] of the
//! caller. A node that is left out has its voltage from the voltage divider in every row, so
//! rows have the same columns as without the pass.
//!
//! Rules: `docs/api/reduce.md`.

use super::device::{Device, Kind, Term};
use super::pin_current::PinProbe;
use super::table::{RowSink, Step};
use super::transient::{smax, OP_LEAK};
use super::{Circuit, Core, Coupling, Settings};
use crate::error::Result;
use std::cmp::Reverse;
use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BinaryHeap};
use std::rc::Rc;

/// Part of the relative tolerance that the missing leakage of all left out nodes may take.
const SHARE: f64 = 0.1;
/// A device or node that the smaller circuit does not have.
const GONE: usize = usize::MAX;

/// A node between two resistors that became one: `v = v(a) + share * (v(b) - v(a))`.
struct Divider {
    node: usize,
    a: usize,
    b: usize,
    share: f64,
}

/// Elements that went into another one.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Merged {
    series: usize,
    parallel: usize,
    capacitors: usize,
}

/// The smaller circuit and the way back to the columns of the full one.
pub(super) struct Reduction {
    pub(super) circuit: Circuit,
    /// Node of the smaller circuit per node of the full one, or [`GONE`].
    node: Vec<usize>,
    /// In the order of the calculation: each needs only nodes that are known before it.
    dividers: Vec<Divider>,
    merged: Merged,
    /// Elements of the full circuit.
    elements: usize,
    /// The run starts from the initial voltages, 0 V for a node without one.
    from_initial: bool,
}

impl Reduction {
    /// Merge what is possible in `c` for a transient with `cfg`.
    ///
    /// # Errors
    /// The notice why the circuit stays as it is.
    pub(super) fn new(c: &Circuit, cfg: &Settings) -> std::result::Result<Self, String> {
        if let Some(why) = refused(c, cfg) {
            return Err(format!("reduce: circuit unchanged: {why}"));
        }
        let fixed = Fixed::of(c);
        let mut net = Resistors::new(c, &fixed);
        net.merge_series(&fixed, cfg.operating_point.then(|| Leakage::new(c, cfg)));
        let capacitors = parallel_capacitors(c, &fixed);
        let merged = Merged {
            series: net.dividers.len(),
            parallel: net.parallel,
            capacitors: capacitors.values().filter(|f| f.is_none()).count(),
        };
        if merged == Merged::default() {
            return Err("reduce: no element merged".into());
        }
        let mut node = Vec::with_capacity(c.names.len());
        let mut gone = vec![false; c.names.len()];
        net.dividers.iter().for_each(|d| gone[d.node] = true);
        let mut next = 0;
        for &left_out in &gone {
            node.push(if left_out { GONE } else { next });
            next += usize::from(!left_out);
        }
        net.dividers.reverse();
        Ok(Self {
            circuit: rebuilt(c, &node, &net, &capacitors),
            node,
            dividers: net.dividers,
            merged,
            elements: c.devices.len(),
            from_initial: !cfg.operating_point,
        })
    }

    /// Line for the user: what was merged.
    pub(super) fn notice(&self) -> String {
        let m = &self.merged;
        format!(
            "reduce: {} of {} elements merged (series resistors: {}, parallel resistors: {}, \
             parallel capacitors: {})",
            m.series + m.parallel + m.capacitors,
            self.elements,
            m.series,
            m.parallel,
            m.capacitors
        )
    }

    /// Receiver for the rows of the smaller circuit that gives full rows to `sink`.
    pub(super) fn full_rows<'a>(&'a self, sink: &'a mut dyn RowSink) -> FullRows<'a> {
        FullRows {
            reduction: self,
            sink,
            row: Vec::new(),
            first: true,
        }
    }
}

/// See [`Reduction::full_rows`].
pub(super) struct FullRows<'a> {
    reduction: &'a Reduction,
    sink: &'a mut dyn RowSink,
    row: Vec<f64>,
    first: bool,
}

impl RowSink for FullRows<'_> {
    fn row(&mut self, row: &[f64]) {
        let r = self.reduction;
        let full = &mut self.row;
        full.clear();
        // Column of a node: its number; column 0 is the time in place of ground.
        full.extend(r.node.iter().map(|&k| if k == GONE { 0.0 } else { row[k] }));
        full.extend_from_slice(&row[r.circuit.names.len()..]);
        // Without an operating point the first row has the initial voltages.
        if !(self.first && r.from_initial) {
            let at = |full: &[f64], k: usize| if k == 0 { 0.0 } else { full[k] };
            for d in &r.dividers {
                let (a, b) = (at(full, d.a), at(full, d.b));
                full[d.node] = a + d.share * (b - a);
            }
        }
        self.first = false;
        self.sink.row(full);
    }

    fn restart(&mut self) {
        self.first = true;
        self.sink.restart();
    }

    fn step(&mut self, step: &Step<'_>) {
        self.sink.step(step);
    }

    fn done(&self) -> bool {
        self.sink.done()
    }
}

/// Runs and circuits the pass does not know.
fn refused(c: &Circuit, cfg: &Settings) -> Option<&'static str> {
    let checks = [
        // Both give or take states of the full circuit.
        (cfg.shoot.is_some(), "periodic steady state (shooting)"),
        (cfg.period_cache.is_some(), "period cache"),
        (!c.drivers.is_empty(), "pin or load drivers"),
        (
            !(c.monitors.is_empty() && c.machines.is_empty() && c.slots.is_empty()),
            "monitors or state machines",
        ),
    ];
    checks.iter().find(|c| c.0).map(|c| c.1)
}

/// What has to stay as it is.
struct Fixed {
    nodes: Vec<bool>,
    devices: Vec<bool>,
}

impl Fixed {
    fn of(c: &Circuit) -> Self {
        let mut nodes = vec![false; c.names.len()];
        let mut devices = vec![false; c.devices.len()];
        nodes[0] = true;
        for &k in c.kept.iter().chain(&c.meter_nodes).chain(c.initial.keys()) {
            nodes[k] = true;
        }
        for p in &c.pins {
            p.terminals.iter().for_each(|t| devices[t.0] = true);
        }
        for r in &c.ratings {
            let (device, around) = r.reads();
            around.into_iter().for_each(|k| nodes[k] = true);
            if let Some(k) = device {
                devices[k] = true;
            }
        }
        for j in &c.junctions {
            nodes[j.a] = true;
            nodes[j.b] = true;
        }
        for (d, fixed) in c.devices.iter().zip(&devices) {
            // A resistor with both ends on one node counts as a connection of its own.
            if d.kind() != Kind::R || *fixed || d.a == d.b {
                for k in [d.a, d.b, d.c, d.d] {
                    nodes[k] = true;
                }
                for t in &d.terms {
                    if let Term::Node(k) = *t {
                        nodes[k] = true;
                    }
                }
            }
        }
        Self { nodes, devices }
    }
}

/// The operating point has [`OP_LEAK`] to ground at every node. A left out node has none: this
/// moves another voltage by at most `leak * z * v(node)`, `z` the resistance from the node to
/// ground, in a circuit of resistors and sources. `z` is at most the resistance of any one path.
struct Leakage {
    /// Resistance of the best path to ground per node; infinite: only leakage holds it.
    ohms: Vec<f64>,
    left: f64,
}

impl Leakage {
    fn new(c: &Circuit, cfg: &Settings) -> Self {
        let mut near: Vec<Vec<(usize, f64)>> = vec![Vec::new(); c.names.len()];
        let mut join = |a: usize, b: usize, ohms: f64| {
            near[a].push((b, ohms));
            near[b].push((a, ohms));
        };
        for d in &c.devices {
            match d.kind() {
                Kind::R => join(d.a, d.b, d.v),
                Kind::V | Kind::L | Kind::Bv => join(d.a, d.b, 0.0),
                Kind::Sw => join(d.a, d.b, smax(d.p, d.v)),
                // One side of the output is always closed.
                Kind::Drv => join(d.c, 0, smax(d.p, d.v)),
                _ => {}
            }
        }
        // Dijkstra. All values are 0 or above, so their bits have the order of the numbers.
        let mut ohms = vec![f64::INFINITY; c.names.len()];
        ohms[0] = 0.0;
        let mut open = BinaryHeap::from([Reverse((0_u64, 0_usize))]);
        while let Some(Reverse((bits, k))) = open.pop() {
            let so_far = f64::from_bits(bits);
            if so_far > ohms[k] {
                continue;
            }
            for &(other, r) in &near[k] {
                let sum = so_far + r;
                if sum < ohms[other] {
                    ohms[other] = sum;
                    open.push(Reverse((sum.to_bits(), other)));
                }
            }
        }
        Self {
            ohms,
            left: SHARE * cfg.rel_tol,
        }
    }

    /// Whether `node` may lose its leakage; its part of the tolerance is used up then.
    fn allows(&mut self, node: usize) -> bool {
        let part = OP_LEAK * self.ohms[node];
        let ok = part <= self.left;
        if ok {
            self.left -= part;
        }
        ok
    }
}

/// A resistor of the smaller circuit, at the place of the first device in it.
struct Edge {
    ends: (usize, usize),
    ohms: f64,
    device: usize,
}

/// The resistors that may be merged, at most one between two nodes.
struct Resistors {
    edges: Vec<Edge>,
    /// Per node: other end and number of the edge.
    at: Vec<BTreeMap<usize, usize>>,
    parallel: usize,
    dividers: Vec<Divider>,
    /// Edge per device; `None`: not in `edges` or merged into another one.
    of_device: Vec<Option<usize>>,
    /// Device whose resistor went into another one.
    absorbed: Vec<bool>,
}

impl Resistors {
    fn new(c: &Circuit, fixed: &Fixed) -> Self {
        let mut net = Self {
            edges: Vec::new(),
            at: vec![BTreeMap::new(); c.names.len()],
            parallel: 0,
            dividers: Vec::new(),
            of_device: vec![None; c.devices.len()],
            absorbed: vec![false; c.devices.len()],
        };
        for (k, d) in c.devices.iter().enumerate() {
            if d.kind() == Kind::R && !fixed.devices[k] && d.a != d.b {
                net.add(d.a, d.b, d.v, k);
            }
        }
        net
    }

    /// Resistor between two nodes, merged with the one that is there. Returns whether one was.
    fn add(&mut self, a: usize, b: usize, ohms: f64, device: usize) -> bool {
        if let Some(&e) = self.at[a].get(&b) {
            let old = &mut self.edges[e];
            let (small, large) = if ohms < old.ohms {
                (ohms, old.ohms)
            } else {
                (old.ohms, ohms)
            };
            old.ohms = small / (1.0 + small / large);
            let (stays, goes) = (old.device.min(device), old.device.max(device));
            old.device = stays;
            self.of_device[goes] = None;
            self.absorbed[goes] = true;
            self.of_device[stays] = Some(e);
            self.parallel += 1;
            return true;
        }
        let e = self.edges.len();
        self.edges.push(Edge {
            ends: (a, b),
            ohms,
            device,
        });
        self.at[a].insert(b, e);
        self.at[b].insert(a, e);
        self.of_device[device] = Some(e);
        false
    }

    /// Leave out every node that only connects two resistors.
    fn merge_series(&mut self, fixed: &Fixed, mut leakage: Option<Leakage>) {
        // From the last node on: taken from the end.
        let mut todo: Vec<usize> = (0..fixed.nodes.len()).rev().collect();
        while let Some(m) = todo.pop() {
            if fixed.nodes[m] || self.at[m].len() != 2 {
                continue;
            }
            let mut both = self.at[m].iter().map(|(&end, &e)| (end, e));
            let (Some((a, first)), Some((b, second))) = (both.next(), both.next()) else {
                continue;
            };
            let (r1, r2) = (self.edges[first].ohms, self.edges[second].ohms);
            let ohms = r1 + r2;
            if !ohms.is_finite() || leakage.as_mut().is_some_and(|l| !l.allows(m)) {
                continue;
            }
            self.dividers.push(Divider {
                node: m,
                a,
                b,
                share: r1 / ohms,
            });
            self.at[a].remove(&m);
            self.at[b].remove(&m);
            self.at[m].clear();
            let (d1, d2) = (self.edges[first].device, self.edges[second].device);
            self.of_device[d1] = None;
            self.of_device[d2] = None;
            self.absorbed[d1.max(d2)] = true;
            // A new parallel pair takes a connection from both ends.
            if self.add(a, b, ohms, d1.min(d2)) {
                todo.extend([b, a]);
            }
        }
    }
}

/// Capacitors with another one between the same nodes: the sum at the first of them, `None` at
/// the others. Equal nodes mean an equal initial voltage: only nodes have one.
fn parallel_capacitors(c: &Circuit, fixed: &Fixed) -> BTreeMap<usize, Option<f64>> {
    let mut first: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    let mut out = BTreeMap::new();
    for (k, d) in c.devices.iter().enumerate() {
        if d.kind() != Kind::C || fixed.devices[k] || d.a == d.b {
            continue;
        }
        match first.entry((d.a.min(d.b), d.a.max(d.b))) {
            Entry::Vacant(e) => {
                e.insert(k);
            }
            Entry::Occupied(e) => {
                let home = *e.get();
                let sum = out.get(&home).copied().flatten();
                let sum = sum.unwrap_or(c.devices[home].v) + d.v;
                if sum.is_finite() {
                    out.insert(home, Some(sum));
                    out.insert(k, None);
                }
            }
        }
    }
    out
}

/// `c` with the merged elements and the nodes numbered by `node`.
fn rebuilt(
    c: &Circuit,
    node: &[usize],
    net: &Resistors,
    capacitors: &BTreeMap<usize, Option<f64>>,
) -> Circuit {
    let mut out = Circuit::new();
    let kept = c.names.iter().zip(node).filter(|(_, &k)| k != GONE);
    out.names = kept.map(|(name, _)| name.clone()).collect();
    let known = c.mapping.iter().filter(|(_, &k)| node[k] != GONE);
    out.mapping = known.map(|(name, &k)| (name.clone(), node[k])).collect();
    let mut place = vec![GONE; c.devices.len()];
    for (k, d) in c.devices.iter().enumerate() {
        if net.absorbed[k] || capacitors.get(&k) == Some(&None) {
            continue;
        }
        let mut copy = copied(d);
        if let Some(e) = net.of_device[k] {
            let edge = &net.edges[e];
            (copy.a, copy.b) = edge.ends;
            copy.v = edge.ohms;
        } else if let Some(Some(sum)) = capacitors.get(&k) {
            copy.v = *sum;
        }
        for at in [&mut copy.a, &mut copy.b, &mut copy.c, &mut copy.d] {
            *at = node[*at];
        }
        place[k] = out.devices.len();
        out.devices.push(copy);
    }
    for d in &mut out.devices {
        for t in &mut d.terms {
            match t {
                Term::Node(k) => *k = node[*k],
                Term::Current(k) => *k = place[*k],
                Term::Time | Term::Slot(_) => {}
            }
        }
    }
    out.junctions = c.junctions.clone();
    for j in &mut out.junctions {
        (j.a, j.b, j.part) = (node[j.a], node[j.b], place[j.part]);
    }
    let couplings = c.couplings.iter().map(|k| Coupling {
        l1: place[k.l1],
        l2: place[k.l2],
        m: k.m,
    });
    out.couplings = couplings.collect();
    let cores = c.cores.iter().map(|k| Core {
        l1: place[k.l1],
        l2: place[k.l2],
        ..k.clone()
    });
    out.cores = cores.collect();
    let pins = c.pins.iter().map(|p| PinProbe {
        name: p.name.clone(),
        terminals: (p.terminals.iter())
            .map(|(k, t, junctions)| (place[*k], *t, junctions.clone()))
            .collect(),
    });
    out.pins = pins.collect();
    out.initial = c.initial.iter().map(|(&k, &v)| (node[k], v)).collect();
    out.meter_nodes = c.meter_nodes.iter().map(|&k| node[k]).collect();
    out.breakpoints.clone_from(&c.breakpoints);
    out.op_retry = c.op_retry;
    out.celsius = c.celsius;
    out
}

/// What a transient reads of `d`.
fn copied(d: &Device) -> Device {
    Device {
        kind: d.kind,
        a: d.a,
        b: d.b,
        c: d.c,
        d: d.d,
        v: d.v,
        p: d.p,
        q: d.q,
        r: d.r,
        s: d.s,
        t: d.t,
        u: d.u,
        wave: d.wave.clone(),
        shaped: d.shaped,
        initial: d.initial,
        led: d.led.clone(),
        probe: d.probe.clone(),
        terms: d.terms.clone(),
        fn_: d.fn_.as_ref().map(Rc::clone),
        fg: d.fg.as_ref().map(Rc::clone),
        curve: d.curve.clone(),
        settles: d.settles,
        gain: d.gain,
        delay: d.delay,
        drive: d.drive,
        tape: d.tape.clone(),
        // For the export, checks of the formulas and small signals only.
        instance: None,
        fr: None,
        small: super::ac::SmallSignal::default(),
    }
}

impl Circuit {
    /// Solve for the voltage of `net` in every run: [`Settings::reduce`] does not leave it out
    /// (LoHuWiKa#358). For a net whose voltage, or the current of a resistor at it, is a wanted
    /// result. Without `reduce` the call has no effect. Returns whether there is such a net.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let mut c = Circuit::new();
    /// c.resistor("a", "m", 1e3).unwrap();
    /// assert!(c.keep_net("m"));
    /// assert!(!c.keep_net("x"));
    /// ```
    pub fn keep_net(&mut self, net: &str) -> bool {
        if super::device::is_ground(net) {
            return true;
        }
        let found = self.mapping.get(self.canonical(net)).copied();
        self.kept.extend(found);
        found.is_some()
    }
}

/// Run `solve` on the smaller circuit of `c`, or on `c` itself with the notice why.
pub(super) fn run(
    c: &Circuit,
    cfg: &Settings,
    sink: &mut dyn RowSink,
    solve: impl FnOnce(&Circuit, &mut dyn RowSink) -> Result<super::Streamed>,
) -> Result<super::Streamed> {
    match Reduction::new(c, cfg) {
        Ok(r) => {
            let mut ran = solve(&r.circuit, &mut r.full_rows(sink))?;
            ran.result.nodes.clone_from(&c.names);
            ran.result.notices.insert(0, r.notice());
            Ok(ran)
        }
        Err(notice) => {
            let mut ran = solve(c, sink)?;
            ran.result.notices.insert(0, notice);
            Ok(ran)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_leakage_budget_is_used_up_node_by_node() {
        let mut leakage = Leakage {
            ohms: vec![0.0, 100.0, 100.0, f64::INFINITY, 0.0],
            left: OP_LEAK * 100.0,
        };
        assert!(!leakage.allows(3), "no path to ground");
        assert!(leakage.allows(1), "exactly the budget");
        assert!(!leakage.allows(2), "nothing left");
        assert!(leakage.allows(4), "a grounded node costs nothing");
    }

    #[test]
    fn the_best_path_to_ground_counts_for_the_leakage() {
        let mut c = Circuit::new();
        c.resistor("a", "0", 30.0).expect("r");
        c.resistor("a", "b", 2.0).expect("r");
        c.resistor("b", "0", 3.0).expect("r");
        c.resistor("x", "y", 1.0).expect("r");
        let l = Leakage::new(&c, &Settings::default());
        // a: 2 + 3 is shorter than 30; x and y float.
        assert_eq!(l.ohms[..3], [0.0, 5.0, 3.0]);
        assert!(l.ohms[3].is_infinite() && l.ohms[4].is_infinite());
    }

    #[test]
    fn capacitors_whose_sum_overflows_stay_separate() {
        let mut c = Circuit::new();
        for value in [1e308, 1e308] {
            c.capacitor("a", "0", value).expect("c");
        }
        assert!(parallel_capacitors(&c, &Fixed::of(&c)).is_empty());
        // One between the same nets, the other way round, is summed.
        let mut c = Circuit::new();
        c.capacitor("a", "b", 1.0).expect("c");
        c.capacitor("b", "a", 2.0).expect("c");
        let out = parallel_capacitors(&c, &Fixed::of(&c));
        assert_eq!(out, BTreeMap::from([(0, Some(3.0)), (1, None)]));
    }
}
