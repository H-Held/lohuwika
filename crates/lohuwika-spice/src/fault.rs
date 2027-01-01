// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Single part faults for the robustness test `lohuwika robust` (LoHuWiKa#100): open, short
//! and value drift of one part, applied to a copy of a [`FlatNetlist`].
//!
//! Fault models (`docs/api/robust.md`):
//!
//! - **open**, two-pin part: the part is replaced by [`OPEN_OHMS`] between its pins.
//!   Multi-pin part: one fault per pin; that pin is moved to a new net joined to its old
//!   net by [`OPEN_OHMS`].
//! - **short**, two-pin part: the part is replaced by [`SHORT_OHMS`]. Multi-pin part: one
//!   fault per pin pair on different nets, [`SHORT_OHMS`] added between the two pins.
//! - **drift**: value × (1 + d) and value × (1 − d) for R, L, C and independent V and I
//!   sources (DC value, pulse and sine levels, PWL values, levels of interference
//!   functions such as `mains` `rms`).
//!
//! A replaced part keeps its name, so `i(<part>)` in a `.meas` still finds it (as a
//! resistor current). MOSFET bulk must stay on the source net (importer rule), so a
//! MOSFET has the pins drain, gate and source; the bulk follows the source.
//!
//! ```
//! use lohuwika_spice::fault::{apply, faults, FaultKind};
//! use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
//!
//! let deck = read_spice_text(
//!     "t\nV1 in 0 10\nR1 in out 10k\nR2 out 0 10k\n.end\n",
//!     ".",
//!     "x.cir",
//!     &ReadOptions::default(),
//! );
//! let net = flatten(&deck, &FlattenOptions::default());
//! let parts = lohuwika_spice::fault::default_parts(&net);
//! let list = faults(&net, &parts, &[FaultKind::Open, FaultKind::Short], 0.2);
//! let labels: Vec<String> = list.iter().map(|f| f.label()).collect();
//! assert_eq!(labels, ["R1 open", "R1 short", "R2 open", "R2 short"]);
//! let open = apply(&net, &list[0]);
//! assert_eq!(open.elements[1].args, ["1e12"]);
//! ```

use crate::expr::parse_spice_number;
use crate::import::{MAINS_RMS, TELEGRAPH_HIGH, TELEGRAPH_LOW, WIFI_AMP};
use crate::netlist::{FlatElement, FlatNetlist};

/// Resistance of an open pin or part: high, but finite, so no net loses its DC path.
pub const OPEN_OHMS: f64 = 1e12;
/// Resistance of a short: low, but not zero, so no voltage loop appears.
pub const SHORT_OHMS: f64 = 1e-3;

/// Prefix of the resistors and nets that faults add.
const ADDED: &str = "robust_fault";

/// Kind of a single fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FaultKind {
    /// Part or pin opened.
    Open,
    /// Part or pin pair shorted.
    Short,
    /// Value drifted up or down.
    Drift,
}

impl FaultKind {
    /// Name on the command line and in the report: `open`, `short`, `drift`.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            FaultKind::Open => "open",
            FaultKind::Short => "short",
            FaultKind::Drift => "drift",
        }
    }

    /// Kind from its name; `None` for any other text.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "open" => Some(FaultKind::Open),
            "short" => Some(FaultKind::Short),
            "drift" => Some(FaultKind::Drift),
            _ => None,
        }
    }
}

/// What a fault changes in the netlist.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// Two-pin part replaced by a resistor of this many ohms.
    Replace(f64),
    /// Pin (0-based) moved to a new net, joined to its old net by [`OPEN_OHMS`].
    OpenPin(usize),
    /// [`SHORT_OHMS`] added between two pins (0-based).
    ShortPins(usize, usize),
    /// Value multiplied by this factor.
    Scale(f64),
}

