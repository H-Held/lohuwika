// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Names and calls in expressions (SPEC sections 15.2 and 15.3).

use super::Scope;
use crate::diag::{Diagnostics, Loc};
use crate::part::checker::{ExprKind, PartChecker, PendingExpr};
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

/// `(code, column, message, hint)` of the expression `text`, which starts in column 1.
fn resolve(text: &str, kind: ExprKind, scope: &Scope) -> Vec<(String, usize, String, String)> {
    let mut diags = Diagnostics::new();
    let mut checker = PartChecker::new("part.toml", "part.toml", &mut diags);
    let pending = PendingExpr {
        text: text.to_owned(),
        loc: Loc::new("part.toml", 1, 1),
        kind,
        what: "`x`".to_owned(),
    };
    checker.resolve(&pending, scope);
    let items = diags.items().iter();
    items
        .map(|i| (i.code.clone(), i.loc.col, i.message.clone(), i.hint.clone()))
        .collect()
}

/// A parameter `gain`, a variable `count`, a curve `iv`, a state `on` and an input `clk`.
fn scope(has_sm: bool) -> Scope {
    let names = |n: &str| [n.to_owned()].into();
    Scope {
        values: [("gain", "parameter"), ("count", "variable")]
            .map(|(n, k)| (n.to_owned(), k.to_owned()))
            .into(),
        curves: names("iv"),
        states: names("on"),
        inputs: names("clk"),
        has_sm,
        ..Scope::default()
    }
}

/// The only message of `text`: code, column and message.
fn only(text: &str, kind: ExprKind, has_sm: bool) -> (String, usize, String) {
    let mut all = resolve(text, kind, &scope(has_sm));
    assert_eq!(all.len(), 1, "{text}: {all:?}");
    let (code, col, message, _) = all.remove(0);
    (code, col, message)
}

fn want(code: &str, col: usize, message: &str) -> (String, usize, String) {
    (code.to_owned(), col, message.to_owned())
}

#[test]
fn a_curve_is_called_with_one_argument() {
    assert_eq!(resolve("iv(gain)", ExprKind::Normal, &scope(false)), []);
    assert_eq!(
        only("1 + iv(1, 2)", ExprKind::Normal, false),
        want("E0082", 5, "curve `iv` takes 1 argument, found 2")
    );
    assert_eq!(
        only("iv()", ExprKind::Normal, false),
        want("E0082", 1, "curve `iv` takes 1 argument, found 0")
    );
}

#[test]
fn hints_say_what_a_misused_name_is() {
    let hint = |text: &str| resolve(text, ExprKind::Normal, &scope(false))[0].3.clone();
    assert_eq!(hint("iv + 1"), "`iv` is a curve; call it as `iv(x)`");
    assert_eq!(hint("gain(1)"), "`gain` is a parameter, not a function");
}

#[test]
fn an_action_assigns_a_variable() {
    assert_eq!(
        resolve("count = count + gain", ExprKind::Action, &scope(true)),
        []
    );
    assert_eq!(
        only("gain = 1", ExprKind::Action, true),
        want("E0081", 1, "`gain` in `x` is not a state machine variable")
    );
}

#[test]
fn functions_of_one_place_are_refused_elsewhere() {
    assert_eq!(resolve("rising(clk)", ExprKind::Edge, &scope(true)), []);
    assert_eq!(resolve("ddt(gain)", ExprKind::Branch, &scope(false)), []);
    assert_eq!(
        only("ddt(gain)", ExprKind::Normal, false),
        want("E0082", 1, "`ddt()` in `x` is not allowed")
    );
    assert_eq!(
        only("falling(clk)", ExprKind::Normal, true),
        want(
            "E0082",
            1,
            "`falling()` can only be used in `on` of a transition"
        )
    );
}

#[test]
fn inputs_and_states_are_declared() {
    assert_eq!(resolve("in_state(on)", ExprKind::Normal, &scope(true)), []);
    assert_eq!(
        only("rising(gain)", ExprKind::Edge, true),
        want("E0081", 8, "`gain` in `x` is not a state machine input")
    );
    assert_eq!(
        only("in_state(off)", ExprKind::Normal, true),
        want("E0100", 10, "unknown state `off` in `x`")
    );
    // Without a state machine only that is reported, not also the unknown state.
    assert_eq!(
        only("in_state(off)", ExprKind::Normal, false),
        want("E0082", 1, "`in_state()` in `x` needs a state machine")
    );
}
