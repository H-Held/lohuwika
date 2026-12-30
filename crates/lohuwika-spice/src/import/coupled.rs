// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `K` (coupled inductors) and `F` (current-controlled current source) lines (LoHuWiKa#331).
//!
//! Both name other elements, which may come later in the netlist. So they are mapped after
//! all other elements; a netlist without them keeps its device order.

use lohuwika_core::sim::circuit::Terminal;

use super::diagnostic::{fail, Result};
use super::Importer;
use crate::expr::parse_spice_number;
use crate::netlist::FlatElement;

impl Importer<'_> {
    /// Map the `K` and `F` elements with these indices in [`FlatNetlist::elements`]
    /// (`crate::netlist::FlatNetlist`), in netlist order.
    pub(super) fn named_elements(&mut self, later: &[usize]) -> Result<()> {
        let net = self.net;
        // Element index of each pair of coupled inductors, with the K line.
        let mut pairs: Vec<(usize, usize, &str)> = Vec::new();
        for &k in later {
            let e = &net.elements[k];
            let first = self.sim.circuit.devices();
            if e.kind == 'k' {
                let (a, b, factor) = self.coupling(e, &pairs)?;
                let device = |i: usize| self.sim.valued[i].as_ref().map_or(0, |d| d.device);
                let (la, lb) = (device(a), device(b));
                if let Err(err) = self.sim.circuit.couple(la, lb, factor) {
                    return fail(&e.loc, format!("{}: {}", e.name, err.message()));
                }
                pairs.push((a, b, &e.name));
            } else {
                self.current_controlled(e)?;
            }
            self.sim
                .owners
                .push((first, e.name.clone(), e.kind.to_string()));
        }
        // A new value of a coupled inductor changes the mutual inductance too: such a
        // netlist needs a new import (`Simulation::set_values`).
        for (a, b, _) in pairs {
            self.sim.valued[a] = None;
            self.sim.valued[b] = None;
        }
        Ok(())
    }

    /// The two inductors (element indices) and the factor of `K<name> <l1> <l2> <k>`.
    fn coupling(
        &self,
        e: &FlatElement,
        pairs: &[(usize, usize, &str)],
    ) -> Result<(usize, usize, f64)> {
        let name = &e.name;
        if e.refs.len() > 2 {
            return fail(
                &e.loc,
                format!(
                    "E1456: {name}: {} inductors in one K line; only two are supported, write one K line per pair",
                    e.refs.len()
                ),
            );
        }
        let ([a, b], [text]) = (e.refs.as_slice(), e.args.as_slice()) else {
            return fail(
                &e.loc,
                format!("E1455: {name}: expected two inductors and a coupling factor"),
            );
        };
        let Some(factor) = parse_spice_number(text).filter(|v| v.is_finite()) else {
            return fail(
                &e.loc,
                format!("E1450: {name}: coupling factor '{text}' is not a number"),
            );
        };
        if factor.abs() >= 1.0 {
            return fail(
                &e.loc,
                format!("E1451: {name}: coupling factor {text} must be above -1 and below 1"),
            );
        }
        if a == b {
            return fail(
                &e.loc,
                format!("E1453: {name}: inductor '{a}' is named twice"),
            );
        }
        let inductor = |l: &str| {
            let found = self.net.elements.iter().position(|x| x.name == l);
            match found.filter(|&i| self.net.elements[i].kind == 'l') {
                Some(i) => Ok(i),
                None => fail(
                    &e.loc,
                    format!("E1452: {name}: no inductor '{l}' in the netlist"),
                ),
            }
        };
        let (ia, ib) = (inductor(a)?, inductor(b)?);
        if let Some((_, _, other)) = pairs
            .iter()
            .find(|p| (p.0, p.1) == (ia, ib) || (p.0, p.1) == (ib, ia))
        {
            return fail(
                &e.loc,
                format!("E1454: {name}: inductors '{a}' and '{b}' are coupled already by {other}"),
            );
        }
        Ok((ia, ib, factor))
    }

    /// `F<name> <n+> <n-> <vsense> <gain>`: `gain * i(vsense)` flows from `n+` through the
    /// source to `n-`.
    fn current_controlled(&mut self, e: &FlatElement) -> Result<()> {
        let name = &e.name;
        let ([plus, minus], [vsense], [text]) =
            (e.nodes.as_slice(), e.refs.as_slice(), e.args.as_slice())
        else {
            return fail(
                &e.loc,
                format!("E1459: {name}: expected two nodes, a voltage source and a gain"),
            );
        };
        let Some(gain) = parse_spice_number(text).filter(|v| v.is_finite()) else {
            return fail(
                &e.loc,
                format!("E1458: {name}: gain '{text}' is not a number"),
            );
        };
        let Some(&(device, "V")) = self.sources.get(vsense) else {
            return fail(
                &e.loc,
                format!("E1457: {name}: no voltage source '{vsense}' in the netlist"),
            );
        };
        let control = format!("#I{device}");
        let r =
            self.sim
                .circuit
                .controlled_source(false, [plus, minus], [control.as_str(), "0"], gain);
        if let Err(err) = r {
            return fail(&e.loc, format!("{name}: {}", err.message()));
        }
        let device = self.sim.circuit.devices() - 1;
        self.sim.pins.tap(e.pins[0], device, Terminal::A);
        self.sim.pins.tap(e.pins[1], device, Terminal::B);
        Ok(())
    }
}
