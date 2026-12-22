// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `E`/`G` with `laplace=H(s)` (LoHuWiKa#078, docs/api/laplace.md): H(s) as a quotient of two
//! polynomials, and its state equations as capacitors and controlled sources.

use lohuwika_core::sim::circuit::interference::format_g6;
use lohuwika_core::sim::circuit::{Behaviour, BehaviourGrad, Circuit};

use crate::expr::{evaluate_constant, number, to_string, ExprKind, ExprPtr};

/// Largest order.
const ORDER_MAX: usize = 20;
/// Orders above this are not even multiplied out.
const DEGREE_MAX: usize = 1000;

type Result<T> = std::result::Result<T, String>;

/// Polynomial in s: coefficients from s^0 on, without zeros at the end; empty: 0.
type Poly = Vec<f64>;

/// `n / d * exp(-s * delay)`
#[derive(Debug, Clone, PartialEq)]
struct Quotient {
    n: Poly,
    d: Poly,
    delay: Option<f64>,
}

impl Quotient {
    fn constant(v: f64) -> Self {
        Self {
            n: trimmed(vec![v]),
            d: vec![1.0],
            delay: None,
        }
    }

    /// The value when `s` does not appear.
    fn value(&self) -> Option<f64> {
        let plain = self.delay.is_none() && self.d.len() == 1 && self.n.len() <= 1;
        plain.then(|| self.n.first().copied().unwrap_or(0.0) / self.d[0])
    }
}

fn trimmed(mut p: Poly) -> Poly {
    while p.last() == Some(&0.0) {
        p.pop();
    }
    p
}

/// `a + sign * b`. A sum that is only rounding is 0, so that `0.1*s + 0.2*s - 0.3*s` has no order.
fn add(a: &[f64], b: &[f64], sign: f64) -> Poly {
    let at = |p: &[f64], k: usize| p.get(k).copied().unwrap_or(0.0);
    let sum = |k: usize| {
        let (x, y) = (at(a, k), sign * at(b, k));
        if (x + y).abs() <= 4.0 * f64::EPSILON * (x.abs() + y.abs()) {
            0.0
        } else {
            x + y
        }
    };
    trimmed((0..a.len().max(b.len())).map(sum).collect())
}

fn multiply(a: &[f64], b: &[f64]) -> Result<Poly> {
    if a.is_empty() || b.is_empty() {
        return Ok(Vec::new());
    }
    let order = a.len() + b.len() - 2;
    if order > DEGREE_MAX {
        return Err(too_large(order));
    }
    let mut out = vec![0.0; order + 1];
    for (i, &x) in a.iter().enumerate() {
        for (k, &y) in b.iter().enumerate() {
            let p = x * y;
            if !p.is_finite() || (p == 0.0 && x != 0.0 && y != 0.0) {
                return Err("E1124: laplace coefficients out of the number range".to_owned());
            }
            out[i + k] += p;
        }
    }
    Ok(trimmed(out))
}

fn too_large(order: usize) -> String {
    format!("E1123: laplace order {order}, limit {ORDER_MAX}")
}

const ZERO: &str = "E1122: laplace denominator is zero";

fn not_rational(e: &ExprPtr) -> String {
    let text = to_string(e).replace("**", "^").replace(' ', "");
    // One pair of brackets around the whole term goes.
    let inner = text.strip_prefix('(').and_then(|t| t.strip_suffix(')'));
    let closed = |t: &str| {
        let mut depth = 0;
        t.chars().all(|c| {
            depth += i32::from(c == '(') - i32::from(c == ')');
            depth >= 0
        })
    };
    let text = inner.filter(|t| closed(t)).unwrap_or(&text);
    format!("E1120: laplace expression is not a rational function of s: '{text}'")
}

