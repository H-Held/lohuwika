// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `run_drc` and `run_erc` (LoHuWiKa#024 C1 to C14) against a fake KiCad IPC server and a
//! fake `kicad-cli` (shell script). Unix only: Unix socket and shell scripts. The real
//! KiCad run is LoHuWiKa#334.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use common::nng::{self, inner, reply, Answer};
use common::script::{is_gone, script};
use common::{error, fixture, mcp_command, result, temp_dir, Stdio1};
use lohuwika_mcp::checks::{self, CheckConfig};
use lohuwika_mcp::kicad::{self, KicadClient};
use lohuwika_mcp::proto::{self, Writer};
use lohuwika_mcp::server::{Config, Server};
use lohuwika_mcp::tools::Levels;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------------------
// Fake KiCad with documents.

/// What the fake KiCad has open and how it saves.
#[derive(Clone)]
struct Kicad {
    /// Project folder (`demo.kicad_*`).
    project: PathBuf,
    board_open: bool,
    sch_open: bool,
    /// `SaveCopyOfDocument` writes `.kicad_pro` and `.kicad_dru` itself (KiCad 10 source).
    writes_project_files: bool,
    /// `SaveCopyOfDocument` answers OK but writes nothing (KiCad does this on failure).
    save_fails: bool,
    /// Answer of `GetKiCadBinaryPath`.
    binary_path: String,
}

/// `(type name, inner message)` of every request.
type Seen = Arc<Mutex<Vec<(String, Vec<u8>)>>>;

struct FakeKicad {
    path: PathBuf,
    /// `(type name, inner message)` of every request.
    seen: Seen,
}

fn unhandled(ty: &str) -> Vec<u8> {
    reply(
        kicad::AS_UNHANDLED,
        &format!("no handler available for request of type {ty}"),
        "google.protobuf.Empty",
        &[],
    )
}

fn document(doc_type: u64, file: &str, project: Option<&Path>) -> Writer {
    let mut d = Writer::new();
    d.uint(1, doc_type);
    d.string(4, file);
    if let Some(p) = project {
        let mut pr = Writer::new();
        pr.string(1, "demo");
        pr.string(2, p.to_str().unwrap());
        d.message(5, &pr);
    }
    d
}

impl Kicad {
    fn answer(&self, ty: &str, value: &[u8], fx: &HashMap<String, Vec<u8>>) -> Vec<u8> {
        let ok = |t: &str, w: Writer| reply(kicad::AS_OK, "", t, &w.into_bytes());
        match ty {
            "kiapi.common.commands.Ping" => fx["ping_ok"].clone(),
            "kiapi.common.commands.GetVersion" => fx["version_10_0_8"].clone(),
            "kiapi.common.commands.GetLoHuWiKaEdaInfo" => fx["fork_info_unhandled"].clone(),
            "kiapi.common.commands.GetOpenDocuments" => {
                let t = proto::get_uint(&proto::fields(value).unwrap(), 1).unwrap();
                let mut w = Writer::new();
                match t {
                    3 if self.board_open => {
                        w.message(1, &document(3, "demo.kicad_pcb", Some(&self.project)))
                    }
                    1 if self.sch_open => w.message(1, &document(1, "demo.kicad_sch", None)),
                    _ => return unhandled(ty),
                }
                ok("kiapi.common.commands.GetOpenDocumentsResponse", w)
            }
            "kiapi.common.commands.ExpandTextVariables" => {
                let texts = proto::get_strings(&proto::fields(value).unwrap(), 2).unwrap();
                let mut w = Writer::new();
                for t in texts {
                    let open = self.board_open || self.sch_open;
                    let v = match t.as_str() {
                        "${KIPRJMOD}" if open => self.project.to_str().unwrap().to_owned(),
                        "${PROJECTNAME}" if open => "demo".into(),
                        "${KIPRJMOD}" | "${PROJECTNAME}" => String::new(),
                        other => other.into(),
                    };
                    w.string(1, &v);
                }
                ok("kiapi.common.commands.ExpandTextVariablesResponse", w)
            }
            "kiapi.common.commands.GetKiCadBinaryPath" => {
                let mut w = Writer::new();
                w.string(1, &self.binary_path);
                ok("kiapi.common.commands.PathResponse", w)
            }
            "kiapi.common.commands.SaveCopyOfDocument" => {
                let f = proto::fields(value).unwrap();
                let path = PathBuf::from(proto::get_string(&f, 2).unwrap());
                let opts = proto::fields(proto::get_bytes(&f, 3).unwrap().unwrap()).unwrap();
                assert_ne!(path, self.project.join("demo.kicad_pcb"));
                if !self.save_fails {
                    let mut b = std::fs::read(self.project.join("demo.kicad_pcb")).unwrap();
                    b.extend_from_slice(b"\n; live copy with unsaved changes\n");
                    std::fs::write(&path, b).unwrap();
                    if self.writes_project_files && proto::get_uint(&opts, 2).unwrap() == 1 {
                        std::fs::write(path.with_extension("kicad_pro"), "kicad-written").unwrap();
                        let rules = self.project.join("demo.kicad_dru");
                        if rules.is_file() {
                            std::fs::copy(rules, path.with_extension("kicad_dru")).unwrap();
                        }
                    }
                }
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
            s2.lock().unwrap().push((ty.clone(), value.clone()));
            Answer::Reply(self.answer(&ty, &value, &fx))
        });
        FakeKicad { path, seen }
    }
}

impl FakeKicad {
    fn types(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap()
            .iter()
            .map(|(t, _)| t.clone())
            .collect()
    }
}

