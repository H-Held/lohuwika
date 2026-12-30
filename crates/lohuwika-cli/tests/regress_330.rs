// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#330: a charged capacitor feeds a B load through a diode with `rs` and `cjo`. With
//! `uic` the inner node of the diode starts at 0 V and reaches `v(sc)` in the first step. The
//! extrapolated Newton start of the second step put the junction 4.5 V forward: 1e39 S, and
//! Newton stopped at 1e10 V. Reference: ngspice-47, `bak1` 3.669 V, `bakm` 4.799 V; limit 1 %.

use crate::support;

use support::{cli, meas_value, Scratch, Table, SOLVERS};

/// `runaway.cir` of the ticket.
const RUNAWAY: &str = "Step control runs away\n\
    .model ss34 d(is=2e-6 n=1.05 rs=0.04 cjo=300p)\n\
    V5 v5 0 PWL(0 5.15 1 5.15 1.001 0)\n\
    R14 bak sc 22\n\
    D12 sc bak ss34\n\
    Csc sc 0 0.45\n\
    .ic V(sc)=4.7 V(bak)=4.8 V(v5)=5.15\n\
    Cb bak 0 1m\n\
    Bl bak 0 I=min(max(v(bak) - 1, 0), 1)*0.3\n\
    .tran 0.2m 3 0 0.2m uic\n\
    .meas tran bak1 MIN V(bak) from=0.9 to=1.05\n\
    .meas tran bakm MAX V(bak) from=0 to=3\n\
    .end\n";

/// Highest source voltage of the circuit.
const SOURCE: f64 = 5.15;

/// `RUNAWAY` with every line that starts with `start` replaced by `line`, and `options` before
/// `.end`.
fn netlist(start: &str, line: &str, options: &str) -> String {
    let mut text = String::new();
    for l in RUNAWAY.lines() {
        if !start.is_empty() && l.starts_with(start) {
            text += line;
        } else if l == ".end" {
            text += options;
            text += l;
        } else {
            text += l;
        }
        text.push('\n');
    }
    text
}

/// `bak1`, `bakm` and the highest `v(bak)` of a run of `text` with `args`.
fn run(text: &str, args: &[&str]) -> (f64, f64, f64) {
    let mut s = Scratch::new();
    let net = s.write("runaway.cir", text);
    let r = cli(&[&["run", net.as_str()], args].concat());
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    let highest = t.col("v(bak)").iter().copied().fold(f64::MIN, f64::max);
    (
        meas_value(&r.err, "bak1"),
        meas_value(&r.err, "bakm"),
        highest,
    )
}

/// `value` within 1 % of `reference`.
fn near(value: f64, reference: f64) -> bool {
    (value - reference).abs() <= 0.01 * reference
}

/// The ngspice values within 1 %, and `v(bak)` never above the highest source.
fn physical((bak1, bakm, highest): (f64, f64, f64)) -> bool {
    near(bak1, 3.669) && near(bakm, 4.799) && highest < SOURCE
}

#[test]
fn runaway_gives_the_ngspice_values() {
    // R1, R2: both solvers, automatic step. Before the fix: bakm 2.0e10 V, 2.8e9 V with gear.
    for options in SOLVERS {
        let got = run(&netlist("", "", options), &[]);
        assert!(physical(got), "{options}: {got:?}");
    }
}

#[test]
fn runaway_without_r14_runs() {
    // R3. Before the fix: `MNA singular or ill-conditioned matrix (t=0 s, dt=9.54e-11 s)`.
    for options in SOLVERS {
        let got = run(&netlist("R14 ", "", options), &[]);
        assert!(near(got.1, 4.80) && got.2 < SOURCE, "{options}: {got:?}");
    }
}

#[test]
fn runaway_edge_cases() {
    // Diode without `rs` and `cjo`, and fixed steps: these ran before and must stay.
    let ideal = ".model ss34 d(is=2e-6 n=1.05)";
    let got = run(&netlist(".model ", ideal, ""), &[]);
    assert!(physical(got), "rs=0 cjo=0: {got:?}");
    let got = run(&netlist("", "", ""), &["--fixed-step"]);
    assert!(physical(got), "--fixed-step: {got:?}");
}

/// Negative: the check of the values sees the wrong result of the old program.
#[test]
fn the_values_check_finds_the_runaway() {
    assert!(physical((3.66912, 4.8, 4.8)));
    assert!(!physical((4.43391e7, 1.99969e10, 1.99969e10)));
    // 2 % off, or above the source.
    assert!(!physical((3.669 * 1.02, 4.8, 4.8)));
    assert!(!physical((3.669, 4.8, 5.2)));
}

/// Negative (R2): a B load without a real solution stops with the cause and writes no table.
#[test]
fn a_load_without_solution_stops() {
    let mut s = Scratch::new();
    let text = netlist("Bl ", "Bl bak 0 I=sqrt(v(bak) - 5)", "");
    let net = s.write("nosolution.cir", &text);
    let out = s.path("x.csv");
    let r = cli(&["run", &net, "-o", &out.to_string_lossy()]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err.contains(
            "nosolution.cir: error: simulation failed: MNA has NaN or infinite coefficients (t=0 s"
        ),
        "{}",
        r.err
    );
    assert!(!out.exists());
    assert!(r.out.is_empty());
}

/// Negative (R3): without R14 and with the load between two nets off ground the netlist stops.
#[test]
fn a_floating_load_stops() {
    let mut s = Scratch::new();
    let text = netlist("R14 ", "", "")
        .replace("Cb bak 0 ", "Cb fl fm ")
        .replace("Bl bak 0 ", "Bl fl fm ");
    let net = s.write("floating.cir", &text);
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err
            .contains("error: nodes 'fl', 'fm' have no DC path to ground (floating)"),
        "{}",
        r.err
    );
    assert!(r.out.is_empty());
}
