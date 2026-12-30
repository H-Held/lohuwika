// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Layout tools (LoHuWiKa#042 C1 to C10) against a fake KiCad IPC server. The reference is
//! `lohuwika_layout::run`, the function behind `lohuwika layout <tool> --json` (the CLI writes
//! its `stdout` unchanged). Unix only: Unix socket. The real KiCad run is LoHuWiKa#334.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use common::nng::{self, inner, reply, Answer};
use common::{error, fixture, mcp_command, result, temp_dir, Stdio1};
use lohuwika_layout::{Detail, Options};
use lohuwika_mcp::kicad::{self, KicadClient};
use lohuwika_mcp::layout::{self, LayoutConfig};
use lohuwika_mcp::proto::{self, Writer};
use lohuwika_mcp::server::{Config, Server};
use lohuwika_mcp::tools::Levels;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

// ---------------------------------------------------------------------------------------
// Fake KiCad with one open board.

#[derive(Clone)]
struct Kicad {
    project: PathBuf,
    board_open: bool,
    /// What `SaveCopyOfDocument` writes: the live board, which may differ from the file.
    live: Arc<Mutex<String>>,
}

type Seen = Arc<Mutex<Vec<String>>>;

struct FakeKicad {
    path: PathBuf,
    seen: Seen,
}

impl Kicad {
    fn answer(&self, ty: &str, value: &[u8], fx: &HashMap<String, Vec<u8>>) -> Vec<u8> {
        let ok = |t: &str, w: Writer| reply(kicad::AS_OK, "", t, &w.into_bytes());
        match ty {
            "kiapi.common.commands.Ping" => fx["ping_ok"].clone(),
            "kiapi.common.commands.GetVersion" => fx["version_10_0_8"].clone(),
            "kiapi.common.commands.GetLoHuWiKaEdaInfo" => fx["fork_info_unhandled"].clone(),
            "kiapi.common.commands.GetOpenDocuments" => {
                if !self.board_open {
                    return reply(
                        kicad::AS_UNHANDLED,
                        &format!("no handler available for request of type {ty}"),
                        "google.protobuf.Empty",
                        &[],
                    );
                }
                let mut pr = Writer::new();
                pr.string(1, "demo");
                pr.string(2, self.project.to_str().unwrap());
                let mut d = Writer::new();
                d.uint(1, 3);
                d.string(4, "demo.kicad_pcb");
                d.message(5, &pr);
                let mut w = Writer::new();
                w.message(1, &d);
                ok("kiapi.common.commands.GetOpenDocumentsResponse", w)
            }
            "kiapi.common.commands.SaveCopyOfDocument" => {
                let f = proto::fields(value).unwrap();
                let path = PathBuf::from(proto::get_string(&f, 2).unwrap());
                assert_ne!(path, self.project.join("demo.kicad_pcb"));
                std::fs::write(&path, self.live.lock().unwrap().as_bytes()).unwrap();
                std::fs::write(path.with_extension("kicad_pro"), "kicad-written").unwrap();
                ok("google.protobuf.Empty", Writer::new())
            }
            other => panic!("fake KiCad got unexpected {other}"),
        }
    }

    fn start(self, dir: &Path) -> FakeKicad {
        let fx = fixture();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let s2 = Arc::clone(&seen);
        let path = nng::serve(dir, move |req| {
            let (ty, value) = inner(req);
            s2.lock().unwrap().push(ty.clone());
            Answer::Reply(self.answer(&ty, &value, &fx))
        });
        FakeKicad { path, seen }
    }
}

// ---------------------------------------------------------------------------------------
// Project and server.

fn layout_fixture(name: &str) -> String {
    std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../lohuwika-layout/tests/fixtures")
            .join(name),
    )
    .unwrap()
}

const SQUARE: &str = "[[loop]]\nname = \"sq\"\npads = [\"J1.1\", \"J2.1\", \"J3.1\", \"J4.1\"]\nmax_area_mm2 = 150\n";

struct Setup {
    dir: PathBuf,
    project: PathBuf,
    live: Arc<Mutex<String>>,
}

