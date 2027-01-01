// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Port of `firmware/pin_bridge.hpp`: deterministic digital pin events with jitter and
//! Schmitt-trigger inputs. Not a microcontroller emulator.

use crate::error::{invalid, Result};
use std::collections::BTreeMap;

/// A timestamped logic output change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Edge {
    /// Time in seconds.
    pub time: f64,
    /// Pin number.
    pub pin: i32,
    /// New logic level.
    pub high: bool,
}

/// An observed interrupt-relevant Schmitt input transition.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputEdge {
    /// Time in seconds.
    pub time: f64,
    /// Pin number.
    pub pin: i32,
    /// New logic level.
    pub high: bool,
}

/// Electrical properties of a digital output stage.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutputCharacteristics {
    /// Low output voltage in volts.
    pub low_v: f64,
    /// High output voltage in volts.
    pub high_v: f64,
    /// Output resistance in ohms (must be positive).
    pub ohms: f64,
    /// Rise time in seconds.
    pub rise_s: f64,
    /// Fall time in seconds.
    pub fall_s: f64,
}

impl Default for OutputCharacteristics {
    fn default() -> Self {
        Self {
            low_v: 0.0,
            high_v: 3.3,
            ohms: 40.0,
            rise_s: 5e-9,
            fall_s: 5e-9,
        }
    }
}

/// Schmitt-trigger receiver thresholds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InputCharacteristics {
    /// Falling threshold in volts.
    pub low_v: f64,
    /// Rising threshold in volts.
    pub high_v: f64,
}

impl Default for InputCharacteristics {
    fn default() -> Self {
        Self {
            low_v: 0.8,
            high_v: 2.0,
        }
    }
}

/// Deterministic pin event bridge.
///
/// ```
/// use lohuwika_core::firmware::{OutputCharacteristics, PinBridge};
/// let mut p = PinBridge::new();
/// p.configure_output(5, OutputCharacteristics { low_v: 0.0, high_v: 3.3, ohms: 40.0,
///                                               rise_s: 1e-6, fall_s: 1e-6 }).unwrap();
/// p.add_edge(0.0, 5, true).unwrap();
/// p.finalize();
/// assert!(p.logic_at(5, 0.5e-6));
/// ```
#[derive(Debug, Clone)]
pub struct PinBridge {
    events: Vec<Edge>,
    observed: Vec<InputEdge>,
    output: BTreeMap<i32, OutputCharacteristics>,
    input_state: BTreeMap<i32, bool>,
    jitter_s: f64,
    rng: u64,
}

impl Default for PinBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl PinBridge {
    /// Empty bridge without jitter.
    #[must_use]
    pub fn new() -> Self {
        Self {
            events: Vec::new(),
            observed: Vec::new(),
            output: BTreeMap::new(),
            input_state: BTreeMap::new(),
            jitter_s: 0.0,
            rng: 1,
        }
    }

    /// Set the output-stage properties of a pin.
    ///
    /// # Errors
    /// Negative pin, non-positive resistance or negative transition times.
    pub fn configure_output(&mut self, pin: i32, value: OutputCharacteristics) -> Result<()> {
        if pin < 0
            || value.ohms.is_nan()
            || value.ohms <= 0.0
            || value.rise_s < 0.0
            || value.fall_s < 0.0
        {
            return invalid("invalid output characteristics");
        }
        self.output.insert(pin, value);
        Ok(())
    }

    /// Add an output edge. With jitter enabled the time is moved by a bounded deterministic
    /// offset drawn from an xorshift64 generator.
    ///
    /// # Errors
    /// Non-finite or negative time, negative pin.
    pub fn add_edge(&mut self, time: f64, pin: i32, high: bool) -> Result<()> {
        if !time.is_finite() || time < 0.0 || pin < 0 {
            return invalid("invalid pin edge");
        }
        let mut time = time;
        if self.jitter_s > 0.0 {
            self.rng ^= self.rng << 13;
            self.rng ^= self.rng >> 7;
            self.rng ^= self.rng << 17;
            let unit = (self.rng >> 11) as f64 / 9_007_199_254_740_992.0 * 2.0 - 1.0;
            time = (time + unit * self.jitter_s).max(0.0);
        }
        self.events.push(Edge { time, pin, high });
        Ok(())
    }

