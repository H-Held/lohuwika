// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Deterministic JSON (R5): sorted keys, numbers in mm etc. always with 4 decimals, two-space
//! indent. Same tree gives the same bytes on every system.

use std::collections::BTreeMap;

/// JSON tree. `Num` is written with exactly 4 decimals, `Int` as integer.
#[derive(Clone, Debug, PartialEq)]
pub enum J {
    Null,
    Bool(bool),
    Int(i64),
    Num(f64),
    Str(String),
    Arr(Vec<J>),
    Obj(BTreeMap<String, J>),
}

/// Fixed float format: 4 decimals, `-0.0000` as `0.0000`, not finite as `null`.
pub fn fmt4(v: f64) -> String {
    if !v.is_finite() {
        return "null".to_owned();
    }
    let s = format!("{v:.4}");
    if s == "-0.0000" {
        "0.0000".to_owned()
    } else {
        s
    }
}

impl J {
    /// Object from pairs.
    pub fn obj<const N: usize>(pairs: [(&str, J); N]) -> J {
        J::Obj(pairs.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    }

    pub fn str(s: &str) -> J {
        J::Str(s.to_owned())
    }

    /// Entry of `findings`.
    pub(crate) fn finding(kind: &str, item: &str, message: String) -> J {
        J::obj([
            ("kind", J::str(kind)),
            ("item", J::str(item)),
            ("message", J::Str(message)),
        ])
    }

    pub fn opt_num(v: Option<f64>) -> J {
        v.map_or(J::Null, J::Num)
    }

    pub fn count(n: usize) -> J {
        J::Int(i64::try_from(n).unwrap_or(i64::MAX))
    }

    /// Value of key `k` in an object.
    pub fn get(&self, k: &str) -> Option<&J> {
        match self {
            J::Obj(m) => m.get(k),
            _ => None,
        }
    }

    /// Number as `f64` (both kinds).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            J::Int(i) => Some(*i as f64),
            J::Num(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            J::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Pretty text with a final newline, with a number format of choice (tests use another
    /// one to show that the fixed format matters).
    pub fn to_text_with(&self, num: &dyn Fn(f64) -> String) -> String {
        let mut out = String::new();
        self.write(&mut out, 0, num);
        out.push('\n');
        out
    }

    /// Pretty text with the fixed number format.
    pub fn to_text(&self) -> String {
        self.to_text_with(&fmt4)
    }

    fn write(&self, out: &mut String, ind: usize, num: &dyn Fn(f64) -> String) {
        match self {
            J::Null => out.push_str("null"),
            J::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            J::Int(i) => out.push_str(&i.to_string()),
            J::Num(v) => out.push_str(&num(*v)),
            J::Str(s) => out.push_str(&serde_json::Value::String(s.clone()).to_string()),
            J::Arr(items) if items.is_empty() => out.push_str("[]"),
            J::Obj(m) if m.is_empty() => out.push_str("{}"),
            J::Arr(items) => {
                out.push_str("[\n");
                for (k, it) in items.iter().enumerate() {
                    pad(out, ind + 1);
                    it.write(out, ind + 1, num);
                    out.push_str(if k + 1 < items.len() { ",\n" } else { "\n" });
                }
                pad(out, ind);
                out.push(']');
            }
            J::Obj(m) => {
                out.push_str("{\n");
                for (k, (key, v)) in m.iter().enumerate() {
                    pad(out, ind + 1);
                    out.push_str(&serde_json::Value::String(key.clone()).to_string());
                    out.push_str(": ");
                    v.write(out, ind + 1, num);
                    out.push_str(if k + 1 < m.len() { ",\n" } else { "\n" });
                }
                pad(out, ind);
                out.push('}');
            }
        }
    }

    /// Numbers as [`J::to_text`] writes them: 4 decimals, not finite as null.
    pub fn as_written(&self) -> J {
        match self {
            J::Num(x) => fmt4(*x).parse().map_or(J::Null, J::Num),
            J::Arr(items) => J::Arr(items.iter().map(J::as_written).collect()),
            J::Obj(m) => J::Obj(m.iter().map(|(k, v)| (k.clone(), v.as_written())).collect()),
            other => other.clone(),
        }
    }

    /// For a writer of other JSON: numbers with 4 decimals as [`J::to_text`] writes them.
    pub fn to_value(&self) -> serde_json::Value {
        use serde_json::Value as V;
        match self.as_written() {
            J::Null => V::Null,
            J::Bool(b) => V::Bool(b),
            J::Int(i) => V::from(i),
            J::Num(v) => V::from(v),
            J::Str(s) => V::String(s),
            J::Arr(items) => items.iter().map(J::to_value).collect(),
            J::Obj(m) => V::Object(m.iter().map(|(k, v)| (k.clone(), v.to_value())).collect()),
        }
    }

    /// From parsed JSON (baseline files). Integers stay integers.
    pub fn from_value(v: &serde_json::Value) -> J {
        use serde_json::Value as V;
        match v {
            V::Null => J::Null,
            V::Bool(b) => J::Bool(*b),
            V::Number(n) => match n.as_i64() {
                Some(i) => J::Int(i),
                None => J::Num(n.as_f64().unwrap_or(f64::NAN)),
            },
            V::String(s) => J::Str(s.clone()),
            V::Array(a) => J::Arr(a.iter().map(J::from_value).collect()),
            V::Object(o) => J::Obj(
                o.iter()
                    .map(|(k, v)| (k.clone(), J::from_value(v)))
                    .collect(),
            ),
        }
    }
}

fn pad(out: &mut String, ind: usize) {
    for _ in 0..ind {
        out.push_str("  ");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_format_sorted_keys() {
        let j = J::obj([
            ("b", J::Num(1.0)),
            ("a", J::Arr(vec![J::Int(2), J::Num(-0.00001)])),
            ("c", J::str("x\"y")),
        ]);
        assert_eq!(
            j.to_text(),
            "{\n  \"a\": [\n    2,\n    0.0000\n  ],\n  \"b\": 1.0000,\n  \"c\": \"x\\\"y\"\n}\n"
        );
    }

    #[test]
    fn as_written_equals_the_text_read_again() {
        let j = J::obj([
            (
                "a",
                J::Arr(vec![J::Num(0.00004), J::Num(-0.00001), J::Num(12.34566)]),
            ),
            ("b", J::Num(f64::NAN)),
            ("c", J::Int(3)),
        ]);
        let read: serde_json::Value = serde_json::from_str(&j.to_text()).expect("JSON");
        assert_eq!(j.as_written(), J::from_value(&read));
        assert_eq!(j.to_value(), read);
        assert_ne!(j, j.as_written());
    }

    #[test]
    fn non_finite_numbers_become_null() {
        assert_eq!(fmt4(f64::NAN), "null");
        assert_eq!(fmt4(f64::INFINITY), "null");
        assert_eq!(fmt4(12.34566), "12.3457");
    }
}
