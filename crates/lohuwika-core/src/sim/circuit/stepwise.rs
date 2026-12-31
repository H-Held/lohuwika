// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Transient in pieces (LoHuWiKa#029): [`Transient`] runs a circuit to chosen times,
//! [`Snapshot`] saves its full state, [`Transient::restore`] goes back to it.
//!
//! Same time loop as [`Circuit::run`], which is one [`Transient`] driven to
//! `Settings::stop` in one piece. A piece end before `stop` is a breakpoint: the run lands
//! on it and restarts with a short first-order step, as on a [`Circuit::breakpoint`]. So
//! pieces give the same samples, bit for bit, as one run of the circuit with breakpoints at
//! the piece ends.
//!
//! Errors carry a stable code at the start of the message (`E0350` to `E0354`, texts in
//! `docs/api/transient.md`).
//!
//! ```
//! use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};
//! // RC low-pass, tau = 1 ms, driven by a 1 V step.
//! let mut c = Circuit::new();
//! c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
//! c.resistor("in", "out", 1000.0).unwrap();
//! c.capacitor("out", "0", 1e-6).unwrap();
//! let settings = Settings { stop: 2e-3, max_step: 1e-5, ..Settings::default() };
//! let mut t = Transient::new();
//! t.start(&c, &settings).unwrap();
//! t.advance_to(0.4e-3).unwrap();
//! let saved = t.snapshot().unwrap();
//! t.advance_to(1e-3).unwrap();
//! let first = t.result().unwrap().samples.clone();
//! let v = first.last().unwrap().volts[2];
//! assert!((v - (1.0 - (-1.0_f64).exp())).abs() < 1e-3);
//! // Back to 0.4 ms and the same piece again: the same samples, bit for bit.
//! t.restore(&saved).unwrap();
//! t.advance_to(1e-3).unwrap();
//! assert_eq!(t.result().unwrap().samples, first);
//! ```

mod pins;

use super::transient::{Run, RunState};
use super::{Circuit, Settings, SimResult};
use crate::comm::{Limit, LinkViolation};
use crate::error::{invalid, Error, Result};

/// A transient run in pieces: [`start`](Self::start), then [`advance_to`](Self::advance_to)
/// as often as needed, [`result`](Self::result) at any time. Holds the solver state, the
/// linear solver, the step size and the result so far.
///
/// Every method except [`new`](Self::new) and [`start`](Self::start) fails with `E0352`
/// before the first successful `start`.
pub struct Transient<'a> {
    pub(super) run: Option<Run<'a>>,
    /// Time reached: 0 after `start`, then the last `advance_to` target.
    now: f64,
    /// Time of the last accepted step when the last `advance_to` failed, else 0.
    failed: f64,
}

/// Full state of a [`Transient`] at one time: node voltages, branch currents, device
/// charges and history, switch and gate-driver states with their scheduled events, step
/// size, predictor history, step count, piece ends, result counters and the linear solver
/// with its factors.
///
/// Independent of the [`Transient`] once taken; cloneable; [`restore`](Transient::restore)
/// does not consume it. Samples are not copied: restore cuts the sample list back to the
/// count at snapshot time.
#[derive(Clone, Debug)]
pub struct Snapshot {
    /// [`Circuit`] id and sizes of the run it was taken from.
    circuit: u64,
    unknowns: usize,
    devices: usize,
    junctions: usize,
    now: f64,
    /// Time of the last accepted step when the last `advance_to` failed, else 0.
    failed: f64,
    run: RunState,
}

impl Snapshot {
    /// It was taken from a run of `c`, and no device was added since.
    fn fits(&self, c: &Circuit) -> bool {
        self.circuit == c.id
            && self.devices == c.devices.len()
            && self.junctions == c.junctions.len()
    }

    /// Time of the snapshot: the time the [`Transient`] had reached
    /// ([`Transient::time`]).
    #[must_use]
    pub fn time(&self) -> f64 {
        self.now
    }

    /// Memory held by the snapshot in bytes: the struct and its heap data (vector lengths).
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "out", 1000.0).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let settings = Settings { stop: 1e-3, max_step: 1e-5, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// let s = t.snapshot().unwrap();
    /// assert!(s.size_bytes() > std::mem::size_of_val(&s));
    /// assert_eq!(s.clone().size_bytes(), s.size_bytes());
    /// ```
    #[must_use]
    pub fn size_bytes(&self) -> usize {
        std::mem::size_of::<Self>() + self.run.heap_bytes()
    }

    /// Time of the last accepted solver point. Equals [`time`](Self::time) up to the
    /// landing tolerance of the time loop, or lies one re-solve step (`1e-9` of the maximum
    /// step) after it when a switch changed on the last step.
    #[must_use]
    pub fn solver_time(&self) -> f64 {
        self.run.time()
    }
}

impl Default for Transient<'_> {
    fn default() -> Self {
        Self::new()
    }
}

/// `E0352`: `what` used before [`Transient::start`].
pub(super) fn not_started<T>(what: &str) -> Result<T> {
    invalid(format!("E0352: {what} called before start"))
}

