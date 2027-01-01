// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Measuring receiver for conducted emissions (LoHuWiKa#105): peak, quasi-peak and average of
//! a voltage from 150 kHz to 30 MHz with a bandwidth of 9 kHz (band B of CISPR 16-1-1).
//!
//! For every tuned frequency the signal passes a Gaussian filter, 6 dB down at ±4.5 kHz. The
//! detectors work on the envelope behind it, not on a spectrum. Docs: `docs/api/emi.md`.
//!
//! ```
//! use lohuwika_core::emi::{measure, Setup};
//! // A triangle of 1 MHz and 1 mV: fundamental of 8 / pi^2 mV.
//! let points: Vec<(f64, f64)> = (0..=20)
//!     .map(|k| (f64::from(k) * 0.5e-6, if k % 2 == 0 { -1e-3 } else { 1e-3 }))
//!     .collect();
//! let setup = Setup { period: Some(1e-6), ..Setup::default() };
//! let levels = measure(&points, &setup).unwrap();
//! assert_eq!(levels.len(), 30);
//! assert!((levels[0].peak - 55.17).abs() < 0.01); // dBµV
//! ```

use std::f64::consts::{LN_10, LN_2, PI};
use std::fmt;

use lohuwika_math::fft::Plan;

/// Lowest and highest tuned frequency, Hz.
pub const BAND: (f64, f64) = (150e3, 30e6);
/// Bandwidth between the points 6 dB down, Hz.
pub const RBW: f64 = 9e3;
/// Shortest run without a period: the filter needs 4 / [`RBW`] to settle and to be left again.
pub const SHORTEST: f64 = 450e-6;
/// Shortest run for quasi-peak without a period (assumed: about six times the 160 ms of
/// discharge and meter).
pub const QUASI_PEAK_LENGTH: f64 = 1.0;
/// Longest period, s; the memory of the transform grows with it.
pub const LONGEST_PERIOD: f64 = 0.05;

/// Shortest period named in E1353, s: 1 / 30 MHz, rounded up, so that it is accepted.
const SHORTEST_PERIOD: f64 = 3.34e-8;
/// Distance of the tuned frequencies, Hz: a line between two of them reads 0.3 dB less at most.
const TUNING: f64 = 2e3;
/// Lines further from the tuned frequency are left out: the filter is 119 dB down there.
const REACH: f64 = 20e3;
/// Least samples per second: what folds back into the band is damped by the averaging.
const RATE: f64 = 256e6;
/// Charge time constant of the detector capacitor and source resistance, without the time
/// without charge current: a sine then reaches 63 % of its end value after 1 ms.
const CHARGE: f64 = 254.57e-6;
/// Discharge time constant, s.
const DISCHARGE: f64 = 160e-3;
/// Time constant of the critically damped meter, s.
const METER: f64 = 160e-3;
/// Largest time between two points of an envelope, s.
const ENVELOPE_STEP: f64 = 8e-6;
/// Smallest shown level, V: -60 dBµV.
const FLOOR: f64 = 1e-9;

/// Block of a run without a period, s.
const BLOCK: f64 = 2e-3;
/// Samples of a block.
const BLOCK_SAMPLES: usize = 1 << 19;
/// Envelope points of a block.
const BLOCK_POINTS: usize = 256;
/// Envelope points at each end of a block that the end itself disturbs.
const GUARD: usize = 24;

/// What to measure.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    /// Repeat the last `period` seconds of the signal without end; `None`: the signal as it is.
    pub period: Option<f64>,
    /// Also the quasi-peak detector.
    pub quasi_peak: bool,
    /// Threads; the result does not depend on it.
    pub threads: usize,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            period: None,
            quasi_peak: true,
            threads: 1,
        }
    }
}

/// Levels at one tuned frequency in dBµV (rms value of a sine with this reading).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub freq_hz: f64,
    pub peak: f64,
    /// `None`: not asked for, or the run is shorter than [`QUASI_PEAK_LENGTH`].
    pub quasi_peak: Option<f64>,
    pub average: f64,
}

/// Why a signal cannot be measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum EmiError {
    /// E1350: the run has only this length, s.
    TooShort(f64),
    /// E1353: period outside of the limits.
    Period(f64),
    /// E1353: period longer than the run.
    PeriodLongerThanRun { period: f64, run: f64 },
}

