// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[registers]`: built-in model with registers of a part (LoHuWiKa#098, SPEC.md section 9.6),
//! and its pins (LoHuWiKa#099, LoHuWiKa#238).

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};

use super::checker::{ExprKind, PartChecker};
use super::def::I2C_TIMES;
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
                opt("i2c", VT::Table),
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
        if let Some(i2c) = t.get("i2c").and_then(Node::as_table) {
            self.check_i2c(i2c);
            if t.get("spi").is_some() {
                let loc = self.ctx.at_table(i2c);
                let text = "[registers] has `spi` and `i2c`";
                self.ctx.report("E0004", loc, text, "keep one of them", 1);
            }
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
        self.input_levels(t, where_);
        self.positive(t, "f_max", "Hz", where_);
        self.positive(t, "r_out", "Ohm", where_);
    }

    fn check_i2c(&mut self, t: &Table) {
        let where_ = "[registers.i2c]";
        let mut keys = vec![req("nodes", VT::ArrayOfStrings)];
        let values = ["v_low", "v_high", "f_max", "r_on"];
        keys.extend(values.iter().chain(&I2C_TIMES).map(|k| req(k, VT::Value)));
        self.ctx.keys(t, where_, &keys, &[]);
        let nodes = "`nodes` of [registers.i2c]";
        self.check_nodes_array(t, "nodes", nodes, 4, 4, "SCL SDA A0 A1");
        self.input_levels(t, where_);
        self.positive(t, "f_max", "Hz", where_);
        self.positive(t, "r_on", "Ohm", where_);
        let times = I2C_TIMES.map(|key| self.positive(t, key, "s", where_));
        // `t_hd_dat` and `t_out`.
        if let (Some(hold), Some(out)) = (times[6], times[8]) {
            if out < hold {
                let (loc, len) = self.place(t, "t_out");
                let text = format!("`t_out` of {where_} must not be below `t_hd_dat`");
                let hint = "the part has to keep the hold time too";
                self.ctx.report("E0034", loc, text, hint, len);
            }
        }
    }

    /// `v_low` and `v_high` of a bus.
    fn input_levels(&mut self, t: &Table, where_: &str) {
        let low = self.value(t, "v_low", "V", true, where_, ExprKind::Normal);
        let high = self.value(t, "v_high", "V", true, where_, ExprKind::Normal);
        let numbers = low.ok && high.ok && !low.is_expr && !high.is_expr;
        if numbers && low.num >= high.num {
            let (loc, len) = self.place(t, "v_low");
            let text = format!("`v_low` of {where_} must be below `v_high`");
            let hint = "between both an input keeps its level";
            self.ctx.report("E0034", loc, text, hint, len);
        }
    }

    /// The node name in `key`.
    fn node_of(&mut self, t: &Table, key: &str, where_: &str) {
        if let Some(n) = t.get(key) {
            if let Some(name) = n.as_str() {
                self.node_ref(n, name, &format!("`{key}` of {where_}"));
            }
        }
    }

    /// The value of `key` is above 0. Returns it if it is a number.
    fn positive(&mut self, t: &Table, key: &str, unit: &str, where_: &str) -> Option<f64> {
        let v = self.value(t, key, unit, true, where_, ExprKind::Normal);
        if v.ok && !v.is_expr && v.num <= 0.0 {
            let (loc, len) = self.place(t, key);
            let text = format!("`{key}` of {where_} must be positive");
            self.ctx
                .report("E0033", loc, text, "write a value above 0", len);
        }
        (v.ok && !v.is_expr).then_some(v.num)
    }
}