impl Setup {
    /// Project with `board` on disk and as live board, and the config (if any).
    fn new(name: &str, board: &str, config: Option<&str>) -> Self {
        let dir = temp_dir(&format!("layout-{name}"));
        let project = dir.join("project");
        std::fs::create_dir_all(&project).unwrap();
        std::fs::write(project.join("demo.kicad_pcb"), board).unwrap();
        if let Some(c) = config {
            std::fs::write(project.join("lohuwika-layout.toml"), c).unwrap();
        }
        Self {
            dir,
            project,
            live: Arc::new(Mutex::new(board.to_owned())),
        }
    }

    fn board_bytes(&self) -> Vec<u8> {
        std::fs::read(self.project.join("demo.kicad_pcb")).unwrap()
    }

    fn config(&self) -> Option<String> {
        std::fs::read_to_string(self.project.join("lohuwika-layout.toml")).ok()
    }

    /// `lohuwika layout <tool> demo.kicad_pcb --json` on `board` with the project config, in
    /// a folder of its own.
    fn cli(&self, tool: &str, board: &str, detail: Detail) -> String {
        let d = self.dir.join(format!("cli-{tool}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("demo.kicad_pcb"), board).unwrap();
        if let Some(c) = self.config() {
            std::fs::write(d.join("lohuwika-layout.toml"), c).unwrap();
        }
        let mut o = Options::new(tool, d.join("demo.kicad_pcb"));
        o.json = true;
        o.detail = detail;
        lohuwika_layout::run(&o).unwrap().stdout
    }
}

struct Run {
    server: Server,
    fake: FakeKicad,
    temp_root: PathBuf,
}

fn server_with(s: &Setup, levels: &str, board_open: bool) -> Run {
    let k = Kicad {
        project: s.project.clone(),
        board_open,
        live: Arc::clone(&s.live),
    };
    let fake = k.start(&s.dir);
    let mut cfg = Config::from_env();
    cfg.levels = Levels::parse(levels).unwrap();
    cfg.kicad = KicadClient {
        socket: Some(fake.path.clone()),
        token: String::new(),
        client_name: "lohuwika-mcp-test".into(),
        timeout: kicad::CALL_TIMEOUT,
    };
    cfg.lohuwika_bin = None;
    cfg.path = None;
    let temp_root = s.dir.join("tmp");
    std::fs::create_dir_all(&temp_root).unwrap();
    let mut server = Server::new(cfg);
    for t in layout::tools(&LayoutConfig {
        temp_root: temp_root.clone(),
    }) {
        server.add_tool(t);
    }
    Run {
        server,
        fake,
        temp_root,
    }
}

fn server(s: &Setup) -> Run {
    server_with(s, "read", true)
}

fn call(r: &Run, tool: &str, args: Value) -> Value {
    r.server
        .handle_value(json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": tool, "arguments": args},
        }))
        .unwrap()
}

fn text(a: &Value) -> &str {
    result(a);
    a["result"]["content"][0]["text"].as_str().unwrap()
}

fn temp_is_empty(r: &Run) {
    assert_eq!(std::fs::read_dir(&r.temp_root).unwrap().count(), 0);
}

