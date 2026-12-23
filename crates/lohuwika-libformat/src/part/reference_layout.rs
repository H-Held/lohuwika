// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[reference_layout]` (SPEC section 6.4, LoHuWiKa#101): where the manufacturer places the
//! capacitors of an IC, as facts with their source.

use std::collections::BTreeSet;

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};
use crate::util::{fmt_g, is_lower_ident, trim};

use super::checker::{array_of_tables, PartChecker};
use super::info::{ReferenceLayout, ReferenceRole};

const SOURCE_KEYS: [&str; 3] = ["title", "revision", "section"];

impl PartChecker<'_> {
    /// Check `[reference_layout]` of the part file `root`.
    pub(crate) fn check_reference_layout(&mut self, root: &Table) {
        let Some(t) = root.get("reference_layout").and_then(Node::as_table) else {
            return;
        };
        let where_ = "[reference_layout]";
        let loc = self.ctx.at_table(t);
        self.needs_new_format(loc, "`[reference_layout]`");
        self.ctx.keys(
            t,
            where_,
            &[req("source", VT::Table), req("roles", VT::ArrayOfTables)],
            &[],
        );
        let mut layout = ReferenceLayout::default();
        if let Some(s) = t.get("source").and_then(Node::as_table) {
            let source = "[reference_layout.source]";
            self.ctx
                .keys(s, source, &SOURCE_KEYS.map(|k| req(k, VT::String)), &[]);
            for key in SOURCE_KEYS {
                if self.ctx.str(s, key).is_some_and(|v| trim(&v).is_empty()) {
                    let (loc, len) = self.place(s, key);
                    let text = format!("`{key}` in {source} is empty");
                    let hint = "name the document, its revision and the section";
                    self.ctx.report("E0020", loc, text, hint, len);
                }
            }
            let [title, revision, section] =
                SOURCE_KEYS.map(|k| self.ctx.str(s, k).unwrap_or_default());
            layout.title = title;
            layout.revision = revision;
            layout.section = section;
        }
        if let Some(n) = array_of_tables(t, "roles") {
            let list = n.as_array().unwrap_or_default();
            if list.is_empty() {
                let (loc, len) = self.place(t, "roles");
                let text = "[reference_layout] needs at least one role";
                let hint = "add a [[reference_layout.roles]] entry";
                self.ctx.report("E0005", loc, text, hint, len);
            }
            let mut names = BTreeSet::new();
            for (i, t) in list.iter().filter_map(Node::as_table).enumerate() {
                let role = self.check_reference_role(t, i, &mut names);
                layout.roles.extend(role);
            }
        }
        self.info.reference_layout = Some(layout);
    }

    fn check_reference_role(
        &mut self,
        t: &Table,
        i: usize,
        names: &mut BTreeSet<String>,
    ) -> Option<ReferenceRole> {
        let mut where_ = format!("[[reference_layout.roles]] entry {}", i + 1);
        let complete = self.ctx.keys(
            t,
            &where_,
            &[
                req("role", VT::String),
                req("pin", VT::String),
                req("offset_mm", VT::Array),
                opt("rotation_deg", VT::Number),
                req("max_distance_mm", VT::Number),
            ],
            &[],
        );
        let role = self.ctx.str(t, "role").unwrap_or_default();
        if t.contains("role") && !is_lower_ident(&role) {
            let (loc, len) = self.place(t, "role");
            let text = format!("name `{role}` of {where_} is not valid");
            let hint = "use lower-case letters, digits and `_`, starting with a letter";
            self.ctx.report("E0012", loc, text, hint, len);
        } else if !role.is_empty() {
            where_ = format!("role `{role}`");
            if !names.insert(role.clone()) {
                let (loc, len) = self.place(t, "role");
                let text = format!("role `{role}` is defined twice");
                self.ctx
                    .report("E0013", loc, text, "role names must be unique", len);
            }
        }
        let pin = self.ctx.str(t, "pin").unwrap_or_default();
        if t.contains("pin") && trim(&pin).is_empty() {
            let (loc, len) = self.place(t, "pin");
            let text = format!("`pin` in {where_} must be a pad number of the footprint");
            self.ctx.report("E0006", loc, text, "e.g. \"24\"", len);
        }
        let finite = |n: &Node| n.as_f64().filter(|v| v.is_finite());
        let offset = t.get("offset_mm").filter(|n| n.is_array());
        let offset_mm = offset.and_then(|n| match n.as_array() {
            Some([x, y]) => finite(x).zip(finite(y)),
            _ => None,
        });
        if offset.is_some() && offset_mm.is_none() {
            let (loc, len) = self.place(t, "offset_mm");
            let text = format!("`offset_mm` in {where_} must be [x, y], two numbers in mm");
            let hint = "from the origin of the footprint of the IC, y down, e.g. [2.5, -1.0]";
            self.ctx.report("E0006", loc, text, hint, len);
        }
        let rotation = t.get("rotation_deg").filter(|n| n.is_number());
        let rotation_deg = rotation.and_then(finite);
        if rotation.is_some() && rotation_deg.is_none() {
            let (loc, len) = self.place(t, "rotation_deg");
            let text = format!("`rotation_deg` in {where_} must be a finite number");
            self.ctx.report("E0006", loc, text, "e.g. 90", len);
        }
        let limit = t.get("max_distance_mm").and_then(Node::as_f64);
        let max_distance_mm = limit.filter(|v| v.is_finite() && *v > 0.0);
        if let (Some(v), None) = (limit, max_distance_mm) {
            let (loc, len) = self.place(t, "max_distance_mm");
            let text = format!(
                "`max_distance_mm` ({}) in {where_} must be positive",
                fmt_g(v)
            );
            let hint = "largest distance from the reference position in mm";
            self.ctx.report("E0033", loc, text, hint, len);
        }
        complete.then_some(ReferenceRole {
            role,
            pin,
            offset_mm: offset_mm?,
            rotation_deg,
            max_distance_mm: max_distance_mm?,
        })
    }
}
