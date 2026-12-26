// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika test <project> [--test <name>]... [--filter <text>] [--netlist <file>]
//! [--library <dir>]... [--ratings <mode>] [--json] [-o <csv>]`: run the `[[tests]]` of
//! the project file, text lines or JSON test report 1.2 (LoHuWiKa#141, #025). Docs:
//! `docs/api/test.md`.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use lohuwika_core::sim::circuit::SimResult;
use lohuwika_libformat::toml::{self, Data, Node, Table};
use lohuwika_libformat::units::{parse_quantity, QuantityError};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{
    load_spice_file, read_spice_file, step_sweep, FlattenOptions, ReadOptions,
};
use lohuwika_spice::parts::LimitViolation;

use crate::comm_cmd;
use crate::csv::{push_g, write_csv};
use crate::outputs::Files;
use crate::pdf_report::project;
use crate::pdf_report::Failure;
use crate::ratings_cmd::{self, Ratings};
use crate::sidecar::{self, Sidecar, TestStimulus};
use crate::{
    parts_cmd, report, step_cmd, usage_error, EXIT_CHECK, EXIT_INPUT, EXIT_OK, EXIT_USAGE,
};

/// Version of the JSON test report.
pub(crate) const TEST_REPORT_VERSION: &str = "1.2";

/// Options of `lohuwika test`.
#[derive(Default)]
struct Options {
    project: String,
    tests: Vec<String>,
    /// `--filter`: tests whose name contains this text, not case sensitive (LoHuWiKa#025).
    filter: Option<String>,
    /// `--netlist`: replaces the key `netlist` of the project file (LoHuWiKa#025).
    netlist: Option<String>,
    json: bool,
    output: Option<String>,
    /// Part libraries (LoHuWiKa#177), as `run --library`.
    libraries: Vec<String>,
    ratings: Ratings,
}

fn parse_args(args: &[String], err: &mut dyn Write) -> Result<Options, i32> {
    let mut o = Options {
        ratings: Ratings::Unset,
        ..Options::default()
    };
    let mut k = 0;
    while k < args.len() {
        let a = args[k].as_str();
        match a {
            "--test" => {
                let Some(name) = args.get(k + 1) else {
                    return Err(usage_error(err, "option --test needs a test name"));
                };
                o.tests.push(name.clone());
                k += 1;
            }
            "--filter" => {
                let Some(text) = args.get(k + 1).filter(|t| !t.is_empty()) else {
                    return Err(usage_error(err, "option --filter needs a text"));
                };
                o.filter = Some(text.clone());
                k += 1;
            }
            "--netlist" => {
                let Some(file) = args.get(k + 1).filter(|t| !t.is_empty()) else {
                    return Err(usage_error(err, "option --netlist needs a file name"));
                };
                o.netlist = Some(file.clone());
                k += 1;
            }
            "--library" => {
                let Some(dir) = args.get(k + 1) else {
                    return Err(usage_error(err, "option --library needs a directory"));
                };
                o.libraries.push(dir.clone());
                k += 1;
            }
            "--ratings" => {
                let Some(mode) = args.get(k + 1).and_then(|v| Ratings::parse(v)) else {
                    return Err(usage_error(
                        err,
                        "option --ratings needs warn, strict or off",
                    ));
                };
                o.ratings = mode;
                k += 1;
            }
            "-o" | "--output" => {
                let Some(file) = args.get(k + 1) else {
                    return Err(usage_error(err, &format!("option {a} needs a file name")));
                };
                o.output = Some(file.clone());
                k += 1;
            }
            "--json" => o.json = true,
            _ if a.starts_with('-') => {
                return Err(usage_error(err, &format!("unknown option '{a}'")))
            }
            _ if o.project.is_empty() => o.project = a.to_owned(),
            _ => return Err(usage_error(err, "more than one project given")),
        }
        k += 1;
    }
    if o.project.is_empty() {
        return Err(usage_error(err, "test needs a project file or folder"));
    }
    if o.filter.is_some() && !o.tests.is_empty() {
        return Err(usage_error(err, "--filter and --test cannot be combined"));
    }
    if o.output.is_some() && o.tests.len() != 1 {
        return Err(coded_usage(err, "E1443", "-o needs exactly one --test"));
    }
    Ok(o)
}

/// `lohuwika: error <code> <text>`, usage hint, exit 2.
fn coded_usage(err: &mut dyn Write, code: &str, text: &str) -> i32 {
    let _ = writeln!(err, "lohuwika: error {code} {text}");
    let _ = writeln!(err, "Run 'lohuwika --help' for usage.");
    EXIT_USAGE
}

/// Quantity kind of a probe or a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Voltage,
    Current,
    Time,
    /// `<device>.<signal>` of a device of the project file (LoHuWiKa#335): the unit is that of
    /// the part.
    Signal,
    /// `{ limit_violations = <n> }` (LoHuWiKa#335): `max` holds `n`.
    Violations,
}

impl Kind {
    fn unit(self) -> &'static str {
        match self {
            Kind::Voltage => "V",
            Kind::Current => "A",
            Kind::Time => "s",
            Kind::Signal | Kind::Violations => "1",
        }
    }
}

/// When an expect entry is checked.
#[derive(Clone, Copy, Debug, PartialEq)]
enum When {
    At(f64),
    Over(f64, f64),
}

/// One entry of `expect`.
#[derive(Debug)]
pub(crate) struct Expect {
    /// As written in the file.
    pub probe: String,
    pub kind: Kind,
    when: When,
    min: Option<f64>,
    max: Option<f64>,
    /// Units of `min` and `max` as written, for [`Kind::Signal`] (empty: none).
    units: [String; 2],
    /// Line and column of `probe` (of the entry for `limit_violations`).
    pub line: usize,
    pub col: usize,
}

