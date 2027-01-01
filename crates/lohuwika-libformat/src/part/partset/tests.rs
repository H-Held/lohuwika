// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Checks over several parts: references, pins, features, duplicates and recursion.

use super::check_part_set;
use crate::diag::{Diagnostics, Loc};
use crate::part::info::{NamedLoc, PartInfo, PartRef};

fn part(id: &str, pins: &[&str], refs: Vec<PartRef>) -> PartInfo {
    PartInfo {
        loaded: true,
        display: format!("{id}.toml"),
        id: id.to_owned(),
        pins: pins.iter().map(|p| (*p).to_owned()).collect(),
        refs,
        ..PartInfo::default()
    }
}

/// A use of `target` with `nodes` nodes in array form.
fn uses(target: &str, nodes: usize) -> PartRef {
    PartRef {
        element: "X1".to_owned(),
        target: target.to_owned(),
        node_count: nodes,
        ..PartRef::default()
    }
}

fn named(name: &str) -> NamedLoc {
    NamedLoc {
        name: name.to_owned(),
        loc: Loc::default(),
        len: name.len(),
    }
}

/// `(code, message, hint)` of every message.
fn check(parts: &[&PartInfo], duplicates: bool, refs: bool) -> Vec<(String, String, String)> {
    let mut d = Diagnostics::new();
    check_part_set(parts, &mut d, duplicates, refs);
    let items = d.items().iter();
    items
        .map(|i| (i.code.clone(), i.message.clone(), i.hint.clone()))
        .collect()
}

fn codes_and_messages(parts: &[&PartInfo]) -> Vec<(String, String)> {
    let all = check(parts, true, true);
    all.into_iter().map(|(c, m, _)| (c, m)).collect()
}

#[test]
fn the_number_of_nodes_is_the_number_of_pins() {
    let inner = part("generic_inner", &["a", "b"], vec![]);
    let outer = |n| part("generic_outer", &[], vec![uses("generic_inner", n)]);
    assert_eq!(check(&[&inner, &outer(2)], true, true), []);
    for n in [1, 3] {
        let got = check(&[&inner, &outer(n)], true, true);
        let message = format!("element `X1` connects {n} nodes, part `generic_inner` has 2 pins");
        let hint = "pin order of `generic_inner`: `a`, `b`".to_owned();
        assert_eq!(got, [("E0042".to_owned(), message, hint)], "{n}");
    }
}

#[test]
fn a_part_without_pins_is_not_counted() {
    // Its missing pins are an error of that part.
    let inner = part("generic_inner", &[], vec![]);
    let outer = part("generic_outer", &[], vec![uses("generic_inner", 2)]);
    assert_eq!(check(&[&inner, &outer], true, true), []);
}

#[test]
fn unknown_pins_and_features_of_the_other_part_are_named() {
    let mut inner = part("generic_inner", &["a"], vec![]);
    inner.features = vec!["esr".to_owned()];
    let mut r = uses("generic_inner", 0);
    r.nodes_is_table = true;
    r.node_pins = vec![named("a"), named("z")];
    r.features = vec![named("esr"), named("esl")];
    let outer = part("generic_outer", &[], vec![r]);
    let want = [
        ("E0060", "part `generic_inner` has no feature `esl`"),
        ("E0040", "part `generic_inner` has no pin `z`"),
    ]
    .map(|(c, m)| (c.to_owned(), m.to_owned()));
    assert_eq!(codes_and_messages(&[&inner, &outer]), want);
}

#[test]
fn a_cycle_is_shown_from_the_part_that_repeats() {
    // a -> b -> c -> b: `a` only leads to the cycle and is not in the chain.
    let a = part("generic_a", &[], vec![uses("generic_b", 0)]);
    let b = part("generic_b", &[], vec![uses("generic_c", 0)]);
    let c = part("generic_c", &[], vec![uses("generic_b", 0)]);
    let message = "part `generic_b` contains itself: `generic_b` -> `generic_c` -> `generic_b`";
    assert_eq!(
        codes_and_messages(&[&a, &b, &c]),
        [("E0074".to_owned(), message.to_owned())]
    );
}

#[test]
fn two_ways_to_the_same_part_are_no_cycle() {
    let a = part(
        "generic_a",
        &[],
        vec![uses("generic_b", 0), uses("generic_c", 0)],
    );
    let b = part("generic_b", &[], vec![uses("generic_c", 0)]);
    let c = part("generic_c", &[], vec![]);
    assert_eq!(check(&[&a, &b, &c], true, true), []);
}

#[test]
fn each_check_can_be_switched_off() {
    let first = part("generic_a", &[], vec![uses("generic_none", 0)]);
    let second = part("generic_a", &[], vec![]);
    let codes = |duplicates, refs| -> Vec<String> {
        let all = check(&[&first, &second], duplicates, refs);
        all.into_iter().map(|(c, _, _)| c).collect()
    };
    assert_eq!(codes(true, true), ["E0011", "E0073"]);
    assert_eq!(codes(false, true), ["E0073"]);
    assert_eq!(codes(true, false), ["E0011"]);
}

#[test]
fn a_part_that_was_not_loaded_has_no_id_to_clash() {
    let mut first = part("generic_a", &[], vec![]);
    first.loaded = false;
    let second = part("generic_a", &[], vec![]);
    let empty = part("", &[], vec![]);
    assert_eq!(check(&[&first, &second, &empty, &empty], true, true), []);
}
