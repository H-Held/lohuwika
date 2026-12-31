// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Device equations over arrays of equal devices, with exact derivatives.
//!
//! The loops have no branches, so the compiler uses SIMD registers. Every device is computed
//! on its own with plain IEEE 754 operations (no FMA): the bits do not depend on the register
//! width. On x86-64 with AVX2 the same loops run compiled for AVX2.

#![allow(unsafe_code)] // call of the AVX2 version after the CPU check

use crate::magnetics::InductorCurve;
use crate::sim::circuit::device::Junction;
use crate::sim::circuit::LedCurve;

/// `e^x` for `-708 < x < 709`, error below 2 ulp.
#[inline(always)]
pub(super) fn exp(x: f64) -> f64 {
    const SHIFT: f64 = 6_755_399_441_055_744.0; // 1.5 * 2^52
    let k = x * std::f64::consts::LOG2_E + SHIFT;
    let bits = k.to_bits();
    let k = k - SHIFT;
    // ln 2 in two parts, the first with zeros at the end: k * LN2_HI is exact.
    let r =
        (x - k * f64::from_bits(0x3fe6_2e42_fefa_0000)) - k * f64::from_bits(0x3d7c_f79a_bc9e_3b3a);
    let mut p = 1.0 / 6_227_020_800.0;
    p = p * r + 1.0 / 479_001_600.0;
    p = p * r + 1.0 / 39_916_800.0;
    p = p * r + 1.0 / 3_628_800.0;
    p = p * r + 1.0 / 362_880.0;
    p = p * r + 1.0 / 40_320.0;
    p = p * r + 1.0 / 5040.0;
    p = p * r + 1.0 / 720.0;
    p = p * r + 1.0 / 120.0;
    p = p * r + 1.0 / 24.0;
    p = p * r + 1.0 / 6.0;
    p = p * r + 0.5;
    p = p * r + 1.0;
    p = p * r + 1.0;
    p * f64::from_bits(bits.wrapping_add(1023) << 52)
}

/// `ln x` for positive normal `x`, error below 2 ulp.
#[inline(always)]
pub(super) fn ln(x: f64) -> f64 {
    let i = x.to_bits();
    let t = i.wrapping_sub(0x3fe6_a09e_667f_3bcd);
    // Exponent as a double without an integer conversion (no SIMD instruction for it).
    let high = ((t >> 32) as i32 >> 20) as i64;
    let e =
        f64::from_bits(high.wrapping_add(0x4338_0000_0000_0000) as u64) - 6_755_399_441_055_744.0;
    let m = f64::from_bits(i.wrapping_sub(t & 0xfff0_0000_0000_0000));
    let s = (m - 1.0) / (m + 1.0);
    let z = s * s;
    let mut p = 1.0 / 21.0;
    p = p * z + 1.0 / 19.0;
    p = p * z + 1.0 / 17.0;
    p = p * z + 1.0 / 15.0;
    p = p * z + 1.0 / 13.0;
    p = p * z + 1.0 / 11.0;
    p = p * z + 1.0 / 9.0;
    p = p * z + 1.0 / 7.0;
    p = p * z + 1.0 / 5.0;
    p = p * z + 1.0 / 3.0;
    e * std::f64::consts::LN_2 + (2.0 * s + 2.0 * s * z * p)
}

/// PN junctions: current `is (exp(v/vt) - 1)` with linear continuation above 100 vt and an
/// optional breakdown branch. Nodes index a vector with ground at 0.
#[derive(Debug, Default)]
pub(super) struct Junctions {
    pub a: Vec<u32>,
    pub k: Vec<u32>,
    pub is: Vec<f64>,
    /// `1 / vt`.
    pub iv: Vec<f64>,
    /// Breakdown voltage, infinity for none.
    pub knee: Vec<f64>,
    /// `1 / slope` of the breakdown.
    pub islope: Vec<f64>,
    pub v: Vec<f64>,
    pub i: Vec<f64>,
    pub g: Vec<f64>,
    /// Voltages of a new solution.
    next: Vec<f64>,
}

/// Level-1 MOSFETs; `sign` is -1 for PMOS.
#[derive(Debug, Default)]
pub(super) struct Mosfets {
    pub d: Vec<u32>,
    pub g: Vec<u32>,
    pub s: Vec<u32>,
    pub k: Vec<f64>,
    pub vt: Vec<f64>,
    pub lambda: Vec<f64>,
    pub sign: Vec<f64>,
    /// Signed drain-source and gate-source inputs: drain, gate, source.
    pub v: [Vec<f64>; 3],
}

/// Early effect of BJTs (LoHuWiKa#163): collector current `(icc - iec) q - iec / br` with
/// `q = 1 - vbc / vaf - vbe / var` (SPICE Gummel-Poon with `ikf` = `ikr` = infinity), from
/// the two junctions of the transistor.
#[derive(Debug, Default)]
pub(super) struct Early {
    /// Junctions base-emitter and base-collector.
    pub be: Vec<u32>,
    pub bc: Vec<u32>,
    /// `1 / vaf`, `1 / var`, 0 for none.
    pub iaf: Vec<f64>,
    pub iar: Vec<f64>,
    pub br: Vec<f64>,
}

