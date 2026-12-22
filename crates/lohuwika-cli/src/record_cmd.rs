// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --record none` (LoHuWiKa#196): measurements while the run goes, no waveform.
//! Each row is measured and dropped, so the memory does not grow with the simulated time.
//! Values are the bits of a normal run (`docs/api/measurements.md`, "Pass/fail mode").

use std::io::Write;
use std::time::Instant;

use lohuwika_core::sim::circuit::{RatingCheck, RowSink, Streamed, Violation};
use lohuwika_spice::import::Simulation;
use lohuwika_spice::measure::{Outcome, Stream};

use crate::ratings_cmd::{self, Ratings};
use crate::{
    fast_changed, measure_cmd, print_warnings, report, simulation_failed, timing, FastMode,
    RunOutcome,
};

/// Value of `--record`: what `run` keeps of the waveform.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Record {
    /// Every row (default).
    #[default]
    All,
    /// No row: only the measurement table and the exit code.
    None,
}

impl Record {
    /// `all` or `none`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "none" => Some(Self::None),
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

/// Evaluators of the measurements and the ratings plus the row count.
struct Sink<'a> {
    stream: Stream,
    ratings: Option<RatingCheck<'a>>,
    rows: usize,
}

impl RowSink for Sink<'_> {
    fn row(&mut self, row: &[f64]) {
        self.rows += 1;
        self.stream.push(row);
        if let Some(r) = &mut self.ratings {
            r.row(row);
        }
    }

    fn restart(&mut self) {
        self.rows = 0;
        self.stream.restart();
        if let Some(r) = &mut self.ratings {
            r.restart();
        }
    }
}

/// Measurements of one run, rows not kept.
pub(crate) struct Measured {
    pub ran: Streamed,
    pub outcomes: Vec<Outcome>,
    /// Exceeded limits; `None`: not checked.
    pub violations: Option<Vec<Violation>>,
    /// Rows the run gave (`--timing`).
    pub rows: usize,
}

/// Why a streamed run gave no measurements.
pub(crate) enum Failed {
    /// A measurement needs the whole run (E1073): code and text for the report, line for
    /// standard error.
    Refused((String, String), String),
    /// The simulation stopped.
    Run(lohuwika_core::Error),
}

/// Run `simulation` with every row going to the measurements and the ratings; `warning` gets the engine
/// warnings (also of a failed run).
pub(crate) fn run(
    simulation: &Simulation,
    ratings: Ratings,
    warning: &mut String,
) -> Result<Measured, Failed> {
    let nodes = simulation.circuit.node_names().len();
    let stream = Stream::new(&simulation.measures, nodes)
        .map_err(|d| Failed::Refused(report::diagnostic(&d), d.format()))?;
    let mut sink = Sink {
        stream,
        ratings: ratings.check(&simulation.circuit),
        rows: 0,
    };
    let ran = simulation
        .circuit
        .run_stream(&simulation.settings, warning, &mut sink)
        .map_err(Failed::Run)?;
    Ok(Measured {
        ran,
        outcomes: sink.stream.finish(),
        violations: sink.ratings.map(RatingCheck::finish),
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
    let measured = run(simulation, ratings, &mut warning);
    print_warnings(err, "", &warning);
    let m = match measured {
        Ok(m) => m,
        Err(Failed::Refused(code, line)) => {
            let _ = writeln!(err, "{line}");
            return RunOutcome::failed(vec![code]);
        }
        Err(Failed::Run(e)) => return simulation_failed(err, netlist, &e),
    };
    if mode.asked.is_some() && m.ran.fast != mode.used {
        fast_changed(err, m.ran.fast, m.ran.fallback);
        mode.used = m.ran.fast;
    }
    timing.plan = m.ran.plan;
    timing.solve = begin.elapsed().saturating_sub(m.ran.plan);
    timing.samples = m.rows;
    timing.fallback = m.ran.fallback;
    timing.counters(&m.ran.result);
    if !simulation.power.is_empty() {
        let _ = writeln!(
            err,
            "notice: --record none: no time and energy per power state (they need the rows)"
        );
    }
    let (code, outcomes) = measure_cmd::report_outcomes(m.outcomes, err);
    let mut errors = measure_cmd::errors(code, &outcomes);
    let count = ratings_cmd::report(m.violations.as_deref(), err);
    let code = ratings.verdict(count, code, &mut errors, err);
    RunOutcome {
        code,
        outcomes,
        errors,
        power: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_parses_all_and_none_only() {
        assert_eq!(Record::parse("all"), Some(Record::All));
        assert_eq!(Record::parse("none"), Some(Record::None));
        assert_eq!(Record::parse("None"), None);
        assert_eq!(Record::parse("checks"), None);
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
