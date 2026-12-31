// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Resolution of the recorded expressions against the names of a model or
//! of a test expectation (SPEC section 15).

use std::collections::BTreeSet;

use crate::expr::{
    builtin_functions, find_function, parse_assignment, parse_expression, UseKind, BUILTIN_NAMES,
};
use crate::util::suggestion_hint;

use super::checker::{ExprKind, PartChecker, PendingExpr};

/// Names an expression may use.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scope {
    /// Name -> kind ("parameter", "signal", "variable", ...).
    pub(crate) values: std::collections::BTreeMap<String, String>,
    pub(crate) curves: BTreeSet<String>,
    pub(crate) nodes: BTreeSet<String>,
    pub(crate) currents: BTreeSet<String>,
    /// Elements that are other parts.
    pub(crate) nested: BTreeSet<String>,
    pub(crate) states: BTreeSet<String>,
    pub(crate) inputs: BTreeSet<String>,
    pub(crate) has_sm: bool,
}

impl PartChecker<'_> {
    /// Resolves one expression against a scope and reports unknown names.
    pub(crate) fn resolve(&mut self, p: &PendingExpr, s: &Scope) {
        let (r, target, target_pos) = if p.kind == ExprKind::Action {
            parse_assignment(&p.text)
        } else {
            (parse_expression(&p.text), String::new(), 0)
        };
        let at = |pos: usize| {
            let mut l = p.loc.clone();
            l.col += pos;
            l
        };
        if !r.ok {
            self.ctx.report(
                "E0080",
                at(r.err_pos),
                format!("syntax error in {}: {}", p.what, r.error),
                "expression syntax: SPEC.md section 15",
                1,
            );
            return;
        }
        for pos in &r.mega_warnings {
            self.ctx.report(
                "W0083",
                at(*pos),
                format!(
                    "suffix `M` in {} means milli (1e-3) in SPICE expressions",
                    p.what
                ),
                "write `meg` or `e6` for mega, or `m` for milli",
                1,
            );
        }
        if p.kind == ExprKind::Action {
            let is_var = s.values.get(&target).is_some_and(|k| k == "variable");
            if !is_var {
                let vars: Vec<String> = s
                    .values
                    .iter()
                    .filter(|(_, k)| k.as_str() == "variable")
                    .map(|(n, _)| n.clone())
                    .collect();
                let hint = if vars.is_empty() {
                    "declare it with [[model.state_machine.variables]]".to_string()
                } else {
                    suggestion_hint(&target, &vars, "variables", 12)
                };
                let msg = format!("`{target}` in {} is not a state machine variable", p.what);
                self.ctx
                    .report("E0081", at(target_pos), msg, hint, target.len());
            }
        }
        let mut value_names: Vec<String> = s.values.keys().cloned().collect();
        for b in BUILTIN_NAMES {
            if *b != "time_in_state" || s.has_sm {
                value_names.push((*b).to_string());
            }
        }
        for u in &r.uses {
            let len = u.name.len();
            match u.kind {
                UseKind::Name => {
                    if value_names.contains(&u.name) {
                        continue;
                    }
                    if u.name == "time_in_state" {
                        let msg = format!("`time_in_state` in {} needs a state machine", p.what);
                        self.ctx.report(
                            "E0081",
                            at(u.pos),
                            msg,
                            "time_in_state is only defined in parts with [model.state_machine]",
                            len,
                        );
                        continue;
                    }
                    let mut hint = suggestion_hint(&u.name, &value_names, "names", 10);
                    if s.curves.contains(&u.name) {
                        hint = format!("`{}` is a curve; call it as `{}(x)`", u.name, u.name);
                    }
                    self.ctx.report(
                        "E0081",
                        at(u.pos),
                        format!("unknown name `{}` in {}", u.name, p.what),
                        hint,
                        len,
                    );
                }
                UseKind::Call => {
                    if s.curves.contains(&u.name) {
                        if u.argc != 1 {
                            self.ctx.report(
                                "E0082",
                                at(u.pos),
                                format!("curve `{}` takes 1 argument, found {}", u.name, u.argc),
                                format!("call it as `{}(x)`", u.name),
                                len,
                            );
                        }
                        continue;
                    }
                    let Some(f) = find_function(&u.name) else {
                        let mut fn_names: Vec<String> = builtin_functions()
                            .iter()
                            .map(|f| f.name.to_string())
                            .collect();
                        fn_names.extend(s.curves.iter().cloned());
                        let mut hint = suggestion_hint(&u.name, &fn_names, "functions", 10);
                        if let Some(k) = s.values.get(&u.name) {
                            hint = format!("`{}` is a {k}, not a function", u.name);
                        }
                        self.ctx.report(
                            "E0082",
                            at(u.pos),
                            format!("unknown function `{}` in {}", u.name, p.what),
                            hint,
                            len,
                        );
                        continue;
                    };
                    let bad_count = u.argc < f.min_args || f.max_args.is_some_and(|m| u.argc > m);
                    if bad_count {
                        let expect = match f.max_args {
                            None => format!("at least {}", f.min_args),
                            Some(m) if m == f.min_args => f.min_args.to_string(),
                            Some(m) => format!("{} or {m}", f.min_args),
                        };
                        let msg = format!(
                            "function `{}` takes {expect} argument(s), found {}",
                            u.name, u.argc
                        );
                        self.ctx.report(
                            "E0082",
                            at(u.pos),
                            msg,
                            "SPEC.md section 15.3 lists all functions",
                            len,
                        );
                        continue;
                    }
                    let fname = f.name;
                    if (fname == "rising" || fname == "falling") && p.kind != ExprKind::Edge {
                        self.ctx.report(
                            "E0082",
                            at(u.pos),
                            format!("`{fname}()` can only be used in `on` of a transition"),
                            "use the input name for its logic level, e.g. `din == 1`",
                            len,
                        );
                    }
                    if fname == "ddt" && p.kind != ExprKind::Branch {
                        self.ctx.report(
                            "E0082",
                            at(u.pos),
                            format!("`ddt()` in {} is not allowed", p.what),
                            "ddt() is only allowed in `expr` of a B element or an output",
                            len,
                        );
                    }
                    if fname == "in_state" && !s.has_sm {
                        self.ctx.report(
                            "E0082",
                            at(u.pos),
                            format!("`in_state()` in {} needs a state machine", p.what),
                            "add [model.state_machine]",
                            len,
                        );
                    }
                }
                UseKind::Node => {
                    if s.nodes.contains(&u.name) {
                        self.nodes_used.insert(u.name.clone());
                        continue;
                    }
                    let c: Vec<String> = s.nodes.iter().cloned().collect();
                    let hint = suggestion_hint(&u.name, &c, "nodes", 12);
                    let msg = format!("unknown node `{}` in V() in {}", u.name, p.what);
                    self.ctx.report("E0040", at(u.pos), msg, hint, len);
                }
                UseKind::Current => {
                    if s.currents.contains(&u.name) {
                        self.nodes_used.insert(u.name.clone());
                        continue;
                    }
                    let c: Vec<String> = s.currents.iter().cloned().collect();
                    let hint = if s.nested.contains(&u.name) {
                        format!(
                            "`{}` is another library part; put a `V` element of 0 V in series and use its current",
                            u.name
                        )
                    } else {
                        suggestion_hint(&u.name, &c, "pins and elements", 12)
                    };
                    let msg = format!("unknown pin or element `{}` in I() in {}", u.name, p.what);
                    self.ctx.report("E0040", at(u.pos), msg, hint, len);
                }
                UseKind::EdgeArg => {
                    if s.inputs.contains(&u.name) {
                        continue;
                    }
                    let c: Vec<String> = s.inputs.iter().cloned().collect();
                    let hint = if c.is_empty() {
                        "declare it with [[model.state_machine.inputs]]".to_string()
                    } else {
                        suggestion_hint(&u.name, &c, "inputs", 12)
                    };
                    let msg = format!("`{}` in {} is not a state machine input", u.name, p.what);
                    self.ctx.report("E0081", at(u.pos), msg, hint, len);
                }
                UseKind::StateArg => {
                    if !s.has_sm || s.states.contains(&u.name) {
                        continue;
                    }
                    let c: Vec<String> = s.states.iter().cloned().collect();
                    let hint = suggestion_hint(&u.name, &c, "states", 12);
                    self.ctx.report(
                        "E0100",
                        at(u.pos),
                        format!("unknown state `{}` in {}", u.name, p.what),
                        hint,
                        len,
                    );
                }
            }
        }
    }

    /// Resolves all expressions of the model collected so far.
    pub(crate) fn resolve_all_model(&mut self) {
        let mut s = Scope {
            values: self.value_names.clone(),
            ..Scope::default()
        };
        for c in &self.curves {
            s.values.remove(c);
        }
        s.curves = self.curves.clone();
        s.nodes = self.pin_set.clone();
        s.nodes.extend(self.internal_nodes.iter().cloned());
        s.nodes.insert("0".to_string());
        s.currents = &self.components - &self.nested;
        s.currents.extend(self.pin_set.iter().cloned());
        s.nested = self.nested.clone();
        s.states = self.states.clone();
        s.inputs = self.inputs.clone();
        s.has_sm = self.has_sm;
        let exprs = std::mem::take(&mut self.model_exprs);
        for p in &exprs {
            self.resolve(p, &s);
        }
    }
}

#[cfg(test)]
mod tests;
