// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Simulation tools (LoHuWiKa#025): run LoHuWiKa on the open KiCad project and its project
//! tests, read results. LoHuWiKa runs as its own process (`lohuwika`), never linked in.
//!
//! - `sim_run`: `lohuwika import kicad` of the open project into a private temporary folder,
//!   then `lohuwika run --progress=json -o result.csv` there.
//! - `sim_run_tests`: the same import, then `lohuwika test <project> --netlist <netlist>
//!   --json`.
//! - `sim_status`, `sim_read_waveform`, `sim_stop` on the run id.
//!
//! KiCad files are only read (by the import). A run that takes longer than
//! [`WAIT`] answers `running` at once; the client polls `sim_status`. Spec: `docs/api/mcp.md`.

use crate::error::McpError;
use crate::server::Context;
use crate::tools::{Component, Kind, Level, Param, Tool};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, Weak};
use std::time::{Duration, Instant};

/// Longest wait of `sim_run` and `sim_run_tests` before they answer `running`.
pub const WAIT: Duration = Duration::from_secs(60);
/// Time limit of `lohuwika import kicad`.
pub const IMPORT_TIMEOUT: Duration = Duration::from_secs(60);
/// Default and largest `max_points` of `sim_read_waveform`.
pub const DEFAULT_POINTS: u64 = 2000;
/// Largest `max_points`.
pub const MAX_POINTS: u64 = 20000;
/// Runs kept; the oldest ended run and its files go when a new run starts.
pub const KEEP_RUNS: usize = 16;
/// Signals named in the error text of an unknown signal.
const SHOWN_SIGNALS: usize = 20;
/// Most bytes of the messages of LoHuWiKa kept per run (standard error without progress lines).
const MAX_TEXT: usize = 256 * 1024;
/// Most bytes of the test report read.
const MAX_REPORT: u64 = 64 * 1024 * 1024;
/// Analyses of `lohuwika run`, as directives of the netlist.
pub const ANALYSES: [&str; 6] = ["tran", "ac", "dc", "op", "noise", "pz"];
/// Text when no project is open.
pub const NO_DOCUMENT: &str = "no open document";

/// How the tools find the open project: path of its `.kicad_pro` (or root `.kicad_sch`).
pub type ProjectFn = Arc<dyn Fn(&Context) -> Result<PathBuf, McpError> + Send + Sync>;

/// Settings of the simulation tools.
#[derive(Clone)]
pub struct SimConfig {
    /// Folder for the private run folders.
    pub temp_root: PathBuf,
    /// Longest wait before `running`; [`WAIT`] by default.
    pub wait: Duration,
    /// The open project; by default asked from KiCad.
    pub project: ProjectFn,
}

impl SimConfig {
    /// Temporary folder of the environment, [`WAIT`], project from KiCad.
    #[must_use]
    pub fn from_env() -> Self {
        Self {
            temp_root: std::env::temp_dir(),
            wait: WAIT,
            project: Arc::new(kicad_project),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Open project from KiCad.

/// The open project of KiCad: `<dir>/<name>.kicad_pro`, else `<dir>/<name>.kicad_sch`.
///
/// # Errors
/// The KiCad problem, or `no open document`.
pub fn kicad_project(ctx: &Context) -> Result<PathBuf, McpError> {
    ctx.require(Component::Kicad)?;
    let (dir, name) = open_project(&ctx.kicad)?.ok_or_else(no_document)?;
    // Only a plain name: KiCad's text must not point outside the project folder.
    if name.is_empty() || Path::new(&name).file_name() != Some(name.as_ref()) {
        return Err(no_document());
    }
    let dir = PathBuf::from(dir);
    // An absolute folder: a relative one would be read against our own folder.
    if !dir.is_absolute() {
        return Err(no_document());
    }
    for ext in ["kicad_pro", "kicad_sch"] {
        let p = dir.join(format!("{name}.{ext}"));
        if p.is_file() {
            return Ok(p);
        }
    }
    Err(no_document())
}

/// -32008 `no_document` (LoHuWiKa#024): `no open document`.
#[must_use]
pub fn no_document() -> McpError {
    McpError {
        code: -32008,
        name: "no_document",
        message: NO_DOCUMENT.to_owned(),
    }
}

/// Folder and name of the open project: from the open board (`GetOpenDocuments`), else
/// `${KIPRJMOD}` and `${PROJECTNAME}`. `None`: no project open.
fn open_project(k: &crate::kicad::KicadClient) -> Result<Option<(String, String)>, McpError> {
    use crate::kicad::{KicadError, AS_UNHANDLED};
    use crate::proto::{self, Writer};
    let mut w = Writer::new();
    w.uint(1, 3); // DOCTYPE_PCB
    match k.request("kiapi.common.commands.GetOpenDocuments", &w.into_bytes()) {
        Ok(r) => {
            let bad = |e: proto::ProtoError| McpError::from(KicadError::from(e));
            for (n, v) in proto::fields(&r.value).map_err(bad)? {
                let (1, proto::Field::Bytes(raw)) = (n, v) else {
                    continue;
                };
                let f = proto::fields(raw).map_err(bad)?;
                if let Some(p) = proto::get_bytes(&f, 5).map_err(bad)? {
                    let p = proto::fields(p).map_err(bad)?;
                    let name = proto::get_string(&p, 1).map_err(bad)?;
                    let dir = proto::get_string(&p, 2).map_err(bad)?;
                    if !name.is_empty() && !dir.is_empty() {
                        return Ok(Some((dir, name)));
                    }
                }
            }
        }
        Err(KicadError::Status { code, .. }) if code == AS_UNHANDLED => {}
        Err(e) => return Err(e.into()),
    }
    // ExpandTextVariables { document { type: DOCTYPE_PROJECT }, text..., expand_env_vars }
    let mut doc = Writer::new();
    doc.uint(1, 6);
    let mut w = Writer::new();
    w.message(1, &doc);
    w.string(2, "${KIPRJMOD}");
    w.string(2, "${PROJECTNAME}");
    w.uint(3, 1);
    let Ok(r) = k.request("kiapi.common.commands.ExpandTextVariables", &w.into_bytes()) else {
        return Ok(None);
    };
    let t = proto::fields(&r.value)
        .ok()
        .and_then(|f| proto::get_strings(&f, 1).ok())
        .unwrap_or_default();
    Ok(match t.as_slice() {
        [dir, name] if !dir.is_empty() && !dir.contains("${") && !name.contains("${") => {
            Some((dir.clone(), name.clone()))
        }
        _ => None,
    })
}

// ---------------------------------------------------------------------------------------
// Runs.

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a run does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum What {
    Simulation,
    Tests,
}

/// State of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Status {
    Running,
    Finished,
    Failed,
    Stopped,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Running => "running",
            Status::Finished => "finished",
            Status::Failed => "failed",
            Status::Stopped => "stopped",
        }
    }
}

