// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Expressions of signals in `.meas` lines (LoHuWiKa#220): `{v(a,b)*i(v1)}`.

use super::{Probe, Sig};
use crate::expr::{to_string, ExprKind, ExprPtr, ExprScalar};

/// Postfix operation.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Op {
    Const(f64),
    /// Index into [`Formula::sigs`].
    Sig(usize),
    Neg,
    Abs,
    Sqrt,
    Add,
    Sub,
    Mul,
    Div,
    Pow,
}

/// An expression of signals and numbers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Formula {
    ops: Vec<Op>,
    /// Every signal once, in the order of the text.
    pub sigs: Vec<Sig>,
}

/// Exponents of volt and ampere; `None`: no common unit.
type Dimension = Option<(f64, f64)>;

impl Formula {
    /// From a parsed expression whose parameters are numbers.
    ///
    /// # Errors
    /// The reason when it holds anything but `v(..)`, `i(..)`, numbers, `+ - * / ^`, `abs` and
    /// `sqrt`, or no signal.
    pub(crate) fn new(e: &ExprPtr) -> Result<Self, String> {
        let mut f = Self {
            ops: Vec::new(),
            sigs: Vec::new(),
        };
        // Without recursion: a long sum is a deep tree. `None`: the operands are done.
        let mut todo: Vec<(&ExprPtr, Option<Op>)> = vec![(e, None)];
        while let Some((n, ready)) = todo.pop() {
            if let Some(op) = ready {
                f.ops.push(op);
                continue;
            }
            let op = match &n.kind {
                ExprKind::Number(v) => {
                    f.ops.push(Op::Const(*v));
                    continue;
                }
                ExprKind::Voltage { name, name2 } => {
                    let nets = std::iter::once(name).chain(name2).cloned().collect();
                    f.signal(true, nets);
                    continue;
                }
                ExprKind::Current(name) => {
                    f.signal(false, vec![name.clone()]);
                    continue;
                }
                ExprKind::Unary("+") => {
                    todo.push((&n.args[0], None));
                    continue;
                }
                ExprKind::Unary("-") => Op::Neg,
                ExprKind::Binary("+") => Op::Add,
                ExprKind::Binary("-") => Op::Sub,
                ExprKind::Binary("*") => Op::Mul,
                ExprKind::Binary("/") => Op::Div,
                ExprKind::Binary("**") => Op::Pow,
                ExprKind::Call(name) if name == "abs" && n.args.len() == 1 => Op::Abs,
                ExprKind::Call(name) if name == "sqrt" && n.args.len() == 1 => Op::Sqrt,
                _ => {
                    return Err(format!(
                        "'{}' not possible in an expression (only v(..), i(..), numbers, \
                         + - * / ^, abs, sqrt)",
                        to_string(n)
                    ))
                }
            };
            todo.push((n, Some(op)));
            todo.extend(n.args.iter().rev().map(|a| (a, None)));
        }
        if f.sigs.is_empty() {
            return Err("expression without v(..) or i(..)".to_owned());
        }
        Ok(f)
    }

    /// Whether it holds a division: all others never divide by zero.
    pub(super) fn divides(&self) -> bool {
        self.ops.contains(&Op::Div)
    }

    fn signal(&mut self, volts: bool, nets: Vec<String>) {
        let c = if volts { 'v' } else { 'i' };
        let text = format!("{c}({})", nets.join(","));
        let k = self.sigs.iter().position(|s| s.text == text);
        let k = k.unwrap_or_else(|| {
            self.sigs.push(Sig {
                text,
                volts,
                nets,
                probe: Probe::Unresolved,
            });
            self.sigs.len() - 1
        });
        self.ops.push(Op::Sig(k));
    }

    /// Run the operations on a stack of `T`.
    fn fold<T: Copy>(
        &self,
        leaf: impl Fn(Op) -> T,
        mut one: impl FnMut(Op, T) -> T,
        mut two: impl FnMut(Op, T, T) -> T,
    ) -> T {
        let mut stack: Vec<T> = Vec::with_capacity(8);
        for &op in &self.ops {
            let v = match op {
                Op::Const(_) | Op::Sig(_) => leaf(op),
                Op::Neg | Op::Abs | Op::Sqrt => {
                    let a = stack.pop().expect("operand");
                    one(op, a)
                }
                _ => {
                    let b = stack.pop().expect("operand");
                    let a = stack.pop().expect("operand");
                    two(op, a, b)
                }
            };
            stack.push(v);
        }
        stack.pop().expect("value")
    }

