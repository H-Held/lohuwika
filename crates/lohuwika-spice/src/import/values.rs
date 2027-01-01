// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Value and parameter helpers: numbers, model lookup, model and instance parameters.

use std::collections::BTreeMap;

use super::diagnostic::{fail, Result};
use crate::expr::parse_spice_number;
use crate::netlist::{FlatElement, FlatModel, FlatNetlist, SourceLoc};

/// Numeric value of `tok` (finite) or the error `"<what>: invalid number '<tok>'"`.
pub(super) fn number(loc: &SourceLoc, what: &str, tok: &str) -> Result<f64> {
    match parse_spice_number(tok) {
        Some(v) if v.is_finite() => Ok(v),
        _ => fail(loc, format!("{what}: invalid number '{tok}'")),
    }
}

/// Upper-case element letter for messages.
pub(super) fn letter(kind: char) -> char {
    kind.to_ascii_uppercase()
}

/// Probe name of a branch current, as ngspice prints it.
pub(super) fn current_name(device: &str) -> String {
    format!("i({device})")
}

/// Element `e` must have at least `n` nodes (the flattener guarantees it; checked anyway).
pub(super) fn nodes(e: &FlatElement, n: usize) -> Result<&[String]> {
    if e.nodes.len() < n {
        return fail(&e.loc, format!("{}: expected {n} nodes", e.name));
    }
    Ok(&e.nodes)
}

/// Model of `e` with one of the expected types.
pub(super) fn model<'a>(
    net: &'a FlatNetlist,
    e: &FlatElement,
    types: &[&str],
) -> Result<&'a FlatModel> {
    let found = if e.model.is_empty() {
        None
    } else {
        net.models.get(&e.model)
    };
    let Some(m) = found else {
        return fail(&e.loc, format!("{}: model missing", e.name));
    };
    if types.contains(&m.model_type.as_str()) {
        return Ok(m);
    }
    fail(
        &e.loc,
        format!(
            "{}: model '{}' has type '{}', not usable for element {}",
            e.name,
            e.model,
            m.model_type,
            letter(e.kind)
        ),
    )
}

/// Model parameters as a map. Parameters are read in file order, so the first key outside
/// `allowed` is the one reported; a repeated key keeps its last value.
pub(super) fn params(
    e: &FlatElement,
    m: &FlatModel,
    allowed: &[&str],
) -> Result<BTreeMap<String, f64>> {
    let mut r = BTreeMap::new();
    for (k, v) in &m.params {
        if !allowed.contains(&k.as_str()) {
            return fail(
                &e.loc,
                format!(
                    "{}: model parameter '{k}' of model '{}' is not supported",
                    e.name, m.name
                ),
            );
        }
        r.insert(k.clone(), *v);
    }
    Ok(r)
}

/// Value of key `k` in `p`, or `def`.
pub(super) fn get(p: &BTreeMap<String, f64>, k: &str, def: f64) -> f64 {
    p.get(k).copied().unwrap_or(def)
}

/// Error when `e` has arguments from index `from` on.
pub(super) fn no_extra(e: &FlatElement, from: usize) -> Result<()> {
    match e.args.get(from) {
        Some(a) => fail(&e.loc, format!("{}: unexpected argument '{a}'", e.name)),
        None => Ok(()),
    }
}

/// The single value argument of an R, C or L element.
pub(super) fn value(e: &FlatElement) -> Result<f64> {
    let Some(first) = e.args.first() else {
        return fail(&e.loc, format!("{}: value missing", e.name));
    };
    let v = number(&e.loc, &e.name, first)?;
    no_extra(e, 1)?;
    Ok(v)
}

/// Key=value arguments (`w=1u l=2u`) of a MOSFET instance; keys outside `allowed` are errors.
pub(super) fn keyed_args(e: &FlatElement, allowed: &[&str]) -> Result<BTreeMap<String, f64>> {
    let mut r = BTreeMap::new();
    let a = &e.args;
    let mut k = 0;
    while k < a.len() {
        if k + 2 >= a.len() || a[k + 1] != "=" {
            return fail(
                &e.loc,
                format!("{}: unexpected argument '{}'", e.name, a[k]),
            );
        }
        if !allowed.contains(&a[k].as_str()) {
            return fail(
                &e.loc,
                format!("{}: instance parameter '{}' is not supported", e.name, a[k]),
            );
        }
        let v = number(&e.loc, &format!("{} {}", e.name, a[k]), &a[k + 2])?;
        r.insert(a[k].clone(), v);
        k += 3;
    }
    Ok(r)
}

/// True for `x > 0`; NaN is not positive (the C++ checks are written `!(x > 0)`).
pub(super) fn is_positive(x: f64) -> bool {
    x > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    /// MOSFET `m1` on line 7 with two nodes and the model name `model`.
    fn element(model: &str) -> FlatElement {
        FlatElement {
            kind: 'm',
            name: "m1".to_owned(),
            path: String::new(),
            local_name: "m1".to_owned(),
            nodes: vec!["d".to_owned(), "g".to_owned()],
            pins: Vec::new(),
            model: model.to_owned(),
            refs: Vec::new(),
            args: Vec::new(),
            expr_key: String::new(),
            expr_text: String::new(),
            expr: None,
            series_ohms: None,
            trace: false,
            loc: SourceLoc {
                line: 7,
                ..SourceLoc::default()
            },
        }
    }

    #[test]
    fn an_element_with_one_node_too_few_is_refused() {
        let e = element("");
        assert_eq!(nodes(&e, 2).expect("enough"), ["d", "g"]);
        let error = nodes(&e, 3).expect_err("too few");
        let found = &error.diagnostics()[0];
        assert_eq!(
            (found.line, found.message.as_str()),
            (7, "m1: expected 3 nodes")
        );
    }

    #[test]
    fn a_model_that_is_not_named_or_not_defined_is_missing() {
        let mut net = FlatNetlist::default();
        let mm = FlatModel {
            name: "mm".to_owned(),
            model_type: "nmos".to_owned(),
            params: Vec::new(),
            loc: SourceLoc::default(),
        };
        net.models.insert("mm".to_owned(), mm);
        assert_eq!(
            model(&net, &element("mm"), &["nmos"]).expect("found").name,
            "mm"
        );
        for name in ["", "other"] {
            let error = model(&net, &element(name), &["nmos"]).expect_err(name);
            assert_eq!(
                error.diagnostics()[0].message,
                "m1: model missing",
                "{name:?}"
            );
        }
    }
}
