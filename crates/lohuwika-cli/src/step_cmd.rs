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
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lohuwika_core::sim::circuit::{Plans, RowSink, Settings, Table};
use lohuwika_spice::expr::parse_spice_number;
use lohuwika_spice::import::{build_simulation, changed_values, ImportOptions, Simulation};
use lohuwika_spice::measure::{evaluate, Outcome, Verdict};
use lohuwika_spice::netlist::{
    collect_definitions, Deck, FlatNetlist, SourceLoc, StepSweep, Toleranced,
};
use lohuwika_spice::parts::PartLibrary;

use crate::csv::push_g10;
use crate::live::Live;
use crate::many_file::{Unwritten, Wave, Waves};
use crate::ratings_cmd::{self, Found, Ratings};
use crate::record_cmd::{self, Around, Choice, Kept, Record};
use crate::room::Room;
use crate::timing::Timing;
use crate::{
    live, measure_cmd, parts_cmd, print_notices, print_warnings, report, simulation_failed,
    table_file, RunOutcome, EXIT_CHECK, EXIT_INPUT, EXIT_OK,
};

/// Result, in bytes, whose memory must go back to the system (LoHuWiKa#305): more than one block
/// of a table.
const LARGE_RESULT: u64 = 1 << 20;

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
    /// `--timing` (LoHuWiKa#199): one record per run and the sum.
    pub timing: bool,
    pub reuse: Reuse,
    /// Ends the runs early when it is set; their results are then worthless (LoHuWiKa#113).
    pub cancel: Option<&'a AtomicBool>,
}

/// Ends a run as soon as its flag is set.
struct Cancel<'a>(&'a AtomicBool);

impl RowSink for Cancel<'_> {
    fn row(&mut self, _: &[f64]) {}

    fn restart(&mut self) {}

    fn done(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// What all runs share (LoHuWiKa#198).
#[derive(Default)]
pub(crate) struct Reuse {
    /// Plan of the solver.
    plans: Arc<Plans>,
    /// Imports of the runs, one per job when only values of R, C and L differ.
    imports: AtomicUsize,
}

/// The netlist of the run before.
struct Base {
    simulation: Simulation,
    /// Settings of the import.
    settings: Settings,
    /// Only for `.step`: its text form.
    flat: Option<FlatNetlist>,
}

/// Measurements of each run that ran, with its 1-based index.
type Measured = Vec<(usize, Vec<Outcome>)>;

/// Result of one run.
#[derive(Default)]
struct Done {
    /// Its rows (without the step columns), until they are written.
    wave: Option<Wave>,
    /// The most bytes its result takes without a temporary file.
    bytes: u64,
    timing: Timing,
    total: Duration,
    /// What does not follow the temperature.
    temperature: Vec<u8>,
    /// Its warnings and errors, in the order of a single run.
    text: Vec<u8>,
    outcomes: Vec<Outcome>,
    /// Number of exceeded limits; `None`: not checked.
    violations: Option<usize>,
    /// Number of violated limits of library parts.
    limits: usize,
    /// Code of the error that stopped it.
    failed: Option<String>,
    /// Its rows could not be written (LoHuWiKa#207).
    unwritten: bool,
}

impl Done {
    /// Count the exceeded limits of the run and add their table and lines to its messages.
    fn exceeded(&mut self, mode: Ratings, found: &Found) {
        ratings_cmd::clamp_lines(&found.clamps, &mut self.text);
        self.violations = found.ratings.as_ref().map(Vec::len);
        if let Some(list @ [_, ..]) = found.ratings.as_deref() {
            ratings_cmd::table(list, &mut self.text);
        }
        let limits = found.limits.as_deref().unwrap_or_default();
        self.limits = limits.len();
        mode.limit_lines(limits, &mut self.text);
    }
}

/// Exceeded ratings (`None`: no run was checked) and violated part limits over the runs.
fn violations(done: &[Done]) -> (Option<usize>, usize) {
    let ratings = done
        .iter()
        .filter_map(|d| d.violations)
        .reduce(|a, b| a + b);
    (ratings, done.iter().map(|d| d.limits).sum())
}

/// The result of run `k` on its way; also of a run that panicked: nobody waits for it forever.
struct Delivery<'a> {
    k: usize,
    done: Option<Done>,
    room: &'a Room,
    send: &'a Sender<(usize, Option<Done>)>,
}

impl Drop for Delivery<'_> {
    fn drop(&mut self) {
        let done = self.done.take();
        let ran = done.as_ref().filter(|d| d.failed.is_none());
        let held = ran.and_then(|d| d.wave.as_ref()).map_or(0, Wave::bytes);
        self.room.ended(self.k, held, ran.map(|d| d.bytes));
        let _ = self.send.send((self.k, done));
    }
}

