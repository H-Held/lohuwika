// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#331: `K` (coupled inductors) and `F` (current-controlled current source).
//!
//! R3: the netlists in `tests/data/k_f/` against ngspice 47 (`gen_ngspice.sh`, tight
//! tolerances, header line with version and command). Limit (ticket R3): 1 % of the reference
//! value where it is at least 1 % of the largest value of its column, 1 % of that largest value
//! elsewhere (zero crossings, the edges of the pulse).

use std::fs;
use std::path::Path;

use lohuwika_core::sim::circuit::SimResult;
use lohuwika_spice::import::{
    build_simulation, changed_values, AcSweep, ImportError, ImportOptions, Simulation,
};
use lohuwika_spice::netlist::{flatten, read_spice_text, FlatNetlist, FlattenOptions, ReadOptions};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/k_f");
const LIMIT: f64 = 0.01;

fn flat(text: &str) -> FlatNetlist {
    let deck = read_spice_text(text, ".", "x.cir", &ReadOptions::default());
    flatten(&deck, &FlattenOptions::default())
}

fn build(text: &str) -> Result<Simulation, ImportError> {
    build_simulation(&flat(text), &ImportOptions::default())
}

fn rejected(text: &str) -> String {
    match build(text) {
        Ok(_) => panic!("netlist was accepted:\n{text}"),
        Err(e) => e.to_string(),
    }
}

fn netlist(name: &str) -> String {
    fs::read_to_string(Path::new(DATA).join(name)).expect("netlist")
}

fn run(text: &str) -> SimResult {
    let sim = build(text).expect("netlist accepted");
    sim.circuit.run(&sim.settings).expect("run")
}

/// Values of `v(<node>)` or `i(<source>)` per sample.
fn column(r: &SimResult, name: &str) -> Vec<f64> {
    if let Some(node) = name.strip_prefix("v(").and_then(|n| n.strip_suffix(')')) {
        let k = r.nodes.iter().position(|n| n == node).expect("node");
        r.samples.iter().map(|s| s.volts[k]).collect()
    } else {
        let k = r.currents.iter().position(|c| c == name).expect("current");
        r.samples.iter().map(|s| s.amps[k]).collect()
    }
}

/// ngspice table after the header lines: scale, then one column per vector. Checks the
/// first line: `# ngspice <version>, <netlist>, <command>`.
fn reference(name: &str) -> Vec<Vec<f64>> {
    let text = fs::read_to_string(Path::new(DATA).join(name)).expect("reference");
    let head = text.lines().next().unwrap_or("");
    assert!(
        head.starts_with("# ngspice 47, "),
        "header of {name}: {head}"
    );
    text.lines()
        .skip(2)
        .map(|l| {
            l.split_whitespace()
                .map(|v| v.parse().expect("number"))
                .collect()
        })
        .collect()
}

/// `y` over `x` at `at`, linear between the points (`x` ascending).
fn interpolate(x: &[f64], y: &[f64], at: f64) -> f64 {
    let i = x.partition_point(|&v| v < at).clamp(1, x.len() - 1);
    y[i - 1] + (y[i] - y[i - 1]) * (at - x[i - 1]) / (x[i] - x[i - 1])
}

/// Pairs (LoHuWiKa, ngspice) that break the limit, one line each.
fn deviations(what: &str, pairs: &[(f64, f64)]) -> Vec<String> {
    let full = pairs.iter().map(|p| p.1.abs()).fold(0.0, f64::max);
    pairs
        .iter()
        .filter(|(m, n)| {
            let scale = if n.abs() >= 0.01 * full {
                n.abs()
            } else {
                full
            };
            (m - n).abs() > LIMIT * scale
        })
        .map(|(m, n)| format!("{what}: {m} against ngspice {n}"))
        .collect()
}

/// Deviations of the transient of `text` from the reference `table` with these columns, at
/// every sample of the run. The reference is interpolated: its steps are several times finer
/// at the edges, so its interpolation error stays far below the limit; interpolating the
/// coarser run instead would measure that error (1.5 % during the 10 ns edge, where
/// `v(b) = 0.2 V * t^2 / (2 tau T)` bends).
fn transient_deviations(text: &str, table: &str, names: &[&str]) -> Vec<String> {
    let r = run(text);
    let rows = reference(table);
    let time: Vec<f64> = rows.iter().map(|row| row[0]).collect();
    let mut d = Vec::new();
    for (k, name) in names.iter().enumerate() {
        let want: Vec<f64> = rows.iter().map(|row| row[k + 1]).collect();
        let pairs: Vec<(f64, f64)> = column(&r, name)
            .iter()
            .zip(&r.samples)
            .map(|(&got, s)| (got, interpolate(&time, &want, s.time)))
            .collect();
        d.extend(deviations(name, &pairs));
    }
    d
}