/// `e` as a quotient. The parser limits the depth of the tree.
fn quotient(e: &ExprPtr) -> Result<Quotient> {
    match &e.kind {
        ExprKind::Number(v) if v.is_finite() => return Ok(Quotient::constant(*v)),
        ExprKind::Name(name) if name == "s" => {
            return Ok(Quotient {
                n: vec![0.0, 1.0],
                ..Quotient::constant(1.0)
            })
        }
        ExprKind::Unary(_) | ExprKind::Binary(_) | ExprKind::Call(_) => {}
        _ => return Err(not_rational(e)),
    }
    let args = e.args.iter().map(quotient).collect::<Result<Vec<_>>>()?;
    let quotient = match (&e.kind, &args[..]) {
        (ExprKind::Unary("+"), [a]) => a.clone(),
        (ExprKind::Unary("-"), [a]) => Quotient {
            n: a.n.iter().map(|c| -c).collect(),
            ..a.clone()
        },
        (ExprKind::Binary(op @ ("+" | "-")), [a, b]) => {
            let sign = if *op == "+" { 1.0 } else { -1.0 };
            if a.delay != b.delay && !a.n.is_empty() && !b.n.is_empty() {
                return Err(not_rational(e));
            }
            let delay = if a.n.is_empty() { b.delay } else { a.delay };
            if a.d == b.d {
                Quotient {
                    n: add(&a.n, &b.n, sign),
                    d: a.d.clone(),
                    delay,
                }
            } else {
                Quotient {
                    n: add(&multiply(&a.n, &b.d)?, &multiply(&b.n, &a.d)?, sign),
                    d: multiply(&a.d, &b.d)?,
                    delay,
                }
            }
        }
        (ExprKind::Binary("*"), [a, b]) => product(e, a, b)?,
        (ExprKind::Binary("/"), [a, b]) => {
            if b.n.is_empty() {
                return Err(ZERO.to_owned());
            }
            if b.delay.is_some() {
                return Err(not_rational(e));
            }
            let inverse = Quotient {
                n: b.d.clone(),
                d: b.n.clone(),
                delay: None,
            };
            product(e, a, &inverse)?
        }
        (ExprKind::Binary("**"), [a, b]) => power(e, a, b)?,
        (ExprKind::Call(name), [a]) if name == "exp" && a.value().is_none() => {
            // exp(-s*T): the argument is c1 s / d0 with a negative factor.
            match (&a.n[..], &a.d[..], a.delay) {
                (&[0.0, c], &[d], None) if c / d < 0.0 => Quotient {
                    delay: Some(-c / d),
                    ..Quotient::constant(1.0)
                },
                _ => return Err(not_rational(e)),
            }
        }
        _ => constant(e, &args)?,
    };
    Ok(quotient)
}

/// A function of numbers only.
fn constant(e: &ExprPtr, args: &[Quotient]) -> Result<Quotient> {
    let numbers = args.iter().map(|a| a.value().map(number));
    let Some(numbers) = numbers.collect::<Option<Vec<_>>>() else {
        return Err(not_rational(e));
    };
    match evaluate_constant(&crate::expr::node(e.kind.clone(), numbers)) {
        Ok(v) if v.is_finite() => Ok(Quotient::constant(v)),
        _ => Err(not_rational(e)),
    }
}

fn product(e: &ExprPtr, a: &Quotient, b: &Quotient) -> Result<Quotient> {
    if a.delay.is_some() && b.delay.is_some() {
        return Err(not_rational(e));
    }
    Ok(Quotient {
        n: multiply(&a.n, &b.n)?,
        d: multiply(&a.d, &b.d)?,
        delay: a.delay.or(b.delay),
    })
}

fn power(e: &ExprPtr, a: &Quotient, b: &Quotient) -> Result<Quotient> {
    if a.n.is_empty() && b.value().is_some_and(|p| p < 0.0) {
        return Err(ZERO.to_owned());
    }
    if a.value().is_some() && b.value().is_some() {
        return constant(e, &[a.clone(), b.clone()]);
    }
    let whole = b.value().filter(|p| p.fract() == 0.0 && a.delay.is_none());
    let Some(p) = whole else {
        return Err(not_rational(e));
    };
    let (n, d) = if p < 0.0 { (&a.d, &a.n) } else { (&a.n, &a.d) };
    let times = p.abs();
    let order = (n.len().max(d.len()) - 1) as f64 * times;
    if order > DEGREE_MAX as f64 {
        return Err(too_large(order as usize));
    }
    let mut out = Quotient::constant(1.0);
    for _ in 0..times as usize {
        out.n = multiply(&out.n, n)?;
        out.d = multiply(&out.d, d)?;
    }
    Ok(out)
}