/// One `[[tests]]` table.
#[derive(Debug)]
pub(crate) struct Spec {
    pub name: String,
    pub stop: f64,
    pub expect: Vec<Expect>,
    /// `stimulus` of the test (LoHuWiKa#335).
    pub stimulus: Vec<TestStimulus>,
}

/// E1440: a `[[tests]]` table that cannot be read.
#[derive(Debug)]
pub(crate) struct Invalid {
    pub file: String,
    pub line: usize,
    pub problem: String,
}

impl From<Invalid> for Failure {
    fn from(i: Invalid) -> Self {
        Failure {
            lines: vec![format!(
                "lohuwika: error E1440 invalid test in {} line {}: {}",
                i.file, i.line, i.problem
            )],
        }
    }
}

/// E1440 for `file` at `line`.
fn invalid(file: &Path, line: usize, problem: &str) -> Invalid {
    Invalid {
        file: file.display().to_string(),
        line,
        problem: problem.to_owned(),
    }
}

fn line_of(n: &Node) -> usize {
    n.span.start.line
}

/// Value of `text` in the unit of `kind` (SI prefixes allowed). `Err`: the problem text.
fn quantity(text: &str, kind: Kind) -> Result<f64, String> {
    let want = kind.unit();
    let r = parse_quantity(text);
    match r.kind() {
        QuantityError::None => {}
        QuantityError::UnknownUnit => {
            return Err(format!(
                "'{text}' has unknown unit '{}'; expected {want}",
                r.bad_unit
            ))
        }
        QuantityError::Malformed => {
            return Err(format!("'{text}' is not a number with unit {want}"))
        }
    }
    if r.q.unit.is_empty() {
        return Err(format!("'{text}' has no unit; expected {want}"));
    }
    if r.q.unit != want {
        return Err(format!("'{text}' has unit {}; expected {want}", r.q.unit));
    }
    if !r.q.value.is_finite() {
        return Err(format!("'{text}' is not a finite number"));
    }
    Ok(r.q.value)
}

/// String value of an entry, else the problem text.
fn string<'a>(key: &str, n: &'a Node) -> Result<&'a str, String> {
    n.as_str()
        .ok_or_else(|| format!("{key} must be a string, like \"1 ms\""))
}

/// Kind of `v(<node>)` or `i(<device>)`.
fn probe_kind(probe: &str) -> Option<Kind> {
    let b = probe.as_bytes();
    if b.len() < 4 || b[1] != b'(' || b[b.len() - 1] != b')' {
        return None;
    }
    let inner = &probe[2..probe.len() - 1];
    if inner.trim().is_empty() || inner.contains(['(', ')']) {
        return None;
    }
    match b[0] {
        b'v' | b'V' => Some(Kind::Voltage),
        b'i' | b'I' => Some(Kind::Current),
        _ => None,
    }
}

/// `"<t1>..<t2>"`. A bare number before `..` takes the unit of `t2` (`"0..5 s"`).
fn range(text: &str) -> Result<(f64, f64), String> {
    let Some((a, b)) = text.split_once("..") else {
        return Err(format!("over '{text}' must be \"<t1>..<t2>\""));
    };
    let (a, b) = (a.trim(), b.trim());
    let t2 = quantity(b, Kind::Time)?;
    let bare = parse_quantity(a);
    let t1 = if bare.kind() == QuantityError::None && bare.q.unit.is_empty() && !bare.q.has_prefix {
        let suffix = b.trim_start_matches(|c: char| c.is_ascii_digit() || "+-.eE ".contains(c));
        quantity(&format!("{a} {suffix}"), Kind::Time)?
    } else {
        quantity(a, Kind::Time)?
    };
    Ok((t1, t2))
}

/// Read `run = { analysis = "tran", stop = "<time>" }`; returns `stop`.
fn read_run(file: &Path, node: &Node, key_line: usize) -> Result<f64, Invalid> {
    let t = node
        .as_table()
        .ok_or_else(|| invalid(file, key_line, "run must be a table"))?;
    let mut stop = None;
    let mut analysis = false;
    for e in &t.entries {
        let line = e.key_span.start.line;
        match e.key.as_str() {
            "analysis" => {
                let a = string("analysis", &e.value).map_err(|p| invalid(file, line, &p))?;
                if a != "tran" {
                    return Err(invalid(
                        file,
                        line,
                        &format!("analysis '{a}' not supported; only \"tran\""),
                    ));
                }
                analysis = true;
            }
            "stop" => {
                let s = string("stop", &e.value).map_err(|p| invalid(file, line, &p))?;
                let v = quantity(s, Kind::Time).map_err(|p| invalid(file, line, &p))?;
                if v <= 0.0 {
                    return Err(invalid(file, line, &format!("stop '{s}' must be > 0 s")));
                }
                stop = Some(v);
            }
            other => {
                return Err(invalid(
                    file,
                    line,
                    &format!("unknown key '{other}' in run"),
                ))
            }
        }
    }
    if !analysis {
        return Err(invalid(file, key_line, "run needs analysis = \"tran\""));
    }
    stop.ok_or_else(|| invalid(file, key_line, "run needs stop"))
}

/// Time inside `0..stop`, else the problem text.
fn inside(text: &str, t: f64, stop: f64) -> Result<(), String> {
    if t < 0.0 || t > stop {
        let mut s = String::new();
        push_g(&mut s, stop, 6);
        return Err(format!("time '{text}' outside 0..{s} s (run stop)"));
    }
    Ok(())
}

