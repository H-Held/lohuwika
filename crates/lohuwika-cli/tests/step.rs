// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#062: `.step` in `lohuwika run`, `--jobs`.

use crate::support;

use support::{cli, Scratch, ROOT};

/// RC low pass with `R` and `C` as parameters, a step at t = 0 and the time constant.
fn rc(steps: &str, extra: &str) -> String {
    format!(
        "* rc step\n.param R=1k\n.param C=1u\nV1 in 0 PULSE(0 1 0 1n 1n 1 2)\nR1 in out {{R}}\n\
         C1 out 0 {{C}}\n{steps}.tran 10u 5m\n\
         .meas tran tau trig v(in) val=0.5 rise=1 targ v(out) val=0.632 rise=1\n{extra}.end\n"
    )
}

/// Rows of the CSV: the cells of every line after the header.
fn rows(csv: &str) -> Vec<Vec<&str>> {
    csv.lines()
        .skip(1)
        .map(|l| l.split(',').collect())
        .collect()
}

/// Step indexes in the CSV, each once, in order.
fn steps(csv: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for r in rows(csv) {
        if seen.last().map(String::as_str) != Some(r[0]) {
            seen.push(r[0].to_owned());
        }
    }
    seen
}

/// Measured value of `name` in step `k` of the step table.
fn tau(err: &str, k: usize) -> f64 {
    let line = err
        .lines()
        .find(|l| l.starts_with(&format!("{k} ")) && l.contains("| tau"))
        .unwrap_or_else(|| panic!("step {k} in {err}"));
    line.split('|')
        .nth(2)
        .expect("value")
        .trim()
        .parse()
        .expect("number")
}

// C1, C12: three steps, columns `step` and `r`, time constant R*C per step, progress lines.
#[test]
fn linear_step_gives_one_run_per_value() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", &rc(".step param R 1k 3k 1k\n", ""));
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.starts_with("step,r,time,v(in),v(out),i(v1)\n"),
        "{}",
        &r.out[..60]
    );
    assert_eq!(steps(&r.out), ["1", "2", "3"]);
    for row in rows(&r.out) {
        let k: f64 = row[0].parse().expect("step");
        assert_eq!(row[1].parse::<f64>().expect("r"), 1000.0 * k);
    }
    for k in 1..=3 {
        let expected = 1e-6 * 1000.0 * k as f64;
        let got = tau(&r.err, k);
        assert!((got / expected - 1.0).abs() < 0.01, "step {k}: {got}");
    }
    let progress: Vec<&str> = r
        .err
        .lines()
        .filter(|l| l.starts_with("step ") && !l.contains('|'))
        .collect();
    assert_eq!(
        progress,
        ["step 1/3: r=1000", "step 2/3: r=2000", "step 3/3: r=3000"]
    );
}

// C2: list and decade steps.
#[test]
fn list_and_decade_steps() {
    let mut s = Scratch::new();
    let n = s.write("list.cir", &rc(".step param R list 1k 4.7k\n", ""));
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(steps(&r.out), ["1", "2"]);
    assert!(r.err.contains("step 2/2: r=4700\n"), "{}", r.err);
    let n = s.write("dec.cir", &rc(".step dec param R 100 10k 2\n", ""));
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    // 100, 316, 1000, 3162, 10000.
    assert_eq!(steps(&r.out).len(), 5);
    assert!(r.err.contains("step 5/5: r=10000\n"), "{}", r.err);
}

// C3: two nested lines give every combination, the first line outside.
#[test]
fn nested_steps_run_every_combination() {
    let mut s = Scratch::new();
    let n = s.write(
        "nested.cir",
        &rc(
            ".step param R list 1k 2k\n.step param C list 1u 2u 3u\n",
            "",
        ),
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("step,r,c,time,"), "{}", &r.out[..40]);
    assert_eq!(steps(&r.out).len(), 6);
    assert!(r.err.contains("step 2/6: r=1000 c=2e-06\n"), "{}", r.err);
    // Step 5: R = 2k, C = 2u (step 6 ends after .tran: 6 ms).
    assert!((tau(&r.err, 5) / 4e-3 - 1.0).abs() < 0.01);
}

