// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --record none` (LoHuWiKa#196): measurements while the run goes, no waveform;
//! `--record checks` and `--window` (LoHuWiKa#195): only a part of it.
//! `--record on-fail` and `pre-post` (LoHuWiKa#197): only of runs with a failed check.
//! Each row is measured and dropped, so the memory does not grow with the simulated time.
//! Values are the bits of a normal run (`docs/api/measurements.md`, "Pass/fail mode").

use std::collections::VecDeque;
use std::io::Write;
use std::time::Instant;

use lohuwika_core::sim::circuit::{RowSink, Step, Streamed, Table};
use lohuwika_spice::import::Simulation;
use lohuwika_spice::measure::{Outcome, Stream, Watch};
use lohuwika_spice::parts::power::PowerPart;

use crate::progress::Meter;
use crate::ratings_cmd::{Check, Found, Ratings};
use crate::{
    csv, measure_cmd, print_notices, print_warnings, report, save_columns, simulation_failed,
    steady_cmd, timing, FastMode, RunOutcome,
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
    /// Of many runs only those with a failed check (LoHuWiKa#197).
    OnFail,
    /// Of these only so many rows before and after the row where the check fails.
    PrePost(usize, usize),
}

/// Text of E1076.
pub(crate) const NO_ROWS: &str = "pre-post needs x + y > 0";

impl Record {
    /// Whether only runs with a failed check keep rows.
    pub(crate) const fn failed_only(self) -> bool {
        matches!(self, Self::OnFail | Self::PrePost(..))
    }

    /// `all`, `none`, `checks`, `on-fail` or `pre-post=<x>,<y>`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "all" => Some(Self::All),
            "none" => Some(Self::None),
            "checks" => Some(Self::Checks),
            "on-fail" => Some(Self::OnFail),
            _ => {
                let (x, y) = text.strip_prefix("pre-post=")?.split_once(',')?;
                Some(Self::PrePost(x.parse().ok()?, y.parse().ok()?))
            }
        }
    }
}

/// The first given option of `given`, the options that cannot be used together with another one.
/// `None`: no conflict. For `run --record none`, `-o` is checked before (E1074).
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
/// `--record on-fail` or `pre-post` without a `.check`.
const NO_CHECK: (&str, &str) = ("E1075", "--record on-fail needs a .check");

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
        if self.record.failed_only() && simulation.measures.iter().all(|m| m.check.is_none()) {
            return Err(NO_CHECK);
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
            // Ground has no column, but a net that a part shorts to it has one (LoHuWiKa#321).
            let signals: Vec<_> = simulation
                .measures
                .iter()
                .flat_map(|m| m.signals())
                .collect();
            let named = |net: &String| {
                let mut nets = signals.iter().filter(|s| s.voltage).flat_map(|s| &s.nets);
                nets.any(|n| n.eq_ignore_ascii_case(net))
            };
            let grounded = |k: usize| from[k] == 0 && names.nodes.get(k).is_some_and(named);
            (0..from.len())
                .filter(|&k| k == 0 || grounded(k) || (read.contains(&from[k]) && first(k)))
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
    /// Their columns in a row of the solver; `0` after the first one: a net at ground.
    pub columns: Vec<usize>,
    pub window: Option<(f64, f64)>,
}

/// Whether a part gives time and energy per power state, which need all rows. Every library part is
/// in the list, also without `[[power_states]]` (LoHuWiKa#321).
fn power_states(simulation: &Simulation) -> bool {
    simulation.power.iter().any(PowerPart::has_states)
}

