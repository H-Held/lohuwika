// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Detection of a recurring pattern (LoHuWiKa#018): when does a circuit repeat its cycle, and
//! with which period?
//!
//! The detector reads the rows of a run. It never changes a value or a step. A run asks for it
//! with [`Settings::pattern`](crate::sim::circuit::Settings::pattern).
//!
//! **Edges.** A period starts where the watched signal rises through its level. The level is the
//! middle between minimum and maximum of the last period, before the first one of a window that
//! grows with the time, so that the start of the run is forgotten. An edge counts when the
//! signal was 5 % of the peak-to-peak value below the level and gets 5 % above it. A signal
//! whose peak-to-peak value is below 1e-4 of its range since the start has no edges.
//!
//! **Settled.** Minimum, maximum, mean and RMS value of every column and the length of the
//! period are compared with the period before.

use crate::sim::circuit::{Circuit, RowSink};

/// Share of the peak-to-peak value that an edge needs below and above the level.
const HYSTERESIS: f64 = 0.05;
/// Smallest peak-to-peak value of a pattern, relative to the range since the start.
const SMALLEST: f64 = 1e-4;

/// What to watch and when a pattern counts as settled.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternSettings {
    /// Signal `v(<net>)` or `i(<element>)`; `None`: the node voltage with the most edges, as
    /// soon as one has `2 * cycles + 1`.
    pub probe: Option<String>,
    /// Largest relative change from period to period.
    pub rel_tol: f64,
    /// Added to it, in V or A.
    pub abs_tol: f64,
    /// Number of consecutive periods within the tolerance.
    pub cycles: usize,
    /// End the run when the pattern is settled, after this many further periods.
    pub stop_after: Option<usize>,
    /// With `stop_after`: the run does not end before this time in s, and the further periods
    /// count from it (LoHuWiKa#273).
    pub stop_from: f64,
}

impl Default for PatternSettings {
    fn default() -> Self {
        Self {
            probe: None,
            rel_tol: 1e-3,
            abs_tol: 1e-6,
            cycles: 3,
            stop_after: None,
            stop_from: 0.0,
        }
    }
}

/// Result of the detection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternStatus {
    /// The pattern repeats within the tolerance.
    Settled,
    /// There is a pattern, but it still changes.
    NotSettled,
    /// Fewer than `2 * cycles + 1` rising edges.
    NoPattern,
}

/// Report of the detection.
///
/// `Settled` compares neighbouring periods only. With a time constant `tau` much longer than the
/// period `T` it comes while a value is still about `change * tau / T` away from its final
/// value, where `change` is the last change per period. Do not take a settled value for the
/// final one.
///
/// ```
/// use lohuwika_core::pattern::{PatternSettings, PatternStatus};
/// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
/// let mut c = Circuit::new();
/// let square = Waveform { pulse: true, high: 1.0, rise: 1e-6, fall: 1e-6, on: 5e-4,
///     period: 1e-3, ..Waveform::default() };
/// c.voltage("in", "0", square, "i(v1)").unwrap();
/// c.resistor("in", "0", 1e3).unwrap();
/// let pattern = PatternSettings { probe: Some("v(in)".into()), ..PatternSettings::default() };
/// let s = Settings { stop: 0.02, max_step: 1e-5, adaptive: true, pattern: Some(pattern),
///     ..Settings::default() };
/// let report = c.run(&s).unwrap().pattern.unwrap();
/// assert_eq!(report.status, PatternStatus::Settled);
/// assert!((report.period_s.unwrap() - 1e-3).abs() < 1e-6);
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct PatternReport {
    /// Watched signal; with `None` in the settings the chosen one.
    pub probe: String,
    /// Its level at the end of the detection.
    pub level: f64,
    /// Result.
    pub status: PatternStatus,
    /// Length of the last period; `None` with [`PatternStatus::NoPattern`].
    pub period_s: Option<f64>,
    /// End of the last period needed; only with [`PatternStatus::Settled`].
    pub settled_at_s: Option<f64>,
    /// Periods until then, 0 when not settled.
    pub settle_cycles: usize,
    /// The change over the last compared period that is furthest from the tolerance, in V, A or
    /// s; 0 when no two periods were compared.
    pub largest_change: f64,
    /// What changed: `min`, `max`, `mean` or `rms` of a column, or `period`.
    pub largest_change_metric: String,
    /// Rising edges until the detection ended.
    pub edges_seen: usize,
    /// Periods that were compared with the one before (LoHuWiKa#019).
    pub cycles_compared: usize,
    /// Time of the last row in s when the run ended before its stop time (LoHuWiKa#273).
    pub ended_at_s: Option<f64>,
}

