// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Primitive models and elements (SPEC sections 9.2 and 9.3).

use crate::part::testing::{changed, one_error, valid};

const PRIMITIVE: &str =
    "kind = \"primitive\"\nelement = \"R\"\nnodes = [\"p\", \"n\"]\nparams = { r = \"{resistance}\" }";

/// `PART` as a subcircuit of the resistor `r1` and `more` elements.
fn subcircuit(more: &str) -> String {
    let element = "[[model.elements]]\nname = \"r1\"\ntype = \"R\"\nnodes = [\"p\", \"n\"]\n\
                   params = { r = \"{resistance}\" }\n";
    changed(
        PRIMITIVE,
        &format!("kind = \"subcircuit\"\n{element}{more}"),
    )
}

fn element(keys: &str) -> String {
    subcircuit(&format!(
        "[[model.elements]]\nnodes = [\"p\", \"n\"]\nparams = {{ r = 1 }}\n{keys}\n"
    ))
}

#[test]
fn an_element_has_a_name_of_its_own_and_one_of_type_or_part() {
    valid(&element("name = \"r2\"\ntype = \"R\""));
    one_error(
        &element("name = \"r1\"\ntype = \"R\""),
        "E0013",
        "name `r1` is used twice",
    );
    one_error(
        &element("name = \"2r\"\ntype = \"R\""),
        "E0012",
        "element name `2r` is not valid",
    );
    one_error(
        &element("name = \"r2\""),
        "E0072",
        "element `r2` needs `type` or `part`",
    );
    one_error(
        &element("name = \"r2\"\ntype = \"R\"\npart = \"generic_x\""),
        "E0072",
        "element `r2` sets both `type` and `part`",
    );
}

#[test]
fn only_transistors_have_a_polarity() {
    one_error(
        &changed("element = \"R\"", "element = \"R\"\npolarity = \"npn\""),
        "E0004",
        "key `polarity` is not allowed in [model] (`R`, resistor)",
    );
}
