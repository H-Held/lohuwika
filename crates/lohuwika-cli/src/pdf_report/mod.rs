// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika report`: PDF report of chosen checks, regenerated on change (LoHuWiKa#096).
//! Docs: `docs/api/report.md`.

mod document;
pub(crate) mod font;
mod pdf;
pub(crate) mod plot;
pub(crate) mod project;
mod select;
mod sources;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime};

use project::Utc;

use crate::outputs::Files;
use crate::{usage_error, EXIT_INPUT, EXIT_OK, EXIT_USAGE};

/// Wait between two looks at the files in `--watch`.
const POLL: Duration = Duration::from_millis(100);
/// Quiet time after the last change before the report is made again (R5).
const DEBOUNCE: Duration = Duration::from_millis(500);

/// A report error: the lines for standard error.
#[derive(Debug)]
pub(crate) struct Failure {
    pub lines: Vec<String>,
}

impl Failure {
    /// `error <code>: <message>`.
    pub(crate) fn code(code: &str, message: String) -> Self {
        Self {
            lines: vec![format!("error {code}: {message}")],
        }
    }
}

/// Options of `lohuwika report`.
#[derive(Default)]
struct Options {
    project: String,
    pdf: Option<String>,
    checks: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    date: Option<Utc>,
    list: bool,
    watch: bool,
    libraries: Vec<String>,
}

/// Entries of a comma list, trimmed, empty ones dropped (also `--nets` of `route`).
pub(crate) fn list_arg(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn parse(args: &[String], err: &mut dyn Write) -> Result<Options, i32> {
    let mut o = Options::default();
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        let value = |name: &str, err: &mut dyn Write| -> Result<String, i32> {
            args.get(k + 1)
                .cloned()
                .ok_or_else(|| usage_error(err, &format!("option {name} needs a value")))
        };
        match a {
            "--pdf" => {
                o.pdf = Some(value(a, err)?);
                k += 1;
            }
            "--checks" => {
                // An empty list would select nothing; a usage error says why (LoHuWiKa#130).
                let list = list_arg(&value(a, err)?);
                if list.is_empty() {
                    return Err(usage_error(
                        err,
                        "option --checks needs at least one name or pattern",
                    ));
                }
                o.checks = Some(list);
                k += 1;
            }
            "--exclude" => {
                o.exclude = Some(list_arg(&value(a, err)?));
                k += 1;
            }
            "--date" => {
                let d = value(a, err)?;
                let Some(t) = Utc::parse(&d) else {
                    let _ = writeln!(
                        err,
                        "error E1307: invalid --date '{d}'; expected YYYY-MM-DDTHH:MM:SSZ"
                    );
                    return Err(EXIT_USAGE);
                };
                o.date = Some(t);
                k += 1;
            }
            "--library" => {
                o.libraries.push(value(a, err)?);
                k += 1;
            }
            "--list-checks" => o.list = true,
            "--watch" => o.watch = true,
            _ if a.starts_with('-') => {
                return Err(usage_error(err, &format!("unknown option '{a}'")))
            }
            _ if o.project.is_empty() => o.project = a.to_owned(),
            _ => return Err(usage_error(err, "more than one project given")),
        }
        k += 1;
    }
    if o.project.is_empty() {
        return Err(usage_error(
            err,
            "report needs a project, netlist or folder",
        ));
    }
    if o.list && (o.watch || o.pdf.is_some()) {
        return Err(usage_error(
            err,
            "--list-checks cannot be combined with --pdf or --watch",
        ));
    }
    if !o.list && o.pdf.is_none() {
        return Err(usage_error(
            err,
            "report needs --pdf <file> or --list-checks",
        ));
    }
    Ok(o)
}

/// The `report` command.
pub(crate) fn report_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let o = match parse(args, err) {
        Ok(o) => o,
        Err(code) => return code,
    };
    if o.list {
        return match list(&o) {
            Ok(lines) => {
                for l in lines {
                    let _ = writeln!(out, "{l}");
                }
                EXIT_OK
            }
            Err(f) => fail(err, &f),
        };
    }
    let pdf = PathBuf::from(o.pdf.clone().unwrap_or_default());
    if let Some(text) = clash(&o, &pdf) {
        return usage_error(err, &text);
    }
    // State of the files before the first report: a change while it is made is seen.
    let before = stamp(&o, &pdf, &known_inputs(&o));
    let first = generate(&o, &pdf, err);
    let (n, m, inputs) = match first {
        Ok(v) => v,
        Err(f) => return fail(err, &f),
    };
    let _ = writeln!(
        out,
        "report: wrote {} ({n} checks, {m} FAIL)",
        pdf.display()
    );
    if !o.watch {
        return EXIT_OK;
    }
    let _ = out.flush();
    let last = merge(&before, stamp(&o, &pdf, &inputs));
    watch(&o, &pdf, inputs, last, out, err)
}

