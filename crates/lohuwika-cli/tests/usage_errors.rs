// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#003: usage errors without a test elsewhere.

use crate::support;

use support::cli;

/// Exit 2, nothing on standard output, exactly this text.
fn refused(args: &[&str], text: &str) {
    let r = cli(args);
    assert_eq!((r.code, r.out.as_str()), (2, ""), "{args:?}");
    assert_eq!(
        r.err,
        format!("lohuwika: error: {text}\nRun 'lohuwika --help' for usage.\n"),
        "{args:?}"
    );
}

#[test]
fn seed_needs_a_whole_number_and_monte_carlo() {
    let number = "--seed needs a whole number from 0 to 2^64 - 1";
    for bad in ["-1", "1.5", "x", "", "18446744073709551616"] {
        refused(&["run", "--mc", "2", "--seed", bad, "x.cir"], number);
    }
    refused(&["run", "x.cir", "--mc", "2", "--seed"], number);
    refused(&["run", "--seed", "1", "x.cir"], "--seed needs --mc");
}

#[test]
fn cache_command_knows_info_and_clear() {
    let needs = "cache needs info or clear, and at most a netlist";
    refused(&["cache"], needs);
    refused(&["cache", "info", "a.cir", "b.cir"], needs);
    refused(
        &["cache", "drop"],
        "unknown cache command 'drop'; known: info, clear",
    );
}
