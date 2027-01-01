// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! New element values in an imported netlist, for runs of the same structure (LoHuWiKa#198).

use super::Simulation;
use crate::expr::parse_spice_number;
use crate::measure::Probe;
use crate::netlist::{FlatElement, FlatNetlist};

/// The element is an R, C or L: its first argument is its value.
fn has_value(e: &FlatElement) -> bool {
    matches!(e.kind, 'r' | 'c' | 'l')
}

/// Equal except for the value.
fn same_but_value(a: &FlatElement, b: &FlatElement) -> bool {
    let FlatElement {
        kind,
        name,
        path,
        local_name,
        nodes,
        pins,
        model,
        refs,
        args,
        expr_key,
        expr_text,
        expr,
        series_ohms,
        trace,
        loc,
    } = a;
    has_value(a)
        && !args.is_empty()
        && !b.args.is_empty()
        && args[1..] == b.args[1..]
        && *kind == b.kind
        && *name == b.name
        && *path == b.path
        && *local_name == b.local_name
        && *nodes == b.nodes
        && *pins == b.pins
        && *model == b.model
        && *refs == b.refs
        && *expr_key == b.expr_key
        && *expr_text == b.expr_text
        && *expr == b.expr
        && *series_ohms == b.series_ohms
        && *trace == b.trace
        && *loc == b.loc
}

/// The R, C and L whose value differs between `old` and `new`: index in
/// [`FlatNetlist::elements`] and new value. `None`: something else differs too.
///
/// ```
/// use lohuwika_spice::import::changed_values;
/// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
/// let flat = |r: &str| {
///     let text = format!("t\nV1 a 0 1\nR1 a 0 {r}\n.tran 1u 1m\n");
///     flatten(&read_spice_text(&text, ".", "x", &ReadOptions::default()), &FlattenOptions::default())
/// };
/// assert_eq!(changed_values(&flat("1k"), &flat("2k")), Some(vec![(1, 2e3)]));
/// ```
#[must_use]
pub fn changed_values(old: &FlatNetlist, new: &FlatNetlist) -> Option<Vec<(usize, f64)>> {
    let FlatNetlist {
        title,
        elements,
        models,
        directives,
        control,
        // Every use of a parameter is replaced by its value.
        global_params: _,
        files,
        report,
        parts,
        pins,
        board,
        temperature,
    } = old;
    let same = elements.len() == new.elements.len()
        && *title == new.title
        && *models == new.models
        && *directives == new.directives
        && *control == new.control
        && *files == new.files
        && *report == new.report
        && *parts == new.parts
        && *pins == new.pins
        && *board == new.board
        && *temperature == new.temperature;
    if !same {
        return None;
    }
    let mut out = Vec::new();
    for (k, (a, b)) in elements.iter().zip(&new.elements).enumerate() {
        if a != b {
            if !same_but_value(a, b) {
                return None;
            }
            out.push((k, parse_spice_number(&b.args[0])?));
        }
    }
    Some(out)
}

/// A value of the netlist that can change while it runs (LoHuWiKa#074).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Param(Place);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Place {
    /// R, C or L: index in [`FlatNetlist::elements`].
    Element(usize),
    /// Device of a source.
    Source(usize),
}

impl Param {
    /// It has to be above 0.
    #[must_use]
    pub fn positive(self) -> bool {
        matches!(self.0, Place::Element(_))
    }
}

impl Simulation {
    /// The parameter `key` of `element` of the netlist `flat`: `r`, `c` or `l` of a resistor,
    /// capacitor or inductor, `dc` of a voltage or current source with a constant value. `None`
    /// for everything else, also for coupled and saturating inductors.
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    /// let deck = read_spice_text("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n", ".", "x", &ReadOptions::default());
    /// let flat = flatten(&deck, &FlattenOptions::default());
    /// let mut sim = build_simulation(&flat, &ImportOptions::default()).expect("valid netlist");
    /// let r1 = sim.param(&flat, "R1", "r").expect("a resistor");
    /// assert!(sim.set_param(r1, 2e3) && !sim.set_param(r1, 0.0));
    /// assert_eq!(sim.param_value(r1), Some(2e3));
    /// assert_eq!(sim.param(&flat, "R1", "c"), None);
    /// ```
    #[must_use]
    pub fn param(&self, flat: &FlatNetlist, element: &str, key: &str) -> Option<Param> {
        let (name, key) = (element.to_ascii_lowercase(), key.to_ascii_lowercase());
        let found = if key == "dc" {
            Param(Place::Source(self.sources.get(&name)?.0))
        } else {
            let k = flat.elements.iter().position(|e| e.name == name)?;
            let own = has_value(&flat.elements[k]) && key == flat.elements[k].kind.to_string();
            Param(Place::Element(own.then_some(k)?))
        };
        self.param_value(found).map(|_| found)
    }

