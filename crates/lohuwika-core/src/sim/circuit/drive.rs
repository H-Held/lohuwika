// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pin drivers (LoHuWiKa#057): a logic output with two voltage levels and an output
//! resistance, whose level follows a schedule that grows while the run goes on.
//!
//! A driver is the Norton form of an ideal source with series resistance: a resistor
//! `ohms` from the net to ground and a current source `level / ohms` into the net. The net
//! sees the same voltage as behind the ideal source and the resistor, and no extra node
//! appears in the result.
//!
//! Times of a schedule are whole picoseconds, as on the co-simulation protocol, and turn
//! into seconds as `ps as f64 / 1e12`. The level is left-continuous: at a boundary time it
//! still has the old value and changes just after it. With [`PinDrive::edge`] > 0 the
//! change is a linear ramp of that length from the boundary on (shortened to the time to
//! the next boundary), as a PULSE rise; an ideal step (`edge` 0) into a diode can leave
//! Newton without a solution at any step size, a ramp cannot (057). Boundaries and ramp
//! ends are breakpoints of the run.

use super::analog::AnalogSchedule;
use super::load::{LoadSchedule, LoadSegment};

/// Levels and output resistance of a [`Circuit::pin_driver`](super::Circuit::pin_driver).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PinDrive {
    /// Voltage of level 0 in volts.
    pub low: f64,
    /// Voltage of level 1 in volts.
    pub high: f64,
    /// Output resistance in ohms (positive, finite).
    pub ohms: f64,
    /// Length of a level change in seconds (finite, at least 0; 0: ideal step).
    pub edge: f64,
}

/// One part of a driver schedule, from `start_ps` on until the next segment.
///
/// `items` are `(level, duration_ps)` pairs, played from `start_ps`; with `repeat` they
/// repeat forever, else the level is `idle` after the last item. Empty `items`: `idle`
/// from `start_ps` on (one edge).
///
/// ```
/// use lohuwika_core::sim::circuit::DriveSegment;
/// // PWM: 1 kHz, 25 % high, from 1 ms.
/// let pwm = DriveSegment::pattern(1_000_000_000, vec![(true, 250_000_000), (false, 750_000_000)], true, false);
/// assert_eq!(pwm.level_at(1.1e-3), Some(true));
/// assert_eq!(pwm.level_at(1.5e-3), Some(false));
/// assert_eq!(pwm.level_at(2.1e-3), Some(true));
/// // Left-continuous: at the start the segment does not rule yet.
/// assert_eq!(pwm.level_at(1e-3), None);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriveSegment {
    /// Start in ps.
    pub start_ps: u64,
    /// `(level, duration in ps)` in order.
    pub items: Vec<(bool, u64)>,
    /// Repeat `items` forever.
    pub repeat: bool,
    /// Level after the last item (not used with `repeat`).
    pub idle: bool,
}

/// Seconds of a time in ps.
#[must_use]
pub fn ps_to_s(ps: u64) -> f64 {
    ps as f64 / 1e12
}

impl DriveSegment {
    /// One edge: level `high` from `start_ps` on.
    #[must_use]
    pub fn level(start_ps: u64, high: bool) -> Self {
        Self {
            start_ps,
            items: Vec::new(),
            repeat: false,
            idle: high,
        }
    }

    /// A pattern of `(level, duration_ps)` items (see [`DriveSegment`]).
    #[must_use]
    pub fn pattern(start_ps: u64, items: Vec<(bool, u64)>, repeat: bool, idle: bool) -> Self {
        Self {
            start_ps,
            items,
            repeat,
            idle,
        }
    }

