// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Library parts in the engine (LoHuWiKa#010): `run --library` and `library-test`, one test
//! per check of the ticket. Negative tests check the exit code and the exact error text.

#![allow(clippy::disallowed_methods)] // LoHuWiKa#009 R3: std maths only for independent reference values, not for engine input
use crate::support;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use support::{cli, fixture, unique_temp_dir, Run, Scratch, Table, ROOT};

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/library_parts");

fn library() -> String {
    format!("{ROOT}/library")
}

fn test_library() -> String {
    format!("{DATA}/lib")
}

/// `run` with the shipped library and the test library.
fn run_file(netlist: &str) -> Run {
    let (a, b) = (library(), test_library());
    cli(&["run", "--library", &a, "--library", &b, netlist])
}

/// `run` of a netlist text; the path is cut from the messages.
fn run_text(body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut r = run_file(&path);
    r.err = r.err.replace(&path, "t.cir");
    r
}

/// The run fails with exactly `err` on standard error and prints nothing else.
fn expect_error(body: &str, err: &str) {
    let r = run_text(body);
    assert_eq!(r.err, format!("{err}\n"), "stderr");
    assert_eq!(r.code, 1, "exit code");
    assert!(r.out.is_empty(), "no result expected: {}", r.out);
}

/// Values of an operating point CSV.
fn op_values(r: &Run) -> BTreeMap<String, (f64, String)> {
    assert_eq!(r.code, 0, "stderr: {}", r.err);
    let mut lines = r.out.lines();
    assert_eq!(lines.next(), Some("name,value,unit"));
    lines
        .map(|l| {
            let mut c = l.rsplitn(3, ',');
            let unit = c.next().expect("unit").to_owned();
            let value = c.next().expect("value").parse().expect("number");
            (c.next().expect("name").to_owned(), (value, unit))
        })
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for e in fs::read_dir(from).expect("read folder") {
        let e = e.expect("entry");
        let target = to.join(e.file_name());
        if e.file_type().expect("type").is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            fs::copy(e.path(), target).expect("copy");
        }
    }
}

/// Copy of a library with one replaced text, removed at the end.
struct Copy(PathBuf);

impl Copy {
    fn new(library: &str, file: &str, old: &str, new: &str) -> Self {
        let dir = unique_temp_dir("lohuwika-lib010");
        copy_dir(Path::new(library), &dir);
        let copy = Self(dir);
        let path = copy.0.join("parts").join(file);
        let text = fs::read_to_string(&path).expect("part file");
        assert!(text.contains(old), "{file} has no {old}");
        fs::write(&path, text.replacen(old, new, 1)).expect("write part");
        copy
    }