/// `E0354`: target `t` of `what` is no number.
fn check_number(what: &str, t: f64) -> Result<()> {
    if t.is_nan() {
        return invalid(format!("E0354: {what}: time must be a number, got NaN"));
    }
    Ok(())
}

/// `E0354`: target `t` of `what` is after `Settings::stop`.
fn check_stop(what: &str, t: f64, stop: f64) -> Result<()> {
    if t > stop {
        return invalid(format!("E0354: {what}: time {t} is after stop time {stop}"));
    }
    Ok(())
}

/// `E0353`: a step of `what` failed after the accepted time `t`; same variant as `e`.
fn step_failed(what: &str, t: f64, e: &Error) -> Error {
    let text = format!("E0353: {what}: simulation failed at t={t}: {}", e.message());
    match e {
        Error::InvalidArgument(_) => Error::InvalidArgument(text),
        Error::Solver(_) => Error::Solver(text),
    }
}

impl<'a> Transient<'a> {
    /// A transient that is not started yet.
    #[must_use]
    pub fn new() -> Self {
        Self {
            run: None,
            now: 0.0,
            failed: 0.0,
        }
    }

    /// Start the run of `circuit` with `settings` at t = 0: validate, find the operating
    /// point if asked, record the first sample. A started transient starts again from
    /// t = 0; its old state is dropped.
    ///
    /// # Errors
    /// As [`Circuit::run`] before its first step (invalid settings, empty circuit, singular
    /// operating point matrix). On error the transient is not started.
    pub fn start(&mut self, circuit: &'a Circuit, settings: &'a Settings) -> Result<()> {
        self.run = None;
        self.now = 0.0;
        self.failed = 0.0;
        self.run = Some(Run::start(circuit, settings)?);
        Ok(())
    }