/// Value and unit as written (empty: none) of a limit of a device probe: the unit of the part
/// is known only at the run.
fn signal_quantity(text: &str) -> Result<(f64, String), String> {
    let r = parse_quantity(text);
    match r.kind() {
        QuantityError::None if r.q.value.is_finite() => Ok((r.q.value, r.q.unit)),
        QuantityError::None => Err(format!("'{text}' is not a finite number")),
        QuantityError::UnknownUnit => Err(format!("'{text}' has unknown unit '{}'", r.bad_unit)),
        QuantityError::Malformed => Err(format!("'{text}' is not a number with a unit")),
    }
}

/// A `<device>.<signal>` probe of `e` whose device is not in `devices`: the problem of E1440, the
/// text of a probe of no known form (as before LoHuWiKa#335).
pub(crate) fn unknown_device(e: &Expect, devices: &[String]) -> Option<String> {
    let (device, _) = e.probe.split_once('.')?;
    let known = devices.iter().any(|d| d.eq_ignore_ascii_case(device));
    (e.kind == Kind::Signal && !known)
        .then(|| format!("probe '{}' must be v(<node>) or i(<device>)", e.probe))
}

/// `<device>.<signal>`: two names joined by one dot (LoHuWiKa#335).
pub(crate) fn is_device_probe(probe: &str) -> bool {
    let name = |s: &str| {
        let mut c = s.chars();
        c.next()
            .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
            && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
    };
    probe
        .split_once('.')
        .is_some_and(|(d, s)| name(d) && name(s))
}

/// `{ limit_violations = <n> }` (LoHuWiKa#335).
fn read_violations(file: &Path, t: &Table, entry_line: usize) -> Result<Expect, Invalid> {
    let e = t.entry("limit_violations").expect("caller checked the key");
    let line = e.key_span.start.line;
    if let Some(other) = t.entries.iter().find(|x| x.key != "limit_violations") {
        return Err(invalid(
            file,
            other.key_span.start.line,
            &format!(
                "limit_violations stands alone; unknown key '{}' next to it",
                other.key
            ),
        ));
    }
    let n = e
        .value
        .as_i64()
        .filter(|n| *n >= 0)
        .ok_or_else(|| invalid(file, line, "limit_violations must be a whole number >= 0"))?;
    Ok(Expect {
        probe: "limit_violations".to_owned(),
        kind: Kind::Violations,
        when: When::At(0.0),
        min: None,
        max: Some(n as f64),
        units: Default::default(),
        line: entry_line,
        col: e.key_span.start.col,
    })
}

/// Read one entry of `expect`.
fn read_expect(file: &Path, node: &Node, stop: f64) -> Result<Expect, Invalid> {
    let entry_line = line_of(node);
    let t = node
        .as_table()
        .ok_or_else(|| invalid(file, entry_line, "expect entry must be a table"))?;
    if t.contains("limit_violations") {
        return read_violations(file, t, entry_line);
    }
    for e in &t.entries {
        if !["probe", "at", "over", "min", "max"].contains(&e.key.as_str()) {
            return Err(invalid(
                file,
                e.key_span.start.line,
                &format!("unknown key '{}' in expect entry", e.key),
            ));
        }
    }
    let probe_entry = t
        .entry("probe")
        .ok_or_else(|| invalid(file, entry_line, "expect entry needs probe"))?;
    let line = probe_entry.key_span.start.line;
    let probe = string("probe", &probe_entry.value).map_err(|p| invalid(file, line, &p))?;
    let col = probe_entry.key_span.start.col;
    let signal = is_device_probe(probe).then_some(Kind::Signal);
    let kind = probe_kind(probe).or(signal).ok_or_else(|| {
        invalid(
            file,
            line,
            &format!("probe '{probe}' must be v(<node>) or i(<device>)"),
        )
    })?;
    let when = match (t.entry("at"), t.entry("over")) {
        (Some(_), Some(_)) => {
            return Err(invalid(
                file,
                entry_line,
                "expect entry has both at and over; give one",
            ))
        }
        (None, None) => {
            return Err(invalid(file, entry_line, "expect entry needs at or over"));
        }
        (Some(e), None) => {
            let line = e.key_span.start.line;
            let s = string("at", &e.value).map_err(|p| invalid(file, line, &p))?;
            let v = quantity(s, Kind::Time).map_err(|p| invalid(file, line, &p))?;
            inside(s, v, stop).map_err(|p| invalid(file, line, &p))?;
            When::At(v)
        }
        (None, Some(e)) => {
            let line = e.key_span.start.line;
            let s = string("over", &e.value).map_err(|p| invalid(file, line, &p))?;
            let (t1, t2) = range(s).map_err(|p| invalid(file, line, &p))?;
            if t1 >= t2 {
                return Err(invalid(
                    file,
                    line,
                    &format!("over '{s}': start must be before end"),
                ));
            }
            inside(s, t1, stop)
                .and_then(|()| inside(s, t2, stop))
                .map_err(|p| invalid(file, line, &p))?;
            When::Over(t1, t2)
        }
    };
    let mut units: [String; 2] = Default::default();
    let mut limit = |key: &str| -> Result<Option<f64>, Invalid> {
        let Some(e) = t.entry(key) else {
            return Ok(None);
        };
        let line = e.key_span.start.line;
        let s = string(key, &e.value).map_err(|p| invalid(file, line, &p))?;
        if kind == Kind::Signal {
            let (v, unit) =
                signal_quantity(s).map_err(|p| invalid(file, line, &format!("{key} {p}")))?;
            units[usize::from(key == "max")] = unit;
            return Ok(Some(v));
        }
        quantity(s, kind)
            .map(Some)
            .map_err(|p| invalid(file, line, &format!("{key} {p}")))
    };
    let min = limit("min")?;
    let max = limit("max")?;
    match (min, max) {
        (None, None) => return Err(invalid(file, entry_line, "expect entry needs min or max")),
        (Some(a), Some(b)) if a > b => {
            return Err(invalid(file, entry_line, "min is greater than max"));
        }
        _ => {}
    }
    Ok(Expect {
        probe: probe.to_owned(),
        kind,
        when,
        min,
        max,
        units,
        line,
        col,
    })
}