    fn dir(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Copy of the library with the expected 1 mA of `ohms_law` raised by 10 %.
fn wrong_value() -> Copy {
    let (old, new) = ("value = \"1 mA\"", "value = \"1.1 mA\"");
    Copy::new(&library(), "generic_resistor.toml", old, new)
}

const WRONG_VALUE: &str = "error[E0206]: part generic_resistor test ohms_law probe I(p): \
     got 0.001, expected 0.0011 +- 1.1e-09 (deviation -0.0001)";

/// Lines of `library-test` by first word: `PASS`, `SKIP`, `NONE`, else `FAIL`.
fn lines(r: &Run) -> BTreeMap<&str, Vec<&str>> {
    let mut all = BTreeMap::new();
    let body: Vec<&str> = r.out.lines().collect();
    let (last, body) = body.split_last().expect("summary line");
    assert!(last.starts_with("library-test: "), "{last}");
    for l in body {
        let word = l.split(' ').next().unwrap_or("");
        let key = match word {
            "PASS" | "SKIP" | "NONE" => word,
            _ => "FAIL",
        };
        all.entry(key).or_insert_with(Vec::new).push(*l);
    }
    all
}

/// Part ids of the library folder by model kind, read without the code under test.
fn parts_by_kind() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for sub in ["parts", "parts/loads", "parts/noise"] {
        for e in fs::read_dir(Path::new(&library()).join(sub)).expect("parts") {
            let path = e.expect("entry").path();
            if path.extension().is_some_and(|x| x == "toml") {
                let text = fs::read_to_string(&path).expect("part");
                let model = text.split("\n[model]").nth(1).expect("[model]");
                let kind = model.split("kind = \"").nth(1).expect("kind");
                let id = path.file_stem().expect("name").to_string_lossy();
                let kind = kind.split('"').next().expect("kind");
                out.insert(id.into_owned(), kind.to_owned());
            }
        }
    }
    out
}

#[test]
fn lib010_c01_divider() {
    let v = op_values(&run_file(&fixture(DATA, "divider.cir")));
    assert!((v["v(out)"].0 / 2.5 - 1.0).abs() <= 1e-9, "{v:?}");
}

#[test]
fn lib010_c02_unknown_part() {
    expect_error(
        "V1 in 0 5\nX1 in out generic_nothing r=1k\nR2 out 0 1k\n.op",
        "t.cir:3:1: error[E0200]: unknown part 'generic_nothing'",
    );
}

#[test]
fn lib010_c03_wrong_node_count() {
    expect_error(
        "V1 in 0 5\nX1 in generic_resistor\n.op",
        "t.cir:3:1: error[E0204]: part 'generic_resistor' has 2 pins, instance gives 1 nodes",
    );
}

#[test]
fn lib010_c04_capacitor_charges() {
    let r = run_file(&fixture(DATA, "rc.cir"));
    assert_eq!(r.code, 0, "{}", r.err);
    let v = Table::parse(&r.out).at("v(out)", 10e-3);
    let want = 5.0 * (1.0 - (-1.0_f64).exp());
    assert!((v / want - 1.0).abs() <= 5e-3, "{v} instead of {want}");
}

#[test]
fn lib010_c05_value_out_of_range() {
    expect_error(
        "V1 in 0 5\nX1 in 0 generic_resistor r=1e-7\n.op",
        "t.cir:3:1: error[E0202]: parameter 'r' = 1e-07 outside [1e-06, inf]",
    );
}

#[test]
fn lib010_c06_unknown_parameter() {
    expect_error(
        "V1 in 0 5\nX1 in 0 generic_resistor foo=1\n.op",
        "t.cir:3:1: error[E0201]: unknown parameter 'foo' for part 'generic_resistor'",
    );
}

#[test]
fn lib010_c07_not_adjustable() {
    expect_error(
        "V1 in 0 5\nX1 in 0 generic_test_fixed r=2k\n.op",
        "t.cir:3:1: error[E0050]: parameter 'r' of part 'generic_test_fixed' is not adjustable",
    );
}

#[test]
fn lib010_c08_feature_esr() {
    let r = run_file(&fixture(DATA, "esr.cir"));
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    let step = |net: &str| t.at(net, 1.01e-6) - t.at(net, 0.99e-6);
    assert!((step("v(a)") / 0.5 - 1.0).abs() <= 0.01, "{}", step("v(a)"));
    assert!(step("v(b)").abs() < 1e-6, "{}", step("v(b)"));
}

#[test]
fn lib010_c09_unknown_feature() {
    expect_error(
        "V1 in 0 5\nX1 in 0 generic_resistor +nothing\n.op",
        "t.cir:3:1: error[E0203]: unknown feature 'nothing' for part 'generic_resistor'",
    );
}

#[test]
fn lib010_c10_short() {
    let body = |f: &str| format!("V1 a 0 5\nX1 a b generic_test_short {f}\nR1 b 0 1k\n.op");
    let v = op_values(&run_text(&body("-series")));
    assert!(
        v["v(a)"].0 == 5.0 && v["v(a)"].0 - v["v(b)"].0 == 0.0,
        "{v:?}"
    );
    // With the element the same circuit is a divider.
    let v = op_values(&run_text(&body("+series")));
    assert!((v["v(b)"].0 - 2.5).abs() < 1e-8, "{v:?}");
    // A measurement of the joined net works too.
    let r = run_text(
        "V1 a 0 5\nX1 a b generic_test_short -series\nR1 b 0 1k\n.tran 1u 1m\n\
         .meas tran m max v(b)\n.check m min=4.99 max=5.01",
    );
    assert_eq!(r.code, 0, "{}", r.err);
}

#[test]
fn lib010_c11_two_instances() {
    let r = run_file(&fixture(DATA, "motors.cir"));
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    let of = |x: &str| -> Vec<&String> { t.names.iter().filter(|n| n.contains(x)).collect() };
    let (one, two) = (of("(x1."), of("(x2."));
    assert!(!one.is_empty() && one.len() == two.len(), "{:?}", t.names);
    let mut differs = false;
    for (a, b) in one.iter().zip(&two) {
        assert_eq!(a.replace("x1.", "x2."), **b);
        for (u, v) in t.col(a).iter().zip(t.col(b)) {
            assert!((u - v).abs() <= 1e-9 * u.abs().max(1.0), "{a}: {u} and {v}");
        }
        let other = t.col(&a.replace("x1.", "x3."));
        differs |= t
            .col(a)
            .iter()
            .zip(other)
            .any(|(u, v)| (u - v).abs() > 1e-3);
    }
    assert!(differs, "the parameter of X3 must not change X1");
}

#[test]
fn lib010_c12_unknown_element_type() {
    let c = Copy::new(
        &test_library(),
        "generic_test_short.toml",
        "type = \"R\"",
        "type = \"Q9\"",
    );
    let r = cli(&["run", "--library", &c.dir(), &fixture(DATA, "divider.cir")]);
    assert_eq!(r.code, 1);
    assert!(r.out.is_empty());
    let first = r.err.lines().next().unwrap_or("");
    assert!(
        first.ends_with(": error[E0205]: unknown model element type 'Q9'"),
        "{}",
        r.err
    );
    let last = format!(
        "error[E0207]: {}: library fails validation (1 error)",
        c.dir()
    );
    assert_eq!(r.err.lines().last(), Some(last.as_str()));
}

#[test]
fn lib010_c13_signal_with_tau() {
    let r = run_file(&fixture(DATA, "signal.cir"));
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    assert_eq!(
        t.names,
        ["time", "v(a)", "i(v1)", "s(x1.sig)", "s(x1.twice)"],
        "signals after all other columns, no helper nets"
    );
    let v = t.at("s(x1.sig)", 1e-3);
    let want = 1.0 - (-1.0_f64).exp();
    assert!((v / want - 1.0).abs() <= 0.01, "{v} instead of {want}");
    assert!((t.at("s(x1.twice)", 1e-3) - 2.0).abs() < 1e-9);
}

#[test]
fn lib010_c14_signal_with_unknown_name() {
    let c = Copy::new(
        &test_library(),
        "generic_test_signal.toml",
        "expr = \"2 * V(a, b)\"",
        "expr = \"2 * nothing\"",
    );
    let mut s = Scratch::new();
    let netlist = s.write(
        "t.cir",
        "t\nV1 a 0 1\nX1 a 0 generic_test_signal\n.tran 1u 1m\n.end\n",
    );
    let csv = s.path("out.csv");
    let csv_text = csv.to_string_lossy();
    let r = cli(&["run", "--library", &c.dir(), "-o", &csv_text, &netlist]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.contains(": error[E0081]: ") && r.err.contains("nothing"),
        "{}",
        r.err
    );
    assert!(!csv.exists(), "no CSV after an error");
}

#[test]
fn lib010_c15_library_test_of_one_part() {
    let r = cli(&["library-test", &library(), "--part", "generic_resistor"]);
    assert_eq!(
        r.out,
        "PASS generic_resistor ohms_law\nPASS generic_resistor instance_value\n\
         library-test: 2 passed, 0 failed, 0 parts skipped, 0 parts without test\n"
    );
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let r = cli(&["library-test", &library(), "--part", "generic_nothing"]);
    assert_eq!(r.err, "error[E0200]: unknown part 'generic_nothing'\n");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
}

#[test]
fn lib010_c16_wrong_value() {
    let c = wrong_value();
    let r = cli(&["library-test", &c.dir(), "--part", "generic_resistor"]);
    assert_eq!(r.code, 1);
    let l = lines(&r);
    assert_eq!(l["FAIL"].len(), 1, "{}", r.out);
    assert!(l["FAIL"][0].ends_with(WRONG_VALUE), "{}", r.out);
    assert_eq!(l["PASS"], ["PASS generic_resistor instance_value"]);
}

#[test]
fn lib010_c17_no_library() {
    let r = cli(&["library-test", DATA]);
    assert_eq!(r.err, format!("error[E0207]: {DATA}: no library.toml\n"));
    assert_eq!((r.code, r.out.as_str()), (1, ""));
}

/// Output of `library-test` on the shipped library: no failure, exit code 0.
fn shipped() -> Run {
    let r = cli(&["library-test", &library()]);
    assert!(!lines(&r).contains_key("FAIL"), "{}", r.out);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    r
}

/// Every reference test of `library/` passes, and every part has one.
#[test]
fn library_reference_tests() {
    let r = shipped();
    let l = lines(&r);
    assert!(!l.contains_key("NONE"), "{}", r.out);
    // TC-229-1: state machines are simulated (LoHuWiKa#229), no part is skipped any more.
    assert!(!l.contains_key("SKIP"), "{}", r.out);
    let last = format!(
        "library-test: {} passed, 0 failed, 0 parts skipped, 0 parts without test",
        l["PASS"].len()
    );
    assert_eq!(r.out.lines().last(), Some(last.as_str()));
}

#[test]
fn library_reference_tests_detects_wrong_value() {
    let c = wrong_value();
    let r = cli(&["library-test", &c.dir()]);
    assert_eq!(r.code, 1);
    let l = lines(&r);
    assert_eq!(l["FAIL"].len(), 1, "{}", r.out);
    assert!(l["FAIL"][0].ends_with(WRONG_VALUE), "{}", r.out);
}

/// Loads with a state machine.
const STATE_MACHINES: [&str; 4] = [
    "generic_fan_4pin",
    "generic_motor_bldc",
    "generic_rgb_led_addressable",
    "generic_temp_sensor_1wire",
];

/// Every part of a simulated kind passes; no part is missing.
#[test]
fn lib010_c20_every_simulated_part_passes() {
    let r = shipped();
    // TC-011-1: loads are simulated too (LoHuWiKa#011). TC-230-1: noise sources too
    // (LoHuWiKa#230). TC-229-2: loads with a state machine too (LoHuWiKa#229).
    let l = lines(&r);
    for (id, kind) in parts_by_kind() {
        let passes = l["PASS"]
            .iter()
            .any(|x| x.starts_with(&format!("PASS {id} ")));
        let simulated = matches!(
            kind.as_str(),
            "primitive" | "subcircuit" | "behavioral" | "noise_source" | "load"
        );
        assert_eq!(passes, simulated, "{id} ({kind})");
    }
}

/// TC-010-1: `esr_step` still detects a wrong ESR after its change.
#[test]
fn capacitor_esr_step_detects_a_wrong_esr() {
    for (new, got) in [("{esr * 1.1}", "0.0220095"), ("{esr / 1000}", "2.95e-05")] {
        let new = format!("r = \"{new}\"");
        let c = Copy::new(&library(), "generic_capacitor.toml", "r = \"{esr}\"", &new);
        let r = cli(&["library-test", &c.dir(), "--part", "generic_capacitor"]);
        let l = lines(&r);
        assert_eq!((r.code, l["FAIL"].len()), (1, 1), "{}", r.out);
        let text = format!(
            "error[E0206]: part generic_capacitor test esr_step probe V(p, n): got {got}, "
        );
        assert!(l["FAIL"][0].contains(&text), "{}", r.out);
    }
}

/// TC-229-2: no part is refused any more (E0208 is gone); the fan in state 0 takes its current.
#[test]
fn lib010_c21_load_with_a_state_machine_runs() {
    let r = run_text("V1 a 0 12\nX1 a 0 t p generic_fan_4pin\n.op");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r.out.contains("s(x1.state),0,"), "{}", r.out);
}

