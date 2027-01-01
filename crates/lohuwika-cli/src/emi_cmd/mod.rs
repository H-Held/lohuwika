// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika emi <result> --probe <node>` (LoHuWiKa#105): conducted emissions of a finished run
//! against limit lines. Docs: `docs/api/emi.md`.

mod limit;
mod plot;

use std::fs::File;
use std::io::{self, Read, Seek, Write};

use lohuwika_core::emi::{self, Level, Setup, RBW};
use lohuwika_spice::expr::parse_spice_number;
use serde_json::{json, Value};

use crate::measure_cmd::write_table;
use crate::outputs::Files;
use crate::pdf_report::Failure;
use crate::table_file::AnyTable;
use crate::{usage_error, EXIT_CHECK, EXIT_INPUT, EXIT_OK, EXIT_USAGE};
use limit::Limit;

/// Version of the JSON result.
const JSON_VERSION: &str = "1.0";
/// Rows of the list of margins.
const WORST: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Detector {
    Peak,
    QuasiPeak,
    Average,
}

impl Detector {
    const ALL: [Self; 3] = [Self::Peak, Self::QuasiPeak, Self::Average];

    fn name(self) -> &'static str {
        match self {
            Self::Peak => "peak",
            Self::QuasiPeak => "qp",
            Self::Average => "avg",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.name() == s)
    }

    fn of(self, l: &Level) -> Option<f64> {
        match self {
            Self::Peak => Some(l.peak),
            Self::QuasiPeak => l.quasi_peak,
            Self::Average => Some(l.average),
        }
    }
}

#[derive(Default)]
struct Options {
    input: String,
    probe: String,
    detectors: Vec<Detector>,
    limit: Option<String>,
    period: Option<f64>,
    json: Option<String>,
    png: Option<String>,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options::default();
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        if !a.starts_with('-') {
            if !o.input.is_empty() {
                return Err(format!("unexpected argument '{a}'"));
            }
            o.input.clone_from(a);
            continue;
        }
        let known = [
            "--probe",
            "--detector",
            "--limit",
            "--period",
            "--json",
            "--png",
        ];
        if !known.contains(&a.as_str()) {
            return Err(format!("unknown option '{a}'"));
        }
        let Some(v) = rest.next().filter(|v| !v.is_empty()) else {
            return Err(format!("option {a} needs a value"));
        };
        match a.as_str() {
            "--probe" => o.probe.clone_from(v),
            "--limit" => o.limit = Some(v.clone()),
            "--json" => o.json = Some(v.clone()),
            "--png" => o.png = Some(v.clone()),
            "--period" => {
                let period = parse_spice_number(v).filter(|p| p.is_finite() && *p > 0.0);
                o.period = Some(period.ok_or("option --period needs a time above 0")?);
            }
            _ => {
                let list: Option<Vec<_>> = v.split(',').map(Detector::parse).collect();
                let list = list.ok_or("option --detector needs a list of peak, qp, avg")?;
                // Always in the same order, each once.
                o.detectors = Detector::ALL.to_vec();
                o.detectors.retain(|d| list.contains(d));
            }
        }
    }
    if o.input.is_empty() {
        return Err("emi needs a result file of 'run -o'".to_owned());
    }
    if o.probe.is_empty() {
        return Err("emi needs --probe <node>".to_owned());
    }
    if o.detectors.is_empty() {
        o.detectors = Detector::ALL.to_vec();
    }
    Ok(o)
}

/// Takes the CSV of a run and keeps the time and one column.
struct Column {
    name: String,
    /// Column of the header; `None` until the header came.
    at: Option<usize>,
    points: Vec<(f64, f64)>,
    rest: Vec<u8>,
    line: usize,
    wrong: Option<Wrong>,
}

enum Wrong {
    NoTable(String),
    NoNode,
}

impl Column {
    fn new(probe: &str) -> Self {
        let probe = probe.to_ascii_lowercase();
        let name = if probe.starts_with("v(") {
            probe
        } else {
            format!("v({probe})")
        };
        Self {
            name,
            at: None,
            points: Vec::new(),
            rest: Vec::new(),
            line: 0,
            wrong: None,
        }
    }