    /// `Some(reason)` when the segment cannot be played: an item of 0 ps, a repeat without
    /// items, or a time beyond `u64` ps.
    #[must_use]
    pub fn problem(&self) -> Option<&'static str> {
        if self.items.iter().any(|&(_, d)| d == 0) {
            return Some("item duration must be at least 1 ps");
        }
        if self.repeat && self.items.is_empty() {
            return Some("repeat needs at least one item");
        }
        let total = self
            .items
            .iter()
            .try_fold(self.start_ps, |acc, &(_, d)| acc.checked_add(d));
        if total.is_none() {
            return Some("end of the items is beyond the time range");
        }
        None
    }

    /// Length of one pass over the items in ps.
    fn period(&self) -> u64 {
        self.items.iter().map(|&(_, d)| d).sum()
    }

    /// Same levels with fewer items: neighbours of equal level merged; a repeat of one
    /// level becomes that level from the start.
    fn normalized(mut self) -> Self {
        let mut merged: Vec<(bool, u64)> = Vec::with_capacity(self.items.len());
        for &(level, d) in &self.items {
            match merged.last_mut() {
                Some(last) if last.0 == level => last.1 += d,
                _ => merged.push((level, d)),
            }
        }
        if self.repeat && merged.len() == 1 {
            return Self::level(self.start_ps, merged[0].0);
        }
        if !self.repeat {
            while merged.last().is_some_and(|&(l, _)| l == self.idle) {
                merged.pop();
            }
        }
        self.items = merged;
        self
    }

    /// Level at time `t` (seconds), `None` for `t` at or before the start.
    #[must_use]
    pub fn level_at(&self, t: f64) -> Option<bool> {
        if t <= ps_to_s(self.start_ps) {
            return None;
        }
        if self.items.is_empty() {
            return Some(self.idle);
        }
        let period = self.period();
        let mut base = self.start_ps;
        if self.repeat {
            base = self.start_ps + period * self.pass_before(t, period);
        } else if t > ps_to_s(self.start_ps + period) {
            return Some(self.idle);
        }
        let mut end = base;
        for &(level, d) in &self.items {
            end += d;
            if t <= ps_to_s(end) {
                return Some(level);
            }
        }
        Some(self.idle)
    }

    /// Number `k` of the pass with `start + k * period < t <= start + (k + 1) * period`.
    fn pass_before(&self, t: f64, period: u64) -> u64 {
        let estimate = ((t - ps_to_s(self.start_ps)) / ps_to_s(period)).floor();
        let mut k = if estimate > 0.0 {
            (estimate as u64).min(u64::MAX / period.max(1) / 2)
        } else {
            0
        };
        while k > 0 && t <= ps_to_s(self.start_ps + period * k) {
            k -= 1;
        }
        while t > ps_to_s(self.start_ps + period * (k + 1)) {
            k += 1;
        }
        k
    }

    /// First boundary (start or item end) in seconds after `after`, if any.
    fn next_boundary(&self, after: f64) -> Option<f64> {
        let start = ps_to_s(self.start_ps);
        if start > after {
            return Some(start);
        }
        if self.items.is_empty() {
            return None;
        }
        let period = self.period();
        let mut base = self.start_ps;
        if self.repeat {
            base = self.start_ps + period * self.pass_before(after, period);
        }
        // Two passes cover a boundary that lies in the next pass.
        let passes = if self.repeat { 2 } else { 1 };
        let mut end = base;
        for _ in 0..passes {
            for &(_, d) in &self.items {
                end += d;
                let b = ps_to_s(end);
                if b > after {
                    return Some(b);
                }
            }
        }
        None
    }
}

/// Schedule of one driver: start level and segments with non-decreasing starts.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Schedule {
    initial: bool,
    segments: Vec<DriveSegment>,
    /// Set for a load driver: its schedule, instead of the levels.
    pub(super) load: Option<LoadSchedule>,
    /// Set for an analog driver: its schedule, instead of the levels.
    pub(super) analog: Option<AnalogSchedule>,
}

impl Schedule {
    pub(crate) fn new(initial: bool) -> Self {
        Self {
            initial,
            segments: Vec::new(),
            load: None,
            analog: None,
        }
    }

    /// Schedule at the start of a run.
    pub(crate) fn of(d: &Driver) -> Self {
        let load = d.load.clone().map(|first| LoadSchedule::new(first, d.edge));
        Self {
            load,
            analog: d.analog.map(|ohms| AnalogSchedule::new(ohms, d.edge)),
            ..Self::new(d.high_at_start)
        }
    }

