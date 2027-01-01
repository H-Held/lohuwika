// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Table of timing tolerances per communication protocol (LoHuWiKa#041):
//! `library/comm/tolerances.toml`. Docs: `docs/api/comm-tolerance.md`.

use std::collections::BTreeSet;

use crate::ctx::{Ctx, KeySpec, VT};
use crate::diag::Diagnostics;
use crate::toml::{Node, Table};

/// The default table, part of the program.
const BUILTIN: &str = include_str!("../../../library/comm/tolerances.toml");
/// Key that marks a tolerance table, and its only version.
pub const FORMAT_KEY: &str = "comm_format";
const FORMAT: &str = "0.1";

/// What a row limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// Mismatch between both sides, percent.
    Percent,
    /// Highest clock of the transmitting side.
    Hertz,
}

impl Unit {
    /// As in the file.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Unit::Percent => "%",
            Unit::Hertz => "Hz",
        }
    }
}

/// Where the limit comes from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Value(f64),
    /// `status = "part"`: a value of the receiving part.
    Part,
    /// `status = "missing"`: not known, no check.
    Missing,
}

/// One row.
#[derive(Clone, Debug, PartialEq)]
pub struct Tolerance {
    pub protocol: String,
    pub mode: String,
    /// Other modes with the same limit.
    pub also: Vec<String>,
    pub unit: Unit,
    pub limit: Limit,
    /// Physical limit of the protocol, in `unit`.
    pub hard_limit: Option<f64>,
    /// Empty only for a missing limit.
    pub source: String,
    pub verified: bool,
}

/// The rows, in file order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tolerances(pub Vec<Tolerance>);

impl Tolerances {
    /// The default table.
    #[must_use]
    pub fn builtin() -> Self {
        // `tests/comm.rs` checks that the file has no error.
        crate::toml::parse(BUILTIN).map_or_else(
            |_| Self::default(),
            |doc| read(&doc, "tolerances.toml", &mut Diagnostics::new()),
        )
    }

    /// Row and exact name of `mode`; upper and lower case are the same.
    #[must_use]
    pub fn find(&self, protocol: &str, mode: &str) -> Option<(&Tolerance, &str)> {
        self.0
            .iter()
            .filter(|t| t.protocol.eq_ignore_ascii_case(protocol))
            .find_map(|t| {
                let mut names = std::iter::once(&t.mode).chain(&t.also);
                let name = names.find(|m| m.eq_ignore_ascii_case(mode))?;
                Some((t, name.as_str()))
            })
    }

    /// `uart: 5N1, 5N2, ...; i2c: ...` for messages.
    #[must_use]
    pub fn known(&self) -> String {
        let mut protocols: Vec<(&str, Vec<&str>)> = Vec::new();
        for t in &self.0 {
            let modes = std::iter::once(&t.mode).chain(&t.also).map(String::as_str);
            match protocols.iter_mut().find(|p| p.0 == t.protocol) {
                Some(p) => p.1.extend(modes),
                None => protocols.push((&t.protocol, modes.collect())),
            }
        }
        let one = |(p, modes): &(&str, Vec<&str>)| format!("{p}: {}", modes.join(", "));
        protocols.iter().map(one).collect::<Vec<_>>().join("; ")
    }
}

const ROW_KEYS: [(&str, VT, bool); 9] = [
    ("protocol", VT::String, true),
    ("mode", VT::String, true),
    ("also", VT::ArrayOfStrings, false),
    ("unit", VT::String, true),
    ("limit", VT::Number, false),
    ("hard_limit", VT::Number, false),
    ("status", VT::String, false),
    ("source", VT::String, false),
    ("verified", VT::Bool, false),
];

