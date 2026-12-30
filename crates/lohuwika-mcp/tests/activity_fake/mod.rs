// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Fake KiCad 10 PCB editor for LoHuWiKa#026: a board of footprints and a selection that
//! the test changes while `lohuwika-mcp` polls. Answers `Ping`, `GetVersion`,
//! `GetLoHuWiKaEdaInfo` (from the 021 fixture), `GetOpenDocuments`, `GetItems`,
//! `GetSelection`. Items are encoded here with the field numbers of the KiCad 10.0.8 proto
//! files; `fake_footprint_matches_protoc` checks them against protoc output
//! (`tests/fixtures/kicad-10.0.8-activity.txt`).
#![allow(dead_code, clippy::unwrap_used)]

use lohuwika_mcp::proto::{self, Writer};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const P: &str = "type.googleapis.com/";

/// Messages of `tests/fixtures/kicad-10.0.8-activity.txt`.
pub fn activity_fixture() -> HashMap<String, Vec<u8>> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kicad-10.0.8-activity.txt"),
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

/// One footprint of the fake board.
#[derive(Debug, Clone, PartialEq)]
pub struct Fp {
    pub uuid: String,
    pub reference: String,
    pub value: String,
    pub x: i64,
    pub y: i64,
    pub rot: f64,
}

/// UUID of footprint number `n`.
pub fn uuid(n: usize) -> String {
    format!("{n:08x}-1111-4111-8111-111111111111")
}

impl Fp {
    /// Footprint `R<n>` at (x, y) nm.
    pub fn new(n: usize, x: i64, y: i64) -> Self {
        Self {
            uuid: uuid(n),
            reference: format!("R{n}"),
            value: "10k".into(),
            x,
            y,
            rot: 0.0,
        }
    }

    /// `FootprintInstance` as protoc writes it (fields in number order, defaults left out).
    pub fn encode(&self) -> Vec<u8> {
        let mut w = Writer::new();
        let mut id = Writer::new();
        id.string(1, &self.uuid);
        w.message(1, &id);
        let mut pos = Writer::new();
        pos.uint(1, self.x as u64);
        pos.uint(2, self.y as u64);
        w.message(2, &pos);
        let mut angle = Vec::new();
        if self.rot != 0.0 {
            angle.push(0x09);
            angle.extend_from_slice(&self.rot.to_bits().to_le_bytes());
        }
        w.bytes(3, &angle);
        w.uint(4, 3); // BL_F_Cu
        w.uint(5, 1); // LS_UNLOCKED
        let field = |name: &str, text: &str| {
            let mut t = Writer::new();
            t.string(5, text);
            let mut bt = Writer::new();
            bt.message(2, &t);
            let mut f = Writer::new();
            f.string(2, name);
            f.message(3, &bt);
            f
        };
        w.message(7, &field("Reference", &self.reference));
        w.message(8, &field("Value", &self.value));
        w.into_bytes()
    }
}

/// What the fake does.
#[derive(Default)]
pub struct State {
    pub fps: Vec<Fp>,
    /// Selected UUIDs.
    pub selection: Vec<String>,
    /// Project folder; `None`: no PCB open.
    pub project: Option<PathBuf>,
    /// Folder and name for `${KIPRJMOD}` and `${PROJECTNAME}`; `None`: no handler.
    pub variables: Option<(String, String)>,
    /// Answer `AS_BUSY` to board requests (KiCad during a drag).
    pub busy: bool,
    /// `(type, inner message)` of every request.
    pub requests: Vec<(String, Vec<u8>)>,
}

/// The fake.
pub struct FakePcb {
    pub path: PathBuf,
    pub state: Arc<Mutex<State>>,
}

fn any(type_name: &str, value: &[u8]) -> Writer {
    let mut w = Writer::new();
    w.string(1, &format!("{P}{type_name}"));
    w.bytes(2, value);
    w
}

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

/// `DocumentSpecifier` of the board `demo.kicad_pcb` in `project`.
pub fn doc(project: &Path) -> Vec<u8> {
    let mut p = Writer::new();
    p.string(1, "demo");
    p.string(2, &project.display().to_string());
    let mut d = Writer::new();
    d.uint(1, 3);
    d.string(4, "demo.kicad_pcb");
    d.message(5, &p);
    d.into_bytes()
}

fn parse_request(req: &[u8]) -> (String, Vec<u8>) {
    let f = proto::fields(req).unwrap();
    let a = proto::fields(proto::get_bytes(&f, 2).unwrap().unwrap()).unwrap();
    let url = proto::get_string(&a, 1).unwrap();
    (
        url.rsplit('.').next().unwrap().to_owned(),
        proto::get_bytes(&a, 2)
            .unwrap()
            .unwrap_or_default()
            .to_vec(),
    )
}

