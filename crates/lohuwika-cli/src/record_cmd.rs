// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --record none` (LoHuWiKa#196): measurements while the run goes, no waveform;
//! `--record checks` and `--window` (LoHuWiKa#195): only a part of it.
//! Each row is measured and dropped, so the memory does not grow with the simulated time.
//! Values are the bits of a normal run (`docs/api/measurements.md`, "Pass/fail mode").

use std::io::Write;
use std::time::Instant;

use lohuwika_core::sim::circuit::{RowSink, Streamed, Table};
use lohuwika_spice::import::Simulation;
use lohuwika_spice::measure::{Outcome, Stream};

use crate::ratings_cmd::{Check, Found, Ratings};
use crate::{
    csv, measure_cmd, print_warnings, report, save_columns, simulation_failed, steady_cmd, timing,
    FastMode, RunOutcome,
};

/// Value of `--record`: what `run` keeps of the waveform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Record {
    /// Every row (default).
    #[default]
    All,
    /// No row: only the measurement table and the exit code.
    None,
    /// Time and the signals of the `.meas` lines (LoHuWiKa#195).
    Checks,
}

impl Record {
    /// `all`, `none` or `checks`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "none" => Some(Self::None),
            "checks" => Some(Self::Checks),
            _ => None,
        }
    }
}

/// The first given option of `given` that `run --record none` refuses (it writes a file or
/// needs the rows): a plain usage error. `None`: no conflict. `-o` is checked before (E1074).
pub(crate) fn conflict(given: &[(bool, &'static str)]) -> Option<&'static str> {
    given.iter().find(|(g, _)| *g).map(|(_, o)| *o)
}

/// Text of E1074.
pub(crate) const NO_FILE: &str = "--record none writes no file";

/// `--window` that is no part of the `.tran` time, and `--record checks` without a
/// measurement: code and text of a usage error (LoHuWiKa#195).
pub(crate) const BAD_WINDOW: (&str, &str) =
    ("E1072", "--window needs t1 < t2 inside the .tran time");
pub(crate) const NO_MEAS: (&str, &str) = ("E1071", "--record checks needs a .meas");

/// `--window <t1>,<t2>`: two times in seconds, `0 <= t1 < t2`.
pub(crate) fn window(text: Option<&String>) -> Option<(f64, f64)> {
    let (a, b) = text?.split_once(',')?;
    let time = |t: &str| lohuwika_spice::expr::parse_spice_number(t.trim());
    let (a, b) = (time(a)?, time(b)?);
    (a >= 0.0 && a < b).then_some((a, b))
}

/// What `run` writes of the waveform (LoHuWiKa#195).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Choice {
    pub record: Record,
    /// `--window`.
    pub window: Option<(f64, f64)>,
}

impl Choice {
    /// Whether the netlist of `simulation` fits; else code and text of the usage error.
    pub(crate) fn fits(self, simulation: &Simulation) -> Result<(), (&'static str, &'static str)> {
        if self.record == Record::Checks && simulation.measures.is_empty() {
            return Err(NO_MEAS);
        }
        match self.window {
            Some((_, end)) if !simulation.transient || end > simulation.settings.stop => {
                Err(BAD_WINDOW)
            }
            _ => Ok(()),
        }
    }

    /// The columns and rows to write; `None`: all of them. `save`: `--save`.
    pub(crate) fn plan(
        self,
        simulation: &Simulation,
        save: &[String],
    ) -> Result<Option<Kept>, (String, String)> {
        // The whole time is no window: the same bytes, also the key of a binary file.
        let window = self
            .window
            .filter(|&(a, b)| a > simulation.start || b < simulation.settings.stop);
        if self.record != Record::Checks && window.is_none() {
            return Ok(None);
        }
        self.kept(simulation, save, window).map(Some)
    }

    /// As [`Choice::plan`], also for all columns and rows.
    pub(crate) fn kept(
        self,
        simulation: &Simulation,
        save: &[String],
        window: Option<(f64, f64)>,
    ) -> Result<Kept, (String, String)> {
        let (names, from) = simulation.shown_columns();
        let shown = if self.record == Record::Checks {
            let nodes = simulation.circuit.node_names().len();
            let read: Vec<usize> = simulation
                .measures
                .iter()
                .flat_map(|m| m.columns(nodes))
                .collect();
            // A net with several names (shorted) counts with its first one.
            let first = |k: usize| from.iter().position(|&f| f == from[k]) == Some(k);
            (0..from.len())
                .filter(|&k| k == 0 || (read.contains(&from[k]) && first(k)))
                .collect()
        } else {
            save_columns(&names.nodes, &names.currents, simulation, save)?
                .unwrap_or_else(|| (0..from.len()).collect())
        };
        let head = csv::header(&names.nodes, &names.currents);
        let head: Vec<&str> = head.trim_end().split(',').collect();
        Ok(Kept {
            head: shown.iter().map(|&k| head[k].to_owned()).collect(),
            columns: shown.iter().map(|&k| from[k]).collect(),
            shown,
            window,
        })
    }
}

/// Chosen part of the waveform.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Kept {
    /// Column names, time first.
    pub head: Vec<String>,
    /// Their columns in the table the user sees.
    pub shown: Vec<usize>,
    /// Their columns in a row of the solver.
    columns: Vec<usize>,
    pub window: Option<(f64, f64)>,
}

/// Whether the measurements can go row by row, so that the other rows and columns need no
/// RAM. A notice names the first line that needs the whole run.
pub(crate) fn streams(simulation: &Simulation, err: &mut dyn Write) -> bool {
    if !simulation.power.is_empty() {
        return false;
    }
    let nodes = simulation.circuit.node_names().len();
    let line = match simulation.ffts.first() {
        Some(f) => Some(f.needs_rows()),
        None => Stream::new(&simulation.measures, nodes).err(),
    };
    let Some(line) = line else {
        return true;
    };
    let (_, text) = report::diagnostic(&line);
    let what = text.split(": needs the whole run").next().unwrap_or(&text);
    let _ = writeln!(
        err,
        "notice: {what} needs the whole run: all signals stay in memory, only the chosen ones \
         are written"
    );
    false
}

/// Evaluators of the measurements and the ratings plus the row count, and the chosen part of
/// the waveform.
struct Sink<'a> {
    stream: Stream,
    ratings: Option<Check<'a>>,
    rows: usize,
    kept: Option<(&'a Kept, Table)>,
    max_ram: Option<u64>,
    /// Early size of the rows to keep, asked once.
    early: Option<Early<'a>>,
}

/// Receiver of the expected bytes of the kept rows, called after 5 % of the simulated time
/// (LoHuWiKa#199).
pub(crate) type Expect<'a> = &'a (dyn Fn(u64) + Sync);

struct Early<'a> {
    /// Time of the call, and the time the kept rows cover, s.
    at: f64,
    span: f64,
    tell: Expect<'a>,
}

