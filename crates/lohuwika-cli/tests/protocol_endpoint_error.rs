// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#043: protocol draft code `P0014` for endpoint errors and the engine rule
//! for `advance` to now (`docs/protocol/DRAFT.md`, sections 8, 9.3, 9.13, 10,
//! 11.6, 11.7).
//!
//! This test holds a small reference check of a `P0014` `bye`, written from the draft
//! text and independent of the engine code (`lohuwika-cosim`), and checks that the error
//! table, the rule texts and the examples agree with it.

use crate::support;

use serde_json::Value;

const DRAFT: &str = "docs/protocol/DRAFT.md";
const P0014: &str = "endpoint error: <endpoint code>: <message>";
const TEXT_FAULT: &str =
    "invalid value for 'text' in 'bye': must match 'endpoint error: <endpoint code>: <message>'";
const ENGINE_FAULT: &str = "invalid value for 'code' in 'bye': P0014 is sent only by the endpoint";

fn draft() -> String {
    support::repo_doc(DRAFT).0
}

/// Text with every run of whitespace folded to one space.
fn fold(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text from `heading` to the next heading of any level.
fn section<'a>(draft: &'a str, heading: &str) -> &'a str {
    let start = draft
        .find(heading)
        .unwrap_or_else(|| panic!("no section {heading}"));
    let end = draft[start + heading.len()..]
        .find("\n#")
        .map_or(draft.len(), |e| start + heading.len() + e);
    &draft[start..end]
}

/// Reference check of a `bye` `reason` `"error"` with `code` `"P0014"` (DRAFT 9.13):
/// `None` when valid, else `(code, text)` of the receiver's `bye`.
fn check_p0014(bye: &Value, from_endpoint: bool) -> Option<(String, String)> {
    let Some(text) = bye.get("text") else {
        return Some((
            "P0004".into(),
            "malformed frame: missing field 'text' in 'bye'".into(),
        ));
    };
    if !from_endpoint {
        return Some(("P0010".into(), ENGINE_FAULT.into()));
    }
    let ok = text
        .as_str()
        .and_then(|t| t.strip_prefix("endpoint error: "))
        .and_then(|rest| rest.split_once(": "))
        .is_some_and(|(code, msg)| {
            !code.is_empty()
                && !code.contains(':')
                && !code.contains(char::is_whitespace)
                && !msg.is_empty()
        })
        && text.as_str().map_or(0, str::len) <= 1024;
    (!ok).then(|| ("P0010".into(), TEXT_FAULT.into()))
}

/// `(direction, message)` of the JSON lines in the `text` blocks of `s`.
fn wire(s: &str) -> Vec<(char, Value)> {
    s.lines()
        .filter_map(|l| {
            let dir = l.chars().next()?;
            let rest = l.strip_prefix("> ").or_else(|| l.strip_prefix("< "))?;
            Some((dir, serde_json::from_str(rest).expect("example JSON")))
        })
        .collect()
}

/// Rows `| `Pnnnn` | ...` of the section 10 error table.
fn error_codes(draft: &str) -> Vec<String> {
    section(draft, "## 10. Errors")
        .lines()
        .filter_map(|l| l.strip_prefix("| `P"))
        .map(|l| format!("P{}", &l[..4]))
        .collect()
}

