// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#308: `when_disabled = "short"` of a nested part whose `nodes` are a table.

use crate::support;

use support::{cli, unique_temp_dir, Run, Scratch};

const MANIFEST: &str = r#"format_version = "0.1"
[library]
name = "nested-short"
version = "0.1.0"
description = "Test."
license = "CC-BY-4.0"
authors = ["The LoHuWiKa Authors"]
parts = ["*.toml"]
"#;

/// Head of the part `id` with the pins `pins`.
fn head(id: &str, pins: &[&str]) -> String {
    let mut text = format!(
        "format_version = \"0.1\"\n[part]\nid = \"{id}\"\nname = \"{id}\"\nversion = \"0.1.0\"\n\
         category = \"test\"\ndescription = \"Test.\"\nauthor = \"The LoHuWiKa Authors\"\n\
         license = \"CC-BY-4.0\"\nquality = \"draft\"\n\
         [part.source]\nkind = \"estimate\"\ntitle = \"Made for a test\"\n"
    );
    for pin in pins {
        text += &format!("[[pins]]\nname = \"{pin}\"\nrole = \"analog\"\n");
    }
    text
}

/// Runs `V1 v 0 10`, `R0 v a 1k` and the part `generic_outer` from `a` to ground. Its element
/// `X1` is the part `inner` (`generic_r2` or `generic_r3`) with `nodes`. `after` stands behind the
/// name of the part.
fn run(inner: &str, nodes: &str, when_disabled: &str, after: &str) -> Run {
    let dir = unique_temp_dir("lohuwika-nested-short");
    std::fs::create_dir_all(&dir).expect("folder");
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).expect("file");
    write("library.toml", MANIFEST);
    for (id, pins, resistors) in [
        ("generic_r2", &["p", "n"][..], &[("R1", "p", "n")][..]),
        (
            "generic_r3",
            &["p", "n", "q"],
            &[("R1", "p", "n"), ("R2", "n", "q")],
        ),
    ] {
        let mut text = head(id, pins) + "[model]\nkind = \"subcircuit\"\n";
        for (name, from, to) in resistors {
            text += &format!(
                "[[model.elements]]\nname = \"{name}\"\ntype = \"R\"\nnodes = [\"{from}\", \
                 \"{to}\"]\nparams = {{ r = 1000 }}\n"
            );
        }
        write(&format!("{id}.toml"), &text);
    }
    let outer = head("generic_outer", &["a", "b"])
        + "[[features]]\nname = \"s\"\ndescription = \"Series part\"\ndefault = true\n\
           [model]\nkind = \"subcircuit\"\n[[model.elements]]\nname = \"X1\"\n"
        + &format!(
            "part = \"{inner}\"\nfeature = \"s\"\n{when_disabled}\nnodes = {nodes}\n\
             [[model.elements]]\nname = \"R9\"\ntype = \"R\"\nnodes = [\"a\", \"b\"]\n\
             params = {{ r = \"1 GOhm\" }}\n"
        );
    write("generic_outer.toml", &outer);
    let mut s = Scratch::new();
    let net = format!("t\nV1 v 0 10\nR0 v a 1k\nX1 a 0 generic_outer {after}\n.op\n.end\n");
    let path = s.write("t.cir", &net);
    let library = dir.to_string_lossy().into_owned();
    let mut r = cli(&["run", "--library", &library, &path]);
    // Messages have `/` on Windows too, `library` has not.
    let shown = library.replace('\\', "/");
    r.err = r.err.replace('\\', "/").replace(&shown, "lib");
    let _ = std::fs::remove_dir_all(&dir);
    r
}

/// `v(a)` and `i(v1)` of a run without a message.
fn op(nodes: &str, when_disabled: &str, after: &str) -> (f64, f64) {
    let r = run("generic_r2", nodes, when_disabled, after);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{nodes}");
    let value = |name: &str| {
        let mut rows = r.out.lines().map(|l| l.split(',').collect::<Vec<_>>());
        let row = rows.find(|c| c[0] == name).expect("row");
        row[1].parse().expect("number")
    };
    (value("v(a)"), value("i(v1)"))
}

const SHORT: &str = "when_disabled = \"short\"";
/// List, table in pin order, table in the other order, a table with the pins crossed.
const FORMS: [&str; 4] = [
    r#"["a", "b"]"#,
    r#"{ p = "a", n = "b" }"#,
    r#"{ n = "b", p = "a" }"#,
    r#"{ p = "b", n = "a" }"#,
];

/// C1: 10 V over `R0` alone, the same in every form.
#[test]
fn c1_named_nodes_are_shorted_as_a_list() {
    for nodes in FORMS {
        let (v, i) = op(nodes, SHORT, "-s");
        assert_eq!(v, 0.0, "{nodes}");
        assert!((i + 10e-3).abs() < 1e-9, "{nodes}: {i} A");
    }
}

/// With the feature on, the part is there; `open` and no key leave the nodes apart.
#[test]
fn part_that_is_on_or_open_is_not_shorted() {
    for nodes in FORMS {
        let (v, _) = op(nodes, SHORT, "+s");
        assert!((v - 5.0).abs() < 1e-4, "{nodes}: {v} V");
        for open in ["", "when_disabled = \"open\""] {
            let (v, _) = op(nodes, open, "-s");
            assert!((v - 10.0).abs() < 1e-4, "{nodes}: {v} V");
        }
    }
}

/// C2: a part with 3 pins cannot be a short, in both forms, with the feature on or off.
#[test]
fn c2_part_with_three_pins_is_e0042() {
    for nodes in [r#"["a", "b", "b"]"#, r#"{ p = "a", n = "b", q = "b" }"#] {
        for after in ["-s", "+s"] {
            let r = run("generic_r3", nodes, SHORT, after);
            assert_eq!((r.code, r.out.as_str()), (1, ""), "{nodes}");
            let want = "error[E0042]: element `X1` uses when_disabled = \"short\" but has 3 nodes";
            let first = r.err.lines().next().unwrap_or_default();
            assert_eq!(
                first,
                format!("lib/generic_outer.toml:31:9: {want}"),
                "{}",
                r.err
            );
        }
        // Without the short it is a valid part.
        let r = run("generic_r3", nodes, "", "-s");
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{nodes}");
    }
}
