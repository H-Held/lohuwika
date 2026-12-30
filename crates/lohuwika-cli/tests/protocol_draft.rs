// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#097: capability and message `power` of the protocol draft
//! (`docs/protocol/DRAFT.md`, section 9.14) and its conformance vectors
//! (`docs/protocol/conformance/power.jsonl`).
//!
//! The engine has no protocol code yet (SIL-01). This test holds a small reference
//! checker of the `power` rules, written from the draft text, and runs every vector
//! through it. It also ties the invalid examples of 9.14 to the vectors, the error
//! texts to the templates of section 10, and checks the links of the draft.

use crate::support;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::{Map, Value};
use support::ROOT;

const DRAFT: &str = "docs/protocol/DRAFT.md";
const VECTORS: &str = "docs/protocol/conformance/power.jsonl";

/// Fields `power` allows (DRAFT 9.14).
const POWER_FIELDS: [&str; 6] = ["type", "t", "domain", "state", "clock_hz", "detail"];

fn draft() -> String {
    support::repo_doc(DRAFT).0
}

fn vectors_text() -> String {
    fs::read_to_string(Path::new(ROOT).join(VECTORS)).expect("power.jsonl")
}

/// A protocol error: code and exact text.
type ProtoErr = (String, String);

fn err(code: &str, text: String) -> ProtoErr {
    (code.to_owned(), text)
}

fn malformed(detail: String) -> ProtoErr {
    err("P0004", format!("malformed frame: {detail}"))
}

fn invalid(field: &str, reason: &str) -> ProtoErr {
    err(
        "P0010",
        format!("invalid value for '{field}' in 'power': {reason}"),
    )
}

/// Length limit of a text field: `P0010` reason or `None`.
fn text_limit(s: &str, min: usize, max: usize) -> Option<String> {
    if s.len() < min {
        Some("must not be empty".into())
    } else if s.len() > max {
        Some(format!("must be at most {max} bytes"))
    } else {
        None
    }
}

/// Reference check of one `power` received by the engine, in the order of DRAFT 9.14:
/// state, capability, fields (unknown, missing, type, limits), time.
fn check_power(
    agreed: &[String],
    state: &str,
    t_acc: u64,
    until: u64,
    msg: &Map<String, Value>,
) -> Result<(), ProtoErr> {
    if state != "running" {
        return Err(err(
            "P0008",
            format!("unexpected message 'power' in state '{state}'"),
        ));
    }
    if !agreed.iter().any(|c| c == "power") {
        return Err(err(
            "P0009",
            "message 'power' needs capability 'power', which was not agreed".into(),
        ));
    }
    if let Some(k) = msg.keys().find(|k| !POWER_FIELDS.contains(&k.as_str())) {
        return Err(malformed(format!("unknown field '{k}' in 'power'")));
    }
    for f in ["t", "domain", "state"] {
        if !msg.contains_key(f) {
            return Err(malformed(format!("missing field '{f}' in 'power'")));
        }
    }
    let wrong = |f: &str| malformed(format!("field '{f}' in 'power' has wrong type"));
    let text = |f: &str| match msg.get(f) {
        None => Ok(None),
        Some(v) => v.as_str().map(Some).ok_or_else(|| wrong(f)),
    };
    let uint = |f: &str| match msg.get(f) {
        None => Ok(None),
        Some(v) => v.as_u64().map(Some).ok_or_else(|| wrong(f)),
    };
    let t = uint("t")?.expect("required");
    let domain = text("domain")?.expect("required");
    let pstate = text("state")?.expect("required");
    let clock = uint("clock_hz")?;
    let detail = text("detail")?;
    if let Some(r) = text_limit(domain, 1, 32) {
        return Err(invalid("domain", &r));
    }
    if let Some(r) = text_limit(pstate, 1, 32) {
        return Err(invalid("state", &r));
    }
    if clock == Some(0) {
        return Err(invalid("clock_hz", "must be greater than 0"));
    }
    if let Some(r) = detail.and_then(|d| text_limit(d, 0, 64)) {
        return Err(invalid("detail", &r));
    }
    if t < t_acc {
        return Err(err(
            "P0003",
            format!("time {t} ps is before the start of the granted horizon {t_acc} ps"),
        ));
    }
    if t > until {
        return Err(err(
            "P0007",
            format!("time {t} ps is after the end of the granted horizon {until} ps"),
        ));
    }
    Ok(())
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .expect("list of names")
        .iter()
        .map(|s| s.as_str().expect("name").to_owned())
        .collect()
}

