// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --steady` (LoHuWiKa#018): options and messages of the pattern detection.
//! Docs: `docs/api/steady.md`.

use std::io::Write;

use lohuwika_core::pattern::{PatternDetector, PatternReport, PatternSettings, PatternStatus};
use lohuwika_core::sim::circuit::Circuit;
use lohuwika_spice::expr::parse_spice_number;

use crate::{csv, report};

/// The options as given.
#[derive(Clone, Debug, Default)]
pub(crate) struct Steady {
    /// `--steady`: signal or `auto`.
    probe: Option<String>,
    rel_tol: Option<f64>,
    abs_tol: Option<f64>,
    cycles: Option<usize>,
    stop: bool,
    extra: Option<usize>,
}

/// An error of the command line, exit code 2.
pub(crate) enum Wrong {
    /// E0321.
    Value(String),
    Usage(String),
    /// E0362 (LoHuWiKa#030).
    Period,
}

impl Wrong {
    pub(crate) fn print(&self, err: &mut dyn Write) -> i32 {
        match self {
            Self::Value(text) => report::usage_code(err, "E0321", text),
            Self::Usage(text) => crate::usage_error(err, text),
            Self::Period => report::usage_code(err, "E0362", "shooting: period must be > 0"),
        }
    }
}

impl Steady {
    /// Take the option `name`, `value` is the next argument. Returns whether `value` was used;
    /// `None`: not an option of this module.
    pub(crate) fn option(
        &mut self,
        name: &str,
        value: Option<&String>,
    ) -> Option<Result<bool, Wrong>> {
        let number = |rule: &str, fits: fn(f64) -> bool| {
            let v = value.and_then(|v| parse_spice_number(v));
            let v = v.ok_or_else(|| Wrong::Usage(format!("option {name} needs a number")))?;
            if v.is_finite() && fits(v) {
                Ok(v)
            } else {
                Err(Wrong::Value(format!("steady: {name} must be {rule}")))
            }
        };
        let count = |least: usize| {
            let v = value.and_then(|v| v.parse::<usize>().ok());
            let v = v.ok_or_else(|| Wrong::Usage(format!("option {name} needs a whole number")))?;
            if v >= least {
                Ok(v)
            } else {
                Err(Wrong::Value(format!(
                    "steady: {name} must be at least {least}"
                )))
            }
        };
        let done = match name {
            "--steady" => match value.filter(|v| !v.is_empty() && !v.starts_with('-')) {
                Some(v) => {
                    self.probe = Some(v.clone());
                    Ok(())
                }
                None => Err(Wrong::Usage(
                    "option --steady needs a signal such as v(out), or auto".to_owned(),
                )),
            },
            "--steady-tol" => number("> 0", |v| v > 0.0).map(|v| self.rel_tol = Some(v)),
            "--steady-abstol" => number(">= 0", |v| v >= 0.0).map(|v| self.abs_tol = Some(v)),
            "--steady-cycles" => count(2).map(|v| self.cycles = Some(v)),
            "--steady-extra-cycles" => count(0).map(|v| self.extra = Some(v)),
            "--steady-stop" => {
                self.stop = true;
                return Some(Ok(false));
            }
            _ => return None,
        };
        Some(done.map(|()| true))
    }

    pub(crate) fn given(&self) -> bool {
        self.probe.is_some()
    }

    /// Settings of the detection; `None`: no `--steady`.
    pub(crate) fn settings(&self) -> Result<Option<PatternSettings>, Wrong> {
        let needs =
            |option: &str, other: &str| Err(Wrong::Usage(format!("{option} needs {other}")));
        let Some(probe) = &self.probe else {
            let given = [
                (self.stop, "--steady-stop"),
                (self.rel_tol.is_some(), "--steady-tol"),
                (self.abs_tol.is_some(), "--steady-abstol"),
                (self.cycles.is_some(), "--steady-cycles"),
                (self.extra.is_some(), "--steady-extra-cycles"),
            ];
            return match given.iter().find(|(g, _)| *g) {
                Some((_, option)) => needs(option, "--steady"),
                None => Ok(None),
            };
        };
        if self.extra.is_some() && !self.stop {
            return needs("--steady-extra-cycles", "--steady-stop");
        }
        let usual = PatternSettings::default();
        Ok(Some(PatternSettings {
            probe: Some(probe.clone()).filter(|p| !p.eq_ignore_ascii_case("auto")),
            rel_tol: self.rel_tol.unwrap_or(usual.rel_tol),
            abs_tol: self.abs_tol.unwrap_or(usual.abs_tol),
            cycles: self.cycles.unwrap_or(usual.cycles),
            stop_after: self.stop.then(|| self.extra.unwrap_or(0)),
            ..usual
        }))
    }
}

/// E0320 when `circuit` has no such signal: code and text.
pub(crate) fn check(circuit: &Circuit, s: &PatternSettings) -> Result<(), (&'static str, String)> {
    match PatternDetector::new(circuit, s) {
        Some(_) => Ok(()),
        None => {
            let probe = s.probe.as_deref().unwrap_or("auto");
            Err(("E0320", format!("steady: probe '{probe}' not found")))
        }
    }
}

/// The result as one line, W0320 before it when there is no pattern.
pub(crate) fn print(
    report: Option<&PatternReport>,
    s: Option<&PatternSettings>,
    err: &mut dyn Write,
) {
    let (Some(r), Some(s)) = (report, s) else {
        return;
    };
    let g = |v: f64| {
        let mut t = String::new();
        csv::push_g(&mut t, v, 6);
        t
    };
    let line = match r.status {
        PatternStatus::Settled => format!(
            "settled at t={} s, period={} s, cycles={}",
            g(r.settled_at_s.unwrap_or(f64::NAN)),
            g(r.period_s.unwrap_or(f64::NAN)),
            r.settle_cycles
        ),
        PatternStatus::NotSettled => format!(
            "not settled, largest change {} in {} over last period",
            g(r.largest_change),
            r.largest_change_metric
        ),
        PatternStatus::NoPattern => {
            let _ = writeln!(
                err,
                "warning W0320: steady: no recurring pattern on '{}': {} rising edges, {} needed",
                r.probe,
                r.edges_seen,
                PatternDetector::edges_needed(s)
            );
            "no pattern".to_owned()
        }
    };
    let _ = writeln!(err, "steady: {line}");
}