impl RowSink for Sink<'_> {
    fn row(&mut self, row: &[f64]) {
        self.rows += 1;
        self.stream.push(row);
        if let Some(r) = &mut self.ratings {
            r.row(row);
        }
        if let Some((kept, table)) = &mut self.kept {
            if kept.window.map_or(true, |(a, b)| (a..=b).contains(&row[0])) {
                table.push_row(row);
            }
            if let Some(e) = self.early.take_if(|e| row[0] >= e.at) {
                let bytes = (self.rows * kept.columns.len() * 8) as f64;
                (e.tell)((bytes * e.span / row[0]) as u64);
            }
        }
    }

    fn restart(&mut self) {
        self.rows = 0;
        self.stream.restart();
        if let Some(r) = &mut self.ratings {
            r.restart();
        }
        if let Some((kept, table)) = &mut self.kept {
            *table = Table::keeping(kept.columns.clone(), self.max_ram);
        }
    }
}

/// Measurements of one run, only the chosen part of its rows kept.
pub(crate) struct Measured {
    pub ran: Streamed,
    pub outcomes: Vec<Outcome>,
    /// Exceeded limits.
    pub violations: Found,
    /// Rows the run gave (`--timing`).
    pub rows: usize,
    /// The chosen part of the waveform.
    pub table: Option<Table>,
}

impl Measured {
    /// Times and counters of the run that started at `begin`.
    pub(crate) fn time(&self, begin: Instant, timing: &mut timing::Timing) {
        timing.plan = self.ran.plan;
        timing.solve = begin.elapsed().saturating_sub(self.ran.plan);
        timing.samples = self.rows;
        timing.fallback = self.ran.fallback;
        timing.spilled = self.table.as_ref().map_or(0, Table::spilled_bytes);
        timing.counters(&self.ran.result);
    }
}

/// Why a streamed run gave no measurements.
pub(crate) enum Failed {
    /// A measurement needs the whole run (E1073): code and text for the report, line for
    /// standard error.
    Refused((String, String), String),
    /// The simulation stopped; what it exceeded until then.
    Run(lohuwika_core::Error, Found),
}