/// Agreed capabilities: intersection, sorted (DRAFT section 5).
fn agree(engine: &[String], endpoint: &[String]) -> Vec<String> {
    let a: BTreeSet<&String> = engine.iter().collect();
    let b: BTreeSet<&String> = endpoint.iter().collect();
    a.intersection(&b).map(|s| (*s).clone()).collect()
}

/// Runs every vector; returns one line per failing case.
fn run_vectors(text: &str) -> Vec<String> {
    let mut fails = Vec::new();
    let mut names = BTreeSet::new();
    for (i, line) in text.lines().enumerate() {
        let v: Value = serde_json::from_str(line).unwrap_or_else(|e| panic!("line {}: {e}", i + 1));
        let case = v["case"].as_str().expect("case").to_owned();
        assert!(names.insert(case.clone()), "case {case} twice");
        let got = match v["kind"].as_str() {
            Some("handshake") => {
                let got = agree(&strings(&v["engine"]), &strings(&v["endpoint"]));
                if got == strings(&v["agreed"]) {
                    continue;
                }
                format!("agreed {got:?}")
            }
            Some("message") => {
                let msg = v["message"].as_object().expect("message map");
                let expect = match &v["expect"] {
                    Value::String(s) if s == "accept" => Ok(()),
                    e => Err((
                        e["code"].as_str().expect("code").to_owned(),
                        e["text"].as_str().expect("text").to_owned(),
                    )),
                };
                let got = check_power(
                    &strings(&v["agreed"]),
                    v["state"].as_str().expect("state"),
                    v["t_acc"].as_u64().expect("t_acc"),
                    v["until"].as_u64().expect("until"),
                    msg,
                );
                if got == expect {
                    continue;
                }
                format!("{got:?}")
            }
            k => panic!("case {case}: unknown kind {k:?}"),
        };
        fails.push(format!("{case}: got {got}"));
    }
    fails
}

/// Lines of the `power` section 9.14 of the draft.
fn section_914(draft: &str) -> &str {
    let start = draft.find("### 9.14 `power`").expect("section 9.14");
    let end = start + draft[start..].find("\n## ").expect("end of 9.14");
    &draft[start..end]
}

/// Problems of the `power` capability and section text (C1, C8, C13).
fn doc_problems(draft: &str) -> Vec<String> {
    let mut p = Vec::new();
    let s5 = &draft[draft.find("## 5. Handshake").expect("section 5")
        ..draft.find("## 6. Pin map").expect("section 6")];
    if !s5.contains("| `power` | `power` |") {
        p.push("capability table has no row 'power'".to_owned());
    }
    let running = draft
        .lines()
        .find(|l| l.starts_with("| `running` |"))
        .expect("state running");
    if !running.contains("`power`") {
        p.push("state 'running' does not allow 'power'".to_owned());
    }
    let s = section_914(draft)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    for need in [
        "library data",
        "one notice in the engine per pair and session",
        "never a protocol error",
        "the later one wins",
    ] {
        if !s.contains(need) {
            p.push(format!("9.14 lacks '{need}'"));
        }
    }
    let lower = s.to_lowercase();
    let bad =
        lower.matches("protocol error").count() - lower.matches("never a protocol error").count();
    if bad > 0 {
        p.push("9.14 makes something a protocol error".to_owned());
    }
    let count = draft.matches("\n### 9.").count();
    if !draft.contains(&format!("{count} messages. Directions")) {
        p.push(format!("message count is not {count}"));
    }
    p
}