/// Private temporary folder, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(root: &Path) -> Result<Self, McpError> {
        let fail =
            |e: String| McpError::lohuwika_error(format!("cannot create a temporary folder: {e}"));
        let mut r = [0u8; 8];
        getrandom::fill(&mut r).map_err(|e| fail(e.to_string()))?;
        let hex: String = r.iter().map(|x| format!("{x:02x}")).collect();
        let root = if root.is_absolute() {
            root.to_owned()
        } else {
            std::env::current_dir()
                .map_err(|e| fail(e.to_string()))?
                .join(root)
        };
        let p = root.join(format!("lohuwika-mcp-sim-{}-{hex}", std::process::id()));
        // Windows: the user's temporary folder is private already.
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut b = std::fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            b.mode(0o700);
        }
        b.create(&p).map_err(|e| fail(e.to_string()))?;
        Ok(Self(p))
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Progress of `--progress=json`.
#[derive(Debug, Default, Clone)]
struct Progress {
    fraction: Option<f64>,
    /// `wall_s + eta_s` of the last line with an estimate.
    total_s: Option<f64>,
}

/// What a run wrote on standard error.
#[derive(Debug, Default, Clone)]
struct Output {
    /// Standard error without progress lines.
    text: String,
    /// Lines were left out of `text` ([`MAX_TEXT`]).
    cut: bool,
    /// Code of the `done` line of `--progress=json`, if it has one.
    code: Option<Value>,
}

struct State {
    status: Status,
    child: Option<Child>,
    progress: Progress,
    out: Output,
    exit_code: Option<i32>,
    ended: Option<Instant>,
    /// Answer fields of an ended run.
    result: Map<String, Value>,
}

/// One run.
struct Run {
    id: String,
    what: What,
    analysis: Option<String>,
    started: Instant,
    dir: TempDir,
    state: Mutex<State>,
    changed: Condvar,
}

impl Run {
    fn csv(&self) -> PathBuf {
        self.dir.0.join("result.csv")
    }

    /// Answer of `sim_status`.
    fn answer(&self) -> Value {
        let s = lock(&self.state);
        let mut out = Map::new();
        out.insert("run_id".into(), Value::from(self.id.as_str()));
        out.insert(
            "kind".into(),
            Value::from(match self.what {
                What::Simulation => "simulation",
                What::Tests => "tests",
            }),
        );
        if let Some(a) = &self.analysis {
            out.insert("analysis".into(), Value::from(a.as_str()));
        }
        out.insert("status".into(), Value::from(s.status.as_str()));
        let percent = match s.status {
            Status::Finished => Some(100.0),
            _ => s.progress.fraction.map(|f| (f * 1000.0).round() / 10.0),
        };
        out.insert("percent".into(), percent.map_or(Value::Null, Value::from));
        let end = s.ended.unwrap_or_else(Instant::now);
        let ms = end.duration_since(self.started).as_millis();
        out.insert(
            "elapsed_s".into(),
            Value::from(u64::try_from(ms).unwrap_or(u64::MAX) as f64 / 1000.0),
        );
        for (k, v) in &s.result {
            out.insert(k.clone(), v.clone());
        }
        Value::Object(out)
    }
}

