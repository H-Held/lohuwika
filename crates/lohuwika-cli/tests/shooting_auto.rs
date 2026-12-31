// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#173: `run --shoot auto --steady <probe>`; `shoot173_cNN` is check CNN of the ticket.

use crate::support;

use lohuwika_core::pattern::PatternSettings;
use lohuwika_core::sim::circuit::{FoundPeriod, Settings, ShootResult, ShootSettings};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
use support::{cli, Run, Scratch};

const PERIOD: f64 = 1e-5;
const AUTO: [&str; 4] = ["--shoot", "auto", "--steady", "v(sw)"];

fn data(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// `run` of a file; its path is `<name>` on standard error.
fn run(name: &str, args: &[&str]) -> Run {
    let path = data(name);
    let mut r = cli(&[&["run", &path], args].concat());
    r.err = r.err.replace(&path, name);
    r
}

/// `run` of `body` with a title line and `.end`; its path is `t.cir` on standard error.
fn run_text(body: &str, args: &[&str]) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut r = cli(&[&["run", &path], args].concat());
    r.err = r.err.replace(&path, "t.cir");
    r
}

/// Failed with exit code 1 and exactly this text, and nothing on standard output.
fn failed(r: &Run, err: &str) {
    assert_eq!((r.code, r.err.as_str(), r.out.as_str()), (1, err, ""));
}

fn load(name: &str) -> Simulation {
    import(&data(name))
}

fn import(path: &str) -> Simulation {
    let flat = load_spice_file(path, &ReadOptions::default(), &FlattenOptions::default());
    let Ok(s) = build_simulation(&flat, &ImportOptions::default()) else {
        panic!("import of {path}");
    };
    s
}

/// The period of `s` on `probe`, and the solution from there.
fn auto(s: &Simulation, probe: &str) -> (FoundPeriod, Result<ShootResult, lohuwika_core::Error>) {
    let pattern = PatternSettings {
        probe: Some(probe.to_owned()),
        ..PatternSettings::default()
    };
    let settings = Settings {
        pattern: Some(pattern),
        ..s.settings.clone()
    };
    let found = s.circuit.find_period(&settings, &mut String::new());
    let found = found.expect("period");
    let shoot = ShootSettings {
        start: Some(found.start.clone()),
        ..ShootSettings::new(found.period_s)
    };
    let result = s.circuit.shoot(&s.settings, &shoot);
    (found, result)
}

/// Largest difference of two solutions, 1: `abstol + shoot-tol * |x|`.
fn distance(a: &ShootResult, b: &ShootResult, abs_tol: f64) -> f64 {
    assert_eq!(a.states, b.states);
    let tol = ShootSettings::new(1.0).rel_tol;
    let pairs = a.x0.iter().zip(&b.x0);
    let each = pairs.map(|(a, b)| (a - b).abs() / (abs_tol + tol * a.abs()));
    each.fold(0.0, f64::max)
}

#[test]
fn shoot173_c01_buck_converges() {
    let r = run("shooting/buck.cir", &AUTO);
    assert_eq!(r.code, 0, "{}", r.err);
    let (found, result) = auto(&load("shooting/buck.cir"), "v(sw)");
    assert!(found.from_source);
    assert!(result.expect("solution").residual <= 1.0);
}

#[test]
fn shoot173_c02_auto_needs_a_probe() {
    let s = Scratch::new();
    let out = s.path("out.csv");
    let file = out.to_string_lossy().into_owned();
    let r = run("shooting/buck.cir", &["--shoot", "auto", "-o", &file]);
    let want = "shooting/buck.cir: error[E0361]: --shoot auto needs --steady <probe>\n";
    failed(&r, want);
    assert!(!out.exists());
}

