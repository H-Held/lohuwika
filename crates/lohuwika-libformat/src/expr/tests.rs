// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit tests of the expression parser (SPEC section 15). Offsets are counted by hand.

use super::*;

/// `(err_pos, message)` of a rejected expression.
fn fail(text: &str) -> (usize, String) {
    let r = parse_expression(text);
    assert!(!r.ok, "{text:?} must be rejected");
    (r.err_pos, r.error)
}

fn pass(text: &str) -> ExprResult {
    let r = parse_expression(text);
    assert!(r.ok, "{text:?}: {} at {}", r.error, r.err_pos);
    r
}

fn uses(r: &ExprResult) -> Vec<(UseKind, &str, usize, usize)> {
    r.uses
        .iter()
        .map(|u| (u.kind, u.name.as_str(), u.pos, u.argc))
        .collect()
}

#[test]
fn every_operator_level_of_the_spec_is_accepted() {
    for text in [
        "a ? b : c ? d : e",
        "a || b && c == d != e < f <= g > h >= i + j - k * l / m",
        "-a + +b - !c",
        "!!a",
        "a - -b",
        "2 ^ -1",
        "2 ** 3 ** 2",
        "-2 ^ 2",
        "(a)\t^\n(b)",
    ] {
        pass(text);
    }
}

#[test]
fn a_binary_operator_without_left_operand_is_rejected_where_it_stands() {
    for (text, pos, op) in [
        ("* 2", 0, "*"),
        ("1 + * 2", 4, "*"),
        ("2 ^ ^ 3", 4, "^"),
        ("a && || b", 5, "||"),
        (") + 1", 0, ")"),
        ("a ? : b", 4, ":"),
    ] {
        assert_eq!(fail(text), (pos, format!("unexpected `{op}`")), "{text:?}");
    }
}

#[test]
fn a_second_operand_without_operator_is_rejected_at_its_start() {
    assert_eq!(fail("1 2"), (2, "unexpected `2`".into()));
    assert_eq!(fail("(a) b"), (4, "unexpected `b`".into()));
    assert_eq!(fail("a : b"), (2, "unexpected `:`".into()));
}

#[test]
fn a_ternary_without_else_names_the_missing_colon() {
    assert_eq!(
        fail("a ? b"),
        (
            5,
            "expected `:` of `c ? a : b`, found end of expression".into()
        )
    );
    assert_eq!(
        fail("a ? b c"),
        (6, "expected `:` of `c ? a : b`, found `c`".into())
    );
}

#[test]
fn a_missing_closing_parenthesis_names_its_position() {
    assert_eq!(
        fail("(a + 1"),
        (6, "expected `)`, found end of expression".into())
    );
    assert_eq!(
        fail("abs(a"),
        (5, "expected `,` or `)`, found end of expression".into())
    );
    assert_eq!(
        fail("abs(a b)"),
        (6, "expected `,` or `)`, found `b`".into())
    );
    assert_eq!(fail("max(a,)"), (6, "unexpected `)`".into()));
}

#[test]
fn calls_record_their_argument_count_after_their_arguments() {
    let r = pass("limit(a, min(1, 2, 3, b), f())");
    assert_eq!(
        uses(&r),
        vec![
            (UseKind::Name, "a", 6, 0),
            (UseKind::Name, "b", 22, 0),
            (UseKind::Call, "min", 9, 4),
            (UseKind::Call, "f", 26, 0),
            (UseKind::Call, "limit", 0, 3),
        ]
    );
}

#[test]
fn name_arguments_are_recorded_by_the_kind_of_their_function() {
    let r = pass("v(out, 0) + i(R1) + rising(a) + falling(b) + in_state(s) + V()");
    assert_eq!(
        uses(&r),
        vec![
            (UseKind::Node, "out", 2, 0),
            (UseKind::Node, "0", 7, 0),
            (UseKind::Call, "v", 0, 2),
            (UseKind::Current, "R1", 14, 0),
            (UseKind::Call, "i", 12, 1),
            (UseKind::EdgeArg, "a", 27, 0),
            (UseKind::Call, "rising", 20, 1),
            (UseKind::EdgeArg, "b", 40, 0),
            (UseKind::Call, "falling", 32, 1),
            (UseKind::StateArg, "s", 54, 0),
            (UseKind::Call, "in_state", 45, 1),
            (UseKind::Call, "V", 59, 0),
        ]
    );
}

#[test]
fn a_name_argument_must_be_a_name_or_a_node_number() {
    for (text, pos, message) in [
        ("V(1.5)", 2, "expected a node name"),
        ("V(1k)", 2, "expected a node name"),
        ("V(a, (b))", 5, "expected a node name"),
        ("I(2 * x)", 4, "expected `)`, found `*`"),
        ("I(-x)", 2, "expected a pin or element name"),
        ("in_state(+)", 9, "expected a state name"),
        ("rising(!a)", 7, "expected an input name"),
    ] {
        assert_eq!(fail(text), (pos, message.to_string()), "{text:?}");
    }
}