// ---------------------------------------------------------------------------------------
// Project files and fake kicad-cli.

const BOARD: &str = "(kicad_pcb (version 20250000) (generator \"test\"))\n";
const CLEAN_BOARD: &str = "(kicad_pcb (version 20250000) (generator \"test\") (CLEAN))\n";
const RULES: &str = "(version 1)\n(rule only_one (constraint track_width (min 0.5mm)))\n";
const SCHEMATIC: &str = "(kicad_sch (version 20250000) (UNCONNECTED))\n";

struct Setup {
    dir: PathBuf,
    project: PathBuf,
    log: PathBuf,
    seen: PathBuf,
}

fn setup(name: &str, board: &str, rules: bool, project_file: bool) -> Setup {
    let dir = temp_dir(name);
    let project = dir.join("project");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(project.join("demo.kicad_pcb"), board).unwrap();
    std::fs::write(project.join("demo.kicad_sch"), SCHEMATIC).unwrap();
    if project_file {
        std::fs::write(project.join("demo.kicad_pro"), "{\"user\": \"project\"}\n").unwrap();
    }
    if rules {
        std::fs::write(project.join("demo.kicad_dru"), RULES).unwrap();
    }
    let seen = dir.join("seen");
    std::fs::create_dir_all(&seen).unwrap();
    Setup {
        log: dir.join("cli.log"),
        dir,
        project,
        seen,
    }
}

fn violation(ty: &str, severity: &str, x: f64, uuids: &[&str]) -> String {
    let items: Vec<String> = uuids
        .iter()
        .map(|u| {
            format!(
                r#"{{"uuid": "{u}", "description": "Item {u}", "pos": {{"x": {x}, "y": 20.5}}}}"#
            )
        })
        .collect();
    format!(
        r#"{{"type": "{ty}", "description": "{ty} found", "severity": "{severity}", "excluded": false, "items": [{}]}}"#,
        items.join(", ")
    )
}

const U1: &str = "11111111-1111-1111-1111-111111111111";
const U2: &str = "22222222-2222-2222-2222-222222222222";
const U3: &str = "33333333-3333-3333-3333-333333333333";

/// Fake `kicad-cli` like KiCad 10: logs its arguments, keeps a copy of its input and the
/// listing of the input folder, writes a JSON report to `--output`.
fn fake_cli(s: &Setup) -> PathBuf {
    let three = [
        violation("clearance", "error", 10.0, &[U1, U2]),
        violation("track_width", "error", 12.5, &[U3]),
    ]
    .join(", ");
    let unconnected = violation("unconnected_items", "error", 15.0, &[U1, U2]);
    let custom = violation("track_width", "error", 30.0, &[U3])
        .replace("track_width found", "track width (rule: only_one)");
    let pin = violation("pin_not_connected", "error", 50.8, &[U1]);
    script(
        &s.dir.join("kicad-cli"),
        &format!(
            r#"echo "$@" >> '{log}'
out=""; prev=""; in=""
for a in "$@"; do [ "$prev" = "--output" ] && out="$a"; prev="$a"; in="$a"; done
cp "$in" '{seen}/input'; ls "$(dirname "$in")" > '{seen}/listing'
rules="${{in%.*}}.kicad_dru"; [ -f "$rules" ] && cp "$rules" '{seen}/rules'
if [ "$1" = "sch" ]; then
  V=""; grep -q UNCONNECTED "$in" && V='{pin}'
  printf '%s' '{{"$schema": "https://schemas.kicad.org/erc.v1.json", "source": "x", "date": "d", "kicad_version": "10.0.8", "coordinate_units": "mm", "sheets": [{{"uuid_path": "/", "path": "/", "violations": ['"$V"']}}]}}' > "$out"
  exit 0
fi
V='{three}'; U='{unconnected}'
grep -q CLEAN "$in" && V="" && U=""
if [ -f "$rules" ] && grep -q only_one "$rules"; then [ -n "$V" ] && V="$V, "; V="$V"'{custom}'; fi
printf '%s' '{{"$schema": "https://schemas.kicad.org/drc.v1.json", "source": "x", "date": "d", "kicad_version": "10.0.8", "coordinate_units": "mm", "violations": ['"$V"'], "unconnected_items": ['"$U"'], "schematic_parity": []}}' > "$out"
exit 0"#,
            log = s.log.display(),
            seen = s.seen.display(),
        ),
    )
}

fn kicad(s: &Setup) -> Kicad {
    Kicad {
        project: s.project.clone(),
        board_open: true,
        sch_open: true,
        writes_project_files: true,
        save_fails: false,
        binary_path: String::new(),
    }
}

struct Run {
    server: Server,
    fake: FakeKicad,
    log_lines: Arc<Mutex<Vec<String>>>,
    temp_root: PathBuf,
}

fn server(s: &Setup, k: Kicad, cli: Option<&Path>, timeout: Duration) -> Run {
    let fake = k.start(&s.dir);
    let mut cfg = Config::from_env();
    cfg.levels = Levels::parse("read").unwrap();
    cfg.kicad = KicadClient {
        socket: Some(fake.path.clone()),
        token: String::new(),
        client_name: "lohuwika-mcp-test".into(),
        timeout: kicad::CALL_TIMEOUT,
    };
    cfg.lohuwika_bin = None;
    cfg.path = None;
    let log_lines = Arc::new(Mutex::new(Vec::new()));
    let l2 = Arc::clone(&log_lines);
    let temp_root = s.dir.join("tmp");
    std::fs::create_dir_all(&temp_root).unwrap();
    let cc = CheckConfig {
        kicad_cli: cli.map(|p| p.as_os_str().to_owned()),
        path: Some(s.dir.join("empty-path").into_os_string()),
        timeout,
        temp_root: temp_root.clone(),
        log: Arc::new(move |l: &str| l2.lock().unwrap().push(l.to_owned())),
    };
    let mut server = Server::new(cfg);
    for t in checks::tools(&cc) {
        server.add_tool(t);
    }
    Run {
        server,
        fake,
        log_lines,
        temp_root,
    }
}