#[derive(Debug, Clone, Copy)]
struct Range {
    min: f64,
    max: f64,
}

impl Range {
    fn of(v: f64) -> Self {
        Self { min: v, max: v }
    }

    fn with(self, o: Self) -> Self {
        Self {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }

    fn size(self) -> f64 {
        self.max - self.min
    }
}

/// What one row means for the edges of a signal.
#[derive(Debug, Default)]
struct Event {
    /// The crossing seen before was no edge.
    cancel: bool,
    /// The signal crossed its level at this time.
    cross: Option<f64>,
    /// The last crossing is an edge.
    edge: bool,
}

/// Edges of one signal.
#[derive(Debug, Clone)]
struct Edges {
    /// First and last row: time and value.
    first: f64,
    last: (f64, f64),
    /// Range of the window before and of this one, which starts at `start`.
    before: Range,
    now: Range,
    start: f64,
    /// Rows of both windows.
    rows: (usize, usize),
    /// Range since the first row.
    whole: Range,
    level: f64,
    /// The signal was far enough below the level.
    armed: bool,
    crossing: Option<f64>,
    count: usize,
    edge: Option<f64>,
    period: Option<f64>,
}

impl Edges {
    fn new(t: f64, v: f64) -> Self {
        let r = Range::of(v);
        Self {
            first: t,
            last: (t, v),
            before: r,
            now: r,
            start: t,
            rows: (0, 1),
            whole: r,
            level: v,
            armed: false,
            crossing: None,
            count: 0,
            edge: None,
            period: None,
        }
    }

    /// The signal has no pattern: its peak-to-peak value is too small.
    fn is_flat(&self, abs_tol: f64) -> bool {
        let size = self.before.with(self.now).size();
        size < 4.0 * abs_tol || size < SMALLEST * self.whole.size()
    }

    fn next_window(&mut self, t: f64, v: f64) {
        self.before = self.now;
        self.now = Range::of(v);
        self.start = t;
        self.rows = (self.rows.1, 1);
    }

