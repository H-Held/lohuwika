// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The checker for one part file: state, the file-level pass, `[part]` and
//! `[part.source]`, quality rules and the helpers shared by the other
//! sections (values, expressions, node references, data files).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::ctx::{opt, req, Ctx, Misplaced, VT};
use crate::diag::{Diagnostics, Loc};
use crate::expr::is_reserved_name;
use crate::toml::{self, Node, Table};
use crate::units::{known_units, parse_quantity, QuantityError};
use crate::util::{
    is_category, is_iso_date, is_lower_ident, is_part_id, join_quoted, normalize_newlines,
    parse_semver, split, suggest, suggestion_hint, to_lower, trim,
};

use super::info::{NamedLoc, PartInfo};
use super::spec::{
    ACCEPTED_PART_LICENSES, FORMAT_VERSIONS, OPEN_MODEL_LICENSES, QUALITIES, SOURCE_KINDS,
};

/// Kind of an expression: plain, edge trigger (`on`) or action (`on_enter`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExprKind {
    Normal,
    /// Expression of a branch (`B` element, output): `ddt()` is allowed (LoHuWiKa#216).
    Branch,
    Edge,
    Action,
}

/// An expression waiting for resolution against the model's names.
#[derive(Debug, Clone)]
pub(crate) struct PendingExpr {
    pub(crate) text: String,
    /// Location of the first character of the text.
    pub(crate) loc: Loc,
    pub(crate) kind: ExprKind,
    /// For messages, e.g. "`expr` of output `tach`".
    pub(crate) what: String,
}

/// A value after parsing (SPEC 5.1).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Val {
    pub(crate) ok: bool,
    pub(crate) is_expr: bool,
    pub(crate) num: f64,
}

/// Replaces every byte outside `[A-Za-z0-9_]` (or every run of them) by `_`.
pub(crate) fn sanitize_name(s: &str, collapse: bool) -> String {
    let mut out = String::new();
    let mut in_run = false;
    for c in s.bytes() {
        if c.is_ascii_alphanumeric() || c == b'_' {
            out.push(c as char);
            in_run = false;
        } else if !(collapse && in_run) {
            out.push('_');
            in_run = true;
        }
    }
    to_lower(&out)
}

/// Checks one part file. Problems are reported to `diags`; the returned
/// information is what the cross-file checks need.
pub fn check_part_file(path: &str, display: &str, diags: &mut Diagnostics) -> PartInfo {
    let mut c = PartChecker::new(path, display, diags);
    c.run();
    c.info
}

pub(crate) struct PartChecker<'a> {
    pub(crate) ctx: Ctx<'a>,
    /// Directory of the part file (file system path).
    pub(crate) dir: PathBuf,
    pub(crate) info: PartInfo,
    pub(crate) quality: String,
    /// Expression namespace: name -> kind ("parameter", "signal", ...).
    pub(crate) value_names: BTreeMap<String, String>,
    pub(crate) pin_set: BTreeSet<String>,
    pub(crate) internal_nodes: BTreeSet<String>,
    /// Elements, outputs and branches.
    pub(crate) components: BTreeSet<String>,
    /// Elements that are other parts: `I()` does not take them.
    pub(crate) nested: BTreeSet<String>,
    pub(crate) branch_mode: BTreeMap<String, String>,
    pub(crate) branch_unit: BTreeMap<String, String>,
    pub(crate) curves: BTreeSet<String>,
    pub(crate) states: BTreeSet<String>,
    pub(crate) inputs: BTreeSet<String>,
    pub(crate) features: BTreeSet<String>,
    pub(crate) feature_refs: Vec<NamedLoc>,
    pub(crate) model_exprs: Vec<PendingExpr>,
    pub(crate) nodes_used: BTreeSet<String>,
    pub(crate) has_sm: bool,
    /// The file has `format_version = "0.1"`.
    pub(crate) old_format: bool,
    pub(crate) test_count: usize,
}

/// Hint of E0033 for a number that is not finite.
const FINITE: &str = "`nan`, `inf` and numbers above 1.7e308 are not allowed";

/// Error in a quantity string.
pub(crate) struct QuantityProblem {
    code: &'static str,
    msg: String,
    hint: String,
    /// Offset in the string and length, when only a part of it is wrong.
    part: Option<(usize, usize)>,
}