/// TC-229-2: the four parts with a state machine were the last skipped ones.
#[test]
fn lib010_c22_no_part_is_skipped() {
    let l_all = shipped();
    let l = lines(&l_all);
    assert!(!l.contains_key("SKIP"), "{}", l_all.out);
    for id in STATE_MACHINES {
        let start = format!("PASS {id} ");
        assert!(l["PASS"].iter().any(|x| x.starts_with(&start)), "{id}");
    }
}

#[test]
fn every_stimulus_and_expectation_kind() {
    let r = cli(&[
        "library-test",
        &test_library(),
        "--part",
        "generic_test_bench",
    ]);
    let passed = ["sweep", "sine", "ramp"].map(|t| format!("PASS generic_test_bench {t}"));
    assert_eq!(lines(&r)["PASS"], passed, "{}", r.out);
    assert_eq!(r.code, 0);
}

/// A sweep in the wrong direction or with too many points is an error, not an empty or endless
/// test.
#[test]
fn sweep_without_or_with_too_many_points() {
    let old = "from = -1, to = 1, step = 0.1";
    for (new, text) in [
        (
            "from = 1, to = -1, step = 0.1",
            "from 1 to -1 with step 0.1",
        ),
        (
            "from = -1, to = 1, step = 0.00001",
            "from -1 to 1 with step 1e-05",
        ),
    ] {
        let c = Copy::new(&test_library(), "generic_test_bench.toml", old, new);
        let r = cli(&["library-test", &c.dir(), "--part", "generic_test_bench"]);
        assert_eq!(r.code, 1, "{}", r.out);
        let text = format!(
            "error[E0206]: part generic_test_bench test sweep: sweep {text} has no points or \
             more than 100000"
        );
        assert!(r.out.contains(&text), "{}", r.out);
    }
}

