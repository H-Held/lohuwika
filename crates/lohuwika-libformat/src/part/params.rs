// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[parameters]]` (SPEC section 7).

use crate::ctx::{matches, opt, req, VT};
use crate::toml::Node;
use crate::units::{is_known_unit, known_units};
use crate::util::{fmt_g, suggestion_hint};

use super::checker::{ExprKind, PartChecker, Val};
use super::info::ParamInfo;
use super::spec::PARAM_TYPES;

/// Message of E0033 for the value `v` of `key` outside of its limits.
pub(crate) fn outside_text(
    key: &str,
    v: f64,
    where_: &str,
    (min, max): (Option<f64>, Option<f64>),
) -> String {
    let lo = min.map_or_else(|| "-inf".to_string(), fmt_g);
    let hi = max.map_or_else(|| "inf".to_string(), fmt_g);
    format!("`{key}` ({}) of {where_} is outside [{lo}, {hi}]", fmt_g(v))
}

impl PartChecker<'_> {
    pub(crate) fn check_parameters(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        for (i, n) in a.iter().enumerate() {
            let Some(p) = n.as_table() else { continue };
            let mut where_ = format!("[[parameters]] entry {}", i + 1);
            self.ctx.keys(
                p,
                &where_,
                &[
                    req("name", VT::String),
                    req("type", VT::String),
                    opt("unit", VT::String),
                    req("default", VT::Any),
                    opt("min", VT::Value),
                    opt("max", VT::Value),
                    opt("adjustable", VT::Bool),
                    opt("choices", VT::ArrayOfStrings),
                    opt("tolerance", VT::Table),
                    opt("feature", VT::String),
                    opt("description", VT::String),
                ],
                &[],
            );
            let mut name = String::new();
            if let Some(nm) = self.check_lower_name(p, &where_, true) {
                where_ = format!("parameter `{nm}`");
                self.define_value_name(&nm, "parameter", p);
                name = nm;
            }
            let mut pi = ParamInfo {
                name: name.clone(),
                adjustable: self.ctx.boolean(p, "adjustable").unwrap_or(true),
                ..ParamInfo::default()
            };
            let ty = self.ctx.choice(p, "type", PARAM_TYPES, &where_);
            self.feature_ref(p, "feature");
            let Some(ty) = ty else {
                if !name.is_empty() {
                    self.info.params.insert(name, pi);
                }
                continue;
            };
            let numeric = ty == "real" || ty == "integer";
            let mut unit = String::new();
            if let Some(un) = p.get("unit").filter(|u| u.is_string()) {
                unit = un.as_str().unwrap_or_default().to_string();
                if !numeric {
                    let loc = self.ctx.key_at(p, "unit");
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `unit` is not allowed for {where_} of type `{ty}`"),
                        "only real and integer parameters have a unit",
                        4,
                    );
                } else if !is_known_unit(&unit) {
                    let loc = self.ctx.at(un);
                    let len = self.ctx.value_len(un);
                    let hint = suggestion_hint(&unit, &known_units(), "units", 10);
                    self.ctx.report(
                        "E0030",
                        loc,
                        format!("unknown unit `{unit}` for {where_}"),
                        hint,
                        len,
                    );
                    unit = "*".to_string();
                }
            } else if numeric && !p.contains("unit") {
                let loc = self.ctx.at_table(p);
                self.ctx.report1(
                    "E0005",
                    loc,
                    format!("missing required key `unit` in {where_}"),
                    "real and integer parameters need a unit; use unit = \"1\" for dimensionless values",
                );
                unit = "*".to_string();
            }
            pi.ty = ty.clone();
            pi.unit = unit.clone();
            for k in ["min", "max"] {
                if !numeric && p.contains(k) {
                    let loc = self.ctx.key_at(p, k);
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `{k}` is not allowed for {where_} of type `{ty}`"),
                        "only real and integer parameters have limits",
                        3,
                    );
                }
            }
            if ty == "enum" {
                pi.choices = self.ctx.strings(p, "choices");
                if !p.contains("choices") {
                    let loc = self.ctx.at_table(p);
                    self.ctx.report1(
                        "E0005",
                        loc,
                        format!("missing required key `choices` in {where_}"),
                        "enum parameters list their allowed values, e.g. choices = [\"x7r\", \"c0g\"]",
                    );
                }
            } else if p.contains("choices") {
                let loc = self.ctx.key_at(p, "choices");
                self.ctx.report(
                    "E0004",
                    loc,
                    format!("key `choices` is not allowed for {where_} of type `{ty}`"),
                    "`choices` is only used with type = \"enum\"",
                    7,
                );
            }

            // default
            let dn = p.get("default");
            let mut dv = Val::default();
            if let Some(dn) = dn {
                match ty.as_str() {
                    "real" => {
                        if !matches(dn, VT::Value) {
                            let loc = self.ctx.at(dn);
                            let len = self.ctx.value_len(dn);
                            self.ctx.report(
                                "E0006",
                                loc,
                                format!(
                                    "`default` of {where_} must be a number or quantity, found {}",
                                    dn.type_name()
                                ),
                                "e.g. default = \"10 kOhm\"",
                                len,
                            );
                        } else {
                            dv = self.value(p, "default", &unit, false, &where_, ExprKind::Normal);
                        }
                    }
                    "integer" => {
                        if !dn.is_integer() {
                            let loc = self.ctx.at(dn);
                            let len = self.ctx.value_len(dn);
                            self.ctx.report(
                                "E0006",
                                loc,
                                format!(
                                    "`default` of {where_} must be an integer, found {}",
                                    dn.type_name()
                                ),
                                "write a whole number without quotes, e.g. default = 3",
                                len,
                            );
                        } else {
                            dv = self.value(p, "default", &unit, false, &where_, ExprKind::Normal);
                        }
                    }
                    "boolean" => {
                        if !dn.is_bool() {
                            let loc = self.ctx.at(dn);
                            let len = self.ctx.value_len(dn);
                            self.ctx.report(
                                "E0006",
                                loc,
                                format!(
                                    "`default` of {where_} must be a boolean, found {}",
                                    dn.type_name()
                                ),
                                "write true or false without quotes",
                                len,
                            );
                        }
                    }
                    "string" => {
                        if !dn.is_string() {
                            let loc = self.ctx.at(dn);
                            let len = self.ctx.value_len(dn);
                            self.ctx.report(
                                "E0006",
                                loc,
                                format!(
                                    "`default` of {where_} must be a string, found {}",
                                    dn.type_name()
                                ),
                                "put the value in quotes",
                                len,
                            );
                        }
                    }
                    "enum" => {
                        if !dn.is_string() {
                            let loc = self.ctx.at(dn);
                            let len = self.ctx.value_len(dn);
                            self.ctx.report(
                                "E0006",
                                loc,
                                format!(
                                    "`default` of {where_} must be a string, found {}",
                                    dn.type_name()
                                ),
                                "use one of the choices in quotes",
                                len,
                            );
                        } else if p.contains("choices") {
                            let choices: Vec<String> = pi.choices.clone();
                            let refs: Vec<&str> = choices.iter().map(String::as_str).collect();
                            self.ctx.choice(p, "default", &refs, &where_);
                        }
                    }
                    _ => {}
                }
            }
            if numeric {
                let mn = self.value(p, "min", &unit, false, &where_, ExprKind::Normal);
                let mx = self.value(p, "max", &unit, false, &where_, ExprKind::Normal);
                let inverted = mn.ok && mx.ok && mn.num > mx.num;
                if !inverted {
                    pi.min = mn.ok.then_some(mn.num);
                    pi.max = mx.ok.then_some(mx.num);
                }
                if inverted {
                    if let Some(n) = p.get("min") {
                        let loc = self.ctx.at(n);
                        let len = self.ctx.value_len(n);
                        let msg = format!(
                            "`min` ({}) of {where_} is greater than `max` ({})",
                            fmt_g(mn.num),
                            fmt_g(mx.num)
                        );
                        self.ctx
                            .report("E0034", loc, msg, "swap the two limits", len);
                    }
                } else if let (true, Some(dnode)) = (
                    dv.ok && ((mn.ok && dv.num < mn.num) || (mx.ok && dv.num > mx.num)),
                    dn,
                ) {
                    let loc = self.ctx.at(dnode);
                    let len = self.ctx.value_len(dnode);
                    let limits = (mn.ok.then_some(mn.num), mx.ok.then_some(mx.num));
                    let msg = outside_text("default", dv.num, &where_, limits);
                    self.ctx
                        .report("E0033", loc, msg, "change the default or the limits", len);
                }
            }

            // tolerance
            if let Some(tn) = p.get("tolerance").filter(|t| t.is_table()) {
                self.check_tolerance(tn, numeric, &ty, &where_, &unit);
            }
            if !name.is_empty() {
                self.info.params.insert(name, pi);
            }
        }
    }

    fn check_tolerance(&mut self, tn: &Node, numeric: bool, ty: &str, where_: &str, unit: &str) {
        let Some(tt) = tn.as_table() else { return };
        let tw = format!("`tolerance` of {where_}");
        self.ctx.keys(
            tt,
            &tw,
            &[
                opt("relative", VT::Number),
                opt("absolute", VT::Value),
                opt("distribution", VT::String),
                opt("sigma", VT::Number),
            ],
            &[],
        );
        if !numeric {
            let loc = self.ctx.at(tn);
            self.ctx.report1(
                "E0035",
                loc,
                format!("{tw} is not allowed for type `{ty}`"),
                "only real and integer parameters can have a tolerance",
            );
        } else if tt.contains("relative") == tt.contains("absolute") {
            let loc = self.ctx.at(tn);
            self.ctx.report1(
                "E0072",
                loc,
                format!("{tw} needs exactly one of `relative` and `absolute`"),
                "e.g. tolerance = { relative = 0.05 } for 5 %",
            );
        } else {
            if let Some(r) = tt.get("relative").filter(|r| r.is_number()) {
                let rv = r.as_f64().unwrap_or(0.0);
                if !self.finite(tt, "relative", &tw) {
                    // reported
                } else if rv < 0.0 || rv >= 1.0 {
                    let loc = self.ctx.at(r);
                    let len = self.ctx.value_len(r);
                    self.ctx.report(
                        "E0035",
                        loc,
                        format!(
                            "relative tolerance {} of {where_} is outside [0, 1)",
                            fmt_g(rv)
                        ),
                        "write a fraction: 0.05 means 5 %",
                        len,
                    );
                }
            }
            let av = self.value(tt, "absolute", unit, false, &tw, ExprKind::Normal);
            if av.ok && av.num < 0.0 {
                if let Some(n) = tt.get("absolute") {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E0035",
                        loc,
                        format!("absolute tolerance of {where_} is negative"),
                        "write the magnitude",
                        len,
                    );
                }
            }
        }
        let dist = self
            .ctx
            .choice(tt, "distribution", &["uniform", "normal"], &tw);
        if let Some(sg) = tt.get("sigma") {
            let sv = sg.as_f64().unwrap_or(0.0);
            if dist.as_deref().unwrap_or("uniform") != "normal" {
                let loc = self.ctx.at(sg);
                let len = self.ctx.value_len(sg);
                self.ctx.report(
                    "E0035",
                    loc,
                    format!("`sigma` in {tw} needs distribution = \"normal\""),
                    "remove `sigma` or set distribution = \"normal\"",
                    len,
                );
            } else if self.finite(tt, "sigma", &tw) && sv <= 0.0 {
                let loc = self.ctx.at(sg);
                let len = self.ctx.value_len(sg);
                self.ctx.report(
                    "E0035",
                    loc,
                    format!("`sigma` in {tw} must be positive"),
                    "sigma = 3 means the tolerance covers 3 standard deviations",
                    len,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
