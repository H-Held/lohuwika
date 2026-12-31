// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise keys (SPEC section 12) and state limits of signals.

use super::noise_type_keys;
use crate::part::testing::{changed, changed_in, errors, one_error, valid};

const NOISE: &str = include_str!("../../../../../library/tests/valid/noise_white.toml");
const ESD: &str = include_str!("../../../../../library/tests/valid/noise_esd.toml");
const STATE_MACHINE: &str =
    include_str!("../../../../../library/tests/valid/state_machine_full.toml");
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
fn a_time_constant_must_be_positive() {
    valid(&signal("tau = \"1 ns\""));
    one_error(
        &signal("tau = 0"),
        "E0033",
        "`tau` of signal `x` must be positive",
    );
}

/// `PART` as a load with one branch of the keys `keys`.
fn load(keys: &str) -> String {
    changed(
        "kind = \"primitive\"\nelement = \"R\"\nnodes = [\"p\", \"n\"]\n\
         params = { r = \"{resistance}\" }\n",
        &format!(
            "kind = \"load\"\n[[model.branches]]\nname = \"b\"\nnodes = [\"p\", \"n\"]\n\
             {keys}\n"
        ),
    )
}

#[test]
fn only_a_power_branch_has_a_minimal_voltage() {
    let branch = |quantity: &str| {
        load(&format!(
            "mode = \"fixed\"\nquantity = \"{quantity}\"\nvalue = 1\nv_min = 1"
        ))
    };
    valid(&branch("power"));
    for quantity in ["current", "resistance"] {
        let message =
            format!("key `v_min` is not allowed for branch `b` with quantity `{quantity}`");
        one_error(&branch(quantity), "E0004", &message);
    }
}

#[test]
fn a_minimal_voltage_must_be_positive() {
    let branch = |v_min: &str| {
        load(&format!(
            "mode = \"fixed\"\nquantity = \"power\"\nvalue = 1\nv_min = {v_min}"
        ))
    };
    valid(&branch("\"1 mV\""));
    one_error(
        &branch("0"),
        "E0033",
        "`v_min` of branch `b` must be positive",
    );
}

#[test]
fn a_state_machine_branch_needs_a_state_machine() {
    valid(STATE_MACHINE);
    one_error(
        &load("mode = \"state_machine\"\nvalue = 1"),
        "E0005",
        "branch `b` uses mode `state_machine`, but [model.state_machine] is missing",
    );
}

#[test]
fn a_noise_value_is_not_negative() {
    let density = |v: &str| changed_in(NOISE, "\"10 nV/sqrt(Hz)\"", v);
    valid(&density("0"));
    one_error(
        &density("-1"),
        "E0033",
        "`density` in [model.noise] is negative",
    );
}

#[test]
fn a_noise_source_repeats_at_least_once() {
    let count = |n: u32| changed_in(ESD, "count = 3", &format!("count = {n}"));
    valid(&count(1));
    one_error(
        &count(0),
        "E0033",
        "`count` in [model.noise] must be at least 1",
    );
}