/// One fault of one part.
#[derive(Clone, Debug, PartialEq)]
pub struct Fault {
    /// Index of the part in [`FlatNetlist::elements`].
    pub element: usize,
    /// Part name, upper case (`R1`, `R.X1.R2`).
    pub part: String,
    /// Fault kind.
    pub kind: FaultKind,
    /// Detail: empty, `pin <n>`, `pins <a>-<b>` (1-based, netlist order), or `+<d>%` /
    /// `-<d>%`.
    pub detail: String,
    /// Change applied by [`apply`].
    pub change: Change,
}

impl Fault {
    /// `<part> <kind>[ <detail>]`, e.g. `Q1 short pins 1-2`, `R1 drift +20%`.
    #[must_use]
    pub fn label(&self) -> String {
        if self.detail.is_empty() {
            format!("{} {}", self.part, self.kind.as_str())
        } else {
            format!("{} {} {}", self.part, self.kind.as_str(), self.detail)
        }
    }
}

/// Element `name` (case ignored), as index into [`FlatNetlist::elements`].
#[must_use]
pub fn find_part(net: &FlatNetlist, name: &str) -> Option<usize> {
    net.elements
        .iter()
        .position(|e| e.name.eq_ignore_ascii_case(name))
}

/// Parts tested without `--parts`: every element with at least two pins except the
/// independent V and I sources (they are the test bench: supply and stimulus) and the traces of
/// a board.
#[must_use]
pub fn default_parts(net: &FlatNetlist) -> Vec<usize> {
    net.elements
        .iter()
        .enumerate()
        .filter(|(_, e)| e.nodes.len() >= 2 && !matches!(e.kind, 'v' | 'i') && !e.trace)
        .map(|(k, _)| k)
        .collect()
}

/// Pins of `e` that can fail (MOSFET: drain, gate, source; the bulk follows the source).
fn pins(e: &FlatElement) -> usize {
    if e.kind == 'm' && e.nodes.len() == 4 && e.nodes[3] == e.nodes[2] {
        3
    } else {
        e.nodes.len()
    }
}

/// Drift applies to R, L, C and independent V and I sources.
fn drifts(e: &FlatElement) -> bool {
    matches!(e.kind, 'r' | 'c' | 'l' | 'v' | 'i')
}

/// Percent as text: `20`, `5.5`, `7`. Rounded to 12 significant digits, so the fraction
/// `7 / 100` shows `7`, not `7.000000000000001` (LoHuWiKa#127).
fn percent(d: f64) -> String {
    let p = d * 100.0;
    let rounded: f64 = format!("{p:.11e}").parse().unwrap_or(p);
    format!("{rounded}")
}

