// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[pins]]` (SPEC section 6).

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};
use crate::util::{fmt_g, is_pin_name, suggestion_hint};

use super::checker::{ExprKind, PartChecker};
use super::spec::{DRIVERS, ROLES};

impl PartChecker<'_> {
    pub(crate) fn check_pins(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        if a.is_empty() {
            let loc = self.ctx.at(node);
            self.ctx.report1(
                "E0005",
                loc,
                "a part needs at least one pin",
                "add a [[pins]] entry",
            );
            return;
        }
        let mut refs: Vec<(&Table, String)> = Vec::new();
        for (i, n) in a.iter().enumerate() {
            let Some(p) = n.as_table() else { continue };
            let where_ = format!("[[pins]] entry {}", i + 1);
            self.ctx.keys(
                p,
                &where_,
                &[
                    req("name", VT::String),
                    req("role", VT::String),
                    opt("description", VT::String),
                    opt("reference", VT::String),
                    opt("abs_max_voltage", VT::Value),
                    opt("abs_min_voltage", VT::Value),
                    opt("abs_max_current", VT::Value),
                    opt("driver", VT::String),
                ],
                &[],
            );
            let mut name = String::new();
            if let Some(n) = p.get("name").filter(|n| n.is_string()) {
                name = n.as_str().unwrap_or_default().to_string();
                if !is_pin_name(&name) {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E0012",
                        loc,
                        format!("pin name `{name}` is not valid"),
                        "pin names use letters, digits and `_` only, e.g. `vdd`, `out_a`, `1`",
                        len,
                    );
                }
                if !self.pin_set.insert(name.clone()) {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E0013",
                        loc,
                        format!("pin `{name}` is defined twice"),
                        "pin names must be unique",
                        len,
                    );
                } else {
                    self.info.pins.push(name.clone());
                }
            }
            let pw = if name.is_empty() {
                where_.clone()
            } else {
                format!("pin `{name}`")
            };
            let role = self.ctx.choice(p, "role", ROLES, &pw);
            self.ctx.choice(p, "driver", DRIVERS, &pw);
            if let Some(role) = role.as_deref() {
                if p.contains("driver") && role != "output" && role != "bidirectional" {
                    let loc = self.ctx.key_at(p, "driver");
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `driver` is not allowed for {pw} with role `{role}`"),
                        "`driver` describes outputs; use it only with role output or bidirectional",
                        6,
                    );
                }
            }
            let vmax = self.value(p, "abs_max_voltage", "V", false, &pw, ExprKind::Normal);
            let vmin = self.value(p, "abs_min_voltage", "V", false, &pw, ExprKind::Normal);
            let imax = self.value(p, "abs_max_current", "A", false, &pw, ExprKind::Normal);
            if imax.ok && imax.num < 0.0 {
                if let Some(n) = p.get("abs_max_current") {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E0033",
                        loc,
                        format!("`abs_max_current` of {pw} is negative"),
                        "write the magnitude of the current limit",
                        len,
                    );
                }
            }
            if vmax.ok && vmin.ok && vmin.num > vmax.num {
                if let Some(n) = p.get("abs_min_voltage") {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    let msg = format!(
                        "`abs_min_voltage` ({} V) of {pw} is greater than `abs_max_voltage` ({} V)",
                        fmt_g(vmin.num),
                        fmt_g(vmax.num)
                    );
                    self.ctx
                        .report("E0034", loc, msg, "check the order of the two limits", len);
                }
            }
            if p.contains("reference") {
                refs.push((p, name));
            }
        }
        for (p, name) in refs {
            let Some(n) = p.get("reference") else {
                continue;
            };
            let Some(r) = n.as_str() else { continue };
            if r == name {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0040",
                    loc,
                    format!("pin `{name}` cannot be its own reference"),
                    "name a ground or supply pin",
                    len,
                );
            } else if !self.pin_set.contains(r) {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                let hint = suggestion_hint(r, &self.info.pins, "pins", 12);
                self.ctx.report(
                    "E0040",
                    loc,
                    format!("unknown pin `{r}` in `reference` of pin `{name}`"),
                    hint,
                    len,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