/// `stimulus = { "<device>.<drive>" = "<mode> <arguments>" }` of test number `index`.
fn read_stimulus(
    file: &Path,
    e: &toml::Entry,
    name: &str,
    index: usize,
) -> Result<Vec<TestStimulus>, Invalid> {
    let line = e.key_span.start.line;
    let t = e
        .value
        .as_table()
        .ok_or_else(|| invalid(file, line, "stimulus must be a table"))?;
    let mut out = Vec::new();
    for s in &t.entries {
        let line = s.key_span.start.line;
        let text = s.value.as_str().ok_or_else(|| {
            invalid(
                file,
                line,
                &format!("stimulus '{}' must be a string with a .stim mode", s.key),
            )
        })?;
        out.push(TestStimulus {
            test: name.to_owned(),
            target: s.key.clone(),
            text: text.to_owned(),
            line,
            col: s.key_span.start.col,
            key: format!("tests[{index}].stimulus.{}", s.key),
        });
    }
    Ok(out)
}

/// Read one `[[tests]]` table; `seen`: names of the tests before it.
pub(crate) fn read_test(file: &Path, node: &Node, seen: &[Spec]) -> Result<Spec, Invalid> {
    let head = line_of(node);
    let t: &Table = node
        .as_table()
        .ok_or_else(|| invalid(file, head, "tests must be [[tests]] tables"))?;
    for e in &t.entries {
        if !["name", "run", "expect", "stimulus"].contains(&e.key.as_str()) {
            return Err(invalid(
                file,
                e.key_span.start.line,
                &format!("unknown key '{}'", e.key),
            ));
        }
    }
    let name_entry = t
        .entry("name")
        .ok_or_else(|| invalid(file, head, "test has no name"))?;
    let line = name_entry.key_span.start.line;
    let name = name_entry
        .value
        .as_str()
        .ok_or_else(|| invalid(file, line, "name must be a string"))?;
    if name.trim().is_empty() {
        return Err(invalid(file, line, "name must not be empty"));
    }
    if seen.iter().any(|s| s.name == name) {
        return Err(invalid(
            file,
            line,
            &format!("test name '{name}' given twice"),
        ));
    }
    let run = t
        .entry("run")
        .ok_or_else(|| invalid(file, head, &format!("test '{name}' needs run")))?;
    let stop = read_run(file, &run.value, run.key_span.start.line)?;
    let expect = t
        .entry("expect")
        .ok_or_else(|| invalid(file, head, &format!("test '{name}' needs expect")))?;
    let line = expect.key_span.start.line;
    let items = expect
        .value
        .as_array()
        .ok_or_else(|| invalid(file, line, "expect must be a list of tables"))?;
    if items.is_empty() {
        return Err(invalid(file, line, "expect must not be empty"));
    }
    let expect = items
        .iter()
        .map(|n| read_expect(file, n, stop))
        .collect::<Result<Vec<_>, _>>()?;
    let stimulus = match t.entry("stimulus") {
        Some(e) => read_stimulus(file, e, name, seen.len())?,
        None => Vec::new(),
    };
    Ok(Spec {
        name: name.to_owned(),
        stop,
        expect,
        stimulus,
    })
}

/// All `[[tests]]` of the project file, in file order.
fn read_tests(file: &Path) -> Result<Vec<Spec>, Failure> {
    let bytes = std::fs::read(file).map_err(|e| {
        Failure::code(
            "E1303",
            format!("cannot read project '{}': {e}", file.display()),
        )
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let doc = toml::parse(&text).map_err(|e| {
        Failure::code(
            "E1304",
            format!(
                "invalid project file {}:{}: {}",
                file.display(),
                e.pos.line,
                e.message
            ),
        )
    })?;
    let Some(entry) = doc.entry("tests") else {
        return Ok(Vec::new());
    };
    let line = entry.key_span.start.line;
    let Data::Array(items) = &entry.value.data else {
        return Err(invalid(file, line, "tests must be [[tests]] tables").into());
    };
    let mut specs: Vec<Spec> = Vec::with_capacity(items.len());
    for n in items {
        let s = read_test(file, n, &specs)?;
        specs.push(s);
    }
    Ok(specs)
}

/// The failing check of a test.
#[derive(Debug)]
struct Failed {
    check: String,
    probe: String,
    value: f64,
    unit: String,
    time: f64,
    /// The limit the check breaks, in `unit` (NaN: not a number); since report 1.2.
    limit: f64,
}

/// Result of one test.
#[derive(Debug)]
enum Status {
    Pass,
    Fail(Failed),
    /// `<code> <text>`.
    Error(String),
}

/// Column of `probe` in `r`: node voltage (index into `volts`) or probed current.
#[derive(Clone, Copy)]
pub(crate) enum Column {
    Volt(usize),
    Amp(usize),
}

/// Column name of a probe. A device of the project file is instance `X<device>`
/// (LoHuWiKa#335): `fan.speed` is `s(xfan.speed)`, `i(fan.v12)` is `i(xfan.v12)`.
pub(crate) fn column_name(e: &Expect, devices: &[String]) -> String {
    let is_device = |d: &str| devices.iter().any(|x| x.eq_ignore_ascii_case(d));
    match e.kind {
        Kind::Signal => format!("s(x{})", e.probe.to_ascii_lowercase()),
        Kind::Voltage | Kind::Current => {
            let inner = &e.probe[2..e.probe.len() - 1];
            match inner.split_once('.') {
                Some((d, rest)) if is_device(d) => {
                    format!("{}(x{d}.{rest})", &e.probe[..1]).to_ascii_lowercase()
                }
                _ => e.probe.clone(),
            }
        }
        Kind::Time | Kind::Violations => e.probe.clone(),
    }
}

/// `i(x<device>.<pin>)` of a probe of a pin current of a device (LoHuWiKa#335).
pub(crate) fn pin_current(e: &Expect, devices: &[String]) -> Option<String> {
    let name = column_name(e, devices);
    (e.kind == Kind::Current && name != e.probe).then_some(name)
}

pub(crate) fn column(r: &SimResult, e: &Expect, devices: &[String]) -> Option<Column> {
    let name = column_name(e, devices);
    match e.kind {
        Kind::Voltage => r
            .nodes
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, n)| format!("v({n})").eq_ignore_ascii_case(&name))
            .map(|(k, _)| Column::Volt(k)),
        Kind::Current | Kind::Signal => r
            .currents
            .iter()
            .position(|c| c.eq_ignore_ascii_case(&name))
            .map(Column::Amp),
        // Not a column: the count of violated limits.
        Kind::Violations => Some(Column::Amp(usize::MAX)),
        Kind::Time => None,
    }
}

