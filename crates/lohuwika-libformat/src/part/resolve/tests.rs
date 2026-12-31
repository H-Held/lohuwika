// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Names and calls in expressions (SPEC sections 15.2 and 15.3).

use crate::part::testing::{changed, one_error, valid};

/// `PART` with `expr` as the resistance of the model.
fn expr(expr: &str) -> String {
    changed("r = \"{resistance}\"", &format!("r = \"{{{expr}}}\""))
}

#[test]
fn a_function_takes_its_number_of_arguments() {
    valid(&expr(
        "abs(resistance) + min(1, 2) + max(1, 2, 3, 4) + V(p, n)",
    ));
    for (call, message) in [
        ("abs(1, 2)", "function `abs` takes 1 argument(s), found 2"),
        ("atan2(1)", "function `atan2` takes 2 argument(s), found 1"),
        (
            "min(1)",
            "function `min` takes at least 2 argument(s), found 1",
        ),
        ("V()", "function `V` takes 1 or 2 argument(s), found 0"),
    ] {
        one_error(&expr(call), "E0082", message);
    }
}

#[test]
fn state_names_and_edges_need_a_state_machine() {
    one_error(
        &expr("time_in_state"),
        "E0081",
        "`time_in_state` in `r` in [model] (`R`, resistor) needs a state machine",
    );
    valid(&expr("time + temp + pi"));
}