/// Whether the measurements can go row by row, so that the other rows and columns need no
/// RAM. A notice names the first line that needs the whole run.
pub(crate) fn streams(simulation: &Simulation, err: &mut dyn Write) -> bool {
    if power_states(simulation) {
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

/// With `--record on-fail` a run keeps so many bytes of rows until its end, less when the RAM
/// budget is used up: then they go to the temporary file. A longer run with a failed check runs
/// again; its rows above this go to the temporary file.
pub(crate) const SHORT: u64 = 4 << 20;

/// The rows `x` before and `y` after the first row at which a check fails (LoHuWiKa#197).
pub(crate) struct Around {
    watch: Watch,
    before: usize,
    after: usize,
    /// Rows still to come after the failure; `None`: no check failed yet.
    left: Option<usize>,
    columns: Vec<usize>,
    /// The last rows, only `columns`.
    rows: VecDeque<Vec<f64>>,
    /// Rows of the run so far.
    seen: usize,
}

impl Around {
    pub(crate) fn new(simulation: &Simulation, kept: &Kept, before: usize, after: usize) -> Self {
        let nodes = simulation.circuit.node_names().len();
        Self {
            watch: Watch::new(&simulation.measures, nodes),
            before,
            after,
            left: None,
            columns: kept.columns.clone(),
            rows: VecDeque::new(),
            seen: 0,
        }
    }

    pub(crate) fn row(&mut self, row: &[f64]) {
        self.seen += 1;
        match &mut self.left {
            Some(0) => return,
            Some(left) => *left -= 1,
            None => {
                if self.watch.fails(row) {
                    self.left = Some(self.after);
                }
                // The row of the failure comes to those before it.
                if self.rows.len() > self.before {
                    self.rows.pop_front();
                }
            }
        }
        // Column 0 is the time only in front; later it is a net at ground (LoHuWiKa#314).
        let columns = self.columns.iter().enumerate();
        let value = |(at, &k)| if at > 0 && k == 0 { 0.0 } else { row[k] };
        self.rows.push_back(columns.map(value).collect());
    }

    fn restart(&mut self) {
        self.watch.restart();
        self.left = None;
        self.rows.clear();
        self.seen = 0;
    }

    /// Bytes of the rows, with their lists, of a run of this length that fails: the next one may.
    fn bytes(&self) -> u64 {
        let most = self.before.saturating_add(self.after).saturating_add(1);
        let row = self.columns.len() * 8 + std::mem::size_of::<Vec<f64>>();
        (self.seen.min(most) * row) as u64
    }

    /// The rows of a run with a failed check. No failure on the way: it is known only after the
    /// last row, which then is the row of the failure.
    pub(crate) fn table(self) -> Table {
        let mut t = Table::default();
        t.keep_columns(Some(self.columns));
        // Each row leaves the RAM when the table has it.
        self.rows.into_iter().for_each(|r| t.push_kept(&r));
        t
    }
}

/// Bytes of all rows of `t`, wherever they are.
pub(crate) fn table_bytes(t: &Table) -> u64 {
    (t.len() * t.columns() * 8) as u64
}

/// Rows a run keeps.
enum Rows {
    All(Table),
    /// `--record on-fail`: a run that is short so far.
    Short(Table),
    /// Its rows were dropped; the bytes they had.
    Long(u64),
    Around(Around),
}

impl Rows {
    fn new(simulation: &Simulation, kept: &Kept, record: Record) -> Self {
        let table = |max| Table::keeping(kept.columns.clone(), max);
        match record {
            Record::OnFail => Self::Short(table(simulation.settings.max_ram)),
            Record::PrePost(x, y) => Self::Around(Around::new(simulation, kept, x, y)),
            _ => Self::All(table(simulation.settings.max_ram)),
        }
    }

    fn row(&mut self, row: &[f64]) {
        match self {
            Self::All(t) => t.push_row(row),
            Self::Short(t) => {
                // Before the row: it may need a new block.
                let bytes = table_bytes(t);
                if bytes + (t.columns() * 8) as u64 > SHORT {
                    *self = Self::Long(bytes);
                } else {
                    t.push_row(row);
                }
            }
            Self::Long(_) => {}
            Self::Around(a) => a.row(row),
        }
    }

    /// The most bytes the rows took, also those in the temporary file (LoHuWiKa#267).
    fn most(&self) -> u64 {
        match self {
            Self::All(t) | Self::Short(t) => table_bytes(t),
            Self::Long(bytes) => *bytes,
            Self::Around(a) => a.bytes(),
        }
    }
}

/// Evaluators of the measurements and the ratings plus the row count, and the chosen part of
/// the waveform.
struct Sink<'a> {
    stream: Stream,
    ratings: Option<Check<'a>>,
    rows: usize,
    kept: Option<(&'a Kept, Rows)>,
    /// Rows at the start of the run.
    fresh: &'a dyn Fn(&'a Kept) -> Rows,
    /// Early size of the rows to keep, asked once.
    early: Option<Early<'a>>,
    /// `--progress=json`, or somebody who can end the run (LoHuWiKa#113).
    progress: Option<&'a mut dyn RowSink>,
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
        if let Some((kept, rows)) = &mut self.kept {
            if kept.window.map_or(true, |(a, b)| (a..=b).contains(&row[0])) {
                rows.row(row);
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
        if let Some((kept, rows)) = &mut self.kept {
            match rows {
                Rows::Around(a) => a.restart(),
                _ => *rows = (self.fresh)(kept),
            }
        }
        if let Some(p) = &mut self.progress {
            p.restart();
        }
    }

    fn step(&mut self, step: &Step<'_>) {
        if let Some(p) = &mut self.progress {
            p.step(step);
        }
    }

    fn done(&self) -> bool {
        self.progress.as_ref().is_some_and(|p| p.done())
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
    /// The most bytes of rows the run held, also of a run whose rows are not wanted.
    pub held: u64,
    /// A check failed, but the run was too long to keep its rows: it has to run again.
    pub repeat: bool,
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
/// engine warnings (also of a failed run). `kept`: rows and columns to keep, `record`: of which
/// runs, `expect`: gets their
/// expected size early. `progress`: told about every step, it may end the run.
pub(crate) fn run(
    simulation: &Simulation,
    ratings: Ratings,
    kept: Option<&Kept>,
    record: Record,
    expect: Option<Expect<'_>>,
    progress: Option<&mut dyn RowSink>,
    warning: &mut String,
) -> Result<Measured, Failed> {
    let nodes = simulation.circuit.node_names().len();
    let stream = Stream::new(&simulation.measures, nodes)
        .map_err(|d| Failed::Refused(report::diagnostic(&d), d.format()))?;
    let fresh = |k: &Kept| Rows::new(simulation, k, record);
    let mut sink = Sink {
        stream,
        ratings: ratings.check(simulation),
        rows: 0,
        kept: kept.map(|k| (k, fresh(k))),
        fresh: &fresh,
        early: expect.map(|tell| {
            let stop = simulation.settings.stop;
            let window = kept.and_then(|k| k.window);
            Early {
                at: 0.05 * stop,
                span: window.map_or(stop, |(a, b)| b - a),
                tell,
            }
        }),
        progress: progress.map(|p| p as &mut dyn RowSink),
    };
    let ran = simulation
        .circuit
        .run_stream(&simulation.settings, warning, &mut sink);
    let violations = sink.ratings.map(Check::finish).unwrap_or_default();
    let ran = match ran {
        Ok(r) => r,
        Err(e) => return Err(Failed::Run(e, violations)),
    };
    let outcomes = sink.stream.finish_run(&ran.result);
    let failed = !crate::step_cmd::passed(&outcomes);
    let mut repeat = false;
    let held = sink.kept.as_ref().map_or(0, |(_, rows)| rows.most());
    let table = match sink.kept.map(|(_, rows)| rows) {
        Some(Rows::All(t)) => Some(t),
        Some(Rows::Short(t)) if failed => Some(t),
        Some(Rows::Around(a)) if failed => Some(a.table()),
        Some(Rows::Long(_)) => {
            repeat = failed;
            None
        }
        _ => None,
    };
    if let Some(Err(e)) = table.as_ref().map(Table::room) {
        return Err(Failed::Run(e, violations));
    }
    Ok(Measured {
        table,
        held,
        repeat,
        ran,
        outcomes,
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
    mut progress: Option<&mut Meter<'_>>,
    err: &mut dyn Write,
) -> RunOutcome {
    if let Some(f) = simulation.ffts.first() {
        let d = f.needs_rows();
        let _ = writeln!(err, "{}", d.format());
        return RunOutcome::failed(vec![report::diagnostic(&d)]);
    }
    let begin = Instant::now();
    let mut warning = String::new();
    let measured = run(
        simulation,
        ratings,
        None,
        Record::None,
        None,
        progress.as_deref_mut().map(|p| p as &mut dyn RowSink),
        &mut warning,
    );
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
    print_notices(err, "", &m.ran.result.notices);
    if let Some(p) = progress {
        p.finished(&m.ran.result);
    }
    steady_cmd::print(
        m.ran.result.pattern.as_deref(),
        simulation.settings.pattern.as_ref(),
        err,
    );
    crate::period_cmd::print(
        m.ran.result.period_cache.as_deref(),
        m.ran.result.pattern.as_deref(),
        err,
    );
    if power_states(simulation) {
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

    #[test]
    fn pre_post_needs_two_whole_numbers() {
        assert_eq!(Record::parse("pre-post=0,7"), Some(Record::PrePost(0, 7)));
        for bad in [
            "pre-post=",
            "pre-post=1",
            "pre-post=1,",
            "pre-post=-1,2",
            "pre-post=1,2,3",
            "prepost=1,2",
        ] {
            assert_eq!(Record::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_on_fail_and_pre_post_keep_failed_runs_only() {
        assert!(Record::OnFail.failed_only() && Record::PrePost(1, 1).failed_only());
        for r in [Record::All, Record::None, Record::Checks] {
            assert!(!r.failed_only(), "{r:?}");
        }
    }

    #[test]
    fn a_window_starts_at_zero_or_later_and_before_its_end() {
        let of = |t: &str| window(Some(&t.to_owned()));
        assert_eq!(of("0, 2m"), Some((0.0, 2e-3)));
        for bad in ["1m,1m", "2m,1m", "-1m,1m", "1m", "1m,", "a,2m"] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert_eq!(window(None), None);
    }
}