    /// The value of `param` now, as in the netlist.
    #[must_use]
    pub fn param_value(&self, param: Param) -> Option<f64> {
        match param.0 {
            Place::Element(k) => {
                let valued = self.valued.get(k)?.as_ref()?;
                Some(self.circuit.value(valued.device)? / valued.factor)
            }
            Place::Source(device) => self.circuit.value(device),
        }
    }

    /// Change `param`. `false`: not possible, nothing changed.
    #[must_use]
    pub fn set_param(&mut self, param: Param, value: f64) -> bool {
        match param.0 {
            Place::Element(k) => self.set_values(&[(k, value)]),
            Place::Source(device) => self.circuit.set_source(device, value).is_ok(),
        }
    }

    /// Give the R, C and L of the netlist new values, `(index in FlatNetlist::elements, value)`,
    /// as if it had been imported with them. `false`: not possible, for example a value of 0;
    /// nothing changed, the netlist needs a new import.
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    /// let deck = read_spice_text("t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n", ".", "x", &ReadOptions::default());
    /// let flat = flatten(&deck, &FlattenOptions::default());
    /// let mut sim = build_simulation(&flat, &ImportOptions::default()).expect("valid netlist");
    /// assert!(sim.set_values(&[(1, 2e3)]));
    /// assert!(!sim.set_values(&[(1, 0.0)]));
    /// assert!(!sim.set_values(&[(0, 2.0)]), "a source");
    /// ```
    #[must_use]
    pub fn set_values(&mut self, values: &[(usize, f64)]) -> bool {
        let device = |k: usize| self.valued.get(k).and_then(Option::as_ref);
        let usable = |v: f64| v > 0.0 && v.is_finite();
        let good =
            |&(k, v): &(usize, f64)| device(k).is_some_and(|d| usable(v) && usable(v * d.factor));
        if !values.iter().all(good) {
            return false;
        }
        for &(k, v) in values {
            let Some(valued) = &self.valued[k] else {
                continue;
            };
            let v = v * valued.factor;
            if self.circuit.set_value(valued.device, v).is_err() {
                return false;
            }
            if let Some(r) = valued
                .resistor
                .as_ref()
                .and_then(|n| self.resistors.get_mut(n))
            {
                r.2 = v;
            }
        }
        // The current of a resistor in a measurement has its resistance.
        let specs = self.measures.iter_mut().flat_map(|m| m.spec.signals_mut());
        for sig in specs.chain(self.ffts.iter_mut().map(|f| &mut f.sig)) {
            if let Probe::Resistor(_, _, ohms) = &mut sig.probe {
                if let Some(r) = sig.nets.first().and_then(|n| self.resistors.get(n)) {
                    *ohms = r.2;
                }
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

    fn flat(body: &str) -> FlatNetlist {
        let text = format!("t\n{body}\n.tran 1u 1m\n");
        let deck = read_spice_text(&text, ".", "x", &ReadOptions::default());
        flatten(&deck, &FlattenOptions::default())
    }

    #[test]
    fn anything_but_a_new_r_c_or_l_value_needs_a_new_import() {
        let old = flat("V1 a 0 1\nR1 a 0 1k");
        assert_eq!(changed_values(&old, &old), Some(Vec::new()));
        for body in [
            // A source value, a node, a kind of value, an element more.
            "V1 a 0 2\nR1 a 0 1k",
            "V1 a 0 1\nR1 a b 1k",
            "V1 a 0 1\nC1 a 0 1k",
            "V1 a 0 1\nR1 a 0 1k tc1=1",
            "V1 a 0 1\nR1 a 0 1k\nR2 a 0 1k",
        ] {
            assert_eq!(changed_values(&old, &flat(body)), None, "{body}");
        }
    }
}
