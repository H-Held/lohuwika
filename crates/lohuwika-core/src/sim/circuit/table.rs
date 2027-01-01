// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Samples of a transient as one flat table in memory.

use super::compiled::{self, Stop};
use super::linexact;
use super::pack::{Packer, ALL_BITS};
use super::reduce;
use super::spill::{self, free_above_reserve, RamUse, SpillFile};
use super::transient::{self, Counts, Rows};
use super::{Circuit, Method, Sample, Settings, SimResult};
use crate::error::{Error, Result};
use crate::pattern::PatternDetector;
use crate::period_cache::{PeriodCacheCounts, PeriodCacheReport};
use std::borrow::Cow;
use std::time::Duration;

/// Values per block, about 1 MiB: the table grows without copying.
const BLOCK_VALUES: usize = 1 << 17;
/// The free RAM is asked for after this many blocks (budget `auto`).
const ASK_EVERY: usize = 64;
/// Packed blocks kept in RAM (disk full) may use the RAM down to this many free bytes.
const LAST_RAM: u64 = 64 << 20;

/// One block of whole rows.
#[derive(Debug, Clone)]
enum Block {
    Ram(Vec<f64>),
    /// Packed ([`super::pack`], all bits) in the temporary file.
    File {
        rows: usize,
        at: u64,
        bytes: usize,
    },
    /// Packed in RAM: the temporary file could not take it.
    Packed {
        rows: usize,
        bytes: Vec<u8>,
    },
}

/// Result of [`Circuit::run_table`]: rows `time, node voltages without ground, probed
/// currents`. Rows stay in RAM while they fit the RAM budget ([`Settings::max_ram`],
/// LoHuWiKa#194); then blocks are packed without loss into a temporary file (LoHuWiKa#165).
#[derive(Debug, Default)]
pub struct Table {
    /// Names and counters of the run; `samples` is empty.
    pub result: SimResult,
    /// Time to turn the netlist into machine code (zero without [`Settings::compiled`]).
    pub plan: Duration,
    /// Why the general solver did the run although [`Settings::compiled`] was set.
    pub fallback: Option<&'static str>,
    /// Fast level of the result (LoHuWiKa#164); `None`: normal mode. Lower than asked for
    /// after a Newton failure, `None` also when the general solver did the run.
    pub fast: Option<u8>,
    columns: usize,
    blocks: Vec<Block>,
    /// The RAM is used up: finished blocks are packed and leave it.
    to_file: bool,
    spill: Option<SpillFile>,
    /// No file possible (any more): packed blocks stay in RAM.
    no_file: bool,
    /// Time of the first row that found no room (LoHuWiKa#165); later rows are dropped.
    full_at: Option<f64>,
    packer: Packer,
    bytes: Vec<u8>,
    /// Columns of a full row the table keeps (LoHuWiKa#165); `None`: all.
    keep: Option<Vec<usize>>,
    picked: Vec<f64>,
    /// RAM budget of the results, [`Settings::max_ram`]; `None`: `auto`.
    max_ram: Option<u64>,
    /// Bytes of the RAM blocks, counted for the whole process.
    ram: RamUse,
}

impl Clone for Table {
    /// Blocks of the temporary file become packed blocks in RAM; a block the file cannot
    /// give back becomes an empty packed block, which gives `NaN` rows.
    fn clone(&self) -> Self {
        let blocks: Vec<Block> = self
            .blocks
            .iter()
            .map(|b| match b {
                Block::File { rows, at, bytes } => Block::Packed {
                    rows: *rows,
                    bytes: self.file_bytes(*at, *bytes).unwrap_or_default(),
                },
                other => other.clone(),
            })
            .collect();
        let mut ram = RamUse::default();
        ram.add(ram_bytes(&blocks));
        Self {
            result: self.result.clone(),
            plan: self.plan,
            fallback: self.fallback,
            columns: self.columns,
            blocks,
            to_file: self.to_file,
            spill: None,
            no_file: self.no_file,
            full_at: self.full_at,
            fast: self.fast,
            packer: Packer::default(),
            bytes: Vec::new(),
            keep: self.keep.clone(),
            picked: Vec::new(),
            max_ram: self.max_ram,
            ram,
        }
    }
}

