// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#025 through the binary `lohuwika-mcp serve --stdio`: the open project comes from
//! a fake KiCad IPC server (`GetOpenDocuments`), the simulation from the real `lohuwika`.
//! Unix only: Unix socket.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;
mod sim_support;

use common::script::{is_gone, script};
use common::{error, fixture, mcp_command, result, temp_dir, Stdio1};
use lohuwika_mcp::kicad;
use lohuwika_mcp::proto::{self, Writer};
use serde_json::json;
use sim_support::{project, real_lohuwika};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Fake KiCad 10 with one open board of the project in `project` (`None`: nothing open).
struct FakeKicad {
    socket: PathBuf,
    seen: Arc<Mutex<Vec<String>>>,
}

fn reply(status: u64, inner_type: &str, value: &[u8]) -> Vec<u8> {
    let mut st = Writer::new();
    st.uint(1, status);
    let mut any = Writer::new();
    any.string(1, &format!("type.googleapis.com/{inner_type}"));
    any.bytes(2, value);
    let mut w = Writer::new();
    w.message(1, &Writer::new());
    w.message(2, &st);
    w.message(3, &any);
    w.into_bytes()
}

fn request_type(req: &[u8]) -> String {
    let f = proto::fields(req).unwrap();
    let any = proto::fields(proto::get_bytes(&f, 2).unwrap().unwrap()).unwrap();
    let url = proto::get_string(&any, 1).unwrap();
    url.rsplit('/').next().unwrap().to_owned()
}

fn answer(ty: &str, project: Option<&Path>) -> Vec<u8> {
    let fx = fixture();
    match (ty, project) {
        ("kiapi.common.commands.Ping", _) => fx["ping_ok"].clone(),
        ("kiapi.common.commands.GetVersion", _) => fx["version_10_0_8"].clone(),
        ("kiapi.common.commands.GetLoHuWiKaEdaInfo", _) => fx["fork_info_unhandled"].clone(),
        ("kiapi.common.commands.GetOpenDocuments", Some(p)) => {
            let mut pr = Writer::new();
            pr.string(1, "rc");
            pr.string(2, p.to_str().unwrap());
            let mut d = Writer::new();
            d.uint(1, 3);
            d.string(4, "rc.kicad_pcb");
            d.message(5, &pr);
            let mut w = Writer::new();
            w.message(1, &d);
            reply(
                kicad::AS_OK,
                "kiapi.common.commands.GetOpenDocumentsResponse",
                &w.into_bytes(),
            )
        }
        ("kiapi.common.commands.GetOpenDocuments", None) => {
            reply(kicad::AS_UNHANDLED, "google.protobuf.Empty", &[])
        }
        ("kiapi.common.commands.ExpandTextVariables", None) => {
            let mut w = Writer::new();
            w.string(1, "${KIPRJMOD}");
            w.string(1, "${PROJECTNAME}");
            reply(
                kicad::AS_OK,
                "kiapi.common.commands.ExpandTextVariablesResponse",
                &w.into_bytes(),
            )
        }
        (other, _) => panic!("fake KiCad got unexpected {other}"),
    }
}