/// Fitted LED strands (LoHuWiKa#163): `I(U) = k (s softplus((U - u0') / s))^p` of
/// [`LedCurve`], `u0'` with the temperature shift folded in.
#[derive(Debug, Default)]
pub(super) struct Leds {
    pub a: Vec<u32>,
    pub k: Vec<u32>,
    /// `k` in amperes (the fit is in milliamperes).
    pub scale: Vec<f64>,
    pub shift: Vec<f64>,
    pub s: Vec<f64>,
    pub p: Vec<f64>,
    pub v: Vec<f64>,
}

/// Saturating inductors (LoHuWiKa#109, #163): flux `phi(i)` from an [`InductorCurve`],
/// linearised at the Newton guess, `phi(i) = phi(ig) + L(ig) (i - ig)`, as the general
/// solver.
#[derive(Debug, Default)]
pub(super) struct Saturating {
    /// Unknown of the current (ground first).
    pub i: Vec<u32>,
    /// Unknown of the current of a second winding and its turns (LoHuWiKa#328).
    pub second: Vec<Option<(u32, f64)>>,
    pub curve: Vec<InductorCurve>,
}

/// Charges of PN junctions, constants of both branches of `junction_charge` folded.
#[derive(Debug, Default)]
pub(super) struct Charges {
    pub a: Vec<u32>,
    pub k: Vec<u32>,
    /// Junction that carries the transit-time current.
    pub owner: Vec<u32>,
    pub tt: Vec<f64>,
    pub cj: Vec<f64>,
    pub iv: Vec<f64>,
    pub m: Vec<f64>,
    pub scale: Vec<f64>,
    pub fv: Vec<f64>,
    pub c0: Vec<f64>,
    pub c1: Vec<f64>,
    pub c2: Vec<f64>,
    /// Any transit time.
    pub transit: bool,
    /// Every grading coefficient is 0.5: a square root instead of `exp` and `ln`.
    pub sqrt: bool,
    pub v: Vec<f64>,
    pub q: Vec<f64>,
    pub cap: Vec<f64>,
}

impl Junctions {
    pub(super) fn push(&mut self, a: usize, k: usize, p: [f64; 4]) -> usize {
        let [is, vt, knee, slope] = p;
        self.a.push(a as u32);
        self.k.push(k as u32);
        self.is.push(is);
        self.iv.push(1.0 / vt);
        self.knee
            .push(if knee > 0.0 { knee } else { f64::INFINITY });
        self.islope.push(if knee > 0.0 { 1.0 / slope } else { 1.0 });
        for v in [&mut self.v, &mut self.i, &mut self.g, &mut self.next] {
            v.push(0.0);
        }
        self.a.len() - 1
    }

    #[inline(always)]
    fn eval(&mut self) {
        let n = self.v.len();
        let (v, i, g) = (&self.v[..n], &mut self.i[..n], &mut self.g[..n]);
        let (is, iv) = (&self.is[..n], &self.iv[..n]);
        let (knee, islope) = (&self.knee[..n], &self.islope[..n]);
        for j in 0..n {
            let v = v[j];
            let back = v < -knee[j];
            let shift = if back { knee[j] } else { 0.0 };
            let a = if back {
                -(v + shift) * islope[j]
            } else {
                v * iv[j]
            };
            let scale = if back { islope[j] } else { iv[j] };
            let offset = if back { 0.0 } else { -1.0 };
            let sign = if back { -1.0 } else { 1.0 };
            let c = if a < -50.0 { -50.0 } else { a };
            let c = if c > 100.0 { 100.0 } else { c };
            let e = exp(c);
            let beyond = if a > 100.0 { 1.0 + a - 100.0 } else { 1.0 };
            i[j] = sign * is[j] * (e * beyond + offset);
            g[j] = is[j] * e * scale;
        }
    }
}

impl Mosfets {
    /// Drain, gate, source and `k`, threshold, `lambda`, sign.
    pub(super) fn push(&mut self, nodes: [usize; 3], p: [f64; 4]) -> usize {
        let [d, g, s] = nodes.map(|n| n as u32);
        self.d.push(d);
        self.g.push(g);
        self.s.push(s);
        let [k, vt, lambda, sign] = p;
        self.k.push(k);
        self.vt.push(vt);
        self.lambda.push(lambda);
        self.sign.push(sign);
        self.v.iter_mut().for_each(|v| v.push(0.0));
        self.k.len() - 1
    }