/// Every run of this process, for [`stop_all`].
fn all_runs() -> &'static Mutex<Vec<Weak<Run>>> {
    static ALL: OnceLock<Mutex<Vec<Weak<Run>>>> = OnceLock::new();
    ALL.get_or_init(|| Mutex::new(Vec::new()))
}

/// Kill every running `lohuwika` of this process and remove the run folders. For the end of
/// the server (also Ctrl+C), so no simulation stays behind.
pub fn stop_all() {
    let runs: Vec<Arc<Run>> = lock(all_runs()).iter().filter_map(Weak::upgrade).collect();
    for r in runs {
        let mut s = lock(&r.state);
        if let Some(mut c) = s.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if s.status == Status::Running {
            s.status = Status::Stopped;
        }
        drop(s);
        let _ = std::fs::remove_dir_all(&r.dir.0);
    }
}

/// The runs of one server.
pub struct Runs {
    next: AtomicU64,
    map: Mutex<BTreeMap<u64, Arc<Run>>>,
}

impl Drop for Runs {
    fn drop(&mut self) {
        for r in lock(&self.map).values() {
            let mut s = lock(&r.state);
            if let Some(mut c) = s.child.take() {
                let _ = c.kill();
                let _ = c.wait();
            }
        }
    }
}

impl Runs {
    fn new() -> Self {
        Self {
            next: AtomicU64::new(1),
            map: Mutex::new(BTreeMap::new()),
        }
    }

    fn get(&self, id: &str) -> Result<Arc<Run>, McpError> {
        let unknown = || McpError::invalid_params(format!("unknown run id '{id}'"));
        let n: u64 = id
            .strip_prefix("run-")
            .and_then(|n| n.parse().ok())
            .ok_or_else(unknown)?;
        lock(&self.map).get(&n).cloned().ok_or_else(unknown)
    }

    /// New run with its folder; drops the oldest ended runs above [`KEEP_RUNS`].
    fn add(&self, what: What, analysis: Option<String>, dir: TempDir) -> Arc<Run> {
        let n = self.next.fetch_add(1, Ordering::Relaxed);
        let run = Arc::new(Run {
            id: format!("run-{n}"),
            what,
            analysis,
            started: Instant::now(),
            dir,
            state: Mutex::new(State {
                status: Status::Running,
                child: None,
                progress: Progress::default(),
                out: Output::default(),
                exit_code: None,
                ended: None,
                result: Map::new(),
            }),
            changed: Condvar::new(),
        });
        let mut map = lock(&self.map);
        map.insert(n, Arc::clone(&run));
        while map.len() > KEEP_RUNS {
            let old = map
                .iter()
                .find(|(_, r)| lock(&r.state).status != Status::Running)
                .map(|(k, _)| *k);
            match old {
                Some(k) => {
                    map.remove(&k);
                }
                None => break,
            }
        }
        drop(map);
        let mut all = lock(all_runs());
        all.retain(|w| w.strong_count() > 0);
        all.push(Arc::downgrade(&run));
        run
    }
}

// ---------------------------------------------------------------------------------------
// Processes.

/// The first `cap` bytes of `r`; the rest is read and dropped, so the writer never blocks.
fn read_capped<R: Read>(mut r: R, cap: u64) -> Vec<u8> {
    let mut buf = Vec::new();
    let _ = (&mut r).take(cap).read_to_end(&mut buf);
    let _ = std::io::copy(&mut r, &mut std::io::sink());
    buf
}

/// Run `lohuwika import kicad <project> -o <name>.cir` in `dir`. `Ok(Err(..))`: the import
/// failed (exit code and text of LoHuWiKa).
fn import(
    bin: &Path,
    project: &Path,
    dir: &Path,
) -> Result<Result<String, (i32, String)>, McpError> {
    let stem = project.file_stem().map_or_else(
        || "project".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );
    let netlist = format!("{stem}.cir");
    let mut child = Command::new(bin)
        .args(["import", "kicad"])
        .arg(project)
        .args(["-o", &netlist])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            McpError::lohuwika_error(format!("cannot start LoHuWiKa {}: {e}", bin.display()))
        })?;
    let (tx, rx) = std::sync::mpsc::channel();
    if let Some(err) = child.stderr.take() {
        std::thread::spawn(move || {
            let _ = tx.send(read_capped(err, MAX_TEXT as u64));
        });
    }
    let end = Instant::now() + IMPORT_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(McpError::lohuwika_error(format!(
                    "LoHuWiKa import did not finish within {} s",
                    IMPORT_TIMEOUT.as_secs()
                )));
            }
            Err(e) => {
                return Err(McpError::lohuwika_error(format!(
                    "cannot run LoHuWiKa: {e}"
                )))
            }
        }
    };
    let text = rx
        .recv_timeout(Duration::from_secs(5))
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default();
    if status.success() && dir.join(&netlist).is_file() {
        Ok(Ok(netlist))
    } else {
        Ok(Err((status.code().unwrap_or(-1), text)))
    }
}