impl Table {
    /// Empty table for [`Table::push_row`] that keeps only the columns `keep` of each row (time
    /// is `0`), with the RAM budget `max_ram` as [`Settings::max_ram`] (LoHuWiKa#195). A `0` after
    /// the first column is ground: 0 V (LoHuWiKa#314).
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Table;
    /// let mut t = Table::keeping(vec![0, 2], None);
    /// t.push_row(&[1.0, 2.0, 3.0]);
    /// assert_eq!(t.rows().next().unwrap()[..], [1.0, 3.0]);
    /// ```
    #[must_use]
    pub fn keeping(keep: Vec<usize>, max_ram: Option<u64>) -> Self {
        Self {
            keep: Some(keep),
            max_ram,
            ..Self::default()
        }
    }

    /// Append one row of [`Table::columns`] values: from a run, or from a table read back
    /// from a file (LoHuWiKa#166). Kept in RAM, then in packed blocks.
    pub fn push_row(&mut self, row: &[f64]) {
        if self.full_at.is_some() {
            return;
        }
        if let Some(keep) = &self.keep {
            let mut picked = std::mem::take(&mut self.picked);
            picked.clear();
            let value = |(at, &k)| if at > 0 && k == 0 { 0.0 } else { row[k] };
            picked.extend(keep.iter().enumerate().map(value));
            self.push_kept(&picked);
            self.picked = picked;
            return;
        }
        self.push_kept(row);
    }

    /// Keep only the columns `keep` of a full row (time first; `None`: all) in an empty table
    /// that is read back from a file (LoHuWiKa#226). Fill it with [`Table::push_kept`].
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Table;
    /// let mut t = Table::default();
    /// t.keep_columns(Some(vec![0, 2]));
    /// t.push_kept(&[0.5, 4.0]);
    /// assert_eq!(t.kept(), Some(&[0, 2][..]));
    /// assert_eq!(t.rows().next().as_deref(), Some(&[0.5, 4.0][..]));
    /// ```
    pub fn keep_columns(&mut self, keep: Option<Vec<usize>>) {
        self.keep = keep;
    }

    /// Append one row that has only the kept columns ([`Table::kept`]).
    pub fn push_kept(&mut self, row: &[f64]) {
        if self.full_at.is_some() {
            return;
        }
        self.columns = row.len();
        let columns = row.len().max(1);
        let fits = match self.blocks.last_mut() {
            Some(Block::Ram(v)) if v.len() + row.len() <= v.capacity() => {
                v.extend_from_slice(row);
                true
            }
            _ => false,
        };
        if fits {
            return;
        }
        let capacity = (BLOCK_VALUES / columns).max(1) * columns;
        if !self.to_file {
            self.to_file = match self.max_ram {
                // A given budget: checked for every block, the counter is cheap.
                Some(max) => over_budget(spill::results_in_ram(), block_bytes(capacity), max),
                None if self.blocks.len() % ASK_EVERY == ASK_EVERY - 1 => {
                    let need = ASK_EVERY as u64 * block_bytes(capacity);
                    spill::budget(None)
                        .is_some_and(|b| over_budget(spill::results_in_ram(), need, b))
                }
                None => false,
            };
        }
        if self.to_file {
            if let Some(last) = self.blocks.len().checked_sub(1) {
                if !self.pack_out(last) {
                    self.full_at = Some(row[0]);
                    return;
                }
            }
        }
        let mut v = Vec::with_capacity(capacity);
        v.extend_from_slice(row);
        self.ram.add(block_bytes(v.capacity()));
        self.blocks.push(Block::Ram(v));
    }

    /// Pack RAM block `k` into the temporary file, or into RAM when the file takes nothing;
    /// `false` when that RAM is not free either.
    fn pack_out(&mut self, k: usize) -> bool {
        let Block::Ram(v) = &self.blocks[k] else {
            return true;
        };
        let columns = self.columns.max(1);
        let rows = v.len() / columns;
        let in_ram = block_bytes(v.capacity());
        self.bytes.clear();
        self.packer.pack(v, columns, ALL_BITS, &mut self.bytes);
        if !self.no_file && self.spill.is_none() {
            self.spill = SpillFile::new();
            self.no_file = self.spill.is_none();
        }
        let at = match &mut self.spill {
            // After one failed write the file takes nothing more.
            Some(f) if !self.no_file => f.append(&self.bytes),
            _ => None,
        };
        self.blocks[k] = match at {
            Some(at) => Block::File {
                rows,
                at,
                bytes: self.bytes.len(),
            },
            None => {
                self.no_file = true;
                if free_above_reserve()
                    .is_some_and(|free| free < LAST_RAM + self.bytes.len() as u64)
                {
                    return false;
                }
                Block::Packed {
                    rows,
                    bytes: self.bytes.clone(),
                }
            }
        };
        self.ram.sub(in_ram);
        true
    }