    /// Value with the signal values `signal`, and whether it divides by zero.
    pub(super) fn value(&self, signal: impl Fn(&Probe) -> f64) -> (f64, bool) {
        let mut zero = false;
        let v = self.fold(
            |op| match op {
                Op::Sig(k) => signal(&self.sigs[k].probe),
                Op::Const(v) => v,
                _ => f64::NAN,
            },
            |op, a| match op {
                Op::Neg => -a,
                Op::Abs => a.abs(),
                _ => a.sqrt(),
            },
            |op, a, b| match op {
                Op::Add => a + b,
                Op::Sub => a - b,
                Op::Mul => a * b,
                Op::Div => {
                    zero |= b == 0.0;
                    a / b
                }
                // As in B sources: |a|^b.
                _ => a.powabs(b),
            },
        );
        // `-0` becomes `0`: `max` may return either of the two.
        (v + 0.0, zero)
    }

    /// Unit of the value: `V`, `A`, `W`, `Ohm`, or `-` for all others and for sums of different
    /// units.
    pub(crate) fn unit(&self) -> &'static str {
        // The second value: the number itself, for the exponent of `^`.
        type Known = (Dimension, Option<f64>);
        let (d, _) = self.fold::<Known>(
            |op| match op {
                Op::Sig(k) if self.sigs[k].volts => (Some((1.0, 0.0)), None),
                Op::Sig(_) => (Some((0.0, 1.0)), None),
                Op::Const(v) => (Some((0.0, 0.0)), Some(v)),
                _ => (None, None),
            },
            |op, (d, v)| match op {
                Op::Neg => (d, v.map(|v| -v)),
                Op::Abs => (d, None),
                _ => (d.map(|(a, b)| (a / 2.0, b / 2.0)), None),
            },
            |op, (a, _), (b, n)| {
                let d = match op {
                    Op::Add | Op::Sub => a.filter(|_| a == b),
                    Op::Mul => a.zip(b).map(|(a, b)| (a.0 + b.0, a.1 + b.1)),
                    Op::Div => a.zip(b).map(|(a, b)| (a.0 - b.0, a.1 - b.1)),
                    _ => a.zip(n).map(|(a, n)| (a.0 * n, a.1 * n)),
                };
                (d, None)
            },
        );
        match d {
            Some((1.0, 0.0)) => "V",
            Some((0.0, 1.0)) => "A",
            Some((1.0, 1.0)) => "W",
            Some((1.0, -1.0)) => "Ohm",
            _ => "-",
        }
    }
}

/// Finds the first sample with a division by zero among the samples a window `[from, to]`
/// uses: the last one at or before `from`, those inside, the first one after `to`.
#[derive(Debug, Clone)]
pub(super) struct ZeroSearch {
    from: f64,
    to: f64,
    /// Time of the sample before.
    last: Option<f64>,
    /// Division by zero in the sample before; it counts when the next one is after `from`.
    open: Option<f64>,
    found: Option<f64>,
}

impl ZeroSearch {
    pub(super) fn new(from: f64, to: f64) -> Self {
        Self {
            from,
            to,
            last: None,
            open: None,
            found: None,
        }
    }

    pub(super) fn feed(&mut self, time: f64, zero: bool) {
        if self.found.is_some() || self.last.is_some_and(|t| t > self.to) {
            return;
        }
        if time > self.from {
            self.found = self.open;
        }
        self.open = zero.then_some(time);
        self.last = Some(time);
    }

    /// The reason text of the measurement, if there is one.
    pub(super) fn finish(&self) -> Option<String> {
        let t = self.found.or(self.open)?;
        // 6 significant digits, without an exponent.
        let t = format!("{t:.5e}").parse().unwrap_or(t);
        Some(format!("{ZERO}: division by zero at t={t}"))
    }
}

