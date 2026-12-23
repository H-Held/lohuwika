// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#292: the first column of a measurement file in `[[tests.expect]]` is the axis of the
//! analysis. Files of their own instead of fixtures below `library/tests`: the C++ program of
//! `differential.rs` does not know measurement files.

mod common;

use common::{describe, run, scratch_dir};

const PART: &str = r#"# SPDX-License-Identifier: CC-BY-4.0
format_version = "0.2"

[part]
id = "generic_axis"
name = "Resistor"
version = "0.1.0"
category = "passive/resistor"
description = "Resistor with a measurement as reference."
author = "The LoHuWiKa Authors"
license = "CC-BY-4.0"
quality = "draft"

[part.source]
kind = "estimate"
title = "Test"

[[pins]]
name = "p"
role = "analog"

[[pins]]
name = "n"
role = "analog"

[model]
kind = "primitive"
element = "R"
nodes = ["p", "n"]
params = { r = "1 kOhm" }

[[tests]]
name = "reference"
ANALYSIS

[[tests.stimulus]]
name = "s1"
nodes = ["p", "n"]
source = "SOURCE"
waveform = "dc"
value = 0

[[tests.expect]]
probe = "V(p, n)"
file = "m.csv"
column = "u"
abs_tol = "1 mV"
"#;

const SWEEP: &str =
    "analysis = \"dc\"\nsweep = { stimulus = \"s1\", from = 0, to = 5, step = 0.5 }";
const TRAN: &str = "analysis = \"tran\"\nstop = \"5 s\"";

/// `check` of the part with `header` and one more column: exit code and output.
fn check(name: &str, analysis: &str, source: &str, header: &str) -> (Option<i32>, String) {
    let dir = scratch_dir(&format!("axis_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let text = PART.replace("ANALYSIS", analysis).replace("SOURCE", source);
    let file = dir.join("part.toml");
    std::fs::write(&file, text).expect("part");
    let rows = format!("# Source: test\n{header},u[V]\n0,0\n1,1\n");
    std::fs::write(dir.join("m.csv"), rows).expect("file");
    let out = run(&["check", "--deny-warnings", &file.to_string_lossy()]);
    // On Windows the tool ends its lines with `\r\n`.
    let text = describe(&out).replace("\r\n", "\n").replace('\\', "/");
    (out.status.code(), text)
}

#[test]
fn axis_of_the_analysis() {
    for (name, analysis, source, header) in [
        ("volts", SWEEP, "voltage", "v[V]"),
        ("millivolts", SWEEP, "voltage", "v[mV]"),
        ("milliamperes", SWEEP, "current", "i[mA]"),
        ("seconds", TRAN, "voltage", "time[s]"),
        ("microseconds", TRAN, "voltage", "time[us]"),
    ] {
        let (code, text) = check(name, analysis, source, header);
        assert_eq!(code, Some(0), "{header}: {text}");
    }
}

#[test]
fn another_axis_is_e0273() {
    let time = "time[s], time[ms] or time[us]";
    for (name, analysis, source, header, want) in [
        (
            "time",
            SWEEP,
            "voltage",
            "time[ms]",
            "the sweep in V, not time[ms]",
        ),
        (
            "current",
            SWEEP,
            "voltage",
            "i[A]",
            "the sweep in V, not i[A]",
        ),
        (
            "voltage",
            SWEEP,
            "current",
            "v[V]",
            "the sweep in A, not v[V]",
        ),
        ("sweep", TRAN, "voltage", "v[V]", time),
        ("name", TRAN, "voltage", "t[s]", time),
    ] {
        let (code, text) = check(name, analysis, source, header);
        assert_eq!(code, Some(1), "{header}: {text}");
        assert!(text.contains("\nerror[E0273]: measurement '"), "{text}");
        let message = format!("m.csv': the first column must be {want}\n --> ");
        assert!(text.contains(&message), "{text}");
        assert!(text.contains("/m.csv:2:1\n"), "{text}");
    }
}
