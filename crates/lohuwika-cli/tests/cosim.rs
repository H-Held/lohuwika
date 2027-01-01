// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#057: `lohuwika run --cosim <file.toml> [--events <file>]` against a scripted fake
//! endpoint. Check numbers `cNN` follow `tickets/057-sil01-emulator-coupling/eval.md`.
#![allow(clippy::unwrap_used)]

#[path = "../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
mod support;

use std::collections::BTreeMap;
use std::net::TcpStream;
use std::time::{Duration, Instant};

use fake::{Fake, Record, Script};
use serde_json::{json, Value};
use support::{cli, closed_port, Run, Scratch, Table};

/// LED behind 330 Ohm on net `pin`.
const LED: &str =
    "* led\nR1 pin a 330\nD1 a 0 ledmod\n.model ledmod d(is=1e-20 n=1.8)\n.tran 1u 3m\n.end\n";

fn endpoint(name: &str, address: &str, extra: &str) -> String {
    format!(
        "[[endpoint]]\nname = \"{name}\"\naddress = \"{address}\"\nencoding = \"json\"\ntimeout_ms = 5000\n{extra}"
    )
}

fn out_pin(pin: &str, net: &str) -> String {
    format!(
        "[[endpoint.pin]]\npin = \"{pin}\"\nnet = \"{net}\"\nmode = \"out\"\nv_high = 3.3\nv_low = 0.0\nr_out = 25.0\n"
    )
}

fn in_pin(pin: &str, net: &str, low: f64, high: f64, extra: &str) -> String {
    format!(
        "[[endpoint.pin]]\npin = \"{pin}\"\nnet = \"{net}\"\nmode = \"in\"\nthreshold_low = {low:?}\nthreshold_high = {high:?}\n{extra}"
    )
}

fn edge(t: u64, pin: &str, level: u8) -> Value {
    json!({"type": "edge", "t": t, "pin": pin, "level": level})
}

/// CSV without the `# stopped at` line.
fn table(out: &str) -> Table {
    let body: String = out
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(|l| format!("{l}\n"))
        .collect();
    Table::parse(&body)
}

/// Run netlist `cir` with config `toml` (and `extra` arguments).
fn run(s: &mut Scratch, cir: &str, toml: &str, extra: &[&str]) -> Run {
    let net = s.write("c.cir", cir);
    let cfg = s.write("c.toml", toml);
    let mut args = vec!["run", net.as_str(), "--cosim", cfg.as_str()];
    args.extend_from_slice(extra);
    cli(&args)
}

/// Port of a finished fake no longer accepts connections.
fn port_closed(port: u16) -> bool {
    TcpStream::connect_timeout(
        &format!("127.0.0.1:{port}").parse().unwrap(),
        Duration::from_millis(500),
    )
    .is_err()
}

fn bye_of(rec: &Record) -> Value {
    rec.of_type("bye")
        .last()
        .map(|v| (*v).clone())
        .unwrap_or(Value::Null)
}

