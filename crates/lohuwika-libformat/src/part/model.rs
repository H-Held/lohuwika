// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[model]` (SPEC section 9): the kind-specific keys, primitives, internal
//! nodes and elements (including `[[tests.elements]]`).

use std::collections::BTreeSet;

use crate::ctx::{matches, opt, req, vt_name, KeySpec, Misplaced, VT};
use crate::diag::Loc;
use crate::toml::{Node, Table};
use crate::util::{is_element_name, is_pin_name, join_quoted, suggest, suggestion_hint};

use super::checker::{ExprKind, PartChecker};
use super::info::{GivenKind, GivenValue, NamedLoc, PartRef};
use super::spec::{find_prim, prim_types, PrimSpec, MODEL_KINDS};

/// Message of E0006 for the parameter `key` with a value of the type `found`.
pub(crate) fn no_value_text(key: &str, where_: &str, found: &str) -> String {
    let want = vt_name(VT::Value);
    format!("`{key}` in {where_} must be {want}, found {found}")
}

impl PartChecker<'_> {
    pub(crate) fn check_model(&mut self, m: &Table) {
        let kind = self.ctx.choice(m, "kind", MODEL_KINDS, "[model]");
        if !m.contains("kind") {
            let loc = self.ctx.at_table(m);
            self.ctx.report1(
                "E0005",
                loc,
                "missing required key `kind` in [model]",
                "add kind = \"primitive\", \"subcircuit\", \"behavioral\", \"load\" or \"noise_source\"",
            );
            return;
        }
        let Some(kind) = kind else { return };

        const ALL: [&str; 11] = [
            "element",
            "nodes",
            "params",
            "polarity",
            "elements",
            "internal_nodes",
            "signals",
            "outputs",
            "branches",
            "noise",
            "state_machine",
        ];
        let mut spec: Vec<KeySpec> = vec![req("kind", VT::String), opt("description", VT::String)];
        match kind.as_str() {
            "primitive" => spec.extend([
                req("element", VT::String),
                req("nodes", VT::Array),
                opt("params", VT::Table),
                opt("polarity", VT::String),
            ]),
            "subcircuit" => spec.extend([
                req("elements", VT::ArrayOfTables),
                opt("internal_nodes", VT::ArrayOfStrings),
                opt("signals", VT::ArrayOfTables),
            ]),
            "behavioral" => spec.extend([
                req("outputs", VT::ArrayOfTables),
                opt("internal_nodes", VT::ArrayOfStrings),
                opt("elements", VT::ArrayOfTables),
                opt("signals", VT::ArrayOfTables),
            ]),
            "load" => spec.extend([
                req("branches", VT::ArrayOfTables),
                opt("internal_nodes", VT::ArrayOfStrings),
                opt("elements", VT::ArrayOfTables),
                opt("signals", VT::ArrayOfTables),
                opt("outputs", VT::ArrayOfTables),
                opt("state_machine", VT::Table),
            ]),
            _ => spec.push(req("noise", VT::Table)),
        }
        let mut misplaced: Vec<Misplaced> = Vec::new();
        for k in ALL {
            if spec.iter().any(|s| s.name == k) {
                continue;
            }
            let kinds: &[&str] = match k {
                "element" | "nodes" | "params" | "polarity" => &["primitive"],
                "elements" | "internal_nodes" | "signals" => &["subcircuit", "behavioral", "load"],
                "outputs" => &["behavioral", "load"],
                "branches" | "state_machine" => &["load"],
                _ => &["noise_source"],
            };
            misplaced.push(Misplaced::new(
                k,
                format!(
                    "`{k}` is only used with model kind {}; this model has kind `{kind}`",
                    join_quoted(kinds, 0)
                ),
            ));
        }
        self.ctx
            .keys(m, &format!("[model] of kind `{kind}`"), &spec, &misplaced);

        if kind == "primitive" {
            self.check_primitive(m);
            return;
        }
        if kind == "noise_source" {
            if let Some(n) = m.get("noise").and_then(Node::as_table) {
                self.check_noise(n);
            }
            return;
        }
        // internal nodes
        if let Some(n) = m
            .get("internal_nodes")
            .filter(|n| matches(n, VT::ArrayOfStrings))
        {
            for e in n.as_array().unwrap_or_default() {
                let name = e.as_str().unwrap_or_default().to_string();
                if !is_pin_name(&name) || name == "0" {
                    let loc = self.ctx.at(e);
                    let len = self.ctx.value_len(e);
                    self.ctx.report(
                        "E0012",
                        loc,
                        format!("internal node name `{name}` is not valid"),
                        "use letters, digits and `_`; `0` is the global ground and cannot be declared",
                        len,
                    );
                } else if self.pin_set.contains(&name) {
                    let loc = self.ctx.at(e);
                    let len = self.ctx.value_len(e);
                    self.ctx.report(
                        "E0013",
                        loc,
                        format!("internal node `{name}` has the name of a pin"),
                        "pins are nodes already; remove it from internal_nodes or rename it",
                        len,
                    );
                } else if !self.internal_nodes.insert(name.clone()) {
                    let loc = self.ctx.at(e);
                    let len = self.ctx.value_len(e);
                    self.ctx.report(
                        "E0013",
                        loc,
                        format!("internal node `{name}` is listed twice"),
                        "",
                        len,
                    );
                }
            }
        }
        let sm = m.get("state_machine").and_then(Node::as_table);
        self.has_sm = sm.is_some();
        if let Some(a) = m.get("signals").filter(|n| matches(n, VT::ArrayOfTables)) {
            self.check_signals(a);
        }
        if let Some(sm) = sm {
            self.check_state_machine(sm);
        }
        if let Some(a) = m.get("elements").filter(|n| matches(n, VT::ArrayOfTables)) {
            let mut comps = std::mem::take(&mut self.components);
            for (i, e) in a.as_array().unwrap_or_default().iter().enumerate() {
                if let Some(et) = e.as_table() {
                    self.check_element(
                        et,
                        &format!("[[model.elements]] entry {}", i + 1),
                        false,
                        None,
                        &mut comps,
                    );
                }
            }
            self.components = comps;
        }
        if let Some(a) = m.get("outputs").filter(|n| matches(n, VT::ArrayOfTables)) {
            self.check_outputs(a);
        }
        if let Some(a) = m.get("branches").filter(|n| matches(n, VT::ArrayOfTables)) {
            self.check_branches(a, self.has_sm);
        }
        // state values refer to branches; checked after branches are known
        if let Some(sm) = sm {
            self.check_state_values(sm);
        }
    }

    /// Values of states refer to branches with mode `state_machine`.
    fn check_state_values(&mut self, sm: &Table) {
        let Some(states) = sm.get("states").and_then(Node::as_array) else {
            return;
        };
        for st in states {
            let Some(stt) = st.as_table() else { continue };
            let Some(vals) = stt.get("values").and_then(Node::as_table) else {
                continue;
            };
            let sname = self.ctx.str(stt, "name").unwrap_or_else(|| "?".to_string());
            for e in &vals.entries {
                let b = e.key.clone();
                let Some(mode) = self.branch_mode.get(&b).cloned() else {
                    let c: Vec<String> = self
                        .branch_mode
                        .iter()
                        .filter(|(_, m)| m.as_str() == "state_machine")
                        .map(|(bn, _)| bn.clone())
                        .collect();
                    let loc = self.ctx.at_pos(e.key_span.start);
                    let hint = suggestion_hint(&b, &c, "branches with mode state_machine", 12);
                    self.ctx.report(
                        "E0103",
                        loc,
                        format!("state `{sname}` sets unknown branch `{b}`"),
                        hint,
                        b.len(),
                    );
                    continue;
                };
                if mode != "state_machine" {
                    let loc = self.ctx.at_pos(e.key_span.start);
                    self.ctx.report(
                        "E0103",
                        loc,
                        format!("state `{sname}` sets branch `{b}`, which has mode `{mode}`"),
                        "only branches with mode = \"state_machine\" take their value from states",
                        b.len(),
                    );
                    continue;
                }
                let v = &e.value;
                if !matches(v, VT::Value) {
                    let loc = self.ctx.at(v);
                    let len = self.ctx.value_len(v);
                    self.ctx.report(
                        "E0006",
                        loc,
                        format!("value of `{b}` in state `{sname}` must be a number or string, found {}", v.type_name()),
                        "",
                        len,
                    );
                    continue;
                }
                let unit = self.branch_unit.get(&b).cloned().unwrap_or_default();
                self.value(
                    vals,
                    &b,
                    &unit,
                    true,
                    &format!("state `{sname}`"),
                    ExprKind::Normal,
                );
            }
        }
    }

    pub(crate) fn check_primitive(&mut self, m: &Table) {
        let Some(en) = m.get("element").filter(|n| n.is_string()) else {
            return;
        };
        let ty = en.as_str().unwrap_or_default().to_string();
        let ps = find_prim(&ty);
        let ps = match ps {
            Some(p) if !matches!(p.element, "B" | "charge") => p,
            _ => {
                let types = prim_types(false);
                let s = suggest(&ty, &types);
                let hint = if ty == "B" {
                    "a behavioral source needs kind = \"behavioral\" or a `B` element in a subcircuit".to_string()
                } else if ty == "charge" {
                    "a charge element is only allowed in [[model.elements]]".to_string()
                } else if s.is_empty() {
                    "see SPEC.md section 9.2".to_string()
                } else {
                    format!("did you mean `{s}`?")
                };
                let loc = self.ctx.at(en);
                let len = self.ctx.value_len(en);
                let msg = format!(
                    "`element` in [model] must be one of {}, found `{ty}`",
                    join_quoted(&types, 0)
                );
                self.ctx.report("E0007", loc, msg, hint, len);
                return;
            }
        };
        let where_ = format!("[model] (`{ty}`, {})", ps.what);
        self.check_nodes_array(m, "nodes", &where_, ps.nmin, ps.nmax, ps.node_names);
        self.check_prim_params(ps, m.get("params"), &where_);
        self.check_polarity(m, ps, &where_, true);
    }

    /// Polarity of a Q or M element (required there, forbidden elsewhere).
    fn check_polarity(&mut self, t: &Table, ps: &PrimSpec, where_: &str, table_level: bool) {
        if !ps.polarities.is_empty() {
            if !t.contains("polarity") {
                let loc = self.ctx.at_table(t);
                self.ctx.report1(
                    "E0005",
                    loc,
                    format!("missing required key `polarity` in {where_}"),
                    format!(
                        "add polarity = {} (one of them, in double quotes)",
                        join_quoted(ps.polarities, 0)
                    ),
                );
            } else {
                self.ctx.choice(t, "polarity", ps.polarities, where_);
            }
        } else if t.contains("polarity") {
            let loc = self.ctx.key_at(t, "polarity");
            let (prep, hint) = if table_level {
                ("in", "`polarity` is only used with element Q or M")
            } else {
                ("for", "`polarity` is only used with type Q or M")
            };
            self.ctx.report(
                "E0004",
                loc,
                format!("key `polarity` is not allowed {prep} {where_}"),
                hint,
                8,
            );
        }
    }

    /// Checks the `params` of a primitive against its spec.
    pub(crate) fn check_prim_params(&mut self, ps: &PrimSpec, params: Option<&Node>, where_: &str) {
        let names: Vec<&str> = ps.params.iter().map(|p| p.name).collect();
        let t = params.and_then(Node::as_table);
        if let Some(t) = t {
            for e in &t.entries {
                let key = e.key.as_str();
                let Some(pdef) = ps.params.iter().find(|p| p.name == key) else {
                    let mut hint = suggestion_hint(key, &names, "parameters", 12);
                    if names.is_empty() {
                        hint = format!("element `{}` takes no parameters", ps.element);
                    }
                    let loc = self.ctx.at_pos(e.key_span.start);
                    let msg = format!(
                        "unknown parameter `{key}` for element `{}` ({})",
                        ps.element, ps.what
                    );
                    self.ctx.report("E0070", loc, msg, hint, key.len());
                    continue;
                };
                if !matches(&e.value, VT::Value) {
                    self.no_value(key, &e.value, where_);
                    continue;
                }
                self.value(t, key, pdef.unit, true, where_, ExprKind::Normal);
            }
        }
        for p in ps.params {
            if p.required && !t.is_some_and(|t| t.contains(p.name)) {
                let loc = match params {
                    Some(n) => self.ctx.at(n),
                    None => Loc::new(self.ctx.file.clone(), 0, 0),
                };
                let msg = format!(
                    "element `{}` ({}) needs parameter `{}` in {where_}",
                    ps.element, ps.what, p.name
                );
                let hint = format!(
                    "add {} = <value in {}> to `params`, e.g. params = {{ {} = \"{{my_parameter}}\" }}",
                    p.name, p.unit, p.name
                );
                self.ctx.report("E0071", loc, msg, hint, 1);
            }
        }
    }

    /// Reports the value `v` of the parameter `key`, which is no number and no string.
    fn no_value(&mut self, key: &str, v: &Node, where_: &str) {
        let loc = self.ctx.at(v);
        let len = self.ctx.value_len(v);
        let msg = no_value_text(key, where_, v.type_name());
        self.ctx.report("E0006", loc, msg, "", len);
    }

    /// Checks the parameter `key` of a nested part as far as this file decides about it. Type and
    /// unit belong to the other part: `check_part_set` compares them.
    fn given_value(&mut self, t: &Table, key: &str, v: &Node, where_: &str) -> GivenValue {
        let kind = if let Some(b) = v.as_bool() {
            GivenKind::Boolean(b)
        } else if !matches(v, VT::Value) {
            self.no_value(key, v, where_);
            GivenKind::Other
        } else if let Some(text) = v.as_str().filter(|s| !s.trim().starts_with('{')) {
            GivenKind::Text(text.to_owned())
        } else {
            let val = self.value(t, key, "*", true, where_, ExprKind::Normal);
            let inner = v.as_str().map(str::trim);
            let inner = inner.and_then(|s| s.strip_prefix('{')?.strip_suffix('}'));
            match (val.ok, inner) {
                (false, _) => GivenKind::Other,
                (true, Some(e)) => GivenKind::Expression(e.to_owned()),
                (true, None) => GivenKind::Number(val.num),
            }
        };
        GivenValue {
            kind,
            loc: self.ctx.at(v),
            len: self.ctx.value_len(v),
        }
    }

    /// Registers a node name of an element: a model node is checked against
    /// the pins and internal nodes, a test node is collected.
    fn register_node(
        &mut self,
        n: &Node,
        nm: &str,
        where_: &str,
        in_test: bool,
        test_nodes: Option<&mut BTreeSet<String>>,
    ) {
        if in_test {
            if !is_pin_name(nm) {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0012",
                    loc,
                    format!("node name `{nm}` is not valid"),
                    "use letters, digits and `_`",
                    len,
                );
            } else if let Some(tn) = test_nodes {
                tn.insert(nm.to_string());
            }
        } else {
            self.node_ref(n, nm, where_);
        }
    }

    /// Checks one element of a model (in_test = false) or of a test bench
    /// (in_test = true, with `test_nodes` collecting the nodes it adds).
    pub(crate) fn check_element(
        &mut self,
        e: &Table,
        where_in: &str,
        in_test: bool,
        mut test_nodes: Option<&mut BTreeSet<String>>,
        names: &mut BTreeSet<String>,
    ) {
        self.ctx.keys(
            e,
            where_in,
            &[
                req("name", VT::String),
                opt("type", VT::String),
                opt("part", VT::String),
                req("nodes", VT::Any),
                opt("params", VT::Table),
                opt("features", VT::Table),
                opt("polarity", VT::String),
                opt("source", VT::String),
                opt("expr", VT::String),
                opt("q", VT::String),
                opt("feature", VT::String),
                opt("when_disabled", VT::String),
                opt("description", VT::String),
            ],
            &[],
        );
        let mut where_ = where_in.to_string();
        if let Some(n) = e.get("name").filter(|n| n.is_string()) {
            let name = n.as_str().unwrap_or_default().to_string();
            if !is_element_name(&name) {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E0012",
                    loc,
                    format!("element name `{name}` is not valid"),
                    "element names start with a letter, then letters, digits and `_`, e.g. `R1`",
                    len,
                );
            }
            if !names.insert(name.clone()) {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                let hint = if in_test {
                    "names of test elements and stimuli must be unique within a test"
                } else {
                    "elements, outputs and branches share one namespace"
                };
                self.ctx.report(
                    "E0013",
                    loc,
                    format!("name `{name}` is used twice"),
                    hint,
                    len,
                );
            }
            where_ = format!("element `{name}`");
        }
        let name = e
            .get("name")
            .and_then(Node::as_str)
            .unwrap_or_default()
            .to_string();
        let has_type = e.contains("type");
        let has_part = e.contains("part");
        if has_type == has_part {
            let loc = self.ctx.at_table(e);
            let what = if has_type {
                "sets both `type` and `part`"
            } else {
                "needs `type` or `part`"
            };
            self.ctx.report1(
                "E0072",
                loc,
                format!("{where_} {what}"),
                "use `type` for a primitive element (R, C, L, ...) or `part` for another library part, not both",
            );
            return;
        }
        self.feature_ref(e, "feature");
        if let Some(wd) = self
            .ctx
            .choice(e, "when_disabled", &["open", "short"], &where_)
        {
            if !e.contains("feature") {
                let loc = self.ctx.key_at(e, "when_disabled");
                self.ctx.report(
                    "E0005",
                    loc,
                    format!("{where_} sets `when_disabled` but has no `feature`"),
                    "add feature = \"...\" or remove when_disabled",
                    13,
                );
            } else if wd == "short" {
                let count = |n: &Node| match n.as_table() {
                    Some(t) => has_part.then_some(t.entries.len()),
                    None => n.as_array().map(<[Node]>::len),
                };
                let nodes = e.get("nodes").and_then(|n| Some((n, count(n)?)));
                if let Some((na, cnt)) = nodes.filter(|(_, cnt)| *cnt != 2) {
                    let loc = self.ctx.at(na);
                    let len = self.ctx.value_len(na);
                    self.ctx.report(
                        "E0042",
                        loc,
                        format!("{where_} uses when_disabled = \"short\" but has {cnt} nodes"),
                        "only two-terminal elements can be replaced by a short",
                        len,
                    );
                }
            }
        }
        let nodes = e.get("nodes");

        if has_part {
            if !in_test {
                self.nested.insert(name.clone());
            }
            let Some(pn) = e.get("part").filter(|p| p.is_string()) else {
                return;
            };
            let mut r = PartRef {
                element: name,
                target: pn.as_str().unwrap_or_default().to_string(),
                loc: self.ctx.at(pn),
                len: self.ctx.value_len(pn),
                ..PartRef::default()
            };
            for k in ["polarity", "source", "expr"] {
                if e.contains(k) {
                    let loc = self.ctx.key_at(e, k);
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `{k}` is not allowed for {where_}, which uses `part`"),
                        "parameters of a part instance go into `params`",
                        k.len(),
                    );
                }
            }
            if let Some(nodes) = nodes {
                r.nodes_loc = self.ctx.at(nodes);
                if let Some(na) = nodes.as_array() {
                    r.node_count = na.len();
                    for x in na {
                        if let Some(s) = x.as_str() {
                            let tn = test_nodes.as_deref_mut();
                            self.register_node(x, s, &where_, in_test, tn);
                        } else {
                            let loc = self.ctx.at(x);
                            let len = self.ctx.value_len(x);
                            self.ctx
                                .report("E0006", loc, "node names must be strings", "", len);
                        }
                    }
                } else if let Some(nt) = nodes.as_table() {
                    r.nodes_is_table = true;
                    for entry in &nt.entries {
                        r.node_pins.push(NamedLoc {
                            name: entry.key.clone(),
                            loc: self.ctx.at_pos(entry.key_span.start),
                            len: entry.key.len(),
                        });
                        if let Some(s) = entry.value.as_str() {
                            let tn = test_nodes.as_deref_mut();
                            self.register_node(&entry.value, s, &where_, in_test, tn);
                        } else {
                            let loc = self.ctx.at(&entry.value);
                            let len = self.ctx.value_len(&entry.value);
                            self.ctx
                                .report("E0006", loc, "node names must be strings", "", len);
                        }
                    }
                } else {
                    let loc = self.ctx.at(nodes);
                    let len = self.ctx.value_len(nodes);
                    self.ctx.report(
                        "E0006",
                        loc,
                        format!(
                            "`nodes` of {where_} must be an array or a table, found {}",
                            nodes.type_name()
                        ),
                        "e.g. nodes = [\"a\", \"k\"] or nodes = { a = \"n1\", k = \"0\" }",
                        len,
                    );
                }
            }
            if let Some(pt) = e.get("params").and_then(Node::as_table) {
                for entry in &pt.entries {
                    r.params.push(NamedLoc {
                        name: entry.key.clone(),
                        loc: self.ctx.at_pos(entry.key_span.start),
                        len: entry.key.len(),
                    });
                    r.values
                        .push(self.given_value(pt, &entry.key, &entry.value, &where_));
                }
            }
            if let Some(ft) = e.get("features").and_then(Node::as_table) {
                for entry in &ft.entries {
                    r.features.push(NamedLoc {
                        name: entry.key.clone(),
                        loc: self.ctx.at_pos(entry.key_span.start),
                        len: entry.key.len(),
                    });
                    if !entry.value.is_bool() {
                        let loc = self.ctx.at(&entry.value);
                        let len = self.ctx.value_len(&entry.value);
                        self.ctx.report(
                            "E0006",
                            loc,
                            format!("feature switch `{}` must be true or false", entry.key),
                            "",
                            len,
                        );
                    }
                }
            }
            self.info.refs.push(r);
            return;
        }

        // primitive element: `type`
        let Some(tn) = e.get("type") else { return };
        let Some(ty) = tn.as_str().map(str::to_string) else {
            return;
        };
        let Some(ps) = find_prim(&ty) else {
            let types = prim_types(true);
            let s = suggest(&ty, &types);
            let hint = if s.is_empty() {
                "to use another library part, write part = \"generic_...\" instead of type"
                    .to_string()
            } else {
                format!("did you mean `{s}`?")
            };
            let loc = self.ctx.at(tn);
            let len = self.ctx.value_len(tn);
            let msg = format!(
                "`type` of {where_} must be one of {}, found `{ty}`",
                join_quoted(&types, 0)
            );
            self.ctx.report("E0007", loc, msg, hint, len);
            return;
        };
        let where_ = format!("{where_} (`{ty}`)");
        if e.contains("features") {
            let loc = self.ctx.key_at(e, "features");
            self.ctx.report(
                "E0004",
                loc,
                format!("key `features` is not allowed for {where_}"),
                "feature switches are only used with `part` instances; use `feature` to make this element optional",
                8,
            );
        }
        if let Some(nodes) = nodes {
            if let Some(na) = nodes.as_array() {
                for x in na {
                    if let Some(s) = x.as_str() {
                        let tn = test_nodes.as_deref_mut();
                        self.register_node(x, s, &where_, in_test, tn);
                    } else {
                        let loc = self.ctx.at(x);
                        let len = self.ctx.value_len(x);
                        self.ctx.report(
                            "E0006",
                            loc,
                            "node names must be strings",
                            "write node names in quotes",
                            len,
                        );
                    }
                }
                let cnt = na.len();
                if cnt < ps.nmin || cnt > ps.nmax {
                    let expect = if ps.nmin == ps.nmax {
                        ps.nmin.to_string()
                    } else {
                        format!("{} or {}", ps.nmin, ps.nmax)
                    };
                    let loc = self.ctx.at(nodes);
                    let len = self.ctx.value_len(nodes);
                    self.ctx.report(
                        "E0042",
                        loc,
                        format!("{where_} needs {expect} nodes, found {cnt}"),
                        format!("node order: {}", ps.node_names),
                        len,
                    );
                }
            } else {
                let loc = self.ctx.at(nodes);
                let len = self.ctx.value_len(nodes);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!(
                        "`nodes` of {where_} must be an array, found {}",
                        nodes.type_name()
                    ),
                    "the table form { pin = node } is only for `part` instances",
                    len,
                );
            }
        }
        if ty != "charge" && e.contains("q") {
            let loc = self.ctx.key_at(e, "q");
            self.ctx.report(
                "E0004",
                loc,
                format!("key `q` is not allowed for {where_}"),
                "`q` is only used with type = \"charge\"",
                1,
            );
        }
        if ty == "B" {
            self.check_behavioral_element(e, &where_, in_test);
        } else if ty == "charge" {
            self.check_charge_element(e, &where_, &name, in_test);
        } else {
            for k in ["source", "expr"] {
                if e.contains(k) {
                    let loc = self.ctx.key_at(e, k);
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `{k}` is not allowed for {where_}"),
                        "`source` and `expr` are only used with type = \"B\"",
                        k.len(),
                    );
                }
            }
            if in_test {
                self.check_test_primitive_params(e, ps, &where_);
            } else {
                self.check_prim_params(ps, e.get("params"), &where_);
            }
        }
        self.check_polarity(e, ps, &where_, false);
    }

    /// A charge element (LoHuWiKa#216): `q` is required, `params`, `source` and `expr` are not
    /// allowed.
    fn check_charge_element(&mut self, e: &Table, where_: &str, name: &str, in_test: bool) {
        for k in ["params", "source", "expr"] {
            if e.contains(k) {
                let loc = self.ctx.key_at(e, k);
                self.ctx.report(
                    "E0004",
                    loc,
                    format!("key `{k}` is not allowed for {where_}"),
                    "a charge element is defined by q = \"...\"",
                    k.len(),
                );
            }
        }
        if !e.contains("q") {
            let loc = self.ctx.at_table(e);
            self.ctx.report1(
                "E0501",
                loc,
                format!("charge element {name}: missing q"),
                "add q = \"<charge in C as an expression of V() and parameters>\"",
            );
        } else if !in_test {
            self.expression(e, "q", where_, ExprKind::Normal);
        }
    }

    /// A behavioral source `B`: `source` and `expr` are required.
    fn check_behavioral_element(&mut self, e: &Table, where_: &str, in_test: bool) {
        if e.contains("params") {
            let loc = self.ctx.key_at(e, "params");
            self.ctx.report(
                "E0004",
                loc,
                format!("key `params` is not allowed for {where_}"),
                "a B element is defined by `source` and `expr`",
                6,
            );
        }
        for k in ["source", "expr"] {
            if !e.contains(k) {
                let loc = self.ctx.at_table(e);
                self.ctx.report1(
                    "E0005",
                    loc,
                    format!("missing required key `{k}` in {where_}"),
                    "B elements need source = \"voltage\" or \"current\" and expr = \"...\"",
                );
            }
        }
        self.ctx
            .choice(e, "source", &["voltage", "current"], where_);
        if !in_test {
            self.expression(e, "expr", where_, ExprKind::Branch);
        }
    }

    /// Test bench elements: parameter values must be fixed numbers.
    fn check_test_primitive_params(&mut self, e: &Table, ps: &PrimSpec, where_: &str) {
        let pnames: Vec<&str> = ps.params.iter().map(|p| p.name).collect();
        if let Some(pt) = e.get("params").and_then(Node::as_table) {
            for entry in &pt.entries {
                let key = entry.key.as_str();
                let Some(pdef) = ps.params.iter().find(|p| p.name == key) else {
                    let loc = self.ctx.at_pos(entry.key_span.start);
                    let hint = suggestion_hint(key, &pnames, "parameters", 12);
                    let msg = format!("unknown parameter `{key}` for element `{}`", ps.element);
                    self.ctx.report("E0070", loc, msg, hint, key.len());
                    continue;
                };
                if matches(&entry.value, VT::Value) {
                    self.value(pt, key, pdef.unit, false, where_, ExprKind::Normal);
                } else {
                    // No expression here, unlike in a model.
                    let found = entry.value.type_name();
                    let msg =
                        format!("`{key}` in {where_} must be a number or quantity, found {found}");
                    let loc = self.ctx.at(&entry.value);
                    let len = self.ctx.value_len(&entry.value);
                    self.ctx.report("E0006", loc, msg, "", len);
                }
            }
        }
        for p in ps.params {
            let has = e
                .get("params")
                .and_then(Node::as_table)
                .is_some_and(|t| t.contains(p.name));
            if p.required && !has {
                let loc = self.ctx.at_table(e);
                let msg = format!(
                    "element `{}` needs parameter `{}` in {where_}",
                    ps.element, p.name
                );
                self.ctx.report1(
                    "E0071",
                    loc,
                    msg,
                    format!("add params = {{ {} = ... }}", p.name),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests;
