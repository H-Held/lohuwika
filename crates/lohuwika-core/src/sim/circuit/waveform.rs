// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Source waveforms: DC, PULSE (with optional count), SIN, piecewise-linear traces and the
//! interference sources of [`super::interference`].

use super::interference::Interference;
use crate::error::{invalid, Result};

/// Timestamped trace vertex; duplicate timestamps encode instantaneous jumps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WavePoint {
    /// Time in seconds.
    pub time: f64,
    /// Value (volts, or amperes for current sources).
    pub volts: f64,
}

/// Source waveform (voltage in volts, or current in amperes for current sources).
///
/// Without `pulse`, `sine` or a non-empty `trace` the waveform is the constant `high`.
///
/// ```
/// use lohuwika_core::sim::circuit::{WavePoint, Waveform};
/// let w = Waveform {
///     trace: vec![WavePoint { time: 0.0, volts: 0.0 }, WavePoint { time: 1.0, volts: 2.0 }],
///     ..Waveform::default()
/// };
/// assert_eq!(w.at(0.25), 0.5);
/// ```
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Waveform {
    /// Low level (pulse) or sine offset.
    pub low: f64,
    /// High level (pulse) or sine amplitude; the constant value without pulse or sine.
    pub high: f64,
    /// Delay in seconds.
    pub delay: f64,
    /// Rise time in seconds.
    pub rise: f64,
    /// Fall time in seconds.
    pub fall: f64,
    /// Pulse width at the high level in seconds.
    pub on: f64,
    /// Pulse period in seconds.
    pub period: f64,
    /// Pulse waveform.
    pub pulse: bool,
    /// Piecewise-linear trace (mutually exclusive with pulse and sine).
    pub trace: Vec<WavePoint>,
    /// PULSE count NP: 0 repeats forever; n > 0 stops after n periods and rests at `low`.
    pub cycles: i64,
    /// SIN source (SPICE `SIN(vo va freq td theta phase)`).
    pub sine: bool,
    /// Frequency in hertz.
    pub freq: f64,
    /// Damping factor in 1/s.
    pub damping: f64,
    /// Phase in degrees.
    pub phase: f64,
    /// Interference waveform (LoHuWiKa#104); when set, it alone gives the value.
    pub special: Option<Interference>,
}

/// `2 * pi` as in the C++ source.
const TWO_PI: f64 = std::f64::consts::TAU;

impl Waveform {
    /// Value at physical time `t` in seconds.
    #[must_use]
    pub fn at(&self, t: f64) -> f64 {
        if let Some(s) = &self.special {
            return s.at(t);
        }
        if !self.trace.is_empty() {
            // First vertex strictly after t (std::upper_bound).
            let idx = self.trace.partition_point(|p| p.time <= t);
            if idx == 0 {
                return self.trace[0].volts;
            }
            if idx == self.trace.len() {
                return self.trace[self.trace.len() - 1].volts;
            }
            let right = self.trace[idx];
            let left = self.trace[idx - 1];
            if right.time == left.time {
                return right.volts;
            }
            return left.volts
                + (right.volts - left.volts) * (t - left.time) / (right.time - left.time);
        }
        if self.sine {
            if t <= self.delay {
                return self.low + self.high * lohuwika_math::sin(TWO_PI * self.phase / 360.0);
            }
            let dt = t - self.delay;
            return self.low
                + self.high
                    * lohuwika_math::sin(TWO_PI * (self.freq * dt + self.phase / 360.0))
                    * lohuwika_math::exp(-dt * self.damping);
        }
        if !self.pulse {
            return self.high;
        }
        if t < self.delay {
            return self.low;
        }
        if self.cycles > 0 && t - self.delay >= self.cycles as f64 * self.period {
            return self.low;
        }
        let tau = (t - self.delay) % self.period;
        if tau < self.rise && self.rise > 0.0 {
            return self.low + (self.high - self.low) * tau / self.rise;
        }
        if tau < self.rise + self.on {
            return self.high;
        }
        if tau < self.rise + self.on + self.fall && self.fall > 0.0 {
            return self.high + (self.low - self.high) * (tau - self.rise - self.on) / self.fall;
        }
        self.low
    }

    /// Next waveform vertex or edge after `t` for breakpoint placement (infinity if none).
    #[must_use]
    pub fn next_event(&self, t: f64) -> f64 {
        if let Some(s) = &self.special {
            return s.next_event(t);
        }
        if !self.trace.is_empty() {
            let after = t + 1e-15_f64.max(t.abs() * 1e-12);
            let idx = self.trace.partition_point(|p| p.time <= after);
            return self.trace.get(idx).map_or(f64::INFINITY, |p| p.time);
        }
        if self.sine {
            return if t < self.delay - 1e-14 {
                self.delay
            } else {
                f64::INFINITY
            };
        }
        if !self.pulse {
            return f64::INFINITY;
        }
        if t < self.delay - 1e-14 {
            return self.delay;
        }
        let end = self.delay + self.cycles as f64 * self.period;
        if self.cycles > 0 && t >= end - 1e-13 * 1.0_f64.max(t.abs()) {
            return f64::INFINITY;
        }
        let cycle = ((t - self.delay) / self.period).floor();
        let tol = 1e-13 * 1.0_f64.max(t.abs());
        // At the end of a period the quotient may be rounded to the period before: then its
        // corners are all behind `t`, and those of the next period count (LoHuWiKa#393).
        for start in [cycle, cycle + 1.0].map(|k| self.delay + k * self.period) {
            for boundary in [
                start,
                start + self.rise,
                start + self.rise + self.on,
                start + self.rise + self.on + self.fall,
                start + self.period,
            ] {
                if boundary > t + tol {
                    return boundary;
                }
            }
        }
        // Only for periods below the tolerance.
        t + self.period.max(2.0 * tol)
    }

