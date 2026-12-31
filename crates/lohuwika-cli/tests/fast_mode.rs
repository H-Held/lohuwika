// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#164: `lohuwika run --fast`, `.options fast=`, `--max-step`, notices and report.

use crate::support;

use serde_json::Value;
use support::{cli, Scratch, Table, ROOT};

/// Sine into an RC low pass, no tmax: 1 ms, print step 1 us.
const RC: &str = "* rc\nV1 in 0 SIN(0 1 1k)\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 1m\n.end\n";

/// RC with one 10 ns pulse in a 10 ms run (R9, C13).
const SPIKE: &str = "* spike\nV1 in 0 PULSE(0 5 4.321m 1n 1n 10n 1)\nR1 in out 100\nC1 out 0 10p\n.tran 10u 10m\n.end\n";

fn notice(level: u8, reltol: &str) -> String {
    format!(
        "notice: fast mode, level {level}: reltol {reltol}, larger errors than normal; resonators and oscillators may drift\n"
    )
}

/// Exit code and exact standard error; no standard output.
fn expect_error(run: &support::Run, code: i32, err: &str) {
    assert_eq!(run.code, code, "exit code; stderr: {}", run.err);
    assert_eq!(run.err, err, "stderr");
    assert!(run.out.is_empty(), "no stdout expected: {}", run.out);
}

fn run_ok(args: &[&str]) -> support::Run {
    let r = cli(args);
    assert_eq!(r.code, 0, "{args:?}: stderr {}", r.err);
    r
}

/// Largest time step of a CSV (times with 10 significant digits).
fn largest_step(csv: &str) -> f64 {
    let t = Table::parse(csv);
    t.col("time")
        .windows(2)
        .map(|w| w[1] - w[0])
        .fold(0.0, f64::max)
}

/// Spikes of `reference` (local maxima above 5 % of its range) that `result` misses: its
/// largest value within the spike's time span plus one step is more than 5 % of the range
/// below the spike (R9).
fn missing_spikes(reference: &str, result: &str, column: &str) -> Vec<f64> {
    let (a, b) = (Table::parse(reference), Table::parse(result));
    let (ta, ya) = (a.col("time"), a.col(column));
    let (tb, yb) = (b.col("time"), b.col(column));
    let low = ya.iter().copied().fold(f64::INFINITY, f64::min);
    let high = ya.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let range = high - low;
    let mut missing = Vec::new();
    for k in 1..ya.len().saturating_sub(1) {
        let peak = ya[k] > ya[k - 1] && ya[k] >= ya[k + 1] && ya[k] - low > 0.05 * range;
        if !peak {
            continue;
        }
        let (from, to) = (ta[k - 1], ta[k + 1]);
        let seen = tb
            .iter()
            .zip(yb)
            .filter(|(t, _)| **t >= from && **t <= to)
            .map(|(_, y)| *y)
            .fold(f64::NEG_INFINITY, f64::max);
        if ya[k] - seen > 0.05 * range {
            missing.push(ta[k]);
        }
    }
    missing
}

#[test]
fn c1_levels_run_and_fast_alone_is_level_2() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    for (level, rel) in [("1", "3e-4"), ("2", "1e-3"), ("3", "3e-3")] {
        let r = run_ok(&["run", &format!("--fast={level}"), &net]);
        assert_eq!(r.err, notice(level.parse().expect("digit"), rel));
        assert!(r.out.starts_with("time,"), "{}", r.out);
    }
    let two = run_ok(&["run", "--fast=2", &net]);
    let plain = run_ok(&["run", "--fast", &net]);
    assert_eq!(plain.out, two.out);
}

#[test]
fn c2_without_fast_no_notice_and_the_normal_steps() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    let normal = run_ok(&["run", &net]);
    assert!(normal.err.is_empty(), "{}", normal.err);
    let fast = run_ok(&["run", "--fast=1", &net]);
    assert_ne!(normal.out, fast.out);
    // Normal mode keeps min(tstep, tstop / 50) as largest step.
    assert!(largest_step(&normal.out) <= 1e-6 * (1.0 + 1e-6));
}

#[test]
fn c3_bad_level_is_a_usage_error_and_writes_nothing() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    let out = s.path("out.csv");
    let out = out.to_string_lossy();
    for bad in ["--fast=0", "--fast=4", "--fast=x", "--fast="] {
        expect_error(
            &cli(&["run", bad, "-o", &out, &net]),
            2,
            "lohuwika: error: option --fast needs 1, 2 or 3\nRun 'lohuwika --help' for usage.\n",
        );
        assert!(!s.path("out.csv").exists(), "{bad}");
    }
}

#[test]
fn c4_netlist_option_equals_command_line_and_command_line_wins() {
    let mut s = Scratch::new();
    let three = s.write("o3.cir", &RC.replace(".end", ".options fast=3\n.end"));
    let one = s.write("o1.cir", &RC.replace(".end", ".options fast=1\n.end"));
    let net = s.write("rc.cir", RC);
    let by_option = run_ok(&["run", &three]);
    assert_eq!(by_option.err, notice(3, "3e-3"));
    let by_flag = run_ok(&["run", "--fast=3", &net]);
    assert_eq!(by_option.out, by_flag.out);
    let both = run_ok(&["run", "--fast=3", &one]);
    assert_eq!(both.out, by_flag.out);
    assert_eq!(both.err, notice(3, "3e-3"));
}

