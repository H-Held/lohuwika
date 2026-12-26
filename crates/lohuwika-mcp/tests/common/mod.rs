// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test helpers: fake KiCad IPC server that replays the fixture, `lohuwika` stub, MCP
//! clients for stdio and HTTP.
#![allow(dead_code, clippy::unwrap_used)]

use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::AtomicBool;
#[cfg(unix)]
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Longest wait for one answer in tests.
pub const WAIT: Duration = Duration::from_secs(40);

/// Messages of `tests/fixtures/kicad-10.0.8-session.txt`.
pub fn fixture() -> HashMap<String, Vec<u8>> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kicad-10.0.8-session.txt"),
    )
    .unwrap();
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (name, hex) = l.split_once(' ').unwrap();
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            (name.to_owned(), bytes)
        })
        .collect()
}

/// Fresh empty folder for one test.
pub fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::var_os("CARGO_TARGET_TMPDIR")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("lohuwika-mcp-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).unwrap();
    base
}

/// How the fake KiCad answers.
#[derive(Clone)]
pub struct Scenario {
    /// Fixture entry for `GetVersion`.
    pub version: &'static str,
    /// Fixture entry for `GetLoHuWiKaEdaInfo`.
    pub fork: &'static str,
}

impl Default for Scenario {
    fn default() -> Self {
        Self {
            version: "version_10_0_8",
            fork: "fork_info_unhandled",
        }
    }
}

/// Fake KiCad 10 API server on a Unix socket. Speaks NNG REP over IPC, written here
/// independently of the crate's client code.
pub struct FakeKicad {
    /// Socket path.
    pub path: PathBuf,
    /// Type names of all requests received, in order.
    pub requests: Arc<Mutex<Vec<String>>>,
    /// Next request: read it, then close the connection and stop listening.
    pub die_on_next: Arc<AtomicBool>,
    /// Never answer (connection stays open).
    pub hang: Arc<AtomicBool>,
}

/// Type URL of a raw `ApiRequest` (field 2 = Any, its field 1 = type_url); tiny own parser.
fn request_type(req: &[u8]) -> String {
    fn varint(d: &[u8], p: &mut usize) -> u64 {
        let mut v = 0u64;
        let mut s = 0;
        loop {
            let b = d[*p];
            *p += 1;
            v |= u64::from(b & 0x7f) << s;
            if b & 0x80 == 0 {
                return v;
            }
            s += 7;
        }
    }
    fn field(d: &[u8], want: u64) -> Option<&[u8]> {
        let mut p = 0;
        while p < d.len() {
            let key = varint(d, &mut p);
            assert_eq!(key & 7, 2, "only length-delimited fields expected");
            let n = varint(d, &mut p) as usize;
            let v = &d[p..p + n];
            p += n;
            if key >> 3 == want {
                return Some(v);
            }
        }
        None
    }
    let any = field(req, 2).unwrap_or_default();
    let url = field(any, 1).unwrap_or_default();
    let url = String::from_utf8(url.to_vec()).unwrap();
    url.rsplit('/').next().unwrap().to_owned()
}

