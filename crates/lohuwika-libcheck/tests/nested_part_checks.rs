// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#309: `params` and currents of nested parts, `[power]`, test elements and cycles of
//! features. The parts are written here: the C++ program of `differential.rs` accepts them.

mod common;

use common::{describe, run, scratch_dir};

/// Head of the part `id` with the pins `a` and `b`, 21 lines.
fn head(id: &str) -> String {
    format!(
        r#"format_version = "0.1"
[part]
id = "{id}"
name = "{id}"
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
name = "a"
role = "analog"
[[pins]]
name = "b"
role = "analog"

# The part itself starts here.
"#
    )
}

const HEAD_LINES: u64 = 21;

/// A test, so that a part has no warning W0110. `more` is put into it.
fn bench(more: &str) -> String {
    format!(
        r#"
[[tests]]
name = "smoke"
analysis = "op"
[[tests.stimulus]]
name = "v1"
nodes = ["a", "b"]
source = "voltage"
waveform = "dc"
value = "1 V"
{more}
[[tests.expect]]
probe = "V(a, b)"
value = "1 V"
rel_tol = 1e-6
"#
    )
}

/// A nested part with a parameter of every type.
const INNER: &str = r#"
[[parameters]]
name = "volts"
type = "real"
unit = "V"
default = "5 V"
[[parameters]]
name = "ratio"
type = "real"
unit = "1"
default = 1
[[parameters]]
name = "cells"
type = "integer"
unit = "1"
default = 1
[[parameters]]
name = "flag"
type = "boolean"
default = false
[[parameters]]
name = "mode"
type = "enum"
choices = ["1", "2"]
default = "1"
[[parameters]]
name = "label"
type = "string"
default = "x"
[model]
kind = "primitive"
element = "R"
nodes = ["a", "b"]
params = { r = "{1k * (1 + 0 * (volts + ratio + cells + flag))}" }
"#;

