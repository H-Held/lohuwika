// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Period cache (LoHuWiKa#031): a long periodic run simulates a share of its periods only and
//! repeats the others from the last simulated one. `docs/api/period-cache.md`.
//!
//! **Approximate by design:** a result lies within the tolerances of the pattern detection, not
//! on the bits of a full run. A run asks for it with
//! [`Settings::period_cache`](crate::sim::circuit::Settings::period_cache).
//!
//! **Why it holds.** After a whole number of periods a settled circuit is in the same state. So
//! the solver keeps its whole state, with its history, and only its time moves on. The simulated
//! periods together are one unbroken run.
//!
//! **When it may be used.** All of this, else the run just goes on:
//! - every source repeats with the period until the end of the repeated time ([`source_until`]);
//! - the states at the last [`LEARN`] + 1 period starts are equal within the tolerance;
//! - the steady state itself is that near ([`Return::way`]): neighbouring periods of a slow
//!   circuit are nearly equal long before that.

use crate::sim::circuit::Waveform;

/// Periods simulated in a row before the first one is repeated.
pub(crate) const LEARN: usize = 10;
/// Share of the tolerance for `q` = 1; `q` = 10 uses the whole one.
const SHARE: f64 = 0.1;
/// Share of the tolerance that leaving out rows of a repeated period may cost.
const THIN: f64 = 0.1;
/// Largest shift of a source against the period over the whole repeated time, in periods.
const SLIP: f64 = 1e-6;
/// Smallest pivot of `1 - Phi`: as the shooting (LoHuWiKa#030).
const SINGULAR: f64 = 1e-6;
/// Two rows nearer than this, in periods, are one.
const SEAM: f64 = 1e-9;
/// The cache goes off after this many dropped entries.
pub(crate) const MOST_DROPS: u64 = 5;

/// Limits of the period cache.
#[derive(Debug, Clone, PartialEq)]
pub struct PeriodCacheSettings {
    /// 1, 3 or 10: a period may be repeated when the circuit is within `q` tenths of the
    /// tolerance of the pattern detection
    /// ([`rel_tol` and `abs_tol`](crate::pattern::PatternSettings)) of its steady state.
    pub q: u8,
    /// Share of the periods that are simulated again to check the entry, above 0, at most 1.
    pub guard: f64,
    /// For tests: moves the state kept for the first check by this many tolerances.
    #[doc(hidden)]
    pub inject: Option<f64>,
}

impl Default for PeriodCacheSettings {
    fn default() -> Self {
        Self {
            q: 1,
            guard: 0.05,
            inject: None,
        }
    }
}

impl PeriodCacheSettings {
    /// Whether the values are in their ranges.
    #[must_use]
    pub fn valid(&self) -> bool {
        matches!(self.q, 1 | 3 | 10) && self.guard > 0.0 && self.guard <= 1.0
    }

    /// Largest distance from the steady state, in tolerances.
    pub(crate) fn near(&self) -> f64 {
        SHARE * f64::from(self.q)
    }
}

/// Counters of the period cache. They count periods after the pattern has settled;
/// `hits + misses` is their number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PeriodCacheCounts {
    /// Periods with a valid entry: repeated or simulated again.
    pub hits: u64,
    /// Periods simulated because there was no valid entry.
    pub misses: u64,
    /// Hits simulated again to check the entry.
    pub recomputed: u64,
    /// Entries dropped after such a check.
    pub dropped: u64,
    /// Periods that were not simulated.
    pub skipped_periods: u64,
}

/// What the period cache did.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PeriodCacheReport {
    /// Counters.
    pub counts: PeriodCacheCounts,
    /// Numbers of the first and the last repeated period; the period from the first rising edge
    /// on is number 1.
    pub repeated: Option<(u64, u64)>,
    /// Length of the repeated periods in s.
    pub period_s: Option<f64>,
    /// Only without a clock: estimated error of the phase at the end of the run in s, from the
    /// scatter of the simulated periods.
    pub phase_error_s: Option<f64>,
    /// Deviation, in tolerances, of each dropped entry.
    pub deviations: Vec<f64>,
    /// Why no period, or none any more, could be repeated.
    pub off: Option<&'static str>,
}

