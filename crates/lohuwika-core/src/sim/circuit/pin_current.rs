// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Current into a group of device terminals (LoHuWiKa#219), for example into the pin of a
//! subcircuit: a result column that adds nothing to the equations, so every other column
//! keeps its bits.
//!
//! A 0 V source in series with the pin reads the currents of the last linear system, not the
//! device laws at its solution. The same is done here: each device current is its value at
//! the Newton guess plus its slope times the last change.

use std::ops::Range;

use super::device::{bjt_terminal, junction_charge, Device, Junction, Kind, Term, GMIN};
use super::transient::{
    behaviour, diode_law, eval_with_gradient, mosfet_law, partial, v_at, Controls, Scratch,
};
use super::Circuit;
use crate::error::{invalid, Result};

/// Terminal of a device, in the order of the builder method that added it. A MOSFET has
/// drain, source, gate and a bipolar transistor collector, emitter, base as `A`, `B`, `C`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terminal {
    /// First terminal.
    A,
    /// Second terminal.
    B,
    /// Gate or base; output of a gate driver.
    C,
    /// Supply of a gate driver.
    D,
}

/// Sum of terminal currents as a result column.
#[derive(Debug, Clone)]
pub(crate) struct PinProbe {
    pub name: String,
    /// Device, terminal, junctions of the device.
    pub terminals: Vec<(usize, Terminal, Range<usize>)>,
}

/// The last Newton iteration of an accepted step.
pub(super) struct Solved<'a> {
    pub ctl: Controls<'a>,
    pub guess: &'a [f64],
    pub x: &'a [f64],
    /// Time of the sources.
    pub t: f64,
    /// Switch or driver output closed to its first side, per device index.
    pub on: &'a dyn Fn(usize) -> bool,
    /// Capacitor current per device index.
    pub cap: &'a dyn Fn(usize) -> f64,
    /// Current of a junction charge from the junction index and its charge.
    pub charge: &'a dyn Fn(usize, f64) -> f64,
    /// Derivative of `charge` by the charge.
    pub rate: f64,
    /// The solver has the exact slopes of the transistors, not forward differences.
    pub exact: bool,
}

