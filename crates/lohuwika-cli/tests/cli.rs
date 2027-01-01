// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! In-process CLI tests: port of `engine/tests/cli_test.cpp` (ctest `cli_in_process`).
//! Positive tests compare waveforms with analytic solutions; negative tests check the exit
//! code and the exact standard error text.

#![allow(clippy::disallowed_methods)] // LoHuWiKa#009 R3: std maths only for independent reference values, not for engine input
use crate::support;

use std::f64::consts::PI;

use support::{cli, fixture, Scratch, Table, CLI_FIXTURES};

/// Exit code and standard error of a failing run; no standard output.
fn expect_error(run: &support::Run, code: i32, err: &str) {
    assert_eq!(run.code, code, "exit code; stderr: {}", run.err);
    assert_eq!(run.err, err, "stderr");
    assert!(
        run.out.is_empty(),
        "no output expected on stdout: {}",
        run.out
    );
}

#[test]
fn rc_low_pass_matches_the_analytic_step_response() {
    // RC low-pass with tau = 1 ms driven by a 1 V step: v(out) = 1 - exp(-t / tau).
    for fixed in [false, true] {
        let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
        let mut args = vec!["run", netlist.as_str()];
        if fixed {
            args.push("--fixed-step");
        }
        let r = cli(&args);
        let tag = if fixed {
            "rc fixed step"
        } else {
            "rc adaptive"
        };
        assert_eq!(r.code, 0, "{tag}: stderr {}", r.err);
        assert!(r.err.is_empty(), "{tag}: unexpected stderr {}", r.err);
        let t = Table::parse(&r.out);
        assert_eq!(
            t.names,
            ["time", "v(in)", "v(out)", "i(v1)"],
            "{tag}: header"
        );
        let time = t.col("time");
        assert!(
            (time[time.len() - 1] - 5e-3).abs() < 1e-12,
            "{tag}: ends at tstop"
        );
        let mut worst: f64 = 0.0;
        for time in [0.2e-3, 0.5e-3, 1e-3, 2e-3, 3e-3, 5e-3] {
            let v = t.at("v(out)", time);
            let reference = 1.0 - (-time / 1e-3).exp();
            worst = worst.max((v - reference).abs());
            // Source current: -(1 - v(out)) / R flows into the + node (ngspice sign).
            let i = t.at("i(v1)", time);
            assert!(
                (i + (1.0 - v) / 1e3).abs() < 1e-6,
                "{tag}: source current at {time}"
            );
        }
        assert!(
            worst < 1e-3,
            "{tag}: v(out) within 1 mV of 1 - exp(-t/RC), worst {worst}"
        );
    }
}

#[test]
fn sources_divider_gain_expression_and_sine() {
    // Divider, VCVS gain, behavioural source and a sine source in one netlist.
    let mut s = Scratch::new();
    let net = s.write(
        "cli_sources.cir",
        "* sources\n\
         V1 a 0 DC 10\n\
         R1 a b 3k\n\
         R2 b 0 1k\n\
         E1 c 0 b 0 4\n\
         R3 c 0 1k\n\
         B1 d 0 V=v(b)*v(c) + 1\n\
         R4 d 0 1k\n\
         V2 s 0 SIN(0 2 1k)\n\
         R5 s 0 1k\n\
         .tran 10u 1m\n\
         .end\n",
    );
    let r = cli(&["run", &net]);
    assert!(
        r.code == 0 && r.err.is_empty(),
        "sources: exit {} {}",
        r.code,
        r.err
    );
    let t = Table::parse(&r.out);
    assert!(
        (t.at("v(b)", 0.5e-3) - 2.5).abs() < 1e-9,
        "sources: divider 2.5 V"
    );
    assert!(
        (t.at("v(c)", 0.5e-3) - 10.0).abs() < 1e-9,
        "sources: E gain 4"
    );
    assert!(
        (t.at("v(d)", 0.5e-3) - 26.0).abs() < 1e-9,
        "sources: B expression 2.5*10+1"
    );
    let time = t.col("time");
    let sine = t.col("v(s)");
    let worst = time
        .iter()
        .zip(sine)
        .map(|(&tm, &v)| (v - 2.0 * (2.0 * PI * 1e3 * tm).sin()).abs())
        .fold(0.0_f64, f64::max);
    assert!(worst < 1e-9, "sources: sine source, worst {worst}");
}

