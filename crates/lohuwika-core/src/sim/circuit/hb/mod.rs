// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Harmonic balance (LoHuWiKa#083): the periodic steady state as a sum of harmonics, without the
//! time a circuit needs to get there.
//!
//! Every voltage and branch current is `X0 + Re(sum of Xk exp(j k w t))`. Linear parts are exact
//! at each harmonic, also delays. Nonlinear parts are evaluated at samples over one period and
//! transformed back. Newton's method solves for all harmonics together.
//! Method and limits: `docs/api/hb.md`.

mod elements;
mod gmres;
mod newton;
mod sources;
mod stability;

use std::fmt;

use lohuwika_math::complex::Complex;
use lohuwika_math::fft::Plan;

use self::elements::Equations;
use self::newton::{Failure, Solver, MEMORY};
use self::sources::Problem;
use super::device::{Device, Kind};
use super::transient::{bias_point, branch_unknowns};
use super::{Circuit, Settings};
use crate::error::Error;

/// Most harmonics of [`HbSetup::harmonics`].
pub const MAX_HB_HARMONICS: usize = 1000;

/// What [`Circuit::harmonic_balance`] computes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HbSetup {
    /// Frequency of the first harmonic in Hz.
    pub hz: f64,
    /// Number of harmonics, 1 to [`MAX_HB_HARMONICS`].
    pub harmonics: usize,
}

/// How good the harmonics are.
#[derive(Debug, Clone, PartialEq)]
pub enum HbCheck {
    /// The circuit is linear and its sources have no more harmonics: only rounding.
    Exact,
    /// Compared with a second solution with twice as many harmonics.
    Compared {
        /// Largest change of a harmonic, relative to the largest harmonic of its signal.
        change: f64,
        /// The signal with this change.
        change_at: String,
        /// Largest harmonic above the last one, relative in the same way.
        missing: f64,
        /// The signal with this harmonic.
        missing_at: String,
    },
    /// The second solution was not found, or is too large.
    Unknown,
}

/// Whether the circuit stays in the steady state.
#[derive(Debug, Clone, PartialEq)]
pub enum HbStability {
    /// No part could make a disturbance grow.
    Passive,
    /// Compared with a transient of 20 periods that starts in it.
    Checked {
        /// Largest difference of a harmonic, relative to the largest one of its node.
        distance: f64,
        /// The node with this difference.
        at: String,
    },
    /// Not known, with the reason.
    Unknown(String),
}

/// The steady state.
#[derive(Debug, Clone, PartialEq)]
pub struct HbResult {
    /// Frequency of the first harmonic in Hz.
    pub hz: f64,
    /// One row per harmonic from 0: node voltages without ground, then the currents of
    /// [`Circuit::current_names`]. The value of a signal is the real part of the sum of
    /// `row[k] * exp(2 pi j k hz t)`.
    pub rows: Vec<Vec<Complex>>,
    /// How good they are.
    pub check: HbCheck,
    /// Whether it is stable.
    pub stability: HbStability,
    /// Newton steps, with those of the check.
    pub steps: usize,
    /// As [`SimResult::notices`](super::SimResult::notices).
    pub notices: Vec<String>,
}

impl HbResult {
    /// Times in s of [`period`](Self::period): one period from 0, with its end.
    #[must_use]
    pub fn times(&self) -> Vec<f64> {
        let count = newton::samples(self.rows.len() - 1);
        let time = |i: usize| i as f64 / count as f64 / self.hz;
        (0..=count).map(time).collect()
    }

    /// Values of `column` at [`times`](Self::times).
    #[must_use]
    pub fn period(&self, column: usize) -> Vec<f64> {
        let plan = Plan::new(newton::samples(self.rows.len() - 1));
        let mut wave = newton::wave(&plan, self.rows.iter().map(|row| row[column]));
        wave.push(wave[0]);
        wave
    }
}