    /// Whether [`start`](Self::start) succeeded.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.run.is_some()
    }

    /// Time reached: 0 after [`start`](Self::start), then the last
    /// [`advance_to`](Self::advance_to) target. `None` before start.
    #[must_use]
    pub fn time(&self) -> Option<f64> {
        self.run.as_ref().map(|_| self.now)
    }

    /// Run on to time `t` (seconds, at most `Settings::stop`). `t` equal to the current
    /// time does nothing and records no sample. A `t` before `stop` becomes a breakpoint.
    ///
    /// # Errors
    /// - `E0350: advance_to: time <t> is before current time <t0>`; after an E0353 `<t0>` is the time of
    ///   the last accepted step
    /// - `E0352: advance_to called before start`
    /// - `E0353: advance_to: simulation failed at t=<t>: <engine message>` with `<t>` the
    ///   last accepted point; the engine message is the error of [`Circuit::run`], same
    ///   [`Error`] variant. The state stays at the last accepted step: samples up to it are
    ///   kept, [`restore`](Self::restore) works.
    /// - `E0354: advance_to: time <t> is after stop time <stop>`;
    ///   `E0354: advance_to: time must be a number, got NaN`
    pub fn advance_to(&mut self, t: f64) -> Result<()> {
        self.advance_while(t, &mut |_| true).map(|_| ())
    }

    /// [`advance_to`](Self::advance_to) that asks `go_on` after every accepted step, with the time
    /// of the step (LoHuWiKa#074). After a `false` the transient stays at that time and can go on
    /// from there. Returns whether it reached `t`.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let settings = Settings { stop: 1e-3, max_step: 1e-5, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// assert!(!t.advance_while(1e-3, &mut |now| now < 0.5e-3).unwrap());
    /// let now = t.time().unwrap();
    /// assert!(now >= 0.5e-3 && now < 0.52e-3);
    /// assert!(t.advance_while(1e-3, &mut |_| true).unwrap());
    /// ```
    ///
    /// # Errors
    /// As [`advance_to`](Self::advance_to).
    pub fn advance_while(&mut self, t: f64, go_on: &mut dyn FnMut(f64) -> bool) -> Result<bool> {
        let Some(run) = self.run.as_mut() else {
            return not_started("advance_to");
        };
        check_number("advance_to", t)?;
        // After a failed step the state is later than the last target.
        if t < self.now.max(self.failed) {
            return invalid(format!(
                "E0350: advance_to: time {t} is before current time {}",
                self.now.max(self.failed)
            ));
        }
        let stop = run.settings().stop;
        check_stop("advance_to", t, stop)?;
        if t == self.now {
            return Ok(true);
        }
        if t < stop {
            run.add_stop(t);
        }
        // The time loop ends up to 1e-14 s before its target. Late times have no steps that small.
        let tolerance = (4.0 * f64::EPSILON * t).max(1e-14);
        let outcome = run.advance_while(t - (tolerance - 1e-14), go_on);
        run.finish();
        match outcome {
            // The tolerance of the time loop.
            Ok(()) if run.time() < t - tolerance => {
                run.remove_stop(t);
                self.failed = 0.0;
                self.now = run.time();
                Ok(false)
            }
            Ok(()) => {
                self.failed = 0.0;
                self.now = t;
                Ok(true)
            }
            Err(e) => {
                run.remove_stop(t);
                self.failed = run.time();
                Err(step_failed("advance_to", run.time(), &e))
            }
        }
    }

    /// Save the full state (see [`Snapshot`]).
    ///
    /// # Errors
    /// `E0352: snapshot called before start`.
    pub fn snapshot(&self) -> Result<Snapshot> {
        let Some(run) = self.run.as_ref() else {
            return not_started("snapshot");
        };
        let c = run.circuit();
        Ok(Snapshot {
            circuit: c.id,
            unknowns: run.unknowns(),
            devices: c.devices.len(),
            junctions: c.junctions.len(),
            now: self.now,
            failed: self.failed,
            run: run.capture(),
        })
    }

    /// Go back to the state of `snapshot`. Samples recorded after it are removed; a
    /// transient with fewer samples keeps the ones it has. The same `advance_to` calls then
    /// give the same samples, bit for bit, with the same settings. The step log of
    /// `Settings::steplog` is not rewound.
    ///
    /// # Errors
    /// - `E0351: restore: snapshot belongs to another circuit` (another [`Circuit`] object,
    ///   or the circuit changed since); the state stays unchanged.
    /// - `E0352: restore called before start`.
    pub fn restore(&mut self, snapshot: &Snapshot) -> Result<()> {
        let Some(run) = self.run.as_mut() else {
            return not_started("restore");
        };
        let c = run.circuit();
        if !snapshot.fits(c) || snapshot.unknowns != run.unknowns() {
            return invalid("E0351: restore: snapshot belongs to another circuit");
        }
        run.apply(&snapshot.run);
        self.now = snapshot.now;
        self.failed = snapshot.failed;
        Ok(())
    }

    /// Go on from `snapshot` after [`Circuit::set_value`] or [`Circuit::set_source`] changed
    /// `circuit` (LoHuWiKa#074). Node voltages and inductor currents, and with them the state of
    /// every capacitor and inductor, stay as in the snapshot. `result` is the
    /// [`into_result`](Self::into_result) of the earlier transient; samples after the snapshot are
    /// removed.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// let r = c.devices();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let settings = Settings { stop: 3e-3, max_step: 1e-5, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// t.advance_to(1e-3).unwrap();
    /// let (saved, result) = (t.snapshot().unwrap(), t.into_result().unwrap());
    /// c.set_value(r, 2e3).unwrap();
    /// let mut t = Transient::resume(&c, &settings, &saved, result).unwrap();
    /// t.advance_to(3e-3).unwrap();
    /// // 1 ms with tau = 1 ms, then 2 ms with tau = 2 ms.
    /// let v = t.result().unwrap().samples.last().unwrap().volts[2];
    /// assert!((v - (1.0 - (-2.0_f64).exp())).abs() < 1e-3);
    /// ```
    ///
    /// # Errors
    /// `E0351: resume: snapshot belongs to another circuit`; invalid settings as
    /// [`start`](Self::start).
    pub fn resume(
        circuit: &'a Circuit,
        settings: &'a Settings,
        snapshot: &Snapshot,
        result: SimResult,
    ) -> Result<Self> {
        if !snapshot.fits(circuit) {
            return invalid("E0351: resume: snapshot belongs to another circuit");
        }
        Ok(Self {
            run: Some(Run::resume(circuit, settings, &snapshot.run, result)?),
            now: snapshot.now,
            failed: snapshot.failed,
        })
    }

    /// Compare the rates of both sides of the communication link `link` at the time reached
    /// (LoHuWiKa#041). Outside of `limit`: `false`, and the violation is kept in
    /// [`SimResult::link_violations`]; the run goes on. [`restore`](Self::restore) removes
    /// violations after the snapshot.
    ///
    /// # Errors
    /// - `E0352: check_link called before start`
    /// - `E0803` as [`Limit::check`]; nothing is kept.
    pub fn check_link(&mut self, link: &str, limit: &Limit, f_tx: f64, f_rx: f64) -> Result<bool> {
        let Some(run) = self.run.as_mut() else {
            return not_started("check_link");
        };
        let checked = limit.check(f_tx, f_rx)?;
        if !checked.ok {
            run.add_link_violation(LinkViolation {
                time: self.now,
                link: link.to_owned(),
                limit: limit.clone(),
                measured: checked.measured,
            });
        }
        Ok(checked.ok)
    }

    /// Samples, counters and warnings so far.
    ///
    /// # Errors
    /// `E0352: result called before start`.
    pub fn result(&self) -> Result<&SimResult> {
        match self.run.as_ref() {
            Some(run) => Ok(run.result()),
            None => not_started("result"),
        }
    }

    /// Take the result out.
    ///
    /// # Errors
    /// `E0352: result called before start`.
    pub fn into_result(self) -> Result<SimResult> {
        match self.run {
            Some(run) => Ok(run.into_result()),
            None => not_started("result"),
        }
    }
}
