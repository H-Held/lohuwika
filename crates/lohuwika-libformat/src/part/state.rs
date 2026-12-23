// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[model.state_machine]` (SPEC section 11): variables, inputs, states,
//! transitions and reachability.

use std::collections::{BTreeMap, BTreeSet};

use crate::ctx::{matches, opt, req, KeySpec, VT};
use crate::diag::Loc;
use crate::toml::{Node, Table};
use crate::util::{fmt_g, is_c_space, suggestion_hint};

use super::checker::{ExprKind, PartChecker};

/// True if `s` matches `^\s*(rising|falling)\s*\(\s*ident\s*\)\s*$`.
pub(crate) fn is_edge_trigger(s: &str) -> bool {
    let t = s.trim_matches(is_c_space);
    let rest = if let Some(r) = t.strip_prefix("rising") {
        r
    } else if let Some(r) = t.strip_prefix("falling") {
        r
    } else {
        return false;
    };
    let Some(rest) = rest.trim_start_matches(is_c_space).strip_prefix('(') else {
        return false;
    };
    let rest = rest.trim_start_matches(is_c_space);
    let ident_len = rest
        .char_indices()
        .take_while(|(i, c)| {
            if *i == 0 {
                c.is_ascii_alphabetic() || *c == '_'
            } else {
                c.is_ascii_alphanumeric() || *c == '_'
            }
        })
        .count();
    if ident_len == 0 {
        return false;
    }
    let rest = rest[ident_len..].trim_start_matches(is_c_space);
    let Some(rest) = rest.strip_prefix(')') else {
        return false;
    };
    rest.trim_matches(is_c_space).is_empty()
}