/// E1525 when a limit of a device probe is not in the unit of its signal `unit`.
pub(crate) fn unit_problem(e: &Expect, unit: &str, test: &str) -> Option<String> {
    if e.kind != Kind::Signal {
        return None;
    }
    for (key, given) in ["min", "max"].iter().zip(&e.units) {
        let set = if *key == "min" { e.min } else { e.max };
        if set.is_none() {
            continue;
        }
        let fits = given == unit || (given.is_empty() && unit == "1");
        if !fits {
            let found = if given.is_empty() {
                "has no unit".to_owned()
            } else {
                format!("is in {given}")
            };
            return Some(format!(
                "E1525 probe '{}' is in {unit}; {key} {found}, in test '{test}'",
                e.probe
            ));
        }
    }
    None
}

fn sample(r: &SimResult, c: Column, k: usize) -> f64 {
    let s = &r.samples[k];
    match c {
        Column::Volt(i) => s.volts.get(i).copied().unwrap_or(f64::NAN),
        Column::Amp(i) => s.amps.get(i).copied().unwrap_or(f64::NAN),
    }
}

/// Value of column `c` at `t`, linear between the samples around `t`.
fn value_at(r: &SimResult, c: Column, t: f64) -> f64 {
    let n = r.samples.len();
    if n == 0 {
        return f64::NAN;
    }
    let Some(k) = r.samples.iter().position(|s| s.time >= t) else {
        return sample(r, c, n - 1);
    };
    let (t1, y1) = (r.samples[k].time, sample(r, c, k));
    if k == 0 || t1 == t {
        return y1;
    }
    let (t0, y0) = (r.samples[k - 1].time, sample(r, c, k - 1));
    if t1 <= t0 {
        return y1;
    }
    y0 + (t - t0) / (t1 - t0) * (y1 - y0)
}

/// `Some("min")` or `Some("max")` when `v` is outside the limits of `e` (NaN fails).
fn violated(e: &Expect, v: f64) -> Option<&'static str> {
    if let Some(min) = e.min {
        if v.is_nan() || v < min {
            return Some("min");
        }
    }
    if let Some(max) = e.max {
        if v.is_nan() || v > max {
            return Some("max");
        }
    }
    None
}

/// First failing check of `e`, if any.
fn check(r: &SimResult, c: Column, e: &Expect) -> Option<Failed> {
    let failed = |which: &str, value: f64, time: f64| Failed {
        check: format!("{} {which}", e.probe),
        probe: e.probe.clone(),
        value,
        unit: e.kind.unit().to_owned(),
        time,
        limit: if which == "min" { e.min } else { e.max }.unwrap_or(f64::NAN),
    };
    match e.when {
        When::At(t) => {
            let v = value_at(r, c, t);
            violated(e, v).map(|w| failed(w, v, t))
        }
        When::Over(t1, t2) => {
            let mut any = false;
            for (k, s) in r.samples.iter().enumerate() {
                if s.time < t1 || s.time > t2 {
                    continue;
                }
                any = true;
                let v = sample(r, c, k);
                if let Some(w) = violated(e, v) {
                    return Some(failed(w, v, s.time));
                }
            }
            if any {
                return None;
            }
            // No sample inside the window: the value at its start counts.
            let v = value_at(r, c, t1);
            violated(e, v).map(|w| failed(w, v, t1))
        }
    }
}

/// A violated limit of a library part as the failing check of a test.
fn limit_failed(v: &LimitViolation) -> Failed {
    let probe = format!("{} {}", v.instance, v.name);
    Failed {
        check: format!("{probe} {}", if v.below { "min" } else { "max" }),
        probe,
        value: v.worst,
        unit: v.unit.clone(),
        time: v.first,
        limit: v.limit,
    }
}

/// Result of a test and the violated limits of its library parts; `None`: not checked.
type Tested = (Status, Option<Vec<LimitViolation>>);

/// `{ limit_violations = <n> }` fails with more than `n` violated limits.
fn violations_failed(e: &Expect, violated: &[LimitViolation]) -> Option<Failed> {
    let n = violated.len() as f64;
    if e.max.is_some_and(|max| n <= max) {
        return None;
    }
    let time = violated
        .iter()
        .map(|v| v.first)
        .fold(f64::INFINITY, f64::min);
    Some(Failed {
        check: "limit_violations max".to_owned(),
        probe: "limit_violations".to_owned(),
        value: n,
        unit: "1".to_owned(),
        time,
        limit: e.max.unwrap_or(f64::NAN),
    })
}