impl FakeKicad {
    fn start(dir: &Path, project: Option<PathBuf>) -> Self {
        use std::os::unix::net::UnixListener;
        let socket = dir.join("api.sock");
        let _ = std::fs::remove_file(&socket);
        let l = UnixListener::bind(&socket).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&seen);
        std::thread::spawn(move || {
            for s in l.incoming() {
                let Ok(mut s) = s else { break };
                let mut hs = [0u8; 8];
                if s.read_exact(&mut hs).is_err() {
                    continue;
                }
                s.write_all(&[0, b'S', b'P', 0, 0, 0x31, 0, 0]).unwrap();
                let mut head = [0u8; 9];
                if s.read_exact(&mut head).is_err() {
                    continue;
                }
                let len = u64::from_be_bytes(head[1..].try_into().unwrap()) as usize;
                let mut payload = vec![0u8; len];
                s.read_exact(&mut payload).unwrap();
                let (id, body) = payload.split_at(4);
                let ty = request_type(body);
                s2.lock().unwrap().push(ty.clone());
                let r = answer(&ty, project.as_deref());
                let mut out = vec![1u8];
                out.extend_from_slice(&((r.len() + 4) as u64).to_be_bytes());
                out.extend_from_slice(id);
                out.extend_from_slice(&r);
                let _ = s.write_all(&out);
            }
        });
        Self { socket, seen }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

fn session(d: &Path, k: &FakeKicad, allow: &str) -> Stdio1 {
    let mut c = mcp_command(d);
    c.env("KICAD_API_SOCKET", &k.socket)
        .env("LOHUWIKA_BIN", real_lohuwika())
        .env("TMPDIR", d.join("tmp"));
    std::fs::create_dir_all(d.join("tmp")).unwrap();
    Stdio1::start(c, &["--allow", allow])
}

/// C1, C6 through the binary: project of the open board, run and tests.
#[test]
fn c1_c6_open_board_is_simulated() {
    let d = temp_dir("simk-c1");
    let pro = project(&d, &|s| s);
    let folder = pro.parent().unwrap().to_owned();
    let k = FakeKicad::start(&d, Some(folder.clone()));
    let mut s = session(&d, &k, "read,simulate");
    let a = s.call("sim_run", json!({"analysis": "tran"}));
    let r = result(&a);
    assert_eq!(r["status"], "finished", "{r}");
    assert_eq!(r["summary"]["x_end"], 0.005);
    let a = s.call(
        "sim_read_waveform",
        json!({"run_id": "run-1", "signal": "v(/out)", "max_points": 500}),
    );
    assert_eq!(result(&a)["returned_points"], 500);
    let a = s.call("sim_run_tests", json!({}));
    let t = result(&a);
    assert_eq!(t["message"], "matched 2 tests", "{t}");
    assert_eq!(t["counts"], json!({"passed": 1, "failed": 1, "errors": 0}));
    // KiCad was only asked which document is open: no save, no edit.
    let asked: Vec<String> = k
        .seen()
        .into_iter()
        .filter(|t| {
            !t.ends_with("Ping") && !t.ends_with("GetVersion") && !t.ends_with("GetLoHuWiKaEdaInfo")
        })
        .collect();
    assert_eq!(asked, vec!["kiapi.common.commands.GetOpenDocuments"; 2]);
    let (code, _, err) = s.finish();
    assert_eq!(code, 0);
    assert!(
        err.iter().any(|l| l == "lohuwika-mcp: tool sim_run: ok"),
        "{err:?}"
    );
    // The run folders are gone with the server.
    assert_eq!(std::fs::read_dir(d.join("tmp")).unwrap().count(), 0);
}

/// No open document: -32008, no simulation.
#[test]
fn nothing_open_is_no_document() {
    let d = temp_dir("simk-none");
    let k = FakeKicad::start(&d, None);
    let mut s = session(&d, &k, "simulate");
    for tool in ["sim_run", "sim_run_tests"] {
        let a = s.call(tool, json!({}));
        assert_eq!(error(&a), (-32008, "no open document".into()), "{a}");
        assert_eq!(a["error"]["data"]["error"], "no_document");
    }
    assert_eq!(std::fs::read_dir(d.join("tmp")).unwrap().count(), 0);
}

/// KiCad not running: its problem, no simulation.
#[test]
fn kicad_not_running() {
    let d = temp_dir("simk-nokicad");
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_BIN", real_lohuwika());
    let mut s = Stdio1::start(c, &["--allow", "simulate"]);
    let a = s.call("sim_run", json!({}));
    assert_eq!(
        error(&a),
        (-32002, "KiCad is not running or its API is disabled".into())
    );
}

/// C15: `--allow read` may not simulate; KiCad gets no document request.
#[test]
fn c15_read_session_is_refused() {
    let d = temp_dir("simk-c15");
    let pro = project(&d, &|s| s);
    let k = FakeKicad::start(&d, Some(pro.parent().unwrap().to_owned()));
    let mut s = session(&d, &k, "read");
    let a = s.call("sim_run", json!({"analysis": "tran"}));
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool sim_run needs level simulate, session has read".into()
        )
    );
    assert_eq!(a["error"]["data"]["error"], "permission_denied");
    assert!(!k.seen().iter().any(|t| t.ends_with("GetOpenDocuments")));
    // The tool list shows the level.
    let a = s.request("tools/list", json!({}));
    let tools = a["result"]["tools"].as_array().unwrap();
    for name in [
        "sim_run",
        "sim_status",
        "sim_read_waveform",
        "sim_stop",
        "sim_run_tests",
    ] {
        let t = tools.iter().find(|t| t["name"] == name).unwrap();
        assert!(
            t["description"]
                .as_str()
                .unwrap()
                .ends_with("Permission level: simulate."),
            "{t}"
        );
        assert_eq!(t["annotations"]["readOnlyHint"], false);
    }
}

