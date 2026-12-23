// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#295: keys that are always an expression have no braces (SPEC section 5.1), because the
//! engine does not take them there. Copies of the valid fixtures instead of new fixtures: the C++
//! program of `differential.rs` accepts the braces.

mod common;

use common::{describe, library_dir, run, scratch_dir};

/// Checks the valid fixture `name` with `from` replaced by `to`: exit code, and `line:column code
/// message` of every message.
fn check(test: &str, name: &str, from: &str, to: &str) -> (Option<i32>, Vec<String>) {
    let path = library_dir().join(format!("tests/valid/{name}.toml"));
    let text = std::fs::read_to_string(path).expect("fixture");
    assert_eq!(text.matches(from).count(), 1, "{from}");
    let dir = scratch_dir(&format!("braces_{test}"));
    std::fs::create_dir_all(dir.join("data")).expect("folder");
    let curve = library_dir().join("tests/valid/data/iv.csv");
    std::fs::copy(curve, dir.join("data/iv.csv")).expect("curve");
    let file = dir.join("part.toml");
    std::fs::write(&file, text.replacen(from, to, 1)).expect("file");
    let out = run(&["check", "--format=json", &file.to_string_lossy()]);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().cloned().unwrap_or_default();
    let show = |d: &serde_json::Value| {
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

/// Line of `text` in the valid fixture `name`.
fn line(name: &str, text: &str) -> usize {
    let path = library_dir().join(format!("tests/valid/{name}.toml"));
    let file = std::fs::read_to_string(path).expect("fixture");
    1 + file.lines().position(|l| l == text).expect(text)
}

#[test]
fn braces_around_an_expression_are_refused() {
    for (k, (fixture, key, value, place)) in [
        (
            "behavioral_outputs",
            "expr",
            "V(p, n) / 1meg + I(vout) * 0",
            "output `iout`",
        ),
        ("load_modes", "input", "V(p, n)", "branch `table`"),
        ("load_modes", "expr", "1e-3 * V(p, n)^2", "branch `law`"),
        (
            "subcircuit_all_element_types",
            "expr",
            "I(V1) * 2 + V(g, n) / 1k",
            "element `B1` (`B`)",
        ),
        (
            "state_machine_full",
            "guard",
            "V(vdd, gnd) > 2",
            "[[model.state_machine.transitions]] entry 1",
        ),
        (
            "state_machine_full",
            "when",
            "time_in_state > 0",
            "[[model.state_machine.transitions]] entry 3",
        ),
        ("state_machine_full", "expr", "count >= 3", "output `ready`"),
    ]
    .iter()
    .enumerate()
    {
        let good = format!("{key} = \"{value}\"");
        let bad = format!("{key} = \" {{{value}}}\"");
        // The column of the brace: key, ` = `, quote and one space come before it.
        let place = format!(
            "{}:{} E0080 `{key}` in {place} must be an expression without braces",
            line(fixture, &good),
            key.len() + 6
        );
        let got = check(&format!("bad_{k}"), fixture, &good, &bad);
        assert_eq!(got, (Some(1), vec![place]), "{bad}");
        let got = check(&format!("good_{k}"), fixture, &good, &good);
        assert_eq!(got, (Some(0), vec![]), "{good}");
    }
}

/// Keys that also take a number keep their braces, and `[[limits]]`, where the engine takes both.
#[test]
fn braces_stay_where_the_engine_takes_them() {
    for (k, (fixture, from, to)) in [
        ("limits", "max = \"5 V\"", "max = \"{resistance / 200}\""),
        ("limits", "when = \"V(p) > 1\"", "when = \"{V(p) > 1}\""),
        (
            "load_modes",
            "value = \"{p_load}\"",
            "value = \" {p_load} \"",
        ),
        (
            "part_minimal",
            "params = { r = \"{resistance}\" }",
            "params = { r = \"{resistance * 2}\" }",
        ),
    ]
    .iter()
    .enumerate()
    {
        let got = check(&format!("keep_{k}"), fixture, from, to);
        assert_eq!(got, (Some(0), vec![]), "{to}");
    }
    let limit = "effect = \"damage\"\nvalue = \"V(p, n)\"";
    let got = check(
        "keep_value",
        "limits",
        limit,
        &limit.replace("V(p, n)", "{V(p, n)}"),
    );
    assert_eq!(got, (Some(0), vec![]));
}
