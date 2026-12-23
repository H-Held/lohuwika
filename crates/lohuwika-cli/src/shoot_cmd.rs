// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --shoot` (LoHuWiKa#030): options, and the comment line before the CSV.
//! Docs: `docs/api/shooting.md`.

use lohuwika_core::sim::circuit::{CircuitCopies, ShootResult, ShootSettings};
use lohuwika_spice::expr::parse_spice_number;
use lohuwika_spice::import::ImportOptions;
use lohuwika_spice::netlist::FlatNetlist;
use lohuwika_spice::parts::PartLibrary;

use crate::csv;
use crate::steady_cmd::Wrong;

/// The options as given.
#[derive(Clone, Debug, Default)]
pub(crate) struct Shoot {
    period: Option<f64>,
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
            "--shoot" => match number {
                Some(t) if t > 0.0 && t.is_finite() => {
                    self.period = Some(t);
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
        self.period.is_some()
    }

    /// Settings of the shooting; `None`: no `--shoot`.
    pub(crate) fn settings(&self) -> Result<Option<ShootSettings>, Wrong> {
        let Some(period) = self.period else {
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

/// First line of the CSV.
pub(crate) fn comment(found: &ShootResult) -> String {
    let mut line = "# shooting: period=".to_owned();
    csv::push_g10(&mut line, found.period);
    line.push_str(&format!(" s, iterations={}", found.iterations));
    line
}