/// A level key and its default (`None`: required).
type LevelKey = (&'static str, Option<f64>);

/// Level keys of the interference source functions (`docs/parts/interference.md`) with
/// their default from the importer (`None`: required). Drift scales only these; frequencies, times, seeds,
/// harmonic orders and percentages stay (LoHuWiKa#127).
const LEVEL_KEYS: &[(&str, &[LevelKey])] = &[
    ("mains", &[("rms", Some(MAINS_RMS))]),
    ("eft", &[("level", None)]),
    ("surge", &[("level", None)]),
    ("esd", &[("level", None)]),
    ("rfam", &[("level", None)]),
    ("wifi", &[("amp", Some(WIFI_AMP))]),
    (
        "telegraph",
        &[("low", Some(TELEGRAPH_LOW)), ("high", Some(TELEGRAPH_HIGH))],
    ),
];

/// All faults of `parts` (indices into the elements, any order) of the kinds `kinds`, in a
/// fixed order: parts in netlist order, per part open, short, drift; pins and pin pairs in
/// netlist order; drift up before down. `drift` is the fraction (0.2 = 20 %).
#[must_use]
pub fn faults(net: &FlatNetlist, parts: &[usize], kinds: &[FaultKind], drift: f64) -> Vec<Fault> {
    let mut parts = parts.to_vec();
    parts.sort_unstable();
    parts.dedup();
    let mut kinds = kinds.to_vec();
    kinds.sort_unstable();
    kinds.dedup();
    let mut out = Vec::new();
    for k in parts {
        let Some(e) = net.elements.get(k) else {
            continue;
        };
        if e.nodes.len() < 2 {
            continue;
        }
        let part = e.name.to_ascii_uppercase();
        let n = pins(e);
        let fault = |kind, detail: String, change| Fault {
            element: k,
            part: part.clone(),
            kind,
            detail,
            change,
        };
        for &kind in &kinds {
            match kind {
                FaultKind::Open if n == 2 => {
                    out.push(fault(kind, String::new(), Change::Replace(OPEN_OHMS)));
                }
                FaultKind::Open => {
                    for p in 0..n {
                        out.push(fault(kind, format!("pin {}", p + 1), Change::OpenPin(p)));
                    }
                }
                FaultKind::Short if n == 2 => {
                    out.push(fault(kind, String::new(), Change::Replace(SHORT_OHMS)));
                }
                FaultKind::Short => {
                    for a in 0..n {
                        for b in a + 1..n {
                            if e.nodes[a] != e.nodes[b] {
                                out.push(fault(
                                    kind,
                                    format!("pins {}-{}", a + 1, b + 1),
                                    Change::ShortPins(a, b),
                                ));
                            }
                        }
                    }
                }
                FaultKind::Drift if drifts(e) => {
                    let d = percent(drift);
                    out.push(fault(kind, format!("+{d}%"), Change::Scale(1.0 + drift)));
                    out.push(fault(kind, format!("-{d}%"), Change::Scale(1.0 - drift)));
                }
                FaultKind::Drift => {}
            }
        }
    }
    out
}

/// Net of a resistor terminal and the instance pin it is written as.
type End<'a> = (&'a str, Option<usize>);

/// Resistor element `name` between `a` and `b`, at the place of `like`.
fn resistor(like: &FlatElement, name: String, a: End<'_>, b: End<'_>, ohms: f64) -> FlatElement {
    FlatElement {
        series_ohms: None,
        trace: false,
        kind: 'r',
        name,
        path: like.path.clone(),
        local_name: String::new(),
        nodes: vec![a.0.to_owned(), b.0.to_owned()],
        pins: vec![a.1, b.1],
        model: String::new(),
        refs: Vec::new(),
        args: vec![format!("{ohms:e}")],
        expr_key: String::new(),
        expr_text: String::new(),
        expr: None,
        loc: like.loc.clone(),
    }
}

/// `change` for the part `e`. A coupled inductor stays, with the resistor beside it: its `K` line needs it, and a
/// short in one winding is seen by the others (LoHuWiKa#404).
fn change(net: &FlatNetlist, e: &FlatElement, change: &Change) -> Change {
    let names = |k: &FlatElement| k.kind == 'k' && k.refs.contains(&e.name);
    match change {
        Change::Replace(ohms) if e.kind == 'l' && net.elements.iter().any(names) => {
            if *ohms == OPEN_OHMS {
                Change::OpenPin(0)
            } else {
                Change::ShortPins(0, 1)
            }
        }
        other => other.clone(),
    }
}