/// Simulate `netlist` up to the test's stop and check it. The CSV of `-o` is written only for
/// pass and fail.
fn run_test(
    netlist: &Path,
    spec: &Spec,
    o: &Options,
    devices: &[String],
    err: &mut dyn Write,
) -> Tested {
    let mut limits = None;
    let status = run_checks(netlist, spec, o, devices, &mut limits, err);
    (status, limits)
}

/// The simulation of `netlist` for a run up to `stop`; `Err`: the test status.
fn import(path: &str, stop: f64, o: &Options, err: &mut dyn Write) -> Result<Simulation, Status> {
    let opt = ImportOptions {
        stop: Some(stop),
        ..ImportOptions::default()
    };
    let failed = |errors: Vec<(String, String)>| {
        let parts: Vec<String> = errors.iter().map(|(c, t)| format!("{c} {t}")).collect();
        Status::Error(parts.join("; "))
    };
    if !o.libraries.is_empty() {
        return parts_cmd::build(path, &o.libraries, &opt, err).map_err(|r| failed(r.errors));
    }
    let flat = load_spice_file(path, &ReadOptions::default(), &FlattenOptions::default());
    build_simulation(&flat, &opt).map_err(|e| {
        let mut errors = Vec::new();
        for d in e.diagnostics() {
            let _ = writeln!(err, "{}", d.format());
            errors.push(report::diagnostic(d));
        }
        if errors.is_empty() {
            errors.push((report::INPUT.to_owned(), e.to_string()));
        }
        failed(errors)
    })
}

/// A netlist with `.step` is an error: the test would see only the value of its `.param`
/// (LoHuWiKa#317).
fn refuse_steps(path: &str, err: &mut dyn Write) -> Result<(), Status> {
    let (code, loc, text) = match step_sweep(&read_spice_file(path, &ReadOptions::default())) {
        Ok(None) => return Ok(()),
        Ok(Some(sweep)) => {
            let loc = sweep.locs[0].clone();
            let text = format!(
                ".step in line {}: lohuwika test does not run steps; use lohuwika run with .check",
                loc.line
            );
            (report::INPUT, loc, text)
        }
        Err(e) => (e.code, e.loc, e.message),
    };
    step_cmd::refused(err, code, &loc.file, loc.line, &text);
    Err(Status::Error(format!("{code} {text}")))
}

fn run_checks(
    netlist: &Path,
    spec: &Spec,
    o: &Options,
    devices: &[String],
    limits: &mut Option<Vec<LimitViolation>>,
    err: &mut dyn Write,
) -> Status {
    let path = netlist.display().to_string();
    if File::open(netlist).is_err() {
        let _ = writeln!(err, "lohuwika: error: cannot read '{path}'");
        return Status::Error(format!("{} cannot read '{path}'", report::INPUT));
    }
    if let Err(status) = refuse_steps(&path, err) {
        return status;
    }
    let mut simulation = match import(&path, spec.stop, o, err) {
        Ok(s) => s,
        Err(status) => return status,
    };
    for e in &spec.expect {
        if let Some(pin) = pin_current(e, devices) {
            if let Err(p) = simulation.add_pin_current(&pin) {
                return Status::Error(format!("{} {}", p.code, p.message));
            }
        }
    }
    for w in &simulation.warnings {
        let _ = writeln!(err, "{}", w.format_with("warning"));
    }
    if !simulation.transient {
        let text = format!("{path}: no .tran directive; lohuwika test needs it for the steps");
        let _ = writeln!(err, "lohuwika: error {} {text}", report::INPUT);
        return Status::Error(format!("{} {text}", report::INPUT));
    }
    let mut warning = String::new();
    let run = simulation
        .circuit
        .run_with_warning(&simulation.settings, &mut warning);
    crate::print_warnings(err, &format!("{}: ", spec.name), &warning);
    let result = match run {
        Ok(r) => r,
        Err(e) => {
            ratings_cmd::before_failure(o.ratings, &simulation, err);
            let _ = writeln!(err, "{path}: error: simulation failed: {}", e.message());
            return Status::Error(format!(
                "{} simulation failed: {}",
                report::RUN,
                e.message()
            ));
        }
    };
    crate::print_notices(err, &format!("{}: ", spec.name), &result.notices);
    let found = ratings_cmd::found(o.ratings.check(&simulation), None, &result);
    ratings_cmd::clamp_lines(&found.clamps, err);
    *limits = found.limits;
    let violated = limits.as_deref().unwrap_or_default();
    o.ratings.limit_lines(violated, err);
    let links = &result.link_violations;
    comm_cmd::report(links, false, EXIT_OK, &mut Vec::new(), err);
    let links = links.clone();
    let result = simulation.shown(&result);
    let mut columns = Vec::with_capacity(spec.expect.len());
    let mut units = Vec::with_capacity(spec.expect.len());
    for e in &spec.expect {
        match column(&result, e, devices) {
            Some(c) => columns.push(c),
            None => {
                return Status::Error(format!(
                    "E1442 unknown probe '{}' in test '{}'",
                    e.probe, spec.name
                ))
            }
        }
        let name = column_name(e, devices);
        let unit = simulation.parts.as_ref().and_then(|v| v.signal_unit(&name));
        let unit = unit.unwrap_or("1").to_owned();
        if let Some(text) = unit_problem(e, &unit, &spec.name) {
            return Status::Error(text);
        }
        units.push(unit);
    }
    if !links.is_empty() {
        return Status::Error(format!("E0800 {}", comm_cmd::failed(links.len())));
    }
    // With `limit_violations` the count of violated limits replaces the default check.
    let counted = spec.expect.iter().any(|e| e.kind == Kind::Violations);
    let status = spec
        .expect
        .iter()
        .zip(&columns)
        .zip(&units)
        .find_map(|((e, c), unit)| match e.kind {
            Kind::Violations => violations_failed(e, violated),
            Kind::Signal => check(&result, *c, e).map(|f| Failed {
                unit: unit.clone(),
                ..f
            }),
            _ => check(&result, *c, e),
        })
        .or_else(|| {
            let first = violated
                .first()
                .filter(|_| o.ratings != Ratings::Warn && !counted);
            first.map(limit_failed)
        })
        .map_or(Status::Pass, Status::Fail);
    if let Some(file) = &o.output {
        let written = File::create(file).and_then(|f| {
            let mut w = BufWriter::new(f);
            write_csv(&result, simulation.start, &mut w)?;
            w.flush()
        });
        if written.is_err() {
            let _ = writeln!(err, "lohuwika: error: cannot write '{file}'");
            return Status::Error(format!("{} cannot write '{file}'", report::RUN));
        }
    }
    status
}

