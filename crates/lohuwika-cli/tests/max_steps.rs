// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#118: `lohuwika run --max-steps <n>`, default step limit from `.tran`, error text.

use crate::support;

use support::{cli, fixture, Scratch, CLI_FIXTURES};

/// Exit code and exact standard error; no standard output.
fn expect_error(run: &support::Run, code: i32, err: &str) {
    assert_eq!(run.code, code, "exit code; stderr: {}", run.err);
    assert_eq!(run.err, err, "stderr");
    assert!(run.out.is_empty(), "no stdout expected: {}", run.out);
}

#[test]
fn r1_large_max_steps_runs_adaptive_and_fixed() {
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    for fixed in [false, true] {
        let mut args = vec!["run", "--max-steps", "100000000", netlist.as_str()];
        if fixed {
            args.insert(1, "--fixed-step");
        }
        let r = cli(&args);
        assert_eq!(r.code, 0, "fixed {fixed}: stderr {}", r.err);
        assert!(r.err.is_empty(), "fixed {fixed}: stderr {}", r.err);
        assert!(r.out.starts_with("time,"), "{}", r.out);
    }
}

#[test]
fn r1_exact_limit_is_enough() {
    // rc_ok.cir with --fixed-step: 5 ms / 10 us = 500 steps, plus 2 short steps to the
    // PULSE breakpoints at 1 ns and 2 ns.
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let r = cli(&[
        "run",
        "--fixed-step",
        "--max-steps",
        "502",
        netlist.as_str(),
    ]);
    assert_eq!(r.code, 0, "stderr {}", r.err);
}

#[test]
fn r2_limit_reached_names_limit_time_and_option() {
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    for (args, t) in [
        (vec!["--fixed-step", "--max-steps", "501"], "4.991001e-3"),
        (vec!["--fixed-step", "--max-steps", "1"], "1.000000e-9"),
    ] {
        let mut all = vec!["run"];
        all.extend(args);
        all.push(netlist.as_str());
        expect_error(
            &cli(&all),
            1,
            &format!(
                "{netlist}: error: simulation failed: maximum step count {} exceeded at t = {t} s; \
                 raise it with --max-steps\n",
                all[3]
            ),
        );
    }
}

#[test]
fn r2_limit_reached_in_adaptive_mode() {
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let r = cli(&["run", "--max-steps", "3", netlist.as_str()]);
    assert_eq!(r.code, 1, "stderr {}", r.err);
    let prefix =
        format!("{netlist}: error: simulation failed: maximum step count 3 exceeded at t = ");
    assert!(r.err.starts_with(&prefix), "{}", r.err);
    assert!(
        r.err.ends_with(" s; raise it with --max-steps\n"),
        "{}",
        r.err
    );
    assert!(r.out.is_empty());
}

#[test]
fn r2_limit_reached_in_report_as_e1013() {
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let mut s = Scratch::new();
    // Registered, so the scratch folder is removed afterwards.
    let json = s.write("r.json", "");
    let r = cli(&[
        "run",
        "--fixed-step",
        "--max-steps",
        "1",
        netlist.as_str(),
        "--report",
        "json",
        json.as_str(),
    ]);
    assert_eq!(r.code, 1, "stderr {}", r.err);
    let text = std::fs::read_to_string(&json).expect("report");
    assert!(text.contains("\"E1013\""), "{text}");
    assert!(
        text.contains(
            "maximum step count 1 exceeded at t = 1.000000e-9 s; raise it with --max-steps"
        ),
        "{text}"
    );
}

#[test]
fn r3_invalid_values_are_usage_errors() {
    for v in ["0", "x", "-3", "1.5", ""] {
        expect_error(
            &cli(&["run", "--max-steps", v, "x.cir"]),
            2,
            &format!(
                "lohuwika: error: --max-steps must be a whole number > 0, got '{v}'\n\
                 Run 'lohuwika --help' for usage.\n"
            ),
        );
    }
    expect_error(
        &cli(&["run", "x.cir", "--max-steps"]),
        2,
        "lohuwika: error: option --max-steps needs a value\nRun 'lohuwika --help' for usage.\n",
    );
}

#[test]
fn c5_help_lists_max_steps() {
    let r = cli(&["--help"]);
    assert_eq!(r.code, 0);
    assert!(r.out.contains("  --max-steps <n>  "), "{}", r.out);
}