fn fail(err: &mut dyn Write, f: &Failure) -> i32 {
    for l in &f.lines {
        let _ = writeln!(err, "{l}");
    }
    EXIT_INPUT
}

/// `--list-checks`: `<name>\t<source>`, sorted by name.
fn list(o: &Options) -> Result<Vec<String>, Failure> {
    let project = load(o)?;
    let res = sources::collect(&project)?;
    if res.checks.is_empty() {
        return Err(no_results());
    }
    let mut lines: Vec<String> = res
        .checks
        .iter()
        .map(|c| format!("{}\t{}", c.name, res.sources[c.source].file))
        .collect();
    lines.sort();
    Ok(lines)
}

/// The project with the libraries of the command line.
fn load(o: &Options) -> Result<project::Project, Failure> {
    let mut p = project::load(&o.project)?;
    p.libraries.clone_from(&o.libraries);
    Ok(p)
}

fn no_results() -> Failure {
    Failure::code(
        "E1302",
        "no check results found; run the project first".to_owned(),
    )
}

/// Make the report and write it. Returns the number of checks, of FAIL checks, and the
/// files to watch.
fn generate(
    o: &Options,
    pdf: &Path,
    err: &mut dyn Write,
) -> Result<(usize, usize, Vec<PathBuf>), Failure> {
    let project = load(o)?;
    let res = sources::collect(&project)?;
    let mut inputs = res.inputs();
    inputs.extend(project.file.clone());
    inputs.extend(project.netlist.clone());
    if res.checks.is_empty() {
        return Err(no_results());
    }
    let include = o.checks.as_deref().or(project.checks.as_deref());
    let exclude = o.exclude.as_deref().unwrap_or(&project.exclude);
    let (chosen, notices) = select::select(&res.checks, include, exclude)?;
    for n in notices {
        let _ = writeln!(err, "{n}");
    }
    let checks: Vec<&sources::Check> = chosen.iter().map(|k| &res.checks[*k]).collect();
    let date = o.date.unwrap_or_else(Utc::now);
    let meta = document::Meta {
        project: project.name.clone(),
        version: lohuwika_core::version::version().to_owned(),
        date: date.text(),
        commit: project::git_commit(&project.dir),
        netlist: project
            .netlist
            .as_ref()
            .map(|n| sources::display(&project.dir, n)),
    };
    let bytes = document::render(&meta, &res.sources, &checks, &date.pdf());
    write_atomic(pdf, &bytes)?;
    let fails = checks.iter().filter(|c| c.result == "FAIL").count();
    Ok((checks.len(), fails, inputs))
}

/// Write to a temporary file in the same folder, then rename: an old report stays unchanged
/// when writing fails (E1301).
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Failure> {
    let name = path
        .file_name()
        .map_or_else(|| "report.pdf".into(), |n| n.to_string_lossy().into_owned());
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    let cannot = |e: std::io::Error| {
        Failure::code(
            "E1301",
            format!("cannot write report '{}': {e}", path.display()),
        )
    };
    if let Err(e) = std::fs::write(&tmp, bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(cannot(e));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(cannot(e));
    }
    Ok(())
}

/// State of the watched files: path, length, modification time; `None` when missing.
type Stamp = Vec<(PathBuf, Option<(u64, SystemTime)>)>;

/// Inputs known before the results are read: the argument, project file, netlist and
/// `[report] sources`.
fn known_inputs(o: &Options) -> Vec<PathBuf> {
    let mut v = vec![PathBuf::from(&o.project)];
    if let Ok(p) = project::load(&o.project) {
        v.extend(p.file);
        v.extend(p.netlist);
        v.extend(p.sources);
    }
    v
}

