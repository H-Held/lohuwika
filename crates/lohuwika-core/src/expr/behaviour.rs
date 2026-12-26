// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Behavioural source functions from tapes, with exact gradients (the closure API of
//! [`Circuit`](crate::sim::circuit::Circuit)).

use crate::dual::{make_variables, Dual};
use crate::sim::circuit::{Behaviour, BehaviourGrad, MAX_DUAL_CONTROLS};

use super::{evaluate, Tape};

/// `f(v)` of a tape on plain values.
/// ```
/// use lohuwika_core::expr::{value, ControlKind, ControlRef, Instr, OpCode, Tape};
/// // v(a) * v(a)
/// let i = |op, arg| Instr { op, arg };
/// let tape = Tape {
///     code: vec![i(OpCode::Control, 0), i(OpCode::Control, 0), i(OpCode::Mul, 0)],
///     controls: vec![ControlRef { kind: ControlKind::Node, name: "a".into() }],
///     max_stack: 2,
///     ..Tape::default()
/// };
/// assert_eq!(value(tape)(&[3.0]), 9.0);
/// ```
#[must_use]
pub fn value(tape: Tape) -> Behaviour {
    Box::new(move |v: &[f64]| evaluate(&tape, v))
}

/// Exact gradient of a tape with `controls` control values (dual numbers); `None` when there
/// are no controls or more than [`MAX_DUAL_CONTROLS`] (the circuit then uses differences).
/// ```
/// use lohuwika_core::expr::{gradient, ControlKind, ControlRef, Instr, OpCode, Tape};
/// // v(a) * v(a)
/// let i = |op, arg| Instr { op, arg };
/// let tape = Tape {
///     code: vec![i(OpCode::Control, 0), i(OpCode::Control, 0), i(OpCode::Mul, 0)],
///     controls: vec![ControlRef { kind: ControlKind::Node, name: "a".into() }],
///     max_stack: 2,
///     ..Tape::default()
/// };
/// let mut slope = [0.0];
/// assert_eq!(gradient(tape, 1).unwrap()(&[3.0], &mut slope), 9.0);
/// assert_eq!(slope, [6.0]);
/// ```
#[must_use]
pub fn gradient(tape: Tape, controls: usize) -> Option<BehaviourGrad> {
    match controls {
        1 => Some(dual::<1>(tape)),
        2 => Some(dual::<2>(tape)),
        3 => Some(dual::<3>(tape)),
        4 => Some(dual::<4>(tape)),
        5 => Some(dual::<5>(tape)),
        6 => Some(dual::<6>(tape)),
        7 => Some(dual::<7>(tape)),
        8 => Some(dual::<8>(tape)),
        _ => None,
    }
}

/// Gradient function for `K` controls: seeds `K` dual variables and copies the partials.
fn dual<const K: usize>(tape: Tape) -> BehaviourGrad {
    debug_assert!(K <= MAX_DUAL_CONTROLS);
    Box::new(move |x: &[f64], g: &mut [f64]| -> f64 {
        let vars: [Dual<K>; K] = make_variables::<K>(x);
        let r = evaluate(&tape, vars.as_slice());
        g[..K].copy_from_slice(&r.d);
        r.v
    })
}

/// Exact gradient of a tape with more than [`MAX_DUAL_CONTROLS`] controls, for the small-signal
/// analysis only (LoHuWiKa#065): the transient keeps its differences. `None`: [`gradient`] has
/// one, or there are no controls.
/// ```
/// use lohuwika_core::expr::{wide_gradient, ControlKind, ControlRef, Instr, OpCode, Tape};
/// // v(a) * v(a)
/// let i = |op, arg| Instr { op, arg };
/// let tape = Tape {
///     code: vec![i(OpCode::Control, 0), i(OpCode::Control, 0), i(OpCode::Mul, 0)],
///     controls: vec![ControlRef { kind: ControlKind::Node, name: "a".into() }],
///     max_stack: 2,
///     ..Tape::default()
/// };
/// // One control: `gradient` has the exact one.
/// assert!(wide_gradient(&tape).is_none());
/// ```
#[must_use]
pub fn wide_gradient(tape: &Tape) -> Option<BehaviourGrad> {
    const K: usize = MAX_DUAL_CONTROLS;
    if tape.controls.len() <= K {
        return None;
    }
    let tape = tape.clone();
    Some(Box::new(move |x: &[f64], g: &mut [f64]| -> f64 {
        let mut value = 0.0;
        // K controls per evaluation, the others are constant.
        for (first, slopes) in (0..).step_by(K).zip(g.chunks_mut(K)) {
            let mut vars: Vec<Dual<K>> = x.iter().map(|&x| Dual::constant(x)).collect();
            for (k, var) in vars[first..].iter_mut().take(K).enumerate() {
                var.d[k] = 1.0;
            }
            let r = evaluate(&tape, &vars);
            slopes.copy_from_slice(&r.d[..slopes.len()]);
            value = r.v;
        }
        value
    }))
}
