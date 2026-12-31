// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[drives]]`: limits of the default and the result columns (SPEC section 6.3).

use crate::part::testing::{changed, errors, one_error, valid};

const STATE_MACHINE: &str =
    include_str!("../../../../../library/tests/valid/state_machine_full.toml");

/// `PART` in format 0.2 with a drive of the keys `keys`.
fn drive(keys: &str) -> String {
    let base = changed("format_version = \"0.1\"", "format_version = \"0.2\"");
    format!("{base}\n[[drives]]\nunit = \"V\"\n{keys}\n")
}

#[test]
fn the_default_may_sit_on_a_limit() {
    valid(&drive("name = \"x\"\ndefault = 0\nmin = 0\nmax = 10"));
    valid(&drive("name = \"x\"\ndefault = 10\nmin = 0\nmax = 10"));
    valid(&drive("name = \"x\"\ndefault = 5\nmin = 5\nmax = 5"));
}

#[test]
fn a_missing_limit_is_shown_as_infinite() {
    one_error(
        &drive("name = \"x\"\ndefault = -1\nmin = 0"),
        "E0033",
        "`default` (-1) of drive `x` is outside [0, inf]",
    );
    one_error(
        &drive("name = \"x\"\ndefault = 11\nmax = 10"),
        "E0033",
        "`default` (11) of drive `x` is outside [-inf, 10]",
    );
}

#[test]
fn two_drives_cannot_share_a_name() {
    one_error(
        &drive("name = \"x\"\ndefault = 0\n[[drives]]\nunit = \"V\"\nname = \"x\"\ndefault = 0"),
        "E0013",
        "name `x` is already used by a drive",
    );
}

#[test]
fn a_drive_may_not_take_the_column_of_a_branch_or_of_the_state() {
    let with = |name: &str| {
        let base = STATE_MACHINE.replace("format_version = \"0.1\"", "format_version = \"0.2\"");
        format!("{base}\n[[drives]]\nname = \"{name}\"\nunit = \"V\"\ndefault = 0\n")
    };
    valid(&with("level"));
    one_error(
        &with("supply"),
        "E0013",
        "name `supply` is already used by a branch",
    );
    one_error(
        &with("state"),
        "E0013",
        "name `state` is already used by the state of the state machine",
    );
    // Without a state machine `state` is free.
    assert_eq!(errors(&drive("name = \"state\"\ndefault = 0")), []);
}