fn many_loops(n: usize) -> String {
    (0..n)
        .map(|i| {
            format!(
                "[[loop]]\nname = \"l{i:02}\"\npads = [\"J1.1\", \"J2.1\", \"J3.1\", \"J4.1\"]\n\n"
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------------------
// Checks of eval.md.

#[test]
fn c1_loops_answer_is_the_cli_json() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("c1", &board, Some(SQUARE));
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({"detail": "full"}));
    let cli = s.cli("loops", &board, Detail::Full);
    // Byte for byte, also the numbers with 4 decimals.
    assert_eq!(text(&a), cli);
    assert!(cli.contains("\"area_mm2\": 100.0000"), "{cli}");
    let v = result(&a);
    assert_eq!(v["results"][0]["name"], "sq");
    assert_eq!(v["board"], "demo.kicad_pcb");
    assert_eq!(v["config"], "lohuwika-layout.toml");
    assert_eq!(
        r.fake.seen.lock().unwrap().last().unwrap(),
        "kiapi.common.commands.SaveCopyOfDocument"
    );
    temp_is_empty(&r);
}

#[test]
fn c1_other_tools_answer_as_the_cli() {
    let square = layout_fixture("loop_square.kicad_pcb");
    let dc = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 1.0\n\n[[dc_sink]]\nname = \"out\"\npad = \"J3.1\"\n";
    let s = Setup::new("c1dc", &square, Some(dc));
    let r = server(&s);
    let a = call(&r, "layout_dc", json!({}));
    assert_eq!(text(&a), s.cli("dc", &square, Detail::Summary));
    let a = call(&r, "layout_crossings", json!({"detail": "full"}));
    assert_eq!(text(&a), s.cli("crossings", &square, Detail::Full));

    let decap = layout_fixture("decap.kicad_pcb");
    let cfg =
        "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\n\n[[decoupling]]\ncap = \"C2\"\nic = \"U1\"\n";
    let s = Setup::new("c1decap", &decap, Some(cfg));
    let r = server(&s);
    let a = call(&r, "layout_decoupling", json!({"detail": "full"}));
    let cli = s.cli("decoupling", &decap, Detail::Full);
    assert_eq!(text(&a), cli);
    assert!(cli.contains("C1:U1") && cli.contains("C2:U1"), "{cli}");
}

#[test]
fn c2_unknown_layout_tool_is_not_listed() {
    let s = Setup::new("c2", &layout_fixture("loop_square.kicad_pcb"), None);
    let r = server(&s);
    let a = r
        .server
        .handle_value(json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .unwrap();
    let names: Vec<&str> = a["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .filter(|n| n.starts_with("layout_"))
        .collect();
    assert_eq!(
        names,
        [
            "layout_loops",
            "layout_decoupling",
            "layout_crossings",
            "layout_dc",
            "layout_config_set"
        ]
    );
    let a = call(&r, "layout_nosuch", json!({}));
    assert_eq!(error(&a), (-32602, "unknown tool 'layout_nosuch'".into()));
    assert!(r.fake.seen.lock().unwrap().is_empty());
}

#[test]
fn c3_config_set_adds_and_changes_a_loop() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new(
        "c3",
        &board,
        Some("# mine\n[compare]\nsame_percent = 2.0\n"),
    );
    let before = s.board_bytes();
    let r = server_with(&s, "edit,read", true);
    let entry =
        json!({"name": "sq", "pads": ["J1.1", "J2.1", "J3.1", "J4.1"], "max_area_mm2": 150});
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "loop", "entry": entry}),
    );
    let v = result(&a);
    assert_eq!(v["action"], "added");
    assert_eq!(v["name"], "sq");
    let want = "# mine\n[compare]\nsame_percent = 2.0\n\n[[loop]]\nname = \"sq\"\nmax_area_mm2 = 150\npads = [\"J1.1\", \"J2.1\", \"J3.1\", \"J4.1\"]\n";
    assert_eq!(s.config().unwrap(), want);
    assert_eq!(
        v["config_sha256"],
        lohuwika_layout::sha256::hex(want.as_bytes())
    );
    // The CLI reads the entry.
    let a = call(&r, "layout_loops", json!({}));
    assert_eq!(result(&a)["results"][0]["name"], "sq");
    // Same name: the entry is changed, not added.
    let entry = json!({"name": "sq", "pads": ["J1.1", "J2.1", "J3.1"], "max_area_mm2": 20.5});
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "loop", "entry": entry}),
    );
    assert_eq!(result(&a)["action"], "changed");
    assert_eq!(
        s.config().unwrap(),
        "# mine\n[compare]\nsame_percent = 2.0\n\n[[loop]]\nname = \"sq\"\nmax_area_mm2 = 20.5\npads = [\"J1.1\", \"J2.1\", \"J3.1\"]\n"
    );
    // Board untouched (C3: same bytes, so the same SHA-256).
    assert_eq!(s.board_bytes(), before);
    assert_eq!(
        lohuwika_layout::sha256::hex(&s.board_bytes()),
        lohuwika_layout::sha256::hex(&before)
    );
    temp_is_empty(&r);
    let leftovers: Vec<String> = std::fs::read_dir(&s.project)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|n| n.contains("lohuwika-mcp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn c3_config_set_decoupling_and_crossings_class_in_a_new_file() {
    let decap = layout_fixture("decap.kicad_pcb");
    let s = Setup::new("c3b", &decap, None);
    let r = server_with(&s, "edit,read", true);
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "decoupling", "entry": {"ic": "U1", "cap": "C1"}}),
    );
    assert_eq!(result(&a)["name"], "C1:U1");
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "crossings_class", "entry": {"name": "power", "nets": ["VCC"], "width_mm": 1.0}}),
    );
    assert_eq!(result(&a)["action"], "added");
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "decoupling", "entry": {"ic": "U1", "cap": "C1", "gnd_pin": "U1.2"}}),
    );
    assert_eq!(result(&a)["action"], "changed");
    assert_eq!(
        s.config().unwrap(),
        "[[decoupling]]\nic = \"U1\"\ncap = \"C1\"\ngnd_pin = \"U1.2\"\n\n[[crossings.class]]\nname = \"power\"\nnets = [\"VCC\"]\nwidth_mm = 1.0\n"
    );
    let a = call(&r, "layout_decoupling", json!({}));
    assert_eq!(result(&a)["results"]["caps"][0]["name"], "C1:U1");
}

