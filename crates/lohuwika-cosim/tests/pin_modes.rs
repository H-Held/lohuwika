// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#243: pin modes `dac` and `touch`. The conformance vectors through the receive
//! checks of the engine, and faulty `analog` messages in a CBOR session.
#![allow(clippy::unwrap_used)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use lohuwika_cosim::config;
use lohuwika_cosim::protocol::{
    agree, capability_of, check_pin, check_time, decode, message_type, not_agreed, Incoming,
    ProtocolError, MAX_TIME,
};
use lohuwika_cosim::session::Session;
use lohuwika_cosim::value::{from_cbor, from_json, to_cbor, Value};

fn text(v: &Value, key: &str) -> Option<String> {
    match v.get(key)? {
        Value::Text(t) => Some(t.clone()),
        other => panic!("{key}: {other:?}"),
    }
}

fn uint(v: &Value, key: &str) -> u64 {
    match v.get(key) {
        Some(Value::Uint(n)) => *n,
        other => panic!("{key}: {other:?}"),
    }
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    let Some(Value::List(l)) = v.get(key) else {
        panic!("{key}")
    };
    l.iter()
        .map(|x| match x {
            Value::Text(t) => t.clone(),
            other => panic!("{key}: {other:?}"),
        })
        .collect()
}

/// The receive checks in the order of the client (`Session::recv`, `Session::advance`).
/// Messages to the endpoint use the same field, pin and time checks.
fn receive(v: &Value) -> Result<(), ProtocolError> {
    let m = v.get("message").expect("valid test data");
    let to_engine = text(v, "receiver").expect("valid test data") == "engine";
    let state = text(v, "state").expect("valid test data");
    let ty = message_type(m)?;
    if state != if to_engine { "running" } else { "idle" } {
        return Err(ProtocolError::unexpected(ty, &state));
    }
    if let Some(cap) = capability_of(ty) {
        if !strings(v, "agreed").iter().any(|a| a == cap) {
            return Err(not_agreed(ty, cap));
        }
    }
    let (t, pin, want) = match decode(ty, m)? {
        Incoming::Analog { t, pin, .. } => (t, pin, "dac"),
        Incoming::Edge { t, pin, .. } => (t, pin, if to_engine { "out" } else { "touch" }),
        other => panic!("unexpected {other:?}"),
    };
    let mapped = text(v.get("pins").expect("valid test data"), &pin);
    check_pin(ty, &pin, mapped.as_deref(), want, "scripted")?;
    let until = if to_engine {
        uint(v, "until")
    } else {
        MAX_TIME
    };
    check_time(t, uint(v, "t_acc"), until)
}

/// Failing cases of a vector file, and the number of cases.
fn run(vectors: &str) -> (Vec<String>, usize) {
    let mut fails = Vec::new();
    for line in vectors.lines() {
        let v = from_json(line.as_bytes()).expect("valid test data");
        let case = text(&v, "case").expect("valid test data");
        if text(&v, "kind").expect("valid test data") == "handshake" {
            let engine = strings(&v, "engine");
            let engine: Vec<&str> = engine.iter().map(String::as_str).collect();
            if agree(&engine, &strings(&v, "endpoint")) != strings(&v, "agreed") {
                fails.push(case);
            }
            continue;
        }
        let want = match v.get("expect").expect("valid test data") {
            Value::Text(a) if a == "accept" => None,
            e => Some((
                text(e, "code").expect("valid test data"),
                text(e, "text").expect("valid test data"),
            )),
        };
        let got = receive(&v).err().map(|e| (e.code.to_owned(), e.text));
        if got != want {
            fails.push(format!("{case}: {got:?}"));
        }
    }
    (fails, vectors.lines().count())
}

fn vectors(name: &str) -> String {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/protocol/conformance/"
    );
    std::fs::read_to_string(format!("{dir}{name}")).expect("valid test data")
}

#[test]
fn c9_c11_analog_and_touch_vectors() {
    assert_eq!(run(&vectors("analog.jsonl")), (Vec::new(), 25));
    assert_eq!(run(&vectors("touch.jsonl")), (Vec::new(), 12));
}

// Negative: a changed expectation is found.
#[test]
fn a_wrong_expectation_is_found() {
    let bad = vectors("analog.jsonl").replace("missing field 'volts'", "missing field 'v'");
    assert_eq!(
        run(&bad).0,
        ["volts_missing: Some((\"P0004\", \"malformed frame: missing field 'volts' in 'analog'\"))"]
    );
}

