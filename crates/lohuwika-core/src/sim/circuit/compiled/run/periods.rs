// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The period cache ([`crate::period_cache`], LoHuWiKa#031) in the time loop of the compiled
//! solver.
//!
//! A period starts at a *mark*. With a clock, a source whose period fits the detected one, marks
//! are exactly one period apart and far from its edges. Without one, a mark is a rising edge of the
//! watched signal. The state at a mark lies between two steps and is interpolated: the solver
//! itself does not notice the cache until a period is repeated. Then only its time moves on.

use std::collections::VecDeque;

use super::super::Compiled;
use super::{NextEvent, Probe, Sim, State};
use crate::pattern::{PatternDetector, PatternSettings};
use crate::period_cache::{
    calm_time, largest, source_until, Flow, Lengths, PeriodCacheCounts, PeriodCacheReport,
    PeriodCacheSettings, PeriodRows, Return, LEARN, MOST_DROPS,
};
use crate::sim::circuit::device::{Kind, Term};
use crate::sim::circuit::transient::shooting::auto::from_source;
use crate::sim::circuit::transient::shooting::{state_count, transition, PeriodStart};
use crate::sim::circuit::transient::{Counts, Rows};
use crate::sim::circuit::{Method, SimResult, Waveform};

const OTHER: &str = "a source does not repeat with the period";

/// The state at the start of a period, ground first.
#[derive(Clone)]
struct Mark {
    t: f64,
    x: Vec<f64>,
    on: Vec<bool>,
    sensed: Vec<bool>,
    /// As in [`State`], times after `t`.
    pending: Vec<(f64, bool)>,
}

/// The period before the first repeated one and the state after it.
struct Entry {
    mark: Mark,
    peaks: Vec<(f64, f64)>,
}

pub(super) struct Cache {
    set: PeriodCacheSettings,
    /// Its tolerances are those of the cache.
    pattern: PatternSettings,
    report: PeriodCacheReport,
    /// Until the pattern is settled.
    detector: Option<PatternDetector>,
    /// The cache does nothing any more.
    off: bool,
    /// Column of the watched signal in a row, and its unknown.
    column: usize,
    unknown: Option<usize>,
    level: f64,
    margin: f64,
    armed: bool,
    /// Time and watched value of the last step.
    last: (f64, f64),
    /// Period of the clock; `None`: free running.
    clock: Option<f64>,
    /// First mark of the clock and number of the next one after it.
    calm: (f64, u64),
    /// Rows since the last mark.
    rows: PeriodRows,
    /// Largest size of each unknown since the last mark, and in the period before it.
    peak: Vec<f64>,
    size: Vec<f64>,
    /// The last marks without a valid entry or since it, at most [`LEARN`] + 1.
    marks: VecDeque<Mark>,
    /// Lengths of the simulated periods.
    lengths: Lengths,
    /// Number of the period that has begun.
    number: u64,
    /// Unknown of each state, and the way back to the steady state.
    back: Option<(Vec<usize>, Return)>,
    entry: Option<Entry>,
    /// Rows of the last simulated whole period, times since its start.
    last_period: PeriodRows,
    /// Periods that may be repeated, as a fraction.
    credit: f64,
}

impl Cache {
    /// The cache of the settings of `c`, if asked for. Not for Gear, whose steps also depend on
    /// the point before the last one: never checked with it.
    pub(super) fn of(c: &Compiled<'_>) -> Option<Box<Self>> {
        if c.cfg.method == Method::BDF2 {
            return None;
        }
        let set = c.cfg.period_cache.clone()?;
        let pattern = c.cfg.pattern.clone()?;
        let detector = PatternDetector::new(c.circuit, &pattern)?;
        Some(Box::new(Self {
            set,
            pattern,
            report: PeriodCacheReport::default(),
            detector: Some(detector),
            off: false,
            column: 0,
            unknown: None,
            level: 0.0,
            margin: 0.0,
            armed: false,
            last: (0.0, 0.0),
            clock: None,
            calm: (0.0, 0),
            rows: PeriodRows::default(),
            peak: vec![0.0; c.n + 1],
            size: vec![0.0; c.n + 1],
            marks: VecDeque::new(),
            lengths: Lengths::default(),
            number: 0,
            back: None,
            entry: None,
            last_period: PeriodRows::default(),
            credit: 0.0,
        }))
    }

    pub(super) fn counts(&self) -> PeriodCacheCounts {
        self.report.counts
    }