    fn row(&mut self, t: f64, v: f64, abs_tol: f64) -> Event {
        let mut event = Event::default();
        let (t0, v0) = std::mem::replace(&mut self.last, (t, v));
        // One row alone is no constant part.
        let flat = self.rows.0 > 1 && self.is_flat(abs_tol);
        self.rows.1 += 1;
        self.whole = self.whole.with(Range::of(v));
        self.now = self.now.with(Range::of(v));
        let length = (0.5 * (self.start - self.first)).max(4.0 * self.period.unwrap_or(0.0));
        if t - self.start > length {
            self.next_window(t, v);
        }
        let range = self.before.with(self.now);
        let margin = (HYSTERESIS * range.size()).max(abs_tol);
        if self.is_flat(abs_tol) {
            self.armed = false;
            event.cancel = self.crossing.take().is_some();
            return event;
        }
        self.level = 0.5 * (range.min + range.max);
        // The signal rises for the first time after a constant part.
        if flat && v0 <= self.level - margin {
            self.armed = true;
        }
        if v <= self.level - margin {
            self.armed = true;
            event.cancel = self.crossing.take().is_some();
        } else if self.armed && self.crossing.is_none() && v >= self.level {
            // The level may have moved below the last value: the crossing is then there.
            let part = ((self.level - v0) / (v - v0)).clamp(0.0, 1.0);
            self.crossing = Some(t0 + part * (t - t0));
            event.cross = self.crossing;
        }
        if v >= self.level + margin {
            if let Some(at) = self.crossing.take() {
                event.edge = true;
                self.armed = false;
                self.count += 1;
                self.period = self.edge.map(|e| at - e);
                self.edge = Some(at);
                self.next_window(t, v);
            }
        }
        event
    }
}

/// Minimum, maximum and integrals of every column over a time.
#[derive(Debug, Clone, Default)]
struct Sums {
    start: f64,
    /// The time starts at an edge.
    from_edge: bool,
    columns: Vec<ColumnSums>,
}

#[derive(Debug, Clone, Copy)]
struct ColumnSums {
    range: Range,
    integral: f64,
    squares: f64,
}

impl Sums {
    fn new(start: f64, from_edge: bool, values: impl Iterator<Item = f64>) -> Self {
        let column = |v| ColumnSums {
            range: Range::of(v),
            integral: 0.0,
            squares: 0.0,
        };
        Self {
            start,
            from_edge,
            columns: values.map(column).collect(),
        }
    }

    /// Add the straight lines from `a` to `b` over the time `dt`.
    fn add(&mut self, dt: f64, lines: impl Iterator<Item = (f64, f64)>) {
        for (c, (a, b)) in self.columns.iter_mut().zip(lines) {
            c.range = c.range.with(Range::of(b));
            c.integral += 0.5 * dt * (a + b);
            c.squares += 0.5 * dt * (a * a + b * b);
        }
    }

    /// Add the time after this one.
    fn join(&mut self, next: &Self) {
        for (a, b) in self.columns.iter_mut().zip(&next.columns) {
            a.range = a.range.with(b.range);
            a.integral += b.integral;
            a.squares += b.squares;
        }
    }

    /// Minimum, maximum, mean and RMS value of every column over the time `period`.
    fn metrics(&self, period: f64) -> Vec<[f64; 4]> {
        let of = |c: &ColumnSums| {
            let mean = c.integral / period;
            [c.range.min, c.range.max, mean, (c.squares / period).sqrt()]
        };
        self.columns.iter().map(of).collect()
    }
}

/// Reads the rows of a run and finds its pattern. Rows as from [`Circuit::run_stream`]: time,
/// node voltages without ground, probed currents.
#[derive(Debug, Clone)]
pub struct PatternDetector {
    settings: PatternSettings,
    /// Name per column of a row after the time; empty: not for the user.
    names: Vec<String>,
    /// Columns after the time that `auto` may choose.
    candidates: Vec<usize>,
    /// The watched signal: index in `edges`.
    watched: Option<usize>,
    /// Edges of the candidates.
    edges: Vec<Edges>,
    /// Row before, and the values between two rows.
    row: Vec<f64>,
    /// Since the last crossing, and the time up to it while the edge is not certain.
    sums: Option<Sums>,
    closed: Option<Sums>,
    /// Metrics and length of the last period.
    last: Option<(Vec<[f64; 4]>, f64)>,
    /// Consecutive periods within the tolerance.
    good: usize,
    /// Periods compared so far.
    compared: usize,
    change: (f64, String),
    /// Number of edges and time of the last one when settled.
    settled: Option<(usize, f64)>,
    /// Time to end the run at.
    end: f64,
    done: bool,
}

impl PatternDetector {
    /// Detector for the rows of `circuit`. `None`: it has no signal `settings.probe`, or no node.
    #[must_use]
    pub fn new(circuit: &Circuit, settings: &PatternSettings) -> Option<Self> {
        let nodes = circuit.node_names().iter().skip(1);
        // `s(...)` are signals of library parts, `#...` helpers.
        let voltage = |n: &String| match n.chars().next() {
            Some('#') | None => String::new(),
            _ if n.starts_with("s(") => n.clone(),
            _ => format!("v({n})"),
        };
        let mut names: Vec<String> = nodes.map(voltage).collect();
        let voltages = names.len();
        names.extend(circuit.current_names().into_iter().map(|n| {
            if n.starts_with('#') {
                String::new()
            } else {
                n
            }
        }));
        let candidates: Vec<usize> = match &settings.probe {
            None => (0..voltages)
                .filter(|k| names[*k].starts_with("v("))
                .collect(),
            Some(probe) => {
                let probe = probe.trim().to_ascii_lowercase();
                let net = probe.strip_prefix("v(").and_then(|p| p.strip_suffix(')'));
                let net = net.map(|n| format!("v({})", circuit.canonical(n.trim())));
                let wanted = net.unwrap_or(probe);
                let found = names.iter().position(|n| n.eq_ignore_ascii_case(&wanted));
                found.into_iter().collect()
            }
        };
        if candidates.is_empty() {
            return None;
        }
        Some(Self::empty(settings.clone(), names, candidates))
    }