/// Why there is no steady state.
#[derive(Debug, Clone, PartialEq)]
pub enum HbError {
    /// No operating point to start from, as
    /// [`AcError::NotConverged`](super::AcError::NotConverged).
    NoOperatingPoint {
        /// Largest scaled update of the last Newton iteration.
        residual: f64,
        /// Node name or branch probe name.
        at: String,
    },
    /// Newton's method did not converge.
    NotConverged {
        /// Largest change in the last step, relative to the tolerance.
        residual: f64,
        /// Node name or branch probe name.
        at: String,
    },
    /// The circuit does not stay in the solution: it is not stable, or far too inexact.
    Unstable {
        /// As in [`HbStability::Checked`], above 0.3.
        distance: f64,
        /// The node with this difference.
        at: String,
    },
    /// A source has a frequency that is no harmonic.
    NotHarmonic {
        /// Device index.
        device: usize,
        /// The frequency in Hz.
        hz: f64,
    },
    /// A source has only frequencies above the last harmonic.
    AboveLast {
        /// Device index.
        device: usize,
        /// The frequency in Hz.
        hz: f64,
        /// The number of its harmonic.
        order: usize,
    },
    /// A source does not repeat with the period.
    NotPeriodic {
        /// Device index.
        device: usize,
        /// Why.
        reason: String,
    },
    /// A part has no form for this analysis.
    Unsupported {
        /// Device index, if it is one device.
        device: Option<usize>,
        /// What it is.
        what: String,
    },
    /// No unique solution at this harmonic.
    Singular {
        /// Number of the harmonic; 0: direct current.
        harmonic: usize,
        /// Nodes and branches that are free.
        at: Vec<String>,
    },
    /// The solution needs too much memory.
    TooLarge {
        /// Bytes it needs at least.
        bytes: f64,
        /// Bytes allowed.
        limit: f64,
    },
    /// Any other error, for example invalid settings.
    Other(Error),
}

impl From<Error> for HbError {
    fn from(e: Error) -> Self {
        Self::Other(e)
    }
}

impl fmt::Display for HbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoOperatingPoint { residual, at } => {
                write!(f, "no operating point (residual {residual:.3e} at {at})")
            }
            Self::NotConverged { residual, at } => {
                write!(f, "no convergence (residual {residual:.3e} at {at})")
            }
            Self::Unstable { distance, at } => {
                write!(
                    f,
                    "not stable: a transient from there is {distance:.3e} away at {at}"
                )
            }
            Self::NotHarmonic { device, hz } => {
                write!(f, "device {device}: {hz} Hz is not a harmonic")
            }
            Self::AboveLast { device, hz, order } => {
                write!(
                    f,
                    "device {device}: {hz} Hz is harmonic {order}, above the last one"
                )
            }
            Self::NotPeriodic { device, reason } => {
                write!(f, "device {device} is not periodic: {reason}")
            }
            Self::Unsupported { device, what } => match device {
                Some(device) => write!(f, "device {device} has no form for this analysis: {what}"),
                None => write!(f, "no form for this analysis: {what}"),
            },
            Self::Singular { harmonic, at } => {
                write!(
                    f,
                    "no unique solution at harmonic {harmonic}: {}",
                    at.join(", ")
                )
            }
            Self::TooLarge { bytes, limit } => {
                write!(f, "needs {bytes:.3e} bytes, more than {limit:.3e}")
            }
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for HbError {}

/// Harmonics of a source by its device index.
type Spectra = Vec<(usize, Vec<Complex>)>;

/// The harmonics of all sources; `true`: some have more of them.
fn spectra(c: &Circuit, setup: &HbSetup) -> Result<(Spectra, bool), HbError> {
    let mut all = Vec::new();
    let mut more = false;
    for (device, d) in c.devices.iter().enumerate() {
        match d.kind() {
            Kind::V => {}
            Kind::I if d.shaped => {}
            Kind::I => {
                all.push((device, vec![Complex::new(d.v, 0.0)]));
                continue;
            }
            _ => continue,
        }
        let found = sources::spectrum(&d.wave, setup.hz, setup.harmonics);
        let (values, endless) = found.map_err(|p| match p {
            Problem::NotHarmonic(hz) => HbError::NotHarmonic { device, hz },
            Problem::TooHigh(hz, order) => HbError::AboveLast { device, hz, order },
            Problem::NoRepeat(reason) => HbError::NotPeriodic {
                device,
                reason: reason.to_owned(),
            },
        })?;
        more |= endless;
        all.push((device, values));
    }
    Ok((all, more))
}

