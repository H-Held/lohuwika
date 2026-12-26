// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! KiCad connection against a fake KiCad IPC server that replays the fixture
//! (LoHuWiKa#021 C3, C4, C5, C13, C15, C17, C18). Unix only: the fake server uses a Unix
//! socket; KiCad on Windows uses a named pipe (not tested here, see SUMMARY.md).
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use lohuwika_mcp::kicad::{self, KicadClient, KicadError};
use lohuwika_mcp::server::{Config, Server};
use lohuwika_mcp::tools::{Component, Kind, Level, Levels, Param, Tool};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn client(fake: &FakeKicad) -> KicadClient {
    KicadClient {
        socket: Some(fake.path.clone()),
        token: String::new(),
        client_name: "lohuwika-mcp-test".into(),
        timeout: kicad::CALL_TIMEOUT,
    }
}

#[test]
fn request_bytes_match_protoc() {
    let fx = fixture();
    assert_eq!(
        kicad::encode_request("", "lohuwika-mcp-test", "kiapi.common.commands.Ping", &[]),
        fx["request_ping"]
    );
    assert_eq!(
        kicad::encode_request(
            "abc",
            "lohuwika-mcp-test",
            "kiapi.common.commands.GetVersion",
            &[]
        ),
        fx["request_get_version"]
    );
}

#[test]
fn fixture_responses_decode() {
    let fx = fixture();
    let r = kicad::decode_response(&fx["version_10_0_8"]).unwrap();
    assert_eq!(r.status, kicad::AS_OK);
    assert_eq!(r.token, "6f1b6a52-6f0e-4a8e-9a3c-0d0b2a1c3e10");
    assert_eq!(r.type_name, "kiapi.common.commands.GetVersionResponse");
    let v = kicad::decode_version(&r.value).unwrap();
    assert_eq!(
        (v.major, v.minor, v.patch, v.full.as_str()),
        (10, 0, 8, "10.0.8")
    );
    let r = kicad::decode_response(&fx["fork_info_unhandled"]).unwrap();
    assert_eq!(r.status, kicad::AS_UNHANDLED);
    assert_eq!(
        r.error_message,
        "no handler available for request of type kiapi.common.commands.GetLoHuWiKaEdaInfo"
    );
    let r = kicad::decode_response(&fx["fork_info_eda"]).unwrap();
    let f = kicad::decode_fork_info(&r.value).unwrap();
    assert_eq!(f.name, "lohuwika-eda");
    assert_eq!(f.ipc_extensions, vec!["schematic_edit"]);
    assert!(kicad::decode_response(&fx["version_10_0_8"][..20]).is_err());
}

#[test]
fn c3_get_version_from_fake_kicad() {
    let d = temp_dir("c3");
    let fake = FakeKicad::start(&d, Scenario::default());
    let c = client(&fake);
    c.ping().unwrap();
    let v = c.version().unwrap();
    assert_eq!(v.short(), "10.0.8");
    assert_eq!(
        fake.seen(),
        [
            "kiapi.common.commands.Ping",
            "kiapi.common.commands.GetVersion"
        ]
    );
}

