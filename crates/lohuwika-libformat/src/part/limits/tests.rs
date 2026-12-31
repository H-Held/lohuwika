// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[limits]]`: the edges of the bounds (SPEC section 6.2).

use crate::part::testing::{changed, one_error, valid};

/// `PART` in format 0.2 with a limit of the keys `keys`.
fn limit(keys: &str) -> String {
    let base = changed("format_version = \"0.1\"", "format_version = \"0.2\"");
    format!(
        "{base}\n[[limits]]\nname = \"v\"\neffect = \"damage\"\nvalue = \"V(p, n)\"\n\
         unit = \"V\"\n{keys}\n"
    )
}

#[test]
fn equal_bounds_are_a_limit_and_crossed_ones_are_not() {
    valid(&limit("min = 2\nmax = 2"));
    one_error(
        &limit("min = 2\nmax = 1"),
        "E1472",
        "generic_valid_minimal: limit 'v': min must not be above max",
    );
}

#[test]
fn an_expression_bound_is_not_compared() {
    // Its value is known only in a run. The checker holds 0 for it: -1 as `max` and 1 as `min`
    // would be crossed if that 0 were compared.
    valid(&limit("min = \"{resistance}\"\nmax = -1"));
    valid(&limit("min = 1\nmax = \"{resistance}\""));
}

#[test]
fn the_shortest_time_may_be_zero() {
    valid(&limit("max = 1\nmin_time = 0"));
    one_error(
        &limit("max = 1\nmin_time = \"-1 ns\""),
        "E0033",
        "`min_time` of limit `v` is negative",
    );
}
