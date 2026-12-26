// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Formulas of behavioural sources in the loops of the compiled solver (LoHuWiKa#192).
//!
//! Every formula built from a [`Tape`] with 1 to [`MAX_DUAL_CONTROLS`] controls is translated
//! into operations on fixed places (the stack depth of each instruction is known before the
//! run). Formulas with the same code form a group; the group runs every operation for all its
//! formulas at once, value and derivatives in separate arrays, so the loops use SIMD
//! registers. Each operation does exactly what [`evaluate`](crate::expr::evaluate) does for
//! `Dual<N>`, in the same order: the bits are the same as in the interpreter.
//!
//! Left to the interpreter, with the reason in [`SimResult::interpreted`]: formulas with a
//! curve of a part file, with more controls than [`MAX_DUAL_CONTROLS`], and sources built from
//! closures. Environment, for tests and measurements: `LOHUWIKA_FORMULAS=interpreter` leaves
//! every formula to the interpreter.
//!
//! [`SimResult::interpreted`]: crate::sim::circuit::SimResult::interpreted

#![allow(unsafe_code)] // call of the AVX2 version after the CPU check

use super::Formula;
use crate::expr::{OpCode, Tape};
use crate::sim::circuit::MAX_DUAL_CONTROLS;
use std::f64::consts::LN_10;

/// Reason for a formula with a curve.
pub(super) const CURVE: &str = "curve in a formula";
/// Reason for a formula with too many controls for exact derivatives.
pub(super) const WIDE: &str = "formula with more than 8 controls";
/// Reason for a source built from a closure.
pub(super) const CLOSURE: &str = "formula from a closure";
/// Reason for `LOHUWIKA_FORMULAS=interpreter`.
pub(super) const ASKED: &str = "LOHUWIKA_FORMULAS=interpreter";

/// Function of one value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Un {
    Neg,
    Not,
    Sqr,
    Abs,
    Sqrt,
    Exp,
    Ln,
    Log10,
    Tanh,
    Sin,
    Cos,
    Tan,
    Atan,
    Sinh,
    Cosh,
    Floor,
    Ceil,
    Step,
    Sgn,
    Uramp,
}

/// Function of two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Bin {
    Add,
    Sub,
    Mul,
    Div,
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    And,
    Or,
    Pow,
    Pwr,
    Min,
    Max,
}

/// One operation. Places: the stack positions first, then the registers. An operation on
/// the stack reads its operands at `at`, `at + 1`, ... and leaves its result at `at`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    /// Constant `k` of the lane.
    Const {
        to: usize,
        k: usize,
    },
    /// Control `m` of the lane: its value, derivative 1 by itself.
    Control {
        to: usize,
        m: usize,
    },
    Copy {
        to: usize,
        from: usize,
    },
    Un {
        at: usize,
        f: Un,
    },
    Bin {
        at: usize,
        f: Bin,
    },
    /// `c a b -> c != 0 ? a : b`.
    Select {
        at: usize,
    },
    /// `x lo hi -> clamp`.
    Limit {
        at: usize,
    },
    /// `|x|^c` with constant `k` of the lane, `sign` for `sign(x)|x|^c`.
    PowC {
        at: usize,
        k: usize,
        sign: bool,
    },
}

