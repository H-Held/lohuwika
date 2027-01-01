// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Cross-file checks on a set of parts that are used together: duplicate
//! ids, references to other parts, pins and parameters of references, and
//! recursion.

use std::collections::{BTreeMap, BTreeSet};

use crate::diag::{Diagnostics, Loc};
use crate::units::{parse_quantity, QuantityError};
use crate::util::{fmt_g, is_choice, join_quoted, suggest, suggestion_hint};

use super::checker::quantity;
use super::info::{GivenKind, GivenValue, ParamInfo, PartInfo};
use super::model::no_value_text;
use super::params::outside_text;

/// Recursion check of the part references, in report order.
fn dfs(
    p: &PartInfo,
    by_id: &BTreeMap<String, &PartInfo>,
    state: &mut BTreeMap<String, u8>,
    stack: &mut Vec<String>,
    out: &mut Vec<(Loc, String, String, usize)>,
) {
    state.insert(p.id.clone(), 1);
    stack.push(p.id.clone());
    for r in &p.refs {
        let Some(t) = by_id.get(&r.target) else {
            continue;
        };
        let st = state.get(&r.target).copied().unwrap_or(0);
        if st == 1 {
            let start = stack
                .iter()
                .position(|s| *s == r.target)
                .unwrap_or(stack.len());
            let mut chain = String::new();
            for s in &stack[start..] {
                chain += &format!("`{s}` -> ");
            }
            chain += &format!("`{}`", r.target);
            out.push((
                r.loc.clone(),
                format!("part `{}` contains itself: {chain}", r.target),
                "a part cannot use itself, directly or through other parts".to_string(),
                r.len,
            ));
        } else if st == 0 {
            dfs(t, by_id, state, stack, out);
        }
    }
    stack.pop();
    state.insert(p.id.clone(), 2);
}

/// Checks the value of the parameter `name` of a nested part against its declaration `param`.
fn check_value(
    element: &str,
    name: &str,
    value: &GivenValue,
    param: &ParamInfo,
    diags: &mut Diagnostics,
) {
    let where_ = format!("element `{element}`");
    let (loc, len) = (value.loc.clone(), value.len);
    let number = match (param.ty.as_str(), &value.kind) {
        ("enum", kind) => return check_word(name, kind, param, &where_, diags, loc, len),
        ("real" | "integer", GivenKind::Boolean(_)) => {
            let msg = no_value_text(name, &where_, "a boolean");
            return diags.report("E0006", loc, msg, "", len);
        }
        ("real" | "integer" | "boolean", GivenKind::Text(text)) => {
            let unit = match param.unit.as_str() {
                "" => "*",
                unit => unit,
            };
            match quantity(text, name, unit, true, &where_) {
                Ok(v) => v,
                Err(problem) => return problem.report(diags, loc, len),
            }
        }
        ("real" | "integer", GivenKind::Number(v)) => *v,
        // A string parameter takes everything. An expression is a number that only the run knows.
        _ => return,
    };
    if param.min.is_some_and(|m| number < m) || param.max.is_some_and(|m| number > m) {
        let msg = outside_text(name, number, &where_, (param.min, param.max));
        diags.report("E0033", loc, msg, "change the value", len);
    }
}

/// E0007 when the value of an `enum` parameter is none of its words, as the engine compares them.
fn check_word(
    name: &str,
    kind: &GivenKind,
    param: &ParamInfo,
    where_: &str,
    diags: &mut Diagnostics,
    loc: Loc,
    len: usize,
) {
    let (text, found) = match kind {
        GivenKind::Other => return,
        GivenKind::Boolean(b) => (b.to_string(), b.to_string()),
        GivenKind::Number(v) => (fmt_g(*v), fmt_g(*v)),
        GivenKind::Text(t) => (t.clone(), t.clone()),
        GivenKind::Expression(e) => (e.clone(), format!("{{{e}}}")),
    };
    // `"2.0"` is the word `2` too, when there is no word `2.0`.
    let q = parse_quantity(&text);
    let same_number = matches!(kind, GivenKind::Text(_))
        && q.kind() == QuantityError::None
        && is_choice(&param.choices, &fmt_g(q.q.value));
    if param.choices.is_empty() || is_choice(&param.choices, &text) || same_number {
        return;
    }
    let choices: Vec<&str> = param.choices.iter().map(String::as_str).collect();
    let near = suggest(&text, &choices);
    let hint = if near.is_empty() {
        format!("allowed values: {}", join_quoted(&choices, 0))
    } else {
        format!("did you mean `{near}`?")
    };
    let list = join_quoted(&choices, 0);
    let msg = format!("`{name}` in {where_} must be one of {list}, found `{found}`");
    diags.report("E0007", loc, msg, hint, len);
}

