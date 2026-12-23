// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Data model shared by both encodings (DRAFT section 4), with the JSON and CBOR codecs.

/// One protocol value. `Other` stands for anything the data model does not allow in a
/// field (byte string, null): it always gives "wrong type".
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Uint(u64),
    /// Also a negative integer (the nearest float): only `float` fields accept one.
    Float(f64),
    Text(String),
    Bool(bool),
    List(Vec<Value>),
    /// Entries in wire order.
    Map(Vec<(String, Value)>),
    Other,
}

impl Value {
    /// Map from `(key, value)` pairs.
    #[must_use]
    pub fn map(entries: Vec<(&str, Value)>) -> Self {
        Self::Map(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        )
    }

    /// Text value.
    #[must_use]
    pub fn text(s: &str) -> Self {
        Self::Text(s.to_owned())
    }

    /// Value of `key` in a map.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Self::Map(m) => m.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

/// Codec failure: the `P0004` detail (`not valid CBOR`, `CBOR tag not allowed`,
/// `not valid JSON`).
pub type Detail = &'static str;

/// Deepest nesting a decoder accepts (protects the stack).
const MAX_DEPTH: usize = 32;

// ---------------------------------------------------------------------------------- JSON

/// One JSON line without the ending `\n`.
#[must_use]
pub fn to_json(v: &Value) -> String {
    json_value(v).to_string()
}

fn json_value(v: &Value) -> serde_json::Value {
    match v {
        Value::Uint(u) => serde_json::Value::from(*u),
        Value::Float(f) => serde_json::Number::from_f64(*f)
            .map_or(serde_json::Value::Null, serde_json::Value::Number),
        Value::Text(s) => serde_json::Value::from(s.as_str()),
        Value::Bool(b) => serde_json::Value::from(*b),
        Value::List(l) => serde_json::Value::Array(l.iter().map(json_value).collect()),
        Value::Map(m) => {
            serde_json::Value::Object(m.iter().map(|(k, v)| (k.clone(), json_value(v))).collect())
        }
        Value::Other => serde_json::Value::Null,
    }
}

/// Parse one JSON line (without `\n`).
///
/// # Errors
/// `not valid JSON`.
pub fn from_json(line: &[u8]) -> Result<Value, Detail> {
    let v: serde_json::Value = serde_json::from_slice(line).map_err(|_| "not valid JSON")?;
    Ok(from_json_value(&v))
}

fn from_json_value(v: &serde_json::Value) -> Value {
    match v {
        serde_json::Value::Number(n) => {
            if let Some(u) = n.as_u64() {
                Value::Uint(u)
            } else {
                n.as_f64().map_or(Value::Other, Value::Float)
            }
        }
        serde_json::Value::String(s) => Value::Text(s.clone()),
        serde_json::Value::Bool(b) => Value::Bool(*b),
        serde_json::Value::Array(a) => Value::List(a.iter().map(from_json_value).collect()),
        serde_json::Value::Object(o) => Value::Map(
            o.iter()
                .map(|(k, v)| (k.clone(), from_json_value(v)))
                .collect(),
        ),
        serde_json::Value::Null => Value::Other,
    }
}

// ---------------------------------------------------------------------------------- CBOR

/// CBOR encoding (RFC 8949): shortest unsigned integers, float64, definite lengths.
#[must_use]
pub fn to_cbor(v: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    cbor_put(v, &mut out);
    out
}

fn cbor_head(major: u8, n: u64, out: &mut Vec<u8>) {
    let m = major << 5;
    if n < 24 {
        out.push(m | n as u8);
    } else if n <= 0xff {
        out.extend_from_slice(&[m | 24, n as u8]);
    } else if n <= 0xffff {
        out.push(m | 25);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else if n <= 0xffff_ffff {
        out.push(m | 26);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

fn cbor_put(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Uint(u) => cbor_head(0, *u, out),
        Value::Text(s) => {
            cbor_head(3, s.len() as u64, out);
            out.extend_from_slice(s.as_bytes());
        }
        Value::List(l) => {
            cbor_head(4, l.len() as u64, out);
            for x in l {
                cbor_put(x, out);
            }
        }
        Value::Map(m) => {
            cbor_head(5, m.len() as u64, out);
            for (k, x) in m {
                cbor_head(3, k.len() as u64, out);
                out.extend_from_slice(k.as_bytes());
                cbor_put(x, out);
            }
        }
        Value::Float(f) => {
            out.push(0xfb);
            out.extend_from_slice(&f.to_bits().to_be_bytes());
        }
        Value::Bool(b) => out.push(if *b { 0xf5 } else { 0xf4 }),
        Value::Other => out.push(0xf6),
    }
}

const BAD: Detail = "not valid CBOR";

/// Decode exactly one CBOR data item filling `bytes`.
///
/// # Errors
/// `not valid CBOR` (malformed, indefinite length, non-text map key, trailing bytes,
/// nesting deeper than 32) or `CBOR tag not allowed`.
pub fn from_cbor(bytes: &[u8]) -> Result<Value, Detail> {
    let mut pos = 0;
    let v = cbor_item(bytes, &mut pos, 0)?;
    if pos != bytes.len() {
        return Err(BAD);
    }
    Ok(v)
}

fn take<'a>(b: &'a [u8], pos: &mut usize, n: usize) -> Result<&'a [u8], Detail> {
    let end = pos.checked_add(n).ok_or(BAD)?;
    let s = b.get(*pos..end).ok_or(BAD)?;
    *pos = end;
    Ok(s)
}

fn cbor_arg(b: &[u8], pos: &mut usize, ai: u8) -> Result<u64, Detail> {
    Ok(match ai {
        0..=23 => u64::from(ai),
        24 => u64::from(take(b, pos, 1)?[0]),
        25 => u64::from(u16::from_be_bytes(
            take(b, pos, 2)?.try_into().map_err(|_| BAD)?,
        )),
        26 => u64::from(u32::from_be_bytes(
            take(b, pos, 4)?.try_into().map_err(|_| BAD)?,
        )),
        27 => u64::from_be_bytes(take(b, pos, 8)?.try_into().map_err(|_| BAD)?),
        _ => return Err(BAD),
    })
}

/// `2^k`, exact, for `k` in the normal range of f64.
fn pow2(k: i32) -> f64 {
    f64::from_bits(u64::try_from(k + 1023).unwrap_or(0) << 52)
}

/// IEEE half precision to f64.
fn half(h: u16) -> f64 {
    let sign = if h & 0x8000 != 0 { -1.0 } else { 1.0 };
    let exp = i32::from((h >> 10) & 0x1f);
    let frac = f64::from(h & 0x3ff);
    let mag = match exp {
        0 => frac * pow2(-24),
        31 if frac == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        e => (1.0 + frac / 1024.0) * pow2(e - 15),
    };
    sign * mag
}

fn cbor_item(b: &[u8], pos: &mut usize, depth: usize) -> Result<Value, Detail> {
    if depth > MAX_DEPTH {
        return Err(BAD);
    }
    let head = *b.get(*pos).ok_or(BAD)?;
    *pos += 1;
    let (major, ai) = (head >> 5, head & 31);
    if major == 6 {
        return Err("CBOR tag not allowed");
    }
    if major == 7 {
        return Ok(match ai {
            20 => Value::Bool(false),
            21 => Value::Bool(true),
            22 | 23 => Value::Other,
            25 => {
                let h = u16::from_be_bytes(take(b, pos, 2)?.try_into().map_err(|_| BAD)?);
                Value::Float(half(h))
            }
            26 => {
                let f = f32::from_be_bytes(take(b, pos, 4)?.try_into().map_err(|_| BAD)?);
                Value::Float(f64::from(f))
            }
            27 => {
                let f = f64::from_be_bytes(take(b, pos, 8)?.try_into().map_err(|_| BAD)?);
                Value::Float(f)
            }
            _ => return Err(BAD),
        });
    }
    let n = cbor_arg(b, pos, ai)?;
    match major {
        0 => Ok(Value::Uint(n)),
        // The number is -1 - n, which needs up to 65 bits.
        1 => Ok(Value::Float((-1 - i128::from(n)) as f64)),
        2 => {
            take(b, pos, usize::try_from(n).map_err(|_| BAD)?)?;
            Ok(Value::Other)
        }
        3 => {
            let s = take(b, pos, usize::try_from(n).map_err(|_| BAD)?)?;
            Ok(Value::Text(
                std::str::from_utf8(s).map_err(|_| BAD)?.to_owned(),
            ))
        }
        4 => {
            let n = usize::try_from(n).map_err(|_| BAD)?;
            // Every item needs at least one byte.
            if n > b.len() - *pos {
                return Err(BAD);
            }
            let mut l = Vec::with_capacity(n);
            for _ in 0..n {
                l.push(cbor_item(b, pos, depth + 1)?);
            }
            Ok(Value::List(l))
        }
        _ => {
            let n = usize::try_from(n).map_err(|_| BAD)?;
            if n > (b.len() - *pos) / 2 {
                return Err(BAD);
            }
            let mut m = Vec::with_capacity(n);
            for _ in 0..n {
                let Value::Text(k) = cbor_item(b, pos, depth + 1)? else {
                    return Err(BAD);
                };
                let v = cbor_item(b, pos, depth + 1)?;
                m.push((k, v));
            }
            Ok(Value::Map(m))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap_or(0))
            .collect()
    }

    // RFC 8949 appendix A examples.
    #[test]
    fn rfc_8949_examples_encode_and_decode() {
        for (v, h) in [
            (Value::Uint(0), "00"),
            (Value::Uint(23), "17"),
            (Value::Uint(24), "1818"),
            (Value::Uint(1000), "1903e8"),
            (Value::Uint(1_000_000), "1a000f4240"),
            (Value::Uint(1_000_000_000_000), "1b000000e8d4a51000"),
            (Value::Uint(u64::MAX), "1bffffffffffffffff"),
            (Value::Float(1.1), "fb3ff199999999999a"),
            (Value::Bool(false), "f4"),
            (Value::Bool(true), "f5"),
            (Value::text("a"), "6161"),
            (Value::text("\u{fc}"), "62c3bc"),
            (
                Value::List(vec![Value::Uint(1), Value::Uint(2), Value::Uint(3)]),
                "83010203",
            ),
            (
                Value::map(vec![("a", Value::Uint(1)), ("b", Value::Uint(2))]),
                "a2616101616202",
            ),
        ] {
            assert_eq!(to_cbor(&v), hex(h), "{h}");
            assert_eq!(from_cbor(&hex(h)), Ok(v), "{h}");
        }
        // Decoders accept half and single floats (RFC: f93c00 = 1.0, fa47c35000 = 100000.0).
        assert_eq!(from_cbor(&hex("f93c00")), Ok(Value::Float(1.0)));
        assert_eq!(from_cbor(&hex("fa47c35000")), Ok(Value::Float(100_000.0)));
        assert_eq!(from_cbor(&hex("f97c00")), Ok(Value::Float(f64::INFINITY)));
        // TC-282-1: -1 (RFC: 20) is an integer form of a float (DRAFT section 4).
        assert_eq!(from_cbor(&hex("20")), Ok(Value::Float(-1.0)));
        // Byte string, null: decoded, but no type of the data model.
        assert_eq!(from_cbor(&hex("4401020304")), Ok(Value::Other));
        assert_eq!(from_cbor(&hex("f6")), Ok(Value::Other));
    }

    #[test]
    fn malformed_cbor_is_rejected() {
        for h in [
            "",                   // nothing
            "1903",               // argument cut
            "6261",               // text cut
            "62c328",             // text not UTF-8
            "9f01ff",             // indefinite array
            "bf6161 01ff",        // indefinite map (space removed below)
            "a10101",             // map key not text
            "0000",               // trailing byte
            "1c",                 // reserved additional info
            "f8ff",               // simple value with one byte
            "9b00000000ffffffff", // array length far beyond the data
        ] {
            let bytes = hex(&h.replace(' ', ""));
            assert_eq!(from_cbor(&bytes), Err("not valid CBOR"), "{h}");
        }
        assert_eq!(from_cbor(&hex("c11a514b67b0")), Err("CBOR tag not allowed"));
        assert_eq!(
            from_cbor(&hex("a16161c100")),
            Err("CBOR tag not allowed"),
            "tag inside a map"
        );
        // Deep nesting stops at the limit instead of the stack.
        let deep = vec![0x81_u8; 100];
        assert_eq!(from_cbor(&deep), Err("not valid CBOR"));
    }

    #[test]
    fn json_types() {
        let v = from_json(br#"{"a":1,"b":1.5,"c":-1,"d":null,"e":[true,"x"],"f":3e2}"#);
        let Ok(v) = v else { panic!("{v:?}") };
        assert_eq!(v.get("a"), Some(&Value::Uint(1)));
        assert_eq!(v.get("b"), Some(&Value::Float(1.5)));
        // TC-282-2: an integer form of a float (DRAFT section 4).
        assert_eq!(v.get("c"), Some(&Value::Float(-1.0)));
        assert_eq!(v.get("d"), Some(&Value::Other));
        assert_eq!(
            v.get("e"),
            Some(&Value::List(vec![Value::Bool(true), Value::text("x")]))
        );
        assert_eq!(
            v.get("f"),
            Some(&Value::Float(300.0)),
            "exponent: not a uint"
        );
        // Times beyond 2^53 stay exact.
        assert_eq!(
            from_json(b"9223372036854775807"),
            Ok(Value::Uint(9_223_372_036_854_775_807))
        );
        assert_eq!(from_json(b"{\"a\":"), Err("not valid JSON"));
        assert_eq!(from_json(b"\xff"), Err("not valid JSON"));
        assert_eq!(
            to_json(&Value::map(vec![
                ("t", Value::Uint(5)),
                ("v", Value::Float(1.65))
            ])),
            r#"{"t":5,"v":1.65}"#
        );
    }
}
