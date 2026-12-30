// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `serve --http` end to end: bind check, token, Origin (LoHuWiKa#021 C2, C7 to C11).
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use serde_json::{json, Value};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};

struct HttpServer {
    child: Child,
    addr: String,
    token: String,
    err: Arc<Mutex<Vec<String>>>,
    out: Arc<Mutex<Vec<String>>>,
}

impl HttpServer {
    fn start(name: &str) -> Self {
        Self::start_with(&temp_dir(name), None)
    }

    /// Start in `d`; `kicad`: socket of a fake KiCad.
    fn start_with(d: &std::path::Path, kicad: Option<&std::path::Path>) -> Self {
        let state = d.join("state");
        let mut cmd = mcp_command(d);
        if let Some(k) = kicad {
            cmd.env("KICAD_API_SOCKET", k);
        }
        let mut child = cmd
            .args(["serve", "--http", "127.0.0.1:0", "--state-dir"])
            .arg(&state)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let err = Arc::new(Mutex::new(Vec::new()));
        let out = Arc::new(Mutex::new(Vec::new()));
        for (r, all) in [
            (
                Box::new(child.stderr.take().unwrap()) as Box<dyn std::io::Read + Send>,
                Arc::clone(&err),
            ),
            (Box::new(child.stdout.take().unwrap()), Arc::clone(&out)),
        ] {
            std::thread::spawn(move || {
                use std::io::BufRead;
                for l in std::io::BufReader::new(r).lines().map_while(Result::ok) {
                    all.lock().unwrap().push(l);
                }
            });
        }
        let url = wait_line(&err, "lohuwika-mcp: listening on http://");
        let addr = url.strip_suffix("/mcp").unwrap().to_owned();
        let token = std::fs::read_to_string(state.join("session-token")).unwrap();
        Self {
            child,
            addr,
            token,
            err,
            out,
        }
    }

    fn auth(&self) -> String {
        format!("Authorization: Bearer {}\r\n", self.token)
    }
}

impl Drop for HttpServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

const LIST: &str = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
const STATUS: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"get_status","arguments":{}}}"#;

#[test]
fn c7_c10_correct_token_without_origin_works() {
    let s = HttpServer::start("c7");
    let (code, head, body) = post(&s.addr, &s.auth(), LIST);
    assert_eq!(code, 200, "{head}");
    assert!(head.contains("Content-Type: application/json"), "{head}");
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["result"]["tools"][0]["name"], "get_status");
    let (code, _, body) = post(&s.addr, &s.auth(), STATUS);
    assert_eq!(code, 200);
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(
        result(&v)["kicad"]["message"],
        "KiCad is not running or its API is disabled"
    );
    let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    let (code, _, body) = post(&s.addr, &s.auth(), note);
    assert_eq!((code, body.as_str()), (202, ""));
}

#[test]
fn c8_missing_or_wrong_token() {
    let s = HttpServer::start("c8");
    let wrong = format!("Authorization: Bearer {}x\r\n", s.token);
    let other = "Authorization: Bearer 0000000000000000000000000000000000000000000000000000000000000000\r\n";
    for extra in ["", wrong.as_str(), other, "Authorization: Basic abc\r\n"] {
        let (code, head, body) = post(&s.addr, extra, STATUS);
        assert_eq!(
            (code, body.as_str()),
            (401, "missing or wrong token"),
            "{extra}"
        );
        assert!(head.contains("WWW-Authenticate: Bearer"));
    }
    // No tool ran: the log has no tool line.
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(
        !s.err.lock().unwrap().iter().any(|l| l.contains("tool ")),
        "{:?}",
        s.err.lock().unwrap()
    );
}

#[test]
fn c11_origin_is_refused_even_with_token() {
    let s = HttpServer::start("c11");
    for origin in ["https://example.org", "http://127.0.0.1", "null"] {
        let extra = format!("Origin: {origin}\r\n{}", s.auth());
        let (code, _, body) = post(&s.addr, &extra, STATUS);
        assert_eq!((code, body.as_str()), (403, "forbidden origin"), "{origin}");
    }
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(!s.err.lock().unwrap().iter().any(|l| l.contains("tool ")));
}

#[test]
fn c9_token_not_in_log_or_stdout() {
    let s = HttpServer::start("c9");
    post(&s.addr, &s.auth(), LIST);
    post(&s.addr, &s.auth(), STATUS);
    let (_, _, body) = post(&s.addr, &s.auth(), STATUS);
    assert!(!body.contains(&s.token));
    std::thread::sleep(std::time::Duration::from_millis(100));
    let all: Vec<String> = s
        .err
        .lock()
        .unwrap()
        .iter()
        .chain(s.out.lock().unwrap().iter())
        .cloned()
        .collect();
    assert!(
        all.iter().any(|l| l == "lohuwika-mcp: tool get_status: ok"),
        "{all:?}"
    );
    for l in &all {
        assert!(!l.contains(&s.token), "token in {l}");
    }
}