fn specs(keys: &[(&'static str, VT, bool)]) -> Vec<KeySpec> {
    let spec = |(name, vt, required): &(&'static str, VT, bool)| KeySpec {
        name,
        vt: *vt,
        required: *required,
    };
    keys.iter().map(spec).collect()
}

/// Read the table `doc` of `file`; problems go to `diags`, rows with a problem are left out.
pub fn read(doc: &Table, file: &str, diags: &mut Diagnostics) -> Tolerances {
    let mut c = Ctx::new(diags, file);
    let top = [
        (FORMAT_KEY, VT::String, true),
        ("tolerance", VT::ArrayOfTables, true),
    ];
    c.keys(doc, "the tolerance table", &specs(&top), &[]);
    if let Some(v) = doc.get(FORMAT_KEY).filter(|v| v.as_str() != Some(FORMAT)) {
        let loc = c.at(v);
        let hint = format!("this program reads `{FORMAT_KEY} = \"{FORMAT}\"`");
        c.report1("E0003", loc, format!("unsupported `{FORMAT_KEY}`"), hint);
    }
    let mut rows = Tolerances::default();
    let mut names = BTreeSet::new();
    let list = doc.get("tolerance").and_then(Node::as_array).unwrap_or(&[]);
    for t in list.iter().filter_map(Node::as_table) {
        rows.0.extend(row(&mut c, t, &mut names));
    }
    rows
}

fn row(c: &mut Ctx<'_>, t: &Table, names: &mut BTreeSet<(String, String)>) -> Option<Tolerance> {
    let protocol = c.str(t, "protocol").unwrap_or_default();
    let mode = c.str(t, "mode").unwrap_or_default();
    let place = format!("tolerance `{protocol} {mode}`");
    let mut ok = c.keys(t, &place, &specs(&ROW_KEYS), &[]);
    let status = c.choice(t, "status", &["missing", "part"], &place);
    let unit = c.choice(t, "unit", &["%", "Hz"], &place);
    ok &= unit.is_some() && (status.is_some() || !t.contains("status"));
    let source = c.str(t, "source").unwrap_or_default();
    if source.trim().is_empty() && status.as_deref() != Some("missing") {
        ok = false;
        let loc = c.at_table(t);
        let hint = "name the document and section, or write `status = \"missing\"`";
        c.report1(
            "E0005",
            loc,
            format!("missing key `source` in {place}"),
            hint,
        );
    }
    let number = |key: &str| t.get(key).and_then(Node::as_f64);
    if status.is_none() && !t.contains("limit") {
        ok = false;
        let loc = c.at_table(t);
        let hint = "add `limit = ...`, or `status = \"missing\"` when it is not known";
        c.report1(
            "E0005",
            loc,
            format!("missing key `limit` in {place}"),
            hint,
        );
    }
    if let Some(s) = status.as_ref().filter(|_| t.contains("limit")) {
        ok = false;
        let loc = c.key_at(t, "limit");
        let hint = "remove one of the two keys";
        let text = format!("`limit` with `status = \"{s}\"` in {place}");
        c.report1("E0004", loc, text, hint);
    }
    for key in ["limit", "hard_limit"] {
        if number(key).is_some_and(|v| !v.is_finite() || v <= 0.0) {
            ok = false;
            let loc = c.key_at(t, key);
            c.report1(
                "E0006",
                loc,
                format!("`{key}` in {place} must be above 0"),
                "",
            );
        }
    }
    let also = c.strings(t, "also");
    for m in std::iter::once(&mode).chain(&also) {
        if !names.insert((protocol.to_ascii_lowercase(), m.to_ascii_lowercase())) {
            ok = false;
            let loc = c.at_table(t);
            let text = format!("mode `{protocol} {m}` given twice");
            c.report1("E0004", loc, text, "every mode has one limit");
        }
    }
    ok.then(|| Tolerance {
        unit: if unit.as_deref() == Some("Hz") {
            Unit::Hertz
        } else {
            Unit::Percent
        },
        limit: match (status.as_deref(), number("limit")) {
            (Some("part"), _) => Limit::Part,
            (_, Some(v)) => Limit::Value(v),
            _ => Limit::Missing,
        },
        hard_limit: number("hard_limit"),
        verified: c.boolean(t, "verified").unwrap_or(true),
        protocol,
        mode,
        also,
        source,
    })
}

#[cfg(test)]
mod tests;
