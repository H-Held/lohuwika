// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#123: `uart` inputs after an early stop (`docs/protocol/DRAFT.md`,
//! section 7 "`uart` inputs per byte" and example 11.5).
//!
//! The engine has no protocol code yet (SIL-01). This test holds a small reference
//! model of the per-byte discard rule, written from the draft text, and checks that
//! the rule text, the numbers of example 11.5 and the change list agree with it.

use crate::support;

const DRAFT: &str = "docs/protocol/DRAFT.md";

fn draft() -> String {
    support::repo_doc(DRAFT).0
}

/// Text with every run of whitespace folded to one space.
fn fold(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Bits of one frame: start, 8 data, parity, stop (DRAFT 7).
fn frame_bits(format: &str) -> u64 {
    match format {
        "8N1" => 10,
        "8E1" | "8O1" | "8N2" => 11,
        other => panic!("unknown format {other}"),
    }
}

fn frame_ps(baud: u64, format: &str) -> u64 {
    frame_bits(format) * 1_000_000_000_000 / baud
}

/// A `uart` input as far as the rule needs it.
#[derive(Debug, PartialEq)]
struct Uart {
    t: u64,
    baud: u64,
    format: String,
    data: Vec<u64>,
}

/// After an early stop at `t_e`: the input to resend, or `None` if nothing was
/// discarded. Bytes whose start bit lies after `t_e` are discarded.
fn resend_after_stop(u: &Uart, t_e: u64) -> Option<Uart> {
    let frame = frame_ps(u.baud, &u.format);
    let first = (0..u.data.len()).position(|k| u.t + k as u64 * frame > t_e)?;
    Some(Uart {
        t: u.t + first as u64 * frame,
        baud: u.baud,
        format: u.format.clone(),
        data: u.data[first..].to_vec(),
    })
}

/// Value of `key` in a message written as `uart {t: 1, pin: "PD0", data: [1, 2]}`.
fn field<'a>(msg: &'a str, key: &str) -> &'a str {
    let start = msg
        .find(&format!("{key}: "))
        .unwrap_or_else(|| panic!("no '{key}' in {msg}"))
        + key.len()
        + 2;
    let rest = &msg[start..];
    let end = if rest.starts_with('[') {
        rest.find(']').expect("end of list") + 1
    } else {
        rest.find([',', '}']).expect("end of field")
    };
    rest[..end].trim_matches('"')
}

fn num(s: &str) -> u64 {
    s.parse().unwrap_or_else(|_| panic!("not a number: {s}"))
}

fn parse_uart(msg: &str) -> Uart {
    let data = field(msg, "data");
    Uart {
        t: num(field(msg, "t")),
        baud: num(field(msg, "baud")),
        format: field(msg, "format").to_owned(),
        data: data.trim_matches(['[', ']']).split(", ").map(num).collect(),
    }
}

fn section<'a>(draft: &'a str, heading: &str) -> &'a str {
    let start = draft
        .find(heading)
        .unwrap_or_else(|| panic!("no section {heading}"));
    let end = draft[start + heading.len()..]
        .find("\n#")
        .map_or(draft.len(), |e| start + heading.len() + e);
    &draft[start..end]
}

/// Message cell (backticks removed) of table row `n` in example 11.5.
fn row(example: &str, n: u32) -> String {
    let prefix = format!("| {n} | ");
    let line = example
        .lines()
        .find(|l| l.starts_with(&prefix))
        .unwrap_or_else(|| panic!("no row {n}"));
    line[prefix.len()..]
        .split(" | ")
        .next()
        .expect("message cell")
        .trim_matches('`')
        .to_owned()
}

