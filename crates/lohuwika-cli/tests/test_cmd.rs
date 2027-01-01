// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#141: `lohuwika test` runs the `[[tests]]` of a project (eval C1 to C24).
//! Fixtures: `tests/fixtures/test_cmd/` (`rc/`: RC low pass, tau 1 ms; `cases/`: further
//! projects; `negative/`: one project per error code, header lines say how it runs).

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;
use support::{cli, Run};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/test_cmd");
/// Codes of `lohuwika test` (R10).
const CODES: [&str; 4] = ["E1440", "E1441", "E1442", "E1443"];

fn fixture(rel: &str) -> String {
    format!("{FIXTURES}/{rel}")
}

fn rc() -> String {
    fixture("rc/rc.lohuwika.toml")
}

fn test(args: &[&str]) -> Run {
    let mut all = vec!["test"];
    all.extend_from_slice(args);
    cli(&all)
}

/// Output with every `(<n> ms)` replaced by `(<ms> ms)`.
fn no_ms(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let l = match line.rfind(" (") {
            Some(k)
                if line.ends_with(" ms)") && line[k + 2..line.len() - 4].parse::<u64>().is_ok() =>
            {
                format!("{} (<ms> ms)", &line[..k])
            }
            _ => line.to_owned(),
        };
        out.push_str(&l);
        out.push('\n');
    }
    out
}

fn json(r: &Run) -> Value {
    serde_json::from_str(&r.out).unwrap_or_else(|e| panic!("stdout is no JSON: {e}\n{}", r.out))
}

fn entry<'a>(v: &'a Value, name: &str) -> &'a Value {
    v["tests"]
        .as_array()
        .expect("tests")
        .iter()
        .find(|t| t["name"] == name)
        .unwrap_or_else(|| panic!("no test {name} in {v}"))
}

/// Scratch folder with a copy of `rc/rc.cir`, removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let p = support::unique_temp_dir("lohuwika-test-cmd");
        fs::create_dir_all(&p).expect("scratch");
        fs::copy(fixture("rc/rc.cir"), p.join("rc.cir")).expect("copy netlist");
        Self(p)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    fn write(&self, name: &str, text: &str) -> String {
        fs::write(self.0.join(name), text).expect("write");
        self.path(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn rc_text() -> String {
    fs::read_to_string(rc()).expect("rc fixture")
}

/// Copy of the rc project with `from` replaced by `to` (must match once).
fn rc_variant(d: &Dir, name: &str, from: &str, to: &str) -> String {
    let text = rc_text();
    assert_eq!(text.matches(from).count(), 1, "{from}");
    d.write(name, &text.replacen(from, to, 1))
}

// C1, C2 (R1): spec sections, INT-09 sentence, links; a broken link is found.
#[test]
fn c1_c2_doc() {
    let (text, base) = support::repo_doc("docs/api/test.md");
    for heading in [
        "## Command line",
        "## `[[tests]]` keys",
        "## Text output",
        // TC-177-1: was "1.0". TC-025-1: was "1.1" (LoHuWiKa#025, field `limit`).
        "## Test report 1.2 (`--json`)",
        "## Exit codes",
        "## Errors",
    ] {
        assert!(text.lines().any(|l| l == heading), "{heading}");
    }
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat.contains("fixed part of the later INT-09 project sidecar format. INT-09 may add keys")
    );
    assert!(flat.contains("It must not change or remove them."));
    assert_eq!(support::broken_links(&text, &base), Vec::<String>::new());
    let broken = text.replacen("(report.md)", "(no-such-report.md)", 1);
    assert_eq!(support::broken_links(&broken, &base), ["no-such-report.md"]);
    // Linked from the measurements doc and the task list.
    let (meas, _) = support::repo_doc("docs/api/measurements.md");
    assert!(meas.contains("(test.md)"));
    let (tasks, _) = support::repo_doc("docs/TASKS.md");
    assert!(tasks.contains("(api/test.md)"));
}

// C3 (R2, R3): all tests in file order, exit 3.
#[test]
fn c3_runs_all_tests_in_file_order() {
    let r = test(&[&rc()]);
    assert_eq!(r.code, 3, "{}", r.err);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 3, "{}", r.out);
    assert!(lines[0].starts_with("PASS settles "));
    assert!(lines[1].starts_with("FAIL too fast: "));
}

// C4 (R2): the folder with one project file gives the same output.
#[test]
fn c4_folder_with_one_project_file() {
    let a = test(&[&rc()]);
    let b = test(&[&fixture("rc")]);
    assert_eq!(b.code, 3);
    assert_eq!(no_ms(&b.out), no_ms(&a.out));
}

// C5 (R2): two project files in the folder: E1303 as `lohuwika report`.
#[test]
fn c5_folder_with_two_project_files() {
    let dir = fixture("two");
    let r = test(&[&dir]);
    let report = cli(&["report", &dir, "--list-checks"]);
    assert_eq!(r.code, 1);
    assert_eq!(report.code, 1);
    assert_eq!(
        r.err,
        format!(
            "error E1303: cannot read project '{dir}': several project files \
             (a.lohuwika.toml, b.lohuwika.toml)\n"
        )
    );
    assert_eq!(r.err, report.err);
    assert!(r.out.is_empty());
}