/// Every disagreement between the draft text and the rules of LoHuWiKa#043.
fn doc_problems(draft: &str) -> Vec<String> {
    let mut p = Vec::new();
    // C1: error table, state section and `bye` section name P0014 with its text.
    if !draft.contains(&format!("| `P0014` | `{P0014}` | endpoint")) {
        p.push("error table has no row P0014".to_owned());
    }
    for (name, heading) in [("state", "## 8. States"), ("bye", "### 9.13 `bye`")] {
        let s = fold(section(draft, heading));
        if !(s.contains("`P0014`") && s.contains(&format!("`{P0014}`"))) {
            p.push(format!("{name} section lacks P0014 with its text"));
        }
    }
    if !fold(section(draft, "## 10. Errors")).contains("Protocol codes `P0001` to `P0014`.") {
        p.push("section 10 range does not end at P0014".to_owned());
    }
    // C2: codes unique and without gaps.
    let codes = error_codes(draft);
    let want: Vec<String> = (1..=codes.len()).map(|n| format!("P{n:04}")).collect();
    if codes != want {
        p.push(format!("error codes are {codes:?}"));
    }
    // C3: engine rule in 9.3 and example 11.6.
    let rule = "The engine never sends `advance` with `until` equal to `t_acc`; to wait \
                without time passing it sends nothing.";
    if !fold(section(draft, "### 9.3 `advance`")).contains(rule) {
        p.push("9.3 lacks the engine rule".to_owned());
    }
    let ex = section(draft, "### 11.6 `advance` to now");
    let t_acc: u64 = fold(ex)
        .split("`t_acc` = ")
        .nth(1)
        .and_then(|r| r.split(['.', ' ']).next())
        .and_then(|n| n.parse().ok())
        .expect("11.6 t_acc");
    match wire(ex).as_slice() {
        [('>', adv), ('<', bye)]
            if adv["type"] == "advance"
                && adv["until"] == t_acc
                && bye["code"] == "P0010"
                && bye["text"]
                    == format!(
                        "invalid value for 'until' in 'advance': must be greater than {t_acc}"
                    ) => {}
        other => p.push(format!("11.6 is not advance to now with P0010: {other:?}")),
    }
    // C4, C5: examples 11.7 agree with the reference check.
    let ex = wire(section(draft, "### 11.7 Endpoint error"));
    let byes: Vec<&Value> = ex
        .iter()
        .filter(|(d, v)| *d == '<' && v["code"] == "P0014")
        .map(|(_, v)| v)
        .collect();
    let valid = byes
        .iter()
        .filter(|b| check_p0014(b, true).is_none())
        .count();
    if valid != 1 {
        p.push(format!("11.7 has {valid} valid P0014 bye, want 1"));
    }
    let answers: Vec<_> = ex
        .windows(2)
        .filter(|w| w[0].0 == '<' && w[0].1["code"] == "P0014" && w[1].0 == '>')
        .map(|w| {
            (
                check_p0014(&w[0].1, true),
                w[1].1["code"].as_str().unwrap_or_default().to_owned(),
                w[1].1["text"].as_str().unwrap_or_default().to_owned(),
            )
        })
        .collect();
    match answers.as_slice() {
        [(Some((c, t)), code, text)] if c == "P0010" && c == code && t == text => {}
        other => p.push(format!("11.7 faulty bye answer is {other:?}")),
    }
    // Both fault texts are in the 9.13 table.
    let bye = section(draft, "### 9.13 `bye`");
    for t in [ENGINE_FAULT, TEXT_FAULT] {
        if !bye.contains(&format!("| `P0010` | `{t}` |")) {
            p.push(format!("9.13 lacks fault text '{t}'"));
        }
    }
    if !section(draft, "## 13. Draft changes").contains("| 2026-12-14 | LoHuWiKa#043 |") {
        p.push("change list has no LoHuWiKa#043 row".to_owned());
    }
    p
}

/// C1 to C5: rules, table and examples agree.
#[test]
fn c1_to_c5_draft_states_p0014_and_the_advance_rule() {
    assert_eq!(doc_problems(&draft()), Vec::<String>::new());
}

