// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Many runs of one netlist in `lohuwika run`: `.step` (LoHuWiKa#062, `docs/api/step.md`)
//! and tolerance runs `--mc` / `--wc` (LoHuWiKa#063, `docs/api/tolerance.md`). One full run
//! per step, on `--jobs` cores at once, written in run order.
//!
//! CSV: first column `step` (or `run`), one column per stepped parameter (or toleranced
//! element), then the columns of the run; the rows of all runs follow each other. A run that
//! fails gives the line `step <i>: error <code>` instead of its rows; the other runs go on,
//! exit 1 at the end.

use std::io::Write;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;

use lohuwika_core::sim::circuit::{Table, Violation};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::measure::{evaluate, Outcome, Verdict};
use lohuwika_spice::netlist::{
    collect_definitions, flatten_stepped, Deck, FlatNetlist, FlattenOptions, StepSweep, Toleranced,
};
use lohuwika_spice::parts::PartLibrary;

use crate::csv::push_g10;
use crate::ratings_cmd::{self, Ratings};
use crate::record_cmd::{self, Choice, Record};
use crate::table_file::Format;
use crate::{
    measure_cmd, parts_cmd, print_warnings, report, save_columns, simulation_failed, table_file,
    RunOutcome, EXIT_CHECK, EXIT_INPUT,
};

/// What changes from run to run.
pub(crate) enum Vary<'a> {
    /// `.step`: global parameters of the deck, flattened per run.
    Params {
        deck: &'a Deck,
        sweep: &'a StepSweep,
    },
    /// `--mc` / `--wc`: element values of the netlist flattened once.
    Elements {
        flat: &'a FlatNetlist,
        tol: &'a Toleranced,
        method: Method,
    },
}

/// What the runs need besides their values.
pub(crate) struct Runs<'a> {
    pub netlist: &'a str,
    pub vary: Vary<'a>,
    pub opt: &'a ImportOptions,
    pub max_steps: Option<u64>,
    pub libraries: &'a [String],
    pub save: &'a [String],
    /// `-o`; empty: standard output.
    pub output: &'a str,
    /// `--format`.
    pub format: table_file::Format,
    /// `--record` and `--window`; `none` (LoHuWiKa#196): no CSV, only the measurement tables
    /// and statistics.
    pub choice: Choice,
    /// `--jobs`; `None`: the allowed cores.
    pub jobs: Option<usize>,
    /// `--threads` (one run): used only with one job.
    pub threads: Option<usize>,
    /// RAM budget of the results (LoHuWiKa#194), the same for every run; `None`: auto.
    pub max_ram: Option<u64>,
    /// `--ratings` (LoHuWiKa#070).
    pub ratings: Ratings,
}

/// Measurements of each run that ran, with its 1-based index.
type Measured = Vec<(usize, Vec<Outcome>)>;

/// Result of one run.
#[derive(Default)]
struct Done {
    /// Header line and rows of its CSV (without the step columns).
    csv: Vec<u8>,
    /// `--format bin`: the same as numbers.
    rows: Option<(Vec<String>, Table)>,
    /// Its warnings and errors, in the order of a single run.
    text: Vec<u8>,
    outcomes: Vec<Outcome>,
    /// Number of exceeded limits; `None`: not checked.
    violations: Option<usize>,
    /// Code of the error that stopped it.
    failed: Option<String>,
    /// Its rows could not be written (LoHuWiKa#207).
    unwritten: bool,
}

impl Done {
    /// Count the exceeded limits of the run and add their table to its messages.
    fn exceeded(&mut self, found: Option<&[Violation]>) {
        self.violations = found.map(<[Violation]>::len);
        if let Some(list @ [_, ..]) = found {
            ratings_cmd::table(list, &mut self.text);
        }
    }
}

/// Sum over the runs; `None`: no run was checked.
fn violations(done: &[Done]) -> Option<usize> {
    done.iter()
        .filter_map(|d| d.violations)
        .reduce(|a, b| a + b)
}

/// The result of a run; a run without a result failed, it never passed (LoHuWiKa#207).
fn or_failed(slot: Option<Done>) -> Done {
    slot.unwrap_or_else(|| Done {
        failed: Some(report::RUN.to_owned()),
        ..Done::default()
    })
}

