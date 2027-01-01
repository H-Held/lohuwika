// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Scripted fake endpoint for co-simulation tests (LoHuWiKa#057). JSON lines only, written
//! with `serde_json` and independent of the `lohuwika-cosim` codec. Follows DRAFT
//! section 7 like lohuwika-emu (`bridge/src/protocol/endpoint.rs`): early stop at the first
//! scripted output, inputs after it discarded, `checkpoint`/`restore` when offered.
#![allow(dead_code, clippy::unwrap_used)]

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

/// Signal between two fakes.
#[derive(Debug, Default)]
pub struct Gate(Mutex<bool>, Condvar);

impl Gate {
    pub fn open(&self) {
        *self.0.lock().unwrap() = true;
        self.1.notify_all();
    }

    /// Wait until the gate is open; panics after 20 s.
    fn wait(&self) {
        let open = self.0.lock().unwrap();
        let limit = Duration::from_secs(20);
        let (open, _) = self.1.wait_timeout_while(open, limit, |o| !*o).unwrap();
        assert!(*open, "gate not opened within 20 s");
    }
}

/// What the fake does.
#[derive(Clone, Debug)]
pub struct Script {
    pub protocol: (u64, u64),
    pub capabilities: Vec<&'static str>,
    /// `(name, modes)`.
    pub pins: Vec<(&'static str, Vec<&'static str>)>,
    pub resolution_ps: u64,
    /// Output messages (without nothing else to add), sorted by `t`.
    pub outputs: Vec<Value>,
    /// `sample` requests `(t, pin)`.
    pub samples: Vec<(u64, &'static str)>,
    /// Answer this many `advance` messages, then stay silent.
    pub silent_after: Option<usize>,
    /// On the first `advance` whose horizon reaches this time: send this `bye`.
    pub bye_at: Option<(u64, Value)>,
    /// On the first `advance`: send `stopped` and this text in one write, close the
    /// connection, then open the gate.
    pub last_words: Option<(String, Arc<Gate>)>,
    /// Answer `advance` only after this gate is open.
    pub wait_for: Option<Arc<Gate>>,
    /// Read the `advance` with this number (from 1), then close without an answer. Every
    /// message before it is read: the engine's sends succeed, its read finds the end
    /// (LoHuWiKa#168). With `last_words`: they come on the first `advance`, the close here.
    pub close_on_advance: Option<usize>,
    /// Firmware that reacts (LoHuWiKa#148): each `sample` answer of at least the value gives
    /// an `edge` 1 on the pin this many ps after the sample time.
    pub on_sample: Option<(f64, u64, &'static str)>,
    /// Each applied input `edge` gives an `edge` with the same level on the pin this many ps
    /// later.
    pub on_edge: Option<(u64, &'static str)>,
    /// Each applied `uart` input gives an `edge` 1 on the pin this many ps later.
    pub on_uart: Option<(u64, &'static str)>,
    /// Not repeatable on purpose: after every `restore` the outputs come 1 ps earlier.
    pub creep: bool,
}

impl Default for Script {
    fn default() -> Self {
        Self {
            protocol: (0, 0),
            capabilities: vec!["pwm", "pulses", "uart", "sample"],
            pins: vec![
                ("LED", vec!["out"]),
                ("TX", vec!["out"]),
                ("IN", vec!["in"]),
            ],
            resolution_ps: 1,
            outputs: Vec::new(),
            samples: Vec::new(),
            silent_after: None,
            bye_at: None,
            last_words: None,
            wait_for: None,
            close_on_advance: None,
            on_sample: None,
            on_edge: None,
            on_uart: None,
            creep: false,
        }
    }
}

/// What the fake saw.
#[derive(Clone, Debug, Default)]
pub struct Record {
    pub connections: usize,
    /// Every message of the engine, in order.
    pub received: Vec<Value>,
    /// Inputs that stayed applied (`edge`, `uart` with `t <= ` the stop time).
    pub applied: Vec<Value>,
    /// The engine closed the connection after its `bye` (or at all).
    pub closed: bool,
    /// Values answered to `sample`.
    pub values: Vec<Value>,
    /// Values that a `restore` did not take back.
    pub kept_values: Vec<Value>,
    /// Time from the last message received to the close of the connection.
    pub close_after: Option<Duration>,
    /// Time of each message in `received`, from the start of the fake.
    pub times: Vec<Duration>,
    /// Time of the connection, from the start of the fake.
    pub connected: Option<Duration>,
}

impl Record {
    pub fn of_type(&self, ty: &str) -> Vec<&Value> {
        self.received.iter().filter(|m| m["type"] == ty).collect()
    }

    /// Where a run that hangs stood: connection, number of messages, longest wait between two of
    /// them, and the last ones.
    pub fn progress(&self) -> String {
        let Some(connected) = self.connected else {
            return "no connection".into();
        };
        let mut before = connected;
        let mut longest = (Duration::ZERO, 0);
        for (k, t) in self.times.iter().enumerate() {
            longest = longest.max((t.saturating_sub(before), k));
            before = *t;
        }
        let mut text = format!(
            "connected after {connected:.3?}, {} messages, longest wait {:.3?} before message {}",
            self.received.len(),
            longest.0,
            longest.1
        );
        let from = self.received.len().saturating_sub(4);
        for (t, m) in self.times.iter().zip(&self.received).skip(from) {
            text += &format!("\n  {t:.3?} {m}");
        }
        text
    }
}

pub struct Fake {
    pub port: u16,
    handle: Option<JoinHandle<Record>>,
}

impl Fake {
    pub fn start(script: Script) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handle = std::thread::spawn(move || serve(&listener, &script));
        Self {
            port,
            handle: Some(handle),
        }
    }

    pub fn address(&self) -> String {
        format!("tcp:127.0.0.1:{}", self.port)
    }

    /// Wait for the end of the connection (at most 20 s) and return the record.
    pub fn finish(mut self) -> Record {
        self.handle.take().unwrap().join().unwrap()
    }
}

fn send(w: &mut TcpStream, v: &Value) -> bool {
    let mut line = v.to_string();
    line.push('\n');
    w.write_all(line.as_bytes()).is_ok()
}

struct Saved {
    t_acc: u64,
    outputs: Vec<Value>,
    next_out: usize,
    next_sample: usize,
    values: usize,
    applied: usize,
}

/// Add an output at its place in time, after the outputs of the same time.
fn insert(outputs: &mut Vec<Value>, v: Value) {
    let t = v["t"].as_u64().unwrap();
    let k = outputs.partition_point(|o| o["t"].as_u64().unwrap() <= t);
    outputs.insert(k, v);
}

fn serve(listener: &TcpListener, s: &Script) -> Record {
    let mut rec = Record::default();
    let start = Instant::now();
    // Accept with a deadline: a test that never connects ends after 20 s.
    listener.set_nonblocking(true).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    let stream = loop {
        match listener.accept() {
            Ok((st, _)) => break st,
            Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(2)),
            Err(_) => return rec,
        }
    };
    rec.connections = 1;
    rec.connected = Some(start.elapsed());
    stream.set_nonblocking(false).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    // Event and `stopped` are two writes: without this each early stop waits about 40 ms.
    stream.set_nodelay(true).unwrap();
    let mut w = stream.try_clone().unwrap();
    let mut r = BufReader::new(stream);
    let mut t_acc = 0_u64;
    let mut outputs = s.outputs.clone();
    let mut next_out = 0_usize;
    let mut next_sample = 0_usize;
    let mut advances = 0_usize;
    let mut pending: Vec<Value> = Vec::new();
    let mut saved: Option<Saved> = None;
    let mut last = Instant::now();
    loop {
        let mut line = String::new();
        match r.read_line(&mut line) {
            Ok(0) | Err(_) => {
                rec.closed = true;
                rec.close_after = Some(last.elapsed());
                return rec;
            }
            Ok(_) => {}
        }
        last = Instant::now();
        let m: Value = serde_json::from_str(line.trim_end()).unwrap();
        rec.received.push(m.clone());
        rec.times.push(start.elapsed());
        match m["type"].as_str().unwrap() {
            "hello" => {
                let pins: Vec<Value> = s
                    .pins
                    .iter()
                    .map(|(n, modes)| json!({"name": n, "modes": modes}))
                    .collect();
                // The engine supports 0 only: the lowest version of the fake.
                let selected = s.protocol.0;
                let reply = json!({
                    "type": "hello", "role": "endpoint",
                    "protocol": {"min": s.protocol.0, "max": s.protocol.1},
                    "selected": selected,
                    "software": {"name": "fake", "version": "1"},
                    "capabilities": s.capabilities,
                    "targets": [{"id": "scripted", "name": "Fake", "resolution_ps": s.resolution_ps, "pins": pins}],
                });
                send(&mut w, &reply);
            }
            "edge" | "uart" => pending.push(m.clone()),
            "checkpoint" => {
                saved = Some(Saved {
                    t_acc,
                    outputs: outputs.clone(),
                    next_out,
                    next_sample,
                    values: rec.kept_values.len(),
                    applied: rec.applied.len(),
                });
                send(
                    &mut w,
                    &json!({"type": "checkpoint", "id": m["id"], "at": t_acc}),
                );
            }
            "restore" => {
                let sv = saved.as_mut().unwrap();
                if s.creep {
                    for o in &mut sv.outputs[sv.next_out..] {
                        o["t"] = json!(o["t"].as_u64().unwrap() - 1);
                    }
                }
                t_acc = sv.t_acc;
                outputs.clone_from(&sv.outputs);
                rec.kept_values.truncate(sv.values);
                next_out = sv.next_out;
                next_sample = sv.next_sample;
                pending.clear();
                // Also an input exactly at `t_acc` that came after the checkpoint.
                rec.applied.truncate(sv.applied);
                send(
                    &mut w,
                    &json!({"type": "restore", "id": m["id"], "at": t_acc}),
                );
            }
            "advance" => {
                advances += 1;
                if s.close_on_advance == Some(advances) {
                    drop((r, w));
                    return rec;
                }
                if s.silent_after.is_some_and(|n| advances > n) {
                    continue;
                }
                let until = m["until"].as_u64().unwrap();
                if let Some(gate) = &s.wait_for {
                    gate.wait();
                }
                if let Some((text, closed)) = &s.last_words {
                    let stopped = json!({"type": "stopped", "at": until, "reason": "horizon"});
                    w.write_all(format!("{stopped}\n{text}").as_bytes())
                        .unwrap();
                    if s.close_on_advance.is_some() {
                        // Close later, at the fixed point (LoHuWiKa#168).
                        continue;
                    }
                    drop((r, w));
                    closed.open();
                    return rec;
                }
                if let Some((t, bye)) = &s.bye_at {
                    if *t <= until {
                        send(&mut w, bye);
                        continue;
                    }
                }
                // Time of the first output in this horizon.
                let first = |outputs: &[Value]| {
                    let t = outputs.get(next_out)?["t"].as_u64().unwrap();
                    (t <= until).then_some(t)
                };
                if let Some((delay, pin)) = s.on_edge {
                    for p in pending.iter().filter(|p| p["type"] == "edge") {
                        let t = p["t"].as_u64().unwrap();
                        if t <= first(&outputs).unwrap_or(until) {
                            let e = json!({"type": "edge", "t": t + delay, "pin": pin, "level": p["level"]});
                            insert(&mut outputs, e);
                        }
                    }
                }
                if let Some((delay, pin)) = s.on_uart {
                    for p in pending.iter().filter(|p| p["type"] == "uart") {
                        let t = p["t"].as_u64().unwrap();
                        if t <= first(&outputs).unwrap_or(until) {
                            insert(
                                &mut outputs,
                                json!({"type": "edge", "t": t + delay, "pin": pin, "level": 1}),
                            );
                        }
                    }
                }
                // Samples before the first output.
                while let Some(&(ts, pin)) = s.samples.get(next_sample) {
                    if ts > first(&outputs).unwrap_or(until) {
                        break;
                    }
                    next_sample += 1;
                    send(
                        &mut w,
                        &json!({"type": "sample", "id": next_sample, "t": ts, "pin": pin}),
                    );
                    let mut answer = String::new();
                    if r.read_line(&mut answer).unwrap_or(0) == 0 {
                        rec.closed = true;
                        return rec;
                    }
                    let v: Value = serde_json::from_str(answer.trim_end()).unwrap();
                    rec.received.push(v.clone());
                    rec.times.push(start.elapsed());
                    if let Some((least, delay, pin)) = s.on_sample {
                        if v["volts"].as_f64().unwrap() >= least {
                            let e =
                                json!({"type": "edge", "t": ts + delay, "pin": pin, "level": 1});
                            insert(&mut outputs, e);
                        }
                    }
                    rec.kept_values.push(v.clone());
                    rec.values.push(v);
                }
                let at = match first(&outputs) {
                    Some(te) => {
                        while let Some(o) = outputs.get(next_out) {
                            if o["t"].as_u64().unwrap() != te {
                                break;
                            }
                            send(&mut w, o);
                            next_out += 1;
                        }
                        send(
                            &mut w,
                            &json!({"type": "stopped", "at": te, "reason": "event"}),
                        );
                        te
                    }
                    None => {
                        send(
                            &mut w,
                            &json!({"type": "stopped", "at": until, "reason": "horizon"}),
                        );
                        until
                    }
                };
                for p in pending.drain(..) {
                    if p["t"].as_u64().unwrap() <= at {
                        rec.applied.push(p);
                    }
                }
                t_acc = at;
            }
            "bye" => {
                rec.closed = true;
                rec.close_after = Some(Duration::ZERO);
                return rec;
            }
            _ => {}
        }
    }
}
