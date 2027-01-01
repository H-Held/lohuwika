// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#243: capabilities `dac` and `touch` and message `analog` of the protocol draft
//! (`docs/protocol/DRAFT.md`, sections 5, 6 and 9.15) and their conformance vectors. A small
//! reference checker, written from the draft text and independent of `lohuwika-cosim`, runs
//! every vector.

use crate::support;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::Value;
use support::ROOT;

const FILES: [&str; 2] = ["analog.jsonl", "touch.jsonl"];

fn vectors(name: &str) -> String {
    let path = Path::new(ROOT).join("docs/protocol/conformance").join(name);
    fs::read_to_string(path).expect("vector file")
}

/// Field name and its type check.
type Field<'a> = (&'a str, fn(&Value) -> bool);
type Checked = Result<(), (&'static str, String)>;

fn malformed(detail: String) -> Checked {
    Err(("P0004", format!("malformed frame: {detail}")))
}

fn invalid(field: &str, ty: &str, reason: &str) -> Checked {
    let text = format!("invalid value for '{field}' in '{ty}': {reason}");
    Err(("P0010", text))
}

/// One received message, checked in the order of DRAFT 9.15: state, capability, fields, pin,
/// time.
fn check(v: &Value) -> Checked {
    let m = v["message"].as_object().expect("message map");
    let ty = m["type"].as_str().expect("type");
    let to_engine = v["receiver"] == "engine";
    let state = v["state"].as_str().expect("state");
    if state != if to_engine { "running" } else { "idle" } {
        let text = format!("unexpected message '{ty}' in state '{state}'");
        return Err(("P0008", text));
    }
    let agreed = v["agreed"].as_array().expect("agreed");
    if ty == "analog" && !agreed.contains(&Value::from("dac")) {
        let text = "message 'analog' needs capability 'dac', which was not agreed";
        return Err(("P0009", text.to_owned()));
    }
    // `volts` belongs to an output that is on.
    let on = m.get("on") != Some(&Value::Bool(false));
    let mut fields: Vec<Field<'_>> = vec![("t", Value::is_u64), ("pin", Value::is_string)];
    match ty {
        "analog" if on => {
            fields.extend([
                ("on", Value::is_boolean as _),
                ("volts", Value::is_number as _),
            ]);
        }
        "analog" => fields.push(("on", Value::is_boolean)),
        "edge" => fields.push(("level", Value::is_u64)),
        other => panic!("no rules for '{other}'"),
    }
    for k in m.keys().filter(|k| *k != "type") {
        if !fields.iter().any(|(f, _)| f == k) {
            return malformed(format!("unknown field '{k}' in '{ty}'"));
        }
    }
    for (f, _) in &fields {
        if !m.contains_key(*f) {
            return malformed(format!("missing field '{f}' in '{ty}'"));
        }
    }
    for (f, is_type) in &fields {
        if !is_type(&m[*f]) {
            return malformed(format!("field '{f}' in '{ty}' has wrong type"));
        }
    }
    if ty == "edge" && m["level"].as_u64() > Some(1) {
        return invalid("level", ty, "must be 0 or 1");
    }
    // Section 6: modes on which the sender may use this message.
    let modes: &[&str] = match (ty, to_engine) {
        ("analog", true) => &["dac"],
        ("edge", true) => &["out"],
        ("edge", false) => &["in", "touch"],
        _ => &[],
    };
    let pin = m["pin"].as_str().expect("pin");
    match v["pins"][pin].as_str() {
        None => {
            let text = format!("unknown pin '{pin}' for target 'scripted'");
            return Err(("P0002", text));
        }
        Some(mode) if !modes.contains(&mode) => {
            return invalid("pin", ty, &format!("pin '{pin}' is mapped as '{mode}'"));
        }
        Some(_) => {}
    }
    let (t, t_acc) = (m["t"].as_u64(), v["t_acc"].as_u64());
    let (t, t_acc) = (t.expect("t"), t_acc.expect("t_acc"));
    let until = v["until"].as_u64().expect("until");
    if t < t_acc {
        let text = format!("time {t} ps is before the start of the granted horizon {t_acc} ps");
        return Err(("P0003", text));
    }
    if to_engine && t > until {
        let text = format!("time {t} ps is after the end of the granted horizon {until} ps");
        return Err(("P0007", text));
    }
    Ok(())
}

/// Names of the failing cases.
fn failing(text: &str) -> Vec<String> {
    let names = |v: &Value| -> BTreeSet<String> {
        let list = v.as_array().expect("names").iter();
        list.map(|n| n.as_str().expect("name").to_owned()).collect()
    };
    let mut seen = BTreeSet::new();
    let mut fails = Vec::new();
    for line in text.lines() {
        let v: Value = serde_json::from_str(line).expect("JSON");
        let case = v["case"].as_str().expect("case").to_owned();
        assert!(seen.insert(case.clone()), "case {case} twice");
        let ok = if v["kind"] == "handshake" {
            &names(&v["engine"]) & &names(&v["endpoint"]) == names(&v["agreed"])
        } else {
            match check(&v) {
                Ok(()) => v["expect"] == "accept",
                Err((code, text)) => v["expect"] == serde_json::json!({"code": code, "text": text}),
            }
        };
        if !ok {
            fails.push(case);
        }
    }
    fails
}

#[test]
fn c9_analog_and_touch_vectors_pass() {
    for name in FILES {
        assert_eq!(failing(&vectors(name)), Vec::<String>::new(), "{name}");
    }
}

#[test]
fn c11_wrong_field_name_and_changed_expectation() {
    for (name, field) in [("analog.jsonl", "'volt'"), ("touch.jsonl", "'touched'")] {
        let text = vectors(name);
        let line = text
            .lines()
            .find(|l| l.contains("\"case\":\"wrong_field_name\""))
            .expect("case");
        let v: Value = serde_json::from_str(line).expect("JSON");
        assert_eq!(v["expect"]["code"], "P0004");
        let why = v["expect"]["text"].as_str().expect("text");
        assert!(why.starts_with(&format!("malformed frame: unknown field {field}")));
        let broken = text.replace(line, &line.replace("P0004", "P0010"));
        assert_eq!(failing(&broken), ["wrong_field_name"]);
    }
}

/// What the draft lacks of the two capabilities.
fn doc_problems(draft: &str) -> Vec<&'static str> {
    [
        "| `dac` | `analog`, pin mode `dac` |",
        "| `touch` | pin mode `touch` |",
        "| `dac` | `analog` | - |",
        "| `touch` | - | `edge` |",
        "### 9.15 `analog`",
        "LoHuWiKa#243 | New capability `dac`",
        "This draft is protocol version `0`.",
    ]
    .into_iter()
    .filter(|need| !draft.contains(need))
    .collect()
}

#[test]
fn draft_names_both_capabilities() {
    let draft = support::repo_doc("docs/protocol/DRAFT.md").0;
    assert_eq!(doc_problems(&draft), Vec::<&str>::new());
    assert!(!draft.contains("Analog outputs (DAC): no message yet"));
    // The example of 9.15 is an accepted message.
    let start = draft.find("{\"type\": \"analog\"").expect("example");
    let line = draft[start..].lines().next().expect("line");
    let mut v: Value =
        serde_json::from_str(vectors("analog.jsonl").lines().nth(3).expect("line")).expect("JSON");
    v["message"] = serde_json::from_str(line).expect("example JSON");
    v["until"] = 10_000_000.into();
    assert_eq!(check(&v), Ok(()));
}

#[test]
fn a_missing_row_is_found() {
    let draft = support::repo_doc("docs/protocol/DRAFT.md").0;
    let row = "| `touch` | - | `edge` |";
    assert_eq!(doc_problems(&draft.replace(row, "")), [row]);
}