/// H(s) = `n(p) / d(p) * exp(-s * delay)` with p = s / `w0`: `d` has the order `states` and the
/// highest coefficient 1, `n` as many coefficients as `d`.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Transfer {
    n: Poly,
    d: Poly,
    w0: f64,
    delay: Option<f64>,
}

impl Transfer {
    /// The transfer function `e`, else the message with its code.
    pub(super) fn new(e: &ExprPtr) -> Result<Self> {
        let Quotient { n, d, delay } = quotient(e)?;
        let Some((&top, _)) = d.split_last() else {
            return Err(ZERO.to_owned());
        };
        let order = d.len() - 1;
        if n.len() > d.len() {
            return Err(format!(
                "E1121: laplace numerator degree {} above denominator degree {order}",
                n.len() - 1
            ));
        }
        if order > ORDER_MAX {
            return Err(too_large(order));
        }
        // w0 = |a0 / aN|^(1/N); with poles at 0 the lowest coefficient that is not 0.
        let low = d.iter().position(|&c| c != 0.0).unwrap_or(order);
        let w0 = if low < order {
            let logs = lohuwika_math::ln(d[low].abs()) - lohuwika_math::ln(top.abs());
            lohuwika_math::exp(logs / (order - low) as f64)
        } else {
            1.0
        };
        // c w0^k / (aN w0^N), in logarithms: the powers alone leave the number range.
        let scaled = |k: usize, c: f64| {
            if c == 0.0 {
                return 0.0;
            }
            let size = lohuwika_math::ln(c.abs()) - lohuwika_math::ln(top.abs());
            let turn = (k as f64 - order as f64) * lohuwika_math::ln(w0);
            c.signum() * top.signum() * lohuwika_math::exp(size + turn)
        };
        let all = |p: &[f64]| -> Poly {
            (0..=order)
                .map(|k| scaled(k, p.get(k).copied().unwrap_or(0.0)))
                .collect()
        };
        let mut t = Self {
            n: all(&n),
            d: all(&d),
            w0,
            delay,
        };
        t.d[order] = 1.0;
        // Exact DC gain: no logarithm in between.
        if d[0] != 0.0 && !n.is_empty() {
            t.n[0] = n[0] / d[0] * t.d[0];
        }
        if t.n.iter().chain(&t.d).any(|c| !c.is_finite()) || !w0.is_finite() || w0 <= 0.0 {
            return Err("E1124: laplace coefficients out of the number range".to_owned());
        }
        Ok(t)
    }

    /// The pole furthest to the right when its real part is above 0, in rad/s.
    pub(super) fn unstable_pole(&self) -> Option<String> {
        let first = self.d.iter().position(|&c| c != 0.0).unwrap_or(0);
        let d = &self.d[first..];
        let unstable = roots(d).into_iter().filter(|&(re, im)| {
            // On the imaginary axis within rounding: not unstable.
            let size = re.hypot_of(im);
            let (at, sum) = value(d, (0.0, im));
            re > 1e-9 * size && at.0.hypot_of(at.1) > 64.0 * f64::EPSILON * sum
        });
        let (re, im) = unstable.max_by(|a, b| a.0.total_cmp(&b.0))?;
        let (re, im) = (re * self.w0, im.abs() * self.w0);
        Some(if im <= 1e-9 * re {
            format_g6(re)
        } else {
            format!("{} +- {}j", format_g6(re), format_g6(im))
        })
    }

    /// Add the source `name` from `out[0]` to `out[1]`, a voltage or a current, controlled by
    /// `input`. The states are the nodes `<name>#1`, ...
    pub(super) fn build(
        &self,
        c: &mut Circuit,
        name: &str,
        voltage: bool,
        out: [&str; 2],
        input: [&str; 2],
    ) -> lohuwika_core::Result<()> {
        let delayed = format!("{name}#delay");
        let input = match self.delay {
            Some(seconds) => {
                c.delayed_voltage([&delayed, "0"], input, seconds)?;
                [delayed.as_str(), "0"]
            }
            None => input,
        };
        let order = self.d.len() - 1;
        let states: Vec<String> = (1..=order).map(|k| format!("{name}#{k}")).collect();
        // Controllable canonical form: x1' = w0 x2, ..., xN' = w0 (u - d0 x1 - d1 x2 ...).
        for (k, x) in states.iter().enumerate() {
            c.capacitor(x, "0", 1.0 / self.w0)?;
            if let Some(next) = states.get(k + 1) {
                c.controlled_source(false, ["0", x], [next, "0"], 1.0)?;
            } else {
                let back: Vec<f64> = self.d[..order].iter().map(|d| -d).collect();
                sum(c, false, ["0", x], input, 1.0, &states, &back)?;
            }
        }
        // y = n0 x1 + n1 x2 + ... + nN (u - d0 x1 - ...)
        let direct = self.n[order];
        let gains: Vec<f64> = (0..order).map(|k| self.n[k] - direct * self.d[k]).collect();
        sum(c, voltage, out, input, direct, &states, &gains)
    }
}

