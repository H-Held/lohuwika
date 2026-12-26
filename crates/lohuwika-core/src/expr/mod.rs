// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Formulas of behavioural sources as a flat tape, and its evaluation for `f64`,
//! `DoubleDouble` (reference values) or `Dual<N>` (exact gradients).
//!
//! `lohuwika-spice` parses and compiles formulas into a [`Tape`]
//! (LoHuWiKa#192, decision 163 option A). [`Circuit::behavioural_current_tape`] and
//! [`Circuit::behavioural_voltage_tape`] take it; the compiled solver then evaluates the
//! formula in its own loops with the same bits as [`evaluate`].
//!
//! [`Circuit::behavioural_current_tape`]: crate::sim::circuit::Circuit::behavioural_current_tape
//! [`Circuit::behavioural_voltage_tape`]: crate::sim::circuit::Circuit::behavioural_voltage_tape

mod behaviour;
mod eval;
mod tape;

pub use behaviour::{gradient, value, wide_gradient};
pub use eval::{evaluate, ExprScalar};
pub use tape::{ControlKind, ControlRef, Instr, OpCode, Tape, TapeCurve};
pub use tape::{TAPE_MAX_REGISTERS, TAPE_MAX_STACK};
