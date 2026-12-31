// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit tests of the flattener.

use super::*;
use crate::netlist::{read_spice_text, ReadOptions};

fn net(body: &str) -> FlatNetlist {
    let deck = read_spice_text(
        &format!("t\n{body}\n"),
        ".",
        "x.cir",
        &ReadOptions::default(),
    );
    flatten(&deck, &FlattenOptions::default())
}

fn reasons(n: &FlatNetlist) -> Vec<&str> {
    n.report.iter().map(|r| r.reason.as_str()).collect()
}

#[test]
fn a_keyed_expression_splits_at_the_first_equals_sign() {
    let got = keyed_expression("b1 a 0 v = v(a)==1", 6);
    assert_eq!(got, Some(("v".to_owned(), "v(a)==1".to_owned())));
}

#[test]
fn a_keyed_expression_needs_a_key_an_equals_sign_and_a_value() {
    for text in ["", "v", "v 12", "=1", "v=", "v=  "] {
        assert_eq!(keyed_expression(text, 0), None, "'{text}'");
    }
}

#[test]
fn only_a_braced_value_of_a_tran_or_dc_measurement_is_a_signal_expression() {
    let at = |line: &str| measured_expression(&tokenize_line(line));
    assert_eq!(at(".meas tran x max {v(a)}"), Some(4));
    assert_eq!(at(".measure dc x find {v(a)} at=1"), Some(4));
    for line in [
        ".meas ac x max {v(a)}",
        ".meas tran x when {v(a)}",
        ".meas tran x max v(a)",
        ".print tran x max {v(a)}",
        ".meas tran",
    ] {
        assert_eq!(at(line), None, "{line}");
    }
}

#[test]
fn switches_are_taken_off_outside_of_braces_and_quotes() {
    // `+b` and `-d` look like switches, but stand inside a brace and a quote.
    let (rest, switches) = split_switches("x1 a p={1 +b +c} q='c -d e' +fast -slow_2");
    assert_eq!(rest.trim_end(), "x1 a p={1 +b +c} q='c -d e'");
    assert_eq!(
        switches,
        [("fast".to_owned(), true), ("slow_2".to_owned(), false)]
    );
}

#[test]
fn a_signed_number_or_a_lone_sign_is_no_switch() {
    let text = "x1 a -1 + -2x +a.b";
    assert_eq!(split_switches(text), (text.to_owned(), Vec::new()));
}

#[test]
fn a_parameter_may_use_a_later_one() {
    let n = net(".param a={b*2} b=3\nr1 x 0 {a}");
    assert_eq!(n.elements[0].args, ["6"]);
    assert!(n.report.is_empty());
}

#[test]
fn a_parameter_cycle_reports_each_name() {
    let n = net(".param a={b} b={a}");
    let got: Vec<(&str, &str)> = n
        .report
        .iter()
        .map(|r| (r.feature.as_str(), r.reason.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (".param a", "unknown name 'b'"),
            (".param b", "unknown name 'a'")
        ]
    );
}

#[test]
fn the_first_of_two_equal_instance_parameters_wins() {
    let n = net(".subckt s a params: v=1\nr1 a 0 {v}\n.ends\nx1 p s v=2 v=3");
    assert_eq!(n.elements[0].args, ["2"]);
}

#[test]
fn a_name_used_twice_is_reported() {
    let n = net("r1 a 0 1\nr1 b 0 1");
    assert_eq!(reasons(&n), ["duplicate element name after flattening"]);
    assert_eq!(n.report[0].line, 3);
}

#[test]
fn the_temperature_line_sets_temper_for_the_parameters() {
    let n = net(".param r={temper*2}\nr1 a 0 {r}\n.temp 50");
    assert_eq!(
        (n.temperature, n.elements[0].args[0].as_str()),
        (Some(50.0), "100")
    );
}

#[test]
fn a_temperature_at_or_below_absolute_zero_is_not_taken() {
    // Absolute zero is -273.15 degC.
    for text in ["-273.15", "-300"] {
        assert_eq!(net(&format!(".temp {text}")).temperature, None, "{text}");
    }
    assert_eq!(net(".temp -273.1").temperature, Some(-273.1));
}

#[test]
fn a_stimulus_keeps_its_case_and_evaluates_braces_outside_of_quotes() {
    let n = net(".param a=2\n.stim X1 File \"D{a}\" {2*a} {a");
    assert_eq!(n.directives[0].tokens[1], " X1 File \"D{a}\" 4 {a");
    assert!(n.report.is_empty());
}

#[test]
fn two_instances_of_one_name_are_reported() {
    // An empty subcircuit, so that only the instance names can collide.
    let n = net(".subckt s a\n.ends\nx1 p s\nx1 q s");
    assert_eq!(reasons(&n), ["duplicate instance name after flattening"]);
    assert_eq!(n.report[0].line, 5);
    assert!(net(".subckt s a\n.ends\nx1 p s\nx2 q s").report.is_empty());
}

#[test]
fn two_library_parts_of_one_name_are_reported() {
    let cards = |second: &str| {
        let text = format!("t\nx1 a 0 some_part\n{second} b 0 some_part\n");
        let deck = read_spice_text(&text, ".", "x.cir", &ReadOptions::default());
        crate::netlist::flatten_with_parts(&deck, &FlattenOptions::default())
    };
    let n = cards("x1");
    assert_eq!(reasons(&n), ["duplicate instance name after flattening"]);
    assert_eq!(n.report[0].line, 3);
    assert!(cards("x2").report.is_empty());
}
