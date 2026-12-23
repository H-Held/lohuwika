// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#308: `when_disabled = "short"` needs 2 nodes, also when `nodes` is a table.

mod common;

use common::{describe, library_dir, run, scratch_dir};

/// The valid fixture `features_requires` with one more element, checked next to a resistor and a
/// transistor of the library: exit code, and `line:column code message` of every message. Line 1
/// is the first line of the element.
fn check(name: &str, element: &str) -> (Option<i32>, Vec<String>) {
    let source = library_dir().join("tests/valid/features_requires.toml");
    let text = std::fs::read_to_string(source).expect("fixture");
    let dir = scratch_dir(&format!("nested_short_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    for part in ["generic_resistor.toml", "generic_npn.toml"] {
        let from = library_dir().join("parts").join(part);
        std::fs::copy(from, dir.join(part)).expect("part");
    }
    let at = text.find("[[tests]]").expect("tests");
    let before = text[..at].lines().count() as u64;
    let file = dir.join("part.toml");
    let element = format!("[[model.elements]]\nname = \"X1\"\n{element}\n\n");
    std::fs::write(&file, format!("{}{element}{}", &text[..at], &text[at..])).expect("file");
    let out = run(&["check", "--format=json", &dir.to_string_lossy()]);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().cloned().unwrap_or_default();
    let show = |d: &serde_json::Value| {
        format!(
            "{}:{} {} {}",
            d["line"]
                .as_u64()
                .unwrap_or_default()
                .saturating_sub(before),
            d["column"],
            d["code"].as_str().unwrap_or_default(),
            d["message"].as_str().unwrap_or_default()
        )
    };
    (out.status.code(), list.iter().map(show).collect())
}

#[test]
fn short_with_another_number_of_nodes_is_refused() {
    let short = |n: usize| format!("uses when_disabled = \"short\" but has {n} nodes");
    for (k, (nodes, n)) in [
        (r#"["n1", "p", "n"]"#, 3),
        (r#"{ c = "n1", b = "p", e = "n" }"#, 3),
        (r#"{ e = "n", c = "n1", b = "p" }"#, 3),
    ]
    .iter()
    .enumerate()
    {
        let element = format!("part = \"generic_npn\"\nfeature = \"esr\"\nnodes = {nodes}");
        // Line 5 is `nodes`, column 9 its value.
        let want = format!("5:9 E0042 element `X1` {}", short(*n));
        let bad = format!("{element}\nwhen_disabled = \"short\"");
        let got = check(&format!("bad_{k}"), &bad);
        assert_eq!(got, (Some(1), vec![want]), "{nodes}");
        for (m, good) in ["", "when_disabled = \"open\""].iter().enumerate() {
            let got = check(&format!("open_{k}_{m}"), &format!("{element}\n{good}"));
            assert_eq!(got, (Some(0), vec![]), "{nodes} {good}");
        }
    }
    // One of two pins: the short is refused, and the pin is still named.
    let one = "part = \"generic_resistor\"\nfeature = \"esr\"\nnodes = { p = \"n1\" }";
    let open = "5:9 E0042 pin `n` of part `generic_resistor` is not connected by element `X1`";
    let got = check("one", &format!("{one}\nwhen_disabled = \"short\""));
    let first = format!("5:9 E0042 element `X1` {}", short(1));
    assert_eq!(got, (Some(1), vec![first, open.to_owned()]));
    // A primitive has no table: only that is reported.
    let r = "type = \"R\"\nparams = { r = 1 }\nfeature = \"esr\"\nwhen_disabled = \"short\"";
    let got = check("primitive", &format!("{r}\nnodes = {{ a = \"p\" }}"));
    let want = "7:9 E0006 `nodes` of element `X1` (`R`) must be an array, found a table";
    assert_eq!(got, (Some(1), vec![want.to_owned()]));
}

#[test]
fn short_with_two_nodes_is_accepted() {
    for (k, nodes) in [
        r#"["n1", "n"]"#,
        r#"{ p = "n1", n = "n" }"#,
        r#"{ n = "n", p = "n1" }"#,
    ]
    .iter()
    .enumerate()
    {
        let part = "part = \"generic_resistor\"\nfeature = \"esr\"\nwhen_disabled = \"short\"";
        let got = check(&format!("good_{k}"), &format!("{part}\nnodes = {nodes}"));
        assert_eq!(got, (Some(0), vec![]), "{nodes}");
    }
}