/// The sources as the right-hand side of the `n` equations of each harmonic.
fn right_side(
    c: &Circuit,
    spectra: &Spectra,
    branch: &[usize],
    n: usize,
    h: usize,
) -> Vec<Complex> {
    let mut rhs = vec![Complex::ZERO; (h + 1) * n];
    for (device, values) in spectra {
        let d = &c.devices[*device];
        for (rhs, value) in rhs.chunks_exact_mut(n).zip(values) {
            if d.kind() == Kind::V {
                rhs[branch[*device]] += *value;
                continue;
            }
            if d.a > 0 {
                rhs[d.a - 1] -= *value;
            }
            if d.b > 0 {
                rhs[d.b - 1] += *value;
            }
        }
    }
    rhs
}

/// Node voltages and probed currents of the solution `x`, one row per harmonic.
fn rows(
    c: &Circuit,
    equations: &Equations,
    solver: &Solver<'_>,
    x: &[Complex],
    spectra: &Spectra,
    branch: &[usize],
) -> Vec<Vec<Complex>> {
    let nodes = c.names.len() - 1;
    let sums = c.pins.iter().any(|p| !p.terminals.is_empty());
    let other = |(device, d): (usize, &Device)| d.is_probed() && branch[device] == usize::MAX;
    let elements = if sums || c.devices.iter().enumerate().any(other) {
        solver.currents(x)
    } else {
        vec![Vec::new(); equations.elements.len()]
    };
    let harmonics = x.chunks_exact(solver.n).enumerate();
    let row = |(k, x): (usize, &[Complex])| {
        let s = k as f64 * solver.omega;
        // Currents into the terminals of each device.
        let mut into = vec![[Complex::ZERO; 4]; c.devices.len()];
        for f in &equations.flows {
            let amps = Complex::new(f.g, s * f.c) * x[f.column];
            into[f.device][f.from] += amps;
            into[f.device][f.to] -= amps;
        }
        for (e, values) in equations.elements.iter().zip(&elements) {
            if let (Some([from, to]), Some(amps)) = (e.ends, values.get(k)) {
                into[e.device][from] += *amps;
                into[e.device][to] -= *amps;
            }
        }
        for (device, values) in spectra {
            if let (Kind::I, Some(amps)) = (c.devices[*device].kind(), values.get(k)) {
                into[*device][0] += *amps;
                into[*device][1] -= *amps;
            }
        }
        let mut row = x[..nodes].to_vec();
        for (device, d) in c.devices.iter().enumerate() {
            if d.is_probed() {
                row.push(match branch[device] {
                    usize::MAX => into[device][0],
                    own => x[own],
                });
            }
        }
        for pin in &c.pins {
            let mut sum = Complex::ZERO;
            for (device, terminal, _) in &pin.terminals {
                sum += into[*device][*terminal as usize];
            }
            row.push(sum);
        }
        row
    };
    harmonics.map(row).collect()
}

