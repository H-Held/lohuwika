// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[pins]]` rules of SPEC section 6.

use crate::part::testing::{changed, one_error, valid, with};

/// `PART` with `keys` added to pin `p`.
fn pin_p(keys: &str) -> String {
    changed("name = \"p\"\n", &format!("name = \"p\"\n{keys}\n"))
}

#[test]
fn equal_voltage_limits_and_a_zero_current_limit_are_accepted() {
    valid(&pin_p(
        "abs_min_voltage = 5\nabs_max_voltage = \"5 V\"\nabs_max_current = 0",
    ));
}

#[test]
fn a_lower_voltage_limit_above_the_upper_one_is_rejected() {
    one_error(
        &pin_p("abs_min_voltage = 5.5\nabs_max_voltage = 5"),
        "E0034",
        "`abs_min_voltage` (5.5 V) of pin `p` is greater than `abs_max_voltage` (5 V)",
    );
}

#[test]
fn a_negative_current_limit_is_rejected() {
    one_error(
        &pin_p("abs_max_current = \"-1 mA\""),
        "E0033",
        "`abs_max_current` of pin `p` is negative",
    );
}

#[test]
fn a_reference_names_another_pin() {
    valid(&pin_p("reference = \"n\""));
    one_error(
        &pin_p("reference = \"p\""),
        "E0040",
        "pin `p` cannot be its own reference",
    );
    one_error(
        &pin_p("reference = \"gnd\""),
        "E0040",
        "unknown pin `gnd` in `reference` of pin `p`",
    );
}

#[test]
fn only_an_output_has_a_driver() {
    let text = changed(
        "name = \"p\"\nrole = \"analog\"",
        "name = \"p\"\nrole = \"output\"\ndriver = \"push_pull\"",
    );
    valid(&text);
    one_error(
        &pin_p("driver = \"push_pull\""),
        "E0004",
        "key `driver` is not allowed for pin `p` with role `analog`",
    );
}

#[test]
fn pin_names_are_unique() {
    one_error(
        &with("[[pins]]\nname = \"p\"\nrole = \"analog\"\n"),
        "E0013",
        "pin `p` is defined twice",
    );
}

/// A part without parameters and tests, with the pin list `pins`. Its model is a resistor between
/// two internal nodes, so it needs no pin.
fn with_pins(pins: &str) -> String {
    let base = changed(
        "format_version = \"0.1\"",
        &format!("format_version = \"0.1\"\n{pins}"),
    );
    let head = base.split("[[pins]]").next().expect("head");
    // `pins` stands before the first table; the pins of `PART` are cut off.
    format!(
        "{head}[model]\nkind = \"subcircuit\"\ninternal_nodes = [\"a\", \"b\"]\n\
         [[model.elements]]\nname = \"r1\"\ntype = \"R\"\nnodes = [\"a\", \"b\"]\n\
         params = {{ r = 1 }}\n"
    )
}

#[test]
fn a_part_needs_at_least_one_pin() {
    valid(&with_pins("pins = [{ name = \"p\", role = \"analog\" }]"));
    one_error(
        &with_pins("pins = []"),
        "E0005",
        "a part needs at least one pin",
    );
}