impl EmiError {
    /// Stable code.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooShort(_) => "E1350",
            Self::Period(_) | Self::PeriodLongerThanRun { .. } => "E1353",
        }
    }
}

/// Six digits: the difference of two times has more.
fn short(t: f64) -> f64 {
    format!("{t:.5e}").parse().unwrap_or(t)
}

impl fmt::Display for EmiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort(t) => write!(
                f,
                "run length {} s too short for RBW 9 kHz; need at least {SHORTEST} s",
                short(*t)
            ),
            Self::Period(p) => write!(
                f,
                "period {p} s must be between {SHORTEST_PERIOD:e} s and {LONGEST_PERIOD} s"
            ),
            Self::PeriodLongerThanRun { period, run } => {
                let run = short(*run);
                write!(f, "period {period} s is longer than the run of {run} s")
            }
        }
    }
}

impl std::error::Error for EmiError {}

/// Levels of the voltage `points` (time in s, value in V, straight lines between them, time
/// never falling), by rising frequency. With a period the tuned frequencies are multiples of
/// 1 / period.
///
/// # Errors
/// [`EmiError`] for a run that is too short or a period that does not fit.
pub fn measure(points: &[(f64, f64)], setup: &Setup) -> Result<Vec<Level>, EmiError> {
    let length = match (points.first(), points.last()) {
        (Some(a), Some(b)) => b.0 - a.0,
        _ => 0.0,
    };
    let threads = setup.threads.max(1);
    let Some(period) = setup.period else {
        if length < SHORTEST {
            return Err(EmiError::TooShort(length));
        }
        let quasi_peak = setup.quasi_peak && length >= QUASI_PEAK_LENGTH;
        return Ok(as_it_is(points, quasi_peak, threads));
    };
    if !(period * BAND.1 >= 1.0 && period <= LONGEST_PERIOD) {
        return Err(EmiError::Period(period));
    }
    // The times of a file are rounded.
    if period > length * (1.0 + 1e-9) {
        return Err(EmiError::PeriodLongerThanRun {
            period,
            run: length,
        });
    }
    Ok(repeated(points, period, setup.quasi_peak, threads))
}

/// Level in dBµV of a sine with this amplitude.
fn level(amplitude: f64) -> f64 {
    let rms = (amplitude * std::f64::consts::FRAC_1_SQRT_2).max(FLOOR);
    20.0 * lohuwika_math::ln(rms * 1e6) / LN_10
}

/// Gain of the bandwidth filter `f` Hz beside the tuned frequency.
fn filter(f: f64) -> f64 {
    let x = 2.0 * f / RBW;
    lohuwika_math::exp(-LN_2 * x * x)
}

/// Value at `t`; `k`: a point at or before `t`, moved on. The first or last value outside.
fn value(points: &[(f64, f64)], k: &mut usize, t: f64) -> f64 {
    while *k + 1 < points.len() && points[*k + 1].0 <= t {
        *k += 1;
    }
    let (t0, a) = points[*k];
    match points.get(*k + 1) {
        Some(&(t1, b)) if t > t0 => a + (b - a) * (t - t0) / (t1 - t0),
        _ => a,
    }
}

/// Mean values over `n` equal parts of `[start, start + span]`, less the straight line between
/// both ends: it would be a step where the signal repeats.
fn samples(points: &[(f64, f64)], start: f64, span: f64, n: usize) -> Vec<f64> {
    let mut k = points.partition_point(|p| p.0 <= start).saturating_sub(1);
    let mut at = start;
    let mut a = value(points, &mut k, at);
    let first = a;
    let mut out = Vec::with_capacity(n);
    for i in 1..=n {
        let end = start + span * i as f64 / n as f64;
        let mut area = 0.0;
        let from = at;
        while let Some(&(t, before)) = points.get(k + 1).filter(|p| p.0 <= end) {
            if t > at {
                area += 0.5 * (a + before) * (t - at);
                at = t;
            }
            a = before;
            k += 1;
        }
        if end > at {
            let b = value(points, &mut k, end);
            area += 0.5 * (a + b) * (end - at);
            (at, a) = (end, b);
        }
        out.push(area / (at - from));
    }
    let slope = (a - first) / n as f64;
    for (i, x) in out.iter_mut().enumerate() {
        *x -= first + slope * (i as f64 + 0.5);
    }
    out
}