impl QuantityProblem {
    /// Reports the problem of the value at `loc` with the length `len`.
    pub(crate) fn report(self, diags: &mut Diagnostics, mut loc: Loc, len: usize) {
        let (offset, len) = self.part.unwrap_or((0, len));
        loc.col += offset;
        diags.report(self.code, loc, self.msg, self.hint, len);
    }
}

/// Number of the quantity string `text` for `key`, which is in `unit` (`*`: any).
pub(crate) fn quantity(
    text: &str,
    key: &str,
    unit: &str,
    allow_expr: bool,
    where_: &str,
) -> Result<f64, QuantityProblem> {
    let problem = |code, msg, hint| QuantityProblem {
        code,
        msg,
        hint,
        part: None,
    };
    let q = parse_quantity(text);
    match q.kind() {
        QuantityError::Malformed => {
            let suffix = if allow_expr {
                ", or an expression in braces such as \"{2 * r}\""
            } else {
                ""
            };
            return Err(problem(
                "E0032",
                format!("`{text}` is not a valid quantity"),
                format!("write a number with optional SI prefix and unit, e.g. \"4.7 kOhm\" or \"100 mA\"{suffix}"),
            ));
        }
        QuantityError::UnknownUnit => {
            let sug = suggest(&q.bad_unit, &known_units());
            let hint = if !sug.is_empty() {
                format!("did you mean `{sug}`?")
            } else if !unit.is_empty() && unit != "*" {
                format!("the unit of `{key}` is `{unit}`")
            } else {
                "see the unit list in SPEC.md section 5.3".to_string()
            };
            let msg = format!("unknown unit `{}` in `{text}`", q.bad_unit);
            return Err(QuantityProblem {
                part: Some((q.bad_offset, q.bad_unit.len())),
                ..problem("E0030", msg, hint)
            });
        }
        QuantityError::None => {}
    }
    let found = &q.q.unit;
    if !found.is_empty() && unit != "*" && found != unit {
        let expected = if unit.is_empty() { "1" } else { unit };
        let mut hint = format!("`{key}` is in `{expected}`");
        if unit == "Ohm" && found == "m" {
            hint += "; for milliohm write \"mOhm\"";
        }
        let msg = format!("`{text}` is in `{found}`, but `{key}` in {where_} expects `{expected}`");
        return Err(problem("E0031", msg, hint));
    }
    if !q.q.value.is_finite() {
        let msg = format!("`{key}` in {where_} is not a finite number");
        return Err(problem("E0033", msg, FINITE.to_string()));
    }
    Ok(q.q.value)
}

impl<'a> PartChecker<'a> {
    pub(crate) fn new(path: &str, display: &str, diags: &'a mut Diagnostics) -> Self {
        let info = PartInfo {
            path: path.to_string(),
            display: display.to_string(),
            ..PartInfo::default()
        };
        PartChecker {
            ctx: Ctx::new(diags, display),
            dir: Path::new(path)
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            info,
            quality: String::new(),
            value_names: BTreeMap::new(),
            pin_set: BTreeSet::new(),
            internal_nodes: BTreeSet::new(),
            components: BTreeSet::new(),
            nested: BTreeSet::new(),
            branch_mode: BTreeMap::new(),
            branch_unit: BTreeMap::new(),
            curves: BTreeSet::new(),
            states: BTreeSet::new(),
            inputs: BTreeSet::new(),
            features: BTreeSet::new(),
            feature_refs: Vec::new(),
            model_exprs: Vec::new(),
            nodes_used: BTreeSet::new(),
            has_sm: false,
            old_format: false,
            test_count: 0,
        }
    }

    /// Location at the start of the file.
    fn file_start(&self) -> Loc {
        Loc::new(self.ctx.file.clone(), 1, 1)
    }

