// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Co-simulation hooks of [`Transient`] (LoHuWiKa#057): run past a time without a breakpoint
//! there, and set the schedule of a pin, load or analog driver.
//!
//! Codes `E0355` to `E0357`; texts in `docs/api/transient.md`.

use super::{check_number, check_stop, not_started, step_failed, Transient};
use crate::error::{invalid, Result};
use crate::sim::circuit::analog::AnalogSegment;
use crate::sim::circuit::drive::{ps_to_s, DriveSegment};
use crate::sim::circuit::load::LoadSegment;

impl Transient<'_> {
    /// Run on until the time reaches at least `t` (seconds, at most `Settings::stop`).
    /// Unlike [`advance_to`](Self::advance_to), `t` is no breakpoint: the steps are the
    /// same as in one run without pieces, and the last step may end after `t`. Returns the
    /// time reached, which becomes the current time. `t` at or before the current time
    /// does nothing.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "out", 1000.0).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let settings = Settings { stop: 2e-3, max_step: 1e-5, ..Settings::default() };
    /// let whole = c.run(&settings).unwrap();
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// for k in 1..=6 {
    ///     let reached = t.advance_past(k as f64 * 0.3e-3 - 0.0123e-3).unwrap();
    ///     assert!(reached >= k as f64 * 0.3e-3 - 0.0123e-3 - 1e-14);
    /// }
    /// t.advance_past(2e-3).unwrap();
    /// assert_eq!(t.result().unwrap().samples, whole.samples);
    /// ```
    ///
    /// # Errors
    /// - `E0352: advance_past called before start`
    /// - `E0353: advance_past: simulation failed at t=<t>: <engine message>` as for
    ///   [`advance_to`](Self::advance_to)
    /// - `E0354: advance_past: time <t> is after stop time <stop>`;
    ///   `E0354: advance_past: time must be a number, got NaN`
    pub fn advance_past(&mut self, t: f64) -> Result<f64> {
        let Some(run) = self.run.as_mut() else {
            return not_started("advance_past");
        };
        check_number("advance_past", t)?;
        check_stop("advance_past", t, run.settings().stop)?;
        if t <= self.now {
            return Ok(self.now);
        }
        let outcome = run.advance(t);
        run.finish();
        match outcome {
            Ok(()) => {
                self.now = run.time().max(self.now);
                Ok(self.now)
            }
            Err(e) => Err(step_failed("advance_past", run.time(), &e)),
        }
    }

    /// Add `segment` to the schedule of pin driver `driver`
    /// ([`Circuit::pin_driver`](crate::sim::circuit::Circuit::pin_driver)). It replaces the
    /// segments that start at or after its start. The level changes just after each
    /// boundary; the boundaries are breakpoints. Restored by [`restore`](Self::restore).
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, DriveSegment, PinDrive, Settings, Transient};
    /// let mut c = Circuit::new();
    /// let pin = c.pin_driver("p", PinDrive { low: 0.0, high: 5.0, ohms: 10.0, edge: 0.0 }, false).unwrap();
    /// c.capacitor("p", "0", 1e-9).unwrap();
    /// let settings = Settings { stop: 1e-6, max_step: 1e-8, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// t.drive(pin, DriveSegment::level(100_000, true)).unwrap(); // high after 100 ns
    /// t.advance_to(1e-6).unwrap();
    /// let r = t.result().unwrap();
    /// // Last sample up to the edge: still low.
    /// let before = r.samples.iter().filter(|s| s.time <= 1e-7 + 1e-15).last().unwrap();
    /// assert!((before.time - 1e-7).abs() < 1e-15);
    /// assert!(before.volts[1].abs() < 1e-9);
    /// assert!((r.samples.last().unwrap().volts[1] - 5.0).abs() < 1e-3);
    /// ```
    ///
    /// # Errors
    /// - `E0352: drive called before start`
    /// - `E0355: drive: unknown pin driver <k>, the circuit has <n>`
    /// - `E0356: drive: start <t> is before current time <t0>`
    /// - `E0357: drive: <problem>` (see [`DriveSegment::problem`])
    pub fn drive(&mut self, driver: usize, segment: DriveSegment) -> Result<()> {
        let Some(run) = self.run.as_mut() else {
            return not_started("drive");
        };
        let count = run.circuit().pin_drivers();
        if driver >= count || run.is_load(driver) || run.analog(driver).is_some() {
            return invalid(format!(
                "E0355: drive: unknown pin driver {driver}, the circuit has {count}"
            ));
        }
        check_segment("drive", segment.start_ps, self.now, segment.problem())?;
        run.drive(driver, segment, self.now);
        Ok(())
    }

    /// Add `segment` to the schedule of load driver `driver`
    /// ([`Circuit::load_driver`](crate::sim::circuit::Circuit::load_driver), example
    /// there). It replaces the segments that start at or after its start. Restored by
    /// [`restore`](Self::restore).
    ///
    /// # Errors
    /// As [`drive`](Self::drive), with `load` and `load driver` in the text; E0357 for
    /// [`LoadSegment::problem`].
    pub fn load(&mut self, driver: usize, segment: LoadSegment) -> Result<()> {
        let Some(run) = self.run.as_mut() else {
            return not_started("load");
        };
        let count = run.circuit().pin_drivers();
        if driver >= count || !run.is_load(driver) {
            return invalid(format!(
                "E0355: load: unknown load driver {driver}, the circuit has {count} drivers"
            ));
        }
        check_segment("load", segment.start_ps, self.now, segment.problem())?;
        run.load(driver, segment, self.now);
        Ok(())
    }

    /// Add `segment` to the schedule of analog driver `driver`
    /// ([`Circuit::analog_driver`](crate::sim::circuit::Circuit::analog_driver), example
    /// there). It replaces the segments that start at or after its start; a change goes on
    /// from the output at its start. Restored by [`restore`](Self::restore).
    ///
    /// # Errors
    /// As [`drive`](Self::drive), with `analog` and `analog driver` in the text; E0357 for
    /// `voltage must be finite` and `voltage divided by the resistance must be finite`.
    pub fn analog(&mut self, driver: usize, segment: AnalogSegment) -> Result<()> {
        let Some(run) = self.run.as_mut() else {
            return not_started("analog");
        };
        let count = run.circuit().pin_drivers();
        let Some(schedule) = run.analog(driver) else {
            return invalid(format!(
                "E0355: analog: unknown analog driver {driver}, the circuit has {count} drivers"
            ));
        };
        let problem = schedule.problem(&segment);
        check_segment("analog", segment.start_ps, self.now, problem)?;
        schedule.push(segment, self.now);
        Ok(())
    }
}

/// E0356 and E0357 for a segment that starts at `start_ps`.
fn check_segment(
    method: &str,
    start_ps: u64,
    now: f64,
    problem: Option<&'static str>,
) -> Result<()> {
    let start = ps_to_s(start_ps);
    if start < now {
        return invalid(format!(
            "E0356: {method}: start {start} is before current time {now}"
        ));
    }
    match problem {
        Some(p) => invalid(format!("E0357: {method}: {p}")),
        None => Ok(()),
    }
}
