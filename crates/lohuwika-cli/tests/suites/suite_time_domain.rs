// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: transient and steady state methods. One module per file of `tests/`.

#[path = "../support/mod.rs"]
mod support;

#[path = "../charge.rs"]
mod charge;
#[path = "../fast_drift.rs"]
mod fast_drift;
#[path = "../fast_mode.rs"]
mod fast_mode;
#[path = "../fixed_step_ramp.rs"]
mod fixed_step_ramp;
#[path = "../fixed_step_small_currents.rs"]
mod fixed_step_small_currents;
#[path = "../formula_loops.rs"]
mod formula_loops;
#[path = "../gear_pulse.rs"]
mod gear_pulse;
#[path = "../linexact.rs"]
mod linexact;
#[path = "../newton_last_attempt.rs"]
mod newton_last_attempt;
#[path = "../period_cache.rs"]
mod period_cache;
#[path = "../reduce.rs"]
mod reduce;
#[path = "../shooting_auto.rs"]
mod shooting_auto;
#[path = "../steady.rs"]
mod steady;
#[path = "../temperature.rs"]
mod temperature;