/// Check the stepped parameters against the global `.param` lines (E1051).
pub(crate) fn unknown_parameter(deck: &Deck, sweep: &StepSweep) -> Option<String> {
    let defs = collect_definitions(deck, &mut Vec::new());
    let known = &defs.scopes[0].params;
    sweep
        .params
        .iter()
        .find(|p| !known.iter().any(|(n, _)| n == *p))
        .cloned()
}

impl Runs<'_> {
    /// Names of the value columns.
    fn columns(&self) -> &[String] {
        match &self.vary {
            Vary::Params { sweep, .. } => &sweep.params,
            Vary::Elements { tol, .. } => &tol.names,
        }
    }

    /// Name of the first column and of a run in messages.
    const fn label(&self) -> &'static str {
        match self.vary {
            Vary::Params { .. } => "step",
            Vary::Elements { .. } => "run",
        }
    }

    /// The part libraries, if any.
    fn library(&self, err: &mut dyn Write) -> Result<Option<PartLibrary>, RunOutcome> {
        if self.libraries.is_empty() {
            Ok(None)
        } else {
            parts_cmd::load(self.libraries, err).map(Some)
        }
    }

    /// Run `runs` on `--jobs` cores; results in run order.
    fn execute(&self, library: Option<&PartLibrary>, runs: &[Vec<f64>]) -> Vec<Done> {
        let n = runs.len();
        if n == 0 {
            return Vec::new();
        }
        let jobs = self
            .jobs
            .unwrap_or_else(crate::cores::allowed_cores)
            .clamp(1, n);
        // With several jobs each run takes one core, output included (062 Findings).
        let threads = if jobs > 1 { Some(1) } else { self.threads };
        let done: Vec<Mutex<Option<Done>>> = (0..n).map(|_| Mutex::new(None)).collect();
        let next = AtomicUsize::new(0);
        let work = || loop {
            let k = next.fetch_add(1, Ordering::Relaxed);
            if k >= n {
                break;
            }
            let d = self.one(library, &runs[k], threads);
            *done[k]
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(d);
        };
        if jobs == 1 {
            work();
        } else {
            std::thread::scope(|scope| {
                for _ in 0..jobs {
                    scope.spawn(work);
                }
            });
        }
        done.into_iter()
            .map(|slot| {
                or_failed(
                    slot.into_inner()
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                )
            })
            .collect()
    }

    /// The simulation of the run with `values`; `text` gets the import errors.
    fn build(
        &self,
        library: Option<&PartLibrary>,
        values: &[f64],
        text: &mut Vec<u8>,
    ) -> Result<Simulation, RunOutcome> {
        let flat = match &self.vary {
            Vary::Params { deck, sweep } => {
                let named: Vec<(String, f64)> = sweep
                    .params
                    .iter()
                    .cloned()
                    .zip(values.iter().copied())
                    .collect();
                flatten_stepped(deck, &FlattenOptions::default(), library.is_some(), &named)
            }
            Vary::Elements { flat, tol, .. } => tol.apply(flat, values),
        };
        match library {
            None => build_simulation(&flat, self.opt).map_err(|e| {
                let mut errors = Vec::new();
                for diag in e.diagnostics() {
                    let _ = writeln!(text, "{}", diag.format());
                    errors.push(report::diagnostic(diag));
                }
                RunOutcome::failed(errors)
            }),
            Some(lib) => parts_cmd::from_flat(&flat, lib, self.opt, text),
        }
    }

    /// Usage error when `--record checks` or `--window` does not fit the first run
    /// (LoHuWiKa#195). A run that cannot be built reports its own error later.
    fn fits(
        &self,
        library: Option<&PartLibrary>,
        runs: &[Vec<f64>],
        err: &mut dyn Write,
    ) -> Result<(), RunOutcome> {
        let (Some(first), true) = (runs.first(), self.choice != Choice::default()) else {
            return Ok(());
        };
        let Ok(simulation) = self.build(library, first, &mut Vec::new()) else {
            return Ok(());
        };
        self.choice
            .fits(&simulation)
            .map_err(|(code, text)| RunOutcome {
                code: report::usage_code(err, code, text),
                ..RunOutcome::error(code, text.to_owned())
            })
    }

    /// One run with `values`: build, run, rows and measurements.
    fn one(&self, library: Option<&PartLibrary>, values: &[f64], threads: Option<usize>) -> Done {
        let mut d = Done::default();
        let mut simulation = match self.build(library, values, &mut d.text) {
            Ok(sim) => sim,
            Err(failed) => return stopped(d, &failed),
        };
        for w in &simulation.warnings {
            let _ = writeln!(d.text, "{}", w.format_with("warning"));
        }
        if !simulation.transient {
            let (what, code) = match self.vary {
                Vary::Params { .. } => (".step", "E1053"),
                Vary::Elements { .. } => ("--mc and --wc", "E1063"),
            };
            let _ = writeln!(
                d.text,
                "{}: error {code}: {what} needs a .tran analysis",
                self.netlist
            );
            d.failed = Some(code.to_owned());
            return d;
        }
        simulation.settings.max_steps = self.max_steps;
        simulation.settings.threads = threads.unwrap_or(0);
        simulation.settings.max_ram = self.max_ram;
        let mut warning = String::new();
        let none = self.choice.record == Record::None;
        let kept = match self.choice.plan(&simulation, self.save) {
            Ok(k) => k,
            Err((code, text)) => {
                let _ = writeln!(d.text, "{text}");
                d.failed = Some(code);
                return d;
            }
        };
        let row_by_row = none || (kept.is_some() && record_cmd::streams(&simulation, &mut d.text));
        let mut options = table_file::Output::default();
        let table = if row_by_row {
            let part = kept.as_ref().filter(|_| !none);
            let measured = record_cmd::run(&simulation, self.ratings, part, &mut warning);
            print_warnings(&mut d.text, "", &warning);
            match measured {
                Ok(m) => {
                    d.outcomes = m.outcomes;
                    d.exceeded(m.violations.as_deref());
                    m.table
                }
                Err(record_cmd::Failed::Refused((code, _), line)) => {
                    let _ = writeln!(d.text, "{line}");
                    d.failed = Some(code);
                    return d;
                }
                Err(record_cmd::Failed::Run(e)) => {
                    let failed = simulation_failed(&mut d.text, self.netlist, &e);
                    return stopped(d, &failed);
                }
            }
        } else {
            let ran = simulation
                .circuit
                .run_table_with_warning(&simulation.settings, &mut warning);
            print_warnings(&mut d.text, "", &warning);
            let result = match ran {
                Ok(t) => t.into_samples(),
                Err(e) => {
                    let failed = simulation_failed(&mut d.text, self.netlist, &e);
                    return stopped(d, &failed);
                }
            };
            let table = Table::from_samples(&simulation.shown(&result));
            if kept.is_none() {
                match save_columns(
                    &table.result.nodes,
                    &table.result.currents,
                    &simulation,
                    self.save,
                ) {
                    Ok(columns) => options.save = columns,
                    Err((code, text)) => {
                        let _ = writeln!(d.text, "{text}");
                        d.failed = Some(code);
                        return d;
                    }
                }
            }
            d.outcomes = evaluate(&simulation.measures, &result);
            let check = self.ratings.check(&simulation.circuit);
            d.exceeded(ratings_cmd::found(check, None, &result).as_deref());
            Some(table)
        };
        let Some(table) = table.filter(|_| !none) else {
            return d;
        };
        if let Some(k) = kept {
            options.window = k.window;
            options.save = table.kept().is_none().then_some(k.shown);
            options.head = Some(k.head);
        }
        if self.format == Format::Binary {
            d.rows = Some(table_file::part(&table, simulation.start, &options));
        } else if table_file::write(&table, simulation.start, &options, threads, &mut d.csv)
            .is_err()
        {
            d.failed = Some(report::RUN.to_owned());
            d.unwritten = true;
            d.outcomes.clear();
            d.violations = None;
        }
        d
    }

    /// CSV of all runs in run order; writes progress and warnings to `err`. Returns the
    /// CSV, the measurements of each run that ran (1-based index) and the failed runs.
    fn collect(
        &self,
        runs: &[Vec<f64>],
        done: Vec<Done>,
        err: &mut dyn Write,
    ) -> (Vec<u8>, Measured, Vec<usize>) {
        let n = runs.len();
        let label = self.label();
        let mut csv = Vec::new();
        let mut all: Option<(Vec<String>, Table)> = None;
        let mut header = false;
        let mut failed = Vec::new();
        let mut measured = Vec::new();
        for (k, d) in done.into_iter().enumerate() {
            let values = &runs[k];
            // `.step`: one progress line per step with its values; tolerance runs: a line
            // only before the messages of a run (the values are in the CSV).
            if matches!(self.vary, Vary::Params { .. }) {
                let named: Vec<String> = self
                    .columns()
                    .iter()
                    .zip(values)
                    .map(|(p, v)| {
                        let mut t = format!("{p}=");
                        push_g10(&mut t, *v);
                        t
                    })
                    .collect();
                let _ = writeln!(err, "step {}/{n}: {}", k + 1, named.join(" "));
            } else if !d.text.is_empty() {
                let _ = writeln!(err, "run {}/{n}:", k + 1);
            }
            let _ = err.write_all(&d.text);
            if d.unwritten {
                let _ = writeln!(
                    err,
                    "lohuwika: error: {label} {}: cannot write its rows",
                    k + 1
                );
            }
            if let Some(code) = &d.failed {
                failed.push(k + 1);
                csv.extend_from_slice(format!("{label} {}: error {code}\n", k + 1).as_bytes());
                continue;
            }
            if let Some((head, rows)) = d.rows {
                let (_, table) = all.get_or_insert_with(|| {
                    let names = std::iter::once(label.to_owned())
                        .chain(self.columns().iter().cloned())
                        .chain(head);
                    (names.collect(), Table::default())
                });
                let mut line: Vec<f64> = std::iter::once((k + 1) as f64)
                    .chain(values.iter().copied())
                    .collect();
                let own = line.len();
                for row in rows.rows() {
                    line.truncate(own);
                    line.extend_from_slice(&row);
                    table.push_row(&line);
                }
                measured.push((k + 1, d.outcomes));
                continue;
            }
            let mut lines = d.csv.split_inclusive(|&b| b == b'\n');
            let head = lines.next().unwrap_or_default();
            if !header {
                header = true;
                let mut h = String::from(label);
                for p in self.columns() {
                    h.push(',');
                    h.push_str(p);
                }
                h.push(',');
                csv.extend_from_slice(h.as_bytes());
                csv.extend_from_slice(head);
            }
            let mut prefix = (k + 1).to_string();
            for v in values {
                prefix.push(',');
                push_g10(&mut prefix, *v);
            }
            prefix.push(',');
            for line in lines {
                csv.extend_from_slice(prefix.as_bytes());
                csv.extend_from_slice(line);
            }
            measured.push((k + 1, d.outcomes));
        }
        if self.format == Format::Binary {
            csv.clear();
        }
        // Failed runs have no rows in a binary file.
        if let Some((head, table)) = all {
            let options = table_file::Output {
                format: Format::Binary,
                head: Some(head),
                ..table_file::Output::default()
            };
            // Into memory: this cannot fail.
            let _ = table_file::write(&table, f64::NEG_INFINITY, &options, None, &mut csv);
        }
        (csv, measured, failed)
    }

    /// Result of the ratings over all runs (their tables are in the messages of each run);
    /// returns the exit code.
    fn rated(
        &self,
        exceeded: Option<usize>,
        code: i32,
        errors: &mut Vec<(String, String)>,
        err: &mut dyn Write,
    ) -> i32 {
        if exceeded == Some(0) {
            ratings_cmd::no_violations(err);
        }
        self.ratings
            .verdict(exceeded.unwrap_or(0), code, errors, err)
    }

    /// Write the CSV to `-o` or `out`.
    fn write(
        &self,
        csv: &[u8],
        out: &mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<(), RunOutcome> {
        // No waveform, or no run for a binary file (its CSV has at least the error lines).
        if self.choice.record == Record::None || csv.is_empty() {
            return Ok(());
        }
        if self.output.is_empty() {
            let _ = out.write_all(csv);
        } else if std::fs::write(self.output, csv).is_err() {
            let _ = writeln!(err, "lohuwika: error: cannot write '{}'", self.output);
            return Err(RunOutcome::error(
                report::RUN,
                format!("cannot write '{}'", self.output),
            ));
        }
        Ok(())
    }
}

