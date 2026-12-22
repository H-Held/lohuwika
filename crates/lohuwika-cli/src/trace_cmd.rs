// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `--trace <dir>` / `LOHUWIKA_TRACE` and the commands `trace stats` and `trace compare`
//! (LoHuWiKa#045). Format: `docs/api/trace.md`.

use std::io::Write;
use std::path::Path;

use lohuwika_trace::stats::{self, Loaded};
use lohuwika_trace::{apply_config, html, Detail, Trace, TraceOptions};
use serde_json::Value;

use crate::{usage_error, EXIT_INPUT, EXIT_OK};

/// Bytes of standard error kept for `error_text` (more than its 200 characters).
const ERR_CAPTURE_BYTES: usize = 1024;

/// Writer that counts what passes and keeps a copy of the first `limit` bytes.
pub(crate) struct Tee<'a> {
    inner: &'a mut dyn Write,
    pub bytes: u64,
    pub captured: Vec<u8>,
    limit: usize,
}

impl<'a> Tee<'a> {
    pub fn new(inner: &'a mut dyn Write, limit: usize) -> Self {
        Self {
            inner,
            bytes: 0,
            captured: Vec::new(),
            limit,
        }
    }
}

impl Write for Tee<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.bytes += n as u64;
        let room = self.limit.saturating_sub(self.captured.len());
        self.captured.extend_from_slice(&buf[..n.min(room)]);
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

/// Open the trace in `dir`: `trace on: <file>` on success, otherwise the warning
/// `cannot write trace <path>: <reason>; trace off` and a switched-off trace.
pub(crate) fn open_trace(dir: &str, err: &mut dyn Write) -> Trace {
    let mut opts = TraceOptions::new("cli");
    for w in apply_config(Path::new(dir), &mut opts) {
        let _ = writeln!(err, "lohuwika: warning: {w}");
    }
    match Trace::open(Path::new(dir), opts) {
        Ok(t) => {
            if let Some(f) = t.file() {
                let _ = writeln!(err, "trace on: {}", f.display());
            }
            t
        }
        Err(msg) => {
            let _ = writeln!(err, "lohuwika: warning: {msg}");
            Trace::off()
        }
    }
}

/// Tool name of a command line in the trace: the command, `trace stats`, `help`, `version`.
pub(crate) fn tool_name(args: &[String]) -> String {
    match args {
        [] => "help".to_owned(),
        [a, ..] if a == "--help" || a == "-h" => "help".to_owned(),
        [a, ..] if a == "--version" => "version".to_owned(),
        [a, sub, ..]
            if ["trace", "layout", "calc"].contains(&a.as_str()) && !sub.starts_with('-') =>
        {
            format!("{a} {sub}")
        }
        [a, ..] => a.clone(),
    }
}

/// Run `body` as one traced call of `args`. Answer = standard output; on an exit code other
/// than 0: `error_code` `exit <code>` and the first 200 characters of standard error.
pub(crate) fn traced(
    trace: &Trace,
    args: &[String],
    out: &mut dyn Write,
    err: &mut dyn Write,
    body: impl FnOnce(&mut dyn Write, &mut dyn Write) -> i32,
) -> i32 {
    let argv = Value::Array(args.iter().map(|a| Value::String(a.clone())).collect());
    let mut call = trace.call(&tool_name(args), &argv);
    if args.first().is_some_and(|a| a == "layout") {
        // Layout tools default to `full` on the CLI (LoHuWiKa#032 R8).
        let summary = args
            .windows(2)
            .any(|w| w[0] == "--detail" && w[1] == "summary");
        call.detail(if summary {
            Detail::Summary
        } else {
            Detail::Full
        });
    }
    let code;
    {
        let store = trace.stores_results();
        let mut t_out = Tee::new(out, if store { usize::MAX } else { 0 });
        let mut t_err = Tee::new(err, ERR_CAPTURE_BYTES);
        code = body(&mut t_out, &mut t_err);
        if store {
            call.result(&String::from_utf8_lossy(&t_out.captured));
        } else {
            call.result_bytes(t_out.bytes);
        }
        if code != EXIT_OK {
            let text = String::from_utf8_lossy(&t_err.captured);
            call.error(&format!("exit {code}"), text.trim_end());
        }
    }
    drop(call);
    if let Some(w) = trace.take_warning() {
        let _ = writeln!(err, "lohuwika: warning: {w}");
    }
    code
}