/// Copy of `net` with `fault` applied.
#[must_use]
pub fn apply(net: &FlatNetlist, fault: &Fault) -> FlatNetlist {
    let mut out = net.clone();
    let Some(e) = out.elements.get(fault.element).cloned() else {
        return out;
    };
    let added = format!("r{ADDED}");
    let end = |k: usize| (e.nodes[k].as_str(), e.pins[k]);
    match change(net, &e, &fault.change) {
        Change::Replace(ohms) => {
            let mut r = resistor(&e, e.name.clone(), end(0), end(1), ohms);
            r.local_name.clone_from(&e.local_name);
            out.elements[fault.element] = r;
        }
        Change::OpenPin(p) => {
            let old = e.nodes[p].clone();
            let new = format!("{ADDED}.{}.{}", e.name, p + 1);
            let moved = &mut out.elements[fault.element];
            moved.nodes[p].clone_from(&new);
            moved.pins[p] = None;
            // MOSFET bulk on the source net follows the source.
            if e.kind == 'm' && p == 2 && e.nodes.len() == 4 && e.nodes[3] == old {
                moved.nodes[3].clone_from(&new);
            }
            out.elements
                .push(resistor(&e, added, (&new, None), end(p), OPEN_OHMS));
        }
        Change::ShortPins(a, b) => {
            out.elements
                .push(resistor(&e, added, end(a), end(b), SHORT_OHMS));
        }
        Change::Scale(f) => scale(&mut out.elements[fault.element], f),
    }
    out
}

/// Multiply the number `tok` by `f`; other text stays.
fn scaled(tok: &mut String, f: f64) {
    if let Some(v) = parse_spice_number(tok) {
        *tok = format!("{:e}", v * f);
    }
}

/// Multiply the value of `e` by `f`: R, L, C value; V and I DC value, pulse `v1 v2`, sine
/// `vo va`, PWL values, levels of interference functions ([`LEVEL_KEYS`]). Text that is not
/// a number stays (the importer reports it).
fn scale(e: &mut FlatElement, f: f64) {
    if matches!(e.kind, 'r' | 'c' | 'l') {
        if let Some(t) = e.args.first_mut() {
            scaled(t, f);
        }
        return;
    }
    let a = &mut e.args;
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "dc" => {
                if let Some(t) = a.get_mut(i + 1) {
                    scaled(t, f);
                }
                i += 2;
            }
            "ac" => {
                // AC magnitude and phase are not a transient value.
                i += 1;
                for _ in 0..2 {
                    if a.get(i).is_some_and(|t| parse_spice_number(t).is_some()) {
                        i += 1;
                    }
                }
            }
            func if a.get(i + 1).map(String::as_str) == Some("(")
                && LEVEL_KEYS.iter().any(|(name, _)| *name == func) =>
            {
                i = scale_levels(a, i, f);
            }
            func @ ("pulse" | "sin" | "pwl") => {
                let pwl = func == "pwl";
                i += 1;
                if a.get(i).map(String::as_str) == Some("(") {
                    i += 1;
                }
                let mut k = 0;
                while i < a.len() && parse_spice_number(&a[i]).is_some() {
                    // pulse v1 v2, sin vo va: the first two; pwl: every value of a pair.
                    if (pwl && k % 2 == 1) || (!pwl && k < 2) {
                        scaled(&mut a[i], f);
                    }
                    k += 1;
                    i += 1;
                }
                if a.get(i).map(String::as_str) == Some(")") {
                    i += 1;
                }
            }
            _ => {
                scaled(&mut a[i], f);
                i += 1;
            }
        }
    }
}