    /// Conductances `gds`, `gm` and the companion current into the drain.
    #[inline(always)]
    fn eval(&self, gds: &mut [f64], gm: &mut [f64], j: &mut [f64]) {
        let n = self.k.len();
        let (gds, gm, j) = (&mut gds[..n], &mut gm[..n], &mut j[..n]);
        let (k, vt) = (&self.k[..n], &self.vt[..n]);
        let (lambda, sign) = (&self.lambda[..n], &self.sign[..n]);
        let (vd, vg, vs) = (&self.v[0][..n], &self.v[1][..n], &self.v[2][..n]);
        for i in 0..n {
            let s = sign[i];
            let (vd, vg, vs) = (s * vd[i], s * vg[i], s * vs[i]);
            let reversed = vd < vs;
            let lo = if reversed { vd } else { vs };
            let hi = if reversed { vs } else { vd };
            let vds = hi - lo;
            let ov = vg - lo - vt[i];
            let k = k[i];
            let linear = vds < ov;
            let m = 1.0 + lambda[i] * vds;
            let i_lin = k * (ov * vds - 0.5 * vds * vds);
            let i_sat = 0.5 * k * ov * ov;
            let i0 = if linear { i_lin } else { i_sat };
            let dg = (if linear { k * vds } else { k * ov }) * m;
            let dd = (if linear { k * (ov - vds) } else { 0.0 }) * m + i0 * lambda[i];
            let on = ov > 0.0;
            let id = if on { i0 * m } else { 0.0 };
            let dg = if on { dg } else { 0.0 };
            let dd = if on { dd } else { 0.0 };
            // Reversed channel: source and drain change places.
            let g1 = if reversed { dd + dg } else { dd };
            let g2 = if reversed { -dg } else { dg };
            let id = if reversed { -id } else { id };
            gds[i] = g1;
            gm[i] = g2;
            j[i] = s * (g1 * (vd - vs) + g2 * (vg - vs) - id);
        }
    }
}

impl Early {
    /// Junctions `be`, `bc` and `1 / vaf`, `1 / var`, `br`.
    pub(super) fn push(&mut self, be: usize, bc: usize, p: [f64; 3]) -> usize {
        let [iaf, iar, br] = p;
        self.be.push(be as u32);
        self.bc.push(bc as u32);
        self.iaf.push(iaf);
        self.iar.push(iar);
        self.br.push(br);
        self.be.len() - 1
    }

    /// Conductances by `vbe` and `vbc` (two per transistor) and the companion current, at the
    /// junction values of `e`.
    #[inline(always)]
    fn eval(&self, e: &Junctions, g: &mut [f64], j: &mut [f64]) {
        let n = self.be.len();
        let (g, j) = (&mut g[..2 * n], &mut j[..n]);
        for k in 0..n {
            let (b, c) = (self.be[k] as usize, self.bc[k] as usize);
            let (vbe, vbc) = (e.v[b], e.v[c]);
            let (icc, iec) = (e.i[b], e.i[c]);
            let (gcc, gec) = (e.g[b], e.g[c]);
            let q = 1.0 - vbc * self.iaf[k] - vbe * self.iar[k];
            let it = icc - iec;
            let ic = it * q - iec / self.br[k];
            let g_be = gcc * q - it * self.iar[k];
            let g_bc = -gec * q - it * self.iaf[k] - gec / self.br[k];
            g[2 * k] = g_be;
            g[2 * k + 1] = g_bc;
            j[k] = g_be * vbe + g_bc * vbc - ic;
        }
    }
}

impl Leds {
    pub(super) fn push(&mut self, a: usize, k: usize, c: &LedCurve) -> usize {
        self.a.push(a as u32);
        self.k.push(k as u32);
        self.scale.push(c.k * 1e-3);
        self.shift.push(c.u0 - c.tc_v_per_k * (c.temp_c - 20.0));
        self.s.push(c.s);
        self.p.push(c.p);
        self.v.push(0.0);
        self.a.len() - 1
    }

    /// Slope and companion current at the voltages in `v`. [`LedCurve::amps`] and
    /// [`LedCurve::siemens`] in one pass with the `exp` and `ln` of the junctions: one `exp`
    /// for `softplus` and `logistic`, one power for both (4 calls instead of 9, no call the
    /// compiler cannot widen). Same values as the general solver within the limit of R3.
    #[inline(always)]
    fn eval(&self, g: &mut [f64], j: &mut [f64]) {
        let n = self.v.len();
        let (g, j, v) = (&mut g[..n], &mut j[..n], &self.v[..n]);
        let (scale, shift) = (&self.scale[..n], &self.shift[..n]);
        let (s, p) = (&self.s[..n], &self.p[..n]);
        for i in 0..n {
            let u = v[i];
            let z = (u - shift[i]) / s[i];
            // Domain of `exp`: below e^-700 the term is 0 for every sum it enters.
            let low = if z > 0.0 { -z } else { z };
            let e = exp(if low < -700.0 { -700.0 } else { low });
            // ln(1 + e) to a few ulp also for tiny e (Goldberg): w - 1 is exact.
            let w = 1.0 + e;
            let ln_1p = if w == 1.0 { e } else { ln(w) * e / (w - 1.0) };
            let softplus = if z > 0.0 { z } else { 0.0 } + ln_1p;
            let logistic = if z >= 0.0 { 1.0 } else { e } / (1.0 + e);
            let b = s[i] * softplus;
            let base = if b > 1e-300 { b } else { 1e-300 };
            let y = (p[i] - 1.0) * ln(base);
            let power = exp(y.clamp(-700.0, 700.0));
            let amps = scale[i] * power * base;
            g[i] = scale[i] * p[i] * power * logistic;
            j[i] = g[i] * u - amps;
        }
    }
}

