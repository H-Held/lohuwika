// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#064: DC sweep `.dc` and `.meas dc`.

use crate::support;

use support::{cli, meas_value, Run, Scratch};

/// A CSV by rows.
struct Table {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Table {
    fn parse(csv: &str) -> Self {
        let mut lines = csv.lines();
        let head = lines.next().expect("header");
        let row = |l: &str| l.split(',').map(|v| v.parse().expect("number")).collect();
        Self {
            names: head.split(',').map(str::to_owned).collect(),
            rows: lines.map(row).collect(),
        }
    }
}

const DIVIDER: &str = "t\nV1 in 0 10\nR1 in mid 1k\nR2 mid 0 1k\n";

/// `run` of `text` with the options `more`; the file is called `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let mut args = vec!["run", f.as_str()];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// Exit code 0 and the table.
fn table(text: &str) -> (Table, Run) {
    let r = run(text, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    (Table::parse(&r.out), r)
}

/// Exit code 1, exactly this message and no output.
fn refused(text: &str, message: &str) {
    let r = run(text, &[]);
    let line = format!("{message}\n");
    assert_eq!(
        (r.code, r.err.as_str(), r.out.as_str()),
        (1, line.as_str(), "")
    );
}

#[test]
fn c1_c5_c9_divider() {
    let (t, r) = table(&format!(
        "{DIVIDER}.dc V1 0 10 1\n.meas dc vmax max v(mid)\n.meas dc half find {{v(mid)/2}} at=5\n\
         .meas dc where when v(mid) val=2.25 rise=1\n.check vmax min=4.9999 max=5.0001\n"
    ));
    assert_eq!(t.names, ["v1", "v(in)", "v(mid)", "i(v1)"]);
    assert_eq!(t.rows.len(), 11);
    for (k, row) in t.rows.iter().enumerate() {
        let v = k as f64;
        assert_eq!((row[0], row[1]), (v, v));
        assert!((row[2] - v / 2.0).abs() <= 1e-9 * v, "{row:?}");
    }
    for (name, value) in [("vmax", 5.0), ("half", 1.25), ("where", 4.5)] {
        assert!((meas_value(&r.err, name) - value).abs() < 1e-6, "{name}");
    }
    assert_eq!(support::meas_row(&r.err, "where")[2], "V");
}

#[test]
fn a_check_of_a_sweep_fails_with_exit_code_3() {
    let r = run(
        &format!("{DIVIDER}.dc V1 0 10 1\n.meas dc vmax max v(mid)\n.check vmax max=4.9\n"),
        &[],
    );
    assert_eq!(r.code, 3);
    assert!(
        r.err.ends_with("error E1001: 1 of 1 checks failed\n"),
        "{}",
        r.err
    );
}

#[test]
fn c2_diode_current() {
    let (t, _) = table("t\nV1 a 0 0\nD1 a 0 d\n.model d D(is=1e-14 n=1)\n.dc V1 0 0.8 0.01\n");
    assert_eq!(t.rows.len(), 81);
    let row = t
        .rows
        .iter()
        .find(|r| (r[0] - 0.7).abs() < 1e-9)
        .expect("0.7 V");
    assert!((-row[2] / 5.8e-3 - 1.0).abs() < 0.01, "{row:?}");
    assert_eq!(t.rows[80][0], 0.8);
}

#[test]
fn c3_nested_sweep_of_two_sources() {
    let (t, _) = table("t\nV1 a 0 7\nI2 0 b 7\nR1 a b 1k\nR2 b 0 1k\n.dc V1 0 5 1 I2 0 2m 1m\n");
    assert_eq!(t.names, ["v1", "i2", "v(a)", "v(b)", "i(v1)"]);
    assert_eq!(t.rows.len(), 18);
    for (k, row) in t.rows.iter().enumerate() {
        let (v, i) = ((k % 6) as f64, (k / 6) as f64 * 1e-3);
        assert_eq!((row[0], row[1]), (v, i));
        assert!((row[3] - (v + 1e3 * i) / 2.0).abs() < 1e-7, "{row:?}");
    }
}

/// Comparator 0/5 V with a divider to 2.5 V: `v(p)` is 3 V with the output high, 2 V with it
/// low. The input is at the negative side.
fn schmitt(cap: &str, dc: &str) -> f64 {
    let (_, r) = table(&format!(
        "t\nV1 in 0 0\nBo o 0 v=2.5+2.5*tanh((v(p)-v(in))*1000)\nVr r 0 2.5\nR1 r p 10k\n\
         R2 o p 40k\n{cap}.dc V1 {dc}\n.meas dc trip when v(o) val=2.5 cross=1\n"
    ));
    meas_value(&r.err, "trip")
}

#[test]
fn c4_c10_schmitt_trigger_keeps_its_state() {
    for cap in ["C1 p 0 1p\n", ""] {
        let (up, down) = (schmitt(cap, "0 5 0.01"), schmitt(cap, "5 0 -0.01"));
        assert!((up / 3.0 - 1.0).abs() < 0.01, "up {up}");
        assert!((down / 2.0 - 1.0).abs() < 0.01, "down {down}");
    }
}

#[test]
fn switches_follow_the_sweep_with_their_hysteresis() {
    let trip = |dc: &str| {
        let (_, r) = table(&format!(
            "t\nV1 c 0 0\nVb b 0 5\nR1 b o 1k\nS1 o 0 c 0 sw\n\
             .model sw sw(vt=2.5 vh=0.5 ron=1 roff=1e9)\n.dc V1 {dc}\n\
             .meas dc trip when v(o) val=2.5 cross=1\n"
        ));
        meas_value(&r.err, "trip")
    };
    assert!((trip("0 5 0.01") - 3.0).abs() < 0.011);
    assert!((trip("5 0 -0.01") - 2.0).abs() < 0.011);
}

/// `v(x) = v(p) * (1 + v(x)^2)` has no solution above `v(p) = 0.5`.
const NO_SOLUTION: &str = "t\nV1 p 0 0\nB1 0 x i=v(p)*(1+v(x)*v(x))\nR1 x 0 1\n\
                           .dc V1 0 1 0.2\n.meas dc m max v(x)\n";

#[test]
fn c6_a_point_without_solution_ends_the_sweep() {
    let mut s = Scratch::new();
    let net = s.write("nc.cir", NO_SOLUTION);
    let csv = s.path("nc.csv").to_string_lossy().into_owned();
    let r = cli(&["run", &net, "-o", &csv]);
    let start = format!("{net}: error E1041: .dc point 0.6 did not converge (");
    assert_eq!(r.code, 1);
    assert!(r.err.starts_with(&start), "{}", r.err);
    assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    let t = Table::parse(&std::fs::read_to_string(&csv).expect("CSV"));
    let swept: Vec<f64> = t.rows.iter().map(|r| r[0]).collect();
    assert_eq!(swept, [0.0, 0.2, 0.4]);
    assert!((t.rows[2][2] - 0.5).abs() < 1e-6, "{:?}", t.rows[2]);
}

#[test]
fn c7_too_many_points() {
    refused(
        &format!("{DIVIDER}.dc V1 0 10 1e-6\n"),
        "t.cir:5: error E1042: .dc gives 10000001 points, limit 1000000",
    );
    refused(
        &format!("{DIVIDER}V2 x 0 1\nR3 x 0 1\n.dc V1 1 1000 1 V2 0 1000 1\n"),
        "t.cir:7: error E1042: .dc gives 1001000 points, limit 1000000",
    );
}

#[test]
fn c8_unknown_source_or_parameter() {
    for (sweep, text) in [("V9 0 1 0.1", "source 'v9'"), ("R1 0 1 0.1", "source 'r1'")] {
        refused(
            &format!("{DIVIDER}.dc {sweep}\n"),
            &format!("t.cir:5: error E1043: .dc: unknown {text}"),
        );
    }
    refused(
        &format!("{DIVIDER}.dc param rx 0 1 0.1\n"),
        "t.cir:5: error E1043: .dc: unknown parameter 'rx'",
    );
}

#[test]
fn c11_measurements_that_do_not_fit() {
    let net = format!("{DIVIDER}.dc V1 0 10 1\n");
    for (line, text) in [
        (
            "dc m max v(nope)",
            "E1000: .meas m: unknown signal 'v(nope)'",
        ),
        (
            "tran m max v(mid)",
            "E1002: .meas m: only '.meas dc' works with .dc, got 'tran' (line 6)",
        ),
        (
            "dc m max v(mid) to=11",
            "E1002: .meas m: empty window (line 6)",
        ),
        (
            "dc m find v(mid) at=-1",
            "E1002: .meas m: empty window (line 6)",
        ),
        (
            "dc m duty v(mid) val=1",
            "E1002: .meas m: unknown function 'duty' for .meas dc (max, min, avg, rms, pp, find, \
             when) (line 6)",
        ),
        (
            "dc m when v(mid) val=1",
            "E1002: .meas m: when needs val=<v> and one of rise=, fall=, cross=<n> (line 6)",
        ),
    ] {
        refused(
            &format!("{net}.meas {line}\n"),
            &format!("t.cir:6: error {text}"),
        );
    }
    refused(
        &format!("{DIVIDER}.dc V1 0 10 1 temp 0 1 1\n.meas dc m max v(mid)\n"),
        "t.cir:6: error E1002: .meas m: needs a .dc with one source (line 6)",
    );
    let (_, r) = table(&format!("{net}.meas dc m when v(mid) val=7 rise=1\n"));
    assert!(r.err.contains("value not reached"), "{}", r.err);
}

#[test]
fn c12_parameter() {
    let net = "t\n.param rv=5k\nV1 a 0 10\nR1 a mid 1k\nR2 mid 0 {rv}\n";
    let (t, _) = table(&format!("{net}.dc param rv 1k 3k 1k\n"));
    assert_eq!(t.names, ["rv", "v(a)", "v(mid)", "i(v1)"]);
    let mid: Vec<f64> = t.rows.iter().map(|r| r[2]).collect();
    assert_eq!(mid.len(), 3);
    for (got, want) in mid.iter().zip([5.0, 20.0 / 3.0, 7.5]) {
        assert!((got - want).abs() < 1e-6, "{mid:?}");
    }
    // A source inside, the parameter outside, and the other way round.
    let (inner, _) = table(&format!("{net}.dc V1 0 10 5 param rv 1k 3k 1k\n"));
    let (outer, _) = table(&format!("{net}.dc param rv 1k 3k 1k V1 0 10 5\n"));
    assert_eq!((inner.rows.len(), outer.rows.len()), (9, 9));
    for row in &inner.rows {
        let want = row[0] * row[1] / (row[1] + 1e3);
        assert!((row[3] - want).abs() < 1e-6, "{row:?}");
        let same = |o: &&Vec<f64>| (o[0], o[1]) == (row[1], row[0]);
        let other = outer.rows.iter().find(same).expect("same point");
        assert!((other[3] - want).abs() < 1e-6);
    }
}

/// LoHuWiKa#262 C1: the last value of the sweep must not change the bound.
#[test]
fn a_check_uses_the_parameter_of_the_netlist() {
    let net = |dc: &str, max: &str| {
        format!(
            "t\n.param rv=5k\nV1 a 0 10\nR1 a mid 1k\nR2 mid 0 {{rv}}\n.dc param rv {dc}\n\
             .meas dc m max v(mid)\n.check m max={max}\n"
        )
    };
    for dc in ["1k 3k 1k", "3k 1k -1k"] {
        // The highest voltage is 7.5 V.
        let r = run(&net(dc, "{rv/1000}"), &[]);
        assert_eq!(r.code, 3, "{}", r.err);
        let row = r.err.lines().find(|l| l.starts_with("m ")).expect("row");
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        assert_eq!(cells[4], "5", "{row}");
        let r = run(&net(dc, "{rv/500}"), &[]);
        assert_eq!(r.code, 0, "{}", r.err);
    }
}

/// LoHuWiKa#262 C2.
#[test]
fn a_source_and_a_parameter_with_the_same_name() {
    let net = "t\n.param v1=1\nV1 a 0 0\nR1 a 0 {1k*v1}\n";
    let (t, _) = table(&format!("{net}.dc V1 0 1 1 param v1 1 2 1\n"));
    assert_eq!(t.names, ["v1", "param(v1)", "v(a)", "i(v1)"]);
    let points: Vec<_> = t.rows.iter().map(|r| (r[0], r[1])).collect();
    assert_eq!(points, [(0.0, 1.0), (1.0, 1.0), (0.0, 2.0), (1.0, 2.0)]);
    for r in &t.rows {
        assert!((r[3] + r[0] / (1e3 * r[1])).abs() < 1e-9, "{r:?}");
    }
}

#[test]
fn a_parameter_that_changes_the_nets_is_refused() {
    let r = run(
        "t\n.param rs=1\nV1 a 0 1\nD1 a 0 d\n.model d d(is=1e-14 rs={rs})\n.dc param rs 1 0 -1\n",
        &[],
    );
    let line = "t.cir:6: error: .dc: the circuit has other nets at 0 than in the netlist\n";
    assert_eq!((r.code, r.err.as_str()), (1, line));
    assert_eq!(Table::parse(&r.out).rows.len(), 1);
}

#[test]
fn temperature_changes_only_what_depends_on_it() {
    // TC-218-2: no warning, the models depend on the temperature since LoHuWiKa#218.
    let (t, r) = table(&format!("{DIVIDER}.dc temp 27 127 100\n"));
    assert_eq!((t.names[0].as_str(), t.rows.len()), ("temp", 2));
    assert_eq!(t.rows[0][1..], t.rows[1][1..]);
    assert_eq!(r.err, "");
    let (t, _) = table(&format!(
        "{}.dc temp 27 127 100\n",
        DIVIDER.replacen("1k", "1k tc1=1m", 1)
    ));
    assert_ne!(t.rows[0][1..], t.rows[1][1..]);
}

#[test]
fn malformed_lines() {
    let syntax = ".dc: expected <source> <start> <stop> <incr> [<source2> <start2> <stop2> \
                  <incr2>], source: V or I source, temp or param <name>";
    let lead = ".dc: the increment does not lead from start to stop";
    for (dc, text) in [
        ("", syntax),
        (" V1 0 10", syntax),
        (" param rv 0 1", syntax),
        (" V1 0 1 1 V2 0 1 1 V3 0 1 1", syntax),
        (" V1 0 10 0", lead),
        (" V1 0 10 -1", lead),
        (" V1 0 1 1 V1 0 1 1", ".dc: v1 given twice"),
        (" param rv 0 1 1 param rv 0 1 1", ".dc: rv given twice"),
    ] {
        refused(
            &format!("{DIVIDER}.dc{dc}\n"),
            &format!("t.cir:5: error: {text}"),
        );
    }
    let net = format!("{DIVIDER}.dc V1 0 10 1\n");
    refused(
        &format!("{net}.dc V1 0 10 1\n"),
        "t.cir:6: error: .dc: only one line (first in line 5)",
    );
    refused(
        &format!("{net}.tran 1u 1m\n"),
        "t.cir:5: error: .dc: not together with .tran in one netlist",
    );
    refused(
        &format!("{net}.fft v(mid)\n"),
        "t.cir:6: error: .fft: needs a .tran analysis, not .dc",
    );
}

#[test]
fn options_of_run() {
    let net = format!("{DIVIDER}.dc V1 0 2 1\n.meas dc m max v(mid)\n");
    let r = run(&net, &["--save", "v(mid)"]);
    assert_eq!(Table::parse(&r.out).names, ["v1", "v(mid)"]);
    let r = run(&net, &["--save", "v(x)"]);
    let line = "lohuwika: error: --save: unknown signal 'v(x)'\n";
    assert_eq!((r.code, r.err.as_str(), r.out.as_str()), (1, line, ""));
    let r = run(&net, &["--record", "none"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    assert!((meas_value(&r.err, "m") - 1.0).abs() < 1e-6);
    let s = Scratch::new();
    let bin = s.path("t.bin").to_string_lossy().into_owned();
    for (more, option) in [
        (&["--format", "bin", "-o", bin.as_str()][..], "--format bin"),
        (&["--thin", "0.01"], "--thin"),
    ] {
        let r = run(&net, more);
        let line = format!("lohuwika: error: {option} cannot be used with .dc\n");
        assert_eq!(r.code, 2, "{}", r.err);
        assert!(r.err.starts_with(&line), "{}", r.err);
    }
    assert!(!std::path::Path::new(&bin).exists());
    let page = s.path("t.html").to_string_lossy().into_owned();
    let r = run(&net, &["--report", "html", &page]);
    assert_eq!(r.code, 0, "{}", r.err);
    let html = std::fs::read_to_string(&page).expect("report");
    assert!(html.contains("DC sweep"));
}

#[test]
fn library_parts_and_pin_currents() {
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
    let r = run(
        "t\nV1 a 0 0\nX1 a 0 generic_resistor r=2k\n.dc V1 0 4 2\n.probe i(x1.p)\n",
        &["--library", library],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    let k = t
        .names
        .iter()
        .position(|n| n == "i(x1.p)")
        .expect("pin current");
    for row in &t.rows {
        assert!((row[k] - row[0] / 2e3).abs() < 1e-9, "{row:?}");
    }
}
