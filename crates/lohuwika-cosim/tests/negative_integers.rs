// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#282: `float` fields accept negative integers (DRAFT section 4), `uint` fields
//! refuse them. The conformance vectors in JSON and in CBOR.

use lohuwika_cosim::protocol::{decode, message_type, Incoming, ProtocolError};
use lohuwika_cosim::value::{from_cbor, from_json, Value};

const VECTORS: &str = include_str!("../../../docs/protocol/conformance/negative-integers.jsonl");

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    match v.get(key) {
        Some(Value::Text(t)) => t,
        other => panic!("{key}: {other:?}"),
    }
}

/// The message through the field checks of the engine.
fn fields(m: &Value) -> Result<Incoming, ProtocolError> {
    decode(message_type(m)?, m)
}

fn volts(m: &Value) -> Option<f64> {
    match fields(m) {
        Ok(Incoming::Analog { volts, .. }) => volts,
        other => panic!("{other:?}"),
    }
}

/// `(case, message from JSON, message from CBOR, line)` of the accepted or refused cases.
fn cases(accepted: bool) -> Vec<(String, [Value; 2], Value)> {
    let mut out = Vec::new();
    for line in VECTORS.lines() {
        let v = from_json(line.as_bytes()).expect("JSON");
        if matches!(v.get("expect"), Some(Value::Text(t)) if t == "accept") != accepted {
            continue;
        }
        let hex = text(&v, "cbor");
        let bytes: Vec<u8> = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
            .collect();
        let both = [
            v.get("message").expect("message").clone(),
            from_cbor(&bytes).expect("CBOR"),
        ];
        out.push((text(&v, "case").to_owned(), both, v));
    }
    out
}

#[test]
fn c1_float_fields_accept_negative_integers() {
    let cases = cases(true);
    assert_eq!(cases.len(), 4);
    for (case, both, line) in cases {
        let Some(Value::Float(want)) = line.get("volts") else {
            panic!("{case}: volts")
        };
        for m in both {
            assert_eq!(volts(&m), Some(*want), "{case}");
        }
    }
    // The integer form gives the same message as the form with a fraction.
    let analog = |v: &str| {
        let line = format!(r#"{{"type":"analog","t":1000,"pin":"DAC1","on":true,"volts":{v}}}"#);
        from_json(line.as_bytes()).expect("JSON")
    };
    assert_eq!(analog("-1"), analog("-1.0"));
}

#[test]
fn c2_integer_fields_refuse_negative_integers() {
    let cases = cases(false);
    assert_eq!(cases.len(), 3);
    for (case, both, line) in cases {
        let want = line.get("expect").expect("expect");
        for m in both {
            let e = fields(&m).expect_err(&case);
            assert_eq!(
                (e.code, e.text.as_str()),
                (text(want, "code"), text(want, "text"))
            );
        }
    }
}

// Below -2^53 the nearest float counts, down to the end of both encodings.
#[test]
fn integers_beyond_the_float_precision_are_rounded_once() {
    for (json, cbor, want) in [
        (
            "-9007199254740993",
            0x20_0000_0000_0000_u64,
            -9_007_199_254_740_992.0,
        ),
        (
            "-18446744073709551616",
            u64::MAX,
            -18_446_744_073_709_551_616.0,
        ),
    ] {
        assert_eq!(from_json(json.as_bytes()), Ok(Value::Float(want)));
        let mut bytes = vec![0x3b];
        bytes.extend(cbor.to_be_bytes());
        assert_eq!(from_cbor(&bytes), Ok(Value::Float(want)));
    }
    assert_eq!(from_cbor(&[0x38]), Err("not valid CBOR"));
    // A byte string and null still have no type.
    assert_eq!(from_cbor(&[0x41, 1]), Ok(Value::Other));
    assert_eq!(from_cbor(&[0xf6]), Ok(Value::Other));
    assert_eq!(from_json(b"null"), Ok(Value::Other));
}