/// Peak value of the lines `k / span` from 0 Hz to the end of the band, as `(re, im)`.
fn lines(points: &[(f64, f64)], start: f64, span: f64, plan: &Plan, n: usize) -> Vec<(f64, f64)> {
    let mut re = samples(points, start, span, n);
    let mut im = vec![0.0; n];
    plan.transform(&mut re, &mut im);
    let last = count((BAND.1 + REACH) * span) + 1;
    let line = |k: usize| {
        // Undoes the damping of the mean values.
        let x = PI * k as f64 / n as f64;
        let gain = 2.0 / n as f64
            * if k == 0 {
                1.0
            } else {
                x / lohuwika_math::sin(x)
            };
        (re[k] * gain, im[k] * gain)
    };
    (0..=last.min(n / 2)).map(line).collect()
}

/// Envelope behind the filter tuned to line `k0`: `plan.len()` points over `span`, from the lines
/// up to `reach` beside it.
fn envelope(lines: &[(f64, f64)], gains: &[f64], k0: usize, m: usize, plan: &Plan) -> Vec<f64> {
    let (mut re, mut im) = (vec![0.0; m], vec![0.0; m]);
    let reach = gains.len() - 1;
    for k in k0 - reach..=k0 + reach {
        let (x, y) = lines[k];
        let g = gains[k.abs_diff(k0)];
        let at = (k + m - k0) % m;
        (re[at], im[at]) = (x * g, y * g);
    }
    // Real and imaginary part exchanged: the inverse transform.
    plan.transform(&mut im, &mut re);
    re.iter()
        .zip(&im)
        .map(|(x, y)| (x * x + y * y).sqrt())
        .collect()
}

/// Charge current of the quasi-peak detector over `v / e`, times [`CHARGE`] / `e`: mean over a
/// cycle of the carrier, which exceeds the capacitor voltage only around its peak.
struct Charge(Vec<f64>);

impl Charge {
    const PARTS: usize = 4096;

    fn new() -> Self {
        let at = |i: usize| {
            let r = i as f64 / Self::PARTS as f64;
            let half_angle = lohuwika_math::atan(((1.0 - r) / (1.0 + r)).sqrt());
            ((1.0 - r * r).sqrt() - r * 2.0 * half_angle) / PI
        };
        Self((0..=Self::PARTS).map(at).collect())
    }

    /// Capacitor voltage `dt` after `v` with the envelope `e`.
    fn step(&self, v: f64, e: f64, dt: f64) -> f64 {
        let mut dv = -v / DISCHARGE;
        if e > v {
            let x = v / e * Self::PARTS as f64;
            // 0 <= x < PARTS.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let i = (x as usize).min(Self::PARTS - 1);
            let (a, b) = (self.0[i], self.0[i + 1]);
            dv += e / CHARGE * (a + (b - a) * (x - i as f64));
        }
        v + dt * dv
    }

    /// Voltage that comes back after the envelope `e` with points `dt` apart.
    fn settled(&self, e: &[f64], dt: f64) -> f64 {
        let change = |v0: f64| e.iter().fold(v0, |v, &e| self.step(v, e, dt)) - v0;
        let top = e.iter().copied().fold(0.0, f64::max);
        // The change falls with the start value: false position, the kept end halved.
        let (mut lo, mut hi) = ((0.0, change(0.0)), (top, change(top)));
        for _ in 0..60 {
            if hi.0 - lo.0 <= 1e-7 * top || hi.1 >= 0.0 {
                break;
            }
            let v = (lo.0 * -hi.1 + hi.0 * lo.1) / (lo.1 - hi.1);
            let c = change(v);
            if c.abs() <= 1e-12 * top {
                return v;
            }
            if c > 0.0 {
                lo = (v, c);
                hi.1 *= 0.5;
            } else {
                hi = (v, c);
                lo.1 *= 0.5;
            }
        }
        0.5 * (lo.0 + hi.0)
    }

    /// Reading of a sine of amplitude 1: the reference of the detector.
    fn sine(&self) -> f64 {
        self.settled(&[1.0], 1e-6)
    }
}

/// Critically damped meter.
#[derive(Clone, Copy, Default)]
struct Meter {
    x: f64,
    y: f64,
}

