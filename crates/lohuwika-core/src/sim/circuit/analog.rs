// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Analog drivers (LoHuWiKa#243): an output with a free voltage behind a resistance that can
//! also be off, for the DAC pin of a microcontroller. The voltage follows a schedule that
//! grows while the run goes on.
//!
//! An analog driver is the Norton form of its source: a conductance `1 / ohms` from the net to
//! ground and a current `volts / ohms` into the net. Off means that both are 0, so the net is
//! free; only [`GMIN`] stays.
//!
//! A change takes the edge length and goes on from the values at its start. The voltage changes
//! linearly, the conductance by equal factors in equal times. A linear conductance would make
//! the voltage of a net with high resistance jump at the start of the ramp: 1e-9 of the way
//! from 0 to 0.01 S is as much as a load of 100 GOhm.
//!
//! Times are whole picoseconds. Corners are breakpoints of the run.

use super::device::GMIN;
use super::drive::ps_to_s;

/// Output of an analog driver from `start_ps` on until the next segment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnalogSegment {
    /// Start in ps.
    pub start_ps: u64,
    /// Voltage of the source in volts; `None`: off, no current.
    pub volts: Option<f64>,
}

impl AnalogSegment {
    /// The output is on with `volts` from `start_ps` on.
    #[must_use]
    pub fn on(start_ps: u64, volts: f64) -> Self {
        Self {
            start_ps,
            volts: Some(volts),
        }
    }

    /// The output is off from `start_ps` on.
    #[must_use]
    pub fn off(start_ps: u64) -> Self {
        Self {
            start_ps,
            volts: None,
        }
    }
}

/// State of an output.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Output {
    /// Conductance from the net to ground, at least [`GMIN`].
    siemens: f64,
    /// Voltage of the source; without effect at [`GMIN`].
    volts: f64,
}

const OFF: Output = Output {
    siemens: GMIN,
    volts: 0.0,
};

/// Schedule of one analog driver. Off at the start.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AnalogSchedule {
    ohms: f64,
    /// Length of a change in seconds, 0: step.
    edge: f64,
    /// Start in ps, output there, output after the change. Starts strictly rising.
    segments: Vec<(u64, Output, Output)>,
}

impl AnalogSchedule {
    pub(crate) fn new(ohms: f64, edge: f64) -> Self {
        Self {
            ohms,
            edge,
            segments: Vec::new(),
        }
    }