/// `rows` against `fine` with more harmonics; `names` of the columns, the first `nodes` are
/// voltages.
fn compare(
    rows: &[Vec<Complex>],
    fine: &[Vec<Complex>],
    names: &[String],
    nodes: usize,
) -> HbCheck {
    let peak = |i: usize| fine.iter().fold(0.0_f64, |a, row| a.max(row[i].abs()));
    // A signal far below the others is rounding, or of no interest.
    let floor = |range: std::ops::Range<usize>| range.map(peak).fold(0.0_f64, f64::max) * 1e-6;
    let floors = [floor(0..nodes), floor(nodes..names.len())];
    let (mut change, mut missing) = ((0.0_f64, 0), (0.0_f64, 0));
    for i in 0..names.len() {
        let size = peak(i).max(floors[usize::from(i >= nodes)]).max(1e-12);
        for (k, row) in fine.iter().enumerate() {
            match rows.get(k) {
                Some(own) => {
                    let part = (own[i] - row[i]).abs() / size;
                    if part > change.0 {
                        change = (part, i);
                    }
                }
                None => {
                    let part = row[i].abs() / size;
                    if part > missing.0 {
                        missing = (part, i);
                    }
                }
            }
        }
    }
    HbCheck::Compared {
        change: change.0,
        change_at: names[change.1].clone(),
        missing: missing.0,
        missing_at: names[missing.1].clone(),
    }
}