    fn take(&mut self, line: &[u8]) -> Result<(), Wrong> {
        self.line += 1;
        let bad = |what: &str| Wrong::NoTable(format!("line {}: {what}", self.line));
        let line = std::str::from_utf8(line)
            .map_err(|_| bad("no text"))?
            .trim();
        let mut cells = line.split(',').map(str::trim);
        let first = cells.next().unwrap_or_default();
        let Some(at) = self.at else {
            // `run --shoot` writes a comment before the header.
            if line.starts_with('#') {
                return Ok(());
            }
            if !first.eq_ignore_ascii_case("time") {
                return Err(bad("the first column is not 'time'"));
            }
            let at = cells.position(|c| c.eq_ignore_ascii_case(&self.name));
            self.at = Some(at.ok_or(Wrong::NoNode)?);
            return Ok(());
        };
        if line.is_empty() {
            return Ok(());
        }
        let number = |c: Option<&str>| c?.parse::<f64>().ok().filter(|v| v.is_finite());
        let (Some(t), Some(v)) = (number(Some(first)), number(cells.nth(at))) else {
            return Err(bad("no finite number"));
        };
        if self.points.last().is_some_and(|p| p.0 > t) {
            return Err(bad("the time falls; one run per file"));
        }
        self.points.push((t, v));
        Ok(())
    }
}

impl Write for Column {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        for part in bytes.split_inclusive(|b| *b == b'\n') {
            self.rest.extend_from_slice(part);
            if part.ends_with(b"\n") {
                self.flush()?;
            }
        }
        Ok(bytes.len())
    }

    /// Takes what is there as a line.
    fn flush(&mut self) -> io::Result<()> {
        if self.rest.is_empty() {
            return Ok(());
        }
        let line = std::mem::take(&mut self.rest);
        self.take(&line).map_err(|w| {
            self.wrong = Some(w);
            io::Error::other("no result")
        })
    }
}

/// The voltage `probe` of a CSV or binary table of `run`.
fn read(file: &str, probe: &str) -> Result<Vec<(f64, f64)>, Failure> {
    let cannot = |e: &io::Error| Failure {
        lines: vec![format!("lohuwika: error: cannot read '{file}': {e}")],
    };
    let mut input = File::open(file).map_err(|e| cannot(&e))?;
    let length = input.metadata().map_err(|e| cannot(&e))?.len();
    let mut magic = Vec::new();
    let start = Read::by_ref(&mut input).take(4).read_to_end(&mut magic);
    start.and_then(|_| input.rewind()).map_err(|e| cannot(&e))?;
    let mut column = Column::new(probe);
    let done = if magic.eq_ignore_ascii_case(b"time") || magic.starts_with(b"#") {
        io::copy(&mut input, &mut column).map(|_| ())
    } else {
        AnyTable::open(input, length).and_then(|t| t.write_csv(None, &mut column))
    };
    let done = done.and_then(|()| column.flush());
    let no_table = |what: &str| {
        Failure::code(
            "E1355",
            format!("'{file}' is not a result of 'lohuwika run': {what}"),
        )
    };
    match (done, column.wrong) {
        (_, Some(Wrong::NoNode)) => Err(Failure::code(
            "E1351",
            format!("node '{probe}' not in result '{file}'"),
        )),
        (_, Some(Wrong::NoTable(what))) => Err(no_table(&what)),
        (Err(e), None) => Err(no_table(&e.to_string())),
        (Ok(()), None) => Ok(column.points),
    }
}

/// Distance of one level to its limit.
struct Margin {
    detector: Detector,
    freq_hz: f64,
    level: f64,
    limit: f64,
}

impl Margin {
    fn db(&self) -> f64 {
        self.limit - self.level
    }
}