    /// Detector that has seen no row.
    fn empty(settings: PatternSettings, names: Vec<String>, candidates: Vec<usize>) -> Self {
        Self {
            watched: settings.probe.is_some().then_some(0),
            settings,
            names,
            candidates,
            edges: Vec::new(),
            row: Vec::new(),
            sums: None,
            closed: None,
            last: None,
            good: 0,
            compared: 0,
            change: (0.0, String::new()),
            settled: None,
            end: f64::INFINITY,
            done: false,
        }
    }

    /// Rising edges a pattern needs.
    #[must_use]
    pub fn edges_needed(settings: &PatternSettings) -> usize {
        2 * settings.cycles + 1
    }

    /// Report about the rows so far.
    #[must_use]
    pub fn report(&self) -> PatternReport {
        // The most edges, the first of equal ones.
        let most = |a: usize, b: usize| {
            if self.edges[b].count > self.edges[a].count {
                b
            } else {
                a
            }
        };
        let k = self
            .watched
            .unwrap_or_else(|| (0..self.edges.len()).reduce(most).unwrap_or(0));
        let (level, count, period) = self
            .edges
            .get(k)
            .map_or((0.0, 0, None), |e| (e.level, e.count, e.period));
        let status = if self.settled.is_some() {
            PatternStatus::Settled
        } else if count < Self::edges_needed(&self.settings) {
            PatternStatus::NoPattern
        } else {
            PatternStatus::NotSettled
        };
        PatternReport {
            probe: self.names[self.candidates[k]].clone(),
            level,
            status,
            period_s: period.filter(|_| status != PatternStatus::NoPattern),
            settled_at_s: self.settled.map(|(_, at)| at),
            settle_cycles: self.settled.map_or(0, |(edges, _)| edges - 1),
            largest_change: self.change.0,
            largest_change_metric: self.change.1.clone(),
            edges_seen: count,
            cycles_compared: self.compared,
            ended_at_s: None,
        }
    }

    /// Column after the time of the watched signal; `None`: not chosen yet.
    pub(crate) fn column(&self) -> Option<usize> {
        self.watched.map(|k| self.candidates[k])
    }

    /// The pattern is settled: nothing is looked at any more (LoHuWiKa#031).
    pub(crate) fn settled(&self) -> bool {
        self.settled.is_some()
    }

    /// Level of the watched signal, and how far below it the signal has to be before an edge.
    pub(crate) fn edge(&self) -> Option<(f64, f64)> {
        let e = self.edges.get(self.watched?)?;
        let size = e.before.with(e.now).size();
        Some((e.level, (HYSTERESIS * size).max(self.settings.abs_tol)))
    }

    /// The run can end: settled, and the further periods are over.
    #[must_use]
    pub fn done(&self) -> bool {
        self.done
    }

