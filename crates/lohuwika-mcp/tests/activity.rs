// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Activity stream, `watch`, AI tools and day log end to end against a fake KiCad PCB
//! editor (LoHuWiKa#026 C3 to C21). Every wait has a time limit.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod activity_fake;
mod common;

use activity_fake::{activity_fixture, uuid, FakePcb, Fp};
use common::*;
use lohuwika_mcp::activity::kicad_pcb::KicadPcb;
use lohuwika_mcp::activity::poll::{PollError, Source};
use lohuwika_mcp::kicad::KicadClient;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SHARE_OFF: &str = "activity sharing is off; start with --share-activity";
const CLOSED: &str = "KiCad closed; event stream ended";

/// R5 at (102.1, -55.0) mm, R6 at (110.0, -55.0) mm.
fn board() -> Vec<Fp> {
    let mut r5 = Fp::new(5, 102_100_000, -55_000_000);
    r5.reference = "R5".into();
    let mut r6 = Fp::new(6, 110_000_000, -55_000_000);
    r6.reference = "R6".into();
    vec![r5, r6]
}

struct Env {
    dir: PathBuf,
    project: PathBuf,
    state: PathBuf,
    fake: FakePcb,
}

fn env(name: &str, fps: Vec<Fp>) -> Env {
    let dir = temp_dir(name);
    let project = dir.join("project");
    std::fs::create_dir_all(&project).unwrap();
    let fake = FakePcb::start(&dir, &project, fps);
    Env {
        state: dir.join("state"),
        dir,
        project,
        fake,
    }
}

impl Env {
    fn cmd(&self) -> Command {
        let mut c = mcp_command(&self.dir);
        c.env("KICAD_API_SOCKET", &self.fake.path);
        c
    }

    fn serve(&self, args: &[&str]) -> Stdio1 {
        let mut a = vec!["--state-dir", self.state.to_str().unwrap()];
        a.extend_from_slice(args);
        let s = Stdio1::start(self.cmd(), &a);
        s.err_value("lohuwika-mcp: control channel: ");
        s
    }

    /// Wait until the fake answered `n` more selection polls than now.
    fn polls(&self, n: usize) {
        let count = || {
            self.fake
                .seen()
                .iter()
                .filter(|t| *t == "GetSelection")
                .count()
        };
        let want = count() + n;
        let end = Instant::now() + Duration::from_secs(10);
        while count() < want {
            assert!(Instant::now() < end, "poller does not poll");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn move_fp(&self, i: usize, dx: i64) {
        self.fake.with(|s| s.fps[i].x += dx);
    }

    fn log_file(&self) -> PathBuf {
        let date = lohuwika_trace::time::date_of_ms(lohuwika_trace::time::now_ms());
        self.project
            .join("demo-lohuwika/activity")
            .join(format!("{date}.jsonl"))
    }
}

/// A running `lohuwika-mcp watch`.
struct Watch {
    child: Child,
    out: Receiver<(Instant, String)>,
    err: Arc<Mutex<Vec<String>>>,
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Watch {
    fn start(e: &Env, extra: &[&str]) -> Self {
        let mut child = e
            .cmd()
            .arg("watch")
            .arg("--state-dir")
            .arg(&e.state)
            .args(extra)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, out) = mpsc::channel();
        let so = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(so).lines().map_while(Result::ok) {
                let _ = tx.send((Instant::now(), l));
            }
        });
        let err = Arc::new(Mutex::new(Vec::new()));
        let e2 = Arc::clone(&err);
        let se = child.stderr.take().unwrap();
        std::thread::spawn(move || {
            for l in BufReader::new(se).lines().map_while(Result::ok) {
                e2.lock().unwrap().push(l);
            }
        });
        Self { child, out, err }
    }

    /// Wait until the stream runs.
    fn ready(self) -> Self {
        wait_line(&self.err, "lohuwika-mcp: watching KiCad");
        self
    }

    fn line(&self, within: Duration) -> String {
        self.out
            .recv_timeout(within)
            .map(|(_, l)| l)
            .expect("watch line in time")
    }