#[test]
fn c5_bad_netlist_level_names_file_and_line() {
    let mut s = Scratch::new();
    let net = s.write("o7.cir", &RC.replace(".end", ".options fast=7\n.end"));
    expect_error(
        &cli(&["run", &net]),
        1,
        &format!("{net}:6: error: .options fast: expected 1, 2 or 3\n"),
    );
    let one = s.write("o1.cir", &RC.replace(".end", ".options fast=1\n.end"));
    expect_error(
        &cli(&["run", "--fixed-step", &one]),
        1,
        &format!("{one}:6: error: .options fast: fast mode cannot be used with --fixed-step\n"),
    );
}

#[test]
fn c6_tolerances_of_the_netlist_win_over_the_level() {
    let mut s = Scratch::new();
    let net = s.write("r.cir", &RC.replace(".end", ".options reltol=1e-5\n.end"));
    let r = run_ok(&["run", "--fast=3", &net]);
    assert_eq!(r.err, notice(3, "1e-5"));
    // A tighter reltol than normal: more steps than normal mode at level 3 would make.
    let plain = s.write("rc.cir", RC);
    let loose = run_ok(&["run", "--fast=3", &plain]);
    assert!(r.out.lines().count() > loose.out.lines().count());
}

#[test]
fn c7_largest_step_without_tmax_and_by_hand() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    let fast = run_ok(&["run", "--fast", &net]);
    let h = largest_step(&fast.out);
    assert!(h <= 20e-6 * (1.0 + 1e-6) && h > 1e-6, "{h}");
    let hand = run_ok(&["run", "--fast", "--max-step", "2u", &net]);
    assert!(largest_step(&hand.out) <= 2e-6 * (1.0 + 1e-6));
    // A tmax in the netlist stays in fast mode; --max-step wins over it in both modes.
    let tmax = s.write("t.cir", &RC.replace(".tran 1u 1m", ".tran 1u 1m 0 5u"));
    let kept = run_ok(&["run", "--fast", &tmax]);
    assert!(largest_step(&kept.out) <= 5e-6 * (1.0 + 1e-6));
    for args in [vec!["run"], vec!["run", "--fast"]] {
        let mut a = args.clone();
        a.extend(["--max-step", "50u", tmax.as_str()]);
        let wider = run_ok(&a);
        assert!(largest_step(&wider.out) > 5e-6 * 1.5, "{args:?}");
        assert!(largest_step(&wider.out) <= 50e-6 * (1.0 + 1e-6), "{args:?}");
    }
}

#[test]
fn c8_bad_max_step_is_a_usage_error() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    for bad in ["0", "-1u", "abc", "inf"] {
        expect_error(
            &cli(&["run", "--max-step", bad, &net]),
            2,
            "lohuwika: error: option --max-step needs a positive time in seconds\nRun 'lohuwika --help' for usage.\n",
        );
    }
    expect_error(
        &cli(&["run", &net, "--max-step"]),
        2,
        "lohuwika: error: option --max-step needs a positive time in seconds\nRun 'lohuwika --help' for usage.\n",
    );
}

#[test]
fn c9_report_names_mode_and_level() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    let json = s.path("r.json");
    let xml = s.path("r.xml");
    let (json, xml) = (json.to_string_lossy(), xml.to_string_lossy());
    let r = run_ok(&[
        "run", "--fast", "--report", "json", &json, "--report", "junit", &xml, &net,
    ]);
    assert_eq!(r.err, notice(2, "1e-3"));
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(&*json).expect("json")).expect("JSON");
    // TC-177-1: report 1.4 (LoHuWiKa#177), was "1.3".
    assert_eq!(v["report_version"], "1.4");
    assert_eq!(v["mode"], "fast");
    assert_eq!(v["fast_level_asked"], 2);
    assert_eq!(v["fast_level"], 2);
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/docs/api/report.schema.json")).expect("schema"),
    )
    .expect("schema JSON");
    assert_eq!(support::validate_schema(&schema, &v), Vec::<String>::new());
    let junit = std::fs::read_to_string(&*xml).expect("junit");
    assert!(
        junit.contains("<properties>\n    <property name=\"mode\" value=\"fast\"/>\n    <property name=\"fast_level_asked\" value=\"2\"/>\n    <property name=\"fast_level\" value=\"2\"/>\n  </properties>\n"),
        "{junit}"
    );
    // Normal mode: none of these.
    let r = run_ok(&[
        "run", "--report", "json", &json, "--report", "junit", &xml, &net,
    ]);
    assert!(r.err.is_empty(), "{}", r.err);
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(&*json).expect("json")).expect("JSON");
    assert!(
        v.get("mode").is_none() && v.get("fast_level").is_none(),
        "{v}"
    );
    let junit = std::fs::read_to_string(&*xml).expect("junit");
    assert!(!junit.contains("properties"), "{junit}");
}