    /// Level at `t` (seconds), left-continuous.
    pub(crate) fn level(&self, t: f64) -> bool {
        let idx = self.segments.partition_point(|s| ps_to_s(s.start_ps) < t);
        // A segment rules on (start, next start].
        match idx.checked_sub(1) {
            Some(i) => self.segments[i].level_at(t).unwrap_or(self.initial),
            None => self.initial,
        }
    }

    /// Next boundary after `after` (seconds), infinity if none.
    pub(crate) fn next_event(&self, after: f64) -> f64 {
        // The segment ruling at `after` and the starts of the later ones.
        let idx = self
            .segments
            .partition_point(|s| ps_to_s(s.start_ps) <= after);
        let mut best = f64::INFINITY;
        if let Some(i) = idx.checked_sub(1) {
            let ruling = &self.segments[i];
            if let Some(b) = ruling.next_boundary(after) {
                best = b;
            }
            if let Some(next) = self.segments.get(i + 1) {
                best = best.min(ps_to_s(next.start_ps));
            }
        } else if let Some(first) = self.segments.first() {
            best = ps_to_s(first.start_ps);
        }
        best
    }

    /// Add `seg` (already checked): it replaces every segment that starts at or after its
    /// start. Segments that ended before `now` (seconds) are dropped.
    pub(crate) fn push(&mut self, seg: DriveSegment, now: f64) {
        let seg = seg.normalized();
        let keep = self.segments.partition_point(|s| s.start_ps < seg.start_ps);
        self.segments.truncate(keep);
        // The segment ruling at `now` is the last one starting before it.
        let ruling = self.segments.partition_point(|s| ps_to_s(s.start_ps) < now);
        if ruling >= 2 {
            let dead = ruling - 1;
            self.initial = self.segments[dead - 1]
                .level_at(ps_to_s(self.segments[dead].start_ps))
                .unwrap_or(self.initial);
            self.segments.drain(..dead);
        }
        self.segments.push(seg);
    }

    /// Bytes on the heap (snapshot size).
    pub(crate) fn heap_bytes(&self) -> usize {
        std::mem::size_of_val(self.segments.as_slice())
            + self
                .segments
                .iter()
                .map(|s| std::mem::size_of_val(s.items.as_slice()))
                .sum::<usize>()
            + self.load.as_ref().map_or(0, LoadSchedule::heap_bytes)
            + self.analog.as_ref().map_or(0, AnalogSchedule::heap_bytes)
    }
}

/// One driver of a circuit: levels of a pin in amperes, start level and edge length.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Driver {
    pub amps_low: f64,
    pub amps_high: f64,
    pub high_at_start: bool,
    pub edge: f64,
    /// Load driver: current from the start on.
    pub load: Option<LoadSegment>,
    /// Analog driver: output resistance in ohms.
    pub analog: Option<f64>,
}

/// Most boundaries looked at to find the ramp at a time; more inside one edge length
/// (pattern items much shorter than the edge) and the level counts as a step.
const RAMP_SEARCH: usize = 64;

impl Driver {
    fn level_amps(&self, high: bool) -> f64 {
        if high {
            self.amps_high
        } else {
            self.amps_low
        }
    }

    /// The ramp running at `t`: `(boundary, length)` with `boundary < t <= boundary +
    /// length`, if any.
    fn ramp_at(&self, s: &Schedule, t: f64) -> Option<(f64, f64)> {
        if self.edge <= 0.0 {
            return None;
        }
        let mut b = s.next_event(t - self.edge);
        if b >= t {
            return None;
        }
        let mut next = s.next_event(b);
        let mut k = 0;
        while next < t {
            k += 1;
            if k > RAMP_SEARCH {
                return None;
            }
            b = next;
            next = s.next_event(b);
        }
        let len = self.edge.min(next - b);
        (t <= b + len && len > 0.0).then_some((b, len))
    }