#[test]
fn shoot173_c03_same_solution_as_with_the_period() {
    let r = run("shooting/buck.cir", &AUTO);
    let first = r.out.lines().next().expect("comment");
    let want = "# shooting: period=1e-05 s (auto, probe v(sw)), iterations=";
    assert!(first.starts_with(want), "{first}");
    let s = load("shooting/buck.cir");
    let (found, result) = auto(&s, "v(sw)");
    assert_eq!(found.period_s.to_bits(), PERIOD.to_bits());
    let detected = found.report.period_s.expect("period");
    assert!((detected - PERIOD).abs() <= 1e-3 * PERIOD, "{detected}");
    let given = s.circuit.shoot(&s.settings, &ShootSettings::new(PERIOD));
    let far = distance(
        &given.expect("solution"),
        &result.expect("solution"),
        s.settings.abs_tol,
    );
    assert!(far <= 1.0, "{far}");
}

#[test]
fn shoot173_c04_no_edges_is_e0364() {
    let s = Scratch::new();
    let out = s.path("out.csv");
    let file = out.to_string_lossy().into_owned();
    let args = ["--shoot", "auto", "--steady", "v(out)", "-o", &file];
    let r = run("shooting/dc.cir", &args);
    let want = "shooting/dc.cir: error[E0364]: shooting: no period detected on 'v(out)' before \
                t=5e-3 s\n";
    failed(&r, want);
    assert!(!out.exists());
}

#[test]
fn shoot173_c05_the_period_is_told_first() {
    let r = run("shooting/buck.cir", &AUTO);
    let line = r.err.lines().next().expect("line");
    let want = "shooting: period 1e-05 s detected on 'v(sw)' at t=";
    let at = line.strip_prefix(want).and_then(|l| l.strip_suffix(" s"));
    let at: f64 = at.expect(line).parse().expect("number");
    assert!((5e-5..6e-3).contains(&at), "{at}");
    assert_eq!(r.err.matches("detected").count(), 1);
}

