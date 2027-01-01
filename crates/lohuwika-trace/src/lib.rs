// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Trace log of tool calls (LoHuWiKa#045): one JSON line per call with arguments, answer size,
//! estimated tokens, time and error. Measures only; never limits an answer.
//!
//! Format and rules: `docs/api/trace.md`.
//!
//! ```
//! use lohuwika_trace::Trace;
//! let trace = Trace::off();
//! let mut call = trace.call("layout_info", &serde_json::json!({"board": "a.kicad_pcb"}));
//! call.result("{\"layers\":4}");
//! // Recorded when `call` is dropped; with `Trace::off()` nothing happens.
//! ```

pub mod html;
pub mod redact;
pub mod stats;
pub mod time;

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use serde_json::Value;

use redact::Redactor;

/// Default size limit of one trace file (R8, assumed): 100 MB.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 100 * 1024 * 1024;
/// Characters of an error text kept in a record.
pub const ERROR_TEXT_CHARS: usize = 200;
/// Name of the optional config file in the trace directory.
pub const CONFIG_FILE: &str = "trace.toml";

/// Requested level of detail of an answer (R7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detail {
    /// Short answer, the caller asked for an overview.
    Summary,
    /// Complete answer.
    Full,
    /// The tool has no `detail` argument.
    None,
}

impl Detail {
    /// Name in the trace record.
    pub fn as_str(self) -> &'static str {
        match self {
            Detail::Summary => "summary",
            Detail::Full => "full",
            Detail::None => "none",
        }
    }
}

/// Options of an open trace.
#[derive(Clone, Debug)]
pub struct TraceOptions {
    /// Default `client` of every record: `cli`, `mcp`, or the MCP client name.
    pub client: String,
    /// Store the full answer in `result` (config `store_results`). Default off.
    pub store_results: bool,
    /// Start a new file part when a file would grow beyond this size.
    pub max_file_bytes: u64,
    /// Home directory for path shortening; `None`: no shortening.
    pub home: Option<String>,
}

impl TraceOptions {
    /// Defaults for `client`; home from `HOME`, or `USERPROFILE` on Windows.
    pub fn new(client: &str) -> Self {
        let home = std::env::var("HOME")
            .ok()
            .filter(|h| !h.is_empty())
            .or_else(|| std::env::var("USERPROFILE").ok().filter(|h| !h.is_empty()));
        Self {
            client: client.to_owned(),
            store_results: false,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            home,
        }
    }
}

/// Read `<dir>/trace.toml` into `opts`. Missing file: nothing changes. Returns warnings for
/// lines that are not understood; those lines are ignored.
///
/// Format: `store_results = true|false`, comments with `#`.
pub fn apply_config(dir: &Path, opts: &mut TraceOptions) -> Vec<String> {
    let path = dir.join(CONFIG_FILE);
    let Ok(text) = fs::read_to_string(&path) else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for (n, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let parsed = line
            .split_once('=')
            .map(|(k, v)| (k.trim(), v.trim()))
            .and_then(|(k, v)| match (k, v) {
                ("store_results", "true") => Some(true),
                ("store_results", "false") => Some(false),
                _ => None,
            });
        match parsed {
            Some(v) => opts.store_results = v,
            None => warnings.push(format!(
                "trace config {}: line {}: not understood, ignored: {}",
                path.display(),
                n + 1,
                line
            )),
        }
    }
    warnings
}

/// Handle to a trace. Cheap to clone; all clones write to the same files. Thread safe.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    inner: Option<Arc<Inner>>,
}

#[derive(Debug)]
struct Inner {
    dir: PathBuf,
    opts: TraceOptions,
    redactor: Redactor,
    pid: u32,
    seq: AtomicU64,
    failed: AtomicBool,
    state: Mutex<FileState>,
    warning: Mutex<Option<String>>,
}

#[derive(Debug)]
struct FileState {
    file: Option<File>,
    path: PathBuf,
    date: String,
    part: u32,
    size: u64,
}

impl Trace {
    /// Switched-off trace: [`Trace::call`] does nothing and allocates nothing.
    pub fn off() -> Self {
        Self { inner: None }
    }

    /// Open a trace in `dir` (created if missing). The first file is created at once, so an
    /// unwritable directory is reported here. Error text:
    /// `cannot write trace <path>: <reason>; trace off`.
    pub fn open(dir: &Path, opts: TraceOptions) -> Result<Self, String> {
        let pid = std::process::id();
        let date = time::date_of_ms(time::now_ms());
        fs::create_dir_all(dir).map_err(|e| write_error(dir, &e))?;
        let mut state = FileState {
            file: None,
            path: PathBuf::new(),
            date,
            part: 1,
            size: 0,
        };
        open_part(dir, pid, &mut state, 0, opts.max_file_bytes)
            .map_err(|e| write_error(&state.path, &e))?;
        let redactor = Redactor::new(opts.home.as_deref());
        Ok(Self {
            inner: Some(Arc::new(Inner {
                dir: dir.to_owned(),
                opts,
                redactor,
                pid,
                seq: AtomicU64::new(0),
                failed: AtomicBool::new(false),
                state: Mutex::new(state),
                warning: Mutex::new(None),
            })),
        })
    }

