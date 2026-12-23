// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[limits]]` (SPEC section 6.2, LoHuWiKa#177): the range in which a part works.

use std::collections::BTreeSet;

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};
use crate::units::{is_known_unit, known_units};
use crate::util::suggestion_hint;

use super::checker::{array_of_tables, ExprKind, PartChecker};
use super::spec::LIMIT_EFFECTS;

impl PartChecker<'_> {
    /// Check `[[limits]]` of the part file `root`.
    pub(crate) fn check_limits(&mut self, root: &Table) {
        let Some(a) = array_of_tables(root, "limits").and_then(Node::as_array) else {
            return;
        };
        if let Some(t) = a
            .first()
            .and_then(Node::as_table)
            .filter(|_| self.old_format)
        {
            let loc = self.ctx.at_table(t);
            self.ctx.report(
                "E0003",
                loc,
                "`[[limits]]` needs format_version `0.2`",
                "write `format_version = \"0.2\"` at the top of the file",
                1,
            );
        }
        let mut names = BTreeSet::new();
        for (i, t) in a.iter().enumerate() {
            if let Some(t) = t.as_table() {
                self.check_limit(t, i, &mut names);
            }
        }
    }

    fn check_limit(&mut self, t: &Table, i: usize, names: &mut BTreeSet<String>) {
        let mut where_ = format!("[[limits]] entry {}", i + 1);
        self.ctx.keys(
            t,
            &where_,
            &[
                req("name", VT::String),
                req("effect", VT::String),
                req("value", VT::String),
                req("unit", VT::String),
                opt("min", VT::Value),
                opt("max", VT::Value),
                opt("when", VT::String),
                opt("min_time", VT::Value),
                opt("message", VT::String),
            ],
            &[],
        );
        let name = self.check_lower_name(t, &where_, false).unwrap_or_default();
        if !name.is_empty() {
            where_ = format!("limit `{name}`");
            if !names.insert(name.clone()) {
                let (loc, len) = self.place(t, "name");
                self.ctx.report(
                    "E0013",
                    loc,
                    format!("{where_} is defined twice"),
                    "limit names must be unique",
                    len,
                );
            }
        }
        self.ctx.choice(t, "effect", LIMIT_EFFECTS, &where_);
        let mut unit = self.ctx.str(t, "unit").unwrap_or_else(|| "*".to_owned());
        if unit != "*" && !is_known_unit(&unit) {
            let (loc, len) = self.place(t, "unit");
            let hint = suggestion_hint(&unit, &known_units(), "units", 10);
            let text = format!("unknown unit `{unit}` for {where_}");
            self.ctx.report("E0030", loc, text, hint, len);
            unit = "*".to_owned();
        }
        self.expression_or_braced(t, "value", &where_, ExprKind::Normal);
        self.expression_or_braced(t, "when", &where_, ExprKind::Normal);
        let min = self.value(t, "min", &unit, true, &where_, ExprKind::Normal);
        let max = self.value(t, "max", &unit, true, &where_, ExprKind::Normal);
        let part = self.info.id.clone();
        if !t.contains("min") && !t.contains("max") {
            let loc = self.ctx.at_table(t);
            self.ctx.report(
                "E1471",
                loc,
                format!("{part}: limit '{name}' needs min or max"),
                "add `min`, `max` or both",
                1,
            );
        }
        if min.ok && max.ok && !min.is_expr && !max.is_expr && min.num > max.num {
            let (loc, len) = self.place(t, "min");
            self.ctx.report(
                "E1472",
                loc,
                format!("{part}: limit '{name}': min must not be above max"),
                "check the order of the two values",
                len,
            );
        }
        let time = self.value(t, "min_time", "s", true, &where_, ExprKind::Normal);
        if time.ok && !time.is_expr && time.num < 0.0 {
            let (loc, len) = self.place(t, "min_time");
            self.ctx.report(
                "E0033",
                loc,
                format!("`min_time` of {where_} is negative"),
                "write the shortest time outside that counts, or leave it out for 0 s",
                len,
            );
        }
    }

    /// Place and length of the value of `key`, or else of the table.
    pub(super) fn place(&self, t: &Table, key: &str) -> (crate::diag::Loc, usize) {
        match t.get(key) {
            Some(n) => (self.ctx.at(n), self.ctx.value_len(n)),
            None => (self.ctx.at_table(t), 1),
        }
    }
}