/// Analysis directives of the netlist (`tran`, `ac`, ...), in file order.
fn analyses_of(netlist: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(netlist).unwrap_or_default();
    let mut out: Vec<String> = Vec::new();
    for l in text.lines() {
        let first = l
            .split_whitespace()
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if let Some(a) = first.strip_prefix('.') {
            if ANALYSES.contains(&a) && !out.iter().any(|x| x == a) {
                out.push(a.to_owned());
            }
        }
    }
    out
}

/// Start `cmd` for `run`: stderr reader (progress lines), stdout reader (tests), monitor.
fn start(run: &Arc<Run>, mut cmd: Command) -> Result<(), McpError> {
    let tests = run.what == What::Tests;
    cmd.current_dir(&run.dir.0)
        .stdin(Stdio::null())
        .stdout(if tests { Stdio::piped() } else { Stdio::null() })
        .stderr(Stdio::piped());
    let mut child = cmd
        .spawn()
        .map_err(|e| McpError::lohuwika_error(format!("cannot start LoHuWiKa: {e}")))?;
    let err = child.stderr.take();
    let out = child.stdout.take();
    lock(&run.state).child = Some(child);

    let (err_tx, err_rx) = std::sync::mpsc::channel::<()>();
    if let Some(err) = err {
        let r = Arc::clone(run);
        std::thread::spawn(move || {
            let mut reader = BufReader::new(err);
            let mut line = Vec::new();
            loop {
                line.clear();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                let text = String::from_utf8_lossy(&line);
                on_stderr_line(&r, &text);
            }
            let _ = err_tx.send(());
        });
    }
    let (out_tx, out_rx) = std::sync::mpsc::channel::<Vec<u8>>();
    if let Some(out) = out {
        std::thread::spawn(move || {
            let _ = out_tx.send(read_capped(out, MAX_REPORT));
        });
    } else {
        let _ = out_tx.send(Vec::new());
    }
    let r = Arc::clone(run);
    std::thread::spawn(move || monitor(&r, &err_rx, &out_rx));
    Ok(())
}

fn on_stderr_line(r: &Run, text: &str) {
    let mut s = lock(&r.state);
    let trimmed = text.trim_end_matches(['\r', '\n']);
    if let Ok(v) = serde_json::from_str::<Value>(trimmed) {
        if v.get("event").is_some() && v.is_object() {
            if let Some(f) = v.get("fraction").and_then(Value::as_f64) {
                s.progress.fraction = Some(f.clamp(0.0, 1.0));
            }
            if let (Some(w), Some(e)) = (
                v.get("wall_s").and_then(Value::as_f64),
                v.get("eta_s").and_then(Value::as_f64),
            ) {
                s.progress.total_s = Some(w + e);
            }
            if v.get("event").and_then(Value::as_str) == Some("done") {
                s.out.code = v.get("code").filter(|c| c.is_string()).cloned();
            }
            drop(s);
            r.changed.notify_all();
            return;
        }
    }
    if s.out.text.len() + trimmed.len() < MAX_TEXT {
        s.out.text.push_str(trimmed);
        s.out.text.push('\n');
    } else {
        s.out.cut = true;
    }
}