    /// The watched signal had an edge at `at`: compare the closed period with the one before.
    fn period(&mut self, at: f64) {
        let Some(closed) = self.closed.take().filter(|c| c.from_edge) else {
            return;
        };
        let length = at - closed.start;
        let now = closed.metrics(length);
        let Some((before, last)) = self.last.replace((now, length)) else {
            return;
        };
        let now = self.last.as_ref().map_or(&[][..], |l| &l.0);
        let (rel, abs) = (self.settings.rel_tol, self.settings.abs_tol);
        // Change relative to the allowed one, change, column and metric.
        let mut worst = ((length - last).abs() / (rel * length), length - last, None);
        for (k, (a, b)) in before.iter().zip(now).enumerate() {
            if self.names[k].is_empty() {
                continue;
            }
            for (m, (a, b)) in a.iter().zip(b).enumerate() {
                let share = (b - a).abs() / (abs + rel * b.abs());
                // Also a value that is not a number.
                if share.is_nan() || share > worst.0 {
                    worst = (share, b - a, Some((k, m)));
                }
            }
        }
        let name = worst.2.map_or_else(
            || "period".to_owned(),
            |(k, m)| format!("{} {}", ["min", "max", "mean", "rms"][m], self.names[k]),
        );
        self.compared += 1;
        self.change = (worst.1.abs(), name);
        self.good = if worst.0 <= 1.0 { self.good + 1 } else { 0 };
    }

    /// Use one row, see [`RowSink::row`].
    fn next(&mut self, row: &[f64]) {
        let Some((&t, values)) = row.split_first() else {
            return;
        };
        if self.settled.is_some() {
            self.done |= t >= self.end;
            return;
        }
        if self.edges.is_empty() {
            let start = |k: &usize| Edges::new(t, values[*k]);
            self.edges = self.candidates.iter().map(start).collect();
            self.sums = self
                .watched
                .map(|_| Sums::new(t, false, values.iter().copied()));
            self.row = row.to_vec();
            return;
        }
        let abs_tol = self.settings.abs_tol;
        let needed = Self::edges_needed(&self.settings);
        if let Some(w) = self.watched {
            let event = self.edges[w].row(t, values[self.candidates[w]], abs_tol);
            self.add(row, &event);
            if event.edge {
                let edges = &self.edges[w];
                let (count, at) = (edges.count, edges.edge.unwrap_or(t));
                self.period(at);
                if self.good >= self.settings.cycles && count >= needed {
                    self.settled = Some((count, at));
                    if let Some(more) = self.settings.stop_after {
                        let period = self.edges[w].period.unwrap_or(0.0);
                        self.end = t.max(self.settings.stop_from) + more as f64 * period;
                        self.done = t >= self.end;
                    }
                }
            }
        } else {
            let mut enough = false;
            for (e, k) in self.edges.iter_mut().zip(&self.candidates) {
                e.row(t, values[*k], abs_tol);
                enough |= e.count >= needed;
            }
            if enough {
                let counts = self.edges.iter().map(|e| e.count);
                let most = counts.max().unwrap_or(0);
                self.watched = self.edges.iter().position(|e| e.count == most);
                self.sums = Some(Sums::new(t, false, values.iter().copied()));
            }
        }
        self.row.copy_from_slice(row);
    }

    /// Add the lines from the row before to `row`, cut at a crossing.
    fn add(&mut self, row: &[f64], event: &Event) {
        let Some(sums) = &mut self.sums else { return };
        if event.cancel {
            if let Some(mut closed) = self.closed.take() {
                closed.join(sums);
                *sums = closed;
            }
        }
        let (t0, t) = (self.row[0], row[0]);
        let lines = || self.row[1..].iter().copied().zip(row[1..].iter().copied());
        let Some(at) = event.cross else {
            return sums.add(t - t0, lines());
        };
        let part = if t > t0 { (at - t0) / (t - t0) } else { 1.0 };
        let between = |(a, b): (f64, f64)| a + part * (b - a);
        sums.add(at - t0, lines().map(|l| (l.0, between(l))));
        let mut next = Sums::new(at, true, lines().map(between));
        next.add(t - at, lines().map(|l| (between(l), l.1)));
        self.closed = Some(std::mem::replace(sums, next));
    }
}

impl RowSink for PatternDetector {
    fn row(&mut self, row: &[f64]) {
        self.next(row);
    }