#[test]
fn every_spice_suffix_is_accepted_in_both_cases() {
    for s in ["f", "p", "n", "u", "m", "k", "meg", "g", "t"] {
        pass(&format!("1{s}"));
        pass(&format!("1.5e-3{}", s.to_ascii_uppercase()));
    }
}

#[test]
fn only_an_upper_case_m_suffix_is_warned_about() {
    // `1M` means milli in SPICE (W0083); the offset is that of the `M`.
    assert_eq!(pass("1M + 22M").mega_warnings, vec![1, 7]);
    for text in ["1m", "1meg", "1Meg", "1MEG"] {
        assert!(pass(text).mega_warnings.is_empty(), "{text}");
    }
}

#[test]
fn unit_letters_after_a_number_are_rejected_at_the_letters() {
    for (text, pos, number) in [("1kOhm", 1, "1kOhm"), ("2 + 5V", 5, "5V"), ("1e", 1, "1e")] {
        let message = format!(
            "`{number}`: letters after a number must be one SPICE suffix (f p n u m k meg g t); \
             units are not allowed in expressions"
        );
        assert_eq!(fail(text), (pos, message), "{text:?}");
    }
}

#[test]
fn digits_or_underscore_glued_to_a_number_are_malformed() {
    for (text, pos) in [("1k2", 2), ("1_000", 1), ("2.5k_", 4)] {
        assert_eq!(fail(text), (pos, "malformed number".into()), "{text:?}");
    }
}

#[test]
fn a_number_must_be_finite_with_its_suffix() {
    // f64 ends near 1.797e308: 1e296 t = 1e308 is finite, 1e297 t = 1e309 is not.
    pass("1e308");
    pass("1e296t");
    pass("1e305k");
    for text in ["1e309", "1e297t", "1e300g", "1e303meg", "1e306k"] {
        assert_eq!(
            fail(&format!("a*{text}")),
            (2, format!("`{text}` is too large")),
            "{text}"
        );
    }
}

#[test]
fn characters_outside_the_grammar_are_named_at_their_offset() {
    assert_eq!(fail("a & b"), (2, "unexpected character `&`".into()));
    assert_eq!(fail("a | b"), (2, "unexpected character `|`".into()));
    // U+00B5 takes two bytes, the message shows the whole character.
    assert_eq!(fail("2 * µ"), (4, "unexpected character `µ`".into()));
    for text in ["{a}", "a}"] {
        assert_eq!(
            fail(text).1,
            "braces are only used around a whole value, not inside an expression"
        );
    }
}

#[test]
fn lower_case_v_and_i_are_functions_but_other_names_are_case_sensitive() {
    assert_eq!(find_function("i").map(|f| f.name), Some("I"));
    assert!(is_reserved_name("v") && is_reserved_name("i") && is_reserved_name("pi"));
    assert!(find_function("Abs").is_none());
    assert!(!is_reserved_name("Time"));
}

#[test]
fn an_assignment_shifts_all_offsets_to_the_whole_text() {
    // "  y = a + 2M": y at 2, a at 6, M at 11.
    let (r, target, at) = parse_assignment("  y = a + 2M");
    assert!(r.ok, "{}", r.error);
    assert_eq!((target.as_str(), at), ("y", 2));
    assert_eq!(uses(&r), vec![(UseKind::Name, "a", 6, 0)]);
    assert_eq!(r.mega_warnings, vec![11]);

    let (r, target, at) = parse_assignment("  y = a + ");
    assert_eq!((target.as_str(), at), ("y", 2));
    assert_eq!(
        (r.err_pos, r.error.as_str()),
        (10, "expression ends too early")
    );
}

#[test]
fn an_assignment_without_a_value_is_an_empty_expression() {
    let (r, target, _) = parse_assignment("x =  ");
    assert_eq!(target, "x");
    // The value starts behind the `=` at offset 2.
    assert_eq!(
        (r.ok, r.err_pos, r.error.as_str()),
        (false, 3, "empty expression")
    );
}

#[test]
fn an_assignment_needs_a_name_and_one_equals_sign() {
    for (text, pos) in [("= 1", 0), ("1x = 2", 0), ("  x", 2), ("x + 1", 0), ("", 0)] {
        let (r, target, at) = parse_assignment(text);
        assert_eq!(
            (r.ok, r.err_pos, r.error.as_str(), target.as_str(), at),
            (
                false,
                pos,
                "an action must have the form `variable = expression`",
                "",
                0
            ),
            "{text:?}"
        );
    }
}