#[test]
fn c3_c5_get_status_with_all_peers_fine() {
    let d = temp_dir("c5");
    let fake = FakeKicad::start(&d, Scenario::default());
    let stub = lohuwika_stub(&d, &version_json("0.1.0", "0.1"));
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", format!("ipc://{}", fake.path.display()))
        .env("LOHUWIKA_BIN", &stub);
    let mut s = Stdio1::start(c, &["--allow", "read,simulate"]);
    let a = s.call("get_status", json!({}));
    let r = result(&a);
    assert_eq!(
        r["kicad"],
        json!({
            "status": "ok",
            "message": "KiCad 10.0.8 (unmodified KiCad)",
            "version": "10.0.8",
            "full_version": "10.0.8",
            "fork": false,
            "fork_info": null,
            "features": ["pcb_read", "pcb_edit"],
        })
    );
    assert_eq!(r["lohuwika"]["status"], "ok");
    assert_eq!(r["lohuwika_mcp"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(r["lohuwika_mcp"]["lohuwika_api"], "0.1");
    assert_eq!(r["permissions"], json!(["read", "simulate"]));
    assert_eq!(r["studio"]["status"], "not_checked");
    assert_eq!(r["emu"]["status"], "not_checked");
    assert_eq!(r["problems"], json!([]));
    let a = s.call("kicad_get_version", json!({}));
    assert_eq!(
        result(&a),
        &json!({"version": "10.0.8", "full_version": "10.0.8"})
    );
    let (_, _, err) = s.finish();
    assert!(
        err.contains(&"lohuwika-mcp: KiCad: KiCad 10.0.8 (unmodified KiCad)".to_owned()),
        "{err:?}"
    );
}

#[test]
fn c3_fork_is_recognised() {
    let d = temp_dir("c3f");
    let fake = FakeKicad::start(
        &d,
        Scenario {
            fork: "fork_info_eda",
            ..Scenario::default()
        },
    );
    let sock = fake.path.to_string_lossy().into_owned();
    let mut s = Stdio1::start(mcp_command(&d), &["--kicad-socket", &sock]);
    let a = s.call("get_status", json!({}));
    let k = &result(&a)["kicad"];
    assert_eq!(k["fork"], true);
    assert_eq!(k["message"], "KiCad 10.0.8 (lohuwika-eda 0.1.0)");
    assert_eq!(k["fork_info"]["version"], "0.1.0");
    assert_eq!(
        k["features"],
        json!(["pcb_read", "pcb_edit", "schematic_edit"])
    );
}

#[test]
fn c4_unsupported_kicad_version() {
    let d = temp_dir("c4");
    let fake = FakeKicad::start(
        &d,
        Scenario {
            version: "version_11_0_0",
            ..Scenario::default()
        },
    );
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", &fake.path);
    let mut s = Stdio1::start(c, &[]);
    let text = "unsupported KiCad API version 11.0.0; supported: KiCad 10.x";
    let a = s.call("get_status", json!({}));
    let r = result(&a);
    assert_eq!(r["kicad"]["status"], "incompatible");
    assert_eq!(r["kicad"]["message"], text);
    assert_eq!(r["kicad"]["supported"], "10.x");
    assert_eq!(r["problems"], json!([text]));
    let a = s.call("kicad_get_version", json!({}));
    assert_eq!(
        error(&a),
        (-32003, format!("component incompatible: {text}"))
    );
    // Tools that do not need KiCad still work.
    assert!(s.call("lohuwika_version", json!({}))["error"]["code"] == -32002);
}

#[test]
fn c15_kicad_read_tools_work_with_incompatible_lohuwika() {
    let d = temp_dir("c15k");
    let fake = FakeKicad::start(&d, Scenario::default());
    let stub = lohuwika_stub(&d, &version_json("9.0.0", "9.0"));
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", &fake.path)
        .env("LOHUWIKA_BIN", &stub);
    let mut s = Stdio1::start(c, &[]);
    let a = s.call("lohuwika_version", json!({}));
    assert_eq!(error(&a).0, -32003);
    let a = s.call("kicad_get_version", json!({}));
    assert_eq!(result(&a)["version"], "10.0.8");
}

#[test]
fn c18_kicad_closes_during_a_call() {
    let d = temp_dir("c18");
    let fake = FakeKicad::start(&d, Scenario::default());
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", &fake.path);
    let mut s = Stdio1::start(c, &[]);
    // Start checks done once the first answer is there.
    assert!(s.call("get_status", json!({})).get("error").is_none());
    fake.die_on_next.store(true, Ordering::SeqCst);
    let t = Instant::now();
    let a = s.call("kicad_get_version", json!({}));
    assert_eq!(
        error(&a),
        (-32004, "KiCad closed during the request".into())
    );
    assert_eq!(a["error"]["data"]["error"], "kicad_closed");
    assert!(t.elapsed() < Duration::from_secs(30));
    // Process still alive; KiCad is gone now.
    let a = s.call("get_status", json!({}));
    assert_eq!(result(&a)["kicad"]["status"], "not_running");
    let (code, _, _) = s.finish();
    assert_eq!(code, 0);
}

#[test]
fn c18_no_answer_hits_the_time_limit() {
    let d = temp_dir("c18t");
    let fake = FakeKicad::start(&d, Scenario::default());
    fake.hang.store(true, Ordering::SeqCst);
    let mut c = client(&fake);
    c.timeout = Duration::from_millis(300);
    let t = Instant::now();
    assert_eq!(c.version(), Err(KicadError::Timeout(0)));
    assert!(t.elapsed() < Duration::from_secs(3));
    assert_eq!(kicad::CALL_TIMEOUT, Duration::from_secs(30));
    c.timeout = Duration::from_secs(1);
    assert_eq!(
        c.version().unwrap_err().to_string(),
        "KiCad did not answer within 1 s"
    );
}

fn server_with(fake: &FakeKicad, levels: &str, tools: Vec<Tool>) -> Server {
    let mut cfg = Config::from_env();
    cfg.levels = Levels::parse(levels).unwrap();
    cfg.kicad = client(fake);
    cfg.lohuwika_bin = None;
    cfg.path = None;
    let mut s = Server::new(cfg);
    for t in tools {
        s.add_tool(t);
    }
    s
}

/// An edit tool as later tickets add them: it would send a request to KiCad.
fn edit_tool() -> Tool {
    Tool {
        name: "pcb_test_edit",
        description: "Test edit tool.",
        level: Level::Edit,
        needs: &[Component::Kicad],
        params: Vec::new(),
        handler: Arc::new(|ctx, _| {
            ctx.kicad.ping()?;
            Ok(json!({"done": true}))
        }),
    }
}

/// A read tool with a required argument, like `render_schematic(sheet)` of LoHuWiKa#023.
fn sheet_tool() -> Tool {
    Tool {
        name: "test_sheet",
        description: "Test tool.",
        level: Level::Read,
        needs: &[],
        params: vec![Param {
            name: "sheet",
            kind: Kind::Str,
            required: true,
            description: "Sheet path.",
        }],
        handler: Arc::new(|_, a| Ok(json!({"sheet": a["sheet"]}))),
    }
}

fn call(s: &Server, tool: &str, args: Value) -> Value {
    let req = json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call",
                     "params": {"name": tool, "arguments": args}});
    serde_json::from_str(&s.handle(&req.to_string()).unwrap()).unwrap()
}