impl PartChecker<'_> {
    pub(crate) fn check_state_machine(&mut self, sm: &Table) {
        self.ctx.keys(
            sm,
            "[model.state_machine]",
            &[
                req("initial", VT::String),
                opt("variables", VT::ArrayOfTables),
                opt("inputs", VT::ArrayOfTables),
                req("states", VT::ArrayOfTables),
                opt("transitions", VT::ArrayOfTables),
                opt("description", VT::String),
            ],
            &[],
        );
        self.check_sm_variables(sm);
        self.check_sm_inputs(sm);
        let (state_list, state_len, final_states, mut bad_state_ref) = self.check_sm_states(sm);
        let initial = self.check_sm_initial(sm, &mut bad_state_ref);
        let (edges, from_any_targets) = self.check_sm_transitions(sm, &mut bad_state_ref);

        // reachability (skipped after unknown state names, which would cascade)
        if !initial.is_empty() && !bad_state_ref {
            let mut seen: BTreeSet<String> = BTreeSet::new();
            seen.insert(initial.clone());
            let mut todo: Vec<String> = vec![initial.clone()];
            for t in &from_any_targets {
                if seen.insert(t.clone()) {
                    todo.push(t.clone());
                }
            }
            while let Some(s) = todo.pop() {
                if let Some(next) = edges.get(&s) {
                    for t in next {
                        if seen.insert(t.clone()) {
                            todo.push(t.clone());
                        }
                    }
                }
            }
            for (s, loc) in &state_list {
                if !seen.contains(s) {
                    let len = state_len.get(s).copied().unwrap_or(1);
                    self.ctx.report(
                        "E0101",
                        loc.clone(),
                        format!("state `{s}` cannot be reached from the initial state `{initial}`"),
                        "add a transition into it, or remove the state",
                        len,
                    );
                }
            }
            for (s, loc) in &state_list {
                let no_out = edges.get(s).map_or(true, BTreeSet::is_empty);
                if seen.contains(s)
                    && no_out
                    && from_any_targets.is_empty()
                    && !final_states.contains(s)
                {
                    let len = state_len.get(s).copied().unwrap_or(1);
                    self.ctx.report(
                        "W0102",
                        loc.clone(),
                        format!("state `{s}` has no outgoing transition"),
                        "add a transition out of it, or mark it with final = true if the machine is meant to stop there",
                        len,
                    );
                }
            }
        }
    }

    fn check_sm_variables(&mut self, sm: &Table) {
        let Some(a) = sm
            .get("variables")
            .filter(|n| matches(n, VT::ArrayOfTables))
        else {
            return;
        };
        for (i, n) in a.as_array().unwrap_or_default().iter().enumerate() {
            let Some(v) = n.as_table() else { continue };
            let where_ = format!("[[model.state_machine.variables]] entry {}", i + 1);
            self.ctx.keys(
                v,
                &where_,
                &[
                    req("name", VT::String),
                    req("init", VT::Number),
                    opt("description", VT::String),
                ],
                &[],
            );
            self.finite(v, "init", &where_);
            if let Some(name) = self.check_lower_name(v, &where_, true) {
                self.define_value_name(&name, "variable", v);
            }
        }
    }

    fn check_sm_inputs(&mut self, sm: &Table) {
        let Some(a) = sm.get("inputs").filter(|n| matches(n, VT::ArrayOfTables)) else {
            return;
        };
        for (i, n) in a.as_array().unwrap_or_default().iter().enumerate() {
            let Some(input) = n.as_table() else { continue };
            let mut where_ = format!("[[model.state_machine.inputs]] entry {}", i + 1);
            let spec: [KeySpec; 5] = [
                req("name", VT::String),
                req("expr", VT::String),
                req("high", VT::Value),
                req("low", VT::Value),
                opt("description", VT::String),
            ];
            self.ctx.keys(input, &where_, &spec, &[]);
            if let Some(name) = self.check_lower_name(input, &where_, true) {
                where_ = format!("input `{name}`");
                if self.define_value_name(&name, "input", input) {
                    self.inputs.insert(name);
                }
            }
            self.expression(input, "expr", &where_, ExprKind::Normal);
            let hi = self.value(input, "high", "*", true, &where_, ExprKind::Normal);
            let lo = self.value(input, "low", "*", true, &where_, ExprKind::Normal);
            if hi.ok && lo.ok && !hi.is_expr && !lo.is_expr && lo.num > hi.num {
                if let Some(ln) = input.get("low") {
                    let loc = self.ctx.at(ln);
                    let len = self.ctx.value_len(ln);
                    let msg = format!(
                        "`low` threshold ({}) of {where_} is above `high` ({})",
                        fmt_g(lo.num),
                        fmt_g(hi.num)
                    );
                    self.ctx.report(
                        "E0034",
                        loc,
                        msg,
                        "the falling threshold must not be above the rising threshold",
                        len,
                    );
                }
            }
        }
    }

    /// Registers the states; returns (name and location, name lengths, final
    /// states, whether a reference to a bad state is possible).
    #[allow(clippy::type_complexity)]
    fn check_sm_states(
        &mut self,
        sm: &Table,
    ) -> (
        Vec<(String, Loc)>,
        BTreeMap<String, usize>,
        BTreeSet<String>,
        bool,
    ) {
        let mut state_list: Vec<(String, Loc)> = Vec::new();
        let mut state_len: BTreeMap<String, usize> = BTreeMap::new();
        let mut final_states: BTreeSet<String> = BTreeSet::new();
        if let Some(a) = sm.get("states").filter(|n| matches(n, VT::ArrayOfTables)) {
            for (i, n) in a.as_array().unwrap_or_default().iter().enumerate() {
                let Some(st) = n.as_table() else { continue };
                let where_ = format!("[[model.state_machine.states]] entry {}", i + 1);
                self.ctx.keys(
                    st,
                    &where_,
                    &[
                        req("name", VT::String),
                        opt("values", VT::Table),
                        opt("on_enter", VT::ArrayOfStrings),
                        opt("on_exit", VT::ArrayOfStrings),
                        opt("final", VT::Bool),
                        opt("description", VT::String),
                    ],
                    &[],
                );
                let Some(name) = self.check_lower_name(st, &where_, false) else {
                    continue;
                };
                let where_ = format!("state `{name}`");
                let Some(name_node) = st.get("name") else {
                    continue;
                };
                if !self.states.insert(name.clone()) {
                    let loc = self.ctx.at(name_node);
                    let len = self.ctx.value_len(name_node);
                    self.ctx.report(
                        "E0013",
                        loc,
                        format!("state `{name}` is defined twice"),
                        "state names must be unique",
                        len,
                    );
                    continue;
                }
                let len = self.ctx.value_len(name_node);
                state_list.push((name.clone(), self.ctx.at(name_node)));
                state_len.insert(name.clone(), len);
                if self.ctx.boolean(st, "final").unwrap_or(false) {
                    final_states.insert(name.clone());
                }
                for k in ["on_enter", "on_exit"] {
                    if let Some(acts) = st.get(k).and_then(Node::as_array) {
                        for act in acts {
                            if let Some(s) = act.as_str() {
                                self.add_expr(
                                    act,
                                    s,
                                    0,
                                    ExprKind::Action,
                                    format!("`{k}` of {where_}"),
                                );
                            }
                        }
                    }
                }
            }
        }
        let bad = false;
        (state_list, state_len, final_states, bad)
    }

    /// Checks a state name; `allow_any` accepts `*`. Sets `bad` on failure.
    fn check_state_name(
        &mut self,
        n: &Node,
        s: &str,
        allow_any: bool,
        where_: &str,
        bad: &mut bool,
    ) -> bool {
        if allow_any && s == "*" {
            return true;
        }
        if self.states.contains(s) {
            return true;
        }
        *bad = true;
        let c: Vec<String> = self.states.iter().cloned().collect();
        let loc = self.ctx.at(n);
        let len = self.ctx.value_len(n);
        let hint = suggestion_hint(s, &c, "states", 12);
        self.ctx.report(
            "E0100",
            loc,
            format!("unknown state `{s}` in {where_}"),
            hint,
            len,
        );
        false
    }

    fn check_sm_initial(&mut self, sm: &Table, bad: &mut bool) -> String {
        let mut initial = String::new();
        if let Some(n) = sm.get("initial").filter(|n| n.is_string()) {
            initial = n.as_str().unwrap_or_default().to_string();
            if !self.check_state_name(n, &initial, false, "`initial`", bad) {
                initial.clear();
            }
        }
        initial
    }

    /// Checks the transitions; returns the edges and the targets of `*`.
    #[allow(clippy::type_complexity)]
    fn check_sm_transitions(
        &mut self,
        sm: &Table,
        bad: &mut bool,
    ) -> (BTreeMap<String, BTreeSet<String>>, BTreeSet<String>) {
        let mut edges: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut from_any: BTreeSet<String> = BTreeSet::new();
        let Some(a) = sm
            .get("transitions")
            .filter(|n| matches(n, VT::ArrayOfTables))
        else {
            return (edges, from_any);
        };
        for (i, n) in a.as_array().unwrap_or_default().iter().enumerate() {
            let Some(tr) = n.as_table() else { continue };
            let where_ = format!("[[model.state_machine.transitions]] entry {}", i + 1);
            self.ctx.keys(
                tr,
                &where_,
                &[
                    req("from", VT::String),
                    req("to", VT::String),
                    opt("on", VT::String),
                    opt("after", VT::Value),
                    opt("when", VT::String),
                    opt("guard", VT::String),
                    opt("actions", VT::ArrayOfStrings),
                    opt("priority", VT::Int),
                    opt("description", VT::String),
                ],
                &[],
            );
            let mut from = String::new();
            let mut to = String::new();
            let mut ok_from = false;
            let mut ok_to = false;
            if let Some(n) = tr.get("from").filter(|n| n.is_string()) {
                from = n.as_str().unwrap_or_default().to_string();
                ok_from =
                    self.check_state_name(n, &from, true, &format!("`from` of {where_}"), bad);
            }
            if let Some(n) = tr.get("to").filter(|n| n.is_string()) {
                to = n.as_str().unwrap_or_default().to_string();
                ok_to = self.check_state_name(n, &to, false, &format!("`to` of {where_}"), bad);
            }
            if ok_from && ok_to {
                if from == "*" {
                    from_any.insert(to.clone());
                } else {
                    edges.entry(from.clone()).or_default().insert(to.clone());
                }
            }
            if !tr.contains("on") && !tr.contains("after") && !tr.contains("when") {
                let loc = self.ctx.at_table(tr);
                self.ctx.report1(
                    "E0072",
                    loc,
                    format!("{where_} has no trigger"),
                    "add `on = \"rising(input)\"`, `after = \"10 us\"` or `when = \"condition\"`",
                );
            }
            if let Some(on) = tr.get("on").filter(|n| n.is_string()) {
                let s = on.as_str().unwrap_or_default().to_string();
                if !is_edge_trigger(&s) {
                    let loc = self.ctx.at(on);
                    let len = self.ctx.value_len(on);
                    self.ctx.report(
                        "E0080",
                        loc,
                        format!("`on` of {where_} must be `rising(input)` or `falling(input)`, found `{s}`"),
                        "use `when` for conditions and `after` for timeouts",
                        len,
                    );
                } else {
                    self.expression(tr, "on", &where_, ExprKind::Edge);
                }
            }
            let after = self.value(tr, "after", "s", true, &where_, ExprKind::Normal);
            if after.ok && !after.is_expr && after.num < 0.0 {
                if let Some(an) = tr.get("after") {
                    let loc = self.ctx.at(an);
                    let len = self.ctx.value_len(an);
                    self.ctx.report(
                        "E0033",
                        loc,
                        format!("`after` of {where_} is negative"),
                        "a timeout is a time >= 0",
                        len,
                    );
                }
            }
            self.expression(tr, "when", &where_, ExprKind::Normal);
            self.expression(tr, "guard", &where_, ExprKind::Normal);
            if let Some(acts) = tr.get("actions").and_then(Node::as_array) {
                for act in acts {
                    if let Some(s) = act.as_str() {
                        self.add_expr(
                            act,
                            s,
                            0,
                            ExprKind::Action,
                            format!("`actions` of {where_}"),
                        );
                    }
                }
            }
        }
        (edges, from_any)
    }
}