/// Code of a division by zero in a measurement.
const ZERO: &str = "E0530";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::parse_expression;

    fn formula(text: &str) -> Result<Formula, String> {
        Formula::new(&parse_expression(text).expect("syntax"))
    }

    #[test]
    fn values_follow_the_rules_of_arithmetic() {
        // v(a) = 3, v(b,c) = -4, i(r1) = 0.5.
        for (text, want) in [
            ("{v(a)-v(b,c)-1}", 6.0),
            ("{v(a)*v(b,c)/i(r1)}", -24.0),
            ("{-v(a)+2*i(r1)}", -2.0),
            ("{sqrt(v(a)^2+v(b,c)^2)}", 5.0),
            ("{abs(v(b,c))*(v(a)-1)}", 8.0),
            ("{+v(a)}", 3.0),
        ] {
            let mut f = formula(text).expect(text);
            for s in &mut f.sigs {
                let k = ["v(a)", "v(b,c)", "i(r1)"]
                    .iter()
                    .position(|n| *n == s.text);
                s.probe = Probe::Column(k.expect("known signal"));
            }
            let (v, zero) = f.value(|p| match p {
                Probe::Column(k) => [3.0, -4.0, 0.5][*k],
                _ => f64::NAN,
            });
            assert!((v - want).abs() < 1e-14 && !zero, "{text}: {v}");
        }
        let f = formula("{1/(1/v(a))}").expect("valid");
        assert!(f.value(|_| 0.0).1);
        assert!(!f.value(|_| 2.0).1);
    }

    #[test]
    fn zero_has_no_sign() {
        let f = formula("-v(a)").expect("formula");
        assert_eq!(f.value(|_| 0.0).0.to_bits(), 0.0_f64.to_bits());
        assert_eq!(f.value(|_| 1.0).0.to_bits(), (-1.0_f64).to_bits());
    }

    #[test]
    fn signals_appear_once() {
        let f = formula("{v(a)*i(v1)+v(a)*v(a,b)}").expect("valid");
        let names: Vec<&str> = f.sigs.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(names, ["v(a)", "i(v1)", "v(a,b)"]);
    }

    #[test]
    fn units_of_products_and_sums() {
        for (text, want) in [
            ("{2*v(a)}", "V"),
            ("{-i(r1)/2}", "A"),
            ("{v(a)*i(r1)+3*i(r1)*v(b)}", "W"),
            ("{v(a)/i(r1)}", "Ohm"),
            ("{sqrt(v(a)^2+v(b)^2)}", "V"),
            ("{v(a)^2/(v(b)/i(r1))}", "W"),
            ("{v(a)+i(r1)}", "-"),
            ("{v(a)+1}", "-"),
            ("{v(a)/v(b)}", "-"),
            ("{v(a)^v(b)}", "-"),
        ] {
            assert_eq!(formula(text).expect(text).unit(), want, "{text}");
        }
    }

    #[test]
    fn other_functions_and_expressions_without_a_signal_are_refused() {
        let only =
            "not possible in an expression (only v(..), i(..), numbers, + - * / ^, abs, sqrt)";
        assert_eq!(formula("{sin(v(a))}"), Err(format!("'sin(v(a))' {only}")));
        assert!(formula("{v(a) > 1 ? 1 : 0}").is_err_and(|e| e.ends_with(only)));
        assert_eq!(
            formula("{2*3}"),
            Err("expression without v(..) or i(..)".to_owned())
        );
    }

    #[test]
    fn a_long_sum_needs_no_recursion() {
        let text = format!("{{v(a){}}}", "+v(a)".repeat(150));
        assert_eq!(
            formula(&text).expect("valid").value(|_| 1.0),
            (151.0, false)
        );
    }

    #[test]
    fn only_samples_the_window_uses_count() {
        let search = |zeros: [bool; 5], from: f64, to: f64| {
            let mut z = ZeroSearch::new(from, to);
            for (k, zero) in zeros.into_iter().enumerate() {
                z.feed(k as f64, zero);
            }
            z.finish()
        };
        let at = |t: &str| Some(format!("E0530: division by zero at t={t}"));
        let first = [true, false, false, false, true];
        assert_eq!(search(first, 0.0, 4.0), at("0"));
        assert_eq!(search(first, 0.5, 2.0), at("0"));
        assert_eq!(search(first, 1.0, 2.5), None);
        assert_eq!(search(first, 1.0, 3.5), at("4"));
        assert_eq!(search([false; 5], 0.0, 4.0), None);
        assert_eq!(search([false, true, true, false, false], 0.5, 3.0), at("1"));
    }
}
