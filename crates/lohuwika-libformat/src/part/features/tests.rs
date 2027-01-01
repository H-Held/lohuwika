// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[features]]`: names and `requires` (SPEC section 8).

use crate::part::testing::{one_error, valid, with};

fn feature(name: &str, requires: &str) -> String {
    format!("[[features]]\nname = \"{name}\"\ndescription = \"Test.\"\nrequires = {requires}\n")
}

#[test]
fn a_feature_name_is_used_once() {
    valid(&with(
        &(feature("esr", "[]") + &feature("esl", "[\"esr\"]")),
    ));
    one_error(
        &with(&(feature("esr", "[]") + &feature("esr", "[]"))),
        "E0013",
        "feature `esr` is defined twice",
    );
}

#[test]
fn a_required_feature_exists() {
    one_error(
        &with(&feature("esr", "[\"none\"]")),
        "E0060",
        "feature `esr` requires unknown feature `none`",
    );
}