impl Circuit {
    /// Find a stable solution from the operating point `x`, or else from a transient.
    fn settle(
        &self,
        settings: &Settings,
        solver: &mut Solver<'_>,
        x: &mut Vec<Complex>,
    ) -> Result<HbStability, HbError> {
        let failed = |e| match e {
            Failure::Steps(residual, unknown) => HbError::NotConverged {
                residual,
                at: self.unknown_name(unknown),
            },
            Failure::Singular(harmonic, free) => HbError::Singular {
                harmonic,
                at: free.into_iter().map(|u| self.unknown_name(u)).collect(),
            },
        };
        // Only a part that gives energy can make a disturbance grow.
        let gives = |d: &Device| match d.kind() {
            Kind::R | Kind::C | Kind::L => d.v < 0.0,
            Kind::V | Kind::I => false,
            _ => true,
        };
        let active = self.devices.iter().any(gives);
        let period = 1.0 / solver.hz();
        let nodes = self.names.len() - 1;
        let stable = |solver: &Solver<'_>, x: &[Complex]| {
            if !active {
                return Ok(HbStability::Passive);
            }
            let rows: Vec<_> = x.chunks(solver.n).map(|x| x[..nodes].to_vec()).collect();
            match stability::stays(self, settings, solver.first(x), &rows, period) {
                HbStability::Checked { distance, at } if distance > stability::AWAY => {
                    Err(HbError::Unstable { distance, at })
                }
                other => Ok(other),
            }
        };
        let start = x.clone();
        let first = match solver.direct(x).map_err(failed) {
            Ok(()) => match stable(solver, x) {
                Ok(s) => return Ok(s),
                Err(e) => e,
            },
            Err(e) => e,
        };
        x.clone_from(&start);
        match solver.settled(x) {
            None => Err(first),
            Some(Ok(())) => stable(solver, x),
            Some(Err(e)) => Err(match first {
                HbError::NotConverged { .. } => failed(e),
                // Says more than a last step.
                other => other,
            }),
        }
    }

    /// The periodic steady state by harmonic balance. It starts from the operating point; the
    /// sources must repeat with the period `1 / hz`. Delays of sources count, their start does
    /// not: the result is the state long after it.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, HbSetup, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// let sine = Waveform { sine: true, high: 1.0, freq: 1e3, ..Waveform::default() };
    /// c.voltage("in", "0", sine, "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6 / (2.0 * std::f64::consts::PI)).unwrap();
    /// let setup = HbSetup { hz: 1e3, harmonics: 5 };
    /// let steady = c.harmonic_balance(&Settings::default(), &setup).unwrap();
    /// // The corner of the low-pass, 45 degrees behind the sine.
    /// let out = steady.rows[1][1];
    /// assert!((out.abs() - 0.5_f64.sqrt()).abs() < 1e-12);
    /// assert!((out.degrees() + 135.0).abs() < 1e-9);
    /// assert!(steady.rows[2][1].abs() < 1e-12);
    /// ```
    ///
    /// # Errors
    /// See [`HbError`].
    pub fn harmonic_balance(
        &self,
        settings: &Settings,
        setup: &HbSetup,
    ) -> Result<HbResult, HbError> {
        let HbSetup { hz, harmonics: h } = *setup;
        if !(hz > 0.0 && hz.is_finite()) {
            return Err(
                Error::InvalidArgument(format!("harmonic balance: frequency {hz} Hz")).into(),
            );
        }
        if !(1..=MAX_HB_HARMONICS).contains(&h) {
            let text = format!("harmonic balance: harmonics must be 1 to {MAX_HB_HARMONICS}");
            return Err(Error::InvalidArgument(text).into());
        }
        let branch = branch_unknowns(self);
        let equations = Equations::new(self, &branch)?;
        let (sources, more) = spectra(self, setup)?;
        let branches = branch.iter().filter(|b| **b != usize::MAX).count();
        let nodes = self.names.len() - 1;
        let n = nodes + branches;
        let bytes = Solver::bytes(&equations, n, h);
        if bytes > MEMORY {
            return Err(HbError::TooLarge {
                bytes,
                limit: MEMORY,
            });
        }
        let bias = bias_point(self, settings)?.map_err(|(residual, unknown)| {
            HbError::NoOperatingPoint {
                residual,
                at: self.unknown_name(unknown),
            }
        })?;
        let rhs = right_side(self, &sources, &branch, n, h);
        let mut solver = Solver::new(self, &equations, settings, (hz, h), rhs, &bias.on)?;
        let mut x = vec![Complex::ZERO; (h + 1) * n];
        for (x, bias) in x.iter_mut().zip(&bias.x) {
            x.re = *bias;
        }
        let drift = |device| HbError::NotPeriodic {
            device,
            reason: "its formula of the time gives other values in later periods".to_owned(),
        };
        if let Some(device) = solver.drifting(&x) {
            return Err(drift(device));
        }
        let stability = self.settle(settings, &mut solver, &mut x)?;
        if let Some(device) = solver.drifting(&x) {
            return Err(drift(device));
        }
        let mut result = HbResult {
            hz,
            rows: rows(self, &equations, &solver, &x, &sources, &branch),
            check: HbCheck::Exact,
            steps: solver.steps,
            notices: Vec::new(),
            stability,
        };
        for core in &self.cores {
            let columns = core.windings().map(|(l, turns)| (branch[l], turns));
            let amps = solver.peak(&x, &columns);
            if core.curve.beyond_table(amps) {
                result.notices.push(core.curve.notice(amps));
            }
        }
        for (device, d) in self.devices.iter().enumerate() {
            if let Some(curve) = &d.curve {
                let amps = solver.peak(&x, &[(branch[device], 1.0)]);
                if curve.beyond_table(amps) {
                    result.notices.push(curve.notice(amps));
                }
            }
        }
        if equations.elements.is_empty() && !more {
            return Ok(result);
        }
        result.check = HbCheck::Unknown;
        let fine = HbSetup {
            hz,
            harmonics: 2 * h,
        };
        if Solver::bytes(&equations, n, 2 * h) > MEMORY {
            return Ok(result);
        }
        let (sources, _) = spectra(self, &fine)?;
        let rhs = right_side(self, &sources, &branch, n, 2 * h);
        let mut solver = Solver::new(self, &equations, settings, (hz, 2 * h), rhs, &bias.on)?;
        x.resize((2 * h + 1) * n, Complex::ZERO);
        solver.rough = true;
        let start = x.clone();
        let mut found = solver.direct(&mut x).is_ok();
        if !found {
            x = start;
            found = matches!(solver.settled(&mut x), Some(Ok(())));
        }
        if found {
            let fine = rows(self, &equations, &solver, &x, &sources, &branch);
            let mut names = self.names[1..].to_vec();
            names.extend(self.current_names());
            result.check = compare(&result.rows, &fine, &names, nodes);
        }
        result.steps += solver.steps;
        Ok(result)
    }
}

#[cfg(test)]
mod tests;