/// Source of `direct * v(input) + sum of gains * v(states)`.
fn sum(
    c: &mut Circuit,
    voltage: bool,
    [a, b]: [&str; 2],
    input: [&str; 2],
    direct: f64,
    states: &[String],
    gains: &[f64],
) -> lohuwika_core::Result<()> {
    let mut nets = vec![input[0], input[1]];
    let mut factors = vec![direct, -direct];
    for (x, &g) in states.iter().zip(gains).filter(|(_, &g)| g != 0.0) {
        nets.push(x);
        factors.push(g);
    }
    let add = |f: &[f64], v: &[f64]| f.iter().zip(v).map(|(f, v)| f * v).sum::<f64>();
    let g = factors.clone();
    let value: Behaviour = Box::new(move |v: &[f64]| add(&factors, v));
    let gradient: BehaviourGrad = Box::new(move |v: &[f64], out: &mut [f64]| {
        out[..g.len()].copy_from_slice(&g);
        add(&g, v)
    });
    if voltage {
        c.behavioural_voltage(a, b, &nets, value, Some(gradient))
    } else {
        c.behavioural_current_grad(a, b, &nets, value, Some(gradient), "")
    }
}

type Complex = (f64, f64);

trait Size {
    fn hypot_of(self, im: f64) -> f64;
}

impl Size for f64 {
    fn hypot_of(self, im: f64) -> f64 {
        (self * self + im * im).sqrt()
    }
}

fn times(a: Complex, b: Complex) -> Complex {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn divided(a: Complex, b: Complex) -> Complex {
    let q = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / q, (a.1 * b.0 - a.0 * b.1) / q)
}

/// `d(p)`, and the sum of the sizes of its terms (scale of the rounding).
fn value(d: &[f64], p: Complex) -> (Complex, f64) {
    let size = p.0.hypot_of(p.1);
    d.iter().rev().fold(((0.0, 0.0), 0.0), |(at, sum), &c| {
        let (re, im) = times(at, p);
        ((re + c, im), sum * size + c.abs())
    })
}

