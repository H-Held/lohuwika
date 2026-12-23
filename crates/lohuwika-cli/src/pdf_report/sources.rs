// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Check results of the PDF report (LoHuWiKa#096): run reports of `lohuwika run --report json`
//! (LoHuWiKa#055), JSON results of `lohuwika layout <tool> --json` (LoHuWiKa#032) and of
//! `lohuwika emi --json` (LoHuWiKa#105). Netlist lines and waveforms (CSV of `lohuwika run -o`) for the sections.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lohuwika_spice::import::{build_simulation, ImportOptions};
use lohuwika_spice::measure::Measure;
use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
use serde_json::Value;

use super::project::{dir_files, Project, Utc};
use super::Failure;
use crate::measure_cmd::num;

/// Kind of a result file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SourceKind {
    /// `lohuwika run --report json`.
    Run,
    /// `lohuwika layout <tool> --json`.
    Layout,
    /// `lohuwika emi --json`.
    Emi,
    /// CSV of `lohuwika run -o` (waveforms of the plots).
    Waveforms,
}

impl SourceKind {
    pub(crate) fn label(self) -> &'static str {
        match self {
            SourceKind::Run => "run",
            SourceKind::Layout => "layout",
            SourceKind::Emi => "emi",
            SourceKind::Waveforms => "waveforms",
        }
    }
}

/// One file the report reads.
#[derive(Clone, Debug)]
pub(crate) struct Source {
    pub kind: SourceKind,
    pub path: PathBuf,
    /// Name relative to the project folder (file name only outside it), `/` separated.
    pub file: String,
    /// Modification time.
    pub time: Option<Utc>,
    /// Run report older than its netlist.
    pub stale: bool,
    /// Run report of a fast run (LoHuWiKa#164): `fast <level>`, or `fast off` when the
    /// run went back to the normal mode.
    pub fast: Option<String>,
}

impl Source {
    /// Kind, with the fast mode of a run report.
    pub(crate) fn kind_text(&self) -> String {
        match &self.fast {
            Some(f) => format!("{}, {f}", self.kind.label()),
            None => self.kind.label().to_owned(),
        }
    }
}

/// Fast mode of a run report 1.3 (LoHuWiKa#164).
fn fast_text(v: &Value) -> Option<String> {
    if v.get("mode").and_then(Value::as_str) != Some("fast") {
        return None;
    }
    Some(match v.get("fast_level").and_then(Value::as_u64) {
        Some(level) => format!("fast {level}"),
        None => "fast off".to_owned(),
    })
}

/// Curve data of one check: `(label, points)`, the unit of the y axis, and whether the
/// value and limits are levels of these curves.
#[derive(Clone, Debug, Default)]
pub(crate) struct Waveform {
    pub series: Vec<(String, Vec<(f64, f64)>)>,
    pub y_unit: String,
    pub levels: bool,
}

/// One selectable check.
#[derive(Clone, Debug)]
pub(crate) struct Check {
    pub name: String,
    /// `max`, `find`, ..., `meas` (netlist not readable), `layout <tool>`, `finding`, `run`.
    pub kind: String,
    /// Index into the source list.
    pub source: usize,
    pub value: Option<f64>,
    /// Value as shown: number with unit, `undefined`, or a text.
    pub value_text: String,
    pub unit: String,
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// `PASS`, `FAIL` or `-` (measurement without `.check`).
    pub result: &'static str,
    /// Finding or error text.
    pub message: Option<String>,
    /// Netlist file of the excerpt and its lines `(number, text)`.
    pub excerpt: Option<(String, Vec<(usize, String)>)>,
    pub waveform: Option<Waveform>,
    /// Whether the value is a number that a limit chart can show.
    pub numeric: bool,
}