    /// Bytes of a block in the temporary file; `None` when the read fails or the file is too
    /// short (LoHuWiKa#186).
    fn file_bytes(&self, at: u64, bytes: usize) -> Option<Vec<u8>> {
        let mut out = vec![0; bytes];
        self.spill.as_ref()?.read(at, &mut out).ok()?;
        Some(out)
    }

    /// Bytes of the rows still in RAM blocks (unpacked).
    #[must_use]
    pub fn ram_bytes(&self) -> u64 {
        self.ram.bytes()
    }

    /// Bytes of the packed blocks in the temporary file (LoHuWiKa#194: `--timing`).
    #[must_use]
    pub fn spilled_bytes(&self) -> u64 {
        self.blocks
            .iter()
            .map(|b| match b {
                Block::File { bytes, .. } => *bytes as u64,
                _ => 0,
            })
            .sum()
    }

    /// Columns of a full row in this table (time first), when it keeps only some.
    #[must_use]
    pub fn kept(&self) -> Option<&[usize]> {
        self.keep.as_deref()
    }

    /// Values per row.
    #[must_use]
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// Number of rows.
    #[must_use]
    pub fn len(&self) -> usize {
        let columns = self.columns.max(1);
        self.blocks
            .iter()
            .map(|b| match b {
                Block::Ram(v) => v.len() / columns,
                Block::File { rows, .. } | Block::Packed { rows, .. } => *rows,
            })
            .sum()
    }

    /// No rows.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocks.is_empty()
    }

    /// Rows in time order; rows of packed blocks are copies.
    pub fn rows(&self) -> impl Iterator<Item = Cow<'_, [f64]>> {
        let n = self.columns.max(1);
        self.blocks()
            .flat_map(move |b| -> Box<dyn Iterator<Item = Cow<'_, [f64]>>> {
                match b {
                    Cow::Borrowed(s) => Box::new(s.chunks_exact(n).map(Cow::Borrowed)),
                    Cow::Owned(v) => {
                        let rows: Vec<Cow<'_, [f64]>> =
                            v.chunks_exact(n).map(|r| Cow::Owned(r.to_vec())).collect();
                        Box::new(rows.into_iter())
                    }
                }
            })
    }

    /// Consecutive whole rows in pieces, in time order; packed blocks are unpacked one by one.
    pub fn blocks(&self) -> impl Iterator<Item = Cow<'_, [f64]>> {
        let mut packer = Packer::default();
        let columns = self.columns.max(1);
        self.blocks.iter().map(move |b| match b {
            Block::Ram(v) => Cow::Borrowed(&v[..]),
            Block::File { rows, at, bytes } => {
                let raw = self.file_bytes(*at, *bytes).unwrap_or_default();
                Cow::Owned(unpacked(&mut packer, &raw, *rows, columns))
            }
            Block::Packed { rows, bytes } => {
                Cow::Owned(unpacked(&mut packer, bytes, *rows, columns))
            }
        })
    }

    /// The table of a finished run.
    #[must_use]
    pub fn from_samples(r: &SimResult) -> Self {
        let mut table = Self::default();
        table.result.nodes.clone_from(&r.nodes);
        table.result.currents.clone_from(&r.currents);
        let mut row = Vec::new();
        for s in &r.samples {
            row.clear();
            row.push(s.time);
            row.extend(s.volts.iter().skip(1).chain(&s.amps));
            table.push_row(&row);
        }
        table
    }

    /// The run as [`Circuit::run`] returns it.
    #[must_use]
    pub fn into_samples(self) -> SimResult {
        let nodes = self.result.nodes.len();
        let mut samples = Vec::with_capacity(self.len());
        for row in self.rows() {
            let mut volts = Vec::with_capacity(nodes);
            volts.push(0.0);
            volts.extend_from_slice(&row[1..nodes]);
            samples.push(Sample {
                time: row[0],
                volts,
                amps: row[nodes..].to_vec(),
            });
        }
        SimResult {
            samples,
            ..self.result
        }
    }

    /// Error when rows found no room, at the end of a run or of reading a table back
    /// (LoHuWiKa#165, LoHuWiKa#166).
    ///
    /// # Errors
    /// `out of memory for results at t = …`.
    pub fn room(&self) -> Result<()> {
        match self.full_at {
            Some(t) => Err(Error::Solver(format!(
                "{OUT_OF_ROOM} at t = {t:.6e} s; use --save, --digits or --thin"
            ))),
            None => Ok(()),
        }
    }
}