/// Every margin, the worst first; of neighbours that see the same line only the worst.
fn margins(levels: &[Level], detectors: &[Detector], limit: &Limit) -> Vec<Margin> {
    let mut all: Vec<Margin> = levels
        .iter()
        .flat_map(|l| detectors.iter().map(move |&d| (l, d)))
        .filter_map(|(l, detector)| {
            Some(Margin {
                detector,
                freq_hz: l.freq_hz,
                level: detector.of(l)?,
                limit: limit.at(detector, l.freq_hz)?,
            })
        })
        .collect();
    all.sort_by(|a, b| a.db().total_cmp(&b.db()));
    let mut kept: Vec<Margin> = Vec::new();
    for m in all {
        let near = |k: &Margin| {
            k.detector == m.detector && (k.freq_hz - m.freq_hz).abs() < RBW * (1.0 - 1e-6)
        };
        // Enough of every detector for the list and the verdicts.
        let same = kept.iter().filter(|k| k.detector == m.detector).count();
        if same < WORST && !kept.iter().any(near) {
            kept.push(m);
        }
    }
    kept
}

/// Verdict of one detector.
#[derive(Clone, Copy, PartialEq)]
enum Verdict {
    Pass(f64),
    Fail(f64),
    NoLimit,
    NotAvailable,
}

impl Verdict {
    fn name(self) -> &'static str {
        match self {
            Self::Pass(_) => "PASS",
            Self::Fail(_) => "FAIL",
            Self::NoLimit => "no limit",
            Self::NotAvailable => "not available",
        }
    }

    /// Worst margin, dB.
    fn margin(self) -> Option<f64> {
        match self {
            Self::Pass(m) | Self::Fail(m) => Some(m),
            Self::NoLimit | Self::NotAvailable => None,
        }
    }
}

fn verdict(d: Detector, levels: &[Level], margins: &[Margin]) -> Verdict {
    if levels.iter().all(|l| d.of(l).is_none()) {
        return Verdict::NotAvailable;
    }
    match margins.iter().find(|m| m.detector == d).map(Margin::db) {
        Some(m) if m < 0.0 => Verdict::Fail(m),
        Some(m) => Verdict::Pass(m),
        // Also without a tuned frequency on the line: not checked is no pass.
        None => Verdict::NoLimit,
    }
}

/// Two decimals: enough for a level, and the same text on every system.
fn db(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn mhz(f: f64) -> String {
    format!("{:.4}", f / 1e6)
}

/// The `emi` command.
pub(crate) fn emi_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(what) => return usage_error(err, &what),
    };
    let files = Files::default()
        .output("--json", o.json.as_deref().unwrap_or_default())
        .output("--png", o.png.as_deref().unwrap_or_default())
        .input("the result file", &o.input)
        .input("the limit file", o.limit.as_deref().unwrap_or_default());
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    let limit = match o.limit.as_deref().map(Limit::load).transpose() {
        Ok(l) => l,
        Err(f) => return failed(&f, err, EXIT_USAGE),
    };
    match evaluate(&o, limit.as_ref(), out, err) {
        Ok(code) => code,
        Err(f) => failed(&f, err, EXIT_INPUT),
    }
}

fn failed(f: &Failure, err: &mut dyn Write, code: i32) -> i32 {
    for line in &f.lines {
        let _ = writeln!(err, "{line}");
    }
    code
}

