// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Test program: analyses (.op, .dc, .ac family). One module per file of `tests/`.

#[path = "../support/small_signal.rs"]
mod small_signal;
#[path = "../support/mod.rs"]
mod support;

#[path = "../dc_sweep.rs"]
mod dc_sweep;
#[path = "../emi.rs"]
mod emi;
#[path = "../fft.rs"]
mod fft;
#[path = "../harmonic_balance.rs"]
mod harmonic_balance;
#[path = "../ic.rs"]
mod ic;
#[path = "../laplace.rs"]
mod laplace;
#[path = "../loop_gain.rs"]
mod loop_gain;
#[path = "../noise_analysis.rs"]
mod noise_analysis;
#[path = "../op.rs"]
mod op;
#[path = "../op_inductor.rs"]
mod op_inductor;
#[path = "../op_small_current.rs"]
mod op_small_current;
#[path = "../pole_zero.rs"]
mod pole_zero;
