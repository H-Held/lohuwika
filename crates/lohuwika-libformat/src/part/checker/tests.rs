// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Identity of a part (SPEC section 4).

use super::sanitize_name;
use crate::part::testing::{changed, one_error};

#[test]
fn a_suggested_name_replaces_every_other_byte() {
    assert_eq!(sanitize_name("My-Part 2", false), "my_part_2");
    assert_eq!(sanitize_name("a - b", false), "a___b");
    assert_eq!(sanitize_name("a - b", true), "a_b");
    // Two bytes of one character give two `_` without collapsing.
    assert_eq!(sanitize_name("\u{e9}x", false), "__x");
    assert_eq!(sanitize_name("\u{e9}x", true), "_x");
}

#[test]
fn id_version_and_category_are_checked() {
    for (from, to, code, message) in [
        (
            "generic_valid_minimal",
            "BC547",
            "E0010",
            "invalid part id `BC547`",
        ),
        (
            "version = \"0.1.0\"",
            "version = \"0.1\"",
            "E0014",
            "invalid version `0.1`",
        ),
        (
            "category = \"test/valid\"",
            "category = \"test//valid\"",
            "E0012",
            "category `test//valid` is not valid",
        ),
    ] {
        one_error(&changed(from, to), code, message);
    }
}