    pub(super) fn report(mut self) -> PeriodCacheReport {
        let skipped = self.report.counts.skipped_periods;
        if skipped > 0 {
            // The last reason only tells why the last periods were simulated.
            self.report.off = self.report.off.filter(|_| self.off);
        }
        if self.detector.is_some() {
            self.report.off = Some("no recurring pattern");
        }
        self.report
    }

    /// One row of the run.
    pub(super) fn row(&mut self, row: &[f64]) {
        use crate::sim::circuit::RowSink;
        if self.off {
            return;
        }
        match &mut self.detector {
            Some(d) => d.row(row),
            None => self.rows.push(row),
        }
    }

    fn stop(&mut self, why: &'static str) {
        self.off = true;
        self.entry = None;
        self.report.off = Some(why);
    }

    /// Length of a repeated period.
    fn period(&self) -> f64 {
        self.clock.unwrap_or_else(|| self.lengths.mean())
    }

    /// After an accepted step to `s`.
    pub(super) fn after_step(
        &mut self,
        sim: &mut Sim<'_>,
        s: &mut State,
        result: &SimResult,
        rows: &mut Rows<'_>,
    ) {
        if self.off {
            return;
        }
        let value = |c: &Self| rows.row.get(c.column).copied().unwrap_or(0.0);
        if let Some(d) = &self.detector {
            if d.settled() {
                self.begin(&sim.c, s);
                self.last = (s.t, value(self));
            }
            return;
        }
        for (p, x) in self.peak.iter_mut().zip(&s.x) {
            *p = p.max(x.abs());
        }
        let now = (s.t, value(self));
        let before = std::mem::replace(&mut self.last, now);
        let at = match self.clock {
            Some(period) => {
                let next = self.calm.0 + self.calm.1 as f64 * period;
                (s.t >= next).then(|| {
                    self.calm.1 += 1;
                    next
                })
            }
            None => self.edge(s, before, now),
        };
        let Some(at) = at else {
            return;
        };
        if self.mark(sim, s, at) {
            self.repeat(sim, s, at, result, rows);
        }
    }

    /// The pattern is settled: find the clock.
    fn begin(&mut self, c: &Compiled<'_>, s: &State) {
        let Some(d) = self.detector.take() else {
            return;
        };
        let report = d.report();
        let (Some(period), Some(column), Some(edge)) = (report.period_s, d.column(), d.edge())
        else {
            return self.stop("no recurring pattern");
        };
        self.column = 1 + column;
        self.unknown = match column.checked_sub(c.nodes) {
            None => Some(1 + column),
            Some(k) => match c.probes.get(k) {
                Some(Probe::Unknown(k)) => Some(*k),
                _ => None,
            },
        };
        (self.level, self.margin) = edge;
        self.number = report.edges_seen as u64;
        let mut terms = c.circuit.devices.iter().flat_map(|d| &d.terms);
        if terms.any(|t| matches!(t, Term::Time)) {
            return self.stop("a source is a formula of the time");
        }
        let waves: Vec<&Waveform> = c.sources.iter().map(|s| s.wave).collect();
        if waves.iter().any(|w| source_until(w, s.t, period).1) {
            let Some((own, count)) = from_source(c.circuit, period) else {
                return self.stop("no source has the detected period");
            };
            let period = own * count;
            self.clock = Some(period);
            self.calm = (calm_time(&waves, s.t, period), 0);
        }
        self.report.off = Some("too few periods after the pattern has settled");
    }

    /// Time of a rising edge of the watched signal between two steps.
    fn edge(&mut self, s: &State, before: (f64, f64), now: (f64, f64)) -> Option<f64> {
        if now.1 <= self.level - self.margin {
            self.armed = true;
        }
        if !self.armed || now.1 < self.level || before.1 >= self.level {
            return None;
        }
        self.armed = false;
        let part = (self.level - before.1) / (now.1 - before.1);
        let line = before.0 + part * (now.0 - before.0);
        let Some(k) = self.unknown else {
            return Some(line);
        };
        // On the curve through the last points, so that the state fits.
        let (mut low, mut high) = (before.0, now.0);
        for _ in 0..60 {
            let middle = 0.5 * (low + high);
            if between(s, middle, k) < self.level {
                low = middle;
            } else {
                high = middle;
            }
        }
        Some(high)
    }