/// Checks the parts `parts` used together. `check_duplicates` enables E0011;
/// `check_refs` enables the reference checks.
pub fn check_part_set(
    parts: &[&PartInfo],
    diags: &mut Diagnostics,
    check_duplicates: bool,
    check_refs: bool,
) {
    let mut by_id: BTreeMap<String, &PartInfo> = BTreeMap::new();
    for p in parts {
        if !p.loaded || p.id.is_empty() {
            continue;
        }
        if let Some(existing) = by_id.get(&p.id) {
            if check_duplicates {
                let msg = format!(
                    "part id `{}` is already defined in `{}`",
                    p.id, existing.display
                );
                diags.report(
                    "E0011",
                    p.id_loc.clone(),
                    msg,
                    "part ids must be unique in a library; rename one of the parts",
                    p.id_len,
                );
            }
            continue;
        }
        by_id.insert(p.id.clone(), p);
    }
    if !check_refs {
        return;
    }
    let ids: Vec<String> = by_id.keys().cloned().collect();

    for p in parts {
        for r in &p.refs {
            let Some(t) = by_id.get(&r.target) else {
                let mut hint = suggestion_hint(&r.target, &ids, "parts", 8);
                hint += "; when checking a single file, check the library directory instead so that other parts are loaded";
                let msg = format!(
                    "unknown part `{}` used by element `{}`",
                    r.target, r.element
                );
                diags.report("E0073", r.loc.clone(), msg, hint, r.len);
                continue;
            };
            let pnames: Vec<String> = t.params.keys().cloned().collect();
            for (k, prm) in r.params.iter().enumerate() {
                match t.params.get(&prm.name) {
                    None => {
                        let hint = suggestion_hint(&prm.name, &pnames, "parameters", 12);
                        let msg = format!("part `{}` has no parameter `{}`", t.id, prm.name);
                        diags.report("E0075", prm.loc.clone(), msg, hint, prm.len);
                    }
                    Some(pi) if !pi.adjustable => {
                        let msg = format!(
                            "parameter `{}` of part `{}` is not adjustable",
                            prm.name, t.id
                        );
                        diags.report(
                            "E0050",
                            prm.loc.clone(),
                            msg,
                            "remove it from `params`; the part fixes this value",
                            prm.len,
                        );
                    }
                    Some(pi) => {
                        if let Some(value) = r.values.get(k) {
                            check_value(&r.element, &prm.name, value, pi, diags);
                        }
                    }
                }
            }
            for f in &r.features {
                if !t.features.contains(&f.name) {
                    let msg = format!("part `{}` has no feature `{}`", t.id, f.name);
                    let hint = suggestion_hint(&f.name, &t.features, "features", 12);
                    diags.report("E0060", f.loc.clone(), msg, hint, f.len);
                }
            }
            if r.nodes_is_table {
                let given: BTreeSet<&str> = r.node_pins.iter().map(|np| np.name.as_str()).collect();
                for np in &r.node_pins {
                    if !t.pins.contains(&np.name) {
                        let msg = format!("part `{}` has no pin `{}`", t.id, np.name);
                        let hint = suggestion_hint(&np.name, &t.pins, "pins", 12);
                        diags.report("E0040", np.loc.clone(), msg, hint, np.len);
                    }
                }
                for pin in &t.pins {
                    if !given.contains(pin.as_str()) {
                        let msg = format!(
                            "pin `{pin}` of part `{}` is not connected by element `{}`",
                            t.id, r.element
                        );
                        diags.report(
                            "E0042",
                            r.nodes_loc.clone(),
                            msg,
                            "connect every pin; use \"0\" for ground",
                            1,
                        );
                    }
                }
            } else if r.node_count != t.pins.len() && !t.pins.is_empty() {
                let msg = format!(
                    "element `{}` connects {} nodes, part `{}` has {} pins",
                    r.element,
                    r.node_count,
                    t.id,
                    t.pins.len()
                );
                let hint = format!("pin order of `{}`: {}", t.id, join_quoted(&t.pins, 0));
                diags.report("E0042", r.nodes_loc.clone(), msg, hint, 1);
            }
        }
    }

    // recursion
    let mut state: BTreeMap<String, u8> = BTreeMap::new();
    for (id, p) in &by_id {
        let mut stack = Vec::new();
        let mut out = Vec::new();
        if state.get(id).copied().unwrap_or(0) == 0 {
            dfs(p, &by_id, &mut state, &mut stack, &mut out);
        }
        for (loc, msg, hint, len) in out {
            diags.report("E0074", loc, msg, hint, len);
        }
    }
}

#[cfg(test)]
mod tests;