/// Operations of `tape`, or the reason why it stays in the interpreter.
fn translate(tape: &Tape) -> Result<Vec<Op>, &'static str> {
    let regs = tape.max_stack;
    let mut sp = 0_usize;
    let mut ops = Vec::with_capacity(tape.code.len());
    for i in &tape.code {
        let arg = i.arg as usize;
        let (needs, _) = i.op.stack();
        let at = sp - needs;
        let un = |f| Op::Un { at, f };
        let bin = |f| Op::Bin { at, f };
        ops.push(match i.op {
            OpCode::Const => Op::Const { to: sp, k: arg },
            OpCode::Control => Op::Control { to: sp, m: arg },
            OpCode::Load => Op::Copy {
                to: sp,
                from: regs + arg,
            },
            OpCode::Store => Op::Copy {
                to: regs + arg,
                from: sp - 1,
            },
            OpCode::Neg => un(Un::Neg),
            OpCode::Not => un(Un::Not),
            OpCode::Sqr => un(Un::Sqr),
            OpCode::Abs => un(Un::Abs),
            OpCode::Sqrt => un(Un::Sqrt),
            OpCode::Exp => un(Un::Exp),
            OpCode::Ln => un(Un::Ln),
            OpCode::Log10 => un(Un::Log10),
            OpCode::Tanh => un(Un::Tanh),
            OpCode::Sin => un(Un::Sin),
            OpCode::Cos => un(Un::Cos),
            OpCode::Tan => un(Un::Tan),
            OpCode::Atan => un(Un::Atan),
            OpCode::Sinh => un(Un::Sinh),
            OpCode::Cosh => un(Un::Cosh),
            OpCode::Floor => un(Un::Floor),
            OpCode::Ceil => un(Un::Ceil),
            OpCode::Step => un(Un::Step),
            OpCode::Sgn => un(Un::Sgn),
            OpCode::Uramp => un(Un::Uramp),
            OpCode::Add => bin(Bin::Add),
            OpCode::Sub => bin(Bin::Sub),
            OpCode::Mul => bin(Bin::Mul),
            OpCode::Div => bin(Bin::Div),
            OpCode::Lt => bin(Bin::Lt),
            OpCode::Le => bin(Bin::Le),
            OpCode::Gt => bin(Bin::Gt),
            OpCode::Ge => bin(Bin::Ge),
            OpCode::Eq => bin(Bin::Eq),
            OpCode::Ne => bin(Bin::Ne),
            OpCode::And => bin(Bin::And),
            OpCode::Or => bin(Bin::Or),
            OpCode::Pow => bin(Bin::Pow),
            OpCode::Pwr => bin(Bin::Pwr),
            OpCode::Min => bin(Bin::Min),
            OpCode::Max => bin(Bin::Max),
            OpCode::Select => Op::Select { at },
            OpCode::Limit => Op::Limit { at },
            OpCode::PowC => Op::PowC {
                at,
                k: arg,
                sign: false,
            },
            OpCode::PwrC => Op::PowC {
                at,
                k: arg,
                sign: true,
            },
            OpCode::Curve => return Err(CURVE),
        });
        sp = at + i.op.stack().1;
    }
    Ok(ops)
}

/// Formulas with the same code.
#[derive(Debug)]
struct Group {
    /// Controls of each formula: derivatives per value.
    k: usize,
    /// Formulas (index in `Compiled::formulas`), one lane each.
    lanes: Vec<usize>,
    ops: Vec<Op>,
    /// Constant `c` of lane `j` at `c * lanes + j`.
    constants: Vec<f64>,
    /// Places: stack depth plus registers.
    places: usize,
    /// Place `p`: value of lane `j` at `p * w + j`, derivative `c` at `p * w + (1 + c) * n + j`
    /// with `n` lanes and `w = (1 + k) n`.
    work: Vec<f64>,
    /// Three values per lane for intermediate results.
    tmp: Vec<f64>,
}

/// The formulas of a compiled circuit.
#[derive(Debug, Default)]
pub(super) struct Formulas {
    groups: Vec<Group>,
    /// Formulas (index in `Compiled::formulas`) left to the interpreter.
    pub interpreted: Vec<usize>,
    /// Why the first of `interpreted` stays there.
    pub reason: Option<&'static str>,
    avx2: bool,
}