/// Start of the error text when the results fit neither into RAM nor into the temporary file.
pub const OUT_OF_ROOM: &str = "out of memory for results";

/// RAM budget of the results for [`Settings::max_ram`] `max_ram` (LoHuWiKa#194), in bytes:
/// `max_ram` itself, or for `auto` (`None`) 60 % of the free RAM plus the results all tables
/// of this process hold in RAM now. `None`: `auto` and the free RAM is unknown (then nothing
/// leaves the RAM). One budget for the whole process: [`results_in_ram`] counts every table.
///
/// ```
/// use lohuwika_core::sim::circuit::table::ram_budget;
/// assert_eq!(ram_budget(Some(512 << 20)), Some(512 << 20));
/// ```
#[must_use]
pub fn ram_budget(max_ram: Option<u64>) -> Option<u64> {
    spill::budget(max_ram)
}

/// Free RAM of this process in bytes: the smallest of the machine, the cgroup v2 limits
/// (Linux) and the memory limits of the job object (Windows). `None`: unknown.
#[must_use]
pub fn free_ram_room() -> Option<u64> {
    spill::free_room()
}

/// Bytes of unpacked rows in RAM, all tables of this process.
#[must_use]
pub fn results_in_ram() -> u64 {
    spill::results_in_ram()
}

/// Bytes of a RAM block of `values` values.
fn block_bytes(values: usize) -> u64 {
    values as u64 * 8
}

/// Bytes of the RAM blocks among `blocks`.
fn ram_bytes(blocks: &[Block]) -> u64 {
    blocks
        .iter()
        .map(|b| match b {
            Block::Ram(v) => block_bytes(v.capacity()),
            _ => 0,
        })
        .sum()
}

/// A new block of `need` bytes does not fit: `in_ram + need` above `budget`.
fn over_budget(in_ram: u64, need: u64, budget: u64) -> bool {
    in_ram.saturating_add(need) > budget
}

/// Rows of a packed block. A block the system gave back damaged, also one whose bytes are
/// not all used (LoHuWiKa#186), gives `NaN` rows: never silently other numbers.
fn unpacked(packer: &mut Packer, raw: &[u8], rows: usize, columns: usize) -> Vec<f64> {
    let mut out = Vec::with_capacity(rows * columns);
    if packer.unpack(raw, rows, columns, ALL_BITS, &mut out) != Some(raw.len()) {
        out.clear();
        out.resize(rows * columns, f64::NAN);
    }
    out
}

/// Newton failure of the compiled solver, the cue to try the next finer fast level.
pub(super) const NEWTON_FAILED: &str = "Newton iteration failed";

/// Hint after an error of a run in fast mode (LoHuWiKa#164).
const FAST_HINT: &str = "; try without --fast or a lower level";

pub(super) fn run(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    keep: Option<Vec<usize>>,
    watcher: Option<&mut dyn RowSink>,
) -> Result<Table> {
    let mut table = Table {
        keep,
        max_ram: cfg.max_ram,
        ..Table::default()
    };
    let ran = match watcher {
        None => drive(c, cfg, warning, &mut table)?,
        Some(watcher) => {
            let table = &mut table;
            drive(c, cfg, warning, &mut Both { table, watcher })?
        }
    };
    table.result = ran.result;
    table.plan = ran.plan;
    table.fast = ran.fast;
    table.fallback = ran.fallback;
    table.room()?;
    Ok(table)
}

impl RowSink for Table {
    fn row(&mut self, row: &[f64]) {
        self.push_row(row);
    }

    fn restart(&mut self) {
        *self = Table {
            keep: self.keep.take(),
            max_ram: self.max_ram,
            ..Table::default()
        };
    }
}

