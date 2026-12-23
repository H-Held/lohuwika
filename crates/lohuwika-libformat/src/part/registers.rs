// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[registers]`: built-in model with registers of a part (LoHuWiKa#098, SPEC.md section 9.6),
//! and its pins (LoHuWiKa#099).

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};

use super::checker::{ExprKind, PartChecker};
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
                opt("spi", VT::Table),
                opt("alert", VT::Table),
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
        if let Some(spi) = t.get("spi").and_then(Node::as_table) {
            self.check_spi(spi);
        }
        if let Some(alert) = t.get("alert").and_then(Node::as_table) {
            let where_ = "[registers.alert]";
            let keys = [req("node", VT::String), req("r_on", VT::Value)];
            self.ctx.keys(alert, where_, &keys, &[]);
            self.node_of(alert, "node", where_);
            self.positive(alert, "r_on", "Ohm", where_);
        }
    }

    fn check_spi(&mut self, t: &Table) {
        let where_ = "[registers.spi]";
        self.ctx.keys(
            t,
            where_,
            &[
                req("nodes", VT::ArrayOfStrings),
                req("supply", VT::String),
                req("v_low", VT::Value),
                req("v_high", VT::Value),
                req("f_max", VT::Value),
                req("r_out", VT::Value),
            ],
            &[],
        );
        let nodes = "`nodes` of [registers.spi]";
        self.check_nodes_array(t, "nodes", nodes, 4, 4, "CS SCLK SDI SDO");
        self.node_of(t, "supply", where_);
        let low = self.value(t, "v_low", "V", true, where_, ExprKind::Normal);
        let high = self.value(t, "v_high", "V", true, where_, ExprKind::Normal);
        let numbers = low.ok && high.ok && !low.is_expr && !high.is_expr;
        if numbers && low.num >= high.num {
            let (loc, len) = self.place(t, "v_low");
            let text = format!("`v_low` of {where_} must be below `v_high`");
            let hint = "between both an input keeps its level";
            self.ctx.report("E0034", loc, text, hint, len);
        }
        self.positive(t, "f_max", "Hz", where_);
        self.positive(t, "r_out", "Ohm", where_);
    }

    /// The node name in `key`.
    fn node_of(&mut self, t: &Table, key: &str, where_: &str) {
        if let Some(n) = t.get(key) {
            if let Some(name) = n.as_str() {
                self.node_ref(n, name, &format!("`{key}` of {where_}"));
            }
        }
    }

    /// The value of `key` is above 0.
    fn positive(&mut self, t: &Table, key: &str, unit: &str, where_: &str) {
        let v = self.value(t, key, unit, true, where_, ExprKind::Normal);
        if v.ok && !v.is_expr && v.num <= 0.0 {
            let (loc, len) = self.place(t, key);
            let text = format!("`{key}` of {where_} must be positive");
            self.ctx
                .report("E0033", loc, text, "write a value above 0", len);
        }
    }
}