impl Meter {
    /// `ratio`: time step over [`METER`], `decay`: `exp(-ratio)`.
    fn step(&mut self, v: f64, ratio: f64, decay: f64) {
        let (x, y) = (self.x - v, self.y - v);
        *self = Self {
            x: v + x * decay,
            y: v + (y + ratio * x) * decay,
        };
    }
}

/// Quasi-peak reading of an envelope that repeats without end, for sine reference 1.
fn settled_quasi_peak(charge: &Charge, e: &[f64], dt: f64) -> f64 {
    let start = charge.settled(e, dt);
    let (ratio, decay) = (dt / METER, lohuwika_math::exp(-dt / METER));
    let pass = |mut m: Meter| {
        let (mut v, mut top) = (start, 0.0_f64);
        for &e in e {
            v = charge.step(v, e, dt);
            m.step(v, ratio, decay);
            top = top.max(m.y);
        }
        (m, top)
    };
    // The meter is linear: its settled start follows from one pass from rest.
    let (end, _) = pass(Meter::default());
    let all = ratio * e.len() as f64;
    let left = lohuwika_math::exp(-all);
    let x = end.x / (1.0 - left);
    let y = (left * all * x + end.y) / (1.0 - left);
    pass(Meter { x, y }).1
}

/// `work(k)` for `k < n`, in order, on `threads` threads.
fn parallel<T: Send>(n: usize, threads: usize, work: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let mut out: Vec<Option<T>> = (0..n).map(|_| None).collect();
    let part = n.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (i, chunk) in out.chunks_mut(part).enumerate() {
            let work = &work;
            s.spawn(move || {
                for (j, slot) in chunk.iter_mut().enumerate() {
                    *slot = Some(work(i * part + j));
                }
            });
        }
    });
    out.into_iter().flatten().collect()
}

/// Not negative and far below 2^52.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn count(x: f64) -> usize {
    x as usize
}

fn mean(e: &[f64]) -> f64 {
    e.iter().sum::<f64>() / e.len() as f64
}

/// The last `period` seconds without end: the settled reading of every detector.
fn repeated(points: &[(f64, f64)], period: f64, quasi_peak: bool, threads: usize) -> Vec<Level> {
    let n = count(period * RATE).next_power_of_two().max(256);
    let start = points[points.len() - 1].0 - period;
    let lines = lines(points, start, period, &Plan::new(n), n);
    // A multiple of 1 / period at the edge of the band belongs to it.
    let first = count((BAND.0 * period - 1e-6).ceil().max(1.0));
    let last = count(BAND.1 * period + 1e-6);
    let step = count(TUNING * period).max(1);
    let reach = count(REACH * period);
    let gains: Vec<f64> = (0..=reach).map(|k| filter(k as f64 / period)).collect();
    let m = count(period / ENVELOPE_STEP)
        .max(4 * reach + 1)
        .next_power_of_two();
    let plan = Plan::new(m);
    let charge = Charge::new();
    let sine = charge.sine();
    parallel((last + 1 - first).div_ceil(step), threads, |i| {
        let k0 = first + i * step;
        let freq_hz = k0 as f64 / period;
        if reach == 0 {
            // One line behind the filter: a sine, on which the detectors agree.
            let (x, y) = lines[k0];
            let all = level((x * x + y * y).sqrt());
            return Level {
                freq_hz,
                peak: all,
                quasi_peak: quasi_peak.then_some(all),
                average: all,
            };
        }
        let e = envelope(&lines, &gains, k0, m, &plan);
        let reading = |e| settled_quasi_peak(&charge, e, period / m as f64) / sine;
        Level {
            freq_hz,
            peak: level(e.iter().copied().fold(0.0, f64::max)),
            quasi_peak: quasi_peak.then(|| level(reading(&e))),
            average: level(mean(&e)),
        }
    })
}

/// Detectors of one tuned frequency on the way through the run.
#[derive(Clone, Default)]
struct State {
    peak: f64,
    sum: f64,
    count: usize,
    v: f64,
    meter: Meter,
    reading: f64,
}

