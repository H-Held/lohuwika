// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: circuits, devices and regressions. One module per file of `tests/`.

#[path = "../../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
#[path = "../support/part_file.rs"]
mod part_file;
#[path = "../support/mod.rs"]
mod support;

#[path = "../coupled_inductor.rs"]
mod coupled_inductor;
#[path = "../diode_nbv.rs"]
mod diode_nbv;
#[path = "../esp32_power.rs"]
mod esp32_power;
#[path = "../generic_targets.rs"]
mod generic_targets;
#[path = "../netlist_k_f.rs"]
mod netlist_k_f;
#[path = "../opamp_limits.rs"]
mod opamp_limits;
#[path = "../pin_current.rs"]
mod pin_current;
#[path = "../power.rs"]
mod power;
#[path = "../regress_160.rs"]
mod regress_160;
#[path = "../regress_223.rs"]
mod regress_223;
#[path = "../regress_224.rs"]
mod regress_224;
#[path = "../regress_252.rs"]
mod regress_252;
#[path = "../regress_281.rs"]
mod regress_281;
#[path = "../regress_325.rs"]
mod regress_325;
#[path = "../regress_330.rs"]
mod regress_330;
#[path = "../short_on_line.rs"]
mod short_on_line;
#[path = "../signal_state_limit.rs"]
mod signal_state_limit;
#[path = "../spi_clock_sources.rs"]
mod spi_clock_sources;
