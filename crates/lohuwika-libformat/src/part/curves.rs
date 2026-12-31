// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[curves]]` (SPEC section 13): columns and units of the data file.

use crate::csv::{check_increasing, check_source, load_csv};
use crate::ctx::{opt, req, VT};
use crate::toml::Node;
use crate::units::{is_known_unit, known_units};
use crate::util::suggestion_hint;

use super::checker::PartChecker;

impl PartChecker<'_> {
    pub(crate) fn check_curves(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        for (i, n) in a.iter().enumerate() {
            let Some(c) = n.as_table() else { continue };
            let mut where_ = format!("[[curves]] entry {}", i + 1);
            self.ctx.keys(
                c,
                &where_,
                &[
                    req("name", VT::String),
                    req("file", VT::String),
                    req("x", VT::String),
                    req("y", VT::String),
                    req("x_unit", VT::String),
                    req("y_unit", VT::String),
                    opt("interpolation", VT::String),
                    opt("extrapolation", VT::String),
                    opt("description", VT::String),
                ],
                &[],
            );
            if let Some(name) = self.check_lower_name(c, &where_, true) {
                where_ = format!("curve `{name}`");
                if self.define_value_name(&name, "curve", c) {
                    self.curves.insert(name);
                }
            }
            self.ctx
                .choice(c, "interpolation", &["linear", "step", "cubic"], &where_);
            self.ctx.choice(
                c,
                "extrapolation",
                &["clamp", "linear", "zero", "error"],
                &where_,
            );
            for uk in ["x_unit", "y_unit"] {
                if let Some(u) = c.get(uk).filter(|u| u.is_string()) {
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
            }
            let Some((full, disp)) = self.data_file(c, "file") else {
                continue;
            };
            let table = load_csv(&full, &disp, self.ctx.diags);
            if !table.ok {
                continue;
            }
            check_source(&full, &disp, self.ctx.diags);
            for (col_key, unit_key) in [("x", "x_unit"), ("y", "y_unit")] {
                let Some(cn) = c.get(col_key).filter(|n| n.is_string()) else {
                    continue;
                };
                let col = cn.as_str().unwrap_or_default().to_string();
                let Some(ci) = table.column_index(&col) else {
                    let loc = self.ctx.at(cn);
                    let len = self.ctx.value_len(cn);
                    let names: Vec<&str> = table.names.iter().map(String::as_str).collect();
                    let hint = suggestion_hint(&col, &names, "columns", 12);
                    self.ctx.report(
                        "E0093",
                        loc,
                        format!("column `{col}` not found in `{disp}`"),
                        hint,
                        len,
                    );
                    continue;
                };
                if col_key == "x" && ci != 0 {
                    check_increasing(&table, ci, &disp, self.ctx.diags);
                }
                if let Some(u) = c.get(unit_key).filter(|u| u.is_string()) {
                    let us = u.as_str().unwrap_or_default();
                    let col_unit = table.units.get(ci).map_or("", String::as_str);
                    if is_known_unit(us) && us != col_unit {
                        let loc = self.ctx.at(u);
                        let len = self.ctx.value_len(u);
                        let msg = format!(
                            "`{unit_key}` is `{us}`, but column `{col}` of `{disp}` is in `{col_unit}`"
                        );
                        self.ctx.report(
                            "E0031",
                            loc,
                            msg,
                            "make the curve declaration and the unit line of the file agree",
                            len,
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