impl Saturating {
    pub(super) fn push(&mut self, i: usize, curve: &InductorCurve) -> usize {
        self.i.push(i as u32);
        self.second.push(None);
        self.curve.push(curve.clone());
        self.i.len() - 1
    }

    /// Common flux over the sum of two currents: unknown and turns, the first with one turn.
    pub(super) fn push_common(
        &mut self,
        [(one, _), (two, turns)]: [(usize, f64); 2],
        curve: &InductorCurve,
    ) -> usize {
        let k = self.push(one, curve);
        self.second[k] = Some((two as u32, turns));
        k
    }

    /// `ca L(ig)` for the matrix and `ca (phi(ig) - L(ig) ig)` for the right-hand side.
    #[inline(always)]
    fn eval(&self, x: &[f64], ca: f64, g: &mut [f64], j: &mut [f64]) {
        let n = self.i.len();
        let (g, j) = (&mut g[..n], &mut j[..n]);
        for k in 0..n {
            let mut ig = x[self.i[k] as usize];
            if let Some((two, turns)) = self.second[k] {
                ig += turns * x[two as usize];
            }
            let c = &self.curve[k];
            let (phi, lg) = c.flux_and_inductance(ig);
            g[k] = ca * lg;
            j[k] = ca * (phi - lg * ig);
        }
    }
}

impl Charges {
    pub(super) fn push(&mut self, j: &Junction, owner: usize) {
        let pw = lohuwika_math::powf;
        let cz = j.cj0 / pw(1.0 - j.fc, 1.0 + j.m);
        self.sqrt = j.m == 0.5 && (self.sqrt || self.a.is_empty());
        self.transit |= j.tt > 0.0;
        self.a.push(j.a as u32);
        self.k.push(j.b as u32);
        self.owner.push(owner as u32);
        self.tt.push(j.tt);
        self.cj.push(j.cj0);
        self.iv.push(1.0 / j.vj);
        self.m.push(j.m);
        self.scale.push(j.vj * j.cj0 / (1.0 - j.m));
        self.fv.push(j.fc * j.vj);
        self.c0
            .push(j.cj0 * j.vj * (1.0 - pw(1.0 - j.fc, 1.0 - j.m)) / (1.0 - j.m));
        self.c1.push(cz * (1.0 - j.fc * (1.0 + j.m)));
        self.c2.push(cz * j.m / (2.0 * j.vj));
        for v in [&mut self.v, &mut self.q, &mut self.cap] {
            v.push(0.0);
        }
    }

    #[inline(always)]
    fn eval(&mut self) {
        if self.sqrt {
            self.eval_with(|arg, _| 1.0 / arg.sqrt());
        } else {
            self.eval_with(|arg, m| exp(-m * ln(arg)));
        }
    }

    #[inline(always)]
    fn eval_with(&mut self, power: impl Fn(f64, f64) -> f64) {
        let n = self.v.len();
        let (v, q, cap) = (&self.v[..n], &mut self.q[..n], &mut self.cap[..n]);
        let (iv, m, fv) = (&self.iv[..n], &self.m[..n], &self.fv[..n]);
        let (cj, scale) = (&self.cj[..n], &self.scale[..n]);
        let (c0, c1, c2) = (&self.c0[..n], &self.c1[..n], &self.c2[..n]);
        for j in 0..n {
            let (v, fv) = (v[j], fv[j]);
            let forward = v >= fv;
            let arg = 1.0 - (if forward { 0.0 } else { v }) * iv[j];
            let s = power(arg, m[j]);
            let q_rev = scale[j] * (1.0 - arg * s);
            let c_rev = cj[j] * s;
            let q_fwd = c0[j] + c1[j] * (v - fv) + c2[j] * (v * v - fv * fv);
            let c_fwd = c1[j] + 2.0 * c2[j] * v;
            q[j] = if forward { q_fwd } else { q_rev };
            cap[j] = if forward { c_fwd } else { c_rev };
        }
    }
}

/// All devices that change in every Newton iteration.
#[derive(Debug, Default)]
pub(super) struct Devices {
    pub junctions: Junctions,
    pub mosfets: Mosfets,
    pub charges: Charges,
    pub early: Early,
    pub leds: Leds,
    pub saturating: Saturating,
    avx2: bool,
}

/// `v[i] = x[a[i]] - x[k[i]]`.
#[inline(always)]
fn across(x: &[f64], a: &[u32], k: &[u32], v: &mut [f64]) {
    for ((v, &a), &k) in v.iter_mut().zip(a).zip(k) {
        *v = x[a as usize] - x[k as usize];
    }
}

