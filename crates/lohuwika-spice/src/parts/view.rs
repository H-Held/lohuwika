// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Results as the user sees them: helper nets hidden, signals as own columns at the end.

use lohuwika_core::sim::circuit::{Circuit, OperatingPoint, SimResult};

use super::expand::{is_hidden, Plan, SignalColumn};

/// Mapping of the solver result of a circuit with library parts to the result columns.
/// Measurements use the solver result, not this view.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PartView {
    signals: Vec<SignalColumn>,
    /// Net and the net it is shorted to.
    aliases: Vec<(String, String)>,
}

impl PartView {
    pub(crate) fn new(plan: &Plan, circuit: &Circuit) -> Self {
        Self {
            signals: plan.signals.clone(),
            aliases: circuit
                .alias_nets()
                .filter(|n| !is_hidden(n))
                .map(|n| (n.to_owned(), circuit.canonical(n).to_owned()))
                .collect(),
        }
    }

    /// Names of the result columns of a circuit with the nets `nodes` and `currents`, and for
    /// each the column of a solver row (`0` is the time) (LoHuWiKa#195).
    #[must_use]
    pub fn columns(&self, nodes: &[String], currents: &[String]) -> (SimResult, Vec<usize>) {
        // The row number of every column as its value: [`PartView::result`] only chooses.
        let number = |k: usize| k as f64;
        let row = SimResult {
            nodes: nodes.to_vec(),
            currents: currents.to_vec(),
            samples: vec![lohuwika_core::sim::circuit::Sample {
                time: 0.0,
                volts: (0..nodes.len()).map(number).collect(),
                amps: (nodes.len()..nodes.len() + currents.len())
                    .map(number)
                    .collect(),
            }],
            ..SimResult::default()
        };
        let mut names = self.result(&row);
        let from = names
            .samples
            .drain(..)
            .flat_map(|s| {
                let volts = s.volts.into_iter().skip(1);
                std::iter::once(0.0).chain(volts).chain(s.amps)
            })
            .map(|v| v as usize)
            .collect();
        (names, from)
    }

    /// `r` with the node columns (shorted nets after the others), the current columns, then
    /// one `s(<instance>.<signal>)` column per signal.
    #[must_use]
    pub fn result(&self, r: &SimResult) -> SimResult {
        let at = |net: &str| r.nodes.iter().position(|n| n == net).unwrap_or(0);
        let mut nodes: Vec<usize> = (0..r.nodes.len())
            .filter(|&k| !is_hidden(&r.nodes[k]))
            .collect();
        let mut names: Vec<String> = nodes.iter().map(|&k| r.nodes[k].clone()).collect();
        for (net, target) in &self.aliases {
            nodes.push(at(target));
            names.push(net.clone());
        }
        let signals: Vec<usize> = self.signals.iter().map(|s| at(&s.net)).collect();
        let mut out = SimResult {
            samples: Vec::with_capacity(r.samples.len()),
            ..SimResult::default()
        };
        out.nodes = names;
        let amps: Vec<usize> = (0..r.currents.len())
            .filter(|&k| !is_hidden(&r.currents[k]))
            .collect();
        out.currents = amps.iter().map(|&k| r.currents[k].clone()).collect();
        out.currents
            .extend(self.signals.iter().map(|s| s.net.clone()));
        for s in &r.samples {
            let mut t = lohuwika_core::sim::circuit::Sample {
                time: s.time,
                volts: nodes.iter().map(|&k| s.volts[k]).collect(),
                amps: amps.iter().map(|&k| s.amps[k]).collect(),
            };
            t.amps.extend(signals.iter().map(|&k| s.volts[k]));
            out.samples.push(t);
        }
        out
    }

    /// Unit of the column `s(<instance>.<signal>)` (LoHuWiKa#013).
    #[must_use]
    pub fn signal_unit(&self, column: &str) -> Option<&str> {
        let signal = self.signals.iter().find(|s| s.net == column)?;
        Some(&signal.unit)
    }

    /// Operating point without helper nets, and the signals as `(name, value, unit)`.
    #[must_use]
    pub fn operating_point(
        &self,
        op: &OperatingPoint,
    ) -> (OperatingPoint, Vec<(String, f64, String)>) {
        let value = |net: &str| {
            let hit = op.voltages.iter().find(|(n, _)| n == net);
            hit.map_or(0.0, |(_, v)| *v)
        };
        let mut shown = op.clone();
        shown.voltages.retain(|(n, _)| !is_hidden(n));
        shown.currents.retain(|(n, _)| !is_hidden(n));
        for (net, target) in &self.aliases {
            shown.voltages.push((net.clone(), value(target)));
        }
        let signals = self
            .signals
            .iter()
            .map(|s| (s.net.clone(), value(&s.net), s.unit.clone()))
            .collect();
        (shown, signals)
    }
}
