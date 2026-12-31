// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Project of `lohuwika report` (LoHuWiKa#096) and `lohuwika test` (LoHuWiKa#141):
//! directory, project file `<name>.lohuwika.toml` with its `[report]` table, netlist; UTC
//! dates and the Git commit of the folder.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use lohuwika_libformat::toml::{self, Node};

use super::Failure;

/// Ending of a project file.
pub(crate) const PROJECT_SUFFIX: &str = ".lohuwika.toml";
/// Ending of a project file before the rename; still found, the new ending wins.
pub(crate) const OLD_PROJECT_SUFFIX: &str = ".mspice.toml"; // alter-name-fallback

/// `true` if `name` ends with the project file ending (new or old).
fn is_project_file(name: &str) -> bool {
    name.ends_with(PROJECT_SUFFIX) || name.ends_with(OLD_PROJECT_SUFFIX)
}

/// `name` without its project file ending (new or old).
fn strip_project_suffix(name: &str) -> &str {
    name.strip_suffix(PROJECT_SUFFIX)
        .or_else(|| name.strip_suffix(OLD_PROJECT_SUFFIX))
        .unwrap_or(name)
}

/// Netlist endings looked for in a project directory.
const NETLIST_EXT: [&str; 2] = ["cir", "sp"];

/// Everything `lohuwika report` knows about the project before reading results.
#[derive(Debug, Default)]
pub(crate) struct Project {
    /// Folder of the project file, the netlist, or the given directory.
    pub dir: PathBuf,
    /// Name on the title page.
    pub name: String,
    pub file: Option<PathBuf>,
    pub netlist: Option<PathBuf>,
    /// `[report] checks`; `None` when not set (all checks).
    pub checks: Option<Vec<String>>,
    /// `[report] exclude`.
    pub exclude: Vec<String>,
    /// `[report] sources`: further result files.
    pub sources: Vec<PathBuf>,
    /// `--library` of `report`: part libraries of the netlist (LoHuWiKa#106).
    pub libraries: Vec<String>,
}

fn cannot_read(arg: &str, reason: &str) -> Failure {
    Failure::code("E1303", format!("cannot read project '{arg}': {reason}"))
}

/// The argument has no project file, for a command that needs one.
pub(crate) fn no_project_file(arg: &str) -> Failure {
    cannot_read(arg, &format!("no project file (*{PROJECT_SUFFIX})"))
}