/// Exit for failed runs: `lohuwika: error: .step: step 2, 5 failed`.
fn failed_runs(err: &mut dyn Write, what: &str, label: &str, failed: &[usize]) -> RunOutcome {
    let list: Vec<String> = failed.iter().map(ToString::to_string).collect();
    let text = format!("{what}: {label} {} failed", list.join(", "));
    let _ = writeln!(err, "lohuwika: error: {text}");
    RunOutcome::error(report::RUN, text)
}

/// Run every step (`.step`) or tolerance run (`--mc`, `--wc`) and write CSV, progress,
/// warnings and the measurements.
pub(crate) fn run(s: &Runs<'_>, out: &mut dyn Write, err: &mut dyn Write) -> RunOutcome {
    match &s.vary {
        Vary::Params { sweep, .. } => run_steps(s, sweep, out, err),
        Vary::Elements { flat, tol, method } => run_tolerance(s, flat, tol, *method, out, err),
    }
}

/// `.step`: CSV, progress and the measurement table per step.
fn run_steps(
    s: &Runs<'_>,
    sweep: &StepSweep,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let library = match s.library(err) {
        Ok(l) => l,
        Err(failed) => return failed,
    };
    if let Err(failed) = s.fits(library.as_ref(), &sweep.runs, err) {
        return failed;
    }
    let done = s.execute(library.as_ref(), &sweep.runs);
    let exceeded = violations(&done);
    let (csv, measured, failed) = s.collect(&sweep.runs, done, err);
    if let Err(failed) = s.write(&csv, out, err) {
        return failed;
    }
    let code = measure_cmd::report_steps(&measured, err);
    if !failed.is_empty() {
        return failed_runs(err, ".step", "step", &failed);
    }
    let outcomes: Vec<Outcome> = measured.into_iter().flat_map(|(_, o)| o).collect();
    let mut errors = measure_cmd::errors(code, &outcomes);
    let code = s.rated(exceeded, code, &mut errors, err);
    RunOutcome {
        code,
        outcomes,
        errors,
        power: Vec::new(),
    }
}