/// Receiver of the rows of [`Circuit::run_stream`] (LoHuWiKa#196): rows `time, node
/// voltages without ground, probed currents`, in time order.
pub trait RowSink {
    /// One row.
    fn row(&mut self, row: &[f64]);
    /// The rows so far are void: the run starts again (next fast level, general solver).
    fn restart(&mut self);
    /// Time and counters of the run, after each row (LoHuWiKa#019).
    fn step(&mut self, _step: &Step<'_>) {}
    /// The run can end after this row (LoHuWiKa#018).
    fn done(&self) -> bool {
        false
    }
}

/// State of a run after a row (LoHuWiKa#019). Counters start again with [`RowSink::restart`].
#[derive(Debug, Clone, Copy)]
#[non_exhaustive]
pub struct Step<'a> {
    /// Time of the row in s.
    pub time: f64,
    /// Accepted steps so far.
    pub accepted: u32,
    /// Rejected steps so far.
    pub rejected: u32,
    /// Newton iterations so far, with those of the operating point.
    pub newton_iterations: u32,
    /// The detector of [`Settings::pattern`]; it has seen the row.
    pub pattern: Option<&'a PatternDetector>,
    /// Counters of the period cache of [`Settings::period_cache`] (LoHuWiKa#031).
    pub cache: Option<PeriodCacheCounts>,
}

/// Rows for a table and for somebody who watches the run.
struct Both<'a> {
    table: &'a mut Table,
    watcher: &'a mut dyn RowSink,
}

impl RowSink for Both<'_> {
    fn row(&mut self, row: &[f64]) {
        self.table.row(row);
        self.watcher.row(row);
    }

    fn restart(&mut self) {
        self.table.restart();
        self.watcher.restart();
    }

    fn step(&mut self, step: &Step<'_>) {
        self.watcher.step(step);
    }

    fn done(&self) -> bool {
        self.watcher.done()
    }
}

/// Rows for the receiver and for the detector of a pattern.
struct Watched<'a> {
    sink: &'a mut dyn RowSink,
    detector: PatternDetector,
    /// Time of the last row.
    last: f64,
    /// Counters for a solver without the period cache; `None`: it is not asked for.
    cache: Option<PeriodCacheCounts>,
}

impl RowSink for Watched<'_> {
    fn row(&mut self, row: &[f64]) {
        self.sink.row(row);
        self.detector.row(row);
        self.last = row[0];
    }

    fn restart(&mut self) {
        self.sink.restart();
        self.detector.restart();
    }

    fn step(&mut self, step: &Step<'_>) {
        self.sink.step(&Step {
            pattern: Some(&self.detector),
            cache: step.cache.or(self.cache),
            ..*step
        });
    }

    fn done(&self) -> bool {
        self.detector.done() || self.sink.done()
    }
}

/// Result of [`Circuit::run_stream`]: a [`Table`] without its rows.
#[derive(Debug, Default)]
pub struct Streamed {
    /// Names and counters of the run; `samples` is empty.
    pub result: SimResult,
    /// As [`Table::plan`].
    pub plan: Duration,
    /// As [`Table::fallback`].
    pub fallback: Option<&'static str>,
    /// As [`Table::fast`].
    pub fast: Option<u8>,
}

/// [`solve`], with the detector of a pattern if asked.
pub(super) fn drive(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    sink: &mut dyn RowSink,
) -> Result<Streamed> {
    if let Some(cache) = &cfg.period_cache {
        if cfg.pattern.is_none() {
            let text = "E0370: period cache needs a pattern to look for";
            return Err(Error::InvalidArgument(text.into()));
        }
        if !cache.valid() {
            return Err(Error::InvalidArgument(
                "period cache: invalid settings".into(),
            ));
        }
        if cfg.shoot.is_some() {
            return Err(Error::InvalidArgument(
                "period cache: not with a shooting".into(),
            ));
        }
    }
    let Some(pattern) = &cfg.pattern else {
        return solve(c, cfg, warning, sink);
    };
    let detector = PatternDetector::new(c, pattern).ok_or_else(|| {
        let probe = pattern.probe.as_deref().unwrap_or("auto");
        Error::InvalidArgument(format!("pattern: signal '{probe}' not found"))
    })?;
    let mut watched = Watched {
        sink,
        detector,
        last: 0.0,
        cache: cfg
            .period_cache
            .as_ref()
            .map(|_| PeriodCacheCounts::default()),
    };
    let mut ran = solve(c, cfg, warning, &mut watched)?;
    let mut report = watched.detector.report();
    // The rule of the time loops: a run is complete up to 1e-14 s before `stop`.
    if watched.detector.done() && watched.last < cfg.stop - 1e-14 {
        report.ended_at_s = Some(watched.last);
    }
    ran.result.pattern = Some(Box::new(report));
    if cfg.period_cache.is_some() && ran.result.period_cache.is_none() {
        // Only the compiled solver has the cache, and not with Gear.
        let gear = cfg.method == Method::BDF2 && ran.fallback.is_none();
        ran.result.period_cache = Some(Box::new(PeriodCacheReport {
            off: Some(if gear {
                "method=gear has no cache"
            } else {
                "the general solver runs this circuit"
            }),
            ..PeriodCacheReport::default()
        }));
    }
    Ok(ran)
}