fn monitor(
    r: &Arc<Run>,
    err_rx: &std::sync::mpsc::Receiver<()>,
    out_rx: &std::sync::mpsc::Receiver<Vec<u8>>,
) {
    let code = loop {
        {
            let mut s = lock(&r.state);
            let Some(c) = s.child.as_mut() else {
                // Stopped by sim_stop or stop_all.
                return;
            };
            match c.try_wait() {
                Ok(Some(st)) => {
                    s.child = None;
                    break st.code();
                }
                Ok(None) => {}
                Err(_) => {
                    s.child = None;
                    break None;
                }
            }
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    // The readers end with the pipes; a pipe kept open elsewhere must not block us.
    let _ = err_rx.recv_timeout(Duration::from_secs(5));
    let stdout = out_rx
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_default();
    let out = {
        let s = lock(&r.state);
        if s.status != Status::Running {
            return;
        }
        s.out.clone()
    };
    // Without the lock: a large result table takes a while to count.
    let (status, fields) = match r.what {
        What::Simulation => sim_result(r, &out, code),
        What::Tests => tests_result(&out, code, &stdout),
    };
    let mut s = lock(&r.state);
    if s.status != Status::Running {
        return;
    }
    s.exit_code = code;
    s.status = status;
    s.result = fields;
    s.ended = Some(Instant::now());
    drop(s);
    r.changed.notify_all();
}

fn code_value(code: Option<i32>) -> Value {
    code.map_or(Value::Null, Value::from)
}

/// Fields of a failed run: exit code and the text of LoHuWiKa unchanged.
fn failed(stage: &str, code: Option<i32>, text: &str) -> (Status, Map<String, Value>) {
    let mut m = Map::new();
    m.insert("stage".into(), Value::from(stage));
    m.insert("exit_code".into(), code_value(code));
    m.insert("error".into(), Value::from(text.trim_end()));
    (Status::Failed, m)
}

fn sim_result(r: &Run, s: &Output, code: Option<i32>) -> (Status, Map<String, Value>) {
    // 0: done; 3: done, a .check failed or a limit was exceeded.
    if !matches!(code, Some(0 | 3)) {
        let mut f = failed("run", code, &s.text);
        if let Some(c) = &s.code {
            f.1.insert("code".into(), c.clone());
        }
        return f;
    }
    let mut m = Map::new();
    m.insert("exit_code".into(), code_value(code));
    m.insert("checks_failed".into(), Value::from(code == Some(3)));
    messages(&mut m, s);
    let summary = match csv_summary(&r.csv()) {
        Ok(v) => v,
        Err(e) => json!({"points": 0, "signals": [], "note": e}),
    };
    m.insert("summary".into(), summary);
    (Status::Finished, m)
}

/// `messages`, and `truncated` with the reason when lines were left out (trace.md rule 3).
fn messages(m: &mut Map<String, Value>, s: &Output) {
    m.insert("messages".into(), Value::from(s.text.trim_end()));
    if s.cut {
        m.insert("truncated".into(), Value::from(true));
        m.insert(
            "rest".into(),
            Value::from(format!(
                "messages of LoHuWiKa above {} KiB are left out; run lohuwika by hand for all",
                MAX_TEXT / 1024
            )),
        );
    }
}

fn tests_result(s: &Output, code: Option<i32>, stdout: &[u8]) -> (Status, Map<String, Value>) {
    let report: Option<Value> = serde_json::from_slice(stdout).ok();
    let Some(list) = report
        .as_ref()
        .and_then(|v| v.get("tests"))
        .and_then(Value::as_array)
    else {
        return failed("test", code, &s.text);
    };
    let mut counts = [0u64; 3];
    let tests: Vec<Value> = list
        .iter()
        .map(|t| {
            let status = t.get("status").and_then(Value::as_str).unwrap_or("");
            match status {
                "pass" => counts[0] += 1,
                "fail" => counts[1] += 1,
                _ => counts[2] += 1,
            }
            let mut e = Map::new();
            e.insert("name".into(), t.get("name").cloned().unwrap_or(Value::Null));
            e.insert("status".into(), Value::from(status));
            if let Some(f) = t.get("failure").filter(|f| f.is_object()) {
                e.insert(
                    "check".into(),
                    f.get("check").cloned().unwrap_or(Value::Null),
                );
                e.insert(
                    "probe".into(),
                    f.get("probe").cloned().unwrap_or(Value::Null),
                );
                e.insert(
                    "measured".into(),
                    f.get("value").cloned().unwrap_or(Value::Null),
                );
                e.insert(
                    "limit".into(),
                    f.get("limit").cloned().unwrap_or(Value::Null),
                );
                e.insert("unit".into(), f.get("unit").cloned().unwrap_or(Value::Null));
                e.insert("time".into(), f.get("time").cloned().unwrap_or(Value::Null));
            }
            if let Some(msg) = t.get("message") {
                e.insert("message".into(), msg.clone());
            }
            Value::Object(e)
        })
        .collect();
    let mut m = Map::new();
    m.insert("exit_code".into(), code_value(code));
    m.insert(
        "message".into(),
        Value::from(format!("matched {} tests", tests.len())),
    );
    m.insert(
        "counts".into(),
        json!({"passed": counts[0], "failed": counts[1], "errors": counts[2]}),
    );
    m.insert("tests".into(), Value::Array(tests));
    messages(&mut m, s);
    (Status::Finished, m)
}

// ---------------------------------------------------------------------------------------
// CSV.

fn csv_header(line: &str) -> Vec<String> {
    line.trim_end_matches(['\r', '\n'])
        .split(',')
        .map(|c| c.trim().to_owned())
        .collect()
}

fn csv_value(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok()
}

/// Points, signals and range of the first column of a result CSV.
fn csv_summary(path: &Path) -> Result<Value, String> {
    let f = std::fs::File::open(path).map_err(|_| "no result table was written".to_owned())?;
    let mut lines = BufReader::new(f).lines();
    let head = match lines.next() {
        Some(Ok(h)) => csv_header(&h),
        _ => return Err("result table is empty".into()),
    };
    let mut points = 0u64;
    let mut first = None;
    let mut last = None;
    for l in lines {
        let Ok(l) = l else { break };
        if l.trim().is_empty() {
            continue;
        }
        let x = l.split(',').next().and_then(csv_value);
        if first.is_none() {
            first = x;
        }
        last = x;
        points += 1;
    }
    let x = head.first().cloned().unwrap_or_default();
    Ok(json!({
        "points": points,
        "x": x,
        "x_start": first,
        "x_end": last,
        "signals": head.iter().skip(1).collect::<Vec<_>>(),
    }))
}

/// Indices of `m` points out of `n`, evenly spaced, first and last kept.
#[must_use]
pub fn pick(n: u64, m: u64) -> Vec<u64> {
    if n <= m {
        return (0..n).collect();
    }
    if m == 1 {
        return vec![0];
    }
    (0..m)
        .map(|k| {
            // Exact in integers: round(k * (n - 1) / (m - 1)).
            let num = u128::from(k) * u128::from(n - 1);
            let den = u128::from(m - 1);
            u64::try_from((2 * num + den) / (2 * den)).unwrap_or(n - 1)
        })
        .collect()
}

fn read_waveform(path: &Path, signal: &str, max: u64) -> Result<Value, McpError> {
    let open = || {
        std::fs::File::open(path)
            .map(BufReader::new)
            .map_err(|_| McpError::invalid_params("the run wrote no result table"))
    };
    let mut lines = open()?.lines();
    let head = match lines.next() {
        Some(Ok(h)) => csv_header(&h),
        _ => return Err(McpError::invalid_params("the run wrote no result table")),
    };
    let signals = &head[1.min(head.len())..];
    let Some(col) = signals
        .iter()
        .position(|s| s.eq_ignore_ascii_case(signal))
        .map(|k| k + 1)
    else {
        let shown: Vec<&str> = signals
            .iter()
            .take(SHOWN_SIGNALS)
            .map(String::as_str)
            .collect();
        return Err(McpError::invalid_params(format!(
            "signal '{signal}' not found; signals: {}",
            shown.join(", ")
        )));
    };
    let n = lines
        .filter(|l| l.as_ref().is_ok_and(|l| !l.trim().is_empty()))
        .count() as u64;
    let want = pick(n, max);
    let mut points = Vec::with_capacity(want.len());
    let mut next = want.iter().peekable();
    let mut k = 0u64;
    for l in open()?.lines().skip(1) {
        let Ok(l) = l else { break };
        if l.trim().is_empty() {
            continue;
        }
        if next.peek() == Some(&&k) {
            while next.peek() == Some(&&k) {
                next.next();
            }
            let cells: Vec<&str> = l.split(',').collect();
            let x = cells.first().and_then(|c| csv_value(c));
            let y = cells.get(col).and_then(|c| csv_value(c));
            points.push(json!([x, y]));
        }
        k += 1;
        if next.peek().is_none() {
            break;
        }
    }
    let returned = points.len() as u64;
    let mut v = json!({
        "signal": head[col],
        "x": head[0],
        "total_points": n,
        "returned_points": returned,
        "points": points,
    });
    // Never cut silently (trace.md, rule for tools with large answers).
    if returned < n {
        v["truncated"] = Value::from(true);
        v["rest"] = Value::from(format!(
            "{returned} of {n} points, evenly picked; a larger max_points (at most \
             {MAX_POINTS}) gives more"
        ));
    }
    Ok(v)
}

// ---------------------------------------------------------------------------------------
// Tools.

/// Wait until the run ends, at most `limit`; earlier when its estimate passes `limit`.
fn wait(run: &Run, limit: Duration) {
    let end = run.started + limit;
    let mut s = lock(&run.state);
    loop {
        if s.status != Status::Running {
            return;
        }
        if s.progress.total_s.is_some_and(|t| t > limit.as_secs_f64()) {
            return;
        }
        let now = Instant::now();
        if now >= end {
            return;
        }
        let step = (end - now).min(Duration::from_millis(200));
        s = run
            .changed
            .wait_timeout(s, step)
            .map_or_else(|e| e.into_inner().0, |r| r.0);
    }
}

fn str_arg<'a>(args: &'a Map<String, Value>, k: &str) -> Option<&'a str> {
    args.get(k).and_then(Value::as_str)
}