/// Seed of a Monte Carlo run without `--seed`: from the clock and the process id.
pub(crate) fn new_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    // The low 64 bits change fastest.
    #[allow(clippy::cast_possible_truncation, reason = "low bits wanted")]
    let low = nanos as u64;
    low ^ (u64::from(std::process::id()) << 32)
}

/// Kind of tolerance run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    /// `--mc <n>` with a seed.
    MonteCarlo(usize, u64),
    /// `--wc`.
    WorstCase,
}

/// Monte Carlo or worst case: runs, CSV, statistics and yield (LoHuWiKa#063).
fn run_tolerance(
    s: &Runs<'_>,
    flat: &FlatNetlist,
    tol: &Toleranced,
    method: Method,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let library = match s.library(err) {
        Ok(l) => l,
        Err(failed) => return failed,
    };
    let nominal = [tol.corner(&[], &[], true)];
    if let Err(failed) = s.fits(library.as_ref(), &nominal, err) {
        return failed;
    }
    let (runs, done) = match method {
        Method::MonteCarlo(n, seed) => {
            let runs = tol.monte_carlo(n, seed);
            let done = s.execute(library.as_ref(), &runs);
            (runs, done)
        }
        Method::WorstCase => {
            if let Some(corners) = tol.corners() {
                let _ = writeln!(
                    err,
                    "notice: worst case: method corners, {} runs",
                    corners.len()
                );
                let done = s.execute(library.as_ref(), &corners);
                (corners, done)
            } else {
                if !flat
                    .directives
                    .iter()
                    .any(|d| d.name == ".meas" || d.name == ".measure")
                {
                    let text = format!(
                        "--wc with more than {} corners needs a .meas",
                        lohuwika_spice::netlist::MAX_CORNERS
                    );
                    let _ = writeln!(err, "{}: error E1064: {text}", s.netlist);
                    return RunOutcome {
                        code: EXIT_INPUT,
                        ..RunOutcome::error("E1064", text)
                    };
                }
                let (mut runs, varied) = tol.sensitivity();
                let mut done = s.execute(library.as_ref(), &runs);
                let corners = final_corners(tol, &varied, &done);
                let _ = writeln!(
                    err,
                    "notice: worst case: method sensitivity, {} runs",
                    runs.len() + corners.len()
                );
                done.extend(s.execute(library.as_ref(), &corners));
                runs.extend(corners);
                (runs, done)
            }
        }
    };
    let exceeded = violations(&done);
    let (csv, measured, failed) = s.collect(&runs, done, err);
    if let Err(failed) = s.write(&csv, out, err) {
        return failed;
    }
    let what = match method {
        Method::MonteCarlo(..) => "--mc",
        Method::WorstCase => "--wc",
    };
    let (code, yield_text) = measure_cmd::report_tolerance(&measured, runs.len(), err);
    if !failed.is_empty() {
        return failed_runs(err, what, "run", &failed);
    }
    let mut errors = if code == EXIT_CHECK {
        vec![("E1001".to_owned(), yield_text)]
    } else {
        Vec::new()
    };
    let code = s.rated(exceeded, code, &mut errors, err);
    RunOutcome {
        code,
        outcomes: Vec::new(),
        errors,
        power: Vec::new(),
    }
}