/// True when `text` fits the section 10 template (placeholders `<...>` match any
/// non-empty text).
fn fits(template: &str, text: &str) -> bool {
    let mut parts = Vec::new();
    let mut rest = template;
    while let Some(a) = rest.find('<') {
        let b = a + rest[a..].find('>').expect("placeholder end");
        parts.push(&rest[..a]);
        rest = &rest[b + 1..];
    }
    parts.push(rest);
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if parts.len() == 1 {
        return text == first;
    }
    let Some(mut body) = text.strip_prefix(first) else {
        return false;
    };
    for mid in &parts[1..parts.len() - 1] {
        let Some(i) = body.get(1..).and_then(|b| b.find(mid)) else {
            return false;
        };
        body = &body[i + 1 + mid.len()..];
    }
    body.len() > last.len() && body.ends_with(last)
}

/// Section 10 template of `code`.
fn template(draft: &str, code: &str) -> String {
    let row = draft
        .lines()
        .find(|l| l.starts_with(&format!("| `{code}` | `")))
        .unwrap_or_else(|| panic!("no row {code}"));
    row.split('`').nth(3).expect("template").to_owned()
}

#[test]
fn c9_c14_all_power_vectors_pass() {
    assert_eq!(run_vectors(&vectors_text()), Vec::<String>::new());
}

#[test]
fn c3_c4_c5_c6_c7_c12_required_vectors_exist() {
    let text = vectors_text();
    let by_case = |c: &str| -> Value {
        let l = text
            .lines()
            .find(|l| l.contains(&format!("\"case\":\"{c}\"")))
            .unwrap_or_else(|| panic!("case {c}"));
        serde_json::from_str(l).expect("JSON")
    };
    let c3 = serde_json::json!({"type":"power","t":1000,"domain":"cpu","state":"light_sleep","clock_hz":80000000});
    let v = by_case("valid_light_sleep");
    assert_eq!(
        (v["message"].clone(), v["expect"].clone()),
        (c3.clone(), "accept".into())
    );
    let v = by_case("not_agreed");
    assert_eq!(v["message"], c3);
    assert_eq!(
        v["expect"]["text"],
        "message 'power' needs capability 'power', which was not agreed"
    );
    assert_eq!(
        by_case("domain_empty")["expect"]["text"],
        "invalid value for 'domain' in 'power': must not be empty"
    );
    assert_eq!(by_case("clock_hz_zero")["expect"]["code"], "P0010");
    assert_eq!(by_case("t_after_horizon")["expect"]["code"], "P0007");
    let v = by_case("domain_33_bytes");
    assert_eq!(v["message"]["domain"].as_str().map(str::len), Some(33));
    assert_eq!(v["expect"]["code"], "P0010");
    // C2: one-sided `power` is not agreed, the handshake still succeeds.
    for c in [
        "handshake_power_engine_only",
        "handshake_power_endpoint_only",
    ] {
        assert!(!strings(&by_case(c)["agreed"]).contains(&"power".to_owned()));
    }
}

#[test]
fn c10_changed_expectation_fails() {
    let text = vectors_text();
    let line = text
        .lines()
        .find(|l| l.contains("\"case\":\"domain_empty\""))
        .expect("domain_empty");
    let broken = text.replace(line, &line.replace("\"P0010\"", "\"P0004\""));
    assert_ne!(broken, text);
    assert_eq!(
        run_vectors(&broken),
        ["domain_empty: got Err((\"P0010\", \"invalid value for 'domain' in 'power': must not be empty\"))"]
    );
    // A wrong agreed list of a handshake vector fails too.
    let broken = text.replacen("\"agreed\":[\"pwm\"]", "\"agreed\":[\"power\",\"pwm\"]", 1);
    assert_eq!(
        run_vectors(&broken),
        ["handshake_power_engine_only: got agreed [\"pwm\"]"]
    );
}

