// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Harmonic balance `.hb <f0> <harmonics>` (LoHuWiKa#083). Format: `docs/api/hb.md`.

use lohuwika_core::sim::circuit::{HbSetup, MAX_HB_HARMONICS};

use super::diagnostic::{fail, Result};
use super::values::number;
use super::Importer;
use crate::netlist::{Directive, SourceLoc};

/// The `.hb` line of a netlist, for
/// [`Circuit::harmonic_balance`](lohuwika_core::sim::circuit::Circuit::harmonic_balance).
#[derive(Debug, Clone, PartialEq)]
pub struct HarmonicBalance {
    /// Frequency and number of harmonics.
    pub setup: HbSetup,
    /// Location of the line.
    pub loc: SourceLoc,
}

impl Importer<'_> {
    /// Read the `.hb` line.
    pub(super) fn harmonic_line(&mut self, d: &Directive) -> Result<()> {
        if let Some(first) = &self.sim.hb {
            let text = format!(".hb: only one line (first in line {})", first.loc.line);
            return fail(&d.loc, text);
        }
        let [_, hz, harmonics] = d.tokens.as_slice() else {
            return fail(&d.loc, ".hb: expected <f0> <harmonics>");
        };
        let hz = number(&d.loc, ".hb", hz)?;
        if hz <= 0.0 {
            return fail(&d.loc, ".hb: f0 must be > 0");
        }
        let count = number(&d.loc, ".hb", harmonics)?;
        if count.fract() != 0.0 || !(1.0..=MAX_HB_HARMONICS as f64).contains(&count) {
            let text = format!("E1151: .hb harmonics must be 1 to {MAX_HB_HARMONICS}");
            return fail(&d.loc, text);
        }
        self.sim.hb = Some(HarmonicBalance {
            setup: HbSetup {
                hz,
                harmonics: count as usize,
            },
            loc: d.loc.clone(),
        });
        Ok(())
    }

    /// What does not go together with `.hb`.
    pub(super) fn harmonic_alone(
        &self,
        measures: &[&Directive],
        ffts: &[&Directive],
    ) -> Result<()> {
        let Some(hb) = &self.sim.hb else {
            return Ok(());
        };
        let others = [
            (".tran", self.tran.present),
            (".dc", self.sim.dc.is_some()),
            (".ac", self.sim.ac.is_some()),
            (".noise", self.sim.noise.is_some()),
            (".pz", self.sim.pz.is_some()),
        ];
        if let Some((other, _)) = others.iter().find(|o| o.1) {
            let text = format!(".hb: not together with {other} in one netlist");
            return fail(&hb.loc, text);
        }
        if let Some(d) = measures.first().or(ffts.first()) {
            return fail(&d.loc, format!("{}: not together with .hb", d.name));
        }
        Ok(())
    }

    /// A pulse without a period of its own would get the end time of the transient.
    pub(super) fn harmonic_periods(&self) -> Result<()> {
        let (Some(hb), Some((loc, name))) = (&self.sim.hb, self.no_period.first()) else {
            return Ok(());
        };
        let text = format!(
            "E1153: source {name} does not repeat with {} Hz: the pulse has no period",
            hb.setup.hz
        );
        fail(loc, text)
    }
}