/// Each kind of expectation fails when its value is wrong.
#[test]
fn every_expectation_kind_detects_a_wrong_value() {
    for (old, new, text) in [
        (
            "value = \"0.55 mA\"",
            "value = \"0.56 mA\"",
            "test sweep probe I(p): got 0.00055, expected 0.00056 +- 1e-09 (deviation -1e-05)",
        ),
        (
            "max = \"1.001 mA\"",
            "max = \"0.9 mA\"",
            "test sweep probe I(p): got 0.001, expected within [-0.001001, 0.0009] \
             (deviation 0.0001)",
        ),
        (
            "default = \"1 kOhm\"",
            "default = \"2 kOhm\"",
            "(deviation 0.0005) at -1",
        ),
        (
            "value = 3\n",
            "value = 2\n",
            "test sine probe V(p, n): got 3, expected 2 +- 0.001 (deviation 1)",
        ),
    ] {
        let c = Copy::new(&test_library(), "generic_test_bench.toml", old, new);
        let r = cli(&["library-test", &c.dir(), "--part", "generic_test_bench"]);
        assert_eq!(r.code, 1, "{new}");
        assert!(
            lines(&r)["FAIL"]
                .iter()
                .any(|l| l.contains("error[E0206]: part generic_test_bench ") && l.ends_with(text)),
            "{new}: {}",
            r.out
        );
    }
}

