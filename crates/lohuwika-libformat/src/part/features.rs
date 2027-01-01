// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[features]]` (SPEC section 8): unique names, `requires` references and
//! cycles.

use std::collections::{BTreeMap, BTreeSet};

use crate::ctx::{opt, req, VT};
use crate::diag::Loc;
use crate::toml::Node;
use crate::util::suggestion_hint;

use super::checker::PartChecker;
use super::info::NamedLoc;

/// Depth-first search for cycles in the `requires` graph. Diagnostics are
/// returned as (location, message, hint, length) in report order.
#[allow(clippy::too_many_arguments)]
fn dfs(
    f: &str,
    requires: &BTreeMap<String, Vec<NamedLoc>>,
    features: &BTreeSet<String>,
    state: &mut BTreeMap<String, u8>,
    reported: &mut BTreeSet<String>,
    stack: &mut Vec<String>,
    out: &mut Vec<(Loc, String, String, usize)>,
) {
    state.insert(f.to_string(), 1);
    stack.push(f.to_string());
    let reqs = requires.get(f).cloned().unwrap_or_default();
    for r in &reqs {
        if !features.contains(&r.name) {
            continue;
        }
        let st = state.get(&r.name).copied().unwrap_or(0);
        if st == 1 {
            let start = stack
                .iter()
                .position(|s| *s == r.name)
                .unwrap_or(stack.len());
            let mut chain = String::new();
            for s in &stack[start..] {
                chain += &format!("`{s}` -> ");
            }
            chain += &format!("`{}`", r.name);
            if reported.insert(r.name.clone()) {
                out.push((
                    r.loc.clone(),
                    format!("feature requirements form a cycle: {chain}"),
                    "remove one of the `requires` entries".to_string(),
                    r.len,
                ));
            }
        } else if st == 0 {
            dfs(&r.name, requires, features, state, reported, stack, out);
        }
    }
    stack.pop();
    state.insert(f.to_string(), 2);
}

impl PartChecker<'_> {
    pub(crate) fn check_features(&mut self, node: &Node) {
        let Some(a) = node.as_array() else { return };
        let mut requires: BTreeMap<String, Vec<NamedLoc>> = BTreeMap::new();
        for (i, n) in a.iter().enumerate() {
            let Some(f) = n.as_table() else { continue };
            let where_ = format!("[[features]] entry {}", i + 1);
            self.ctx.keys(
                f,
                &where_,
                &[
                    req("name", VT::String),
                    req("description", VT::String),
                    opt("default", VT::Bool),
                    opt("requires", VT::ArrayOfStrings),
                ],
                &[],
            );
            let Some(name) = self.check_lower_name(f, &where_, false) else {
                continue;
            };
            if !self.features.insert(name.clone()) {
                if let Some(fnode) = f.get("name") {
                    let loc = self.ctx.at(fnode);
                    let len = self.ctx.value_len(fnode);
                    self.ctx.report(
                        "E0013",
                        loc,
                        format!("feature `{name}` is defined twice"),
                        "feature names must be unique",
                        len,
                    );
                }
                continue;
            }
            if let Some(reqs) = f.get("requires").and_then(Node::as_array) {
                for e in reqs {
                    if let Some(s) = e.as_str() {
                        let loc = self.ctx.at(e);
                        let len = self.ctx.value_len(e);
                        requires.entry(name.clone()).or_default().push(NamedLoc {
                            name: s.to_string(),
                            loc,
                            len,
                        });
                    }
                }
            }
        }
        for (name, reqs) in &requires {
            for r in reqs {
                if !self.features.contains(&r.name) {
                    let c: Vec<&str> = self.features.iter().map(String::as_str).collect();
                    let hint = suggestion_hint(&r.name, &c, "features", 12);
                    let msg = format!("feature `{name}` requires unknown feature `{}`", r.name);
                    self.ctx.report("E0060", r.loc.clone(), msg, hint, r.len);
                }
            }
        }
        // cycles
        let mut state: BTreeMap<String, u8> = BTreeMap::new();
        let mut reported: BTreeSet<String> = BTreeSet::new();
        let features: Vec<String> = self.features.iter().cloned().collect();
        for f in &features {
            let mut stack = Vec::new();
            let mut out = Vec::new();
            if state.get(f).copied().unwrap_or(0) == 0 {
                dfs(
                    f,
                    &requires,
                    &self.features,
                    &mut state,
                    &mut reported,
                    &mut stack,
                    &mut out,
                );
            }
            for (loc, msg, hint, len) in out {
                self.ctx.report("E0061", loc, msg, hint, len);
            }
        }
    }
}

#[cfg(test)]
mod tests;