impl Solved<'_> {
    /// Voltage from `a` to `b`: at the guess and its change to the solution.
    fn across(&self, a: usize, b: usize) -> (f64, f64) {
        let at = |x: &[f64]| v_at(x, a) - v_at(x, b);
        let guess = at(self.guess);
        (guess, at(self.x) - guess)
    }

    /// Current `g * v(a, b)`.
    fn ohmic(&self, a: usize, b: usize, g: f64) -> f64 {
        g * (v_at(self.x, a) - v_at(self.x, b))
    }

    /// `function(terms)`, linear around the guess.
    fn linear(
        &self,
        terms: &[Term],
        function: &dyn Fn(&[f64]) -> f64,
        gradient: Option<&super::BehaviourGrad>,
        scratch: &mut Scratch,
    ) -> f64 {
        scratch.values.clear();
        let guess = terms.iter().map(|&c| self.ctl.value(self.guess, c, self.t));
        scratch.values.extend(guess);
        let mut amps =
            eval_with_gradient(&mut scratch.values, function, gradient, &mut scratch.grad);
        let at_guess = amps;
        for (k, &term) in terms.iter().enumerate() {
            let change = self.ctl.value(self.x, term, self.t) - scratch.values[k];
            if change != 0.0 {
                amps += partial(scratch, gradient.is_some(), k, function, at_guess) * change;
            }
        }
        amps
    }

    /// Transistor current `law` of collector or drain, base or gate, emitter or source, linear
    /// around the guess.
    fn transistor(&self, d: &Device, law: &dyn Fn(&[f64]) -> f64, scratch: &mut Scratch) -> f64 {
        let nodes = [d.a, d.c, d.b];
        if !self.exact {
            return self.linear(&nodes.map(Term::Node), law, None, scratch);
        }
        let mut v = nodes.map(|n| v_at(self.guess, n));
        let mut amps = law(&v);
        for (k, n) in nodes.into_iter().enumerate() {
            let (at, change) = (v[k], v_at(self.x, n) - v[k]);
            if change != 0.0 {
                // Central difference: its error is far below the change of the last iteration.
                const EPS: f64 = 1e-6;
                v[k] = at + EPS;
                let above = law(&v);
                v[k] = at - EPS;
                amps += (above - law(&v)) / (2.0 * EPS) * change;
                v[k] = at;
            }
        }
        amps
    }

    /// Currents into the terminals `a`, `b`, `c`, `d` of device `k`.
    pub(super) fn device(&self, k: usize, d: &Device, scratch: &mut Scratch) -> [f64; 4] {
        let through = |amps: f64| [amps, -amps, 0.0, 0.0];
        match d.kind() {
            Kind::R => through(self.ohmic(d.a, d.b, 1.0 / d.v)),
            Kind::C | Kind::Charge => through((self.cap)(k)),
            Kind::L | Kind::V | Kind::Bv => {
                through(self.ctl.value(self.x, Term::Current(k), self.t))
            }
            Kind::I => through(self.ctl.source(d, self.t)),
            Kind::D => {
                let (v, change) = self.across(d.a, d.b);
                let (amps, g) = diode_law(d, v);
                through(amps + g * change + self.ohmic(d.a, d.b, GMIN))
            }
            Kind::Led => {
                let (v, change) = self.across(d.a, d.b);
                let amps = d.led.amps(v) + d.led.siemens(v) * change;
                through(amps + self.ohmic(d.a, d.b, GMIN))
            }
            Kind::Bi => {
                let amps = self.linear(&d.terms, behaviour(d), d.fg.as_deref(), scratch);
                through(amps + self.ohmic(d.a, d.b, GMIN))
            }
            Kind::Sw => {
                let ohms = if (self.on)(k) { d.v } else { d.p };
                through(self.ohmic(d.a, d.b, 1.0 / ohms))
            }
            Kind::Nmos | Kind::Pmos => {
                let amps = self.transistor(d, &|v| mosfet_law(d, v), scratch);
                through(amps + self.ohmic(d.a, d.b, GMIN))
            }
            Kind::Npn | Kind::Pnp => {
                let law = |base: bool| move |v: &[f64]| bjt_terminal(d, v, base);
                let ce = self.transistor(d, &law(false), scratch) + self.ohmic(d.a, d.b, GMIN);
                let be = self.transistor(d, &law(true), scratch) + self.ohmic(d.c, d.b, GMIN);
                let bc = self.ohmic(d.c, d.a, GMIN);
                [ce - bc, -ce - be, be + bc, 0.0]
            }
            Kind::Drv => {
                let on = (self.on)(k);
                let high = self.ohmic(d.c, d.d, if on { 1.0 / d.v } else { GMIN });
                let low = self.ohmic(d.c, d.b, if on { GMIN } else { 1.0 / d.p });
                let input = self.ohmic(d.a, d.b, GMIN);
                [input, -input - low, high + low, -high]
            }
        }
    }

    /// Charge currents of the junctions `own` of a device into its terminals.
    fn charges(&self, own: &Range<usize>, d: &Device, junctions: &[Junction], sum: &mut [f64; 4]) {
        for (n, j) in own.clone().zip(&junctions[own.clone()]) {
            let (v, change) = self.across(j.a, j.b);
            let (q, farads) = junction_charge(j, v);
            let amps = (self.charge)(n, q) + self.rate * farads * change;
            let (anode, cathode) = junction_terminals(j, d.kind());
            sum[anode] += amps;
            sum[cathode] -= amps;
        }
    }

    /// Value of every pin current of `c` into `out`.
    pub(super) fn pins(&self, c: &Circuit, scratch: &mut Scratch, out: &mut Vec<f64>) {
        out.clear();
        for p in &c.pins {
            let mut total = 0.0;
            for (k, terminal, own) in &p.terminals {
                let d = &c.devices[*k];
                let mut amps = self.device(*k, d, scratch);
                self.charges(own, d, &c.junctions, &mut amps);
                total += amps[*terminal as usize];
            }
            out.push(total);
        }
    }
}

/// Terminals of anode and cathode: a diode's own, else base to emitter or collector.
pub(super) fn junction_terminals(j: &Junction, kind: Kind) -> (usize, usize) {
    match (j.role, kind) {
        ("be", Kind::Pnp) => (1, 2),
        ("be", _) => (2, 1),
        ("bc", Kind::Pnp) => (0, 2),
        ("bc", _) => (2, 0),
        _ => (0, 1),
    }
}

/// Numbers of the junctions of device `k`. They are in the order of the devices (LoHuWiKa#263).
fn junctions_of(junctions: &[Junction], k: usize) -> Range<usize> {
    junctions.partition_point(|j| j.part < k)..junctions.partition_point(|j| j.part <= k)
}

impl Circuit {
    /// Number of devices added so far; the last one has this index minus 1.
    #[must_use]
    pub fn devices(&self) -> usize {
        self.devices.len()
    }

    /// Names given to [`probe_terminals`](Self::probe_terminals), in order.
    pub fn terminal_probes(&self) -> impl Iterator<Item = &str> {
        self.pins.iter().map(|p| p.name.as_str())
    }