fn call(r: &Run, tool: &str, args: Value) -> Value {
    let a = r.server.handle_value(json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": tool, "arguments": args},
    }));
    a.unwrap()
}

fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

fn log(s: &Setup) -> Vec<String> {
    std::fs::read_to_string(&s.log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

// ---------------------------------------------------------------------------------------
// IPC messages against protoc.

fn checks_fixture() -> HashMap<String, Vec<u8>> {
    let text = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/kicad-10.0.8-checks.txt"),
    )
    .unwrap();
    text.lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let (name, hex) = l.split_once(' ').unwrap();
            let hex = hex.trim();
            let bytes = (0..hex.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
                .collect();
            (name.to_owned(), bytes)
        })
        .collect()
}

#[test]
fn requests_match_protoc() {
    let fx = checks_fixture();
    assert_eq!(
        checks::encode_get_open_documents(3),
        fx["get_open_documents_pcb"]
    );
    assert_eq!(
        checks::encode_get_open_documents(1),
        fx["get_open_documents_sch"]
    );
    assert_eq!(
        checks::encode_get_binary_path("kicad-cli"),
        fx["get_binary_path"]
    );
    assert_eq!(
        checks::encode_expand_project(&["${KIPRJMOD}", "${PROJECTNAME}"]),
        fx["expand_project"]
    );
    let docs = checks::decode_open_documents(&fx["open_documents_pcb"]).unwrap();
    assert_eq!(
        checks::encode_save_copy(&docs[0].raw, "/tmp/x/demo.kicad_pcb"),
        fx["save_copy"]
    );
}

#[test]
fn responses_from_protoc_decode() {
    let fx = checks_fixture();
    let d = checks::decode_open_documents(&fx["open_documents_pcb"]).unwrap();
    assert_eq!(d.len(), 1);
    assert_eq!(
        (
            d[0].doc_type,
            d[0].file_name.as_str(),
            d[0].project_name.as_str(),
            d[0].project_dir.as_str()
        ),
        (3, "demo.kicad_pcb", "demo", "/work/demo")
    );
    let d = checks::decode_open_documents(&fx["open_documents_sch"]).unwrap();
    assert_eq!(
        (d[0].doc_type, d[0].file_name.as_str()),
        (1, "demo.kicad_sch")
    );
    assert!(d[0].project_dir.is_empty());
    assert!(checks::decode_open_documents(&fx["open_documents_none"])
        .unwrap()
        .is_empty());
    let p = proto::fields(&fx["binary_path"]).unwrap();
    assert_eq!(proto::get_string(&p, 1).unwrap(), "/usr/bin/kicad-cli");
    let t = proto::fields(&fx["expanded_project"]).unwrap();
    assert_eq!(proto::get_strings(&t, 1).unwrap(), ["/work/demo", "demo"]);
    // Garbage is an unreadable answer, not a document list.
    assert!(checks::decode_open_documents(&[0x0a, 0x05, 0x08]).is_err());
}

// ---------------------------------------------------------------------------------------
// DRC.

#[test]
fn c1_c8_c10_drc_with_three_findings() {
    let s = setup("c1", BOARD, false, true);
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let t = Instant::now();
    let a = call(&r, "run_drc", json!({}));
    assert!(t.elapsed() < Duration::from_secs(120), "C10");
    let v = result(&a);
    assert_eq!(v["clean"], false);
    assert_eq!(v["counts"], json!({"error": 3, "warning": 0}));
    assert_eq!(v["severity"], "all");
    assert_eq!(v["units"], "mm");
    assert_eq!(v["kicad_version"], "10.0.8");
    assert_eq!(
        v["file"],
        s.project.join("demo.kicad_pcb").to_str().unwrap()
    );
    assert_eq!(v["project_files"], json!(["demo.kicad_pro"]));
    assert_eq!(v["warnings"], json!([]));
    let f = v["findings"].as_array().unwrap();
    assert_eq!(f.len(), 3);
    assert_eq!(
        f[0],
        json!({
            "severity": "error", "type": "clearance", "description": "clearance found",
            "excluded": false, "group": "violations", "pos": {"x": 10.0, "y": 20.5},
            "items": [
                {"uuid": U1, "description": format!("Item {U1}"), "pos": {"x": 10.0, "y": 20.5}},
                {"uuid": U2, "description": format!("Item {U2}"), "pos": {"x": 10.0, "y": 20.5}},
            ],
        })
    );
    assert_eq!(
        (f[1]["type"].as_str(), f[1]["pos"]["x"].as_f64()),
        (Some("track_width"), Some(12.5))
    );
    assert_eq!(f[2]["group"], "unconnected_items");
    assert_eq!(f[2]["items"][1]["uuid"], U2);
    // The live copy was checked, not the saved file; the temporary folder is gone.
    let input = std::fs::read_to_string(s.seen.join("input")).unwrap();
    assert!(input.contains("live copy with unsaved changes"), "{input}");
    let lines = log(&s);
    assert_eq!(lines.len(), 1);
    let tmp = std::fs::read_dir(&r.temp_root).unwrap().count();
    assert_eq!(tmp, 0, "temporary folder removed");
    let args: Vec<&str> = lines[0].split(' ').collect();
    assert_eq!(
        args[..7],
        [
            "pcb",
            "drc",
            "--format",
            "json",
            "--units",
            "mm",
            "--severity-all"
        ]
    );
    assert_eq!(args[7], "--output");
    assert!(args[8].ends_with("/drc.json") && args[9].ends_with("/demo.kicad_pcb"));
    assert!(
        args[9].starts_with(r.temp_root.to_str().unwrap()),
        "{}",
        args[9]
    );
    // Server log names the run.
    assert_eq!(
        r.log_lines.lock().unwrap().clone(),
        [format!("kicad-cli: {}", lines[0])]
    );
    assert_eq!(
        r.fake
            .types()
            .iter()
            .filter(|t| t.ends_with("SaveCopyOfDocument"))
            .count(),
        1
    );
}