// C4, C10: a check that fails only in step 2 fails the run with E1001; all passing: exit 0.
#[test]
fn checks_count_over_all_steps() {
    let mut s = Scratch::new();
    let n = s.write(
        "check.cir",
        &rc(".step param R 1k 3k 1k\n", ".check tau min=1.5m max=2.5m\n"),
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 3, "{}", r.err);
    let fail: Vec<&str> = r.err.lines().filter(|l| l.ends_with("FAIL")).collect();
    assert_eq!(fail.len(), 2, "{}", r.err);
    assert!(
        r.err.contains("error E1001: 2 of 3 checks failed\n"),
        "{}",
        r.err
    );
    let n = s.write(
        "pass.cir",
        &rc(".step param R 1k 3k 1k\n", ".check tau min=0.5m max=3.5m\n"),
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let pass = r.err.lines().filter(|l| l.ends_with("PASS")).count();
    assert_eq!(pass, 3, "{}", r.err);
}

// C5: several jobs give the same bytes as one job.
#[test]
fn jobs_do_not_change_the_output() {
    let mut s = Scratch::new();
    let n = s.write("jobs.cir", &rc(".step param R 1k 8k 1k\n", ""));
    let one = cli(&["run", "--jobs", "1", &n]);
    assert_eq!(one.code, 0, "{}", one.err);
    for jobs in ["2", "4", "8"] {
        let r = cli(&["run", "--jobs", jobs, &n]);
        assert!(r.out == one.out, "--jobs {jobs}");
        assert_eq!(r.err, one.err, "--jobs {jobs}");
    }
    let default = cli(&["run", &n]);
    assert!(default.out == one.out);
}

// C6, C7, C11: too many runs, unknown parameter, bad `--jobs`; nothing written.
#[test]
fn step_errors() {
    let mut s = Scratch::new();
    let out = s.path("out.csv").to_string_lossy().into_owned();
    let n = s.write("many.cir", &rc(".step param R 1 20000 1\n", ""));
    let r = cli(&["run", "-o", &out, &n]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{n}:7: error E1050: .step gives 20000 runs, limit 10000\n")
    );
    assert!(!s.path("out.csv").exists());
    // LoHuWiKa#206: three lines of 2^53 values each wrapped to 0 runs (exit 0, nothing run).
    let big = ".step param R 0 9007199254740991 1\n";
    let three = format!(
        "{big}{}{}",
        big.replace(" R ", " C "),
        big.replace(" R ", " L ")
    );
    let n = s.write("huge.cir", &rc(&three, ".param L=1u\n"));
    let r = cli(&["run", "-o", &out, &n]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{n}:7: error E1050: .step gives more than 10^30 runs, limit 10000\n")
    );
    assert!(!s.path("out.csv").exists());
    let n = s.write("unknown.cir", &rc(".step param X 1 2 1\n", ""));
    let r = cli(&["run", "-o", &out, &n]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{n}:7: error E1051: .step: unknown parameter 'x'\n")
    );
    assert!(!s.path("out.csv").exists());
    for bad in ["0", "-1", "x"] {
        let r = cli(&["run", "--jobs", bad, &n]);
        assert_eq!(r.code, 2, "{bad}");
        assert_eq!(
            r.err,
            "lohuwika: error E1052: --jobs needs 1 or more\nRun 'lohuwika --help' for usage.\n"
        );
    }
    let n = s.write("syntax.cir", &rc(".step param R 1 2\n", ""));
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .starts_with(&format!("{n}:7: error E1053: .step: expected")),
        "{}",
        r.err
    );
    // TC-195-2: `--format bin` works with many runs since LoHuWiKa#195, `--digits` does not.
    let r = cli(&[
        "run",
        "--format",
        "bin",
        "--digits",
        "9",
        "-o",
        &out,
        &s.write("bin.cir", &rc(".step param R 1 2 1\n", "")),
    ]);
    assert_eq!(r.code, 2);
    assert!(
        r.err
            .starts_with("lohuwika: error: --digits cannot be used with .step\n"),
        "{}",
        r.err
    );
}