/// One row and the counters after it to `sink`. Returns whether the run can end.
fn hand_out(sink: &mut dyn RowSink, row: &[f64], counts: Counts) -> bool {
    sink.row(row);
    sink.step(&Step {
        time: row[0],
        accepted: counts.accepted,
        rejected: counts.rejected,
        newton_iterations: counts.newton_iterations,
        pattern: None,
        cache: counts.cache,
    });
    sink.done()
}

/// [`solve_all`], on the smaller circuit with [`Settings::reduce`] (LoHuWiKa#358).
fn solve(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    sink: &mut dyn RowSink,
) -> Result<Streamed> {
    if cfg.reduce {
        return reduce::run(c, cfg, sink, |c, sink| solve_all(c, cfg, warning, sink));
    }
    solve_all(c, cfg, warning, sink)
}

/// [`Settings::linexact`] (LoHuWiKa#081): exact steps if the circuit is eligible, else
/// [`solve_normal`] with the notice why not.
fn solve_all(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    sink: &mut dyn RowSink,
) -> Result<Streamed> {
    if !cfg.linexact || cfg.shoot.is_some() {
        return solve_normal(c, cfg, warning, sink);
    }
    let notice = match linexact::Plan::new(c, cfg) {
        Ok(plan) => {
            let mut push = |row: &[f64], counts| hand_out(sink, row, counts);
            let result = plan.run(cfg, &mut push)?;
            return Ok(Streamed {
                result,
                ..Streamed::default()
            });
        }
        Err(reason) => format!("linexact: circuit not eligible: {reason}"),
    };
    let add = |text: &mut String| {
        *text = if text.is_empty() {
            notice.clone()
        } else {
            format!("{notice}\n{text}")
        };
    };
    let ran = solve_normal(c, cfg, warning, sink);
    add(warning);
    let mut ran = ran?;
    add(&mut ran.result.warning);
    Ok(ran)
}

/// Run on the compiled solver if asked (fast levels down after a Newton failure), else or
/// after an unsupported circuit on the general solver; rows to `sink`.
fn solve_normal(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    sink: &mut dyn RowSink,
) -> Result<Streamed> {
    if let Some(shoot) = &cfg.shoot {
        let mut push = |row: &[f64], counts| hand_out(sink, row, counts);
        let result = transient::shooting::run_rows(c, cfg, shoot, warning, &mut push)?;
        return Ok(Streamed {
            result,
            fallback: Some("shooting"),
            ..Streamed::default()
        });
    }
    let mut fallback = None;
    let mut cfg = std::borrow::Cow::Borrowed(cfg);
    if cfg.compiled {
        loop {
            let mut push = |row: &[f64], counts| hand_out(sink, row, counts);
            let mut rows = Rows {
                sink: &mut push,
                row: Vec::new(),
                done: false,
            };
            let level = cfg.fast.map(|f| f.level);
            match compiled::run(c, &cfg, warning, &mut rows) {
                Ok((result, plan)) => {
                    return Ok(Streamed {
                        result,
                        plan,
                        fallback: None,
                        fast: level,
                    });
                }
                Err(Stop::Failed(e)) => return Err(with_hint(e, level)),
                // Fast mode: after a Newton failure the next finer level, then the normal
                // mode, before the general solver (the general solver at the same loose
                // tolerances was 8 % off on `smps_s2`).
                Err(Stop::Unsupported(why)) if why == NEWTON_FAILED && level.is_some() => {
                    sink.restart();
                    let finer = level.unwrap_or(0) - 1;
                    cfg = std::borrow::Cow::Owned(cfg.fast_level(finer));
                }
                Err(Stop::Unsupported(why)) => {
                    fallback = Some(why);
                    break;
                }
            }
        }
        sink.restart();
    }
    // The general solver has no guard against drifting oscillations: normal mode.
    let cfg = cfg.fast_level(0);
    let result = transient::run_rows(c, &cfg, warning, &mut |row, counts| {
        hand_out(sink, row, counts)
    })?;
    Ok(Streamed {
        result,
        plan: Duration::ZERO,
        fallback,
        fast: None,
    })
}