impl Check {
    /// `[min, max] unit` with `-` for a missing limit; `-` without limits.
    pub(crate) fn limit_text(&self) -> String {
        if self.min.is_none() && self.max.is_none() {
            return "-".to_owned();
        }
        let unit = if self.unit.is_empty() {
            String::new()
        } else {
            format!(" {}", self.unit)
        };
        format!("[{}, {}]{unit}", num(self.min), num(self.max))
    }
}

/// All sources and checks of a project.
#[derive(Debug, Default)]
pub(crate) struct Results {
    pub sources: Vec<Source>,
    pub checks: Vec<Check>,
    /// Netlists read for excerpts and plots.
    pub netlists: Vec<PathBuf>,
}

impl Results {
    /// Every file whose change makes a new report (besides the folder listing).
    pub(crate) fn inputs(&self) -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = self.sources.iter().map(|s| s.path.clone()).collect();
        v.extend(self.netlists.iter().cloned());
        v
    }
}

/// Name of `path` relative to `dir`, else the file name.
pub(crate) fn display(dir: &Path, path: &Path) -> String {
    let rel = path.strip_prefix(dir).ok().filter(|r| r.parent().is_some());
    let shown = rel.map_or_else(
        || {
            path.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        },
        |r| r.to_string_lossy().into_owned(),
    );
    shown.replace('\\', "/")
}

/// What a JSON file is.
enum Parsed {
    Run(Value),
    Layout(Value),
    Emi(Value),
}

fn classify(v: Value) -> Option<Parsed> {
    if v.get("report_version").is_some() && v.get("measurements").is_some() {
        return Some(Parsed::Run(v));
    }
    if v.get("tool").is_some_and(Value::is_string)
        && v.get("board_sha256").is_some()
        && v.get("findings").is_some_and(Value::is_array)
    {
        return Some(Parsed::Layout(v));
    }
    if v.get("emi_version").is_some() && v.get("verdicts").is_some_and(Value::is_array) {
        return Some(Parsed::Emi(v));
    }
    None
}

/// A netlist read for the excerpts and plots.
struct NetlistInfo {
    file: String,
    lines: Vec<String>,
    measures: Vec<Measure>,
    time: Option<Utc>,
}

/// Read and import the netlist; an invalid netlist fails the report.
fn read_netlist(project: &Project, path: &Path) -> Result<NetlistInfo, Failure> {
    let text = std::fs::read_to_string(path).map_err(|e| {
        Failure::code(
            "E1303",
            format!("cannot read netlist '{}': {e}", path.display()),
        )
    })?;
    let p = path.to_string_lossy();
    let sim = if project.libraries.is_empty() {
        let flat = load_spice_file(&p, &ReadOptions::default(), &FlattenOptions::default());
        build_simulation(&flat, &ImportOptions::default()).map_err(|e| Failure {
            lines: e.diagnostics().iter().map(|d| d.format()).collect(),
        })?
    } else {
        // Library parts (LoHuWiKa#106): the messages as `lohuwika run --library` prints them.
        let mut text = Vec::new();
        crate::parts_cmd::build(&p, &project.libraries, &ImportOptions::default(), &mut text)
            .map_err(|_| Failure {
                lines: String::from_utf8_lossy(&text)
                    .lines()
                    .map(str::to_owned)
                    .collect(),
            })?
    };
    Ok(NetlistInfo {
        file: display(&project.dir, path),
        lines: text.lines().map(str::to_owned).collect(),
        measures: sim.measures,
        time: Utc::modified(path),
    })
}

/// Same file (by canonical path when both exist).
fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