fn new_run_dir(cfg: &SimConfig) -> Result<TempDir, McpError> {
    TempDir::new(&cfg.temp_root)
}

/// Run, netlist file name and project file; `Err`: the answer of a failed import.
type Prepared = Result<(Arc<Run>, String, PathBuf), Value>;

/// Import into a new run folder. `Err(answer)`: the import failed; the run is recorded.
fn prepare(
    cfg: &SimConfig,
    runs: &Runs,
    ctx: &Context,
    what: What,
    analysis: Option<String>,
) -> Result<Prepared, McpError> {
    let project = (cfg.project)(ctx)?;
    let bin = ctx.lohuwika_bin()?;
    let dir = new_run_dir(cfg)?;
    let imported = import(&bin, &project, &dir.0)?;
    let run = runs.add(what, analysis, dir);
    match imported {
        Ok(netlist) => Ok(Ok((run, netlist, project))),
        Err((code, text)) => {
            let (status, fields) = failed("import", Some(code), &text);
            {
                let mut s = lock(&run.state);
                s.status = status;
                s.result = fields;
                s.exit_code = Some(code);
                s.ended = Some(Instant::now());
            }
            Ok(Err(run.answer()))
        }
    }
}

fn sim_run(
    cfg: &SimConfig,
    runs: &Runs,
    ctx: &Context,
    args: &Map<String, Value>,
) -> Result<Value, McpError> {
    let analysis = str_arg(args, "analysis").map(str::to_ascii_lowercase);
    if let Some(a) = &analysis {
        if !ANALYSES.contains(&a.as_str()) {
            return Err(McpError::invalid_params(format!(
                "analysis must be one of {}",
                ANALYSES.join(", ")
            )));
        }
    }
    let (run, netlist, _) = match prepare(cfg, runs, ctx, What::Simulation, analysis.clone())? {
        Ok(p) => p,
        Err(answer) => return Ok(answer),
    };
    if let Some(a) = &analysis {
        let found = analyses_of(&run.dir.0.join(&netlist));
        if !found.iter().any(|x| x == a) {
            lock(&runs.map).retain(|_, r| r.id != run.id);
            let has = if found.is_empty() {
                "none".to_owned()
            } else {
                found
                    .iter()
                    .map(|x| format!(".{x}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            return Err(McpError::invalid_params(format!(
                "analysis '{a}' is not in the netlist of the project; it has {has}"
            )));
        }
    }
    let mut cmd = Command::new(ctx.lohuwika_bin()?);
    cmd.args(["run", "--progress=json", "-o", "result.csv", &netlist]);
    start(&run, cmd)?;
    wait(&run, cfg.wait);
    Ok(run.answer())
}