/// C1 to C5 negative: each check finds its fault.
#[test]
fn c1_to_c5_draft_checks_find_faults() {
    let d = draft();
    let row = d
        .lines()
        .find(|l| l.starts_with("| `P0014` |"))
        .expect("row P0014")
        .to_owned();
    // C2: a second code with the same number.
    let twice = d.replace(&row, &format!("{row}\n{row}"));
    assert_eq!(
        doc_problems(&twice),
        [format!(
            "error codes are {:?}",
            (1..=14)
                .map(|n| format!("P{n:04}"))
                .chain(["P0014".to_owned()])
                .collect::<Vec<_>>()
        )]
    );
    let no_row = d.replace(&format!("{row}\n"), "");
    assert_eq!(doc_problems(&no_row), ["error table has no row P0014"]);
    let no_rule = d.replace(
        "The engine never sends `advance`",
        "The engine may send `advance`",
    );
    assert_eq!(doc_problems(&no_rule), ["9.3 lacks the engine rule"]);
    // C5: the faulty example made valid has no rejected bye left.
    let fixed = d.replace(
        r#""text":"endpoint error: EMU012"}"#,
        r#""text":"endpoint error: EMU012: x"}"#,
    );
    let got = doc_problems(&fixed);
    assert_eq!(got.len(), 2, "{got:?}");
    assert_eq!(got[0], "11.7 has 2 valid P0014 bye, want 1");
    assert!(
        got[1].starts_with("11.7 faulty bye answer is [(None,"),
        "{got:?}"
    );
    // C3: advance to a later time is no `advance` to now.
    let later = d.replace(
        r#"{"type":"advance","until":250000000}"#,
        r#"{"type":"advance","until":250000001}"#,
    );
    assert_eq!(doc_problems(&later).len(), 1);
}

/// C4, C5: the reference check of a `P0014` `bye`.
#[test]
fn c4_c5_reference_check_of_p0014() {
    let bye = |text: &str| -> Value {
        serde_json::json!({"type":"bye","reason":"error","code":"P0014","text":text})
    };
    let valid = bye("endpoint error: EMU012: ADC channel 0 has no mapped node");
    assert_eq!(check_p0014(&valid, true), None);
    assert_eq!(
        check_p0014(&valid, false),
        Some(("P0010".into(), ENGINE_FAULT.into()))
    );
    for t in [
        "endpoint error: EMU012",
        "endpoint error: EMU012: ",
        "endpoint error: : ADC channel 0",
        "endpoint error: EMU 012: ADC channel 0",
        "endpoint error: EMU:012: ADC channel 0",
        "EMU012: ADC channel 0 has no mapped node",
        "",
    ] {
        assert_eq!(
            check_p0014(&bye(t), true),
            Some(("P0010".into(), TEXT_FAULT.into())),
            "{t:?}"
        );
    }
    let long = format!("endpoint error: EMU012: {}", "x".repeat(1001));
    assert_eq!(long.len(), 1025);
    assert_eq!(
        check_p0014(&bye(&long), true),
        Some(("P0010".into(), TEXT_FAULT.into()))
    );
    assert_eq!(check_p0014(&bye(&long[..1024]), true), None);
    let missing = serde_json::json!({"type":"bye","reason":"error","code":"P0014"});
    assert_eq!(
        check_p0014(&missing, true),
        Some((
            "P0004".into(),
            "malformed frame: missing field 'text' in 'bye'".into()
        ))
    );
}

/// C6, C7: links of the draft resolve; a broken link to `#p0014` is found.
#[test]
fn c6_c7_links() {
    let (d, base) = support::repo_doc(DRAFT);
    let docs = [("DRAFT.md", d.as_str())];
    assert_eq!(support::broken_links(&d, &base), Vec::<String>::new());
    assert_eq!(support::broken_anchors(&d, &docs), Vec::<String>::new());
    for a in ["#116-advance-to-now", "#117-endpoint-error", "#913-bye"] {
        assert!(d.contains(&format!("]({a})")), "{a}");
    }
    let bad = d.replace(
        "examples [11.7](#117-endpoint-error)",
        "examples [11.7](#p0014)",
    );
    assert_ne!(bad, d);
    assert_eq!(support::broken_anchors(&bad, &docs), ["#p0014"]);
}