fn invalid(file: &Path, line: usize, problem: &str) -> Failure {
    Failure::code(
        "E1304",
        format!("invalid project file {}:{line}: {problem}", file.display()),
    )
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// Files of `dir` (no subfolders), sorted by name.
pub(crate) fn dir_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// Resolve the command line argument: a project file, a netlist (with `<stem>.lohuwika.toml`
/// next to it, if any) or a directory (its only project file, else its only netlist).
pub(crate) fn load(arg: &str) -> Result<Project, Failure> {
    let path = PathBuf::from(arg);
    let meta = std::fs::metadata(&path).map_err(|e| cannot_read(arg, &e.to_string()))?;
    if meta.is_dir() {
        let files = dir_files(&path);
        let projects: Vec<&PathBuf> = files
            .iter()
            .filter(|p| is_project_file(&file_name(p)))
            .collect();
        if projects.len() > 1 {
            let names: Vec<String> = projects.iter().map(|p| file_name(p)).collect();
            return Err(cannot_read(
                arg,
                &format!("several project files ({})", names.join(", ")),
            ));
        }
        if let Some(p) = projects.first() {
            return from_file(p, None);
        }
        let netlists: Vec<&PathBuf> = files
            .iter()
            .filter(|p| {
                p.extension()
                    .is_some_and(|e| NETLIST_EXT.iter().any(|x| e.eq_ignore_ascii_case(x)))
            })
            .collect();
        let name = std::fs::canonicalize(&path)
            .ok()
            .as_deref()
            .map_or_else(|| file_name(&path), file_name);
        return Ok(Project {
            dir: path.clone(),
            name: if name.is_empty() {
                arg.to_owned()
            } else {
                name
            },
            netlist: (netlists.len() == 1).then(|| netlists[0].clone()),
            ..Project::default()
        });
    }
    if is_project_file(&file_name(&path)) {
        return from_file(&path, None);
    }
    let stem = path
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    let mut sidecar = path.with_file_name(format!("{stem}{PROJECT_SUFFIX}"));
    if !sidecar.is_file() {
        sidecar = path.with_file_name(format!("{stem}{OLD_PROJECT_SUFFIX}"));
    }
    if sidecar.is_file() {
        return from_file(&sidecar, Some(&path));
    }
    Ok(Project {
        dir: parent(&path),
        name: stem,
        netlist: Some(path),
        ..Project::default()
    })
}

fn parent(p: &Path) -> PathBuf {
    match p.parent() {
        Some(d) if !d.as_os_str().is_empty() => d.to_owned(),
        _ => PathBuf::from("."),
    }
}

/// List of strings of `[report] <key>`.
fn strings(file: &Path, key: &str, node: &Node) -> Result<Vec<String>, Failure> {
    let line = node.span.start.line;
    let items = node
        .as_array()
        .ok_or_else(|| invalid(file, line, &format!("{key} must be a list of strings")))?;
    items
        .iter()
        .map(|n| {
            n.as_str()
                .map(str::to_owned)
                .ok_or_else(|| invalid(file, line, &format!("{key} must be a list of strings")))
        })
        .collect()
}

/// Read the project file. `netlist`: the netlist given on the command line (wins over the
/// file's `netlist`).
fn from_file(file: &Path, netlist: Option<&Path>) -> Result<Project, Failure> {
    let bytes = std::fs::read(file)
        .map_err(|e| cannot_read(&file.display().to_string(), &e.to_string()))?;
    let text = String::from_utf8_lossy(&bytes);
    let doc = toml::parse(&text).map_err(|e| invalid(file, e.pos.line, &e.message))?;
    let dir = parent(file);
    let name = file_name(file);
    let mut p = Project {
        dir: dir.clone(),
        name: strip_project_suffix(&name).to_owned(),
        file: Some(file.to_owned()),
        netlist: netlist.map(Path::to_owned),
        ..Project::default()
    };
    // Keys other than `netlist` and `[report]` belong to other parts of the project file
    // (devices, probes, tests: INT-09) and are not checked here.
    if let Some(e) = doc.entry("netlist") {
        let n = e
            .value
            .as_str()
            .ok_or_else(|| invalid(file, e.key_span.start.line, "netlist must be a string"))?;
        if p.netlist.is_none() {
            p.netlist = Some(dir.join(n));
        }
    }
    if let Some(e) = doc.entry("report") {
        let t = e
            .value
            .as_table()
            .ok_or_else(|| invalid(file, e.key_span.start.line, "report must be a table"))?;
        for r in &t.entries {
            let line = r.key_span.start.line;
            match r.key.as_str() {
                "checks" => p.checks = Some(strings(file, "checks", &r.value)?),
                "exclude" => p.exclude = strings(file, "exclude", &r.value)?,
                "sources" => {
                    p.sources = strings(file, "sources", &r.value)?
                        .iter()
                        .map(|s| dir.join(s))
                        .collect();
                }
                "title" => {
                    p.name = r
                        .value
                        .as_str()
                        .ok_or_else(|| invalid(file, line, "title must be a string"))?
                        .to_owned();
                }
                other => {
                    return Err(invalid(
                        file,
                        line,
                        &format!("unknown key '{other}' in [report]"),
                    ))
                }
            }
        }
    }
    Ok(p)
}

/// Date and time in UTC as seconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Utc(pub i64);

impl Utc {
    pub(crate) fn now() -> Self {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(0));
        Utc(secs)
    }

    /// Modification time of a file (`None` when unknown).
    pub(crate) fn modified(path: &Path) -> Option<Self> {
        let t = std::fs::metadata(path).ok()?.modified().ok()?;
        let d = t.duration_since(UNIX_EPOCH).ok()?;
        Some(Utc(i64::try_from(d.as_secs()).ok()?))
    }

    /// `YYYY-MM-DDTHH:MM:SSZ` (the `--date` format).
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let b = text.as_bytes();
        if b.len() != 20
            || b[4] != b'-'
            || b[7] != b'-'
            || b[10] != b'T'
            || b[13] != b':'
            || b[16] != b':'
            || b[19] != b'Z'
        {
            return None;
        }
        let num = |r: std::ops::Range<usize>| -> Option<i64> {
            let s = text.get(r)?;
            if s.bytes().all(|c| c.is_ascii_digit()) {
                s.parse().ok()
            } else {
                None
            }
        };
        let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
        let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
        if !(1..=12).contains(&mo)
            || d < 1
            || d > days_in_month(y, mo)
            || h > 23
            || mi > 59
            || s > 59
        {
            return None;
        }
        Some(Utc(days_from_civil(y, mo, d) * 86_400
            + h * 3600
            + mi * 60
            + s))
    }

    fn parts(self) -> (i64, i64, i64, i64, i64, i64) {
        let days = self.0.div_euclid(86_400);
        let rem = self.0.rem_euclid(86_400);
        let (y, m, d) = civil_from_days(days);
        (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
    }

    /// `YYYY-MM-DD HH:MM:SS UTC`.
    pub(crate) fn text(self) -> String {
        let (y, m, d, h, mi, s) = self.parts();
        format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02} UTC")
    }

    /// `D:YYYYMMDDHHmmSSZ` (PDF date).
    pub(crate) fn pdf(self) -> String {
        let (y, m, d, h, mi, s) = self.parts();
        format!("D:{y:04}{m:02}{d:02}{h:02}{mi:02}{s:02}Z")
    }
}

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