/// `library-test` of the test bench part with `file` in the test `sweep` or `ramp`.
fn with_measurement(test: &str, column: &str, file: &str) -> Run {
    let part = "generic_test_bench.toml";
    let c = Copy::new(&test_library(), part, "\"0.1\"", "\"0.2\"");
    let path = c.0.join("parts").join(part);
    let mut text = fs::read_to_string(&path).expect("part");
    if test == "ramp" {
        text.push_str(&format!(
            "\n[[tests.expect]]\nprobe = \"V(p, n)\"\nfile = \"m.csv\"\n\
             column = \"{column}\"\nabs_tol = 1e-6\n"
        ));
    } else {
        let old = "file = \"bench.csv\"\ncolumn = \"i\"";
        assert!(text.contains(old));
        text = text.replace(old, &format!("file = \"m.csv\"\ncolumn = \"{column}\""));
    }
    fs::write(&path, text).expect("part");
    fs::write(c.0.join("parts/m.csv"), file).expect("file");
    let dir = c.dir();
    let mut r = cli(&["library-test", &dir, "--part", "generic_test_bench"]);
    // Messages have `/` on Windows too, `dir` has not.
    let shown = dir.replace('\\', "/");
    for t in [&mut r.out, &mut r.err] {
        *t = t.replace('\\', "/").replace(&shown, "lib");
    }
    r
}

