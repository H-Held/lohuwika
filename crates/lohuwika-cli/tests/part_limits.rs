// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#177: a library part reports use outside of its declared range (eval C1 to C14,
//! C19, C20, C22 to C25).

use crate::support;

use std::fs;
use std::path::Path;

use serde_json::Value;
use support::{cli, unique_temp_dir, Run, Scratch, Table, ROOT, SOLVERS};

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/limits/lib");
/// 0 V to 10 V in 1 ms, then constant.
const RAMP: &str = "PWL(0 0 1m 10)";
/// C1 without the time at the end.
const C1: &str = "error E1470: x1 (generic_lim_test): damage: v_max: 10 V above max 5 V, first at ";

/// `X1` between `a` and ground at the source `a`, enable pin at the voltage `en`.
fn netlist(a: &str, en: &str, analysis: &str) -> String {
    format!("t\nV1 a 0 {a}\nVE en 0 {en}\nX1 a 0 en generic_lim_test\n{analysis}\n.end\n")
}

/// `run` of `text` with the test library and the library of the project.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let library = format!("{ROOT}/library");
    let mut args = vec!["run", f.as_str(), "--library", LIB, "--library", &library];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// The time at the end of the only line of `err`, which starts with `head`.
fn first_at(err: &str, head: &str) -> f64 {
    let rest = err.strip_prefix(head).unwrap_or_else(|| panic!("{err}"));
    let time = rest.strip_suffix(" s\n").unwrap_or_else(|| panic!("{err}"));
    time.parse().unwrap_or_else(|_| panic!("{err}"))
}

#[test]
fn c1_a_value_above_the_limit_is_an_error_and_the_run_goes_on() {
    for solver in SOLVERS {
        let r = run(&netlist(RAMP, "0", &format!("{solver}.tran 10u 2m")), &[]);
        assert_eq!(r.code, 3, "{}", r.err);
        let t = first_at(&r.err, C1);
        assert!((t - 0.5e-3).abs() <= 10e-6, "{t}");
        let table = Table::parse(&r.out);
        assert!((table.at("v(a)", 2e-3) - 10.0).abs() < 1e-9);
    }
}

