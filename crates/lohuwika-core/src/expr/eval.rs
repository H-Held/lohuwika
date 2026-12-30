// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tape evaluation, generic over the number type.

use crate::dual::{Dual, Scalar};
use crate::ext::{ln10, DoubleDouble};

use super::tape::{OpCode, Tape, TAPE_MAX_REGISTERS, TAPE_MAX_STACK};

/// Number types the expression evaluator runs on: [`Scalar`] plus the operations whose
/// semantics differ from the plain functions (`|x|^y` with zero derivative at `x = 0`
/// for [`Dual`], and `ln 10` at full precision).
pub trait ExprScalar: Scalar + PartialEq + PartialOrd {
    /// `|self|^y` (C++ `detail::powabs`).
    fn powabs(self, y: Self) -> Self {
        self.abs().pow(y)
    }
    /// `|self|^c` for a constant exponent (C++ `detail::powabsc`).
    fn powabsc(self, c: f64) -> Self {
        self.abs().powf(c)
    }
    /// Value `f` of a function of `self` with the slope `df`.
    fn with_slope(self, f: f64, _df: f64) -> Self {
        Self::from(f)
    }
    /// `ln 10` in this type (the divisor of `log10`).
    fn ln10() -> Self {
        Self::from(core::f64::consts::LN_10)
    }
}

impl ExprScalar for f64 {}

impl ExprScalar for DoubleDouble {
    fn ln10() -> Self {
        ln10()
    }
}

impl<const N: usize> ExprScalar for Dual<N> {
    fn powabs(self, y: Self) -> Self {
        // d/dy term is 0 at x = 0 (no log(0)); d/dx term is defined at x = 0 for y = 1.
        let ax = self.v.abs();
        let f = lohuwika_math::powf(ax, y.v);
        let sx = if self.v < 0.0 { -1.0 } else { 1.0 };
        let dx = if ax > 0.0 {
            y.v * f / ax * sx
        } else if y.v == 1.0 {
            sx
        } else {
            0.0
        };
        let dy = if ax > 0.0 {
            f * lohuwika_math::ln(ax)
        } else {
            0.0
        };
        let mut r = Dual::constant(f);
        for i in 0..N {
            r.d[i] = dx * self.d[i] + dy * y.d[i];
        }
        r
    }
    fn powabsc(self, c: f64) -> Self {
        let ax = self.v.abs();
        let f = lohuwika_math::powf(ax, c);
        let sx = if self.v < 0.0 { -1.0 } else { 1.0 };
        let df = if ax > 0.0 {
            c * f / ax * sx
        } else if c == 1.0 {
            sx
        } else {
            0.0
        };
        self.with_slope(f, df)
    }
    fn with_slope(self, f: f64, df: f64) -> Self {
        crate::dual::chain(&self, f, df)
    }
    fn ln10() -> Self {
        Self::from(core::f64::consts::LN_10)
    }
}