#[test]
fn c10_help_and_doc_explain_the_mode() {
    let help = cli(&["--help"]);
    for part in [
        "--fast[=1|2|3]",
        "larger",
        "Not for oscillator frequencies, high-Q",
        "--max-step <seconds>",
    ] {
        assert!(help.out.contains(part), "--help lacks {part}");
    }
    let doc = std::fs::read_to_string(format!("{ROOT}/docs/api/fast-mode.md")).expect("doc");
    for part in [
        "| Level | `reltol` | `abstol` |",
        "## What becomes less accurate",
        "## When not to use it",
        "Frequency or phase of an oscillator",
        "High-Q filters",
        "Final verification",
    ] {
        assert!(doc.contains(part), "fast-mode.md lacks {part}");
    }
}

#[test]
fn c13_c14_short_pulse_is_not_skipped_and_a_missing_one_is_found() {
    let mut s = Scratch::new();
    let net = s.write("spike.cir", SPIKE);
    let normal = run_ok(&["run", &net]);
    let fast = run_ok(&["run", "--fast=3", &net]);
    assert_eq!(
        missing_spikes(&normal.out, &fast.out, "v(out)"),
        Vec::<f64>::new()
    );
    let peak = |csv: &str| {
        Table::parse(csv)
            .col("v(out)")
            .iter()
            .copied()
            .fold(f64::NEG_INFINITY, f64::max)
    };
    let (a, b) = (peak(&normal.out), peak(&fast.out));
    assert!((a - b).abs() <= 0.05 * a, "normal {a}, fast {b}");
    // C14: the same comparison against a result without the pulse reports it.
    let flat = s.write(
        "flat.cir",
        &SPIKE.replace("PULSE(0 5 4.321m 1n 1n 10n 1)", "0"),
    );
    let without = run_ok(&["run", "--fast=3", &flat]);
    let missing = missing_spikes(&normal.out, &without.out, "v(out)");
    assert_eq!(missing.len(), 1, "{missing:?}");
    assert!((missing[0] - 4.321e-3).abs() < 1e-6, "{missing:?}");
}

#[test]
fn c16_newton_failure_repeats_at_the_next_finer_level() {
    let net = format!("{ROOT}/scripts/bench/suite50/netlists/smps_s2_boost_gate.cir");
    let mut s = Scratch::new();
    // Without tmax, as measured (LoHuWiKa#164 findings).
    let text = std::fs::read_to_string(&net).expect("netlist");
    let net = s.write(
        "boost.cir",
        &text.replace(".tran 40n 17u 0 40n uic", ".tran 40n 17u 0 uic"),
    );
    let three = run_ok(&["run", "--fast=3", &net]);
    assert_eq!(
        three.err,
        format!(
            "{}notice: fast mode: Newton iteration failed, result computed at level 2\n",
            notice(3, "3e-3")
        )
    );
    let two = run_ok(&["run", "--fast=2", &net]);
    assert_eq!(three.out, two.out);
    let json = s.path("r.json");
    let json = json.to_string_lossy();
    run_ok(&["run", "--fast=3", "--report", "json", &json, &net]);
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(&*json).expect("json")).expect("JSON");
    assert_eq!(
        (&v["fast_level_asked"], &v["fast_level"]),
        (&3.into(), &2.into())
    );
}

#[test]
fn general_solver_runs_in_normal_mode_with_a_notice() {
    let mut s = Scratch::new();
    let gear = s.write(
        "gear.cir",
        &RC.replace(".end", ".options method=gear\n.end"),
    );
    let fast = run_ok(&["run", "--fast", &gear]);
    assert_eq!(
        fast.err,
        format!(
            "{}notice: fast mode off: the general solver (integration method) has no guard \
             against drifting oscillations, result computed in normal mode\n",
            notice(2, "1e-3")
        )
    );
    // Fully normal: tolerances and largest step.
    let normal = run_ok(&["run", &gear]);
    assert_eq!(fast.out, normal.out);
}

#[test]
fn error_at_a_fast_level_suggests_a_lower_one() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", RC);
    let r = cli(&["run", "--fast", "--max-steps", "5", &net]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err
            .ends_with("raise it with --max-steps; try without --fast or a lower level\n"),
        "{}",
        r.err
    );
    let r = cli(&["run", "--max-steps", "5", &net]);
    assert!(r.err.ends_with("raise it with --max-steps\n"), "{}", r.err);
}

#[test]
fn c17_fast_and_fixed_step_exclude_each_other() {
    for args in [
        ["run", "--fast", "--fixed-step", "x.cir"],
        ["run", "--fixed-step", "--fast=1", "x.cir"],
    ] {
        expect_error(
            &cli(&args),
            2,
            "lohuwika: error: --fast cannot be used with --fixed-step\nRun 'lohuwika --help' for usage.\n",
        );
    }
}