#[test]
fn c2_clean_board_is_no_error() {
    let s = setup("c2", CLEAN_BOARD, false, true);
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({"severity": "error"}));
    let v = result(&a);
    assert_eq!(v["clean"], true);
    assert_eq!(v["findings"], json!([]));
    assert_eq!(v["counts"], json!({"error": 0, "warning": 0}));
    assert_eq!(v["severity"], "error");
    assert!(log(&s)[0].contains(" --severity-error "));
}

#[test]
fn c3_unknown_severity_is_refused_before_kicad() {
    let s = setup("c3", BOARD, false, true);
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    for tool in ["run_drc", "run_erc"] {
        let a = call(&r, tool, json!({"severity": "loud"}));
        assert_eq!(
            error(&a),
            (-32602, "severity must be one of all, error, warning".into())
        );
        assert_eq!(a["error"]["data"]["error"], "invalid_params");
        let a = call(&r, tool, json!({"severity": 3}));
        assert_eq!(
            error(&a),
            (-32602, "argument 'severity' must be a string".into())
        );
    }
    assert!(r.fake.types().is_empty(), "KiCad got no request");
    assert!(log(&s).is_empty(), "kicad-cli did not run");
}

#[test]
fn level_read_is_needed() {
    let s = setup("lvl", BOARD, false, true);
    let cli = fake_cli(&s);
    let mut r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let mut cfg = Config::from_env();
    cfg.levels = Levels::parse("simulate").unwrap();
    cfg.kicad = r.server.context().kicad.clone();
    r.server = Server::new(cfg);
    let cc = CheckConfig {
        kicad_cli: Some(cli.into_os_string()),
        path: None,
        timeout: checks::RUN_TIMEOUT,
        temp_root: r.temp_root.clone(),
        log: Arc::new(|_| {}),
    };
    for t in checks::tools(&cc) {
        r.server.add_tool(t);
    }
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool run_drc needs level read, session has simulate".into()
        )
    );
    assert!(r.fake.types().is_empty());
}

#[test]
fn c6_c7_user_files_unchanged_and_no_write_flags() {
    let s = setup("c6", BOARD, true, true);
    let cli = fake_cli(&s);
    let before = files(&s.project);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    for sev in ["all", "error", "warning"] {
        result(&call(&r, "run_drc", json!({"severity": sev})));
        result(&call(&r, "run_erc", json!({"severity": sev})));
    }
    assert_eq!(files(&s.project), before, "project folder unchanged");
    let lines = log(&s);
    assert_eq!(lines.len(), 6);
    for l in &lines {
        assert!(
            !l.contains("--save-board") && !l.contains("--refill-zones"),
            "{l}"
        );
        assert!(!l.contains("--exit-code-violations"), "{l}");
    }
    // The negative side: a DRC that would write the board copy back is visible in the log.
    let flagged = lines
        .iter()
        .filter(|l| l.split(' ').any(|a| a == "--save-board"))
        .count();
    assert_eq!(flagged, 0);
}

#[test]
fn c9_kicad_cli_failure_is_a_tool_error_with_stderr() {
    let s = setup("c9", BOARD, false, true);
    let boom = script(&s.dir.join("boom"), "echo boom >&2; exit 1");
    let r = server(&s, kicad(&s), Some(&boom), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (-32009, "kicad-cli failed with exit code 1: boom".into())
    );
    assert_eq!(a["error"]["data"]["error"], "check_failed");
    let a = call(&r, "run_erc", json!({}));
    assert_eq!(
        error(&a),
        (-32009, "kicad-cli failed with exit code 1: boom".into())
    );
    // Crash: the signal is named; no stderr, stdout is used.
    let crash = script(
        &s.dir.join("crash"),
        "echo 'Invalid units specified'; kill -SEGV $$",
    );
    let r = server(&s, kicad(&s), Some(&crash), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32009,
            "kicad-cli failed with signal 11: Invalid units specified".into()
        )
    );
    // Exit code 5 (violations with --exit-code-violations) is a normal answer.
    let five = script(
        &s.dir.join("five"),
        &format!("'{}' \"$@\"; exit 5", fake_cli(&s).display()),
    );
    let r = server(&s, kicad(&s), Some(&five), checks::RUN_TIMEOUT);
    assert_eq!(result(&call(&r, "run_drc", json!({})))["clean"], false);
}

/// Script that starts a long `sleep`, writes its pid to `pidfile` and waits.
fn hanging_cli(s: &Setup, secs: u32) -> (PathBuf, PathBuf) {
    let pidfile = s.dir.join("sleep.pid");
    let p = script(
        &s.dir.join("hang"),
        &format!("sleep {secs} & echo $! > '{}'; wait", pidfile.display()),
    );
    (p, pidfile)
}