/// A CBOR endpoint: accepts the first grant, answers the second one with `answer`. Returns the
/// `bye` of the engine.
fn endpoint(listener: &TcpListener, answer: &Value) -> Value {
    let (mut s, _) = listener.accept().expect("valid test data");
    s.set_read_timeout(Some(Duration::from_secs(20)))
        .expect("valid test data");
    let send = |s: &mut TcpStream, v: &Value| {
        let body = to_cbor(v);
        let mut frame = (body.len() as u32).to_be_bytes().to_vec();
        frame.extend(body);
        s.write_all(&frame).expect("valid test data");
    };
    let mut grants = 0;
    loop {
        let mut head = [0; 4];
        s.read_exact(&mut head).expect("valid test data");
        let mut body = vec![0; u32::from_be_bytes(head) as usize];
        s.read_exact(&mut body).expect("valid test data");
        let m = from_cbor(&body).expect("valid test data");
        match message_type(&m).expect("valid test data") {
            "hello" => send(&mut s, &from_json(br#"{"type":"hello","role":"endpoint","protocol":{"min":0,"max":0},"selected":0,"software":{"name":"t","version":"1"},"capabilities":["dac"],"targets":[{"id":"t","name":"T","resolution_ps":1,"pins":[{"name":"D","modes":["dac"]}]}]}"#).expect("valid test data")),
            "advance" if grants == 0 => {
                grants = 1;
                send(&mut s, &from_json(br#"{"type":"stopped","at":1000,"reason":"horizon"}"#).expect("valid test data"));
            }
            "advance" => send(&mut s, answer),
            "bye" => return m,
            _ => {}
        }
    }
}

// NaN, infinity, a time in the past and one after the grant [1000, 2000] ps.
#[test]
fn faulty_analog_ends_the_session() {
    let analog = |t: u64, volts: f64| {
        Value::map(vec![
            ("type", Value::text("analog")),
            ("t", Value::Uint(t)),
            ("pin", Value::text("D")),
            ("on", Value::Bool(true)),
            ("volts", Value::Float(volts)),
        ])
    };
    let finite = "invalid value for 'volts' in 'analog': must be finite";
    for (message, code, why) in [
        (analog(1500, f64::NAN), "P0010", finite),
        (analog(1500, f64::INFINITY), "P0010", finite),
        (analog(1500, f64::NEG_INFINITY), "P0010", finite),
        (
            analog(999, 1.0),
            "P0003",
            "time 999 ps is before the start of the granted horizon 1000 ps",
        ),
        (
            analog(2001, 1.0),
            "P0007",
            "time 2001 ps is after the end of the granted horizon 2000 ps",
        ),
    ] {
        let listener = TcpListener::bind("127.0.0.1:0").expect("valid test data");
        let port = listener.local_addr().expect("valid test data").port();
        let peer = std::thread::spawn(move || endpoint(&listener, &message));
        let cfg = config::parse(&format!(
            "[[endpoint]]\nname = \"e0\"\naddress = \"tcp:127.0.0.1:{port}\"\n\
             [[endpoint.pin]]\npin = \"D\"\nnet = \"a\"\nmode = \"dac\"\nr_out = 1.0\n"
        ))
        .expect("valid test data");
        let mut s = Session::open(&cfg.endpoints[0], "test").expect("valid test data");
        s.advance(1000, &mut |_, _| 0.0).expect("valid test data");
        let e = s.advance(2000, &mut |_, _| 0.0).expect_err("must fail");
        assert_eq!(e.code, "E1028");
        assert_eq!(e.text, format!("endpoint e0: error {code}: {why}"));
        assert_eq!(s.t_acc, 1000);
        let bye = peer.join().expect("valid test data");
        assert_eq!(text(&bye, "code").expect("valid test data"), code);
        assert_eq!(text(&bye, "text").expect("valid test data"), why);
    }
}

// JSON has no NaN; a number beyond the range of a float is no valid JSON number here.
#[test]
fn json_volts_beyond_the_range_are_malformed() {
    let line = br#"{"type":"analog","t":1,"pin":"D","on":true,"volts":1e999}"#;
    assert_eq!(from_json(line), Err("not valid JSON"));
}