    /// A period ends at `at` and the next one begins. Returns whether periods may be repeated.
    fn mark(&mut self, sim: &Sim<'_>, s: &State, at: f64) -> bool {
        let mark = Mark {
            t: at,
            x: (0..s.x.len()).map(|k| between(s, at, k)).collect(),
            on: s.on.clone(),
            sensed: s.sensed.clone(),
            pending: s.pending.iter().map(|p| (p.0 - at, p.1)).collect(),
        };
        let size = mark.x.iter().map(|x| x.abs()).collect();
        self.size = std::mem::replace(&mut self.peak, size);
        let Some(last) = self.marks.back() else {
            // The first mark: the period before it was not whole.
            self.split(at);
            self.marks.push_back(mark);
            return false;
        };
        let start = last.t;
        self.number += 1;
        self.lengths.add(at - start);
        self.marks.push_back(mark.clone());
        while self.marks.len() > LEARN + 1 {
            self.marks.pop_front();
        }
        match self.entry.take() {
            Some(entry) => {
                let mut period = self.split(at);
                period.since(start);
                let off = self.deviation(&mark, &entry, &period);
                if off <= 1.0 {
                    self.report.counts.hits += 1;
                    self.report.counts.recomputed += 1;
                    // The entry stays: a slow drift adds up against it.
                    self.last_period = period;
                    self.entry = Some(entry);
                    return true;
                }
                self.report.counts.misses += 1;
                self.report.counts.dropped += 1;
                self.report.deviations.push(off);
                self.forget();
                self.marks.push_back(mark);
                if self.report.counts.dropped >= MOST_DROPS {
                    self.stop("too many entries were dropped");
                }
                false
            }
            None => {
                let mut period = self.split(at);
                period.since(start);
                self.report.counts.misses += 1;
                if !self.steady(sim, s) {
                    return false;
                }
                self.keep(mark, period);
                if let (Some(by), Some(e)) = (self.set.inject.take(), &mut self.entry) {
                    let tolerance = |x: f64| self.pattern.abs_tol + self.pattern.rel_tol * x;
                    for (x, size) in e.mark.x.iter_mut().zip(&self.size) {
                        *x += by * tolerance(*size);
                    }
                }
                true
            }
        }
    }

    /// Start again without an entry.
    fn forget(&mut self) {
        self.entry = None;
        self.back = None;
        self.marks.clear();
        self.lengths = Lengths::default();
        self.credit = 0.0;
    }

    /// Take the rows up to `at` out; the later ones belong to the next period.
    fn split(&mut self, at: f64) -> PeriodRows {
        let all = std::mem::take(&mut self.rows);
        let mut period = PeriodRows::default();
        for row in all.iter() {
            if row[0] <= at {
                period.push(row);
            } else {
                self.rows.push(row);
            }
        }
        period
    }

    fn keep(&mut self, mark: Mark, period: PeriodRows) {
        self.entry = Some(Entry {
            mark,
            peaks: period.peaks(),
        });
        self.last_period = period;
    }

    /// Largest difference of two states in tolerances; infinite when a switch or gate driver
    /// differs.
    fn distance(&self, a: &Mark, b: &Mark) -> f64 {
        let near = |(a, b): (&(f64, bool), &(f64, bool))| {
            a.0 == b.0 || ((a.0 - b.0).abs() <= 1e-3 * self.period() && a.1 == b.1)
        };
        let same =
            a.on == b.on && a.sensed == b.sensed && a.pending.iter().zip(&b.pending).all(near);
        if !same {
            return f64::INFINITY;
        }
        let each = a.x.iter().zip(&b.x).zip(&self.size);
        largest(each.map(|((a, b), size)| (a - b) / self.tolerance(*size)))
    }

    fn tolerance(&self, size: f64) -> f64 {
        self.pattern.abs_tol + self.pattern.rel_tol * size
    }