#[cfg(unix)]
impl FakeKicad {
    /// Start in `dir` (socket `dir/api.sock`).
    pub fn start(dir: &Path, sc: Scenario) -> Self {
        use std::os::unix::net::UnixListener;
        let path = dir.join("api.sock");
        let _ = std::fs::remove_file(&path);
        let l = UnixListener::bind(&path).unwrap();
        let fx = fixture();
        let requests = Arc::new(Mutex::new(Vec::new()));
        let die = Arc::new(AtomicBool::new(false));
        let hang = Arc::new(AtomicBool::new(false));
        let (r2, d2, h2, p2) = (
            Arc::clone(&requests),
            Arc::clone(&die),
            Arc::clone(&hang),
            path.clone(),
        );
        std::thread::spawn(move || {
            // TC-024-2: on `die_on_next` the socket is gone before the client sees the
            // connection close; else its next request could still reach the dying listener.
            let mut dying = None;
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                let mut hs = [0u8; 8];
                if s.read_exact(&mut hs).is_err() {
                    continue;
                }
                assert_eq!(hs, [0, b'S', b'P', 0, 0, 0x30, 0, 0], "REQ0 handshake");
                s.write_all(&[0, b'S', b'P', 0, 0, 0x31, 0, 0]).unwrap();
                let mut head = [0u8; 9];
                if s.read_exact(&mut head).is_err() {
                    continue;
                }
                assert_eq!(head[0], 1);
                let len = u64::from_be_bytes(head[1..].try_into().unwrap()) as usize;
                let mut payload = vec![0u8; len];
                s.read_exact(&mut payload).unwrap();
                let (id, body) = payload.split_at(4);
                assert_eq!(id[0] & 0x80, 0x80, "request id has the high bit");
                let ty = request_type(body);
                r2.lock().unwrap().push(ty.clone());
                if d2.load(Ordering::SeqCst) {
                    let _ = std::fs::remove_file(&p2);
                    dying = Some(s);
                    break;
                }
                if h2.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_secs(5));
                    continue;
                }
                let name = match ty.as_str() {
                    "kiapi.common.commands.Ping" => "ping_ok",
                    "kiapi.common.commands.GetVersion" => sc.version,
                    "kiapi.common.commands.GetLoHuWiKaEdaInfo" => sc.fork,
                    other => panic!("fake KiCad got unexpected {other}"),
                };
                let reply = &fx[name];
                let mut out = vec![1u8];
                out.extend_from_slice(&((reply.len() + 4) as u64).to_be_bytes());
                out.extend_from_slice(id);
                out.extend_from_slice(reply);
                let _ = s.write_all(&out);
            }
            drop(l);
            drop(dying);
        });
        Self {
            path,
            requests,
            die_on_next: die,
            hang,
        }
    }

    /// Requests so far.
    pub fn seen(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

/// Write the program `text` to `path` and make it executable, so that it can be started at once.
///
/// LoHuWiKa#340, as emu#103: a `cp` child writes the program, not this process. A write
/// descriptor of this process is inherited by every child that another test thread forks,
/// until that child calls `exec`. Starting the program in that window fails with `ETXTBSY`
/// ("Text file busy"). Writing to another name and renaming does not help: the open
/// descriptor belongs to the same file. TC-340-1 in docs/TEST_CHANGES.md.
#[cfg(unix)]
pub fn write_program(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt;
    let name = path.file_name().unwrap().to_string_lossy();
    let source = path.with_file_name(format!(".{name}.source"));
    std::fs::write(&source, text).unwrap();
    let status = Command::new("cp").arg(&source).arg(path).status().unwrap();
    assert!(status.success(), "cp {}: {status}", path.display());
    std::fs::remove_file(&source).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Write a `lohuwika` stub that prints `json` for `--version --json`. Returns its path.
pub fn lohuwika_stub(dir: &Path, json: &str) -> PathBuf {
    #[cfg(unix)]
    {
        let p = dir.join("lohuwika");
        write_program(&p, &format!("#!/bin/sh\necho '{json}'\n"));
        p
    }
    #[cfg(windows)]
    {
        let p = dir.join("lohuwika.cmd");
        std::fs::write(&p, format!("@echo {json}\r\n")).unwrap();
        p
    }
}

/// The `--version --json` text of a LoHuWiKa with `api`.
pub fn version_json(version: &str, api: &str) -> String {
    format!(
        r#"{{"api":"{api}","library_format":"0.2","name":"lohuwika","protocol":0,"version":"{version}"}}"#
    )
}

/// Command for the binary with a clean environment: no KiCad, no LoHuWiKa, no trace,
/// unless the test sets them.
pub fn mcp_command(dir: &Path) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_lohuwika-mcp"));
    c.env_remove("LOHUWIKA_BIN")
        .env_remove("LOHUWIKA_TRACE")
        .env_remove("KICAD_API_TOKEN")
        .env("KICAD_API_SOCKET", dir.join("no-kicad.sock"))
        .env("PATH", no_lohuwika_path(dir))
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .env("LOCALAPPDATA", dir.join("run"))
        .current_dir(dir);
    c
}

/// `PATH` without `lohuwika`: an empty folder; on Windows the system folder (needed for
/// `whoami` and `icacls`).
pub fn no_lohuwika_path(dir: &Path) -> std::ffi::OsString {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        PathBuf::from(root).join("System32").into_os_string()
    } else {
        dir.join("empty-path").into_os_string()
    }
}

/// A running `serve --stdio` with readers for both output streams.
pub struct Stdio1 {
    pub child: Child,
    stdin: Option<ChildStdin>,
    pub out: Receiver<String>,
    pub err_lines: Arc<Mutex<Vec<String>>>,
    pub out_lines: Arc<Mutex<Vec<String>>>,
    next_id: u64,
}