// C8: a step that cannot run gives its error line; the other steps are written; exit 1.
#[test]
fn a_failing_step_does_not_stop_the_others() {
    let mut s = Scratch::new();
    // R = 0: no resistance, the import refuses this step only.
    let n = s.write("zero.cir", &rc(".step param R list 1k 0 2k\n", ""));
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 1, "{}", r.err);
    let lines: Vec<&str> = r.out.lines().collect();
    assert!(
        lines.iter().any(|l| l.starts_with("step 2: error E")),
        "{}",
        r.out
    );
    assert_eq!(
        steps(&r.out)
            .iter()
            .filter(|k| k.parse::<u32>().is_ok())
            .count(),
        2
    );
    assert!(
        r.err.ends_with("lohuwika: error: .step: step 2 failed\n"),
        "{}",
        r.err
    );
}

// C9, C13: without `.step` the CSV has no step column and there is no progress line.
#[test]
fn no_step_is_a_plain_run() {
    let mut s = Scratch::new();
    let n = s.write("plain.cir", &rc("", ""));
    let r = cli(&["run", "--jobs", "4", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("time,v(in),v(out),i(v1)\n"));
    assert!(!r.err.lines().any(|l| l.starts_with("step")), "{}", r.err);
    assert!(cli(&["run", &n]).out == r.out);
}

// `.step` in an include file: refused, the run would not see it.
#[test]
fn step_in_an_include_is_refused() {
    let mut s = Scratch::new();
    let inc = s.write("steps.inc", ".step param R 1k 2k 1k\n");
    let n = s.write("inc.cir", &rc(&format!(".include {inc}\n"), ""));
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err
            .contains("error: .step: only in the netlist file, not in an include"),
        "{}",
        r.err
    );
}

// LoHuWiKa#207 C1, C2: a `.step` in an include next to one in the netlist is refused once,
// nothing runs; an include without `.step` runs as before.
#[test]
fn step_in_an_include_next_to_one_in_the_netlist() {
    let mut s = Scratch::new();
    let inc = s.write("steps.inc", "* steps\n.step param C list 1u 2u\n");
    let n = s.write(
        "both.cir",
        &rc(&format!(".step param R list 1k 2k\n.include {inc}\n"), ""),
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert_eq!(
        r.err,
        format!("{inc}:2: error E1053: .step: only in the netlist file, not in an include\n")
    );
    assert_eq!(r.out, "");
    let plain = s.write("plain.inc", "* nothing stepped\nR9 out 0 1meg\n");
    let n = s.write(
        "plain.cir",
        &rc(&format!(".step param R list 1k 2k\n.include {plain}\n"), ""),
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(rows(&r.out).last().expect("rows")[0], "2");
}

/// Netlist with the library part `generic_resistor` of value `{R}` above 1 kΩ, `vout` at 1 µs.
const PARTS: &str = "* parts\n.param R=1k\nV1 in 0 5\nX1 in out generic_resistor r={R}\n\
                     R2 out 0 1k\n.tran 1u 2u\n.meas tran vout find v(out) at=1u\n";

// Cleanup 203 (C10): `.step` reaches the parameters of library parts.
#[test]
fn step_with_library_parts() {
    let mut s = Scratch::new();
    let n = s.write(
        "parts.cir",
        &format!("{PARTS}.step param R list 1k 3k\n.end\n"),
    );
    let r = cli(&["run", "--library", &format!("{ROOT}/library"), &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let vout = |k: usize| -> f64 {
        let line = r
            .err
            .lines()
            .find(|l| l.starts_with(&format!("{k} ")) && l.contains("| vout"))
            .unwrap_or_else(|| panic!("step {k} in {}", r.err));
        line.split('|')
            .nth(2)
            .expect("value")
            .trim()
            .parse()
            .expect("number")
    };
    assert!((vout(1) - 2.5).abs() < 1e-6, "{}", vout(1));
    assert!((vout(2) - 1.25).abs() < 1e-6, "{}", vout(2));
}

// Cleanup 203 (C10): a step without `.tran` fails with E1053, the other output stays.
#[test]
fn step_without_tran_fails() {
    let mut s = Scratch::new();
    let n = s.write(
        "op.cir",
        "* op\n.param R=1k\nV1 a 0 1\nR1 a 0 {R}\n.step param R list 1k 2k\n.op\n.end\n",
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err
            .contains(&format!("{n}: error E1053: .step needs a .tran analysis\n")),
        "{}",
        r.err
    );
    assert!(
        r.out.contains("step 1: error E1053\nstep 2: error E1053\n"),
        "{}",
        r.out
    );
}
