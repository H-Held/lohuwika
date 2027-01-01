// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[drives]]` (SPEC section 6.3, LoHuWiKa#012): driving quantities of a part, and `stim` in
//! `[[tests]]`.

use crate::csv::check_utf8;
use crate::ctx::{opt, req, VT};
use crate::measurement::{self, MeasurementError};
use crate::stimulus::{self, Mode};
use crate::toml::{Node, Table};
use crate::units::{is_known_unit, known_units};
use crate::util::{fmt_g, suggestion_hint};

use super::checker::{array_of_tables, ExprKind, PartChecker};

impl PartChecker<'_> {
    /// E0003 when a file of format 0.1 uses `what`, which came with 0.2.
    pub(super) fn needs_new_format(&mut self, loc: crate::diag::Loc, what: &str) {
        if self.old_format {
            self.ctx.report(
                "E0003",
                loc,
                format!("{what} needs format_version `0.2`"),
                "write `format_version = \"0.2\"` at the top of the file",
                1,
            );
        }
    }

    /// Check `[[drives]]` of the part file `root`.
    pub(crate) fn check_drives(&mut self, root: &Table) {
        let Some(a) = array_of_tables(root, "drives").and_then(Node::as_array) else {
            return;
        };
        if let Some(t) = a.first().and_then(Node::as_table) {
            let loc = self.ctx.at_table(t);
            self.needs_new_format(loc, "`[[drives]]`");
        }
        for (i, t) in a.iter().enumerate() {
            if let Some(t) = t.as_table() {
                self.check_drive(t, i);
            }
        }
    }

    fn check_drive(&mut self, t: &Table, i: usize) {
        let mut where_ = format!("[[drives]] entry {}", i + 1);
        self.ctx.keys(
            t,
            &where_,
            &[
                req("name", VT::String),
                req("unit", VT::String),
                req("default", VT::Value),
                opt("min", VT::Value),
                opt("max", VT::Value),
                opt("description", VT::String),
            ],
            &[],
        );
        let name = self.check_lower_name(t, &where_, true).unwrap_or_default();
        if !name.is_empty() {
            where_ = format!("drive `{name}`");
        }
        let mut unit = self.ctx.str(t, "unit").unwrap_or_else(|| "*".to_owned());
        if unit != "*" && !is_known_unit(&unit) {
            let (loc, len) = self.place(t, "unit");
            let hint = suggestion_hint(&unit, &known_units(), "units", 10);
            let text = format!("unknown unit `{unit}` for {where_}");
            self.ctx.report("E0030", loc, text, hint, len);
            unit = "*".to_owned();
        }
        let mut value = |key| self.value(t, key, &unit, false, &where_, ExprKind::Normal);
        let (default, min, max) = (value("default"), value("min"), value("max"));
        if min.ok && max.ok && min.num > max.num {
            let (loc, len) = self.place(t, "min");
            let text = format!(
                "`min` ({}) of {where_} is greater than `max` ({})",
                fmt_g(min.num),
                fmt_g(max.num)
            );
            self.ctx
                .report("E0034", loc, text, "swap the two limits", len);
        } else if default.ok
            && ((min.ok && default.num < min.num) || (max.ok && default.num > max.num))
        {
            let (loc, len) = self.place(t, "default");
            let bound = |v: super::checker::Val, none: &str| {
                if v.ok {
                    fmt_g(v.num)
                } else {
                    none.to_owned()
                }
            };
            let text = format!(
                "`default` ({}) of {where_} is outside [{}, {}]",
                fmt_g(default.num),
                bound(min, "-inf"),
                bound(max, "inf")
            );
            let hint = "change the default or the limits";
            self.ctx.report("E0033", loc, text, hint, len);
        }
        if !name.is_empty() && self.define_value_name(&name, "drive", t) {
            self.info.drives.insert(name, unit);
        }
    }

    /// A drive is the result column `s(<instance>.<name>)`: no load branch may have the same
    /// name, nor a drive the name `state` next to a state machine.
    pub(crate) fn check_drive_columns(&mut self, root: &Table) {
        for t in array_of_tables(root, "drives")
            .and_then(Node::as_array)
            .unwrap_or_default()
            .iter()
            .filter_map(Node::as_table)
        {
            let Some(name) = self.ctx.str(t, "name") else {
                continue;
            };
            let taken = if self
                .branch_mode
                .keys()
                .any(|b| b.eq_ignore_ascii_case(&name))
            {
                "a branch"
            } else if self.has_sm && name == "state" {
                "the state of the state machine"
            } else {
                continue;
            };
            let (loc, len) = self.place(t, "name");
            self.ctx.report(
                "E0013",
                loc,
                format!("name `{name}` is already used by {taken}"),
                "both would be the same result column; rename the drive",
                len,
            );
        }
    }

    /// `stim` of a test: one stimulus per drive.
    pub(crate) fn check_test_stim(&mut self, t: &Table) {
        let Some(node) = t.get("stim") else { return };
        let Some(table) = node.as_table() else { return };
        let loc = self.ctx.at(node);
        self.needs_new_format(loc, "`stim`");
        for e in &table.entries {
            let drive = e.key.as_str();
            let Some(unit) = self.info.drives.get(drive).cloned() else {
                let loc = self.ctx.at_pos(e.key_span.start);
                let names: Vec<&str> = self.info.drives.keys().map(String::as_str).collect();
                let hint = suggestion_hint(drive, &names, "drives", 12);
                let text = format!("unknown drive '{drive}' for part '{}'", self.info.id);
                self.ctx.report("E0267", loc, text, hint, drive.len());
                continue;
            };
            let (loc, len) = self.place(table, drive);
            let Some(text) = e.value.as_str() else {
                let text = format!(
                    "stimulus of drive `{drive}` must be a string, found {}",
                    e.value.type_name()
                );
                let hint = "write the mode as in a netlist, e.g. \"constant 5\"";
                self.ctx.report("E0006", loc, text, hint, len);
                continue;
            };
            let mode = match stimulus::parse(text) {
                Ok(mode) => mode,
                Err(p) => {
                    let hint = "modes: SPEC.md section 6.3";
                    self.ctx.report(p.code, loc, p.message, hint, len);
                    continue;
                }
            };
            let Mode::Pwl { file, column } = &mode else {
                continue;
            };
            let Some((full, shown)) = self.data_file_at(file, loc.clone(), len) else {
                continue;
            };
            let found = measurement::read(std::path::Path::new(&full), &shown);
            match found.and_then(|m| m.choose(column.as_deref()).cloned()) {
                Err(p) => self.measurement_problem(&p, &shown),
                Ok(c) if unit != "*" && c.in_unit(&unit).is_none() => {
                    let text = format!("drive '{drive}' needs unit {unit}, pwl gives {}", c.unit);
                    self.ctx
                        .report("E0265", loc, text, "choose another column", len);
                }
                Ok(_) => {
                    check_utf8(&full, &shown, self.ctx.diags);
                }
            }
        }
    }

    /// Report a problem of the measurement file shown as `file`.
    pub(super) fn measurement_problem(&mut self, p: &MeasurementError, file: &str) {
        let column = usize::from(p.line > 0);
        let loc = crate::diag::Loc::new(file, p.line, column);
        self.ctx
            .report(p.code, loc, &p.message, "see SPEC.md section 19", 1);
    }
}

#[cfg(test)]
mod tests;