fn assert_gone(pidfile: &Path) {
    let pid = std::fs::read_to_string(pidfile).unwrap();
    let pid = pid.trim().parse().unwrap();
    for _ in 0..200 {
        if is_gone(pid) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    panic!("child {pid} of kicad-cli still runs");
}

#[test]
fn c11_time_limit_kills_kicad_cli() {
    let s = setup("c11", BOARD, false, true);
    let (hang, pidfile) = hanging_cli(&s, 130);
    let r = server(&s, kicad(&s), Some(&hang), Duration::from_secs(1));
    let t = Instant::now();
    let a = call(&r, "run_drc", json!({}));
    assert!(t.elapsed() < Duration::from_secs(5));
    assert_eq!(error(&a), (-32010, "DRC did not finish within 1 s".into()));
    assert_eq!(a["error"]["data"]["error"], "check_timeout");
    assert_gone(&pidfile);
    let a = call(&r, "run_erc", json!({}));
    assert_eq!(error(&a), (-32010, "ERC did not finish within 1 s".into()));
    assert_eq!(std::fs::read_dir(&r.temp_root).unwrap().count(), 0);
}

#[test]
fn c12_invalid_report_is_an_error_without_findings() {
    let s = setup("c12", BOARD, false, true);
    let bad = script(
        &s.dir.join("bad"),
        "for a in \"$@\"; do [ \"$p\" = --output ] && o=\"$a\"; p=\"$a\"; done; echo 'not json' > \"$o\"",
    );
    let r = server(&s, kicad(&s), Some(&bad), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32009,
            "cannot read DRC report: expected ident at line 1 column 2".into()
        )
    );
    assert!(a.get("result").is_none());
    let a = call(&r, "run_erc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32009,
            "cannot read ERC report: expected ident at line 1 column 2".into()
        )
    );
    let wrong = script(
        &s.dir.join("wrong"),
        "for a in \"$@\"; do [ \"$p\" = --output ] && o=\"$a\"; p=\"$a\"; done; echo '{\"violations\": 1}' > \"$o\"",
    );
    let r = server(&s, kicad(&s), Some(&wrong), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32009,
            "cannot read DRC report: violations is not a list".into()
        )
    );
    let none = script(&s.dir.join("none"), "exit 0");
    let r = server(&s, kicad(&s), Some(&none), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32009,
            "cannot read DRC report: No such file or directory (os error 2)".into()
        )
    );
}

/// LoHuWiKa#356: a report of exactly 64 MiB is read, one byte more is refused.
#[test]
fn a_report_has_a_size_limit() {
    let s = setup("report-limit", BOARD, false, true);
    let good = fake_cli(&s);
    for (bytes, fits) in [(64 * 1024 * 1024, true), (64 * 1024 * 1024 + 1, false)] {
        // The report of the fake, filled up with spaces.
        let big = script(
            &s.dir.join("big"),
            &format!(
                "'{}' \"$@\"; for a in \"$@\"; do [ \"$p\" = --output ] && o=\"$a\"; p=\"$a\"; done\n\
                 n=$(wc -c < \"$o\"); head -c $(({bytes} - n)) /dev/zero | tr '\\0' ' ' >> \"$o\"",
                good.display()
            ),
        );
        let r = server(&s, kicad(&s), Some(&big), checks::RUN_TIMEOUT);
        let a = call(&r, "run_drc", json!({}));
        if fits {
            assert_eq!(result(&a)["clean"], false);
        } else {
            let text = "cannot read DRC report: report larger than 64 MiB";
            assert_eq!(error(&a), (-32009, text.into()));
        }
        assert_eq!(std::fs::read_dir(&r.temp_root).unwrap().count(), 0);
    }
}

#[test]
fn c13_no_board_open() {
    let s = setup("c13", BOARD, false, true);
    let cli = fake_cli(&s);
    let mut k = kicad(&s);
    k.board_open = false;
    k.sch_open = false;
    let r = server(&s, k, Some(&cli), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(error(&a), (-32008, "no open document".into()));
    assert_eq!(a["error"]["data"]["error"], "no_document");
    let a = call(&r, "run_erc", json!({}));
    assert_eq!(error(&a), (-32008, "no open document".into()));
    assert!(!r
        .fake
        .types()
        .iter()
        .any(|t| t.ends_with("SaveCopyOfDocument")));
    assert!(log(&s).is_empty());
}

#[test]
fn kicad_not_running() {
    let s = setup("nokicad", BOARD, false, true);
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let _ = std::fs::remove_file(&r.fake.path);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (-32002, "KiCad is not running or its API is disabled".into())
    );
}