/// Time until which `w` repeats with `period` from `t` on, and whether it changes at all.
/// `t` itself: it does not repeat.
pub(crate) fn source_until(w: &Waveform, t: f64, period: f64) -> (f64, bool) {
    let still = (f64::INFINITY, false);
    if w.special.is_some() {
        return (t, true);
    }
    // A whole number of its own periods `own` in `period`, up to a small slip.
    let whole = |own: f64| {
        let count = period / own;
        let miss = (count - count.round()).abs();
        if count.round() < 1.0 || miss > SLIP {
            t
        } else if miss < 1e-14 {
            f64::INFINITY
        } else {
            t + period * SLIP / miss
        }
    };
    if !w.trace.is_empty() {
        let next = w.next_event(t);
        if next.is_infinite() {
            return still;
        }
        // Straight up to the next vertex.
        return if w.at(t) == w.at(0.5 * (t + next)) {
            (next, true)
        } else {
            (t, true)
        };
    }
    if w.sine {
        return if w.high == 0.0 || w.freq == 0.0 {
            still
        } else if t < w.delay {
            (w.delay, true)
        } else if w.damping != 0.0 {
            (t, true)
        } else {
            (whole(1.0 / w.freq), true)
        };
    }
    if !w.pulse || w.high == w.low {
        return still;
    }
    if t < w.delay {
        return (w.delay, true);
    }
    if w.cycles > 0 {
        let end = w.delay + w.cycles as f64 * w.period;
        return if t >= end {
            still
        } else {
            (whole(w.period).min(end), true)
        };
    }
    (whole(w.period), true)
}

/// Middle of the longest time without an event of the sources in the period after `t`.
pub(crate) fn calm_time(waves: &[&Waveform], t: f64, period: f64) -> f64 {
    let mut events = vec![t, t + period];
    for w in waves {
        let mut at = t;
        // A source with more events per period than this has no long pause anyway.
        for _ in 0..1000 {
            at = w.next_event(at);
            if at >= t + period {
                break;
            }
            events.push(at);
        }
    }
    events.sort_by(f64::total_cmp);
    let longest = events.windows(2).fold((0.0, t), |best, w| {
        if w[1] - w[0] > best.0 {
            (w[1] - w[0], 0.5 * (w[0] + w[1]))
        } else {
            best
        }
    });
    longest.1
}

type Square = Vec<Vec<f64>>;

fn product(a: &Square, b: &Square) -> Square {
    let n = a.len();
    let cell = |i: usize, j: usize| (0..n).map(|k| a[i][k] * b[k][j]).sum();
    (0..n)
        .map(|i| (0..n).map(|j| cell(i, j)).collect())
        .collect()
}

/// The motion of a circuit without a clock at the start of a period.
pub(crate) struct Flow {
    /// Change of the states with the time.
    pub speed: Vec<f64>,
    /// The state whose value starts the period, when it is one.
    pub fixed: Option<usize>,
}

/// The way back to the steady state, from the state-transition matrix `Phi` of one period.
pub(crate) struct Return {
    /// `1 - Phi^LEARN`, in tolerances.
    matrix: Square,
    /// Without a clock: the motion in tolerances, and the direction it is taken out along.
    ///
    /// Every shift along the cycle is a steady state too. A period starts at a fixed value of
    /// one signal, so a shift is not a deviation: `Phi` is that of the return to this value.
    across: Option<(Vec<f64>, Vec<f64>)>,
}

/// Take the part along `flow` out of `v`, so that it has nothing along `fixed`.
fn project((flow, fixed): &(Vec<f64>, Vec<f64>), v: &mut [f64]) {
    let dot = |v: &[f64]| fixed.iter().zip(v).map(|(a, b)| a * b).sum::<f64>();
    let part = dot(v) / dot(flow);
    if part.is_finite() {
        v.iter_mut().zip(flow).for_each(|(v, f)| *v -= part * f);
    }
}

