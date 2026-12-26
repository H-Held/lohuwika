// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Activity events (LoHuWiKa#026): JSON objects with the field names of eda#004 R4, and the
//! readable line of `watch`.
//!
//! Fields: `t` (UTC, ms), `editor` (`pcb`), `kind` (`select`, `deselect`, `add`, `move`,
//! `modify`, `delete`, `dropped`), `ref` or `refs`, `uuid` or `uuids`, `from`, `to` (mm),
//! `by`. Polling adds `item` (item type), `rot` (degrees, from and to), `changed` (names of
//! changed properties), `net`; `dropped` has `count`.
//!
//! ```
//! use lohuwika_mcp::activity::event::{line, mm};
//! let e = serde_json::json!({
//!     "t": "2026-11-27T14:03:11.204Z", "editor": "pcb", "kind": "move", "ref": "R5",
//!     "from": [102.1, 55.0], "to": [104.2, 55.0], "by": "unknown",
//! });
//! assert_eq!(line(&e), "14:03:11.204 pcb unknown move R5 (102.1, 55.0) -> (104.2, 55.0)");
//! assert_eq!(mm(102_100_000), 102.1);
//! ```

use serde_json::{json, Value};

/// `by` of every polled event: polling cannot tell who changed an item.
pub const BY_UNKNOWN: &str = "unknown";

/// Nanometres to millimetres.
#[must_use]
pub fn mm(nm: i64) -> f64 {
    nm as f64 / 1e6
}

/// `[x, y]` in mm.
#[must_use]
pub fn point(p: (i64, i64)) -> Value {
    json!([mm(p.0), mm(p.1)])
}

/// The `dropped` event: `count` events were lost for one slow client.
#[must_use]
pub fn dropped(t: &str, count: u64) -> Value {
    json!({"t": t, "kind": "dropped", "count": count})
}

/// A number for people: at least one decimal, at most four, no trailing zeros after that.
#[must_use]
pub fn number(v: f64) -> String {
    let s = format!("{v:.4}");
    let s = s.trim_end_matches('0');
    if s.ends_with('.') {
        format!("{s}0")
    } else {
        s.to_owned()
    }
}

fn pos(v: &Value) -> Option<String> {
    let a = v.as_array()?;
    match a.as_slice() {
        [x, y] => Some(format!(
            "({}, {})",
            number(x.as_f64()?),
            number(y.as_f64()?)
        )),
        _ => None,
    }
}

fn text<'a>(e: &'a Value, k: &str) -> &'a str {
    e.get(k).and_then(Value::as_str).unwrap_or("")
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// What the event is about: references, else item type and the first 8 characters of
/// the UUIDs.
fn subject(e: &Value) -> String {
    let mut refs = strings(e.get("refs").unwrap_or(&Value::Null));
    if let Some(r) = e.get("ref").and_then(Value::as_str) {
        refs.insert(0, r.to_owned());
    }
    let mut uuids = strings(e.get("uuids").unwrap_or(&Value::Null));
    if let Some(u) = e.get("uuid").and_then(Value::as_str) {
        uuids.insert(0, u.to_owned());
    }
    // Items without a reference are listed after the references.
    let unnamed = uuids.len().saturating_sub(refs.len());
    let mut parts = refs;
    if unnamed > 0 {
        let item = text(e, "item");
        let item = if item.is_empty() { "item" } else { item };
        let ids: Vec<String> = uuids[uuids.len() - unnamed..]
            .iter()
            .map(|u| u.chars().take(8).collect())
            .collect();
        parts.push(format!("{item} {}", ids.join(" ")));
    }
    parts.join(", ")
}