/// The first column of a measurement is the axis of the analysis (LoHuWiKa#292 C2).
#[test]
fn measurement_with_the_axis_of_the_analysis() {
    for (test, column, file) in [
        (
            "sweep",
            "i",
            "v[mV],i[mA]\n-1000,-1\n0,0\n550,0.55\n1000,1\n",
        ),
        ("sweep", "i", "v[V],i[A]\n-1,-1e-3\n1,1e-3\n"),
        (
            "ramp",
            "u",
            "time[us],u[mV]\n0,0\n500,500\n1000,1000\n1500,500\n",
        ),
        ("ramp", "u", "time[ms],u[V]\n0,0\n0.5,0.5\n"),
    ] {
        let r = with_measurement(test, column, file);
        assert_eq!(r.code, 0, "{file}: {}{}", r.out, r.err);
        let line = format!("PASS generic_test_bench {test}");
        assert!(lines(&r)["PASS"].contains(&line.as_str()), "{}", r.out);
    }
    // The axis is converted: 550 mV are not 550 V, and the wrong value is seen.
    let r = with_measurement("sweep", "i", "v[mV],i[mA]\n0,0\n550,0.56\n");
    assert_eq!(r.code, 1);
    let want = "got 0.00055, expected 0.00056 +- 1e-09 (deviation -1e-05) at 0.55";
    assert!(r.out.contains(want), "{}", r.out);
}

/// Another first column is an error, not a comparison of seconds with volts (LoHuWiKa#292 C1).
#[test]
fn measurement_with_another_axis() {
    for (test, column, file, want) in [
        (
            "sweep",
            "i",
            "time[ms],i[mA]\n0,0\n500,0.5\n1000,1\n",
            "the first column must be the sweep in V, not time[ms]",
        ),
        (
            "sweep",
            "i",
            "x[A],i[mA]\n0,0\n1,1\n",
            "the first column must be the sweep in V, not x[A]",
        ),
        (
            "ramp",
            "u",
            "v[V],u[V]\n0,0\n0.001,1\n",
            "the first column must be time[s], time[ms] or time[us]",
        ),
    ] {
        let r = with_measurement(test, column, file);
        assert_eq!(r.code, 1, "{file}: {}{}", r.out, r.err);
        let want =
            format!("lib/parts/m.csv:1:1: error[E0273]: measurement 'lib/parts/m.csv': {want}");
        assert!(r.out.contains(&want), "{}{}", r.out, r.err);
    }
}

#[test]
fn part_in_part() {
    let v = op_values(&run_text(
        "V1 a 0 4\nX1 a b generic_test_nested total=6k\nR1 b 0 2k\n.op",
    ));
    assert!((v["v(b)"].0 - 1.0).abs() < 1e-7, "{v:?}");
    assert!((v["v(x1.m)"].0 - 2.5).abs() < 1e-7, "{v:?}");
}

#[test]
fn bad_parameter_values() {
    expect_error(
        "V1 a 0 1\nX1 a 0 generic_resistor r=abc\n.op",
        "t.cir:3:1: error[E0210]: parameter 'r' of part 'generic_resistor': invalid value 'abc': \
         unknown name 'abc'",
    );
    expect_error(
        "V1 a 0 1\nX1 a 0 generic_resistor r=1k resistance=2k\n.op",
        "t.cir:3:1: error[E0210]: parameter 'resistance' of part 'generic_resistor' given twice",
    );
}