    /// The trace state while records are written: on and no write error so far.
    fn active(&self) -> Option<&Arc<Inner>> {
        self.inner
            .as_ref()
            .filter(|i| !i.failed.load(Ordering::Relaxed))
    }

    /// Whether records are written.
    pub fn is_on(&self) -> bool {
        self.active().is_some()
    }

    /// Whether full answers are stored (`store_results`).
    pub fn stores_results(&self) -> bool {
        self.active().is_some_and(|i| i.opts.store_results)
    }

    /// Current trace file; `None` for [`Trace::off`]. Stays set after a write error.
    pub fn file(&self) -> Option<PathBuf> {
        let inner = self.inner.as_ref()?;
        Some(lock(&inner.state).path.clone())
    }

    /// Start a call of `tool` with `args`. The returned guard writes the record when dropped.
    /// Off: no allocation, no work.
    pub fn call(&self, tool: &str, args: &Value) -> Guard {
        let Some(inner) = self.active() else {
            return Guard { rec: None };
        };
        let args_bytes = serde_json::to_string(args).map_or(0, |s| s.len() as u64);
        Guard {
            rec: Some(Record {
                inner: Arc::clone(inner),
                start: Instant::now(),
                t_start_ms: time::now_ms(),
                client: None,
                tool: tool.to_owned(),
                args: inner.redactor.value(args),
                args_bytes,
                result_bytes: 0,
                result: None,
                detail: Detail::None,
                paged: false,
                error: None,
            }),
        }
    }

    /// First write error since the last call, as
    /// `cannot write trace <path>: <reason>; trace off`. After it the trace is off.
    pub fn take_warning(&self) -> Option<String> {
        self.inner.as_ref().and_then(|i| lock(&i.warning).take())
    }
}

/// Lock that survives a panic of another holder: the state stays usable.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// File name of a part: `trace-<date>-<pid>.jsonl`, from part 2 on `trace-<date>-<pid>-<n>.jsonl`.
pub fn file_name(date: &str, pid: u32, part: u32) -> String {
    if part <= 1 {
        format!("trace-{date}-{pid}.jsonl")
    } else {
        format!("trace-{date}-{pid}-{part}.jsonl")
    }
}

/// Open the first part of `state.date`, from `state.part` on, that still takes `need` bytes.
fn open_part(
    dir: &Path,
    pid: u32,
    state: &mut FileState,
    need: u64,
    max: u64,
) -> std::io::Result<()> {
    loop {
        state.path = dir.join(file_name(&state.date, pid, state.part));
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&state.path)?;
        let size = file.metadata()?.len();
        if size > 0 && size + need > max {
            state.part += 1;
            continue;
        }
        state.file = Some(file);
        state.size = size;
        return Ok(());
    }
}

/// One running call. Set what is known; the record is written on drop.
#[derive(Debug)]
#[must_use = "the record is written when the guard is dropped"]
pub struct Guard {
    rec: Option<Record>,
}

#[derive(Debug)]
struct Record {
    inner: Arc<Inner>,
    start: Instant,
    t_start_ms: i64,
    client: Option<String>,
    tool: String,
    args: Value,
    args_bytes: u64,
    result_bytes: u64,
    result: Option<String>,
    detail: Detail,
    paged: bool,
    error: Option<(String, String)>,
}

impl Guard {
    /// Whether this call is recorded.
    pub fn is_on(&self) -> bool {
        self.rec.is_some()
    }

    /// The answer. Sets `result_bytes`; kept as `result` with `store_results`.
    pub fn result(&mut self, answer: &str) {
        if let Some(r) = &mut self.rec {
            r.result_bytes = answer.len() as u64;
            if r.inner.opts.store_results {
                r.result = Some(answer.to_owned());
            }
        }
    }

    /// Only the size of the answer, when the text is not at hand.
    pub fn result_bytes(&mut self, bytes: u64) {
        if let Some(r) = &mut self.rec {
            r.result_bytes = bytes;
        }
    }

    /// The call failed with `code`; the record keeps the first 200 characters of `text`.
    pub fn error(&mut self, code: &str, text: &str) {
        if let Some(r) = &mut self.rec {
            r.error = Some((code.to_owned(), text.to_owned()));
        }
    }

    /// Level of detail the caller asked for.
    pub fn detail(&mut self, detail: Detail) {
        if let Some(r) = &mut self.rec {
            r.detail = detail;
        }
    }

    /// The answer is one page of a longer result.
    pub fn paged(&mut self, paged: bool) {
        if let Some(r) = &mut self.rec {
            r.paged = paged;
        }
    }

    /// Client of this call, if it differs from the trace default (e.g. the MCP client name).
    pub fn client(&mut self, name: &str) {
        if let Some(r) = &mut self.rec {
            r.client = Some(name.to_owned());
        }
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        if let Some(rec) = self.rec.take() {
            rec.write();
        }
    }
}