/// `body` as a method, on AVX2 CPUs compiled for AVX2.
macro_rules! dispatched {
    ($(#[$doc:meta])* $name:ident, $avx2:ident, $body:ident, ($($arg:ident: $ty:ty),*) -> $out:ty) => {
        $(#[$doc])*
        #[allow(clippy::too_many_arguments)]
        pub(super) fn $name(&mut self, $($arg: $ty),*) -> $out {
            #[cfg(target_arch = "x86_64")]
            if self.avx2 {
                // SAFETY: `avx2` is only set when the CPU has AVX2.
                return unsafe { self.$avx2($($arg),*) };
            }
            self.$body($($arg),*)
        }
        #[cfg(target_arch = "x86_64")]
        #[target_feature(enable = "avx2")]
        #[allow(clippy::too_many_arguments)]
        unsafe fn $avx2(&mut self, $($arg: $ty),*) -> $out {
            self.$body($($arg),*)
        }
    };
}

impl Devices {
    /// `simd`: use wider registers than the base of the target if the CPU has them.
    pub(super) fn new(simd: bool) -> Self {
        #[cfg(target_arch = "x86_64")]
        let avx2 = simd && std::arch::is_x86_feature_detected!("avx2");
        #[cfg(not(target_arch = "x86_64"))]
        let avx2 = false && simd;
        Self {
            avx2,
            ..Self::default()
        }
    }

    /// Numbers of junctions, MOSFETs and charges.
    pub(super) fn counts(&self) -> (usize, usize, usize) {
        (
            self.junctions.v.len(),
            self.mosfets.k.len(),
            self.charges.v.len(),
        )
    }

    /// Every charge comes after the charges of the junctions before its own, and there is no
    /// lane that [`part`](Self::part) does not split (Early effect, LED strands, saturating
    /// inductors: those runs stay on one core, LoHuWiKa#008).
    pub(super) fn in_order(&self) -> bool {
        let others = self.early.be.is_empty() && self.leds.a.is_empty();
        others
            && self.saturating.i.is_empty()
            && self.charges.owner.windows(2).all(|w| w[0] <= w[1])
    }

    /// Part `k` of `size`, and the numbers of its first junction, MOSFET and charge.
    pub(super) fn part(&self, k: usize, size: usize) -> (Self, [usize; 3]) {
        let (ne, nm, _) = self.counts();
        let cut = |n: usize, k: usize| n * k / size;
        let (e, m) = (cut(ne, k)..cut(ne, k + 1), cut(nm, k)..cut(nm, k + 1));
        let owner = |j: usize| self.charges.owner.partition_point(|&o| (o as usize) < j);
        let c = owner(e.start)..owner(e.end);
        let (j, f, q) = (&self.junctions, &self.mosfets, &self.charges);
        let ints = |v: &[u32], r: &std::ops::Range<usize>| v[r.clone()].to_vec();
        let reals = |v: &[f64], r: &std::ops::Range<usize>| v[r.clone()].to_vec();
        let part = Self {
            junctions: Junctions {
                a: ints(&j.a, &e),
                k: ints(&j.k, &e),
                is: reals(&j.is, &e),
                iv: reals(&j.iv, &e),
                knee: reals(&j.knee, &e),
                islope: reals(&j.islope, &e),
                v: reals(&j.v, &e),
                i: reals(&j.i, &e),
                g: reals(&j.g, &e),
                next: reals(&j.next, &e),
            },
            mosfets: Mosfets {
                d: ints(&f.d, &m),
                g: ints(&f.g, &m),
                s: ints(&f.s, &m),
                k: reals(&f.k, &m),
                vt: reals(&f.vt, &m),
                lambda: reals(&f.lambda, &m),
                sign: reals(&f.sign, &m),
                v: std::array::from_fn(|i| reals(&f.v[i], &m)),
            },
            charges: Charges {
                a: ints(&q.a, &c),
                k: ints(&q.k, &c),
                owner: q.owner[c.clone()]
                    .iter()
                    .map(|o| o - e.start as u32)
                    .collect(),
                tt: reals(&q.tt, &c),
                cj: reals(&q.cj, &c),
                iv: reals(&q.iv, &c),
                m: reals(&q.m, &c),
                scale: reals(&q.scale, &c),
                fv: reals(&q.fv, &c),
                c0: reals(&q.c0, &c),
                c1: reals(&q.c1, &c),
                c2: reals(&q.c2, &c),
                transit: q.transit,
                sqrt: q.sqrt,
                v: reals(&q.v, &c),
                q: reals(&q.q, &c),
                cap: reals(&q.cap, &c),
            },
            avx2: self.avx2,
            ..Self::default()
        };
        (part, [e.start, m.start, c.start])
    }

    dispatched!(
        /// Conductances `g` (junctions, MOSFET gds, MOSFET gm, charges, Early effect, LED
        /// strands, saturating inductors) and companion currents `j` (the same without the
        /// MOSFET gm) at the unknowns `x` (ground first). `ca`, `trap`:
        /// integration formula, `q0` and `iq0`: charge and its current at the last point.
        linearise, linearise_avx2, linearise_body,
        (x: &[f64], g: &mut [f64], j: &mut [f64], ca: f64, trap: f64, q0: &[f64], iq0: &[f64]) -> ()
    );

    #[inline(always)]
    #[allow(clippy::too_many_arguments)]
    fn linearise_body(
        &mut self,
        x: &[f64],
        g: &mut [f64],
        j: &mut [f64],
        ca: f64,
        trap: f64,
        q0: &[f64],
        iq0: &[f64],
    ) {
        let (ne, nm) = (self.junctions.v.len(), self.mosfets.k.len());
        let (ge, g) = g.split_at_mut(ne);
        let (gds, g) = g.split_at_mut(nm);
        let (gm, gq) = g.split_at_mut(nm);
        let (je, j) = j.split_at_mut(ne);
        let (jm, jq) = j.split_at_mut(nm);
        if ne > 0 {
            let e = &mut self.junctions;
            across(x, &e.a, &e.k, &mut e.v);
            e.eval();
            for i in 0..ne {
                ge[i] = e.g[i];
                je[i] = e.g[i] * e.v[i] - e.i[i];
            }
        }
        if nm > 0 {
            let m = &mut self.mosfets;
            for (v, at) in m.v.iter_mut().zip([&m.d, &m.g, &m.s]) {
                for (v, &at) in v.iter_mut().zip(at) {
                    *v = x[at as usize];
                }
            }
            m.eval(gds, gm, jm);
        }
        let nq = self.charges.v.len();
        let (gq, ga) = gq.split_at_mut(nq);
        let (jq, ja) = jq.split_at_mut(nq);
        let na = self.early.be.len();
        if na > 0 {
            self.early.eval(&self.junctions, ga, ja);
        }
        if !self.leds.a.is_empty() {
            let l = &mut self.leds;
            across(x, &l.a, &l.k, &mut l.v);
            l.eval(&mut ga[2 * na..], &mut ja[na..]);
        }
        if !self.saturating.i.is_empty() {
            let nl = self.leds.a.len();
            let (g, j) = (&mut ga[2 * na + nl..], &mut ja[na + nl..]);
            self.saturating.eval(x, ca, g, j);
        }
        if nq > 0 {
            self.charge_body(x);
            let c = &self.charges;
            let (v, q, cap) = (&c.v[..nq], &c.q[..nq], &c.cap[..nq]);
            let (gq, jq) = (&mut gq[..nq], &mut jq[..nq]);
            let (q0, iq0) = (&q0[..nq], &iq0[..nq]);
            for i in 0..nq {
                gq[i] = ca * cap[i];
                jq[i] = gq[i] * v[i] - (ca * (q[i] - q0[i]) - trap * iq0[i]);
            }
        }
    }

    dispatched!(
        /// Charges at `x`, also of the junction currents when there is a transit time.
        charge, charge_avx2, charge_at, (x: &[f64]) -> ()
    );

    dispatched!(
        /// Largest change of a junction voltage between the last [`linearise`](Self::linearise)
        /// and `x`, of those that conduct (forward or in breakdown) in one of the two.
        largest_move, largest_move_avx2, largest_move_body, (x: &[f64]) -> f64
    );

    #[inline(always)]
    fn largest_move_body(&mut self, x: &[f64]) -> f64 {
        const LANES: usize = 4;
        let e = &mut self.junctions;
        across(x, &e.a, &e.k, &mut e.next);
        let larger = |a: f64, b: f64| if b > a { b } else { a };
        let moved = |v: f64, next: f64, knee: f64| {
            let forward = larger(v, next) > 0.4;
            let back = larger(-v, -next) - knee > 0.4;
            let d = (next - v).abs();
            if forward | back {
                d
            } else {
                0.0
            }
        };
        let mut top = [0.0_f64; LANES];
        let (v, next, knee) = (
            e.v.chunks_exact(LANES),
            e.next.chunks_exact(LANES),
            e.knee.chunks_exact(LANES),
        );
        let rest = v
            .remainder()
            .iter()
            .zip(next.remainder())
            .zip(knee.remainder());
        let last = rest.fold(0.0, |m, ((&v, &n), &k)| larger(m, moved(v, n, k)));
        for ((v, next), knee) in v.zip(next).zip(knee) {
            for i in 0..LANES {
                top[i] = larger(top[i], moved(v[i], next[i], knee[i]));
            }
        }
        top.into_iter().fold(last, larger)
    }

    #[inline(always)]
    fn charge_at(&mut self, x: &[f64]) {
        if self.charges.transit {
            let e = &mut self.junctions;
            across(x, &e.a, &e.k, &mut e.v);
            e.eval();
        }
        self.charge_body(x);
    }

    /// Charges at `x`; the junction currents must be up to date.
    #[inline(always)]
    fn charge_body(&mut self, x: &[f64]) {
        let (c, e) = (&mut self.charges, &self.junctions);
        across(x, &c.a, &c.k, &mut c.v);
        c.eval();
        if c.transit {
            for i in 0..c.v.len() {
                let o = c.owner[i] as usize;
                c.q[i] += c.tt[i] * e.i[o];
                c.cap[i] += c.tt[i] * e.g[o];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::circuit::device::{junction_charge, limited_exp, mos_id, pmos_id};

    fn close(a: f64, b: f64, rel: f64) -> bool {
        a == b || (a - b).abs() <= rel * a.abs().max(b.abs())
    }

    #[test]
    fn exp_and_ln_are_within_three_ulp() {
        for i in -50_000..=100_000 {
            let x = f64::from(i) * 1e-3;
            let (a, b) = (exp(x), lohuwika_math::exp(x));
            assert!(close(a, b, 3.0 * f64::EPSILON), "exp({x}) = {a}, {b}");
            let y = lohuwika_math::exp(x * 0.3);
            let (a, b) = (ln(y), lohuwika_math::ln(y));
            let tiny = (a - b).abs() < 1e-16;
            assert!(
                tiny || close(a, b, 3.0 * f64::EPSILON),
                "ln({y}) = {a}, {b}"
            );
        }
    }

    fn both(mut f: impl FnMut(bool) -> Vec<f64>) -> Vec<f64> {
        let (a, b) = (f(false), f(true));
        let bits = |v: &[f64]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(&a), bits(&b), "the register width changes the result");
        a
    }

    #[test]
    fn junctions_follow_the_device_law() {
        let volts: Vec<f64> = (-400..400).map(|i| f64::from(i) * 0.011).collect();
        let (is, vt, knee, slope) = (1e-14, 0.026, 3.0, 0.03);
        let out = both(|simd| {
            let mut d = Devices::new(simd);
            let mut x = vec![0.0];
            for &v in &volts {
                d.junctions.push(x.len(), 0, [is, vt, knee, slope]);
                x.push(v);
            }
            let n = volts.len();
            let (mut g, mut j) = (vec![0.0; n], vec![0.0; n]);
            d.linearise(&x, &mut g, &mut j, 1.0, 0.0, &[], &[]);
            g.extend(&d.junctions.i);
            g
        });
        for (k, &v) in volts.iter().enumerate() {
            let (g, i) = (out[k], out[volts.len() + k]);
            let (want, slope) = if v < -knee {
                let a = -(v + knee) / slope;
                (-is * limited_exp(a), is * lohuwika_math::exp(a) / slope)
            } else {
                let e = lohuwika_math::exp((v / vt).clamp(-50.0, 100.0));
                (is * (limited_exp(v / vt) - 1.0), is * e / vt)
            };
            assert!(
                (i - want).abs() <= 1e-12 * want.abs() + 1e-28,
                "{v}: {i} {want}"
            );
            assert!(close(g, slope, 1e-12), "{v}: {g} {slope}");
        }
    }

    #[test]
    fn early_effect_follows_the_device_law() {
        // Collector current of the general solver (`transient.rs`, NPN) and its slopes by a
        // central difference.
        let (is, vt, br, iaf, iar) = (1e-14, 0.026, 2.0, 1.0 / 50.0, 1.0 / 20.0);
        let ic = |vbe: f64, vbc: f64| {
            let icc = is * (limited_exp(vbe / vt) - 1.0);
            let iec = is * (limited_exp(vbc / vt) - 1.0);
            (icc - iec) * (1.0 - vbc * iaf - vbe * iar) - iec / br
        };
        let points: Vec<(f64, f64)> = (0..40)
            .flat_map(|a| (0..40).map(move |b| (f64::from(a) * 0.02, f64::from(b) * 0.02 - 0.3)))
            .collect();
        let out = both(|simd| {
            let mut d = Devices::new(simd);
            let mut x = vec![0.0];
            for &(vbe, vbc) in &points {
                let be = d.junctions.push(x.len(), 0, [is, vt, 0.0, 1.0]);
                let bc = d.junctions.push(x.len() + 1, 0, [is, vt, 0.0, 1.0]);
                d.early.push(be, bc, [iaf, iar, br]);
                x.extend([vbe, vbc]);
            }
            let (ne, na) = (2 * points.len(), points.len());
            let (mut g, mut j) = (vec![0.0; ne + 2 * na], vec![0.0; ne + na]);
            d.linearise(&x, &mut g, &mut j, 1.0, 0.0, &[], &[]);
            let mut out = g[ne..].to_vec();
            out.extend(&j[ne..]);
            out
        });
        let na = points.len();
        for (k, &(vbe, vbc)) in points.iter().enumerate() {
            let (g_be, g_bc, j) = (out[2 * k], out[2 * k + 1], out[2 * na + k]);
            let want = ic(vbe, vbc);
            let got = g_be * vbe + g_bc * vbc - j;
            assert!(
                close(got, want, 1e-9) || (got - want).abs() < 1e-24,
                "{vbe} {vbc}: {got} {want}"
            );
            let h = 1e-6;
            let d_be = (ic(vbe + h, vbc) - ic(vbe - h, vbc)) / (2.0 * h);
            let d_bc = (ic(vbe, vbc + h) - ic(vbe, vbc - h)) / (2.0 * h);
            let tol = |d: f64| 1e-6 * d.abs() + 1e-20;
            assert!(
                (g_be - d_be).abs() <= tol(d_be),
                "{vbe} {vbc}: {g_be} {d_be}"
            );
            assert!(
                (g_bc - d_bc).abs() <= tol(d_bc),
                "{vbe} {vbc}: {g_bc} {d_bc}"
            );
        }
    }

    #[test]
    fn led_strands_follow_the_curve() {
        // Far below the knee (exponent clamp), around it, far above; small and large `p`.
        let curves = [
            (15.0, 18.0, 0.25, 1.1),
            (9.0, 2.0, 0.01, 2.5),
            (200.0, 3.0, 0.15, 0.6),
        ];
        let volts: Vec<f64> = (-300..300).map(|i| f64::from(i) * 0.1).collect();
        for (k, u0, s, p) in curves {
            let curve = LedCurve {
                k,
                u0,
                s,
                p,
                temp_c: 45.0,
                ..LedCurve::default()
            };
            let out = both(|simd| {
                let mut d = Devices::new(simd);
                let mut x = vec![0.0];
                for &v in &volts {
                    d.leds.push(x.len(), 0, &curve);
                    x.push(v);
                }
                let n = volts.len();
                let (mut g, mut j) = (vec![0.0; n], vec![0.0; n]);
                d.linearise(&x, &mut g, &mut j, 1.0, 0.0, &[], &[]);
                g.extend(j);
                g
            });
            for (i, &u) in volts.iter().enumerate() {
                let (g, j) = (out[i], out[volts.len() + i]);
                let (want_g, want_i) = (curve.siemens(u), curve.amps(u));
                let got_i = g * u - j;
                // Relative 1e-12, or 1e-12 of the largest current (cancellation in `g u - j`).
                let tol = |w: f64| 1e-12 * w.abs() + 1e-12 * curve.amps(30.0).abs() + 1e-280;
                assert!(
                    (g - want_g).abs() <= 1e-12 * want_g.abs() + 1e-280,
                    "{u}: {g} {want_g}"
                );
                assert!(
                    (got_i - want_i).abs() <= tol(want_i),
                    "{u}: {got_i} {want_i}"
                );
            }
        }
    }

    #[test]
    fn mosfets_follow_the_device_law_in_every_region() {
        let (k, vt, la) = (2e-4, 0.7, 0.02);
        let mut points = vec![];
        for d in -6..=6 {
            for g in -6..=6 {
                points.push([f64::from(d) * 0.61, f64::from(g) * 0.57, 0.13]);
            }
        }
        let n = 2 * points.len();
        let out = both(|simd| {
            let mut dev = Devices::new(simd);
            let mut x = vec![0.0];
            for sign in [1.0, -1.0] {
                for p in &points {
                    let at = x.len();
                    dev.mosfets.push([at, at + 1, at + 2], [k, vt, la, sign]);
                    x.extend(p);
                }
            }
            let (mut g, mut j) = (vec![0.0; 2 * n], vec![0.0; n]);
            dev.linearise(&x, &mut g, &mut j, 1.0, 0.0, &[], &[]);
            g.extend(j);
            g
        });
        for i in 0..n {
            let [d, g, s] = points[i % points.len()];
            let law = |d: f64, g: f64| {
                if i < points.len() {
                    mos_id(d, g, s, k, vt, la)
                } else {
                    pmos_id(d, g, s, k, -vt, la)
                }
            };
            let (gds, gm) = (out[i], out[n + i]);
            let current = gds * (d - s) + gm * (g - s) - out[2 * n + i];
            assert!((current - law(d, g)).abs() < 1e-17, "{i}: {current}");
            let h = 1e-6;
            let num = (law(d + h, g) - law(d - h, g)) / (2.0 * h);
            assert!((gds - num).abs() < 1e-9, "{i}: gds {gds} {num}");
            let num = (law(d, g + h) - law(d, g - h)) / (2.0 * h);
            assert!((gm - num).abs() < 1e-9, "{i}: gm {gm} {num}");
        }
    }

    #[test]
    fn charges_equal_junction_charge() {
        for m in [0.5, 0.33] {
            let j = Junction {
                a: 1,
                b: 0,
                cj0: 2e-12,
                vj: 0.8,
                m,
                fc: 0.5,
                tt: 3e-9,
                is: 1e-14,
                vt: 0.026,
                knee: 0.0,
                slope: 1.0,
                part: 0,
                role: "",
            };
            let volts: Vec<f64> = (-300..90).map(|i| f64::from(i) * 0.01).collect();
            let out = both(|simd| {
                let mut d = Devices::new(simd);
                let mut x = vec![0.0];
                for &v in &volts {
                    d.junctions.push(x.len(), 0, [j.is, j.vt, 0.0, 1.0]);
                    d.charges.push(&Junction { a: x.len(), ..j }, x.len() - 1);
                    x.push(v);
                }
                d.charge(&x);
                let mut out = d.charges.q.clone();
                out.extend(&d.charges.cap);
                out
            });
            for (k, &v) in volts.iter().enumerate() {
                let (q, cap) = junction_charge(&j, v);
                assert!(
                    (out[k] - q).abs() < 1e-12 * q.abs() + 1e-26,
                    "{v}: {} {q}",
                    out[k]
                );
                assert!(close(out[volts.len() + k], cap, 1e-12), "{v}: {cap}");
            }
        }
    }

    #[test]
    fn exp_and_ln_hold_at_the_ends_of_their_ranges() {
        for x in [-707.9, -700.0, 700.0, 708.9] {
            let (a, b) = (exp(x), lohuwika_math::exp(x));
            assert!(close(a, b, 3.0 * f64::EPSILON), "exp({x}) = {a}, {b}");
        }
        for x in [f64::MIN_POSITIVE, 1e-300, 1e300, f64::MAX] {
            let (a, b) = (ln(x), lohuwika_math::ln(x));
            assert!(close(a, b, 3.0 * f64::EPSILON), "ln({x}) = {a}, {b}");
        }
    }
}
