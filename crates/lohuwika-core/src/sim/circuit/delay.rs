// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Memory of a delayed voltage source (LoHuWiKa#078).

use std::collections::VecDeque;

use super::device::HUGE;

/// Smallest distance from the straight line that counts as a kink, in V.
const KINK: f64 = 1e-6;

/// The input of one delayed source at the accepted time points of the last `delay` seconds.
#[derive(Debug, Clone)]
pub(super) struct Past {
    delay: f64,
    /// Time and input, ascending.
    points: VecDeque<(f64, f64)>,
    /// Times, in any order, at which the input has a kink or a jump.
    kinks: Vec<f64>,
    /// Points at events of the circuit whose input may have a kink: time, input and slope before.
    events: Vec<(f64, f64, f64)>,
}

impl Past {
    pub(super) fn new(delay: f64) -> Self {
        Self {
            delay,
            points: VecDeque::new(),
            kinks: Vec::new(),
            events: Vec::new(),
        }
    }

    /// Keep the accepted point `(t, input)`; `event`: the step ended at an event of the circuit.
    ///
    /// Only the points after an event tell whether it is a kink of this input. Without this check
    /// every kink of the output would count as one of the input, and return after every delay.
    /// The first steps after an event can be too short to show it, so an event stays open for a
    /// thousandth of the delay, and for at least one point.
    pub(super) fn push(&mut self, t: f64, input: f64, event: bool) {
        let Self {
            events,
            kinks,
            delay,
            ..
        } = self;
        events.retain(|&(t1, v1, slope)| {
            let straight = v1 + slope * (t - t1);
            let kink = (input - straight).abs() > KINK * (1.0 + input.abs());
            if kink {
                kinks.push(t1);
            }
            !kink && t - t1 < 1e-3 * *delay
        });
        if event {
            let before = self.points.back().filter(|p| p.0 < t);
            let slope = before.map_or(0.0, |p| (input - p.1) / (t - p.0));
            self.events.push((t, input, slope));
        }
        let needed = t - self.delay;
        while self.points.get(1).is_some_and(|p| p.0 <= needed) {
            self.points.pop_front();
        }
        self.kinks.retain(|&k| k > needed);
        self.points.push_back((t, input));
    }

    /// Output at `t` for a step that starts at `(t0, input)`: `known + share * input(t)`.
    /// `share` is above 0 only for a step longer than the delay. Straight lines between the
    /// points; before the first one the input is constant.
    pub(super) fn output(&self, (t0, input): (f64, f64), t: f64) -> (f64, f64) {
        let at = t - self.delay;
        if at > t0 {
            let share = (at - t0) / (t - t0);
            return (input * (1.0 - share), share);
        }
        let next = self.points.partition_point(|p| p.0 <= at);
        let after = self.points.get(next).copied().unwrap_or((t0, input));
        let value = match next.checked_sub(1).and_then(|k| self.points.get(k)) {
            Some(before) if after.0 > before.0 => {
                before.1 + (after.1 - before.1) * (at - before.0) / (after.0 - before.0)
            }
            Some(before) => before.1,
            None => after.1,
        };
        (value, 0.0)
    }

    /// Time of the next kink of the output after `t`, and the time up to which a step may go so
    /// that it passes at most three points of the input: a pulse is never stepped over.
    pub(super) fn limits(&self, t: f64) -> (f64, f64) {
        let due = self.kinks.iter().map(|k| k + self.delay);
        let kink = due.filter(|&k| k > t).min_by(f64::total_cmp);
        let next = self.points.partition_point(|p| p.0 + self.delay <= t);
        let third = self.points.get(next + 2).map(|p| p.0 + self.delay);
        (kink.unwrap_or(HUGE), third.unwrap_or(HUGE))
    }

    pub(super) fn heap_bytes(&self) -> usize {
        self.points.len() * std::mem::size_of::<(f64, f64)>()
            + self.kinks.len() * std::mem::size_of::<f64>()
            + self.events.len() * std::mem::size_of::<(f64, f64, f64)>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_between_before_and_beyond_the_points() {
        let mut p = Past::new(1.0);
        assert_eq!(p.output((0.0, 5.0), 0.5), (5.0, 0.0));
        p.push(0.0, 2.0, false);
        p.push(0.5, 4.0, true);
        // Before the start, on a line, between the last point and the start of the step.
        assert_eq!(p.output((0.5, 4.0), 0.9), (2.0, 0.0));
        assert_eq!(p.output((0.5, 4.0), 1.25), (3.0, 0.0));
        assert_eq!(p.output((0.75, 6.0), 1.625), (5.0, 0.0));
        // Longer than the delay: a share of the unknown input.
        assert_eq!(p.output((0.5, 4.0), 2.5), (2.0, 0.5));
    }

    #[test]
    fn a_kink_shows_after_very_short_steps() {
        let mut p = Past::new(1.0);
        p.push(0.0, 0.0, false);
        p.push(0.5, 0.0, true);
        p.push(0.5 + 1e-8, 1e-8, false);
        assert_eq!(p.limits(0.6).0, HUGE);
        p.push(0.5 + 1e-5, 1e-5, false);
        assert_eq!(p.limits(0.6).0, 1.5);
        // A bend long after the event is not a kink.
        let mut p = Past::new(1.0);
        p.push(0.5, 0.0, true);
        p.push(0.6, 0.0, false);
        p.push(0.7, 1.0, false);
        assert_eq!(p.limits(0.7).0, HUGE);
    }

    #[test]
    fn limits_and_forgotten_points() {
        let mut p = Past::new(1.0);
        for k in 0..8_u32 {
            // Two events, the input bends only at the second.
            let v = f64::from(k.max(5));
            p.push(f64::from(k) * 0.25, v, k == 3 || k == 5);
        }
        // 1.75 s: only the points from 0.75 s on are needed.
        assert_eq!(p.points.front(), Some(&(0.75, 5.0)));
        assert_eq!(p.kinks, [1.25]);
        assert_eq!(p.limits(1.75), (2.25, 2.5));
        assert_eq!(p.limits(2.25), (HUGE, HUGE));
        assert_eq!(p.heap_bytes(), 5 * 16 + 8);
    }
}
