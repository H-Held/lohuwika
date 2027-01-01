// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Timing tolerance of communication links (LoHuWiKa#041): `lohuwika comm check`,
//! `[[comm_tolerance]]` of the project file, violations of a run and `--strict`. Docs:
//! `docs/api/comm-tolerance.md`.

use std::io::Write;
use std::path::Path;

use lohuwika_core::comm::{Limit, LinkViolation, Rule};
use lohuwika_libformat::comm::{Limit as Row, Tolerances, Unit};
use lohuwika_libformat::toml::{self, Data, Node, Table};
use serde_json::{json, Value};

use crate::measure_cmd::{num, write_table};
use crate::pdf_report::Failure;
use crate::{cache, usage_error, EXIT_CHECK, EXIT_INPUT, EXIT_OK};

/// Table of the project file.
const KEY: &str = "comm_tolerance";

/// `4.0 %`, `0.25 %`, `400000 Hz`.
fn shown(value: f64, unit: &str) -> String {
    match unit {
        "Hz" => format!("{value} {unit}"),
        _ => format!("{value:?} {unit}"),
    }
}

/// Limit as in the messages; `none` when the table has no value.
fn shown_row(limit: Row, unit: Unit) -> String {
    match limit {
        Row::Value(v) => shown(v, unit.name()),
        Row::Part => "limit of the receiving part".to_owned(),
        Row::Missing => "none".to_owned(),
    }
}

/// One `[[comm_tolerance]]` of a project file, checked against the default table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Override {
    protocol: String,
    mode: String,
    limit: f64,
    unit: Unit,
    old: Row,
    hard: Option<f64>,
    reason: String,
}

impl Override {
    /// The line that every run prints.
    pub(crate) fn notice(&self) -> String {
        format!(
            "notice: tolerance for {} {} changed by user: {} -> {} (reason: {})",
            self.protocol,
            self.mode,
            shown_row(self.old, self.unit),
            shown(self.limit, self.unit.name()),
            self.reason
        )
    }

    fn warning(&self) -> Option<String> {
        let hard = self.hard.filter(|h| self.limit > *h)?;
        let (unit, p, m) = (self.unit.name(), &self.protocol, &self.mode);
        Some(format!(
            "warning: {p} {m} limit {} is above the physical limit {}; frames will fail",
            shown(self.limit, unit),
            shown(hard, unit)
        ))
    }

    /// Entry of `comm_overrides` in the JSON reports.
    pub(crate) fn json(&self) -> Value {
        json!({
            "protocol": self.protocol,
            "mode": self.mode,
            "unit": self.unit.name(),
            "old": match self.old {
                Row::Value(v) => Some(v),
                Row::Part | Row::Missing => None,
            },
            "new": self.limit,
            "reason": self.reason,
        })
    }
}

/// Print the notices and warnings of `list`.
pub(crate) fn print(list: &[Override], err: &mut dyn Write) {
    for o in list {
        let _ = writeln!(err, "{}", o.notice());
        if let Some(w) = o.warning() {
            let _ = writeln!(err, "{w}");
        }
    }
}

fn unknown(table: &Tolerances, protocol: &str, mode: &str) -> Failure {
    let known = table.known();
    Failure::code(
        "E0802",
        format!("unknown protocol '{protocol}' or mode '{mode}'; known: {known}"),
    )
}

fn invalid(file: &Path, line: usize, problem: &str) -> Failure {
    let file = file.display();
    Failure::code(
        "E1304",
        format!("invalid project file {file}:{line}: {problem}"),
    )
}

