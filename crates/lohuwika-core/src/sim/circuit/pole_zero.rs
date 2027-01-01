// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pole-zero analysis (LoHuWiKa#067): the complex frequencies where the determinant of the
//! small-signal system is 0. Method and limits: `docs/api/pole-zero.md`.
//!
//! Poles: the determinant of the circuit with its input driven. Zeros: the same matrix with the
//! input as one more unknown and `output = 0` as one more row, since
//! `det [A b; c 0] = -det(A) c A^-1 b`.

use std::f64::consts::PI;
use std::fmt;

use lohuwika_math::complex::Complex;

use super::ac::{Linear, SmallSignal};
use super::device::Kind;
use crate::error::Error;
use crate::sim::pencil::{self, Entry};

/// Input and output of the transfer function; nodes as indices, 0 is ground.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PoleZeroSetup {
    /// Nodes of the input.
    pub input: [usize; 2],
    /// Nodes of the output voltage.
    pub output: [usize; 2],
    /// The input is a current into the first node instead of a voltage. A voltage holds the
    /// input (short for the poles), a current leaves it open.
    pub current: bool,
}

/// A pole or zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PoleZeroRoot {
    /// `s / (2 pi)` in Hz.
    pub hz: Complex,
    /// Largest relative error from the rounding of the values of the circuit.
    pub error: f64,
}

/// All poles or all zeros by rising magnitude, then real part, then imaginary part. Complex ones
/// come as exact pairs.
#[derive(Debug, Clone, PartialEq)]
pub struct PoleZeroList {
    /// The poles or zeros; multiple ones repeat.
    pub roots: Vec<PoleZeroRoot>,
    /// A second method, without the roots themselves, found the same number at the same places.
    /// Otherwise one can be missing or wrong.
    pub confirmed: bool,
    /// Below the first and above the second magnitude in Hz rounding hides everything: a root
    /// there can be missing or stand at 0. `None`: no limit between 1 uHz and 1 PHz.
    pub blind: [Option<f64>; 2],
}

/// Why there are no poles or zeros.
#[derive(Debug, Clone, PartialEq)]
pub enum PoleZeroError {
    /// A delay or an own function of the frequency: no finite list of poles.
    NoList {
        /// Device index.
        device: usize,
    },
    /// The circuit has no unique solution at any frequency.
    Singular,
    /// The input has no influence on the output: every frequency is a zero.
    NoGain,
    /// Any other error.
    Other(Error),
}

impl From<Error> for PoleZeroError {
    fn from(e: Error) -> Self {
        Self::Other(e)
    }
}

impl fmt::Display for PoleZeroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoList { device } => {
                write!(f, "device {device} has no finite list of poles")
            }
            Self::Singular => write!(f, "no unique solution at any frequency"),
            Self::NoGain => write!(f, "the input has no influence on the output"),
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for PoleZeroError {}

/// Entry of an ideal connection.
fn one(row: usize, column: usize, g: f64) -> Entry {
    Entry {
        row,
        column,
        g,
        c: 0.0,
        g_size: 1.0,
        c_size: 0.0,
    }
}

/// The `+1` and `-1` of a pair of nodes, without ground.
fn ends([plus, minus]: [usize; 2]) -> impl Iterator<Item = (usize, f64)> {
    let both = [(plus, 1.0), (minus, -1.0)];
    both.into_iter()
        .filter(|&(n, _)| n > 0)
        .map(|(n, sign)| (n - 1, sign))
}