// C1 (R1, R2): handshake, pin map, run to the end.
#[test]
fn c01_handshake_and_run() {
    let fake = Fake::start(Script {
        outputs: vec![edge(1_000_000_000, "LED", 1)],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
    let r = run(&mut s, LED, &toml, &[]);
    let rec = fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(r.err, "");
    let hello = &rec.received[0];
    assert_eq!(hello["type"], "hello");
    assert_eq!(hello["role"], "engine");
    assert_eq!(hello["protocol"], json!({"min": 0, "max": 0}));
    assert_eq!(
        hello["capabilities"],
        json!(["pwm", "pulses", "uart", "sample", "checkpoint"])
    );
    assert_eq!(hello["timeout_ms"], 5000);
    assert_eq!(
        rec.received[1],
        json!({"type": "pinmap", "target": "scripted", "pins": [{"pin": "LED", "node": "pin", "mode": "out"}]})
    );
    // Every advance grants more than the last t_acc, the last one reaches tstop.
    let untils: Vec<u64> = rec
        .of_type("advance")
        .iter()
        .map(|a| a["until"].as_u64().unwrap())
        .collect();
    assert!(untils.windows(2).all(|w| w[1] > w[0]), "{untils:?}");
    assert_eq!(*untils.last().unwrap(), 3_000_000_000);
    let t = table(&r.out);
    assert_eq!(*t.col("time").last().unwrap(), 3e-3);
}

// C2 (R1, negative): config without `address`.
#[test]
fn c02_config_without_address() {
    let mut s = Scratch::new();
    let toml = format!("[[endpoint]]\nname = \"u1\"\n{}", out_pin("LED", "pin"));
    let cfg_path = s.path("c.toml").to_string_lossy().into_owned();
    let r = run(&mut s, LED, &toml, &[]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("lohuwika: error E1027: {cfg_path}:1:1: missing key 'address' in [[endpoint]]\n")
    );
    assert_eq!(r.out, "");
}

/// First sample at or after `t0` where `col` reaches `level`.
fn first_reach(t: &Table, col: &str, t0: f64, level: f64) -> f64 {
    let time = t.col("time");
    let v = t.col(col);
    (0..time.len())
        .find(|&i| time[i] >= t0 && v[i] >= level)
        .map(|i| time[i])
        .unwrap()
}

// C3 (R3): edge high at 1 ms on the LED pin; v(pin) crosses 50 % of its high level at
// 1 ms within one maximum step (1 us).
#[test]
fn c03_c09_edge_drives_the_pin() {
    let fake = Fake::start(Script {
        outputs: vec![edge(1_000_000_000, "LED", 1)],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
    let ev = s.path("ev.jsonl").to_string_lossy().into_owned();
    let r = run(&mut s, LED, &toml, &["--events", &ev]);
    fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    let t = table(&r.out);
    let high = *t.col("v(pin)").last().unwrap();
    assert!(high > 3.0 && high < 3.3, "{high}");
    let cross = first_reach(&t, "v(pin)", 0.0, high / 2.0);
    assert!((1e-3..=1e-3 + 1e-6).contains(&cross), "{cross}");
    // Low before: the sample at 1 ms still has the old level.
    assert!(t.at("v(pin)", 0.999e-3).abs() < 1e-9);
    // C9 (R7): one line for the one event, time as in C3.
    let lines = std::fs::read_to_string(&ev).unwrap();
    assert_eq!(
        lines,
        "{\"endpoint\":\"u1\",\"kind\":\"edge\",\"pin\":\"LED\",\"t\":0.001,\"value\":1}\n"
    );
    let _ = std::fs::remove_file(&ev);
}

/// RC behind the pin so that the waveform depends on every edge.
const RC: &str = "* rc\nR1 pin a 1k\nC1 a 0 100n\n.tran 2u 5m\n.end\n";

// C4 (R3, negative): `pwm` 1 kHz 25 % gives the same CSV as the same edges one by one.
#[test]
fn c04_pwm_equals_single_edges() {
    let pwm = json!({"type": "pwm", "t": 1_000_000_000_u64, "channel": "t1", "pin": "LED",
                     "period_ps": 1_000_000_000_u64, "high_ps": 250_000_000_u64, "polarity": "high"});
    let a = Fake::start(Script {
        outputs: vec![pwm],
        ..Script::default()
    });
    let mut edges = Vec::new();
    for k in 0..4_u64 {
        edges.push(edge(1_000_000_000 * (k + 1), "LED", 1));
        edges.push(edge(1_000_000_000 * (k + 1) + 250_000_000, "LED", 0));
    }
    let b = Fake::start(Script {
        outputs: edges,
        ..Script::default()
    });
    let mut s = Scratch::new();
    let ra = run(
        &mut s,
        RC,
        &endpoint("u1", &a.address(), &out_pin("LED", "pin")),
        &[],
    );
    let rb = run(
        &mut s,
        RC,
        &endpoint("u1", &b.address(), &out_pin("LED", "pin")),
        &[],
    );
    a.finish();
    b.finish();
    assert_eq!(ra.code, 0, "{}", ra.err);
    assert_eq!(rb.code, 0, "{}", rb.err);
    let (ta, tb) = (table(&ra.out), table(&rb.out));
    assert_eq!(ta.col("time"), tb.col("time"));
    for (x, y) in ta.col("v(a)").iter().zip(tb.col("v(a)")) {
        assert!((x - y).abs() <= 1e-9, "{x} {y}");
    }
    // The PWM is really there: v(a) rises in each high phase.
    assert!(ta.at("v(a)", 1.25e-3) > 2.0, "{}", ta.at("v(a)", 1.25e-3));
    assert!(ta.at("v(a)", 1.99e-3) < 0.5);
}

/// Input net `in`: RC charged by a step so that it reaches 1.65 V at 2.300 ms.
const RC_IN: &str = "* rc in\nV1 src 0 pulse(0 3.3 1.606853m 1n 1n 10m 20m)\nR1 src in 1k\nC1 in 0 1u\n.tran 1u 4m\n.end\n";

fn applied_edges(rec: &Record) -> Vec<(u64, u64)> {
    rec.applied
        .iter()
        .filter(|m| m["type"] == "edge")
        .map(|m| (m["t"].as_u64().unwrap(), m["level"].as_u64().unwrap()))
        .collect()
}

// C5 (R4): crossing of 1.65 V at 2.300 ms is sent as `edge` within one max step (1 us).
#[test]
fn c05_input_crossing_is_located() {
    let fake = Fake::start(Script::default());
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &in_pin("IN", "in", 1.0, 1.65, ""));
    let r = run(&mut s, RC_IN, &toml, &[]);
    let rec = fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    let e = applied_edges(&rec);
    assert_eq!(e.len(), 1, "{e:?}");
    assert_eq!(e[0].1, 1);
    let dt = e[0].0 as f64 - 2.3e9;
    assert!(dt.abs() <= 1e6, "{} ps off", dt);
    assert_eq!(
        rec.received[1]["pins"][0],
        json!({"pin": "IN", "node": "in", "mode": "in", "v_il": 1.0, "v_ih": 1.65})
    );
}

// C6 (R4, negative): +-50 mV around 1.65 V inside the hysteresis band: no edge. Without
// the band (1.64 V / 1.66 V) the same signal does give edges.
#[test]
fn c06_noise_inside_hysteresis_sends_nothing() {
    let cir = "* noise\nV1 in 0 sin(1.65 0.05 10k)\n.tran 1u 1m\n.end\n";
    let mut counts = Vec::new();
    for (low, high) in [(1.55, 1.75), (1.64, 1.66)] {
        let fake = Fake::start(Script::default());
        let mut s = Scratch::new();
        let toml = endpoint("u1", &fake.address(), &in_pin("IN", "in", low, high, ""));
        let r = run(&mut s, cir, &toml, &[]);
        let rec = fake.finish();
        assert_eq!(r.code, 0, "{}", r.err);
        counts.push(rec.of_type("edge").len());
    }
    assert_eq!(counts[0], 0);
    assert!(counts[1] >= 18, "{counts:?}");
}

// C7 (R5 out): `uart` "A" at 115200 baud: one event with byte 0x41; the pin shows start
// bit, 8 data bits and stop bit, 8.68 us per bit within 1 %.
#[test]
fn c07_uart_output_becomes_edges() {
    let t0 = 100_000_000_u64;
    let fake = Fake::start(Script {
        outputs: vec![
            edge(50_000_000, "TX", 1),
            json!({"type": "uart", "t": t0, "pin": "TX", "baud": 115200, "format": "8N1", "data": [0x41]}),
        ],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let cir = "* tx\nR1 tx 0 10k\n.tran 0.5u 250u\n.end\n";
    let ev = s.path("ev.jsonl").to_string_lossy().into_owned();
    let r = run(
        &mut s,
        cir,
        &endpoint("u1", &fake.address(), &out_pin("TX", "tx")),
        &["--events", &ev],
    );
    fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    let lines = std::fs::read_to_string(&ev).unwrap();
    let _ = std::fs::remove_file(&ev);
    let uart: Vec<&str> = lines.lines().filter(|l| l.contains("\"uart\"")).collect();
    assert_eq!(
        uart,
        ["{\"endpoint\":\"u1\",\"kind\":\"uart\",\"pin\":\"TX\",\"t\":0.0001,\"value\":[65]}"]
    );
    // Level changes of v(tx): time of the last sample with the old level.
    let t = table(&r.out);
    let (time, v) = (t.col("time"), t.col("v(tx)"));
    let mut changes = Vec::new();
    for i in 1..time.len() {
        if (v[i] > 1.65) != (v[i - 1] > 1.65) {
            changes.push((time[i - 1], v[i] > 1.65));
        }
    }
    // 0x41 = 0100 0001, LSB first: start 0, 1,0,0,0,0,0,1,0, stop 1.
    let bit = 1.0 / 115_200.0;
    let start = t0 as f64 * 1e-12;
    let expect = [
        (0, false),
        (1, true),
        (2, false),
        (7, true),
        (8, false),
        (9, true),
    ];
    assert_eq!(changes.len(), 1 + expect.len(), "{changes:?}");
    assert!(
        (changes[0].0 - 50e-6).abs() < 1e-12 && changes[0].1,
        "idle high first"
    );
    for ((tc, level), (k, want)) in changes[1..].iter().zip(expect) {
        assert_eq!(*level, want);
        let should = start + k as f64 * bit;
        assert!(
            (tc - should).abs() <= 0.01 * bit,
            "bit {k}: {tc} vs {should}"
        );
    }
    // Per-bit time from start bit to stop bit.
    let per_bit = (changes[6].0 - changes[1].0) / 9.0;
    assert!((per_bit - 8.68e-6).abs() <= 0.01 * 8.68e-6, "{per_bit}");
}

/// PWL voltage that looks like `byte` sent at 115200 baud 8N1 from `t0`, idle high.
fn uart_pwl(byte: u8, t0: f64) -> String {
    let bit = 1.0 / 115_200.0;
    let levels = frame(byte, None, &[1]).into_iter().map(|l| l == 1);
    let mut pts = vec![(0.0, 3.3)];
    let mut last = true;
    for (k, l) in levels.enumerate() {
        if l != last {
            let t = t0 + k as f64 * bit;
            pts.push((t, if last { 3.3 } else { 0.0 }));
            pts.push((t + 10e-9, if l { 3.3 } else { 0.0 }));
            last = l;
        }
    }
    let body: Vec<String> = pts.iter().map(|(t, v)| format!("{t:e} {v}")).collect();
    format!(
        "* uart in\nV1 src 0 pwl({})\nR1 src rx 100\nC1 rx 0 1n\n.tran 0.5u 200u\n.end\n",
        body.join(" ")
    )
}

// C17 (R5, negative) and R5 in (positive): the same UART-like waveform gives a `uart`
// byte only when the pin has `uart_baud`; without it, edges and no `uart`.
#[test]
fn c17_uart_input_only_with_uart_baud() {
    let cir = uart_pwl(0x41, 20e-6);
    let mut recs = Vec::new();
    for extra in ["", "uart_baud = 115200\n"] {
        let fake = Fake::start(Script::default());
        let mut s = Scratch::new();
        let toml = endpoint("u1", &fake.address(), &in_pin("IN", "rx", 1.0, 2.3, extra));
        let r = run(&mut s, &cir, &toml, &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        recs.push(fake.finish());
    }
    assert!(recs[0].of_type("uart").is_empty());
    assert!(
        recs[0].of_type("edge").len() >= 5,
        "{:?}",
        recs[0].of_type("edge")
    );
    let u = recs[1].of_type("uart");
    assert_eq!(u.len(), 1, "{u:?}");
    assert_eq!(u[0]["data"], json!([65]));
    assert_eq!(u[0]["baud"], 115200);
    assert_eq!(u[0]["format"], "8N1");
    let dt = u[0]["t"].as_u64().unwrap() as f64 - 20e6;
    assert!(dt.abs() <= 1e6, "start bit {dt} ps off");
    assert!(
        recs[1].of_type("edge").is_empty(),
        "UART pin sends no edges"
    );
}

/// Edge of endpoint B at 1.0003 ms: inside a window, not on a window end.
const B_EDGE: u64 = 1_000_300_000;

/// LED pin of endpoint B drives net `drv`, which is the input of endpoint A.
const LOCKSTEP: &str = "* lockstep\nR1 drv 0 1k\n.tran 1u 2m\n.end\n";

fn lockstep(a_first: bool) -> (Run, Record, Record) {
    let a = Fake::start(Script {
        capabilities: vec!["pwm", "pulses", "uart", "sample", "checkpoint"],
        ..Script::default()
    });
    let b = Fake::start(Script {
        capabilities: vec!["pwm", "pulses", "uart", "sample", "checkpoint"],
        outputs: vec![edge(B_EDGE, "LED", 1)],
        ..Script::default()
    });
    let ea = endpoint("a", &a.address(), &in_pin("IN", "drv", 1.0, 2.0, ""));
    let eb = endpoint("b", &b.address(), &out_pin("LED", "drv"));
    let toml = if a_first {
        format!("{ea}\n{eb}")
    } else {
        format!("{eb}\n{ea}")
    };
    let mut s = Scratch::new();
    let r = run(&mut s, LOCKSTEP, &toml, &[]);
    (r, a.finish(), b.finish())
}

// C8 (R6): endpoint A ran past the early stop of B; its input from B's edge lies before
// the time it was granted. A goes back by `restore` and gets the input in time; the CSV
// equals the run in the order B, A (no rollback) within 1e-9 V.
#[test]
fn c08_rollback_with_restore() {
    let (r1, a1, _) = lockstep(true);
    let (r2, a2, _) = lockstep(false);
    assert_eq!(r1.code, 0, "{}", r1.err);
    assert_eq!(r2.code, 0, "{}", r2.err);
    assert!(!a1.of_type("restore").is_empty(), "A got restore");
    assert!(
        a2.of_type("restore").is_empty(),
        "order B, A needs no restore"
    );
    let (e1, e2) = (applied_edges(&a1), applied_edges(&a2));
    assert_eq!(e1, e2);
    assert_eq!(e1.len(), 1);
    assert!(e1[0].0 > B_EDGE && e1[0].0 <= B_EDGE + 1_000_000, "{e1:?}");
    let (t1, t2) = (table(&r1.out), table(&r2.out));
    assert_eq!(t1.col("time"), t2.col("time"));
    for (x, y) in t1.col("v(drv)").iter().zip(t2.col("v(drv)")) {
        assert!((x - y).abs() <= 1e-9);
    }
    assert!(r1.err.is_empty(), "{}", r1.err);
}

// C8 without `checkpoint`: no restore possible, the input goes out late with a notice.
#[test]
fn c08_without_checkpoint_input_is_late() {
    let a = Fake::start(Script::default());
    let b = Fake::start(Script {
        outputs: vec![edge(B_EDGE, "LED", 1)],
        ..Script::default()
    });
    let toml = format!(
        "{}\n{}",
        endpoint("a", &a.address(), &in_pin("IN", "drv", 1.0, 2.0, "")),
        endpoint("b", &b.address(), &out_pin("LED", "drv"))
    );
    let mut s = Scratch::new();
    let r = run(&mut s, LOCKSTEP, &toml, &[]);
    let (ra, _) = (a.finish(), b.finish());
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(ra.of_type("restore").is_empty());
    assert!(
        r.err
            .starts_with("lohuwika: notice: cosim: a.IN: input sent late at "),
        "{}",
        r.err
    );
    assert_eq!(applied_edges(&ra).len(), 1);
}

// C18 (R6, negative): the input event lies exactly at the new t_acc: no restore.
#[test]
fn c18_input_at_t_acc_needs_no_restore() {
    let fake = Fake::start(Script {
        capabilities: vec!["pwm", "pulses", "uart", "sample", "checkpoint"],
        outputs: vec![edge(1_000_000_000, "LED", 1)],
        ..Script::default()
    });
    let cir = "* ramp\nV1 in 0 pwl(0 0 2m 3.3)\nR1 pin 0 1k\n.tran 10u 2m\n.end\n";
    let pins = format!(
        "{}{}",
        out_pin("LED", "pin"),
        in_pin("IN", "in", 1.0, 1.65, "")
    );
    let mut s = Scratch::new();
    let r = run(&mut s, cir, &endpoint("u1", &fake.address(), &pins), &[]);
    let rec = fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(rec.of_type("restore").is_empty());
    assert_eq!(applied_edges(&rec), [(1_000_000_000, 1)]);
}

// LoHuWiKa#153 C1, C2: while the test holds the port nobody can listen on it, and a
// connection is refused.
#[test]
fn closed_port_stays_closed() {
    let closed = closed_port();
    let address = ("127.0.0.1", closed.port);
    assert!(std::net::TcpListener::bind(address).is_err());
    let e = TcpStream::connect(address).unwrap_err();
    assert_eq!(e.kind(), std::io::ErrorKind::ConnectionRefused);
}

// C12: the fake offers protocol 99 only: E1021, the fake gets `bye` with P0001.
#[test]
fn c12_no_common_version() {
    let fake = Fake::start(Script {
        protocol: (99, 99),
        ..Script::default()
    });
    let mut s = Scratch::new();
    let r = run(
        &mut s,
        LED,
        &endpoint("u1", &fake.address(), &out_pin("LED", "pin")),
        &[],
    );
    let rec = fake.finish();
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1021: endpoint u1: protocol 99 not supported, engine supports 0\n"
    );
    assert_eq!(r.out, "");
    assert_eq!(
        bye_of(&rec),
        json!({"type": "bye", "reason": "error", "code": "P0001",
               "text": "no common protocol version: engine supports 0..0, endpoint supports 99..99"})
    );
}

// C13 and C20: the fake stops answering; timeout 500 ms: E1022 within 2 s, partial CSV
// with `# stopped at`, the fake gets `bye` P0006 and the connection closes.
#[test]
fn c13_c20_timeout() {
    let fake = Fake::start(Script {
        silent_after: Some(3),
        ..Script::default()
    });
    let port = fake.port;
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"))
        .replace("timeout_ms = 5000", "timeout_ms = 500");
    let started = Instant::now();
    let r = run(&mut s, LED, &toml, &[]);
    let took = started.elapsed();
    let rec = fake.finish();
    assert!(took < Duration::from_secs(2), "{took:?}");
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1022: endpoint u1: no reply within 500 ms\n"
    );
    let last = r.out.lines().last().unwrap();
    assert!(
        last.starts_with("# stopped at ") && last.ends_with(" s"),
        "{last}"
    );
    let t = table(&r.out);
    let at: f64 = last["# stopped at ".len()..last.len() - 2].parse().unwrap();
    assert!(at > 0.0);
    assert!(*t.col("time").last().unwrap() <= at);
    assert_eq!(
        bye_of(&rec),
        json!({"type": "bye", "reason": "error", "code": "P0006",
               "text": "timeout: no reply to 'advance' within 500 ms"})
    );
    assert!(rec.closed);
    assert!(rec.close_after.unwrap() <= Duration::from_secs(1));
    assert!(port_closed(port));
}

// C14: the fake ends with `bye` P0014: E1023 with code and text, partial CSV.
#[test]
fn c14_endpoint_bye_with_code() {
    let text = "endpoint error: EMU012: ADC channel 0 has no mapped node";
    let fake = Fake::start(Script {
        bye_at: Some((
            1_000_000_000,
            json!({"type": "bye", "reason": "error", "code": "P0014", "text": text}),
        )),
        ..Script::default()
    });
    let mut s = Scratch::new();
    let r = run(
        &mut s,
        LED,
        &endpoint("u1", &fake.address(), &out_pin("LED", "pin")),
        &[],
    );
    let rec = fake.finish();
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("lohuwika: error E1023: endpoint u1 stopped: P0014 {text}\n")
    );
    assert!(r.out.lines().last().unwrap().starts_with("# stopped at "));
    assert!(rec.closed);
}

/// LoHuWiKa#147: endpoint e0 answers the first `advance` with `stopped` and `last_words` in
/// one write and closes. e1 answers its first `advance` only after that, so the close lies
/// before the engine sends the inputs of the second window (10 edges per window) to e0.
fn run_with_last_words(last_words: &str) -> Run {
    let gate = std::sync::Arc::default();
    let e0 = Fake::start(Script {
        last_words: Some((last_words.to_owned(), std::sync::Arc::clone(&gate))),
        ..Script::default()
    });
    let e1 = Fake::start(Script {
        wait_for: Some(gate),
        ..Script::default()
    });
    let pin = in_pin("IN", "in", 1.0, 2.0, "");
    let toml = endpoint("e0", &e0.address(), &pin) + &endpoint("e1", &e1.address(), &pin);
    let cir = "* clock\nV1 in 0 pulse(0 3.3 0 1n 1n 99n 200n)\nR1 in 0 1k\n.tran 1u 100u\n.end\n";
    let r = run(&mut Scratch::new(), cir, &toml, &[]);
    assert_eq!(e0.finish().of_type("advance").len(), 1);
    assert_eq!(
        bye_of(&e1.finish()),
        json!({"type": "bye", "reason": "done"})
    );
    assert_eq!(r.code, 1);
    // Partial CSV up to the accepted time, the end of the first window.
    let last = r.out.lines().last().unwrap();
    let at = last.strip_prefix("# stopped at ").unwrap();
    let at: f64 = at.strip_suffix(" s").unwrap().parse().unwrap();
    assert!(at > 0.0 && at < 10e-6, "{at}");
    assert!(*table(&r.out).col("time").last().unwrap() <= at);
    r
}

const LOST: &str = "lohuwika: error E1028: endpoint e0: connection lost: ";
const WAITING: &str =
    "lohuwika: error E1028: endpoint e0: connection lost while waiting for a reply to 'advance'\n";

/// Text of a failed receive for each of the last words of `run_with_last_words`.
const LAST_WORDS: [(&str, &str); 3] = [
    ("", WAITING),
    (
        "{\"type\":\"bye\"}\n",
        "lohuwika: error E1028: endpoint e0: error P0004: malformed frame: missing field 'reason' in 'bye'\n",
    ),
    ("{\"type\":\"b", WAITING),
];

/// LoHuWiKa#168: the endpoint sends the last words on the first `advance`, reads the second
/// and closes. Every send of the engine succeeds, its read finds the last words and the end:
/// on every system the text of a failed receive.
#[test]
fn close_after_advance_gives_the_receive_text() {
    for _ in 0..20 {
        for (last_words, want) in LAST_WORDS {
            let e0 = Fake::start(Script {
                last_words: Some((last_words.to_owned(), std::sync::Arc::default())),
                close_on_advance: Some(2),
                ..Script::default()
            });
            let pin = in_pin("IN", "in", 1.0, 2.0, "");
            let toml = endpoint("e0", &e0.address(), &pin);
            let cir =
                "* clock\nV1 in 0 pulse(0 3.3 0 1n 1n 99n 200n)\nR1 in 0 1k\n.tran 1u 100u\n.end\n";
            let r = run(&mut Scratch::new(), cir, &toml, &[]);
            assert_eq!(e0.finish().of_type("advance").len(), 2);
            assert_eq!(r.code, 1);
            assert_eq!(r.err, want, "{last_words:?}");
        }
    }
}

// 147 C1, C2: the `bye` is reported, not the failed send. Windows drops received data on a
// TCP reset: there E1028 is allowed (edge case in rd.md of 147).
#[test]
fn bye_before_a_failed_send_is_reported() {
    let text = "endpoint error: EMU012: broken";
    let error = json!({"type": "bye", "reason": "error", "code": "P0014", "text": text});
    let done = json!({"type": "bye", "reason": "done"});
    for _ in 0..20 {
        for (bye, want) in [
            (&error, format!("P0014 {text}")),
            (&done, "done".to_owned()),
        ] {
            let r = run_with_last_words(&format!("{bye}\n"));
            if !(cfg!(windows) && r.err.starts_with(LOST)) {
                assert_eq!(
                    r.err,
                    format!("lohuwika: error E1023: endpoint e0 stopped: {want}\n")
                );
            }
        }
    }
}

// 147 C3, C4 (negative): closed without `bye` or with broken data: E1028 as before.
#[test]
fn close_without_bye_is_a_lost_connection() {
    for (last_words, received) in LAST_WORDS {
        let r = run_with_last_words(last_words);
        // TC-168-1: the send after the close may still succeed, the OS decides (Windows: 11 of
        // 40 runs, Linux: 1 of 600 in CI, LoHuWiKa#168); then the read finds the last words
        // and the end. Exactly the send text or the receive text of these last words.
        assert!(
            lost_send_or_receive(&r.err, received),
            "{last_words:?}: {}",
            r.err
        );
    }
}

/// TC-168-1: the text of a failed send or `received`, nothing else. Linux: the send fails
/// with exactly `Broken pipe`; elsewhere with one line of reason.
fn lost_send_or_receive(err: &str, received: &str) -> bool {
    let sent = err.strip_prefix(LOST).and_then(|e| e.strip_suffix('\n'));
    let sent = sent.is_some_and(|reason| {
        if cfg!(target_os = "linux") {
            reason == "Broken pipe (os error 32)"
        } else {
            !reason.is_empty() && !reason.contains('\n')
        }
    });
    sent || err == received
}

// TC-168-1: the check of other systems still finds a wrong code, a missing endpoint name,
// a missing reason or success.
#[test]
fn lost_send_or_receive_takes_only_the_two_texts() {
    let reason = if cfg!(target_os = "linux") {
        "Broken pipe (os error 32)"
    } else {
        "An existing connection was forcibly closed by the remote host. (os error 10054)"
    };
    let malformed = LAST_WORDS[1].1;
    assert!(lost_send_or_receive(&format!("{LOST}{reason}\n"), WAITING));
    assert!(lost_send_or_receive(WAITING, WAITING));
    assert!(lost_send_or_receive(malformed, malformed));
    let mut wrong = vec![
        String::new(),
        format!("{LOST}\n"),
        format!("{LOST}{reason}"),
        format!("{LOST}{reason}\nmore\n"),
        WAITING.replace("E1028", "E1023"),
        WAITING.replace("endpoint e0: ", ""),
        format!("{LOST}{reason}\n").replace("E1028", "E1023"),
        format!("{LOST}{reason}\n").replace("e0", "e1"),
        WAITING.replace("'advance'", "'hello'"),
        // The receive text of other last words.
        malformed.to_owned(),
    ];
    if cfg!(target_os = "linux") {
        wrong.push(format!("{LOST}Connection reset by peer (os error 104)\n"));
    }
    for wrong in wrong {
        assert!(!lost_send_or_receive(&wrong, WAITING), "{wrong}");
    }
}

// C15: unknown pin, unknown net, two drivers on one net.
#[test]
fn c15_pin_and_net_errors() {
    // E1024: the fake has no pin PB9.
    let fake = Fake::start(Script::default());
    let mut s = Scratch::new();
    let r = run(
        &mut s,
        LED,
        &endpoint("u1", &fake.address(), &out_pin("PB9", "pin")),
        &[],
    );
    let rec = fake.finish();
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1024: endpoint u1: unknown pin 'PB9'\n"
    );
    assert_eq!(r.out, "");
    assert_eq!(bye_of(&rec)["type"], "bye");
    assert!(rec.of_type("pinmap").is_empty(), "no pin map sent");

    // E1025: net not in the netlist; nothing is connected.
    let fake = Fake::start(Script::default());
    let r = run(
        &mut s,
        LED,
        &endpoint("u1", &fake.address(), &out_pin("LED", "nope")),
        &[],
    );
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1025: cosim pin LED: unknown net 'nope'\n"
    );
    drop(fake);

    // E1026: two out pins on one net.
    let fake = Fake::start(Script::default());
    let pins = format!("{}{}", out_pin("LED", "pin"), out_pin("TX", "pin"));
    let r = run(&mut s, LED, &endpoint("u1", &fake.address(), &pins), &[]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1026: net 'pin' driven by two endpoint pins (u1.LED, u1.TX)\n"
    );
    drop(fake);
}

// C19 (R7, negative): without --events no events file is written; --events without
// --cosim is a usage error.
#[test]
fn c19_no_events_file_without_option() {
    let fake = Fake::start(Script {
        outputs: vec![edge(1_000_000_000, "LED", 1)],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let r = run(
        &mut s,
        LED,
        &endpoint("u1", &fake.address(), &out_pin("LED", "pin")),
        &[],
    );
    fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    let dir = s.path("");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["c.cir", "c.toml"]);
    let net = s.write("x.cir", LED);
    let r = cli(&["run", &net, "--events", "ev.jsonl"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error: option --events needs --cosim\nRun 'lohuwika --help' for usage.\n"
    );
}

const ADC_PIN: &str = "[[endpoint.pin]]\npin = \"PC0\"\nnet = \"in\"\nmode = \"adc\"\n";

// A `sample` on an `adc` pin gets the node voltage at its time.
#[test]
fn adc_sample_gets_the_node_voltage() {
    let fake = Fake::start(Script {
        pins: vec![("PC0", vec!["adc"])],
        samples: vec![(500_000_000, "PC0"), (1_500_000_000, "PC0")],
        ..Script::default()
    });
    let cir = "* adc\nV1 in 0 pwl(0 0 2m 2)\n.tran 10u 2m\n.end\n";
    let toml = endpoint("u1", &fake.address(), ADC_PIN);
    let mut s = Scratch::new();
    let r = run(&mut s, cir, &toml, &[]);
    let rec = fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(rec.values.len(), 2);
    for (v, want) in rec.values.iter().zip([0.5, 1.5]) {
        assert!((v["volts"].as_f64().unwrap() - want).abs() < 1e-9, "{v}");
        assert_eq!(v["type"], "value");
    }
    // Negative: no `sample` capability offered: the adc pin is refused before the run.
    let fake = Fake::start(Script {
        pins: vec![("PC0", vec!["adc"])],
        capabilities: vec!["pwm"],
        ..Script::default()
    });
    let toml = endpoint("u1", &fake.address(), ADC_PIN);
    let r = run(&mut s, cir, &toml, &[]);
    fake.finish();
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1029: endpoint u1: pin 'PC0' needs capability 'sample', which the endpoint does not offer\n"
    );
}

// The engine checks the messages of the endpoint: an edge before t_acc is P0003, E1028.
#[test]
fn endpoint_protocol_error_is_answered_with_bye() {
    let fake = Fake::start(Script {
        outputs: vec![edge(1_000_000_000, "LED", 1), edge(1_000_000_000, "TX", 7)],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let pins = format!("{}{}", out_pin("LED", "pin"), out_pin("TX", "a"));
    let r = run(&mut s, LED, &endpoint("u1", &fake.address(), &pins), &[]);
    let rec = fake.finish();
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1028: endpoint u1: error P0010: invalid value for 'level' in 'edge': must be 0 or 1\n"
    );
    assert_eq!(
        bye_of(&rec),
        json!({"type": "bye", "reason": "error", "code": "P0010",
               "text": "invalid value for 'level' in 'edge': must be 0 or 1"})
    );
}

/// `pwm` at 0.1 ms on LED (net `p`) and TX (net `n`), period 100 us, 1 kOhm loads.
fn complementary_pwm(high_ps: u64, dead_ps: u64, polarity: &str) -> (Run, Record) {
    let fake = Fake::start(Script {
        outputs: vec![
            json!({"type": "pwm", "t": 100_000_000, "channel": "t1", "pin": "LED", "pin_n": "TX",
                   "period_ps": 100_000_000, "high_ps": high_ps, "dead_ps": dead_ps,
                   "polarity": polarity}),
        ],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let cir = "* half bridge\nR1 p 0 1k\nR2 n 0 1k\n.tran 1u 1m\n.end\n";
    let pins = format!("{}{}", out_pin("LED", "p"), out_pin("TX", "n"));
    let r = run(&mut s, cir, &endpoint("u1", &fake.address(), &pins), &[]);
    (r, fake.finish())
}

/// Smallest and largest value of `col` after the first edge of the `pwm` (0.101 ms).
fn range_after_start(t: &Table, col: &str) -> (f64, f64) {
    let pairs = t.col("time").iter().zip(t.col(col));
    let after = pairs.filter(|(&time, _)| time >= 0.101e-3).map(|(_, &v)| v);
    after.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    })
}

// LoHuWiKa#145 C1 to C3: `pwm` with dead time at 100 % and 0 % gives constant levels.
#[test]
fn pwm_dead_time_limits_are_constant() {
    let high = 3.3 * 1000.0 / 1025.0;
    for (high_ps, polarity, p, n) in [
        (100_000_000, "high", high, 0.0),
        (0, "high", 0.0, high),
        (100_000_000, "low", 0.0, high),
        (0, "low", high, 0.0),
    ] {
        let (r, _) = complementary_pwm(high_ps, 10_000_000, polarity);
        assert_eq!(r.code, 0, "{}", r.err);
        let t = table(&r.out);
        for (col, want) in [("v(p)", p), ("v(n)", n)] {
            let (lo, hi) = range_after_start(&t, col);
            assert!(
                (lo - want).abs() < 1e-9 && (hi - want).abs() < 1e-9,
                "{high_ps} {polarity} {col}: {lo} to {hi}, not {want}"
            );
        }
    }
}

// LoHuWiKa#145 C4, C5 (negative): at 50 % the pins still switch with the dead time between
// them; a dead time above half the period is refused.
#[test]
fn pwm_dead_time_between_the_limits_and_too_long() {
    let (r, _) = complementary_pwm(50_000_000, 10_000_000, "high");
    assert_eq!(r.code, 0, "{}", r.err);
    let t = table(&r.out);
    // Period from 0.2 ms: p on 10 to 50 us, n on 60 to 100 us.
    for (us, p, n) in [
        (205.0, false, false),
        (230.0, true, false),
        (255.0, false, false),
        (280.0, false, true),
    ] {
        assert_eq!(t.at("v(p)", us * 1e-6) > 1.65, p, "p at {us} us");
        assert_eq!(t.at("v(n)", us * 1e-6) > 1.65, n, "n at {us} us");
    }
    let (r, rec) = complementary_pwm(100_000_000, 50_000_001, "high");
    assert_eq!(r.code, 1);
    let text = "invalid value for 'dead_ps' in 'pwm': must be at most 50000000";
    assert_eq!(
        r.err,
        format!("lohuwika: error E1028: endpoint u1: error P0010: {text}\n")
    );
    assert_eq!(
        bye_of(&rec),
        json!({"type": "bye", "reason": "error", "code": "P0010", "text": text})
    );
}

/// Change of a complementary `pwm` (period 100 us, 50 %) at `t` to `high_ps`; dead time
/// `dead_ps`, `between` the outputs before `t`. Time of the first rise of `rises` and the last fall of `falls` at or after `t`.
fn pwm_change(
    t: u64,
    high_ps: u64,
    dead_ps: u64,
    between: &[Value],
    falls: &str,
    rises: &str,
) -> (f64, f64) {
    let pwm = |t: u64, high_ps: u64| {
        json!({"type": "pwm", "t": t, "channel": "t1", "pin": "LED", "pin_n": "TX",
               "period_ps": 100_000_000, "high_ps": high_ps, "dead_ps": dead_ps,
               "polarity": "high"})
    };
    let mut outputs = vec![pwm(100_000_000, 50_000_000)];
    outputs.extend_from_slice(between);
    outputs.push(pwm(t, high_ps));
    let fake = Fake::start(Script {
        outputs,
        ..Script::default()
    });
    let mut s = Scratch::new();
    let cir = "* half bridge\nR1 p 0 1k\nR2 n 0 1k\n.tran 1u 1m\n.end\n";
    let pins = format!("{}{}", out_pin("LED", "p"), out_pin("TX", "n"));
    let r = run(&mut s, cir, &endpoint("u1", &fake.address(), &pins), &[]);
    fake.finish();
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let table = table(&r.out);
    let time = table.col("time");
    let from = t as f64 / 1e12 - 1e-12;
    // First sample from `t` on with the pin above (`high`) or below half the level.
    let first = |col: &str, high: bool| {
        let mut at = time.iter().zip(table.col(col));
        let hit = at.find(|(&s, &v)| s > from && (v > 1.6) == high);
        *hit.unwrap().0
    };
    (first(falls, false), first(rises, true))
}

// LoHuWiKa#149 C1, C2, and C5 (negative: dead time 0): 50 % to 100 % while `pin_n` is on, to
// 0 % while `pin` is on.
#[test]
fn pwm_change_to_a_limit_keeps_the_dead_time() {
    for (t, high_ps, falls, rises) in [
        (380_000_000, 100_000_000, "v(n)", "v(p)"),
        (330_000_000, 0, "v(p)", "v(n)"),
    ] {
        for dead_ps in [5_000_000, 0] {
            let (off, on) = pwm_change(t, high_ps, dead_ps, &[], falls, rises);
            let (off, gap) = (off - t as f64 / 1e12, on - off);
            assert!((0.0..1e-7).contains(&off), "{high_ps} {dead_ps}: off {off}");
            let want = dead_ps as f64 / 1e12;
            assert!((gap - want).abs() < 1e-7, "{high_ps} {dead_ps}: gap {gap}");
        }
    }
}

// LoHuWiKa#155 F5 (negative): an `edge` on one of the pins ends the running pair, the next
// `pwm` does not wait.
#[test]
fn pwm_after_an_edge_does_not_wait() {
    let between = [edge(330_000_000, "LED", 0)];
    let (off, on) = pwm_change(331_000_000, 0, 5_000_000, &between, "v(p)", "v(n)");
    assert!(
        (on - off).abs() < 1e-7 && (on - 331e-6).abs() < 1e-7,
        "{off} {on}"
    );
}

/// Two `pwm` of LED (net `p`) and TX (net `n`), at 0.1 and 0.33 ms, dead time 5 us: CSV.
/// Each: `pin`, `pin_n`, `high_ps`, polarity. Period 100 us.
fn two_pwm(messages: [(&str, &str, u64, &str); 2]) -> Table {
    let mut t = 100_000_000_u64;
    let mut outputs = Vec::new();
    for (pin, pin_n, high_ps, polarity) in messages {
        outputs.push(
            json!({"type": "pwm", "t": t, "channel": "t1", "pin": pin, "pin_n": pin_n,
            "period_ps": 100_000_000, "high_ps": high_ps, "dead_ps": 5_000_000,
            "polarity": polarity}),
        );
        t += 230_000_000;
    }
    let fake = Fake::start(Script {
        outputs,
        ..Script::default()
    });
    let mut s = Scratch::new();
    let cir = "* half bridge\nR1 p 0 1k\nR2 n 0 1k\n.tran 1u 1m\n.end\n";
    let pins = format!("{}{}", out_pin("LED", "p"), out_pin("TX", "n"));
    let r = run(&mut s, cir, &endpoint("u1", &fake.address(), &pins), &[]);
    fake.finish();
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    table(&r.out)
}

// LoHuWiKa#158 C1: 0 % of one polarity, 100 % of the other: same levels, no edge at the
// second message.
#[test]
fn t158_c1_polarity_with_the_same_levels() {
    for (first, second, p_high) in [("high", "low", false), ("low", "high", true)] {
        let t = two_pwm([("LED", "TX", 0, first), ("LED", "TX", 100_000_000, second)]);
        for (col, high) in [("v(p)", p_high), ("v(n)", !p_high)] {
            let after = t.col("time").iter().zip(t.col(col));
            let mut after = after.filter(|(&time, _)| time > 0.101e-3);
            assert!(after.all(|(_, &v)| (v > 1.6) == high), "{first} {col}");
        }
    }
}

// LoHuWiKa#158 C2: LED is on at 0.33 ms; with the pins exchanged TX turns on after the dead
// time, by 100 % as `pin`. 0 % leaves LED on.
#[test]
fn t158_c2_exchanged_pins_keep_the_dead_time() {
    let half = ("LED", "TX", 50_000_000, "high");
    let t = two_pwm([half, ("TX", "LED", 100_000_000, "high")]);
    let levels = |us: f64| (t.at("v(p)", us * 1e-6) > 1.6, t.at("v(n)", us * 1e-6) > 1.6);
    assert_eq!(levels(329.9), (true, false));
    assert_eq!(levels(330.1), (false, false));
    assert_eq!(levels(334.9), (false, false));
    assert_eq!(levels(335.1), (false, true));
    let t = two_pwm([half, ("TX", "LED", 0, "high")]);
    for us in [329.9, 330.1, 340.0, 900.0] {
        assert!(t.at("v(p)", us * 1e-6) > 1.6, "{us}");
        assert!(t.at("v(n)", us * 1e-6) < 1.6, "{us}");
    }
}

/// Longest time of [`run_limited`] and [`run_parts`]. They need less than 0.1 s; a wait for an
/// endpoint ends after 5 s with E1022.
const LIMIT: Duration = Duration::from_secs(20);

/// [`run`] as a process of its own with a time limit: a run that hangs is killed and fails
/// the test (LoHuWiKa#144).
fn run_limited(s: &mut Scratch, cir: &str, toml: &str, extra: &[&str]) -> Run {
    try_limited(s, cir, toml, extra, LIMIT).unwrap_or_else(|e| panic!("{e}"))
}

/// The same with the time limit `limit`; the error tells how far the killed run came.
fn try_limited(
    s: &mut Scratch,
    cir: &str,
    toml: &str,
    extra: &[&str],
    limit: Duration,
) -> Result<Run, String> {
    let net = s.write("c.cir", cir);
    let cfg = s.write("c.toml", toml);
    let (out, err) = (s.write("out", ""), s.write("err", ""));
    let start = Instant::now();
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["run", net.as_str(), "--cosim", cfg.as_str()])
        .args(extra)
        .stdout(std::fs::File::create(&out).unwrap())
        .stderr(std::fs::File::create(&err).unwrap())
        .spawn()
        .unwrap();
    let started = start.elapsed();
    let read = |path: &str| std::fs::read_to_string(path).unwrap();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return Ok(Run {
                code: status.code().unwrap_or(-1),
                out: read(&out),
                err: read(&err),
            });
        }
        if start.elapsed() > limit {
            child.kill().unwrap();
            child.wait().unwrap();
            return Err(format!(
                "no end within {limit:?}: {extra:?}\n{cir}process started after {started:.3?}, \
                 {} bytes of CSV, standard error: {:?}",
                read(&out).len(),
                read(&err)
            ));
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// LoHuWiKa#390: a run that hangs tells where it stood.
#[test]
fn t390_a_run_that_hangs_tells_where_it_stood() {
    let fake = Fake::start(Script {
        silent_after: Some(2),
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
    let limit = Duration::from_secs(1);
    let e = try_limited(&mut s, &rc_tran("1u 200u"), &toml, &[], limit);
    let e = e.err().expect("killed");
    assert!(e.starts_with("no end within 1s: []\n* rc\n"), "{e}");
    assert!(e.contains(" bytes of CSV, standard error: \""), "{e}");
    let seen = fake.finish().progress();
    assert!(seen.starts_with("connected after "), "{seen}");
    // `hello`, `pinmap` and the third `advance`, which got no answer.
    assert!(seen.contains(", 5 messages, longest wait "), "{seen}");
    let last = seen.lines().last().expect("line");
    assert!(last.contains("\"type\":\"advance\""), "{seen}");
    // Nobody came.
    assert_eq!(Record::default().progress(), "no connection");
}

/// RC behind the pin with the given `.tran` values.
fn rc_tran(tran: &str) -> String {
    format!("* rc\nR1 pin a 1k\nC1 a 0 1n\n.tran {tran}\n.end\n")
}

fn untils(rec: &Record) -> Vec<u64> {
    rec.of_type("advance")
        .iter()
        .map(|a| a["until"].as_u64().unwrap())
        .collect()
}

/// The run ended at `stop` (text of the last CSV time) and the endpoint got the horizon
/// `stop_ps` and `bye` `done`.
fn assert_ended(what: &str, r: &Run, rec: &Record, stop: &str, stop_ps: u64) {
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{what}");
    let last = r.out.lines().last().unwrap().split(',').next().unwrap();
    assert_eq!(last, stop, "{what}");
    let u = untils(rec);
    assert_eq!(*u.last().unwrap(), stop_ps, "{what}");
    assert_eq!(
        bye_of(rec),
        json!({"type": "bye", "reason": "done"}),
        "{what}"
    );
}

// LoHuWiKa#144 C1 (R1): the last engine step can end up to 1e-14 s before the stop time; the
// run ends all the same. Last two: stop 0.005 ps after a whole ps; a step below 1e-14 s.
#[test]
fn t144_c1_run_ends_at_the_stop_time() {
    for (tran, stop, stop_ps) in [
        ("1u 200u", "0.0002", 200_000_000),
        ("10n 3u", "3e-06", 3_000_000),
        ("10u 10m", "0.01", 10_000_000_000),
        ("10n 3.3u", "3.3e-06", 3_300_000),
        ("1n 1000.005p", "1.000005e-09", 1001),
        ("10f 5p", "4.99e-12", 5),
    ] {
        for extra in [&[][..], &["--fixed-step"]] {
            let fake = Fake::start(Script::default());
            let mut s = Scratch::new();
            let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
            let r = run_limited(&mut s, &rc_tran(tran), &toml, extra);
            assert_ended(
                &format!("{tran} {extra:?}"),
                &r,
                &fake.finish(),
                stop,
                stop_ps,
            );
        }
    }
}

// LoHuWiKa#144 C1 (R1): two endpoints, the first one with an early stop in the last window.
#[test]
fn t144_c1_two_endpoints_end_at_the_stop_time() {
    let a = Fake::start(Script {
        outputs: vec![edge(199_999_999, "LED", 1)],
        ..Script::default()
    });
    let b = Fake::start(Script::default());
    let mut s = Scratch::new();
    let toml = format!(
        "{}{}",
        endpoint("u1", &a.address(), &out_pin("LED", "pin")),
        endpoint("u2", &b.address(), &in_pin("IN", "a", 1.0, 2.3, ""))
    );
    let r = run_limited(&mut s, &rc_tran("1u 200u"), &toml, &[]);
    for f in [a, b] {
        assert_ended("two endpoints", &r, &f.finish(), "0.0002", 200_000_000);
    }
}

// LoHuWiKa#144 C1 (R1): a UART frame on an input pin is still open at the stop time, or ends
// less than 1e-14 s after an engine step (falling edge at 40 us, 9.5 bits = 100 us).
#[test]
fn t144_c1_open_uart_frame_does_not_hang() {
    for (src, baud, tran, stop, stop_ps, notices) in [
        (
            "sin(1.65 1.65 10k)",
            9600,
            "1u 200u",
            "0.0002",
            200_000_000,
            0,
        ),
        (
            "pwl(0 3 400u -17)",
            95_000,
            "1u 300u",
            "0.0003",
            300_000_000,
            1,
        ),
    ] {
        let fake = Fake::start(Script::default());
        let mut s = Scratch::new();
        let uart = format!("uart_baud = {baud}\n");
        let toml = endpoint("u1", &fake.address(), &in_pin("IN", "rx", 1.0, 2.3, &uart));
        let cir = format!("* rx\nV1 rx 0 {src}\nR1 rx 0 1k\n.tran {tran}\n.end\n");
        let mut r = run_limited(&mut s, &cir, &toml, &["--fixed-step"]);
        let rec = fake.finish();
        // The line stays low: the frame that ends has no stop bit.
        assert_eq!(r.err.lines().count(), notices, "{}", r.err);
        assert!(r.err.lines().all(|l| l
            .starts_with("lohuwika: notice: cosim: u1.IN: UART frame at 0.0000")
            && l.ends_with(" s dropped (stop bit or parity wrong)")));
        r.err.clear();
        assert_ended(src, &r, &rec, stop, stop_ps);
        assert!(rec.of_type("uart").is_empty());
    }
}

// LoHuWiKa#144 C2 (R2): an output event at the last ps of a stop time between two ps.
#[test]
fn t144_c2_event_at_the_last_ps() {
    for extra in [None, Some("--fixed-step")] {
        let fake = Fake::start(Script {
            outputs: vec![edge(333_334, "LED", 1)],
            ..Script::default()
        });
        let mut s = Scratch::new();
        let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
        let ev = s.write("ev.jsonl", "");
        let mut args = vec!["--events", ev.as_str()];
        args.extend(extra);
        let r = run_limited(&mut s, &rc_tran("1n 0.3333333333333u"), &toml, &args);
        let rec = fake.finish();
        assert_ended("last ps", &r, &rec, "3.333333333e-07", 333_334);
        assert_eq!(
            std::fs::read_to_string(&ev).unwrap(),
            "{\"endpoint\":\"u1\",\"kind\":\"edge\",\"pin\":\"LED\",\"t\":3.33334e-7,\"value\":1}\n"
        );
    }
}

// LoHuWiKa#144 C3 (R1, negative): no reply to the last of the 200 `advance` messages.
#[test]
fn t144_c3_no_reply_in_the_last_window() {
    let fake = Fake::start(Script {
        silent_after: Some(199),
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"))
        .replace("timeout_ms = 5000", "timeout_ms = 200");
    let r = run_limited(&mut s, &rc_tran("1u 200u"), &toml, &[]);
    let rec = fake.finish();
    assert_eq!(*untils(&rec).last().unwrap(), 200_000_000);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1022: endpoint u1: no reply within 200 ms\n"
    );
    assert_eq!(bye_of(&rec)["code"], "P0006");
}

// LoHuWiKa#144 C4 (R2, negative): an event 1 ps after the last horizon stays P0007.
#[test]
fn t144_c4_event_after_the_last_ps() {
    let fake = Fake::start(Script {
        // Sent as it is on the `advance` that reaches 333334 ps.
        bye_at: Some((333_334, edge(333_335, "LED", 1))),
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
    let r = run_limited(&mut s, &rc_tran("1n 0.3333333333333u"), &toml, &[]);
    let rec = fake.finish();
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1028: endpoint u1: error P0007: time 333335 ps is after the end of the granted horizon 333334 ps\n"
    );
    assert_eq!(bye_of(&rec)["code"], "P0007");
}

// LoHuWiKa#144 C5 (R3): runs that ended before keep their windows: one `advance` per step,
// none after an early stop at the stop time itself.
#[test]
fn t144_c5_windows_unchanged() {
    for (tran, stop, stop_ps, windows) in [
        ("1u 1m", "0.001", 1_000_000_000, 1000),
        ("1u 3m", "0.003", 3_000_000_000, 3000),
        ("1u 200u", "0.0002", 200_000_000, 200),
    ] {
        let fake = Fake::start(Script {
            outputs: vec![edge(stop_ps, "LED", 1)],
            ..Script::default()
        });
        let mut s = Scratch::new();
        let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
        let r = run_limited(&mut s, &rc_tran(tran), &toml, &[]);
        let rec = fake.finish();
        assert_ended(tran, &r, &rec, stop, stop_ps);
        assert_eq!(untils(&rec).len(), windows, "{tran}");
    }
}

/// Edge at 1 us, then one `pulses` message whose line is longer than a write buffer (8 KiB).
fn long_events() -> Vec<Value> {
    let items: Vec<Value> = (0..1000).map(|k| json!([(k + 1) % 2, 100_000])).collect();
    vec![
        edge(1_000_000, "LED", 1),
        json!({"type": "pulses", "t": 2_000_000, "channel": "t1", "pin": "LED", "items": items, "idle": 0}),
    ]
}

// LoHuWiKa#146 C2 (R1): a writable events file holds every event, also more than one write
// buffer of them.
#[test]
fn t146_c2_all_events_are_in_the_file() {
    let fake = Fake::start(Script {
        outputs: long_events(),
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
    let ev = s.write("ev.jsonl", "");
    let r = run_limited(&mut s, &rc_tran("1u 300u"), &toml, &["--events", &ev]);
    let rec = fake.finish();
    assert_ended("long line", &r, &rec, "0.0003", 300_000_000);
    let items = vec!["[1,100000],[0,100000]"; 500].join(",");
    assert_eq!(
        std::fs::read_to_string(&ev).unwrap(),
        format!(
            "{{\"endpoint\":\"u1\",\"kind\":\"edge\",\"pin\":\"LED\",\"t\":1e-6,\"value\":1}}\n\
             {{\"endpoint\":\"u1\",\"kind\":\"pulses\",\"pin\":\"LED\",\"t\":2e-6,\"value\":{{\"channel\":\"t1\",\"idle\":0,\"items\":[{items}]}}}}\n"
        )
    );
}

/// Events file of a run with one `pwm` message (plus the fields `more`).
fn pwm_line(more: &Value) -> String {
    let mut pwm = json!({"type": "pwm", "t": 100_000_000_u64, "channel": "t1", "pin": "LED",
                         "period_ps": 100_000_000_u64, "high_ps": 50_000_000_u64, "polarity": "high"});
    for (k, v) in more.as_object().unwrap() {
        pwm[k] = v.clone();
    }
    let fake = Fake::start(Script {
        outputs: vec![pwm],
        ..Script::default()
    });
    let mut s = Scratch::new();
    let pins = format!("{}{}", out_pin("LED", "pin"), out_pin("TX", "tx"));
    let toml = endpoint("u1", &fake.address(), &pins);
    let cir = rc_tran("1u 300u").replace(".tran", "R2 tx 0 1k\n.tran");
    let ev = s.write("ev.jsonl", "");
    let r = run_limited(&mut s, &cir, &toml, &["--events", &ev]);
    fake.finish();
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{more}");
    std::fs::read_to_string(&ev).unwrap()
}

// LoHuWiKa#146 C3 (R2): `dead_ps` other than 0 is in the events file, with and without `pin_n`.
#[test]
fn t146_c3_dead_ps_is_logged() {
    assert_eq!(
        pwm_line(&json!({"dead_ps": 10_000_000, "pin_n": "TX"})),
        "{\"endpoint\":\"u1\",\"kind\":\"pwm\",\"pin\":\"LED\",\"t\":0.0001,\"value\":{\"channel\":\"t1\",\"dead_ps\":10000000,\"high_ps\":50000000,\"period_ps\":100000000,\"pin_n\":\"TX\",\"polarity\":\"high\"}}\n"
    );
    assert_eq!(
        pwm_line(&json!({"dead_ps": 10_000_000})),
        "{\"endpoint\":\"u1\",\"kind\":\"pwm\",\"pin\":\"LED\",\"t\":0.0001,\"value\":{\"channel\":\"t1\",\"dead_ps\":10000000,\"high_ps\":50000000,\"period_ps\":100000000,\"polarity\":\"high\"}}\n"
    );
}

// LoHuWiKa#146 C4 (R2, negative): no `dead_ps` in the events file when it is 0 or not sent.
#[test]
fn t146_c4_dead_ps_0_is_not_logged() {
    for more in [json!({"dead_ps": 0, "pin_n": "TX"}), json!({"pin_n": "TX"})] {
        assert_eq!(
            pwm_line(&more),
            "{\"endpoint\":\"u1\",\"kind\":\"pwm\",\"pin\":\"LED\",\"t\":0.0001,\"value\":{\"channel\":\"t1\",\"high_ps\":50000000,\"period_ps\":100000000,\"pin_n\":\"TX\",\"polarity\":\"high\"}}\n",
            "{more}"
        );
    }
}

/// One endpoint of a LoHuWiKa#148 run: name, script, pins of the config.
type Part = (&'static str, Script, String);

const CHECKPOINT: [&str; 5] = ["pwm", "pulses", "uart", "sample", "checkpoint"];

/// Endpoint with the outputs LED and TX, the input IN and the `adc` pin PC0.
fn part(name: &'static str, checkpoint: bool, pins: String) -> Part {
    let script = Script {
        capabilities: CHECKPOINT[..4 + usize::from(checkpoint)].to_vec(),
        pins: vec![
            ("LED", vec!["out"]),
            ("TX", vec!["out"]),
            ("IN", vec!["in"]),
            ("PC0", vec!["adc"]),
        ],
        ..Script::default()
    };
    (name, script, pins)
}

fn adc_pin(net: &str) -> String {
    ADC_PIN.replace("\"in\"", &format!("\"{net}\""))
}

/// Run `parts` in the given order; the records follow the names. The run ended well.
fn run_parts(cir: &str, parts: &[&Part]) -> (Run, String, BTreeMap<&'static str, Record>) {
    let mut s = Scratch::new();
    let mut toml = String::new();
    let mut fakes = Vec::new();
    for (name, script, pins) in parts {
        let fake = Fake::start(script.clone());
        toml += &endpoint(name, &fake.address(), pins);
        fakes.push((*name, fake));
    }
    let ev = s.write("ev.jsonl", "");
    let r = try_limited(
        &mut s,
        cir,
        &toml,
        &["--fixed-step", "--events", &ev],
        LIMIT,
    );
    let recs: BTreeMap<_, _> = fakes.into_iter().map(|(n, f)| (n, f.finish())).collect();
    let r = r.unwrap_or_else(|e| {
        let seen = recs
            .iter()
            .map(|(n, rec)| format!("\n{n}: {}", rec.progress()));
        panic!("{e}{}", seen.collect::<String>())
    });
    assert_eq!(r.code, 0, "{}", r.err);
    for rec in recs.values() {
        assert_eq!(bye_of(rec), json!({"type": "bye", "reason": "done"}));
    }
    let mut lines: Vec<String> = std::fs::read_to_string(&ev)
        .unwrap()
        .lines()
        .map(str::to_owned)
        .collect();
    lines.sort();
    (r, lines.join("\n"), recs)
}

/// Every order of `0..n`.
fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![Vec::new()];
    }
    let mut all = Vec::new();
    for short in orders(n - 1) {
        for k in 0..n {
            let mut order = short.clone();
            order.insert(k, n - 1);
            all.push(order);
        }
    }
    all
}

/// Run `parts` in every order. All have `checkpoint`: CSV, events, inputs and `sample` answers
/// are the same each time, without a notice. Returns the last run.
fn same_in_every_order(cir: &str, parts: &[Part]) -> (Run, BTreeMap<&'static str, Record>) {
    let mut first: Option<(Run, String, BTreeMap<&'static str, Record>)> = None;
    for order in orders(parts.len()) {
        let listed: Vec<&Part> = order.iter().map(|&k| &parts[k]).collect();
        let got = run_parts(cir, &listed);
        assert_eq!(got.0.err, "", "{order:?}");
        if let Some(want) = &first {
            for (name, rec) in &got.2 {
                assert_eq!(
                    rec.kept_values, want.2[name].kept_values,
                    "{order:?} {name}"
                );
                assert_eq!(rec.applied, want.2[name].applied, "{order:?} {name}");
            }
            assert_eq!(got.1, want.1, "events {order:?}");
            assert_eq!(got.0.out, want.0.out, "CSV {order:?}");
        } else {
            first = Some(got);
        }
    }
    let (r, _, recs) = first.unwrap();
    (r, recs)
}

/// `(t, volts)` of the answers that stayed valid.
fn kept(rec: &Record) -> Vec<(u64, f64)> {
    rec.kept_values
        .iter()
        .map(|v| (v["t"].as_u64().unwrap(), v["volts"].as_f64().unwrap()))
        .collect()
}

/// Net `drv` driven by endpoint B, windows of 10 us.
const GOAL: &str = "* goal\nR1 drv 0 1k\n.tran 10u 1m\n.end\n";

/// A samples `drv` at `samples`, B sets it high at `t`.
fn goal(checkpoint_a: bool, samples: &[u64], t: u64) -> [Part; 2] {
    let mut a = part("a", checkpoint_a, adc_pin("drv"));
    a.1.samples = samples.iter().map(|&t| (t, "PC0")).collect();
    let mut b = part("b", true, out_pin("LED", "drv"));
    b.1.outputs = vec![edge(t, "LED", 1)];
    [a, b]
}

// LoHuWiKa#148 C1 (R2): A samples at 108 us a net that B sets high at 103 us.
#[test]
fn t148_c1_sample_after_an_edge_of_another_endpoint() {
    let parts = goal(true, &[108_000_000], 103_000_000);
    for order in [[0, 1], [1, 0]] {
        let (r, _, recs) = run_parts(GOAL, &order.map(|k| &parts[k]));
        let last = recs["a"].values.last().unwrap();
        assert_eq!(last["t"], 108_000_000);
        let volts = last["volts"].as_f64().unwrap();
        assert!((volts - 3.2195).abs() < 1e-3, "{order:?}: {volts}");
        assert_eq!(r.err, "", "{order:?}");
    }
    same_in_every_order(GOAL, &parts);
}

// LoHuWiKa#148 C2 (R1): checkpoints per endpoint. Only A offers it and has an input.
#[test]
fn t148_c2_checkpoint_only_where_agreed() {
    let a = part("a", true, in_pin("IN", "drv", 1.0, 2.0, ""));
    let mut b = part("b", false, out_pin("LED", "drv"));
    b.1.outputs = vec![edge(103_000_000, "LED", 1)];
    for parts in [[&a, &b], [&b, &a]] {
        let (r, _, recs) = run_parts(GOAL, &parts);
        assert_eq!(r.err, "");
        assert!(!recs["a"].of_type("checkpoint").is_empty());
        assert!(recs["b"].of_type("checkpoint").is_empty());
        let e = applied_edges(&recs["a"]);
        assert_eq!(e.len(), 1, "{e:?}");
        assert!((103_000_000..=103_001_000).contains(&e[0].0), "{e:?}");
    }
}

// LoHuWiKa#148 C3 (R3, negative): A cannot go back: one notice, also after several samples.
#[test]
fn t148_c3_notice_without_checkpoint() {
    let mut parts = goal(false, &[108_000_000, 109_000_000, 208_000_000], 103_000_000);
    parts[1].1.outputs.push(edge(203_000_000, "LED", 0));
    let (r, _, recs) = run_parts(GOAL, &[&parts[0], &parts[1]]);
    assert_eq!(
        r.err,
        "lohuwika: notice: cosim: a.PC0: sample answered before an output event at 0.000103 s (no checkpoint)\n"
    );
    assert!(recs["a"].of_type("checkpoint").is_empty());
    assert_eq!(recs["a"].values.len(), 3);
    // B first: A is granted 103 us only, nothing to report.
    let (r, _, recs) = run_parts(GOAL, &[&parts[1], &parts[0]]);
    assert_eq!(r.err, "");
    assert!((kept(&recs["a"])[0].1 - 3.2195).abs() < 1e-3);
}

// LoHuWiKa#148 C4 (R4, negative): one endpoint with only `out` pins gets no `checkpoint`; the
// same run as without the capability. With an `adc` pin it gets one (R1).
#[test]
fn t148_c4_one_endpoint_with_outputs_only() {
    let mut out = Vec::new();
    for checkpoint in [true, false] {
        let mut a = part("a", checkpoint, out_pin("LED", "drv"));
        a.1.outputs = vec![edge(103_000_000, "LED", 1), edge(407_000_000, "LED", 0)];
        let (r, events, recs) = run_parts(GOAL, &[&a]);
        assert!(recs["a"].of_type("checkpoint").is_empty());
        out.push((r.out, r.err, events, recs["a"].received[1..].to_vec()));
    }
    assert_eq!(out[0], out[1]);
    let a = part("a", true, adc_pin("drv"));
    let (_, _, recs) = run_parts(GOAL, &[&a]);
    assert_eq!(recs["a"].of_type("checkpoint").len(), 100);
    assert!(recs["a"].of_type("restore").is_empty());
}

// LoHuWiKa#148 C5 (R2, negative): B's edge after or at the sample time: A's 0 V is right, with
// and without `checkpoint`.
#[test]
fn t148_c5_edge_after_or_at_the_sample() {
    for checkpoint in [true, false] {
        for t in [108_000_000, 109_000_000] {
            let parts = goal(checkpoint, &[108_000_000], t);
            for order in [[0, 1], [1, 0]] {
                let (r, _, recs) = run_parts(GOAL, &order.map(|k| &parts[k]));
                assert_eq!(r.err, "", "{checkpoint} {t} {order:?}");
                let kept = kept(&recs["a"]);
                assert_eq!(kept.len(), 1);
                assert!(kept[0].1.abs() < 1e-9, "{kept:?}");
            }
        }
    }
}

/// Two RC nets: `x` and `y`, each driven by one endpoint; `s` is a 10 kHz sine.
const TWO_NETS: &str = "* two nets\nR1 p x 1k\nC1 x 0 10n\nR2 q y 1k\nR3 y x 10k\nC2 y 0 10n\nV1 s 0 sin(0 1 10k)\n.tran 10u 1m\n.end\n";

// LoHuWiKa#148 (R2): three endpoints, two early stops in one window, `in` and `adc` pins on the
// same endpoint: the same run in all 6 orders.
#[test]
fn t148_three_endpoints_in_every_order() {
    let mut a = part("a", true, in_pin("IN", "x", 1.0, 2.0, "") + &adc_pin("y"));
    a.1.samples = [102, 105, 108, 116, 209, 210]
        .map(|us| (us * 1_000_000, "PC0"))
        .to_vec();
    let mut b = part("b", true, out_pin("LED", "p"));
    b.1.outputs = vec![edge(107_000_000, "LED", 1), edge(210_000_000, "LED", 0)];
    let mut c = part("c", true, out_pin("LED", "q") + &adc_pin("x"));
    c.1.outputs = vec![edge(103_000_000, "LED", 1), edge(206_000_000, "LED", 0)];
    c.1.samples = vec![(101_000_000, "PC0"), (109_000_000, "PC0")];
    let (r, recs) = same_in_every_order(TWO_NETS, &[a, b, c]);
    assert_eq!(applied_edges(&recs["a"]).len(), 2);
    // Every answer is the voltage of the final run (CSV: 10 digits).
    let t = table(&r.out);
    for (name, col, n) in [("a", "v(y)", 6), ("c", "v(x)", 2)] {
        let kept = kept(&recs[name]);
        assert_eq!(kept.len(), n, "{name}");
        for (ps, volts) in kept {
            let want = t.at(col, ps as f64 * 1e-12);
            assert!((volts - want).abs() < 1e-8, "{name} {ps}: {volts} {want}");
        }
    }
}

// LoHuWiKa#148 (R2): the answer at 102 us is 0.1176 V in the first engine run (step to 110 us)
// and 0.1249 V in the run that lands on B's edge at 103 us. From 0.121 V on A sets its pin
// 0.5 us later: an earlier stop that only the second run has.
#[test]
fn t148_earlier_stop_in_the_second_run() {
    let mut a = part("a", true, out_pin("LED", "p") + &adc_pin("s"));
    a.1.samples = vec![(102_000_000, "PC0")];
    a.1.on_sample = Some((0.121, 500_000, "LED"));
    let mut b = part("b", true, out_pin("LED", "q"));
    b.1.outputs = vec![edge(103_000_000, "LED", 1)];
    // Goes past both stops; its input follows A's pin.
    let mut c = part("c", true, in_pin("IN", "p", 1.0, 2.0, "") + &adc_pin("q"));
    c.1.samples = vec![(102_700_000, "PC0"), (104_000_000, "PC0")];
    let (_, recs) = same_in_every_order(TWO_NETS, &[a, b, c]);
    let first = recs["a"].values.first().unwrap()["volts"].as_f64().unwrap();
    assert!(first < 0.121, "{first}");
    assert!(kept(&recs["a"])[0].1 > 0.121);
    let e = applied_edges(&recs["c"]);
    assert_eq!(e.len(), 1, "{e:?}");
    assert!((102_500_000..102_600_000).contains(&e[0].0), "{e:?}");
    let c = kept(&recs["c"]);
    assert!(c[0].1 < 0.1 && c[1].1 > 2.9, "{c:?}");
}

// LoHuWiKa#148 (R2): a chain through two endpoints inside one window: C's edge is A's input, A
// answers on its pin, B reads that pin.
#[test]
fn t148_chain_inside_one_window() {
    let mut a = part(
        "a",
        true,
        in_pin("IN", "q", 1.0, 2.0, "") + &out_pin("LED", "p"),
    );
    a.1.on_edge = Some((2_000_000, "LED"));
    let mut b = part("b", true, adc_pin("p"));
    b.1.samples = vec![(104_000_000, "PC0"), (108_000_000, "PC0")];
    let mut c = part("c", true, out_pin("LED", "q"));
    c.1.outputs = vec![edge(103_000_000, "LED", 1)];
    let (_, recs) = same_in_every_order(TWO_NETS, &[a, b, c]);
    let b = kept(&recs["b"]);
    assert!(b[0].1 < 0.1 && b[1].1 > 2.5, "{b:?}");
}

// LoHuWiKa#148 (R1, R3): A and C offer `checkpoint`, B does not. B stands first: it keeps its
// late sample with a notice, A and C get the right values.
#[test]
fn t148_one_endpoint_without_checkpoint() {
    let mut parts = goal(true, &[108_000_000], 103_000_000).to_vec();
    let mut late = part("late", false, adc_pin("drv"));
    late.1.samples = vec![(108_000_000, "PC0")];
    parts.insert(0, late);
    for order in [[0, 1, 2], [0, 2, 1]] {
        let (r, _, recs) = run_parts(GOAL, &order.map(|k| &parts[k]));
        assert_eq!(
            r.err,
            "lohuwika: notice: cosim: late.PC0: sample answered before an output event at 0.000103 s (no checkpoint)\n"
        );
        assert!((kept(&recs["a"])[0].1 - 3.2195).abs() < 1e-3);
        assert!(kept(&recs["late"])[0].1.abs() < 1e-9);
    }
}

// LoHuWiKa#148 (R2, LoHuWiKa#144): the last window has an early stop, an event at the stop time
// and a sample at the stop time.
#[test]
fn t148_last_window() {
    let mut parts = goal(true, &[998_000_000, 1_000_000_000], 995_000_000);
    parts[1].1.outputs.push(edge(1_000_000_000, "LED", 0));
    let (r, recs) = same_in_every_order(GOAL, &parts);
    let last = r.out.lines().last().unwrap();
    assert!(last.starts_with("0.001,"), "{last}");
    let kept = kept(&recs["a"]);
    assert_eq!(kept.len(), 2);
    assert!(kept.iter().all(|v| (v.1 - 3.2195).abs() < 1e-3), "{kept:?}");
}

// LoHuWiKa#148 (negative): B comes 1 ps earlier after every `restore`. The run ends all the
// same, after a bounded number of tries.
#[test]
fn t148_endpoint_that_does_not_repeat() {
    let sine = "V1 s 0 sin(0 1 10k)\n.tran 10u 1m";
    let cir = GOAL.replace(".tran 10u 1m", sine);
    let mut b = part("b", true, out_pin("LED", "drv") + &adc_pin("s"));
    b.1.samples = vec![(102_000_000, "PC0")];
    b.1.outputs = vec![edge(103_000_000, "LED", 1)];
    b.1.creep = true;
    let (r, _, recs) = run_parts(&cir, &[&b]);
    assert_eq!(r.err, "");
    let n = recs["b"].of_type("restore").len();
    assert!((1..=64).contains(&n), "{n}");
}

/// `/dev/full` exists only on Linux. The same error path with an injected writer runs on
/// every system: unit tests of `src/cosim_cmd.rs`.
#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    const NO_SPACE: &str = "lohuwika: error E1027: cannot write events file /dev/full: No space left on device (os error 28)\n";

    /// Run with `--events /dev/full` against `script`.
    fn run_full(script: Script) -> (Run, Record) {
        let fake = Fake::start(script);
        let mut s = Scratch::new();
        let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
        let r = run_limited(
            &mut s,
            &rc_tran("1u 300u"),
            &toml,
            &["--events", "/dev/full"],
        );
        (r, fake.finish())
    }

    // LoHuWiKa#146 C1 (R1, negative): one short event (fails only at the flush at the end) and
    // more than one write buffer (fails during the run): one E1027, no CSV, `bye`.
    #[test]
    fn t146_c1_full_device() {
        for outputs in [vec![edge(1_000_000, "LED", 1)], long_events()] {
            let n = outputs.len();
            let (r, rec) = run_full(Script {
                outputs,
                ..Script::default()
            });
            assert_eq!((r.code, r.err.as_str()), (1, NO_SPACE), "{n} events");
            assert_eq!(r.out, "", "{n} events");
            assert_eq!(*untils(&rec).last().unwrap(), 300_000_000);
            assert_eq!(bye_of(&rec), json!({"type": "bye", "reason": "done"}));
        }
    }

    // LoHuWiKa#146 (R1, negative): the co-simulation fails too: its error first, its CSV stays.
    #[test]
    fn t146_c1_full_device_after_e1023() {
        let (r, rec) = run_full(Script {
            outputs: vec![edge(1_000_000, "LED", 1)],
            bye_at: Some((
                200_000_000,
                json!({"type": "bye", "reason": "error", "code": "P0014", "text": "endpoint error: EMU012: crashed"}),
            )),
            ..Script::default()
        });
        assert_eq!(r.code, 1);
        assert_eq!(
            r.err,
            format!("lohuwika: error E1023: endpoint u1 stopped: P0014 endpoint error: EMU012: crashed\n{NO_SPACE}")
        );
        assert!(r
            .out
            .lines()
            .last()
            .unwrap()
            .starts_with("# stopped at 0.000199"));
        assert!(rec.closed);
    }

    // LoHuWiKa#146 (R3): nothing to write, nothing lost: no error.
    #[test]
    fn t146_full_device_without_events() {
        let (r, rec) = run_full(Script::default());
        assert_ended("no events", &r, &rec, "0.0003", 300_000_000);
    }
}

/// Net `drv` driven by an `out` pin, pulled low.
const BITBANG: &str = "* bitbang\nR1 drv 0 1k\n.tran 1u 300u\n.end\n";
/// Start of the first frame of LoHuWiKa#154.
const FRAME: u64 = 50_000_000;

/// Line levels of one UART frame, LSB first; `parity` and `stops` follow the data bits.
fn frame(byte: u8, parity: Option<u8>, stops: &[u8]) -> Vec<u8> {
    let mut levels = vec![0];
    levels.extend((0..8).map(|k| byte >> k & 1));
    levels.extend(parity);
    levels.extend(stops);
    levels
}

/// LED high from 1 us, then `levels` bit by bit from `t0` at 115200 baud, then high.
fn bit_edges(levels: &[u8], t0: u64) -> Vec<Value> {
    let mut outs = vec![edge(1_000_000, "LED", 1)];
    let mut last = 1;
    for (k, &l) in levels.iter().chain(&[1]).enumerate() {
        if l != last {
            let t = t0 + k as u64 * 1_000_000_000_000 / 115_200;
            outs.push(edge(t, "LED", l));
            last = l;
        }
    }
    outs
}

fn uart_pin(format: &str) -> String {
    let extra = format!("uart_baud = 115200\nuart_format = \"{format}\"\n");
    in_pin("IN", "drv", 1.0, 2.0, &extra)
}

/// Bytes the endpoint keeps.
fn kept_bytes(rec: &Record) -> Vec<u64> {
    let uart = rec.applied.iter().filter(|m| m["type"] == "uart");
    uart.flat_map(|m| m["data"].as_array().unwrap())
        .map(|b| b.as_u64().unwrap())
        .collect()
}

/// `outputs` on LED, read by IN on the same net: as one endpoint, and as two endpoints in
/// both orders, each with and without `checkpoint`. `check` gets the name of the case,
/// `checkpoint`, the run, the events and the record of the reader.
fn every_reader(
    cir: &str,
    format: &str,
    outputs: &[Value],
    check: impl Fn(&str, bool, &Run, &str, &Record),
) {
    for cp in [true, false] {
        let mut one = part("a", cp, out_pin("LED", "drv") + &uart_pin(format));
        one.1.outputs = outputs.to_vec();
        let reader = part("a", cp, uart_pin(format));
        let mut sender = part("b", cp, out_pin("LED", "drv"));
        sender.1.outputs = outputs.to_vec();
        let cases: [(&str, Vec<&Part>); 3] = [
            ("one endpoint", vec![&one]),
            ("reader first", vec![&reader, &sender]),
            ("sender first", vec![&sender, &reader]),
        ];
        for (name, parts) in cases {
            let (r, events, recs) = run_parts(cir, &parts);
            let what = format!("{name}, checkpoint {cp}\n{}", r.err);
            check(&what, cp, &r, &events, &recs["a"]);
        }
    }
}

// LoHuWiKa#154 C1, C2, C3, C6: a byte sent bit by bit arrives once, with its value. The
// engine runs that a later edge of the frame took back leave no notice.
#[test]
fn t154_c1_c2_c3_c6_bit_by_bit_byte_arrives_once() {
    let outs = bit_edges(&frame(65, None, &[1]), FRAME);
    every_reader(BITBANG, "8N1", &outs, |what, cp, r, events, a| {
        assert_eq!(kept_bytes(a), [65], "{what}");
        let uart: Vec<&str> = events.lines().filter(|l| l.contains("\"uart\"")).collect();
        assert_eq!(uart.len(), 1, "{what}{uart:?}");
        assert!(uart[0].contains("\"value\":[65]"), "{what}{uart:?}");
        assert!(!r.err.contains("dropped"), "{what}");
        assert!(!(cp && r.err.contains("(no checkpoint)")), "{what}");
    });
}

// LoHuWiKa#155 F6: reason of a late byte. A reader that has run ahead of the sender is late
// for want of a checkpoint; an endpoint that sends the byte itself is not.
#[test]
fn t154_reason_of_a_late_byte() {
    let outs = bit_edges(&frame(65, None, &[1]), FRAME);
    every_reader(BITBANG, "8N1", &outs, |what, cp, r, _, _| {
        let reason = if !cp && what.starts_with("reader first") {
            "it lies before the time the endpoint has run to (no checkpoint)"
        } else if cp || what.starts_with("one endpoint") {
            "an output event came inside its UART frame"
        } else {
            return;
        };
        assert_eq!(r.err.matches("input sent late").count(), 1, "{what}");
        assert!(r.err.contains(reason), "{what}");
    });
}

// LoHuWiKa#154 C4: stop bit low in the run that is kept: no byte, one notice.
#[test]
fn t154_c4_wrong_stop_bit_is_one_notice() {
    let outs = bit_edges(&frame(65, None, &[0]), FRAME);
    every_reader(BITBANG, "8N1", &outs, |what, _, r, _, a| {
        assert_eq!(kept_bytes(a), [0_u64; 0], "{what}");
        assert_eq!(r.err.matches("dropped").count(), 1, "{what}");
    });
}

// LoHuWiKa#154 C5: one `uart` message: the byte goes out at its start bit, no notice.
#[test]
fn t154_c5_uart_message_is_on_time() {
    let mut outs = vec![edge(1_000_000, "LED", 1)];
    outs.push(json!({"type": "uart", "t": FRAME, "pin": "LED", "baud": 115_200, "format": "8N1", "data": [65]}));
    every_reader(BITBANG, "8N1", &outs, |what, cp, r, _, a| {
        assert_eq!(kept_bytes(a), [65], "{what}");
        // Without `checkpoint` a reader that has run ahead gets it late.
        if cp || !what.starts_with("reader first") {
            let t = a.applied[0]["t"].as_u64().unwrap();
            assert!(t.abs_diff(FRAME) < 10_000, "{what}{t}");
            assert_eq!(r.err, "", "{what}");
        }
    });
}

// LoHuWiKa#154 R1: the frame is complete only in the last window, and one that is still
// open at the stop time gives nothing.
#[test]
fn t154_frame_at_the_stop_time() {
    let outs = bit_edges(&frame(65, None, &[1]), FRAME);
    // The stop bit is sampled at 132.47 us.
    for (stop, want) in [("133u", vec![65]), ("132u", vec![])] {
        let cir = BITBANG.replace("300u", stop);
        every_reader(&cir, "8N1", &outs, |what, _, r, _, a| {
            assert_eq!(kept_bytes(a), want, "{stop} {what}");
            assert!(!r.err.contains("dropped"), "{stop} {what}");
        });
    }
}

// LoHuWiKa#154 R3: output events on another net inside the frame: the byte stays.
#[test]
fn t154_events_on_another_net() {
    let cir = uart_pwl(0x41, 50e-6).replace(".tran", "R2 drv 0 1k\n.tran");
    let outs: Vec<Value> = (0..8)
        .map(|k| edge(55_000_000 + k * 9_000_000, "LED", 1 - k as u8 % 2))
        .collect();
    for cp in [true, false] {
        let pin = uart_pin("8N1").replace("\"drv\"", "\"rx\"");
        let mut a = part("a", cp, out_pin("LED", "drv") + &pin);
        a.1.outputs = outs.clone();
        let (r, _, recs) = run_parts(&cir, &[&a]);
        assert_eq!(kept_bytes(&recs["a"]), [65], "{cp} {}", r.err);
        assert!(!r.err.contains("dropped"), "{cp} {}", r.err);
        assert!(!(cp && r.err.contains("(no checkpoint)")), "{}", r.err);
    }
}

// LoHuWiKa#154 R1: an edge changes a `uart` message inside its frame. With `checkpoint`
// the byte of the final run counts; without it the first one stays, with a notice.
#[test]
fn t154_edge_inside_a_uart_message() {
    let mut outs = vec![edge(1_000_000, "LED", 1)];
    outs.push(json!({"type": "uart", "t": FRAME, "pin": "LED", "baud": 115_200, "format": "8N1", "data": [65]}));
    // High after the sample of data bit 3 (39.06 us): bits 4 to 7 read 1.
    outs.push(edge(FRAME + 40_000_000, "LED", 1));
    for cp in [true, false] {
        let mut a = part("a", cp, out_pin("LED", "drv") + &uart_pin("8N1"));
        a.1.outputs = outs.clone();
        let (r, _, recs) = run_parts(BITBANG, &[&a]);
        let notice = "a.IN: UART byte sent before an output event changed its frame";
        assert_eq!(
            kept_bytes(&recs["a"]),
            [if cp { 0xF1 } else { 65 }],
            "{}",
            r.err
        );
        assert_eq!(r.err.matches(notice).count(), usize::from(!cp), "{}", r.err);
    }
}

/// Endpoint that sends 65 bit by bit on LED, reads it with IN and answers each byte on TX
/// after `delay` ps.
fn answering(delay: u64, cp: bool) -> Part {
    let pins = out_pin("LED", "drv") + &out_pin("TX", "tx") + &uart_pin("8N1");
    let mut a = part("a", cp, pins);
    a.1.outputs = bit_edges(&frame(65, None, &[1]), FRAME);
    a.1.on_uart = Some((delay, "TX"));
    a
}

// LoHuWiKa#156 C1, C2: an endpoint with `checkpoint` that answers a late byte, also at once,
// keeps it, and a shorter answer time gives no more windows.
#[test]
fn t156_c1_c2_answer_to_a_late_byte() {
    let cir = BITBANG.replace(".tran", "R2 tx 0 1k\n.tran");
    let mut windows = Vec::new();
    for delay in [10_000_000, 10_000, 1, 0] {
        let a = answering(delay, true);
        let (r, events, recs) = run_parts(&cir, &[&a]);
        assert_eq!(kept_bytes(&recs["a"]), [65], "{delay} {}", r.err);
        assert!(!r.err.contains("(no checkpoint)"), "{delay} {}", r.err);
        let count = |what: &str| events.lines().filter(|l| l.contains(what)).count();
        assert_eq!(
            (count("\"TX\""), count("\"uart\"")),
            (1, 1),
            "{delay}\n{events}"
        );
        let advances = recs["a"].of_type("advance");
        windows.push(advances.len());
    }
    let (low, high) = (windows.iter().min(), windows.iter().max());
    assert!(high.unwrap() - low.unwrap() <= 10, "{windows:?}");
}

/// Without `checkpoint`: the notice for the byte of the frame at [`FRAME`], once.
fn assert_changed_frame(r: &Run, what: &str) {
    let head = "cosim: a.IN: UART byte sent before an output event changed its frame at 0.0000";
    let lines: Vec<&str> = r.err.lines().filter(|l| l.contains(head)).collect();
    assert_eq!(lines.len(), 1, "{what} {}", r.err);
    assert!(lines[0].ends_with(" s (no checkpoint)"), "{what} {}", r.err);
}

fn uart_65(t: u64) -> Value {
    json!({"type": "uart", "t": t, "pin": "LED", "baud": 115_200, "format": "8N1", "data": [65]})
}

// LoHuWiKa#156 C3: the final frame is bad (stop bit low).
#[test]
fn t156_c3_byte_of_a_bad_frame() {
    let outs = [
        edge(1_000_000, "LED", 1),
        uart_65(FRAME),
        edge(FRAME + 75_000_000, "LED", 0),
        edge(FRAME + 100_000_000, "LED", 1),
    ];
    for cp in [true, false] {
        let mut a = part("a", cp, out_pin("LED", "drv") + &uart_pin("8N1"));
        a.1.outputs = outs.to_vec();
        let (r, _, recs) = run_parts(BITBANG, &[&a]);
        assert_eq!(r.err.matches("dropped").count(), 1, "{cp} {}", r.err);
        if cp {
            assert_eq!(kept_bytes(&recs["a"]), [0_u64; 0], "{}", r.err);
            assert!(!r.err.contains("UART byte sent before"), "{}", r.err);
        } else {
            assert_eq!(kept_bytes(&recs["a"]), [65], "{}", r.err);
            assert_changed_frame(&r, "bad");
        }
    }
}

// LoHuWiKa#156 C4: another endpoint takes the frame back before its start bit.
#[test]
fn t156_c4_byte_of_a_frame_that_is_gone() {
    // The byte comes from the netlist through R1. The switch holds the line high.
    let switch = "R7 gate 0 1k\nS1 vh rx gate 0 hold\nV9 vh 0 3.3\n\
         .model hold sw(vt=1.5 vh=0.1 ron=0.001 roff=1e9)\n.tran";
    let cir = uart_pwl(0x41, 50.2e-6).replace(".tran", switch);
    let pin = uart_pin("8N1").replace("\"drv\"", "\"rx\"");
    for cp in [true, false] {
        let a = part("a", cp, pin.clone());
        let mut b = part("b", cp, out_pin("LED", "gate"));
        b.1.outputs = vec![edge(50_100_000, "LED", 1)];
        let (r, _, recs) = run_parts(&cir, &[&a, &b]);
        if cp {
            assert_eq!(kept_bytes(&recs["a"]), [0_u64; 0], "{}", r.err);
            assert!(!r.err.contains("UART byte sent before"), "{}", r.err);
        } else {
            assert_eq!(kept_bytes(&recs["a"]), [65], "{}", r.err);
            assert_changed_frame(&r, "gone");
        }
    }
}

// LoHuWiKa#157 C1: the byte of the last window goes out 1 ps before the stop time; an
// answer at that ps, or at the stop time, ends the run normally.
#[test]
fn t157_c1_answer_in_the_last_ps() {
    let cir = BITBANG.replace("300u", "132.5u");
    let cir = cir.replace(".tran", "R2 tx 0 1k\n.tran");
    for delay in [0, 1] {
        let pins = out_pin("LED", "drv") + &out_pin("TX", "tx") + &uart_pin("8N1");
        let mut a = part("a", false, pins);
        a.1.outputs = bit_edges(&frame(65, None, &[1]), FRAME);
        a.1.on_uart = Some((delay, "TX"));
        let (r, events, recs) = run_parts(&cir, &[&a]);
        assert_eq!(kept_bytes(&recs["a"]), [65], "{delay} {}", r.err);
        let tx = events.lines().filter(|l| l.contains("\"TX\""));
        assert_eq!(tx.count(), 1, "{delay}\n{events}");
        assert!(!r.err.contains("lost"), "{delay} {}", r.err);
    }
}

// LoHuWiKa#157 C2, C3: an input after the endpoint has reached the stop time: one notice
// without `checkpoint` and with the reader first, else the input arrives.
#[test]
fn t157_c2_c3_input_at_the_stop_time() {
    let level = in_pin("IN", "drv", 1.0, 2.0, "");
    let long = BITBANG.replace(".tran 1u 300u", ".tran 20u 300u 0 150u");
    let byte = json!({"type": "uart", "t": 200_000_000_u64, "pin": "LED", "baud": 115_200,
                      "format": "8N1", "data": [65]});
    // A whole pulse counts as one lost input too; it arrives as two edges.
    let pulse = vec![edge(299_200_000, "LED", 1), edge(299_500_000, "LED", 0)];
    let one = vec![edge(299_500_000, "LED", 1)];
    let uart = vec![edge(1_000_000, "LED", 1), byte];
    for (cir, pin, outputs, t, inputs) in [
        (BITBANG, &level, one, "0.0002995", 1),
        (BITBANG, &level, pulse, "0.0002992", 2),
        (&long, &uart_pin("8N1"), uart, "0.00020000", 1),
    ] {
        for cp in [true, false] {
            let reader = part("a", cp, pin.clone());
            let mut sender = part("b", cp, out_pin("LED", "drv"));
            sender.1.outputs = outputs.clone();
            for reader_first in [true, false] {
                let order = if reader_first {
                    [&reader, &sender]
                } else {
                    [&sender, &reader]
                };
                let (r, _, recs) = run_parts(cir, &order);
                let what = format!("{t} {cp} {reader_first}: {}", r.err);
                let lost = !cp && reader_first;
                let want = if lost { 0 } else { inputs };
                assert_eq!(recs["a"].applied.len(), want, "{what}");
                let lines = r.err.lines().filter(|l| l.contains(" lost: "));
                let lines: Vec<&str> = lines.collect();
                assert_eq!(lines.len(), usize::from(lost), "{what}");
                if lost {
                    let head = format!("lohuwika: notice: cosim: a.IN: input at {t}");
                    let tail = " s lost: the endpoint is at the stop time (no checkpoint)";
                    assert!(
                        lines[0].starts_with(&head) && lines[0].ends_with(tail),
                        "{what}"
                    );
                }
            }
        }
    }
}

// C21, C22 (R9): links of docs/api/cosim.md resolve; a broken link is found.
#[test]
fn c21_c22_cosim_doc_links() {
    let (text, base) = support::repo_doc("docs/api/cosim.md");
    assert_eq!(support::broken_links(&text, &base), Vec::<String>::new());
    let broken = format!("{text}\nSee [nothing](no-such-file.md).\n");
    assert_eq!(support::broken_links(&broken, &base), ["no-such-file.md"]);
    // Every code E1020 to E1029 has a row, and every code the sources use is in range.
    for k in 20..=29 {
        assert!(text.contains(&format!("| E10{k} |")), "E10{k}");
    }
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let mut used = std::collections::BTreeSet::new();
    for dir in ["lohuwika-cosim/src", "lohuwika-cli/src"] {
        for f in std::fs::read_dir(format!("{root}/{dir}")).unwrap() {
            let src = std::fs::read_to_string(f.unwrap().path()).unwrap_or_default();
            for (i, _) in src.match_indices("\"E102") {
                used.insert(src[i + 1..i + 6].to_owned());
            }
        }
    }
    assert!(used.len() >= 10, "{used:?}");
    for code in &used {
        assert!(text.contains(&format!("| {code} |")), "{code} has no row");
    }
    let cut = text.replace("| E1026 |", "| E1026x |");
    assert!(!cut.contains("| E1026 |"));
}

/// Port printed by `lohuwika-emu serve` (`listening on tcp:127.0.0.1:<port>`).
fn emu_port(child: &mut std::process::Child) -> String {
    use std::io::BufRead;
    let out = child.stdout.take().unwrap();
    let mut line = String::new();
    std::io::BufReader::new(out).read_line(&mut line).unwrap();
    line.trim().trim_start_matches("listening on ").to_owned()
}

// Real endpoint: `lohuwika-emu serve --target scripted`, CBOR and JSON lines. Needs env
// LOHUWIKA_EMU = path of the lohuwika-emu binary:
// `cargo test -p lohuwika-cli --test cosim -- --ignored`.
#[test]
#[ignore = "needs a lohuwika-emu binary in env LOHUWIKA_EMU"]
fn real_lohuwika_emu_scripted() {
    let emu = std::env::var("LOHUWIKA_EMU").expect("LOHUWIKA_EMU");
    for encoding in ["cbor", "json"] {
        let mut child = std::process::Command::new(&emu)
            .args([
                "serve",
                "--target",
                "scripted",
                "--listen",
                "tcp:127.0.0.1:0",
            ])
            .args(["--encoding", encoding])
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let addr = emu_port(&mut child);
        let mut s = Scratch::new();
        let cir = "* emu\nR1 led 0 1k\nR2 tx 0 1k\n.tran 10n 3u\n.end\n";
        let toml = format!(
            "[[endpoint]]\nname = \"emu\"\naddress = \"{addr}\"\nencoding = \"{encoding}\"\n{}{}",
            out_pin("LED", "led"),
            out_pin("TX", "tx")
        );
        let ev = s.path("ev.jsonl").to_string_lossy().into_owned();
        let r = run(&mut s, cir, &toml, &["--events", &ev]);
        let status = child.wait().unwrap();
        assert_eq!(r.code, 0, "{encoding}: {}", r.err);
        assert!(status.success(), "{encoding}: {status:?}");
        let lines = std::fs::read_to_string(&ev).unwrap();
        let _ = std::fs::remove_file(&ev);
        assert_eq!(
            lines,
            "{\"endpoint\":\"emu\",\"kind\":\"edge\",\"pin\":\"LED\",\"t\":1e-6,\"value\":1}\n\
             {\"endpoint\":\"emu\",\"kind\":\"edge\",\"pin\":\"TX\",\"t\":1.5e-6,\"value\":1}\n\
             {\"endpoint\":\"emu\",\"kind\":\"edge\",\"pin\":\"LED\",\"t\":2e-6,\"value\":0}\n\
             {\"endpoint\":\"emu\",\"kind\":\"edge\",\"pin\":\"TX\",\"t\":2e-6,\"value\":0}\n",
            "{encoding}"
        );
        let t = table(&r.out);
        let led = 3.3 * 1000.0 / 1025.0;
        assert!((t.at("v(led)", 1.5e-6) - led).abs() < 1e-6);
        assert!(t.at("v(led)", 2.5e-6).abs() < 1e-6);
        assert!((t.at("v(tx)", 1.75e-6) - led).abs() < 1e-6);
    }
}

// C16 (speed_slow, Linux): real ESP32-S3 `blink` of lohuwika-emu (GPIO2 toggles every
// 1 ms after a boot of about 43 ms) on a LED net. Needs env LOHUWIKA_EMU (binary) and
// LOHUWIKA_EMU_ROOT (lohuwika-emu checkout with `downloads/` from scripts/fetch-esp32.sh and
// the built examples): `cargo test --release -p lohuwika-cli --test cosim -- --ignored`.
#[cfg(target_os = "linux")]
mod speed_slow {
    use super::*;

    #[test]
    #[ignore = "needs lohuwika-emu with ESP32-S3 QEMU: env LOHUWIKA_EMU, LOHUWIKA_EMU_ROOT"]
    fn c16_esp32s3_blink_on_a_led() {
        let emu = std::env::var("LOHUWIKA_EMU").expect("LOHUWIKA_EMU");
        let root = std::env::var("LOHUWIKA_EMU_ROOT").expect("LOHUWIKA_EMU_ROOT");
        let mut child = std::process::Command::new(emu)
            .current_dir(root)
            .args(["serve", "--target", "esp32s3"])
            .args(["--firmware", "downloads/examples/esp32s3/blink.bin"])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let addr = emu_port(&mut child);
        let mut s = Scratch::new();
        let cir = "* C16 blink\nR1 led a 330\nD1 a 0 ledmod\n.model ledmod d(is=1e-20 n=1.8)\n.tran 10u 84m\n.end\n";
        let toml = format!(
            "[[endpoint]]\nname = \"esp\"\naddress = \"{addr}\"\ntarget = \"esp32s3\"\n{}",
            out_pin("GPIO2", "led")
        );
        let ev = s.path("ev.jsonl").to_string_lossy().into_owned();
        let r = run(&mut s, cir, &toml, &["--events", &ev]);
        let status = child.wait().unwrap();
        assert_eq!(r.code, 0, "{}", r.err);
        assert!(status.success(), "{status:?}");
        let lines = std::fs::read_to_string(&ev).unwrap();
        let _ = std::fs::remove_file(&ev);
        let edges: Vec<(f64, u64)> = lines
            .lines()
            .map(|l| {
                let v: Value = serde_json::from_str(l).unwrap();
                (v["t"].as_f64().unwrap(), v["value"].as_u64().unwrap())
            })
            .collect();
        assert!(edges.len() >= 40, "{edges:?}");
        assert_eq!(edges[0].1, 1, "first edge rising");
        for w in edges.windows(2) {
            assert_ne!(w[0].1, w[1].1, "levels alternate");
            let dt = w[1].0 - w[0].0;
            assert!((dt - 1e-3).abs() <= 1e-5, "toggle every 1 ms +-1 %: {dt}");
        }
        // The LED net: 20 rising crossings of half the high level, each at its event.
        let t = table(&r.out);
        let (time, v) = (t.col("time"), t.col("v(led)"));
        let high = v.iter().copied().fold(0.0, f64::max);
        let rises: Vec<f64> = (1..time.len())
            .filter(|&i| v[i - 1] < high / 2.0 && v[i] >= high / 2.0)
            .map(|i| time[i])
            .collect();
        assert!(rises.len() >= 20, "{rises:?}");
        let events: Vec<f64> = edges.iter().filter(|e| e.1 == 1).map(|e| e.0).collect();
        for (r, e) in rises.iter().zip(&events) {
            assert!(r - e >= 0.0 && r - e <= 10e-6, "rise {r} event {e}");
        }
        for w in rises.windows(2) {
            assert!(
                (w[1] - w[0] - 2e-3).abs() <= 2e-5,
                "rising period 2 ms +-1 %"
            );
        }
    }
}

mod speed_medium {
    use super::*;

    // C10 (R8) and C11: after a run the fake got `bye` and its port is closed; with nothing
    // listening: E1020 within 6 s, no CSV.
    #[test]
    fn c10_c11_bye_and_unreachable_endpoint() {
        let fake = Fake::start(Script::default());
        let port = fake.port;
        let mut s = Scratch::new();
        let r = run(
            &mut s,
            LED,
            &endpoint("u1", &fake.address(), &out_pin("LED", "pin")),
            &[],
        );
        let rec = fake.finish();
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(bye_of(&rec), json!({"type": "bye", "reason": "done"}));
        assert!(rec.closed);
        assert!(port_closed(port));

        let closed = closed_port();
        let port = closed.port;
        let started = Instant::now();
        let addr = format!("tcp:127.0.0.1:{port}");
        let r = run(
            &mut s,
            LED,
            &endpoint("u1", &addr, &out_pin("LED", "pin")),
            &[],
        );
        assert!(started.elapsed() < Duration::from_secs(6));
        assert_eq!(r.code, 1);
        assert!(
            r.err.starts_with(&format!(
                "lohuwika: error E1020: endpoint u1: cannot connect to {addr}: "
            )),
            "{}",
            r.err
        );
        assert_eq!(r.err.lines().count(), 1);
        assert_eq!(r.out, "");
    }

    // LoHuWiKa#154 R1: frames without a pause, every format.
    #[test]
    fn t154_frames_without_a_pause() {
        type Levels = fn(u8) -> Vec<u8>;
        let frames: [(&str, Levels); 4] = [
            ("8N1", |b| frame(b, None, &[1])),
            ("8E1", |b| frame(b, Some(b.count_ones() as u8 % 2), &[1])),
            ("8O1", |b| {
                frame(b, Some(1 - b.count_ones() as u8 % 2), &[1])
            }),
            ("8N2", |b| frame(b, None, &[1, 1])),
        ];
        for (format, levels) in frames {
            let bits: Vec<u8> = [65, 170].into_iter().flat_map(levels).collect();
            every_reader(
                BITBANG,
                format,
                &bit_edges(&bits, FRAME),
                |what, _, r, _, a| {
                    assert_eq!(kept_bytes(a), [65, 170], "{format} {what}");
                    assert!(!r.err.contains("dropped"), "{format} {what}");
                },
            );
        }
    }

    // LoHuWiKa#156 R1: the same in the last window, and with a second endpoint in both orders.
    #[test]
    fn t156_answer_at_the_stop_time_and_with_a_second_endpoint() {
        let cir = BITBANG.replace(".tran", "R2 tx 0 1k\n.tran");
        for stop in ["132.5u", "300u"] {
            let cir = cir.replace("300u", stop);
            for delay in [0, 1] {
                for other in [true, false] {
                    let a = answering(delay, true);
                    let b = part("b", other, uart_pin("8N1"));
                    for order in [vec![&a], vec![&a, &b], vec![&b, &a]] {
                        let (r, events, recs) = run_parts(&cir, &order);
                        let what = format!("{stop} {delay} {other} {}: {}", order.len(), r.err);
                        assert_eq!(kept_bytes(&recs["a"]), [65], "{what}");
                        let tx = events.lines().filter(|l| l.contains("\"TX\""));
                        assert_eq!(tx.count(), 1, "{what}\n{events}");
                        assert!(!r.err.contains("dropped"), "{what}");
                    }
                }
            }
        }
    }
}

/// LoHuWiKa#364 R1: the time of a slow endpoint is not solver time, and the parts add up.
#[test]
fn t364_timing_names_the_slow_side() {
    let gate = std::sync::Arc::new(fake::Gate::default());
    let fake = Fake::start(Script {
        outputs: vec![edge(1_000_000_000, "LED", 1)],
        wait_for: Some(gate.clone()),
        ..Script::default()
    });
    let slow = Duration::from_millis(600);
    let opener = std::thread::spawn(move || {
        std::thread::sleep(slow);
        gate.open();
    });
    let mut s = Scratch::new();
    let toml = endpoint("u1", &fake.address(), &out_pin("LED", "pin"));
    let r = run(&mut s, LED, &toml, &["--timing"]);
    opener.join().unwrap();
    fake.finish();
    assert_eq!(r.code, 0, "{}", r.err);
    let v: Value = serde_json::from_str(&r.err).expect("JSON");
    let of = |key: &str| v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"));
    // The test starts its clock before the run connects.
    assert!(of("emulator_s") > 0.4 * slow.as_secs_f64(), "{v}");
    assert!(of("solve_s") > 0.0 && of("exchange_s") > 0.0, "{v}");
    assert_eq!(v["fallback"], "pin drivers");
    let keys = [
        "read_s",
        "parse_s",
        "plan_s",
        "solve_s",
        "exchange_s",
        "emulator_s",
        "output_s",
    ];
    let parts: f64 = keys.into_iter().map(of).sum();
    let total = of("total_s");
    assert!(parts <= total && parts > 0.9 * total, "{parts} of {v}");
}

/// Without an endpoint the two parts are there and 0.
#[test]
fn t364_no_endpoint_no_exchange() {
    let mut s = Scratch::new();
    let net = s.write("c.cir", LED);
    let r = cli(&["run", "--timing", net.as_str()]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v: Value = serde_json::from_str(&r.err).expect("JSON");
    assert_eq!(
        (&v["exchange_s"], &v["emulator_s"]),
        (&json!(0.0), &json!(0.0))
    );
}