/// The `[[comm_tolerance]]` tables of the project file `file`.
pub(crate) fn read(file: &Path) -> Result<Vec<Override>, Failure> {
    let bytes = std::fs::read(file).map_err(|e| {
        let file = file.display();
        Failure::code("E1303", format!("cannot read project '{file}': {e}"))
    })?;
    let doc = toml::parse(&String::from_utf8_lossy(&bytes))
        .map_err(|e| invalid(file, e.pos.line, &e.message))?;
    let Some(entry) = doc.entry(KEY) else {
        return Ok(Vec::new());
    };
    let tables = || match &entry.value.data {
        Data::Array(items) => items.iter().map(Node::as_table).collect::<Option<Vec<_>>>(),
        _ => None,
    };
    let line = entry.key_span.start.line;
    let tables = tables().ok_or_else(|| {
        invalid(
            file,
            line,
            "comm_tolerance must be [[comm_tolerance]] tables",
        )
    })?;
    let known = Tolerances::builtin();
    let mut list: Vec<Override> = Vec::new();
    for t in tables {
        let o = read_one(file, t, &known)?;
        let same = |q: &Override| q.protocol == o.protocol && q.mode == o.mode;
        if list.iter().any(same) {
            let text = format!("tolerance for {} {} given twice", o.protocol, o.mode);
            return Err(invalid(file, t.span.start.line, &text));
        }
        list.push(o);
    }
    Ok(list)
}

fn read_one(file: &Path, t: &Table, known: &Tolerances) -> Result<Override, Failure> {
    for e in &t.entries {
        if !["protocol", "mode", "limit", "reason"].contains(&e.key.as_str()) {
            let text = format!("unknown key '{}' in comm_tolerance", e.key);
            return Err(invalid(file, e.key_span.start.line, &text));
        }
    }
    let line = |key: &str| {
        t.entry(key)
            .map_or(t.span.start.line, |e| e.key_span.start.line)
    };
    let text = |key: &str| {
        t.get(key).and_then(Node::as_str).ok_or_else(|| {
            let what = format!("comm_tolerance needs {key} as a string");
            invalid(file, line(key), &what)
        })
    };
    let (protocol, mode) = (text("protocol")?, text("mode")?);
    let (row, mode) = known
        .find(protocol, mode)
        .ok_or_else(|| unknown(known, protocol, mode))?;
    let protocol = &row.protocol;
    let reason = match t.get("reason") {
        None => "",
        Some(_) => text("reason")?.trim(),
    };
    if reason.is_empty() {
        let text = format!("tolerance override for {protocol} {mode} needs a reason");
        return Err(Failure::code("E0801", text));
    }
    let limit = t.get("limit").and_then(Node::as_f64);
    let limit = limit.filter(|v| v.is_finite() && *v > 0.0).ok_or_else(|| {
        let what = format!("limit must be a number above 0, in {}", row.unit.name());
        invalid(file, line("limit"), &what)
    })?;
    Ok(Override {
        protocol: protocol.clone(),
        mode: mode.to_owned(),
        limit,
        unit: row.unit,
        old: row.limit,
        hard: row.hard_limit,
        // One line in every report.
        reason: reason.replace(char::is_control, " "),
    })
}

/// The overrides of the project file next to `netlist`, printed.
pub(crate) fn of_netlist(netlist: &str, err: &mut dyn Write) -> Result<Vec<Override>, Failure> {
    let file = cache::sidecar_path(netlist);
    if !file.is_file() {
        return Ok(Vec::new());
    }
    let list = read(&file)?;
    print(&list, err);
    Ok(list)
}

/// Text of `E0800`.
pub(crate) fn failed(count: usize) -> String {
    format!("{count} communication tolerance violations")
}