impl Linear<'_> {
    /// The poles: all natural frequencies of the circuit with this input, also those that the
    /// output does not show. A ferrite bead has its plain inductor and resistor here: its tables
    /// over the frequency have no poles.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, PoleZeroSetup, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform::default(), "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6 / (2.0 * std::f64::consts::PI)).unwrap();
    /// let (input, output) = ([c.node("in"), 0], [c.node("out"), 0]);
    /// let setup = PoleZeroSetup { input, output, current: false };
    /// let linear = c.small_signal(&Settings::default()).unwrap();
    /// let poles = linear.poles(&setup).unwrap();
    /// assert!((poles.roots[0].hz.re + 1e3).abs() < 1e-9);
    /// assert!(linear.zeros(&setup).unwrap().roots.is_empty());
    /// ```
    ///
    /// # Errors
    /// [`PoleZeroError::NoList`], [`PoleZeroError::Singular`].
    pub fn poles(&self, setup: &PoleZeroSetup) -> Result<PoleZeroList, PoleZeroError> {
        let (n, entries, _) = self.driven(setup)?;
        let found = pencil::roots(n, &entries)?;
        found.map(list).ok_or(PoleZeroError::Singular)
    }

    /// The zeros of the transfer function from the input to the output voltage. A natural
    /// frequency that the output does not show is a pole and a zero.
    ///
    /// # Errors
    /// [`PoleZeroError::NoList`], [`PoleZeroError::Singular`], [`PoleZeroError::NoGain`].
    pub fn zeros(&self, setup: &PoleZeroSetup) -> Result<PoleZeroList, PoleZeroError> {
        let (n, mut entries, drive) = self.driven(setup)?;
        // The larger matrix can have roots also when the circuit has no solution.
        if pencil::singular(n, &entries)? {
            return Err(PoleZeroError::Singular);
        }
        entries.extend(drive.into_iter().map(|(row, v)| one(row, n, v)));
        entries.extend(ends(setup.output).map(|(column, v)| one(n, column, v)));
        let found = pencil::roots(n + 1, &entries)?;
        found.map(list).ok_or(PoleZeroError::NoGain)
    }

    /// Size and entries of the matrix with the input, and the right-hand side of the input.
    #[allow(clippy::type_complexity)]
    fn driven(
        &self,
        setup: &PoleZeroSetup,
    ) -> Result<(usize, Vec<Entry>, Vec<(usize, f64)>), PoleZeroError> {
        let devices = &self.circuit.devices;
        let Some(values) = self.plain_pencil() else {
            let special = |d: &super::Device| {
                d.delay.is_some() || matches!(d.small, SmallSignal::Admittance(_))
            };
            let device = devices.iter().position(special).unwrap_or(0);
            return Err(PoleZeroError::NoList { device });
        };
        let mut entries: Vec<Entry> = (self.entries().iter().zip(values))
            .map(|(&(row, column), [(g, c), (g_size, c_size)])| Entry {
                row,
                column,
                g,
                c,
                g_size,
                c_size,
            })
            .collect();
        let n = self.unknowns();
        if setup.current {
            return Ok((n, entries, ends(setup.input).collect()));
        }
        let [plus, minus] = setup.input;
        let own = devices.iter().position(|d| {
            d.kind() == Kind::V && ([d.a, d.b] == [plus, minus] || [d.a, d.b] == [minus, plus])
        });
        if let Some(device) = own {
            // A second source at the same nodes has no solution. The sign does not matter.
            return Ok((n, entries, vec![(self.branch[device], 1.0)]));
        }
        for (node, sign) in ends(setup.input) {
            entries.push(one(node, n, sign));
            entries.push(one(n, node, sign));
        }
        Ok((n + 1, entries, vec![(n, 1.0)]))
    }
}

fn list(found: pencil::Roots) -> PoleZeroList {
    let hz = |v: f64| v / (2.0 * PI);
    let mut roots: Vec<PoleZeroRoot> = found
        .roots
        .iter()
        .map(|r| PoleZeroRoot {
            hz: Complex::new(hz(r.at.re), hz(r.at.im)),
            error: r.error,
        })
        .collect();
    roots.sort_by(|a, b| {
        let by = |f: fn(Complex) -> f64| f(a.hz).total_cmp(&f(b.hz));
        by(Complex::abs).then(by(|z| z.re)).then(by(|z| z.im))
    });
    PoleZeroList {
        roots,
        confirmed: found.confirmed,
        blind: found.blind.map(|limit| limit.map(hz)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_reason_without_roots_has_its_text() {
        let other = Error::Solver("bad pivot".into());
        for (error, text) in [
            (
                PoleZeroError::NoList { device: 3 },
                "device 3 has no finite list of poles".to_owned(),
            ),
            (
                PoleZeroError::Singular,
                "no unique solution at any frequency".to_owned(),
            ),
            (
                PoleZeroError::NoGain,
                "the input has no influence on the output".to_owned(),
            ),
            (other.clone().into(), other.to_string()),
        ] {
            assert_eq!(error.to_string(), text);
        }
    }

    #[test]
    fn ground_has_no_entry_in_the_ends_of_a_pair() {
        assert_eq!(ends([2, 1]).collect::<Vec<_>>(), [(1, 1.0), (0, -1.0)]);
        assert_eq!(ends([0, 3]).collect::<Vec<_>>(), [(2, -1.0)]);
        assert_eq!(ends([0, 0]).count(), 0);
    }

    #[test]
    fn roots_come_in_hz_by_magnitude_then_real_then_imaginary_part() {
        let tau = 2.0 * PI;
        let root = |re: f64, im: f64| pencil::Root {
            at: Complex::new(re * tau, im * tau),
            error: 0.0,
        };
        let out = list(pencil::Roots {
            roots: vec![
                root(0.0, 8.0),
                root(0.0, -8.0),
                root(-8.0, 0.0),
                root(2.0, 0.0),
            ],
            confirmed: true,
            blind: [Some(tau), None],
        });
        let got: Vec<_> = out.roots.iter().map(|r| (r.hz.re, r.hz.im)).collect();
        assert_eq!(got, [(2.0, 0.0), (-8.0, 0.0), (0.0, -8.0), (0.0, 8.0)]);
        assert_eq!((out.confirmed, out.blind), (true, [Some(1.0), None]));
    }
}
