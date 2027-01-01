// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[parameters]]`: types, limits and tolerances.

use super::outside_text;
use crate::part::testing::{errors, one_error, valid, with};

/// `PART` with a second parameter `x`.
fn param(keys: &str) -> String {
    with(&format!("[[parameters]]\nname = \"x\"\n{keys}\n"))
}

fn real(keys: &str) -> String {
    param(&format!("type = \"real\"\nunit = \"1\"\n{keys}"))
}

#[test]
fn a_missing_limit_is_shown_as_infinite() {
    assert_eq!(
        outside_text("default", 11.0, "parameter `x`", (None, Some(10.0))),
        "`default` (11) of parameter `x` is outside [-inf, 10]"
    );
    assert_eq!(
        outside_text("v", -0.5, "y", (Some(0.0), None)),
        "`v` (-0.5) of y is outside [0, inf]"
    );
}

#[test]
fn a_default_on_a_limit_is_accepted_and_beyond_it_rejected() {
    for d in [1, 10] {
        valid(&real(&format!("default = {d}\nmin = 1\nmax = 10")));
    }
    for d in ["0.5", "10.5"] {
        one_error(
            &real(&format!("default = {d}\nmin = 1\nmax = 10")),
            "E0033",
            &format!("`default` ({d}) of parameter `x` is outside [1, 10]"),
        );
    }
}

#[test]
fn equal_limits_are_accepted_and_swapped_ones_rejected() {
    valid(&real("default = 2\nmin = 2\nmax = 2"));
    one_error(
        &real("default = 2\nmin = 3\nmax = 1"),
        "E0034",
        "`min` (3) of parameter `x` is greater than `max` (1)",
    );
}

#[test]
fn a_default_must_have_the_type_of_the_parameter() {
    for (ty, default, want) in [
        ("integer", "1.5", "an integer, found a float"),
        ("boolean", "\"true\"", "a boolean, found a string"),
        ("string", "1", "a string, found an integer"),
        (
            "real\"\nunit = \"1",
            "true",
            "a number or quantity, found a boolean",
        ),
    ] {
        let unit = if ty == "integer" {
            "\"\nunit = \"1"
        } else {
            ""
        };
        one_error(
            &param(&format!("type = \"{ty}{unit}\"\ndefault = {default}")),
            "E0006",
            &format!("`default` of parameter `x` must be {want}"),
        );
    }
}

#[test]
fn unit_and_limits_belong_to_numbers_only() {
    valid(&param("type = \"boolean\"\ndefault = true"));
    for (key, value) in [("unit", "\"V\""), ("min", "0"), ("max", "1")] {
        one_error(
            &param(&format!(
                "type = \"boolean\"\ndefault = true\n{key} = {value}"
            )),
            "E0004",
            &format!("key `{key}` is not allowed for parameter `x` of type `boolean`"),
        );
    }
}

#[test]
fn choices_belong_to_enums_only() {
    valid(&param(
        "type = \"enum\"\nchoices = [\"a\", \"b\"]\ndefault = \"b\"",
    ));
    one_error(
        &param("type = \"enum\"\ndefault = \"a\""),
        "E0005",
        "missing required key `choices` in parameter `x`",
    );
    one_error(
        &real("default = 1\nchoices = [\"1\"]"),
        "E0004",
        "key `choices` is not allowed for parameter `x` of type `real`",
    );
}

#[test]
fn a_reserved_name_cannot_be_a_parameter() {
    let text = with("[[parameters]]\nname = \"time\"\ntype = \"boolean\"\ndefault = true\n");
    one_error(
        &text,
        "E0012",
        "name `time` of [[parameters]] entry 2 is reserved",
    );
}

#[test]
fn a_relative_tolerance_lies_from_zero_to_below_one() {
    for r in ["0", "0.999"] {
        valid(&real(&format!(
            "default = 1\ntolerance = {{ relative = {r} }}"
        )));
    }
    for r in ["1", "-0.1"] {
        one_error(
            &real(&format!("default = 1\ntolerance = {{ relative = {r} }}")),
            "E0035",
            &format!("relative tolerance {r} of parameter `x` is outside [0, 1)"),
        );
    }
}

#[test]
fn a_tolerance_is_relative_or_absolute_not_both_and_not_negative() {
    let needs = "`tolerance` of parameter `x` needs exactly one of `relative` and `absolute`";
    for keys in ["relative = 0.1, absolute = 1", "distribution = \"uniform\""] {
        one_error(
            &real(&format!("default = 1\ntolerance = {{ {keys} }}")),
            "E0072",
            needs,
        );
    }
    valid(&real("default = 1\ntolerance = { absolute = 0 }"));
    one_error(
        &real("default = 1\ntolerance = { absolute = -1 }"),
        "E0035",
        "absolute tolerance of parameter `x` is negative",
    );
}

#[test]
fn sigma_needs_a_normal_distribution_and_is_positive() {
    let tolerance = |more: &str| {
        real(&format!(
            "default = 1\ntolerance = {{ relative = 0.1, {more} }}"
        ))
    };
    valid(&tolerance("distribution = \"normal\", sigma = 3"));
    one_error(
        &tolerance("sigma = 3"),
        "E0035",
        "`sigma` in `tolerance` of parameter `x` needs distribution = \"normal\"",
    );
    one_error(
        &tolerance("distribution = \"normal\", sigma = 0"),
        "E0035",
        "`sigma` in `tolerance` of parameter `x` must be positive",
    );
    assert_eq!(
        errors(&param(
            "type = \"boolean\"\ndefault = true\ntolerance = { relative = 0.1 }"
        ))[0],
        (
            "E0035".into(),
            "`tolerance` of parameter `x` is not allowed for type `boolean`".into()
        )
    );
}
