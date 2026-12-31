// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Model sections that describe behaviour: `[[model.signals]]`,
//! `[[model.outputs]]`, `[[model.branches]]` and `[model.noise]`.

use std::collections::BTreeMap;

use crate::ctx::{opt, req, KeySpec, VT};
use crate::toml::{Node, Table};
use crate::units::{is_known_unit, known_units};
use crate::util::{join_quoted, suggestion_hint};

use super::checker::{ExprKind, PartChecker};

const NOISE_KEYS: [&str; 18] = [
    "density",
    "bandwidth",
    "f_min",
    "f_max",
    "amplitude",
    "rate",
    "duration",
    "rise_time",
    "decay_time",
    "frequency",
    "shape",
    "offset",
    "phase",
    "peak",
    "delay",
    "interval",
    "count",
    "seed",
];

/// Keys of each noise type: (required, optional).
fn noise_type_keys(ty: &str) -> Option<(&'static [&'static str], &'static [&'static str])> {
    Some(match ty {
        "white" => (&["density", "bandwidth"], &["seed"]),
        "pink" => (&["density", "f_min", "f_max"], &["seed"]),
        "burst" => (&["amplitude", "rate", "duration"], &["seed", "rise_time"]),
        "ripple" => (&["amplitude", "frequency"], &["shape", "offset", "phase"]),
        "esd" => (
            &["peak", "rise_time", "decay_time"],
            &["delay", "interval", "count"],
        ),
        _ => return None,
    })
}