#[test]
fn save_copy_that_writes_nothing_is_an_error() {
    let s = setup("nosave", BOARD, false, true);
    let cli = fake_cli(&s);
    let mut k = kicad(&s);
    k.save_fails = true;
    let r = server(&s, k, Some(&cli), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    let (code, msg) = error(&a);
    assert_eq!(code, -32009);
    assert!(
        msg.starts_with("KiCad did not write the board copy ") && msg.ends_with("/demo.kicad_pcb"),
        "{msg}"
    );
    assert!(log(&s).is_empty());
}

#[test]
fn c14_project_rules_apply_to_the_copy() {
    // KiCad writes .kicad_pro and .kicad_dru itself: they are kept.
    let s = setup("c14", CLEAN_BOARD, true, true);
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let v = result(&call(&r, "run_drc", json!({}))).clone();
    assert_eq!(v["findings"].as_array().unwrap().len(), 1);
    assert_eq!(
        v["findings"][0]["description"],
        "track width (rule: only_one)"
    );
    assert_eq!(v["counts"]["error"], 1);
    assert_eq!(
        v["project_files"],
        json!(["demo.kicad_pro", "demo.kicad_dru"])
    );
    assert_eq!(
        std::fs::read_to_string(s.seen.join("rules")).unwrap(),
        RULES
    );
    let listing = std::fs::read_to_string(s.seen.join("listing")).unwrap();
    assert_eq!(listing, "demo.kicad_dru\ndemo.kicad_pcb\ndemo.kicad_pro\n");
    // KiCad writes only the board: lohuwika-mcp copies the project files.
    let mut k = kicad(&s);
    k.writes_project_files = false;
    let r = server(&s, k, Some(&cli), checks::RUN_TIMEOUT);
    let v = result(&call(&r, "run_drc", json!({}))).clone();
    assert_eq!(
        v["findings"][0]["description"],
        "track width (rule: only_one)"
    );
    assert_eq!(
        std::fs::read_to_string(s.seen.join("rules")).unwrap(),
        RULES
    );
    assert_eq!(
        v["project_files"],
        json!(["demo.kicad_pro", "demo.kicad_dru"])
    );
}

#[test]
fn c14_without_rules_or_project_file() {
    let s = setup("c14n", CLEAN_BOARD, false, false);
    let cli = fake_cli(&s);
    let mut k = kicad(&s);
    k.writes_project_files = false;
    let r = server(&s, k, Some(&cli), checks::RUN_TIMEOUT);
    let v = result(&call(&r, "run_drc", json!({}))).clone();
    assert_eq!(v["clean"], true);
    assert_eq!(v["project_files"], json!([]));
    assert_eq!(
        v["warnings"],
        json!(["board has no project file: DRC used KiCad's default rules"])
    );
}

#[test]
fn kicad_cli_is_found_or_named() {
    let s = setup("find", BOARD, false, true);
    let cli = fake_cli(&s);
    // Not found anywhere.
    let r = server(&s, kicad(&s), None, checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32002,
            "kicad-cli not found: install KiCad 10 or set KICAD_CLI".into()
        )
    );
    assert!(!r
        .fake
        .types()
        .iter()
        .any(|t| t.ends_with("SaveCopyOfDocument")));
    let a = call(&r, "run_erc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32002,
            "kicad-cli not found: install KiCad 10 or set KICAD_CLI".into()
        )
    );
    // A wrong KICAD_CLI is named.
    let wrong = s.dir.join("no-such-cli");
    let r = server(&s, kicad(&s), Some(&wrong), checks::RUN_TIMEOUT);
    let a = call(&r, "run_drc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32002,
            format!("kicad-cli not found at {} (KICAD_CLI)", wrong.display())
        )
    );
    // The kicad-cli of the running KiCad (GetKiCadBinaryPath) is used.
    let mut k = kicad(&s);
    k.binary_path = cli.to_str().unwrap().to_owned();
    let r = server(&s, k, None, checks::RUN_TIMEOUT);
    assert_eq!(
        result(&call(&r, "run_drc", json!({})))["counts"]["error"],
        3
    );
    assert!(r
        .fake
        .types()
        .iter()
        .any(|t| t.ends_with("GetKiCadBinaryPath")));
}

// ---------------------------------------------------------------------------------------
// ERC.

#[test]
fn c4_c5_erc_finding_with_position_and_warning() {
    let s = setup("c4", BOARD, false, true);
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let v = result(&call(&r, "run_erc", json!({}))).clone();
    assert_eq!(v["clean"], false);
    assert_eq!(v["counts"], json!({"error": 1, "warning": 0}));
    let f = v["findings"].as_array().unwrap();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0]["type"], "pin_not_connected");
    assert_eq!(f[0]["sheet"], "/");
    assert_eq!(f[0]["pos"], json!({"x": 50.8, "y": 20.5}));
    assert_eq!(f[0]["items"][0]["uuid"], U1);
    assert_eq!(
        v["warnings"],
        json!(["schematic may have unsaved changes; ERC ran on the saved file"])
    );
    assert_eq!(
        v["file"],
        s.project.join("demo.kicad_sch").to_str().unwrap()
    );
    assert!(v.get("project_files").is_none());
    let lines = log(&s);
    let args: Vec<&str> = lines[0].split(' ').collect();
    assert_eq!(
        args[..8],
        [
            "sch",
            "erc",
            "--format",
            "json",
            "--units",
            "mm",
            "--severity-all",
            "--output"
        ]
    );
    // TC-377-1: a copy, no longer the original, next to which kicad-cli writes a `.kicad_prl`.
    let input = Path::new(args[9]);
    assert_eq!(input.file_name().unwrap(), "demo.kicad_sch");
    assert!(input.starts_with(&r.temp_root), "{input:?}");
}

#[test]
fn c4_erc_clean_schematic_and_project_from_variables() {
    let s = setup("c4b", BOARD, false, true);
    std::fs::write(
        s.project.join("demo.kicad_sch"),
        "(kicad_sch (version 20250000))\n",
    )
    .unwrap();
    let cli = fake_cli(&s);
    // Only the schematic editor is open: the folder comes from ${KIPRJMOD}.
    let mut k = kicad(&s);
    k.board_open = false;
    let r = server(&s, k, Some(&cli), checks::RUN_TIMEOUT);
    let v = result(&call(&r, "run_erc", json!({"severity": "warning"}))).clone();
    assert_eq!(v["clean"], true);
    assert_eq!(v["findings"], json!([]));
    assert!(r
        .fake
        .types()
        .iter()
        .any(|t| t.ends_with("ExpandTextVariables")));
    assert!(log(&s)[0].contains(" --severity-warning "));
}

