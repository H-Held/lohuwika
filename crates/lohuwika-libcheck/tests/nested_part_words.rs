// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#312: words for `enum` and `string` parameters of a nested part, and the limits of its
//! numbers. The parts are written here: the C++ program of `differential.rs` refuses the words.

mod common;

use common::{describe, run, scratch_dir};

const PART: &str = r#"format_version = "0.1"
[part]
id = "ID"
name = "ID"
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
BODY
[[tests]]
name = "smoke"
analysis = "op"
[[tests.stimulus]]
name = "v1"
nodes = ["a", "b"]
source = "voltage"
waveform = "dc"
value = "1 V"
[[tests.expect]]
probe = "V(a, b)"
value = "1 V"
rel_tol = 1e-6
"#;

const INNER: &str = r#"[[parameters]]
name = "mode"
type = "enum"
choices = ["slow", "fast", "10k", "2"]
default = "slow"
[[parameters]]
name = "label"
type = "string"
default = "x"
[[parameters]]
name = "r"
type = "real"
unit = "Ohm"
min = 1
max = "1 kOhm"
default = 10
[[parameters]]
name = "cells"
type = "integer"
unit = "1"
min = 1
default = 1
[[parameters]]
name = "flag"
type = "boolean"
default = false
[model]
kind = "primitive"
element = "R"
nodes = ["a", "b"]
params = { r = "{r * cells + 0 * flag}" }"#;

/// `params` stands in line 41. The parameter `fast` has the name of a word.
const OUTER: &str = r#"[[parameters]]
name = "fast"
type = "real"
unit = "Ohm"
default = 5
[[parameters]]
name = "r_outer"
type = "real"
unit = "Ohm"
default = 5
[model]
kind = "subcircuit"
[[model.elements]]
name = "R1"
type = "R"
nodes = ["a", "b"]
params = { r = "{fast + r_outer}" }
[[model.elements]]
name = "X1"
part = "generic_inner"
nodes = ["a", "b"]
params = { PARAMS }"#;

/// Exit code and `line:column code message` of every message about the outer part.
fn check(name: &str, params: &str) -> (Option<i32>, Vec<String>) {
    let dir = scratch_dir(&format!("nested_words_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    for (id, body) in [
        ("generic_inner", INNER.to_owned()),
        ("generic_outer", OUTER.replace("PARAMS", params)),
    ] {
        let text = PART.replace("ID", id).replace("BODY", &body);
        std::fs::write(dir.join(format!("{id}.toml")), text).expect("file");
    }
    let out = run(&["check", "--format=json", &dir.to_string_lossy()]);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().cloned().unwrap_or_default();
    let show = |d: &serde_json::Value| {
        let file = d["file"].as_str().unwrap_or_default();
        assert!(file.ends_with("/generic_outer.toml"), "{file}: {d}");
        format!(
            "{}:{} {} {}",
            d["line"],
            d["column"],
            d["code"].as_str().unwrap_or_default(),
            d["message"].as_str().unwrap_or_default()
        )
    };
    (out.status.code(), list.iter().map(show).collect())
}

fn accepted(list: &[&str], name: &str) {
    for (k, params) in list.iter().enumerate() {
        let got = check(&format!("{name}_{k}"), params);
        assert_eq!(got, (Some(0), vec![]), "{params}");
    }
}

/// Every entry: `params`, column, code and message.
fn refused(list: &[(&str, usize, &str)], name: &str) {
    for (k, (params, column, want)) in list.iter().enumerate() {
        let got = check(&format!("{name}_{k}"), params);
        let want = format!("41:{column} {want}");
        assert_eq!(got, (Some(1), vec![want]), "{params}");
    }
}

/// C1: words, in any case, also those that are quantities. Values that passed before stay.
#[test]
fn c1_words_are_accepted() {
    accepted(
        &[
            "mode = \"fast\"",
            "mode = \"FAST\"",
            "mode = \"10k\"",
            "mode = \"2\"",
            "mode = \"2.0\"",
            "mode = 2",
            "mode = \"{2}\"",
            "label = \"any word\"",
            "label = \"\"",
            "label = \"5 V\"",
            "label = \"5 volts\"",
            "label = 5",
        ],
        "word",
    );
}

/// C2.
#[test]
fn c2_unknown_words_are_refused() {
    let one_of = "E0007 `mode` in element `X1` must be one of `slow`, `fast`, `10k`, `2`, found";
    let list = [
        ("mode = \"fats\"", "`fats`"),
        ("mode = \"\"", "``"),
        ("mode = \"20k\"", "`20k`"),
        ("mode = 3", "`3`"),
        ("mode = true", "`true`"),
        ("mode = \"{r_outer}\"", "`{r_outer}`"),
    ]
    .map(|(params, found)| (params, format!("{one_of} {found}")));
    let list = list.each_ref().map(|(p, want)| (*p, 19, want.as_str()));
    refused(&list, "unknown");
}

/// C3: the limits count too.
#[test]
fn c3_constants_outside_of_the_limits_are_refused() {
    refused(
        &[
            (
                "r = 0",
                16,
                "E0033 `r` (0) of element `X1` is outside [1, 1000]",
            ),
            (
                "r = \"2 kOhm\"",
                16,
                "E0033 `r` (2000) of element `X1` is outside [1, 1000]",
            ),
            (
                "cells = 0",
                20,
                "E0033 `cells` (0) of element `X1` is outside [1, inf]",
            ),
        ],
        "outside",
    );
    accepted(&["r = 1", "r = \"1 kOhm\"", "cells = 1000000"], "inside");
}

/// The errors of quantities stay where the parameter is a number.
#[test]
fn words_for_numbers_are_refused() {
    refused(
        &[
            ("r = \"fast\"", 16, "E0032 `fast` is not a valid quantity"),
            ("flag = \"yes\"", 19, "E0032 `yes` is not a valid quantity"),
            (
                "r = \"5 volts\"",
                18,
                "E0030 unknown unit `volts` in `5 volts`",
            ),
            (
                "r = \"5 V\"",
                16,
                "E0031 `5 V` is in `V`, but `r` in element `X1` expects `Ohm`",
            ),
            (
                "r = \"1e999\"",
                16,
                "E0033 `r` in element `X1` is not a finite number",
            ),
        ],
        "number",
    );
}

/// C4: expressions of the outer part. Their value is known only in a run.
#[test]
fn c4_expressions_for_numbers_are_accepted() {
    accepted(
        &[
            "r = \"{r_outer * 2}\"",
            "r = \"{0}\"",
            "flag = \"{fast > 1}\"",
        ],
        "expression",
    );
}