/// The result of a run; a run without a result failed, it never passed (LoHuWiKa#207).
fn or_failed(slot: Option<Done>) -> Done {
    slot.unwrap_or_else(|| Done {
        failed: Some(report::RUN.to_owned()),
        ..Done::default()
    })
}

/// Check the stepped parameters against the global `.param` lines: place and text of E1051.
pub(crate) fn unknown_parameter(deck: &Deck, sweep: &StepSweep) -> Option<(SourceLoc, String)> {
    let defs = collect_definitions(deck, &mut Vec::new());
    let known = &defs.scopes[0].params;
    let mut lines = sweep.params.iter().zip(&sweep.locs);
    let (name, loc) = lines.find(|(p, _)| !known.iter().any(|(n, _)| n == *p))?;
    Some((loc.clone(), format!(".step: unknown parameter '{name}'")))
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

    /// Run `runs` on `--jobs` cores, each as soon as the RAM budget has room for its result
    /// (LoHuWiKa#199). The rows go to `waves` in run order, `first` is the number of the first
    /// run. Results without their rows, in run order.
    fn execute(
        &self,
        library: Option<&PartLibrary>,
        runs: &[Vec<f64>],
        first: usize,
        waves: &mut Waves<'_>,
        live: Option<&mut Live<'_>>,
        err: &mut dyn Write,
    ) -> Result<Vec<Done>, RunOutcome> {
        let room = Room::new(runs.len(), self.max_ram, None);
        self.execute_in(&room, library, runs, first, waves, live, err)
    }

    /// [`Runs::execute`] with the places of `room`.
    #[allow(
        clippy::too_many_arguments,
        reason = "one caller, and tests of the room"
    )]
    fn execute_in(
        &self,
        room: &Room,
        library: Option<&PartLibrary>,
        runs: &[Vec<f64>],
        first: usize,
        waves: &mut Waves<'_>,
        mut live: Option<&mut Live<'_>>,
        err: &mut dyn Write,
    ) -> Result<Vec<Done>, RunOutcome> {
        let n = runs.len();
        let jobs = self.jobs(n);
        // With several jobs each run takes one core (062 Findings).
        let threads = if jobs > 1 { Some(1) } else { self.threads };
        let mut done: Vec<Option<Done>> = (0..n).map(|_| None).collect();
        let mut unwritten = None;
        std::thread::scope(|scope| {
            let (send, results) = channel();
            for _ in 0..jobs {
                let send = send.clone();
                scope.spawn(move || {
                    let mut base = None;
                    while let Some(k) = self.next(room) {
                        let mut result = Delivery {
                            k,
                            done: None,
                            room,
                            send: &send,
                        };
                        result.done = Some(self.one(library, &runs[k], threads, room, &mut base));
                    }
                });
            }
            drop(send);
            let mut next = 0;
            while let Some((k, result)) = next_result(&results, live.as_deref_mut()) {
                let d = done[k].insert(or_failed(result));
                if let Some(live) = &mut live {
                    live.run(first + k, &runs[k], &d.outcomes, d.failed.as_deref());
                }
                while let Some(Some(d)) = done.get_mut(next) {
                    let begin = Instant::now();
                    let taken = d.wave.take();
                    // Before the first large result is freed. Not for small ones: many short
                    // runs would lose time.
                    if jobs > 1 && taken.as_ref().is_some_and(|w| w.bytes() > LARGE_RESULT) {
                        crate::heap::return_large_blocks();
                    }
                    let wave = match (&d.failed, &taken) {
                        (Some(code), _) => Err(code.as_str()),
                        (None, Some(w)) => Ok(w),
                        // `--record none`.
                        (None, None) => Err(""),
                    };
                    match waves.write(first + next, &runs[next], wave) {
                        Ok(()) => {}
                        Err(Unwritten::Run) => {
                            d.failed = Some(report::RUN.to_owned());
                            d.unwritten = true;
                            if let Err(Unwritten::File(path)) =
                                waves.write(first + next, &runs[next], Err(report::RUN))
                            {
                                unwritten.get_or_insert(path);
                                room.stop();
                            }
                        }
                        Err(Unwritten::File(path)) => {
                            unwritten.get_or_insert(path);
                            room.stop();
                        }
                    }
                    d.timing.output += begin.elapsed();
                    d.total += begin.elapsed();
                    room.written(next, taken);
                    next += 1;
                }
            }
        });
        if let Some(path) = unwritten {
            return Err(crate::cannot_write(err, &path));
        }
        if jobs > 1 && room.too_small() {
            let _ = writeln!(err, "notice: --jobs 1 because of --max-ram");
        }
        Ok(done.into_iter().map(or_failed).collect())
    }

    /// The next run to start.
    fn next(&self, room: &Room) -> Option<usize> {
        let cancelled = self.cancel.is_some_and(|c| c.load(Ordering::Relaxed));
        if cancelled {
            return None;
        }
        room.take()
    }

    /// Names of the measurements of the runs and whether they have a check, in the order of the
    /// `.meas` lines. Read from the lines, which are the same in every run: `values` may belong
    /// to a run that cannot be built (LoHuWiKa#268).
    fn measures(&self, library: Option<&PartLibrary>, values: &[f64]) -> Vec<(String, bool)> {
        let flat = self.flat(library, values);
        let mut measures: Vec<(String, bool)> = Vec::new();
        for d in &flat.directives {
            if let (".meas" | ".measure", Some(name)) = (d.name.as_str(), d.tokens.get(2)) {
                // Two with one name (E1003) stop every run.
                if !measures.iter().any(|m| m.0 == *name) {
                    measures.push((name.clone(), false));
                }
            }
        }
        for d in flat.directives.iter().filter(|d| d.name == ".check") {
            if let Some(m) = measures.iter_mut().find(|m| d.tokens.get(1) == Some(&m.0)) {
                m.1 = true;
            }
        }
        measures
    }

    /// Jobs for `n` runs.
    fn jobs(&self, n: usize) -> usize {
        let jobs = self.jobs.unwrap_or_else(crate::cores::allowed_cores);
        jobs.clamp(1, n.max(1))
    }

    /// Receiver of the waveforms of at most `n` runs at once.
    fn waves<'w>(
        &'w self,
        n: usize,
        out: &'w mut dyn Write,
        err: &mut dyn Write,
    ) -> Result<Waves<'w>, RunOutcome> {
        let names = std::iter::once(self.label().to_owned())
            .chain(self.columns().iter().cloned())
            .collect();
        let jobs = self.jobs(n);
        let threads = if jobs > 1 { Some(jobs) } else { self.threads };
        let record = self.choice.record != Record::None;
        Waves::new(self.output, record, self.format, names, threads, out)
            .map_err(|e| self.lost(&e, err))
    }

    /// Outcome of a waveform file that cannot be written.
    fn lost(&self, e: &Unwritten, err: &mut dyn Write) -> RunOutcome {
        let path = match e {
            Unwritten::File(path) => path,
            Unwritten::Run => self.output,
        };
        crate::cannot_write(err, path)
    }

    /// The simulation of the run with `values`; `text` gets the import errors.
    fn build(
        &self,
        library: Option<&PartLibrary>,
        values: &[f64],
        text: &mut Vec<u8>,
    ) -> Result<Simulation, RunOutcome> {
        self.import(library, &self.flat(library, values), text)
    }

    /// The netlist of the run with `values`.
    fn flat(&self, library: Option<&PartLibrary>, values: &[f64]) -> FlatNetlist {
        match &self.vary {
            Vary::Params { deck, sweep } => {
                let named: Vec<(String, f64)> = sweep
                    .params
                    .iter()
                    .cloned()
                    .zip(values.iter().copied())
                    .collect();
                self.opt.flatten(deck, library.is_some(), &named)
            }
            Vary::Elements { flat, tol, .. } => tol.apply(flat, values),
        }
    }

    /// As [`Runs::build`], from the run before if only values of R, C and L differ.
    fn build_shared<'s>(
        &self,
        library: Option<&PartLibrary>,
        values: &[f64],
        text: &mut Vec<u8>,
        base: &'s mut Option<Base>,
    ) -> Result<&'s mut Simulation, RunOutcome> {
        let last = base.take();
        let (flat, fits) = match &self.vary {
            Vary::Params { .. } => {
                let flat = self.flat(library, values);
                let fits = last.and_then(|mut b| {
                    let changed = changed_values(b.flat.as_ref()?, &flat)?;
                    b.simulation.set_values(&changed).then_some(b)
                });
                (Some(flat), fits)
            }
            // Part parameters change the expansion of a part: a new import (LoHuWiKa#336).
            Vary::Elements { tol, .. } if !tol.params.is_empty() => (None, None),
            Vary::Elements { tol, .. } => {
                let fits = last.and_then(|mut b| {
                    // Through the text, as in `Toleranced::apply`.
                    let read = |(&k, v): (&usize, &f64)| {
                        parse_spice_number(&format!("{v:e}")).map(|v| (k, v))
                    };
                    let new: Option<Vec<_>> = tol.elements.iter().zip(values).map(read).collect();
                    b.simulation.set_values(&new?).then_some(b)
                });
                (None, fits)
            }
        };
        let mut new = if let Some(b) = fits {
            b
        } else {
            self.reuse.imports.fetch_add(1, Ordering::Relaxed);
            let simulation = match &flat {
                Some(f) => self.import(library, f, text),
                None => self.build(library, values, text),
            }?;
            Base {
                settings: Settings {
                    plans: Some(Arc::clone(&self.reuse.plans)),
                    ..simulation.settings.clone()
                },
                simulation,
                flat: None,
            }
        };
        new.flat = flat;
        new.simulation.settings = new.settings.clone();
        Ok(&mut base.insert(new).simulation)
    }

    /// Import `flat`; `text` gets the errors.
    fn import(
        &self,
        library: Option<&PartLibrary>,
        flat: &FlatNetlist,
        text: &mut Vec<u8>,
    ) -> Result<Simulation, RunOutcome> {
        let mut simulation = match library {
            None => build_simulation(flat, self.opt).map_err(|e| {
                let mut errors = Vec::new();
                for diag in e.diagnostics() {
                    let _ = writeln!(text, "{}", diag.format());
                    errors.push(report::diagnostic(diag));
                }
                RunOutcome::failed(errors)
            }),
            Some(lib) => parts_cmd::from_flat(flat, lib, self.opt, text),
        }?;
        crate::add_pin_currents(&mut simulation, self.save, text)?;
        Ok(simulation)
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
    fn one(
        &self,
        library: Option<&PartLibrary>,
        values: &[f64],
        threads: Option<usize>,
        room: &Room,
        base: &mut Option<Base>,
    ) -> Done {
        let begin = Instant::now();
        let mut d = self.simulate(library, values, threads, room, base);
        d.total = begin.elapsed();
        d
    }

    fn simulate(
        &self,
        library: Option<&PartLibrary>,
        values: &[f64],
        threads: Option<usize>,
        room: &Room,
        base: &mut Option<Base>,
    ) -> Done {
        let mut d = Done::default();
        let begin = Instant::now();
        let simulation = match self.build_shared(library, values, &mut d.text, base) {
            Ok(sim) => sim,
            Err(failed) => return stopped(d, &failed),
        };
        d.timing.parse = begin.elapsed();
        crate::temperature_notices(simulation, &mut d.temperature);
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
        let record = self.choice.record;
        let none = record == Record::None;
        let plan = self
            .choice
            .plan(simulation, self.save)
            .and_then(|p| match p {
                Some(p) => Ok((p, true)),
                // All rows, but row by row to the measurements: one copy in RAM.
                None => Ok((self.choice.kept(simulation, self.save, None)?, false)),
            });
        let (kept, part) = match plan {
            Ok(k) => k,
            Err((code, text)) => {
                let _ = writeln!(d.text, "{text}");
                d.failed = Some(code);
                return d;
            }
        };
        // The notice is for a chosen part only.
        let mut quiet = Vec::new();
        let notices = if part { &mut d.text } else { &mut quiet };
        let row_by_row = none || record_cmd::streams(simulation, notices);
        let mut cancel = self.cancel.map(Cancel);
        let begin = Instant::now();
        let table = if row_by_row {
            let expect = |bytes| room.expect(bytes);
            if none {
                expect(0);
            } else if record.failed_only() {
                expect(record_cmd::SHORT);
            }
            let measured = record_cmd::run(
                simulation,
                self.ratings,
                (!none).then_some(&kept),
                record,
                (!record.failed_only()).then_some(&expect),
                cancel.as_mut().map(|c| c as &mut dyn RowSink),
                &mut warning,
            );
            print_warnings(&mut d.text, "", &warning);
            match measured {
                Ok(m) => {
                    m.time(begin, &mut d.timing);
                    print_notices(&mut d.text, "", &m.ran.result.notices);
                    d.outcomes = m.outcomes;
                    d.exceeded(self.ratings, &m.violations);
                    // Also of a passed run: the next one needs as much (LoHuWiKa#267).
                    if record.failed_only() {
                        d.bytes = m.held;
                    }
                    if m.repeat {
                        let _ = writeln!(
                            d.text,
                            "notice: a check failed: the run is repeated to record all its rows"
                        );
                        match self.again(simulation, &kept) {
                            Ok(t) => t,
                            Err(e) => {
                                let failed = simulation_failed(&mut d.text, self.netlist, &e);
                                return stopped(d, &failed);
                            }
                        }
                    } else {
                        m.table
                    }
                }
                Err(record_cmd::Failed::Refused((code, _), line)) => {
                    let _ = writeln!(d.text, "{line}");
                    d.failed = Some(code);
                    return d;
                }
                Err(record_cmd::Failed::Run(e, found)) => {
                    d.exceeded(self.ratings, &found);
                    d.violations = None;
                    let failed = simulation_failed(&mut d.text, self.netlist, &e);
                    return stopped(d, &failed);
                }
            }
        } else {
            // Its size shows only at the end; the others do not wait for it.
            room.expect(0);
            let settings = &simulation.settings;
            let circuit = &simulation.circuit;
            let ran = match &mut cancel {
                Some(c) => circuit.run_table_watched(settings, &mut warning, None, c),
                None => circuit.run_table_with_warning(settings, &mut warning),
            };
            print_warnings(&mut d.text, "", &warning);
            let result = match ran {
                Ok(t) => {
                    d.timing.plan = t.plan;
                    d.timing.fallback = t.fallback;
                    d.timing.samples = t.len();
                    // Each sample has two lists besides its values.
                    d.bytes = (t.len() * (t.columns() * 8 + 96)) as u64;
                    t.into_samples()
                }
                Err(e) => {
                    ratings_cmd::before_failure(self.ratings, simulation, &mut d.text);
                    let failed = simulation_failed(&mut d.text, self.netlist, &e);
                    return stopped(d, &failed);
                }
            };
            d.timing.counters(&result);
            print_notices(&mut d.text, "", &result.notices);
            d.outcomes = evaluate(&simulation.measures, &result);
            let table = if let Record::PrePost(x, y) = record {
                let mut around = Around::new(simulation, &kept, x, y);
                Table::from_samples(&result)
                    .rows()
                    .for_each(|r| around.row(&r));
                around.table()
            } else {
                Table::from_samples(&simulation.shown(&result))
            };
            let check = self.ratings.check(simulation);
            d.exceeded(self.ratings, &ratings_cmd::found(check, None, &result));
            Some(table)
        };
        d.timing.solve = begin.elapsed().saturating_sub(d.timing.plan);
        if record.failed_only() && passed(&d.outcomes) {
            d.wave = Some(Wave::Passed(kept.head));
            return d;
        }
        let Some(table) = table else {
            return d;
        };
        d.timing.spilled = table.spilled_bytes();
        if !record.failed_only() {
            // Its full size, also of rows in the temporary file.
            d.bytes += record_cmd::table_bytes(&table);
        } else if row_by_row {
            // The rows of a repeated run take the place of the first ones.
            d.bytes = d.bytes.max(table.ram_bytes());
        } else {
            d.bytes += table.ram_bytes();
        }
        let options = table_file::Output {
            format: self.format,
            window: kept.window,
            save: table.kept().is_none().then_some(kept.shown),
            head: Some(kept.head),
            ..table_file::Output::default()
        };
        let begin = Instant::now();
        match Wave::new(table, simulation.start, options) {
            Ok(w) => d.wave = Some(w),
            Err(_) => {
                d.failed = Some(report::RUN.to_owned());
                d.unwritten = true;
            }
        }
        d.timing.output = begin.elapsed();
        d
    }

    /// All rows of a run that has already ended once, with little RAM.
    fn again(
        &self,
        simulation: &mut Simulation,
        kept: &Kept,
    ) -> Result<Option<Table>, lohuwika_core::Error> {
        let few = self
            .max_ram
            .map_or(record_cmd::SHORT, |m| m.min(record_cmd::SHORT));
        simulation.settings.max_ram = Some(few);
        let nothing = &mut String::new();
        let ran = record_cmd::run(
            simulation,
            self.ratings,
            Some(kept),
            Record::All,
            None,
            None,
            nothing,
        );
        match ran {
            Ok(m) => Ok(m.table),
            Err(record_cmd::Failed::Run(e, _)) => Err(e),
            // Not after the first run.
            Err(record_cmd::Failed::Refused(..)) => Ok(None),
        }
    }

    /// Progress, warnings and errors of all runs to `err`, in run order. Returns the measurements
    /// of each run that ran (1-based index) and the failed runs. `values`: also the values of
    /// tolerance runs, whose files do not have them.
    fn collect(
        &self,
        runs: &[Vec<f64>],
        done: Vec<Done>,
        values: bool,
        err: &mut dyn Write,
    ) -> (Measured, Vec<usize>) {
        let n = runs.len();
        let label = self.label();
        let mut failed = Vec::new();
        let mut measured = Vec::new();
        let mut temperature = Vec::new();
        for (k, d) in done.into_iter().enumerate() {
            // Once for all runs with the same text.
            if d.temperature != temperature {
                let _ = err.write_all(&d.temperature);
                temperature = d.temperature;
            }
            // `.step`: one progress line per step with its values; tolerance runs: a line
            // only before the messages of a run (the values are in the CSV).
            if values || matches!(self.vary, Vary::Params { .. }) {
                let named: Vec<String> = self
                    .columns()
                    .iter()
                    .zip(&runs[k])
                    .map(|(p, v)| {
                        let mut t = format!("{p}=");
                        push_g10(&mut t, *v);
                        t
                    })
                    .collect();
                let _ = writeln!(err, "{label} {}/{n}: {}", k + 1, named.join(" "));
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
            if d.failed.is_some() {
                failed.push(k + 1);
            } else {
                measured.push((k + 1, d.outcomes));
            }
        }
        (measured, failed)
    }

    /// `--timing`: one record per run, then their sum with the time since `begin` as total.
    fn times(&self, times: &[(Timing, Duration)], begin: Instant, err: &mut dyn Write) {
        if !self.timing {
            return;
        }
        let mut sum = Timing {
            max_ram: self.max_ram,
            ..Timing::default()
        };
        for (k, (t, total)) in times.iter().enumerate() {
            sum.add(t);
            t.write_as(Some(("run", k + 1)), *total, err);
        }
        sum.write_as(Some(("runs", times.len())), begin.elapsed(), err);
    }

    /// Result of the ratings over all runs (their tables are in the messages of each run);
    /// returns the exit code.
    fn rated(
        &self,
        (exceeded, limits): (Option<usize>, usize),
        code: i32,
        errors: &mut Vec<(String, String)>,
        err: &mut dyn Write,
    ) -> i32 {
        if exceeded == Some(0) {
            ratings_cmd::no_violations(err);
        }
        let code = self.ratings.conclude_runs(limits, code, errors);
        self.ratings
            .verdict(exceeded.unwrap_or(0), code, errors, err)
    }
}

/// The next finished run; `None` after the last one. `live` writes its statistics meanwhile.
fn next_result(
    results: &Receiver<(usize, Option<Done>)>,
    mut live: Option<&mut Live<'_>>,
) -> Option<(usize, Option<Done>)> {
    loop {
        let Some(live) = live.as_deref_mut() else {
            return results.recv().ok();
        };
        match results.recv_timeout(live.wait()) {
            Ok(r) => return Some(r),
            Err(RecvTimeoutError::Timeout) => live.tick(),
            Err(RecvTimeoutError::Disconnected) => return None,
        }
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
/// warnings and the measurements. `target`: `--live` (LoHuWiKa#112); on standard output it takes
/// the place of the CSV.
pub(crate) fn run(
    s: &Runs<'_>,
    target: Option<&live::Target>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let mut nowhere = std::io::sink();
    let (csv, other): (&mut dyn Write, &mut dyn Write) = match target {
        Some(live::Target::Stdout) => (&mut nowhere, out),
        _ => (out, &mut nowhere),
    };
    let mut live = match target.map(|t| Live::open(t, other, err)).transpose() {
        Ok(l) => l,
        Err(code) => {
            return RunOutcome {
                code,
                ..RunOutcome::error(report::RUN, String::new())
            }
        }
    };
    let ran = run_all(s, live.as_mut(), csv, err);
    match live.map(|l| l.finish(err)) {
        Some(true) if ran.code == EXIT_OK => RunOutcome {
            code: EXIT_INPUT,
            ..ran
        },
        _ => ran,
    }
}

/// As [`run`] with an open stream, without files and standard output (LoHuWiKa#113). The caller
/// ends the stream.
pub(crate) fn run_into(s: &Runs<'_>, live: &mut Live<'_>, err: &mut dyn Write) -> RunOutcome {
    run_all(s, Some(live), &mut std::io::sink(), err)
}

fn run_all(
    s: &Runs<'_>,
    live: Option<&mut Live<'_>>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let begin = Instant::now();
    let mut times = Vec::new();
    let ran = match &s.vary {
        Vary::Params { sweep, .. } => run_steps(s, sweep, live, &mut times, out, err),
        Vary::Elements { flat, tol, method } => {
            run_tolerance(s, flat, tol, *method, live, &mut times, out, err)
        }
    };
    if !times.is_empty() {
        s.times(&times, begin, err);
    }
    ran
}

/// `.step`: CSV, progress and the measurement table per step.
fn run_steps(
    s: &Runs<'_>,
    sweep: &StepSweep,
    mut live: Option<&mut Live<'_>>,
    times: &mut Vec<(Timing, Duration)>,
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
    if let (Some(live), Some(first)) = (&mut live, sweep.runs.first()) {
        let measures = s.measures(library.as_ref(), first);
        live.begin(sweep.runs.len(), None, s.columns(), measures);
    }
    let ran = s.waves(sweep.runs.len(), out, err).and_then(|mut w| {
        let done = s.execute(library.as_ref(), &sweep.runs, 0, &mut w, live, err)?;
        w.finish().map_err(|e| s.lost(&e, err))?;
        Ok(done)
    });
    let done = match ran {
        Ok(d) => d,
        Err(failed) => return failed,
    };
    times.extend(done.iter().map(|d| (d.timing.clone(), d.total)));
    let exceeded = violations(&done);
    let (measured, failed) = s.collect(&sweep.runs, done, false, err);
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
        limits: None,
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

/// Monte Carlo or worst case: runs, CSV, statistics and yield (LoHuWiKa#063). `live` only with
/// Monte Carlo.
#[allow(clippy::too_many_arguments, reason = "one caller")]
fn run_tolerance(
    s: &Runs<'_>,
    flat: &FlatNetlist,
    tol: &Toleranced,
    method: Method,
    mut live: Option<&mut Live<'_>>,
    times: &mut Vec<(Timing, Duration)>,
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
    let corners = match method {
        Method::MonteCarlo(..) => None,
        Method::WorstCase => tol.corners(),
    };
    let sensitivity = method == Method::WorstCase && corners.is_none();
    if sensitivity
        && !flat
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
    let (mut runs, varied) = match (method, corners) {
        (Method::MonteCarlo(n, seed), _) => (tol.monte_carlo(n, seed), Vec::new()),
        (Method::WorstCase, Some(corners)) => {
            let _ = writeln!(
                err,
                "notice: worst case: method corners, {} runs",
                corners.len()
            );
            (corners, Vec::new())
        }
        (Method::WorstCase, None) => tol.sensitivity(),
    };
    if let (Some(live), Method::MonteCarlo(n, seed)) = (&mut live, method) {
        let measures = s.measures(library.as_ref(), &nominal[0]);
        live.begin(n, Some(seed), s.columns(), measures);
    }
    let ran = s.waves(runs.len(), out, err).and_then(|mut w| {
        let mut done = s.execute(library.as_ref(), &runs, 0, &mut w, live, err)?;
        if sensitivity {
            let corners = final_corners(tol, &varied, &done);
            let _ = writeln!(
                err,
                "notice: worst case: method sensitivity, {} runs",
                runs.len() + corners.len()
            );
            done.extend(s.execute(library.as_ref(), &corners, runs.len(), &mut w, None, err)?);
            runs.extend(corners);
        }
        let values = w.separate();
        w.finish().map_err(|e| s.lost(&e, err))?;
        Ok((done, values))
    });
    let (done, values) = match ran {
        Ok(d) => d,
        Err(failed) => return failed,
    };
    times.extend(done.iter().map(|d| (d.timing.clone(), d.total)));
    let exceeded = violations(&done);
    let (measured, failed) = s.collect(&runs, done, values, err);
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
        limits: None,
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
    use crate::table_file::Format;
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
            timing: false,
            // TC-198-1: new field, default value.
            reuse: Reuse::default(),
            // TC-113-1: new field, nothing cancels.
            cancel: None,
        };
        // TC-199-1: the rows go through the writer of many runs, same expected text.
        let done = vec![
            Done {
                wave: Some(Wave::Text(b"time,v(a)\n0,1\n".to_vec())),
                ..Done::default()
            },
            Done {
                failed: Some(report::RUN.to_owned()),
                unwritten: true,
                ..Done::default()
            },
        ];
        let mut err = Vec::new();
        let mut csv = Vec::new();
        let mut waves = runs.waves(2, &mut csv, &mut err).ok().expect("stdout");
        for (k, d) in done.iter().enumerate() {
            let wave = d.wave.as_ref().ok_or(report::RUN);
            waves.write(k, &sweep.runs[k], wave).expect("memory");
        }
        drop(waves);
        let (_, failed) = runs.collect(&sweep.runs, done, false, &mut err);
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

    /// Imports and plans of the steps of `text`, and their CSV.
    fn steps(text: &str) -> (usize, usize, String) {
        let deck = read_spice_text(text, ".", "x.cir", &ReadOptions::default());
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
            ratings: Ratings::Warn,
            timing: false,
            reuse: Reuse::default(),
            // TC-113-1: new field, nothing cancels.
            cancel: None,
        };
        let (mut out, mut err) = (Vec::new(), Vec::new());
        assert_eq!(run(&runs, None, &mut out, &mut err).code, EXIT_OK);
        (
            runs.reuse.imports.into_inner(),
            runs.reuse.plans.made(),
            String::from_utf8(out).expect("text"),
        )
    }

    const LIST: &str = "1k 1.1k 1.2k 1.3k 1.4k 1.5k 1.6k 1.7k 1.8k 1.9k";

    /// LoHuWiKa#198 C4, C7: ten element values, one import and one plan.
    #[test]
    fn new_element_values_need_no_new_import_or_plan() {
        let text = format!(
            "t\n.param r=1k\nV1 in 0 PULSE(0 1 0 1n 1n 5u 10u)\nR1 in a {{r}}\nD1 a out dm\n\
             .model dm d(is=1e-14)\nR2 out 0 {{2*r}}\nC1 out 0 1n\n.tran 1u 20u\n\
             .step param r list {LIST}\n"
        );
        let (imports, plans, csv) = steps(&text);
        assert_eq!((imports, plans), (1, 1));
        assert!(csv.contains("\n10,1900,"), "all ten steps ran");
    }

    /// LoHuWiKa#198 C3, C5: an element that comes and goes, and a changed model, need both again.
    #[test]
    fn another_structure_is_imported_and_planned_again() {
        let head = "t\n.param n=1\nV1 in 0 DC 1\nR1 in a 1k\nC1 a 0 1n\n.tran 1u 20u\n";
        // `rs = 0` has no resistor and no inner node.
        let (imports, plans, _) = steps(&format!(
            "{head}D1 a 0 dm\n.model dm d(rs={{n-1}})\n.step param n list 1 2 1\n"
        ));
        assert_eq!((imports, plans), (3, 3));
        // Another diode law: a new import, but the equations have the same form.
        let (imports, plans, _) = steps(&format!(
            "{head}D1 a 0 dm\n.model dm d(is={{n*1e-14}})\n.step param n list 1 2 3\n"
        ));
        assert_eq!((imports, plans), (3, 1));
    }

    /// Most runs that went at once, most bytes held at once and the expected bytes of a run, of 6 runs
    /// on 6 jobs with this `.tran` stop time and `.check`; also their CSV.
    fn room(record: Record, stop: &str, check: &str, ram: u64) -> ((usize, u64), u64, String) {
        let text = format!(
            "t\n.param r=1k\nV1 in 0 sin(0 1 10)\nR1 in out {{r}}\nC1 out 0 1u\n\
             .tran 5u {stop} 0 5u\n.step param r list 1k 1.1k 1.2k 1.3k 1.4k 1.5k\n\
             .meas tran m max v(out)\n.check m {check}\n"
        );
        let deck = read_spice_text(&text, ".", "x.cir", &ReadOptions::default());
        let sweep = step_sweep(&deck).expect("valid").expect("steps");
        let runs = Runs {
            netlist: "x.cir",
            vary: Vary::Params {
                deck: &deck,
                sweep: &sweep,
            },
            opt: &ImportOptions::default(),
            max_steps: None,
            libraries: &[],
            save: &[],
            output: "",
            format: Format::Csv,
            choice: Choice {
                record,
                window: None,
            },
            jobs: Some(6),
            threads: None,
            max_ram: Some(ram),
            ratings: Ratings::Warn,
            timing: false,
            reuse: Reuse::default(),
            // TC-113-1: new field, nothing cancels.
            cancel: None,
        };
        let room = Room::new(sweep.runs.len(), Some(ram), None);
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut waves = runs.waves(6, &mut out, &mut err).ok().expect("memory");
        let done = runs
            .execute_in(&room, None, &sweep.runs, 0, &mut waves, None, &mut err)
            .ok()
            .expect("written");
        waves.finish().expect("memory");
        drop(waves);
        assert!(done.iter().all(|d| d.failed.is_none()));
        let expected = room.expected().expect("known");
        (room.most(), expected, String::from_utf8(out).expect("text"))
    }

    /// LoHuWiKa#267 C1: the rows of runs that pass count for the budget.
    #[test]
    fn rows_of_passed_runs_take_their_place() {
        // 60000 rows of 4 columns: 1.92 MB, two of them in 4.8 MB.
        let ((jobs, held), expected, csv) = room(Record::OnFail, "0.3", "max=2", 4_800_000);
        assert!((1_920_000..2_000_000).contains(&expected), "{expected}");
        assert!(jobs <= 2 && held <= 4_800_000, "{jobs} runs, {held} bytes");
        assert_eq!(csv, "step,r,time,v(in),v(out),i(v1)\n");
    }

    /// LoHuWiKa#267: a run above the budget goes alone, and all of them go.
    #[test]
    fn a_passed_run_above_the_budget_goes_alone() {
        let ((jobs, _), expected, _) = room(Record::OnFail, "0.1", "max=2", 100_000);
        assert!(expected > 100_000);
        assert_eq!(jobs, 1);
    }

    /// LoHuWiKa#267: a run of 5 MB keeps 4 MiB of rows until its end.
    #[test]
    fn a_long_passed_run_takes_the_most_it_keeps() {
        let ((jobs, held), expected, _) = room(Record::OnFail, "0.8", "max=2", 9_000_000);
        assert_eq!(expected, record_cmd::SHORT);
        assert!(jobs <= 2 && held <= 9_000_000, "{jobs} runs, {held} bytes");
    }

    /// LoHuWiKa#267: also the rows of `pre-post`, 101 of 4 values and a list each.
    #[test]
    fn rows_before_and_after_a_failure_take_their_place() {
        let ((jobs, _), expected, csv) =
            room(Record::PrePost(60, 40), "10m", "max=2", 2 * 101 * 56);
        assert_eq!(expected, 101 * 56);
        assert!(jobs <= 2, "{jobs} runs");
        assert_eq!(csv.lines().count(), 1);
    }
}
