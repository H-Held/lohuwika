// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[tests]]`: probe units, waveforms and points (SPEC section 14).

use super::{probe_unit, source_unit};
use crate::part::testing::{changed, one_error, valid};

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