#[test]
fn initial_condition_discharge_and_capacitor_only_node() {
    // Capacitor charged to 1 V by .ic and discharged through 1k (uic): v = exp(-t / 1 ms).
    let mut s = Scratch::new();
    let net = s.write(
        "cli_ic.cir",
        "* ic\nR1 out 0 1k\nC1 out 0 1u\n.ic v(out)=1\n.tran 10u 3m uic\n",
    );
    let r = cli(&["run", &net]);
    assert!(
        r.code == 0 && r.err.is_empty(),
        ".ic: exit {} {}",
        r.code,
        r.err
    );
    let t = Table::parse(&r.out);
    let mut worst: f64 = 0.0;
    for time in [0.0, 0.5e-3, 1e-3, 2e-3, 3e-3] {
        worst = worst.max((t.at("v(out)", time) - (-time / 1e-3).exp()).abs());
    }
    assert!(
        worst < 1e-3,
        ".ic: v(out) within 1 mV of exp(-t/RC), worst {worst}"
    );

    // A capacitor-only node is not floating: the engine solves it.
    let net = s.write(
        "cli_cap_only.cir",
        "* c\nV1 in 0 1\nC1 in mid 1u\nC2 mid 0 1u\n.tran 10u 100u\n",
    );
    let c = cli(&["run", &net]);
    assert!(
        c.code == 0 && c.err.is_empty(),
        "capacitor-only node accepted: {}",
        c.err
    );
}

#[test]
fn fixture_netlists_report_their_errors_with_the_file_path() {
    // The netlist path is part of each message: the absolute path given on the command line.
    let cases = [
        ("malformed_subckt.cir", 3, "s: .ends missing"),
        ("malformed_paren.cir", 2, "v1: missing ')' after pulse("),
        ("unknown_element.cir", 3, "z1: element type not supported"),
        ("missing_node.cir", 3, "r1: too few nodes (2 expected)"),
        ("invalid_number.cir", 3, "r1: invalid number '1x2k'"),
    ];
    for (file, line, message) in cases {
        let path = fixture(CLI_FIXTURES, file);
        let expected = format!("{path}:{line}: error: {message}\n");
        expect_error(&cli(&["run", &path]), 1, &expected);
    }
}

#[test]
fn inline_netlists_report_their_errors() {
    let mut s = Scratch::new();
    let mut net = |name: &str, body: &str| s.write(name, &format!("* test\n{body}"));

    let p = net("cli_no_tran.cir", "R1 a 0 1k\nV1 a 0 1\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!(
            "{p}: error: no .tran directive; lohuwika run needs a transient analysis (.tran tstep tstop)\n"
        ),
    );
    let p = net(
        "cli_tran_number.cir",
        "R1 a 0 1k\nV1 a 0 1\n.tran 1u fast\n",
    );
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:4: error: .tran: invalid number 'fast'\n"),
    );
    // TC-065-1: `.sens` instead of `.ac`, which works since LoHuWiKa#065.
    let p = net("cli_sens.cir", "R1 a 0 1k\nV1 a 0 1\n.sens v(a)\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:4: error: .sens: directive not supported\n"),
    );
    let p = net("cli_two.cir", "R1 a\nZ1 a 0 1\n.tran 1u 1m\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!(
            "{p}:2: error: r1: too few nodes (2 expected)\n\
             {p}:3: error: z1: element type not supported\n"
        ),
    );
    let p = net("cli_model.cir", "V1 a 0 1\nD1 a 0 DX\n.tran 1u 1m\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:3: error: d1: model not defined\n"),
    );
    // LoHuWiKa#120 (TC-120-1): `rs` is supported now; `kf` (flicker noise) is still not.
    let p = net(
        "cli_param.cir",
        "V1 a 0 1\nR1 a b 1k\nD1 b 0 DX\n.model DX D(is=1e-14 kf=2)\n.tran 1u 1m\n",
    );
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:4: error: d1: model parameter 'kf' of model 'dx' is not supported\n"),
    );
    let p = net("cli_neg.cir", "V1 a 0 1\nR1 a 0 -5\n.tran 1u 1m\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:3: error: r1: resistor must be positive finite\n"),
    );
    let p = net("cli_value.cir", "V1 a 0 1\nC1 a 0\n.tran 1u 1m\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:3: error: c1: value missing\n"),
    );
    expect_error(
        &cli(&["run", "cli_does_not_exist.cir"]),
        1,
        "lohuwika: error: cannot read 'cli_does_not_exist.cir'\n",
    );
    let p = net(
        "cli_ic_unknown.cir",
        "V1 a 0 1\nR1 a 0 1k\n.ic v(x)=1\n.tran 1u 1m\n",
    );
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:4: error: .ic: unknown node 'x'\n"),
    );
    let p = net("cli_float_i.cir", "I1 0 x 1m\nR1 y 0 1k\n.tran 1u 1m\n");
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:2: error: node 'x' has no DC path to ground (floating)\n"),
    );
    let p = net(
        "cli_float_island.cir",
        "V1 a 0 1\nR1 a 0 1k\nR2 p q 1k\nR3 q r 1k\n.tran 1u 1m\n",
    );
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:4: error: nodes 'p', 'q', 'r' have no DC path to ground (floating)\n"),
    );
    let p = net(
        "cli_float_gate.cir",
        "V1 d 0 5\nR1 d dd 1k\nM1 dd g 0 0 NM\n.model NM NMOS(kp=1m vto=1)\n.tran 1u 1m\n",
    );
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!("{p}:4: error: node 'g' has no DC path to ground (floating)\n"),
    );
}