/// Run `simulation` with every row going to the measurements and the ratings; `warning` gets the
/// engine warnings (also of a failed run). `kept`: rows and columns to keep, `expect`: gets their
/// expected size early.
pub(crate) fn run(
    simulation: &Simulation,
    ratings: Ratings,
    kept: Option<&Kept>,
    expect: Option<Expect<'_>>,
    warning: &mut String,
) -> Result<Measured, Failed> {
    let nodes = simulation.circuit.node_names().len();
    let stream = Stream::new(&simulation.measures, nodes)
        .map_err(|d| Failed::Refused(report::diagnostic(&d), d.format()))?;
    let max_ram = simulation.settings.max_ram;
    let mut sink = Sink {
        stream,
        ratings: ratings.check(simulation),
        rows: 0,
        kept: kept.map(|k| (k, Table::keeping(k.columns.clone(), max_ram))),
        max_ram,
        early: expect.map(|tell| {
            let stop = simulation.settings.stop;
            let window = kept.and_then(|k| k.window);
            Early {
                at: 0.05 * stop,
                span: window.map_or(stop, |(a, b)| b - a),
                tell,
            }
        }),
    };
    let ran = simulation
        .circuit
        .run_stream(&simulation.settings, warning, &mut sink);
    let violations = sink.ratings.map(Check::finish).unwrap_or_default();
    let ran = match ran {
        Ok(r) => r,
        Err(e) => return Err(Failed::Run(e, violations)),
    };
    let table = sink.kept.map(|(_, t)| t);
    if let Some(Err(e)) = table.as_ref().map(Table::room) {
        return Err(Failed::Run(e, violations));
    }
    Ok(Measured {
        table,
        ran,
        outcomes: sink.stream.finish(),
        violations,
        rows: sink.rows,
    })
}

/// `run --record none` of one netlist after the import: measurement table on `err`, exit
/// code and outcomes as a normal run, no rows written.
pub(crate) fn simulate(
    netlist: &str,
    simulation: &Simulation,
    ratings: Ratings,
    mode: &mut FastMode,
    timing: &mut timing::Timing,
    err: &mut dyn Write,
) -> RunOutcome {
    if let Some(f) = simulation.ffts.first() {
        let d = f.needs_rows();
        let _ = writeln!(err, "{}", d.format());
        return RunOutcome::failed(vec![report::diagnostic(&d)]);
    }
    let begin = Instant::now();
    let mut warning = String::new();
    let measured = run(simulation, ratings, None, None, &mut warning);
    print_warnings(err, "", &warning);
    let m = match measured {
        Ok(m) => m,
        Err(Failed::Refused(code, line)) => {
            let _ = writeln!(err, "{line}");
            return RunOutcome::failed(vec![code]);
        }
        Err(Failed::Run(e, found)) => {
            ratings.limit_lines(&found.limits.unwrap_or_default(), err);
            return simulation_failed(err, netlist, &e);
        }
    };
    mode.ran(m.ran.fast, m.ran.fallback, err);
    m.time(begin, timing);
    steady_cmd::print(
        m.ran.result.pattern.as_deref(),
        simulation.settings.pattern.as_ref(),
        err,
    );
    if !simulation.power.is_empty() {
        let _ = writeln!(
            err,
            "notice: --record none: no time and energy per power state (they need the rows)"
        );
    }
    let (code, outcomes) = measure_cmd::report_outcomes(m.outcomes, err);
    let mut errors = measure_cmd::errors(code, &outcomes);
    let code = ratings.conclude(&m.violations, code, &mut errors, err);
    RunOutcome {
        code,
        outcomes,
        errors,
        power: Vec::new(),
        limits: m.violations.limits,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    // TC-195-1: `checks` is a value since LoHuWiKa#195.
    fn record_parses_all_none_and_checks_only() {
        assert_eq!(Record::parse("all"), Some(Record::All));
        assert_eq!(Record::parse("none"), Some(Record::None));
        assert_eq!(Record::parse("None"), None);
        assert_eq!(Record::parse("checks"), Some(Record::Checks));
        assert_eq!(Record::parse("check"), None);
        assert_eq!(Record::default(), Record::All);
    }

    #[test]
    fn first_given_option_conflicts() {
        assert_eq!(conflict(&[(false, "--save"), (false, "--thin")]), None);
        assert_eq!(
            conflict(&[(false, "--save"), (true, "--thin"), (true, "--cosim")]),
            Some("--thin")
        );
    }
}