/// Like the real `kicad-cli` 10.0.8: writes a `.kicad_prl` next to an input with a project, and
/// refuses a cut file.
fn writing_cli(s: &Setup) -> PathBuf {
    let checked = fake_cli(s);
    script(
        &s.dir.join("writing-cli"),
        &format!(
            r#"for in in "$@"; do :; done
[ -f "${{in%.*}}.kicad_pro" ] && echo written > "${{in%.*}}.kicad_prl"
[ "$(tail -c 2 "$in")" = ")" ] || {{ echo 'Failed to load schematic' >&2; exit 3; }}
cp -R "$(dirname "$in")/." '{seen}/'
exec '{cli}' "$@""#,
            seen = s.seen.display(),
            cli = checked.display(),
        ),
    )
}

/// LoHuWiKa#377 C1, C2: with and without a `.kicad_prl` of the user.
#[test]
fn t377_c1_c2_erc_writes_nothing_into_the_project() {
    for own in [true, false] {
        let s = setup("377", BOARD, true, true);
        if own {
            std::fs::write(s.project.join("demo.kicad_prl"), "{\"user\": \"view\"}\n").unwrap();
        }
        let table = "(sym_lib_table (lib (name \"a\") (type \"KiCad\") (uri \"${KIPRJMOD}/a.kicad_sym\")))\n";
        std::fs::write(s.project.join("sym-lib-table"), table).unwrap();
        let before = files(&s.project);
        let cli = writing_cli(&s);
        let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
        let v = result(&call(&r, "run_erc", json!({}))).clone();
        assert_eq!(files(&s.project), before, "own .kicad_prl: {own}");
        assert_eq!(v["counts"], json!({"error": 1, "warning": 0}));
        assert_eq!(
            v["file"],
            s.project.join("demo.kicad_sch").to_str().unwrap()
        );
        // The same rules and libraries as in the project.
        for name in ["demo.kicad_pro", "demo.kicad_dru"] {
            let want = std::fs::read(s.project.join(name)).unwrap();
            assert_eq!(std::fs::read(s.seen.join(name)).unwrap(), want, "{name}");
        }
        let copy = std::fs::read_to_string(s.seen.join("sym-lib-table")).unwrap();
        assert_eq!(
            copy,
            table.replace("${KIPRJMOD}", s.project.to_str().unwrap())
        );
        assert_eq!(files(&r.temp_root), []);
    }
}

/// LoHuWiKa#377 C3: `kicad-cli` checks a schematic with a cut sheet and says nothing about it.
#[test]
fn t377_c3_a_cut_sheet_is_an_error() {
    let s = setup("377c3", BOARD, false, true);
    let root = "(kicad_sch (sheet (property \"Sheetname\" \"a\") (property \"Sheetfile\" \"a.kicad_sch\")))\n";
    std::fs::write(s.project.join("demo.kicad_sch"), root).unwrap();
    let sheet = s.project.join("a.kicad_sch");
    std::fs::write(&sheet, "(kicad_sch (uuid").unwrap();
    let cli = writing_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let text = format!(
        "cannot read sheet {}: kicad-cli failed with exit code 3: Failed to load schematic",
        sheet.display()
    );
    assert_eq!(error(&call(&r, "run_erc", json!({}))), (-32009, text));
    std::fs::write(&sheet, "(kicad_sch)\n").unwrap();
    let v = result(&call(&r, "run_erc", json!({}))).clone();
    assert_eq!(v["clean"], true);
}

/// LoHuWiKa#380: `run_erc` draws nothing, so its error does not speak of an image.
#[test]
fn t380_a_sheet_that_kicad_never_reads() {
    let s = setup("380c", BOARD, false, true);
    let root = "(kicad_sch (sheet (property \"Sheetname\" \"a\") (property \"Sheetfile\" \"a.kicad_sch\")))\n";
    std::fs::write(s.project.join("demo.kicad_sch"), root).unwrap();
    let sheet = s.project.join("a.kicad_sch");
    std::fs::write(&sheet, "(kicad_sch (uuid").unwrap();
    let cli = script(&s.dir.join("slow"), "exec sleep 20");
    let r = server(&s, kicad(&s), Some(&cli), Duration::from_secs(1));
    let text = format!(
        "cannot read sheet {}: kicad-cli did not finish within 1 s",
        sheet.display()
    );
    assert_eq!(error(&call(&r, "run_erc", json!({}))).1, text);
}