/// Every disagreement between the draft text and the reference model.
fn doc_problems(draft: &str) -> Vec<String> {
    let mut p = Vec::new();
    let rule = fold(section(draft, "## 7. Time model"));
    for phrase in [
        "For a `uart` input the rule above holds for each byte, not for the message.",
        "the endpoint discards every byte whose start bit lies after `t_e`",
        "the earlier bytes stay applied, also a byte whose frame is still running at `t_e`",
        "A message whose last byte starts at or before `t_e` loses nothing.",
        "the engine sends them again as a new `uart` message with `t` = start of the first discarded byte",
    ] {
        if !rule.contains(phrase) {
            p.push(format!("section 7 lacks '{phrase}'"));
        }
    }

    let ex = section(draft, "### 11.5 `uart` input cut by an early stop");
    let sent = parse_uart(&row(ex, 1));
    let frame = frame_ps(sent.baud, &sent.format);
    let text = fold(ex);
    if !text.contains(&format!(
        "`frame_ps` = floor({} * 10^12 / {}) = {frame}.",
        frame_bits(&sent.format),
        sent.baud
    )) {
        p.push(format!("11.5 does not state frame_ps = {frame}"));
    }
    let starts: Vec<String> = sent
        .data
        .iter()
        .enumerate()
        .map(|(k, b)| format!("`{b}` at {}", sent.t + k as u64 * frame))
        .collect();
    let starts = starts.join(", ");
    if !text.contains(&starts) {
        p.push(format!("11.5 byte starts are not '{starts}'"));
    }

    let stopped = row(ex, 4);
    let t_e = num(field(&stopped, "at"));
    let got = parse_uart(&row(ex, 5));
    match resend_after_stop(&sent, t_e) {
        Some(want) if want == got => {}
        want => p.push(format!("11.5 resend is {got:?}, rule gives {want:?}")),
    }

    let last = sent.t + (sent.data.len() as u64 - 1) * frame;
    if resend_after_stop(&sent, last).is_some() {
        p.push("rule discards at the start of the last byte".into());
    }
    if !text.contains(&format!(
        "With `t_e` = {last} (start of `{}`) nothing is discarded",
        sent.data[sent.data.len() - 1]
    )) {
        p.push(format!("11.5 lacks the no-discard case at {last}"));
    }

    let changes = section(draft, "## 13. Draft changes");
    if !changes.contains("| 2026-12-11 | LoHuWiKa#123 |") {
        p.push("change list has no LoHuWiKa#123 row".into());
    }
    p
}

fn msg(t: u64, data: &[u64]) -> Uart {
    Uart {
        t,
        baud: 115_200,
        format: "8N1".into(),
        data: data.to_vec(),
    }
}

/// C1, C3, C4: rule, example and change list agree with the model.
#[test]
fn c1_c3_c4_draft_states_the_per_byte_rule() {
    assert_eq!(doc_problems(&draft()), Vec::<String>::new());
}

#[test]
fn c1_c3_c4_draft_checks_find_faults() {
    let d = draft();
    let whole = d.replace(
        "data: [105, 10]}` | 850000000",
        "data: [72, 105, 10]}` | 850000000",
    );
    assert_eq!(
        doc_problems(&whole),
        [format!(
            "11.5 resend is {:?}, rule gives {:?}",
            msg(886_805_555, &[72, 105, 10]),
            Some(msg(886_805_555, &[105, 10]))
        )]
    );
    let start = d.replace("`> uart {t: 886805555,", "`> uart {t: 850000000,");
    assert_eq!(
        doc_problems(&start),
        [format!(
            "11.5 resend is {:?}, rule gives {:?}",
            msg(850_000_000, &[105, 10]),
            Some(msg(886_805_555, &[105, 10]))
        )]
    );
    let frame = d.replace("/ 115200) = 86805555.", "/ 115200) = 86805556.");
    assert_eq!(
        doc_problems(&frame),
        ["11.5 does not state frame_ps = 86805555"]
    );
    let per_message = d.replace(
        "the endpoint discards every byte whose start bit lies after",
        "the endpoint discards every message whose start bit lies after",
    );
    assert_eq!(
        doc_problems(&per_message),
        ["section 7 lacks 'the endpoint discards every byte whose start bit lies after `t_e`'"]
    );
    let no_row = d.replace(
        "| 2026-12-11 | LoHuWiKa#123 |",
        "| 2026-12-11 | LoHuWiKa#000 |",
    );
    assert_eq!(
        doc_problems(&no_row),
        ["change list has no LoHuWiKa#123 row"]
    );
}

/// C2: a message whose bytes all start at or before `t_e` loses nothing.
#[test]
fn c2_message_before_the_stop_is_kept_whole() {
    let u = msg(800_000_000, &[72, 105, 10]);
    assert_eq!(resend_after_stop(&u, 973_611_110), None);
    assert_eq!(resend_after_stop(&u, 2_000_000_000), None);
}

/// Edge case: a stop inside a byte frame keeps that byte; the next byte is resent.
#[test]
fn stop_inside_a_frame_keeps_the_byte() {
    let u = msg(800_000_000, &[72, 105, 10]);
    assert_eq!(
        resend_after_stop(&u, 886_805_556),
        Some(msg(973_611_110, &[10]))
    );
    assert_eq!(
        resend_after_stop(&u, 799_999_999),
        Some(msg(800_000_000, &[72, 105, 10]))
    );
}

#[test]
fn frame_bits_follow_the_formats() {
    assert_eq!(frame_ps(115_200, "8N1"), 86_805_555);
    assert_eq!(frame_ps(115_200, "8E1"), 95_486_111);
    assert_eq!(frame_ps(115_200, "8N2"), 95_486_111);
    assert_eq!(frame_ps(1_000_000, "8O1"), 11_000_000);
}
