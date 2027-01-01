// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Fake KiCad 10 PCB editor for LoHuWiKa#022: keeps a board of protobuf items, answers
//! the read requests, stages writes in commits like KiCad's `API_HANDLER_EDITOR`
//! (`BeginCommit`, items, `EndCommit` commit or drop), keeps an undo stack (one entry per
//! commit, like Ctrl+Z) and records every request. Board items come from
//! `tests/fixtures/kicad-10.0.8-board.txt` (protoc from the KiCad 10.0.8 proto files).
//! Also a small MCP stdio client that can wait longer than `common::WAIT`.
#![allow(dead_code, clippy::unwrap_used)]

use super::common::nng::{self, Answer};
use lohuwika_mcp::proto::{self, Writer};
use lohuwika_mcp::{board, footprint};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Messages of `tests/fixtures/kicad-10.0.8-board.txt`.
pub fn board_fixture() -> HashMap<String, Vec<u8>> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kicad-10.0.8-board.txt"),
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

/// UUIDs of the fixture items.
pub const R1: &str = "11111111-1111-4111-8111-111111111111";
pub const R2_LOCKED: &str = "22222222-2222-4222-8222-222222222222";
pub const TRACK_GND: &str = "33333333-3333-4333-8333-333333333333";
pub const VIA_VCC: &str = "44444444-4444-4444-8444-444444444444";
pub const TRACK_LOCKED: &str = "55555555-5555-4555-8555-555555555555";
/// Commit ids the fake hands out: `c0ffee00-...-<n>`.
pub fn commit_id(n: usize) -> String {
    format!("c0ffee00-0000-4000-8000-{n:012}")
}

const P: &str = "type.googleapis.com/";

/// One item: full type name and encoded message.
pub type Item = (String, Vec<u8>);

/// What the fake does.
#[derive(Default)]
pub struct State {
    /// Committed board.
    pub items: Vec<Item>,
    /// Open commit: id and staged board.
    staged: Option<(String, Vec<Item>)>,
    /// Board before each commit (Ctrl+Z restores the last one).
    pub undo: Vec<Vec<Item>>,
    /// Messages of the commits.
    pub commits: Vec<String>,
    /// `(type, inner message)` of every request.
    pub requests: Vec<(String, Vec<u8>)>,
    /// Net names.
    pub nets: Vec<String>,
    /// `DocumentSpecifier` of the open board; `None`: no PCB editor.
    pub doc: Option<Vec<u8>>,
    /// Answer every `CreateItems` with this status and text.
    pub reject_create: Option<(u64, String)>,
    /// `BeginCommit` answers without an id.
    pub no_commit_id: bool,
    /// `DeleteItems` answers `IDS_IMMUTABLE` for every item and deletes nothing.
    pub immutable: bool,
    /// Close the connection and stop when a request of this type arrives.
    pub die_on: Option<String>,
    /// The board was closed after `GetOpenDocuments`: every request with a document
    /// gets KiCad's "not open" answer.
    pub closed_after_open: bool,
    /// Answer every board request with `AS_BUSY`.
    pub busy: bool,
    /// A write arrived without an open commit.
    pub write_outside_commit: bool,
    /// The board file, for `SaveDocument`.
    pub file: Option<PathBuf>,
    /// Refuse `SaveDocument`.
    pub no_save: bool,
    commit_count: usize,
}

/// The fake.
pub struct FakeBoard {
    /// Socket.
    pub path: PathBuf,
    /// State, shared with the server thread.
    pub state: Arc<Mutex<State>>,
}

fn uuid_of(msg: &[u8]) -> String {
    let f = proto::fields(msg).unwrap();
    proto::get_bytes(&f, 1)
        .unwrap()
        .map(|k| proto::get_string(&proto::fields(k).unwrap(), 1).unwrap())
        .unwrap_or_default()
}

fn any(type_name: &str, value: &[u8]) -> Writer {
    let mut w = Writer::new();
    w.string(1, &format!("{P}{type_name}"));
    w.bytes(2, value);
    w
}

fn parse_any(a: &[u8]) -> Item {
    let f = proto::fields(a).unwrap();
    let url = proto::get_string(&f, 1).unwrap();
    (
        url.rsplit('/').next().unwrap().to_owned(),
        proto::get_bytes(&f, 2)
            .unwrap()
            .unwrap_or_default()
            .to_vec(),
    )
}