/// LoHuWiKa#377 C4: the real `kicad-cli` finds the same in the original and in the copy, with a
/// symbol library that the project names by `${KIPRJMOD}`.
#[test]
#[ignore = "needs kicad-cli of KiCad 10 in KICAD_CLI"]
fn real_t377_c4_same_findings_as_the_original() {
    let cli = PathBuf::from(std::env::var_os("KICAD_CLI").expect("KICAD_CLI"));
    let s = setup("377r", BOARD, false, true);
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lohuwika-cli/tests/data/kicad/hier");
    for (from, to) in [("hier", "demo"), ("amp", "amp")] {
        let (from, to) = (format!("{from}.kicad_sch"), format!("{to}.kicad_sch"));
        std::fs::copy(data.join(from), s.project.join(to)).unwrap();
    }
    let library = "(kicad_symbol_lib (version 20251024) (generator \"test\"))\n";
    std::fs::write(s.project.join("empty.kicad_sym"), library).unwrap();
    let table = "(sym_lib_table (version 7) (lib (name \"Device\") (type \"KiCad\") (uri \"${KIPRJMOD}/empty.kicad_sym\") (options \"\") (descr \"\")))\n";
    std::fs::write(s.project.join("sym-lib-table"), table).unwrap();
    std::fs::write(s.project.join("demo.kicad_prl"), "{\"user\": \"view\"}\n").unwrap();
    let before = files(&s.project);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let v = result(&call(&r, "run_erc", json!({}))).clone();
    assert_eq!(files(&s.project), before);
    let report = s.dir.join("original.json");
    let status = std::process::Command::new(&cli)
        .args([
            "sch",
            "erc",
            "--format",
            "json",
            "--units",
            "mm",
            "--severity-all",
            "--output",
        ])
        .args([&report, &s.project.join("demo.kicad_sch")])
        .status()
        .unwrap();
    assert!(status.success());
    assert_ne!(files(&s.project), before, "kicad-cli writes the .kicad_prl");
    let original: Value = serde_json::from_slice(&std::fs::read(&report).unwrap()).unwrap();
    let mut want = Vec::new();
    for sheet in original["sheets"].as_array().unwrap() {
        for f in sheet["violations"].as_array().unwrap() {
            want.push((
                sheet["path"].clone(),
                f["type"].clone(),
                f["description"].clone(),
            ));
        }
    }
    let findings = v["findings"].as_array().unwrap().iter();
    let got: Vec<_> = findings
        .map(|f| {
            (
                f["sheet"].clone(),
                f["type"].clone(),
                f["description"].clone(),
            )
        })
        .collect();
    println!("{} findings: {want:?}", want.len());
    assert!(!want.is_empty());
    assert_eq!(got, want);
}

#[test]
fn erc_without_saved_schematic() {
    let s = setup("nosch", BOARD, false, true);
    std::fs::remove_file(s.project.join("demo.kicad_sch")).unwrap();
    let cli = fake_cli(&s);
    let r = server(&s, kicad(&s), Some(&cli), checks::RUN_TIMEOUT);
    let a = call(&r, "run_erc", json!({}));
    assert_eq!(
        error(&a),
        (
            -32008,
            format!(
                "no saved schematic: {} does not exist",
                s.project.join("demo.kicad_sch").display()
            )
        )
    );
    assert!(log(&s).is_empty());
}

// ---------------------------------------------------------------------------------------
// The binary: tools are registered, KICAD_CLI is read, the run is logged.

#[test]
fn binary_lists_the_tools_and_uses_kicad_cli_env() {
    let s = setup("bin", BOARD, false, true);
    let boom = script(&s.dir.join("boom"), "echo boom >&2; exit 1");
    let fake = kicad(&s).start(&s.dir);
    let mut c = mcp_command(&s.dir);
    c.env("KICAD_API_SOCKET", &fake.path)
        .env("KICAD_CLI", &boom);
    let mut m = Stdio1::start(c, &[]);
    let a = m.request("tools/list", json!({}));
    let names: Vec<&str> = a["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(
        names.contains(&"run_drc") && names.contains(&"run_erc"),
        "{names:?}"
    );
    let a = m.call("run_drc", json!({}));
    assert_eq!(
        error(&a),
        (-32009, "kicad-cli failed with exit code 1: boom".into())
    );
    let (code, _, err) = m.finish();
    assert_eq!(code, 0);
    let run = err
        .iter()
        .find(|l| l.starts_with("lohuwika-mcp: kicad-cli: pcb drc "))
        .unwrap_or_else(|| panic!("{err:?}"));
    assert!(!run.contains("--save-board"));
    assert!(err.contains(&"lohuwika-mcp: tool run_drc: error check_failed".to_owned()));
}

/// LoHuWiKa#352: a relative `KICAD_CLI` counts from the folder of the server, a missing one is
/// named as given.
#[test]
fn a_relative_kicad_cli_runs() {
    let s = setup("rel", BOARD, false, true);
    script(&s.dir.join("boom"), "echo boom >&2; exit 1");
    for (cli, want) in [
        (
            "./boom",
            (-32009, "kicad-cli failed with exit code 1: boom"),
        ),
        (
            "./none",
            (-32002, "kicad-cli not found at ./none (KICAD_CLI)"),
        ),
    ] {
        let fake = kicad(&s).start(&s.dir);
        let mut c = mcp_command(&s.dir);
        c.env("KICAD_API_SOCKET", &fake.path).env("KICAD_CLI", cli);
        let mut m = Stdio1::start(c, &[]);
        let a = m.call("run_drc", json!({}));
        assert_eq!(error(&a), (want.0, want.1.into()));
        m.finish();
    }
}

/// Over 60 s: slow class.
mod speed_slow {
    use super::*;

    #[test]
    fn c11_default_limit_is_120_s() {
        let s = setup("c11slow", BOARD, false, true);
        let (hang, pidfile) = hanging_cli(&s, 130);
        let r = server(&s, kicad(&s), Some(&hang), checks::RUN_TIMEOUT);
        let t = Instant::now();
        let a = call(&r, "run_drc", json!({}));
        let took = t.elapsed();
        assert!(
            took >= Duration::from_secs(120) && took < Duration::from_secs(125),
            "{took:?}"
        );
        assert_eq!(
            error(&a),
            (-32010, "DRC did not finish within 120 s".into())
        );
        assert_gone(&pidfile);
    }
}