impl Return {
    /// `phi[i][j]`: change of state `i` after a period per change of state `j`. `units`: the
    /// tolerance of each state. `flow`: only without a clock.
    pub(crate) fn new(phi: &Square, units: &[f64], flow: Option<&Flow>) -> Self {
        let n = phi.len();
        let mut one: Square = (0..n)
            .map(|i| (0..n).map(|j| phi[i][j] * units[j] / units[i]).collect())
            .collect();
        let across = flow.map(|f| {
            let speed: Vec<f64> = f.speed.iter().zip(units).map(|(f, u)| f / u).collect();
            let fixed = match f.fixed {
                Some(k) if speed[k] != 0.0 => (0..n).map(|i| f64::from(u8::from(i == k))).collect(),
                _ => speed.clone(),
            };
            (speed, fixed)
        });
        if let Some(across) = &across {
            for j in 0..n {
                let mut column: Vec<f64> = one.iter().map(|row| row[j]).collect();
                project(across, &mut column);
                one.iter_mut().zip(column).for_each(|(row, v)| row[j] = v);
            }
        }
        let mut matrix = one.clone();
        for _ in 1..LEARN {
            matrix = product(&matrix, &one);
        }
        for (i, row) in matrix.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = f64::from(u8::from(i == j)) - *v;
            }
        }
        Self { matrix, across }
    }

    /// The steady state minus the present one, in tolerances. `moved`: change of the states over
    /// the last [`LEARN`] periods, in tolerances. `None`: there is no single steady state.
    pub(crate) fn way(&self, moved: &[f64]) -> Option<Vec<f64>> {
        let n = self.matrix.len();
        let mut moved = moved.to_vec();
        if let Some(across) = &self.across {
            project(across, &mut moved);
        }
        let mut a = self.matrix.clone();
        for (row, moved) in a.iter_mut().zip(moved) {
            row.push(moved);
            let largest = row[..n].iter().fold(1.0_f64, |m, v| m.max(v.abs()));
            row.iter_mut().for_each(|v| *v /= largest);
        }
        for k in 0..n {
            let pivot = (k..n).max_by(|&p, &q| a[p][k].abs().total_cmp(&a[q][k].abs()))?;
            a.swap(k, pivot);
            let size = a[k][k].abs();
            if size.is_nan() || size <= SINGULAR {
                return None;
            }
            let (done, rest) = a.split_at_mut(k + 1);
            for row in rest {
                let f = row[k] / done[k][k];
                for (v, top) in row[k..].iter_mut().zip(&done[k][k..]) {
                    *v -= f * top;
                }
            }
        }
        let mut way = vec![0.0; n];
        for k in (0..n).rev() {
            let known: f64 = (k + 1..n).map(|j| a[k][j] * way[j]).sum();
            way[k] = (a[k][n] - known) / a[k][k];
        }
        Some(way)
    }
}

/// Largest size of a list; infinite when a value is not a number.
pub(crate) fn largest(values: impl IntoIterator<Item = f64>) -> f64 {
    values.into_iter().fold(0.0, |m: f64, v| {
        if v.is_nan() {
            f64::INFINITY
        } else {
            m.max(v.abs())
        }
    })
}

/// Rows of one period: the time since its start, then the columns.
#[derive(Debug, Clone, Default)]
pub(crate) struct PeriodRows {
    width: usize,
    data: Vec<f64>,
}

impl PeriodRows {
    pub(crate) fn push(&mut self, row: &[f64]) {
        self.width = row.len();
        self.data.extend_from_slice(row);
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = &[f64]> {
        self.data.chunks_exact(self.width.max(1))
    }

    /// Times relative to `start`.
    pub(crate) fn since(&mut self, start: f64) {
        for row in self.data.chunks_exact_mut(self.width.max(1)) {
            row[0] -= start;
        }
    }

    /// The rows between two times, without those that are at one of them except for rounding.
    /// Else a circuit whose period fits the time steps gets two rows at one time.
    pub(crate) fn between(&self, from: f64, to: f64, period: f64) -> Self {
        let gap = SEAM * period;
        let mut some = Self::default();
        for row in self.iter() {
            if row[0] > from + gap && row[0] < to - gap {
                some.push(row);
            }
        }
        some
    }

    /// Smallest and largest value of every column.
    pub(crate) fn peaks(&self) -> Vec<(f64, f64)> {
        let mut found = vec![(f64::INFINITY, f64::NEG_INFINITY); self.width.saturating_sub(1)];
        for row in self.iter() {
            for (p, &v) in found.iter_mut().zip(&row[1..]) {
                *p = (p.0.min(v), p.1.max(v));
            }
        }
        found
    }

    /// Fewer rows: straight lines between them pass every row left out within [`THIN`] of the
    /// tolerance. The first and the last two rows and the smallest and largest value of every
    /// column stay.
    pub(crate) fn thin(&self, rel: f64, abs: f64) -> Self {
        let rows: Vec<&[f64]> = self.iter().collect();
        if rows.len() < 3 {
            return self.clone();
        }
        let mut keep = vec![false; rows.len()];
        for k in [0, rows.len() - 2, rows.len() - 1] {
            keep[k] = true;
        }
        for c in 1..self.width {
            let by = |a: &usize, b: &usize| rows[*a][c].total_cmp(&rows[*b][c]);
            for k in [(0..rows.len()).min_by(by), (0..rows.len()).max_by(by)] {
                keep[k.unwrap_or(0)] = true;
            }
        }
        let fixed: Vec<usize> = (0..rows.len()).filter(|&k| keep[k]).collect();
        let mut open: Vec<(usize, usize)> = fixed.windows(2).map(|w| (w[0], w[1])).collect();
        while let Some((from, to)) = open.pop() {
            let (a, b) = (rows[from], rows[to]);
            let mut worst = (1.0, None);
            for (k, row) in rows.iter().enumerate().take(to).skip(from + 1) {
                let part = if b[0] > a[0] {
                    (row[0] - a[0]) / (b[0] - a[0])
                } else {
                    1.0
                };
                for c in 1..self.width {
                    let miss = (a[c] + part * (b[c] - a[c]) - row[c]).abs();
                    let share = miss / (THIN * (abs + rel * row[c].abs()));
                    if share > worst.0 || share.is_nan() {
                        worst = (share, Some(k));
                    }
                }
            }
            if let Some(k) = worst.1 {
                keep[k] = true;
                open.extend([(from, k), (k, to)]);
            }
        }
        let mut few = Self {
            width: self.width,
            data: Vec::new(),
        };
        for (row, _) in rows.iter().zip(&keep).filter(|(_, k)| **k) {
            few.data.extend_from_slice(row);
        }
        few
    }
}

/// Mean and scatter of the simulated periods of a circuit without a clock.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Lengths {
    count: f64,
    mean: f64,
    squares: f64,
}