#[test]
fn c4_config_set_needs_level_edit() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("c4", &board, Some(SQUARE));
    let r = server(&s);
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "loop", "entry": {"name": "x", "pads": ["J1.1", "J2.1", "J3.1"]}}),
    );
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool layout_config_set needs level edit, session has read".into()
        )
    );
    assert_eq!(s.config().unwrap(), SQUARE);
    assert!(r.fake.seen.lock().unwrap().is_empty());
}

#[test]
fn c4_config_set_refuses_bad_entries_and_changes_nothing() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("c4b", &board, Some(SQUARE));
    let r = server_with(&s, "edit", true);
    let cfg = s.project.join("lohuwika-layout.toml");
    let cases = [
        (
            json!({"kind": "via", "entry": {"name": "x"}}),
            (
                -32602,
                "kind must be one of loop, decoupling, crossings_class".to_owned(),
            ),
        ),
        (
            json!({"kind": "loop", "entry": {"pads": ["J1.1"]}}),
            (-32602, "loop entry needs 'name'".to_owned()),
        ),
        (
            json!({"kind": "loop", "entry": {"name": "x", "pads = []\n[[dc_source]]\nname": "y"}}),
            (
                -32602,
                "entry key 'pads = []\n[[dc_source]]\nname' is not a plain TOML key".to_owned(),
            ),
        ),
        // The pad is checked against the live board.
        (
            json!({"kind": "loop", "entry": {"name": "x", "pads": ["J1.1", "J2.1", "X9.1"]}}),
            (-32030, "error E0703: unknown pad 'X9.1'".to_owned()),
        ),
        // Unknown key: the error names the project config file, not a temporary one.
        (
            json!({"kind": "loop", "entry": {"name": "x", "pads": ["J1.1", "J2.1", "J3.1"], "area": 1}}),
            (
                -32030,
                format!("error E0702: unknown key 'area' in {}:8", cfg.display()),
            ),
        ),
    ];
    for (args, want) in cases {
        let a = call(&r, "layout_config_set", args.clone());
        assert_eq!(error(&a), want, "{args}");
        assert_eq!(s.config().unwrap(), SQUARE, "{args}");
    }
    temp_is_empty(&r);
}

#[test]
fn c5_save_baseline_then_compare() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("c5", &board, Some(SQUARE));
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({"save_baseline": true}));
    result(&a);
    let base = s.project.join(".lohuwika-layout/baseline-loops.json");
    let saved = std::fs::read_to_string(&base).unwrap();
    assert_eq!(saved, s.cli("loops", &board, Detail::Full));
    // The live board changes: a shorter loop.
    *s.live.lock().unwrap() = board.replace("(at 20 20)", "(at 15 15)");
    let a = call(
        &r,
        "layout_loops",
        json!({"compare": true, "detail": "full"}),
    );
    let v = result(&a);
    let area = &v["results"][0]["placement"]["area_mm2"];
    assert_eq!(area["trend"], "better", "{area}");
    assert!(area.get("baseline").is_some() && area.get("delta_percent").is_some());
    assert_eq!(
        v["compare"]["baseline"],
        ".lohuwika-layout/baseline-loops.json"
    );
    assert!(v["warnings"]
        .as_array()
        .unwrap()
        .contains(&json!("board changed since baseline (sha256 differs)")));
    // Compare does not write the baseline.
    assert_eq!(std::fs::read_to_string(&base).unwrap(), saved);
}