/// Number for the text lines: `%.<digits>g`.
fn g(v: f64, digits: i32) -> String {
    let mut s = String::new();
    push_g(&mut s, v, digits);
    s
}

/// JSON number (`null` for NaN and infinity).
fn json_num(v: f64) -> String {
    serde_json::to_string(&v).unwrap_or_else(|_| "null".to_owned())
}

fn json_str(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned())
}

/// One entry of `tests[]` of the JSON report (keys in the order of the spec).
fn json_entry(name: &str, (status, limits): &Tested, ms: u128) -> String {
    let head = format!("{{\"name\":{},\"status\":", json_str(name));
    let mut entry = match status {
        Status::Pass => format!("{head}\"pass\",\"duration_ms\":{ms},\"failure\":null}}"),
        Status::Fail(f) => format!(
            "{head}\"fail\",\"duration_ms\":{ms},\"failure\":{{\"check\":{},\"probe\":{},\
             \"value\":{},\"unit\":{},\"time\":{},\"limit\":{}}}}}",
            json_str(&f.check),
            json_str(&f.probe),
            json_num(f.value),
            json_str(&f.unit),
            json_num(f.time),
            json_num(f.limit)
        ),
        Status::Error(m) => format!(
            "{head}\"error\",\"duration_ms\":{ms},\"failure\":null,\"message\":{}}}",
            json_str(m)
        ),
    };
    // Only with library parts that declare limits (LoHuWiKa#177).
    if let Some(limits) = limits {
        let list: serde_json::Value = limits.iter().map(report::limit_json).collect();
        entry.pop();
        entry.push_str(&format!(",\"limits\":{list}}}"));
    }
    entry
}

/// Devices, stimuli, sweep and tolerance of the project file `file` (LoHuWiKa#335). Problems:
/// all of them on `err`, exit 1, no test runs. With sweep or tolerance one `notice:` line: the
/// tests run once with nominal values.
fn read_sidecar(
    file: &Path,
    netlist: &Path,
    specs: &[Spec],
    libraries: &[String],
    err: &mut dyn Write,
) -> Result<Sidecar, i32> {
    let fail = |err: &mut dyn Write, problems: &[sidecar::Problem]| {
        for p in problems {
            let _ = writeln!(err, "{}", p.text());
        }
        EXIT_INPUT
    };
    let doc = sidecar::parse(file).map_err(|p| fail(err, &[p]))?;
    let stimuli: Vec<TestStimulus> = specs.iter().flat_map(|s| s.stimulus.clone()).collect();
    let needs = ["devices", "sweep", "tolerance"]
        .iter()
        .any(|k| doc.contains(k));
    let mut problems = Vec::new();
    let library = if needs || !stimuli.is_empty() {
        sidecar::library(libraries, &mut problems)
    } else {
        None
    };
    let read = sidecar::read(
        file,
        &doc,
        Some(netlist),
        library.as_ref(),
        !libraries.is_empty(),
        &stimuli,
    );
    match read {
        Ok(s) if problems.is_empty() => {
            let mut parts = Vec::new();
            if s.sweep_line.is_some() {
                parts.push("[[sweep]]");
            }
            if s.tolerance_line.is_some() {
                parts.push("[tolerance]");
            }
            if !parts.is_empty() {
                let _ = writeln!(
                    err,
                    "notice: lohuwika test runs every test once with nominal values and does not use {} of {}",
                    parts.join(" and "),
                    file.display()
                );
            }
            Ok(s)
        }
        Ok(_) => Err(fail(err, &problems)),
        Err(more) => {
            problems.extend(more);
            Err(fail(err, &problems))
        }
    }
}

