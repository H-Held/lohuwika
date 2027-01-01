// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[tests]]`: probe units, waveforms and points (SPEC section 14).

use super::{probe_unit, source_unit};
use crate::part::testing::{changed, changed_in, one_error, valid};

#[test]
fn only_a_single_voltage_or_current_has_a_unit() {
    for (probe, unit) in [
        ("V(a)", "V"),
        ("v(a, b)", "V"),
        (" I ( r1 ) ", "A"),
        ("i(p)", "A"),
    ] {
        assert_eq!(probe_unit(probe), Some(unit), "{probe}");
    }
    for probe in ["V(a)-V(b)", "V(a)*2", "P(r1)", "abs(V(a))", "V", "", "µ"] {
        assert_eq!(probe_unit(probe), None, "{probe}");
    }
    assert_eq!(source_unit("current"), Some("A"));
    assert_eq!(source_unit("power"), None);
}

/// `PART` with the second stimulus (ground of `n`) given by `keys`.
fn stimulus(keys: &str) -> String {
    changed("waveform = \"dc\"\nvalue = 0\n", &format!("{keys}\n"))
}

fn sine(frequency: &str) -> String {
    stimulus(&format!(
        "waveform = \"sin\"\noffset = 0\namplitude = 0\nfrequency = {frequency}"
    ))
}

#[test]
fn a_sine_needs_a_positive_frequency() {
    valid(&sine("1"));
    one_error(
        &sine("0"),
        "E0033",
        "`frequency` in stimulus `vn` of test `smoke` must be positive",
    );
}

#[test]
fn the_times_of_points_strictly_increase() {
    let pwl = |points: &str| stimulus(&format!("waveform = \"pwl\"\npoints = {points}"));
    valid(&pwl("[[-1, 0], [0, 1]]"));
    one_error(
        &pwl("[[0, 0], [0, 1]]"),
        "E0092",
        "time points of `points` in stimulus `vn` of test `smoke` are not strictly increasing",
    );
    one_error(
        &pwl("[[0, 0], [1]]"),
        "E0006",
        "each entry of `points` in stimulus `vn` of test `smoke` must be [time, value] with two \
         numbers",
    );
}

#[test]
fn a_waveform_takes_only_its_own_keys() {
    one_error(
        &stimulus("waveform = \"dc\"\nvalue = 0\nperiod = 1"),
        "E0004",
        "key `period` is not used with waveform `dc` in stimulus `vn` of test `smoke`",
    );
    one_error(
        &stimulus("waveform = \"dc\""),
        "E0005",
        "missing required key `value` in stimulus `vn` of test `smoke` (waveform `dc`)",
    );
}

#[test]
fn a_stimulus_connects_two_nodes_with_its_own_name() {
    one_error(
        &changed("nodes = [\"n\", \"0\"]", "nodes = [\"n\"]"),
        "E0042",
        "stimulus `vn` of test `smoke` needs 2 nodes, found 1",
    );
    one_error(
        &changed("name = \"vn\"", "name = \"v1\""),
        "E0013",
        "name `v1` is used twice in test `smoke`",
    );
}

const PARAMETERS: &str =
    include_str!("../../../../../library/tests/valid/parameters_all_types.toml");
const FEATURES: &str = include_str!("../../../../../library/tests/valid/features_requires.toml");

const EXPECT: &str = "probe = \"I(p)\"\nmin = \"-1 A\"\nmax = \"1 A\"";

/// `PART` with the analysis lines `test` and the expectation lines `expect`.
fn bench(test: &str, expect: &str) -> String {
    let text = changed("analysis = \"op\"", test);
    changed_in(&text, EXPECT, expect)
}

const TRAN: &str = "analysis = \"tran\"\nstop = \"1 ms\"";

#[test]
fn an_analysis_takes_only_its_own_keys() {
    valid(&bench(TRAN, EXPECT));
    for (test, code, message) in [
        (
            "analysis = \"tran\"",
            "E0005",
            "missing required key `stop` in test `smoke` (analysis `tran`)",
        ),
        (
            "analysis = \"dc\"",
            "E0005",
            "missing required key `sweep` in test `smoke` (analysis `dc`)",
        ),
        (
            "analysis = \"op\"\nstop = 1",
            "E0004",
            "key `stop` is not used with analysis `op` in test `smoke`",
        ),
        (
            "analysis = \"tran\"\nstop = 0",
            "E0033",
            "`stop` of test `smoke` must be positive",
        ),
        (
            "analysis = \"tran\"\nstop = 1\nstep = 0",
            "E0033",
            "`step` of test `smoke` must be positive",
        ),
    ] {
        one_error(&bench(test, EXPECT), code, message);
    }
}

const ENTRY: &str = "[[tests.expect]] entry 1 of test `smoke`";