    /// Exit code within 10 s.
    fn exit(&mut self) -> i32 {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return st.code().unwrap_or(-1);
            }
            assert!(Instant::now() < end, "watch did not end");
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

#[test]
fn c3_watch_shows_select_then_move() {
    let e = env("c3", board());
    let s = e.serve(&[]);
    let w = Watch::start(&e, &[]).ready();
    e.polls(2); // baseline taken
    let t0 = Instant::now();
    e.fake.with(|st| st.selection = vec![uuid(5)]);
    let l = w.line(Duration::from_secs(1));
    assert!(
        l.ends_with(" pcb unknown select R5") && l.len() == 12 + " pcb unknown select R5".len(),
        "{l}"
    );
    e.move_fp(0, 2_100_000);
    let l = w.line(Duration::from_secs(1));
    assert!(
        l.ends_with(" pcb unknown move R5 (102.1, -55.0) -> (104.2, -55.0)"),
        "{l}"
    );
    assert!(
        t0.elapsed() < Duration::from_secs(2),
        "both within 1 s each"
    );
    // The clock part is HH:MM:SS.mmm.
    let b = l.as_bytes();
    assert!(b[2] == b':' && b[5] == b':' && b[8] == b'.', "{l}");
    drop(w);
    let (code, _, _) = s.finish();
    assert_eq!(code, 0);
}

#[test]
fn c5_watch_json_three_edits() {
    let e = env("c5", board());
    let _s = e.serve(&[]);
    let w = Watch::start(&e, &["--json"]).ready();
    e.polls(2);
    e.move_fp(0, 1_000_000);
    e.polls(2);
    e.move_fp(1, -1_000_000);
    e.polls(2);
    e.fake.with(|st| st.fps[1].value = "22k".into());
    let lines: Vec<Value> = (0..3)
        .map(|_| serde_json::from_str(&w.line(Duration::from_secs(2))).unwrap())
        .collect();
    let kinds: Vec<&str> = lines.iter().map(|v| v["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, ["move", "move", "modify"]);
    for v in &lines {
        assert_eq!(v["by"], "unknown");
        assert_eq!(v["editor"], "pcb");
        assert!(v["t"].as_str().unwrap().ends_with('Z'), "{v}");
        assert!(v["uuid"].is_string() && v["ref"].is_string(), "{v}");
    }
    assert_eq!(lines[0]["from"], json!([102.1, -55.0]));
    assert_eq!(lines[0]["to"], json!([103.1, -55.0]));
    assert_eq!(lines[1]["ref"], "R6");
    assert_eq!(lines[2]["changed"], json!(["value"]));
}

#[test]
fn c4_unchanged_board_prints_nothing() {
    // Pan and zoom change neither items nor the selection: no line.
    let e = env("c4", board());
    let _s = e.serve(&[]);
    let w = Watch::start(&e, &[]).ready();
    e.polls(6);
    assert!(
        w.out.recv_timeout(Duration::from_millis(300)).is_err(),
        "no line without a change"
    );
}

#[test]
fn c21_watch_with_a_wrong_owner_token_is_refused() {
    let e = env("c21", board());
    let _s = e.serve(&[]);
    let bad = e.dir.join("bad-token");
    std::fs::write(&bad, "0".repeat(64)).unwrap();
    let mut w = Watch::start(&e, &["--token-file", bad.to_str().unwrap()]);
    assert_eq!(w.exit(), 1);
    wait_line(&w.err, "lohuwika-mcp: error: wrong token");
    assert!(w.out.recv_timeout(Duration::from_millis(200)).is_err());
    // The session token is not the owner token either.
    let mut w = Watch::start(
        &e,
        &[
            "--token-file",
            e.state.join("session-token").to_str().unwrap(),
        ],
    );
    assert_eq!(w.exit(), 1);
    wait_line(&w.err, "lohuwika-mcp: error: wrong token");
    assert!(
        !e.fake.seen().iter().any(|t| t == "GetSelection"),
        "a refused watch starts no polling"
    );
}

#[test]
fn watch_without_a_server_and_usage_errors() {
    let e = env("watch-none", board());
    let mut w = Watch::start(&e, &[]);
    assert_eq!(w.exit(), 1);
    wait_line(&w.err, "lohuwika-mcp: error: cannot read ");
    let mut w = Watch::start(&e, &["--colour"]);
    assert_eq!(w.exit(), 2);
    wait_line(&w.err, "lohuwika-mcp: error: unknown option '--colour'");
}

#[test]
fn c17_kicad_closes_while_watching() {
    let e = env("c17", board());
    let s = e.serve(&[]);
    let mut w = Watch::start(&e, &[]).ready();
    e.polls(2);
    e.fake.close();
    assert_eq!(w.exit(), 0);
    wait_line(&w.err, &format!("lohuwika-mcp: {CLOSED}"));
    s.err_value(&format!("lohuwika-mcp: {CLOSED}"));
}

/// Real KiCad 10.0.8: the lock file goes when the board closes, the socket 0.7 to 3.3 s later. A
/// request in between makes KiCad hang for ever.
#[test]
fn c17_no_request_while_kicad_quits() {
    let e = env("c17-quit", board());
    let lock = e.project.join("~demo.kicad_pcb.lck");
    std::fs::write(&lock, "").unwrap();
    let _s = e.serve(&[]);
    let mut w = Watch::start(&e, &[]).ready();
    e.polls(2);
    // Under the lock of the fake: no request is on its way when the file goes.
    let asked = e.fake.with(|s| {
        std::fs::remove_file(&lock).unwrap();
        s.requests.len()
    });
    std::thread::sleep(Duration::from_secs(1));
    // At most the one that waited for the fake.
    let now = e.fake.seen().len();
    assert!(now <= asked + 1, "{asked} {now}");
    assert_eq!(w.child.try_wait().unwrap(), None, "KiCad still runs");
    e.fake.close();
    assert_eq!(w.exit(), 0);
    wait_line(&w.err, &format!("lohuwika-mcp: {CLOSED}"));
    assert_eq!(e.fake.seen().len(), now);
}

fn source(e: &Env, quiet: Duration) -> KicadPcb {
    let mut k = KicadPcb::new(KicadClient::from_env(Some(&e.fake.path.to_string_lossy())));
    k.quiet = quiet;
    k
}

#[test]
fn a_closed_board_is_asked_for_again_when_its_lock_file_is_back() {
    let e = env("lock-back", board());
    let lock = e.project.join("~demo.kicad_pcb.lck");
    std::fs::write(&lock, "").unwrap();
    let mut k = source(&e, Duration::from_secs(3600));
    assert_eq!(k.snapshot().unwrap().items.len(), 2);
    let asked = e.fake.seen().len();
    std::fs::remove_file(&lock).unwrap();
    for _ in 0..3 {
        assert_eq!(k.snapshot(), Err(PollError::NoBoard));
    }
    assert_eq!(e.fake.seen().len(), asked);
    std::fs::write(&lock, "").unwrap();
    assert_eq!(k.snapshot().unwrap().items.len(), 2);
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(k.snapshot(), Err(PollError::NoBoard));
    e.fake.close();
    assert_eq!(k.snapshot(), Err(PollError::Gone));
}

#[test]
fn another_board_is_found_after_the_quiet_time() {
    let e = env("lock-other", board());
    let lock = e.project.join("~demo.kicad_pcb.lck");
    std::fs::write(&lock, "").unwrap();
    let mut k = source(&e, Duration::from_millis(300));
    k.snapshot().unwrap();
    let asked = e.fake.seen().len();
    std::fs::remove_file(&lock).unwrap();
    assert_eq!(k.snapshot(), Err(PollError::NoBoard));
    assert_eq!(e.fake.seen().len(), asked);
    std::thread::sleep(Duration::from_millis(350));
    // The board without a lock file (for example in a read-only folder) is polled as before.
    for _ in 0..2 {
        assert_eq!(k.snapshot().unwrap().items.len(), 2);
    }
}

#[test]
fn a_project_without_a_board_is_asked_for_once() {
    let e = env("lock-project", board());
    let dir = e.project.clone();
    e.fake.with(|s| {
        s.project = None;
        s.variables = Some((dir.display().to_string(), "demo".into()));
    });
    std::fs::write(dir.join("~demo.kicad_pro.lck"), "").unwrap();
    let mut k = source(&e, Duration::from_millis(1));
    for _ in 0..4 {
        assert_eq!(k.snapshot(), Err(PollError::NoBoard));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(e.fake.seen(), ["GetOpenDocuments", "ExpandTextVariables"]);
    // The board opens.
    e.fake.with(|s| s.project = Some(dir.clone()));
    std::fs::write(dir.join("~demo.kicad_pcb.lck"), "").unwrap();
    assert_eq!(k.snapshot().unwrap().board, "demo.kicad_pcb");
}

#[test]
fn busy_kicad_during_a_drag_gives_one_move_at_the_end() {
    let e = env("drag", board());
    let _s = e.serve(&[]);
    let w = Watch::start(&e, &[]).ready();
    e.polls(2);
    e.fake.with(|st| st.busy = true);
    for _ in 0..5 {
        e.move_fp(0, 100_000);
        std::thread::sleep(Duration::from_millis(60));
    }
    e.fake.with(|st| st.busy = false);
    let l = w.line(Duration::from_secs(2));
    assert!(
        l.ends_with("move R5 (102.1, -55.0) -> (102.6, -55.0)"),
        "{l}"
    );
    assert!(w.out.recv_timeout(Duration::from_millis(500)).is_err());
}

fn initialize(s: &mut Stdio1) {
    s.request(
        "initialize",
        json!({"protocolVersion": "2025-06-18", "capabilities": {},
               "clientInfo": {"name": "t", "version": "1"}}),
    );
}

#[test]
fn c8_without_share_activity_the_ai_gets_nothing() {
    let e = env("c8", board());
    let mut s = e.serve(&[]);
    s.err_value("lohuwika-mcp: activity sharing with the AI: off");
    initialize(&mut s);
    for tool in ["activity_subscribe", "activity_read"] {
        let a = s.call(tool, json!({}));
        assert_eq!(error(&a), (-32020, SHARE_OFF.to_owned()), "{tool}");
        assert_eq!(a["error"]["data"]["error"], "activity_off");
    }
    std::thread::sleep(Duration::from_millis(400));
    assert!(
        !e.fake.seen().iter().any(|t| t == "GetSelection"),
        "no polling for a refused AI"
    );
}

#[test]
fn c7_with_share_activity_the_ai_reads_events() {
    let e = env("c7", board());
    let mut s = e.serve(&["--share-activity"]);
    s.err_value("lohuwika-mcp: activity sharing with the AI: on");
    initialize(&mut s);
    let sub = result(&s.call("activity_subscribe", json!({}))).clone();
    assert_eq!(sub["events"], "polling (PCB only)");
    assert_eq!(sub["buffer"], 1000);
    e.polls(2);
    e.fake.with(|st| st.selection = vec![uuid(6)]);
    e.polls(2);
    e.move_fp(1, 500_000);
    e.polls(2);
    let a = s.call("activity_read", json!({"since": sub["next"]}));
    let r = result(&a);
    let kinds: Vec<&str> = r["events"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["kind"].as_str().unwrap())
        .collect();
    assert_eq!(kinds, ["select", "move"]);
    assert_eq!(r["events"][1]["to"], json!([110.5, -55.0]));
    assert_eq!(r["source"], "stream");
    // Reading on from `next` gives nothing new.
    let again = s.call("activity_read", json!({"since": r["next"]}));
    assert_eq!(result(&again)["events"], json!([]));
}

#[test]
fn activity_read_argument_errors() {
    let e = env("args", board());
    let mut s = e.serve(&["--share-activity"]);
    initialize(&mut s);
    let cases = [
        (
            json!({"limit": 0}),
            "argument 'limit' must be between 1 and 1000",
        ),
        (
            json!({"limit": 1001}),
            "argument 'limit' must be between 1 and 1000",
        ),
        (json!({"since": -1}), "argument 'since' must be at least 0"),
        (json!({"since": "x"}), "argument 'since' must be an integer"),
        (
            json!({"date": "2026-02-30x"}),
            "argument 'date' must be a date YYYY-MM-DD",
        ),
        (
            json!({"date": "../../x"}),
            "argument 'date' must be a date YYYY-MM-DD",
        ),
        (json!({"follow": true}), "unknown argument 'follow'"),
    ];
    for (args, text) in cases {
        let a = s.call("activity_read", args.clone());
        assert_eq!(error(&a), (-32602, text.to_owned()), "{args}");
    }
    let a = s.call("activity_read", json!({"date": "2026-01-02"}));
    assert_eq!(
        error(&a),
        (
            -32020,
            "activity log is off; start with --log-activity".to_owned()
        )
    );
}

#[test]
fn activity_tools_need_level_read() {
    let e = env("level", board());
    let mut s = e.serve(&["--share-activity", "--allow", "simulate"]);
    initialize(&mut s);
    let a = s.call("activity_read", json!({}));
    assert_eq!(
        error(&a),
        (
            -32001,
            "permission denied: tool activity_read needs level read, session has simulate"
                .to_owned()
        )
    );
}

#[test]
fn c14_get_status_names_the_polling_limit_and_only_the_pcb_is_asked() {
    let e = env("c14", board());
    let mut s = e.serve(&["--share-activity"]);
    initialize(&mut s);
    let st = result(&s.call("get_status", json!({}))).clone();
    assert_eq!(st["events"], "polling (PCB only)");
    s.call("activity_subscribe", json!({}));
    e.polls(3);
    let fx = activity_fixture();
    e.fake.with(|st| {
        for (t, body) in &st.requests {
            assert!(
                matches!(
                    t.as_str(),
                    "Ping"
                        | "GetVersion"
                        | "GetLoHuWiKaEdaInfo"
                        | "GetOpenDocuments"
                        | "GetItems"
                        | "GetSelection"
                ),
                "only read requests: {t}"
            );
            if t == "GetOpenDocuments" {
                assert_eq!(body, &fx["get_open_documents_pcb"], "PCB only");
            }
        }
    });
    // Without KiCad the status says so.
    e.fake.close();
    let st = result(&s.call("get_status", json!({}))).clone();
    assert_eq!(st["events"], "none (no supported KiCad running)");
}

#[test]
fn fake_footprint_matches_protoc() {
    let fx = activity_fixture();
    let fp = Fp {
        uuid: "11111111-1111-4111-8111-111111111111".into(),
        reference: "R5".into(),
        value: "10k".into(),
        x: 102_100_000,
        y: -55_000_000,
        rot: 90.0,
    };
    assert_eq!(fp.encode(), fx["fp_r5"]);
}

#[test]
fn c11_log_activity_writes_the_day_file() {
    let e = env("c11", board());
    let s = e.serve(&["--log-activity"]);
    s.err_value(
        "lohuwika-mcp: activity log: ON, recording KiCad activity to \
         <project>-lohuwika/activity/<date>.jsonl (local files only)",
    );
    e.polls(2);
    for _ in 0..3 {
        e.move_fp(0, 1_000_000);
        e.polls(2);
    }
    let f = e.log_file();
    s.err_value(&format!("lohuwika-mcp: activity log file: {}", f.display()));
    let text = std::fs::read_to_string(&f).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 3, "{text}");
    assert!(lines
        .iter()
        .all(|v| v["kind"] == "move" && v["ref"] == "R5"));
    assert_eq!(lines[2]["to"], json!([105.1, -55.0]));
}

#[test]
fn c12_no_log_without_log_activity() {
    let e = env("c12", board());
    let s = e.serve(&["--share-activity"]);
    let _w = Watch::start(&e, &[]).ready();
    e.polls(2);
    e.move_fp(0, 1_000_000);
    e.polls(3);
    assert!(
        !e.project.join("demo-lohuwika").exists(),
        "no folder without --log-activity"
    );
    assert_eq!(std::fs::read_dir(&e.project).unwrap().count(), 0);
    assert!(!s
        .err_lines
        .lock()
        .unwrap()
        .iter()
        .any(|l| l.contains("activity log")));
}

#[test]
fn c18_read_only_log_folder_warns_and_the_stream_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    if nix_is_root() {
        return;
    }
    let e = env("c18", board());
    std::fs::set_permissions(&e.project, std::fs::Permissions::from_mode(0o500)).unwrap();
    let mut s = e.serve(&["--log-activity", "--share-activity"]);
    initialize(&mut s);
    let sub = result(&s.call("activity_subscribe", json!({}))).clone();
    e.polls(2);
    e.move_fp(0, 1_000_000);
    e.polls(2);
    let f = e.log_file();
    s.err_value(&format!(
        "lohuwika-mcp: warning: cannot write activity log {}: Permission denied (os error 13)",
        f.display()
    ));
    e.move_fp(0, 1_000_000);
    e.polls(2);
    let r = result(&s.call("activity_read", json!({"since": sub["next"]}))).clone();
    assert_eq!(r["events"].as_array().unwrap().len(), 2, "stream works");
    let warnings = s
        .err_lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("cannot write activity log"))
        .count();
    assert_eq!(warnings, 1, "warned once");
    std::fs::set_permissions(&e.project, std::fs::Permissions::from_mode(0o700)).unwrap();
    assert!(!e.project.join("demo-lohuwika").exists());
}

fn nix_is_root() -> bool {
    std::fs::metadata("/proc/self")
        .map(|m| std::os::unix::fs::MetadataExt::uid(&m) == 0)
        .unwrap_or(false)
}

#[test]
fn c19_corrupt_line_in_an_old_log_is_skipped_and_the_file_stays() {
    let e = env("c19", board());
    let folder = e.project.join("demo-lohuwika/activity");
    std::fs::create_dir_all(&folder).unwrap();
    let old = folder.join("2026-01-02.jsonl");
    let text = "{\"t\":\"2026-01-02T10:00:00.000Z\",\"editor\":\"pcb\",\"kind\":\"add\",\"ref\":\"R1\",\"by\":\"unknown\"}\n\
                not json\n\
                {\"t\":\"2026-01-02T10:00:01.000Z\",\"editor\":\"pcb\",\"kind\":\"delete\",\"ref\":\"R1\",\"by\":\"unknown\"}\n";
    std::fs::write(&old, text).unwrap();
    let before = std::fs::read(&old).unwrap();
    let mtime = std::fs::metadata(&old).unwrap().modified().unwrap();
    let mut s = e.serve(&["--log-activity", "--share-activity"]);
    initialize(&mut s);
    e.polls(2); // project folder known
    let r = result(&s.call("activity_read", json!({"date": "2026-01-02"}))).clone();
    let warn = format!("skipped corrupt line 2 in {}", old.display());
    assert_eq!(r["warnings"], json!([warn]));
    assert_eq!(r["events"].as_array().unwrap().len(), 2);
    assert_eq!(r["events"][1]["kind"], "delete");
    assert_eq!(r["next"], 3);
    assert_eq!(r["source"], "log");
    s.err_value(&format!("lohuwika-mcp: warning: {warn}"));
    assert_eq!(std::fs::read(&old).unwrap(), before, "same bytes");
    assert_eq!(std::fs::metadata(&old).unwrap().modified().unwrap(), mtime);
    // Paging with `since` and `limit`.
    let r = result(&s.call(
        "activity_read",
        json!({"date": "2026-01-02", "since": 1, "limit": 1}),
    ))
    .clone();
    // `limit` counts events: the corrupt line 2 is skipped, line 3 is the event.
    assert_eq!(r["events"].as_array().unwrap().len(), 1);
    assert_eq!(r["events"][0]["kind"], "delete");
    assert_eq!(r["next"], 3);
    // A day without a file is empty.
    let r = result(&s.call("activity_read", json!({"date": "2025-05-05"}))).clone();
    assert_eq!(r["events"], json!([]));
}

/// C16: the client stops reading while 1500 events arrive; after it resumes it gets a
/// `dropped` event with count 500, and the stream still answers.
#[test]
fn c16_stalled_client_gets_dropped_500() {
    let fps: Vec<Fp> = (0..1500)
        .map(|i| Fp::new(i + 100, i as i64 * 1_000_000, 0))
        .collect();
    let e = env("c16", fps);
    let mut s = e.serve(&["--share-activity"]);
    initialize(&mut s);
    let next = result(&s.call("activity_subscribe", json!({})))["next"].clone();
    e.polls(2);
    e.fake
        .with(|st| st.fps.iter_mut().for_each(|f| f.y += 1_000_000));
    e.polls(2);
    let r = result(&s.call("activity_read", json!({"since": next, "limit": 1000}))).clone();
    let ev = r["events"].as_array().unwrap();
    assert_eq!(ev[0]["kind"], "dropped");
    assert_eq!(ev[0]["count"], 500);
    assert_eq!(ev[1]["kind"], "move");
    assert_eq!(ev.len(), 1000);
    let rest = result(&s.call("activity_read", json!({"since": r["next"]}))).clone();
    assert_eq!(rest["events"].as_array().unwrap().len(), 1);
    // Still responsive: a new move arrives.
    e.move_fp(0, 1);
    e.polls(2);
    let more = result(&s.call("activity_read", json!({"since": rest["next"]}))).clone();
    assert_eq!(more["events"].as_array().unwrap().len(), 1);
    assert_eq!(more["events"][0]["ref"], "R100");
}

mod speed_medium {
    use super::*;

