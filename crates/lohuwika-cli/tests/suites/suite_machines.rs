// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: motors, sources and controls. One module per file of `tests/`.

#[path = "../support/balance.rs"]
mod balance;
#[path = "../support/part_file.rs"]
mod part_file;
#[path = "../support/mod.rs"]
mod support;

#[path = "../generator.rs"]
mod generator;
#[path = "../lab_supply.rs"]
mod lab_supply;
#[path = "../led_lamp_pot.rs"]
mod led_lamp_pot;
#[path = "../motor_induction.rs"]
mod motor_induction;
#[path = "../motor_stepper.rs"]
mod motor_stepper;
#[path = "../motors.rs"]
mod motors;
#[path = "../relay_button.rs"]
mod relay_button;
#[path = "../servo.rs"]
mod servo;
#[path = "../solar_panel.rs"]
mod solar_panel;
#[path = "../sources.rs"]
mod sources;
#[path = "../wind.rs"]
mod wind;
