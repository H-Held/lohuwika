// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! SPICE expressions: parser, name resolution, constant folding, flat tape and evaluation.
//!
//! Pipeline: [`parse_expression`] -> [`resolve`] (parameters, node and device names) ->
//! [`fold`] -> [`compile`] -> [`evaluate`] for `f64`, `DoubleDouble` (reference values)
//! or `Dual<N>` (exact gradients). Semantics follow ngspice B sources (port of the former
//! C++ `spice_expr`; details in the module docs and tests of this crate).

mod curve;
mod format;
mod func;
mod number;
pub(crate) mod parse;
mod tape;
mod tree;

pub use curve::CurveTable;
pub use format::fmt_g17;
pub use func::known_functions;
pub use lohuwika_core::expr::{evaluate, ExprScalar};
pub use lohuwika_core::expr::{ControlKind, ControlRef, Instr, OpCode, Tape, TapeCurve};
pub use lohuwika_core::expr::{TAPE_MAX_REGISTERS, TAPE_MAX_STACK};
pub use number::parse_spice_number;
pub use parse::parse_expression;
pub use tape::{compile, CompileOptions};
pub use tree::{
    evaluate_constant, fold, resolve, to_string, ExprError, ExprKind, ExprNode, ExprPtr, Resolver,
    DDT, DDT_OUTSIDE,
};
pub(crate) use tree::{node, number};

/// Parse `text`, resolve parameters with `param` and evaluate to a number. A plain number
/// (with suffix) is returned directly. Voltages, currents and `time` are errors.
///
/// ```
/// use lohuwika_spice::expr::evaluate_parameter_expression;
/// let v = evaluate_parameter_expression("{1/fsw-2n}", |n| (n == "fsw").then_some(400e3)).unwrap();
/// assert!((v - (1.0 / 400e3 - 2e-9)).abs() < 1e-18);
/// ```
///
/// # Errors
/// Any [`ExprError`] from parsing, resolution or evaluation.
pub fn evaluate_parameter_expression(
    text: &str,
    param: impl Fn(&str) -> Option<f64>,
) -> Result<f64, ExprError> {
    if let Some(v) = parse_spice_number(crate::lexer::trim(text)) {
        return Ok(v);
    }
    let r = Resolver {
        param: Some(Box::new(move |n: &str| param(n))),
        constant_only: true,
        ..Default::default()
    };
    evaluate_constant(&resolve(&parse_expression(text)?, &r)?)
}