/// The roots of `d` (highest coefficient 1, lowest not 0) by the method of Durand and Kerner.
fn roots(d: &[f64]) -> Vec<Complex> {
    let order = d.len() - 1;
    let mut z: Vec<Complex> = Vec::new();
    let mut start = (1.0, 0.0);
    for _ in 0..order {
        // Neither real nor a root of 1: no two starts are symmetric.
        start = times(start, (0.4, 0.9));
        z.push(start);
    }
    for _ in 0..500 {
        let mut moved = 0.0_f64;
        for k in 0..order {
            let others = z.iter().enumerate().filter(|(n, _)| *n != k);
            let q = others.fold((1.0, 0.0), |q, (_, o)| {
                times(q, (z[k].0 - o.0, z[k].1 - o.1))
            });
            if q == (0.0, 0.0) {
                z[k].0 += 1e-6;
                moved = 1.0;
                continue;
            }
            let step = divided(value(d, z[k]).0, q);
            z[k] = (z[k].0 - step.0, z[k].1 - step.1);
            moved = moved.max(step.0.hypot_of(step.1));
        }
        if moved < 1e-14 {
            break;
        }
    }
    z
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{parse_expression, resolve, Resolver};

    fn transfer(text: &str) -> Result<Transfer> {
        let r = Resolver {
            laplace: true,
            ..Resolver::default()
        };
        let e = parse_expression(text).and_then(|e| resolve(&e, &r));
        Transfer::new(&e.expect("expression"))
    }

    fn close(a: &[f64], b: &[f64]) {
        let near = |(x, y): (&f64, &f64)| (x - y).abs() <= 1e-12 * y.abs().max(1.0);
        assert!(
            a.len() == b.len() && a.iter().zip(b).all(near),
            "{a:?} {b:?}"
        );
    }

    #[test]
    fn quotients_with_scaled_coefficients() {
        // 1/(1 + s T): w0 = 1/T, p + 1.
        let t = transfer("1/(1+s*1m)").expect("rational");
        close(&t.n, &[1.0, 0.0]);
        close(&t.d, &[1.0, 1.0]);
        close(&[t.w0], &[1e3]);
        // (s/w1 + 1)^2 (p + 1)^-3 with negative powers and a sum.
        let t = transfer("(2+s)*(1+s)^-3 + 1/(1+s)^3").expect("rational");
        close(&t.n, &[3.0, 1.0, 0.0, 0.0]);
        close(&t.d, &[1.0, 3.0, 3.0, 1.0]);
        // Order 20 with coefficients from 1 to 1e-120.
        let t = transfer("1/(1+s*1u)^20").expect("rational");
        close(&[t.w0 / 1e6, t.d[0], t.d[10] / 184_756.0], &[1.0, 1.0, 1.0]);
        // Integrator, constant, constant functions, rounding only.
        let t = transfer("5/s").expect("rational");
        close(&t.n, &[5.0, 0.0]);
        close(&t.d, &[0.0, 1.0]);
        assert_eq!(transfer("sqrt(4)*2^0.5").map(|t| t.d), Ok(vec![1.0]));
        let t = transfer("1/(1+0.1*s+0.2*s-0.3*s)").expect("rational");
        assert_eq!((t.n, t.d), (vec![1.0], vec![1.0]));
        assert_eq!(
            transfer("exp(-s*2m)*exp(0)/(1+s)").map(|t| t.delay),
            Ok(Some(2e-3))
        );
        assert_eq!(
            transfer("exp(-2m*s)/s+exp(-2m*s)").map(|t| t.delay),
            Ok(Some(2e-3))
        );
    }

    #[test]
    fn terms_that_are_not_rational_and_orders() {
        let term =
            |t: &str| format!("E1120: laplace expression is not a rational function of s: '{t}'");
        for (text, want) in [
            ("1/(1+s^1.5)", term("s^1.5")),
            ("sqrt(s)", term("sqrt(s)")),
            ("exp(s)", term("exp(s)")),
            ("exp(-s)*exp(-s)", term("exp((-s))*exp((-s))")),
            ("1/exp(-s)", term("1/exp((-s))")),
            ("1+exp(-s)", term("1+exp((-s))")),
            ("exp(-s)^2", term("exp((-s))^2")),
            ("exp(-s-1)", term("exp(((-s)-1))")),
            ("2^s", term("2^s")),
            ("v(a)/(1+s)", term("v(a)")),
            ("time*s", term("time")),
            (
                "s^2/(1+s)",
                "E1121: laplace numerator degree 2 above denominator degree 1".into(),
            ),
            (
                "s",
                "E1121: laplace numerator degree 1 above denominator degree 0".into(),
            ),
            ("1/(s-s)", ZERO.into()),
            ("(s-s)^-1", ZERO.into()),
            ("1/(1+s)^21", "E1123: laplace order 21, limit 20".into()),
            ("1/(1+s)^9999", "E1123: laplace order 9999, limit 20".into()),
            (
                "1/(1+s*1e-200)^2",
                "E1124: laplace coefficients out of the number range".into(),
            ),
        ] {
            assert_eq!(transfer(text).expect_err(text), want);
        }
        assert!(transfer("1/(1+s)^20").is_ok());
    }

    #[test]
    fn unstable_poles() {
        for (text, want) in [
            ("1/(1-s)", Some("1")),
            ("1/(s^2-2*s+5)", Some("1 +- 2j")),
            ("1/((s-3k)*(s+1)*(s-2))", Some("3000")),
            ("1/(1+s)^20", None),
            ("1/s^3", None),
            ("1/(s^2+1)^3", None),
            ("1/((s+1)*(s^2+1e12))", None),
            ("1/(s^2+0.6k*s+1meg)", None),
        ] {
            let t = transfer(text).expect(text);
            assert_eq!(t.unstable_pole().as_deref(), want, "{text}");
        }
    }
}
