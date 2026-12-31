// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pole-zero analysis `.pz <in+> <in-> <out+> <out-> vol|cur pol|zer|pz` (LoHuWiKa#067).
//! Format: `docs/api/pole-zero.md`.

use lohuwika_core::sim::circuit::PoleZeroSetup;

use super::diagnostic::{fail, Diagnostic, Result};
use super::{is_ground, Importer};
use crate::netlist::{Directive, SourceLoc};

/// Most nodes of a circuit with `.pz`: the eigenvalues need a full matrix.
pub const MAX_PZ_NODES: usize = 2000;

/// The `.pz` line of a netlist, for
/// [`Linear::poles`](lohuwika_core::sim::circuit::Linear::poles) and
/// [`Linear::zeros`](lohuwika_core::sim::circuit::Linear::zeros).
#[derive(Debug, Clone, PartialEq)]
pub struct PoleZero {
    /// Input and output.
    pub setup: PoleZeroSetup,
    /// `pol` or `pz`.
    pub poles: bool,
    /// `zer` or `pz`.
    pub zeros: bool,
    /// Location of the line.
    pub loc: SourceLoc,
    /// Names of the nodes, lower case.
    nodes: [String; 4],
}

const SYNTAX: &str = ".pz: expected <in+> <in-> <out+> <out-> vol|cur pol|zer|pz";

impl Importer<'_> {
    /// Read the `.pz` line.
    pub(super) fn pole_zero_line(&mut self, d: &Directive) -> Result<()> {
        if let Some(first) = &self.sim.pz {
            let text = format!(".pz: only one line (first in line {})", first.loc.line);
            return fail(&d.loc, text);
        }
        let [_, a, b, c, e, input, wanted] = d.tokens.as_slice() else {
            return fail(&d.loc, SYNTAX);
        };
        let current = match input.as_str() {
            "vol" => false,
            "cur" => true,
            _ => return fail(&d.loc, SYNTAX),
        };
        let (poles, zeros) = match wanted.as_str() {
            "pol" => (true, false),
            "zer" => (false, true),
            "pz" => (true, true),
            _ => return fail(&d.loc, SYNTAX),
        };
        self.sim.pz = Some(PoleZero {
            setup: PoleZeroSetup {
                input: [0; 2],
                output: [0; 2],
                current,
            },
            poles,
            zeros,
            loc: d.loc.clone(),
            nodes: [a, b, c, e].map(Clone::clone),
        });
        Ok(())
    }

    /// What does not go together with the analysis `name` of the line `loc`: the other analyses, those of
    /// `more` too, `.meas` and `.fft`.
    pub(super) fn analysis_alone(
        &self,
        (name, loc): (&str, &SourceLoc),
        more: &[(&str, bool)],
        measures: &[&Directive],
        ffts: &[&Directive],
    ) -> Result<()> {
        let others = [
            (".tran", self.tran.present),
            (".dc", self.sim.dc.is_some()),
            (".ac", self.sim.ac.is_some()),
            (".noise", self.sim.noise.is_some()),
        ];
        if let Some((other, _)) = others.iter().chain(more).find(|o| o.1) {
            let text = format!("{name}: not together with {other} in one netlist");
            return fail(loc, text);
        }
        if let Some(d) = measures.first().or(ffts.first()) {
            return fail(&d.loc, format!("{}: not together with {name}", d.name));
        }
        Ok(())
    }

    /// What does not go together with `.pz`.
    pub(super) fn pole_zero_alone(
        &mut self,
        measures: &[&Directive],
        ffts: &[&Directive],
    ) -> Result<()> {
        let Some(pz) = &self.sim.pz else {
            return Ok(());
        };
        self.analysis_alone((".pz", &pz.loc), &[], measures, ffts)?;
        if let Some((_, loc)) = self.sim.save.first().or(self.probes.first()) {
            let text = ".save and .probe have no effect with .pz";
            self.sim.notices.push(Diagnostic::new(loc, text));
        }
        Ok(())
    }

    /// Check the size (E1180) and find the nodes (E1181).
    pub(super) fn resolve_pole_zero(&mut self) -> Result<()> {
        let Some(mut pz) = self.sim.pz.take() else {
            return Ok(());
        };
        let circuit = &self.sim.circuit;
        let names = circuit.node_names();
        let count = names.len() - 1;
        if count > MAX_PZ_NODES {
            let text = format!("E1180: .pz: {count} nodes, limit {MAX_PZ_NODES}");
            return fail(&pz.loc, text);
        }
        let mut found = [0; 4];
        for (to, name) in found.iter_mut().zip(&pz.nodes) {
            // A net shorted inside a library part is another name of a node.
            let net = circuit.canonical(name);
            if is_ground(net) {
                continue;
            }
            match names.iter().position(|n| n == net) {
                Some(k) => *to = k,
                None => {
                    let text = format!("E1181: .pz: unknown node '{name}'");
                    return fail(&pz.loc, text);
                }
            }
        }
        let [a, b, c, d] = found;
        for (pair, name) in [([a, b], "input"), ([c, d], "output")] {
            if pair[0] == pair[1] {
                let text = format!(".pz: both nodes of the {name} are the same");
                return fail(&pz.loc, text);
            }
        }
        (pz.setup.input, pz.setup.output) = ([a, b], [c, d]);
        self.sim.pz = Some(pz);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{import, problem};
    use super::*;

    fn deck(line: &str) -> String {
        format!("V1 in 0 1\nR1 in out 1k\nC1 out 0 1n\n{line}")
    }

    #[test]
    fn the_line_picks_poles_zeros_and_the_input_quantity() {
        let read = |line: &str| {
            let pz = import(&deck(line)).expect(line).pz.expect("a .pz");
            (pz.setup.current, pz.poles, pz.zeros)
        };
        assert_eq!(read(".pz in 0 out 0 vol pol"), (false, true, false));
        assert_eq!(read(".pz in 0 out 0 cur zer"), (true, false, true));
        assert_eq!(read(".pz in 0 out gnd vol pz"), (false, true, true));
    }

    #[test]
    fn an_unknown_word_or_node_is_refused() {
        for line in [
            ".pz in 0 out 0 volt pol",
            ".pz in 0 out 0 vol poles",
            ".pz in 0 out 0 vol",
        ] {
            assert_eq!(problem(&deck(line)).1, SYNTAX, "{line}");
        }
        assert_eq!(
            problem(&deck(".pz in 0 nix 0 vol pz")).1,
            "E1181: .pz: unknown node 'nix'"
        );
        assert_eq!(
            problem(&deck(".pz in in out 0 vol pz")).1,
            ".pz: both nodes of the input are the same"
        );
    }
}