    /// Largest time step the solver may take at `t` (infinity: no limit). Only interference
    /// sources limit the step (fast pulse fronts, RF carriers).
    #[must_use]
    pub fn step_limit(&self, t: f64) -> f64 {
        self.special
            .as_ref()
            .map_or(f64::INFINITY, |s| s.step_limit(t))
    }

    /// Validate the parameters (shared by voltage and current sources).
    ///
    /// # Errors
    /// [`crate::Error::InvalidArgument`] with the C++ message for invalid traces, pulse timing,
    /// pulse counts and sine parameters.
    pub fn validate(&self) -> Result<()> {
        if let Some(s) = &self.special {
            if self.pulse || self.sine || !self.trace.is_empty() {
                return invalid("interference source excludes pulse, sine and trace");
            }
            return s.validate();
        }
        if !self.trace.is_empty() {
            let mut last = -1.0_f64;
            for point in &self.trace {
                if !point.time.is_finite()
                    || !point.volts.is_finite()
                    || point.time < 0.0
                    || point.time < last
                {
                    return invalid(
                        "trace points must be finite with non-decreasing nonnegative times",
                    );
                }
                last = point.time;
            }
        }
        if self.pulse && !self.trace.is_empty() {
            return invalid("pulse and trace are mutually exclusive");
        }
        if self.pulse
            && (self.period.is_nan()
                || self.period <= 0.0
                || self.rise < 0.0
                || self.fall < 0.0
                || self.on < 0.0
                || self.rise + self.on + self.fall > self.period)
        {
            return invalid("invalid pulse timing");
        }
        if self.cycles < 0 || (self.cycles > 0 && !self.pulse) {
            return invalid("pulse count needs a pulse and must not be negative");
        }
        if self.sine && (self.pulse || !self.trace.is_empty()) {
            return invalid("sine excludes pulse and trace");
        }
        if self.sine
            && !(self.low.is_finite()
                && self.high.is_finite()
                && self.delay.is_finite()
                && self.delay >= 0.0
                && self.freq.is_finite()
                && self.freq >= 0.0
                && self.damping.is_finite()
                && self.phase.is_finite())
        {
            return invalid("invalid sine parameters");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1 us wide trapezoid every 10 us, as in LoHuWiKa#393.
    fn pulse(delay: f64, cycles: i64) -> Waveform {
        Waveform {
            high: 1.0,
            pulse: true,
            delay,
            rise: 0.1e-6,
            on: 0.9e-6,
            fall: 0.1e-6,
            period: 10e-6,
            cycles,
            ..Waveform::default()
        }
    }

    /// The corners from 0 on, at most `most`.
    fn corners(w: &Waveform, most: usize) -> Vec<f64> {
        let next = |t: &f64| Some(w.next_event(*t)).filter(|e| e.is_finite());
        std::iter::successors(next(&0.0), next).take(most).collect()
    }

    /// LoHuWiKa#393 C1: every corner of 500 periods, none twice and none left out.
    #[test]
    fn t393_c1_every_corner_of_every_period() {
        for delay in [0.0, 1e-3] {
            let w = pulse(delay, 0);
            let offsets = [0.0, 0.1e-6, 1.0e-6, 1.1e-6];
            let all = (0..501).flat_map(|k| offsets.map(|o| delay + f64::from(k) * 10e-6 + o));
            // A corner at 0 is the start, not an event after it.
            let want: Vec<f64> = all.filter(|t| *t > 0.0).take(2000).collect();
            let got = corners(&w, 2000);
            for (k, (got, want)) in got.iter().zip(&want).enumerate() {
                assert!((got - want).abs() < 1e-12, "{delay} {k}: {got}, not {want}");
            }
            assert_eq!(got.len(), 2000);
        }
    }

    /// LoHuWiKa#393 C3: the last pulse is complete, then there is no corner.
    #[test]
    fn t393_c3_no_corner_after_the_last_pulse() {
        for (delay, cycles) in [(1e-3, 7), (0.0, 300), (1e-3, 300)] {
            let w = pulse(delay, cycles);
            let got = corners(&w, 5000);
            let n = cycles as usize * 4;
            // The end of the last period counts as a corner, the start at 0 does not.
            assert_eq!(got.len(), if delay > 0.0 { n + 1 } else { n });
            let end = delay + cycles as f64 * 10e-6;
            assert!((got[got.len() - 1] - end).abs() < 1e-12);
            assert!((got[got.len() - 2] - (end - 8.9e-6)).abs() < 1e-12);
            assert!(w.next_event(end).is_infinite() && w.next_event(end + 1.0).is_infinite());
        }
    }

    /// Corners at the same time count once, and the walk always goes on.
    #[test]
    fn t393_corners_at_one_time_count_once() {
        let mut w = pulse(0.0, 0);
        (w.rise, w.fall) = (0.0, 0.0);
        let got = corners(&w, 600);
        for (k, t) in got.iter().enumerate() {
            let (period, half) = (k.div_ceil(2), (k + 1) % 2);
            let want = period as f64 * 10e-6 + half as f64 * 0.9e-6;
            assert!((t - want).abs() < 1e-12, "{k}: {t}, not {want}");
        }
        // Shorter than the tolerance: no corner can be named, the time still goes on.
        (w.on, w.period) = (0.0, 1e-14);
        assert!(w.next_event(1.0) > 1.0);
    }
}
