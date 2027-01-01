// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Primitive models and elements (SPEC sections 9.2 and 9.3).

use crate::part::testing::{changed, changed_in, errors, one_error, valid};

const STATE_MACHINE: &str =
    include_str!("../../../../../library/tests/valid/state_machine_full.toml");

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

#[test]
fn internal_nodes_are_new_names() {
    let nodes = |list: &str| {
        subcircuit("").replace(
            "kind = \"subcircuit\"",
            &format!("kind = \"subcircuit\"\ninternal_nodes = {list}"),
        )
    };
    valid(&nodes("[\"mid\"]"));
    for (list, code, message) in [
        ("[\"0\"]", "E0012", "internal node name `0` is not valid"),
        (
            "[\"a-b\"]",
            "E0012",
            "internal node name `a-b` is not valid",
        ),
        (
            "[\"p\"]",
            "E0013",
            "internal node `p` has the name of a pin",
        ),
        (
            "[\"mid\", \"mid\"]",
            "E0013",
            "internal node `mid` is listed twice",
        ),
    ] {
        one_error(&nodes(list), code, message);
    }
}

#[test]
fn a_behavioral_source_and_a_charge_are_no_primitive_models() {
    for element in ["B", "charge"] {
        let text = changed("element = \"R\"", &format!("element = \"{element}\""));
        let found = errors(&text);
        assert_eq!(found.len(), 1, "{element}: {found:?}");
        assert_eq!(found[0].0, "E0007", "{element}");
        let end = format!(", found `{element}`");
        assert!(found[0].1.ends_with(&end), "{}", found[0].1);
    }
}

#[test]
fn a_switch_off_mode_needs_a_feature() {
    one_error(
        &element("name = \"r2\"\ntype = \"R\"\nwhen_disabled = \"open\""),
        "E0005",
        "element `r2` sets `when_disabled` but has no `feature`",
    );
}

#[test]
fn keys_of_other_element_kinds_are_refused() {
    for (keys, message) in [
        (
            "type = \"R\"\nq = \"V(p, n)\"",
            "key `q` is not allowed for element `r2` (`R`)",
        ),
        (
            "type = \"R\"\nexpr = \"1\"",
            "key `expr` is not allowed for element `r2` (`R`)",
        ),
        (
            "type = \"R\"\nfeatures = { x = true }",
            "key `features` is not allowed for element `r2` (`R`)",
        ),
        (
            "part = \"generic_x\"\nsource = \"voltage\"",
            "key `source` is not allowed for element `r2`, which uses `part`",
        ),
    ] {
        one_error(
            &element(&format!("name = \"r2\"\n{keys}")),
            "E0004",
            message,
        );
    }
}

#[test]
fn node_names_are_strings_in_a_list_or_a_table() {
    let nodes = |nodes: &str, what: &str| {
        subcircuit(&format!(
            "[[model.elements]]\nname = \"x1\"\n{what}\nnodes = {nodes}\n"
        ))
    };
    let part = "part = \"generic_x\"";
    for (text, what) in [("[\"p\", 1]", part), ("{ a = 1 }", part)] {
        one_error(&nodes(text, what), "E0006", "node names must be strings");
    }
    one_error(
        &nodes("\"p\"", part),
        "E0006",
        "`nodes` of element `x1` must be an array or a table, found a string",
    );
    one_error(
        &nodes("{ a = \"p\" }", "type = \"R\"\nparams = { r = 1 }"),
        "E0006",
        "`nodes` of element `x1` (`R`) must be an array, found a table",
    );
}

#[test]
fn a_model_needs_its_kind() {
    one_error(
        &changed("kind = \"primitive\"\n", ""),
        "E0005",
        "missing required key `kind` in [model]",
    );
}

#[test]
fn a_transistor_needs_a_polarity() {
    for (ty, what, polarity) in [("Q", "bipolar transistor", "npn"), ("M", "MOSFET", "nmos")] {
        let key = format!("polarity = \"{polarity}\"");
        // As the model itself ...
        let model = |polarity: &str| {
            changed(
                PRIMITIVE,
                &format!(
                    "kind = \"primitive\"\nelement = \"{ty}\"\nnodes = [\"p\", \"n\", \"p\"]\n\
                     {polarity}"
                ),
            )
        };
        valid(&model(&key));
        one_error(
            &model(""),
            "E0005",
            &format!("missing required key `polarity` in [model] (`{ty}`, {what})"),
        );
        // ... and as an element of it.
        let element = |polarity: &str| {
            subcircuit(&format!(
                "[[model.elements]]\nname = \"t1\"\ntype = \"{ty}\"\n\
                 nodes = [\"p\", \"n\", \"p\"]\n{polarity}\n"
            ))
        };
        valid(&element(&key));
        one_error(
            &element(""),
            "E0005",
            &format!("missing required key `polarity` in element `t1` (`{ty}`)"),
        );
    }
}

#[test]
fn a_state_sets_only_branches_of_mode_state_machine() {
    let text = changed_in(
        STATE_MACHINE,
        "values = { supply = 0 }",
        "values = { status = 0 }",
    );
    valid(STATE_MACHINE);
    one_error(
        &text,
        "E0103",
        "state `error` sets branch `status`, which has mode `formula`",
    );
}