// C6 (R3): only the chosen test runs.
#[test]
fn c6_one_test() {
    let r = test(&[&rc(), "--test", "settles"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        no_ms(&r.out),
        "PASS settles (<ms> ms)\n1 passed, 0 failed, 0 errors\n"
    );
    // Several --test: file order, not command line order.
    let r = test(&[&rc(), "--test", "too fast", "--test", "settles"]);
    assert_eq!(r.code, 3);
    assert!(r.out.starts_with("PASS settles "), "{}", r.out);
}

// C7 (R3): unknown test: exit 2, no simulation, no file.
#[test]
fn c7_unknown_test() {
    let d = Dir::new();
    // The netlist is missing: a started simulation would say so on stderr.
    let project = d.write(
        "p.lohuwika.toml",
        &rc_text().replace("netlist = \"rc.cir\"", "netlist = \"missing.cir\""),
    );
    let csv = d.path("out.csv");
    let r = test(&[&project, "--test", "nope", "-o", &csv]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error E1441 unknown test 'nope'\nRun 'lohuwika --help' for usage.\n"
    );
    assert!(r.out.is_empty());
    assert!(!Path::new(&csv).exists());
}

// C8 (R4): at, over, min, max, i(V1) in A, ms/mV/us/mA prefixes.
#[test]
fn c8_all_keys_parse() {
    let r = test(&[&fixture("cases/checks.lohuwika.toml"), "--json"]);
    assert_eq!(r.code, 3, "{}", r.err);
    let v = json(&r);
    let status: Vec<(&str, &str)> = v["tests"]
        .as_array()
        .expect("tests")
        .iter()
        .map(|t| {
            (
                t["name"].as_str().expect("test data"),
                t["status"].as_str().expect("test data"),
            )
        })
        .collect();
    assert_eq!(
        status,
        [
            ("at min max", "pass"),
            ("over min max", "pass"),
            ("current in mA", "pass"),
            ("current over max", "fail"),
            ("upper case probe and us", "pass"),
            ("max fails", "fail"),
        ]
    );
    let f = &entry(&v, "current over max")["failure"];
    assert_eq!(f["check"], "i(V1) max");
    assert_eq!(f["unit"], "A");
    assert_eq!(f["time"], 0.0);
    let f = &entry(&v, "max fails")["failure"];
    assert_eq!(f["check"], "v(out) max");
    assert_eq!(f["time"], 0.003);
    let value = f["value"].as_f64().expect("test data");
    // 1 - e^-3 at 3 ms.
    assert!((value - 0.950_212_931_632_136).abs() < 0.005, "{value}");
}

// C9 (R4): each invalid test: E1440 with the line, exit 1, no test runs.
#[test]
fn c9_invalid_tests() {
    let d = Dir::new();
    let cases: [(&str, &str, &str, usize, &str); 12] = [
        ("no name", "name = \"settles\"\n", "", 4, "test has no name"),
        (
            "name twice",
            "name = \"too fast\"",
            "name = \"settles\"",
            10,
            "test name 'settles' given twice",
        ),
        (
            "unknown key",
            "name = \"settles\"\n",
            "name = \"settles\"\nfoo = 1\n",
            6,
            "unknown key 'foo'",
        ),
        (
            "analysis ac",
            "run = { analysis = \"tran\", stop = \"5 ms\" }\nexpect = [{ probe = \"v(out)\", at",
            "run = { analysis = \"ac\", stop = \"5 ms\" }\nexpect = [{ probe = \"v(out)\", at",
            11,
            "analysis 'ac' not supported; only \"tran\"",
        ),
        (
            "at and over",
            "at = \"1 ms\",",
            "at = \"1 ms\", over = \"1 ms..2 ms\",",
            12,
            "expect entry has both at and over; give one",
        ),
        (
            "neither",
            "at = \"1 ms\", ",
            "",
            12,
            "expect entry needs at or over",
        ),
        (
            "no limit",
            ", min = \"0.9 V\"",
            "",
            12,
            "expect entry needs min or max",
        ),
        (
            "no unit",
            "min = \"0.98 V\"",
            "min = \"0.98\"",
            7,
            "min '0.98' has no unit; expected V",
        ),
        (
            "wrong unit",
            "min = \"0.98 V\"",
            "min = \"0.98 A\"",
            7,
            "min '0.98 A' has unit A; expected V",
        ),
        (
            "t1 after t2",
            "over = \"4 ms..5 ms\"",
            "over = \"5 ms..4 ms\"",
            7,
            "over '5 ms..4 ms': start must be before end",
        ),
        (
            "outside stop",
            "at = \"1 ms\"",
            "at = \"9 ms\"",
            12,
            "time '9 ms' outside 0..0.005 s (run stop)",
        ),
        (
            "bad probe",
            "probe = \"v(out)\", at",
            "probe = \"fan.speed\", at",
            12,
            "probe 'fan.speed' must be v(<node>) or i(<device>)",
        ),
    ];
    for (k, (what, from, to, line, problem)) in cases.iter().enumerate() {
        let file = rc_variant(&d, &format!("c{k}.lohuwika.toml"), from, to);
        let r = test(&[&file, "--json"]);
        assert_eq!(r.code, 1, "{what}: {}", r.err);
        assert_eq!(
            r.err,
            format!("lohuwika: error E1440 invalid test in {file} line {line}: {problem}\n"),
            "{what}"
        );
        assert!(r.out.is_empty(), "{what}: no test runs");
    }
}

// C9 (R4): line of a key in a multi-line expect list.
#[test]
fn c9_line_in_multi_line_expect() {
    let d = Dir::new();
    let file = rc_variant(
        &d,
        "multi.lohuwika.toml",
        "expect = [{ probe = \"v(out)\", at = \"1 ms\", min = \"0.9 V\" }]",
        "expect = [\n  { probe = \"v(out)\", at = \"1 ms\", min = \"0.5 V\" },\n  { probe = \"v(out)\", at = \"2 ms\", max = \"1\" },\n]",
    );
    let r = test(&[&file]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("lohuwika: error E1440 invalid test in {file} line 14: max '1' has no unit; expected V\n")
    );
}

/// Times of the samples of `v(out)` in the CSV of `lohuwika run` on `rc/rc.cir`.
fn rc_samples() -> Vec<(f64, f64)> {
    let r = cli(&["run", &fixture("rc/rc.cir")]);
    assert_eq!(r.code, 0);
    let t = support::Table::parse(&r.out);
    t.col("time")
        .iter()
        .copied()
        .zip(t.col("v(out)").iter().copied())
        .collect()
}

// C10 (R5): `at` and `over` failure time and value.
#[test]
fn c10_failure_time_and_value() {
    let r = test(&[&rc(), "--json"]);
    let v = json(&r);
    let f = &entry(&v, "too fast")["failure"];
    assert_eq!(f["check"], "v(out) min");
    assert_eq!(f["probe"], "v(out)");
    assert_eq!(f["unit"], "V");
    assert_eq!(f["time"], 0.001);
    let value = f["value"].as_f64().expect("test data");
    assert!((value - 0.632).abs() <= 0.005, "{value}");
    // Band 0 .. 0.8647 V is left at 2.0004 ms (1 - e^-2 = 0.8647).
    let d = Dir::new();
    let file = rc_variant(
        &d,
        "band.lohuwika.toml",
        "over = \"4 ms..5 ms\", min = \"0.98 V\"",
        "over = \"0..5 ms\", max = \"0.8647 V\"",
    );
    let r = test(&[&file, "--json", "--test", "settles"]);
    assert_eq!(r.code, 3, "{}", r.err);
    let v = json(&r);
    let f = &entry(&v, "settles")["failure"];
    assert_eq!(f["check"], "v(out) max");
    let (t, y) = rc_samples()
        .into_iter()
        .find(|(_, y)| *y > 0.8647)
        .expect("a sample above the band");
    assert!((0.002..0.00205).contains(&t), "{t}");
    let time = f["time"].as_f64().expect("test data");
    let value = f["value"].as_f64().expect("test data");
    assert!((time - t).abs() <= 1e-9 * t, "{time} {t}");
    assert!((value - y).abs() <= 1e-9, "{value} {y}");
}

// C11 (R5): two failing entries: only the first in file order.
#[test]
fn c11_first_failing_entry() {
    let d = Dir::new();
    let one = "{ probe = \"v(out)\", at = \"1 ms\", min = \"0.9 V\" }";
    let two = "{ probe = \"v(out)\", at = \"4 ms\", max = \"0.5 V\" }";
    for (first, check, time) in [(one, "v(out) min", 0.001), (two, "v(out) max", 0.004)] {
        let second = if first == one { two } else { one };
        let file = rc_variant(
            &d,
            "two.lohuwika.toml",
            &format!("[{one}]"),
            &format!("[{first}, {second}]"),
        );
        let r = test(&[&file, "--json", "--test", "too fast"]);
        assert_eq!(r.code, 3);
        let v = json(&r);
        let f = &entry(&v, "too fast")["failure"];
        assert_eq!(f["check"], check);
        assert_eq!(f["time"], time);
    }
}

// C12 (R6): text lines.
#[test]
fn c12_text_lines() {
    let r = test(&[&rc()]);
    assert_eq!(
        no_ms(&r.out),
        "PASS settles (<ms> ms)\n\
         FAIL too fast: v(out) min = 0.632 V at 0.001 s (<ms> ms)\n\
         1 passed, 1 failed, 0 errors\n"
    );
}

/// The rc project with a third test that probes `v(nonode)`.
fn with_nonode(d: &Dir) -> String {
    let text = format!(
        "{}\n[[tests]]\nname = \"nonode\"\nrun = {{ analysis = \"tran\", stop = \"5 ms\" }}\n\
         expect = [{{ probe = \"v(nonode)\", at = \"1 ms\", min = \"0.5 V\" }}]\n",
        rc_text()
    );
    d.write("nonode.lohuwika.toml", &text)
}

// C13 (R6): unknown probe in text mode: ERROR line, the other tests still run.
#[test]
fn c13_unknown_probe_text() {
    let d = Dir::new();
    let r = test(&[&with_nonode(&d)]);
    assert_eq!(r.code, 1);
    assert_eq!(
        no_ms(&r.out),
        "PASS settles (<ms> ms)\n\
         FAIL too fast: v(out) min = 0.632 V at 0.001 s (<ms> ms)\n\
         ERROR nonode: E1442 unknown probe 'v(nonode)' in test 'nonode'\n\
         1 passed, 1 failed, 1 errors\n"
    );
}

// C14 (R7): JSON test report 1.0, nothing else on stdout.
#[test]
fn c14_json_report() {
    let r = test(&[&rc(), "--json"]);
    assert_eq!(r.code, 3);
    assert_eq!(r.out.lines().count(), 1, "{}", r.out);
    let v = json(&r);
    // TC-177-1: test report 1.1 (LoHuWiKa#177), was "1.0".
    // TC-025-1: test report 1.2 (LoHuWiKa#025, field `limit`), was "1.1".
    assert_eq!(v["test_report_version"], "1.2");
    let tests = v["tests"].as_array().expect("tests");
    assert_eq!(tests.len(), 2);
    assert_eq!(tests[0]["name"], "settles");
    assert_eq!(tests[0]["status"], "pass");
    assert!(tests[0]["failure"].is_null());
    assert!(tests[0]["duration_ms"].is_u64());
    assert!(tests[0].get("message").is_none());
    assert_eq!(tests[1]["status"], "fail");
    let keys: Vec<&String> = tests[1]["failure"]
        .as_object()
        .expect("test data")
        .keys()
        .collect();
    // TC-025-1: `limit` is new in 1.2 (LoHuWiKa#025).
    assert_eq!(keys, ["check", "limit", "probe", "time", "unit", "value"]);
}

// C15 (R7): unknown probe in JSON: status error, message, no failure object.
#[test]
fn c15_unknown_probe_json() {
    let d = Dir::new();
    let r = test(&[&with_nonode(&d), "--json"]);
    assert_eq!(r.code, 1);
    let v = json(&r);
    let e = entry(&v, "nonode");
    assert_eq!(e["status"], "error");
    assert_eq!(
        e["message"],
        "E1442 unknown probe 'v(nonode)' in test 'nonode'"
    );
    assert!(e["failure"].is_null());
    assert_eq!(v["tests"].as_array().expect("test data").len(), 3);
}

// C16 (R8): -o writes the CSV of `lohuwika run -o`.
#[test]
fn c16_output_csv() {
    let d = Dir::new();
    let csv = d.path("out.csv");
    let r = test(&[&rc(), "--test", "settles", "-o", &csv]);
    assert_eq!(r.code, 0, "{}", r.err);
    let run_csv = d.path("run.csv");
    let run = cli(&["run", &fixture("rc/rc.cir"), "-o", &run_csv]);
    assert_eq!(run.code, 0);
    let ours = fs::read_to_string(&csv).expect("out.csv written");
    let theirs = fs::read_to_string(&run_csv).expect("run.csv");
    assert_eq!(ours.lines().next(), Some("time,v(in),v(out),i(v1)"));
    assert_eq!(ours, theirs);
    // Also written for a fail.
    fs::remove_file(&csv).expect("test data");
    let r = test(&[&rc(), "--test", "too fast", "--output", &csv]);
    assert_eq!(r.code, 3);
    assert!(Path::new(&csv).exists());
}

// C17 (R8): -o without exactly one --test; existing CSV kept on error.
#[test]
fn c17_output_needs_one_test() {
    let d = Dir::new();
    let csv = d.path("out.csv");
    for args in [
        vec![rc(), "-o".into(), csv.clone()],
        vec![
            rc(),
            "--test".into(),
            "settles".into(),
            "--test".into(),
            "too fast".into(),
            "-o".into(),
            csv.clone(),
        ],
    ] {
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = test(&a);
        assert_eq!(r.code, 2);
        assert_eq!(
            r.err,
            "lohuwika: error E1443 -o needs exactly one --test\nRun 'lohuwika --help' for usage.\n"
        );
        assert!(r.out.is_empty());
        assert!(!Path::new(&csv).exists());
    }
    let old = "old,content\n1,2\n";
    d.write("out.csv", old);
    let r = test(&[&with_nonode(&d), "--test", "nonode", "-o", &csv]);
    assert_eq!(r.code, 1);
    assert_eq!(fs::read_to_string(&csv).expect("test data"), old);
}

// C18 (R9): exit 0 all pass, 3 one fail, 0 without tests.
#[test]
fn c18_exit_codes() {
    assert_eq!(test(&[&rc(), "--test", "settles"]).code, 0);
    assert_eq!(test(&[&rc()]).code, 3);
    let d = Dir::new();
    let file = d.write("empty.lohuwika.toml", "netlist = \"rc.cir\"\n");
    let r = test(&[&file]);
    assert_eq!(r.code, 0);
    assert_eq!(r.out, format!("no [[tests]] in {file}\n"));
    let r = test(&[&file, "--json"]);
    assert_eq!(r.code, 0);
    // TC-177-1: test report 1.1 (LoHuWiKa#177), was "1.0".
    // TC-025-1: test report 1.2 (LoHuWiKa#025), was "1.1".
    assert_eq!(
        json(&r),
        serde_json::json!({"test_report_version": "1.2", "tests": []})
    );
    // --test on a file without tests is an unknown test.
    assert_eq!(test(&[&file, "--test", "x"]).code, 2);
}

// C19 (R9): the second of three tests fails in the simulation; the others run.
#[test]
fn c19_simulation_error_does_not_stop_the_others() {
    let project = fixture("cases/simfail.lohuwika.toml");
    let r = test(&[&project, "--json"]);
    assert_eq!(r.code, 1);
    let v = json(&r);
    assert_eq!(entry(&v, "early pass")["status"], "pass");
    assert_eq!(entry(&v, "early fail")["status"], "fail");
    let e = entry(&v, "long run");
    assert_eq!(e["status"], "error");
    // Same code and text as `lohuwika run` on the netlist (its .tran stop is 5 ms too).
    let d = Dir::new();
    let report = d.path("run.json");
    let net = fixture("cases/simfail.cir");
    let run = cli(&[
        "run",
        &net,
        "-o",
        &d.path("x.csv"),
        "--report",
        "json",
        &report,
    ]);
    assert_eq!(run.code, 1);
    let rep: Value =
        serde_json::from_str(&fs::read_to_string(&report).expect("test data")).expect("test data");
    let err = &rep["errors"][0];
    assert_eq!(err["code"], "E1013");
    assert_eq!(
        e["message"],
        format!("E1013 {}", err["message"].as_str().expect("test data"))
    );
}

// C19 (R9): a netlist error hits every test, with the code of `lohuwika run`.
#[test]
fn c19_netlist_error_in_every_test() {
    let d = Dir::new();
    let net = d.write(
        "bad.cir",
        "bad\nV1 in 0 1\nR1 in out\nC1 out 0 1u\n.tran 10u 5m\n.end\n",
    );
    let project = d.write(
        "bad.lohuwika.toml",
        &rc_text().replace("netlist = \"rc.cir\"", "netlist = \"bad.cir\""),
    );
    let r = test(&[&project, "--json"]);
    assert_eq!(r.code, 1);
    let report = d.path("run.json");
    let run = cli(&["run", &net, "--report", "json", &report]);
    assert_eq!(run.code, 1);
    let rep: Value =
        serde_json::from_str(&fs::read_to_string(&report).expect("test data")).expect("test data");
    let want = format!(
        "{} {}",
        rep["errors"][0]["code"].as_str().expect("test data"),
        rep["errors"][0]["message"].as_str().expect("test data")
    );
    let v = json(&r);
    for t in v["tests"].as_array().expect("test data") {
        assert_eq!(t["status"], "error");
        assert_eq!(t["message"], want.as_str());
    }
    // Missing netlist file: E1012 as `lohuwika run`.
    let project = d.write(
        "missing.lohuwika.toml",
        &rc_text().replace("netlist = \"rc.cir\"", "netlist = \"missing.cir\""),
    );
    let r = test(&[&project, "--test", "settles"]);
    assert_eq!(r.code, 1);
    assert_eq!(
        no_ms(&r.out),
        format!(
            "ERROR settles: E1012 cannot read '{}'\n0 passed, 0 failed, 1 errors\n",
            d.path("missing.cir")
        )
    );
}

/// Codes from `CODES` without a fixture `<code>_*.lohuwika.toml` in `dir`.
fn codes_without_negative_fixture(dir: &Path) -> Vec<&'static str> {
    let names: Vec<String> = fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    CODES
        .iter()
        .copied()
        .filter(|c| {
            !names
                .iter()
                .any(|n| n.starts_with(&format!("{c}_")) && n.ends_with(".lohuwika.toml"))
        })
        .collect()
}