/// Summary and table of the violations of a finished run; nothing without one. With `strict`
/// the last line is `error E0800: ...` and the exit code 3; an input error (exit code 1) stays.
pub(crate) fn report(
    list: &[LinkViolation],
    strict: bool,
    code: i32,
    errors: &mut Vec<(String, String)>,
    err: &mut dyn Write,
) -> i32 {
    if list.is_empty() {
        return code;
    }
    let _ = writeln!(err, "communication tolerance violations: {}", list.len());
    let head = ["time", "link", "protocol", "mode", "measured", "limit"].map(str::to_owned);
    let rows: Vec<[String; 6]> = std::iter::once(head)
        .chain(list.iter().map(|v| {
            let unit = v.limit.rule.unit();
            [
                format!("{} s", num(Some(v.time))),
                v.link.clone(),
                v.limit.protocol.clone(),
                v.limit.mode.clone(),
                measured(v.measured, unit),
                shown(v.limit.rule.limit(), unit),
            ]
        }))
        .collect();
    write_table(&rows, err);
    if !strict || code == EXIT_INPUT {
        return code;
    }
    let _ = writeln!(err, "error E0800: {}", failed(list.len()));
    errors.push(("E0800".to_owned(), failed(list.len())));
    EXIT_CHECK
}

/// Four decimals, a half goes up (15 / 9600 is 0.15625 %: 0.1563 %).
fn measured(value: f64, unit: &str) -> String {
    match unit {
        "Hz" => format!("{value} {unit}"),
        _ => format!("{:.4} {unit}", (value * 1e4).round() / 1e4),
    }
}

#[derive(Default)]
struct Options {
    protocol: String,
    mode: String,
    tx: Option<f64>,
    rx: Option<f64>,
    config: Option<String>,
    json: bool,
}

fn parse(args: &[String], err: &mut dyn Write) -> Result<Options, i32> {
    let mut o = Options::default();
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        if a == "--json" {
            o.json = true;
            continue;
        }
        let known = ["--protocol", "--mode", "--tx-baud", "--rx-baud", "--config"];
        if !known.contains(&a.as_str()) {
            let what = if a.starts_with('-') {
                format!("unknown option '{a}'")
            } else {
                format!("unexpected argument '{a}'")
            };
            return Err(usage_error(err, &what));
        }
        let Some(v) = rest.next() else {
            return Err(usage_error(err, &format!("option {a} needs a value")));
        };
        match a.as_str() {
            "--protocol" => o.protocol.clone_from(v),
            "--mode" => o.mode.clone_from(v),
            "--config" => o.config = Some(v.clone()),
            _ => {
                let rate = lohuwika_spice::expr::parse_spice_number(v);
                let Some(rate) = rate.filter(|r| r.is_finite() && *r > 0.0) else {
                    return Err(usage_error(
                        err,
                        &format!("option {a} needs a rate above 0"),
                    ));
                };
                *(if a == "--tx-baud" {
                    &mut o.tx
                } else {
                    &mut o.rx
                }) = Some(rate);
            }
        }
    }
    for (name, missing) in [
        ("--protocol", o.protocol.is_empty()),
        ("--mode", o.mode.is_empty()),
        ("--tx-baud", o.tx.is_none()),
    ] {
        if missing {
            return Err(usage_error(err, &format!("comm check needs {name}")));
        }
    }
    Ok(o)
}

/// The `comm` command.
pub(crate) fn comm_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let o = match args {
        [tool, rest @ ..] if tool == "check" => match parse(rest, err) {
            Ok(o) => o,
            Err(code) => return code,
        },
        [tool, ..] => return usage_error(err, &format!("unknown comm command '{tool}'")),
        [] => return usage_error(err, "comm needs a command: check"),
    };
    match check(&o, out, err) {
        Ok(code) => code,
        Err(f) => {
            for l in &f.lines {
                let _ = writeln!(err, "{l}");
            }
            EXIT_INPUT
        }
    }
}