fn evaluate(
    o: &Options,
    limit: Option<&Limit>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, Failure> {
    let points = read(&o.input, &o.probe)?;
    let setup = Setup {
        period: o.period,
        quasi_peak: o.detectors.contains(&Detector::QuasiPeak),
        threads: std::thread::available_parallelism().map_or(1, usize::from),
    };
    let levels =
        emi::measure(&points, &setup).map_err(|e| Failure::code(e.code(), e.to_string()))?;
    let margins = limit.map_or_else(Vec::new, |l| margins(&levels, &o.detectors, l));
    let verdicts: Vec<(Detector, Verdict)> = o
        .detectors
        .iter()
        .map(|&d| (d, verdict(d, &levels, &margins)))
        .collect();
    let shown = &margins[..margins.len().min(WORST)];

    if let Some(file) = &o.png {
        let title = format!("Conducted emissions at {}, RBW 9 kHz", o.probe);
        save(file, &plot::png(&title, &levels, &o.detectors, limit))?;
    }
    if let Some(file) = &o.json {
        let text = format!("{}\n", result(o, limit, &levels, shown, &verdicts));
        save(file, text.as_bytes())?;
    }
    if verdicts.contains(&(Detector::QuasiPeak, Verdict::NotAvailable)) {
        let _ = writeln!(
            err,
            "notice: quasi-peak needs at least 1 s of signal; use --period <s>"
        );
    }
    let _ = writeln!(
        out,
        "conducted emissions at {}: {} frequencies from {} to {} MHz, RBW 9 kHz",
        o.probe,
        levels.len(),
        mhz(levels[0].freq_hz),
        mhz(levels[levels.len() - 1].freq_hz)
    );
    if let Some(l) = limit {
        if let Some(network) = &l.network {
            let _ = writeln!(out, "limit {} assumes {network}", l.name);
        }
        let head = [
            "detector",
            "freq_MHz",
            "level_dBuV",
            "limit_dBuV",
            "margin_dB",
        ];
        let mut rows = vec![head.map(str::to_owned)];
        rows.extend(shown.iter().map(|m| {
            [
                m.detector.name().to_owned(),
                mhz(m.freq_hz),
                format!("{:.2}", m.level),
                format!("{:.2}", m.limit),
                format!("{:.2}", m.db()),
            ]
        }));
        write_table(&rows, out);
    } else {
        let head = ["detector", "highest_dBuV", "freq_MHz"];
        let mut rows = vec![head.map(str::to_owned)];
        for &d in &o.detectors {
            let top = levels
                .iter()
                .filter_map(|l| Some((l.freq_hz, d.of(l)?)))
                .reduce(|a, b| if b.1 > a.1 { b } else { a });
            rows.extend(top.map(|(f, v)| [d.name().to_owned(), format!("{v:.2}"), mhz(f)]));
        }
        write_table(&rows, out);
    }
    for (d, v) in &verdicts {
        let margin = v
            .margin()
            .map_or_else(String::new, |m| format!(", worst margin {m:.2} dB"));
        let _ = writeln!(out, "{}: {}{margin}", d.name(), v.name());
    }
    let fail = verdicts.iter().any(|(_, v)| matches!(v, Verdict::Fail(_)));
    Ok(if fail { EXIT_CHECK } else { EXIT_OK })
}

fn save(file: &str, bytes: &[u8]) -> Result<(), Failure> {
    std::fs::write(file, bytes).map_err(|_| Failure {
        lines: vec![format!("lohuwika: error: cannot write '{file}'")],
    })
}

/// The JSON result (`docs/api/emi.md`).
fn result(
    o: &Options,
    limit: Option<&Limit>,
    levels: &[Level],
    worst: &[Margin],
    verdicts: &[(Detector, Verdict)],
) -> Value {
    json!({
        "tool": "emi",
        "emi_version": JSON_VERSION,
        "probe": o.probe,
        "period_s": o.period,
        "rbw_hz": RBW,
        "limit": limit.map(|l| json!({"name": l.name, "network": l.network})),
        "verdicts": verdicts.iter().map(|(d, v)| json!({
            "detector": d.name(),
            "result": v.name(),
            "worst_margin_db": v.margin().map(db),
        })).collect::<Vec<_>>(),
        "worst_margins": worst.iter().map(|m| json!({
            "detector": m.detector.name(),
            "freq_hz": m.freq_hz,
            "level_dbuv": db(m.level),
            "limit_dbuv": db(m.limit),
            "margin_db": db(m.db()),
        })).collect::<Vec<_>>(),
        "levels": levels.iter().map(|l| json!({
            "freq_hz": l.freq_hz,
            "peak_dbuv": o.detectors.contains(&Detector::Peak).then(|| db(l.peak)),
            "qp_dbuv": l.quasi_peak.map(db),
            "avg_dbuv": o.detectors.contains(&Detector::Average).then(|| db(l.average)),
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests;