    /// Whether the circuit is in its steady state, as near as `q` asks for.
    fn steady(&mut self, sim: &Sim<'_>, s: &State) -> bool {
        let near = self.set.near();
        let Some(last) = self.marks.back() else {
            return false;
        };
        if self.marks.len() <= LEARN {
            return false;
        }
        if self.free(&sim.c, s.t) < 1.0 {
            self.report.off = Some(OTHER);
            return false;
        }
        self.report.off = Some("the periods still change");
        // All of them: a pattern over several periods can be back after LEARN.
        if self.marks.iter().any(|m| self.distance(m, last) > near) {
            return false;
        }
        if self.back.is_none() {
            // More than half of the time that is left does not pay.
            let left = (sim.c.cfg.stop - s.t) / self.period();
            if 4.0 * (state_count(sim.c.circuit) + 2) as f64 > left {
                self.stop("too few periods are left");
                return false;
            }
            match self.way_back(sim, s) {
                Some(b) => self.back = Some(b),
                None => {
                    self.stop("a period could not be simulated from its start");
                    return false;
                }
            }
        }
        match self.way() {
            None => {
                self.stop("the circuit has no single steady state");
                false
            }
            Some(way) if way <= near => {
                self.report.off = None;
                true
            }
            Some(_) => false,
        }
    }

    /// Distance from the steady state in tolerances, from the last [`LEARN`] periods. 0 without a
    /// matrix or with fewer marks; `None`: there is no single steady state.
    fn way(&self) -> Option<f64> {
        let (Some((states, back)), Some(a), Some(b)) =
            (&self.back, self.marks.front(), self.marks.back())
        else {
            return Some(0.0);
        };
        if self.marks.len() <= LEARN {
            return Some(0.0);
        }
        let moved = states.iter().map(|&k| {
            let k = k + 1;
            (b.x[k] - a.x[k]) / self.tolerance(self.size[k])
        });
        let way = back.way(&moved.collect::<Vec<f64>>())?;
        Some(largest(way))
    }

    fn way_back(&self, sim: &Sim<'_>, s: &State) -> Option<(Vec<usize>, Return)> {
        let c = sim.c.circuit;
        let mark = self.marks.back()?;
        let count = c.devices.len();
        let (mut on, mut sensed) = (vec![false; count], vec![false; count]);
        let mut pending = vec![(f64::INFINITY, false); count];
        let (mut switch, mut driver) = (0, 0);
        for (k, d) in c.devices.iter().enumerate() {
            match d.kind() {
                Kind::Sw => {
                    on[k] = mark.on[switch];
                    switch += 1;
                }
                Kind::Drv => {
                    on[k] = mark.on[switch];
                    switch += 2;
                    sensed[k] = mark.sensed[driver];
                    pending[k] = mark.pending[driver];
                    driver += 1;
                }
                _ => {}
            }
        }
        let start = PeriodStart {
            t: mark.t,
            x: mark.x[1..].to_vec(),
            on,
            sensed,
            pending,
        };
        let (states, phi) = transition(c, sim.c.cfg, &start, self.period()).ok()?;
        let units: Vec<f64> = states
            .iter()
            .map(|&k| self.tolerance(self.size[k + 1]))
            .collect();
        let flow = self.clock.is_none().then(|| {
            let slope = |&k: &usize| (s.x[k + 1] - s.x2[k + 1]) / s.h;
            Flow {
                speed: states.iter().map(slope).collect(),
                fixed: states.iter().position(|&k| Some(k + 1) == self.unknown),
            }
        });
        let back = Return::new(&phi, &units, flow.as_ref());
        Some((states, back))
    }

    /// How far a simulated period is from the entry, in tolerances: the state after it, its
    /// smallest and largest values, and the way to the steady state.
    fn deviation(&self, mark: &Mark, entry: &Entry, period: &PeriodRows) -> f64 {
        let peaks = period.peaks();
        let each = entry.peaks.iter().zip(&peaks).flat_map(|(a, b)| {
            let unit = self.tolerance(b.0.abs().max(b.1.abs()));
            // R6: 2e-3 for them with the usual tolerance of 1e-3.
            [(a.0 - b.0) / (2.0 * unit), (a.1 - b.1) / (2.0 * unit)]
        });
        let way = self.way().unwrap_or(f64::INFINITY);
        self.distance(&entry.mark, mark).max(largest(each)).max(way)
    }

    /// Number of periods from `t` on in which every source repeats and no breakpoint comes.
    fn free(&self, c: &Compiled<'_>, t: f64) -> f64 {
        let period = self.period();
        let sources = c.sources.iter().map(|s| source_until(s.wave, t, period));
        let first = sources.fold(f64::INFINITY, |m, (until, _)| m.min(until));
        let after = c.circuit.breakpoints.iter().filter(|&&b| b > t);
        whole(after.fold(first, |m, &b| m.min(b)) - t, period)
    }