#[test]
fn c7_default_detail_is_summary() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("c7", &board, Some(&many_loops(15)));
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({}));
    assert_eq!(text(&a), s.cli("loops", &board, Detail::Summary));
    let v = result(&a);
    assert_eq!(v["detail"], "summary");
    assert_eq!(v["truncated"], true);
    assert_eq!(v["hint"], "use --detail full");
    assert_eq!(v["results"].as_array().unwrap().len(), 10);
}

#[test]
fn c8_full_detail_cuts_nothing() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("c8", &board, Some(&many_loops(15)));
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({"detail": "full"}));
    assert_eq!(text(&a), s.cli("loops", &board, Detail::Full));
    let v = result(&a);
    assert_eq!(
        (&v["detail"], &v["truncated"]),
        (&json!("full"), &json!(false))
    );
    assert_eq!(v["results"].as_array().unwrap().len(), 15);
    let a = call(&r, "layout_loops", json!({"detail": "all"}));
    assert_eq!(
        error(&a),
        (-32602, "detail must be one of summary, full".into())
    );
}

#[test]
fn c9_results_come_from_the_live_board() {
    let disk = layout_fixture("loop_square.kicad_pcb");
    let live = disk.replace("(at 20 20)", "(at 15 15)");
    let s = Setup::new("c9", &disk, Some(SQUARE));
    *s.live.lock().unwrap() = live.clone();
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({"detail": "full"}));
    let answer = text(&a).to_owned();
    assert_eq!(answer, s.cli("loops", &live, Detail::Full));
    let on_disk = s.cli("loops", &disk, Detail::Full);
    let results = |t: &str| serde_json::from_str::<Value>(t).unwrap()["results"].clone();
    assert_ne!(results(&answer), results(&on_disk));
    assert_eq!(s.board_bytes(), disk.as_bytes());
}

#[test]
fn c10_compare_without_baseline() {
    let s = Setup::new(
        "c10",
        &layout_fixture("loop_square.kicad_pcb"),
        Some(SQUARE),
    );
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({"compare": true}));
    let base = s.project.join(".lohuwika-layout/baseline-loops.json");
    assert_eq!(
        error(&a),
        (
            -32030,
            format!(
                "error E0704: no baseline at '{}'; run with --save-baseline first",
                base.display()
            )
        )
    );
    assert_eq!(a["error"]["data"]["error"], "layout_error");
    assert!(!base.exists());
    temp_is_empty(&r);
}

#[test]
fn c6_no_board_open() {
    let s = Setup::new("c6", &layout_fixture("loop_square.kicad_pcb"), Some(SQUARE));
    let r = server_with(&s, "read,edit", false);
    for (tool, args) in [
        ("layout_loops", json!({})),
        ("layout_dc", json!({})),
        (
            "layout_config_set",
            json!({"kind": "loop", "entry": {"name": "x"}}),
        ),
    ] {
        let a = call(&r, tool, args);
        assert_eq!(error(&a), (-32008, "no open document".into()), "{tool}");
    }
    assert_eq!(s.config().unwrap(), SQUARE);
}

// ---------------------------------------------------------------------------------------
// More edges.

#[test]
fn layout_errors_pass_through_with_project_paths() {
    let s = Setup::new(
        "err",
        &layout_fixture("loop_square.kicad_pcb"),
        Some("[[loop]]\nname = \"a\"\npads = [\"J1.1\", \"J2.1\"]\n"),
    );
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({}));
    assert_eq!(
        error(&a),
        (-32030, "error E0710: loop 'a' needs at least 3 pads".into())
    );
    // Option of another tool: the CLI text.
    let s = Setup::new(
        "err1",
        &layout_fixture("loop_square.kicad_pcb"),
        Some(SQUARE),
    );
    let r = server(&s);
    let a = call(&r, "layout_loops", json!({"nets": ["N"]}));
    assert_eq!(
        error(&a),
        (-32030, "error E0706: --nets needs --suggest".into())
    );
    let s = Setup::new(
        "err2",
        &layout_fixture("loop_square.kicad_pcb"),
        Some("[[loop]]\nname = 3\n"),
    );
    let r = server(&s);
    let a = call(&r, "layout_crossings", json!({}));
    let (code, msg) = error(&a);
    assert_eq!(code, -32030);
    let cfg = s.project.join("lohuwika-layout.toml");
    assert!(
        msg.starts_with(&format!("error E0705: invalid config {}:", cfg.display())),
        "{msg}"
    );
    assert!(!msg.contains(&r.temp_root.display().to_string()), "{msg}");
}