impl Lengths {
    pub(crate) fn add(&mut self, length: f64) {
        self.count += 1.0;
        let off = length - self.mean;
        self.mean += off / self.count;
        self.squares += off * (length - self.mean);
    }

    pub(crate) fn mean(&self) -> f64 {
        self.mean
    }

    /// Standard error of the mean.
    pub(crate) fn error(&self) -> f64 {
        if self.count < 2.0 {
            return f64::INFINITY;
        }
        (self.squares / (self.count - 1.0) / self.count).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::circuit::WavePoint;

    fn pulse(period: f64) -> Waveform {
        Waveform {
            pulse: true,
            high: 1.0,
            on: 0.3 * period,
            period,
            ..Waveform::default()
        }
    }

    /// Sources that repeat, for ever or up to a time.
    #[test]
    fn sources_that_repeat() {
        let ever = f64::INFINITY;
        assert_eq!(source_until(&pulse(1e-5), 1e-3, 1e-5), (ever, true));
        assert!(source_until(&pulse(1e-5), 1e-3, 3e-5).1);
        assert!(source_until(&pulse(1e-5), 1e-3, 3e-5).0 > 1e3);
        let limited = Waveform {
            cycles: 200,
            ..pulse(1e-5)
        };
        assert!((source_until(&limited, 1e-3, 1e-5).0 - 2e-3).abs() < 1e-15);
        assert_eq!(source_until(&limited, 3e-3, 1e-5), (ever, false));
        let late = Waveform {
            delay: 0.5,
            ..pulse(1e-3)
        };
        assert_eq!(source_until(&late, 0.1, 1e-5), (0.5, true));
        let dc = Waveform {
            high: 5.0,
            ..Waveform::default()
        };
        assert_eq!(source_until(&dc, 0.0, 1e-5), (ever, false));
        let points = [(0.0, 1.0), (0.7, 1.0), (0.8, 2.0)];
        let step = Waveform {
            trace: points.map(|(time, volts)| WavePoint { time, volts }).into(),
            ..Waveform::default()
        };
        assert_eq!(source_until(&step, 0.1, 1e-5), (0.7, true));
        assert_eq!(source_until(&step, 0.9, 1e-5), (ever, false));
        // Negative: on the ramp it does not repeat.
        assert_eq!(source_until(&step, 0.75, 1e-5), (0.75, true));
    }

    /// Negative: another period, a damped sine, and a period that is slightly off.
    #[test]
    fn sources_that_do_not_repeat() {
        assert_eq!(source_until(&pulse(1e-5), 1.0, 1.5e-5), (1.0, true));
        assert_eq!(source_until(&pulse(2e-5), 1.0, 1e-5), (1.0, true));
        let sine = Waveform {
            sine: true,
            high: 1.0,
            freq: 1e3,
            ..Waveform::default()
        };
        assert!(source_until(&sine, 1.0, 1e-3).0 > 1e3);
        let damped = Waveform {
            damping: 1.0,
            ..sine.clone()
        };
        assert_eq!(source_until(&damped, 1.0, 1e-3), (1.0, true));
        // 1e-8 off: 100 periods give the allowed slip of 1e-6 periods.
        let (until, _) = source_until(&sine, 1.0, 1e-3 * (1.0 + 1e-8));
        assert!((until - 1.1).abs() < 1e-3, "{until}");
        assert_eq!(source_until(&sine, 1.0, 1.0001e-3), (1.0, true));
    }

    #[test]
    fn the_calm_time_is_far_from_the_edges() {
        let w = pulse(1.0);
        let t = calm_time(&[&w], 7.0, 1.0);
        assert!((t - 7.65).abs() < 1e-9, "{t}");
        assert_eq!(calm_time(&[], 2.0, 1.0), 2.5);
    }

    /// One state with `Phi` = 0.999 that moved by 1 % of the tolerance: 1 away.
    #[test]
    fn a_slow_state_is_still_far_away() {
        let back = Return::new(&vec![vec![0.999]], &[1e-3], None);
        let way = back.way(&[0.01]).expect("way");
        assert!((way[0] - 1.0).abs() < 0.01, "{way:?}");
        let fast = Return::new(&vec![vec![0.1]], &[1e-3], None);
        let way = fast.way(&[0.01]).expect("way");
        assert!((way[0] - 0.01).abs() < 1e-9, "{way:?}");
    }

    /// Negative: a state that keeps every value has no steady state of its own, except along
    /// the cycle of an oscillator.
    #[test]
    fn a_state_that_stays_anywhere_is_singular() {
        assert!(Return::new(&vec![vec![1.0]], &[1.0], None)
            .way(&[0.0])
            .is_none());
        let phi = vec![vec![1.0, 0.0], vec![0.0, 0.5]];
        let units = [1.0, 1.0];
        assert!(Return::new(&phi, &units, None).way(&[0.0, 0.0]).is_none());
        for fixed in [None, Some(0)] {
            let flow = Flow {
                speed: vec![1.0, 0.0],
                fixed,
            };
            let cycle = Return::new(&phi, &units, Some(&flow));
            let way = cycle.way(&[0.5, 0.1]).expect("way");
            assert!(way[0].abs() < 1e-12 && (way[1] - 0.1).abs() < 1e-3);
        }
    }

    fn arc(n: usize) -> PeriodRows {
        let mut rows = PeriodRows::default();
        for k in 0..=n {
            let t = k as f64 / n as f64;
            rows.push(&[t, 1.0 + t * (1.0 - t), if k == n / 3 { 7.0 } else { 0.0 }]);
        }
        rows
    }

    /// Straight lines between the rows that stay pass the others; a single peak stays.
    #[test]
    fn thin_rows_keep_the_shape_and_the_peaks() {
        let all = arc(300);
        let few = all.thin(1e-3, 1e-6);
        assert!(few.iter().count() < 100, "{}", few.iter().count());
        assert_eq!(few.peaks(), all.peaks());
        let few: Vec<&[f64]> = few.iter().collect();
        for row in all.iter() {
            let k = few.partition_point(|r| r[0] < row[0]).max(1);
            let (a, b) = (few[k - 1], few[k]);
            let part = (row[0] - a[0]) / (b[0] - a[0]);
            for c in 1..3 {
                let miss = (a[c] + part * (b[c] - a[c]) - row[c]).abs();
                assert!(miss <= 1.001e-4 * (row[c].abs() + 1e-3), "{row:?}");
            }
        }
    }

    /// Negative: rows that are at the ends except for rounding are left out, others stay.
    #[test]
    fn a_row_at_the_seam_is_left_out() {
        let mut rows = PeriodRows::default();
        for t in [0.1, 0.2 + 1e-14, 0.2 + 1e-6, 0.7, 1.2 - 1e-14, 1.3] {
            rows.push(&[t, 5.0]);
        }
        let times: Vec<f64> = rows.between(0.2, 1.2, 1.0).iter().map(|r| r[0]).collect();
        assert_eq!(times, [0.2 + 1e-6, 0.7]);
    }

    /// Negative: without a tolerance nothing that bends is left out.
    #[test]
    fn thin_without_tolerance_keeps_every_bend() {
        assert_eq!(arc(30).thin(0.0, 1e-300).iter().count(), 31);
    }

    #[test]
    fn mean_and_error_of_the_lengths() {
        let mut l = Lengths::default();
        l.add(1.0);
        assert_eq!(l.error(), f64::INFINITY);
        [2.0, 3.0].into_iter().for_each(|v| l.add(v));
        assert_eq!(l.mean(), 2.0);
        assert!((l.error() - (1.0_f64 / 3.0).sqrt()).abs() < 1e-12);
    }

    #[test]
    fn limits_of_the_settings() {
        assert!(PeriodCacheSettings::default().valid());
        for (q, guard) in [(5, 0.05), (1, 0.0), (1, 1.01), (1, f64::NAN)] {
            let s = PeriodCacheSettings {
                q,
                guard,
                inject: None,
            };
            assert!(!s.valid(), "{q} {guard}");
        }
    }
}