/// Collect every source and check of the project. Errors: E1305 for a `[report] sources`
/// file that cannot be used, netlist errors.
pub(crate) fn collect(project: &Project) -> Result<Results, Failure> {
    let mut files: Vec<(PathBuf, bool)> = dir_files(&project.dir)
        .into_iter()
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
        })
        .map(|p| (p, false))
        .collect();
    for s in &project.sources {
        if let Some(f) = files.iter_mut().find(|(p, _)| same_file(p, s)) {
            f.1 = true;
        } else {
            files.push((s.clone(), true));
        }
    }
    let mut netlists: BTreeMap<PathBuf, NetlistInfo> = BTreeMap::new();
    if let Some(n) = &project.netlist {
        netlists.insert(n.clone(), read_netlist(project, n)?);
    }
    let mut res = Results::default();
    for (path, explicit) in files {
        let shown = display(&project.dir, &path);
        let bad = |reason: String| {
            Failure::code(
                "E1305",
                format!("cannot read report source '{shown}': {reason}"),
            )
        };
        let parsed = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<Value>(&bytes)
                .map_err(|e| e.to_string())
                .and_then(|v| {
                    classify(v).ok_or_else(|| {
                        "not an LoHuWiKa run report or layout JSON result".to_owned()
                    })
                }),
            Err(e) => Err(e.to_string()),
        };
        let parsed = match parsed {
            Ok(p) => p,
            Err(reason) if explicit => return Err(bad(reason)),
            Err(_) => continue,
        };
        let index = res.sources.len();
        match parsed {
            Parsed::Run(v) => {
                let netlist = run_netlist(project, &path, &v);
                let mut info = None;
                if let Some(n) = &netlist {
                    if !netlists.contains_key(n) {
                        let i = read_netlist(project, n)?;
                        netlists.insert(n.clone(), i);
                    }
                    info = netlists.get(n);
                }
                let time = Utc::modified(&path);
                let stale =
                    matches!((time, info.and_then(|i| i.time)), (Some(r), Some(n)) if r < n);
                res.sources.push(Source {
                    kind: SourceKind::Run,
                    path: path.clone(),
                    file: shown.clone(),
                    time,
                    stale,
                    fast: fast_text(&v),
                });
                let csv = waveform_file(&path, netlist.clone());
                let table = csv.as_ref().and_then(|c| read_csv(c));
                if let (Some(c), Some(_)) = (&csv, &table) {
                    res.sources.push(Source {
                        kind: SourceKind::Waveforms,
                        path: c.clone(),
                        file: display(&project.dir, c),
                        time: Utc::modified(c),
                        stale: false,
                        fast: None,
                    });
                }
                run_checks(&v, index, info, table.as_ref(), &mut res.checks);
            }
            Parsed::Emi(v) => {
                res.sources.push(Source {
                    kind: SourceKind::Emi,
                    path: path.clone(),
                    file: shown,
                    time: Utc::modified(&path),
                    stale: false,
                    fast: None,
                });
                emi_checks(&v, index, &mut res.checks);
            }
            Parsed::Layout(v) => {
                res.sources.push(Source {
                    kind: SourceKind::Layout,
                    path: path.clone(),
                    file: shown,
                    time: Utc::modified(&path),
                    stale: false,
                    fast: None,
                });
                layout_checks(&v, index, &mut res.checks);
            }
        }
    }
    unique_names(&res.sources, &mut res.checks);
    res.netlists = netlists.into_keys().collect();
    Ok(res)
}

/// Path of the netlist named in a run report: as written relative to the report's folder,
/// or the project netlist with the same file name.
fn netlist_path(project: &Project, report: &Path, v: &Value) -> Option<PathBuf> {
    let named = v.get("netlist")?.as_str()?;
    let base = report.parent().unwrap_or(Path::new("."));
    let direct = base.join(named);
    let name = Path::new(named).file_name()?;
    if let Some(n) = &project.netlist {
        if n.file_name() == Some(name) {
            return Some(n.clone());
        }
    }
    if direct.is_file() {
        return Some(direct);
    }
    let sibling = base.join(name);
    sibling.is_file().then_some(sibling)
}

fn run_netlist(project: &Project, report: &Path, v: &Value) -> Option<PathBuf> {
    netlist_path(project, report, v).filter(|p| p.is_file())
}