/// Checks the part `generic_outer` with `body` next to `generic_inner`: exit code, and
/// `line:column code message` of every message. Line 1 is the first line of `body`.
fn check(name: &str, body: &str) -> (Option<i32>, Vec<String>) {
    let dir = scratch_dir(&format!("nested_checks_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let write = |id: &str, body: &str| {
        let file = dir.join(format!("{id}.toml"));
        std::fs::write(file, head(id) + body).expect("file");
    };
    write("generic_inner", &(INNER.to_owned() + &bench("")));
    write("generic_outer", body);
    let out = run(&["check", "--format=json", &dir.to_string_lossy()]);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().cloned().unwrap_or_default();
    let show = |d: &serde_json::Value| {
        let file = d["file"].as_str().unwrap_or_default();
        assert!(file.ends_with("/generic_outer.toml"), "{file}: {d}");
        format!(
            "{}:{} {} {}",
            d["line"]
                .as_u64()
                .unwrap_or_default()
                .saturating_sub(HEAD_LINES),
            d["column"],
            d["code"].as_str().unwrap_or_default(),
            d["message"].as_str().unwrap_or_default()
        )
    };
    (out.status.code(), list.iter().map(show).collect())
}

/// Model with the nested part `X1`; its `params` are in line 7.
fn nested(params: &str, more: &str) -> String {
    format!(
        "[model]\nkind = \"subcircuit\"\n[[model.elements]]\nname = \"X1\"\n\
         part = \"generic_inner\"\nnodes = [\"a\", \"b\"]\nparams = {{ {params} }}\n{more}"
    )
}

fn accepted(name: &str, body: &str) {
    assert_eq!(check(name, body), (Some(0), vec![]), "{body}");
}

fn refused(name: &str, body: &str, want: &[&str]) {
    let want: Vec<String> = want.iter().map(|w| (*w).to_owned()).collect();
    assert_eq!(check(name, body), (Some(1), want), "{body}");
}

/// C1. Column 12 is the first name in `params`.
#[test]
fn c1_wrong_values_for_a_nested_part_are_refused() {
    let number =
        "must be a number or a string (quantity like \"4.7 kOhm\" or expression \"{...}\"), found";
    for (k, (params, column, code, text)) in [
        (
            "volts = [7, 2]",
            20,
            "E0006",
            format!("`volts` in element `X1` {number} an array"),
        ),
        (
            "volts = { a = 7 }",
            20,
            "E0006",
            format!("`volts` in element `X1` {number} a table"),
        ),
        (
            "volts = true",
            20,
            "E0006",
            format!("`volts` in element `X1` {number} a boolean"),
        ),
        (
            "cells = false",
            20,
            "E0006",
            format!("`cells` in element `X1` {number} a boolean"),
        ),
        (
            "flag = [true]",
            19,
            "E0006",
            format!("`flag` in element `X1` {number} an array"),
        ),
        (
            "volts = \"7 mA\"",
            20,
            "E0031",
            "`7 mA` is in `A`, but `volts` in element `X1` expects `V`".to_owned(),
        ),
        (
            "ratio = \"50 %\"",
            20,
            "E0031",
            "`50 %` is in `%`, but `ratio` in element `X1` expects `1`".to_owned(),
        ),
        (
            "volt = true",
            12,
            "E0075",
            "part `generic_inner` has no parameter `volt`".to_owned(),
        ),
    ]
    .iter()
    .enumerate()
    {
        let body = nested(params, "") + &bench("");
        let want = format!("7:{column} {code} {text}");
        refused(&format!("value_{k}"), &body, &[&want]);
    }
}

/// Everything that the engine takes and that has a meaning stays.
#[test]
fn right_values_for_a_nested_part_are_accepted() {
    for (k, params) in [
        "volts = 7",
        "volts = \"7\"",
        "volts = \"7 V\"",
        "volts = \"7000 mV\"",
        "volts = \"7k\"",
        "volts = \"{3 + 4}\"",
        "ratio = \"0.5\", cells = 2",
        "flag = true",
        "flag = false",
        "flag = 1",
        "flag = \"{1 > 0}\"",
        "mode = 2",
        "mode = \"2\"",
        "label = 5",
    ]
    .iter()
    .enumerate()
    {
        let body = nested(params, "") + &bench("");
        accepted(&format!("right_{k}"), &body);
    }
}

/// A part that is not found: only that, its parameters are not known.
#[test]
fn unknown_nested_part_is_one_error() {
    let body = nested("volts = \"7 mA\", x = true", "") + &bench("");
    let body = body.replace("generic_inner", "generic_none");
    let want = "5:8 E0073 unknown part `generic_none` used by element `X1`";
    refused("unknown_part", &body, &[want]);
}

/// The elements of a test bench are checked too.
#[test]
fn nested_part_in_a_test_is_checked() {
    let model = "[model]\nkind = \"primitive\"\nelement = \"R\"\nnodes = [\"a\", \"b\"]\n\
                 params = { r = 1 }";
    let element = |params: &str| {
        let text = format!(
            "[[tests.elements]]\nname = \"X1\"\npart = \"generic_inner\"\nnodes = [\"a\", \"b\"]\n\
             params = {{ {params} }}"
        );
        format!("{model}{}", bench(&text))
    };
    accepted("test_right", &element("volts = \"7 V\", flag = true"));
    refused(
        "test_unit",
        &element("volts = \"7 mA\""),
        &["19:20 E0031 `7 mA` is in `A`, but `volts` in element `X1` expects `V`"],
    );
    // The probe `I(X1)`: the engine has no current for it either.
    // TC-319-1: the expected value of a current is in A, not in V (SPEC 5.2, LoHuWiKa#319).
    let body = element("volts = 7")
        .replace("V(a, b)", "I(X1)")
        .replace("value = \"1 V\"\nrel_tol", "value = \"1 A\"\nrel_tol");
    refused(
        "test_probe",
        &body,
        &[
            "21:12 E0040 unknown pin or element `X1` in I() in `probe` of [[tests.expect]] entry 1 \
           of test `smoke`",
        ],
    );
    accepted("test_probe_pin", &body.replace("I(X1)", "I(a)"));
    accepted("test_probe_source", &body.replace("I(X1)", "I(v1)"));
}

/// C2: only pins and elements with `type` have a current.
#[test]
fn c2_current_of_a_nested_part_is_refused() {
    let signal = |expr: &str| {
        let more = format!(
            "[[model.elements]]\nname = \"R1\"\ntype = \"R\"\nnodes = [\"a\", \"b\"]\n\
             params = {{ r = 1 }}\n[[model.signals]]\nname = \"cur\"\nexpr = \"{expr}\""
        );
        nested("volts = 7", &more) + &bench("")
    };
    let want = "15:11 E0040 unknown pin or element `X1` in I() in `expr` in signal `cur`";
    refused("current", &signal("I(X1)"), &[want]);
    accepted("current_element", &signal("I(R1) + I(a)"));
}

fn power(nodes: &str) -> String {
    let model = "[model]\nkind = \"primitive\"\nelement = \"R\"\nnodes = [\"a\", \"b\"]\n\
                 params = { r = 1 }\n";
    let states = "[[power_states]]\ndomain = \"cpu\"\nstate = \"on\"\ncurrent_a = 0.1\n";
    format!("{model}[power]\nnodes = {nodes}\n{states}{}", bench(""))
}

/// C3.
#[test]
fn c3_power_needs_two_different_pins() {
    let want = "7:9 E0042 `nodes` in [power] needs 2 different pins, found `a` twice";
    refused("power_twice", &power("[\"a\", \"a\"]"), &[want]);
    accepted("power", &power("[\"a\", \"b\"]"));
    accepted("power_turned", &power("[\"b\", \"a\"]"));
}

/// C4: as in a model.
#[test]
fn c4_wrong_type_in_a_test_element_is_refused() {
    let body = |params: &str| {
        let model = "[model]\nkind = \"primitive\"\nelement = \"R\"\nnodes = [\"a\", \"b\"]\n\
                     params = { r = 1 }";
        let element = format!(
            "[[tests.elements]]\nname = \"C1\"\ntype = \"C\"\nnodes = [\"a\", \"b\"]\n\
             params = {{ {params} }}"
        );
        format!("{model}{}", bench(&element))
    };
    for (k, (value, found)) in [("true", "a boolean"), ("[1]", "an array")]
        .iter()
        .enumerate()
    {
        let want = format!(
            "19:16 E0006 `c` in element `C1` (`C`) must be a number or quantity, \
             found {found}"
        );
        refused(
            &format!("element_{k}"),
            &body(&format!("c = {value}")),
            &[&want],
        );
    }
    accepted("element", &body("c = \"1 uF\", ic = 0"));
}

/// Part with the features `list`: name and `requires`.
fn features(list: &[(&str, &str)]) -> String {
    let entry = |(name, requires): &(&str, &str)| {
        format!("[[features]]\nname = \"{name}\"\ndescription = \"Test.\"\nrequires = {requires}\n")
    };
    let model = "[model]\nkind = \"primitive\"\nelement = \"R\"\nnodes = [\"a\", \"b\"]\n\
                 params = { r = 1 }\n";
    list.iter().map(entry).collect::<String>() + model + &bench("")
}

/// C5: one message per cycle, none for a feature that only leads to it.
#[test]
fn c5_cycle_of_features_is_one_error() {
    let a_to_d = [
        ("a", "[\"b\"]"),
        ("b", "[\"c\"]"),
        ("c", "[\"b\"]"),
        ("d", "[\"a\"]"),
    ];
    let cycle = "E0061 feature requirements form a cycle:";
    let want = format!("12:13 {cycle} `b` -> `c` -> `b`");
    refused("cycle", &features(&a_to_d), &[&want]);
    // Two cycles that share `b`: each has its message.
    let two = [("a", "[\"b\"]"), ("b", "[\"a\", \"c\"]"), ("c", "[\"b\"]")];
    let first = format!("8:13 {cycle} `a` -> `b` -> `a`");
    let second = format!("12:13 {cycle} `b` -> `c` -> `b`");
    refused("two_cycles", &features(&two), &[&first, &second]);
    let own = [("a", "[\"a\"]"), ("b", "[\"a\"]")];
    let want = format!("4:13 {cycle} `a` -> `a`");
    refused("own", &features(&own), &[&want]);
    // Two ways to the same feature are no cycle.
    let diamond = [
        ("a", "[\"b\", \"c\"]"),
        ("b", "[\"d\"]"),
        ("c", "[\"d\"]"),
        ("d", "[]"),
    ];
    accepted("diamond", &features(&diamond));
}