impl State {
    fn answer(&mut self, ty: &str, body: &[u8], fx: &HashMap<String, Vec<u8>>) -> Vec<u8> {
        self.requests.push((ty.to_owned(), body.to_vec()));
        let board = matches!(ty, "GetOpenDocuments" | "GetItems" | "GetSelection");
        if board && self.busy {
            return response(
                7,
                "KiCad is busy and cannot respond to API requests right now",
                None,
            );
        }
        match ty {
            "Ping" => fx["ping_ok"].clone(),
            "GetVersion" => fx["version_10_0_8"].clone(),
            "GetLoHuWiKaEdaInfo" => fx["fork_info_unhandled"].clone(),
            "GetOpenDocuments" => {
                let mut w = Writer::new();
                if let Some(p) = &self.project {
                    w.bytes(1, &doc(p));
                }
                response(
                    1,
                    "",
                    Some((
                        "kiapi.common.commands.GetOpenDocumentsResponse",
                        w.into_bytes(),
                    )),
                )
            }
            "GetItems" => {
                let mut w = Writer::new();
                w.uint(2, 1);
                for fp in &self.fps {
                    w.message(3, &any("kiapi.board.types.FootprintInstance", &fp.encode()));
                }
                response(
                    1,
                    "",
                    Some(("kiapi.common.commands.GetItemsResponse", w.into_bytes())),
                )
            }
            "GetSelection" => {
                let mut w = Writer::new();
                for u in &self.selection {
                    if let Some(fp) = self.fps.iter().find(|f| &f.uuid == u) {
                        w.message(1, &any("kiapi.board.types.FootprintInstance", &fp.encode()));
                    }
                }
                response(
                    1,
                    "",
                    Some(("kiapi.common.commands.SelectionResponse", w.into_bytes())),
                )
            }
            "ExpandTextVariables" if self.variables.is_some() => {
                let mut w = Writer::new();
                if let Some((dir, name)) = &self.variables {
                    w.string(1, dir);
                    w.string(1, name);
                }
                response(
                    1,
                    "",
                    Some((
                        "kiapi.common.commands.ExpandTextVariablesResponse",
                        w.into_bytes(),
                    )),
                )
            }
            other => response(5, &format!("no handler for {other}"), None),
        }
    }
}

impl FakePcb {
    /// Start in `dir` (socket `dir/api.sock`) with a board in `project` and `fps`.
    #[cfg(unix)]
    pub fn start(dir: &Path, project: &Path, fps: Vec<Fp>) -> Self {
        use std::os::unix::net::UnixListener;
        let path = dir.join("api.sock");
        let _ = std::fs::remove_file(&path);
        let l = UnixListener::bind(&path).unwrap();
        let state = Arc::new(Mutex::new(State {
            fps,
            project: Some(project.to_owned()),
            ..State::default()
        }));
        let st = Arc::clone(&state);
        let fx = super::common::fixture();
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                let st = Arc::clone(&st);
                let fx = fx.clone();
                std::thread::spawn(move || {
                    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
                    let mut hs = [0u8; 8];
                    if s.read_exact(&mut hs).is_err() {
                        return;
                    }
                    let _ = s.write_all(&[0, b'S', b'P', 0, 0, 0x31, 0, 0]);
                    let mut head = [0u8; 9];
                    if s.read_exact(&mut head).is_err() {
                        return;
                    }
                    let len = u64::from_be_bytes(head[1..].try_into().unwrap()) as usize;
                    let mut payload = vec![0u8; len];
                    if s.read_exact(&mut payload).is_err() {
                        return;
                    }
                    let (id, body) = payload.split_at(4);
                    let (ty, inner) = parse_request(body);
                    let reply = st.lock().unwrap().answer(&ty, &inner, &fx);
                    let mut out = vec![1u8];
                    out.extend_from_slice(&((reply.len() + 4) as u64).to_be_bytes());
                    out.extend_from_slice(id);
                    out.extend_from_slice(&reply);
                    let _ = s.write_all(&out);
                });
            }
        });
        Self { path, state }
    }

    /// Change the state.
    pub fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.state.lock().unwrap())
    }

    /// KiCad quits: the socket is gone, every new request finds no KiCad.
    pub fn close(&self) {
        let _ = std::fs::remove_file(&self.path);
    }

    /// Types of all requests so far.
    pub fn seen(&self) -> Vec<String> {
        self.with(|s| s.requests.iter().map(|(t, _)| t.clone()).collect())
    }
}