/// CSV with the waveforms of a run: `<report stem>.csv` next to the report, else
/// `<netlist stem>.csv` next to the netlist.
fn waveform_file(report: &Path, netlist: Option<PathBuf>) -> Option<PathBuf> {
    let a = report.with_extension("csv");
    if a.is_file() {
        return Some(a);
    }
    let b = netlist?.with_extension("csv");
    b.is_file().then_some(b)
}

/// CSV of `lohuwika run`: lower-case header names and the columns.
struct Table {
    names: Vec<String>,
    columns: Vec<Vec<f64>>,
}

fn read_csv(path: &Path) -> Option<Table> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut lines = text.lines();
    let names: Vec<String> = lines
        .next()?
        .split(',')
        .map(|h| h.trim().to_ascii_lowercase())
        .collect();
    if names.first().map(String::as_str) != Some("time") {
        return None;
    }
    let mut columns = vec![Vec::new(); names.len()];
    for line in lines.filter(|l| !l.trim().is_empty()) {
        let vals: Vec<f64> = line
            .split(',')
            .map(|c| c.trim().parse::<f64>().unwrap_or(f64::NAN))
            .collect();
        if vals.len() != names.len() {
            return None;
        }
        for (col, v) in columns.iter_mut().zip(vals) {
            col.push(v);
        }
    }
    Some(Table { names, columns })
}

impl Table {
    fn column(&self, name: &str) -> Option<&[f64]> {
        let k = self.names.iter().position(|n| n == name)?;
        Some(&self.columns[k])
    }

    /// Values of a voltage between nets, or a current column; `None` when not in the CSV.
    fn signal(&self, s: &lohuwika_spice::measure::SignalRef) -> Option<Vec<f64>> {
        let ground = |n: &str| n == "0" || n.eq_ignore_ascii_case("gnd");
        if !s.voltage {
            let el = s.nets.first()?.to_ascii_lowercase();
            return self.column(&format!("i({el})")).map(<[f64]>::to_vec);
        }
        let volts = |n: &str| -> Option<Vec<f64>> {
            if ground(n) {
                Some(vec![0.0; self.columns[0].len()])
            } else {
                self.column(&format!("v({})", n.to_ascii_lowercase()))
                    .map(<[f64]>::to_vec)
            }
        };
        let a = volts(s.nets.first()?)?;
        let b = match s.nets.get(1) {
            Some(n) => volts(n)?,
            None => vec![0.0; a.len()],
        };
        Some(a.iter().zip(&b).map(|(x, y)| x - y).collect())
    }
}

/// Netlist lines of one measurement: its `.meas` and `.check` lines (with `+` continuation
/// lines) and the element lines that name one of its nets or its element.
fn excerpt(info: &NetlistInfo, m: &Measure) -> Vec<(usize, String)> {
    let mut picked: Vec<usize> = Vec::new();
    let name = m.name.as_str();
    let sigs = m.signals();
    let mut nets: Vec<String> = Vec::new();
    let mut elements: Vec<String> = Vec::new();
    for s in &sigs {
        if s.voltage {
            nets.extend(
                s.nets
                    .iter()
                    .filter(|n| *n != "0" && !n.eq_ignore_ascii_case("gnd"))
                    .map(|n| n.to_ascii_lowercase()),
            );
        } else {
            elements.extend(s.nets.iter().map(|n| n.to_ascii_lowercase()));
        }
    }
    let mut elements_seen = 0;
    for (k, line) in info.lines.iter().enumerate() {
        let lower = line.to_ascii_lowercase();
        let tokens: Vec<&str> = lower.split_whitespace().collect();
        let Some(first) = tokens.first() else {
            continue;
        };
        let is_meas = matches!(*first, ".meas" | ".measure") && tokens.get(2) == Some(&name);
        let is_check = *first == ".check" && tokens.get(1) == Some(&name);
        if is_meas || is_check {
            picked.push(k);
            let mut j = k + 1;
            while j < info.lines.len() && info.lines[j].trim_start().starts_with('+') {
                picked.push(j);
                j += 1;
            }
            continue;
        }
        if k == 0 || first.starts_with(['.', '*', '+']) || elements_seen >= 8 {
            continue;
        }
        let nodes = tokens[1..]
            .iter()
            .take_while(|t| !t.contains('=') && !t.contains('('));
        let touches = elements.iter().any(|e| e == first)
            || nodes.clone().any(|t| nets.iter().any(|n| n == t));
        if touches {
            picked.push(k);
            elements_seen += 1;
        }
    }
    picked.sort_unstable();
    picked.dedup();
    picked
        .into_iter()
        .map(|k| (k + 1, info.lines[k].clone()))
        .collect()
}