    /// Repeat the last period, which ended at `at`, as often as allowed.
    fn repeat(
        &mut self,
        sim: &mut Sim<'_>,
        s: &mut State,
        at: f64,
        result: &SimResult,
        rows: &mut Rows<'_>,
    ) {
        let period = self.period();
        let error = self.lengths.error();
        let free = self.free(&sim.c, s.t);
        self.credit += 1.0 / self.set.guard - 1.0;
        // 1 / 0.05 is a little below 20 or not.
        let count = (self.credit + 1e-9)
            .floor()
            .min(free)
            .min(whole(sim.c.cfg.stop - s.t, period));
        if free - count < 1.0 {
            // A source changes in the next period, and the cycle with it: this is no deviation.
            self.report.off = Some(OTHER);
            let last = self.marks.pop_back();
            self.forget();
            self.marks.extend(last);
        }
        if count < 1.0 {
            return;
        }
        // What a source kept from being repeated is not made up for later.
        self.credit = (self.credit - count).clamp(0.0, 1.0);
        // From the present row on, one period back: so the two rows around each replayed edge are
        // those of a simulated one.
        let after = s.t - at;
        let old = std::mem::take(&mut self.last_period);
        let mut copy = old.between(after, period + after, period);
        let mut present = std::mem::take(&mut rows.row);
        present[0] = period + after;
        copy.push(&present);
        rows.row = present;
        let few = copy.thin(self.pattern.rel_tol, self.pattern.abs_tol);
        let jump = count * period;
        self.report.period_s = Some(period);
        if self.clock.is_none() {
            *self.report.phase_error_s.get_or_insert(0.0) += count * error;
        }
        let n = count as u64;
        let to = s.t + jump;
        let mut counts = Counts::of(result, sim.iterations);
        let mut last = s.t;
        for k in 0..n {
            self.report.counts.hits += 1;
            self.report.counts.skipped_periods += 1;
            counts.cache = Some(self.report.counts);
            let start = at + k as f64 * period;
            for row in few.iter() {
                let t = start + row[0];
                // The last row of the last period comes from the solver, below.
                // Later times are coarser: two rows can fall on one.
                if t > last && t < to && !(k + 1 == n && row[0] >= period + after) {
                    last = t;
                    rows.row.clear();
                    rows.row.push(t);
                    rows.row.extend_from_slice(&row[1..]);
                    rows.done = (rows.sink)(&rows.row, counts);
                }
            }
        }
        let first = self.report.repeated.map_or(self.number, |r| r.0);
        self.report.repeated = Some((first, self.number + n - 1));
        self.number += n;
        // The same state, later.
        s.t = to;
        for p in &mut s.pending {
            p.0 += jump;
        }
        sim.events.fill(NextEvent::default());
        for (since, last) in &mut sim.rings {
            *since += jump;
            *last += jump;
        }
        for m in &mut self.marks {
            m.t += jump;
        }
        self.rows.since(-jump);
        self.last.0 += jump;
        self.calm.1 += n;
        // The row the next step starts from.
        sim.cached = Some(self.report.counts);
        sim.record(s, result, rows);
    }
}

/// Whole periods in `time`; one that is only just complete does not count.
fn whole(time: f64, period: f64) -> f64 {
    (time / period - 1e-6).floor().max(0.0)
}

/// Unknown `k` at a time up to two steps before `s`.
fn between(s: &State, t: f64, k: usize) -> f64 {
    let (a, b, c) = (s.x3[k], s.x2[k], s.x[k]);
    let (h1, h2) = (s.h, s.h2);
    let back = t - s.t;
    if s.smooth >= 3 && h1 > 0.0 && h2 > 0.0 {
        // The parabola through the three points.
        let d1 = (c - b) / h1;
        let d2 = (b - a) / h2;
        return c + back * (d1 + (back + h1) * (d1 - d2) / (h1 + h2));
    }
    if back >= -h1 || h2 <= 0.0 {
        c + back * (c - b) / h1
    } else {
        b + (back + h1) * (b - a) / h2
    }
}

#[cfg(test)]
mod tests {
    use super::whole;

    #[test]
    fn only_complete_periods_count() {
        assert_eq!(whole(3.5, 1.0), 3.0);
        // Just complete (within 1e-6 of a period) does not count, a bit more does.
        assert_eq!(whole(3.0, 1.0), 2.0);
        assert_eq!(whole(3.000_002, 1.0), 3.0);
        assert_eq!(whole(0.0, 1.0), 0.0);
    }
}