fn days_in_month(y: i64, m: i64) -> i64 {
    match m {
        2 if is_leap(y) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Days since 1970-01-01 (H. Hinnant's algorithm).
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if m <= 2 {
            yoe + era * 400 + 1
        } else {
            yoe + era * 400
        },
        m,
        d,
    )
}

/// Commit hash of the Git checkout that contains `dir`, read from `.git` without running
/// Git (worktrees and packed refs included). `None` outside a checkout.
pub(crate) fn git_commit(dir: &Path) -> Option<String> {
    let start = std::fs::canonicalize(dir).ok()?;
    let dot_git = start
        .ancestors()
        .map(|d| d.join(".git"))
        .find(|g| g.exists())?;
    let git_dir = if dot_git.is_file() {
        let text = std::fs::read_to_string(&dot_git).ok()?;
        let rel = text.trim().strip_prefix("gitdir:")?.trim();
        let p = PathBuf::from(rel);
        if p.is_absolute() {
            p
        } else {
            dot_git.parent()?.join(p)
        }
    } else {
        dot_git
    };
    let common = std::fs::read_to_string(git_dir.join("commondir"))
        .ok()
        .map_or_else(|| git_dir.clone(), |c| git_dir.join(c.trim()));
    let head = std::fs::read_to_string(git_dir.join("HEAD")).ok()?;
    let head = head.trim();
    let Some(reference) = head.strip_prefix("ref:").map(str::trim) else {
        return is_hash(head).then(|| head.to_owned());
    };
    for base in [&git_dir, &common] {
        if let Ok(h) = std::fs::read_to_string(base.join(reference)) {
            let h = h.trim();
            if is_hash(h) {
                return Some(h.to_owned());
            }
        }
    }
    let packed = std::fs::read_to_string(common.join("packed-refs")).ok()?;
    packed.lines().find_map(|l| {
        let (h, r) = l.split_once(' ')?;
        (r.trim() == reference && is_hash(h)).then(|| h.to_owned())
    })
}

fn is_hash(s: &str) -> bool {
    (s.len() == 40 || s.len() == 64) && s.bytes().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_round_trip() {
        let t = Utc::parse("2026-01-01T00:00:00Z").expect("valid");
        assert_eq!(t.0, 1_767_225_600);
        assert_eq!(t.text(), "2026-01-01 00:00:00 UTC");
        assert_eq!(t.pdf(), "D:20260101000000Z");
        let t = Utc::parse("2024-02-29T23:59:59Z").expect("leap day");
        assert_eq!(t.text(), "2024-02-29 23:59:59 UTC");
    }

    #[test]
    fn invalid_dates_are_rejected() {
        for bad in [
            "2026-01-01",
            "2026-13-01T00:00:00Z",
            "2025-02-29T00:00:00Z",
            "2026-01-01T24:00:00Z",
            "2026-01-01T00:00:00+01",
            "2026-0a-01T00:00:00Z",
        ] {
            assert_eq!(Utc::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn hashes() {
        assert!(is_hash(&"a".repeat(40)));
        assert!(!is_hash("ref: refs/heads/dev"));
    }

    #[test]
    fn a_hash_has_40_or_64_hex_digits() {
        // SHA-1 has 40 digits, SHA-256 has 64.
        assert!(is_hash(&"0F".repeat(32)));
        for n in [39, 41, 63, 65] {
            assert!(!is_hash(&"a".repeat(n)), "{n}");
        }
        assert!(!is_hash(&format!("{}g", "a".repeat(39))));
    }
}