    /// Current into the net (load driver: through the source) at `t` with schedule `s`.
    pub(crate) fn amps(&self, s: &Schedule, t: f64) -> f64 {
        if let Some(load) = &s.load {
            return load.amps(t);
        }
        if let Some(analog) = &s.analog {
            return analog.amps(t);
        }
        let to = self.level_amps(s.level(t));
        match self.ramp_at(s, t) {
            Some((b, len)) => {
                let from = self.level_amps(s.level(b));
                from + (to - from) * ((t - b) / len)
            }
            None => to,
        }
    }

    /// Next breakpoint after `after`: a boundary or the end of the ramp running then.
    pub(crate) fn next_break(&self, s: &Schedule, after: f64) -> f64 {
        if let Some(load) = &s.load {
            return load.next_break(after);
        }
        if let Some(analog) = &s.analog {
            return analog.next_break(after);
        }
        let next = s.next_event(after);
        match self.ramp_at(s, after) {
            Some((b, len)) if b + len > after => next.min(b + len),
            _ => next,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pwm(start: u64) -> DriveSegment {
        DriveSegment::pattern(start, vec![(true, 250), (false, 750)], true, false)
    }

    #[test]
    fn pattern_levels_and_boundaries() {
        let s = pwm(1000);
        assert_eq!(s.level_at(ps_to_s(1000)), None);
        assert_eq!(s.level_at(ps_to_s(1001)), Some(true));
        assert_eq!(s.level_at(ps_to_s(1250)), Some(true));
        assert_eq!(s.level_at(ps_to_s(1251)), Some(false));
        assert_eq!(s.level_at(ps_to_s(2000)), Some(false));
        assert_eq!(s.level_at(ps_to_s(2001)), Some(true));
        assert_eq!(s.level_at(ps_to_s(1_000_000_250)), Some(true));
        assert_eq!(s.next_boundary(ps_to_s(1000)), Some(ps_to_s(1250)));
        assert_eq!(s.next_boundary(ps_to_s(1250)), Some(ps_to_s(2000)));
        assert_eq!(s.next_boundary(ps_to_s(2000)), Some(ps_to_s(2250)));
    }

    #[test]
    fn pulses_end_in_idle() {
        let s = DriveSegment::pattern(0, vec![(true, 10), (false, 20)], false, true);
        assert_eq!(s.level_at(ps_to_s(5)), Some(true));
        assert_eq!(s.level_at(ps_to_s(25)), Some(false));
        assert_eq!(s.level_at(ps_to_s(31)), Some(true));
        assert_eq!(s.next_boundary(ps_to_s(30)), None);
    }

    #[test]
    fn schedule_replaces_later_segments_and_prunes_old_ones() {
        let mut s = Schedule::new(false);
        s.push(DriveSegment::level(100, true), 0.0);
        s.push(pwm(1000), 0.0);
        s.push(DriveSegment::level(500, false), 0.0);
        assert_eq!(
            s.segments.len(),
            2,
            "pwm at 1000 replaced by the edge at 500"
        );
        assert!(s.level(ps_to_s(400)));
        assert!(!s.level(ps_to_s(501)));
        s.push(DriveSegment::level(900, true), ps_to_s(800));
        s.push(DriveSegment::level(950, false), ps_to_s(940));
        // Only the segment ruling at 940 ps and the new one stay.
        assert_eq!(s.segments.len(), 2);
        assert!(s.level(ps_to_s(940)));
        assert!(!s.level(ps_to_s(951)));
        assert_eq!(s.next_event(ps_to_s(940)), ps_to_s(950));
    }

    #[test]
    fn problems_are_found() {
        assert_eq!(DriveSegment::level(5, true).problem(), None);
        assert_eq!(
            DriveSegment::pattern(0, vec![(true, 0)], false, false).problem(),
            Some("item duration must be at least 1 ps")
        );
        assert_eq!(
            DriveSegment::pattern(0, vec![], true, false).problem(),
            Some("repeat needs at least one item")
        );
        assert_eq!(
            DriveSegment::pattern(u64::MAX, vec![(true, 1)], false, false).problem(),
            Some("end of the items is beyond the time range")
        );
    }
}