#[test]
fn sim_file_must_be_in_the_project() {
    let s = Setup::new(
        "sim",
        &layout_fixture("loop_square.kicad_pcb"),
        Some(SQUARE),
    );
    std::fs::write(s.dir.join("outside.csv"), "time,i(q1)\n0,0\n1,1\n").unwrap();
    std::os::unix::fs::symlink(s.dir.join("outside.csv"), s.project.join("link.csv")).unwrap();
    let r = server(&s);
    let want = (
        -32602,
        "sim must be a relative path inside the project folder".to_owned(),
    );
    for sim in ["../outside.csv", "link.csv"] {
        let a = call(&r, "layout_loops", json!({"sim": sim}));
        assert_eq!(error(&a), want, "{sim}");
    }
    // Inside the project: read like `--sim`.
    std::fs::write(s.project.join("run.csv"), "time,i(x)\n0,0\n1e-6,1\n").unwrap();
    let a = call(&r, "layout_loops", json!({"sim": "run.csv"}));
    result(&a);
}

#[test]
fn group_baseline_and_bad_group() {
    let cfg = format!("{SQUARE}\n[[group]]\nname = \"hot\"\nmembers = [\"sq\"]\n");
    let s = Setup::new(
        "group",
        &layout_fixture("loop_square.kicad_pcb"),
        Some(&cfg),
    );
    let r = server(&s);
    let a = call(
        &r,
        "layout_loops",
        json!({"group": "hot", "save_baseline": true}),
    );
    assert_eq!(result(&a)["group"], "hot");
    assert!(s
        .project
        .join(".lohuwika-layout/baseline-loops-hot.json")
        .is_file());
    let a = call(
        &r,
        "layout_loops",
        json!({"group": "../../x", "compare": true}),
    );
    assert_eq!(
        error(&a),
        (-32030, "error E0703: unknown group '../../x'".into())
    );
}

#[test]
fn binary_lists_the_layout_tools_and_traces_the_call() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("bin", &board, Some(SQUARE));
    let fake = Kicad {
        project: s.project.clone(),
        board_open: true,
        live: Arc::clone(&s.live),
    }
    .start(&s.dir);
    let trace = s.dir.join("trace");
    let mut c = mcp_command(&s.dir);
    c.env("KICAD_API_SOCKET", &fake.path)
        .env("TMPDIR", s.dir.join("tmpdir"));
    std::fs::create_dir_all(s.dir.join("tmpdir")).unwrap();
    let mut m = Stdio1::start(c, &["--trace", trace.to_str().unwrap()]);
    let a = m.request("tools/list", json!({}));
    let names: Vec<&str> = a["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    for t in [
        "layout_loops",
        "layout_decoupling",
        "layout_crossings",
        "layout_dc",
        "layout_config_set",
    ] {
        assert!(names.contains(&t), "{names:?}");
    }
    let a = m.call("layout_loops", json!({}));
    assert_eq!(
        a["result"]["content"][0]["text"].as_str().unwrap(),
        s.cli("loops", &board, Detail::Summary)
    );
    let (code, _, err) = m.finish();
    assert_eq!(code, 0);
    assert!(
        err.contains(&"lohuwika-mcp: tool layout_loops: ok".to_owned()),
        "{err:?}"
    );
    let mut found = Vec::new();
    for e in std::fs::read_dir(&trace).unwrap() {
        let p = e.unwrap().path();
        let files: Vec<PathBuf> = if p.is_dir() {
            std::fs::read_dir(&p)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect()
        } else {
            vec![p]
        };
        for f in files {
            found.push(std::fs::read_to_string(f).unwrap());
        }
    }
    let all = found.join("\n");
    assert!(all.contains("\"tool\":\"layout_loops\""), "{all}");
}

