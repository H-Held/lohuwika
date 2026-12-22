// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[registers]`: built-in model with registers of a part (LoHuWiKa#098, SPEC.md section 9.6).

use crate::ctx::{req, VT};
use crate::toml::{Node, Table};

use super::checker::PartChecker;
use super::spec::REGISTER_MODELS;

impl PartChecker<'_> {
    /// Check `[registers]` of the part file `root`.
    pub(crate) fn check_registers(&mut self, root: &Table) {
        let Some(t) = root.get("registers").and_then(Node::as_table) else {
            return;
        };
        let where_ = "[registers]";
        if self.old_format {
            let loc = self.ctx.at_table(t);
            self.ctx.report(
                "E0003",
                loc,
                "`[registers]` needs format_version `0.2`",
                "write `format_version = \"0.2\"` at the top of the file",
                1,
            );
        }
        self.ctx.keys(
            t,
            where_,
            &[
                req("model", VT::String),
                req("shunt", VT::ArrayOfStrings),
                req("bus", VT::ArrayOfStrings),
                req("manufacturer_id", VT::Int),
                req("device_id", VT::Int),
            ],
            &[],
        );
        self.ctx.choice(t, "model", REGISTER_MODELS, where_);
        self.check_nodes_array(t, "shunt", "`shunt` of [registers]", 2, 2, "IN+ IN-");
        self.check_nodes_array(t, "bus", "`bus` of [registers]", 2, 2, "VBUS GND");
        for key in ["manufacturer_id", "device_id"] {
            let id = t.get(key).and_then(Node::as_i64);
            if id.is_some_and(|id| u16::try_from(id).is_err()) {
                let (loc, len) = self.place(t, key);
                self.ctx.report(
                    "E0033",
                    loc,
                    format!("`{key}` of {where_} must be from 0 to 65535"),
                    "the register has 16 bits",
                    len,
                );
            }
        }
    }
}