#[test]
fn shoot173_c06_a_given_period_has_no_detection() {
    let r = run("shooting/buck.cir", &["--shoot", "1e-5"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(!r.err.contains("shooting: period"), "{}", r.err);
    let first = r.out.lines().next().expect("comment");
    let count = first.strip_prefix("# shooting: period=1e-05 s, iterations=");
    assert!(count.is_some_and(|n| n.parse::<usize>().is_ok()), "{first}");
}

#[test]
fn shoot173_c07_unknown_probe_is_e0320() {
    let args = ["--shoot", "auto", "--steady", "v(nothing)"];
    let r = run("shooting/buck.cir", &args);
    let want = "lohuwika: error E0320: steady: probe 'v(nothing)' not found\n";
    failed(&r, want);
}

#[test]
fn shoot173_c08_a_wrong_period_gives_another_result() {
    let s = load("shooting/buck.cir");
    let right = auto(&s, "v(sw)").1.expect("solution");
    let wrong = s.circuit.shoot(&s.settings, &ShootSettings::new(1.1e-5));
    match wrong {
        Ok(wrong) => assert!(distance(&right, &wrong, s.settings.abs_tol) > 1.0),
        Err(e) => assert!(e.message().starts_with("E0360: "), "{}", e.message()),
    }
    // The comparison finds a small error too.
    let mut moved = right.clone();
    moved.x0[0] *= 1.0 + 1e-5;
    assert!(distance(&right, &moved, s.settings.abs_tol) > 1.0);
}

/// The output of the converter still drifts and moves its own edges by 0.3 %: more than a source
/// may be away. Negative: this period must not pass.
#[test]
fn a_period_that_is_slightly_off_is_refused() {
    let args = [
        "--shoot",
        "auto",
        "--steady",
        "v(out)",
        "--steady-tol",
        "0.01",
    ];
    let r = run("shooting/buck.cir", &args);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let lines: Vec<&str> = r.err.lines().collect();
    assert_eq!(lines.len(), 3, "{}", r.err);
    let period = lines[0].strip_prefix("shooting: period ").expect(lines[0]);
    let period: f64 = period.split(' ').next().expect("word").parse().expect("s");
    assert!((period - PERIOD).abs() > 1e-3 * PERIOD, "{period}");
    let want = "warning: shooting: source between 'drive' and '0' does not repeat with the period ";
    assert!(lines[1].starts_with(want), "{}", lines[1]);
    let want = "shooting/buck.cir: error[E0360]: shooting: no convergence after ";
    assert!(lines[2].starts_with(want), "{}", lines[2]);
}

/// Two clocks of 10 us and 20 us: the signals of the fast one never count as settled, because
/// every column has to repeat. The slow one gives the common period.
#[test]
fn a_part_of_the_period_is_not_taken() {
    let body = "V1 a 0 pulse(0 1 0 0.1u 0.1u 4.9u 10u)\nV2 b 0 pulse(0 1 0 0.1u 0.1u 9.9u 20u)\n\
                R1 a c 1k\nR2 b c 100k\nC1 c 0 10n\n.tran 0.1u 1m";
    let with = |probe| run_text(body, &["--shoot", "auto", "--steady", probe]);
    let want = "t.cir: error[E0364]: shooting: no period detected on 'v(a)' before t=1e-3 s\n";
    failed(&with("v(a)"), want);
    let r = with("v(b)");
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("# shooting: period=2e-05 s (auto, "));
}

/// A multiple of the period is a period too, but a notice tells the shorter one.
#[test]
fn a_multiple_of_the_period_gives_a_notice() {
    let mut s = load("shooting/buck.cir");
    let (found, _) = auto(&s, "v(sw)");
    let mut notices = |times: f64| {
        s.settings.stop = 1e-4;
        s.settings.shoot = Some(ShootSettings {
            start: Some(found.start.clone()),
            ..ShootSettings::new(times * PERIOD)
        });
        s.circuit.run(&s.settings).expect("run").notices
    };
    assert_eq!(notices(1.0), Vec::<String>::new());
    let want =
        "shooting: the solution already repeats after 1e-5 s, a part of 3.0000000000000004e-5 s";
    assert_eq!(notices(3.0), [want]);
}

/// Two clocks that are 0.05 % apart: each is near the detected period, only one can be it.
#[test]
fn clocks_that_are_nearly_the_same_are_refused() {
    let body =
        "V1 a 0 pulse(0 1 0 0.1u 0.1u 4.9u 10u)\nV2 b 0 pulse(0 1 0 0.1u 0.1u 4.9u 10.005u)\n\
                R1 a c 1k\nR2 b c 1k\nC1 c 0 10n\n.tran 0.1u 1m";
    let r = run_text(body, &["--shoot", "auto", "--steady", "v(a)"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let want = "warning: shooting: source between 'a' and '0' does not repeat with the period \
                1.0005e-5 s\nt.cir: error[E036";
    assert!(r.err.contains(want), "{}", r.err);
}

/// Without a source the period is only as exact as the detection: too little for the usual
/// tolerance, enough for a larger one.
#[test]
fn a_free_running_circuit_needs_a_larger_tolerance() {
    let args = ["--shoot", "auto", "--steady", "v(c1)"];
    let r = run("steady/astable.cir", &args);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let lines: Vec<&str> = r.err.lines().collect();
    assert_eq!(lines.len(), 3, "{}", r.err);
    let want = "warning: shooting: no source has the detected period 1.02";
    assert!(lines[1].starts_with(want), "{}", lines[1]);
    let end = " s, it is only as exact as the detection";
    assert!(lines[1].ends_with(end), "{}", lines[1]);
    assert!(lines[2].contains("error[E0360]"), "{}", lines[2]);

    let r = run(
        "steady/astable.cir",
        &[&args[..], &["--shoot-tol", "1e-3"]].concat(),
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let table = support::Table::parse(r.out.split_once('\n').expect("comment").1);
    let c1 = table.col("v(c1)");
    let size =
        c1.iter().fold(0.0_f64, |m, v| m.max(*v)) - c1.iter().fold(9.0_f64, |m, v| m.min(*v));
    assert!(size > 4.0, "{size}");
}

/// Every constant solution repeats, whatever the period is. Here the shooting starts in the state
/// of a circuit with a sine, and the circuit itself has none.
#[test]
fn a_solution_that_stands_still_is_e0368() {
    let mut s = Scratch::new();
    let mut with = |volts: &str| {
        let body = format!("V1 a 0 sin(1 {volts} 1k)\nR1 a b 1k\nC1 b 0 0.1u\n.tran 5u 20m");
        import(&s.write("t.cir", &format!("test\n{body}\n.end\n")))
    };
    let (sine, still) = (with("1"), with("0"));
    let (found, result) = auto(&sine, "v(b)");
    assert!(result.is_ok());
    let shoot = ShootSettings {
        start: Some(found.start),
        ..ShootSettings::new(found.period_s)
    };
    let e = still.circuit.shoot(&still.settings, &shoot);
    let e = e.expect_err("no pattern");
    let want = "E0368: shooting: 'v(b)' does not repeat its pattern in the solution, peak-to-peak ";
    assert!(e.message().starts_with(want), "{}", e.message());
}

#[test]
fn a_start_of_another_circuit_is_refused() {
    let (found, _) = auto(&load("shooting/buck.cir"), "v(sw)");
    let other = load("shooting/dc.cir");
    let shoot = ShootSettings {
        start: Some(found.start),
        ..ShootSettings::new(PERIOD)
    };
    let e = other.circuit.shoot(&other.settings, &shoot);
    let e = e.expect_err("another circuit");
    assert_eq!(e.message(), "shooting: the start is of another circuit");
}

/// The options of `--steady` and `--shoot` keep their meaning, and the signal can be chosen.
#[test]
fn other_options_go_along() {
    let with = |args: &[&str]| run("steady/buck.cir", &[&["--shoot", "auto"], args].concat());
    let at = |r: &Run| {
        assert_eq!(r.code, 0, "{}", r.err);
        let line = r.err.lines().next().expect("line");
        let t = line.rsplit_once("t=").expect(line).1;
        t.trim_end_matches(" s").parse::<f64>().expect("number")
    };
    let usual = at(&with(&["--steady", "v(sw)"]));
    assert!(at(&with(&["--steady", "v(sw)", "--steady-cycles", "9"])) > usual);
    let r = with(&["--steady", "auto", "--steady-stop"]);
    assert!(at(&r) > 0.0 && r.out.contains("period=1e-05 s (auto, probe v("));
    assert!(!r.err.contains("steady:"), "{}", r.err);
    let r = with(&["--steady", "v(sw)", "--shoot-iter", "1"]);
    let want = "error[E0360]: shooting: no convergence after 1 iterations";
    assert!(r.code == 1 && r.err.contains(want), "{}", r.err);
    let r = with(&["--steady", "v(sw)", "--reuse", "x.bin"]);
    assert_eq!((r.code, r.out.as_str()), (2, ""));
    assert!(r.err.contains("--steady cannot be used with --reuse"));
}

#[test]
fn a_part_with_other_memory_is_refused_before_the_search() {
    let body = "V1 in 0 pulse(0 1 0 1u 1u 0.3m 1m)\nR1 out 0 1k\n\
                E1 out 0 in 0 laplace={exp(-0.1m*s)/(1+1m*s)}\n.tran 5u 10m";
    let r = run_text(body, &["--shoot", "auto", "--steady", "v(in)"]);
    let want = "t.cir: error[E0365]: shooting: delayed source between 'e1#delay' and '0' has a \
                memory that shooting cannot set\n";
    failed(&r, want);
}

#[test]
fn the_page_explains_the_codes() {
    let (doc, dir) = support::repo_doc("docs/api/shooting.md");
    for code in ["E0361", "E0364", "E0368"] {
        assert!(doc.contains(&format!("**{code} explained:**")), "{code}");
    }
    assert_eq!(support::broken_links(&doc, &dir), Vec::<String>::new());
    assert!(cli(&["--help"]).out.contains("--shoot <seconds|auto>"));
}
