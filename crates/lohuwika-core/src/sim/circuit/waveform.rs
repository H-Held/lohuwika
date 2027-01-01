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

/// Events up to this time count as reached at `t`: steps end at an event only up to rounding. As
/// small as rounding allows late in a run, else the next corner of a short pulse would be passed
/// over too (LoHuWiKa#400).
pub(super) fn reached(t: f64) -> f64 {
    let size = t.abs();
    t + 1e-15_f64.max((1e-12 * size).min(late(size)))
}

/// 0.1 ps; from a minute on some units in the last place of `size`.
fn late(size: f64) -> f64 {
    1e-13_f64.max(8.0 * f64::EPSILON * size)
}

/// [`reached`] for sources that repeat: their corners are sums and products.
pub(super) fn reached_periodic(t: f64) -> f64 {
    t + late(t.abs())
}

/// A jump `left` seconds after `t` counts as reached at `t`: the remainder of a period may be rounded to
/// just before it (LoHuWiKa#401, #409).
pub(super) fn jump_reached(left: f64, t: f64) -> bool {
    left <= late(t.abs())
}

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
        let mut tau = (t - self.delay) % self.period;
        if self.rise == 0.0 && jump_reached(self.period - tau, t) {
            let start = ((t - self.delay) / self.period).round();
            if self.cycles > 0 && start >= self.cycles as f64 {
                return self.low;
            }
            tau = 0.0;
        }
        let end = self.rise + self.on;
        if self.fall == 0.0 && tau < end && jump_reached(end - tau, t) {
            return self.low;
        }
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
            let after = reached(t);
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
        if self.cycles > 0 && reached_periodic(t) >= end {
            return f64::INFINITY;
        }
        let cycle = ((t - self.delay) / self.period).floor();
        let after = reached_periodic(t);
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
                if boundary > after {
                    return boundary;
                }
            }
        }
        // Only for periods below the tolerance.
        t + self.period.max(2.0 * (after - t))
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

    fn slow_pulse() -> Waveform {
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
        let w = slow_pulse();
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
            ..slow_pulse()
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
        let w = slow_pulse();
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
            ..slow_pulse()
        };
        assert_eq!(full.validate(), Ok(()));
        let over = Waveform {
            period: 5.999,
            ..slow_pulse()
        };
        assert_eq!(
            over.validate().expect_err("refused").message(),
            "invalid pulse timing"
        );
    }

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

    /// LoHuWiKa#400 C4: the same after hours, with 1 ns edges.
    #[test]
    fn t400_c4_every_corner_late_in_a_run() {
        let mut w = pulse(0.0, 0);
        (w.rise, w.on, w.fall, w.period) = (1e-9, 3e-9, 1e-9, 20.0);
        let mut t = 2e4;
        for k in 1000..2000 {
            let start = f64::from(k) * 20.0;
            for want in [start + 1e-9, start + 4e-9, start + 5e-9, start + 20.0] {
                // A step ends at a corner only up to rounding.
                for t in [t, t * (1.0 - f64::EPSILON), t * (1.0 + f64::EPSILON)] {
                    let got = w.next_event(t);
                    assert!((got - want).abs() < 2e-11, "{t}: {got}, not {want}");
                }
                t = want;
            }
        }
        let at = [3600.0, 3600.0 + 1e-9, 3600.0 + 2e-9, 3600.0 + 3e-9];
        let point = |(time, volts)| WavePoint { time, volts };
        let trace = at.into_iter().zip([0.0, 1.0, 1.0, 0.0]).map(point);
        let w = Waveform {
            trace: trace.collect(),
            ..Waveform::default()
        };
        assert_eq!(corners(&w, 9), at);
    }

    /// LoHuWiKa#401 C1, C2: the value after the jump at every start of a period, not before it.
    #[test]
    fn t401_c1_c2_value_at_the_start_of_a_period() {
        for delay in [0.0, 1e-3] {
            for cycles in [0, 500] {
                let mut w = pulse(delay, cycles);
                (w.rise, w.fall) = (0.0, 0.0);
                for k in 0..500 {
                    let start = delay + f64::from(k) * 10e-6;
                    assert_eq!(w.at(start), 1.0, "{delay} {k}");
                    if k > 0 {
                        assert_eq!(w.at(start - 1e-12), 0.0, "{delay} {k}");
                    }
                }
                let end = w.at(delay + 500.0 * 10e-6);
                assert_eq!(end, if cycles > 0 { 0.0 } else { 1.0 });
            }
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