/// Text of the usage error when `--pdf` is an input (LoHuWiKa#271).
fn clash(o: &Options, pdf: &Path) -> Option<String> {
    let mut files = Files::default().output("--pdf", pdf);
    let project = load(o).ok();
    if let Some(p) = &project {
        if let Some(n) = &p.netlist {
            files = files.netlist(&n.display().to_string(), &p.libraries);
        }
    }
    for f in known_inputs(o) {
        files = files.input("an input of the report", f);
    }
    // Result files, their waveforms and netlists are looked for only if the report could be one.
    let old_report = pdf
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("pdf"));
    if let Some(p) = project.filter(|_| !old_report && pdf.is_file()) {
        // Results that cannot be read stop the report before it is written.
        if let Ok(results) = sources::collect(&p) {
            for f in results.inputs() {
                files = files.input("an input of the report", f);
            }
            for n in &results.netlists {
                files = files.netlist(&n.display().to_string(), &p.libraries);
            }
        }
    }
    files.clash()
}

/// `now` with the entries of `before` for the files that `before` has: the state before a
/// report counts, so a change while the report is made starts the next one.
fn merge(before: &Stamp, now: Stamp) -> Stamp {
    now.into_iter()
        .map(|(p, m)| match before.iter().find(|(q, _)| *q == p) {
            Some((_, old)) => (p, *old),
            None => (p, m),
        })
        .collect()
}

/// Files in the project folder (except the report and its temporary files) and the inputs.
fn stamp(o: &Options, pdf: &Path, inputs: &[PathBuf]) -> Stamp {
    let dir = project::load(&o.project).map_or_else(|_| PathBuf::from(&o.project), |p| p.dir);
    let pdf_name = pdf.file_name().map(|n| n.to_string_lossy().into_owned());
    let mut files: Vec<PathBuf> = project::dir_files(&dir)
        .into_iter()
        .filter(|p| {
            let n = p
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            Some(&n) != pdf_name.as_ref() && !n.ends_with(".tmp")
        })
        .collect();
    files.extend(inputs.iter().cloned());
    files.push(PathBuf::from(&o.project));
    files.sort();
    files.dedup();
    files
        .into_iter()
        .map(|p| {
            let m = std::fs::metadata(&p)
                .ok()
                .and_then(|m| Some((m.len(), m.modified().ok()?)));
            (p, m)
        })
        .collect()
}

/// `--watch`: poll every 100 ms; after a change and 500 ms without further change, make the
/// report again. Ctrl+C ends with exit 0.
fn watch(
    o: &Options,
    pdf: &Path,
    mut inputs: Vec<PathBuf>,
    mut last: Stamp,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    // The one Ctrl+C handler of the CLI (LoHuWiKa#124).
    let stop = crate::interrupt::begin();
    let mut changed_at: Option<Instant> = None;
    while !stop.load(Ordering::SeqCst) {
        std::thread::sleep(POLL);
        let now = stamp(o, pdf, &inputs);
        if now != last {
            last = now;
            changed_at = Some(Instant::now());
            continue;
        }
        let Some(t) = changed_at else {
            continue;
        };
        if t.elapsed() < DEBOUNCE {
            continue;
        }
        changed_at = None;
        // `last` is the state the report is made from.
        let before = last.clone();
        match generate(o, pdf, err) {
            Ok((n, m, i)) => {
                inputs = i;
                let _ = writeln!(
                    out,
                    "report: regenerated {} ({n} checks, {m} FAIL)",
                    pdf.display()
                );
            }
            Err(f) => {
                let _ = writeln!(err, "report: regeneration failed: {}", f.lines.join("; "));
            }
        }
        let _ = out.flush();
        let _ = err.flush();
        last = merge(&before, stamp(o, pdf, &inputs));
    }
    EXIT_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comma_list_drops_empty_entries() {
        assert_eq!(list_arg(" a, b c ,,d,"), ["a", "b c", "d"]);
        assert!(list_arg(" , ,").is_empty());
    }

    #[test]
    fn a_change_while_the_report_is_made_stays_visible() {
        let state = |len| Some((len, SystemTime::UNIX_EPOCH));
        let file = |name: &str, len| (PathBuf::from(name), state(len));
        let before: Stamp = vec![file("changed", 1), file("gone", 1)];
        let now = vec![file("changed", 2), file("new", 3)];
        // The old state of a known file, the present one of a new file.
        assert_eq!(merge(&before, now), [file("changed", 1), file("new", 3)]);
    }
}