/// `ApiResponse` with status and an optional message.
fn response(status: u64, error: &str, msg: Option<(&str, Vec<u8>)>) -> Vec<u8> {
    let mut h = Writer::new();
    h.string(1, "6f1b6a52-6f0e-4a8e-9a3c-0d0b2a1c3e10");
    let mut st = Writer::new();
    st.uint(1, status);
    st.string(2, error);
    let mut r = Writer::new();
    r.message(1, &h);
    r.message(2, &st);
    if let Some((t, v)) = msg {
        r.message(3, &any(t, &v));
    }
    r.into_bytes()
}

fn ok(type_name: &str, v: Writer) -> Vec<u8> {
    response(1, "", Some((type_name, v.into_bytes())))
}

fn kiid(id: &str) -> Writer {
    let mut w = Writer::new();
    w.string(1, id);
    w
}

/// `KiCadObjectType` to item type names.
fn kot(t: u64) -> &'static str {
    match t {
        1 => "kiapi.board.types.FootprintInstance",
        11 => "kiapi.board.types.Track",
        12 => "kiapi.board.types.Via",
        _ => "?",
    }
}

/// Pads of a footprint item.
fn pads_of((t, m): &Item) -> Vec<Item> {
    if t != "kiapi.board.types.FootprintInstance" {
        return Vec::new();
    }
    let f = proto::fields(m).unwrap();
    let Some(def) = proto::get_bytes(&f, 6).unwrap() else {
        return Vec::new();
    };
    proto::get_all_bytes(&proto::fields(def).unwrap(), 11)
        .unwrap()
        .into_iter()
        .map(parse_any)
        .filter(|(t, _)| t == "kiapi.board.types.Pad")
        .collect()
}

const BUSY: &str = "KiCad is busy and cannot respond to API requests right now";

impl State {
    fn board_doc_ok(&self, header: Option<&[u8]>) -> Result<(), Vec<u8>> {
        let doc = header
            .and_then(|h| proto::get_bytes(&proto::fields(h).unwrap(), 1).unwrap())
            .map(<[u8]>::to_vec);
        match (&self.doc, doc) {
            (Some(d), Some(x)) if *d == x && !self.closed_after_open => Ok(()),
            (_, x) => {
                let name = x
                    .map(|x| proto::get_string(&proto::fields(&x).unwrap(), 4).unwrap())
                    .unwrap_or_default();
                Err(response(
                    3,
                    &format!("the requested document {name} is not open"),
                    None,
                ))
            }
        }
    }

    /// The board of `file` with the footprints where they are now. A footprint in the file is
    /// `(footprint ... (uuid "...") (at x y degrees)` on one line.
    fn board_text(&self, file: &Path) -> String {
        let mut text = std::fs::read_to_string(file).unwrap();
        for (t, m) in &self.items {
            let key = format!("(uuid \"{}\") (at ", uuid_of(m));
            let Some(start) = text.find(&key).map(|k| k + key.len()) else {
                continue;
            };
            assert_eq!(t, "kiapi.board.types.FootprintInstance");
            let end = start + text[start..].find(')').unwrap();
            let (x, y, deg) =
                footprint::placement(&board::Item::from_any(&any(t, m).into_bytes()).unwrap());
            text.replace_range(start..end, &format!("{x} {y} {deg}"));
        }
        text
    }

    fn target(&mut self) -> &mut Vec<Item> {
        if self.staged.is_none() {
            self.write_outside_commit = true;
        }
        match &mut self.staged {
            Some((_, s)) => s,
            None => &mut self.items,
        }
    }

