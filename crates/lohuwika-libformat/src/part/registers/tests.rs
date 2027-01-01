// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[registers]`: the edges of its limits (SPEC section 9.6).

use crate::part::testing::{changed_in, one_error, valid};

const PART: &str =
    include_str!("../../../../../library/parts/generic_power_monitor_20bit_i2c.toml");

#[test]
fn a_register_id_is_not_negative() {
    one_error(
        &changed_in(PART, "device_id = 0x2281", "device_id = -1"),
        "E0033",
        "`device_id` of [registers] must be from 0 to 65535",
    );
}

#[test]
fn the_output_time_may_equal_the_hold_time() {
    // `t_hd_dat` is 10 ns.
    valid(&changed_in(PART, "t_out = \"100 ns\"", "t_out = \"10 ns\""));
}