/// Load a trace path; corrupt lines as warnings on `err`.
fn load(path: &str, err: &mut dyn Write) -> Result<Loaded, i32> {
    match stats::load(Path::new(path)) {
        Ok(l) => {
            for w in &l.warnings {
                let _ = writeln!(err, "lohuwika: warning: {w}");
            }
            Ok(l)
        }
        Err(msg) => {
            let _ = writeln!(err, "lohuwika: error: {msg}");
            Err(EXIT_INPUT)
        }
    }
}

/// Write the page of `--html`; the error is printed (LoHuWiKa#075).
fn write_page(path: &str, page: &str, err: &mut dyn Write) -> Result<(), i32> {
    std::fs::write(path, page).map_err(|e| {
        let _ = writeln!(err, "lohuwika: error E1013: cannot write {path}: {e}");
        EXIT_INPUT
    })
}

/// `lohuwika trace stats|compare ...`.
pub(crate) fn trace_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let mut json = false;
    let mut html_to: Option<&str> = None;
    let mut fail_above: Option<f64> = None;
    let mut paths: Vec<&str> = Vec::new();
    let (sub, rest) = match args.split_first() {
        Some((s, r)) if s == "stats" || s == "compare" => (s.as_str(), r),
        Some((s, _)) => return usage_error(err, &format!("unknown trace command '{s}'")),
        None => return usage_error(err, "trace needs 'stats' or 'compare'"),
    };
    let mut k = 0;
    while k < rest.len() {
        let a = rest[k].as_str();
        if a == "--json" {
            json = true;
        } else if a == "--html" {
            k += 1;
            match rest.get(k).filter(|v| !v.is_empty() && !v.starts_with('-')) {
                Some(v) => html_to = Some(v),
                None => return usage_error(err, "option --html needs a file name"),
            }
        } else if a == "--fail-above" && sub == "compare" {
            k += 1;
            let v = rest.get(k).map(String::as_str).unwrap_or("");
            match v.parse::<f64>() {
                Ok(p) if p.is_finite() && p >= 0.0 => fail_above = Some(p),
                _ => {
                    return usage_error(
                        err,
                        &format!("option --fail-above needs a percentage >= 0, got '{v}'"),
                    )
                }
            }
        } else if a.starts_with('-') {
            return usage_error(err, &format!("unknown option '{a}'"));
        } else {
            paths.push(a);
        }
        k += 1;
    }

    if sub == "stats" {
        let [path] = paths[..] else {
            return usage_error(err, "trace stats needs one trace file or directory");
        };
        let loaded = match load(path, err) {
            Ok(l) => l,
            Err(code) => return code,
        };
        let s = stats::stats(&loaded);
        if let Some(to) = html_to {
            if let Err(code) = write_page(to, &html::stats_page(&s, &loaded), err) {
                return code;
            }
        }
        let _ = if json {
            writeln!(out, "{:#}", s.to_json(&loaded))
        } else {
            write!(out, "{}", s.to_text(&loaded))
        };
        return EXIT_OK;
    }

    let [old_path, new_path] = paths[..] else {
        return usage_error(err, "trace compare needs an old and a new trace");
    };
    let old = match load(old_path, err) {
        Ok(l) => l,
        Err(code) => return code,
    };
    let new = match load(new_path, err) {
        Ok(l) => l,
        Err(code) => return code,
    };
    let changes = stats::compare(&old, &new);
    if let Some(to) = html_to {
        if let Err(code) = write_page(to, &html::compare_page(&changes, fail_above), err) {
            return code;
        }
    }
    let _ = if json {
        writeln!(out, "{:#}", stats::compare_json(&changes))
    } else {
        write!(out, "{}", stats::compare_text(&changes))
    };
    let Some(limit) = fail_above else {
        return EXIT_OK;
    };
    let mut failed = false;
    for c in changes.iter().filter(|c| c.grew_above(limit)) {
        for (what, pct) in [("total", c.total_pct()), ("median", c.median_pct())] {
            if stats::above(pct, limit) {
                failed = true;
                let _ = writeln!(
                    err,
                    "lohuwika: error: tool {} grew {} in {what} result_bytes, more than --fail-above {} %",
                    c.tool,
                    stats::percent_text(pct),
                    limit
                );
            }
        }
    }
    if failed {
        EXIT_INPUT
    } else {
        EXIT_OK
    }
}