    fn restart(&mut self) {
        *self = Self::empty(
            self.settings.clone(),
            std::mem::take(&mut self.names),
            std::mem::take(&mut self.candidates),
        );
    }

    fn done(&self) -> bool {
        self.done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Detector of `v(a)`, fed with a triangle of period 1 s plus `noise` on every second row.
    fn fed(periods: usize, noise: f64) -> PatternDetector {
        let mut c = Circuit::new();
        c.resistor("a", "0", 1.0).expect("resistor");
        let settings = PatternSettings {
            probe: Some("V(A)".into()),
            ..PatternSettings::default()
        };
        let mut d = PatternDetector::new(&c, &settings).expect("detector");
        feed(&mut d, periods, noise);
        d
    }

    fn feed(d: &mut PatternDetector, periods: usize, noise: f64) {
        for k in 0..=periods * 100 {
            let phase = (k % 100) as f64 / 100.0;
            let v = 1.0 - (2.0 * phase - 1.0).abs();
            d.row(&[
                k as f64 / 100.0,
                v + if k % 2 == 0 { noise } else { -noise },
            ]);
        }
    }

    /// Noise below the hysteresis of 5 % gives no edges, except at the start, where nothing but
    /// noise is known yet; larger noise does.
    #[test]
    fn small_noise_makes_no_edges() {
        for noise in [0.0, 0.02] {
            let r = fed(20, noise).report();
            assert_eq!(r.status, PatternStatus::Settled, "{noise}: {r:?}");
            assert!(r.period_s.is_some_and(|p| (p - 1.0).abs() < 0.02), "{r:?}");
            assert!(r.settled_at_s.is_some_and(|t| t < 8.0), "{r:?}");
            assert!(noise > 0.0 || r.edges_seen == 7, "{r:?}");
        }
        assert!(fed(3, 0.2).report().edges_seen > 6);
    }

    /// A ramp and an exponential rise are no pattern: one edge after a constant part, none from
    /// the first row on.
    #[test]
    fn a_single_rise_is_at_most_one_edge() {
        for (delay, edges) in [(0, 0), (300, 1)] {
            for tau in [0.1, 1.0, 1e3] {
                let mut d = fed(0, 0.0);
                for k in 1..2000 {
                    let t = f64::from((k - delay).max(0)) / 100.0;
                    let v = 1.0 - lohuwika_math::exp(-t / tau);
                    d.row(&[f64::from(k) / 100.0, v]);
                }
                assert_eq!(d.report().edges_seen, edges, "{delay} {tau}");
            }
        }
    }

    /// After a restart the report is the one of the new rows only.
    #[test]
    fn a_restart_forgets_the_rows() {
        let mut d = fed(20, 0.0);
        let first = d.report();
        d.restart();
        assert_eq!(d.report().status, PatternStatus::NoPattern);
        assert_eq!(d.report().edges_seen, 0);
        feed(&mut d, 20, 0.0);
        assert_eq!(d.report(), first);
    }

    #[test]
    fn unknown_signals_give_no_detector() {
        let mut c = Circuit::new();
        let missing = |c: &Circuit, probe: Option<&str>| {
            let probe = probe.map(str::to_owned);
            let settings = PatternSettings {
                probe,
                ..PatternSettings::default()
            };
            PatternDetector::new(c, &settings).is_none()
        };
        assert!(missing(&c, None));
        c.resistor("a", "0", 1.0).expect("resistor");
        assert!(!missing(&c, None) && !missing(&c, Some("v( a )")));
        assert!(missing(&c, Some("v(b)")) && missing(&c, Some("a")) && missing(&c, Some("")));
    }
}