    fn answer(&mut self, ty: &str, body: &[u8], fx: &HashMap<String, Vec<u8>>) -> Vec<u8> {
        let f = proto::fields(body).unwrap();
        // Field 1 is the header in every board request (GetOpenDocuments: the type).
        let header = proto::get_bytes(&f, 1).ok().flatten();
        let board_request = !matches!(ty, "Ping" | "GetVersion" | "GetLoHuWiKaEdaInfo");
        if self.busy && board_request {
            return response(7, BUSY, None);
        }
        match ty {
            "Ping" => response(1, "", Some(("google.protobuf.Empty", Vec::new()))),
            "GetVersion" => fx["version_10_0_8"].clone(),
            "GetLoHuWiKaEdaInfo" => fx["fork_info_unhandled"].clone(),
            "GetOpenDocuments" => match &self.doc {
                None => response(
                    5,
                    "no handler available for request of type kiapi.common.commands.GetOpenDocuments",
                    None,
                ),
                Some(d) => {
                    let mut w = Writer::new();
                    w.bytes(1, d);
                    ok("kiapi.common.commands.GetOpenDocumentsResponse", w)
                }
            },
            "GetItems" | "GetItemsById" => {
                if let Err(e) = self.board_doc_ok(header) {
                    return e;
                }
                let found: Vec<Item> = if ty == "GetItems" {
                    let kinds = proto::get_uints(&f, 2).unwrap();
                    self.items
                        .iter()
                        .filter(|(t, _)| kinds.iter().any(|k| kot(*k) == t))
                        .cloned()
                        .collect()
                } else {
                    let ids: Vec<String> = proto::get_all_bytes(&f, 2)
                        .unwrap()
                        .iter()
                        .map(|k| proto::get_string(&proto::fields(k).unwrap(), 1).unwrap())
                        .collect();
                    // Like BOARD::ResolveItem, KiCad also finds pads inside footprints.
                    let v: Vec<Item> = self
                        .items
                        .iter()
                        .flat_map(|it| std::iter::once(it.clone()).chain(pads_of(it)))
                        .filter(|(_, m)| ids.contains(&uuid_of(m)))
                        .collect();
                    if v.is_empty() {
                        return response(3, "none of the requested IDs were found or valid", None);
                    }
                    v
                };
                let mut w = Writer::new();
                w.uint(2, 1);
                for (t, m) in &found {
                    w.message(3, &any(t, m));
                }
                ok("kiapi.common.commands.GetItemsResponse", w)
            }
            "SaveCopyOfDocument" | "SaveDocument" => {
                // Field 1 is the document itself, without a header.
                let mut h = Writer::new();
                h.bytes(1, header.unwrap_or_default());
                if let Err(e) = self.board_doc_ok(Some(&h.into_bytes())) {
                    return e;
                }
                let file = self.file.clone().unwrap();
                let path = if ty == "SaveDocument" {
                    file.clone()
                } else {
                    PathBuf::from(proto::get_string(&f, 2).unwrap())
                };
                if self.no_save && ty == "SaveDocument" {
                    return response(3, "the file is read-only", None);
                }
                std::fs::write(path, self.board_text(&file)).unwrap();
                response(1, "", Some(("google.protobuf.Empty", Vec::new())))
            }
            "GetNets" => {
                let mut w = Writer::new();
                for n in &self.nets {
                    let mut net = Writer::new();
                    net.string(2, n);
                    w.message(1, &net);
                }
                ok("kiapi.board.commands.NetsResponse", w)
            }
            "BeginCommit" => {
                if let Err(e) = self.board_doc_ok(header) {
                    return e;
                }
                if self.staged.is_some() {
                    return response(
                        3,
                        "the client lohuwika-mcp already has a commit in progress",
                        None,
                    );
                }
                self.commit_count += 1;
                let id = commit_id(self.commit_count);
                self.staged = Some((id.clone(), self.items.clone()));
                let mut w = Writer::new();
                if !self.no_commit_id {
                    w.message(1, &kiid(&id));
                }
                ok("kiapi.common.commands.BeginCommitResponse", w)
            }
            "EndCommit" => {
                let id = proto::get_bytes(&f, 1)
                    .unwrap()
                    .map(|k| proto::get_string(&proto::fields(k).unwrap(), 1).unwrap())
                    .unwrap_or_default();
                let action = proto::get_uint(&f, 2).unwrap();
                let message = proto::get_string(&f, 3).unwrap();
                let Some((sid, staged)) = self.staged.take() else {
                    return response(
                        3,
                        "the client lohuwika-mcp does not has a commit in progress",
                        None,
                    );
                };
                if action == 1 {
                    if sid != id {
                        self.staged = Some((sid, staged));
                        return response(
                            3,
                            &format!("the id {id} does not match the commit in progress"),
                            None,
                        );
                    }
                    self.undo.push(std::mem::replace(&mut self.items, staged));
                    self.commits.push(message);
                }
                ok("kiapi.common.commands.EndCommitResponse", Writer::new())
            }
            "CreateItems" | "UpdateItems" => {
                if let Err(e) = self.board_doc_ok(header) {
                    return e;
                }
                if ty == "CreateItems" {
                    if let Some((code, text)) = self.reject_create.clone() {
                        return response(code, &text, None);
                    }
                }
                let mut w = Writer::new();
                w.message(1, &Writer::new());
                w.uint(2, 1);
                for a in proto::get_all_bytes(&f, 2).unwrap() {
                    let (t, m) = parse_any(a);
                    let id = uuid_of(&m);
                    let target = self.target();
                    let at = target.iter().position(|(_, x)| uuid_of(x) == id);
                    let (code, text) = match (ty, at) {
                        ("CreateItems", Some(_)) => {
                            (3, format!("an item with UUID {id} already exists"))
                        }
                        ("CreateItems", None) => {
                            target.push((t.clone(), m.clone()));
                            (1, String::new())
                        }
                        (_, Some(i)) => {
                            target[i] = (t.clone(), m.clone());
                            (1, String::new())
                        }
                        (_, None) => (4, format!("an item with UUID {id} does not exist")),
                    };
                    let mut st = Writer::new();
                    st.uint(1, code);
                    st.string(2, &text);
                    let mut r = Writer::new();
                    r.message(1, &st);
                    r.message(2, &any(&t, &m));
                    w.message(3, &r);
                }
                let name = if ty == "CreateItems" {
                    "kiapi.common.commands.CreateItemsResponse"
                } else {
                    "kiapi.common.commands.UpdateItemsResponse"
                };
                ok(name, w)
            }
            "DeleteItems" => {
                // KiCad answers a wrong document here with AS_UNHANDLED, no text.
                if self.board_doc_ok(header).is_err() {
                    return response(5, "", None);
                }
                let mut w = Writer::new();
                w.message(1, &Writer::new());
                w.uint(2, 1);
                for k in proto::get_all_bytes(&f, 2).unwrap() {
                    let id = proto::get_string(&proto::fields(k).unwrap(), 1).unwrap();
                    let immutable = self.immutable;
                    let target = self.target();
                    let before = target.len();
                    target.retain(|(_, m)| immutable || uuid_of(m) != id);
                    let mut r = Writer::new();
                    r.message(1, &kiid(&id));
                    r.uint(2, match target.len() < before {
                        _ if immutable => 3,
                        true => 1,
                        false => 2,
                    });
                    w.message(3, &r);
                }
                ok("kiapi.common.commands.DeleteItemsResponse", w)
            }
            other => response(
                5,
                &format!("no handler available for request of type {other}"),
                None,
            ),
        }
    }
}