#[test]
fn usage_errors_and_help() {
    let help = cli(&["--help"]);
    assert!(help.code == 0 && help.out.contains("Usage:"), "--help");
    let version = cli(&["--version"]);
    assert!(
        version.code == 0 && version.out.starts_with("LoHuWiKa "),
        "--version"
    );
    expect_error(
        &cli(&["simulate", "x.cir"]),
        2,
        "lohuwika: error: unknown command 'simulate'\nRun 'lohuwika --help' for usage.\n",
    );
    // TC-164-3: `--fast` is an option since LoHuWiKa#164; `--faster` is unknown.
    expect_error(
        &cli(&["run", "--faster", "x.cir"]),
        2,
        "lohuwika: error: unknown option '--faster'\nRun 'lohuwika --help' for usage.\n",
    );
    expect_error(
        &cli(&["run"]),
        2,
        "lohuwika: error: run needs a netlist file\nRun 'lohuwika --help' for usage.\n",
    );
    expect_error(
        &cli(&["run", "x.cir", "-o"]),
        2,
        "lohuwika: error: option -o needs a file name\nRun 'lohuwika --help' for usage.\n",
    );
}

/// LoHuWiKa#120 C4: a negative series resistance is an import error, exit 1; a valid one
/// runs and adds the internal node column.
#[test]
fn series_resistance_of_models_through_the_cli() {
    let mut s = Scratch::new();
    let p = s.write(
        "cli_rs_neg.cir",
        "* test\nV1 a 0 1\nR1 a b 1k\nD1 b 0 DX\n.model DX D(is=1e-14 rs=-1)\n.tran 1u 1m\n",
    );
    expect_error(
        &cli(&["run", &p]),
        1,
        &format!(
            "{p}:4: error: d1: model parameter 'rs' of model 'dx' must be finite and not negative\n"
        ),
    );
    let p = s.write(
        "cli_rs.cir",
        "* test\nV1 a 0 1\nR1 a b 1k\nD1 b 0 DX\n.model DX D(is=1e-14 rs=2)\n.tran 1u 10u\n",
    );
    let csv = s.write("cli_rs.csv", "");
    let r = cli(&["run", &p, "-o", &csv]);
    assert_eq!(r.code, 0, "{}", r.err);
    let out = std::fs::read_to_string(&csv).expect("csv");
    assert!(
        out.starts_with("time,v(a),v(b),v(d1#internal),i(v1)\n"),
        "{out}"
    );
}