#[test]
fn c2_c7_below_and_at_the_limit_is_no_violation() {
    for (source, analysis) in [
        ("PWL(0 0 1m 4.9)", ".tran 10u 2m"),
        ("5", ".tran 10u 2m"),
        ("5", ".op"),
    ] {
        let r = run(&netlist(source, "0", analysis), &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{source} {analysis}");
    }
}

#[test]
fn c3_c4_a_limit_with_when_counts_only_while_it_is_true() {
    let r = run(&netlist("1", "3", ".tran 10u 2m"), &[]);
    let line = "error E1470: x1 (generic_lim_test): malfunction: v_work: 1 V below min 2 V, first \
                at 0 s\n";
    assert_eq!((r.code, r.err.as_str()), (3, line));
    let r = run(&netlist("1", "0", ".tran 10u 2m"), &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

#[test]
fn c5_c6_a_violation_counts_only_when_it_is_longer_than_min_time() {
    let dip = |width: &str| {
        let source = format!("PULSE(3 1 10u 1n 1n {width} 1)");
        run(&netlist(&source, "3", ".tran 50n 50u"), &[])
    };
    let r = dip("0.5u");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let r = dip("2u");
    assert_eq!(r.code, 3);
    let head = "error E1470: x1 (generic_lim_test): malfunction: v_work: 1 V below min 2 V, first \
                at ";
    assert!((first_at(&r.err, head) - 10e-6).abs() < 0.1e-6, "{}", r.err);
}

/// Several short dips do not add up, several long ones give one line.
#[test]
fn repeated_violations_give_one_line() {
    let dips = |width: &str| {
        let source = format!("PULSE(3 1 10u 1n 1n {width} 10u)");
        run(&netlist(&source, "3", ".tran 50n 50u"), &[])
    };
    assert_eq!(dips("0.8u").code, 0);
    let r = dips("2u");
    assert_eq!((r.code, r.err.lines().count()), (3, 1), "{}", r.err);
}

#[test]
fn c8_c9_the_pin_limits_of_the_ldo_are_checked() {
    let ldo = |volts: &str| {
        run(
            &format!("t\nV1 a 0 {volts}\nX1 a b 0 generic_ldo_regulator\nR1 b 0 100\n.op\n.end\n"),
            &[],
        )
    };
    let r = ldo("18");
    let line = "error E1470: x1 (generic_ldo_regulator): damage: vin.abs_max_voltage: 18 V above \
                max 16 V, first at 0 s\n";
    assert_eq!((r.code, r.err.as_str()), (3, line));
    let r = ldo("12");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// The input of the LDO is too low for its output: a malfunction, but not while the supply
/// ramps up.
#[test]
fn the_ldo_reports_an_input_too_low_but_no_ramp() {
    let ldo = |source: &str, analysis: &str| {
        run(
            &format!("t\nV1 a 0 {source}\nX1 a b 0 generic_ldo_regulator\nR1 b 0 100\n{analysis}\n.end\n"),
            &[],
        )
    };
    let r = ldo("3", ".op");
    let line = "error E1470: x1 (generic_ldo_regulator): malfunction: undervoltage: 3 V below min \
                3.6 V, first at 0 s: input too low, the output is not regulated\n";
    assert_eq!((r.code, r.err.as_str()), (3, line));
    let r = ldo("PWL(0 0 5m 5)", ".tran 10u 30m");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

#[test]
fn c10_c11_ratings_warn_and_off() {
    let text = netlist(RAMP, "0", ".tran 10u 2m");
    let r = run(&text, &["--ratings", "warn"]);
    assert_eq!(r.code, 0);
    first_at(&r.err, &C1.replace("error E1470", "warning W1470"));
    let r = run(&text, &["--ratings", "off"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let r = run(&text, &["--ratings", "strict"]);
    assert_eq!(r.code, 3);
    first_at(&r.err, C1);
}

#[test]
fn c12_the_operating_point_is_checked() {
    let r = run(&netlist("10", "0", ".op"), &[]);
    assert_eq!((r.code, r.err), (3, format!("{C1}0 s\n")));
    assert!(r.out.contains("v(a),10,V"), "{}", r.out);
}

/// The JSON report of `run` with `more`.
fn json(text: &str, more: &[&str]) -> (i32, Value) {
    let s = Scratch::new();
    let file = s.path("r.json").display().to_string();
    let mut args = vec!["--report", "json", file.as_str()];
    args.extend(more);
    let r = run(text, &args);
    let text = std::fs::read_to_string(&file).expect("report");
    (r.code, serde_json::from_str(&text).expect("json"))
}

#[test]
fn c13_c14_c23_the_json_report_lists_the_violated_limits() {
    let schema: Value =
        serde_json::from_str(include_str!("../../../docs/api/report.schema.json")).expect("schema");
    let (code, v) = json(&netlist(RAMP, "0", ".tran 10u 2m"), &[]);
    assert_eq!((code, v["status"].as_str()), (3, Some("failed")));
    assert_eq!(support::validate_schema(&schema, &v), Vec::<String>::new());
    let limits = v["limits"].as_array().expect("limits");
    assert_eq!(limits.len(), 1);
    let l = &limits[0];
    for (key, want) in [
        ("instance", "x1"),
        ("part", "generic_lim_test"),
        ("effect", "damage"),
        ("name", "v_max"),
        ("unit", "V"),
        ("side", "max"),
    ] {
        assert_eq!(l[key], want, "{key}");
    }
    for (key, want) in [
        ("worst", 10.0),
        ("limit", 5.0),
        ("first", 0.5e-3),
        ("outside", 1.5e-3),
    ] {
        let got = l[key].as_f64().expect(key);
        assert!((got - want).abs() <= want * 1e-6, "{key}: {got}");
    }
    assert_eq!(v["errors"][0]["code"], "E1470");

    let (code, v) = json(&netlist("PWL(0 0 1m 4.9)", "0", ".tran 10u 2m"), &[]);
    assert_eq!((code, &v["limits"]), (0, &serde_json::json!([])));
    assert_eq!(support::validate_schema(&schema, &v), Vec::<String>::new());
    let (_, v) = json(&netlist(RAMP, "0", ".tran 10u 2m"), &["--ratings", "off"]);
    assert_eq!(v.get("limits"), None);
}

/// `lohuwika test` of C1 with the peak `volts`.
fn project(volts: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    s.write(
        "p.cir",
        &netlist(&format!("PWL(0 0 1m {volts})"), "0", ".tran 10u 2m"),
    );
    let p = s.write(
        "p.lohuwika.toml",
        "netlist = \"p.cir\"\n[[tests]]\nname = \"ramp\"\nrun = { analysis = \"tran\", stop = \
         \"2 ms\" }\nexpect = [{ probe = \"v(a)\", at = \"2 ms\", min = \"1 V\" }]\n",
    );
    let mut args = vec!["test", p.as_str()];
    args.extend(more);
    cli(&args)
}

#[test]
fn c13_c14_the_test_command_fails_on_a_violated_limit() {
    let r = project("10", &["--library", LIB, "--json"]);
    assert_eq!(r.code, 3, "{}", r.err);
    let v: Value = serde_json::from_str(&r.out).expect("json");
    let t = &v["tests"][0];
    assert_eq!(
        (t["status"].as_str(), t["limits"][0]["name"].as_str()),
        (Some("fail"), Some("v_max"))
    );
    assert_eq!(t["failure"]["check"], "x1 v_max max");
    assert_eq!(t["failure"]["value"], 10.0);
    first_at(&r.err, C1);

    let r = project("4.9", &["--library", LIB, "--json"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&r.out).expect("json");
    assert_eq!(v["tests"][0]["status"], "pass");
    assert_eq!(v["tests"][0]["limits"], serde_json::json!([]));
}

#[test]
fn the_test_command_takes_ratings_and_library() {
    let r = project("10", &["--library", LIB, "--ratings", "warn"]);
    assert_eq!(r.code, 0, "{}", r.out);
    assert!(r.err.starts_with("warning W1470: x1 "), "{}", r.err);
    let r = project("10", &["--library", LIB, "--ratings", "off"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let usage = |what: &str| format!("lohuwika: error: {what}\nRun 'lohuwika --help' for usage.\n");
    let r = project("10", &["--ratings", "loud"]);
    assert_eq!(
        (r.code, r.err),
        (2, usage("option --ratings needs warn, strict or off"))
    );
    let r = project("10", &["--library"]);
    assert_eq!(
        (r.code, r.err),
        (2, usage("option --library needs a directory"))
    );
}

#[test]
fn c19_c25_the_electrolytic_capacitor_reports_reversed_polarity() {
    let cap = |volts: &str| {
        run(
            &format!("t\nV1 a 0 {volts}\nR1 a b 10\nX1 b 0 generic_capacitor_electrolytic\n.tran 10u 20m\n.end\n"),
            &[],
        )
    };
    let r = cap("-2");
    let head = "error E1470: x1 (generic_capacitor_electrolytic): damage: reverse_voltage: -2 V \
                below min -1 V, first at 0 s: reversed polarity\n";
    assert_eq!((r.code, r.err.as_str()), (3, head));
    let r = cap("5");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// C20, C24: the check only reads. Same bytes and the same steps with and without it.
#[test]
fn c20_c24_the_check_does_not_change_the_run() {
    let text = netlist(RAMP, "0", ".tran 10u 2m");
    let steps = |err: &str| -> Value {
        let line = err.lines().find(|l| l.starts_with('{')).expect("timing");
        let v: Value = serde_json::from_str(line).expect("json");
        serde_json::json!([v["samples"], v["accepted"], v["rejected"], v["newton"]])
    };
    let on = run(&text, &["--timing"]);
    let off = run(&text, &["--timing", "--ratings", "off"]);
    assert_eq!((on.code, off.code), (3, 0));
    assert!(on.out == off.out, "results differ");
    assert_eq!(steps(&on.err), steps(&off.err));
}

#[test]
fn c22_one_line_per_instance() {
    let text = "t\n.subckt sub a\nXU1 a 0 0 generic_lim_test\n.ends\nV1 a 0 10\n\
                X1 a 0 0 generic_lim_test\nX2 a 0 0 generic_lim_test\nX3 a sub\n.op\n.end\n";
    let r = run(text, &[]);
    assert_eq!(r.code, 3);
    let mut names: Vec<&str> = r
        .err
        .lines()
        .map(|l| l.split(' ').nth(2).expect("name"))
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["x1", "x2", "x3.xu1"], "{}", r.err);
}

/// Every way to run gives the same lines.
#[test]
fn other_ways_to_run_check_too() {
    let text = netlist(RAMP, "0", ".tran 10u 2m");
    let want = run(&text, &[]).err;
    for more in [
        &["--record", "none"][..],
        &["--fixed-step"],
        &["--window", "0,0.1m"],
    ] {
        let r = run(&text, more);
        assert_eq!(r.code, 3, "{more:?}");
        first_at(
            &r.err
                .lines()
                .last()
                .map(|l| format!("{l}\n"))
                .expect("line"),
            C1,
        );
    }
    assert_eq!(run(&text, &["--save", "v(a)"]).err, want);
}

/// `.step`: the lines of each run, exit code 3 when one of them violates a limit.
#[test]
fn a_sweep_reports_the_runs_outside() {
    let text = |last: &str| {
        netlist("{v}", "0", ".tran 10u 1m").replace(
            "V1",
            &format!(".param v=1\n.step param v list 1 {last}\nV1"),
        )
    };
    let r = run(&text("10"), &[]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_eq!(r.err.matches("error E1470").count(), 1, "{}", r.err);
    let r = run(&text("4"), &[]);
    assert_eq!((r.code, r.err.contains("E1470")), (0, false), "{}", r.err);
}

/// A run that stops with a solver error: the violations until then come first, the error of
/// the solver decides the exit code.
#[test]
fn violations_come_before_the_error_of_the_solver() {
    let text = netlist(RAMP, "0", ".tran 10u 2m");
    for more in [
        &["--max-steps", "150"][..],
        &["--max-steps", "150", "--record", "none"],
    ] {
        let mut args = vec!["--fixed-step"];
        args.extend(more);
        let r = run(&text, &args);
        assert_eq!(r.code, 1, "{}", r.err);
        let at = |what: &str| r.err.find(what).unwrap_or_else(|| panic!("{}", r.err));
        assert!(at("error E1470: x1") < at("t.cir: error: "), "{}", r.err);
    }
}

/// The HTML page lists the violated limits.
#[test]
fn the_html_page_shows_the_limits() {
    let page = |source: &str| {
        let s = Scratch::new();
        let file = s.path("r.html").display().to_string();
        run(
            &netlist(source, "0", ".tran 10u 2m"),
            &["--report", "html", &file],
        );
        std::fs::read_to_string(&file).expect("page")
    };
    let bad = page(RAMP);
    assert!(bad.contains("<h2>Part limits</h2>\n<ul>\n<li class=\"over\">x1 (generic_lim_test): damage: v_max: 10 V above max 5 V"));
    assert!(page("4").contains("<h2>Part limits</h2>\n<p>no violations</p>"));
}

/// A limit whose bounds cross for the given parameters stops the import.
#[test]
fn bounds_that_cross_for_an_instance_are_an_error() {
    let text = |en_min: &str| {
        format!("t\nV1 a 0 1\nX1 a 0 0 generic_lim_test en_min={en_min}\n.op\n.end\n")
    };
    let r = run(&text("101"), &[]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let want = "error[E1472]: generic_lim_test: limit 'en_range': min must not be above max";
    assert!(r.err.contains(want), "{}", r.err);
    assert_eq!(run(&text("-1"), &[]).code, 0);
}

/// `abs_max_current` of a pin: the magnitude of the current into it.
#[test]
fn the_pin_current_of_the_led_is_checked() {
    let led = |ohms: &str| {
        run(
            &format!("t\nV1 a 0 5\nR1 a b {ohms}\nX1 b 0 generic_led\n.op\n.end\n"),
            &[],
        )
    };
    let r = led("50");
    assert_eq!(r.code, 3, "{}", r.err);
    let head = "error E1470: x1 (generic_led): damage: a.abs_max_current: 0.0";
    assert!(r.err.starts_with(head), "{}", r.err);
    assert!(
        r.err.ends_with(" A above max 0.03 A, first at 0 s\n"),
        "{}",
        r.err
    );
    let r = led("330");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// Value and condition can be any expression: a power that counts only after 1 ms.
#[test]
fn a_limit_of_a_longer_expression() {
    let power = |volts: &str| {
        let text = format!("t\nV1 a 0 {volts}\nX1 a 0 generic_lim_power\n.tran 10u 2m\n.end\n");
        run(&text, &[])
    };
    let r = power("20");
    assert_eq!(r.code, 3, "{}", r.err);
    let head = "error E1470: x1 (generic_lim_power): damage: power: 4 W above max 2 W, first at ";
    let t = first_at(&r.err, head);
    assert!((1e-3..=1.02e-3).contains(&t), "{t}");
    let r = power("10");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// LoHuWiKa#260 R1: with a limit of 0 the leakage of the solver is no violation, 1 mV is.
#[test]
fn a_limit_of_zero_has_a_tolerance() {
    let part = Path::new(LIB).join("parts/generic_lim_test.toml");
    let text = fs::read_to_string(part).expect("part");
    let (head, rest) = text.split_once("[[limits]]").expect("limits");
    let model = &rest[rest.find("\n[model]").expect("model")..];
    let dir = unique_temp_dir("lohuwika-lib260");
    fs::create_dir_all(dir.join("parts")).expect("folder");
    let manifest = Path::new(LIB).join("library.toml");
    fs::copy(manifest, dir.join("library.toml")).expect("copy");
    for (value, unit, small, large) in [
        ("V(en, n)", "V", "-0.9u", "-1m"),
        ("V(en, n) / 1000", "A", "-0.9u", "-1m"),
    ] {
        let limit = format!(
            "[[limits]]\nname = \"en_range\"\neffect = \"damage\"\nvalue = \"{value}\"\n\
             unit = \"{unit}\"\nmin = 0\n"
        );
        let text = format!("{head}{limit}{model}");
        fs::write(dir.join("parts/generic_lim_test.toml"), text).expect("write");
        let library = dir.to_string_lossy();
        let mut s = Scratch::new();
        for analysis in [".op", ".tran 1u 10u"] {
            for (en, code) in [(small, 0), (large, 3)] {
                let f = s.write("t.cir", &netlist("1", en, analysis));
                let r = cli(&["run", &f, "--library", &library]);
                assert_eq!(r.code, code, "{value} {en} {analysis}: {}", r.err);
                assert_eq!(r.err.contains("damage: en_range: "), code == 3, "{}", r.err);
            }
        }
    }
    let _ = fs::remove_dir_all(&dir);
}

/// Library with `generic_lim_test`, whose only limit is `limit`; removed at the end.
struct OneLimit(std::path::PathBuf);

impl OneLimit {
    fn new(limit: &str) -> Self {
        let dir = unique_temp_dir("lohuwika-lib318");
        fs::create_dir_all(dir.join("parts")).expect("folder");
        let old = Path::new(LIB);
        fs::copy(old.join("library.toml"), dir.join("library.toml")).expect("copy");
        let part = "parts/generic_lim_test.toml";
        let text = fs::read_to_string(old.join(part)).expect("part");
        let (head, rest) = text.split_once("[[limits]]").expect("limits");
        let model = &rest[rest.find("\n[model]").expect("model")..];
        let limit = format!("[[limits]]\nname = \"lim\"\nunit = \"1\"\n{limit}\n");
        fs::write(dir.join(part), format!("{head}{limit}{model}")).expect("write");
        Self(dir)
    }

    /// `run` with `a` and `en` as sources.
    fn run(&self, a: &str, en: &str, analysis: &str, more: &[&str]) -> Run {
        let mut s = Scratch::new();
        let f = s.write("t.cir", &netlist(a, en, analysis));
        let library = self.0.to_string_lossy();
        let mut args = vec!["run", f.as_str(), "--library", &library];
        args.extend(more);
        cli(&args)
    }
}

impl Drop for OneLimit {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The line of `OneLimit` with `what`.
fn lim(effect: &str, what: &str) -> String {
    format!("error E1470: x1 (generic_lim_test): {effect}: lim: {what}, first at ")
}

/// LoHuWiKa#318 C1, C2: the limits of the report, one line whatever the number of steps.
#[test]
fn a_limit_without_a_number_is_violated() {
    for effect in ["damage", "malfunction"] {
        let l = OneLimit::new(&format!(
            "effect = \"{effect}\"\nvalue = \"sqrt(0 - V(p, n))\"\nmax = 0.5"
        ));
        let line = lim(effect, "value is not a number, max 0.5 1") + "0 s\n";
        for analysis in [".op", ".tran 1u 10u"] {
            let r = l.run("10", "0", analysis, &[]);
            assert_eq!((r.code, r.err.as_str()), (3, line.as_str()), "{analysis}");
        }
        let r = l.run("10", "0", ".op", &["--ratings", "warn"]);
        let warning = line.replace("error E1470", "warning W1470");
        assert_eq!((r.code, r.err), (0, warning));
    }
    let l = OneLimit::new("effect = \"damage\"\nvalue = \"sqrt(V(p, n))\"\nmax = 0.5");
    let r = l.run("0.16", "0", ".tran 1u 10u", &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let r = l.run("10", "0", ".tran 1u 10u", &[]);
    let line = lim("damage", "3.16228 1 above max 0.5 1") + "0 s\n";
    assert_eq!((r.code, r.err), (3, line));
}

/// A limit that is not a number: nothing is inside of it.
#[test]
fn a_bound_without_a_number_is_violated() {
    for (bounds, what) in [
        ("max = \"{sqrt(0 - v_min)}\"", "3 1, max is not a number"),
        ("min = \"{sqrt(0 - v_min)}\"", "3 1, min is not a number"),
        (
            "min = \"{sqrt(0 - v_min)}\"\nmax = 5",
            "3 1, min is not a number",
        ),
    ] {
        let l = OneLimit::new(&format!(
            "effect = \"damage\"\nvalue = \"V(p, n)\"\n{bounds}"
        ));
        let r = l.run("3", "0", ".tran 1u 10u", &[]);
        let line = lim("damage", what) + "0 s\n";
        assert_eq!((r.code, r.err), (3, line), "{bounds}");
    }
    let l = OneLimit::new("effect = \"damage\"\nvalue = \"V(p, n)\"\nmax = \"{sqrt(v_min)}\"");
    let r = l.run("1.4", "0", ".tran 1u 10u", &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// `when` and `min_time` count as for any other value; the time is that of a step.
#[test]
fn a_limit_without_a_number_keeps_when_and_min_time() {
    let l = OneLimit::new(
        "effect = \"damage\"\nvalue = \"sqrt(V(p, n))\"\nmax = 2\nwhen = \"V(en, n) > 1\"\n\
         min_time = \"1 us\"",
    );
    let dip = |width: &str, en: &str| {
        let source = format!("PULSE(1 -1 10u 1n 1n {width} 1)");
        l.run(&source, en, ".tran 50n 50u", &[])
    };
    for (width, en) in [("0.5u", "3"), ("5u", "0")] {
        let r = dip(width, en);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{width} {en}");
    }
    let r = dip("5u", "3");
    assert_eq!(r.code, 3);
    let t = first_at(&r.err, &lim("damage", "value is not a number, max 2 1"));
    assert!((10e-6..=10.1e-6).contains(&t), "{t}");
    // First above the limit, later without a number: the line names the later time.
    let r = l.run("PWL(0 9 10u 9 11u -9)", "3", ".tran 50n 50u", &[]);
    assert_eq!((r.code, r.err.lines().count()), (3, 1), "{}", r.err);
    let t = first_at(&r.err, &lim("damage", "value is not a number, max 2 1"));
    assert!((10.4e-6..=10.7e-6).contains(&t), "{t}");
}

/// The JSON report and `lohuwika test`: `null` for a value that is not a number.
#[test]
fn reports_show_a_limit_without_a_number() {
    let l = OneLimit::new("effect = \"damage\"\nvalue = \"sqrt(0 - V(p, n))\"\nmax = 0.5");
    let mut s = Scratch::new();
    let report = s.write("r.json", "");
    let r = l.run("10", "0", ".tran 1u 10u", &["--report", "json", &report]);
    assert_eq!(r.code, 3, "{}", r.err);
    let v: Value =
        serde_json::from_str(&fs::read_to_string(&report).expect("report")).expect("JSON");
    let limit = &v["limits"][0];
    assert_eq!(
        (&limit["worst"], &limit["limit"]),
        (&Value::Null, &0.5.into())
    );
    assert_eq!(
        (&limit["side"], &limit["first"]),
        (&"max".into(), &0.0.into())
    );
    let schema = format!("{ROOT}/docs/api/report.schema.json");
    let schema: Value =
        serde_json::from_str(&fs::read_to_string(schema).expect("schema")).expect("JSON");
    assert_eq!(support::validate_schema(&schema, &v), Vec::<String>::new());

    let library = l.0.to_string_lossy();
    let r = project("10", &["--library", &library]);
    let line = lim("damage", "value is not a number, max 0.5 1");
    assert_eq!(r.code, 3, "{}", r.out);
    assert!(r.err.starts_with(&line), "{}", r.err);
    assert!(
        r.out.starts_with("FAIL ramp: x1 lim max = nan 1 at "),
        "{}",
        r.out
    );
    let r = project("10", &["--library", &library, "--json"]);
    let v: Value = serde_json::from_str(&r.out).expect("json");
    assert_eq!(v["tests"][0]["status"], "fail");
    assert_eq!(v["tests"][0]["failure"]["value"], Value::Null);
    let r = project("-10", &["--library", &library, "--ratings", "off"]);
    assert_eq!(r.err, "");
}

/// LoHuWiKa#025: report 1.2 names the limit of the part that the test breaks.
#[test]
fn t025_the_test_report_names_the_broken_limit_of_the_part() {
    let r = project("10", &["--library", LIB, "--json"]);
    let v: Value = serde_json::from_str(&r.out).expect("json");
    let f = &v["tests"][0]["failure"];
    assert_eq!(
        (&f["check"], &f["limit"]),
        (&"x1 v_max max".into(), &5.0.into())
    );
    let r = project("4.9", &["--library", LIB, "--json"]);
    let v: Value = serde_json::from_str(&r.out).expect("json");
    assert!(v["tests"][0]["failure"].is_null());
}

/// LoHuWiKa#355: an infinite value and one that is not a number are both infinitely far outside:
/// one line, with the first of them.
#[test]
fn an_infinite_value_and_none_give_one_line() {
    let l = OneLimit::new(
        "effect = \"damage\"\nvalue = \"sqrt(V(p, n)) + exp(1000*V(p, n))\"\nmax = 1000",
    );
    for (source, what) in [
        ("PWL(0 1 10u 1 11u -1)", "inf 1 above max 1000 1"),
        (
            "PWL(0 -1 10u -1 11u 1)",
            "value is not a number, max 1000 1",
        ),
    ] {
        let r = l.run(source, "0", ".tran 50n 50u", &[]);
        let line = lim("damage", what) + "0 s\n";
        assert_eq!((r.code, r.err), (3, line), "{source}");
    }
    let r = l.run("0", "0", ".tran 50n 50u", &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}