/// LoHuWiKa#356: line ends of the config stay as they are.
#[test]
fn config_set_keeps_crlf() {
    let board = layout_fixture("loop_square.kicad_pcb");
    let config = format!("# mine\n{SQUARE}").replace('\n', "\r\n");
    let s = Setup::new("crlf", &board, Some(&config));
    let r = server_with(&s, "edit", true);
    let pads = json!(["J1.1", "J2.1", "J3.1", "J4.1"]);
    for (name, action) in [("sq", "changed"), ("two", "added")] {
        let entry = json!({"name": name, "pads": pads, "max_area_mm2": 40});
        let a = call(
            &r,
            "layout_config_set",
            json!({"kind": "loop", "entry": entry}),
        );
        assert_eq!(result(&a)["action"], action);
    }
    let new = s.config().unwrap();
    assert!(new.starts_with("# mine\r\n[[loop]]\r\n"), "{new:?}");
    assert_eq!(new.matches('\n').count(), new.matches("\r\n").count());
    assert_eq!(new.matches("max_area_mm2 = 40\r\n").count(), 2, "{new:?}");
    assert!(!new.contains("150"), "{new:?}");
    // A file with `\n` gets no `\r`.
    let s = Setup::new("lf", &board, Some(SQUARE));
    let r = server_with(&s, "edit", true);
    let entry = json!({"name": "sq", "pads": pads});
    result(&call(
        &r,
        "layout_config_set",
        json!({"kind": "loop", "entry": entry}),
    ));
    assert!(!s.config().unwrap().contains('\r'));
}

/// LoHuWiKa#356: an entry that is no `[[loop]]` table is not touched.
#[test]
fn config_set_leaves_an_inline_table_to_the_user() {
    let config = "loop = [{ name = \"sq\", pads = [\"J1.1\", \"J2.1\", \"J3.1\", \"J4.1\"] }]\n";
    let s = Setup::new(
        "inline",
        &layout_fixture("loop_square.kicad_pcb"),
        Some(config),
    );
    let r = server_with(&s, "edit", true);
    let entry = json!({"name": "sq", "pads": ["J1.1", "J2.1", "J3.1"]});
    let a = call(
        &r,
        "layout_config_set",
        json!({"kind": "loop", "entry": entry}),
    );
    assert_eq!(
        error(&a),
        (
            -32030,
            format!(
                "error E0705: invalid config {}:1: entry 'sq' is not a [[loop]] table; \
                 change it by hand",
                s.project.join("lohuwika-layout.toml").display()
            )
        )
    );
    assert_eq!(s.config().unwrap(), config);
    temp_is_empty(&r);
}

/// LoHuWiKa#356: E0707 and E0708 name the baseline in the project folder.
#[test]
fn a_baseline_that_cannot_be_read_or_written() {
    use std::os::unix::fs::PermissionsExt;
    let board = layout_fixture("loop_square.kicad_pcb");
    let s = Setup::new("baseline-io", &board, Some(SQUARE));
    let r = server(&s);
    let folder = s.project.join(".lohuwika-layout");
    let base = folder.join("baseline-loops.json");
    // A file stands where the folder belongs.
    std::fs::write(&folder, "mine").unwrap();
    let a = call(&r, "layout_loops", json!({"save_baseline": true}));
    let (code, text) = error(&a);
    let want = format!("error E0708: cannot write baseline '{}': ", base.display());
    assert!(code == -32030 && text.starts_with(&want), "{code} {text}");
    assert_eq!(std::fs::read_to_string(&folder).unwrap(), "mine");
    std::fs::remove_file(&folder).unwrap();
    result(&call(&r, "layout_loops", json!({"save_baseline": true})));

    let mode = |m| std::fs::set_permissions(&base, PermissionsExt::from_mode(m)).unwrap();
    mode(0o000);
    if std::fs::read(&base).is_err() {
        let a = call(&r, "layout_loops", json!({"compare": true}));
        let (code, text) = error(&a);
        let want = format!(
            "error E0707: baseline '{}' cannot be read: ",
            base.display()
        );
        assert!(code == -32030 && text.starts_with(&want), "{code} {text}");
    } else {
        // root reads every file.
        assert!(nix::unistd::geteuid().is_root());
    }
    mode(0o600);
    result(&call(&r, "layout_loops", json!({"compare": true})));
    temp_is_empty(&r);
}
