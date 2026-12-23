// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Timing tolerance of a communication link (LoHuWiKa#041): sender and receiver never run at
//! exactly the same rate. Limits per protocol: `library/comm/tolerances.toml`; docs:
//! `docs/api/comm-tolerance.md`.
//!
//! ```
//! use lohuwika_core::comm::{Limit, Rule};
//! let uart = Limit { protocol: "uart".into(), mode: "8N1".into(), rule: Rule::Mismatch(4.0) };
//! // ATmega328P at 16 MHz with UBRR = 103 against 9600 baud.
//! let c = uart.check(16e6 / (16.0 * 104.0), 9600.0).unwrap();
//! assert!(c.ok && (c.measured - 0.1603).abs() < 1e-4);
//! assert!(!uart.check(10000.0, 9600.0).unwrap().ok);
//! ```

use crate::error::{invalid, Result};

/// What a limit bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// Highest mismatch between both sides, percent of the receiver's rate.
    Mismatch(f64),
    /// Highest rate of the transmitting side, Hz.
    MaxRate(f64),
}

impl Rule {
    /// The bound.
    #[must_use]
    pub fn limit(self) -> f64 {
        match self {
            Rule::Mismatch(v) | Rule::MaxRate(v) => v,
        }
    }

    /// `%` or `Hz`.
    #[must_use]
    pub fn unit(self) -> &'static str {
        match self {
            Rule::Mismatch(_) => "%",
            Rule::MaxRate(_) => "Hz",
        }
    }
}

/// Limit of one protocol and mode.
#[derive(Clone, Debug, PartialEq)]
pub struct Limit {
    pub protocol: String,
    pub mode: String,
    pub rule: Rule,
}

/// Result of [`Limit::check`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Checked {
    /// In the unit of the rule.
    pub measured: f64,
    pub ok: bool,
}

/// `|f_tx - f_rx| / f_rx` in percent.
#[must_use]
pub fn mismatch_percent(f_tx: f64, f_rx: f64) -> f64 {
    (f_tx - f_rx).abs() / f_rx * 100.0
}

impl Limit {
    /// Compare the rates (Hz or baud) of both sides. A value equal to the limit is inside.
    ///
    /// # Errors
    /// `E0803: <protocol> <mode>: rate must be a number above 0, got <rate>`
    pub fn check(&self, f_tx: f64, f_rx: f64) -> Result<Checked> {
        if let Some(bad) = [f_tx, f_rx].iter().find(|f| !f.is_finite() || **f <= 0.0) {
            return invalid(format!(
                "E0803: {} {}: rate must be a number above 0, got {bad}",
                self.protocol, self.mode
            ));
        }
        let measured = match self.rule {
            Rule::Mismatch(_) => mismatch_percent(f_tx, f_rx),
            Rule::MaxRate(_) => f_tx,
        };
        // Rounding of the division must not decide at the limit.
        let ok = measured <= self.rule.limit() * (1.0 + 1e-9);
        Ok(Checked { measured, ok })
    }
}

/// A link outside of its limit during a run, see
/// [`Transient::check_link`](crate::sim::circuit::Transient::check_link).
#[derive(Clone, Debug, PartialEq)]
pub struct LinkViolation {
    /// Simulated time, s.
    pub time: f64,
    /// Name of the link.
    pub link: String,
    pub limit: Limit,
    /// In the unit of the rule.
    pub measured: f64,
}