    /// `Some(reason)` when `seg` cannot be played.
    pub(crate) fn problem(&self, seg: &AnalogSegment) -> Option<&'static str> {
        let volts = seg.volts?;
        if !volts.is_finite() {
            return Some("voltage must be finite");
        }
        (!(volts / self.ohms).is_finite())
            .then_some("voltage divided by the resistance must be finite")
    }

    /// Number of segments that start before `t`.
    fn started(&self, t: f64) -> usize {
        self.segments.partition_point(|s| ps_to_s(s.0) < t)
    }

    /// Output at `t` (seconds), left-continuous.
    fn at(&self, t: f64) -> Output {
        let Some(k) = self.started(t).checked_sub(1) else {
            return self.segments.first().map_or(OFF, |s| s.1);
        };
        let (start, from, to) = self.segments[k];
        let x = (t - ps_to_s(start)) / self.edge;
        if x >= 1.0 {
            return to;
        }
        let siemens = if from.siemens == to.siemens {
            to.siemens
        } else {
            from.siemens * lohuwika_math::exp(x * lohuwika_math::ln(to.siemens / from.siemens))
        };
        Output {
            siemens,
            volts: from.volts + (to.volts - from.volts) * x,
        }
    }

    /// Conductance from the net to ground at `t`.
    pub(crate) fn siemens(&self, t: f64) -> f64 {
        self.at(t).siemens
    }

    /// Current of the source into the net at `t`.
    pub(crate) fn amps(&self, t: f64) -> f64 {
        let now = self.at(t);
        (now.siemens - GMIN) * now.volts
    }

    /// Next corner after `after`, infinity if none.
    pub(crate) fn next_break(&self, after: f64) -> f64 {
        // The segment ruling at `after` and the one that follows it.
        let first = self.started(after).saturating_sub(1);
        self.segments[first..]
            .iter()
            .take(2)
            .map(|s| ps_to_s(s.0))
            .flat_map(|start| [start, start + self.edge])
            .filter(|&t| t > after)
            .fold(f64::INFINITY, f64::min)
    }

    /// Add `seg` (already checked): it replaces every segment that starts at or after its
    /// start. Segments that ended before `now` (seconds) are dropped.
    pub(crate) fn push(&mut self, seg: AnalogSegment, now: f64) {
        let from = self.at(ps_to_s(seg.start_ps));
        self.segments.retain(|s| s.0 < seg.start_ps);
        self.segments.drain(..self.started(now).saturating_sub(1));
        let to = match seg.volts {
            Some(volts) => Output {
                siemens: 1.0 / self.ohms + GMIN,
                volts,
            },
            None => Output {
                siemens: GMIN,
                ..from
            },
        };
        // An output that is off has no voltage to start from.
        let from = Output {
            volts: if from.siemens == GMIN {
                to.volts
            } else {
                from.volts
            },
            ..from
        };
        self.segments.push((seg.start_ps, from, to));
    }

    /// Bytes on the heap (snapshot size).
    pub(crate) fn heap_bytes(&self) -> usize {
        std::mem::size_of_val(self.segments.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Conductance in mS and current in mA at `t` ps.
    fn at(s: &AnalogSchedule, t: u64) -> (f64, f64) {
        let t = ps_to_s(t);
        (s.siemens(t) * 1e3, s.amps(t) * 1e3)
    }

    fn near(a: (f64, f64), b: (f64, f64)) {
        let same = |a: f64, b: f64| (a - b).abs() < 1e-6 * b.abs() + 2e-9;
        assert!(same(a.0, b.0) && same(a.1, b.1), "{a:?} {b:?}");
    }

    /// 1 kOhm, 100 ps.
    fn driver() -> AnalogSchedule {
        AnalogSchedule::new(1e3, 100e-12)
    }

    /// Half the way between 1e-9 mS (off) and 1 mS. The current belongs to the part above off.
    const HALF: f64 = 3.162_277_7e-5;

    #[test]
    fn off_on_change_off() {
        let mut s = driver();
        assert_eq!(at(&s, 5000), (1e-9, 0.0));
        assert!(s.next_break(0.0).is_infinite());
        s.push(AnalogSegment::on(1000, 2.0), 0.0);
        assert_eq!(at(&s, 1000), (1e-9, 0.0));
        near(at(&s, 1050), (HALF, 2.0 * (HALF - 1e-9)));
        near(at(&s, 1101), (1.0, 2.0));
        assert_eq!(s.next_break(0.0), ps_to_s(1000));
        assert_eq!(s.next_break(ps_to_s(1000)), ps_to_s(1000) + 100e-12);
        s.push(AnalogSegment::on(3000, 4.0), ps_to_s(2000));
        near(at(&s, 3050), (1.0, 3.0));
        s.push(AnalogSegment::off(5000), ps_to_s(4000));
        near(at(&s, 5050), (HALF, 4.0 * (HALF - 1e-9)));
        assert_eq!(at(&s, 9000), (1e-9, 0.0));
        // The segment that rules at 4000 ps and the new one.
        assert_eq!(s.segments.len(), 2);
    }

    #[test]
    fn a_change_inside_a_ramp_goes_on_from_there() {
        let mut s = driver();
        s.push(AnalogSegment::on(1000, 2.0), 0.0);
        s.push(AnalogSegment::on(3000, 6.0), 0.0);
        s.push(AnalogSegment::on(8000, 9.0), 0.0);
        // Replaces the later one.
        s.push(AnalogSegment::on(3050, 0.0), ps_to_s(3050));
        near(at(&s, 3050), (1.0, 4.0));
        near(at(&s, 3100), (1.0, 2.0));
        near(at(&s, 9000), (1.0, 0.0));
        // Same start: the later one wins, from the same values.
        s.push(AnalogSegment::on(3050, 8.0), ps_to_s(3050));
        near(at(&s, 3050), (1.0, 4.0));
        near(at(&s, 3100), (1.0, 6.0));
        near(at(&s, 9000), (1.0, 8.0));
        // On again while it goes off.
        s.push(AnalogSegment::off(10_000), ps_to_s(10_000));
        s.push(AnalogSegment::on(10_050, 8.0), ps_to_s(10_050));
        near(at(&s, 10_050), (HALF, 8.0 * (HALF - 1e-9)));
        near(at(&s, 10_151), (1.0, 8.0));
    }

    #[test]
    fn a_step_and_a_start_at_zero_are_left_continuous() {
        for edge in [0.0, 1e-9] {
            let mut s = AnalogSchedule::new(1e3, edge);
            s.push(AnalogSegment::on(0, 1.0), 0.0);
            s.push(AnalogSegment::on(0, 2.0), 0.0);
            assert_eq!(at(&s, 0), (1e-9, 0.0));
            near(at(&s, 2000), (1.0, 2.0));
        }
        let mut s = AnalogSchedule::new(1e3, 0.0);
        s.push(AnalogSegment::on(7, 1.0), 0.0);
        assert_eq!(at(&s, 7), (1e-9, 0.0));
        near(at(&s, 8), (1.0, 1.0));
        assert!(s.next_break(ps_to_s(7)).is_infinite());
    }

    #[test]
    fn problems_are_found() {
        let s = AnalogSchedule::new(1e-3, 0.0);
        assert_eq!(s.problem(&AnalogSegment::off(0)), None);
        assert_eq!(s.problem(&AnalogSegment::on(0, -5.0)), None);
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                s.problem(&AnalogSegment::on(0, v)),
                Some("voltage must be finite")
            );
        }
        assert_eq!(
            s.problem(&AnalogSegment::on(0, 1e306)),
            Some("voltage divided by the resistance must be finite")
        );
    }
}