#[test]
fn http_wrong_path_and_method() {
    let s = HttpServer::start("path");
    let (code, _, _) = http(
        &s.addr,
        &format!("GET /mcp HTTP/1.1\r\nHost: x\r\n{}\r\n", s.auth()),
    );
    assert_eq!(code, 405);
    let (code, _, _) = http(
        &s.addr,
        &format!(
            "POST /other HTTP/1.1\r\nHost: x\r\n{}Content-Length: 0\r\n\r\n",
            s.auth()
        ),
    );
    assert_eq!(code, 404);
    let v = json!({"x": 1}).to_string();
    let (code, _, body) = post(&s.addr, &s.auth(), &v);
    assert_eq!(code, 200);
    assert!(body.contains("invalid request"));
}

#[test]
fn c2_other_addresses_are_refused_before_any_socket() {
    let d = temp_dir("c2");
    // Hold a free port on 127.0.0.1 for the whole test: a real bind of 0.0.0.0 would now
    // fail with exit 1 ("cannot listen"), not with the usage error of exit 2. One bind
    // only: a released port can be taken by any other socket before a second bind
    // (LoHuWiKa#338, TC-338-1 in docs/TEST_CHANGES.md).
    let hold = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = hold.local_addr().unwrap().port();
    for (addr, host) in [
        (format!("0.0.0.0:{port}"), "0.0.0.0"),
        ("0.0.0.0:7000".to_owned(), "0.0.0.0"),
        (format!("localhost:{port}"), "localhost"),
        (format!("[::1]:{port}"), "[::1]"),
    ] {
        let out = mcp_command(&d)
            .args(["serve", "--http", &addr])
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{addr}");
        assert_eq!(
            String::from_utf8_lossy(&out.stderr),
            format!("lohuwika-mcp: error: refusing to bind {host}: only 127.0.0.1 is allowed\n")
        );
        assert!(out.stdout.is_empty());
    }
    assert!(!d.join("run").exists(), "no token files written");
}

#[test]
fn port_in_use_fails_without_token_files() {
    let d = temp_dir("inuse");
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap().to_string();
    let out = mcp_command(&d)
        .args(["serve", "--http", &addr])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!("lohuwika-mcp: error: cannot listen on {addr}: ")),
        "{err}"
    );
    assert!(!d.join("run").exists());
}

/// C8, C11 "no tool runs": a fake KiCad sees no request from refused calls.
#[cfg(unix)]
#[test]
fn c8_c11_refused_requests_reach_no_tool() {
    let d = temp_dir("c8k");
    let fake = FakeKicad::start(&d, Scenario::default());
    let s = HttpServer::start_with(&d, Some(&fake.path));
    let call = r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"kicad_get_version","arguments":{}}}"#;
    // Start checks are done once the server listens.
    let before = fake.seen().len();
    let wrong = "Authorization: Bearer 00\r\n".to_owned();
    let origin = format!("Origin: https://example.org\r\n{}", s.auth());
    for (extra, code) in [("", 401), (wrong.as_str(), 401), (origin.as_str(), 403)] {
        assert_eq!(post(&s.addr, extra, call).0, code);
    }
    assert_eq!(fake.seen().len(), before, "{:?}", fake.seen());
    let (code, _, body) = post(&s.addr, &s.auth(), call);
    assert_eq!(code, 200, "{body}");
    assert!(fake.seen().len() > before, "the allowed call reaches KiCad");
}

/// LoHuWiKa#356: 32 open connections; the next one gets 503 until one is free again.
#[test]
fn too_many_connections() {
    use std::io::Read;
    let s = HttpServer::start("limit");
    let connect = || std::net::TcpStream::connect(&s.addr).unwrap();
    let mut idle: Vec<_> = (0..lohuwika_mcp::http::MAX_CONNECTIONS)
        .map(|_| connect())
        .collect();
    // Sends nothing: a request that the server does not read could reset the connection.
    let mut more = connect();
    more.set_read_timeout(Some(WAIT)).unwrap();
    let mut text = String::new();
    more.read_to_string(&mut text).unwrap();
    assert!(
        text.starts_with("HTTP/1.1 503 Service Unavailable\r\n")
            && text.ends_with("\r\n\r\ntoo many connections"),
        "{text}"
    );
    // The other connections still work, and a closed one makes room.
    let one = idle.pop().unwrap();
    let request = format!("GET /mcp HTTP/1.1\r\n{}\r\n", s.auth());
    std::io::Write::write_all(&mut &one, request.as_bytes()).unwrap();
    let mut text = String::new();
    (&one).read_to_string(&mut text).unwrap();
    assert!(text.starts_with("HTTP/1.1 405 "), "{text}");
    drop(idle);
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(post(&s.addr, &s.auth(), LIST).0, 200);
}
