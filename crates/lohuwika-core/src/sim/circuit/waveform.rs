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
        let start = self.delay + cycle * self.period;
        let tol = 1e-13 * 1.0_f64.max(t.abs());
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
        if self.cycles > 0 {
            f64::INFINITY
        } else {
            start + 2.0 * self.period
        }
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

    fn pulse() -> Waveform {
        // 1 to 5: delay 1, rise 2, high 3, fall 1, period 8 (times exact in binary).
        Waveform {
            pulse: true,
            low: 1.0,
            high: 5.0,
            delay: 1.0,
            rise: 2.0,
            on: 3.0,
            fall: 1.0,
            period: 8.0,
            ..Waveform::default()
        }
    }

    #[test]
    fn a_pulse_follows_its_edges_in_every_period() {
        let w = pulse();
        for (t, v) in [
            (0.5, 1.0),
            (1.0, 1.0),
            (2.0, 3.0),
            (3.0, 5.0),
            (6.0, 5.0),
            (6.5, 3.0),
            (7.0, 1.0),
            (10.0, 3.0),
        ] {
            assert_eq!(w.at(t), v, "t = {t}");
        }
    }

    #[test]
    fn a_pulse_rests_at_low_after_its_count() {
        let w = Waveform {
            cycles: 1,
            ..pulse()
        };
        assert_eq!(w.at(4.0), 5.0);
        assert_eq!(w.at(12.0), 1.0);
        // The corners of the one period, then none.
        let mut t = 0.0;
        for want in [1.0, 3.0, 6.0, 7.0, 9.0, f64::INFINITY] {
            t = w.next_event(t);
            assert_eq!(t, want);
        }
    }

    #[test]
    fn an_endless_pulse_always_has_a_next_corner() {
        let w = pulse();
        assert_eq!(w.next_event(7.0), 9.0);
        assert_eq!(w.next_event(9.0), 11.0);
    }

    #[test]
    fn a_trace_is_linear_held_at_its_ends_and_jumps_at_a_double_time() {
        let p = |time, volts| WavePoint { time, volts };
        let w = Waveform {
            trace: vec![p(1.0, 2.0), p(3.0, 6.0), p(3.0, 10.0), p(4.0, 10.0)],
            ..Waveform::default()
        };
        for (t, v) in [(0.0, 2.0), (2.0, 4.0), (3.0, 10.0), (9.0, 10.0)] {
            assert_eq!(w.at(t), v, "t = {t}");
        }
        assert_eq!(w.next_event(1.0), 3.0);
        assert_eq!(w.next_event(3.0), 4.0);
        assert_eq!(w.next_event(4.0), f64::INFINITY);
        assert_eq!(w.validate(), Ok(()));
    }

    #[test]
    fn a_sine_holds_its_start_value_until_the_delay() {
        let w = Waveform {
            sine: true,
            low: 1.0,
            high: 2.0,
            delay: 1.0,
            freq: 0.25,
            phase: 90.0,
            ..Waveform::default()
        };
        // 1 + 2 sin 90 deg = 3; a quarter period later sin 180 deg = 0.
        assert_eq!(w.at(0.0), 3.0);
        assert!((w.at(2.0) - 1.0).abs() < 1e-15);
        assert_eq!(w.next_event(0.0), 1.0);
        assert_eq!(w.next_event(1.0), f64::INFINITY);
    }

    #[test]
    fn a_plain_source_is_constant_without_corners() {
        let w = Waveform {
            high: 7.0,
            low: -1.0,
            ..Waveform::default()
        };
        assert_eq!((w.at(0.0), w.at(1e9)), (7.0, 7.0));
        assert_eq!(w.next_event(0.0), f64::INFINITY);
        assert_eq!(w.step_limit(0.0), f64::INFINITY);
    }

    #[test]
    fn edges_may_fill_the_period_but_not_exceed_it() {
        let full = Waveform {
            period: 6.0,
            ..pulse()
        };
        assert_eq!(full.validate(), Ok(()));
        let over = Waveform {
            period: 5.999,
            ..pulse()
        };
        assert_eq!(
            over.validate().expect_err("refused").message(),
            "invalid pulse timing"
        );
    }
}