impl PartChecker<'_> {
    pub(crate) fn check_signals(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        for (i, n) in a.iter().enumerate() {
            let Some(s) = n.as_table() else { continue };
            let mut where_ = format!("[[model.signals]] entry {}", i + 1);
            self.ctx.keys(
                s,
                &where_,
                &[
                    req("name", VT::String),
                    req("expr", VT::String),
                    opt("tau", VT::Value),
                    opt("min", VT::Value),
                    opt("max", VT::Value),
                    opt("unit", VT::String),
                    opt("description", VT::String),
                ],
                &[],
            );
            if let Some(name) = self.check_lower_name(s, &where_, true) {
                where_ = format!("signal `{name}`");
                self.define_value_name(&name, "signal", s);
            }
            if let Some(u) = s.get("unit").filter(|u| u.is_string()) {
                let us = u.as_str().unwrap_or_default();
                if !is_known_unit(us) {
                    let loc = self.ctx.at(u);
                    let len = self.ctx.value_len(u);
                    let hint = suggestion_hint(us, &known_units(), "units", 10);
                    self.ctx.report(
                        "E0030",
                        loc,
                        format!("unknown unit `{us}` in {where_}"),
                        hint,
                        len,
                    );
                }
            }
            let tau = self.value(s, "tau", "s", true, &where_, ExprKind::Normal);
            if tau.ok && !tau.is_expr && tau.num <= 0.0 {
                if let Some(tn) = s.get("tau") {
                    let loc = self.ctx.at(tn);
                    let len = self.ctx.value_len(tn);
                    self.ctx.report(
                        "E0033",
                        loc,
                        format!("`tau` of {where_} must be positive"),
                        "remove `tau` for an unfiltered signal",
                        len,
                    );
                }
            }
            self.check_state_limit(s, &where_);
            self.expression(s, "expr", &where_, ExprKind::Normal);
        }
    }

    /// `min` and `max` of a signal: limits of its low-pass state (LoHuWiKa#150).
    fn check_state_limit(&mut self, s: &Table, where_: &str) {
        let Some(first) = ["min", "max"].into_iter().find(|k| s.contains(k)) else {
            return;
        };
        let (loc, len) = self.place(s, first);
        if self.old_format {
            self.ctx.report(
                "E0003",
                loc.clone(),
                format!("`{first}` of {where_} needs format_version `0.2`"),
                "write `format_version = \"0.2\"` at the top of the file",
                len,
            );
        }
        if !s.contains("tau") {
            self.ctx.report(
                "E0004",
                loc,
                format!("`{first}` of {where_} needs `tau`: there is no state to limit"),
                "add `tau`, or use `limit()` in `expr`",
                len,
            );
        }
        let unit = self.ctx.str(s, "unit").unwrap_or_else(|| "1".to_owned());
        let unit = if is_known_unit(&unit) {
            unit.as_str()
        } else {
            "*"
        };
        let min = self.value(s, "min", unit, true, where_, ExprKind::Normal);
        let max = self.value(s, "max", unit, true, where_, ExprKind::Normal);
        if min.ok && max.ok && !min.is_expr && !max.is_expr && min.num > max.num {
            let (loc, len) = self.place(s, "min");
            self.ctx.report(
                "E0034",
                loc,
                format!("`min` of {where_} is above its `max`"),
                "check the order of the two limits",
                len,
            );
        }
    }

    pub(crate) fn check_outputs(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        for (i, n) in a.iter().enumerate() {
            let Some(o) = n.as_table() else { continue };
            let mut where_ = format!("[[model.outputs]] entry {}", i + 1);
            self.ctx.keys(
                o,
                &where_,
                &[
                    req("name", VT::String),
                    req("source", VT::String),
                    req("nodes", VT::Array),
                    req("expr", VT::String),
                    opt("r_out", VT::Value),
                    opt("ron", VT::Value),
                    opt("roff", VT::Value),
                    opt("feature", VT::String),
                    opt("description", VT::String),
                ],
                &[],
            );
            if let Some(name) = self.check_lower_name(o, &where_, false) {
                where_ = format!("output `{name}`");
                if !self.components.insert(name.clone()) {
                    if let Some(nn) = o.get("name") {
                        let loc = self.ctx.at(nn);
                        let len = self.ctx.value_len(nn);
                        self.ctx.report(
                            "E0013",
                            loc,
                            format!("name `{name}` is used twice"),
                            "elements, outputs and branches share one namespace",
                            len,
                        );
                    }
                }
            }
            let src = self
                .ctx
                .choice(o, "source", &["voltage", "current", "switch"], &where_);
            self.check_nodes_array(o, "nodes", &where_, 2, 2, "first second");
            self.feature_ref(o, "feature");
            if let Some(src) = src.as_deref() {
                if src != "voltage" && o.contains("r_out") {
                    let loc = self.ctx.key_at(o, "r_out");
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `r_out` is not allowed for {where_} with source `{src}`"),
                        "`r_out` is only used with source = \"voltage\"",
                        5,
                    );
                }
                for k in ["ron", "roff"] {
                    if src != "switch" && o.contains(k) {
                        let loc = self.ctx.key_at(o, k);
                        self.ctx.report(
                            "E0004",
                            loc,
                            format!("key `{k}` is not allowed for {where_} with source `{src}`"),
                            "`ron` and `roff` are only used with source = \"switch\"",
                            k.len(),
                        );
                    }
                }
            }
            for k in ["r_out", "ron", "roff"] {
                let v = self.value(o, k, "Ohm", true, &where_, ExprKind::Normal);
                if v.ok && !v.is_expr && v.num < 0.0 {
                    if let Some(kn) = o.get(k) {
                        let loc = self.ctx.at(kn);
                        let len = self.ctx.value_len(kn);
                        self.ctx.report(
                            "E0033",
                            loc,
                            format!("`{k}` of {where_} is negative"),
                            "",
                            len,
                        );
                    }
                }
            }
            self.expression(o, "expr", &where_, ExprKind::Branch);
        }
    }

    pub(crate) fn check_branches(&mut self, node: &Node, has_sm: bool) {
        let Some(a) = node.as_array() else { return };
        for (i, n) in a.iter().enumerate() {
            let Some(b) = n.as_table() else { continue };
            let mut where_ = format!("[[model.branches]] entry {}", i + 1);
            self.ctx.keys(
                b,
                &where_,
                &[
                    req("name", VT::String),
                    req("nodes", VT::Array),
                    opt("quantity", VT::String),
                    req("mode", VT::String),
                    opt("value", VT::Value),
                    opt("curve", VT::String),
                    opt("input", VT::String),
                    opt("expr", VT::String),
                    opt("v_min", VT::Value),
                    opt("feature", VT::String),
                    opt("description", VT::String),
                ],
                &[],
            );
            let mut name = String::new();
            if let Some(nm) = self.check_lower_name(b, &where_, false) {
                where_ = format!("branch `{nm}`");
                if !self.components.insert(nm.clone()) {
                    if let Some(nn) = b.get("name") {
                        let loc = self.ctx.at(nn);
                        let len = self.ctx.value_len(nn);
                        self.ctx.report(
                            "E0013",
                            loc,
                            format!("name `{nm}` is used twice"),
                            "elements, outputs and branches share one namespace",
                            len,
                        );
                    }
                }
                name = nm;
            }
            self.check_nodes_array(
                b,
                "nodes",
                &where_,
                2,
                2,
                "from to (current flows from the first node through the load to the second)",
            );
            self.feature_ref(b, "feature");
            let quantity =
                self.ctx
                    .choice(b, "quantity", &["current", "resistance", "power"], &where_);
            let q = if b.contains("quantity") {
                quantity.unwrap_or_default()
            } else {
                "current".to_string()
            };
            let unit = match q.as_str() {
                "current" => "A",
                "resistance" => "Ohm",
                "power" => "W",
                _ => "*",
            };
            let mode = self.ctx.choice(
                b,
                "mode",
                &["fixed", "curve", "formula", "state_machine"],
                &where_,
            );
            if !name.is_empty() {
                self.branch_mode.insert(
                    name.clone(),
                    mode.clone().unwrap_or_else(|| "?".to_string()),
                );
                self.branch_unit.insert(name.clone(), unit.to_string());
            }
            if b.contains("v_min") && q != "power" && !q.is_empty() {
                let loc = self.ctx.key_at(b, "v_min");
                self.ctx.report(
                    "E0004",
                    loc,
                    format!("key `v_min` is not allowed for {where_} with quantity `{q}`"),
                    "`v_min` is only used with quantity = \"power\"",
                    5,
                );
            }
            let vmin = self.value(b, "v_min", "V", false, &where_, ExprKind::Normal);
            if vmin.ok && vmin.num <= 0.0 {
                if let Some(vn) = b.get("v_min") {
                    let loc = self.ctx.at(vn);
                    let len = self.ctx.value_len(vn);
                    self.ctx.report(
                        "E0033",
                        loc,
                        format!("`v_min` of {where_} must be positive"),
                        "",
                        len,
                    );
                }
            }
            let Some(mode) = mode else { continue };
            let needed: &[&str] = match mode.as_str() {
                "fixed" => &["value"],
                "curve" => &["curve", "input"],
                "formula" => &["expr"],
                _ => &[],
            };
            let allowed: &[&str] = if mode == "state_machine" {
                &["value"]
            } else {
                needed
            };
            for k in ["value", "curve", "input", "expr"] {
                if b.contains(k) && !allowed.contains(&k) {
                    let owner = match k {
                        "value" => "fixed or state_machine",
                        "expr" => "formula",
                        _ => "curve",
                    };
                    let loc = self.ctx.key_at(b, k);
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `{k}` is not used with mode `{mode}` in {where_}"),
                        format!("`{k}` belongs to mode {owner}; remove it or change `mode`"),
                        k.len(),
                    );
                }
            }
            for k in needed {
                if !b.contains(k) {
                    let loc = self.ctx.at_table(b);
                    self.ctx.report1(
                        "E0005",
                        loc,
                        format!("missing required key `{k}` in {where_} (mode `{mode}`)"),
                        "see SPEC.md section 10 for the keys of each mode",
                    );
                }
            }
            if mode == "state_machine" && !has_sm {
                if let Some(mn) = b.get("mode") {
                    let loc = self.ctx.at(mn);
                    let len = self.ctx.value_len(mn);
                    self.ctx.report(
                        "E0005",
                        loc,
                        format!("{where_} uses mode `state_machine`, but [model.state_machine] is missing"),
                        "add a [model.state_machine] table (SPEC.md section 11)",
                        len,
                    );
                }
            }
            if mode == "fixed" || mode == "state_machine" {
                self.value(b, "value", unit, true, &where_, ExprKind::Normal);
            }
            if mode == "formula" {
                self.expression(b, "expr", &where_, ExprKind::Normal);
            }
            if mode == "curve" {
                self.expression(b, "input", &where_, ExprKind::Normal);
                if let Some(c) = b.get("curve").filter(|c| c.is_string()) {
                    let cname = c.as_str().unwrap_or_default().to_string();
                    if !self.curves.contains(&cname) {
                        let cs: Vec<String> = self.curves.iter().cloned().collect();
                        let hint = if cs.is_empty() {
                            "declare the curve with [[curves]] (SPEC.md section 13)".to_string()
                        } else {
                            suggestion_hint(&cname, &cs, "curves", 12)
                        };
                        let loc = self.ctx.at(c);
                        let len = self.ctx.value_len(c);
                        self.ctx.report(
                            "E0094",
                            loc,
                            format!("unknown curve `{cname}` in {where_}"),
                            hint,
                            len,
                        );
                    }
                }
            }
        }
    }

    pub(crate) fn check_noise(&mut self, n: &Table) {
        let mut spec: Vec<KeySpec> = vec![
            req("type", VT::String),
            req("output", VT::String),
            req("nodes", VT::Array),
        ];
        for k in NOISE_KEYS {
            let vt = match k {
                "seed" | "count" => VT::Int,
                "shape" => VT::String,
                _ => VT::Value,
            };
            spec.push(opt(k, vt));
        }
        self.ctx.keys(n, "[model.noise]", &spec, &[]);
        let ty = self.ctx.choice(
            n,
            "type",
            &["white", "pink", "burst", "ripple", "esd"],
            "[model.noise]",
        );
        let output = self
            .ctx
            .choice(n, "output", &["voltage", "current"], "[model.noise]");
        self.check_nodes_array(n, "nodes", "[model.noise]", 2, 2, "p n");
        let Some(ty) = ty else { return };
        let Some((req_keys, opt_keys)) = noise_type_keys(&ty) else {
            return;
        };
        for k in NOISE_KEYS {
            if !n.contains(k) {
                continue;
            }
            if !req_keys.contains(&k) && !opt_keys.contains(&k) {
                let mut hint = format!("keys of type {ty}: {}", join_quoted(req_keys, 0));
                if !opt_keys.is_empty() {
                    hint += &format!(", optional {}", join_quoted(opt_keys, 0));
                }
                let loc = self.ctx.key_at(n, k);
                self.ctx.report(
                    "E0004",
                    loc,
                    format!("key `{k}` is not used by noise type `{ty}`"),
                    hint,
                    k.len(),
                );
            }
        }
        for k in req_keys {
            if !n.contains(k) {
                let loc = self.ctx.at_table(n);
                self.ctx.report(
                    "E0005",
                    loc,
                    format!("noise type `{ty}` needs `{k}` in [model.noise]"),
                    format!("required keys for {ty}: {}", join_quoted(req_keys, 0)),
                    1,
                );
            }
        }
        let va = if output.as_deref() == Some("current") {
            "A"
        } else {
            "V"
        };
        let density_unit = format!("{va}/sqrt(Hz)");
        let units: BTreeMap<&str, &str> = [
            ("density", density_unit.as_str()),
            ("bandwidth", "Hz"),
            ("f_min", "Hz"),
            ("f_max", "Hz"),
            ("amplitude", va),
            ("rate", "Hz"),
            ("duration", "s"),
            ("rise_time", "s"),
            ("decay_time", "s"),
            ("frequency", "Hz"),
            ("offset", va),
            ("phase", "rad"),
            ("peak", va),
            ("delay", "s"),
            ("interval", "s"),
        ]
        .into_iter()
        .collect();
        for (k, u) in units {
            let v = self.value(n, k, u, true, "[model.noise]", ExprKind::Normal);
            let may_be_negative = matches!(k, "offset" | "phase" | "peak" | "amplitude");
            if v.ok && !v.is_expr && !may_be_negative && v.num < 0.0 {
                if let Some(kn) = n.get(k) {
                    let loc = self.ctx.at(kn);
                    let len = self.ctx.value_len(kn);
                    self.ctx.report(
                        "E0033",
                        loc,
                        format!("`{k}` in [model.noise] is negative"),
                        "",
                        len,
                    );
                }
            }
        }
        if n.contains("shape") {
            self.ctx.choice(
                n,
                "shape",
                &["sine", "triangle", "sawtooth", "full_wave", "half_wave"],
                "[model.noise]",
            );
        }
        if let Some(c) = n.get("count").filter(|c| c.is_integer()) {
            if c.as_i64().unwrap_or(0) < 1 {
                let loc = self.ctx.at(c);
                let len = self.ctx.value_len(c);
                self.ctx.report(
                    "E0033",
                    loc,
                    "`count` in [model.noise] must be at least 1",
                    "",
                    len,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
