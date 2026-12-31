// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise keys (SPEC section 12) and state limits of signals.

use super::noise_type_keys;
use crate::part::testing::{changed_in, errors, one_error, valid};

const NOISE: &str = include_str!("../../../../../library/tests/valid/noise_white.toml");
const OUTPUTS: &str = include_str!("../../../../../library/tests/valid/behavioral_outputs.toml");

#[test]
fn every_noise_type_has_its_own_required_keys() {
    // SPEC section 12.
    for (ty, keys) in [
        ("white", &["density", "bandwidth"][..]),
        ("pink", &["density", "f_min", "f_max"]),
        ("burst", &["amplitude", "rate", "duration"]),
        ("ripple", &["amplitude", "frequency"]),
        ("esd", &["peak", "rise_time", "decay_time"]),
    ] {
        assert_eq!(noise_type_keys(ty).map(|k| k.0), Some(keys), "{ty}");
    }
    assert_eq!(noise_type_keys("brown"), None);
}

#[test]
fn a_noise_source_without_a_required_key_is_rejected() {
    valid(NOISE);
    let text = NOISE.replace("\r\n", "\n");
    let line = text
        .lines()
        .find(|l| l.starts_with("bandwidth ="))
        .expect("bandwidth");
    let errors = errors(&changed_in(NOISE, &format!("{line}\n"), ""));
    assert_eq!(
        errors[0],
        (
            "E0005".into(),
            "noise type `white` needs `bandwidth` in [model.noise]".into()
        )
    );
}

/// The outputs fixture as format 0.2 with one signal.
fn signal(keys: &str) -> String {
    let text = changed_in(
        OUTPUTS,
        "format_version = \"0.1\"",
        "format_version = \"0.2\"",
    );
    format!("{text}\n[[model.signals]]\nname = \"x\"\nexpr = \"1\"\n{keys}\n")
}

#[test]
fn a_signal_with_a_time_constant_takes_ordered_limits() {
    valid(&signal("tau = 1e-3\nmin = 2\nmax = 2"));
    one_error(
        &signal("tau = 1e-3\nmin = 3\nmax = 2"),
        "E0034",
        "`min` of signal `x` is above its `max`",
    );
}

#[test]
fn a_limit_without_time_constant_has_no_state_to_limit() {
    one_error(
        &signal("max = 2"),
        "E0004",
        "`max` of signal `x` needs `tau`: there is no state to limit",
    );
}

#[test]
fn a_time_constant_must_be_positive() {
    valid(&signal("tau = \"1 ns\""));
    one_error(
        &signal("tau = 0"),
        "E0033",
        "`tau` of signal `x` must be positive",
    );
}