#[test]
fn value_the_engine_rejects() {
    let c = Copy::new(
        &test_library(),
        "generic_test_short.toml",
        "params = { r = 1000 }",
        "params = { r = \"{0 - 5}\" }",
    );
    let mut s = Scratch::new();
    let net = s.write(
        "t.cir",
        "t\nV1 a 0 1\nX1 a 0 generic_test_short\n.op\n.end\n",
    );
    let r = cli(&["run", "--library", &c.dir(), &net]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .contains("error[E0211]: x1.r1: resistor must be positive finite"),
        "{}",
        r.err
    );
}

#[test]
fn model_the_engine_does_not_support() {
    let c = Copy::new(
        &test_library(),
        "generic_test_short.toml",
        "params = { r = 1000 }",
        "params = { r = \"{1000 + V(a, b)}\" }",
    );
    let mut s = Scratch::new();
    let net = s.write(
        "t.cir",
        "t\nV1 a 0 1\nX1 a 0 generic_test_short\n.op\n.end\n",
    );
    let r = cli(&["run", "--library", &c.dir(), &net]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("error[E0209]: parameter 'r' of element 'R1': the value must not depend on time, V() or I()"), "{}", r.err);
}

#[test]
fn all_card_errors_in_one_run() {
    let r = run_text("V1 a 0 1\nX1 a 0 generic_nothing\nX2 a 0 generic_resistor foo=1 +bar\n.op");
    assert_eq!(
        r.err,
        "t.cir:3:1: error[E0200]: unknown part 'generic_nothing'\n\
         t.cir:4:1: error[E0203]: unknown feature 'bar' for part 'generic_resistor'\n\
         t.cir:4:1: error[E0201]: unknown parameter 'foo' for part 'generic_resistor'\n"
    );
}

#[test]
fn parameter_without_its_feature_warns() {
    let r = run_text("V1 a 0 1\nX1 a 0 generic_resistor tc1=1\n.op");
    assert_eq!(r.code, 0);
    assert_eq!(
        r.err,
        "t.cir:3: warning: parameter 'tc1' of part 'generic_resistor' has no effect: \
         feature 'thermal' is off\n"
    );
}

/// The card is an error as before when no library is given, and `--library` does not change
/// the result of a netlist without part cards.
#[test]
fn without_part_cards_nothing_changes() {
    let r = cli(&["run", &fixture(DATA, "divider.cir")]);
    assert_eq!(r.code, 1);
    assert!(!r.err.contains("E020"), "{}", r.err);
    let net = fixture(support::CLI_FIXTURES, "rc_ok.cir");
    let plain = cli(&["run", &net]);
    assert_eq!(plain.code, 0, "{}", plain.err);
    assert_eq!(plain.out, run_file(&net).out);
}