fn reader<R: Read + Send + 'static>(r: R, all: Arc<Mutex<Vec<String>>>) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in BufReader::new(r).lines() {
            let Ok(line) = line else { break };
            all.lock().unwrap().push(line.clone());
            let _ = tx.send(line);
        }
    });
    rx
}

impl Stdio1 {
    /// Start `lohuwika-mcp serve --stdio <args>` from `cmd`.
    pub fn start(mut cmd: Command, args: &[&str]) -> Self {
        cmd.arg("serve")
            .arg("--stdio")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let out_lines = Arc::new(Mutex::new(Vec::new()));
        let err_lines = Arc::new(Mutex::new(Vec::new()));
        let out = reader(child.stdout.take().unwrap(), Arc::clone(&out_lines));
        let _err = reader(child.stderr.take().unwrap(), Arc::clone(&err_lines));
        Self {
            stdin: child.stdin.take(),
            child,
            out,
            err_lines,
            out_lines,
            next_id: 1,
        }
    }

    /// Send one raw line, return the answer line.
    pub fn raw(&mut self, line: &str) -> Value {
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{line}").unwrap();
        s.flush().unwrap();
        let a = self
            .out
            .recv_timeout(WAIT)
            .expect("answer within the wait time");
        serde_json::from_str(&a).unwrap()
    }

    /// Send a request, return the answer.
    pub fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next_id;
        self.next_id += 1;
        let a = self.raw(
            &json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}).to_string(),
        );
        assert_eq!(a["id"], id);
        a
    }

    /// `tools/call`.
    pub fn call(&mut self, tool: &str, args: Value) -> Value {
        self.request("tools/call", json!({"name": tool, "arguments": args}))
    }

    /// Close stdin and wait for the exit; returns the exit code.
    pub fn finish(mut self) -> (i32, Vec<String>, Vec<String>) {
        drop(self.stdin.take());
        let code = self.child.wait().unwrap().code().unwrap_or(-1);
        std::thread::sleep(Duration::from_millis(100));
        let out = self.out_lines.lock().unwrap().clone();
        let err = self.err_lines.lock().unwrap().clone();
        (code, out, err)
    }

    /// Wait until a stderr line starts with `prefix`; returns the rest.
    pub fn err_value(&self, prefix: &str) -> String {
        wait_line(&self.err_lines, prefix)
    }
}

/// Wait until a line in `lines` starts with `prefix`; returns the rest.
pub fn wait_line(lines: &Arc<Mutex<Vec<String>>>, prefix: &str) -> String {
    for _ in 0..400 {
        if let Some(l) = lines
            .lock()
            .unwrap()
            .iter()
            .find_map(|l| l.strip_prefix(prefix))
        {
            return l.to_owned();
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    panic!(
        "no line starting with {prefix:?} in {:?}",
        lines.lock().unwrap()
    );
}

/// Structured result of a successful tool call.
pub fn result(a: &Value) -> &Value {
    assert!(a.get("error").is_none(), "unexpected error: {a}");
    assert_eq!(a["result"]["isError"], false);
    let text = a["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(&parsed, &a["result"]["structuredContent"]);
    &a["result"]["structuredContent"]
}

/// `(code, message)` of an error answer.
pub fn error(a: &Value) -> (i64, String) {
    (
        a["error"]["code"].as_i64().unwrap(),
        a["error"]["message"].as_str().unwrap().to_owned(),
    )
}

/// One raw HTTP request; returns `(status, headers, body)`.
pub fn http(addr: &str, raw: &str) -> (u16, String, String) {
    let mut s = std::net::TcpStream::connect(addr).unwrap();
    s.set_read_timeout(Some(WAIT)).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut buf = String::new();
    s.read_to_string(&mut buf).unwrap();
    let (head, body) = buf.split_once("\r\n\r\n").unwrap();
    let code = head[9..12].parse().unwrap();
    (code, head.to_owned(), body.to_owned())
}

/// HTTP POST of a JSON-RPC body to `/mcp` with extra header lines.
pub fn post(addr: &str, extra: &str, body: &str) -> (u16, String, String) {
    http(
        addr,
        &format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\n\
             Accept: application/json, text/event-stream\r\n{extra}Content-Length: {}\r\n\r\n{body}",
            body.len()
        ),
    )
}