/// Deviations of `v(b)` in `.ac` from the reference (columns frequency, real, imaginary).
fn ac_deviations(text: &str, table: &str) -> Vec<String> {
    let sim = build(text).expect("netlist accepted");
    let ac: &AcSweep = sim.ac.as_ref().expect(".ac");
    let b = sim
        .circuit
        .node_names()
        .iter()
        .position(|n| n == "b")
        .expect("b")
        - 1;
    let linear = sim.circuit.small_signal(&sim.settings).expect("bias point");
    let mut points = Vec::new();
    linear
        .sweep(&ac.stimulus, &ac.frequencies, &mut |hz, x| {
            points.push((hz, x[b]))
        })
        .expect("ac run");
    let rows = reference(table);
    assert_eq!(points.len(), rows.len(), "frequencies");
    let mut re = Vec::new();
    let mut im = Vec::new();
    for (p, row) in points.iter().zip(&rows) {
        assert!(
            (p.0 - row[0]).abs() <= 1e-9 * row[0],
            "{} against {}",
            p.0,
            row[0]
        );
        re.push((p.1.re, row[1]));
        im.push((p.1.im, row[2]));
    }
    let mut d = deviations("re v(b)", &re);
    d.extend(deviations("im v(b)", &im));
    d
}

fn summary(d: &[String]) -> String {
    format!("{} deviations, first: {:?}", d.len(), &d[..d.len().min(3)])
}

/// C5 (R1, R3): transformer of the ticket, primary and secondary.
#[test]
fn c5_k_transient_matches_ngspice() {
    let d = transient_deviations(
        &netlist("k.cir"),
        "k.ngspice.txt",
        &["v(b)", "i(la)", "i(lv)"],
    );
    assert!(d.is_empty(), "{}", summary(&d));
}

/// C6: the same comparison with `k = 0.4` fails.
#[test]
fn c6_other_k_leaves_the_band() {
    let text = netlist("k.cir");
    let other = text.replace("K1 La Lv 0.2", "K1 La Lv 0.4");
    assert_ne!(other, text);
    let d = transient_deviations(&other, "k.ngspice.txt", &["v(b)", "i(la)", "i(lv)"]);
    assert!(!d.is_empty(), "k = 0.4 within 1 % of k = 0.2");
}

/// R1, R3: `.ac` of the transformer, and negative k.
#[test]
fn k_ac_matches_ngspice() {
    let text = netlist("k_ac.cir");
    let d = ac_deviations(&text, "k_ac.ngspice.txt");
    assert!(d.is_empty(), "{}", summary(&d));
    let inverse = text.replace("K1 La Lv 0.2", "K1 La Lv -0.2");
    assert!(!ac_deviations(&inverse, "k_ac.ngspice.txt").is_empty());
}

/// R2, R3: current mirror of the ticket in `.tran`.
#[test]
fn f_transient_matches_ngspice() {
    let text = netlist("f.cir");
    let d = transient_deviations(&text, "f.ngspice.txt", &["v(b)", "i(vs)"]);
    assert!(d.is_empty(), "{}", summary(&d));
    let other = text.replace("F1 0 b Vs 2", "F1 0 b Vs 2.1");
    assert!(!transient_deviations(&other, "f.ngspice.txt", &["v(b)"]).is_empty());
}

/// R2, R3: F in `.ac`, the gain and the RC behind it.
#[test]
fn f_ac_matches_ngspice() {
    let text = netlist("f_ac.cir");
    let d = ac_deviations(&text, "f_ac.ngspice.txt");
    assert!(d.is_empty(), "{}", summary(&d));
    let other = text.replace("F1 0 b Vs 2", "F1 0 b Vs 1.9");
    assert!(!ac_deviations(&other, "f_ac.ngspice.txt").is_empty());
}

/// R2: F in `.op`.
#[test]
fn f_operating_point() {
    let sim = build("t\nV1 a 0 1\nVs a m 0\nR1 m 0 1k\nF1 0 b Vs 2\nR2 b 0 1k\n.op\n.end\n")
        .expect("netlist accepted");
    let lohuwika_core::sim::circuit::OpOutcome::Converged(op) =
        sim.circuit.operating_point(&sim.settings).expect("op")
    else {
        panic!("linear circuit converges");
    };
    let b = op.voltages.iter().find(|v| v.0 == "b").expect("b").1;
    assert!((b - 2.0).abs() < 1e-6, "{b}");
}

