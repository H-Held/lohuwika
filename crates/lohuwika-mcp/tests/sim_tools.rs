// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#025: simulation tools with the real `lohuwika` of this workspace (eval C1 to C15).
//! Project: copy of `examples/kicad-rc` with a project file of two tests, one passes, one
//! fails. The open project is given to the tools directly; `sim_kicad.rs` asks a fake KiCad.
#![allow(clippy::unwrap_used)]

mod common;
mod sim_support;

use common::{temp_dir, version_json};
use lohuwika_mcp::kicad::KicadClient;
use lohuwika_mcp::server::{Config, Server};
use lohuwika_mcp::sim::{self, SimConfig};
use lohuwika_mcp::tools::Levels;
use lohuwika_trace::Trace;
use serde_json::{json, Value};
use sim_support::{long_run, project, real_lohuwika};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn unchanged(s: String) -> String {
    s
}

/// Schematic whose two ground symbols are moved away from the wires: no node is ground.
fn floating(s: String) -> String {
    let mut s = s;
    for at in ["(at 76.2 80.01 0)", "(at 50.8 81.28 0)"] {
        let old = format!("(lib_id \"power:GND\")\n\t\t{at}");
        assert_eq!(s.matches(&old).count(), 1, "{at}");
        s = s.replace(&old, "(lib_id \"power:GND\")\n\t\t(at 120 120 0)");
    }
    s
}

struct Session {
    server: Server,
}

impl Session {
    fn new(dir: &Path, allow: &str, bin: &Path, project: Option<PathBuf>, wait: Duration) -> Self {
        let mut cfg = Config::from_env();
        cfg.levels = Levels::parse(allow).unwrap();
        cfg.kicad = KicadClient::from_env(Some(&dir.join("no-kicad.sock").to_string_lossy()));
        cfg.lohuwika_bin = Some(bin.as_os_str().to_owned());
        cfg.path = None;
        cfg.trace = Trace::off();
        let mut server = Server::new(cfg);
        let run_root = dir.join("runs");
        std::fs::create_dir_all(&run_root).unwrap();
        let sc = SimConfig {
            temp_root: run_root,
            wait,
            project: Arc::new(move |_| project.clone().ok_or_else(sim::no_document)),
        };
        for t in sim::tools(&sc) {
            server.add_tool(t);
        }
        Self { server }
    }

    fn call(&self, tool: &str, args: Value) -> Value {
        self.server
            .handle_value(json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": {"name": tool, "arguments": args},
            }))
            .unwrap()
    }

    fn ok(&self, tool: &str, args: Value) -> Value {
        let a = self.call(tool, args);
        assert!(a.get("error").is_none(), "{a}");
        assert_eq!(a["result"]["isError"], false);
        a["result"]["structuredContent"].clone()
    }

    fn err(&self, tool: &str, args: Value) -> (i64, String, String) {
        let a = self.call(tool, args);
        let e = &a["error"];
        assert!(e.is_object(), "{a}");
        (
            e["code"].as_i64().unwrap(),
            e["message"].as_str().unwrap().to_owned(),
            e["data"]["error"].as_str().unwrap().to_owned(),
        )
    }
}

fn rc_session(name: &str, edit: &dyn Fn(String) -> String) -> (PathBuf, PathBuf, Session) {
    let d = temp_dir(name);
    let pro = project(&d, edit);
    let s = Session::new(
        &d,
        "read,simulate",
        &real_lohuwika(),
        Some(pro.clone()),
        sim::WAIT,
    );
    (d, pro, s)
}

/// Bytes of every file of the KiCad project folder.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let p = e.unwrap().path();
            (
                p.file_name().unwrap().to_string_lossy().into_owned(),
                std::fs::read(&p).unwrap(),
            )
        })
        .collect();
    v.sort();
    v
}

