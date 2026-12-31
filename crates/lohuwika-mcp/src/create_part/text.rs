// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! JSON values as the text of a TOML part file (LoHuWiKa#114).

use serde_json::{Map, Value};
use std::fmt::Write;

/// Keys that come first in their table; the others follow by name.
const FIRST: [&str; 8] = [
    "id", "name", "role", "type", "kind", "title", "domain", "state",
];

/// A TOML string. JSON escapes are TOML escapes; TOML also wants DEL escaped.
fn string(text: &str) -> String {
    Value::from(text).to_string().replace('\u{7f}', "\\u007F")
}

fn key(name: &str) -> String {
    let bare = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if !name.is_empty() && name.chars().all(bare) {
        name.to_owned()
    } else {
        string(name)
    }
}

fn ordered(table: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let rank = |k: &str| FIRST.iter().position(|f| *f == k).unwrap_or(FIRST.len());
    let mut all: Vec<_> = table.iter().collect();
    all.sort_by_key(|(k, _)| rank(k));
    all
}

/// `value` on one line. `None`: it has a `null`, which TOML does not know.
fn inline(value: &Value) -> Option<String> {
    Some(match value {
        Value::Null => return None,
        Value::String(s) => string(s),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::Array(list) => {
            let items: Option<Vec<String>> = list.iter().map(inline).collect();
            format!("[{}]", items?.join(", "))
        }
        Value::Object(table) if table.is_empty() => "{}".to_owned(),
        Value::Object(table) => {
            let items: Option<Vec<String>> = ordered(table)
                .into_iter()
                .map(|(k, v)| Some(format!("{} = {}", key(k), inline(v)?)))
                .collect();
            format!("{{ {} }}", items?.join(", "))
        }
    })
}

/// Array of tables: written as `[[path]]`.
fn tables(value: &Value) -> Option<&Vec<Value>> {
    value
        .as_array()
        .filter(|a| !a.is_empty() && a.iter().all(Value::is_object))
}

/// Append `table` under the header `path` (`[path]`, or `[[path]]` with `list`). Tables directly
/// in a part table get their own header, deeper ones stay on one line.
///
/// `None`: there is a `null` in it.
pub fn table(out: &mut String, path: &str, list: bool, table: &Map<String, Value>) -> Option<()> {
    let (open, close) = if list { ("[[", "]]") } else { ("[", "]") };
    let _ = writeln!(out, "\n{open}{path}{close}");
    let own = |v: &Value| tables(v).is_some();
    for (k, v) in ordered(table).into_iter().filter(|(_, v)| !own(v)) {
        let _ = writeln!(out, "{} = {}", key(k), inline(v)?);
    }
    for (k, v) in ordered(table) {
        for t in tables(v).into_iter().flatten().filter_map(Value::as_object) {
            self::table(out, &format!("{path}.{}", key(k)), true, t)?;
        }
    }
    Some(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use lohuwika_libformat::toml;
    use serde_json::json;

    fn text(v: &Value) -> Option<String> {
        let mut out = String::new();
        table(&mut out, "model", false, v.as_object().unwrap())?;
        Some(out)
    }

    #[test]
    fn nested_tables_and_strings_survive() {
        let odd = "a \"b\" \\ \n [x] = \u{7f} µ ''' \"\"\"";
        let v = json!({"kind": "behavioral", "text": odd, "params": {"r": "{x}", "n": 1.5e-9},
            "signals": [{"name": "s", "expr": odd}, {"name": "t", "on": true}], "empty": []});
        let doc = toml::parse(&text(&v).unwrap()).unwrap();
        let model = doc.get("model").unwrap().as_table().unwrap();
        assert_eq!(model.get("text").unwrap().as_str(), Some(odd));
        let params = model.get("params").unwrap().as_table().unwrap();
        assert_eq!(params.get("n").unwrap().as_f64(), Some(1.5e-9));
        let signals = model.get("signals").unwrap().as_array().unwrap();
        assert_eq!(signals.len(), 2);
        let first = signals[0].as_table().unwrap();
        assert_eq!(first.get("expr").unwrap().as_str(), Some(odd));
    }

    #[test]
    fn keys_cannot_open_another_table() {
        let v = json!({"a]\n[part": 1});
        let doc = toml::parse(&text(&v).unwrap()).unwrap();
        assert!(!doc.contains("part"));
    }

    #[test]
    fn null_is_refused() {
        assert_eq!(text(&json!({"a": null})), None);
        assert_eq!(text(&json!({"a": [{"b": [null]}]})), None);
    }
}