/// Scale the level keys of the interference function at `a[at]` (`name ( key = value ...
/// )`) by `f`; a missing level key with a non-zero default is added with the scaled
/// default. Returns the index after the closing parenthesis.
fn scale_levels(a: &mut Vec<String>, at: usize, f: f64) -> usize {
    let keys = LEVEL_KEYS
        .iter()
        .find(|(name, _)| *name == a[at])
        .map_or(&[][..], |(_, keys)| *keys);
    let mut seen = vec![false; keys.len()];
    let mut i = at + 2;
    while i < a.len() && a[i] != ")" {
        let level = keys.iter().position(|(k, _)| *k == a[i]);
        if a.get(i + 1).map(String::as_str) != Some("=") {
            // Malformed: the importer reports it; leave the rest unchanged.
            return a.len();
        }
        i += 2;
        if a.get(i).map(String::as_str) == Some("(") {
            // A list (`harm`, `dips`): never a level.
            while i < a.len() && a[i] != ")" {
                i += 1;
            }
            i += 1;
            continue;
        }
        if let (Some(k), Some(tok)) = (level, a.get_mut(i)) {
            scaled(tok, f);
            seen[k] = true;
        }
        i += 1;
    }
    if i >= a.len() {
        return a.len();
    }
    for (k, (key, default)) in keys.iter().enumerate() {
        if let (false, Some(d)) = (seen[k], default) {
            if *d != 0.0 {
                let added = [(*key).to_owned(), "=".to_owned(), format!("{:e}", d * f)];
                a.splice(i..i, added);
                i += 3;
            }
        }
    }
    i + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

    fn net(text: &str) -> FlatNetlist {
        let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
        flatten(&deck, &FlattenOptions::default())
    }

    fn labels(f: &[Fault]) -> Vec<String> {
        f.iter().map(Fault::label).collect()
    }

    const BJT: &str = "t\nV1 c 0 5\nR1 c b 100k\nQ1 c b 0 qn\n.model qn npn\n.end\n";

    /// LoHuWiKa#404 C2, C4: only a coupled inductor stays in the netlist.
    #[test]
    fn t404_a_coupled_inductor_stays() {
        let text = "t\nV1 a 0 1\nL1 a 0 1m\nL2 b 0 1m\nL3 a b 1m\nK1 L1 L2 0.9\n.end\n";
        let n = net(text);
        for (name, stays) in [("l1", true), ("l2", true), ("l3", false)] {
            let k = find_part(&n, name).expect("inductor");
            for f in faults(&n, &[k], &[FaultKind::Open, FaultKind::Short], 0.2) {
                let after = apply(&n, &f);
                let kind = after.elements[k].kind;
                assert_eq!(kind, if stays { 'l' } else { 'r' }, "{}", f.label());
                assert_eq!(after.elements.len() - n.elements.len(), usize::from(stays));
            }
        }
    }

    #[test]
    fn three_pin_part_has_three_opens_and_three_shorts() {
        let n = net(BJT);
        let q = find_part(&n, "q1").expect("Q1");
        let f = faults(&n, &[q], &[FaultKind::Short, FaultKind::Open], 0.2);
        assert_eq!(
            labels(&f),
            [
                "Q1 open pin 1",
                "Q1 open pin 2",
                "Q1 open pin 3",
                "Q1 short pins 1-2",
                "Q1 short pins 1-3",
                "Q1 short pins 2-3",
            ]
        );
    }

    #[test]
    fn short_skips_pins_on_one_net() {
        // Collector and base on one net: no fault for that pair.
        let n = net("t\nV1 c 0 5\nQ1 c c 0 qn\n.model qn npn\n.end\n");
        let f = faults(&n, &[1], &[FaultKind::Short], 0.2);
        assert_eq!(labels(&f), ["Q1 short pins 1-3", "Q1 short pins 2-3"]);
    }

    #[test]
    fn open_pin_moves_the_pin_and_adds_a_resistor() {
        let n = net(BJT);
        let f = faults(&n, &[2], &[FaultKind::Open], 0.2);
        let v = apply(&n, &f[1]);
        assert_eq!(v.elements[2].nodes, ["c", "robust_fault.q1.2", "0"]);
        let r = v.elements.last().expect("added");
        assert_eq!(
            (r.kind, r.nodes.clone(), r.args.clone()),
            (
                'r',
                vec!["robust_fault.q1.2".into(), "b".into()],
                vec!["1e12".into()]
            )
        );
        assert_eq!(n.elements.len() + 1, v.elements.len());
    }

    #[test]
    fn mosfet_bulk_follows_the_source() {
        let n = net("t\nV1 d 0 5\nM1 d g s s nm\nR1 s 0 1k\nR2 g 0 1k\n.model nm nmos\n.end\n");
        let f = faults(&n, &[1], &[FaultKind::Open, FaultKind::Short], 0.2);
        assert_eq!(
            labels(&f),
            [
                "M1 open pin 1",
                "M1 open pin 2",
                "M1 open pin 3",
                "M1 short pins 1-2",
                "M1 short pins 1-3",
                "M1 short pins 2-3",
            ]
        );
        let v = apply(&n, &f[2]);
        assert_eq!(v.elements[1].nodes[2], v.elements[1].nodes[3]);
        assert_eq!(v.elements[1].nodes[2], "robust_fault.m1.3");
    }

    #[test]
    fn sources_are_not_default_parts() {
        let n = net("t\nV1 a 0 1\nI1 a 0 1m\nR1 a 0 1k\nK1 l1 l2 0.5\n.end\n");
        assert_eq!(default_parts(&n), [2]);
    }

    #[test]
    fn drift_scales_values_and_source_levels() {
        let n = net(concat!(
            "t\nR1 a 0 10k\nV1 a 0 dc 2 ac 1 0\nV2 b 0 pulse(0 5 1m 1n 1n 1 2)\n",
            "V3 c 0 sin(1 2 1k)\nI1 d 0 pwl(0 1m 1 2m)\nC1 a 0 1u\nR2 b 0 1k\nR3 c 0 1k\nR4 d 0 1k\n.end\n"
        ));
        let parts: Vec<usize> = (0..6).collect();
        let f = faults(&n, &parts, &[FaultKind::Drift], 0.5);
        assert_eq!(f.len(), 12);
        assert_eq!(f[0].label(), "R1 drift +50%");
        assert_eq!(f[1].label(), "R1 drift -50%");
        let args = |k: usize| apply(&n, &f[k]).elements[f[k].element].args.clone();
        assert_eq!(args(0), ["1.5e4"]);
        assert_eq!(args(1), ["5e3"]);
        assert_eq!(args(2), ["dc", "3e0", "ac", "1", "0"]);
        assert_eq!(
            args(4),
            ["pulse", "(", "0e0", "7.5e0", "1m", "1n", "1n", "1", "2", ")"]
        );
        assert_eq!(args(6), ["sin", "(", "1.5e0", "3e0", "1k", ")"]);
        assert_eq!(args(8), ["pwl", "(", "0", "1.5e-3", "1", "3e-3", ")"]);
        assert_eq!(args(10), ["1.5e-6"]);
    }

    /// LoHuWiKa#127 R1: the label shows the percentage as given.
    #[test]
    fn drift_label_shows_the_percentage_as_given() {
        let n = net("t\nV1 a 0 1\nR1 a 0 1k\n.end\n");
        for (percent, up, down) in [
            (7.0, "R1 drift +7%", "R1 drift -7%"),
            (5.5, "R1 drift +5.5%", "R1 drift -5.5%"),
            (0.1, "R1 drift +0.1%", "R1 drift -0.1%"),
            (33.3, "R1 drift +33.3%", "R1 drift -33.3%"),
            (99.99, "R1 drift +99.99%", "R1 drift -99.99%"),
        ] {
            let f = faults(&n, &[1], &[FaultKind::Drift], percent / 100.0);
            assert_eq!(labels(&f), [up, down], "{percent}");
        }
    }

    /// LoHuWiKa#127 R2: drift of an interference source scales only its level; harmonic
    /// orders, percentages, phases, dips, frequency stay.
    #[test]
    fn drift_of_mains_scales_only_rms() {
        let n = net(
            "t\nV1 in 0 mains(rms=230 f=50 harm=(3 5 0) dips=(0.1 0.1 50))\nR1 in 0 1k\n.end\n",
        );
        let f = faults(&n, &[0], &[FaultKind::Drift], 0.2);
        let args = |k: usize| apply(&n, &f[k]).elements[0].args.clone();
        let want = |rms: &str| {
            [
                "mains", "(", "rms", "=", rms, "f", "=", "50", "harm", "=", "(", "3", "5", "0",
                ")", "dips", "=", "(", "0.1", "0.1", "50", ")", ")",
            ]
            .map(str::to_owned)
            .to_vec()
        };
        assert_eq!(args(0), want("2.76e2"));
        assert_eq!(args(1), want("1.84e2"));
    }

    /// LoHuWiKa#127: negative of the old token-wise scaling: the harmonic order 3 became 3.6.
    #[test]
    fn drift_keeps_harmonic_orders() {
        let n = net("t\nV1 in 0 mains(rms=230 harm=(3 5 0))\nR1 in 0 1k\n.end\n");
        for fault in faults(&n, &[0], &[FaultKind::Drift], 0.2) {
            let args = apply(&n, &fault).elements[0].args.clone();
            let harm = args.iter().position(|t| t == "harm").expect("harm");
            assert_eq!(args[harm + 2..harm + 7], ["(", "3", "5", "0", ")"]);
        }
    }

    /// LoHuWiKa#127 R2: the level keys of every function; a missing level with a non-zero
    /// default is added.
    #[test]
    fn drift_of_interference_functions_scales_their_levels() {
        for (line, up) in [
            ("mains(f=60)", "mains ( f = 60 rms = 2.76e2 )"),
            (
                "eft(level=1k rep=5k delay=1m)",
                "eft ( level = 1.2e3 rep = 5k delay = 1m )",
            ),
            (
                "surge(level=1k scale=1.06)",
                "surge ( level = 1.2e3 scale = 1.06 )",
            ),
            ("esd(level=4k delay=1m)", "esd ( level = 4.8e3 delay = 1m )"),
            (
                "rfam(level=10 f=10meg fm=1k depth=0.8)",
                "rfam ( level = 1.2e1 f = 10meg fm = 1k depth = 0.8 )",
            ),
            (
                "wifi(burst=1m duty=30)",
                "wifi ( burst = 1m duty = 30 amp = 1.2e0 )",
            ),
            (
                "telegraph(seed=3 ton=1m toff=2m low=1 high=5)",
                "telegraph ( seed = 3 ton = 1m toff = 2m low = 1.2e0 high = 6e0 )",
            ),
            (
                "telegraph(seed=3 ton=1m toff=2m)",
                "telegraph ( seed = 3 ton = 1m toff = 2m high = 1.2e0 )",
            ),
        ] {
            let n = net(&format!("t\nV1 in 0 {line}\nR1 in 0 1k\n.end\n"));
            let f = faults(&n, &[0], &[FaultKind::Drift], 0.2);
            assert_eq!(apply(&n, &f[0]).elements[0].args.join(" "), up, "{line}");
        }
    }

    #[test]
    fn drift_skips_parts_without_value() {
        let n = net("t\nV1 a 0 1\nD1 a 0 dm\n.model dm d\n.end\n");
        assert!(faults(&n, &[1], &[FaultKind::Drift], 0.2).is_empty());
    }

    #[test]
    fn replace_keeps_the_name() {
        let n = net("t\nV1 a 0 1\nR1 a 0 1k\n.end\n");
        let f = faults(&n, &[0], &[FaultKind::Short], 0.2);
        let v = apply(&n, &f[0]);
        assert_eq!(
            (v.elements[0].kind, v.elements[0].name.as_str()),
            ('r', "v1")
        );
        assert_eq!(v.elements[0].args, ["1e-3"]);
    }

    #[test]
    fn kind_names_round_trip_and_reject_others() {
        for k in [FaultKind::Open, FaultKind::Short, FaultKind::Drift] {
            assert_eq!(FaultKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(FaultKind::parse("Open"), None);
        assert_eq!(FaultKind::parse(""), None);
    }

    #[test]
    fn unknown_part_is_none() {
        let n = net("t\nR1 a 0 1k\n.end\n");
        assert_eq!(find_part(&n, "R1"), Some(0));
        assert_eq!(find_part(&n, "R9"), None);
    }
}
