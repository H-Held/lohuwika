// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: import, communication and protocol. One module per file of `tests/`.

#[path = "../../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
#[path = "../support/mod.rs"]
mod support;

#[path = "../comm.rs"]
mod comm;
#[path = "../cosim_pin_modes.rs"]
mod cosim_pin_modes;
#[path = "../import_asc.rs"]
mod import_asc;
#[path = "../import_kicad.rs"]
mod import_kicad;
#[path = "../power_monitor.rs"]
mod power_monitor;
#[path = "../power_monitor_i2c.rs"]
mod power_monitor_i2c;
#[path = "../power_monitor_spi.rs"]
mod power_monitor_spi;
#[path = "../protocol_draft.rs"]
mod protocol_draft;
#[path = "../protocol_endpoint_error.rs"]
mod protocol_endpoint_error;
#[path = "../protocol_pin_modes.rs"]
mod protocol_pin_modes;
#[path = "../protocol_uart.rs"]
mod protocol_uart;
