// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#074: `lohuwika session`, eval C1 to C15.
#![allow(clippy::unwrap_used)]
#![allow(clippy::disallowed_methods)] // LoHuWiKa#009 R3: std maths only for independent reference values

mod support;

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use support::{broken_links, cli, repo_doc, unique_temp_dir};

/// Nothing here takes this long; a hanging program is an error, not a hanging test.
const LONG: Duration = Duration::from_secs(60);
const RC: &str = "RC low-pass\nV1 in 0 1\nR1 in out 1k\nC1 out 0 1u\n.tran 10u 5m uic\n.end\n";

struct Session {
    child: Child,
    input: Option<ChildStdin>,
    /// Arrival and text of every line.
    lines: Receiver<(Instant, String)>,
    id: u64,
    dir: PathBuf,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Session {
    /// A session in a new folder with the netlist `n.cir`.
    fn new(name: &str, netlist: &str) -> Self {
        let dir = unique_temp_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("n.cir"), netlist).unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
            .arg("session")
            .current_dir(&dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (send, lines) = channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = send.send((Instant::now(), line));
            }
        });
        Self {
            input: child.stdin.take(),
            child,
            lines,
            id: 0,
            dir,
        }
    }

    fn loaded(name: &str, netlist: &str) -> Self {
        let mut s = Self::new(name, netlist);
        s.ok("load", json!({"netlist": "n.cir"}));
        s
    }

    fn line(&mut self, text: &str) {
        writeln!(self.input.as_mut().unwrap(), "{text}").unwrap();
    }

    fn read(&self) -> Value {
        serde_json::from_str(&self.lines.recv_timeout(LONG).unwrap().1).unwrap()
    }

    /// The answer to one line.
    fn raw(&mut self, text: &str) -> Value {
        self.line(text);
        self.read()
    }

    fn send(&mut self, method: &str, params: Value) -> u64 {
        self.id += 1;
        let id = self.id;
        self.line(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string(),
        );
        id
    }

    /// The answer; `progress` messages before it are dropped.
    fn call(&mut self, method: &str, params: Value) -> Value {
        let id = self.send(method, params);
        loop {
            let answer = self.read();
            if answer.get("method").is_none() {
                assert_eq!(answer["id"], id, "{answer}");
                assert_eq!(answer["jsonrpc"], "2.0");
                assert_eq!(answer["lohuwika_api"], lohuwika_core::version::API_VERSION);
                return answer;
            }
        }
    }

    fn ok(&mut self, method: &str, params: Value) -> Value {
        let answer = self.call(method, params);
        assert!(answer.get("error").is_none(), "{method}: {answer}");
        answer["result"].clone()
    }

    fn fails(&mut self, method: &str, params: Value, code: i64, message: &str) {
        let answer = self.call(method, params);
        assert_eq!(answer["error"], json!({"code": code, "message": message}));
        assert!(answer.get("result").is_none());
    }

    fn get(&mut self, signal: &str, from: f64) -> Vec<(f64, f64)> {
        let r = self.ok("get", json!({"signals": [signal], "from": from}));
        let list = |v: &Value| -> Vec<f64> {
            v.as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap())
                .collect()
        };
        list(&r["time"])
            .into_iter()
            .zip(list(&r["signals"][signal]))
            .collect()
    }

    /// Close the input; exit code and time to the end.
    fn close(&mut self) -> (Option<i32>, Duration) {
        drop(self.input.take());
        self.end()
    }

    fn end(&mut self) -> (Option<i32>, Duration) {
        let begin = Instant::now();
        while begin.elapsed() < LONG {
            if let Some(status) = self.child.try_wait().unwrap() {
                return (status.code(), begin.elapsed());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("the session does not end");
    }
}

/// Value at `t` between two samples.
fn at(curve: &[(f64, f64)], t: f64) -> f64 {
    let k = curve.partition_point(|p| p.0 < t).clamp(1, curve.len() - 1);
    let ((t0, v0), (t1, v1)) = (curve[k - 1], curve[k]);
    if t1 > t0 {
        v0 + (v1 - v0) * (t - t0) / (t1 - t0)
    } else {
        v1
    }
}

#[test]
fn step074_c01_hello_has_the_version() {
    let version = cli(&["--version", "--json"]);
    let version: Value = serde_json::from_str(&version.out).unwrap();
    let mut s = Session::new("session-c01", RC);
    for method in ["hello", "lohuwika.version"] {
        assert_eq!(s.ok(method, json!({})), version);
    }
    assert!(version["api"].is_string());
}

#[test]
fn step074_c01_another_api_is_refused() {
    let mut s = Session::new("session-c01n", RC);
    let a = s.raw(
        r#"{"jsonrpc":"2.0","id":"x","method":"load","params":{"netlist":"n.cir"},"expect_api":"1.0","client":{"name":"studio","version":"0.1.0"}}"#,
    );
    assert_eq!(a["id"], "x");
    assert_eq!(a["error"]["code"], -32010);
    let text = a["error"]["message"].as_str().unwrap();
    assert!(
        text.starts_with("incompatible versions: studio 0.1.0 needs LoHuWiKa api 1.0, found api "),
        "{text}"
    );
    // The method did not run.
    s.fails("get", json!({}), -32001, "E1110: no netlist loaded");
}

#[test]
fn step074_c02_same_values_as_a_run() {
    let mut s = Session::loaded("session-c02", RC);
    let r = s.ok("advance", json!({"until": "5m"}));
    assert_eq!(r, json!({"time": 5e-3, "done": true, "notices": []}));
    let live = s.get("v(out)", 0.0);
    let run = cli(&["run", s.dir.join("n.cir").to_str().unwrap()]);
    let mut rows = 0;
    for line in run.out.lines().skip(1) {
        let v: Vec<f64> = line.split(',').map(|x| x.parse().unwrap()).collect();
        // The CSV has ten digits.
        assert!((at(&live, v[0]) - v[2]).abs() < 1e-9, "{line}");
        rows += 1;
    }
    assert!(rows > 100, "{rows}");
}

#[test]
fn step074_c03_new_resistor_counts_at_once() {
    let mut s = Session::loaded("session-c03", RC);
    // Far from the end value, so that the time constant shows.
    s.ok(
        "set_param",
        json!({"element": "C1", "key": "c", "value": "10u"}),
    );
    s.ok("advance", json!({"until": "5m"}));
    let before = s.get("v(out)", 5e-3).last().unwrap().1;
    assert!((before - (1.0 - (-0.5_f64).exp())).abs() < 1e-3, "{before}");
    let r = s.ok(
        "set_param",
        json!({"element": "R1", "key": "r", "value": "2k"}),
    );
    assert_eq!(r, json!({"time": 5e-3}));
    s.ok("advance", json!({"until": "45m"}));
    let curve = s.get("v(out)", 5e-3);
    assert!((curve[1].1 - before).abs() < 1e-3, "jump at {:?}", curve[1]);
    // 10 uF and 2 kOhm: 20 ms.
    let (a, b) = (at(&curve, 10e-3), at(&curve, 30e-3));
    let tau = 20e-3 / ((1.0 - a) / (1.0 - b)).ln();
    assert!((tau / 20e-3 - 1.0).abs() < 0.01, "{tau}");
}

/// R3 for inductors: the current goes on, the voltage of the resistor follows its new value.
#[test]
fn step074_c03_inductor_keeps_its_current() {
    let rl = "RL\nV1 in 0 1\nR1 in out 1k\nL1 out 0 1\n.tran 10u 5m uic\n.end\n";
    let mut s = Session::loaded("session-c03l", rl);
    s.ok("advance", json!({"until": "1m"}));
    let amps = -s.get("i(v1)", 1e-3).last().unwrap().1;
    assert!((amps - 1e-3 * (1.0 - (-1.0_f64).exp())).abs() < 1e-6);
    s.ok(
        "set_param",
        json!({"element": "L1", "key": "l", "value": 0.5}),
    );
    s.ok(
        "set_param",
        json!({"element": "R1", "key": "r", "value": 500}),
    );
    s.ok("advance", json!({"until": "2m"}));
    let curve = s.get("i(v1)", 1e-3);
    assert!((-curve[1].1 - amps).abs() < 1e-6, "{:?}", curve[1]);
    let expected = 2e-3 + (amps - 2e-3) * (-1.0_f64).exp();
    assert!((-curve.last().unwrap().1 - expected).abs() < 2e-6);
}

/// A source with a constant value changes; one with a waveform does not.
#[test]
fn step074_c03_source() {
    let text = "divider\nV1 a 0 1\nV2 b 0 sin(0 1 1k)\nI1 0 b 0\nR1 a m 1k\nR2 m 0 1k\nR3 b 0 1k\n.tran 10u 5m\n.end\n";
    let mut s = Session::loaded("session-c03v", text);
    s.ok("advance", json!({"until": 1e-3}));
    s.ok(
        "set_param",
        json!({"element": "v1", "key": "DC", "value": -6}),
    );
    s.ok("advance", json!({"until": 2e-3}));
    let v = s.get("v(m)", 1e-3);
    assert!((v[0].1 - 0.5).abs() < 1e-6 && (v.last().unwrap().1 + 3.0).abs() < 1e-6);
    let params = json!({"element": "V2", "key": "dc", "value": 1});
    s.fails(
        "set_param",
        params,
        -32002,
        "E1111: unknown parameter V2.dc",
    );
}

#[test]
fn step074_c04_zero_ohm_is_refused() {
    let mut s = Session::loaded("session-c04", RC);
    s.ok("advance", json!({"until": "1m"}));
    let before = s.ok("get", json!({}));
    for value in [json!(0), json!("-1k")] {
        let params = json!({"element": "R1", "key": "r", "value": value});
        s.fails("set_param", params, -32003, "E1112: R1.r must be > 0");
    }
    assert_eq!(s.ok("get", json!({})), before);
    // The old value still counts.
    s.ok("advance", json!({"until": "2m"}));
    let v = s.get("v(out)", 2e-3)[0].1;
    assert!((v - (1.0 - (-2.0_f64).exp())).abs() < 1e-4, "{v}");
}

#[test]
fn step074_c05_restore_gives_the_same_again() {
    let mut s = Session::loaded("session-c05", RC);
    s.ok("advance", json!({"until": "1m"}));
    assert_eq!(s.ok("snapshot", json!({})), json!({"id": 1, "time": 1e-3}));
    s.ok("advance", json!({"until": "3m"}));
    let first = s.ok("get", json!({}));
    assert_eq!(s.ok("restore", json!({"id": 1})), json!({"time": 1e-3}));
    assert_eq!(s.get("v(out)", 0.0).last().unwrap().0, 1e-3);
    s.ok("advance", json!({"until": "3m"}));
    assert_eq!(s.ok("get", json!({})), first);
}

/// The values of `set_param` belong to the snapshot, also those changed for the first time after it.
#[test]
fn step074_c05_restore_brings_the_values_back() {
    let mut s = Session::loaded("session-c05v", RC);
    let r1 = |v: f64| json!({"element": "R1", "key": "r", "value": v});
    s.ok("advance", json!({"until": "1m"}));
    s.ok("snapshot", json!({}));
    s.ok("advance", json!({"until": "2m"}));
    let plain = s.get("v(out)", 2e-3)[0].1;
    s.ok("restore", json!({"id": 1}));
    s.ok("set_param", r1(3e3));
    s.ok("snapshot", json!({}));
    s.ok("advance", json!({"until": "2m"}));
    let slow = s.get("v(out)", 2e-3)[0].1;
    assert!(plain - slow > 0.1, "{plain} {slow}");
    s.ok("set_param", r1(1.0));
    s.ok("restore", json!({"id": 2}));
    s.ok("advance", json!({"until": "2m"}));
    assert!((s.get("v(out)", 2e-3)[0].1 - slow).abs() < 1e-6);
    s.ok("restore", json!({"id": 1}));
    s.ok("advance", json!({"until": "2m"}));
    assert!((s.get("v(out)", 2e-3)[0].1 - plain).abs() < 1e-6);
    // Snapshot 2 came after snapshot 1.
    s.fails(
        "restore",
        json!({"id": 2}),
        -32004,
        "E1113: unknown snapshot 2",
    );
}

/// Long enough for some `progress`: 0.1 us steps up to 1 s are never reached here.
const SLOW: &str = "slow\nV1 in 0 sin(0 1 1k)\nR1 in out 1k\nC1 out 0 1u\n.tran 0.1u 1\n.end\n";

#[test]
fn step074_c06_progress_comes_every_100_ms() {
    let mut s = Session::loaded("session-c06", SLOW);
    let id = s.send("advance", json!({"until": 1}));
    let begin = Instant::now();
    let mut seen: Vec<(Instant, f64)> = Vec::new();
    while seen.len() < 5 {
        let (when, line) = s.lines.recv_timeout(LONG).unwrap();
        let m: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(m["method"], "progress", "{m}");
        assert!(m.get("id").is_none());
        assert_eq!(
            (&m["params"]["id"], &m["params"]["until"]),
            (&json!(id), &json!(1.0))
        );
        seen.push((when, m["params"]["time"].as_f64().unwrap()));
    }
    // Sent 100 ms apart; they can arrive closer together, but not all of them.
    let all = seen[4].0 - begin;
    assert!(all >= Duration::from_millis(450), "{all:?}");
    assert!(seen.windows(2).all(|p| p[0].1 < p[1].1), "{seen:?}");
    // `stop` ends the running request.
    let stop = s.send("stop", json!({}));
    let mut answer = s.read();
    while answer.get("method").is_some() {
        answer = s.read();
    }
    assert_eq!(answer["id"], id);
    assert_eq!(answer["result"]["done"], false);
    let time = answer["result"]["time"].as_f64().unwrap();
    // Equal when `stop` is there before the next step: a step sends `progress`, then looks for `stop`.
    let last = seen[4].1;
    assert!(time >= last && time < 1.0, "{time} after {last}");
    assert_eq!(s.read()["id"], stop);
    let (code, took) = s.end();
    assert_eq!(code, Some(0));
    assert!(took < Duration::from_secs(1), "{took:?}");
}

#[test]
fn step074_c07_nothing_works_without_a_netlist() {
    let mut s = Session::new("session-c07", RC);
    for (method, params) in [
        ("advance", json!({"until": 1})),
        (
            "set_param",
            json!({"element": "R1", "key": "r", "value": 1}),
        ),
        ("get", json!({})),
        ("snapshot", json!({})),
        ("restore", json!({"id": 1})),
    ] {
        s.fails(method, params, -32001, "E1110: no netlist loaded");
    }
}

#[test]
fn step074_c08_unknown_parameters() {
    let text = "k\nV1 in 0 1\nR1 in a 1k\nL1 a 0 1m\nL2 b 0 1m\nR2 b 0 1k\nK1 L1 L2 0.5\n.tran 1u 1m\n.end\n";
    let mut s = Session::loaded("session-c08", text);
    for (element, key) in [
        ("R9", "r"),
        ("R1", "c"),
        ("R1", "dc"),
        ("L1", "l"),
        ("K1", "k"),
    ] {
        let message = format!("E1111: unknown parameter {element}.{key}");
        let params = json!({"element": element, "key": key, "value": "1k"});
        s.fails("set_param", params, -32002, &message);
    }
}

#[test]
fn step074_c09_closed_input_ends_the_process() {
    let mut idle = Session::loaded("session-c09", RC);
    let mut busy = Session::loaded("session-c09b", SLOW);
    busy.send("advance", json!({"until": 1}));
    busy.read();
    for s in [&mut idle, &mut busy] {
        let (code, took) = s.close();
        assert_eq!(code, Some(0));
        assert!(took < Duration::from_secs(1), "{took:?}");
    }
}

/// Requests before the end of the input are answered, as with `lohuwika session < requests`.
#[test]
fn step074_c09_requests_before_the_end_are_answered() {
    let mut s = Session::new("session-c09q", RC);
    s.send("load", json!({"netlist": "n.cir"}));
    s.send("advance", json!({"until": "1m"}));
    s.send("get", json!({"signals": ["V(OUT)"], "from": "1m"}));
    assert_eq!(s.close().0, Some(0));
    let answers: Vec<Value> = s
        .lines
        .iter()
        .map(|(_, l)| serde_json::from_str(&l).unwrap())
        .collect();
    assert_eq!(answers.len(), 3, "{answers:?}");
    let v = &answers[2]["result"]["signals"]["v(out)"][0];
    assert!((v.as_f64().unwrap() - 0.632).abs() < 1e-3, "{v}");
}

fn close(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => {
            let (a, b) = (a.as_f64().unwrap(), b.as_f64().unwrap());
            (a - b).abs() <= 1e-4 * b.abs()
        }
        (Value::Array(a), Value::Array(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| close(a, b))
        }
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| close(v, w)))
        }
        _ => a == b,
    }
}