    /// C13 with the fake: footprint moved, event in `watch`; median of 20 runs at most
    /// 300 ms.
    #[test]
    fn c13_latency_of_a_move() {
        let e = env("c13", board());
        let _s = e.serve(&[]);
        let w = Watch::start(&e, &[]).ready();
        e.polls(2);
        let mut ms = Vec::new();
        for i in 0..20u64 {
            // Each move at another phase of the 200 ms poll interval.
            std::thread::sleep(Duration::from_millis(i * 47 % 200));
            let t0 = Instant::now();
            e.move_fp(0, 100_000);
            let (at, l) = w.out.recv_timeout(Duration::from_secs(2)).unwrap();
            assert!(l.contains(" move R5 "), "{l}");
            ms.push(at.duration_since(t0).as_millis());
        }
        ms.sort_unstable();
        let median = ms[10];
        eprintln!("C13 latency ms: {ms:?}, median {median}");
        assert!(median <= 300, "median {median} ms");
    }

    /// C15: 10 events per second for 3 s, read once per second: no `dropped`.
    #[test]
    fn c15_client_reading_in_time_gets_no_dropped_event() {
        let e = env("c15", board());
        let mut s = e.serve(&["--share-activity"]);
        initialize(&mut s);
        let mut next = result(&s.call("activity_subscribe", json!({})))["next"].clone();
        e.polls(2);
        let mut got = Vec::new();
        for _second in 0..3 {
            for _ in 0..5 {
                // Two moves per poll: 10 events per second.
                e.move_fp(0, 100_000);
                e.move_fp(1, 100_000);
                e.polls(1);
            }
            let r = result(&s.call("activity_read", json!({"since": next}))).clone();
            got.extend(r["events"].as_array().unwrap().clone());
            next = r["next"].clone();
        }
        assert!(got.iter().all(|v| v["kind"] == "move"), "{got:?}");
        assert!(got.len() >= 26, "{}", got.len());
    }
}

/// `lohuwika-mcp serve --http` with a fake KiCad.
struct Http {
    child: Child,
    addr: String,
    token: String,
}

impl Drop for Http {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn http_server(e: &Env, extra: &[&str]) -> Http {
    let mut child = e
        .cmd()
        .args(["serve", "--http", "127.0.0.1:0", "--state-dir"])
        .arg(&e.state)
        .args(extra)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let err = Arc::new(Mutex::new(Vec::new()));
    let e2 = Arc::clone(&err);
    let se = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for l in BufReader::new(se).lines().map_while(Result::ok) {
            e2.lock().unwrap().push(l);
        }
    });
    let url = wait_line(&err, "lohuwika-mcp: listening on http://");
    Http {
        child,
        addr: url.strip_suffix("/mcp").unwrap().to_owned(),
        token: std::fs::read_to_string(e.state.join("session-token")).unwrap(),
    }
}

