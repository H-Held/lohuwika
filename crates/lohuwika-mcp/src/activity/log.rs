// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Activity log (LoHuWiKa#026 R6): JSON lines, one file per UTC day,
//! `<project>-lohuwika/activity/<date>.jsonl` next to the KiCad project. Off by default.
//! Local files only; on Unix the folder gets mode 0700 and the files 0600. A failed write
//! gives one warning `cannot write activity log <path>: <reason>` and the stream goes on.
//! Reading never changes a file; corrupt lines are skipped with a warning.

use serde_json::Value;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Folder of the day files of a project: `<dir>/<name>-lohuwika/activity`.
#[must_use]
pub fn folder(project_dir: &Path, project_name: &str) -> PathBuf {
    project_dir
        .join(format!("{project_name}-lohuwika"))
        .join("activity")
}

/// Day file in `folder` for a time stamp in ms.
#[must_use]
pub fn day_file(folder: &Path, t_ms: i64) -> PathBuf {
    folder.join(format!("{}.jsonl", lohuwika_trace::time::date_of_ms(t_ms)))
}

/// Whether `text` is a date `YYYY-MM-DD`.
#[must_use]
pub fn is_date(text: &str) -> bool {
    let b = text.as_bytes();
    b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && b.iter()
            .enumerate()
            .all(|(i, c)| i == 4 || i == 7 || c.is_ascii_digit())
        && lohuwika_trace::time::parse_utc_ms(&format!("{text}T00:00:00.000Z")).is_some()
}

fn create_dir(dir: &Path) -> std::io::Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        b.mode(0o700);
    }
    b.create(dir)
}

/// Append one JSON line to the day file of `t_ms` in `folder`.
///
/// # Errors
/// `cannot write activity log <path>: <reason>`.
pub fn append(folder: &Path, t_ms: i64, event: &Value) -> Result<PathBuf, String> {
    let path = day_file(folder, t_ms);
    let fail = |e: std::io::Error| format!("cannot write activity log {}: {e}", path.display());
    create_dir(folder).map_err(fail)?;
    let mut o = std::fs::OpenOptions::new();
    o.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    let mut f = o.open(&path).map_err(fail)?;
    // One write per line: a reader never sees half a line followed by another one.
    f.write_all(format!("{event}\n").as_bytes()).map_err(fail)?;
    Ok(path)
}

/// Result of reading a day file.
#[derive(Debug, Clone, PartialEq)]
pub struct Read {
    /// Events in file order.
    pub events: Vec<Value>,
    /// Number of complete lines consumed; pass as `since` to read on.
    pub next: u64,
    /// `skipped corrupt line <n> in <file>` for every corrupt line (n from 1).
    pub warnings: Vec<String>,
}

/// Read complete lines after the first `since` of `file`, at most `limit` events. A line
/// that is not a JSON object is skipped with a warning; it counts as consumed. A last line
/// without line end (being written) is left for the next read. A missing file reads as
/// empty. The file is opened read-only.
///
/// # Errors
/// `cannot read activity log <path>: <reason>`.
pub fn read(file: &Path, since: u64, limit: usize) -> Result<Read, String> {
    let data = match std::fs::read(file) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(format!("cannot read activity log {}: {e}", file.display())),
    };
    let mut out = Read {
        events: Vec::new(),
        next: since,
        warnings: Vec::new(),
    };
    let mut lines = data.split_inclusive(|b| *b == b'\n');
    for (n, raw) in (1u64..).zip(lines.by_ref()) {
        if n <= since {
            continue;
        }
        if out.events.len() >= limit || !raw.ends_with(b"\n") {
            break;
        }
        out.next = n;
        let parsed = std::str::from_utf8(raw)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(t.trim_end()).ok())
            .filter(Value::is_object);
        match parsed {
            Some(v) => out.events.push(v),
            None => out
                .warnings
                .push(format!("skipped corrupt line {n} in {}", file.display())),
        }
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::var_os("CARGO_TARGET_TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join(format!(
                "lohuwika-mcp-activity-log-{name}-{}",
                std::process::id()
            ));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn t() -> i64 {
        lohuwika_trace::time::parse_utc_ms("2026-12-26T14:03:11.204Z").unwrap()
    }

    #[test]
    fn append_and_read_back() {
        let d = dir("append");
        let f = folder(&d, "demo");
        assert!(f.ends_with("demo-lohuwika/activity"));
        for i in 0..3 {
            let p = append(&f, t(), &json!({"kind": "move", "i": i})).unwrap();
            assert_eq!(p, f.join("2026-12-26.jsonl"));
        }
        let r = read(&f.join("2026-12-26.jsonl"), 0, 100).unwrap();
        assert_eq!(r.events.len(), 3);
        assert_eq!(r.next, 3);
        assert!(r.warnings.is_empty());
        let r = read(&f.join("2026-12-26.jsonl"), 1, 1).unwrap();
        assert_eq!(r.events, vec![json!({"kind": "move", "i": 1})]);
        assert_eq!(r.next, 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
            assert_eq!(m(&f), 0o700);
            assert_eq!(m(&f.join("2026-12-26.jsonl")), 0o600);
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn corrupt_lines_are_skipped_and_the_file_stays() {
        let d = dir("corrupt");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("2026-12-25.jsonl");
        let text: &[u8] =
            b"{\"kind\":\"add\"}\n{\"kind\": tru\n[1,2]\n\xff\n{\"kind\":\"delete\"}\n{\"kind\":";
        std::fs::write(&p, text).unwrap();
        let before = std::fs::read(&p).unwrap();
        let r = read(&p, 0, 100).unwrap();
        assert_eq!(
            r.events,
            vec![json!({"kind": "add"}), json!({"kind": "delete"})]
        );
        let name = p.display().to_string();
        assert_eq!(
            r.warnings,
            vec![
                format!("skipped corrupt line 2 in {name}"),
                format!("skipped corrupt line 3 in {name}"),
                format!("skipped corrupt line 4 in {name}"),
            ]
        );
        assert_eq!(r.next, 5, "the unfinished last line is not consumed");
        assert_eq!(std::fs::read(&p).unwrap(), before, "file never rewritten");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn missing_file_reads_empty_and_dates_are_checked() {
        let d = dir("missing");
        let r = read(&d.join("2020-01-01.jsonl"), 0, 10).unwrap();
        assert_eq!(r.events.len() + r.warnings.len(), 0);
        assert!(!d.exists(), "reading creates nothing");
        assert!(is_date("2026-12-26"));
        for bad in [
            "2026-13-01",
            "2026-1-01",
            "../../etc",
            "2026-12-26x",
            "abcd-ef-gh",
        ] {
            assert!(!is_date(bad), "{bad}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn read_only_folder_gives_the_warning_text() {
        use std::os::unix::fs::PermissionsExt;
        let d = dir("readonly");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o500)).unwrap();
        let f = folder(&d, "demo");
        let e = append(&f, t(), &json!({"kind": "add"})).unwrap_err();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o700)).unwrap();
        if nix::unistd::getuid().is_root() {
            return; // root writes anyway
        }
        assert_eq!(
            e,
            format!(
                "cannot write activity log {}: Permission denied (os error 13)",
                f.join("2026-12-26.jsonl").display()
            )
        );
        let _ = std::fs::remove_dir_all(&d);
    }
}
