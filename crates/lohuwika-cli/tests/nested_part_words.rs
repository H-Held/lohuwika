// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#312: a run with words for `enum` and `string` parameters of a nested part.

use crate::support;

use support::{cli, unique_temp_dir, Run, Scratch};

const MANIFEST: &str = r#"format_version = "0.1"
[library]
name = "nested-words"
version = "0.1.0"
description = "Test."
license = "CC-BY-4.0"
authors = ["The LoHuWiKa Authors"]
parts = ["*.toml"]
"#;

const INNER: &str = r#"[[parameters]]
name = "mode"
type = "enum"
choices = ["slow", "fast", "10k"]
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
[model]
kind = "primitive"
element = "R"
nodes = ["a", "b"]
params = { r = "{r}" }
"#;

/// The parameter `fast` has the name of a word.
const OUTER: &str = r#"[[parameters]]
name = "fast"
type = "real"
unit = "Ohm"
default = 7
[model]
kind = "subcircuit"
[[model.elements]]
name = "X1"
part = "generic_inner"
nodes = ["a", "b"]
"#;

/// Runs 1 A through `card`, a part of a library where `generic_outer` has a `generic_inner` with
/// `params`.
fn run(params: &str, card: &str) -> Run {
    let dir = unique_temp_dir("lohuwika-nested-words");
    std::fs::create_dir_all(&dir).expect("folder");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).expect("file");
    write("library.toml", MANIFEST);
    let outer = format!("{OUTER}params = {{ {params} }}\n");
    for (id, body) in [("generic_inner", INNER), ("generic_outer", &outer)] {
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
    let path = s.write("t.cir", &format!("t\nI1 0 a 1\nX1 a 0 {card}\n.op\n.end\n"));
    let library = dir.to_string_lossy().into_owned();
    let mut r = cli(&["run", "--library", &library, &path]);
    // Messages have `/` on Windows too, `library` and `path` have not.
    let slashes = |text: &str| text.replace('\\', "/");
    r.err = slashes(&r.err)
        .replace(&slashes(&library), "lib")
        .replace(&slashes(&path), "t.cir");
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// C1 and C4: the nested part gives what the same part gives on an `X` line.
#[test]
fn c1_c4_nested_part_equals_the_part_on_a_line() {
    for (params, line, ohms) in [
        ("mode = \"fast\"", "mode=fast", 10.0),
        ("mode = \"FAST\", r = 20", "mode=FAST r=20", 20.0),
        ("mode = \"10k\"", "mode=10k", 10.0),
        ("label = \"word\"", "label=word", 10.0),
        (
            "mode = \"fast\", r = \"{fast * 2}\"",
            "mode=fast r=14",
            14.0,
        ),
    ] {
        let nested = run(params, "generic_outer");
        assert_eq!((nested.code, nested.err.as_str()), (0, ""), "{params}");
        let alone = run("", &format!("generic_inner {line}"));
        assert_eq!((alone.code, alone.err.as_str()), (0, ""), "{line}");
        assert_eq!(nested.out, alone.out, "{params}");
        let row = nested.out.lines().find(|l| l.starts_with("v(a),"));
        let value = row.and_then(|l| l.split(',').nth(1)).expect("v(a)");
        let volts: f64 = value.parse().expect("number");
        assert!((volts - ohms).abs() < 1e-6, "{params}: {volts} V");
    }
}

/// C2 and C3: the run names the place in the part file, an `X` line has its own message.
#[test]
fn c2_c3_wrong_values_stop_the_run() {
    let first = |r: &Run| r.err.lines().next().unwrap_or_default().to_owned();
    // 19 lines of the head, 12 of the part. The message column is that of the value.
    for (params, column, want) in [
        (
            "mode = \"fats\"",
            19,
            "error[E0007]: `mode` in element `X1` must be one of `slow`, `fast`, `10k`, found `fats`",
        ),
        (
            "r = \"2 kOhm\"",
            16,
            "error[E0033]: `r` (2000) of element `X1` is outside [1, 1000]",
        ),
    ] {
        let r = run(params, "generic_outer");
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{params}");
        assert_eq!(first(&r), format!("lib/generic_outer.toml:31:{column}: {want}"));
    }
    let r = run("", "generic_inner mode=fats");
    let want = "t.cir:3:1: error[E0210]: parameter 'mode' of part 'generic_inner': invalid value \
                'fats': expected one of slow, fast, 10k";
    assert_eq!((r.code, first(&r)), (1, want.to_owned()));
    // The value of an expression is known only in the run.
    let r = run("r = \"{fast * 1000}\"", "generic_outer");
    let want = "error[E0202]: parameter 'r' = 7000 outside [1, 1000]";
    assert!(r.code == 1 && first(&r).ends_with(want), "{}", r.err);
}