fn check(o: &Options, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, Failure> {
    let table = Tolerances::builtin();
    let (row, mode) = table
        .find(&o.protocol, &o.mode)
        .ok_or_else(|| unknown(&table, &o.protocol, &o.mode))?;
    let (protocol, unit) = (&row.protocol, row.unit);
    let list = match &o.config {
        Some(file) => read(Path::new(file))?,
        None => Vec::new(),
    };
    let changed = list
        .into_iter()
        .find(|q| q.protocol == *protocol && q.mode == mode);
    print(changed.as_slice(), err);
    let tx = o.tx.unwrap_or_default();
    let limit = match (&changed, row.limit) {
        (Some(c), _) => Some(c.limit),
        (None, Row::Value(v)) => Some(v),
        // The clock of the receiving part.
        (None, Row::Part) => o.rx,
        (None, Row::Missing) => None,
    };
    if o.rx.is_none() && (unit == Unit::Percent || limit.is_none()) {
        return Ok(usage_error(err, "comm check needs --rx-baud"));
    }
    let rx = o.rx.unwrap_or(tx);
    let checked = match limit {
        None => None,
        Some(v) => {
            let rule = match unit {
                Unit::Percent => Rule::Mismatch(v),
                Unit::Hertz => Rule::MaxRate(v),
            };
            let limit = Limit {
                protocol: protocol.clone(),
                mode: mode.to_owned(),
                rule,
            };
            let c = limit.check(tx, rx);
            Some((
                c.map_err(|e| Failure {
                    lines: vec![format!("error {}", e.message())],
                })?,
                v,
            ))
        }
    };
    let result = match checked {
        None => "not checked",
        Some((c, _)) if c.ok => "ok",
        Some(_) => "violation",
    };
    let not_known = format!("notice: no tolerance known for {protocol} {mode}; not checked");
    if checked.is_none() {
        let _ = writeln!(err, "{not_known}");
    }
    let doubt = !row.verified && changed.is_none();
    if doubt {
        let line = "notice: this limit is not verified against its source";
        let _ = writeln!(err, "{line}");
    }
    // Of the limit in use (LoHuWiKa#276).
    let source = match &changed {
        Some(c) => format!("project file (reason: {})", c.reason),
        None => row.source.clone(),
    };
    if o.json {
        let doc = json!({
            "protocol": protocol,
            "mode": mode,
            "tx": tx,
            "rx": o.rx,
            "unit": unit.name(),
            "measured": checked.map(|(c, _)| c.measured),
            "limit": checked.map(|(_, v)| v),
            "result": result,
            "source": (!source.is_empty()).then_some(&source),
            "verified": row.verified && changed.is_none(),
            "override": changed.as_ref().map(Override::json),
        });
        let _ = writeln!(out, "{doc}");
    } else if let Some((c, v)) = checked {
        let name = match unit {
            Unit::Percent => "mismatch",
            Unit::Hertz => "rate",
        };
        let _ = writeln!(
            out,
            "{protocol} {mode}: {name} {}, limit {}: {result}",
            measured(c.measured, unit.name()),
            shown(v, unit.name())
        );
        let _ = writeln!(out, "source: {source}");
    } else {
        let _ = writeln!(out, "{protocol} {mode}: {result}");
    }
    Ok(match checked {
        Some((c, _)) if !c.ok => EXIT_CHECK,
        _ => EXIT_OK,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};

    /// Three violations and one link inside its limit, reported to a running engine.
    fn violations() -> Vec<LinkViolation> {
        let mut c = Circuit::new();
        let wave = Waveform {
            high: 1.0,
            ..Waveform::default()
        };
        c.voltage("a", "0", wave, "").expect("source");
        c.resistor("a", "0", 1e3).expect("resistor");
        let settings = Settings {
            stop: 1e-3,
            max_step: 1e-4,
            ..Settings::default()
        };
        let mut t = Transient::new();
        t.start(&c, &settings).expect("start");
        let link = |protocol: &str, mode: &str, rule| Limit {
            protocol: protocol.to_owned(),
            mode: mode.to_owned(),
            rule,
        };
        let uart = link("uart", "8N1", Rule::Mismatch(4.0));
        let i2c = link("i2c", "fast", Rule::MaxRate(4e5));
        assert_eq!(t.check_link("esp-log", &uart, 9615.0, 9600.0), Ok(true));
        assert_eq!(t.check_link("esp-log", &uart, 1e4, 9600.0), Ok(false));
        t.advance_to(5e-4).expect("run");
        assert_eq!(t.check_link("esp-log", &uart, 9000.0, 9600.0), Ok(false));
        assert_eq!(t.check_link("sensor", &i2c, 5e5, 4e5), Ok(false));
        t.advance_to(1e-3).expect("the run goes on");
        t.into_result().expect("result").link_violations
    }

    fn run(strict: bool, code: i32) -> (i32, String, Vec<(String, String)>) {
        let (mut errors, mut err) = (Vec::new(), Vec::new());
        let code = report(&violations(), strict, code, &mut errors, &mut err);
        (code, String::from_utf8(err).expect("text"), errors)
    }

    #[test]
    fn c7_violations_are_listed_and_the_exit_code_stays() {
        let (code, text, errors) = run(false, EXIT_OK);
        assert_eq!((code, errors.len()), (EXIT_OK, 0));
        let lines: Vec<Vec<&str>> = text
            .lines()
            .map(|l| l.split_whitespace().filter(|w| *w != "|").collect())
            .collect();
        assert_eq!(
            text.lines().next(),
            Some("communication tolerance violations: 3")
        );
        assert_eq!(lines.len(), 5, "{text}");
        assert_eq!(
            lines[1],
            ["time", "link", "protocol", "mode", "measured", "limit"]
        );
        assert_eq!(
            lines[2][1..],
            ["s", "esp-log", "uart", "8N1", "4.1667", "%", "4.0", "%"]
        );
        assert_eq!(lines[3][5], "6.2500");
        assert_eq!(
            lines[4][1..],
            ["s", "sensor", "i2c", "fast", "500000", "Hz", "400000", "Hz"]
        );
        // No violation, no line.
        let mut err = Vec::new();
        assert_eq!(report(&[], true, 0, &mut Vec::new(), &mut err), 0);
        assert!(err.is_empty());
    }

    #[test]
    fn c8_strict_ends_with_e0800() {
        let (code, text, errors) = run(true, EXIT_OK);
        let want = "3 communication tolerance violations";
        assert_eq!(code, EXIT_CHECK);
        assert_eq!(
            text.lines().last(),
            Some(format!("error E0800: {want}").as_str())
        );
        assert_eq!(errors, [("E0800".to_owned(), want.to_owned())]);
        // An input error stays the exit code.
        assert_eq!(run(true, EXIT_INPUT).0, EXIT_INPUT);
    }

    #[test]
    fn a_measured_half_goes_up_at_four_decimals() {
        assert_eq!(measured(0.15625, "%"), "0.1563 %");
        assert_eq!(measured(0.15624, "%"), "0.1562 %");
        assert_eq!(measured(400_000.0, "Hz"), "400000 Hz");
    }

    fn over(limit: f64, hard: Option<f64>) -> Override {
        Override {
            protocol: "uart".to_owned(),
            mode: "8N1".to_owned(),
            limit,
            unit: Unit::Percent,
            old: Row::Missing,
            hard,
            reason: "test".to_owned(),
        }
    }

    #[test]
    fn only_a_limit_above_the_physical_one_is_warned() {
        assert_eq!(over(5.0, Some(5.0)).warning(), None);
        assert_eq!(over(50.0, None).warning(), None);
        assert_eq!(
            over(5.5, Some(5.0)).warning().as_deref(),
            Some(
                "warning: uart 8N1 limit 5.5 % is above the physical limit 5.0 %; frames will fail"
            )
        );
    }

    #[test]
    fn an_override_without_an_old_value_says_none_and_null() {
        let o = over(5.0, None);
        assert_eq!(
            o.notice(),
            "notice: tolerance for uart 8N1 changed by user: none -> 5.0 % (reason: test)"
        );
        assert_eq!(o.json()["old"], Value::Null);
        let part = Override {
            old: Row::Part,
            ..o
        };
        assert!(part
            .notice()
            .contains(": limit of the receiving part -> 5.0 %"));
    }
}
