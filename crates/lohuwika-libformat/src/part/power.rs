// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[power]`, `[[power_states]]` and `[[peaks]]` (SPEC section 13.5, LoHuWiKa#106): supply
//! current of a part per power state, and short current peaks.

use std::collections::BTreeSet;

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};

use super::checker::{array_of_tables, PartChecker};

/// Values of `shape` in `[[peaks]]`.
pub const PEAK_SHAPES: &[&str] = &["triangle", "pulse", "burst"];

/// Longest `domain` and `state` in bytes, as in the protocol message `power`.
const NAME_MAX: usize = 32;

/// Shortest `width_s` (per triangle of a burst): the engine counts in whole picoseconds.
const WIDTH_MIN: f64 = 1e-9;

impl PartChecker<'_> {
    /// Check the three tables of the part file `root`.
    pub(crate) fn check_power(&mut self, root: &Table) {
        let states = array_of_tables(root, "power_states")
            .and_then(Node::as_array)
            .unwrap_or_default();
        let peaks = array_of_tables(root, "peaks")
            .and_then(Node::as_array)
            .unwrap_or_default();
        match root.get("power").and_then(Node::as_table) {
            Some(t) => self.check_power_nodes(t),
            None => {
                let first = states.first().or(peaks.first()).and_then(Node::as_table);
                if let Some(t) = first {
                    let loc = self.ctx.at_table(t);
                    self.ctx.report(
                        "E0005",
                        loc,
                        "`[[power_states]]` and `[[peaks]]` need the table `[power]`",
                        "add `[power]` with `nodes = [\"<supply pin>\", \"<ground pin>\"]`",
                        1,
                    );
                }
            }
        }
        let mut known: BTreeSet<(&str, &str)> = BTreeSet::new();
        let mut default: BTreeSet<&str> = BTreeSet::new();
        for t in states.iter().filter_map(Node::as_table) {
            let where_ = "[[power_states]]";
            self.ctx.keys(
                t,
                where_,
                &[
                    req("domain", VT::String),
                    req("state", VT::String),
                    req("current_a", VT::Value),
                    opt("clock_scaling_a_per_mhz", VT::Number),
                    opt("clock_hz", VT::Value),
                    opt("default", VT::Bool),
                    opt("description", VT::String),
                ],
                &[],
            );
            self.nonnegative_quantity(t, "current_a", "A", where_);
            self.nonnegative_quantity(t, "clock_scaling_a_per_mhz", "A", where_);
            self.positive_quantity(t, "clock_hz", "Hz", where_);
            let Some((domain, state)) = self.power_pair(t, where_) else {
                continue;
            };
            if !known.insert((domain, state)) {
                let text = format!("state `{state}` of domain `{domain}` given twice");
                self.at_key(t, "state", "E0013", text, "keep one entry per pair");
            }
            let is_default = t.get("default").and_then(Node::as_bool) == Some(true);
            if is_default && !default.insert(domain) {
                let text = format!("domain `{domain}` has two default states");
                self.at_key(t, "default", "E0013", text, "keep one `default = true`");
            }
        }
        for t in peaks.iter().filter_map(Node::as_table) {
            self.check_peak(t, &known);
        }
    }

    fn check_power_nodes(&mut self, t: &Table) {
        let keys = [req("nodes", VT::ArrayOfStrings)];
        self.ctx.keys(t, "[power]", &keys, &[]);
        let Some(nodes) = t.get("nodes").and_then(Node::as_array) else {
            return;
        };
        if nodes.len() != 2 {
            let hint = "the current flows from the first pin into the part and out of the second";
            let text = format!("`nodes` in [power] needs 2 pins, found {}", nodes.len());
            self.at_key(t, "nodes", "E0042", text, hint);
        } else if let (Some(a), Some(b)) = (nodes[0].as_str(), nodes[1].as_str()) {
            if a == b {
                let hint = "the current would flow in a circle and not from the supply";
                let text = format!("`nodes` in [power] needs 2 different pins, found `{a}` twice");
                self.at_key(t, "nodes", "E0042", text, hint);
            }
        }
        for n in nodes {
            let Some(name) = n.as_str() else { continue };
            if !self.info.pins.iter().any(|p| p == name) {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                let text = format!("unknown pin `{name}` in [power]");
                let hint = format!("pins: {}", self.info.pins.join(", "));
                self.ctx.report("E0040", loc, text, hint, len);
            }
        }
    }

    fn check_peak(&mut self, t: &Table, known: &BTreeSet<(&str, &str)>) {
        let where_ = "[[peaks]]";
        self.ctx.keys(
            t,
            where_,
            &[
                opt("domain", VT::String),
                opt("state", VT::String),
                req("shape", VT::String),
                req("peak_a", VT::Value),
                req("width_s", VT::Value),
                opt("repetition_hz", VT::Value),
                opt("count", VT::Int),
                opt("description", VT::String),
            ],
            &[],
        );
        let shape = self.ctx.choice(t, "shape", PEAK_SHAPES, where_);
        self.positive_quantity(t, "peak_a", "A", where_);
        let width = self.positive_quantity(t, "width_s", "s", where_);
        let rate = self.positive_quantity(t, "repetition_hz", "Hz", where_);
        let count = t.get("count").and_then(Node::as_f64);
        match (shape.as_deref(), count) {
            (Some("burst"), None) => {
                let text = "missing required key `count` in [[peaks]] with shape `burst`";
                let hint = "add the number of peaks in `width_s`";
                self.at_key(t, "shape", "E0005", text.to_owned(), hint);
            }
            (Some("burst"), Some(n)) if !(1.0..=10_000.0).contains(&n) => {
                let text = "`count` in [[peaks]] must be from 1 to 10000";
                self.at_key(t, "count", "E0033", text.to_owned(), "");
            }
            (Some(s), Some(_)) if s != "burst" => {
                let text = format!("key `count` is not allowed in [[peaks]] with shape `{s}`");
                self.at_key(
                    t,
                    "count",
                    "E0004",
                    text,
                    "`count` belongs to shape `burst`",
                );
            }
            _ => {}
        }
        if let Some(w) = width {
            if w < WIDTH_MIN * count.unwrap_or(1.0).max(1.0) {
                let text = "`width_s` in [[peaks]] must be at least 1 ns per peak";
                self.at_key(t, "width_s", "E0033", text.to_owned(), "");
            } else if rate.is_some_and(|r| w * r > 1.0) {
                let text = "`width_s` in [[peaks]] is longer than the time between two peaks";
                let hint = "width_s * repetition_hz must not be above 1";
                self.at_key(t, "width_s", "E0033", text.to_owned(), hint);
            }
        }
        match (t.contains("domain"), t.contains("state")) {
            (false, false) => {}
            (true, true) => {
                let Some((domain, state)) = self.power_pair(t, where_) else {
                    return;
                };
                if !known.contains(&(domain, state)) {
                    let text = format!("no `[[power_states]]` entry `{domain}` / `{state}`");
                    let hint = "peaks belong to a state of the part; leave out both keys for peaks that are always there";
                    self.at_key(t, "state", "E0100", text, hint);
                }
            }
            (has_domain, _) => {
                let (there, missing) = if has_domain {
                    ("domain", "state")
                } else {
                    ("state", "domain")
                };
                let text = format!("missing key `{missing}` in [[peaks]] with `{there}`");
                self.at_key(t, there, "E0005", text, "give both or none");
            }
        }
    }

    /// `domain` and `state`, each 1 to 32 bytes (E0012).
    fn power_pair<'t>(&mut self, t: &'t Table, where_: &str) -> Option<(&'t str, &'t str)> {
        let mut pair = ["", ""];
        for (slot, key) in pair.iter_mut().zip(["domain", "state"]) {
            *slot = t.get(key).and_then(Node::as_str)?;
            if slot.is_empty() || slot.len() > NAME_MAX {
                let text = format!("`{key}` in {where_} must have 1 to {NAME_MAX} bytes");
                self.at_key(
                    t,
                    key,
                    "E0012",
                    text,
                    "the protocol message `power` has this limit",
                );
                return None;
            }
        }
        Some((pair[0], pair[1]))
    }

    /// Report at the value of `key`.
    fn at_key(&mut self, t: &Table, key: &str, code: &str, text: String, hint: &str) {
        let Some(n) = t.get(key) else { return };
        let loc = self.ctx.at(n);
        let len = self.ctx.value_len(n);
        self.ctx.report(code, loc, text, hint, len);
    }
}

#[cfg(test)]
mod tests;