/// Final corners of the sensitivity method: per measurement the corner up and the corner
/// down, each once. The slope of a measurement to an element is its value with the element
/// at its upper edge minus the nominal value; an undefined value gives slope 0.
fn final_corners(tol: &Toleranced, varied: &[usize], done: &[Done]) -> Vec<Vec<f64>> {
    let Some(nominal) = done.first() else {
        return Vec::new();
    };
    let mut corners: Vec<Vec<f64>> = Vec::new();
    for (m, o) in nominal.outcomes.iter().enumerate() {
        let slope: Vec<f64> = (0..varied.len())
            .map(|e| {
                let value = done
                    .get(e + 1)
                    .and_then(|d| d.outcomes.get(m))
                    .and_then(|o| o.value);
                match (value, o.value) {
                    (Some(a), Some(b)) => a - b,
                    _ => 0.0,
                }
            })
            .collect();
        for up in [true, false] {
            let c = tol.corner(varied, &slope, up);
            if !corners
                .iter()
                .any(|k| k.iter().zip(&c).all(|(a, b)| a.to_bits() == b.to_bits()))
            {
                corners.push(c);
            }
        }
    }
    corners
}

/// A step stopped by `failed`: its first error code.
fn stopped(mut d: Done, failed: &RunOutcome) -> Done {
    d.failed = Some(
        failed
            .errors
            .first()
            .map_or_else(|| report::RUN.to_owned(), |e| e.0.clone()),
    );
    d
}

