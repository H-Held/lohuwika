// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Which fuses blew in a run (LoHuWiKa#038), read from the result rows of parts with `[fuse]`.

use lohuwika_core::sim::circuit::Circuit;
use lohuwika_libformat::part::def::PartDef;
use lohuwika_libformat::util::fmt_g;

/// Variables of the state machine: blown, and time, current and temperature of the event.
const VARIABLES: [&str; 4] = ["blown", "t_blow", "i_blow", "temp_blow"];

/// A fuse of the circuit.
#[derive(Debug, Clone, PartialEq)]
pub struct FuseWatch {
    /// Reference, for example `F1` for the instance `XF1`.
    pub reference: String,
    /// Result nets of the [`VARIABLES`].
    nets: [String; 4],
}

impl FuseWatch {
    /// The instance `path` of `def`; `None`: no fuse, or one that does not say when it blows.
    pub(crate) fn new(def: &PartDef, path: &str) -> Option<Self> {
        def.fuse.as_ref()?;
        let machine = def.model.state_machine.as_ref()?;
        let has = |name: &str| machine.variables.iter().any(|(n, _)| n == name);
        VARIABLES.iter().all(|n| has(n)).then(|| Self {
            reference: reference(path),
            nets: VARIABLES.map(|n| format!("s({path}.{n})")),
        })
    }
}

/// `F1` for `xf1`, `X2.F1` for `x2.xf1`: without the X of an instance in SPICE when a letter
/// follows.
fn reference(path: &str) -> String {
    let short = |name: &str| {
        let rest = name.strip_prefix(['x', 'X']);
        let rest = rest.filter(|r| r.starts_with(|c: char| c.is_ascii_alphabetic()));
        rest.unwrap_or(name).to_ascii_uppercase()
    };
    path.split('.').map(short).collect::<Vec<_>>().join(".")
}

/// Watches the rows of a run for fuses that blow.
#[derive(Debug)]
pub struct FuseCheck<'a>(Vec<Seen<'a>>);

#[derive(Debug)]
struct Seen<'a> {
    fuse: &'a FuseWatch,
    /// Column per net of the fuse.
    columns: [usize; 4],
    /// Time, current and temperature of the event.
    event: Option<[f64; 3]>,
}

impl<'a> FuseCheck<'a> {
    /// Check for rows of `circuit`: time, node voltages, currents.
    #[must_use]
    pub fn new(fuses: &'a [FuseWatch], circuit: &Circuit) -> Self {
        let nodes = circuit.node_names();
        let column = |net: &String| nodes.iter().position(|n| n == circuit.canonical(net));
        let seen = fuses.iter().filter_map(|fuse| {
            let [a, b, c, d] = fuse.nets.each_ref().map(column);
            Some(Seen {
                fuse,
                columns: [a?, b?, c?, d?],
                event: None,
            })
        });
        Self(seen.collect())
    }

    /// The circuit has no fuse.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The next row.
    pub fn row(&mut self, row: &[f64]) {
        for s in &mut self.0 {
            let [blown, rest @ ..] = s.columns;
            if s.event.is_none() && row[blown] > 0.5 {
                s.event = Some(rest.map(|k| row[k]));
            }
        }
    }

    /// The run starts again.
    pub fn restart(&mut self) {
        self.0.iter_mut().for_each(|s| s.event = None);
    }

    /// One line per blown fuse, in the order of the events.
    #[must_use]
    pub fn finish(self) -> Vec<String> {
        let blown = self.0.into_iter().filter_map(|s| Some((s.fuse, s.event?)));
        let mut blown: Vec<_> = blown.collect();
        blown.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
        let line = |(fuse, [t, i, temp]): (&FuseWatch, [f64; 3])| {
            format!(
                "fuse {} blew at t = {} s, I = {} A, T_element = {} °C",
                fuse.reference,
                digits6(t),
                digits6(i),
                digits6(temp)
            )
        };
        blown.into_iter().map(line).collect()
    }
}

/// `x` with 6 significant digits.
fn digits6(x: f64) -> String {
    fmt_g(format!("{x:.5e}").parse().unwrap_or(x))
}

#[cfg(test)]
mod tests {
    use super::reference;

    #[test]
    fn references_of_instances() {
        assert_eq!(reference("xf1"), "F1");
        assert_eq!(reference("x2.xf1"), "X2.F1");
        assert_eq!(reference("x1"), "X1");
    }
}