impl Formulas {
    /// Groups for `formulas`; `simd`: use wider registers if the CPU has them; `interpret`:
    /// leave every formula to the interpreter.
    pub(super) fn new(formulas: &[Formula<'_>], simd: bool, interpret: bool) -> Self {
        #[cfg(target_arch = "x86_64")]
        let avx2 = simd && std::arch::is_x86_feature_detected!("avx2");
        #[cfg(not(target_arch = "x86_64"))]
        let avx2 = false && simd;
        let mut out = Self {
            avx2,
            ..Self::default()
        };
        // Code and constant count of each group.
        let mut keys: Vec<&Tape> = vec![];
        let mut lanes: Vec<Vec<usize>> = vec![];
        let mut ops: Vec<Vec<Op>> = vec![];
        for (i, f) in formulas.iter().enumerate() {
            let why = match &f.device.tape {
                _ if interpret => Err(ASKED),
                None => Err(CLOSURE),
                Some(t) if t.controls.len() > MAX_DUAL_CONTROLS => Err(WIDE),
                // Not reached: the tape API checks both.
                Some(t) if t.controls.is_empty() || f.device.fg.is_none() => Err(CLOSURE),
                Some(t) => translate(t).map(|o| (t, o)),
            };
            match why {
                Err(why) => {
                    out.reason.get_or_insert(why);
                    out.interpreted.push(i);
                }
                Ok((t, o)) => {
                    let same = |g: &&Tape| {
                        g.code == t.code
                            && g.constants.len() == t.constants.len()
                            && g.controls.len() == t.controls.len()
                            && g.max_stack == t.max_stack
                            && g.registers == t.registers
                    };
                    match keys.iter().position(same) {
                        Some(g) => lanes[g].push(i),
                        None => {
                            keys.push(t);
                            lanes.push(vec![i]);
                            ops.push(o);
                        }
                    }
                }
            }
        }
        for ((t, lanes), ops) in keys.into_iter().zip(lanes).zip(ops) {
            let n = lanes.len();
            let k = t.controls.len();
            let mut constants = vec![0.0; t.constants.len() * n];
            for (j, &f) in lanes.iter().enumerate() {
                if let Some(tape) = &formulas[f].device.tape {
                    for (c, &v) in tape.constants.iter().enumerate() {
                        constants[c * n + j] = v;
                    }
                }
            }
            let places = t.max_stack + t.registers;
            out.groups.push(Group {
                k,
                lanes,
                ops,
                constants,
                places,
                work: vec![0.0; places.max(1) * (1 + k) * n],
                tmp: vec![0.0; 3 * n],
            });
        }
        out
    }

    /// Number of formulas in the loops.
    #[cfg(test)]
    pub(super) fn compiled(&self) -> usize {
        self.groups.iter().map(|g| g.lanes.len()).sum()
    }

    /// Derivatives and companion current of every compiled formula at `x` (ground first) and
    /// time `t`, given to `put(slot, value)` as `linearise` of `run` does it.
    pub(super) fn linearise(
        &mut self,
        formulas: &[Formula<'_>],
        x: &[f64],
        t: f64,
        put: &mut dyn FnMut(usize, f64),
    ) {
        #[cfg(target_arch = "x86_64")]
        if self.avx2 {
            // SAFETY: `avx2` is only set when the CPU has AVX2.
            unsafe { self.linearise_avx2(formulas, x, t, put) };
            return;
        }
        self.linearise_body(formulas, x, t, put);
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2")]
    unsafe fn linearise_avx2(
        &mut self,
        formulas: &[Formula<'_>],
        x: &[f64],
        t: f64,
        put: &mut dyn FnMut(usize, f64),
    ) {
        self.linearise_body(formulas, x, t, put);
    }

    #[inline(always)]
    fn linearise_body(
        &mut self,
        formulas: &[Formula<'_>],
        x: &[f64],
        t: f64,
        put: &mut dyn FnMut(usize, f64),
    ) {
        for g in &mut self.groups {
            g.run(formulas, x, t);
            let n = g.lanes.len();
            for (j, &f) in g.lanes.iter().enumerate() {
                let f = &formulas[f];
                let f0 = g.work[j];
                let mut total = 0.0;
                for (m, control) in f.controls.iter().enumerate() {
                    // Ground and time have no column.
                    let Some(at) = control.filter(|&k| k != 0) else {
                        continue;
                    };
                    let slope = g.work[(1 + m) * n + j];
                    put(f.g + m, slope);
                    total += slope * x[at];
                }
                put(f.j, total - f0);
            }
        }
    }
}

/// `flag(c)` of the interpreter.
#[inline(always)]
fn flag(c: bool) -> f64 {
    if c {
        1.0
    } else {
        0.0
    }
}

/// `chain(x, f, df)` of [`crate::dual`] on the derivatives `d` of one place.
#[inline(always)]
fn chain(d: &mut [f64], n: usize, df: &[f64]) {
    for d in d.chunks_exact_mut(n) {
        for (d, &df) in d.iter_mut().zip(df) {
            *d = df * *d;
        }
    }
}

/// Place `a` and the place behind it.
#[inline(always)]
fn two(work: &mut [f64], a: usize, w: usize) -> (&mut [f64], &[f64]) {
    let (a, b) = work[a * w..(a + 2) * w].split_at_mut(w);
    (a, b)
}

impl Group {
    /// Value and derivatives of every lane at place 0.
    #[inline(always)]
    fn run(&mut self, formulas: &[Formula<'_>], x: &[f64], t: f64) {
        let (n, k) = (self.lanes.len(), self.k);
        let w = (1 + k) * n;
        for op in &self.ops {
            let work = &mut self.work[..self.places.max(1) * w];
            match *op {
                Op::Const { to, k: c } => {
                    let place = &mut work[to * w..(to + 1) * w];
                    place[..n].copy_from_slice(&self.constants[c * n..(c + 1) * n]);
                    place[n..].fill(0.0);
                }
                Op::Control { to, m } => {
                    let place = &mut work[to * w..(to + 1) * w];
                    for (v, &f) in place[..n].iter_mut().zip(&self.lanes) {
                        *v = formulas[f].controls[m].map_or(t, |at| x[at]);
                    }
                    for (c, d) in place[n..].chunks_exact_mut(n).enumerate() {
                        d.fill(flag(c == m));
                    }
                }
                Op::Copy { to, from } => work.copy_within(from * w..(from + 1) * w, to * w),
                Op::Un { at, f } => {
                    let place = &mut work[at * w..(at + 1) * w];
                    unary(f, place, n, &mut self.tmp);
                }
                Op::Bin { at, f } => {
                    let (a, b) = two(work, at, w);
                    binary(f, a, b, n, &mut self.tmp);
                }
                Op::Select { at } => {
                    let (c, rest) = work[at * w..(at + 3) * w].split_at_mut(w);
                    let (a, b) = rest.split_at(w);
                    for j in 0..n {
                        let pick = if c[j] != 0.0 { a } else { b };
                        for p in (0..w).step_by(n) {
                            c[p + j] = pick[p + j];
                        }
                    }
                }
                Op::Limit { at } => {
                    let (x, rest) = work[at * w..(at + 3) * w].split_at_mut(w);
                    let (lo, hi) = rest.split_at(w);
                    for j in 0..n {
                        let pick = if x[j] < lo[j] {
                            lo
                        } else if hi[j] < x[j] {
                            hi
                        } else {
                            continue;
                        };
                        for p in (0..w).step_by(n) {
                            x[p + j] = pick[p + j];
                        }
                    }
                }
                Op::PowC { at, k: c, sign } => {
                    let place = &mut work[at * w..(at + 1) * w];
                    let exponent = &self.constants[c * n..(c + 1) * n];
                    let (v, d) = place.split_at_mut(n);
                    let (f, df) = self.tmp.split_at_mut(n);
                    for j in 0..n {
                        let (x, c) = (v[j], exponent[j]);
                        let (p, slope) = powabsc(x, c);
                        // `-x.powabsc(c)`: the negation is `chain(-v, -1)`.
                        // `-(df * d)` is `(-df) * d`: one product, the same bits.
                        let neg = sign && x < 0.0;
                        f[j] = if neg { -p } else { p };
                        df[j] = if neg { -slope } else { slope };
                        v[j] = f[j];
                    }
                    chain(d, n, df);
                }
            }
        }
    }
}

/// `powabsc` of `Dual`: value `|x|^c` and the slope of the chain rule.
#[inline(always)]
fn powabsc(x: f64, c: f64) -> (f64, f64) {
    let ax = x.abs();
    let f = lohuwika_math::powf(ax, c);
    let sx = if x < 0.0 { -1.0 } else { 1.0 };
    let df = if ax > 0.0 {
        c * f / ax * sx
    } else if c == 1.0 {
        sx
    } else {
        0.0
    };
    (f, df)
}

/// One-value function on a place (value first, then the derivatives).
#[inline(always)]
fn unary(f: Un, place: &mut [f64], n: usize, tmp: &mut [f64]) {
    let (v, d) = place.split_at_mut(n);
    let (fv, df) = tmp.split_at_mut(n);
    // A constant result: value and zero derivatives.
    let constant = |v: &mut [f64], d: &mut [f64], g: &dyn Fn(f64) -> f64| {
        for v in v.iter_mut() {
            *v = g(*v);
        }
        d.fill(0.0);
    };
    match f {
        Un::Not => constant(v, d, &|x| flag(x == 0.0)),
        Un::Floor => constant(v, d, &f64::floor),
        Un::Ceil => constant(v, d, &f64::ceil),
        Un::Step => constant(v, d, &|x| {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                0.0
            } else {
                0.5
            }
        }),
        Un::Sgn => constant(v, d, &|x| {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        }),
        Un::Uramp => {
            for j in 0..n {
                if v[j].is_nan() || v[j] <= 0.0 {
                    v[j] = 0.0;
                    for p in (j..d.len()).step_by(n) {
                        d[p] = 0.0;
                    }
                }
            }
        }
        Un::Sqr => {
            // `s * s` of two duals.
            for row in d.chunks_exact_mut(n) {
                for (d, &v) in row.iter_mut().zip(&*v) {
                    *d = *d * v + v * *d;
                }
            }
            for v in v.iter_mut() {
                *v *= *v;
            }
        }
        Un::Tan => {
            // `sin(x) / cos(x)` of two duals.
            for j in 0..n {
                let (s, c) = (lohuwika_math::sin(v[j]), lohuwika_math::cos(v[j]));
                fv[j] = s;
                df[j] = c;
                v[j] = c;
            }
            // Derivatives of sin (`cos * d`) and cos (`-sin * d`), then the division.
            for row in d.chunks_exact_mut(n) {
                for j in 0..n {
                    let (s, c) = (fv[j], df[j]);
                    let ds = c * row[j];
                    let dc = -s * row[j];
                    let inv = 1.0 / c;
                    let q = s * inv;
                    row[j] = (ds - q * dc) * inv;
                }
            }
            for j in 0..n {
                let inv = 1.0 / v[j];
                v[j] = fv[j] * inv;
            }
        }
        Un::Log10 => {
            // `ln(x) / Dual::from(LN_10)`.
            for j in 0..n {
                df[j] = 1.0 / v[j];
                v[j] = lohuwika_math::ln(v[j]);
            }
            chain(d, n, df);
            let inv = 1.0 / LN_10;
            for j in 0..n {
                fv[j] = v[j] * inv;
                v[j] = fv[j];
            }
            for row in d.chunks_exact_mut(n) {
                for (d, &q) in row.iter_mut().zip(&*fv) {
                    *d = (*d - q * 0.0) * inv;
                }
            }
        }
        _ => {
            for j in 0..n {
                let x = v[j];
                let (f, slope) = match f {
                    Un::Neg => (-x, -1.0),
                    Un::Abs if x < 0.0 => (-x, -1.0),
                    Un::Abs => (x, 1.0),
                    Un::Sqrt => {
                        let s = x.sqrt();
                        (s, 0.5 / s)
                    }
                    Un::Exp => {
                        let e = lohuwika_math::exp(x);
                        (e, e)
                    }
                    Un::Ln => (lohuwika_math::ln(x), 1.0 / x),
                    Un::Tanh => {
                        let t = lohuwika_math::tanh(x);
                        (t, 1.0 - t * t)
                    }
                    Un::Sin => (lohuwika_math::sin(x), lohuwika_math::cos(x)),
                    Un::Cos => (lohuwika_math::cos(x), -lohuwika_math::sin(x)),
                    Un::Atan => (lohuwika_math::atan(x), 1.0 / (1.0 + x * x)),
                    Un::Sinh => (lohuwika_math::sinh(x), lohuwika_math::cosh(x)),
                    Un::Cosh => (lohuwika_math::cosh(x), lohuwika_math::sinh(x)),
                    _ => (x, 1.0),
                };
                v[j] = f;
                df[j] = slope;
            }
            // `abs` of a value that is not negative returns the dual unchanged; `1 * d` is `d`.
            chain(d, n, df);
        }
    }
}

/// Two-value function: `a` becomes `f(a, b)`.
#[inline(always)]
fn binary(f: Bin, a: &mut [f64], b: &[f64], n: usize, tmp: &mut [f64]) {
    let (av, ad) = a.split_at_mut(n);
    let (bv, bd) = b.split_at(n);
    let constant = |av: &mut [f64], ad: &mut [f64], g: &dyn Fn(f64, f64) -> bool| {
        for (a, &b) in av.iter_mut().zip(bv) {
            *a = flag(g(*a, b));
        }
        ad.fill(0.0);
    };
    match f {
        Bin::Add => {
            for (a, &b) in av.iter_mut().chain(ad.iter_mut()).zip(bv.iter().chain(bd)) {
                *a += b;
            }
        }
        Bin::Sub => {
            for (a, &b) in av.iter_mut().chain(ad.iter_mut()).zip(bv.iter().chain(bd)) {
                *a -= b;
            }
        }
        Bin::Mul => {
            for (ad, bd) in ad.chunks_exact_mut(n).zip(bd.chunks_exact(n)) {
                for j in 0..n {
                    ad[j] = ad[j] * bv[j] + av[j] * bd[j];
                }
            }
            for (a, &b) in av.iter_mut().zip(bv) {
                *a *= b;
            }
        }
        Bin::Div => {
            let (inv, rest) = tmp.split_at_mut(n);
            let q = &mut rest[..n];
            for j in 0..n {
                inv[j] = 1.0 / bv[j];
                q[j] = av[j] * inv[j];
            }
            for (ad, bd) in ad.chunks_exact_mut(n).zip(bd.chunks_exact(n)) {
                for j in 0..n {
                    ad[j] = (ad[j] - q[j] * bd[j]) * inv[j];
                }
            }
            av.copy_from_slice(q);
        }
        Bin::Lt => constant(av, ad, &|a, b| a < b),
        Bin::Le => constant(av, ad, &|a, b| a <= b),
        Bin::Gt => constant(av, ad, &|a, b| a > b),
        Bin::Ge => constant(av, ad, &|a, b| a >= b),
        Bin::Eq => constant(av, ad, &|a, b| a == b),
        Bin::Ne => constant(av, ad, &|a, b| a != b),
        Bin::And => constant(av, ad, &|a, b| a != 0.0 && b != 0.0),
        Bin::Or => constant(av, ad, &|a, b| a != 0.0 || b != 0.0),
        Bin::Min | Bin::Max => {
            for j in 0..n {
                let take = if f == Bin::Min {
                    bv[j] < av[j]
                } else {
                    av[j] < bv[j]
                };
                if take {
                    av[j] = bv[j];
                    for p in (j..ad.len()).step_by(n) {
                        ad[p] = bd[p];
                    }
                }
            }
        }
        Bin::Pow | Bin::Pwr => {
            let (dx, rest) = tmp.split_at_mut(n);
            let (dy, sign) = rest.split_at_mut(n);
            for j in 0..n {
                // `powabs` of `Dual`.
                let (x, y) = (av[j], bv[j]);
                let ax = x.abs();
                let p = lohuwika_math::powf(ax, y);
                let sx = if x < 0.0 { -1.0 } else { 1.0 };
                dx[j] = if ax > 0.0 {
                    y * p / ax * sx
                } else if y == 1.0 {
                    sx
                } else {
                    0.0
                };
                dy[j] = if ax > 0.0 {
                    p * lohuwika_math::ln(ax)
                } else {
                    0.0
                };
                // `-a.powabs(b)` for `pwr` of a negative value: `chain(-v, -1)` of the sum.
                let neg = f == Bin::Pwr && x < 0.0;
                av[j] = if neg { -p } else { p };
                sign[j] = if neg { -1.0 } else { 1.0 };
            }
            for (ad, bd) in ad.chunks_exact_mut(n).zip(bd.chunks_exact(n)) {
                for j in 0..n {
                    // `1 * s` is `s`.
                    ad[j] = sign[j] * (dx[j] * ad[j] + dy[j] * bd[j]);
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::run::linearise;
    use super::*;
    use crate::dual::{make_variables, Dual};
    use crate::expr::{evaluate, ControlKind, ControlRef, Instr};
    use crate::sim::circuit::device::{Device, Kind};
    use crate::sim::circuit::transient::Scratch;

    /// Tape of a postfix text: `x<k>` control, `#<value>` constant, `st:<r>`/`ld:<r>`
    /// registers, else the name of an opcode.
    fn tape(text: &str, controls: usize) -> Tape {
        let mut t = Tape::default();
        let mut depth = 0_isize;
        for word in text.split_whitespace() {
            let (op, arg) = if let Some(k) = word.strip_prefix('x') {
                (OpCode::Control, k.parse().unwrap())
            } else if let Some(r) = word.strip_prefix("st:") {
                (OpCode::Store, r.parse().unwrap())
            } else if let Some(r) = word.strip_prefix("ld:") {
                (OpCode::Load, r.parse().unwrap())
            } else if let Some(v) = word.strip_prefix('#') {
                t.constants.push(v.parse().unwrap());
                (OpCode::Const, t.constants.len() as u32 - 1)
            } else if let Some(v) = word.strip_prefix("powc") {
                t.constants.push(v.parse().unwrap());
                (OpCode::PowC, t.constants.len() as u32 - 1)
            } else if let Some(v) = word.strip_prefix("pwrc") {
                t.constants.push(v.parse().unwrap());
                (OpCode::PwrC, t.constants.len() as u32 - 1)
            } else {
                let op = OPS.iter().find(|(n, _)| *n == word).unwrap().1;
                (op, 0)
            };
            if matches!(op, OpCode::Store | OpCode::Load) {
                t.registers = t.registers.max(arg as usize + 1);
            }
            let (needs, gives) = op.stack();
            depth += gives as isize - needs as isize;
            t.max_stack = t.max_stack.max(depth as usize);
            t.code.push(Instr { op, arg });
        }
        t.controls = (0..controls)
            .map(|k| ControlRef {
                kind: ControlKind::Node,
                name: format!("n{k}"),
            })
            .collect();
        t.check().unwrap();
        t
    }

    const OPS: &[(&str, OpCode)] = &[
        ("neg", OpCode::Neg),
        ("not", OpCode::Not),
        ("+", OpCode::Add),
        ("-", OpCode::Sub),
        ("*", OpCode::Mul),
        ("/", OpCode::Div),
        ("<", OpCode::Lt),
        ("<=", OpCode::Le),
        (">", OpCode::Gt),
        (">=", OpCode::Ge),
        ("==", OpCode::Eq),
        ("!=", OpCode::Ne),
        ("and", OpCode::And),
        ("or", OpCode::Or),
        ("sel", OpCode::Select),
        ("pow", OpCode::Pow),
        ("pwr", OpCode::Pwr),
        ("sqr", OpCode::Sqr),
        ("min", OpCode::Min),
        ("max", OpCode::Max),
        ("abs", OpCode::Abs),
        ("sqrt", OpCode::Sqrt),
        ("exp", OpCode::Exp),
        ("ln", OpCode::Ln),
        ("log10", OpCode::Log10),
        ("tanh", OpCode::Tanh),
        ("sin", OpCode::Sin),
        ("cos", OpCode::Cos),
        ("tan", OpCode::Tan),
        ("atan", OpCode::Atan),
        ("sinh", OpCode::Sinh),
        ("cosh", OpCode::Cosh),
        ("floor", OpCode::Floor),
        ("ceil", OpCode::Ceil),
        ("step", OpCode::Step),
        ("sgn", OpCode::Sgn),
        ("uramp", OpCode::Uramp),
        ("lim", OpCode::Limit),
    ];

    /// Every formula of the tests, with its number of controls.
    const CASES: &[(&str, usize)] = &[
        ("x0 x1 +", 2),
        ("x0 x1 -", 2),
        ("x0 x1 *", 2),
        ("x0 x1 /", 2),
        ("x0 x0 /", 1),
        ("#1 x0 /", 1),
        ("x0 neg", 1),
        ("x0 not", 1),
        ("x0 sqr", 1),
        ("x0 abs", 1),
        ("x0 sqrt", 1),
        ("x0 exp", 1),
        ("x0 ln", 1),
        ("x0 log10", 1),
        ("x0 tanh", 1),
        ("x0 sin", 1),
        ("x0 cos", 1),
        ("x0 tan", 1),
        ("x0 atan", 1),
        ("x0 sinh", 1),
        ("x0 cosh", 1),
        ("x0 floor", 1),
        ("x0 ceil", 1),
        ("x0 step", 1),
        ("x0 sgn", 1),
        ("x0 uramp", 1),
        ("x0 x1 <", 2),
        ("x0 x1 <=", 2),
        ("x0 x1 >", 2),
        ("x0 x1 >=", 2),
        ("x0 x1 ==", 2),
        ("x0 x1 !=", 2),
        ("x0 x1 and", 2),
        ("x0 x1 or", 2),
        ("x0 x1 pow", 2),
        ("x0 x1 pwr", 2),
        ("x0 x1 min", 2),
        ("x0 x1 max", 2),
        ("x0 x1 x2 sel", 3),
        ("x0 x1 x2 lim", 3),
        ("x0 powc1.5", 1),
        ("x0 powc1", 1),
        ("x0 pwrc2.5", 1),
        ("x0 pwrc1", 1),
        ("x0 pwrc0", 1),
        // Timer comparator and opamp of the suite50 circuits.
        ("#2.5 #1 #15 x0 x1 - * tanh + *", 2),
        ("#0.5 x0 #0.5 / tanh *", 1),
        ("#10000 x0 x1 - *", 2),
        // Common subexpression in a register; several outputs mixed.
        ("x0 x1 * st:0 exp ld:0 sqrt + x2 /", 3),
        ("x0 x1 x2 x3 x4 x5 x6 x7 + + + + + + *", 8),
    ];

    /// Values that test the edges: zeros of both signs, infinities, NaN, overflow.
    const VALUES: &[f64] = &[
        0.0,
        -0.0,
        1.0,
        -1.0,
        2.5,
        -3.75,
        1e-300,
        -1e300,
        709.5,
        -800.0,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NAN,
    ];

    /// Bits for the comparison; NaN has no defined sign or payload.
    fn bits(v: f64) -> u64 {
        if v.is_nan() {
            1
        } else {
            v.to_bits()
        }
    }

    /// Value and derivatives of the interpreter.
    fn interpreter(t: &Tape, x: &[f64]) -> Vec<f64> {
        fn run<const K: usize>(t: &Tape, x: &[f64]) -> Vec<f64> {
            let vars: [Dual<K>; K] = make_variables(x);
            let r = evaluate(t, vars.as_slice());
            std::iter::once(r.v).chain(r.d).collect()
        }
        match x.len() {
            1 => run::<1>(t, x),
            2 => run::<2>(t, x),
            3 => run::<3>(t, x),
            8 => run::<8>(t, x),
            _ => unreachable!(),
        }
    }

    fn device(t: &Tape) -> Device {
        let mut d = Device::new(Kind::Bi, 1, 0);
        d.fn_ = Some(crate::expr::value(t.clone()));
        d.fg = crate::expr::gradient(t.clone(), t.controls.len());
        d.tape = Some(t.clone());
        d
    }

    /// Input rows of `k` controls: the edge values in turn, one lane each.
    fn inputs(k: usize) -> Vec<Vec<f64>> {
        let n = VALUES.len();
        let lanes = if k == 1 { n } else { n * n };
        (0..lanes)
            .map(|j| {
                (0..k)
                    .map(|c| VALUES[(j / n.pow(c as u32 % 2) + c) % n])
                    .collect()
            })
            .collect()
    }

    /// The loops give the bits of the interpreter for every case and edge value, with and
    /// without AVX2, also with different constants per lane.
    #[test]
    fn loops_give_the_bits_of_the_interpreter() {
        for &(text, k) in CASES {
            let rows = inputs(k);
            // Constants per lane: the case itself, and once scaled per lane.
            let mut tapes = vec![];
            for (j, _) in rows.iter().enumerate() {
                let mut t = tape(text, k);
                if j % 2 == 1 {
                    for c in &mut t.constants {
                        *c *= 1.0 + j as f64 / 8.0;
                    }
                }
                tapes.push(t);
            }
            let devices: Vec<Device> = tapes.iter().map(device).collect();
            // Unknowns of lane j: 1 + j * k ...; ground at 0.
            let mut x = vec![0.0];
            for r in &rows {
                x.extend(r);
            }
            let formulas: Vec<Formula<'_>> = devices
                .iter()
                .enumerate()
                .map(|(j, d)| Formula {
                    device: d,
                    controls: (0..k).map(|c| Some(1 + j * k + c)).collect(),
                    g: j * (k + 1),
                    j: j * (k + 1) + k,
                })
                .collect();
            for simd in [false, true] {
                let mut loops = Formulas::new(&formulas, simd, false);
                assert_eq!(loops.compiled(), formulas.len(), "{text}");
                assert_eq!(loops.groups.len(), 1, "{text}: one code, one group");
                let g = &mut loops.groups[0];
                g.run(&formulas, &x, 0.0);
                let n = g.lanes.len();
                for (j, r) in rows.iter().enumerate() {
                    let want = interpreter(&tapes[j], r);
                    let got: Vec<f64> = (0..=k).map(|c| g.work[c * n + j]).collect();
                    let (want, got): (Vec<u64>, Vec<u64>) = (
                        want.iter().map(|&v| bits(v)).collect(),
                        got.iter().map(|&v| bits(v)).collect(),
                    );
                    assert_eq!(got, want, "{text} at {r:?}, simd {simd}");
                }
                // Slots as `run::linearise` of the interpreter gives them.
                let mut memory = vec![0.0; formulas.len() * (k + 1)];
                loops.linearise(&formulas, &x, 0.0, &mut |at, v| memory[at] = v);
                let mut want = vec![0.0; memory.len()];
                let mut scratch = Scratch::default();
                for f in &formulas {
                    linearise(f, &x, 0.0, |at, v| want[at] = v, &mut scratch);
                }
                let (got, want): (Vec<u64>, Vec<u64>) = (
                    memory.iter().map(|&v| bits(v)).collect(),
                    want.iter().map(|&v| bits(v)).collect(),
                );
                assert_eq!(got, want, "{text}: slots");
            }
        }
    }

    /// Curves, more than 8 controls and closures stay in the interpreter with their reason.
    #[test]
    fn formulas_outside_the_loops_keep_their_reason() {
        #[derive(Debug)]
        struct Line;
        impl crate::expr::TapeCurve for Line {
            fn at(&self, x: f64) -> (f64, f64) {
                (x, 1.0)
            }
        }
        let mut curve = tape("x0", 1);
        curve.code.push(Instr {
            op: OpCode::Curve,
            arg: 0,
        });
        curve.curves.push(std::sync::Arc::new(Line));
        let wide = tape("x0 x1 x2 x3 x4 x5 x6 x7 x8 + + + + + + + +", 9);
        let plain = tape("x0 exp", 1);
        let mut closure = device(&plain);
        closure.tape = None;
        let devices = [device(&curve), device(&wide), closure, device(&plain)];
        let formulas: Vec<Formula<'_>> = devices
            .iter()
            .map(|d| Formula {
                device: d,
                controls: vec![Some(1); d.tape.as_ref().map_or(1, |t| t.controls.len())],
                g: 0,
                j: 0,
            })
            .collect();
        let loops = Formulas::new(&formulas, true, false);
        assert_eq!(loops.reason, Some(CURVE));
        assert_eq!(loops.interpreted, vec![0, 1, 2]);
        assert_eq!(loops.compiled(), 1);
        let reasons: Vec<_> = [1, 2]
            .iter()
            .map(|&k| Formulas::new(&formulas[k..k + 1], true, false).reason)
            .collect();
        assert_eq!(reasons, vec![Some(WIDE), Some(CLOSURE)]);
        let asked = Formulas::new(&formulas[3..], true, true);
        assert_eq!((asked.reason, asked.compiled()), (Some(ASKED), 0));
    }
}
