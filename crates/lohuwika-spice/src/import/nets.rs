// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! DC connectivity of the nets: nets without a DC path to ground are reported by name.

use std::collections::BTreeMap;

use super::diagnostic::{Diagnostic, ImportError, Result};
use super::Importer;
use crate::netlist::{FlatElement, ReportKind, SourceLoc};

/// Ground names as the circuit treats them.
pub(crate) fn is_ground(n: &str) -> bool {
    n == "0" || n == "gnd"
}

/// Union-find over the nets joined by a DC path.
#[derive(Default)]
pub(crate) struct NetGraph {
    parent: BTreeMap<String, String>,
    first_use: BTreeMap<String, SourceLoc>,
    /// Nets in order of first use.
    order: Vec<String>,
}

impl NetGraph {
    /// Union-find root of net `n` (ground nets map to `"0"`).
    fn root(&self, n: &str) -> String {
        let mut r = if is_ground(n) {
            "0".to_owned()
        } else {
            n.to_owned()
        };
        while let Some(p) = self.parent.get(&r) {
            if *p == r {
                break;
            }
            r = p.clone();
        }
        r
    }

    /// Join the nets `a` and `b`; ground stays the root of its set.
    pub(crate) fn join(&mut self, a: &str, b: &str) {
        let ra = self.root(a);
        let rb = self.root(b);
        if ra == rb {
            return;
        }
        if rb == "0" {
            self.parent.insert(ra, rb);
        } else {
            self.parent.insert(rb, ra);
        }
    }

    /// Record the use of net `n` at `loc`.
    pub(crate) fn touch(&mut self, n: &str, loc: &SourceLoc) {
        if is_ground(n) || self.first_use.contains_key(n) {
            return;
        }
        if !self.parent.contains_key(n) {
            self.parent.insert(n.to_owned(), n.to_owned());
        }
        self.order.push(n.to_owned());
        self.first_use.insert(n.to_owned(), loc.clone());
    }

    /// Record the nets of `e` and the DC paths it provides. Current sources, the MOSFET
    /// gate and the control inputs of E/G/S provide none; everything else connects its
    /// terminals (capacitors included: the operating point is solved with them).
    pub(super) fn connect(&mut self, e: &FlatElement) {
        for n in &e.nodes {
            self.touch(n, &e.loc);
        }
        let nodes = &e.nodes;
        match e.kind {
            // Current sources are no DC path.
            'i' | 'f' => {}
            // drain-source; gate and bulk carry no DC current
            'm' if nodes.len() >= 3 => self.join(&nodes[0], &nodes[2]),
            'q' if nodes.len() >= 3 => {
                self.join(&nodes[0], &nodes[1]);
                self.join(&nodes[1], &nodes[2]);
            }
            // Two-terminal elements and the outputs of S, E, G, B (controls are not paths).
            _ if nodes.len() >= 2 => self.join(&nodes[0], &nodes[1]),
            _ => {}
        }
    }

    /// Groups of connected nets without a DC path to ground, in order of first use.
    pub(crate) fn floating(&self) -> Vec<Vec<String>> {
        let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut order: Vec<String> = Vec::new();
        for n in &self.order {
            let r = self.root(n);
            if r == "0" {
                continue;
            }
            if !groups.contains_key(&r) {
                order.push(r.clone());
            }
            groups.entry(r).or_default().push(n.clone());
        }
        order.iter().filter_map(|r| groups.remove(r)).collect()
    }

    /// Nets without any DC path to ground make the MNA matrix singular: name them.
    pub(super) fn check_floating(&self) -> Result<()> {
        let mut errors = Vec::new();
        for g in self.floating() {
            let names = g
                .iter()
                .map(|n| format!("'{n}'"))
                .collect::<Vec<_>>()
                .join(", ");
            let loc = &self.first_use[&g[0]];
            let subject = if g.len() == 1 {
                format!("node {names} has")
            } else {
                format!("nodes {names} have")
            };
            errors.push(Diagnostic::new(
                loc,
                format!("{subject} no DC path to ground (floating)"),
            ));
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ImportError::new(errors))
        }
    }

    /// True when `net` is ground or was used by an element (valid `.ic` target).
    pub(super) fn knows(&self, net: &str) -> bool {
        is_ground(net) || self.first_use.contains_key(net)
    }
}

impl Importer<'_> {
    /// Every `unsupported` report entry becomes one diagnostic; the others are warnings.
    pub(super) fn check_report(&mut self) -> Result<()> {
        let mut errors = Vec::new();
        for r in &self.net.report {
            let who = if r.element.is_empty() {
                &r.feature
            } else {
                &r.element
            };
            // A coded reason (`E0500: ...`, LoHuWiKa#216) stands alone: `error E0500: ...`.
            let coded = r.reason.as_bytes().get(..6).is_some_and(|m| {
                m[0] == b'E' && m[1..5].iter().all(u8::is_ascii_digit) && m[5] == b':'
            });
            let msg = if who.is_empty() || coded {
                r.reason.clone()
            } else {
                format!("{who}: {}", r.reason)
            };
            let d = Diagnostic {
                file: r.file.clone(),
                line: r.line,
                message: msg,
            };
            if r.kind == ReportKind::Unsupported {
                errors.push(d);
            } else {
                self.sim.warnings.push(d);
            }
        }
        // LoHuWiKa#178: `.board` and `coil=`.
        let board = &self.net.board;
        errors.extend(board.errors.iter().cloned());
        self.sim.warnings.extend(board.warnings.iter().cloned());
        self.sim.notices.extend(board.notices.iter().cloned());
        self.sim.board_notices.clone_from(&board.notices);
        self.sim.board_sum.clone_from(&board.sum);
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ImportError::new(errors))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn graph(uses: &[&str], joins: &[(&str, &str)]) -> NetGraph {
        let mut g = NetGraph::default();
        for n in uses {
            g.touch(n, &SourceLoc::default());
        }
        for (a, b) in joins {
            g.join(a, b);
        }
        g
    }

    #[test]
    fn a_path_over_any_number_of_nets_reaches_ground() {
        let g = graph(&["a", "b", "c"], &[("a", "b"), ("b", "c"), ("c", "gnd")]);
        assert!(g.floating().is_empty());
        // Ground stays the root, whichever side it is joined from.
        let g = graph(&["a", "b"], &[("0", "a"), ("b", "a")]);
        assert!(g.floating().is_empty());
    }

    #[test]
    fn floating_nets_are_grouped_in_the_order_of_their_first_use() {
        let g = graph(&["x", "a", "y", "z"], &[("y", "x"), ("z", "0")]);
        assert_eq!(g.floating(), [vec!["x", "y"], vec!["a"]]);
    }

    #[test]
    fn only_ground_and_used_nets_are_known() {
        let g = graph(&["a"], &[]);
        for n in ["a", "0", "gnd"] {
            assert!(g.knows(n), "{n}");
        }
        assert!(!g.knows("b"));
    }
}
