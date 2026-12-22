// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[ratings]` (SPEC section 6.1, LoHuWiKa#070): highest voltage, current and power of a part.

use crate::ctx::{opt, VT};
use crate::toml::{Node, Table};

use super::checker::PartChecker;

/// Keys and their units.
const KEYS: [(&str, &str); 4] = [("vmax", "V"), ("imax", "A"), ("pmax", "W"), ("pavg", "W")];

impl PartChecker<'_> {
    /// Check `[ratings]` of the part file `root`.
    pub(crate) fn check_ratings(&mut self, root: &Table) {
        let Some(t) = root.get("ratings").and_then(Node::as_table) else {
            return;
        };
        let where_ = "[ratings]";
        if root.get("format_version").and_then(Node::as_str) == Some("0.1") {
            let loc = self.ctx.at_table(t);
            self.ctx.report(
                "E0003",
                loc,
                "`[ratings]` needs format_version `0.2`",
                "write `format_version = \"0.2\"` at the top of the file",
                1,
            );
        }
        self.ctx
            .keys(t, where_, &KEYS.map(|(key, _)| opt(key, VT::Value)), &[]);
        for (key, unit) in KEYS {
            self.positive_quantity(t, key, unit, where_);
        }
    }
}
