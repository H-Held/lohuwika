// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise analysis `.noise v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop>`
//! (LoHuWiKa#066). Format: `docs/api/noise-analysis.md`.

use lohuwika_core::sim::circuit::{NoiseSetup, NOISE_KELVIN};

use super::ac::frequency_list;
use super::diagnostic::{fail, Diagnostic, Result};
use super::measure::Cursor;
use super::{Celsius, Importer};
use crate::expr::parse_spice_number;
use crate::measure::{Probe, Sig};
use crate::netlist::{Directive, SourceLoc};

/// The `.noise` line of a netlist, for
/// [`Linear::noise`](lohuwika_core::sim::circuit::Linear::noise).
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseSweep {
    /// Frequencies in Hz, rising, at least one.
    pub frequencies: Vec<f64>,
    /// Output, input and temperature.
    pub setup: NoiseSetup,
    /// Name of the input source, lower case.
    pub input: String,
    /// Location of the line.
    pub loc: SourceLoc,
    /// The output voltage.
    output: Sig,
}

const SYNTAX: &str =
    ".noise: expected v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop>";

impl Importer<'_> {
    /// Read the `.noise` line.
    pub(super) fn noise_line(&mut self, d: &Directive) -> Result<()> {
        if let Some(first) = &self.sim.noise {
            let text = format!(".noise: only one line (first in line {})", first.loc.line);
            return fail(&d.loc, text);
        }
        let close = d.tokens.iter().position(|t| t == ")");
        let (Some(close), Some("v")) = (close, d.tokens.get(1).map(String::as_str)) else {
            return fail(&d.loc, SYNTAX);
        };
        let (Ok(output), [input, words @ ..]) = (Cursor::meas(d).signal(), &d.tokens[close + 1..])
        else {
            return fail(&d.loc, SYNTAX);
        };
        if let [_, _, start, _] = words {
            if parse_spice_number(start).is_some_and(|f| f <= 0.0) {
                return fail(&d.loc, "E1171: .noise: fstart must be > 0");
            }
        }
        self.sim.noise = Some(NoiseSweep {
            frequencies: frequency_list(d, words, SYNTAX)?,
            setup: NoiseSetup {
                output: [0; 2],
                input: usize::MAX,
                kelvin: NOISE_KELVIN,
            },
            input: input.clone(),
            loc: d.loc.clone(),
            output,
        });
        Ok(())
    }

    /// The temperature, and what does not go together with `.noise`.
    pub(super) fn noise_setup(
        &mut self,
        measures: &[&Directive],
        ffts: &[&Directive],
    ) -> Result<()> {
        let celsius = Celsius(self.sim.temperature);
        let Some(noise) = &mut self.sim.noise else {
            return Ok(());
        };
        noise.setup.kelvin = celsius.kelvin();
        let others = [
            (".tran", self.tran.present),
            (".dc", self.sim.dc.is_some()),
            (".ac", self.sim.ac.is_some()),
        ];
        if let Some((other, _)) = others.iter().find(|o| o.1) {
            let text = format!(".noise: not together with {other} in one netlist");
            return fail(&noise.loc, text);
        }
        if let Some(d) = measures.first().or(ffts.first()) {
            return fail(&d.loc, format!("{}: not together with .noise", d.name));
        }
        if let Some((_, loc)) = self.sim.save.first().or(self.probes.first()) {
            let text = ".save and .probe have no effect with .noise";
            self.sim.notices.push(Diagnostic::new(loc, text));
        }
        Ok(())
    }

    /// Find the input (E1170) and the output (E1000).
    pub(super) fn resolve_noise(&mut self) -> Result<()> {
        let Some(mut noise) = self.sim.noise.take() else {
            return Ok(());
        };
        let Some(&(device, _)) = self.sources.get(&noise.input) else {
            let text = format!(
                "E1170: .noise: '{}' is not an independent source",
                noise.input
            );
            return fail(&noise.loc, text);
        };
        noise.setup.input = device;
        match self.sim.probe(&noise.output) {
            Some(Probe::Diff(a, b)) => noise.setup.output = [a, b],
            _ => {
                let text = format!("E1000: .noise: unknown signal '{}'", noise.output.text);
                return fail(&noise.loc, text);
            }
        }
        let silent: Vec<&str> = (self.sim.owners.iter())
            .filter(|(_, _, model)| model == "noise_source")
            .map(|(_, name, _)| name.as_str())
            .collect();
        if !silent.is_empty() {
            let text = format!(".noise: without the noise sources {}", silent.join(", "));
            self.sim.notices.push(Diagnostic::new(&noise.loc, text));
        }
        if !self.net.parts.is_empty() {
            let text = ".noise: library parts only have the noise of their resistors, diodes, \
                        transistors and switches, an op-amp has no input noise";
            self.sim.notices.push(Diagnostic::new(&noise.loc, text));
        }
        self.sim.noise = Some(noise);
        Ok(())
    }
}