/// Exit code of a run whose `.step` or `.tol` lines cannot run (E1050 to E1053, E1062,
/// E1063) with the netlist line.
pub(crate) fn refused(
    err: &mut dyn Write,
    code: &str,
    file: &str,
    line: usize,
    text: &str,
) -> RunOutcome {
    let _ = writeln!(err, "{file}:{line}: error {code}: {text}");
    RunOutcome {
        code: EXIT_INPUT,
        ..RunOutcome::error(code, text.to_owned())
    }
}

/// Whether every check of a run passed (a run without checks passes).
pub(crate) fn passed(outcomes: &[Outcome]) -> bool {
    outcomes
        .iter()
        .all(|o| o.check.is_none() || o.verdict == Verdict::Pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_spice::netlist::{read_spice_text, step_sweep, ReadOptions};

    /// LoHuWiKa#207 R3: a run without a result is a failed run.
    #[test]
    fn a_run_without_a_result_failed() {
        assert_eq!(or_failed(None).failed.as_deref(), Some(report::RUN));
        let ran = Done::default();
        assert_eq!(or_failed(Some(ran)).failed, None);
    }

    /// LoHuWiKa#207 R2, C3: rows that could not be written give a message.
    #[test]
    fn unwritten_rows_give_a_message() {
        let deck = read_spice_text(
            "t\n.param r=1k\nR1 a 0 {r}\n.step param r list 1k 2k\n",
            ".",
            "x.cir",
            &ReadOptions::default(),
        );
        let sweep = step_sweep(&deck).expect("valid").expect("steps");
        let opt = ImportOptions::default();
        let runs = Runs {
            netlist: "x.cir",
            vary: Vary::Params {
                deck: &deck,
                sweep: &sweep,
            },
            opt: &opt,
            max_steps: None,
            libraries: &[],
            save: &[],
            output: "",
            format: Format::Csv,
            choice: Choice::default(),
            jobs: Some(1),
            threads: None,
            max_ram: None,
            // TC-070-3: new field, default value.
            ratings: Ratings::Warn,
        };
        let done = vec![
            Done {
                csv: b"time,v(a)\n0,1\n".to_vec(),
                ..Done::default()
            },
            Done {
                failed: Some(report::RUN.to_owned()),
                unwritten: true,
                ..Done::default()
            },
        ];
        let mut err = Vec::new();
        let (csv, _, failed) = runs.collect(&sweep.runs, done, &mut err);
        let err = String::from_utf8(err).expect("text");
        assert_eq!(
            err,
            "step 1/2: r=1000\nstep 2/2: r=2000\nlohuwika: error: step 2: cannot write its rows\n"
        );
        assert_eq!(failed, vec![2]);
        assert_eq!(
            String::from_utf8(csv).expect("text"),
            format!(
                "step,r,time,v(a)\n1,1000,0,1\nstep 2: error {}\n",
                report::RUN
            )
        );
    }
}