/// `e` with [`FAST_HINT`] when it happened at a fast level.
fn with_hint(e: crate::error::Error, level: Option<u8>) -> crate::error::Error {
    use crate::error::Error;
    match (e, level) {
        (Error::Solver(m), Some(_)) => Error::Solver(m + FAST_HINT),
        (Error::InvalidArgument(m), Some(_)) => Error::InvalidArgument(m + FAST_HINT),
        (e, None) => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(k: usize) -> [f64; 3] {
        [k as f64, k as f64 * 0.5, -1.0 / (k as f64 + 1.0)]
    }

    /// The same rows from RAM, the temporary file and packed RAM, also across their borders.
    /// TC-165-1: was the same check with pages of temporary files (LoHuWiKa#162); the blocks
    /// that leave the RAM are packed now (LoHuWiKa#165).
    #[test]
    fn rows_do_not_depend_on_where_they_are_kept() {
        for no_file in [false, true] {
            let mut table = Table::default();
            for k in 0..200_000 {
                // Blocks of 43 690 rows: block 1 goes to the file, later ones to packed RAM.
                table.to_file = k >= 50_000;
                table.no_file = no_file && k >= 120_000;
                table.push_row(&row(k));
            }
            let count = |f: fn(&Block) -> bool| table.blocks.iter().filter(|b| f(b)).count();
            let files = count(|b| matches!(b, Block::File { .. }));
            let packed = count(|b| matches!(b, Block::Packed { .. }));
            let possible = cfg!(any(windows, unix));
            assert_eq!(files > 0, possible, "no_file {no_file}");
            assert_eq!(packed > 0, no_file || !possible, "no_file {no_file}");
            assert_eq!(table.len(), 200_000);
            assert!(table.rows().enumerate().all(|(k, r)| *r == row(k)));
            let copy = table.clone();
            assert!(copy.rows().enumerate().all(|(k, r)| *r == row(k)));
            let joined: Vec<f64> = table.blocks().flat_map(|b| b.to_vec()).collect();
            assert_eq!(joined.len(), 600_000);
        }
    }

    /// LoHuWiKa#314: column 0 is the time in front and ground later.
    #[test]
    fn t314_a_later_column_0_is_ground() {
        let mut table = Table::keeping(vec![0, 2, 0, 1], None);
        table.push_row(&[0.5, 1.0, 2.0]);
        table.push_row(&[0.75, 3.0, 4.0]);
        let rows: Vec<Vec<f64>> = table.rows().map(|r| r.to_vec()).collect();
        assert_eq!(rows, [[0.5, 2.0, 0.0, 1.0], [0.75, 4.0, 0.0, 3.0]]);
    }

    /// Negative: without a later column 0 the values are those of the row, also a time of 0.
    #[test]
    fn t314_other_columns_stay() {
        let mut table = Table::keeping(vec![0, 1], None);
        table.push_row(&[0.0, 1.0, 2.0]);
        table.push_row(&[0.75, 3.0, 4.0]);
        let rows: Vec<Vec<f64>> = table.rows().map(|r| r.to_vec()).collect();
        assert_eq!(rows, [[0.0, 1.0], [0.75, 3.0]]);
    }

    /// LoHuWiKa#194: a budget below one block spills every block but the last one; rows
    /// unchanged; the RAM count of the table holds only that block.
    #[test]
    #[cfg(any(windows, unix))]
    fn a_budget_below_one_block_spills_at_once() {
        let mut table = Table {
            max_ram: Some(1),
            ..Table::default()
        };
        let total = 3 * 43_690 + 10;
        for k in 0..total {
            table.push_row(&row(k));
        }
        let files = table
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::File { .. }))
            .count();
        assert_eq!(files, 3);
        assert!(matches!(table.blocks[3], Block::Ram(_)));
        assert_eq!(table.ram_bytes(), ram_bytes(&table.blocks));
        assert_eq!(table.ram_bytes(), block_bytes(43_690 * 3));
        assert!(table.spilled_bytes() > 0);
        assert!(results_in_ram() >= table.ram_bytes());
        assert!(table.rows().enumerate().all(|(k, r)| *r == row(k)));
    }

    /// LoHuWiKa#194: a budget above the results keeps every block in RAM; the clone counts its
    /// own blocks.
    #[test]
    fn a_large_budget_keeps_every_block_in_ram() {
        let mut table = Table {
            max_ram: Some(u64::MAX),
            ..Table::default()
        };
        for k in 0..3 * 43_690 + 10 {
            table.push_row(&row(k));
        }
        assert!(table.blocks.iter().all(|b| matches!(b, Block::Ram(_))));
        assert_eq!(table.spilled_bytes(), 0);
        assert_eq!(table.ram_bytes(), 4 * block_bytes(43_690 * 3));
        let copy = table.clone();
        assert_eq!(copy.ram_bytes(), ram_bytes(&copy.blocks));
        assert!(copy.ram_bytes() > 0);
    }

    #[test]
    fn a_block_fits_up_to_the_budget_exactly() {
        assert!(!over_budget(3, 5, 8));
        assert!(over_budget(4, 5, 8));
        assert!(over_budget(u64::MAX, 1, u64::MAX - 1));
        assert_eq!(ram_budget(Some(512 << 20)), Some(512 << 20));
    }

    #[test]
    fn rows_without_room_give_the_error_with_the_time() {
        let mut table = Table::default();
        table.push_row(&row(1));
        table.full_at = Some(2.5e-3);
        table.push_row(&row(2));
        assert_eq!(table.len(), 1);
        let e = table.room().expect_err("no room");
        assert_eq!(
            e.message(),
            "out of memory for results at t = 2.500000e-3 s; use --save, --digits or --thin"
        );
    }

    // LoHuWiKa#184: a block that does not unpack gives NaN rows, never other numbers.
    #[test]
    fn a_block_that_does_not_unpack_gives_nan_rows() {
        // Width byte 65: above 64 bits, refused by `unpack`.
        let rows = super::unpacked(&mut Packer::default(), &[65; 16], 3, 2);
        assert_eq!(rows.len(), 6);
        assert!(rows.iter().all(|v| v.is_nan()), "{rows:?}");
    }

    // LoHuWiKa#186: a block the temporary file cannot give back (here: file cut in the middle
    // of block 2) gives NaN rows; the blocks before and after stay unchanged.
    #[test]
    #[cfg(any(windows, unix))]
    fn a_block_the_file_cannot_give_back_gives_nan_rows() {
        let mut table = Table {
            to_file: true,
            ..Table::default()
        };
        // Blocks of 43 690 rows: blocks 0 to 2 go to the file, block 3 stays in RAM.
        let total = 3 * 43_690 + 10;
        for k in 0..total {
            table.push_row(&row(k));
        }
        let Block::File { at, bytes, .. } = table.blocks[2] else {
            panic!("block 2 not in the file: {:?}", table.blocks[2]);
        };
        assert!(matches!(table.blocks[3], Block::Ram(_)));
        table
            .spill
            .as_ref()
            .expect("file")
            .cut(at + bytes as u64 / 2);
        let lost = 2 * 43_690..3 * 43_690;
        let check = |t: &Table| {
            assert_eq!(t.len(), total);
            for (k, r) in t.rows().enumerate() {
                if lost.contains(&k) {
                    assert!(r.iter().all(|v| v.is_nan()), "row {k}: {r:?}");
                } else {
                    assert_eq!(*r, row(k), "row {k}");
                }
            }
        };
        check(&table);
        check(&table.clone());
    }

    // LoHuWiKa#186: the zero buffer of a real block's length (what a failed read left) is
    // damaged, not 300 zeros; the real bytes give the rows back.
    #[test]
    fn a_zero_buffer_of_a_real_block_gives_nan_rows() {
        let values: Vec<f64> = (0..100).flat_map(row).collect();
        let mut bytes = Vec::new();
        Packer::default().pack(&values, 3, ALL_BITS, &mut bytes);
        let back = super::unpacked(&mut Packer::default(), &bytes, 100, 3);
        assert_eq!(back, values);
        let zeros = super::unpacked(&mut Packer::default(), &vec![0; bytes.len()], 100, 3);
        assert_eq!(zeros.len(), 300);
        assert!(zeros.iter().all(|v| v.is_nan()), "{zeros:?}");
    }
}