/// Header line `# <key>: <value>` of a negative fixture.
fn header<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .take_while(|l| l.starts_with('#'))
        .find_map(|l| l.strip_prefix(&format!("# {key}:")))
        .map(str::trim)
}

// C20 (R10): every code has a row with its text, every code used in the source too.
#[test]
fn c20_code_table() {
    let (text, _) = support::repo_doc("docs/api/test.md");
    for code in CODES {
        let row = text
            .lines()
            .find(|l| l.starts_with(&format!("| {code} |")))
            .unwrap_or_else(|| panic!("{code} has no row"));
        assert!(row.contains(&format!("{code} ")), "{row}");
    }
    let src = fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/test_cmd.rs"))
        .expect("source");
    let mut used: Vec<&str> = src
        .match_indices("E144")
        .map(|(i, _)| &src[i..i + 5])
        .collect();
    used.sort_unstable();
    used.dedup();
    assert_eq!(used, CODES);
}

// C21 (R10): every code has a negative test (fixture run below); a removed fixture is found.
#[test]
fn c21_every_code_has_a_negative_test() {
    let dir = Path::new(FIXTURES).join("negative");
    assert_eq!(codes_without_negative_fixture(&dir), Vec::<&str>::new());
    let d = Dir::new();
    let copy = d.0.join("negative");
    fs::create_dir_all(&copy).expect("test data");
    for e in fs::read_dir(&dir).expect("test data") {
        let p = e.expect("test data").path();
        fs::copy(&p, copy.join(p.file_name().expect("test data"))).expect("test data");
    }
    fs::remove_file(copy.join("E1442_unknown_probe.lohuwika.toml")).expect("test data");
    assert_eq!(codes_without_negative_fixture(&copy), ["E1442"]);
}