/// Evaluate a tape.
///
/// `controls[k]` is the value of `tape.controls[k]`; the slice must be at least
/// `tape.controls.len()` long (for constant tapes an empty slice is enough).
///
/// ```
/// use lohuwika_core::expr::{evaluate, ControlKind, ControlRef, Instr, OpCode, Tape};
/// // 2 * v(a) + 1
/// let i = |op, arg| Instr { op, arg };
/// let t = Tape {
///     code: vec![i(OpCode::Const, 0), i(OpCode::Control, 0), i(OpCode::Mul, 0),
///                i(OpCode::Const, 1), i(OpCode::Add, 0)],
///     constants: vec![2.0, 1.0],
///     controls: vec![ControlRef { kind: ControlKind::Node, name: "a".into() }],
///     max_stack: 2,
///     ..Tape::default()
/// };
/// assert_eq!(evaluate::<f64>(&t, &[3.0]), 7.0);
/// ```
///
/// # Panics
/// Panics when `controls` is shorter than `tape.controls`, which is a programming error
/// (the caller must pass one value per control).
pub fn evaluate<T: ExprScalar>(t: &Tape, controls: &[T]) -> T {
    // Stack and registers are fixed arrays (no heap per call). Slots are initialised to
    // zero; the compiler guarantees that every slot read was written first.
    let mut s = [T::from(0.0); TAPE_MAX_STACK];
    let mut reg = [T::from(0.0); TAPE_MAX_REGISTERS];
    // Number of values on the stack; the top is s[sp - 1].
    let mut sp = 0usize;
    for in_ in &t.code {
        let arg = in_.arg as usize;
        match in_.op {
            OpCode::Const => {
                s[sp] = T::from(t.constants[arg]);
                sp += 1;
            }
            OpCode::Control => {
                s[sp] = controls[arg];
                sp += 1;
            }
            OpCode::Load => {
                s[sp] = reg[arg];
                sp += 1;
            }
            OpCode::Store => reg[arg] = s[sp - 1],
            OpCode::Neg => s[sp - 1] = -s[sp - 1],
            OpCode::Not => {
                s[sp - 1] = T::from(if s[sp - 1].value() == 0.0 { 1.0 } else { 0.0 });
            }
            OpCode::Add => binary(&mut s, &mut sp, |a, b| a + b),
            OpCode::Sub => binary(&mut s, &mut sp, |a, b| a - b),
            OpCode::Mul => binary(&mut s, &mut sp, |a, b| a * b),
            OpCode::Div => binary(&mut s, &mut sp, |a, b| a / b),
            OpCode::Lt => binary(&mut s, &mut sp, |a, b| flag(a < b)),
            OpCode::Le => binary(&mut s, &mut sp, |a, b| flag(a <= b)),
            OpCode::Gt => binary(&mut s, &mut sp, |a, b| flag(a > b)),
            OpCode::Ge => binary(&mut s, &mut sp, |a, b| flag(a >= b)),
            OpCode::Eq => binary(&mut s, &mut sp, |a, b| flag(a == b)),
            OpCode::Ne => binary(&mut s, &mut sp, |a, b| flag(a != b)),
            OpCode::And => binary(&mut s, &mut sp, |a, b| {
                flag(a.value() != 0.0 && b.value() != 0.0)
            }),
            OpCode::Or => binary(&mut s, &mut sp, |a, b| {
                flag(a.value() != 0.0 || b.value() != 0.0)
            }),
            OpCode::Pow => binary(&mut s, &mut sp, |a, b| a.powabs(b)),
            OpCode::Pwr => binary(&mut s, &mut sp, |a, b| {
                if a.value() < 0.0 {
                    -a.powabs(b)
                } else {
                    a.powabs(b)
                }
            }),
            OpCode::Min => binary(&mut s, &mut sp, |a, b| if b < a { b } else { a }),
            OpCode::Max => binary(&mut s, &mut sp, |a, b| if a < b { b } else { a }),
            OpCode::Select => {
                let c = s[sp - 3];
                let (a, b) = (s[sp - 2], s[sp - 1]);
                s[sp - 3] = if c.value() != 0.0 { a } else { b };
                sp -= 2;
            }
            OpCode::Limit => {
                let (x, lo, hi) = (s[sp - 3], s[sp - 2], s[sp - 1]);
                s[sp - 3] = if x < lo {
                    lo
                } else if hi < x {
                    hi
                } else {
                    x
                };
                sp -= 2;
            }
            OpCode::Curve => {
                let x = s[sp - 1];
                let (f, df) = t.curves[arg].at(x.value());
                s[sp - 1] = x.with_slope(f, df);
            }
            OpCode::PowC => s[sp - 1] = s[sp - 1].powabsc(t.constants[arg]),
            OpCode::PwrC => {
                let x = s[sp - 1];
                let c = t.constants[arg];
                s[sp - 1] = if x.value() < 0.0 {
                    -x.powabsc(c)
                } else {
                    x.powabsc(c)
                };
            }
            OpCode::Sqr => s[sp - 1] = s[sp - 1] * s[sp - 1],
            OpCode::Abs => {
                let x = s[sp - 1];
                s[sp - 1] = if x.value() < 0.0 { -x } else { x };
            }
            OpCode::Sqrt => s[sp - 1] = s[sp - 1].sqrt(),
            OpCode::Exp => s[sp - 1] = s[sp - 1].exp(),
            OpCode::Ln => s[sp - 1] = s[sp - 1].ln(),
            OpCode::Log10 => s[sp - 1] = s[sp - 1].ln() / T::ln10(),
            OpCode::Tanh => s[sp - 1] = s[sp - 1].tanh(),
            OpCode::Sin => s[sp - 1] = s[sp - 1].sin(),
            OpCode::Cos => s[sp - 1] = s[sp - 1].cos(),
            OpCode::Tan => {
                let x = s[sp - 1];
                s[sp - 1] = x.sin() / x.cos();
            }
            OpCode::Atan => s[sp - 1] = s[sp - 1].atan(),
            OpCode::Sinh => s[sp - 1] = s[sp - 1].sinh(),
            OpCode::Cosh => s[sp - 1] = s[sp - 1].cosh(),
            OpCode::Floor => s[sp - 1] = s[sp - 1].floor(),
            OpCode::Ceil => s[sp - 1] = s[sp - 1].ceil(),
            OpCode::Step => s[sp - 1] = s[sp - 1].ustep(0.5),
            OpCode::Sgn => {
                let v = s[sp - 1].value();
                s[sp - 1] = T::from(if v > 0.0 {
                    1.0
                } else if v < 0.0 {
                    -1.0
                } else {
                    0.0
                });
            }
            OpCode::Uramp => {
                if s[sp - 1].value().is_nan() || s[sp - 1].value() <= 0.0 {
                    s[sp - 1] = T::from(0.0);
                }
            }
        }
    }
    s[0]
}

/// Apply a binary operation to the two top values (`a` below `b`).
fn binary<T: Copy>(s: &mut [T], sp: &mut usize, f: impl FnOnce(T, T) -> T) {
    let b = s[*sp - 1];
    let a = s[*sp - 2];
    s[*sp - 2] = f(a, b);
    *sp -= 1;
}

/// 1 or 0 as a value of the evaluator's number type.
fn flag<T: ExprScalar>(c: bool) -> T {
    T::from(if c { 1.0 } else { 0.0 })
}
