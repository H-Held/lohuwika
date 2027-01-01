// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `serve --stdio` end to end without KiCad: MCP basics, LoHuWiKa version check, tokens,
//! control channel, trace (LoHuWiKa#021 C1, C6, C9, C12, C14 to C17, C19 to C25).
#![allow(clippy::unwrap_used)]

mod common;

use common::*;
use serde_json::{json, Value};
use std::path::Path;

const NOT_RUNNING: &str = "KiCad is not running or its API is disabled";
const NOT_FOUND: &str = "LoHuWiKa not found: install it or set LOHUWIKA_BIN";

fn initialize(s: &mut Stdio1) -> Value {
    s.request(
        "initialize",
        json!({
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "test-client", "version": "1.0"},
        }),
    )
}

#[test]
fn c1_initialize_and_tools_list() {
    let d = temp_dir("c1");
    let mut s = Stdio1::start(mcp_command(&d), &[]);
    let a = initialize(&mut s);
    assert_eq!(a["jsonrpc"], "2.0");
    assert_eq!(a["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(a["result"]["serverInfo"]["name"], "lohuwika-mcp");
    assert_eq!(
        a["result"]["serverInfo"]["version"],
        env!("CARGO_PKG_VERSION")
    );
    assert_eq!(
        a["result"]["capabilities"]["tools"],
        json!({"listChanged": false})
    );
    // A notification gets no answer: the next answer belongs to the next request.
    let a = s.raw(
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}
{"jsonrpc":"2.0","id":"x","method":"ping"}"#,
    );
    assert_eq!(a, json!({"jsonrpc": "2.0", "id": "x", "result": {}}));
    let a = s.request("tools/list", json!({}));
    let tools = a["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    // TC-024-1: run_drc and run_erc are new tools (LoHuWiKa#024 R1, R2).
    // TC-042-1: the layout tools are new (LoHuWiKa#042 R1, R3); layout_config_set has level edit.
    // TC-026-1: activity_subscribe and activity_read are new tools of level read (LoHuWiKa#026 R4).
    // TC-022-1: LoHuWiKa#022 R1 adds six tools of level edit after them.
    // TC-025-2: the sim_* tools are new, level simulate (LoHuWiKa#025 R1 to R5), after them.
    // TC-114-1: get_part_template (read) and create_part (edit) are new, after them (LoHuWiKa#114).
    // TC-023-1: the four render_* tools (read) are new, after them (LoHuWiKa#023).
    // The other tools and their level are checked as before.
    let read = [
        "get_status",
        "kicad_get_version",
        "lohuwika_version",
        "activity_subscribe",
        "activity_read",
        "run_drc",
        "run_erc",
        "layout_loops",
        "layout_decoupling",
        "layout_crossings",
        "layout_dc",
    ];
    let edit = [
        "layout_config_set",
        "pcb_place_footprint",
        "pcb_move_item",
        "pcb_add_track",
        "pcb_add_via",
        "pcb_delete_items",
        "pcb_set_field",
    ];
    let simulate = [
        "sim_run",
        "sim_run_tests",
        "sim_status",
        "sim_read_waveform",
        "sim_stop",
    ];
    let parts = ["get_part_template", "create_part"];
    let images = [
        "render_schematic_sheet",
        "render_schematic_all",
        "render_board_layers",
        "render_board_3d",
    ];
    assert_eq!(
        names,
        [&read[..], &edit[..], &simulate[..], &parts[..], &images[..]].concat()
    );
    for t in tools {
        assert_eq!(t["inputSchema"]["type"], "object");
        let name = t["name"].as_str().unwrap();
        let level =
            if [&read[..], &images[..]].concat().contains(&name) || name == "get_part_template" {
                "read"
            } else if edit.contains(&name) || name == "create_part" {
                "edit"
            } else {
                "simulate"
            };
        assert!(t["description"]
            .as_str()
            .unwrap()
            .ends_with(&format!("Permission level: {level}.")));
    }
    let (code, _, _) = s.finish();
    assert_eq!(code, 0);
}

#[test]
fn c1_unknown_protocol_version_gets_the_newest() {
    let d = temp_dir("c1b");
    let mut s = Stdio1::start(mcp_command(&d), &[]);
    let a = s.request("initialize", json!({"protocolVersion": "1999-01-01"}));
    assert_eq!(a["result"]["protocolVersion"], "2025-11-25");
}

#[test]
fn c1_json_rpc_errors() {
    let d = temp_dir("c1c");
    let mut s = Stdio1::start(mcp_command(&d), &[]);
    assert_eq!(
        s.raw("{not json"),
        json!({"jsonrpc": "2.0", "id": null,
               "error": {"code": -32700, "message": "parse error", "data": {"error": "parse_error"}}})
    );
    let a = s.raw(r#"{"jsonrpc":"1.0","id":1,"method":"ping"}"#);
    assert_eq!(error(&a), (-32600, "invalid request".into()));
    let a = s.raw("[1,2]");
    assert_eq!(error(&a), (-32600, "invalid request".into()));
    let a = s.request("resources/list", json!({}));
    assert_eq!(
        error(&a),
        (-32601, "method not found: resources/list".into())
    );
    assert_eq!(a["error"]["data"]["error"], "method_not_found");
    let a = s.call("no_such_tool", json!({}));
    assert_eq!(error(&a), (-32602, "unknown tool 'no_such_tool'".into()));
    let a = s.request("tools/call", json!({"arguments": {}}));
    assert_eq!(error(&a), (-32602, "missing parameter 'name'".into()));
    let a = s.request(
        "tools/call",
        json!({"name": "get_status", "arguments": [1]}),
    );
    assert_eq!(error(&a), (-32602, "arguments must be an object".into()));
}

#[test]
fn c1_bytes_that_are_not_utf8_give_a_parse_error() {
    let d = temp_dir("c1u");
    let mut c = mcp_command(&d);
    c.arg("serve")
        .arg("--stdio")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    let mut child = c.spawn().unwrap();
    {
        use std::io::Write;
        let mut i = child.stdin.take().unwrap();
        i.write_all(b"\xff\xfe\n").unwrap();
        i.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n")
            .unwrap();
    }
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(error(&lines[0]), (-32700, "parse error".into()));
    assert_eq!(lines[1]["result"], json!({}), "session goes on");
}

#[cfg(unix)]
#[test]
fn c22_folder_of_another_user_is_refused() {
    use std::os::unix::fs::MetadataExt;
    // `/tmp` belongs to root; skip as root, where nothing is foreign.
    if std::fs::metadata(".").unwrap().uid() == 0 || std::fs::metadata("/tmp").unwrap().uid() != 0 {
        return;
    }
    let d = temp_dir("c22o");
    let out = mcp_command(&d)
        .args(["serve", "--stdio", "--state-dir", "/tmp"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "lohuwika-mcp: error: unsafe state folder /tmp: owned by another user\n"
    );
}

#[test]
fn c6_get_status_without_kicad_and_c19_without_lohuwika() {
    let d = temp_dir("c6");
    let mut s = Stdio1::start(mcp_command(&d), &[]);
    let a = s.call("get_status", json!({}));
    let r = result(&a);
    assert_eq!(r["kicad"]["status"], "not_running");
    assert_eq!(r["kicad"]["message"], NOT_RUNNING);
    assert_eq!(r["kicad"]["features"], json!([]));
    assert_eq!(
        r["lohuwika"],
        json!({"status": "not_found", "message": NOT_FOUND})
    );
    assert_eq!(r["problems"], json!([]));
    assert_eq!(r["lohuwika_mcp"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(r["lohuwika_mcp"]["lohuwika_api"], "0.1");
    assert_eq!(r["permissions"], json!(["read"]));
    // Tools that need the missing parts answer with their problem.
    let a = s.call("kicad_get_version", json!({}));
    assert_eq!(error(&a), (-32002, NOT_RUNNING.into()));
    assert_eq!(a["error"]["data"]["error"], "component_unavailable");
    let a = s.call("lohuwika_version", json!({}));
    assert_eq!(error(&a), (-32002, NOT_FOUND.into()));
    let (_, _, err) = s.finish();
    assert!(
        err.contains(&format!("lohuwika-mcp: KiCad: {NOT_RUNNING}")),
        "{err:?}"
    );
    assert!(
        err.contains(&format!("lohuwika-mcp: LoHuWiKa: {NOT_FOUND}")),
        "{err:?}"
    );
}

#[test]
fn c19_wrong_lohuwika_bin_is_named() {
    let d = temp_dir("c19");
    let mut c = mcp_command(&d);
    let missing = d.join("nothing-here");
    c.env("LOHUWIKA_BIN", &missing);
    let mut s = Stdio1::start(c, &[]);
    let a = s.call("lohuwika_version", json!({}));
    assert_eq!(
        error(&a),
        (
            -32002,
            format!("LoHuWiKa not found at {} (LOHUWIKA_BIN)", missing.display())
        )
    );
}

#[test]
fn c19_lohuwika_found_in_path() {
    let d = temp_dir("c19b");
    let bin = d.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let stub = lohuwika_stub(&bin, &version_json("0.1.0", "0.1"));
    let mut c = mcp_command(&d);
    if cfg!(windows) {
        // PATH search looks for lohuwika.exe only; a .cmd stub is found through LOHUWIKA_BIN.
        c.env("LOHUWIKA_BIN", &stub);
    } else {
        c.env("PATH", &bin);
    }
    let mut s = Stdio1::start(c, &[]);
    let a = s.call("lohuwika_version", json!({}));
    assert_eq!(
        result(&a),
        &json!({"version": "0.1.0", "api": "0.1", "expected_api": "0.1"})
    );
}

#[test]
fn c14_compatible_lohuwika_has_no_problems() {
    let d = temp_dir("c14");
    let stub = lohuwika_stub(&d, &version_json("0.1.0", "0.1"));
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_BIN", &stub);
    let mut s = Stdio1::start(c, &[]);
    let a = s.call("get_status", json!({}));
    let r = result(&a);
    assert_eq!(
        r["lohuwika"],
        json!({"status": "ok", "message": "LoHuWiKa 0.1.0 (api 0.1)", "version": "0.1.0", "api": "0.1"})
    );
    assert_eq!(r["problems"], json!([]));
}

#[test]
fn c15_incompatible_lohuwika() {
    let d = temp_dir("c15");
    let stub = lohuwika_stub(&d, &version_json("9.0.0", "9.0"));
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_BIN", &stub);
    let mut s = Stdio1::start(c, &[]);
    let text = format!(
        "incompatible versions: lohuwika-mcp {} needs LoHuWiKa api 0.1, found api 9.0 \
         (LoHuWiKa 9.0.0). Update LoHuWiKa or lohuwika-mcp.",
        env!("CARGO_PKG_VERSION")
    );
    let a = s.call("get_status", json!({}));
    let r = result(&a);
    assert_eq!(r["problems"], json!([text]));
    assert_eq!(r["lohuwika"]["status"], "incompatible");
    assert_eq!(r["lohuwika"]["message"], text);
    let a = s.call("lohuwika_version", json!({}));
    assert_eq!(
        error(&a),
        (-32003, format!("component incompatible: {text}"))
    );
    assert_eq!(a["error"]["data"]["error"], "component_incompatible");
    // Other tools stay usable.
    assert!(s.call("get_status", json!({})).get("error").is_none());
}

#[test]
fn c15_lohuwika_with_bad_output() {
    let d = temp_dir("c15b");
    let stub = lohuwika_stub(&d, "not json");
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_BIN", &stub);
    let mut s = Stdio1::start(c, &[]);
    let a = s.call("lohuwika_version", json!({}));
    assert_eq!(
        error(&a),
        (
            -32007,
            "LoHuWiKa gave no valid version: output of --version --json is not JSON".into()
        )
    );
}

#[test]
fn c12_c16_read_tool_with_valid_arguments() {
    let d = temp_dir("c12");
    let mut s = Stdio1::start(mcp_command(&d), &["--allow", "read"]);
    let a = s.call("get_status", json!({}));
    assert_eq!(result(&a)["permissions"], json!(["read"]));
    // No `arguments` member is the same as an empty object.
    let a = s.request("tools/call", json!({"name": "get_status"}));
    assert!(a.get("error").is_none(), "{a}");
}

#[test]
fn c17_unknown_argument_is_named() {
    let d = temp_dir("c17");
    let mut s = Stdio1::start(mcp_command(&d), &[]);
    let a = s.call("get_status", json!({"sheet": "/"}));
    assert_eq!(error(&a), (-32602, "unknown argument 'sheet'".into()));
    assert_eq!(a["error"]["data"]["error"], "invalid_params");
}

#[test]
fn c13_permission_denied_without_read() {
    let d = temp_dir("c13");
    let mut s = Stdio1::start(mcp_command(&d), &["--allow", "simulate"]);
    let a = s.call("get_status", json!({}));
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool get_status needs level read, session has simulate".into()
        )
    );
    assert_eq!(a["error"]["data"]["error"], "permission_denied");
}

#[test]
fn r6_bad_allow_is_a_usage_error() {
    let d = temp_dir("r6");
    let out = mcp_command(&d)
        .args(["serve", "--stdio", "--allow", "read,root"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "lohuwika-mcp: error: unknown permission level 'root': use read, simulate, edit or git\n"
    );
    assert!(!d.join("run").exists(), "no token files on a usage error");
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap()
}

/// Every file below `dir`, recursively.
fn all_files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            all_files(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn c9_c23_tokens_never_printed_logged_or_sent() {
    let d = temp_dir("c23");
    let state = d.join("state");
    let trace = d.join("trace");
    let stub = lohuwika_stub(&d, &version_json("0.1.0", "0.1"));
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_BIN", &stub);
    let st = state.to_string_lossy().into_owned();
    let tr = trace.to_string_lossy().into_owned();
    let mut s = Stdio1::start(c, &["--state-dir", &st, "--trace", &tr]);
    let mut answers = vec![initialize(&mut s)];
    answers.push(s.request("tools/list", json!({})));
    for t in [
        "get_status",
        "kicad_get_version",
        "lohuwika_version",
        "nope",
    ] {
        answers.push(s.call(t, json!({"token": "x"})));
        answers.push(s.call(t, json!({})));
    }
    let session = read(&state.join("session-token"));
    let owner = read(&state.join("owner-token"));
    assert_eq!(session.len(), 64);
    assert_eq!(owner.len(), 64);
    assert_ne!(session, owner);
    let (code, out, err) = s.finish();
    assert_eq!(code, 0);
    let mut traces = Vec::new();
    all_files(&trace, &mut traces);
    assert!(!traces.is_empty());
    let mut texts: Vec<String> = out;
    texts.extend(err.clone());
    texts.extend(answers.iter().map(Value::to_string));
    texts.extend(traces.iter().map(|p| read(p)));
    for t in &texts {
        assert!(!t.contains(&session), "session token in {t}");
        assert!(!t.contains(&owner), "owner token in {t}");
    }
    // The paths are printed, and the files are removed at the end.
    assert!(err.contains(&format!(
        "lohuwika-mcp: session token file: {}",
        state.join("session-token").display()
    )));
    assert!(err.contains(&format!(
        "lohuwika-mcp: owner token file: {}",
        state.join("owner-token").display()
    )));
    assert!(!state.exists(), "state folder removed at exit");
}

#[test]
fn r10_new_tokens_per_start_in_the_default_folder() {
    let d = temp_dir("r10");
    let s1 = Stdio1::start(mcp_command(&d), &[]);
    let p1 = s1.err_value("lohuwika-mcp: session token file: ");
    let t1 = read(Path::new(&p1));
    let s2 = Stdio1::start(mcp_command(&d), &[]);
    let p2 = s2.err_value("lohuwika-mcp: session token file: ");
    let t2 = read(Path::new(&p2));
    assert_ne!(p1, p2, "one folder per process");
    assert_ne!(t1, t2);
    let pid = s1.child.id();
    assert_eq!(
        Path::new(&p1),
        d.join("run")
            .join("lohuwika-mcp")
            .join(pid.to_string())
            .join("session-token")
    );
    s1.finish();
    s2.finish();
}

#[test]
fn c20_c21_control_channel_accepts_only_the_owner_token() {
    let d = temp_dir("c20");
    let state = d.join("state");
    let st = state.to_string_lossy().into_owned();
    let s = Stdio1::start(mcp_command(&d), &["--state-dir", &st]);
    let addr = s.err_value("lohuwika-mcp: control channel: ");
    assert_eq!(read(&state.join("control-addr")), addr);
    assert!(addr.starts_with("127.0.0.1:"), "{addr}");
    let addr: std::net::SocketAddr = addr.parse().unwrap();
    let owner = read(&state.join("owner-token"));
    let session = read(&state.join("session-token"));
    let a = lohuwika_mcp::control::request(addr, &owner, "ping", &Value::Null).unwrap();
    assert_eq!(a["ok"], true);
    assert_eq!(a["result"]["pong"], true);
    for bad in [session.as_str(), ""] {
        let a = lohuwika_mcp::control::request(addr, bad, "ping", &Value::Null).unwrap();
        assert_eq!(a, json!({"ok": false, "error": "wrong token"}));
    }
    s.finish();
}

#[test]
fn c22_token_files_only_for_the_current_user() {
    let d = temp_dir("c22");
    let state = d.join("state");
    let st = state.to_string_lossy().into_owned();
    let s = Stdio1::start(mcp_command(&d), &["--state-dir", &st]);
    s.err_value("lohuwika-mcp: control channel: ");
    for f in ["session-token", "owner-token"] {
        let p = state.join(f);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "{f}");
        }
        #[cfg(windows)]
        {
            // One access entry only: the current user, no inherited entries.
            let out = std::process::Command::new("icacls")
                .arg(&p)
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&out.stdout).into_owned();
            let entries = text.matches(":(").count();
            assert_eq!(entries, 1, "{text}");
            let user = std::env::var("USERNAME").unwrap();
            assert!(text.to_lowercase().contains(&user.to_lowercase()), "{text}");
        }
    }
    s.finish();
}

#[test]
fn c22_unwritable_state_folder_refuses_to_start() {
    let d = temp_dir("c22b");
    let blocker = d.join("file");
    std::fs::write(&blocker, "x").unwrap();
    let out = mcp_command(&d)
        .args(["serve", "--stdio", "--state-dir"])
        .arg(blocker.join("sub"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.starts_with(&format!(
            "lohuwika-mcp: error: cannot create state folder {}: ",
            blocker.join("sub").display()
        )),
        "{err}"
    );
    assert!(out.stdout.is_empty());
}

#[test]
fn c24_trace_records_the_call() {
    let d = temp_dir("c24");
    let trace = d.join("trace");
    let tr = trace.to_string_lossy().into_owned();
    let mut s = Stdio1::start(mcp_command(&d), &["--trace", &tr]);
    initialize(&mut s);
    let a = s.call("get_status", json!({}));
    let answer_len = a["result"]["content"][0]["text"].as_str().unwrap().len();
    let a = s.call("get_status", json!({"api_key": "sk-secret"}));
    assert_eq!(error(&a).0, -32602);
    let (_, _, err) = s.finish();
    assert!(
        err.iter()
            .any(|l| l.starts_with("lohuwika-mcp: trace on: ")),
        "{err:?}"
    );
    let mut files = Vec::new();
    all_files(&trace, &mut files);
    assert_eq!(files.len(), 1, "{files:?}");
    let recs: Vec<Value> = read(&files[0])
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let tools: Vec<&str> = recs.iter().map(|r| r["tool"].as_str().unwrap()).collect();
    assert_eq!(tools, ["initialize", "get_status", "get_status"]);
    let r = &recs[1];
    assert_eq!(r["client"], "test-client");
    assert_eq!(r["args"], json!({}));
    assert_eq!(r["result_bytes"], answer_len);
    assert_eq!(r["result_tokens_est"], answer_len.div_ceil(4));
    assert!(r["t_start"].as_str().unwrap().ends_with('Z'));
    assert!(r["duration_ms"].as_f64().unwrap() >= 0.0);
    assert_eq!(r["error_code"], Value::Null);
    let r = &recs[2];
    assert_eq!(r["args"], json!({"api_key": "<redacted>"}), "redacted args");
    assert_eq!(r["error_code"], "invalid_params");
    assert_eq!(r["error_text"], "unknown argument 'api_key'");
}

#[test]
fn c24_trace_from_environment() {
    let d = temp_dir("c24b");
    let trace = d.join("envtrace");
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_TRACE", &trace);
    let mut s = Stdio1::start(c, &[]);
    s.call("get_status", json!({}));
    s.finish();
    let mut files = Vec::new();
    all_files(&trace, &mut files);
    assert_eq!(files.len(), 1);
}

#[test]
fn c25_no_trace_file_by_default() {
    let d = temp_dir("c25");
    let mut c = mcp_command(&d);
    c.env("LOHUWIKA_TRACE", "");
    let mut s = Stdio1::start(c, &[]);
    s.call("get_status", json!({}));
    let (_, _, err) = s.finish();
    assert!(!err.iter().any(|l| l.contains("trace on")), "{err:?}");
    let mut files = Vec::new();
    all_files(&d, &mut files);
    assert!(
        !files
            .iter()
            .any(|f| f.extension().is_some_and(|e| e == "jsonl")),
        "{files:?}"
    );
}

#[test]
fn version_json_and_usage() {
    let d = temp_dir("ver");
    let out = mcp_command(&d)
        .args(["--version", "--json"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        v,
        json!({"name": "lohuwika-mcp", "version": env!("CARGO_PKG_VERSION"),
               "lohuwika_api": "0.1", "kicad_supported": "10.x"})
    );
    let out = mcp_command(&d).args(["serve"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "lohuwika-mcp: error: serve needs --stdio or --http 127.0.0.1:<port>\n"
    );
    let out = mcp_command(&d).args(["frob"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "lohuwika-mcp: error: unknown command 'frob'\n"
    );
    let out = mcp_command(&d).args(["help"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("lohuwika-mcp: MCP server"));
}