    /// Report the sum of the currents into `terminals` (device index, terminal) as `name`,
    /// after the columns of the other currents (LoHuWiKa#219). The equations stay as they
    /// are: all other columns keep their bits.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Terminal, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("a", "0", Waveform { low: 2.0, high: 2.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("a", "0", 100.0).unwrap();
    /// c.resistor("a", "0", 200.0).unwrap();
    /// c.probe_terminals("i(x1.p)", &[(1, Terminal::A), (2, Terminal::A)]).unwrap();
    /// let r = c.run(&Settings { stop: 1e-3, max_step: 1e-4, ..Settings::default() }).unwrap();
    /// assert_eq!(r.currents, ["i(x1.p)"]);
    /// assert!((r.samples.last().unwrap().amps[0] - 0.03).abs() < 1e-12);
    /// assert!(c.probe_terminals("i(x1.q)", &[(9, Terminal::A)]).is_err());
    /// ```
    ///
    /// # Errors
    /// Empty name, a name already used by a current, or a device index that does not exist.
    pub fn probe_terminals(&mut self, name: &str, terminals: &[(usize, Terminal)]) -> Result<()> {
        if name.is_empty() || self.current_names().iter().any(|n| n == name) {
            return invalid(format!("current probe needs a new name, got '{name}'"));
        }
        if let Some((k, _)) = terminals.iter().find(|(k, _)| *k >= self.devices.len()) {
            return invalid(format!("current probe {name}: no device {k}"));
        }
        self.pins.push(PinProbe {
            name: name.to_owned(),
            terminals: terminals
                .iter()
                .map(|&(k, terminal)| (k, terminal, junctions_of(&self.junctions, k)))
                .collect(),
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{BjtParams, DiodeParams};
    use super::*;

    /// LoHuWiKa#263: the search needs the junctions in the order of the devices.
    #[test]
    fn junctions_are_found_by_their_device() {
        let mut c = Circuit::new();
        let charged = DiodeParams {
            cjo: 1e-12,
            ..DiodeParams::default()
        };
        let bjt = BjtParams {
            cje: 1e-12,
            cjc: 1e-12,
            ..BjtParams::default()
        };
        c.diode_model("a", "0", &charged).expect("diode");
        c.resistor("a", "0", 1e3).expect("resistor");
        c.npn_model("a", "b", "0", &bjt).expect("npn");
        c.diode_model("a", "0", &DiodeParams::default())
            .expect("diode");
        c.diode_model("b", "0", &charged).expect("diode");
        assert!(c.junctions.windows(2).all(|j| j[0].part <= j[1].part));
        assert_eq!(c.junctions.len(), 4);
        for k in 0..=c.devices() {
            let found = junctions_of(&c.junctions, k);
            let all = c.junctions.iter().enumerate();
            let want = all.filter(|(_, j)| j.part == k).map(|(n, _)| n);
            assert!(found.eq(want), "device {k}");
        }
    }

    #[test]
    fn a_probe_needs_a_new_name_and_existing_devices() {
        let mut c = Circuit::new();
        c.resistor("a", "0", 1.0).expect("resistor");
        let mut add = |name: &str, k| {
            let r = c.probe_terminals(name, &[(k, Terminal::A)]);
            r.map_err(|e| e.message().to_owned())
        };
        assert_eq!(
            add("", 0),
            Err("current probe needs a new name, got ''".into())
        );
        assert_eq!(add("i(p)", 0), Ok(()));
        assert_eq!(
            add("i(p)", 0),
            Err("current probe needs a new name, got 'i(p)'".into())
        );
        assert_eq!(
            add("i(q)", 1),
            Err("current probe i(q): no device 1".into())
        );
        assert_eq!(c.terminal_probes().collect::<Vec<_>>(), ["i(p)"]);
    }

    #[test]
    fn junction_currents_go_to_the_terminals_of_their_role() {
        let j = |role| Junction {
            a: 1,
            b: 0,
            cj0: 0.0,
            vj: 1.0,
            m: 0.5,
            fc: 0.5,
            tt: 0.0,
            is: 1e-14,
            vt: 0.025,
            knee: 0.0,
            slope: 0.0,
            part: 0,
            role,
        };
        // Collector 0, emitter 1, base 2; anode first. A PNP has its junctions turned.
        for (role, kind, want) in [
            ("", Kind::D, (0, 1)),
            ("be", Kind::Npn, (2, 1)),
            ("be", Kind::Pnp, (1, 2)),
            ("bc", Kind::Npn, (2, 0)),
            ("bc", Kind::Pnp, (0, 2)),
        ] {
            assert_eq!(junction_terminals(&j(role), kind), want, "{role} {kind:?}");
        }
    }
}
