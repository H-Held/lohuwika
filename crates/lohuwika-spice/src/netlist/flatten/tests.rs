// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit tests of the flattener.

use super::*;
use crate::netlist::{read_spice_text, ReadOptions};

fn net_with(body: &str, max_depth: usize) -> FlatNetlist {
    let deck = read_spice_text(
        &format!("t\n{body}\n"),
        ".",
        "x.cir",
        &ReadOptions::default(),
    );
    flatten(&deck, &FlattenOptions { max_depth })
}

fn net(body: &str) -> FlatNetlist {
    net_with(body, 50)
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
    for text in ["", "v", "v 1", "=1", "v=", "v=  "] {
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
    let (rest, switches) = split_switches("x1 a p={1 +b} q='c -d' +fast -slow_2");
    assert_eq!(rest.trim_end(), "x1 a p={1 +b} q='c -d'");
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
fn the_nesting_limit_counts_the_instances() {
    let body = ".subckt in a\nr1 a 0 1\n.ends\n.subckt out a\nx2 a in\n.ends\nx1 p out";
    // Two instances below the top level.
    assert_eq!(net_with(body, 2).elements[0].name, "r.x1.x2.r1");
    let n = net_with(body, 1);
    assert!(n.elements.is_empty());
    assert_eq!(reasons(&n), ["nesting depth exceeded"]);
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
fn a_temperature_that_depends_on_itself_is_reported() {
    let n = net(".temp {temper+1}");
    assert_eq!(reasons(&n), ["the value depends on the temperature itself"]);
}

#[test]
fn a_stimulus_keeps_its_case_and_evaluates_braces_outside_of_quotes() {
    let n = net(".param a=2\n.stim X1 File \"D{a}\" {2*a} {a");
    assert_eq!(n.directives[0].tokens[1], " X1 File \"D{a}\" 4 {a");
    assert!(n.report.is_empty());
}

#[test]
fn a_controlled_source_in_poly_form_is_refused() {
    let n = net("e1 a 0 poly(1) b 0 1\nf1 a 0 poly(1) v1 1");
    assert_eq!(reasons(&n), ["form not supported", "form not supported"]);
    assert_eq!(n.report[0].feature, "e poly");
    assert_eq!(n.report[1].feature, "f poly");
}