#[test]
fn an_expectation_has_exactly_one_form() {
    for (keys, message) in [
        ("", "has no expected result"),
        (
            "value = 1\nmax = 1",
            "mixes `value`, `min`/`max` and `file`",
        ),
    ] {
        let expect = format!("probe = \"I(p)\"\n{keys}");
        let message = format!("{ENTRY} {message}");
        one_error(&bench("analysis = \"op\"", &expect), "E0072", &message);
    }
}

#[test]
fn keys_of_a_form_need_that_form() {
    for (key, needs) in [
        ("at = 0", "value"),
        ("column = \"x\"", "file"),
        ("unit = \"A\"", "file"),
    ] {
        let name = key.split(' ').next().expect("key");
        let message = format!("key `{name}` is only used together with `{needs}` in {ENTRY}");
        let expect = format!("{EXPECT}\n{key}");
        one_error(&bench(TRAN, &expect), "E0004", &message);
    }
}

#[test]
fn a_tolerance_may_be_zero_but_not_negative() {
    let expect = |tol: &str| format!("probe = \"I(p)\"\nvalue = 1\n{tol}");
    let op = "analysis = \"op\"";
    valid(&bench(op, &expect("abs_tol = 0")));
    valid(&bench(op, &expect("rel_tol = 0")));
    for key in ["abs_tol", "rel_tol"] {
        let message = format!("`{key}` in {ENTRY} is negative");
        one_error(
            &bench(op, &expect(&format!("{key} = -1"))),
            "E0033",
            &message,
        );
    }
}

#[test]
fn a_time_lies_within_the_transient() {
    let at = |test: &str, at: &str| {
        bench(
            test,
            &format!("probe = \"I(p)\"\nvalue = 1\nabs_tol = 1\nat = {at}"),
        )
    };
    valid(&at(TRAN, "0"));
    valid(&at(TRAN, "\"1 ms\""));
    for (given, shown) in [("\"2 ms\"", "0.002"), ("-1", "-1")] {
        let message = format!("`at` ({shown} s) in {ENTRY} is outside the analysis 0 .. 0.001 s");
        one_error(&at(TRAN, given), "E0112", &message);
    }
    let message = format!("`at` in {ENTRY} has no meaning for analysis `op`");
    one_error(&at("analysis = \"op\"", "0"), "E0112", &message);
}

#[test]
fn a_value_lies_within_the_sweep() {
    let dc = "analysis = \"dc\"\nsweep = { stimulus = \"v1\", from = 1, to = 2, step = 0.5 }";
    let at = |at: &str| {
        bench(
            dc,
            &format!("probe = \"I(p)\"\nvalue = 1\nabs_tol = 1\nat = {at}"),
        )
    };
    valid(&at("1"));
    valid(&at("2"));
    let message = format!("`at` (0.5) in {ENTRY} is outside the sweep 1 .. 2");
    one_error(&at("0.5"), "E0112", &message);
}

#[test]
fn only_a_dc_analysis_has_a_sweep() {
    let sweep = "sweep = { stimulus = \"v1\", from = 0, to = 1, step = 0.5 }";
    valid(&bench(&format!("analysis = \"dc\"\n{sweep}"), EXPECT));
    one_error(
        &bench(&format!("analysis = \"op\"\n{sweep}"), EXPECT),
        "E0004",
        "key `sweep` is not used with analysis `op` in test `smoke`",
    );
}

#[test]
fn a_stimulus_connects_known_nodes() {
    one_error(
        &changed("nodes = [\"n\", \"0\"]", "nodes = [\"n\", \"x\"]"),
        "E0040",
        "unknown node `x` in stimulus `vn` of test `smoke`",
    );
}

#[test]
fn a_stimulus_name_starts_with_a_letter() {
    let named = |name: &str| changed("name = \"vn\"", &format!("name = \"{name}\""));
    valid(&named("v_2"));
    one_error(&named("2v"), "E0012", "stimulus name `2v` is not valid");
}

#[test]
fn a_test_parameter_has_the_type_of_its_parameter() {
    valid(PARAMETERS);
    for (from, to, message) in [
        (
            "resistance = \"10 kOhm\"",
            "resistance = true",
            "`resistance` must be a number or quantity, found a boolean",
        ),
        (
            "enabled = false",
            "enabled = 1",
            "`enabled` must be true or false, found an integer",
        ),
        (
            "label = \"R7\"",
            "label = 7",
            "`label` must be a string, found an integer",
        ),
        (
            "dielectric = \"c0g\"",
            "dielectric = 1",
            "`dielectric` must be a string, found an integer",
        ),
    ] {
        one_error(&changed_in(PARAMETERS, from, to), "E0006", message);
    }
}

#[test]
fn a_test_feature_switch_is_a_boolean() {
    valid(FEATURES);
    one_error(
        &changed_in(FEATURES, "leakage = false", "leakage = 0"),
        "E0006",
        "feature switch `leakage` must be true or false",
    );
}
