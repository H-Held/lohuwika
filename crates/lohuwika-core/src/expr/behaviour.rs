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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{ControlKind, ControlRef, Instr, OpCode};

    /// `sum of k * x_k^2 (k = 1..=n) + x_1 * x_n`.
    fn tape(n: u16) -> Tape {
        let op = |op, arg: u16| Instr {
            op,
            arg: arg.into(),
        };
        let mut code = Vec::new();
        for k in 0..n {
            code.extend([op(OpCode::Control, k), op(OpCode::Control, k)]);
            code.extend([op(OpCode::Mul, 0), op(OpCode::Const, k), op(OpCode::Mul, 0)]);
            if k > 0 {
                code.push(op(OpCode::Add, 0));
            }
        }
        code.extend([op(OpCode::Control, 0), op(OpCode::Control, n - 1)]);
        code.extend([op(OpCode::Mul, 0), op(OpCode::Add, 0)]);
        Tape {
            code,
            constants: (1..=n).map(f64::from).collect(),
            controls: (0..n)
                .map(|k| ControlRef {
                    kind: ControlKind::Node,
                    name: format!("n{k}"),
                })
                .collect(),
            max_stack: 3,
            ..Tape::default()
        }
    }

    #[test]
    fn eight_controls_are_not_wide() {
        assert!(wide_gradient(&tape(8)).is_none());
        assert!(gradient(tape(8), 8).is_some());
    }

    #[test]
    fn nine_controls_have_the_exact_derivative_of_each() {
        assert!(gradient(tape(9), 9).is_none());
        let wide = wide_gradient(&tape(9)).expect("wide");
        // x_k = k: the value is the sum of the cubes 45^2 = 2025 and x_1 x_9 = 9.
        let x: Vec<f64> = (1..=9).map(f64::from).collect();
        let mut g = [f64::NAN; 9];
        // Small integers: exact in f64.
        assert_eq!(wide(&x, &mut g), 2034.0);
        // 2 k x_k = 2 k^2, plus x_9 = 9 for the first and x_1 = 1 for the ninth.
        let want = [11.0, 8.0, 18.0, 32.0, 50.0, 72.0, 98.0, 128.0, 163.0];
        assert_eq!(g, want);
    }
}