#[test]
fn wrong_command_lines() {
    for (args, text) in [
        (
            &["run", "--library"][..],
            "option --library needs a directory",
        ),
        (&["library-test"], "library-test needs a library directory"),
        (
            &["library-test", "a", "b"],
            "more than one library directory given",
        ),
        (
            &["library-test", "a", "--part"],
            "option --part needs a part id",
        ),
        (&["library-test", "a", "--nope"], "unknown option '--nope'"),
    ] {
        let r = cli(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert!(r.err.contains(text), "{args:?}: {}", r.err);
    }
}

/// A `.subckt` of the netlist wins over a part of the same name.
#[test]
fn subcircuit_wins_over_part() {
    let v = op_values(&run_text(
        ".subckt generic_resistor a b\nR1 a b 3k\n.ends\nV1 a 0 3\nX1 a 0 generic_resistor\n.op",
    ));
    assert!((v["i(v1)"].0 + 1e-3).abs() < 1e-9, "{v:?}");
}

#[test]
fn part_inside_a_subcircuit() {
    let body = |r: &str| {
        format!(
            ".param rr=2k\n.subckt cell a b\nX1 a b generic_resistor r={r}\n.ends\n\
             V1 a 0 3\nXc a 0 cell\n.op"
        )
    };
    let v = op_values(&run_text(&body("{rr/2}")));
    assert!((v["i(v1)"].0 + 3e-3).abs() < 1e-9, "{v:?}");
    let r = run_text(&body("{rr*0}"));
    assert_eq!(
        r.err,
        "t.cir:4:1: error[E0202]: parameter 'r' = 0 outside [1e-06, inf]\n"
    );
}

/// Switch output in a transient: a comparator turns a sine into a square wave.
#[test]
fn comparator_in_a_transient() {
    let r = run_text(
        "Vcc vcc 0 5\nVi in 0 sin(2.5 2 1k)\nVr ref 0 2.5\nRp out vcc 10k\n\
         X1 in ref out vcc 0 generic_comparator\n.tran 5u 2m\n\
         .meas tran pp pp v(out)\n.check pp min=4.9 max=5\n\
         .meas tran d duty v(out) val=2.5\n.check d min=49 max=51",
    );
    assert_eq!(r.code, 0, "{}", r.err);
}

/// The model before decision 2026-12-15-010 limited before the pole: about 0.2 V/ms.
#[test]
fn opamp_gain_test_detects_a_limit_before_the_pole() {
    let c = Copy::new(
        &library(),
        "generic_opamp.toml",
        "expr = \"a_ol * V(inp, inn) + (V(vpos) + V(vneg)) / 2\"",
        "expr = \"limit(a_ol * V(inp, inn) + (V(vpos) + V(vneg)) / 2, \
         V(vneg) + v_headroom, V(vpos) - v_headroom)\"",
    );
    let r = cli(&["library-test", &c.dir(), "--part", "generic_opamp"]);
    assert_eq!(r.code, 1);
    let l = lines(&r);
    // TC-217-1: the part has three more reference tests (LoHuWiKa#217). They do not use the gain
    // over frequency, so they pass here too.
    let pass = [
        "voltage_follower",
        "slew_rate_ramp",
        "short_circuit_current",
        "current_limit_load_line",
    ];
    assert_eq!(l["PASS"], pass.map(|t| format!("PASS generic_opamp {t}")));
    // TC-150-2: the new reference test `overdrive_recovery` (LoHuWiKa#150) finds the fault too.
    assert_eq!(l["FAIL"].len(), 4, "{}", r.out);
    let tests = ["closed_loop_gain_10"; 3]
        .into_iter()
        .chain(["overdrive_recovery"]);
    for (x, test) in l["FAIL"].iter().zip(tests) {
        let text = format!("error[E0206]: part generic_opamp test {test} probe V(out): got ");
        assert!(x.contains(&text), "{x}");
    }
}

mod speed_medium {
    use super::*;

    #[test]
    fn lib010_c23_broken_part_stops_no_other_part() {
        let c = Copy::new(
            &library(),
            "generic_ferrite_bead.toml",
            "nodes = [\"p\"",
            "nodes = [\"nowhere\"",
        );
        let r = cli(&["library-test", &c.dir()]);
        assert_eq!(r.code, 1);
        let good = cli(&["library-test", &library()]);
        let (l, all) = (lines(&r), lines(&good));
        let broken: Vec<&&str> = l["FAIL"].iter().filter(|x| x.contains("E0205")).collect();
        assert!(!broken.is_empty(), "{}", r.out);
        for x in &broken {
            assert!(
                x.contains("generic_ferrite_bead.toml") && x.contains("nowhere"),
                "{x}"
            );
        }
        let rest: Vec<&str> = all["PASS"]
            .iter()
            .copied()
            .filter(|x| !x.contains("generic_ferrite_bead"))
            .collect();
        assert_eq!(l["PASS"], rest);
        // TC-229-2: no part is skipped.
        assert!(!l.contains_key("SKIP"), "{}", r.out);
    }
}