#[test]
fn c13_edit_tool_refused_and_kicad_gets_nothing() {
    let d = temp_dir("c13k");
    let fake = FakeKicad::start(&d, Scenario::default());
    let s = server_with(&fake, "read", vec![edit_tool()]);
    let a = call(&s, "pcb_test_edit", json!({}));
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool pcb_test_edit needs level edit, session has read".into()
        )
    );
    assert!(fake.seen().is_empty(), "KiCad got {:?}", fake.seen());
    // Read tools of the same session work.
    let a = call(&s, "kicad_get_version", json!({}));
    assert_eq!(result(&a)["version"], "10.0.8");
}

#[test]
fn c13_edit_tool_runs_with_level_edit() {
    let d = temp_dir("c13e");
    let fake = FakeKicad::start(&d, Scenario::default());
    let s = server_with(&fake, "read,edit", vec![edit_tool()]);
    let a = call(&s, "pcb_test_edit", json!({}));
    assert_eq!(result(&a), &json!({"done": true}));
    assert!(fake
        .seen()
        .contains(&"kiapi.common.commands.Ping".to_owned()));
}

#[test]
fn c16_c17_arguments_of_a_tool() {
    let d = temp_dir("c17k");
    let fake = FakeKicad::start(&d, Scenario::default());
    let s = server_with(&fake, "read", vec![sheet_tool()]);
    let a = call(&s, "test_sheet", json!({"sheet": "/power"}));
    assert_eq!(result(&a), &json!({"sheet": "/power"}));
    let a = call(&s, "test_sheet", json!({}));
    assert_eq!(error(&a), (-32602, "missing argument 'sheet'".into()));
    let a = call(&s, "test_sheet", json!({"sheet": 3}));
    assert_eq!(
        error(&a),
        (-32602, "argument 'sheet' must be a string".into())
    );
}

#[test]
fn kicad_socket_option_wins_over_the_environment() {
    let d = temp_dir("sockopt");
    let fake = FakeKicad::start(&d, Scenario::default());
    let mut c = mcp_command(&d);
    c.env("KICAD_API_SOCKET", &fake.path);
    let missing = d.join("other.sock").to_string_lossy().into_owned();
    let mut s = Stdio1::start(c, &["--kicad-socket", &missing]);
    let a = s.call("get_status", json!({}));
    assert_eq!(result(&a)["kicad"]["status"], "not_running");
    assert!(fake.seen().is_empty());
}

#[test]
fn panicking_tool_is_an_internal_error_and_the_server_goes_on() {
    let d = temp_dir("panic");
    let fake = FakeKicad::start(&d, Scenario::default());
    let boom = Tool {
        name: "test_boom",
        description: "Panics.",
        level: Level::Read,
        needs: &[],
        params: Vec::new(),
        handler: Arc::new(|_, _| panic!("boom")),
    };
    let s = server_with(&fake, "read", vec![boom]);
    let a = call(&s, "test_boom", json!({}));
    assert_eq!(
        error(&a),
        (-32603, "internal error: tool test_boom failed".into())
    );
    assert_eq!(
        result(&call(&s, "get_status", json!({})))["permissions"],
        json!(["read"])
    );
}