impl Record {
    fn write(self) {
        let inner = &self.inner;
        let duration_ms = self.start.elapsed().as_secs_f64() * 1000.0;
        let seq = inner.seq.fetch_add(1, Ordering::Relaxed) + 1;
        let red = &inner.redactor;
        let client = self.client.as_deref().unwrap_or(&inner.opts.client);
        let mut line = String::with_capacity(256);
        let js = |v: &str| Value::String(v.to_owned()).to_string();
        line.push_str(&format!(
            "{{\"seq\":{seq},\"t_start\":{},\"duration_ms\":{},\"client\":{},\"tool\":{},\"args\":{},",
            js(&time::format_utc_ms(self.t_start_ms)),
            (duration_ms * 1000.0).round() / 1000.0,
            js(client),
            js(&self.tool),
            self.args,
        ));
        line.push_str(&format!(
            "\"args_bytes\":{},\"result_bytes\":{},\"result_tokens_est\":{},\"detail\":{},\"paged\":{},",
            self.args_bytes,
            self.result_bytes,
            self.result_bytes.div_ceil(4),
            js(self.detail.as_str()),
            self.paged,
        ));
        match &self.error {
            Some((code, text)) => {
                let short: String = text.chars().take(ERROR_TEXT_CHARS).collect();
                line.push_str(&format!(
                    "\"error_code\":{},\"error_text\":{}",
                    js(&red.text(code)),
                    js(&red.text(&short))
                ));
            }
            None => line.push_str("\"error_code\":null,\"error_text\":null"),
        }
        if inner.opts.store_results {
            match &self.result {
                Some(r) => line.push_str(&format!(",\"result\":{}", js(r))),
                None => line.push_str(",\"result\":null"),
            }
        }
        line.push_str("}\n");
        inner.append(&line, self.t_start_ms);
    }
}

impl Inner {
    /// Append one line; rotate by day and size (R8). The first failure switches the trace off.
    fn append(&self, line: &str, t_ms: i64) {
        let mut st = lock(&self.state);
        if self.failed.load(Ordering::Relaxed) {
            return;
        }
        let need = line.len() as u64;
        let date = time::date_of_ms(t_ms);
        let res = (|| {
            if date != st.date {
                st.date = date;
                st.part = 1;
                st.file = None;
            } else if st.size > 0 && st.size + need > self.opts.max_file_bytes {
                st.part += 1;
                st.file = None;
            }
            if st.file.is_none() {
                open_part(&self.dir, self.pid, &mut st, need, self.opts.max_file_bytes)?;
            }
            let file = st.file.as_mut().ok_or(std::io::ErrorKind::NotFound)?;
            file.write_all(line.as_bytes())?;
            file.flush()?;
            st.size += need;
            Ok::<(), std::io::Error>(())
        })();
        if let Err(e) = res {
            self.failed.store(true, Ordering::Relaxed);
            st.file = None;
            *lock(&self.warning) = Some(write_error(&st.path, &e));
        }
    }
}

/// Warning text of a failed write: `cannot write trace <path>: <reason>; trace off`.
fn write_error(path: &Path, e: &std::io::Error) -> String {
    format!("cannot write trace {}: {e}; trace off", path.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Empty scratch folder of one test.
    fn scratch(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("lohuwika-trace-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch folder");
        p
    }

    #[test]
    fn file_names_carry_the_part_from_the_second_on() {
        assert_eq!(file_name("2026-01-31", 7, 1), "trace-2026-01-31-7.jsonl");
        assert_eq!(file_name("2026-01-31", 7, 2), "trace-2026-01-31-7-2.jsonl");
    }

    #[test]
    fn a_part_is_reused_up_to_the_size_limit() {
        let dir = scratch("part");
        fs::write(dir.join(file_name("d", 1, 1)), "0123456789").expect("write");
        // 10 bytes there and 5 to come: 15 fit, 14 do not.
        for (max, part) in [(15, 1), (14, 2)] {
            let mut s = FileState {
                file: None,
                path: PathBuf::new(),
                date: "d".to_owned(),
                part: 1,
                size: 0,
            };
            open_part(&dir, 1, &mut s, 5, max).expect("open");
            assert_eq!(s.part, part, "max {max}");
            assert_eq!(s.size, if part == 1 { 10 } else { 0 }, "max {max}");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_record_of_another_day_starts_a_new_file() {
        let dir = scratch("day");
        let trace = Trace::open(&dir, TraceOptions::new("cli")).expect("open");
        let today = trace.file().expect("file");
        let inner = trace.active().expect("on");
        // Millisecond 0 is 1970-01-01.
        inner.append("x\n", 0);
        let old = dir.join(file_name("1970-01-01", std::process::id(), 1));
        assert_eq!(trace.file(), Some(old.clone()));
        assert_eq!(fs::read_to_string(&old).ok().as_deref(), Some("x\n"));
        assert_eq!(fs::read_to_string(&today).ok().as_deref(), Some(""));
        let _ = fs::remove_dir_all(&dir);
    }
}
