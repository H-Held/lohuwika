// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --shoot` (LoHuWiKa#030): options, and the comment line before the CSV;
//! `--shoot auto` (LoHuWiKa#173).
//! Docs: `docs/api/shooting.md`.

use std::io::Write;

use lohuwika_core::sim::circuit::{CircuitCopies, ShootResult, ShootSettings};
use lohuwika_spice::expr::parse_spice_number;
use lohuwika_spice::import::{ImportOptions, Simulation};
use lohuwika_spice::netlist::FlatNetlist;
use lohuwika_spice::parts::PartLibrary;

use crate::csv;
use crate::steady_cmd::Wrong;

/// The options as given.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shoot {
    period: Option<f64>,
    /// `--shoot auto`.
    auto: bool,
    iterations: Option<usize>,
    rel_tol: Option<f64>,
}

impl Shoot {
    /// Take the option `name`, `value` is the next argument and used. `None`: not an option of
    /// this module.
    pub(crate) fn option(
        &mut self,
        name: &str,
        value: Option<&String>,
    ) -> Option<Result<(), Wrong>> {
        let number = value.and_then(|v| parse_spice_number(v));
        let usage = |text: &str| Err(Wrong::Usage(format!("option {name} needs {text}")));
        Some(match name {
            "--shoot" if value.is_some_and(|v| v.eq_ignore_ascii_case("auto")) => {
                (self.period, self.auto) = (None, true);
                Ok(())
            }
            "--shoot" => match number {
                Some(t) if t > 0.0 && t.is_finite() => {
                    (self.period, self.auto) = (Some(t), false);
                    Ok(())
                }
                Some(_) => Err(Wrong::Period),
                None => usage("a period in seconds"),
            },
            "--shoot-iter" => match value.and_then(|v| v.parse().ok()) {
                Some(n) if n >= 1 => {
                    self.iterations = Some(n);
                    Ok(())
                }
                _ => usage("a whole number of at least 1"),
            },
            "--shoot-tol" => match number {
                Some(t) if t > 0.0 && t < 1.0 => {
                    self.rel_tol = Some(t);
                    Ok(())
                }
                _ => usage("a relative tolerance above 0 and below 1"),
            },
            _ => return None,
        })
    }

    pub(crate) fn given(&self) -> bool {
        self.period.is_some() || self.auto
    }

    /// The period comes from the pattern of `--steady`.
    pub(crate) fn auto(&self) -> bool {
        self.auto
    }

    /// Settings of the shooting; `None`: no `--shoot`. With `auto` the period is 0 until
    /// [`find_period`] sets it.
    pub(crate) fn settings(&self) -> Result<Option<ShootSettings>, Wrong> {
        let Some(period) = self.period.or(self.auto.then_some(0.0)) else {
            let given = [
                (self.iterations.is_some(), "--shoot-iter"),
                (self.rel_tol.is_some(), "--shoot-tol"),
            ];
            return match given.iter().find(|(g, _)| *g) {
                Some((_, option)) => Err(Wrong::Usage(format!("{option} needs --shoot"))),
                None => Ok(None),
            };
        };
        let usual = ShootSettings::new(period);
        Ok(Some(ShootSettings {
            max_iterations: self.iterations.unwrap_or(usual.max_iterations),
            rel_tol: self.rel_tol.unwrap_or(usual.rel_tol),
            ..usual
        }))
    }
}

/// The circuit of `flat` with the columns `signals` for every further thread (LoHuWiKa#200).
pub(crate) fn copies(
    flat: FlatNetlist,
    library: Option<PartLibrary>,
    opt: ImportOptions,
    signals: Vec<String>,
) -> CircuitCopies {
    CircuitCopies::new(move || {
        // The run itself has printed the messages.
        let none = &mut std::io::sink();
        let mut s = crate::import(&flat, library.as_ref(), &opt, none).ok()?;
        crate::add_pin_currents(&mut s, &signals, none).ok()?;
        Some(s.circuit)
    })
}

/// E0361: `--shoot auto` without `--steady`.
pub(crate) const NO_PROBE: (&str, &str) = ("E0361", "--shoot auto needs --steady <probe>");

fn g10(v: f64) -> String {
    let mut text = String::new();
    csv::push_g10(&mut text, v);
    text
}

/// `--shoot auto`: take the period and the start of the shooting from the pattern that the
/// settings ask for, and tell it. Returns the watched signal.
pub(crate) fn find_period(
    simulation: &mut Simulation,
    err: &mut dyn Write,
) -> Result<String, lohuwika_core::Error> {
    let mut warning = String::new();
    let found = simulation
        .circuit
        .find_period(&simulation.settings, &mut warning);
    let found = found.inspect_err(|_| crate::print_warnings(err, "", &warning))?;
    let probe = found.report.probe;
    let _ = writeln!(
        err,
        "shooting: period {} s detected on '{probe}' at t={} s",
        g10(found.period_s),
        g10(found.report.settled_at_s.unwrap_or(f64::NAN)),
    );
    // The run itself has no detection: it is settled from the start.
    simulation.settings.pattern = None;
    if let Some(shoot) = &mut simulation.settings.shoot {
        shoot.period = found.period_s;
        shoot.start = Some(found.start);
    }
    Ok(probe)
}

/// First line of the CSV. `probe`: signal the period comes from.
pub(crate) fn comment(found: &ShootResult, probe: Option<&str>) -> String {
    let from = probe.map_or_else(String::new, |p| format!(" (auto, probe {p})"));
    let (period, iterations) = (g10(found.period), found.iterations);
    format!("# shooting: period={period} s{from}, iterations={iterations}")
}
