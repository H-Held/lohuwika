// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#309: a run with `params` of a nested part: right values count, wrong ones stop it.

use crate::support;

use support::{cli, unique_temp_dir, Run, Scratch};

const MANIFEST: &str = r#"format_version = "0.1"
[library]
name = "nested-values"
version = "0.1.0"
description = "Test."
license = "CC-BY-4.0"
authors = ["The LoHuWiKa Authors"]
parts = ["*.toml"]
"#;

/// Voltage source: `volts`, twice as much with `double`.
const SOURCE: &str = r#"[[parameters]]
name = "volts"
type = "real"
unit = "V"
default = "5 V"
[[parameters]]
name = "double"
type = "boolean"
default = false
[model]
kind = "subcircuit"
[[model.elements]]
name = "V1"
type = "V"
nodes = ["a", "b"]
params = { dc = "{volts * (1 + double)}" }
"#;

/// Runs `R0` at the part `generic_outer`, whose element `X1` is the source with `params`.
fn run(params: &str) -> Run {
    let dir = unique_temp_dir("lohuwika-nested-values");
    std::fs::create_dir_all(&dir).expect("folder");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).expect("file");
    write("library.toml", MANIFEST);
    let outer = format!(
        "[model]\nkind = \"subcircuit\"\n[[model.elements]]\nname = \"X1\"\n\
         part = \"generic_v\"\nnodes = [\"a\", \"b\"]\nparams = {{ {params} }}\n"
    );
    for (id, body) in [("generic_v", SOURCE), ("generic_outer", &outer)] {
        let head = format!(
            "format_version = \"0.1\"\n[part]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"0.1.0\"\n\
             category = \"test\"\ndescription = \"Test.\"\nauthor = \"The LoHuWiKa Authors\"\n\
             license = \"CC-BY-4.0\"\nquality = \"draft\"\n\
             [part.source]\nkind = \"estimate\"\ntitle = \"Made for a test\"\n\
             [[pins]]\nname = \"a\"\nrole = \"analog\"\n[[pins]]\nname = \"b\"\nrole = \"analog\"\n"
        );
        write(&format!("{id}.toml"), &(head + body));
    }
    let mut s = Scratch::new();
    let path = s.write("t.cir", "t\nX1 a 0 generic_outer\nR0 a 0 1k\n.op\n.end\n");
    let library = dir.to_string_lossy().into_owned();
    let mut r = cli(&["run", "--library", &library, &path]);
    // Messages have `/` on Windows too, `library` has not.
    let shown = library.replace('\\', "/");
    r.err = r.err.replace('\\', "/").replace(&shown, "lib");
    let _ = std::fs::remove_dir_all(&dir);
    r
}

#[test]
fn right_values_reach_the_nested_part() {
    for (params, want) in [
        ("volts = 7", 7.0),
        ("volts = \"7000 mV\"", 7.0),
        ("volts = \"{3 + 4}\"", 7.0),
        ("double = true", 10.0),
        ("volts = 7, double = 1", 14.0),
        ("volts = 7, double = false", 7.0),
    ] {
        let r = run(params);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{params}");
        let row = r.out.lines().find(|l| l.starts_with("v(a),"));
        let value = row.and_then(|l| l.split(',').nth(1)).expect("v(a)");
        let value: f64 = value.parse().expect("number");
        assert!((value - want).abs() < 1e-9, "{params}: {value} V");
    }
}

#[test]
fn wrong_values_stop_the_run() {
    let no_value = "error[E0006]: `volts` in element `X1` must be a number or a string (quantity \
                    like \"4.7 kOhm\" or expression \"{...}\"), found";
    for (params, want) in [
        ("volts = [7, 2]", format!("{no_value} an array")),
        ("volts = { a = 7 }", format!("{no_value} a table")),
        ("volts = true", format!("{no_value} a boolean")),
        (
            "volts = \"7 mA\"",
            "error[E0031]: `7 mA` is in `A`, but `volts` in element `X1` expects `V`".to_owned(),
        ),
    ] {
        let r = run(params);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{params}");
        // Line 7 behind the 19 lines of the head.
        let first = r.err.lines().next().unwrap_or_default();
        assert_eq!(first, format!("lib/generic_outer.toml:26:20: {want}"));
    }
}