/// Checks of one run report.
fn run_checks(
    v: &Value,
    source: usize,
    info: Option<&NetlistInfo>,
    table: Option<&Table>,
    out: &mut Vec<Check>,
) {
    let list = v
        .get("measurements")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if list.is_empty() && v.get("status").and_then(Value::as_str) == Some("error") {
        let errors: Vec<String> = v
            .get("errors")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .map(|e| {
                        format!(
                            "{}: {}",
                            e.get("code").and_then(Value::as_str).unwrap_or("?"),
                            e.get("message").and_then(Value::as_str).unwrap_or("")
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        out.push(Check {
            name: "run".to_owned(),
            kind: "run".to_owned(),
            source,
            value: None,
            value_text: "error".to_owned(),
            unit: String::new(),
            min: None,
            max: None,
            result: "FAIL",
            message: Some(errors.join("; ")),
            excerpt: None,
            waveform: None,
            numeric: false,
        });
        return;
    }
    for m in &list {
        let name = m
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_owned();
        let value = m.get("value").and_then(Value::as_f64);
        let unit = m
            .get("unit")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let result = match m.get("result").and_then(Value::as_str) {
            Some("PASS") => "PASS",
            Some("FAIL") => "FAIL",
            _ => "-",
        };
        let measure = info.and_then(|i| i.measures.iter().find(|x| x.name == name));
        let kind = measure.map_or("meas", Measure::function).to_owned();
        let value_text = match value {
            Some(x) => format!("{} {unit}", num(Some(x))).trim_end().to_owned(),
            None => "undefined".to_owned(),
        };
        let waveform = measure.zip(table).and_then(|(m, t)| waveform(m, t, &unit));
        out.push(Check {
            excerpt: info
                .zip(measure)
                .map(|(i, m)| (i.file.clone(), excerpt(i, m))),
            name,
            kind,
            source,
            value,
            value_text,
            unit,
            min: m.get("min").and_then(Value::as_f64),
            max: m.get("max").and_then(Value::as_f64),
            result,
            message: None,
            waveform,
            numeric: true,
        });
    }
}

/// Curves of the signals of `m` from the CSV.
fn waveform(m: &Measure, t: &Table, unit: &str) -> Option<Waveform> {
    let time = t.column("time")?;
    let sigs = m.signals();
    let mut series = Vec::new();
    for s in &sigs {
        if let Some(vals) = t.signal(s) {
            let pts: Vec<(f64, f64)> = time
                .iter()
                .zip(vals)
                .filter(|(x, y)| x.is_finite() && y.is_finite())
                .map(|(x, y)| (*x, y))
                .collect();
            if pts.len() >= 2 {
                series.push((s.text.clone(), pts));
            }
        }
    }
    if series.is_empty() {
        return None;
    }
    let all_volts = sigs.iter().all(|s| s.voltage);
    let all_amps = sigs.iter().all(|s| !s.voltage);
    let y_unit = if all_volts {
        "V"
    } else if all_amps {
        "A"
    } else {
        "V, A"
    };
    let levels = y_unit == unit && matches!(m.function(), "max" | "min" | "avg" | "rms" | "find");
    Some(Waveform {
        series,
        y_unit: y_unit.to_owned(),
        levels,
    })
}

/// Name part from a free text: letters, digits, `_`, `-`, `+`, `.`; others become `_`.
fn token(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '.') {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Checks of one layout result: `layout.<tool>` (findings count, limit 0) and one per finding
/// `layout.<tool>.<kind>.<item>`. With `--group`: `layout.<tool>.<group>...`.
fn layout_checks(v: &Value, source: usize, out: &mut Vec<Check>) {
    let tool = v.get("tool").and_then(Value::as_str).unwrap_or("?");
    let mut base = format!("layout.{}", token(tool));
    if let Some(g) = v.get("group").and_then(Value::as_str) {
        base.push('.');
        base.push_str(&token(g));
    }
    let findings = v
        .get("findings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let count = findings.len();
    out.push(Check {
        name: base.clone(),
        kind: format!("layout {tool}"),
        source,
        value: Some(count as f64),
        value_text: format!("{count} findings"),
        unit: "findings".to_owned(),
        min: None,
        max: Some(0.0),
        result: if count == 0 { "PASS" } else { "FAIL" },
        message: None,
        excerpt: None,
        waveform: None,
        numeric: true,
    });
    for f in &findings {
        let text = |k: &str| f.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
        out.push(Check {
            name: format!("{base}.{}.{}", token(&text("kind")), token(&text("item"))),
            kind: "finding".to_owned(),
            source,
            value: None,
            value_text: "finding".to_owned(),
            unit: String::new(),
            min: None,
            max: None,
            result: "FAIL",
            message: Some(text("message")),
            excerpt: None,
            waveform: None,
            numeric: false,
        });
    }
}

/// Checks of one emission result: `emi.<probe>.<detector>`, the worst margin with the limit 0 dB.
fn emi_checks(v: &Value, source: usize, out: &mut Vec<Check>) {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("?").to_owned();
    let probe = text(v, "probe");
    let limit = v.get("limit").filter(|l| l.is_object());
    for d in v
        .get("verdicts")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let (detector, result) = (text(d, "detector"), text(d, "result"));
        let value = d.get("worst_margin_db").and_then(Value::as_f64);
        out.push(Check {
            name: format!("emi.{}.{}", token(&probe), token(&detector)),
            kind: "emi margin".to_owned(),
            source,
            value,
            value_text: value.map_or_else(|| result.clone(), |m| format!("{} dB", num(Some(m)))),
            unit: "dB".to_owned(),
            min: value.map(|_| 0.0),
            max: None,
            result: match result.as_str() {
                "PASS" => "PASS",
                "FAIL" => "FAIL",
                _ => "-",
            },
            message: limit.map(|l| format!("limit {}", text(l, "name"))),
            excerpt: None,
            waveform: None,
            numeric: value.is_some(),
        });
    }
}

/// Names that occur more than once get the source file stem as prefix; still equal ones a
/// suffix `#2`, `#3`, ...
fn unique_names(sources: &[Source], checks: &mut [Check]) {
    let mut count: BTreeMap<String, usize> = BTreeMap::new();
    for c in checks.iter() {
        *count.entry(c.name.clone()).or_default() += 1;
    }
    for c in checks.iter_mut() {
        if count[&c.name] > 1 {
            let stem = Path::new(&sources[c.source].file)
                .file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
            c.name = format!("{}.{}", token(&stem), c.name);
        }
    }
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for c in checks.iter_mut() {
        let n = seen.entry(c.name.clone()).or_default();
        *n += 1;
        if *n > 1 {
            c.name = format!("{}#{n}", c.name);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_runs_show_their_level_as_kind() {
        let v = |text: &str| serde_json::from_str::<Value>(text).expect("json");
        assert_eq!(fast_text(&v(r#"{"report_version":"1.2"}"#)), None);
        let two = r#"{"mode":"fast","fast_level_asked":3,"fast_level":2}"#;
        assert_eq!(fast_text(&v(two)).as_deref(), Some("fast 2"));
        let off = r#"{"mode":"fast","fast_level_asked":2,"fast_level":null}"#;
        assert_eq!(fast_text(&v(off)).as_deref(), Some("fast off"));
        let source = Source {
            kind: SourceKind::Run,
            path: PathBuf::from("r.json"),
            file: "r.json".into(),
            time: None,
            stale: false,
            fast: fast_text(&v(two)),
        };
        assert_eq!(source.kind_text(), "run, fast 2");
    }

    #[test]
    fn tokens_and_display_names() {
        assert_eq!(token("pad R1.1 x/y"), "pad_R1.1_x_y");
        assert_eq!(display(Path::new("a"), Path::new("a/b/c.json")), "b/c.json");
        assert_eq!(display(Path::new("a"), Path::new("x/c.json")), "c.json");
    }

    #[test]
    fn layout_result_gives_a_total_and_one_check_per_finding() {
        let v: Value = serde_json::from_str(
            r#"{"tool":"kelvin","board_sha256":"x","group":null,
                "findings":[{"kind":"kelvin_asymmetric","item":"R5","message":"shunt R5: taps not symmetric"}]}"#,
        )
        .expect("json");
        let mut checks = Vec::new();
        layout_checks(&v, 0, &mut checks);
        assert_eq!(checks.len(), 2);
        assert_eq!(checks[0].name, "layout.kelvin");
        assert_eq!(checks[0].result, "FAIL");
        assert_eq!(checks[0].limit_text(), "[-, 0] findings");
        assert_eq!(checks[1].name, "layout.kelvin.kelvin_asymmetric.R5");
        assert_eq!(
            checks[1].message.as_deref(),
            Some("shunt R5: taps not symmetric")
        );
    }

    #[test]
    fn emission_result_gives_one_check_per_detector() {
        let v: Value = serde_json::from_str(
            r#"{"tool":"emi","emi_version":"1.0","probe":"meas","limit":{"name":"cispr32-b"},
                "verdicts":[{"detector":"peak","result":"no limit","worst_margin_db":null},
                    {"detector":"qp","result":"PASS","worst_margin_db":3.5},
                    {"detector":"avg","result":"FAIL","worst_margin_db":-1.25}]}"#,
        )
        .expect("json");
        assert!(matches!(classify(v.clone()), Some(Parsed::Emi(_))));
        let mut checks = Vec::new();
        emi_checks(&v, 0, &mut checks);
        let shown: Vec<_> = checks
            .iter()
            .map(|c| {
                (
                    c.name.as_str(),
                    c.value_text.as_str(),
                    c.limit_text(),
                    c.result,
                )
            })
            .collect();
        let limit = || "[0, -] dB".to_owned();
        assert_eq!(
            shown,
            [
                ("emi.meas.peak", "no limit", "-".to_owned(), "-"),
                ("emi.meas.qp", "3.5 dB", limit(), "PASS"),
                ("emi.meas.avg", "-1.25 dB", limit(), "FAIL"),
            ]
        );
        assert_eq!(checks[2].message.as_deref(), Some("limit cispr32-b"));
    }

    #[test]
    fn duplicate_names_get_the_source_stem() {
        let src = |f: &str| Source {
            kind: SourceKind::Run,
            path: PathBuf::from(f),
            file: f.to_owned(),
            time: None,
            stale: false,
            fast: None,
        };
        let sources = vec![src("a.json"), src("b.json")];
        let check = |name: &str, source| Check {
            name: name.to_owned(),
            kind: "max".to_owned(),
            source,
            value: None,
            value_text: String::new(),
            unit: String::new(),
            min: None,
            max: None,
            result: "-",
            message: None,
            excerpt: None,
            waveform: None,
            numeric: true,
        };
        let mut checks = vec![check("v", 0), check("v", 1), check("w", 0)];
        unique_names(&sources, &mut checks);
        let names: Vec<&str> = checks.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["a.v", "b.v", "w"]);
    }
}
