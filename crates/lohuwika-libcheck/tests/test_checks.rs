// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#319: units, an empty `expect` and tests that can only fail in `[[tests]]`. The parts are
//! written here: the C++ program of `differential.rs` accepts them.

mod common;

use common::{describe, run, scratch_dir};

const PART: &str = r#"format_version = "0.1"
[part]
id = "generic_test_checks"
name = "Resistor"
version = "0.1.0"
category = "test"
description = "Test."
author = "The LoHuWiKa Authors"
license = "CC-BY-4.0"
quality = "draft"
[part.source]
kind = "estimate"
title = "Made for a test"
[[pins]]
name = "p"
role = "analog"
[[pins]]
name = "n"
role = "analog"
[[parameters]]
name = "r"
type = "real"
unit = "Ohm"
default = 1000
min = 1
[[parameters]]
name = "count"
type = "integer"
unit = "1"
default = 2
min = 1
max = 9
[model]
kind = "primitive"
element = "R"
nodes = ["p", "n"]
params = { r = "{r * count}" }
[[tests]]
name = "t"
[[tests.elements]]
name = "Rg"
type = "R"
nodes = ["n", "0"]
params = { r = 1 }
[[tests.stimulus]]
name = "s1"
nodes = ["p", "n"]
source = "voltage"
waveform = "dc"
value = 5
"#;

const OP: &str = "analysis = \"op\"";
const TRAN: &str = "analysis = \"tran\"\nstop = \"1 ms\"";
/// Tolerance of 0.1 and the probe that most tests use.
const VOLTS: &str = "probe = \"V(p, n)\"\nabs_tol = 0.1\n";
const ENTRY: &str = "[[tests.expect]] entry 1 of test `t`";

fn dc(from: &str, to: &str, step: &str) -> String {
    format!(
        "analysis = \"dc\"\nsweep = {{ stimulus = \"s1\", from = {from}, to = {to}, step = {step} }}"
    )
}