fn sim_run_tests(
    cfg: &SimConfig,
    runs: &Runs,
    ctx: &Context,
    args: &Map<String, Value>,
) -> Result<Value, McpError> {
    let filter = str_arg(args, "filter")
        .filter(|f| !f.is_empty())
        .map(str::to_owned);
    let (run, netlist, project) = match prepare(cfg, runs, ctx, What::Tests, None)? {
        Ok(p) => p,
        Err(answer) => return Ok(answer),
    };
    // The project file next to the KiCad project; else LoHuWiKa looks in the folder.
    let dir = project
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_owned);
    let stem = project
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let file = dir.join(format!("{stem}.lohuwika.toml"));
    let target = if file.is_file() { file } else { dir };
    let mut cmd = Command::new(ctx.lohuwika_bin()?);
    cmd.arg("test")
        .arg(&target)
        .arg("--netlist")
        .arg(run.dir.0.join(&netlist))
        .arg("--json");
    if let Some(f) = &filter {
        cmd.args(["--filter", f]);
    }
    start(&run, cmd)?;
    wait(&run, cfg.wait);
    Ok(run.answer())
}

fn sim_status(runs: &Runs, args: &Map<String, Value>) -> Result<Value, McpError> {
    let run = runs.get(str_arg(args, "run_id").unwrap_or(""))?;
    Ok(run.answer())
}

fn sim_stop(runs: &Runs, args: &Map<String, Value>) -> Result<Value, McpError> {
    let run = runs.get(str_arg(args, "run_id").unwrap_or(""))?;
    {
        let mut s = lock(&run.state);
        if s.status != Status::Running {
            return Err(McpError::invalid_params(format!(
                "run '{}' is not running",
                run.id
            )));
        }
        if let Some(mut c) = s.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        s.status = Status::Stopped;
        s.ended = Some(Instant::now());
    }
    run.changed.notify_all();
    Ok(run.answer())
}

fn sim_read_waveform(runs: &Runs, args: &Map<String, Value>) -> Result<Value, McpError> {
    let max = match args.get("max_points") {
        None => DEFAULT_POINTS,
        Some(v) => match v.as_u64() {
            Some(m) if m > MAX_POINTS => {
                return Err(McpError::invalid_params(format!(
                    "max_points must be at most {MAX_POINTS}"
                )))
            }
            Some(m) if m >= 2 => m,
            _ => return Err(McpError::invalid_params("max_points must be at least 2")),
        },
    };
    let run = runs.get(str_arg(args, "run_id").unwrap_or(""))?;
    let status = lock(&run.state).status;
    match (run.what, status) {
        (What::Simulation, Status::Finished) => {}
        (_, Status::Running) => {
            return Err(McpError::invalid_params(format!(
                "run '{}' is still running",
                run.id
            )))
        }
        (What::Tests, _) => {
            return Err(McpError::invalid_params(format!(
                "run '{}' is a test run; it has no waveform",
                run.id
            )))
        }
        (_, s) => {
            return Err(McpError::invalid_params(format!(
                "run '{}' has no waveform: it {}",
                run.id,
                s.as_str()
            )))
        }
    }
    let signal = str_arg(args, "signal").unwrap_or("");
    let mut v = read_waveform(&run.csv(), signal, max)?;
    v["run_id"] = Value::from(run.id.as_str());
    Ok(v)
}

fn run_id_param() -> Param {
    Param {
        name: "run_id",
        kind: Kind::Str,
        required: true,
        description: "Run id from sim_run or sim_run_tests, for example run-1.",
    }
}