    /// Sort the events by time (stable). Call before replay.
    pub fn finalize(&mut self) {
        // Same ordering as the C++ `a.time < b.time` (equal times keep their order).
        self.events.sort_by(|a, b| {
            a.time
                .partial_cmp(&b.time)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    /// Logic level of a pin at time `t` (initially low).
    #[must_use]
    pub fn logic_at(&self, pin: i32, t: f64) -> bool {
        let mut logic = false;
        for e in &self.events {
            if e.time > t {
                break;
            }
            if e.pin == pin {
                logic = e.high;
            }
        }
        logic
    }

    /// Nominal driven voltage of a pin at time `t`, including the transition time.
    #[must_use]
    pub fn voltage_at(&self, pin: i32, t: f64) -> f64 {
        let d = self.output.get(&pin).copied().unwrap_or_default();
        // Active transition: start time, start voltage, target voltage, duration.
        let mut tr = (0.0_f64, d.low_v, d.low_v, 0.0_f64);
        for edge in &self.events {
            if edge.time > t {
                break;
            }
            if edge.pin != pin {
                continue;
            }
            let before = level_at(edge.time, tr);
            let target = if edge.high { d.high_v } else { d.low_v };
            let duration = if edge.high { d.rise_s } else { d.fall_s };
            tr = (edge.time, before, target, duration);
        }
        level_at(t, tr)
    }

    /// First input event time strictly after `t`, or infinity.
    #[must_use]
    pub fn next_edge(&self, t: f64) -> f64 {
        self.events
            .iter()
            .find(|e| e.time > t)
            .map_or(f64::INFINITY, |e| e.time)
    }

    /// Sample an analog voltage with Schmitt hysteresis; records transitions.
    ///
    /// # Errors
    /// Thresholds with `low_v >= high_v`, non-finite voltage or time, negative time.
    pub fn sample_input(
        &mut self,
        pin: i32,
        volts: f64,
        threshold: InputCharacteristics,
        time: f64,
    ) -> Result<bool> {
        if threshold.low_v.is_nan()
            || threshold.high_v.is_nan()
            || threshold.low_v >= threshold.high_v
        {
            return invalid("invalid Schmitt thresholds");
        }
        if !volts.is_finite() || !time.is_finite() || time < 0.0 {
            return invalid("invalid sample voltage or time");
        }
        let prior = self.input_state.get(&pin).copied().unwrap_or(false);
        let mut current = prior;
        if volts >= threshold.high_v {
            current = true;
        }
        if volts <= threshold.low_v {
            current = false;
        }
        self.input_state.insert(pin, current);
        if current != prior {
            self.observed.push(InputEdge {
                time,
                pin,
                high: current,
            });
        }
        Ok(current)
    }

    /// Enable bounded deterministic timing variation with a reproducible seed (0 is
    /// replaced by 1).
    ///
    /// # Errors
    /// Negative or non-finite amplitude.
    pub fn jitter(&mut self, amount: f64, seed: u64) -> Result<()> {
        if amount < 0.0 || !amount.is_finite() {
            return invalid("invalid jitter");
        }
        self.jitter_s = amount;
        self.rng = if seed == 0 { 1 } else { seed };
        Ok(())
    }

    /// All scheduled events.
    #[must_use]
    pub fn events(&self) -> &[Edge] {
        &self.events
    }

    /// Observed input transitions.
    #[must_use]
    pub fn input_events(&self) -> &[InputEdge] {
        &self.observed
    }
}

/// Voltage of an output transition `tr = (start time, start voltage, target, duration)` at
/// time `now`; a zero duration jumps to the target.
fn level_at(now: f64, tr: (f64, f64, f64, f64)) -> f64 {
    let (start_time, start_v, target_v, duration) = tr;
    if duration <= 0.0 {
        return target_v;
    }
    let fraction = ((now - start_time) / duration).clamp(0.0, 1.0);
    start_v + (target_v - start_v) * fraction
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_schmitt_input_switches_on_reaching_a_threshold() {
        let mut p = PinBridge::new();
        let th = InputCharacteristics::default();
        for (volts, high) in [(1.999, false), (2.0, true), (0.801, true), (0.8, false)] {
            let got = p.sample_input(1, volts, th, 0.0).expect("sample");
            assert_eq!(got, high, "{volts} V");
        }
        assert_eq!(p.input_events().len(), 2);
    }

    #[test]
    fn jitter_stays_within_its_amplitude_and_not_before_zero() {
        let mut p = PinBridge::new();
        p.jitter(0.25, 0).expect("jitter");
        for _ in 0..200 {
            p.add_edge(10.0, 1, true).expect("edge");
        }
        assert!(p.events().iter().all(|e| (e.time - 10.0).abs() <= 0.25));
        assert!(p.events().iter().any(|e| e.time != 10.0));
        for _ in 0..200 {
            p.add_edge(0.0, 1, true).expect("edge");
        }
        assert!(p.events()[200..]
            .iter()
            .all(|e| (0.0..=0.25).contains(&e.time)));
    }

    #[test]
    fn jitter_with_seed_zero_is_jitter_with_seed_one() {
        let times = |seed| {
            let mut p = PinBridge::new();
            p.jitter(0.25, seed).expect("jitter");
            for _ in 0..10 {
                p.add_edge(10.0, 1, true).expect("edge");
            }
            p.events().iter().map(|e| e.time).collect::<Vec<_>>()
        };
        let zero = times(0);
        assert_eq!(zero, times(1));
        assert!(zero.iter().any(|&t| t != zero[0]), "{zero:?}");
    }

    #[test]
    fn equal_times_keep_their_order_and_a_zero_edge_time_jumps() {
        let mut p = PinBridge::new();
        let sharp = OutputCharacteristics {
            rise_s: 0.0,
            fall_s: 0.0,
            ..OutputCharacteristics::default()
        };
        p.configure_output(1, sharp).expect("output");
        p.add_edge(1.0, 1, false).expect("edge");
        p.add_edge(1.0, 1, true).expect("edge");
        p.finalize();
        assert!(!p.logic_at(1, 0.999));
        assert!(p.logic_at(1, 1.0));
        assert_eq!(p.voltage_at(1, 1.0), 3.3);
    }
}
