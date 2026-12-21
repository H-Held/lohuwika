// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --record none` (LoHuWiKa#196): measurements while the run goes, no waveform.
//! Each row is measured and dropped, so the memory does not grow with the simulated time.
//! Values are the bits of a normal run (`docs/api/measurements.md`, "Pass/fail mode").

use std::io::Write;
use std::time::Instant;

use lohuwika_core::sim::circuit::{RowSink, Streamed};
use lohuwika_spice::import::Simulation;
use lohuwika_spice::measure::{Outcome, Stream};

use crate::{
    fast_changed, measure_cmd, print_warnings, report, simulation_failed, timing, FastMode,
    RunOutcome, EXIT_CHECK,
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

/// Usage error of `run --record none` with an option that writes a file or needs the
/// rows: `-o` is E1074, the others a plain usage error. `None`: no conflict.
pub(crate) fn conflict(given: &[(bool, &'static str)]) -> Option<&'static str> {
    given.iter().find(|(g, _)| *g).map(|(_, o)| *o)
}

/// Text of E1074.
pub(crate) const NO_FILE: &str = "--record none writes no file";

/// Evaluator of the measurements plus the row count.
struct Sink {
    stream: Stream,
    rows: usize,
}

impl RowSink for Sink {
    fn row(&mut self, row: &[f64]) {
        self.rows += 1;
        self.stream.push(row);
    }

    fn restart(&mut self) {
        self.rows = 0;
        self.stream.restart();
    }
}

/// Measurements of one run, rows not kept.
pub(crate) struct Measured {
    pub ran: Streamed,
    pub outcomes: Vec<Outcome>,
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

/// Run `simulation` with every row going to the measurements; `warning` gets the engine
/// warnings (also of a failed run).
pub(crate) fn run(simulation: &Simulation, warning: &mut String) -> Result<Measured, Failed> {
    let nodes = simulation.circuit.node_names().len();
    let stream = Stream::new(&simulation.measures, nodes)
        .map_err(|d| Failed::Refused(report::diagnostic(&d), d.format()))?;
    let mut sink = Sink { stream, rows: 0 };
    let ran = simulation
        .circuit
        .run_stream(&simulation.settings, warning, &mut sink)
        .map_err(Failed::Run)?;
    Ok(Measured {
        ran,
        outcomes: sink.stream.finish(),
        rows: sink.rows,
    })
}

/// `run --record none` of one netlist after the import: measurement table on `err`, exit
/// code and outcomes as a normal run, no rows written.
pub(crate) fn simulate(
    netlist: &str,
    simulation: &Simulation,
    mode: &mut FastMode,
    timing: &mut timing::Timing,
    err: &mut dyn Write,
) -> RunOutcome {
    let begin = Instant::now();
    let mut warning = String::new();
    let measured = run(simulation, &mut warning);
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
    let r = &m.ran.result;
    timing.plan = m.ran.plan;
    timing.solve = begin.elapsed().saturating_sub(m.ran.plan);
    timing.samples = m.rows;
    timing.fallback = m.ran.fallback;
    timing.solver.clone_from(&r.backend);
    timing.unknowns = r.nodes.len() - 1;
    timing.accepted = r.accepted;
    timing.rejected = r.rejected;
    timing.newton_iterations = r.newton_iterations;
    timing.threads = r.threads;
    if !simulation.power.is_empty() {
        let _ = writeln!(
            err,
            "notice: --record none: no time and energy per power state (they need the rows)"
        );
    }
    let (code, outcomes) = measure_cmd::report_outcomes(m.outcomes, err);
    let errors = if code == EXIT_CHECK {
        vec![("E1001".to_owned(), measure_cmd::failed_text(&outcomes))]
    } else {
        Vec::new()
    };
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