/// The tools `sim_run`, `sim_status`, `sim_read_waveform`, `sim_stop`, `sim_run_tests`.
/// They share one run list.
#[must_use]
pub fn tools(cfg: &SimConfig) -> Vec<Tool> {
    let runs = Arc::new(Runs::new());
    let c1 = cfg.clone();
    let r1 = Arc::clone(&runs);
    let c2 = cfg.clone();
    let r2 = Arc::clone(&runs);
    let r3 = Arc::clone(&runs);
    let r4 = Arc::clone(&runs);
    let r5 = Arc::clone(&runs);
    vec![
        Tool {
            name: "sim_run",
            description: "Simulate the open KiCad project with LoHuWiKa: netlist by \
                          lohuwika import kicad (KiCad files are only read), then lohuwika \
                          run. Answers run_id, status (finished, failed, or running for a \
                          run of more than 60 s: poll sim_status) and a summary (points, \
                          signals). A simulation error is status failed with LoHuWiKa's \
                          text and exit code.",
            level: Level::Simulate,
            needs: &[Component::Lohuwika],
            params: vec![Param {
                name: "analysis",
                kind: Kind::Str,
                required: false,
                description: "Analysis the netlist must have: tran, ac, dc, op, noise or pz. \
                              Default: the analysis of the netlist.",
            }],
            handler: Arc::new(move |ctx, a| sim_run(&c1, &r1, ctx, a)),
        },
        Tool {
            name: "sim_run_tests",
            description: "Run the [[tests]] of the project file <project>.lohuwika.toml \
                          (lohuwika test --json) on the netlist of the open KiCad project. \
                          Per test name and status; a failed test also has the broken \
                          check, probe, measured value, limit, unit and time.",
            level: Level::Simulate,
            needs: &[Component::Lohuwika],
            params: vec![Param {
                name: "filter",
                kind: Kind::Str,
                required: false,
                description: "Only tests whose name contains this text (not case \
                              sensitive). Default: all tests.",
            }],
            handler: Arc::new(move |ctx, a| sim_run_tests(&c2, &r2, ctx, a)),
        },
        Tool {
            name: "sim_status",
            description: "State of a run: status, percent (when LoHuWiKa reports it), \
                          elapsed time, and the result once it ended.",
            level: Level::Simulate,
            needs: &[],
            params: vec![run_id_param()],
            handler: Arc::new(move |_, a| sim_status(&r3, a)),
        },
        Tool {
            name: "sim_read_waveform",
            description: "Values of one signal of a finished simulation as [x, value] \
                          pairs (x is time for tran), evenly picked, first and last kept.",
            level: Level::Simulate,
            needs: &[],
            params: vec![
                run_id_param(),
                Param {
                    name: "signal",
                    kind: Kind::Str,
                    required: true,
                    description: "Column of the result, for example v(/out) or i(v1); not \
                                  case sensitive.",
                },
                Param {
                    name: "max_points",
                    kind: Kind::Int,
                    required: false,
                    description: "Most points returned, 2 to 20000 (default 2000).",
                },
            ],
            handler: Arc::new(move |_, a| sim_read_waveform(&r4, a)),
        },
        Tool {
            name: "sim_stop",
            description: "Stop a running simulation or test run; its process ends.",
            level: Level::Simulate,
            needs: &[],
            params: vec![run_id_param()],
            handler: Arc::new(move |_, a| sim_stop(&r5, a)),
        },
    ]
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn pick_keeps_first_and_last() {
        assert_eq!(pick(3, 5), vec![0, 1, 2]);
        assert_eq!(pick(10, 2), vec![0, 9]);
        let p = pick(533, 500);
        assert_eq!(p.len(), 500);
        assert_eq!((p[0], p[499]), (0, 532));
        assert!(p.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn pick_never_more_than_asked() {
        for (n, m) in [(1_000_000, 20000), (20001, 20000), (7, 3)] {
            let p = pick(n, m);
            assert_eq!(p.len() as u64, m);
            assert_eq!(*p.last().unwrap(), n - 1);
            assert!(p.windows(2).all(|w| w[0] < w[1]));
        }
        assert_eq!(pick(0, 10), Vec::<u64>::new());
    }

    #[test]
    fn unknown_run_ids() {
        let r = Runs::new();
        for id in ["run-1", "run-x", "", "1"] {
            let e = r.get(id).err().unwrap();
            assert_eq!(e.code, -32602);
            assert_eq!(e.message, format!("unknown run id '{id}'"));
        }
    }

    #[test]
    fn analyses_in_the_netlist() {
        let d = TempDir::new(&std::env::temp_dir()).unwrap();
        let p = d.0.join("n.cir");
        std::fs::write(
            &p,
            "* x\nV1 a 0 1\n.TRAN 1u 1m\n.meas tran x find v(a) at=1m\n.op\n",
        )
        .unwrap();
        assert_eq!(analyses_of(&p), vec!["tran", "op"]);
        std::fs::write(&p, "V1 a 0 1\n").unwrap();
        assert!(analyses_of(&p).is_empty());
    }

    #[test]
    fn capped_reader_drains_the_rest() {
        let data = vec![b'x'; 10_000];
        let mut r = std::io::Cursor::new(data);
        assert_eq!(read_capped(&mut r, 100), vec![b'x'; 100]);
        assert_eq!(r.position(), 10_000);
        assert_eq!(
            read_capped(std::io::Cursor::new(b"ab".to_vec()), 100),
            b"ab"
        );
    }

    #[test]
    fn temp_folder_is_private_and_removed() {
        let d = TempDir::new(&std::env::temp_dir()).unwrap();
        let p = d.0.clone();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&p).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        drop(d);
        assert!(!p.exists());
    }
}