/// The `test` command.
pub(crate) fn test_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let o = match parse_args(args, err) {
        Ok(o) => o,
        Err(code) => return code,
    };
    let fail = |err: &mut dyn Write, f: &Failure| {
        for l in &f.lines {
            let _ = writeln!(err, "{l}");
        }
        EXIT_INPUT
    };
    let p = match project::load(&o.project) {
        Ok(p) => p,
        Err(f) => return fail(err, &f),
    };
    let Some(file) = p.file.clone() else {
        let f = Failure::code(
            "E1303",
            format!(
                "cannot read project '{}': no project file (*{})",
                o.project,
                project::PROJECT_SUFFIX
            ),
        );
        return fail(err, &f);
    };
    let specs = match read_tests(&file) {
        Ok(s) => s,
        Err(f) => return fail(err, &f),
    };
    let comm = match comm_cmd::read(&file) {
        Ok(list) => list,
        Err(f) => return fail(err, &f),
    };
    if let Some(bad) = o
        .tests
        .iter()
        .find(|t| !specs.iter().any(|s| &s.name == *t))
    {
        return coded_usage(err, "E1441", &format!("unknown test '{bad}'"));
    }
    let filter = o.filter.as_deref().map(str::to_lowercase);
    let chosen: Vec<&Spec> = specs
        .iter()
        .filter(|s| o.tests.is_empty() || o.tests.contains(&s.name))
        .filter(|s| {
            filter
                .as_deref()
                .map_or(true, |f| s.name.to_lowercase().contains(f))
        })
        .collect();
    if chosen.is_empty() {
        if o.json {
            let _ = writeln!(
                out,
                "{{\"test_report_version\":\"{TEST_REPORT_VERSION}\",\"tests\":[]}}"
            );
        } else if let (Some(f), false) = (&o.filter, specs.is_empty()) {
            let _ = writeln!(out, "no test name contains '{f}' in {}", file.display());
        } else {
            let _ = writeln!(out, "no [[tests]] in {}", file.display());
        }
        return EXIT_OK;
    }
    let netlist = o
        .netlist
        .as_ref()
        .map(PathBuf::from)
        .or_else(|| p.netlist.clone());
    let Some(netlist) = netlist else {
        let f = Failure::code(
            "E1304",
            format!(
                "invalid project file {}:1: no netlist; [[tests]] need the key netlist",
                file.display()
            ),
        );
        return fail(err, &f);
    };
    let files = Files::default()
        .output("-o", o.output.as_deref().unwrap_or_default())
        .input("the project file", &file)
        .netlist(&netlist.display().to_string(), &o.libraries);
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    let sidecar = match read_sidecar(&file, &netlist, &specs, &o.libraries, err) {
        Ok(s) => s,
        Err(code) => return code,
    };
    let devices: Vec<String> = sidecar.devices.iter().map(|d| d.name.clone()).collect();
    for e in specs.iter().flat_map(|s| &s.expect) {
        if let Some(problem) = unknown_device(e, &devices) {
            return fail(err, &invalid(&file, e.line, &problem).into());
        }
    }
    comm_cmd::print(&comm, err);
    let (mut passed, mut failed, mut errors) = (0, 0, 0);
    let mut entries = Vec::with_capacity(chosen.len());
    let shown = netlist.display().to_string();
    for spec in chosen {
        let started = Instant::now();
        let tested = if sidecar.adds_lines() || !spec.stimulus.is_empty() {
            let lines = sidecar.lines(&shown, Some(&spec.name));
            lohuwika_spice::netlist::with_project_lines(lines, || {
                run_test(&netlist, spec, &o, &devices, err)
            })
        } else {
            run_test(&netlist, spec, &o, &devices, err)
        };
        let ms = started.elapsed().as_millis();
        let status = &tested.0;
        match status {
            Status::Pass => passed += 1,
            Status::Fail(_) => failed += 1,
            Status::Error(_) => errors += 1,
        }
        if o.json {
            entries.push(json_entry(&spec.name, &tested, ms));
            continue;
        }
        let line = match status {
            Status::Pass => format!("PASS {} ({ms} ms)", spec.name),
            Status::Fail(f) => format!(
                "FAIL {}: {} = {} {} at {} s ({ms} ms)",
                spec.name,
                f.check,
                g(f.value, 3),
                f.unit,
                g(f.time, 6)
            ),
            Status::Error(m) => format!("ERROR {}: {m}", spec.name),
        };
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
    if o.json {
        // Only with changed timing tolerances (LoHuWiKa#041).
        let mut overrides = String::new();
        if !comm.is_empty() {
            let list: serde_json::Value = comm.iter().map(comm_cmd::Override::json).collect();
            overrides = format!(",\"comm_overrides\":{list}");
        }
        let _ = writeln!(
            out,
            "{{\"test_report_version\":\"{TEST_REPORT_VERSION}\",\"tests\":[{}]{overrides}}}",
            entries.join(",")
        );
    } else {
        for c in &comm {
            let _ = writeln!(out, "{}", c.notice());
        }
        let _ = writeln!(out, "{passed} passed, {failed} failed, {errors} errors");
    }
    if errors > 0 {
        EXIT_INPUT
    } else if failed > 0 {
        EXIT_CHECK
    } else {
        EXIT_OK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_names() {
        assert_eq!(probe_kind("v(out)"), Some(Kind::Voltage));
        assert_eq!(probe_kind("I(V1)"), Some(Kind::Current));
        for bad in ["v()", "x(out)", "v(out", "vout", "v(a(b))", "fan.speed"] {
            assert_eq!(probe_kind(bad), None, "{bad}");
        }
    }

    #[test]
    fn quantities_need_the_unit() {
        assert_eq!(quantity("4 ms", Kind::Time), Ok(4e-3));
        assert_eq!(quantity("980 mV", Kind::Voltage), Ok(0.98));
        assert_eq!(
            quantity("0.98", Kind::Voltage),
            Err("'0.98' has no unit; expected V".to_owned())
        );
        assert_eq!(
            quantity("0.98 A", Kind::Voltage),
            Err("'0.98 A' has unit A; expected V".to_owned())
        );
        assert_eq!(
            quantity("x V", Kind::Voltage),
            Err("'x V' is not a number with unit V".to_owned())
        );
    }

    #[test]
    fn ranges() {
        assert_eq!(range("4 ms..5 ms"), Ok((4e-3, 5e-3)));
        assert_eq!(range("0..5 s"), Ok((0.0, 5.0)));
        assert_eq!(range("1..2 ms"), Ok((1e-3, 2e-3)));
        assert_eq!(
            range("4 ms"),
            Err("over '4 ms' must be \"<t1>..<t2>\"".to_owned())
        );
        assert_eq!(range("0..5"), Err("'5' has no unit; expected s".to_owned()));
    }
}