impl FakeBoard {
    /// Board with the fixture items, nets GND and VCC, open as `demo.kicad_pcb` in the
    /// project folder `project_dir`.
    pub fn start(dir: &Path, project_dir: &Path) -> Self {
        let bx = board_fixture();
        let mut doc = Writer::new();
        doc.uint(1, 3);
        doc.string(4, "demo.kicad_pcb");
        let mut prj = Writer::new();
        prj.string(1, "demo");
        prj.string(2, &project_dir.to_string_lossy());
        doc.message(5, &prj);
        let st = State {
            items: vec![
                (
                    "kiapi.board.types.FootprintInstance".into(),
                    bx["fp_r1"].clone(),
                ),
                (
                    "kiapi.board.types.FootprintInstance".into(),
                    bx["fp_r2_locked"].clone(),
                ),
                ("kiapi.board.types.Track".into(), bx["track_gnd"].clone()),
                ("kiapi.board.types.Track".into(), bx["track_locked"].clone()),
                ("kiapi.board.types.Via".into(), bx["via_vcc"].clone()),
            ],
            nets: vec![String::new(), "GND".into(), "VCC".into()],
            doc: Some(doc.into_bytes()),
            ..State::default()
        };
        Self::serve(dir, st)
    }

    #[cfg(unix)]
    fn serve(dir: &Path, st: State) -> Self {
        let state = Arc::new(Mutex::new(st));
        let s2 = Arc::clone(&state);
        let fx = super::common::fixture();
        let path = nng::serve(dir, move |req| {
            let (ty, body) = nng::inner(req);
            let short = ty.rsplit('.').next().unwrap().to_owned();
            let mut st = s2.lock().unwrap();
            st.requests.push((ty, body.clone()));
            if st.die_on.as_deref() == Some(short.as_str()) {
                return Answer::Die;
            }
            Answer::Reply(st.answer(&short, &body, &fx))
        });
        Self { path, state }
    }

