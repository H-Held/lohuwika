// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! State machine triggers and thresholds (SPEC section 11).

use super::is_edge_trigger;
use crate::part::testing::{changed_in, one_error, valid};

const MACHINE: &str = include_str!("../../../../../library/tests/valid/state_machine_full.toml");

fn machine(from: &str, to: &str) -> String {
    changed_in(MACHINE, from, to)
}

#[test]
fn an_edge_trigger_is_rising_or_falling_of_one_name() {
    for s in ["rising(a)", "falling(_b2)", " rising ( clk ) "] {
        assert!(is_edge_trigger(s), "{s:?}");
    }
    for s in [
        "rising",
        "rising()",
        "rising(1a)",
        "rising(a b)",
        "rising(a, b)",
        "rising(a) && x",
        "risingx(a)",
        "rise(a)",
        "!falling(a)",
        "falling(a",
    ] {
        assert!(!is_edge_trigger(s), "{s:?}");
    }
}

#[test]
fn another_expression_in_on_is_rejected() {
    one_error(
        &machine("on = \"rising(clk)\"", "on = \"rising(clk) && count > 1\""),
        "E0080",
        "`on` of [[model.state_machine.transitions]] entry 1 must be `rising(input)` or \
         `falling(input)`, found `rising(clk) && count > 1`",
    );
}

#[test]
fn the_falling_threshold_may_equal_but_not_exceed_the_rising_one() {
    let thresholds = |low: &str| {
        machine(
            "high = \"{0.7 * V(vdd, gnd)}\"\nlow = \"{0.3 * V(vdd, gnd)}\"",
            &format!("high = 2\nlow = {low}"),
        )
    };
    valid(&thresholds("2"));
    one_error(
        &thresholds("2.5"),
        "E0034",
        "`low` threshold (2.5) of input `clk` is above `high` (2)",
    );
}

#[test]
fn a_timeout_of_zero_is_accepted_and_a_negative_one_rejected() {
    let after = |v: &str| machine("after = \"{t_timeout}\"", &format!("after = {v}"));
    valid(&after("0"));
    one_error(
        &after("\"-1 ms\""),
        "E0033",
        "`after` of [[model.state_machine.transitions]] entry 3 is negative",
    );
}

#[test]
fn state_names_are_unique() {
    let text = machine(
        "[[model.state_machine.states]]\nname = \"active\"",
        "[[model.state_machine.states]]\nname = \"off\"\n\n\
         [[model.state_machine.states]]\nname = \"active\"",
    );
    one_error(&text, "E0013", "state `off` is defined twice");
}

#[test]
fn an_unknown_source_or_initial_state_is_named() {
    one_error(
        &machine("initial = \"off\"", "initial = \"of\""),
        "E0100",
        "unknown state `of` in `initial`",
    );
    one_error(
        &machine("from = \"off\"", "from = \"of\""),
        "E0100",
        "unknown state `of` in `from` of [[model.state_machine.transitions]] entry 1",
    );
}