    fn run(&mut self) {
        let Some(bytes) = std::fs::read(Path::new(&self.info.path)).ok() else {
            let loc = Loc::new(self.ctx.file.clone(), 0, 0);
            self.ctx.report1(
                "E0002",
                loc,
                "cannot read file",
                "check that the path exists and is readable",
            );
            return;
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        self.info.content = normalize_newlines(&text);
        self.ctx.diags.add_source(&self.ctx.file.clone(), &text);
        let root = match toml::parse_bytes(&bytes) {
            Ok(r) => Arc::new(r),
            Err(e) => {
                let loc = self.ctx.at_pos(e.pos);
                self.ctx.report1(
                    "E0001",
                    loc,
                    e.message,
                    "see https://toml.io/en/v1.0.0 for the syntax; strings need double quotes",
                );
                return;
            }
        };

        // With other line ends the places of the text are not those of `content`.
        self.info.parsed = (self.info.content == text).then(|| Arc::clone(&root));

        // format_version
        self.old_format = root.get("format_version").and_then(Node::as_str) == Some("0.1");
        match root.get("format_version") {
            Some(fv) => {
                let s = fv.as_str();
                if !s.is_some_and(|s| FORMAT_VERSIONS.contains(&s)) {
                    let what = match s {
                        Some(s) => format!("`{s}`"),
                        None => fv.type_name().to_string(),
                    };
                    let loc = self.ctx.at(fv);
                    let len = self.ctx.value_len(fv);
                    self.ctx.report(
                        "E0003",
                        loc,
                        format!("unsupported format_version {what}"),
                        "this validator reads format_version = \"0.1\" and \"0.2\"",
                        len,
                    );
                }
            }
            None => {
                let loc = self.file_start();
                self.ctx.report1(
                    "E0003",
                    loc,
                    "missing `format_version`",
                    "add `format_version = \"0.2\"` at the top of the file",
                );
            }
        }

        let manifest_hint =
            "this looks like a library manifest; manifests must be named `library.toml`";
        self.ctx.keys(
            &root,
            "the part file",
            &[
                opt("format_version", VT::Any),
                req("part", VT::Table),
                req("pins", VT::ArrayOfTables),
                opt("parameters", VT::ArrayOfTables),
                opt("features", VT::ArrayOfTables),
                opt("curves", VT::ArrayOfTables),
                opt("drives", VT::ArrayOfTables),
                opt("inductor", VT::Table),
                opt("power", VT::Table),
                opt("power_states", VT::ArrayOfTables),
                opt("peaks", VT::ArrayOfTables),
                opt("ratings", VT::Table),
                opt("limits", VT::ArrayOfTables),
                opt("registers", VT::Table),
                opt("reference_layout", VT::Table),
                opt("fuse", VT::Table),
                req("model", VT::Table),
                opt("tests", VT::ArrayOfTables),
            ],
            &[
                Misplaced::new("library", manifest_hint),
                Misplaced::new("parts", manifest_hint),
            ],
        );

        let part = root.get("part").and_then(Node::as_table);
        if let Some(p) = part {
            self.check_part(p);
        }
        if let Some(a) = array_of_tables(&root, "pins") {
            self.check_pins(a);
        }
        if let Some(a) = array_of_tables(&root, "features") {
            self.check_features(a);
        }
        if let Some(a) = array_of_tables(&root, "parameters") {
            self.check_parameters(a);
        }
        if let Some(a) = array_of_tables(&root, "curves") {
            self.check_curves(a);
        }
        self.check_drives(&root);
        if let Some(t) = root.get("inductor").and_then(Node::as_table) {
            self.check_inductor(t);
        }
        self.check_power(&root);
        self.check_ratings(&root);
        self.check_limits(&root);
        self.check_reference_layout(&root);
        self.check_fuse(&root);

        let errors_before_model = self.ctx.diags.errors();
        let model = root.get("model").and_then(Node::as_table);
        if let Some(m) = model {
            self.check_model(m);
        }
        self.check_drive_columns(&root);
        self.check_registers(&root);
        self.resolve_all_model();
        if self.ctx.diags.errors() == errors_before_model {
            self.check_windings(&root);
        }

        // feature references (parameters, elements, outputs, branches)
        for fr in std::mem::take(&mut self.feature_refs) {
            if !self.features.contains(&fr.name) {
                let hint = if self.features.is_empty() {
                    format!("declare it with [[features]] name = \"{}\"", fr.name)
                } else {
                    let c: Vec<&str> = self.features.iter().map(String::as_str).collect();
                    suggestion_hint(&fr.name, &c, "features", 12)
                };
                self.ctx.report(
                    "E0060",
                    fr.loc.clone(),
                    format!("unknown feature `{}`", fr.name),
                    hint,
                    fr.len,
                );
            }
        }

        // Unused pins (only if the model itself is consistent)
        if model.is_some() && self.ctx.diags.errors() == errors_before_model {
            if let Some(pins) = root.get("pins").and_then(Node::as_array) {
                for p in pins {
                    let Some(pt) = p.as_table() else { continue };
                    let Some(nm) = self.ctx.str(pt, "name") else {
                        continue;
                    };
                    if !self.nodes_used.contains(&nm) {
                        if let Some(nn) = pt.get("name") {
                            let loc = self.ctx.at(nn);
                            let len = self.ctx.value_len(nn);
                            self.ctx.report(
                                "W0041",
                                loc,
                                format!("pin `{nm}` is not used by the model"),
                                "connect it in the model, or remove the pin if the part does not have it",
                                len,
                            );
                        }
                    }
                }
            }
        }

        if let Some(a) = array_of_tables(&root, "tests") {
            self.check_tests(a);
        }
        if let Some(p) = part {
            self.check_quality(p);
        }

        self.info.features = self.features.iter().cloned().collect();
    }

    // ------------------------------------------------------------ [part]

    fn check_part(&mut self, t: &Table) {
        self.ctx.keys(
            t,
            "[part]",
            &[
                req("id", VT::String),
                req("name", VT::String),
                req("version", VT::String),
                req("category", VT::String),
                req("description", VT::String),
                opt("compatible", VT::ArrayOfStrings),
                req("author", VT::String),
                req("license", VT::String),
                req("quality", VT::String),
                opt("tags", VT::ArrayOfStrings),
                req("source", VT::Table),
            ],
            &[
                Misplaced::new(
                    "pins",
                    "pins are top-level: write [[pins]], not [[part.pins]] or pins inside [part]",
                ),
                Misplaced::new(
                    "parameters",
                    "parameters are top-level: write [[parameters]]",
                ),
                Misplaced::new("model", "the model is top-level: write [model]"),
            ],
        );

        if let Some(n) = t.get("id").filter(|n| n.is_string()) {
            let id = n.as_str().unwrap_or_default().to_string();
            self.info.id = id.clone();
            self.info.id_loc = self.ctx.at(n);
            self.info.id_len = self.ctx.value_len(n);
            self.info.loaded = true;
            if !is_part_id(&id) {
                let mut fixed = sanitize_name(&id, true);
                if !fixed.starts_with("generic_") {
                    fixed = format!("generic_{fixed}");
                }
                let mut hint = format!("part ids match ^generic_[a-z0-9_]+$, e.g. `{fixed}`");
                if id.bytes().any(|c| c.is_ascii_uppercase()) {
                    hint += "; real part numbers belong in `compatible`";
                }
                let loc = self.info.id_loc.clone();
                let len = self.info.id_len;
                self.ctx
                    .report("E0010", loc, format!("invalid part id `{id}`"), hint, len);
            }
        }
        if let Some(n) = t.get("version").filter(|n| n.is_string()) {
            let v = n.as_str().unwrap_or_default().to_string();
            self.info.version = v.clone();
            if parse_semver(&v).is_none() {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0014",
                    loc,
                    format!("invalid version `{v}`"),
                    "use a semantic version MAJOR.MINOR.PATCH, e.g. \"0.1.0\"",
                    len,
                );
            }
        }
        if let Some(n) = t.get("category").filter(|n| n.is_string()) {
            let c = n.as_str().unwrap_or_default().to_string();
            if !is_category(&c) {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0012",
                    loc,
                    format!("category `{c}` is not valid"),
                    "use lower-case words separated by `/`, e.g. \"passive/resistor\"",
                    len,
                );
            }
        }
        if let Some(n) = t.get("license").filter(|n| n.is_string()) {
            let l = n.as_str().unwrap_or_default().to_string();
            if !ACCEPTED_PART_LICENSES.contains(&l.as_str()) {
                let s = suggest(&l, ACCEPTED_PART_LICENSES);
                let hint = if s.is_empty() {
                    "part data must be licensed as `CC-BY-4.0` or `CC0-1.0`".to_string()
                } else {
                    format!("did you mean `{s}`? Part data must be `CC-BY-4.0` or `CC0-1.0`")
                };
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0021",
                    loc,
                    format!("licence `{l}` is not accepted for part data"),
                    hint,
                    len,
                );
            }
        }
        if let Some(q) = self.ctx.choice(t, "quality", QUALITIES, "[part]") {
            self.quality = q;
        }
        if let Some(s) = t.get("source").and_then(Node::as_table) {
            self.check_source(s);
        }
    }

    fn check_source(&mut self, s: &Table) {
        self.ctx.keys(
            s,
            "[part.source]",
            &[
                opt("kind", VT::String),
                opt("title", VT::String),
                opt("vendor", VT::String),
                opt("document_id", VT::String),
                opt("revision", VT::String),
                opt("section", VT::String),
                opt("date", VT::String),
                opt("url", VT::String),
                opt("model_license", VT::String),
                opt("notes", VT::String),
            ],
            &[],
        );
        let missing = |this: &mut Self, key: &str, why: &str| {
            let v = this.ctx.str(s, key);
            if v.as_deref().is_some_and(|v| !trim(v).is_empty()) {
                return;
            }
            let loc = if v.is_some() {
                this.ctx.key_at(s, key)
            } else {
                this.ctx.at_table(s)
            };
            this.ctx.report1(
                "E0020",
                loc,
                format!("source is missing `{key}`{why}"),
                format!("add `{key} = \"...\"` to [part.source]; see SPEC.md section 4.3"),
            );
        };
        if !s.contains("kind") {
            missing(self, "kind", "");
        }
        missing(self, "title", "");
        if let Some(kind) = self.ctx.choice(s, "kind", SOURCE_KINDS, "[part.source]") {
            if matches!(
                kind.as_str(),
                "datasheet" | "application_note" | "spice_model"
            ) {
                missing(self, "vendor", &format!(" (required for kind `{kind}`)"));
            }
            if kind == "measurement" {
                missing(self, "date", " (required for kind `measurement`)");
            }
            if kind == "spice_model" {
                match self.ctx.str(s, "model_license") {
                    None => missing(self, "model_license", " (required for kind `spice_model`)"),
                    Some(ml) => {
                        if !OPEN_MODEL_LICENSES.contains(&ml.as_str()) {
                            if let Some(n) = s.get("model_license") {
                                let loc = self.ctx.at(n);
                                let len = self.ctx.value_len(n);
                                self.ctx.report(
                                    "E0021",
                                    loc,
                                    format!("SPICE model licence `{ml}` is not an accepted open licence"),
                                    format!(
                                        "only openly licensed models may be converted ({}); vendor models with proprietary terms must not be used",
                                        join_quoted(OPEN_MODEL_LICENSES, 0)
                                    ),
                                    len,
                                );
                            }
                        }
                    }
                }
            } else if s.contains("model_license") {
                let loc = self.ctx.key_at(s, "model_license");
                self.ctx.report(
                    "E0004",
                    loc,
                    format!(
                        "key `model_license` is not allowed in [part.source] with kind `{kind}`"
                    ),
                    "`model_license` is only used with kind = \"spice_model\"",
                    13,
                );
            }
        }
        if let Some(d) = s.get("date").filter(|d| d.is_string()) {
            let dv = d.as_str().unwrap_or_default();
            if !is_iso_date(dv) {
                let loc = self.ctx.at(d);
                let len = self.ctx.value_len(d);
                self.ctx.report(
                    "E0006",
                    loc,
                    "`date` in [part.source] must be an ISO date YYYY-MM-DD",
                    "e.g. \"2026-11-27\"",
                    len,
                );
            }
        }
    }

    fn check_quality(&mut self, part: &Table) {
        let src = part.get("source").and_then(Node::as_table);
        let qn = part.get("quality");
        let qloc = qn.map_or_else(|| self.file_start(), |n| self.ctx.at(n));
        let qlen = qn.map_or(1, |n| self.ctx.value_len(n));
        if self.quality == "vendor-verified" {
            self.ctx.report(
                "E0022",
                qloc,
                "quality `vendor-verified` cannot be used in format 0.1",
                "vendor verification needs signatures (roadmap stage 5); use `datasheet` or `measured`",
                qlen,
            );
            return;
        }
        if self.quality == "datasheet" || self.quality == "measured" {
            let mut missing: Vec<&str> = Vec::new();
            let kind = src
                .and_then(|s| self.ctx.str(s, "kind"))
                .unwrap_or_default();
            let has = |key: &str| src.is_some_and(|s| self.ctx.str(s, key).is_some());
            if self.quality == "datasheet" {
                if !matches!(kind.as_str(), "datasheet" | "application_note" | "standard") {
                    missing
                        .push("source.kind = \"datasheet\", \"application_note\" or \"standard\"");
                }
                if kind != "standard" && !has("vendor") {
                    missing.push("source.vendor");
                }
                if !has("revision") {
                    missing.push("source.revision");
                }
                if !has("section") {
                    missing.push("source.section");
                }
            } else {
                if kind != "measurement" {
                    missing.push("source.kind = \"measurement\"");
                }
                if !has("date") {
                    missing.push("source.date");
                }
            }
            if self.test_count == 0 {
                missing.push("at least one [[tests]] entry");
            }
            if !missing.is_empty() {
                let list = missing.join(", ");
                self.ctx.report(
                    "E0022",
                    qloc,
                    format!("quality `{}` requires {list}", self.quality),
                    "add the missing information, or set quality = \"draft\"",
                    qlen,
                );
            }
            return;
        }
        if self.test_count == 0 && !self.quality.is_empty() {
            let loc = if self.info.id_loc.line > 0 {
                self.info.id_loc.clone()
            } else {
                self.ctx.at_table(part)
            };
            let len = self.info.id_len;
            self.ctx.report(
                "W0110",
                loc,
                "part has no reference tests",
                "add at least one [[tests]] entry with an expected value (SPEC.md section 14)",
                len,
            );
        }
    }

    // ------------------------------------------------------------ helpers

    /// Parses a value of a key: a number, a quantity with unit, or (if
    /// allowed) an expression in braces. Reports problems.
    pub(crate) fn value(
        &mut self,
        t: &Table,
        key: &str,
        unit: &str,
        allow_expr: bool,
        where_: &str,
        kind: ExprKind,
    ) -> Val {
        let mut v = Val::default();
        let Some(n) = t.get(key) else { return v };
        if n.is_number() {
            v.ok = self.finite(t, key, where_);
            v.num = n.as_f64().unwrap_or(0.0);
            return v;
        }
        let Some(text) = n.as_str() else { return v };
        let tr = trim(text);
        if tr.starts_with('{') {
            if !allow_expr {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!("`{key}` in {where_} must be a number or quantity, not an expression"),
                    "write a fixed value such as \"5 V\"",
                    len,
                );
                return v;
            }
            if !tr.ends_with('}') {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0080",
                    loc,
                    format!("expression in `{key}` starts with `{{` but does not end with `}}`"),
                    "write the whole value as \"{expression}\"",
                    len,
                );
                return v;
            }
            let open = text.find('{').unwrap_or(0);
            let close = text.rfind('}').unwrap_or(text.len());
            v.ok = true;
            v.is_expr = true;
            let inner = text.get(open + 1..close).unwrap_or("").to_string();
            self.add_expr(n, &inner, open + 1, kind, format!("`{key}` in {where_}"));
            return v;
        }
        match quantity(text, key, unit, allow_expr, where_) {
            Ok(num) => {
                v.ok = true;
                v.num = num;
            }
            Err(p) => {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                p.report(self.ctx.diags, loc, len);
            }
        }
        v
    }

    /// False, with E0033, if the key holds the TOML number `nan`, `inf` or `-inf`.
    pub(crate) fn finite(&mut self, t: &Table, key: &str, where_: &str) -> bool {
        match t.get(key) {
            Some(n) if n.as_f64().is_some_and(|v| !v.is_finite()) => {
                self.not_finite(n, key, where_);
                false
            }
            _ => true,
        }
    }

    /// Reports the value `n` of `key`, which is no finite number.
    pub(crate) fn not_finite(&mut self, n: &Node, key: &str, where_: &str) {
        let loc = self.ctx.at(n);
        let len = self.ctx.value_len(n);
        self.ctx.report(
            "E0033",
            loc,
            format!("`{key}` in {where_} is not a finite number"),
            FINITE,
            len,
        );
    }

    /// Records an expression at `offset` bytes into the node's text.
    pub(crate) fn add_expr(
        &mut self,
        n: &Node,
        text: &str,
        offset: usize,
        kind: ExprKind,
        what: String,
    ) {
        let mut loc = self.ctx.at(n);
        loc.col += 1 + offset;
        self.model_exprs.push(PendingExpr {
            text: text.to_string(),
            loc,
            kind,
            what,
        });
    }

    /// Records a key that is always an expression, so it has no braces (SPEC 5.1, E0080).
    pub(crate) fn expression(&mut self, t: &Table, key: &str, where_: &str, kind: ExprKind) {
        let Some(n) = t.get(key) else { return };
        let Some(s) = n.as_str() else { return };
        let tr = trim(s);
        if !(tr.starts_with('{') && tr.ends_with('}')) {
            return self.expression_or_braced(t, key, where_, kind);
        }
        let mut loc = self.ctx.at(n);
        loc.col += 1 + s.find('{').unwrap_or(0);
        self.ctx.report(
            "E0080",
            loc,
            format!("`{key}` in {where_} must be an expression without braces"),
            "braces are only for keys that also take a number; remove `{` and `}`",
            1,
        );
    }

    /// Records an expression key of `[[limits]]`, where both programs also take braces.
    pub(crate) fn expression_or_braced(
        &mut self,
        t: &Table,
        key: &str,
        where_: &str,
        kind: ExprKind,
    ) {
        let Some(n) = t.get(key) else { return };
        let Some(s) = n.as_str() else { return };
        let mut text = s.to_string();
        let mut offset = 0usize;
        let tr = trim(s);
        if tr.starts_with('{') && tr.ends_with('}') {
            // Braces are optional here; accept them.
            offset = s.find('{').unwrap_or(0) + 1;
            let close = s.rfind('}').unwrap_or(s.len());
            text = s.get(offset..close).unwrap_or("").to_string();
        }
        self.add_expr(n, &text, offset, kind, format!("`{key}` in {where_}"));
    }

    /// Reads and checks a `name` key that must be a lower-case identifier.
    /// Returns the name (kept even if invalid) or `None` if absent.
    pub(crate) fn check_lower_name(
        &mut self,
        t: &Table,
        where_: &str,
        reserved_check: bool,
    ) -> Option<String> {
        let n = t.get("name")?;
        let out = n.as_str()?.to_string();
        if !is_lower_ident(&out) {
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            let fixed = sanitize_name(&out, false);
            self.ctx.report(
                "E0012",
                loc,
                format!("name `{out}` of {where_} is not valid"),
                format!("use lower-case letters, digits and `_`, starting with a letter, e.g. `{fixed}`"),
                len,
            );
            return Some(out);
        }
        if reserved_check && is_reserved_name(&out) {
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            self.ctx.report(
                "E0012",
                loc,
                format!("name `{out}` of {where_} is reserved"),
                format!("built-in variables and function names cannot be used as names; choose e.g. `{out}_value`"),
                len,
            );
        }
        Some(out)
    }

    /// Registers a value name; reports E0013 if it is already used.
    pub(crate) fn define_value_name(&mut self, name: &str, kind: &str, t: &Table) -> bool {
        if let Some(existing) = self.value_names.get(name).cloned() {
            let (loc, len) = match t.get("name") {
                Some(n) => (self.ctx.at(n), self.ctx.value_len(n)),
                None => (self.ctx.at_table(t), 1),
            };
            self.ctx.report(
                "E0013",
                loc,
                format!("name `{name}` is already used by a {existing}"),
                if self.info.drives.is_empty() && kind != "drive" {
                    "parameters, signals, variables, inputs and curves share one namespace; rename one of them"
                } else {
                    "parameters, drives, signals, variables, inputs and curves share one namespace; rename one of them"
                },
                len,
            );
            return false;
        }
        self.value_names.insert(name.to_string(), kind.to_string());
        true
    }

    /// A node name used in an element or output: must be a pin, an internal
    /// node or `0`.
    pub(crate) fn node_ref(&mut self, n: &Node, name: &str, where_: &str) {
        self.nodes_used.insert(name.to_string());
        if self.pin_set.contains(name) || self.internal_nodes.contains(name) || name == "0" {
            return;
        }
        let mut cands: Vec<String> = self.pin_set.iter().cloned().collect();
        cands.extend(self.internal_nodes.iter().cloned());
        let loc = self.ctx.at(n);
        let len = self.ctx.value_len(n);
        let hint = suggestion_hint(name, &cands, "nodes (pins, internal_nodes, `0`)", 12);
        self.ctx.report(
            "E0040",
            loc,
            format!("unknown node `{name}` in {where_}"),
            hint,
            len,
        );
    }

    /// Checks the node array of a key: names and count.
    pub(crate) fn check_nodes_array(
        &mut self,
        t: &Table,
        key: &str,
        where_: &str,
        nmin: usize,
        nmax: usize,
        node_names: &str,
    ) {
        let Some(n) = t.get(key) else { return };
        let Some(a) = n.as_array() else { return };
        for e in a {
            if let Some(s) = e.as_str() {
                self.node_ref(e, s, where_);
            } else {
                let loc = self.ctx.at(e);
                let len = self.ctx.value_len(e);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!(
                        "node names in {where_} must be strings, found {}",
                        e.type_name()
                    ),
                    "write node names in quotes, e.g. \"0\"",
                    len,
                );
            }
        }
        let cnt = a.len();
        if cnt < nmin || cnt > nmax {
            let expect = if nmin == nmax {
                nmin.to_string()
            } else {
                format!("{nmin} or {nmax}")
            };
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            self.ctx.report(
                "E0042",
                loc,
                format!("{where_} needs {expect} nodes, found {cnt}"),
                format!("node order: {node_names}"),
                len,
            );
        }
    }

    /// Records a feature name used by a parameter, element or output.
    pub(crate) fn feature_ref(&mut self, t: &Table, key: &str) {
        if let Some(n) = t.get(key) {
            if let Some(s) = n.as_str() {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.feature_refs.push(NamedLoc {
                    name: s.to_string(),
                    loc,
                    len,
                });
            }
        }
    }

    /// Checks a data file path relative to the part file. Returns the file
    /// system path and the display path when the file exists.
    pub(crate) fn data_file(&mut self, t: &Table, key: &str) -> Option<(String, String)> {
        let n = t.get(key)?;
        let rel = n.as_str()?;
        let (loc, len) = (self.ctx.at(n), self.ctx.value_len(n));
        self.data_file_at(rel, loc, len)
    }

    /// [`Self::data_file`] for the path `rel` written at `loc`.
    pub(crate) fn data_file_at(
        &mut self,
        rel: &str,
        loc: Loc,
        len: usize,
    ) -> Option<(String, String)> {
        let rel = rel.to_string();
        let mut bad = rel.is_empty()
            || rel.starts_with('/')
            || rel.contains('\\')
            || (rel.len() > 1 && rel.as_bytes()[1] == b':');
        if split(&rel, '/').contains(&"..") {
            bad = true;
        }
        if bad {
            self.ctx.report(
                "E0095",
                loc,
                format!("data file path `{rel}` is not allowed"),
                "use a relative path with `/` that stays inside the directory of the part file, e.g. \"data/curve.csv\"",
                len,
            );
            return None;
        }
        let p = self.dir.join(&rel);
        let parent = crate::paths::parent_display(&self.ctx.file);
        let display = crate::util::display_path(&if parent.is_empty() {
            rel.clone()
        } else {
            format!("{parent}/{rel}")
        });
        if !p.is_file() {
            self.ctx.report(
                "E0090",
                loc,
                format!("data file `{rel}` not found"),
                format!("the path is relative to the part file; expected it at `{display}`"),
                len,
            );
            return None;
        }
        if !self.info.data_files.contains(&rel) {
            self.info.data_files.push(rel);
        }
        Some((p.to_string_lossy().into_owned(), display))
    }
}

/// The array node of a key, if the key holds an array of tables (an empty
/// array counts).
pub(super) fn array_of_tables<'t>(t: &'t Table, key: &str) -> Option<&'t Node> {
    let n = t.get(key)?;
    if crate::ctx::matches(n, VT::ArrayOfTables) {
        Some(n)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