#[test]
fn step074_c10_example_of_the_docs() {
    let (text, _) = repo_doc("docs/api/session.md");
    let block = |kind: &str| {
        let begin = text.find(kind).unwrap() + kind.len();
        &text[begin..begin + text[begin..].find("```").unwrap()]
    };
    let mut s = Session::new("session-c10", "");
    std::fs::write(s.dir.join("rc.cir"), block("```spice\n")).unwrap();
    let mut answers = 0;
    for line in block("```text\n").lines() {
        if let Some(request) = line.strip_prefix("> ") {
            s.line(request);
        } else {
            let expected: Value = serde_json::from_str(line.strip_prefix("< ").unwrap()).unwrap();
            let mut answer = s.read();
            // The number of the build; C1 checks it.
            if let Some(v) = answer.pointer_mut("/result/version") {
                *v = expected["result"]["version"].clone();
            }
            assert!(close(&answer, &expected), "{answer}\n{expected}");
            answers += 1;
        }
    }
    assert_eq!(answers, 10);
    assert_eq!(s.end().0, Some(0));
}

#[test]
fn step074_c11_messages_that_are_no_requests() {
    let mut s = Session::new("session-c11", RC);
    for (line, id, code, message) in [
        (
            r#"{"id":1,"method":"hello"}"#,
            json!(1),
            -32600,
            r#"Invalid Request: "jsonrpc" must be "2.0""#,
        ),
        (
            r#"{"jsonrpc":"1.0","id":"a","method":"hello"}"#,
            json!("a"),
            -32600,
            r#"Invalid Request: "jsonrpc" must be "2.0""#,
        ),
        (
            r#"{"jsonrpc":"2.0","id":2}"#,
            json!(2),
            -32600,
            r#"Invalid Request: "method" must be a string"#,
        ),
        (
            r#"{"jsonrpc":"2.0","id":[],"method":"hello"}"#,
            Value::Null,
            -32600,
            r#"Invalid Request: "id" must be a string or a number"#,
        ),
        (
            r#"[{"jsonrpc":"2.0","id":2,"method":"hello"}]"#,
            Value::Null,
            -32600,
            "Invalid Request: one JSON object per line",
        ),
        (
            r#"{"jsonrpc":"2.0","id":3,"method":"fly"}"#,
            json!(3),
            -32601,
            "Method not found: fly",
        ),
        (
            r#"{"jsonrpc":"2.0","id":4,"method":"hello","params":[1]}"#,
            json!(4),
            -32602,
            r#""params" must be an object"#,
        ),
        (
            r#"{"jsonrpc":"2.0","id":5,"method":"load","params":{}}"#,
            json!(5),
            -32602,
            r#""netlist" must be a string"#,
        ),
    ] {
        let a = s.raw(line);
        assert_eq!(a["id"], id, "{a}");
        assert_eq!(a["error"], json!({"code": code, "message": message}));
    }
    let a = s.raw("{");
    assert_eq!(
        (&a["id"], &a["error"]["code"]),
        (&Value::Null, &json!(-32700))
    );
    // A notification gets no answer, and the session still works.
    s.line(r#"{"jsonrpc":"2.0","method":"hello"}"#);
    s.ok("hello", json!({}));
}

#[test]
fn step074_c12_other_errors() {
    let mut s = Session::loaded("session-c12", RC);
    for id in [json!(7), json!("1"), Value::Null] {
        let message = format!("E1113: unknown snapshot {id}");
        s.fails("restore", json!({"id": id}), -32004, &message);
    }
    s.ok("advance", json!({"until": "2m"}));
    let message = "E0350: advance_to: time 0.001 is before current time 0.002";
    s.fails("advance", json!({"until": "1m"}), -32007, message);
    s.fails(
        "get",
        json!({"signals": ["v(x)"]}),
        -32005,
        "E1114: unknown signal v(x)",
    );
    s.fails(
        "get",
        json!({"from": 2, "to": 1}),
        -32602,
        "\"from\" is after \"to\"",
    );
    s.fails(
        "get",
        json!({"form": 2}),
        -32602,
        "unknown key \"form\" in \"params\"",
    );
    let message = "\"until\" must be a number, or a text such as \"4.7k\"";
    for until in [json!("soon"), json!([1]), Value::Null] {
        s.fails("advance", json!({"until": until}), -32602, message);
    }
}

#[test]
fn step074_load_errors_leave_no_netlist() {
    let mut s = Session::loaded("session-load", RC);
    std::fs::write(s.dir.join("op.cir"), "op\nV1 a 0 1\nR1 a 0 1\n.op\n.end\n").unwrap();
    std::fs::write(
        s.dir.join("bad.cir"),
        "bad\nV1 a 0 1\nR1 a 0 x!\n.tran 1u 1m\n.end\n",
    )
    .unwrap();
    let message = "E1115: cannot load 'no.cir': cannot read the file";
    s.fails("load", json!({"netlist": "no.cir"}), -32006, message);
    s.fails("get", json!({}), -32001, "E1110: no netlist loaded");
    let message = "E1115: cannot load 'op.cir': it needs a .tran analysis";
    s.fails("load", json!({"netlist": "op.cir"}), -32006, message);
    let a = s.call("load", json!({"netlist": "bad.cir"}));
    let text = a["error"]["message"].as_str().unwrap();
    assert!(
        text.starts_with("E1115: cannot load 'bad.cir': E"),
        "{text}"
    );
    s.ok("load", json!({"netlist": "n.cir"}));
    assert_eq!(s.get("v(out)", 0.0).len(), 1);
}

/// Library parts: their columns as in a run, and a resistor next to them changes.
#[test]
fn step074_library_parts() {
    let library = Path::new(support::ROOT).join("library");
    let text = "part\nV1 in 0 5\nR1 in a 1k\nXD1 a 0 generic_led\n.tran 10u 1m\n.end\n";
    let mut s = Session::new("session-library", text);
    let params = json!({"netlist": "n.cir", "library": [library]});
    let r = s.ok("load", params);
    let run = cli(&[
        "run",
        "--library",
        library.to_str().unwrap(),
        s.dir.join("n.cir").to_str().unwrap(),
    ]);
    let header = run.out.lines().next().unwrap();
    let names: Vec<&str> = r["signals"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n.as_str().unwrap())
        .collect();
    assert_eq!(header, format!("time,{}", names.join(",")));
    s.ok("advance", json!({"until": "1m"}));
    let before = -s.get("i(v1)", 1e-3)[0].1;
    s.ok(
        "set_param",
        json!({"element": "R1", "key": "r", "value": 500}),
    );
    s.ok("advance", json!({"until": "2m"}));
    let after = -s.get("i(v1)", 2e-3)[0].1;
    assert!(before > 1e-3 && after > 1.8 * before, "{before} {after}");
}

#[test]
fn step074_c13_short_advance_has_no_progress() {
    let mut s = Session::loaded("session-c13", RC);
    let id = s.send("advance", json!({"until": "10u"}));
    let answer = s.read();
    assert_eq!((&answer["id"], answer.get("method")), (&json!(id), None));
}

#[test]
fn step074_c14_links_of_the_docs() {
    let (text, base) = repo_doc("docs/api/session.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
}

#[test]
fn step074_c15_a_broken_link_is_found() {
    let (text, base) = repo_doc("docs/api/session.md");
    let text = text + "\n[x](no-such-file.md)\n";
    assert_eq!(broken_links(&text, &base), ["no-such-file.md"]);
}

#[test]
fn step074_arguments_are_refused() {
    for (arg, text) in [
        ("x.cir", "unexpected argument 'x.cir'"),
        ("--fast", "unknown option '--fast'"),
    ] {
        let r = cli(&["session", arg]);
        assert_eq!(r.code, 2);
        assert!(r.err.contains(text), "{}", r.err);
    }
}

/// LoHuWiKa#381: `.tran` ends at 5 ms, the pulse does not.
#[test]
fn t381_a_pulse_goes_on_after_the_end_of_tran() {
    let text = "pulse\nV1 in 0 pulse(0 5 1m)\nR1 in 0 1k\n.tran 10u 5m\n.end\n";
    let mut s = Session::loaded("session-pulse", text);
    s.ok("advance", json!({"until": "20m"}));
    let curve = s.get("v(in)", 1.1e-3);
    assert!(curve.len() > 100);
    assert!(curve.iter().all(|p| p.1 == 5.0), "{curve:?}");
    // A width in the netlist counts.
    let text = text.replace("(0 5 1m)", "(0 5 1m 1u 1u 7m 50m)");
    let mut s = Session::loaded("session-pulse-width", &text);
    s.ok("advance", json!({"until": "20m"}));
    let curve = s.get("v(in)", 0.0);
    assert_eq!((at(&curve, 7.9e-3), at(&curve, 8.2e-3)), (5.0, 0.0));
}

/// LoHuWiKa#381: random values end with `.tran`: `load` says so. Notices of the import are there.
#[test]
fn t381_load_names_random_sources() {
    let text = "noise\nV1 in 0 telegraph(ton=1u toff=1u)\nR1 in 0 1k\n.tran 1u 100u\n.end\n";
    let mut s = Session::new("session-random", text);
    let r = s.ok("load", json!({"netlist": "n.cir"}));
    let notices = r["warnings"].as_array().unwrap();
    let end = "v1: random values up to the .tran end time only; constant after it";
    let has = |n: &Value| n.as_str().unwrap().ends_with(end);
    assert_eq!(notices.iter().filter(|n| has(n)).count(), 1, "{r}");
    std::fs::write(s.dir.join("n.cir"), RC).unwrap();
    let r = s.ok("load", json!({"netlist": "n.cir"}));
    assert_eq!(r["warnings"], json!([]));
}

/// LoHuWiKa#381: a wrong notification is dropped like a right one.
#[test]
fn t381_notifications_get_no_answer() {
    let mut s = Session::loaded("session-notify", RC);
    s.line(r#"{"jsonrpc":"2.0","method":"advance","params":[1]}"#);
    s.line(r#"{"jsonrpc":"2.0","method":"advance","expect_api":"99"}"#);
    s.line(r#"{"jsonrpc":"2.0","method":"fly"}"#);
    // `call` takes the next line: it has to be this answer.
    assert_eq!(s.ok("snapshot", json!({}))["time"], 0.0);
    // With an id the same is answered.
    let a = s.raw(r#"{"jsonrpc":"2.0","id":9,"method":"advance","params":[1]}"#);
    assert_eq!((&a["id"], &a["error"]["code"]), (&json!(9), &json!(-32602)));
}

/// LoHuWiKa#381: the id of a snapshot that is gone does not come back.
#[test]
fn t381_ids_are_not_used_again() {
    let mut s = Session::loaded("session-ids", RC);
    for id in 1..3 {
        assert_eq!(s.ok("snapshot", json!({}))["id"], id);
        s.ok("advance", json!({"until": f64::from(id) * 1e-3}));
    }
    s.ok("restore", json!({"id": 1}));
    assert_eq!(s.ok("snapshot", json!({}))["id"], 3);
    let gone = "E1113: unknown snapshot 2";
    s.fails("restore", json!({"id": 2}), -32004, gone);
    let missing = "\"id\" must be the id of a snapshot";
    s.fails("restore", json!({}), -32602, missing);
}

/// LoHuWiKa#381: a `stop` with a mistake ends nothing.
#[test]
fn t381_a_wrong_stop_is_refused() {
    let mut s = Session::new("session-stop", RC);
    let text = "unknown key \"x\" in \"params\"";
    s.fails("stop", json!({"x": 1}), -32602, text);
    s.ok("load", json!({"netlist": "n.cir"}));
    let a = s.send("advance", json!({"until": "5m"}));
    let b = s.send("stop", json!({"x": 1}));
    let done = s.read();
    assert_eq!(
        (&done["id"], &done["result"]["done"]),
        (&json!(a), &json!(true))
    );
    let refused = s.read();
    assert_eq!(
        (&refused["id"], &refused["error"]["message"]),
        (&json!(b), &json!(text))
    );
    s.ok("stop", json!({}));
    assert_eq!(s.end().0, Some(0));
}