/// Readable line of one event for `watch`: `HH:MM:SS.mmm <editor> <by> <kind> <what>`.
#[must_use]
pub fn line(e: &Value) -> String {
    let t = text(e, "t");
    let clock = t.get(11..23).unwrap_or(t);
    let kind = text(e, "kind");
    if kind == "dropped" {
        let n = e.get("count").and_then(Value::as_u64).unwrap_or(0);
        return format!("{clock} dropped {n} events (client too slow)");
    }
    let mut out = format!(
        "{clock} {} {} {kind} {}",
        text(e, "editor"),
        text(e, "by"),
        subject(e)
    );
    if let Some(n) = e.get("net").and_then(Value::as_str) {
        out.push_str(&format!(" net {n}"));
    }
    match (e.get("from").and_then(pos), e.get("to").and_then(pos)) {
        (Some(a), Some(b)) => out.push_str(&format!(" {a} -> {b}")),
        (None, Some(b)) => out.push_str(&format!(" at {b}")),
        _ => {}
    }
    if let Some([a, b]) = e.get("rot").and_then(Value::as_array).map(Vec::as_slice) {
        if let (Some(a), Some(b)) = (a.as_f64(), b.as_f64()) {
            out.push_str(&format!(" rot {} -> {}", number(a), number(b)));
        }
    }
    let changed = strings(e.get("changed").unwrap_or(&Value::Null));
    if !changed.is_empty() {
        out.push_str(&format!(" ({})", changed.join(", ")));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "2026-12-26T14:03:11.204Z";

    #[test]
    fn lines_of_every_kind() {
        let sel = json!({"t": T, "editor": "pcb", "kind": "select", "refs": ["R5", "C7"],
                         "uuids": ["a", "b"], "by": "unknown"});
        assert_eq!(line(&sel), "14:03:11.204 pcb unknown select R5, C7");
        let track = json!({"t": T, "editor": "pcb", "kind": "add", "item": "track",
                           "uuid": "33333333-3333", "net": "GND", "by": "unknown"});
        assert_eq!(
            line(&track),
            "14:03:11.204 pcb unknown add track 33333333 net GND"
        );
        let mixed = json!({"t": T, "editor": "pcb", "kind": "deselect", "ref": "R1",
                           "uuids": ["r1", "pad1aaaaaa"], "item": "pad", "by": "unknown"});
        assert_eq!(
            line(&mixed),
            "14:03:11.204 pcb unknown deselect R1, pad pad1aaaa"
        );
        let rot = json!({"t": T, "editor": "pcb", "kind": "move", "ref": "U3",
                         "from": [1.0, 2.5], "to": [1.0, 2.5], "rot": [0.0, 90.0], "by": "unknown"});
        assert_eq!(
            line(&rot),
            "14:03:11.204 pcb unknown move U3 (1.0, 2.5) -> (1.0, 2.5) rot 0.0 -> 90.0"
        );
        let add = json!({"t": T, "editor": "pcb", "kind": "add", "ref": "R9", "to": [0.05, -3.0],
                         "by": "unknown"});
        assert_eq!(
            line(&add),
            "14:03:11.204 pcb unknown add R9 at (0.05, -3.0)"
        );
        let modify = json!({"t": T, "editor": "pcb", "kind": "modify", "ref": "R9",
                            "changed": ["value", "layer"], "by": "unknown"});
        assert_eq!(
            line(&modify),
            "14:03:11.204 pcb unknown modify R9 (value, layer)"
        );
        assert_eq!(
            line(&dropped(T, 500)),
            "14:03:11.204 dropped 500 events (client too slow)"
        );
    }

    #[test]
    fn numbers_keep_small_moves_visible() {
        assert_eq!(number(55.0), "55.0");
        assert_eq!(number(102.15), "102.15");
        assert_eq!(number(0.0001), "0.0001");
        assert_eq!(number(-3.0), "-3.0");
        assert_eq!(mm(-2_000_000), -2.0);
        assert_eq!(point((102_100_000, 55_000_000)), json!([102.1, 55.0]));
    }

    #[test]
    fn broken_event_gives_a_line_without_panic() {
        assert_eq!(line(&json!({})).trim(), "");
        assert_eq!(
            line(&json!({"kind": "move", "from": [1], "to": "x"})).trim(),
            "move"
        );
    }
}
