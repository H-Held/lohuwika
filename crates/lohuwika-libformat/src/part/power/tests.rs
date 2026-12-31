// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Limits of `[power]`, `[[power_states]]` and `[[peaks]]` (SPEC section 13.5).

use crate::part::testing::{one_error, valid, with};

const STATE: &str = "[[power_states]]\ndomain = \"d\"\nstate = \"run\"\ncurrent_a = 0.001\n";

/// `PART` as format 0.2 with `[power]`, one state and `tail`.
fn power(nodes: &str, tail: &str) -> String {
    with(&format!("[power]\nnodes = [{nodes}]\n{STATE}{tail}")).replacen(
        "format_version = \"0.1\"",
        "format_version = \"0.2\"",
        1,
    )
}

fn good(tail: &str) -> String {
    power("\"p\", \"n\"", tail)
}

fn peak(keys: &str) -> String {
    good(&format!("[[peaks]]\npeak_a = 0.1\n{keys}\n"))
}

#[test]
fn the_nodes_are_two_different_pins() {
    valid(&good(""));
    for (nodes, code, message) in [
        ("\"p\"", "E0042", "`nodes` in [power] needs 2 pins, found 1"),
        (
            "\"p\", \"p\"",
            "E0042",
            "`nodes` in [power] needs 2 different pins, found `p` twice",
        ),
        ("\"p\", \"x\"", "E0040", "unknown pin `x` in [power]"),
    ] {
        one_error(&power(nodes, ""), code, message);
    }
}

#[test]
fn a_domain_has_each_state_once_and_one_default() {
    let second = |state: &str, default: bool| {
        format!(
            "default = true\n[[power_states]]\ndomain = \"d\"\nstate = \"{state}\"\n\
             current_a = 0\ndefault = {default}\n"
        )
    };
    valid(&good(&second("sleep", false)));
    one_error(
        &good(&second("run", false)),
        "E0013",
        "state `run` of domain `d` given twice",
    );
    one_error(
        &good(&second("sleep", true)),
        "E0013",
        "domain `d` has two default states",
    );
}

#[test]
fn a_state_name_has_at_most_32_bytes() {
    let state = |n: usize| {
        format!(
            "[[power_states]]\ndomain = \"d\"\nstate = \"{}\"\ncurrent_a = 0\n",
            "s".repeat(n)
        )
    };
    valid(&good(&state(32)));
    for n in [0, 33] {
        one_error(
            &good(&state(n)),
            "E0012",
            "`state` in [[power_states]] must have 1 to 32 bytes",
        );
    }
}

#[test]
fn a_burst_has_1_to_10000_peaks() {
    let burst = |n: u32| peak(&format!("shape = \"burst\"\nwidth_s = 1\ncount = {n}"));
    for n in [1, 10_000] {
        valid(&burst(n));
    }
    for n in [0, 10_001] {
        one_error(
            &burst(n),
            "E0033",
            "`count` in [[peaks]] must be from 1 to 10000",
        );
    }
    one_error(
        &peak("shape = \"burst\"\nwidth_s = 1"),
        "E0005",
        "missing required key `count` in [[peaks]] with shape `burst`",
    );
    one_error(
        &peak("shape = \"pulse\"\nwidth_s = 1\ncount = 2"),
        "E0004",
        "key `count` is not allowed in [[peaks]] with shape `pulse`",
    );
}

#[test]
fn a_peak_lasts_at_least_one_nanosecond_each() {
    let short = "`width_s` in [[peaks]] must be at least 1 ns per peak";
    valid(&peak("shape = \"pulse\"\nwidth_s = 1e-9"));
    one_error(&peak("shape = \"pulse\"\nwidth_s = 0.9e-9"), "E0033", short);
    valid(&peak("shape = \"burst\"\ncount = 10\nwidth_s = 1.1e-8"));
    one_error(
        &peak("shape = \"burst\"\ncount = 10\nwidth_s = 9e-9"),
        "E0033",
        short,
    );
}

#[test]
fn a_peak_ends_before_the_next_one_starts() {
    // 0.5 s at 2 Hz fill the period exactly.
    valid(&peak("shape = \"pulse\"\nwidth_s = 0.5\nrepetition_hz = 2"));
    one_error(
        &peak("shape = \"pulse\"\nwidth_s = 0.5\nrepetition_hz = 2.5"),
        "E0033",
        "`width_s` in [[peaks]] is longer than the time between two peaks",
    );
}

#[test]
fn a_peak_of_a_state_names_domain_and_state_of_an_entry() {
    let pulse = "shape = \"pulse\"\nwidth_s = 1\n";
    valid(&peak(&format!("{pulse}domain = \"d\"\nstate = \"run\"")));
    one_error(
        &peak(&format!("{pulse}domain = \"d\"\nstate = \"off\"")),
        "E0100",
        "no `[[power_states]]` entry `d` / `off`",
    );
    one_error(
        &peak(&format!("{pulse}domain = \"d\"")),
        "E0005",
        "missing key `state` in [[peaks]] with `domain`",
    );
    one_error(
        &peak(&format!("{pulse}state = \"run\"")),
        "E0005",
        "missing key `domain` in [[peaks]] with `state`",
    );
}

#[test]
fn states_and_peaks_need_the_power_table() {
    let text = with(STATE).replacen("format_version = \"0.1\"", "format_version = \"0.2\"", 1);
    one_error(
        &text,
        "E0005",
        "`[[power_states]]` and `[[peaks]]` need the table `[power]`",
    );
}