    /// Committed board.
    pub fn items(&self) -> Vec<Item> {
        self.state.lock().unwrap().items.clone()
    }

    /// One item of the committed board.
    pub fn item(&self, uuid: &str) -> Option<Item> {
        self.items().into_iter().find(|(_, m)| uuid_of(m) == uuid)
    }

    /// Type names of all requests, short (`BeginCommit`).
    pub fn seen(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .requests
            .iter()
            .map(|(t, _)| t.rsplit('.').next().unwrap().to_owned())
            .collect()
    }

    /// Forget the requests so far.
    pub fn clear(&self) {
        self.state.lock().unwrap().requests.clear();
    }

    /// Ctrl+Z: restore the board before the last commit.
    pub fn undo(&self) {
        let mut st = self.state.lock().unwrap();
        if let Some(b) = st.undo.pop() {
            st.items = b;
        }
    }

    /// Requests that change the board.
    pub fn writes(&self) -> Vec<String> {
        self.seen()
            .into_iter()
            .filter(|t| {
                matches!(
                    t.as_str(),
                    "BeginCommit" | "EndCommit" | "CreateItems" | "UpdateItems" | "DeleteItems"
                )
            })
            .collect()
    }
}

/// `lohuwika-mcp serve --stdio` with a long wait for single answers.
pub struct Mcp {
    pub child: Child,
    stdin: Option<ChildStdin>,
    out: Receiver<String>,
    pub err: Arc<Mutex<Vec<String>>>,
    next: u64,
}

impl Mcp {
    pub fn start(mut cmd: Command, args: &[&str]) -> Self {
        cmd.arg("serve")
            .arg("--stdio")
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = cmd.spawn().unwrap();
        let (tx, out) = mpsc::channel();
        let so = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(so).lines() {
                let Ok(l) = l else { break };
                let _ = tx.send(l);
            }
        });
        let err = Arc::new(Mutex::new(Vec::new()));
        let (e2, se) = (Arc::clone(&err), child.stderr.take().unwrap());
        std::thread::spawn(move || {
            for l in BufReader::new(se).lines() {
                let Ok(l) = l else { break };
                e2.lock().unwrap().push(l);
            }
        });
        Self {
            stdin: child.stdin.take(),
            child,
            out,
            err,
            next: 1,
        }
    }

    /// Send a `tools/call` without waiting; returns the request id.
    pub fn send(&mut self, tool: &str, args: Value) -> u64 {
        let id = self.next;
        self.next += 1;
        let line = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
                          "params": {"name": tool, "arguments": args}});
        let s = self.stdin.as_mut().unwrap();
        writeln!(s, "{line}").unwrap();
        s.flush().unwrap();
        id
    }

    /// Next answer within `wait`.
    pub fn recv(&mut self, wait: Duration) -> Option<Value> {
        self.out
            .recv_timeout(wait)
            .ok()
            .map(|a| serde_json::from_str(&a).unwrap())
    }

    /// `tools/call` and its answer (40 s at most).
    pub fn call(&mut self, tool: &str, args: Value) -> Value {
        let id = self.send(tool, args);
        let a = self.recv(super::common::WAIT).expect("answer");
        assert_eq!(a["id"], id);
        a
    }

    /// Wait for a stderr line that starts with `prefix`; returns the rest.
    pub fn err_value(&self, prefix: &str) -> String {
        super::common::wait_line(&self.err, prefix)
    }

    pub fn finish(mut self) -> Vec<String> {
        drop(self.stdin.take());
        let _ = self.child.wait();
        std::thread::sleep(Duration::from_millis(100));
        let e = self.err.lock().unwrap().clone();
        e
    }
}