/// The run as it is, in blocks that overlap by the points the ends disturb.
fn as_it_is(points: &[(f64, f64)], quasi_peak: bool, threads: usize) -> Vec<Level> {
    let (begin, end) = (points[0].0, points[points.len() - 1].0);
    let dt = BLOCK / BLOCK_POINTS as f64;
    let hop = BLOCK_POINTS - 2 * GUARD;
    let guard = GUARD as f64 * dt;
    // The whole run without its disturbed ends, in envelope points.
    let all = count((end - begin - 2.0 * guard) / dt).max(1);
    let blocks = all.div_ceil(hop);

    let first = count(BAND.0 * BLOCK);
    let step = count(TUNING * BLOCK);
    let tuned = count((BAND.1 - BAND.0) / TUNING) + 1;
    let reach = count(REACH * BLOCK);
    let gains: Vec<f64> = (0..=reach).map(|k| filter(k as f64 / BLOCK)).collect();
    let (long, short) = (Plan::new(BLOCK_SAMPLES), Plan::new(BLOCK_POINTS));
    let charge = Charge::new();
    let (ratio, decay) = (dt / METER, lohuwika_math::exp(-dt / METER));

    let mut states = vec![State::default(); tuned];
    let part = tuned.div_ceil(threads);
    for from in (0..blocks).step_by(threads) {
        let some = threads.min(blocks - from);
        let lines = parallel(some, threads, |i| {
            let start = begin + ((from + i) * hop) as f64 * dt;
            lines(points, start, BLOCK, &long, BLOCK_SAMPLES)
        });
        std::thread::scope(|s| {
            for (p, states) in states.chunks_mut(part).enumerate() {
                let (lines, gains, short, charge) = (&lines, &gains, &short, &charge);
                s.spawn(move || {
                    for (j, state) in states.iter_mut().enumerate() {
                        let k0 = first + (p * part + j) * step;
                        for (i, l) in lines.iter().enumerate() {
                            let e = envelope(l, gains, k0, BLOCK_POINTS, short);
                            let used = (all - (from + i) * hop).min(hop);
                            for &e in &e[GUARD..GUARD + used] {
                                state.peak = state.peak.max(e);
                                state.sum += e;
                                state.count += 1;
                                if quasi_peak {
                                    state.v = charge.step(state.v, e, dt);
                                    state.meter.step(state.v, ratio, decay);
                                    state.reading = state.reading.max(state.meter.y);
                                }
                            }
                        }
                    }
                });
            }
        });
    }
    let sine = charge.sine();
    let done = |(i, s): (usize, State)| Level {
        freq_hz: (first + i * step) as f64 / BLOCK,
        peak: level(s.peak),
        quasi_peak: quasi_peak.then(|| level(s.reading / sine)),
        average: level(s.sum / s.count as f64),
    };
    states.into_iter().enumerate().map(done).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reading of regular pulses, dB below their peak behind the filter.
    fn below_peak(rate: f64) -> f64 {
        let n = (1.0 / rate / ENVELOPE_STEP).round() as usize;
        let e: Vec<f64> = (0..n)
            .map(|i| {
                let t = (i as f64 - n as f64 / 2.0) * ENVELOPE_STEP;
                let x = PI * RBW * t / 2.0;
                lohuwika_math::exp(-x * x / LN_2)
            })
            .collect();
        let charge = Charge::new();
        level(1.0) - level(settled_quasi_peak(&charge, &e, ENVELOPE_STEP) / charge.sine())
    }

    /// Band B pulse response relative to 100 Hz: CISPR 16-1-1, clause 4, table 3, with its
    /// tolerances. The table itself was not opened (values known from secondary sources). The
    /// first check is independent: amendment 2:2007, table 18, puts the quasi-peak reading at
    /// 100 Hz 14.3 dB above the rms-average one, which is 21.3 dB below the peak for a Gaussian
    /// filter of 9 kHz (mean square over 10 ms): 7.0 dB.
    #[test]
    fn pulse_response_of_band_b() {
        let at_100 = below_peak(100.0);
        assert!((at_100 - 7.0).abs() < 1.5, "{at_100}");
        for (rate, want, tolerance) in [
            (1000.0, 4.5, 1.0),
            (20.0, -6.5, 1.0),
            (10.0, -10.0, 1.5),
            (2.0, -20.5, 2.0),
        ] {
            let got = at_100 - below_peak(rate);
            assert!((got - want).abs() < tolerance, "{rate} Hz: {got}");
        }
    }

    /// 63 % of the end value 1 ms after a sine starts: the charge time constant.
    #[test]
    fn charge_time_constant() {
        let charge = Charge::new();
        let mut v = 0.0;
        for _ in 0..1000 {
            v = charge.step(v, 1.0, 1e-6);
        }
        let part = v / charge.sine();
        assert!((part - 0.632).abs() < 0.002, "{part}");
    }

    #[test]
    fn mean_values_follow_steps_and_ramps() {
        // Step from 0 to 1 in the middle of the second of four parts, back at the end.
        let p = [(0.0, 0.0), (1.5, 0.0), (1.5, 1.0), (4.0, 1.0), (4.0, 0.0)];
        assert_eq!(samples(&p, 0.0, 4.0, 4), [0.0, 0.5, 1.0, 1.0]);
        // A ramp alone is the straight line between the ends.
        let ramp = [(0.0, 1.0), (4.0, 3.0)];
        assert_eq!(samples(&ramp, 0.0, 4.0, 4), [0.0; 4]);
    }

    #[test]
    fn threads_do_not_change_the_levels() {
        let p: Vec<(f64, f64)> = (0..=3000)
            .map(|k| (f64::from(k) * 0.5e-6, f64::from(k % 7)))
            .collect();
        for period in [None, Some(1e-4)] {
            let setup = |threads| Setup {
                period,
                quasi_peak: true,
                threads,
            };
            let one = measure(&p, &setup(1)).expect("levels");
            assert_eq!(measure(&p, &setup(5)).expect("levels"), one);
        }
    }

    #[test]
    fn runs_and_periods_that_do_not_fit() {
        let p = [(0.0, 0.0), (1e-5, 1.0)];
        let text = |period| {
            let e = measure(
                &p,
                &Setup {
                    period,
                    ..Setup::default()
                },
            )
            .expect_err("does not fit");
            format!("{}: {e}", e.code())
        };
        assert_eq!(
            text(None),
            "E1350: run length 0.00001 s too short for RBW 9 kHz; need at least 0.00045 s"
        );
        assert_eq!(
            text(Some(1e-3)),
            "E1353: period 0.001 s is longer than the run of 0.00001 s"
        );
        // TC-272-1: 1 / 30 MHz = 3.3333e-8 s, so 3.33e-8 s is refused itself; the text names 3.34e-8 s.
        for (period, shown) in [(1e-9, "0.000000001"), (0.1, "0.1")] {
            assert_eq!(
                text(Some(period)),
                format!("E1353: period {shown} s must be between 3.34e-8 s and 0.05 s")
            );
        }
        assert!(measure(&[], &Setup::default()).is_err());
    }

    #[test]
    fn run_and_period_are_accepted_exactly_at_their_limits() {
        let run = |length: f64, period| {
            let setup = Setup {
                period,
                ..Setup::default()
            };
            measure(&[(0.0, 0.0), (length, 1.0)], &setup).map(|levels| levels.len())
        };
        let text = |r: Result<usize, EmiError>| r.expect_err("past the limit").to_string();
        assert!(run(SHORTEST, None).expect("shortest run") > 0);
        assert_eq!(
            text(run(0.000_449, None)),
            "run length 0.000449 s too short for RBW 9 kHz; need at least 0.00045 s"
        );
        // 3.34e-8 s is just above 1 / 30 MHz, 3.33e-8 s just below.
        assert!(run(SHORTEST, Some(3.34e-8)).is_ok());
        assert_eq!(
            text(run(SHORTEST, Some(3.33e-8))),
            "period 0.0000000333 s must be between 3.34e-8 s and 0.05 s"
        );
        assert!(run(0.06, Some(0.05)).is_ok());
        assert_eq!(
            text(run(0.06, Some(0.0501))),
            "period 0.0501 s must be between 3.34e-8 s and 0.05 s"
        );
    }

    #[test]
    fn a_short_run_has_no_quasi_peak_even_when_asked() {
        let setup = Setup {
            quasi_peak: true,
            ..Setup::default()
        };
        // 1 ms is far below the 1 s that the meter needs.
        let levels = measure(&[(0.0, 0.0), (1e-3, 1.0)], &setup).expect("levels");
        assert!(!levels.is_empty());
        assert!(levels.iter().all(|l| l.quasi_peak.is_none()));
    }
}