/// Edge cases: K and F inside a subcircuit, with `.param`, and a top-level K on the
/// inductors of an instance. Before the lines they name.
#[test]
fn k_and_f_in_subcircuits_with_params() {
    let text = "t
.param kc=0.2 g=2
.subckt xfmr p s
K1 La Lv {kc}
La p 0 10u
Lv s 0 10u
.ends
.subckt mirror in out
F1 0 out Vs {g}
Vs in m 0
R1 m 0 1k
.ends
V1 a 0 PULSE(0 1 1u 10n 10n 5u 20u)
X1 a b xfmr
R1 b 0 50
V2 c 0 1
X2 c d mirror
R2 d 0 1k
.tran 10n 3u
.end
";
    let r = run(text);
    let last = |name: &str| *column(&r, name).last().expect("sample");
    assert!((last("v(b)") - 0.2).abs() < 1e-3, "{}", last("v(b)"));
    assert!((last("v(d)") - 2.0).abs() < 1e-6, "{}", last("v(d)"));
    // The same K at top level on the flattened names.
    let top = text
        .replace("K1 La Lv {kc}\n", "")
        .replace("R1 b 0 50\n", "R1 b 0 50\nK9 L.x1.La L.x1.Lv {kc}\n");
    let r2 = run(&top);
    assert_eq!(column(&r2, "v(b)"), column(&r, "v(b)"));
    // Negative: a K of another subcircuit does not see the inductors of this one.
    let other = text
        .replace("K1 La Lv {kc}\n", "")
        .replace("F1 0 out Vs {g}\n", "F1 0 out Vs {g}\nK1 La Lv {kc}\n");
    assert_eq!(
        rejected(&other),
        "x.cir:9: error E1482: k.x2.k1: no inductor 'l.x2.la' in the netlist"
    );
    // Negative: a parameter that gives |k| >= 1.
    assert_eq!(
        rejected(&text.replace("kc=0.2", "kc=1.2")),
        "x.cir:4: error E1481: k.x1.k1: coupling factor 1.2 must be above -1 and below 1"
    );
}

/// `.step` of an inductance with K: a new value of a coupled inductor needs a new import
/// (the mutual inductance changes too); a free inductor takes the new value in place.
#[test]
fn stepped_coupled_inductor_is_imported_again() {
    let text = |lv: &str, k: &str| {
        format!(
            "t\nV1 a 0 1\nR0 a p 1\nLa p 0 10u\nLv b 0 {lv}\nR1 b 0 50\n{k}.tran 1u 10u\n.end\n"
        )
    };
    let (old, new) = (
        flat(&text("10u", "K1 La Lv 0.2\n")),
        flat(&text("40u", "K1 La Lv 0.2\n")),
    );
    let changed = changed_values(&old, &new).expect("only a value changed");
    let mut sim = build_simulation(&old, &ImportOptions::default()).expect("netlist");
    assert!(
        !sim.set_values(&changed),
        "coupled inductor changed in place"
    );
    let (old, new) = (flat(&text("10u", "")), flat(&text("40u", "")));
    let changed = changed_values(&old, &new).expect("only a value changed");
    let mut sim = build_simulation(&old, &ImportOptions::default()).expect("netlist");
    assert!(sim.set_values(&changed), "free inductor");
}

/// R4: K and F add their devices after all other elements; the device order of the rest
/// stays.
#[test]
fn other_elements_keep_their_device_order() {
    let base =
        "t\nV1 a 0 1\nVs a m 0\nR1 m 0 1k\nR2 b 0 1k\nLa a 0 1u\nLv b 0 1u\n.tran 1u 10u\n.end\n";
    let with = base.replace("R2 b 0 1k\n", "F1 0 b Vs 2\nK1 La Lv 0.5\nR2 b 0 1k\n");
    let (a, b) = (
        build(base).expect("base"),
        build(&with).expect("with K and F"),
    );
    assert_eq!(
        b.circuit.devices(),
        a.circuit.devices() + 1,
        "F adds one device, K none"
    );
    assert_eq!(a.circuit.node_names(), b.circuit.node_names());
    for d in 0..a.circuit.devices() {
        assert_eq!(a.element_of(d), b.element_of(d), "device {d}");
    }
    assert_eq!(b.element_of(a.circuit.devices()), Some(("f1", "f")));
}
