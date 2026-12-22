// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#018: `run --steady`, the checks C1 to C22 of the ticket. C16 is the first half
//! only: the benchmark is in the summary of the ticket.

mod support;

use lohuwika_core::pattern::{PatternReport, PatternSettings, PatternStatus};
use lohuwika_spice::import::{build_simulation, ImportOptions};
use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
use support::{cli, Run, Scratch};

const NO_PATTERN: &str = "steady: no pattern\n";

fn circuit(name: &str) -> String {
    format!("{}/tests/data/steady/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(name: &str, args: &[&str]) -> Run {
    let path = circuit(name);
    let mut all = vec!["run", path.as_str()];
    all.extend(args);
    cli(&all)
}

fn usage(error: &str) -> String {
    format!("lohuwika: {error}\nRun 'lohuwika --help' for usage.\n")
}

fn reference(of: &str, key: &str) -> f64 {
    let text = std::fs::read_to_string(circuit("reference.json")).expect("file");
    let v: serde_json::Value = serde_json::from_str(&text).expect("json");
    v[of][key].as_f64().expect("number")
}

/// Time, period and cycles of the `settled` line.
fn settled(r: &Run) -> (f64, f64, usize) {
    assert_eq!(r.code, 0, "{}", r.err);
    let line = r
        .err
        .lines()
        .find_map(|l| l.strip_prefix("steady: settled at t="));
    let line = line.unwrap_or_else(|| panic!("not settled: {}", r.err));
    let (t, rest) = line.split_once(" s, period=").expect("period");
    let (period, cycles) = rest.split_once(" s, cycles=").expect("cycles");
    let number = |t: &str| t.parse::<f64>().expect("number");
    (number(t), number(period), cycles.parse().expect("cycles"))
}

/// Change and metric of the `not settled` line, which is the only `steady:` line.
fn not_settled(r: &Run) -> (f64, String) {
    assert_eq!(r.code, 0, "{}", r.err);
    let lines: Vec<&str> = r.err.lines().filter(|l| l.starts_with("steady:")).collect();
    assert_eq!(lines.len(), 1, "{}", r.err);
    let rest = lines[0].strip_prefix("steady: not settled, largest change ");
    let rest = rest.and_then(|l| l.strip_suffix(" over last period"));
    let (change, metric) = rest.expect(lines[0]).split_once(" in ").expect("metric");
    (change.parse().expect("number"), metric.to_owned())
}

fn near(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * b.abs()
}

fn last_time(csv: &str) -> f64 {
    let line = csv.lines().last().expect("row");
    line.split(',')
        .next()
        .and_then(|t| t.parse().ok())
        .expect("time")
}

/// The detection through the Rust interface.
fn report(name: &str, pattern: PatternSettings) -> PatternReport {
    let flat = load_spice_file(
        &circuit(name),
        &ReadOptions::default(),
        &FlattenOptions::default(),
    );
    let Ok(mut s) = build_simulation(&flat, &ImportOptions::default()) else {
        panic!("import of {name}");
    };
    s.settings.pattern = Some(pattern);
    let result = s.circuit.run(&s.settings).expect("run");
    *result.pattern.expect("report")
}

#[test]
fn steady018_c01_c08_buck_settles() {
    let r = run("buck.cir", &["--steady", "v(out)"]);
    let (t, period, cycles) = settled(&r);
    assert!(near(period, 1e-5, 1e-3), "{period}");
    let ripple_only = reference("buck", "last_change_above_5_percent_s");
    assert!(t > ripple_only && t < last_time(&r.out), "{t}");
    assert!(cycles >= 6, "{cycles}");
    // C8: a stricter tolerance is reached later or not at all, never earlier.
    let r = run("buck.cir", &["--steady", "v(gate)"]);
    let normal = settled(&r).0;
    let r = run("buck.cir", &["--steady", "v(gate)", "--steady-tol", "1e-6"]);
    if r.err.contains("steady: settled") {
        let strict = settled(&r).0;
        assert!(strict > normal, "{strict} {normal}");
        assert!(output_repeats(&r.out, strict, 1e-6), "{strict}");
    } else {
        assert!(not_settled(&r).0 > 0.0);
    }
    assert!(!output_repeats(&r.out, normal, 1e-6), "{normal}");
}

/// The mean of `v(out)` changed at most by `1e-6 + tol * mean` over the 3 periods before `t`,
/// computed from the CSV.
fn output_repeats(csv: &str, t: f64, tol: f64) -> bool {
    let table = support::Table::parse(csv);
    let (time, v) = (table.col("time"), table.col("v(out)"));
    let mean = |a: f64, b: f64| {
        let mut sum = 0.0;
        for k in 1..time.len() {
            let (l, r) = (time[k - 1].max(a), time[k].min(b));
            if r > l {
                let at = |x: f64| {
                    v[k - 1] + (v[k] - v[k - 1]) * (x - time[k - 1]) / (time[k] - time[k - 1])
                };
                sum += 0.5 * (r - l) * (at(l) + at(r));
            }
        }
        sum / (b - a)
    };
    let means: Vec<f64> = (0..4)
        .map(|k| mean(t - f64::from(k + 1) * 1e-5, t - f64::from(k) * 1e-5))
        .collect();
    // The CSV has 10 digits.
    let ok = |a: f64, b: f64| (a - b).abs() <= 1e-6 + tol * a.abs() + 1e-8;
    means.windows(2).all(|m| ok(m[0], m[1]))
}

#[test]
fn steady018_c02_unknown_probe_is_e0320() {
    let mut s = Scratch::new();
    let _ = s.write("keep.txt", "");
    for probe in ["v(nothing)", "i(nothing)", "out"] {
        let csv = s.path("x.csv");
        let r = run(
            "buck.cir",
            &["--steady", probe, "-o", &csv.to_string_lossy()],
        );
        assert_eq!(r.code, 1);
        assert_eq!(
            r.err,
            format!("lohuwika: error E0320: steady: probe '{probe}' not found\n")
        );
        assert!(r.out.is_empty() && !csv.exists());
    }
}

#[test]
fn steady018_c03_c04_bad_values_are_e0321() {
    for (option, value, text) in [
        ("--steady-cycles", "1", "--steady-cycles must be at least 2"),
        ("--steady-tol", "0", "--steady-tol must be > 0"),
        ("--steady-tol", "-1", "--steady-tol must be > 0"),
        ("--steady-abstol", "-1", "--steady-abstol must be >= 0"),
    ] {
        let r = run("buck.cir", &["--steady", "v(out)", option, value]);
        assert_eq!(r.code, 2, "{option}");
        assert_eq!(r.err, usage(&format!("error E0321: steady: {text}")));
        assert!(r.out.is_empty());
    }
}

#[test]
fn steady018_c05_options_that_do_not_fit() {
    let v = "v(out)";
    for (args, text) in [
        (&["--steady-stop"][..], "--steady-stop needs --steady"),
        (&["--steady-tol", "1m"], "--steady-tol needs --steady"),
        (&["--steady-abstol", "1m"], "--steady-abstol needs --steady"),
        (&["--steady-cycles", "4"], "--steady-cycles needs --steady"),
        (
            &["--steady", v, "--steady-extra-cycles", "4"],
            "--steady-extra-cycles needs --steady-stop",
        ),
        (
            &["--steady"],
            "option --steady needs a signal such as v(out), or auto",
        ),
        (
            &["--steady", v, "--steady-tol", "x"],
            "option --steady-tol needs a number",
        ),
        (
            &["--steady", v, "--steady-cycles", "2.5"],
            "option --steady-cycles needs a whole number",
        ),
        (
            &["--steady", v, "--reuse", "a.bin"],
            "--steady cannot be used with --reuse",
        ),
        (
            &["--steady", v, "--cosim", "a.toml"],
            "--steady cannot be used with --cosim",
        ),
        (
            &["--steady", v, "--power", "a.csv"],
            "--steady cannot be used with --power",
        ),
    ] {
        let r = run("dc.cir", args);
        assert_eq!((r.code, r.out.as_str()), (2, ""), "{args:?}");
        assert_eq!(r.err, usage(&format!("error: {text}")), "{args:?}");
    }
    let mut s = Scratch::new();
    let op = s.write("op.cir", "t\nV1 a 0 1\nR1 a 0 1\n.op\n.end\n");
    let r = cli(&["run", &op, "--steady", "v(a)"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.err, usage("error: --steady needs a .tran analysis"));
    let step = "t\nV1 a 0 1\nR1 a 0 {r}\n.param r=1\n.step param r 1 2 1\n.tran 1u 1m\n.end\n";
    let step = s.write("step.cir", step);
    let r = cli(&["run", &step, "--steady", "v(a)"]);
    assert_eq!(r.code, 2);
    assert_eq!(r.err, usage("error: --steady cannot be used with .step"));
}

#[test]
fn steady018_c06_auto_finds_the_astable_period() {
    let r = run("astable.cir", &["--steady", "auto"]);
    let (_, period, _) = settled(&r);
    assert!(
        near(period, reference("astable", "period_s"), 1e-3),
        "{period}"
    );
}

#[test]
fn steady018_c07_c14_no_pattern_on_dc() {
    let plain = run("dc.cir", &[]);
    for more in [&[][..], &["--steady-stop"]] {
        let r = run("dc.cir", &[&["--steady", "auto"], more].concat());
        assert_eq!(r.code, 0);
        assert_eq!(r.out, plain.out);
        let warning = "warning W0320: steady: no recurring pattern on 'v(in)': \
                       0 rising edges, 7 needed\n";
        assert_eq!(r.err, format!("{warning}{NO_PATTERN}"));
    }
}

#[test]
fn steady018_c09_growing_oscillation_never_settles() {
    let (change, metric) = not_settled(&run("growing.cir", &["--steady", "v(out)"]));
    assert!(change > 1e-5, "{change}");
    assert!(metric.ends_with(" v(out)"), "{metric}");
}

#[test]
fn steady018_c10_slow_drift_needs_a_strict_tolerance() {
    let r = run(
        "slow_rc.cir",
        &["--steady", "v(in)", "--steady-tol", "1e-6"],
    );
    let (_, metric) = not_settled(&r);
    assert!(metric.ends_with(" v(out)"), "{metric}");
    let r = run(
        "slow_rc.cir",
        &["--steady", "v(in)", "--steady-tol", "5e-2"],
    );
    // The documented limit: settled long before the final value (tau = 1 s).
    assert!(settled(&r).0 < 0.5);
}

#[test]
fn steady018_c11_c21_period_of_a_square_wave() {
    for more in [&[][..], &["--fixed-step", "--max-step", "10u"]] {
        let r = run("square1k.cir", &[&["--steady", "v(in)"], more].concat());
        let (_, period, _) = settled(&r);
        assert!(near(period, 1e-3, 1e-3), "{period}");
        assert!(!near(period, 2e-3, 1e-3) && !near(period, 0.5e-3, 1e-3));
    }
}

#[test]
fn steady018_c12_c13_stop_when_settled() {
    let plain = run("buck.cir", &[]).out;
    let stop = &["--steady", "v(out)", "--steady-stop"][..];
    let r = run("buck.cir", stop);
    let (t, period, _) = settled(&r);
    let end = last_time(&r.out);
    assert!(end >= t - 1e-9 && end <= t + period, "{end} {t}");
    assert!(plain.starts_with(&r.out) && r.out.len() < plain.len() / 2);
    let more = run(
        "buck.cir",
        &[stop, &["--steady-extra-cycles", "5"]].concat(),
    );
    assert!(plain.starts_with(&more.out));
    // At most one step of the .tran maximum later.
    let later = last_time(&more.out) - end;
    assert!(
        later >= 5.0 * period - 1e-9 && later <= 5.0 * period + 2e-7,
        "{later}"
    );
    // Pass/fail mode uses the same rows.
    let none = run("buck.cir", &[stop, &["--record", "none"]].concat());
    assert_eq!((none.code, none.out.as_str()), (0, ""));
    assert_eq!(none.err, r.err);
}

#[test]
fn steady018_c15_c16_detection_changes_nothing() {
    for (name, probe) in [
        ("buck.cir", "v(out)"),
        ("astable.cir", "i(vcc)"),
        ("pwm_rc.cir", "auto"),
        ("growing.cir", "V(OUT)"),
        ("square1k.cir", "I(V1)"),
    ] {
        let plain = run(name, &[]);
        assert!(!plain.err.contains("steady"), "{}", plain.err);
        let r = run(name, &["--steady", probe]);
        assert_eq!(r.code, 0);
        assert!(r.out == plain.out, "{name}");
        assert_eq!(r.err.matches("steady:").count(), 1, "{}", r.err);
    }
}

#[test]
fn steady018_c17_filtered_pwm() {
    let (_, period, _) = settled(&run("pwm_rc.cir", &["--steady", "v(pwm)"]));
    assert!(near(period, 50e-6, 1e-3), "{period}");
}

#[test]
fn steady018_c18_c19_rust_interface() {
    let probe = |p: &str| PatternSettings {
        probe: Some(p.to_owned()),
        ..PatternSettings::default()
    };
    let r = report("buck.cir", probe("v(gate)"));
    assert_eq!(r.status, PatternStatus::Settled);
    assert!(r.edges_seen >= 7 && r.settle_cycles == r.edges_seen - 1);
    assert_eq!(r.probe, "v(gate)");
    assert!((r.level - 2.5).abs() < 1e-9, "{}", r.level);
    assert!(near(r.period_s.expect("period"), 1e-5, 1e-6));
    assert!(r.settled_at_s.is_some_and(|t| t > 0.0 && t < 2e-3));
    let r = report("dc.cir", probe("v(out)"));
    assert_eq!(r.status, PatternStatus::NoPattern);
    assert_eq!((r.period_s, r.settled_at_s), (None, None));
    assert_eq!((r.edges_seen, r.settle_cycles), (0, 0));
}

#[test]
fn steady018_c20_two_edges_are_too_few() {
    let mut s = Scratch::new();
    let net = "t\nV1 in 0 PULSE(0 1 0.5m 1u 1u 499u 1m)\nR1 in 0 1k\n.tran 10u 2.2m 0 10u\n.end\n";
    let r = cli(&["run", &s.write("two.cir", net), "--steady", "v(in)"]);
    assert_eq!(r.code, 0);
    assert_eq!(
        r.err,
        format!(
            "warning W0320: steady: no recurring pattern on 'v(in)': 2 rising edges, 7 needed\n\
             {NO_PATTERN}"
        )
    );
}

#[test]
fn steady018_c22_too_short_for_the_buck() {
    let mut s = Scratch::new();
    let text = std::fs::read_to_string(circuit("buck.cir")).expect("file");
    let short = text.replace(".tran 200n 2m ", ".tran 200n 0.2m ");
    assert_ne!(short, text);
    let r = cli(&["run", &s.write("short.cir", &short), "--steady", "v(gate)"]);
    let (change, _) = not_settled(&r);
    assert!(change > 1e-3, "{change}");
}

/// A stored result holds no report: the cache stays off, the run gives one.
#[test]
fn the_cache_is_off() {
    let r = run("dc.cir", &["--steady", "v(out)", "--cache"]);
    assert_eq!(r.code, 0);
    assert!(r.err.starts_with("cache: off for --steady\n"), "{}", r.err);
    assert!(r.err.ends_with(NO_PATTERN) && !r.err.contains("stored"));
}

#[test]
fn the_page_explains_the_codes() {
    let (doc, dir) = support::repo_doc("docs/api/steady.md");
    for text in [
        "**E0320 explained:**",
        "**E0321 explained:**",
        "**W0320 explained:**",
    ] {
        assert!(doc.contains(text), "{text}");
    }
    assert_eq!(support::broken_links(&doc, &dir), Vec::<String>::new());
    let help = cli(&["--help"]).out;
    for option in ["", "-tol", "-abstol", "-cycles", "-stop", "-extra-cycles"] {
        let option = format!("--steady{option}");
        assert!(help.contains(&option) && doc.contains(&option), "{option}");
    }
}

#[test]
fn a_large_absolute_tolerance_settles_earlier_more_cycles_later() {
    let at = |more: &[&str]| settled(&run("buck.cir", &[&["--steady", "v(gate)"], more].concat()));
    let (usual, _, cycles) = at(&[]);
    let (early, ..) = at(&["--steady-abstol", "100m"]);
    let (late, _, more) = at(&["--steady-cycles", "6"]);
    assert!(early < usual && usual < late, "{early} {usual} {late}");
    assert!(more >= cycles + 3, "{more} {cycles}");
}
