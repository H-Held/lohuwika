// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#331: `K` (coupled inductors) and `F` (current-controlled current source) in
//! netlists, through `lohuwika run` (checks C1 to C4 of the ticket). The comparison with
//! ngspice is in `lohuwika-spice/tests/netlist_k_f.rs`.

mod support;

use support::{cli, Run, Scratch, Table, SOLVERS};

/// `k.cir` of the ticket without `K1` and `.end`.
const K_HEAD: &str = "* k
V1 a 0 PULSE(0 1 1u 10n 10n 5u 20u)
La a 0 10u
Lv b 0 10u
R1 b 0 50
";

/// `f.cir` of the ticket without `F1` and `.end`.
const F_HEAD: &str = "* f
V1 a 0 1
Vs a m 0
R1 m 0 1k
";

fn run(text: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", text);
    let mut r = cli(&["run", &path]);
    r.err = r.err.replace(&path, "t.cir");
    r
}

fn table(text: &str) -> Table {
    let r = run(text);
    assert_eq!(r.code, 0, "{}", r.err);
    Table::parse(&r.out)
}

/// Netlist of `k.cir` with this K line, `.tran` and solver line.
fn k_netlist(k_line: &str, solver: &str) -> String {
    format!("{K_HEAD}{k_line}\n{solver}.tran 10n 20u\n.end\n")
}

fn f_netlist(f_line: &str, solver: &str) -> String {
    format!("{F_HEAD}{f_line}\nR2 b 0 1k\n{solver}.tran 1u 10u\n.end\n")
}

/// C1: after the edge at 1 us the secondary settles at `k * sqrt(Lv / La) * 1 V` = 0.2 V
/// with the time constant `Lv (1 - k^2) / R1` = 0.192 us; at 3 us that is 1e-4 off.
#[test]
fn c1_secondary_takes_k_times_the_primary_voltage() {
    for solver in SOLVERS {
        let t = table(&k_netlist("K1 La Lv 0.2", solver));
        for at in [3e-6, 5e-6] {
            let v = t.at("v(b)", at);
            assert!((v - 0.2).abs() <= 0.02 * 0.2, "{solver}t={at}: {v}");
        }
        // Before the edge nothing is coupled in.
        assert!(t.at("v(b)", 0.9e-6).abs() < 1e-9);
        // Negative k: the same voltage with the other sign.
        let t = table(&k_netlist("K1 La Lv -0.2", solver));
        let v = t.at("v(b)", 3e-6);
        assert!((v + 0.2).abs() <= 0.02 * 0.2, "{solver}: {v}");
    }
}

/// C1 negative: without the K line the secondary stays at 0 V (the coupling is not a
/// side effect of the two inductors).
#[test]
fn c1_without_k_the_secondary_stays_at_zero() {
    let t = table(&k_netlist("", ""));
    let peak = t.col("v(b)").iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    assert!(peak < 1e-12, "{peak}");
}

/// C2: bad K lines give exit code 1 and one line with file, line, code and `k1`.
#[test]
fn c2_bad_k_lines_are_rejected() {
    let cases = [
        (
            "K1 La Lv 1.5",
            "error E1481: k1: coupling factor 1.5 must be above -1 and below 1",
        ),
        (
            "K1 La Lv -1",
            "error E1481: k1: coupling factor -1 must be above -1 and below 1",
        ),
        (
            "K1 La Lx 0.2",
            "error E1482: k1: no inductor 'lx' in the netlist",
        ),
        (
            "K1 La R1 0.2",
            "error E1482: k1: no inductor 'r1' in the netlist",
        ),
        (
            "K1 La Lv abc",
            "error E1480: k1: coupling factor 'abc' is not a number",
        ),
        ("K1 La La 0.2", "error E1483: k1: inductor 'la' is named twice"),
        (
            "K1 La 0.2",
            "error E1485: k1: expected two inductors and a coupling factor",
        ),
        (
            "K1 La Lv Lw 0.2",
            "error E1486: k1: 3 inductors in one K line; only two are supported, write one K line per pair",
        ),
    ];
    for (line, message) in cases {
        let r = run(&k_netlist(line, ""));
        assert_eq!(r.code, 1, "{line}");
        assert_eq!(r.err, format!("t.cir:6: {message}\n"), "{line}");
        assert!(r.out.is_empty(), "{line}: no table");
    }
    let r = run(&k_netlist("K1 La Lv 0.2\nK2 Lv La 0.3", ""));
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "t.cir:7: error E1484: k2: inductors 'lv' and 'la' are coupled already by k1\n"
    );
}

/// C3: `F1 0 b Vs 2` drives 2 * 1 mA into R2: v(b) = 2.0 V.
#[test]
fn c3_f_mirrors_twice_the_sensed_current() {
    for solver in SOLVERS {
        let t = table(&f_netlist("F1 0 b Vs 2", solver));
        for v in t.col("v(b)") {
            assert!((v - 2.0).abs() <= 0.001 * 2.0, "{solver}: {v}");
        }
        // Swapped nodes turn the sign.
        let t = table(&f_netlist("F1 b 0 Vs 2", solver));
        let v = t.at("v(b)", 5e-6);
        assert!((v + 2.0).abs() <= 0.001 * 2.0, "{solver}: {v}");
    }
}

/// C3 in `.op` and `.ac`.
#[test]
fn c3_f_in_op_and_ac() {
    let op = run(&format!("{F_HEAD}F1 0 b Vs 2\nR2 b 0 1k\n.op\n.end\n"));
    assert_eq!(op.code, 0, "{}", op.err);
    let line = op
        .out
        .lines()
        .find(|l| l.starts_with("v(b),"))
        .expect("v(b)");
    let v: f64 = line
        .split(',')
        .nth(1)
        .expect("value")
        .parse()
        .expect("number");
    assert!((v - 2.0).abs() <= 0.001 * 2.0, "{v}");
    let ac = "* f ac\nV1 a 0 dc 0 ac 1\nVs a m 0\nR1 m 0 1k\nF1 0 b Vs 2\nR2 b 0 1k\n.ac dec 1 1k 10k\n.end\n";
    let t = table(ac);
    for db in t.col("mag_db(b)") {
        // 20 log10(2) dB.
        assert!((db - 6.020_599_913).abs() < 1e-6, "{db}");
    }
}

/// C4: an F line with an unknown or wrong control gives exit code 1 with file, line and
/// `f1`.
#[test]
fn c4_bad_f_lines_are_rejected() {
    let cases = [
        (
            "F1 0 b Vx 2",
            "error E1487: f1: no voltage source 'vx' in the netlist",
        ),
        (
            "F1 0 b R1 2",
            "error E1487: f1: no voltage source 'r1' in the netlist",
        ),
        ("F1 0 b Vs x2", "error E1488: f1: gain 'x2' is not a number"),
        (
            "F1 0 b Vs",
            "error E1489: f1: expected two nodes, a voltage source and a gain",
        ),
        (
            "F1 0 b Vs 2 3",
            "error E1489: f1: expected two nodes, a voltage source and a gain",
        ),
    ];
    for (line, message) in cases {
        let r = run(&f_netlist(line, ""));
        assert_eq!(r.code, 1, "{line}");
        assert_eq!(r.err, format!("t.cir:5: {message}\n"), "{line}");
        assert!(r.out.is_empty(), "{line}: no table");
    }
}