/// A project folder that is not absolute, or one without the project files, is no document.
#[test]
fn relative_or_empty_project_folder_is_no_document() {
    let d = temp_dir("simk-rel");
    for folder in [PathBuf::from("rc"), d.join("empty")] {
        let k = FakeKicad::start(&d, Some(folder));
        let mut s = session(&d, &k, "simulate");
        let a = s.call("sim_run", json!({}));
        assert_eq!(error(&a), (-32008, "no open document".into()), "{a}");
    }
}

/// Shell line: the ids of this program and of a child go to `<d>/pids`, then both wait.
fn waiting(d: &Path) -> String {
    format!(
        "/bin/sleep 20 & echo $! $$ > {0}/new; /bin/mv {0}/new {0}/pids; wait",
        d.display()
    )
}

/// LoHuWiKa#375: SIGINT while `tool` waits for a program that runs [`waiting`]. Exit code 130; the
/// program ends (its child too, if `children`), no temporary folder stays.
fn ctrl_c_during(tool: &str, d: &Path, mut cmd: std::process::Command, children: bool) {
    let tmp = d.join("tmp");
    std::fs::create_dir_all(&tmp).unwrap();
    cmd.env("TMPDIR", &tmp);
    let mut s = Stdio1::start(cmd, &["--allow", "read,simulate"]);
    let server = nix::unistd::Pid::from_raw(i32::try_from(s.child.id()).unwrap());
    let pids = d.join("pids");
    let seen = pids.clone();
    let stopper = std::thread::spawn(move || {
        let end = Instant::now() + Duration::from_secs(20);
        while !seen.exists() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        nix::sys::signal::kill(server, nix::sys::signal::Signal::SIGINT).unwrap();
    });
    s.send("tools/call", json!({"name": tool, "arguments": {}}));
    stopper.join().unwrap();
    assert_eq!(s.child.wait().unwrap().code(), Some(130));
    let pids = std::fs::read_to_string(pids).unwrap();
    let pids: Vec<i32> = pids.split(' ').map(|p| p.trim().parse().unwrap()).collect();
    let end = Instant::now() + Duration::from_secs(5);
    let ended = |pid: i32| {
        while !is_gone(pid) && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        is_gone(pid)
    };
    assert!(ended(pids[1]), "the program of {tool} still runs");
    assert!(!children || ended(pids[0]), "its child still runs");
    let left: Vec<_> = std::fs::read_dir(&tmp).unwrap().collect();
    assert!(left.is_empty(), "{left:?}");
}

/// LoHuWiKa#375 C1.
#[test]
fn ctrl_c_ends_the_import() {
    let d = temp_dir("simk-ctrlc-import");
    let pro = project(&d, &|s| s);
    let k = FakeKicad::start(&d, Some(pro.parent().unwrap().to_owned()));
    let text = format!(
        "[ \"$1\" = import ] || exec {} \"$@\"\n{}",
        real_lohuwika().display(),
        waiting(&d)
    );
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", &k.socket)
        .env("LOHUWIKA_BIN", script(&d.join("slow-lohuwika"), &text));
    ctrl_c_during("sim_run", &d, c, false);
}

/// LoHuWiKa#375 C2: `kicad-cli` has a process group of its own, Ctrl+C does not reach it.
#[test]
fn ctrl_c_ends_kicad_cli_and_its_children() {
    let d = temp_dir("simk-ctrlc-cli");
    let pro = project(&d, &|s| s);
    let k = FakeKicad::start(&d, Some(pro.parent().unwrap().to_owned()));
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", &k.socket)
        .env("KICAD_CLI", script(&d.join("kicad-cli"), &waiting(&d)));
    ctrl_c_during("run_erc", &d, c, true);
}