#[test]
fn vector_texts_fit_the_section_10_templates() {
    let d = draft();
    let mut n = 0;
    for line in vectors_text().lines() {
        let v: Value = serde_json::from_str(line).expect("JSON");
        if let Some(code) = v["expect"]["code"].as_str() {
            let text = v["expect"]["text"].as_str().expect("text");
            assert!(fits(&template(&d, code), text), "{code}: {text}");
            n += 1;
        }
    }
    assert_eq!(n, 15);
    assert!(!fits(
        &template(&d, "P0009"),
        "message 'power' needs capability"
    ));
    assert!(!fits(
        &template(&d, "P0003"),
        "time  ps is before the start"
    ));
}

#[test]
fn draft_examples_match_the_vectors() {
    let d = draft();
    let s = section_914(&d);
    let vectors: Vec<Value> = vectors_text()
        .lines()
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect();
    let lines: Vec<&str> = s.lines().collect();
    let mut pairs = 0;
    for w in lines.windows(2) {
        let (Some(msg), Some(bye)) = (w[0].strip_prefix("< "), w[1].strip_prefix("> ")) else {
            continue;
        };
        let msg: Value = serde_json::from_str(msg).expect("example message");
        let bye: Value = serde_json::from_str(bye).expect("example bye");
        let found = vectors.iter().any(|v| {
            v["message"] == msg
                && v["expect"]["code"] == bye["code"]
                && v["expect"]["text"] == bye["text"]
        });
        assert!(found, "no vector for example {msg}");
        pairs += 1;
    }
    assert_eq!(pairs, 8);
    // The JSON example of 9.14 is the accepted vector C3.
    let start = s.find("```json\n").expect("example") + 8;
    let example: Value =
        serde_json::from_str(&s[start..start + s[start..].find("```").expect("end")])
            .expect("example JSON");
    assert!(vectors
        .iter()
        .any(|v| v["message"] == example && v["expect"] == "accept"));
}

#[test]
fn c1_c8_c13_draft_text() {
    assert_eq!(doc_problems(&draft()), Vec::<String>::new());
}

#[test]
fn c1_c13_draft_text_checks_find_faults() {
    let d = draft();
    let no_row = d.replace("| `power` | `power` |\n", "");
    assert_eq!(
        doc_problems(&no_row),
        ["capability table has no row 'power'"]
    );
    let error = d.replace(
        "An unknown pair is never a protocol error.",
        "An unknown pair is a protocol error.",
    );
    assert_eq!(
        doc_problems(&error),
        [
            "9.14 lacks 'never a protocol error'",
            "9.14 makes something a protocol error"
        ]
    );
    // TC-243-2: LoHuWiKa#243 R1 adds the message `analog`.
    let count = d.replace("15 messages. Directions", "13 messages. Directions");
    assert_eq!(doc_problems(&count), ["message count is not 15"]);
}

#[test]
fn c11_protocol_links_resolve() {
    let (d, base) = support::repo_doc(DRAFT);
    let (readme, _) = support::repo_doc("docs/protocol/README.md");
    let (conf, conf_base) = support::repo_doc("docs/protocol/conformance/README.md");
    assert_eq!(support::broken_links(&d, &base), Vec::<String>::new());
    assert_eq!(support::broken_links(&readme, &base), Vec::<String>::new());
    assert_eq!(
        support::broken_links(&conf, &conf_base),
        Vec::<String>::new()
    );
    let docs = [("DRAFT.md", d.as_str())];
    assert_eq!(support::broken_anchors(&d, &docs), Vec::<String>::new());
    assert_eq!(support::broken_anchors(&conf, &docs), Vec::<String>::new());
    // A broken anchor is found.
    let bad = d.replace("](#914-power)", "](#914-powr)");
    assert_eq!(support::broken_anchors(&bad, &docs), ["#914-powr"]);
    assert_eq!(support::anchor("### 9.14 `power`"), "914-power");
    assert_eq!(support::anchor("## 10. Errors"), "10-errors");
}
