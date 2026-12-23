// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Cross-file checks on a set of parts that are used together: duplicate
//! ids, references to other parts, pins and parameters of references, and
//! recursion.

use std::collections::{BTreeMap, BTreeSet};

use crate::diag::{Diagnostics, Loc};
use crate::util::{join_quoted, suggestion_hint};

use super::checker::wrong_unit;
use super::info::{GivenKind, GivenValue, ParamInfo, PartInfo};
use super::model::no_value_text;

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

/// Type and unit of the value of the parameter `name` of a nested part (E0006, E0031). Only for
/// numbers: a boolean, string or enum parameter has no unit.
fn check_value(
    element: &str,
    name: &str,
    value: &GivenValue,
    param: &ParamInfo,
    diags: &mut Diagnostics,
) {
    if param.ty != "real" && param.ty != "integer" {
        return;
    }
    let where_ = format!("element `{element}`");
    let (code, (msg, hint)) = match &value.kind {
        GivenKind::Boolean => {
            let msg = no_value_text(name, &where_, "a boolean");
            ("E0006", (msg, String::new()))
        }
        GivenKind::Quantity { text, unit }
            if !unit.is_empty()
                && !matches!(param.unit.as_str(), "" | "*")
                && *unit != param.unit =>
        {
            ("E0031", wrong_unit(text, unit, name, &where_, &param.unit))
        }
        _ => return,
    };
    diags.report(code, value.loc.clone(), msg, hint, value.len);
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