/// Checks the part with the lines `test` in its test `t` and the lines `expect` in one
/// `[[tests.expect]]`, none if empty. Exit code, and `<line of the file>:<column> <code> <message>`
/// of every message.
fn check(name: &str, part: &str, test: &str, expect: &str) -> (Option<i32>, Vec<String>) {
    let dir = scratch_dir(&format!("test_checks_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("part.toml");
    let mut part = part.replace("name = \"t\"\n", &format!("name = \"t\"\n{test}\n"));
    if !expect.is_empty() {
        part += &format!("[[tests.expect]]\n{expect}\n");
    }
    std::fs::write(&file, &part).expect("part");
    let out = run(&["check", "--format=json", &file.to_string_lossy()]);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().expect("list").iter();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let list = list.map(|d| {
        let line = d["line"].as_u64().expect("line");
        let line = usize::try_from(line).expect("small") - 1;
        format!(
            "{}:{} {} {}",
            part.lines().nth(line).expect("line of the file"),
            d["column"],
            text(&d["code"]),
            text(&d["message"])
        )
    });
    (out.status.code(), list.collect())
}

/// `check` gives exactly these messages.
fn refused(name: &str, test: &str, expect: &str, want: &[&str]) {
    let (code, found) = check(name, PART, test, expect);
    assert_eq!(found, want, "{name}");
    assert_eq!(code, Some(1), "{name}");
}

fn accepted(name: &str, test: &str, expect: &str) {
    let got = check(name, PART, test, expect);
    assert_eq!(got, (Some(0), vec![]), "{name}");
}

/// The message for `key = "text"`.
fn wrong_unit(key: &str, text: &str, found: &str, wanted: &str) -> String {
    format!(
        "{key} = \"{text}\":{} E0031 `{text}` is in `{found}`, but `{key}` in {ENTRY} expects `{wanted}`",
        key.len() + 4
    )
}

/// C1: the three tests of B5, and a current.
#[test]
fn c1_a_wrong_unit_is_refused() {
    refused(
        "value",
        OP,
        "probe = \"V(p, n)\"\nvalue = \"5 A\"\nabs_tol = \"1 mOhm\"",
        &[
            &wrong_unit("value", "5 A", "A", "V"),
            &wrong_unit("abs_tol", "1 mOhm", "Ohm", "V"),
        ],
    );
    refused(
        "range",
        OP,
        "probe = \"V(p, n)\"\nmin = \"1 kg\"\nmax = \"6 Hz\"",
        &[
            &wrong_unit("min", "1 kg", "kg", "V"),
            &wrong_unit("max", "6 Hz", "Hz", "V"),
        ],
    );
    refused(
        "at",
        &dc("0", "5", "0.1"),
        &format!("{VOLTS}value = 1\nat = \"1 A\""),
        &[&wrong_unit("at", "1 A", "A", "V")],
    );
    // Of a pin and of an element.
    for (k, probe) in ["I(p)", "I(Rg)", " i( p ) "].into_iter().enumerate() {
        refused(
            &format!("current{k}"),
            OP,
            &format!("probe = \"{probe}\"\nvalue = \"5 mV\"\nrel_tol = 0.1"),
            &[&wrong_unit("value", "5 mV", "V", "A")],
        );
    }
}

#[test]
fn c1_right_units_and_other_probes() {
    accepted(
        "volts",
        &dc("\"0 V\"", "\"5 V\"", "\"100 mV\""),
        "probe = \"V(p, n)\"\nvalue = \"1000 mV\"\nat = \"1 V\"\nabs_tol = \"1 mV\"",
    );
    accepted(
        "amps",
        TRAN,
        "probe = \"I(p)\"\nmin = \"1 mA\"\nmax = \"3 mA\"",
    );
    // Without a unit, and an expression: its unit is not known.
    accepted("plain", OP, "probe = \"I(Rg)\"\nmin = 0\nmax = \"0.003\"");
    accepted(
        "power",
        OP,
        "probe = \"V(p, n) * I(p)\"\nmin = \"1 mW\"\nmax = \"20 mW\"",
    );
    accepted(
        "resistance",
        OP,
        "probe = \"abs(V(p, n) / I(p))\"\nvalue = \"2 kOhm\"\nrel_tol = 0.1",
    );
}

/// C2: a test without an expectation checks nothing.
#[test]
fn c2_an_empty_expect_is_refused() {
    refused(
        "empty",
        &format!("{OP}\nexpect = []"),
        "",
        &["expect = []:10 E0005 test `t` needs at least one [[tests.expect]] entry"],
    );
}

/// C3: the four tests of B10 and more of their kind.
#[test]
fn c3_a_test_that_can_only_fail_is_refused() {
    refused(
        "limits",
        OP,
        "probe = \"V(p, n)\"\nmin = 9\nmax = 2",
        &[&format!(
            "min = 9:7 E0034 `min` (9) in {ENTRY} is greater than `max` (2)"
        )],
    );
    let sweep =
        |from: &str, to: &str, step: &str| dc(from, to, step).replace("analysis = \"dc\"\n", "");
    // The text of the engine, also for too many points.
    for (name, from, to, step, shown) in [
        ("down", "5", "0", "0.1", "from 5 to 0 with step 0.1"),
        ("many", "-1", "1", "0.00001", "from -1 to 1 with step 1e-05"),
    ] {
        refused(
            name,
            &dc(from, to, step),
            &format!("{VOLTS}value = 1\nat = 1"),
            &[&format!(
                "{}:9 E0206 part generic_test_checks test t: sweep {shown} has no points or more \
                 than 100000",
                sweep(from, to, step)
            )],
        );
    }
    // A wrong step has only its own message.
    refused(
        "step",
        &dc("5", "0", "-1"),
        &format!("{VOLTS}value = 1\nat = 1"),
        &[&format!(
            "{}:53 E0033 `step` of `sweep` of test `t` must be positive",
            sweep("5", "0", "-1")
        )],
    );
    refused(
        "grid",
        &dc("0", "1", "0.3"),
        &format!("{VOLTS}value = 1\nat = 1"),
        &[&format!(
            "at = 1:6 E0112 `at` (1) in {ENTRY} is above the last point of the sweep (0.9)"
        )],
    );
    for (name, given, value, range) in [
        ("low", "r = 0.001", "0.001", "[1, inf]"),
        ("low_unit", "r = \"5 mOhm\"", "0.005", "[1, inf]"),
        ("high", "count = 10", "10", "[1, 9]"),
    ] {
        let line = format!("params = {{ {given} }}");
        let key = given.split(' ').next().expect("key");
        refused(
            name,
            &format!("{OP}\n{line}"),
            &format!("{VOLTS}value = 5"),
            &[&format!(
                "{line}:{} E0033 parameter `{key}` ({value}) of test `t` is outside {range}",
                "params = {  = ".len() + key.len() + 1
            )],
        );
    }
}

/// C3: at the limits everything is fine, also with rounding.
#[test]
fn c3_tests_at_the_limits() {
    accepted("equal", OP, "probe = \"V(p, n)\"\nmin = 5\nmax = 5");
    accepted("only_max", OP, "probe = \"V(p, n)\"\nmax = -2");
    accepted(
        "one_point",
        &dc("1", "1", "0.3"),
        &format!("{VOLTS}value = 1\nat = 1"),
    );
    for (k, (from, to, step, at)) in [
        ("0", "1", "0.3", "0.9"),
        // Between two points: interpolated.
        ("0", "1", "0.3", "0.5"),
        ("0", "0.3", "0.1", "0.3"),
        ("-1", "1", "0.1", "1"),
        ("0", "0.7", "0.1", "0.7"),
        ("0", "\"5 V\"", "\"100 mV\"", "5"),
    ]
    .into_iter()
    .enumerate()
    {
        let expect = format!("{VOLTS}value = {at}\nat = {at}");
        accepted(&format!("grid{k}"), &dc(from, to, step), &expect);
    }
    for given in ["r = 1", "r = \"1 Ohm\"", "count = 1", "count = 9"] {
        accepted(
            "parameter",
            &format!("{OP}\nparams = {{ {given} }}"),
            &format!("{VOLTS}value = 5"),
        );
    }
}