// R10: run every negative fixture: exit code and the exact line it names.
#[test]
fn negative_fixtures() {
    let dir = Path::new(FIXTURES).join("negative");
    let mut n = 0;
    for e in fs::read_dir(&dir).expect("test data") {
        let p = e.expect("test data").path();
        let file = p.to_string_lossy().into_owned();
        let text = fs::read_to_string(&p).expect("test data");
        let d = Dir::new();
        let tmp = d.0.to_string_lossy().into_owned();
        let mut args = vec!["test".to_owned(), file.clone()];
        args.extend(
            header(&text, "args")
                .unwrap_or("")
                .split_whitespace()
                .map(|a| a.replace("{tmp}", &tmp)),
        );
        let a: Vec<&str> = args.iter().map(String::as_str).collect();
        let r = cli(&a);
        let exit: i32 = header(&text, "exit")
            .expect("exit")
            .parse()
            .expect("test data");
        assert_eq!(r.code, exit, "{file}: {}", r.err);
        if let Some(line) = header(&text, "stderr") {
            let line = line.replace("{file}", &file);
            assert!(r.err.lines().any(|l| l == line), "{file}: {}", r.err);
        }
        if let Some(line) = header(&text, "stdout") {
            assert!(r.out.lines().any(|l| l == line), "{file}: {}", r.out);
        }
        assert!(
            fs::read_dir(&d.0)
                .expect("test data")
                .all(|e| e.expect("test data").file_name() == "rc.cir"),
            "{file}: no file written"
        );
        n += 1;
    }
    assert_eq!(n, CODES.len());
}