/// C1, C3, C6, C12, C14: run, waveform and tests of the RC project; files unchanged.
#[test]
fn c1_c3_c6_c12_c14_run_waveform_tests_and_files_unchanged() {
    let (d, pro, s) = rc_session("sim-c1", &unchanged);
    let folder = pro.parent().unwrap().to_owned();
    let before = files(&folder);

    // C1, C12: compatible lohuwika, the run starts and finishes.
    let r = s.ok("sim_run", json!({"analysis": "tran"}));
    assert_eq!(r["status"], "finished", "{r}");
    assert_eq!(r["run_id"], "run-1");
    assert_eq!(r["kind"], "simulation");
    assert_eq!(r["analysis"], "tran");
    assert_eq!(r["percent"], 100.0);
    assert_eq!(r["exit_code"], 0);
    assert_eq!(r["checks_failed"], false);
    let sum = &r["summary"];
    let points = sum["points"].as_u64().unwrap();
    assert!(points > 500, "{sum}");
    assert_eq!(sum["x"], "time");
    assert_eq!(sum["x_start"], 0.0);
    assert_eq!(sum["x_end"], 0.005);
    assert_eq!(sum["signals"], json!(["v(/out)", "v(/in)", "i(v1)"]));
    assert!(r["messages"].as_str().unwrap().contains("vout_half"), "{r}");

    // C3: at most 500 points, first and last time of the run.
    let w = s.ok(
        "sim_read_waveform",
        json!({"run_id": "run-1", "signal": "V(/OUT)", "max_points": 500}),
    );
    assert_eq!(w["signal"], "v(/out)");
    assert_eq!(w["x"], "time");
    assert_eq!(w["total_points"], points);
    let p = w["points"].as_array().unwrap();
    assert_eq!(p.len(), 500);
    assert_eq!(w["returned_points"], 500);
    assert_eq!(w["truncated"], true);
    assert_eq!(
        w["rest"],
        format!(
            "500 of {points} points, evenly picked; a larger max_points (at most 20000) gives more"
        )
    );
    assert_eq!(p[0], json!([0.0, 0.0]));
    assert_eq!(p[499][0], 0.005);
    // v(/out) at 5 ms: 0.3767 V (examples/kicad-rc/README.md).
    assert!(
        (p[499][1].as_f64().unwrap() - 0.3773).abs() < 1e-3,
        "{}",
        p[499]
    );
    let times: Vec<f64> = p.iter().map(|x| x[0].as_f64().unwrap()).collect();
    assert!(times.windows(2).all(|w| w[0] < w[1]));
    // Default 2000 points: all of them here.
    let all = s.ok(
        "sim_read_waveform",
        json!({"run_id": "run-1", "signal": "i(v1)"}),
    );
    assert_eq!(all["returned_points"], points);
    assert!(all.get("truncated").is_none(), "{all}");

    // C6: two tests, one passes, one fails with measured and expected value.
    let t = s.ok("sim_run_tests", json!({}));
    assert_eq!(t["status"], "finished", "{t}");
    assert_eq!(t["kind"], "tests");
    assert_eq!(t["run_id"], "run-2");
    assert_eq!(t["message"], "matched 2 tests");
    assert_eq!(t["counts"], json!({"passed": 1, "failed": 1, "errors": 0}));
    assert_eq!(t["exit_code"], 3);
    let tests = t["tests"].as_array().unwrap();
    assert_eq!(tests[0], json!({"name": "settles high", "status": "pass"}));
    let f = &tests[1];
    assert_eq!(f["name"], "too fast");
    assert_eq!(f["status"], "fail");
    assert_eq!(f["check"], "v(/out) min");
    assert_eq!(f["probe"], "v(/out)");
    assert_eq!(f["limit"], 4.0);
    assert_eq!(f["unit"], "V");
    assert_eq!(f["time"], 0.001);
    // 5 (1 - e^-1) = 3.1606 V.
    assert!((f["measured"].as_f64().unwrap() - 3.16).abs() < 0.01, "{f}");

    // C14: the KiCad project is unchanged, nothing new in its folder.
    assert_eq!(files(&folder), before);
    // The run folders are private and inside the run root, not in the project.
    let runs: Vec<_> = std::fs::read_dir(d.join("runs")).unwrap().collect();
    assert_eq!(runs.len(), 2);
    for r in &runs {
        let p = r.as_ref().unwrap().path();
        assert!(
            p.join("rc.cir").is_file() && p.join("result.csv").is_file()
                || p.join("rc.cir").is_file()
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
    }
    // The folders go with the server.
    drop(s);
    let end = Instant::now() + Duration::from_secs(5);
    while std::fs::read_dir(d.join("runs")).unwrap().count() > 0 {
        assert!(Instant::now() < end, "run folders stay after the server");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// C2: a floating node is a normal result `failed` with LoHuWiKa's text and exit code.
#[test]
fn c2_floating_node_is_a_failed_run() {
    let (_d, pro, s) = rc_session("sim-c2", &floating);
    let before = files(pro.parent().unwrap());
    let a = s.call("sim_run", json!({}));
    assert!(a.get("error").is_none(), "not a protocol error: {a}");
    let r = &a["result"]["structuredContent"];
    assert_eq!(r["status"], "failed", "{r}");
    assert_eq!(r["stage"], "run");
    assert_eq!(r["exit_code"], 1);
    assert_eq!(r["code"], "E1012");
    let err = r["error"].as_str().unwrap();
    assert!(
        err.starts_with("rc.cir:") && err.contains("have no DC path to ground (floating)"),
        "{err}"
    );
    assert!(
        !err.contains("\"event\""),
        "progress lines are not part of the text: {err}"
    );
    let e = s.err(
        "sim_read_waveform",
        json!({"run_id": "run-1", "signal": "v(/out)"}),
    );
    assert_eq!(
        e,
        (
            -32602,
            "run 'run-1' has no waveform: it failed".into(),
            "invalid_params".into()
        )
    );
    assert_eq!(files(pro.parent().unwrap()), before);
}

/// C2: an import error is a failed run too, with the import's text and exit code.
#[test]
fn c2_import_error_is_a_failed_run() {
    let (_d, pro, s) = rc_session("sim-c2-import", &|t: String| {
        t.replacen("(kicad_sch", "(kicad_schx", 1)
    });
    let r = s.ok("sim_run", json!({}));
    assert_eq!(r["status"], "failed", "{r}");
    assert_eq!(r["stage"], "import");
    assert_eq!(r["exit_code"], 1);
    let err = r["error"].as_str().unwrap();
    assert!(err.contains("error E14"), "{err}");
    let r = s.ok("sim_run_tests", json!({}));
    assert_eq!(
        (&r["status"], &r["stage"]),
        (&"failed".into(), &"import".into())
    );
    assert!(pro.is_file());
}

/// C4, C5: unknown signal, too many points, run ids.
#[test]
fn c4_c5_waveform_errors() {
    let (_d, _pro, s) = rc_session("sim-c4", &unchanged);
    assert_eq!(s.ok("sim_run", json!({}))["status"], "finished");
    let bad = |args: Value| s.err("sim_read_waveform", args);
    let ip = |m: &str| (-32602, m.to_owned(), "invalid_params".to_owned());
    assert_eq!(
        bad(json!({"run_id": "run-1", "signal": "v(nope)"})),
        ip("signal 'v(nope)' not found; signals: v(/out), v(/in), i(v1)")
    );
    assert_eq!(
        bad(json!({"run_id": "run-1", "signal": "time"})),
        ip("signal 'time' not found; signals: v(/out), v(/in), i(v1)")
    );
    assert_eq!(
        bad(json!({"run_id": "run-1", "signal": "v(/out)", "max_points": 50000})),
        ip("max_points must be at most 20000")
    );
    assert_eq!(
        bad(json!({"run_id": "run-1", "signal": "v(/out)", "max_points": 1})),
        ip("max_points must be at least 2")
    );
    assert_eq!(
        bad(json!({"run_id": "run-1", "signal": "v(/out)", "max_points": -5})),
        ip("max_points must be at least 2")
    );
    assert_eq!(
        bad(json!({"run_id": "run-1", "signal": "v(/out)", "max_points": 2.5})),
        ip("argument 'max_points' must be an integer")
    );
    assert_eq!(
        bad(json!({"run_id": "run-9", "signal": "v(/out)"})),
        ip("unknown run id 'run-9'")
    );
    assert_eq!(
        bad(json!({"run_id": "run-1"})),
        ip("missing argument 'signal'")
    );
    // Exactly 20000 is allowed.
    let w = s.ok(
        "sim_read_waveform",
        json!({"run_id": "run-1", "signal": "v(/out)", "max_points": 20000}),
    );
    assert_eq!(w["returned_points"], w["total_points"]);
    // Two points: first and last.
    let w = s.ok(
        "sim_read_waveform",
        json!({"run_id": "run-1", "signal": "v(/out)", "max_points": 2}),
    );
    assert_eq!(w["points"][0][0], 0.0);
    assert_eq!(w["points"][1][0], 0.005);
}

/// C7: a filter that matches nothing: empty list, `matched 0 tests`, no error.
#[test]
fn c7_filter_matching_nothing() {
    let (_d, _pro, s) = rc_session("sim-c7", &unchanged);
    let t = s.ok("sim_run_tests", json!({"filter": "no such test"}));
    assert_eq!(t["status"], "finished", "{t}");
    assert_eq!(t["tests"], json!([]));
    assert_eq!(t["message"], "matched 0 tests");
    assert_eq!(t["exit_code"], 0);
    // A filter that matches one test, not case sensitive.
    let t = s.ok("sim_run_tests", json!({"filter": "HIGH"}));
    assert_eq!(t["message"], "matched 1 tests");
    assert_eq!(
        t["tests"],
        json!([{"name": "settles high", "status": "pass"}])
    );
    let e = s.err("sim_run_tests", json!({"filter": 3}));
    assert_eq!(
        e,
        (
            -32602,
            "argument 'filter' must be a string".into(),
            "invalid_params".into()
        )
    );
}

/// C8, C10: a long run answers `running` at once, shows percent, and stops on `sim_stop`.
/// C9: `sim_stop` on an ended run.
#[test]
fn c8_c9_c10_long_run_running_percent_and_stop() {
    let (_d, _pro, s) = rc_session("sim-c8", &long_run);
    let t0 = Instant::now();
    let r = s.ok("sim_run", json!({"analysis": "tran"}));
    assert_eq!(r["status"], "running", "{r}");
    // The first estimate comes after about 1 s of the run.
    assert!(t0.elapsed() < Duration::from_secs(20), "{:?}", t0.elapsed());
    let id = r["run_id"].as_str().unwrap().to_owned();
    // C10: sim_status shows percent.
    let end = Instant::now() + Duration::from_secs(20);
    let pct = loop {
        let st = s.ok("sim_status", json!({"run_id": id}));
        assert_eq!(st["status"], "running", "{st}");
        if let Some(p) = st["percent"].as_f64().filter(|p| *p > 0.0) {
            break p;
        }
        assert!(Instant::now() < end, "no percent: {st}");
        std::thread::sleep(Duration::from_millis(200));
    };
    assert!(pct < 100.0, "{pct}");
    let e = s.err(
        "sim_read_waveform",
        json!({"run_id": id, "signal": "v(/out)"}),
    );
    assert_eq!(e.1, format!("run '{id}' is still running"));
    // C8: stopped within 5 s.
    let t1 = Instant::now();
    let st = s.ok("sim_stop", json!({"run_id": id}));
    assert!(t1.elapsed() < Duration::from_secs(5));
    assert_eq!(st["status"], "stopped");
    assert_eq!(
        s.ok("sim_status", json!({"run_id": id}))["status"],
        "stopped"
    );
    // C9: the run has ended.
    assert_eq!(
        s.err("sim_stop", json!({"run_id": id})),
        (
            -32602,
            format!("run '{id}' is not running"),
            "invalid_params".into()
        )
    );
    assert_eq!(
        s.err(
            "sim_read_waveform",
            json!({"run_id": id, "signal": "v(/out)"})
        )
        .1,
        format!("run '{id}' has no waveform: it stopped")
    );
}

/// R5 with a short wait: a run that outlasts it answers `running`, then `finished`.
#[test]
fn r5_run_longer_than_the_wait_is_polled() {
    let d = temp_dir("sim-r5");
    let pro = project(&d, &|s: String| {
        // 0.3 to 0.6 s, far above the wait.
        s.replace(".tran 10u 5m", ".tran 1u 0.5 0 1u")
    });
    let s = Session::new(
        &d,
        "simulate",
        &real_lohuwika(),
        Some(pro),
        Duration::from_millis(20),
    );
    let r = s.ok("sim_run", json!({}));
    assert_eq!(r["status"], "running", "{r}");
    let end = Instant::now() + Duration::from_secs(60);
    let st = loop {
        let st = s.ok("sim_status", json!({"run_id": "run-1"}));
        if st["status"] != "running" {
            break st;
        }
        assert!(Instant::now() < end, "{st}");
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(st["status"], "finished", "{st}");
    assert_eq!(st["summary"]["x_end"], 0.5);
}

/// C11: unknown run ids.
#[test]
fn c11_unknown_run_id() {
    let (_d, _pro, s) = rc_session("sim-c11", &unchanged);
    for (tool, id) in [
        ("sim_status", "run-1"),
        ("sim_stop", "run-1"),
        ("sim_status", "x"),
    ] {
        assert_eq!(
            s.err(tool, json!({"run_id": id})),
            (
                -32602,
                format!("unknown run id '{id}'"),
                "invalid_params".into()
            )
        );
    }
    assert_eq!(
        s.err("sim_status", json!({})),
        (
            -32602,
            "missing argument 'run_id'".into(),
            "invalid_params".into()
        )
    );
}

/// Analysis argument: must be one LoHuWiKa knows and the one of the netlist.
#[test]
fn r1_analysis_must_be_in_the_netlist() {
    let (_d, _pro, s) = rc_session("sim-r1", &unchanged);
    assert_eq!(
        s.err("sim_run", json!({"analysis": "ac"})),
        (
            -32602,
            "analysis 'ac' is not in the netlist of the project; it has .tran".into(),
            "invalid_params".into()
        )
    );
    assert_eq!(
        s.err("sim_run", json!({"analysis": "fourier"})),
        (
            -32602,
            "analysis must be one of tran, ac, dc, op, noise, pz, hb".into(),
            "invalid_params".into()
        )
    );
    // The refused calls leave no run.
    assert_eq!(
        s.err("sim_status", json!({"run_id": "run-1"})).1,
        "unknown run id 'run-1'"
    );
    assert_eq!(
        s.ok("sim_run", json!({"analysis": "TRAN"}))["status"],
        "finished"
    );
}

/// No open project: `no open document`, nothing started.
#[test]
fn r1_no_open_document() {
    let d = temp_dir("sim-nodoc");
    let calls = d.join("calls.txt");
    let stub = logging_stub(&d, &version_json("0.1.0", "0.1"), &calls);
    let s = Session::new(&d, "simulate", &stub, None, sim::WAIT);
    for tool in ["sim_run", "sim_run_tests"] {
        assert_eq!(
            s.err(tool, json!({})),
            (-32008, "no open document".into(), "no_document".into())
        );
    }
    assert_eq!(std::fs::read_dir(d.join("runs")).unwrap().count(), 0);
    let log = std::fs::read_to_string(&calls).unwrap_or_default();
    assert!(log.lines().all(|l| l == "--version --json"), "{log}");
}

/// `lohuwika` stub that writes its arguments to `log` and prints `json`.
#[cfg(unix)]
fn logging_stub(dir: &Path, json: &str, log: &Path) -> PathBuf {
    let p = dir.join("lohuwika");
    // Written by a child process (as TC-022-2): no write descriptor for a fork of another test.
    common::write_script(
        &p,
        &format!(
            "#!/bin/sh\necho \"$@\" >> '{}'\necho '{json}'\n",
            log.display()
        ),
    );
    p
}

#[cfg(windows)]
fn logging_stub(dir: &Path, json: &str, log: &Path) -> PathBuf {
    let p = dir.join("lohuwika.cmd");
    std::fs::write(
        &p,
        format!("@echo %*>>\"{}\"\r\n@echo {json}\r\n", log.display()),
    )
    .unwrap();
    p
}

/// C12, C13: a compatible LoHuWiKa runs; an incompatible one (api 9.0) starts no process.
#[test]
fn c13_incompatible_lohuwika_starts_no_process() {
    let d = temp_dir("sim-c13");
    let pro = project(&d, &unchanged);
    let calls = d.join("calls.txt");
    let stub = logging_stub(&d, &version_json("9.0.0", "9.0"), &calls);
    let s = Session::new(&d, "read,simulate", &stub, Some(pro), sim::WAIT);
    let text = format!(
        "component incompatible: incompatible versions: lohuwika-mcp {} needs LoHuWiKa api \
         0.1, found api 9.0 (LoHuWiKa 9.0.0). Update LoHuWiKa or lohuwika-mcp.",
        env!("CARGO_PKG_VERSION")
    );
    for tool in ["sim_run", "sim_run_tests"] {
        assert_eq!(
            s.err(tool, json!({})),
            (-32003, text.clone(), "component_incompatible".into())
        );
    }
    let log = std::fs::read_to_string(&calls).unwrap();
    assert!(!log.is_empty());
    assert!(log.lines().all(|l| l == "--version --json"), "{log}");
    assert_eq!(std::fs::read_dir(d.join("runs")).unwrap().count(), 0);
    // A missing LoHuWiKa: its problem, also no run.
    let missing = d.join("no-lohuwika");
    let s = Session::new(
        &d,
        "simulate",
        &missing,
        Some(d.join("rc/rc.kicad_pro")),
        sim::WAIT,
    );
    assert_eq!(
        s.err("sim_run", json!({})),
        (
            -32002,
            format!("LoHuWiKa not found at {} (LOHUWIKA_BIN)", missing.display()),
            "component_unavailable".into()
        )
    );
}

/// A `lohuwika` that is gone after the import: the error, and no run stays `running`.
#[cfg(unix)]
#[test]
fn a_run_that_cannot_start_is_not_kept() {
    let d = temp_dir("sim-gone");
    let stub = d.join("lohuwika");
    common::write_script(
        &stub,
        &format!(
            "#!/bin/sh\nif [ \"$1\" = import ]; then echo '.tran 1u 1m' > \"$5\"; rm \"$0\"; else echo '{}'; fi\n",
            version_json("0.1.0", "0.1")
        ),
    );
    let pro = project(&d, &unchanged);
    let s = Session::new(&d, "simulate", &stub, Some(pro), sim::WAIT);
    let (code, text, name) = s.err("sim_run", json!({}));
    assert_eq!((code, name.as_str()), (-32007, "lohuwika_error"));
    assert!(text.starts_with("cannot start LoHuWiKa"), "{text}");
    assert_eq!(
        s.err("sim_status", json!({"run_id": "run-1"})).1,
        "unknown run id 'run-1'"
    );
    assert_eq!(std::fs::read_dir(d.join("runs")).unwrap().count(), 0);
}

/// C15: a session without `simulate` may not use the simulation tools.
#[test]
fn c15_read_session_is_refused() {
    let d = temp_dir("sim-c15");
    let calls = d.join("calls.txt");
    let stub = logging_stub(&d, &version_json("0.1.0", "0.1"), &calls);
    let s = Session::new(&d, "read", &stub, Some(project(&d, &unchanged)), sim::WAIT);
    for tool in [
        "sim_run",
        "sim_run_tests",
        "sim_status",
        "sim_read_waveform",
        "sim_stop",
    ] {
        assert_eq!(
            s.err(tool, json!({})),
            (
                -32001,
                format!("permission denied: tool {tool} needs level simulate, session has read"),
                "permission_denied".into()
            )
        );
    }
    assert!(!calls.exists(), "no LoHuWiKa started");
}

/// Old runs are dropped above the limit, with their files; running ones stay.
#[test]
fn old_runs_are_dropped() {
    let d = temp_dir("sim-keep");
    let calls = d.join("calls.txt");
    // A stub whose import fails at once: every run ends as failed.
    let stub = logging_stub(&d, &version_json("0.1.0", "0.1"), &calls);
    let s = Session::new(
        &d,
        "simulate",
        &stub,
        Some(project(&d, &unchanged)),
        sim::WAIT,
    );
    for _ in 0..(sim::KEEP_RUNS + 3) {
        assert_eq!(s.ok("sim_run", json!({}))["status"], "failed");
    }
    assert_eq!(
        std::fs::read_dir(d.join("runs")).unwrap().count(),
        sim::KEEP_RUNS
    );
    assert_eq!(
        s.err("sim_status", json!({"run_id": "run-3"})).1,
        "unknown run id 'run-3'"
    );
    assert_eq!(
        s.ok("sim_status", json!({"run_id": "run-4"}))["status"],
        "failed"
    );
}

/// About 2.1 s (median of 3, release): two long runs, each waits for the first estimate.
#[cfg(target_os = "linux")]
mod speed_medium {
    use super::*;

    /// C8: no `lohuwika` process stays after `sim_stop` (Linux: /proc).
    #[test]
    fn c8_no_process_left_after_stop() {
        let (_d, _pro, s) = rc_session("sim-c8-proc", &long_run);
        let r = s.ok("sim_run", json!({}));
        let id = r["run_id"].as_str().unwrap().to_owned();
        let dir = r_dir(&_d);
        let alive = || lohuwika_processes_in(&dir);
        assert_eq!(alive(), 1, "one lohuwika run in {}", dir.display());
        s.ok("sim_stop", json!({"run_id": id}));
        let end = Instant::now() + Duration::from_secs(5);
        while alive() > 0 {
            assert!(Instant::now() < end, "lohuwika still running");
            std::thread::sleep(Duration::from_millis(50));
        }
        // Dropping the server kills runs too.
        let r = s.ok("sim_run", json!({}));
        assert_eq!(r["status"], "running");
        assert_eq!(alive(), 1);
        drop(s);
        let end = Instant::now() + Duration::from_secs(5);
        while alive() > 0 {
            assert!(
                Instant::now() < end,
                "lohuwika still running after the server"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    fn r_dir(d: &Path) -> PathBuf {
        d.join("runs")
    }

    /// Processes whose working folder is below `root`.
    fn lohuwika_processes_in(root: &Path) -> usize {
        let root = std::fs::canonicalize(root).unwrap();
        std::fs::read_dir("/proc")
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().parse::<u32>().is_ok())
            .filter(|e| {
                std::fs::read_link(e.path().join("cwd")).is_ok_and(|c| c.starts_with(&root))
                    && std::fs::read_to_string(e.path().join("stat"))
                        .is_ok_and(|s| !s.contains(") Z "))
            })
            .count()
    }
}