fn read_body(id: u64, since: &Value) -> String {
    json!({"jsonrpc": "2.0", "id": id, "method": "tools/call",
           "params": {"name": "activity_read", "arguments": {"since": since}}})
    .to_string()
}

#[test]
fn c6_c20_activity_read_over_http_needs_the_token() {
    let e = env("c6", board());
    let h = http_server(&e, &["--share-activity"]);
    // C6: no token, wrong token.
    let (code, head, body) = post(&h.addr, "", &read_body(1, &json!(0)));
    assert_eq!((code, body.as_str()), (401, "missing or wrong token"));
    assert!(head.contains("WWW-Authenticate: Bearer"), "{head}");
    let (code, _, body) = post(
        &h.addr,
        &format!("Authorization: Bearer {}\r\n", "f".repeat(64)),
        &read_body(2, &json!(0)),
    );
    assert_eq!((code, body.as_str()), (401, "missing or wrong token"));
    assert!(
        !e.fake.seen().iter().any(|t| t == "GetSelection"),
        "refused requests start no polling"
    );
    // C20: correct token, level read.
    let auth = format!("Authorization: Bearer {}\r\n", h.token);
    let sub = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                     "params": {"name": "activity_subscribe", "arguments": {}}});
    let (code, _, body) = post(&h.addr, &auth, &sub.to_string());
    assert_eq!(code, 200, "{body}");
    let next = serde_json::from_str::<Value>(&body).unwrap()["result"]["structuredContent"]["next"]
        .clone();
    e.polls(2);
    e.move_fp(0, 1_000_000);
    e.polls(2);
    let (code, _, body) = post(&h.addr, &auth, &read_body(4, &next));
    assert_eq!(code, 200, "{body}");
    let v: Value = serde_json::from_str(&body).unwrap();
    let ev = &v["result"]["structuredContent"]["events"];
    assert_eq!(ev.as_array().unwrap().len(), 1, "{v}");
    assert_eq!(ev[0]["kind"], "move");
    // Origin is refused even with the token (021 security model unchanged).
    let (code, _, body) = post(
        &h.addr,
        &format!("{auth}Origin: http://evil.example\r\n"),
        &read_body(5, &next),
    );
    assert_eq!((code, body.as_str()), (403, "forbidden origin"));
}

#[test]
fn too_many_watchers_are_refused() {
    let e = env("watchers", board());
    let _s = e.serve(&[]);
    let ws: Vec<Watch> = (0..4).map(|_| Watch::start(&e, &[]).ready()).collect();
    let mut fifth = Watch::start(&e, &[]);
    assert_eq!(fifth.exit(), 1);
    wait_line(
        &fifth.err,
        "lohuwika-mcp: error: too many watchers (maximum 4)",
    );
    drop(ws);
    // Slots are freed when the watchers end.
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let mut w = Watch::start(&e, &[]);
        let ok = {
            let t = Instant::now() + Duration::from_secs(3);
            loop {
                if w.err
                    .lock()
                    .unwrap()
                    .iter()
                    .any(|l| l.starts_with("lohuwika-mcp: watching"))
                {
                    break true;
                }
                if w.child.try_wait().unwrap().is_some() || Instant::now() > t {
                    break false;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        if ok {
            break;
        }
        assert!(Instant::now() < end, "slots not freed");
        let _ = w.exit();
        std::thread::sleep(Duration::from_millis(300));
    }
}