// C23 (R11): with min = 0.6 V `too fast` passes, so the assertion of `fail` would fail.
#[test]
fn c23_changed_limit_is_seen() {
    let d = Dir::new();
    let file = rc_variant(
        &d,
        "loose.lohuwika.toml",
        "min = \"0.9 V\"",
        "min = \"0.6 V\"",
    );
    let r = test(&[&file, "--json"]);
    assert_eq!(r.code, 0);
    assert_eq!(entry(&json(&r), "too fast")["status"], "pass");
}

/// The part library of the noise and stimulus tests.
fn data(name: &str) -> String {
    format!("{}/tests/data/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// `body` with `.tran <tran>` as a test with `run.stop = stop`: result of the test, and its CSV.
fn with_stop(d: &Dir, library: &str, body: &str, tran: &str, stop: &str) -> (Run, String) {
    d.write("s.cir", &format!("t\n{body}\n.tran {tran}\n.end\n"));
    let project = d.write(
        "s.lohuwika.toml",
        &format!(
            "netlist = \"s.cir\"\n[[tests]]\nname = \"s\"\n\
             run = {{ analysis = \"tran\", stop = \"{stop}\" }}\n\
             expect = [{{ probe = \"v(a)\", at = \"0 s\", min = \"-1 GV\" }}]\n"
        ),
    );
    let csv = d.path("test.csv");
    let _ = fs::remove_file(&csv);
    let r = test(&["--library", library, "--test", "s", "-o", &csv, &project]);
    (r, fs::read_to_string(&csv).unwrap_or_default())
}

/// `lohuwika run` of `body` with `.tran <tran>`.
fn run_of(d: &Dir, library: &str, body: &str, tran: &str) -> Run {
    let path = d.write("s.cir", &format!("t\n{body}\n.tran {tran}\n.end\n"));
    cli(&["run", "--library", library, &path])
}

// LoHuWiKa#291 C1, C2: `run.stop` gives the table of `run` with that stop time in `.tran`.
#[test]
fn stop_of_the_test_equals_the_stop_of_tran() {
    let d = Dir::new();
    let (noise, stimulus) = (data("loads/noise"), data("stimulus"));
    let load = "R1 a 0 1k";
    let telegraph = "V1 a 0 telegraph(seed=3 ton=0.2m toff=0.2m low=0 high=5)";
    let cases = [
        // Library, body, `.tran` of the netlist, stop of the test, `.tran` of the run.
        (&noise, telegraph, "10u 1m", "10 ms", "10u 10m"),
        (&noise, telegraph, "10u 10m", "1 ms", "10u 1m"),
        (
            &noise,
            "V1 a 0 pulse(0 5 0 1n 1n)",
            "10u 1m",
            "3 ms",
            "10u 3m",
        ),
        (&noise, "V1 a 0 pulse(0 5)", "50u 10m", "2 ms", "50u 2m"),
        (&noise, "V1 a 0 sin(0 1)", "10u 1m", "4 ms", "10u 4m"),
        (&noise, "V1 a 0 sin(0 1)", "100u 10m", "1 ms", "100u 1m"),
        // The largest step follows from the stop time.
        (&noise, "V1 a 0 sin(0 1 1k)", "1m 5m", "20 ms", "1m 20m"),
        (
            &noise,
            "V1 a 0 sin(0 1 1k)",
            "1m 5m 1m",
            "20 ms",
            "1m 20m 1m",
        ),
        (
            &noise,
            "V1 a 0 sin(0 1 10)\n.options fast=1",
            "10u 5m",
            "20 ms",
            "10u 20m",
        ),
        (
            &noise,
            "X1 a 0 generic_test_noise",
            "1m 100m",
            "1 s",
            "1m 1",
        ),
        (
            &stimulus,
            "X1 a b 0 generic_test_drives\n.stim X1 x random 5 0.5 100 seed=3",
            "1m 100m",
            "1 s",
            "1m 1",
        ),
    ];
    let mut wrong = Vec::new();
    for (library, source, tran, stop, same) in cases {
        let body = format!("{source}\n{load}");
        let (r, csv) = with_stop(&d, library, &body, tran, stop);
        assert_eq!(r.code, 0, "{source}: {}{}", r.out, r.err);
        let want = run_of(&d, library, &body, same);
        assert_eq!(want.code, 0, "{source}: {}", want.err);
        if csv != want.out {
            wrong.push(format!(
                "{source}, .tran {tran}, stop {stop}: not the table of .tran {same}"
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

// LoHuWiKa#291 C3: also the errors are those of that `.tran`.
#[test]
fn stop_of_the_test_gives_the_errors_of_that_tran() {
    let d = Dir::new();
    let library = data("loads/noise");
    let body = "V1 a 0 1\nR1 a 0 1k\n.meas tran m avg v(a) from=1m to=4m";
    for (body, tran, stop, same, want) in [
        (
            body,
            "10u 5m",
            "2 ms",
            "10u 2m",
            "s.cir:4: error E1002: .meas m: empty window (line 4)",
        ),
        (
            "V1 a 0 1\nR1 a 0 1k",
            "10u 5m 3m",
            "2 ms",
            "10u 2m 3m",
            "s.cir:4: error: .tran: tstart must be at least 0 and below tstop",
        ),
    ] {
        let (r, csv) = with_stop(&d, &library, body, tran, stop);
        assert_eq!((r.code, csv.as_str()), (1, ""), "{}{}", r.out, r.err);
        let run = run_of(&d, &library, body, same);
        assert_eq!(run.code, 1);
        for text in [&r.err, &run.err] {
            assert!(text.contains(want), "{text}\nwanted: {want}");
        }
        // The window fits the longer stop, whatever `.tran` says.
        let (r, _) = with_stop(&d, &library, body, "10u 3.5m", "5 ms");
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    }
}

// R2: a netlist argument with the project file next to it; no project file at all.
#[test]
fn netlist_argument() {
    let r = test(&[&fixture("rc/rc.cir")]);
    assert_eq!(r.code, 3);
    let d = Dir::new();
    let net = d.path("rc.cir");
    let r = test(&[&net]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("error E1303: cannot read project '{net}': no project file (*.lohuwika.toml)\n")
    );
    let missing = d.path("nothing.lohuwika.toml");
    let r = test(&[&missing]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .starts_with(&format!("error E1303: cannot read project '{missing}': ")),
        "{}",
        r.err
    );
}

// R2: project file with tests but without netlist.
#[test]
fn project_without_netlist() {
    let d = Dir::new();
    let file = d.write(
        "nonet.lohuwika.toml",
        &rc_text().replace("netlist = \"rc.cir\"\n", ""),
    );
    let r = test(&[&file]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!(
            "error E1304: invalid project file {file}:1: no netlist; [[tests]] need the key netlist\n"
        )
    );
}

// Command line errors: exit 2.
#[test]
fn usage_errors() {
    for (args, msg) in [
        (vec![], "test needs a project file or folder"),
        (vec!["--bogus"], "unknown option '--bogus'"),
        (vec!["a", "b"], "more than one project given"),
        (vec!["a", "--test"], "option --test needs a test name"),
        (vec!["a", "-o"], "option -o needs a file name"),
    ] {
        let r = test(&args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(
            r.err,
            format!("lohuwika: error: {msg}\nRun 'lohuwika --help' for usage.\n")
        );
    }
    let help = cli(&["--help"]);
    assert!(help
        .out
        .contains("lohuwika test <project|folder> [--test <name>]... [--json] [-o <csv>]"));
}

/// LoHuWiKa#317 C1, C2: a divider whose limits hold for the `.param` value and not for the step
/// of 9k. The test never passes without a look at the steps.
#[test]
fn a_netlist_with_steps_is_an_error() {
    let d = Dir::new();
    let project = d.write(
        "p.lohuwika.toml",
        "netlist = \"step.cir\"\n\n[[tests]]\nname = \"half\"\n\
         run = { analysis = \"tran\", stop = \"10 us\" }\n\
         expect = [{ probe = \"v(out)\", over = \"0..10 us\", min = \"4.9 V\", max = \"5.1 V\" }]\n",
    );
    let netlist = |steps: &str| {
        let text = format!(
            "step\n.param rr=1k\n.param cc=1n\nV1 in 0 10\nR1 in out {{rr}}\nR2 out 0 1k\n\
             {steps}.tran 1u 10u\n.end\n"
        );
        d.write("step.cir", &text)
    };
    let dir = d.0.to_string_lossy().replace('\\', "/");
    let shown = |r: &Run| r.err.replace('\\', "/").replace(&dir, "<dir>");
    let refused = |file: &str, line: usize, code: &str, text: &str| {
        let r = test(&[&project]);
        let err = format!("<dir>/{file}:{line}: error {code}: {text}\n");
        assert_eq!((r.code, shown(&r)), (1, err));
        assert_eq!(
            no_ms(&r.out),
            format!("ERROR half: {code} {text}\n0 passed, 0 failed, 1 errors\n")
        );
        // The JSON report stays valid, `-o` writes nothing.
        let csv = d.path("o.csv");
        let r = test(&[&project, "--json", "--test", "half", "-o", &csv]);
        let v = json(&r);
        let half = entry(&v, "half");
        assert_eq!((r.code, &half["status"]), (1, &"error".into()));
        assert_eq!(half["message"], format!("{code} {text}"));
        assert_eq!(half["failure"], Value::Null);
        assert!(!Path::new(&csv).exists());
    };
    let steps = "lohuwika test does not run steps; use lohuwika run with .check";
    for lines in [
        ".step param rr list 1k 9k\n",
        ".step param rr list 9k 20k\n",
        ".STEP param rr list 1k 9k\n.step param cc list 1n 2n\n",
    ] {
        netlist(lines);
        refused("step.cir", 7, "E1012", &format!(".step in line 7: {steps}"));
    }
    // Lines that `lohuwika run` refuses, with its text.
    netlist(".step param rr list 1k x\n");
    refused("step.cir", 7, "E1053", ".step: 'x' is no number");
    // LoHuWiKa#353: also a parameter that no `.param` line has.
    for lines in [
        ".step param nope list 1k 9k\n",
        ".step param nope list 1k 9k\n.step param rr list 1k 9k\n",
    ] {
        netlist(lines);
        refused("step.cir", 7, "E1051", ".step: unknown parameter 'nope'");
        let r = cli(&["run", &d.path("step.cir")]);
        let want = "<dir>/step.cir:7: error E1051: .step: unknown parameter 'nope'\n";
        assert_eq!((r.code, shown(&r).as_str()), (1, want));
    }
    d.write("steps.inc", "* steps\n.step param rr list 1k 9k\n");
    netlist(".include steps.inc\n");
    let include = ".step: only in the netlist file, not in an include";
    refused("steps.inc", 2, "E1053", include);
    // Without steps, also with the word in a comment.
    netlist("* .step param rr list 1k 9k\n");
    let r = test(&[&project]);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
    assert!(r.out.starts_with("PASS half ("), "{}", r.out);
}

// LoHuWiKa#025: `--filter` runs the tests whose name contains the text, not case sensitive.
#[test]
fn t025_filter_runs_matching_tests() {
    let r = test(&[&rc(), "--filter", "FAST", "--json"]);
    assert_eq!(r.code, 3, "{}", r.err);
    let v = json(&r);
    let names: Vec<&str> = v["tests"]
        .as_array()
        .expect("tests")
        .iter()
        .map(|t| t["name"].as_str().expect("name"))
        .collect();
    assert_eq!(names, ["too fast"]);
    let r = test(&[&rc(), "--filter", "ttl"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        no_ms(&r.out),
        "PASS settles (<ms> ms)\n1 passed, 0 failed, 0 errors\n"
    );
}

// LoHuWiKa#025: a filter that matches nothing runs nothing and is no error.
#[test]
fn t025_filter_matching_nothing() {
    let r = test(&[&rc(), "--filter", "nope"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(r.out, format!("no test name contains 'nope' in {}\n", rc()));
    let r = test(&[&rc(), "--filter", "nope", "--json"]);
    assert_eq!(r.code, 0);
    assert_eq!(
        json(&r),
        serde_json::json!({"test_report_version": "1.2", "tests": []})
    );
}

// LoHuWiKa#025: wrong use of `--filter` and `--netlist`.
#[test]
fn t025_filter_and_netlist_usage_errors() {
    let usage = |what: &str| format!("lohuwika: error: {what}\nRun 'lohuwika --help' for usage.\n");
    let r = test(&[&rc(), "--filter", "fast", "--test", "settles"]);
    assert_eq!(
        (r.code, r.err, r.out),
        (
            2,
            usage("--filter and --test cannot be combined"),
            String::new()
        )
    );
    let r = test(&[&rc(), "--filter"]);
    assert_eq!((r.code, r.err), (2, usage("option --filter needs a text")));
    let r = test(&[&rc(), "--filter", ""]);
    assert_eq!((r.code, r.err), (2, usage("option --filter needs a text")));
    let r = test(&[&rc(), "--netlist"]);
    assert_eq!(
        (r.code, r.err),
        (2, usage("option --netlist needs a file name"))
    );
}

// LoHuWiKa#025: `--netlist` replaces the key `netlist`; the project file needs no key then.
#[test]
fn t025_netlist_replaces_the_key() {
    let d = Dir::new();
    let file = d.write(
        "nokey.lohuwika.toml",
        &rc_text().replacen("netlist = \"rc.cir\"\n", "", 1),
    );
    let r = test(&[&file]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("error E1304: invalid project file {file}:1: no netlist; [[tests]] need the key netlist\n")
    );
    let r = test(&[&file, "--netlist", &d.path("rc.cir")]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_eq!(no_ms(&r.out), no_ms(&test(&[&rc()]).out));
    // The given netlist wins over the key: with tau = 0.1 ms "too fast" passes.
    let fast = fs::read_to_string(d.0.join("rc.cir"))
        .expect("netlist")
        .replacen("R1 in out 1k", "R1 in out 100", 1);
    let other = d.write("fast.cir", &fast);
    let r = test(&[&rc(), "--netlist", &other]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    // A missing netlist is the error of a netlist that cannot be read, per test.
    let missing = d.path("missing.cir");
    let r = test(&[&rc(), "--netlist", &missing, "--json"]);
    assert_eq!(r.code, 1);
    let v = json(&r);
    assert_eq!(
        entry(&v, "settles")["message"],
        format!("E1012 cannot read '{missing}'")
    );
}

// LoHuWiKa#025: report 1.2 names the broken limit of `min` and `max`.
#[test]
fn t025_failure_has_the_limit() {
    let r = test(&[&rc(), "--json"]);
    let v = json(&r);
    let f = &entry(&v, "too fast")["failure"];
    assert_eq!(
        (&f["check"], &f["limit"], &f["unit"]),
        (&"v(out) min".into(), &0.9.into(), &"V".into())
    );
    assert!(entry(&v, "settles")["failure"].is_null());
    let d = Dir::new();
    let file = rc_variant(
        &d,
        "max.lohuwika.toml",
        "min = \"0.9 V\"",
        "max = \"100 mV\"",
    );
    let v = json(&test(&[&file, "--json"]));
    let f = &entry(&v, "too fast")["failure"];
    assert_eq!(
        (&f["check"], &f["limit"]),
        (&"v(out) max".into(), &0.1.into())
    );
    assert!(f["value"].as_f64().expect("value") > 0.1);
}
