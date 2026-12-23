// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Rational model of a curve over the frequency by vector fitting (LoHuWiKa#079,
//! `docs/api/fit-rational.md`), and a passive model of an impedance.
//!
//! Written from the papers:
//! - B. Gustavsen, A. Semlyen, "Rational approximation of frequency domain responses by vector
//!   fitting", IEEE Trans. Power Delivery 14 (3), 1999: the method.
//! - B. Gustavsen, "Improving the pole relocating properties of vector fitting", IEEE Trans. Power
//!   Delivery 21 (3), 2006: the relaxed condition instead of a fixed constant term.
//! - B. Gustavsen, A. Semlyen, "Enforcing passivity for admittance matrices approximated by
//!   rational functions", IEEE Trans. Power Systems 16 (1), 2001: the smallest change of the
//!   residues under limits for the real part.

use crate::linalg::{eigenvalues, shortest, Complex, LeastSquares};

/// Iterations of the pole relocation.
pub const ITERATIONS: usize = 50;
/// Directions of the least squares problems weaker than this do not count.
const RANK: f64 = 1e-13;
/// Terms with less influence than this on every sample, relative, are left out.
const NO_EFFECT: f64 = 1e-9;
/// The same for the constant and the `s` term. Rounding leaves some 1e-10 of them.
const NO_EFFECT_DIRECT: f64 = 1e-6;
/// Factor by which a pole may lie outside of the samples.
const FAR: f64 = 1e6;
/// Smallest damping of a pole, relative to its frequency.
const DAMPING: f64 = 1e-9;

/// One value of the curve at `omega` rad/s, above 0. The value is not 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub omega: f64,
    pub value: Complex,
}

/// A real pole, or a pole with `im > 0` and its conjugate, in rad/s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pole {
    Real(f64),
    Pair { re: f64, im: f64 },
}

impl Pole {
    fn order(self) -> usize {
        match self {
            Self::Real(_) => 1,
            Self::Pair { .. } => 2,
        }
    }

    /// Real part.
    pub fn re(self) -> f64 {
        match self {
            Self::Real(re) | Self::Pair { re, .. } => re,
        }
    }

    /// Distance from 0.
    pub fn size(self) -> f64 {
        match self {
            Self::Real(re) => re.abs(),
            Self::Pair { re, im } => Complex::new(re, im).abs(),
        }
    }

    /// The parts of the curve at `s` that this pole can have: one for a real pole, two for a pair
    /// (real and imaginary part of the residue).
    fn parts(self, s: Complex) -> [Complex; 2] {
        let one = Complex::new(1.0, 0.0);
        match self {
            Self::Real(p) => [one / (s - Complex::new(p, 0.0)), Complex::default()],
            Self::Pair { re, im } => {
                let a = one / (s - Complex::new(re, im));
                let b = one / (s - Complex::new(re, -im));
                [a + b, (a - b) * Complex::new(0.0, 1.0)]
            }
        }
    }
}

/// A pole with its residue; for a pair the residue of the pole with `im > 0`, the other one has
/// the conjugate residue. A real pole has a real residue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Term {
    pub pole: Pole,
    pub residue: Complex,
}

impl Term {
    fn at(&self, s: Complex) -> Complex {
        let [a, b] = self.pole.parts(s);
        a.scale(self.residue.re) + b.scale(self.residue.im)
    }
}

/// `H(s) = sum of terms + direct + s * slope`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Model {
    pub terms: Vec<Term>,
    pub direct: f64,
    pub slope: f64,
}

impl Model {
    /// H at `omega` rad/s.
    pub fn at(&self, omega: f64) -> Complex {
        let s = Complex::new(0.0, omega);
        let sum = Complex::new(self.direct, omega * self.slope);
        self.terms.iter().fold(sum, |h, t| h + t.at(s))
    }

    /// Real part at `omega`, and the sum of the sizes of its parts (scale of the rounding).
    fn real(&self, omega: f64) -> (f64, f64) {
        let s = Complex::new(0.0, omega);
        let start = (self.direct, self.direct.abs());
        self.terms.iter().fold(start, |(re, size), t| {
            let h = t.at(s);
            (re + h.re, size + h.abs())
        })
    }

    /// Root of the mean squared relative error.
    fn error(&self, samples: &[Sample]) -> f64 {
        let square = |s: &Sample| {
            let e = (self.at(s.omega) - s.value).abs() / s.value.abs();
            e * e
        };
        (samples.iter().map(square).sum::<f64>() / samples.len() as f64).sqrt()
    }
}

#[derive(Clone, Debug)]
pub struct Options {
    /// Number of poles, a pair counts twice.
    pub order: usize,
    /// With a term `s * slope`, `slope >= 0`: the inductance in series of an impedance.
    pub slope: bool,
    pub iterations: usize,
    /// Start poles instead of pairs spread over the samples.
    pub start: Option<Vec<Pole>>,
}

/// Result of [`fit`].
#[derive(Clone, Debug)]
pub struct Fit {
    pub model: Model,
    /// Poles without effect on any sample, not part of the model.
    pub unused: usize,
    pub iterations: usize,
    pub converged: bool,
}

/// Fits a model with stable poles to `samples` (rising `omega`, at least one). Every sample counts
/// with its relative error, so that small and large values fit alike in dB.
///
/// ```
/// use lohuwika_math::linalg::Complex;
/// use lohuwika_math::vector_fit::{fit, Options, Sample, ITERATIONS};
/// // 50 Ohm parallel to 1 uF: one pole at -20000 rad/s.
/// let h = |w: f64| Complex::new(50.0, 0.0) / Complex::new(1.0, w * 50e-6);
/// let samples: Vec<_> = (1..40).map(|k| f64::from(k) * 5e3)
///     .map(|omega| Sample { omega, value: h(omega) }).collect();
/// let options = Options { order: 1, slope: true, iterations: ITERATIONS, start: None };
/// let fit = fit(&samples, &options);
/// assert!(fit.converged);
/// assert!((fit.model.terms[0].pole.re() + 2e4).abs() < 1e-3);
/// ```
pub fn fit(samples: &[Sample], options: &Options) -> Fit {
    let range = Range::of(samples);
    let mut poles = match &options.start {
        Some(p) => p.clone(),
        None => start_poles(samples, options.order),
    };
    let mut best = residues(samples, &stable(&poles, &range), options.slope);
    let mut least = best.error(samples);
    let mut before = f64::INFINITY;
    let (mut iterations, mut quiet) = (0, 0);
    while iterations < options.iterations && quiet < 2 {
        iterations += 1;
        let Some(moved) = relocate(samples, &poles, options.slope, &range) else {
            break;
        };
        poles = stable(&moved, &range);
        let model = residues(samples, &poles, options.slope);
        let error = model.error(samples);
        // Poles without effect never settle, so the error decides and not the poles.
        let settled = (error - before).abs() <= 1e-3 * error + 1e-9;
        quiet = if settled { quiet + 1 } else { 0 };
        before = error;
        if error < least {
            least = error;
            best = model;
        }
    }
    let all: usize = best.terms.iter().map(|t| t.pole.order()).sum();
    best.terms.retain(|t| {
        samples
            .iter()
            .any(|s| t.at(Complex::new(0.0, s.omega)).abs() > NO_EFFECT * s.value.abs())
    });
    let used: usize = best.terms.iter().map(|t| t.pole.order()).sum();
    Fit {
        model: best,
        unused: all - used,
        iterations,
        converged: quiet >= 2,
    }
}

/// First and last frequency, and the one in the middle of both on the logarithmic axis.
struct Range {
    low: f64,
    high: f64,
    middle: f64,
}

impl Range {
    fn of(samples: &[Sample]) -> Self {
        let low = samples.first().map_or(1.0, |s| s.omega);
        let high = samples.last().map_or(1.0, |s| s.omega);
        Self {
            low,
            high,
            middle: low.sqrt() * high.sqrt(),
        }
    }
}

/// Weakly damped pairs at the frequencies of samples in equal steps of the number, so they are
/// dense where the samples are dense. An odd order has a real pole too.
fn start_poles(samples: &[Sample], order: usize) -> Vec<Pole> {
    let pairs = order / 2;
    let at = |part: f64| samples[((samples.len() - 1) as f64 * part) as usize].omega;
    let mut poles: Vec<Pole> = (0..pairs)
        .map(|k| {
            let im = at((k as f64 + 0.5) / pairs as f64);
            Pole::Pair {
                re: -im / 100.0,
                im,
            }
        })
        .collect();
    if order % 2 == 1 {
        poles.push(Pole::Real(-at(0.5)));
    }
    poles
}

/// Poles on the right go to the left. The frequencies stay where the samples still see them.
fn stable(poles: &[Pole], range: &Range) -> Vec<Pole> {
    let (low, high) = (range.low / FAR, range.high * FAR);
    let one = |p: &Pole| match *p {
        Pole::Real(re) => Pole::Real(-re.abs().clamp(low, high)),
        Pole::Pair { re, im } => {
            let im = im.clamp(low, high);
            Pole::Pair {
                re: -re.abs().clamp(im * DAMPING, high),
                im,
            }
        }
    };
    poles.iter().map(one).collect()
}

/// Values of all parts of the poles at `s`.
fn basis(poles: &[Pole], s: Complex) -> Vec<Complex> {
    let of = |p: &Pole| p.parts(s).into_iter().take(p.order());
    poles.iter().flat_map(of).collect()
}

/// One step: `sigma(s) = sum c~ / (s - a) + d~` and `sigma H` get the same poles, then the zeros of
/// sigma are the new poles. The relaxed condition: the mean of `Re sigma` over the samples is 1.
fn relocate(samples: &[Sample], poles: &[Pole], slope: bool, range: &Range) -> Option<Vec<Pole>> {
    // Frequencies relative to the middle, so that all numbers are near 1.
    let scaled = |p: &Pole, k: f64| match *p {
        Pole::Real(re) => Pole::Real(re * k),
        Pole::Pair { re, im } => Pole::Pair {
            re: re * k,
            im: im * k,
        },
    };
    let poles: Vec<Pole> = poles
        .iter()
        .map(|p| scaled(p, 1.0 / range.middle))
        .collect();
    let n: usize = poles.iter().map(|p| p.order()).sum();
    // With a fixed d~ when the relaxed condition gives one near 0 (paper of 2006).
    let solve = |fixed: Option<f64>| {
        let first = n + 1 + usize::from(slope);
        let mut system = LeastSquares::new(first + n + usize::from(fixed.is_none()));
        let mut mean = vec![0.0; n];
        for sample in samples {
            let s = Complex::new(0.0, sample.omega / range.middle);
            let size = sample.value.abs();
            let weight = 1.0 / size;
            let h = sample.value.scale(weight);
            let parts = basis(&poles, s);
            let mut row: Vec<Complex> = parts.iter().map(|p| p.scale(weight)).collect();
            row.push(Complex::new(weight, 0.0));
            if slope {
                row.push(s.scale(weight));
            }
            row.extend(parts.iter().map(|p| -(*p * h)));
            let right = match fixed {
                Some(d) => h.scale(d),
                None => {
                    row.push(-h);
                    Complex::default()
                }
            };
            let (re, im): (Vec<f64>, Vec<f64>) = row.iter().map(|z| (z.re, z.im)).unzip();
            system.push(&re, right.re);
            system.push(&im, right.im);
            for (m, p) in mean.iter_mut().zip(&parts) {
                *m += p.re;
            }
        }
        if fixed.is_none() {
            // Weight of the paper: size of the weighted curve over the number of samples.
            let count = samples.len() as f64;
            let weight = 1.0 / count.sqrt();
            let mut row = vec![0.0; first];
            row.extend(mean.iter().map(|m| m * weight));
            row.push(count * weight);
            system.push(&row, count * weight);
        }
        let mut x = system.solve(RANK);
        x.drain(..first);
        let d = fixed.or_else(|| x.pop()).unwrap_or(1.0);
        (x, d)
    };
    let (mut c, mut d) = solve(None);
    if d.abs() < 1e-8 {
        let fixed = if d < 0.0 { -1e-8 } else { 1e-8 };
        (c, d) = solve(Some(fixed));
    }
    // Zeros of sigma: eigenvalues of A - b c~^T / d~.
    let mut a = vec![vec![0.0; n]; n];
    let mut k = 0;
    for p in &poles {
        let (gain, rows) = match *p {
            Pole::Real(re) => (1.0, vec![vec![re]]),
            Pole::Pair { re, im } => (2.0, vec![vec![re, im], vec![-im, re]]),
        };
        for (i, row) in rows.iter().enumerate() {
            a[k + i][k..k + row.len()].copy_from_slice(row);
        }
        for (v, c) in a[k].iter_mut().zip(&c) {
            *v -= gain * c / d;
        }
        k += rows.len();
    }
    let zeros = eigenvalues(&a)?;
    let pole = |z: &Complex| {
        if z.im == 0.0 {
            Some(Pole::Real(z.re))
        } else {
            // One of the two stands for both.
            (z.im > 0.0).then_some(Pole::Pair { re: z.re, im: z.im })
        }
    };
    let zeros = zeros.iter().filter_map(pole);
    Some(zeros.map(|p| scaled(&p, range.middle)).collect())
}

/// Which of the two terms without a pole are there.
#[derive(Clone, Copy)]
struct Extra {
    direct: bool,
    slope: bool,
}

/// Least squares problem of the residues, constant and `s` term, relative errors.
fn residue_system(samples: &[Sample], poles: &[Pole], extra: Extra) -> LeastSquares {
    let n: usize = poles.iter().map(|p| p.order()).sum();
    let mut system = LeastSquares::new(n + usize::from(extra.direct) + usize::from(extra.slope));
    for sample in samples {
        let weight = 1.0 / sample.value.abs();
        let row = unknowns(poles, extra, sample.omega);
        let re: Vec<f64> = row.iter().map(|z| z.re * weight).collect();
        let im: Vec<f64> = row.iter().map(|z| z.im * weight).collect();
        system.push(&re, sample.value.re * weight);
        system.push(&im, sample.value.im * weight);
    }
    system
}

/// Factors of the unknowns at `omega`, order of [`model`].
fn unknowns(poles: &[Pole], extra: Extra, omega: f64) -> Vec<Complex> {
    let mut row = basis(poles, Complex::new(0.0, omega));
    if extra.direct {
        row.push(Complex::new(1.0, 0.0));
    }
    if extra.slope {
        row.push(Complex::new(0.0, omega));
    }
    row
}

fn model(poles: &[Pole], extra: Extra, x: &[f64]) -> Model {
    let mut x = x.iter().copied();
    let mut next = |there: bool| if there { x.next().unwrap_or(0.0) } else { 0.0 };
    let terms = poles
        .iter()
        .map(|&pole| Term {
            pole,
            residue: Complex::new(next(true), next(pole.order() == 2)),
        })
        .collect();
    Model {
        terms,
        direct: next(extra.direct),
        slope: next(extra.slope),
    }
}

/// The model with these poles. A constant or `s` term that is only rounding is left out: as a part
/// of a circuit it would be a resistor or inductor of nearly 0.
fn residues(samples: &[Sample], poles: &[Pole], slope: bool) -> Model {
    let solve = |extra| {
        let x = residue_system(samples, poles, extra).solve(RANK);
        model(poles, extra, &x)
    };
    let seen = |f: &dyn Fn(f64) -> f64| {
        let part = |s: &Sample| f(s.omega).abs() > NO_EFFECT_DIRECT * s.value.abs();
        samples.iter().any(part)
    };
    let mut extra = Extra {
        direct: true,
        slope,
    };
    let mut m = solve(extra);
    if slope && (m.slope < 0.0 || !seen(&|w| m.slope * w)) {
        extra.slope = false;
        m = solve(extra);
    }
    if !seen(&|_| m.direct) {
        extra.direct = false;
        m = solve(extra);
        // Without the constant the `s` term may change its sign.
        if m.slope < 0.0 {
            extra.slope = false;
            m = solve(extra);
        }
    }
    m
}

/// Result of [`passivity`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Passivity {
    /// The real part is nowhere below 0 on the grid, not at 0 and not at infinity.
    pub passive: bool,
    /// Frequencies of the grid.
    pub points: usize,
    /// First and last frequency of the grid above 0, rad/s.
    pub low: f64,
    pub high: f64,
    /// Lowest real part and its frequency, rad/s.
    pub lowest: (f64, f64),
}

/// Frequencies for the check of the real part: 0, 100 per decade from 1e-3 times the lowest to
/// 1e3 times the highest frequency of samples and poles, 81 around every pair, and the lowest point
/// of every valley of the real part between them.
fn grid(model: &Model, samples: &[Sample]) -> Vec<f64> {
    let range = Range::of(samples);
    let sizes = || model.terms.iter().map(|t| t.pole.size());
    let low = sizes().fold(range.low, f64::min) * 1e-3;
    let high = sizes().fold(range.high, f64::max) * 1e3;
    let decades = crate::ln(high / low) / std::f64::consts::LN_10;
    let steps = (decades * 100.0).ceil().max(1.0) as usize;
    let mut all: Vec<f64> = (0..=steps)
        .map(|k| low * crate::exp(crate::ln(high / low) * k as f64 / steps as f64))
        .collect();
    all.push(0.0);
    all.extend(samples.iter().map(|s| s.omega));
    for t in &model.terms {
        if let Pole::Pair { re, im } = t.pole {
            // Dense near the peak, up to 100 times its half width.
            let near = (-40..=40).map(|k| {
                let part = f64::from(k) / 40.0;
                im + re.abs() * 100.0 * part * part * part
            });
            all.extend(near.filter(|w| *w > 0.0));
        }
    }
    all.sort_by(f64::total_cmp);
    all.dedup();
    let real: Vec<f64> = all.iter().map(|&w| model.real(w).0).collect();
    let valley = |k: &usize| real[*k] <= real[k - 1] && real[*k] <= real[k + 1];
    let valleys = (1..all.len() - 1).filter(valley);
    let lowest: Vec<f64> = valleys
        .map(|k| {
            // Golden section between the neighbours.
            let (mut a, mut b) = (all[k - 1], all[k + 1]);
            for _ in 0..40 {
                let step = (b - a) * 0.381_966_011_250_105;
                if model.real(a + step).0 < model.real(b - step).0 {
                    b -= step;
                } else {
                    a += step;
                }
            }
            (a + b) / 2.0
        })
        .collect();
    all.extend(lowest);
    all.sort_by(f64::total_cmp);
    all.dedup();
    all
}

/// True when a real part is below 0 by more than rounding.
fn negative((re, size): (f64, f64)) -> bool {
    re < -1e-12 * size
}

/// Checks that the impedance `model` takes no energy out of nothing: `Re H >= 0` on a dense grid,
/// the constant and the `s` term not below 0. A grid is no proof between its points.
pub fn passivity(model: &Model, samples: &[Sample]) -> Passivity {
    let grid = grid(model, samples);
    let mut passive = model.direct >= 0.0 && model.slope >= 0.0;
    let mut lowest = (f64::INFINITY, 0.0);
    for &w in &grid {
        let at = model.real(w);
        passive &= !negative(at);
        if at.0 < lowest.0 {
            lowest = (at.0, w);
        }
    }
    Passivity {
        passive,
        points: grid.len(),
        low: grid.get(1).copied().unwrap_or(0.0),
        high: grid.last().copied().unwrap_or(0.0),
        lowest,
    }
}

/// The passive impedance (see [`passivity`]) with the poles of `start` that is next to the samples.
pub fn passive(start: &Model, samples: &[Sample]) -> Model {
    let mut m = start.clone();
    if passivity(&m, samples).passive {
        return m;
    }
    let poles: Vec<Pole> = m.terms.iter().map(|t| t.pole).collect();
    let extra = Extra {
        direct: true,
        slope: start.slope > 0.0,
    };
    let system = residue_system(samples, &poles, extra);
    let best = system.clone().solve(RANK);
    let n = best.len();
    // |R (x - best)| is the growth of the error; a small part of every column keeps R regular.
    let mut full = LeastSquares::new(n);
    let triangle = system.triangle();
    for r in &triangle {
        full.push(r, 0.0);
    }
    for k in 0..n {
        let size = triangle.iter().map(|r| r[k] * r[k]).sum::<f64>().sqrt();
        let mut row = vec![0.0; n];
        row[k] = 1e-9 * size;
        full.push(&row, 0.0);
    }
    let r = full.triangle();
    // `g . x >= limit` for the unknowns x, as a limit for y = R (x - best).
    let limit = |g: &[f64], limit: f64| {
        let mut y = g.to_vec();
        for k in 0..n {
            let known: f64 = (0..k).map(|j| r[j][k] * y[j]).sum();
            y[k] = (y[k] - known) / r[k][k];
        }
        let now: f64 = g.iter().zip(&best).map(|(g, x)| g * x).sum();
        (y, limit - now)
    };
    let unit = |at: usize| -> Vec<f64> { (0..n).map(|k| f64::from(k == at)).collect() };
    let direct = n - 1 - usize::from(extra.slope);
    let smallest = samples.iter().map(|s| s.value.abs());
    let smallest = smallest.fold(f64::INFINITY, f64::min);
    // Above 0, so that the real part cannot fall below 0 behind the grid.
    let (mut rows, mut limits) = (Vec::new(), Vec::new());
    let mut add = |(row, l): (Vec<f64>, f64)| {
        rows.push(row);
        limits.push(l);
        shortest(&rows, &limits)
    };
    let mut y = add(limit(&unit(direct), 1e-6 * smallest));
    if extra.slope {
        y = add(limit(&unit(n - 1), 0.0));
    }
    for round in 0..40 {
        let Some(found) = &y else { break };
        // R x = y + R best
        let mut x = vec![0.0; n];
        for k in (0..n).rev() {
            let known: f64 = (k + 1..n).map(|j| r[k][j] * x[j]).sum();
            x[k] = (found[k] - known) / r[k][k];
        }
        for (x, b) in x.iter_mut().zip(&best) {
            *x += b;
        }
        m = model(&poles, extra, &x);
        // Rounding of the limit.
        m.slope = m.slope.max(0.0);
        let grid = grid(&m, samples);
        let real: Vec<(f64, f64)> = grid.iter().map(|&w| m.real(w)).collect();
        // The deepest point of every range below 0 becomes a limit.
        let mut margin = 1e-6;
        if round >= 10 {
            margin = 1e-4;
        }
        let mut deepest: Option<usize> = None;
        let mut below = Vec::new();
        for (k, at) in real.iter().enumerate() {
            if at.0 < 0.0 {
                if deepest.map_or(true, |d| at.0 < real[d].0) {
                    deepest = Some(k);
                }
            } else {
                below.extend(deepest.take());
            }
        }
        below.extend(deepest);
        if below.is_empty() && m.direct >= 0.0 {
            return m;
        }
        for k in below {
            let row = unknowns(&poles, extra, grid[k]);
            let row: Vec<f64> = row.iter().map(|z| z.re).collect();
            y = add(limit(&row, margin * m.at(grid[k]).abs()));
        }
    }
    // Always possible: a resistor in series.
    m.slope = m.slope.max(0.0);
    let lowest = passivity(&m, samples).lowest.0.min(m.direct);
    if lowest < 0.0 {
        m.direct -= lowest * (1.0 + 1e-9);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// Frequencies in rad/s, equal steps of the logarithm.
    fn sweep(low: f64, high: f64, n: usize) -> impl Iterator<Item = f64> {
        let turn = crate::ln(high / low) / (n - 1) as f64;
        (0..n).map(move |k| 2.0 * PI * low * crate::exp(turn * k as f64))
    }

    fn sampled(low: f64, high: f64, n: usize, h: impl Fn(f64) -> Complex) -> Vec<Sample> {
        let sample = |omega| Sample {
            omega,
            value: h(omega),
        };
        sweep(low, high, n).map(sample).collect()
    }

    fn options(order: usize) -> Options {
        Options {
            order,
            slope: true,
            iterations: ITERATIONS,
            start: None,
        }
    }

    fn pair(re: f64, im: f64, a: f64, b: f64) -> Term {
        Term {
            pole: Pole::Pair { re, im },
            residue: Complex::new(a, b),
        }
    }

    fn real(p: f64, r: f64) -> Term {
        Term {
            pole: Pole::Real(p),
            residue: Complex::new(r, 0.0),
        }
    }

    /// Two real poles and a pair, with constant and `s` term.
    fn four() -> Model {
        Model {
            terms: vec![real(-2e3, 5e4), pair(-1e4, 2e5, 3e5, -2e4), real(-4e6, 8e7)],
            direct: 0.5,
            slope: 1e-7,
        }
    }

    /// Largest relative distance of a pole of `want` to the next one of `got`.
    fn distance(got: &Model, want: &Model) -> f64 {
        let point = |p: Pole| match p {
            Pole::Real(re) => Complex::new(re, 0.0),
            Pole::Pair { re, im } => Complex::new(re, im),
        };
        let one = |w: &Term| {
            let near = |g: &Term| (point(g.pole) - point(w.pole)).abs() / w.pole.size();
            got.terms.iter().map(near).fold(f64::INFINITY, f64::min)
        };
        want.terms.iter().map(one).fold(0.0, f64::max)
    }

    #[test]
    fn known_poles_are_found() {
        let want = four();
        let samples = sampled(10.0, 10e6, 200, |w| want.at(w));
        let f = fit(&samples, &options(4));
        assert!(f.converged && f.iterations < 20, "{f:?}");
        assert_eq!(f.model.terms.len(), 3);
        assert!(distance(&f.model, &want) < 1e-6, "{f:?}");
        assert!((f.model.direct / want.direct - 1.0).abs() < 1e-6);
        assert!((f.model.slope / want.slope - 1.0).abs() < 1e-6);
        // Two more poles than the curve has: no effect, or none on the others.
        let f = fit(&samples, &options(6));
        assert!(f.converged && f.model.error(&samples) < 1e-6, "{f:?}");
        // One pole too few cannot follow.
        let f = fit(&samples, &options(3));
        assert!(f.model.error(&samples) > 1e-3, "{f:?}");
    }

    #[test]
    fn c3_poles_on_the_right_go_to_the_left() {
        let want = four();
        let samples = sampled(10.0, 10e6, 200, |w| want.at(w));
        let start = vec![
            Pole::Pair { re: 1e3, im: 1e5 },
            Pole::Pair { re: 1e5, im: 1e6 },
        ];
        let f = fit(
            &samples,
            &Options {
                start: Some(start),
                ..options(4)
            },
        );
        assert!(f.converged && distance(&f.model, &want) < 1e-6, "{f:?}");
        // The curve itself is unstable: the model is not, and does not fit.
        let unstable = Model {
            terms: vec![real(3e4, 1e4), pair(2e4, 4e5, 1e5, 0.0)],
            direct: 1.0,
            slope: 0.0,
        };
        let samples = sampled(10.0, 10e6, 200, |w| unstable.at(w));
        for iterations in [0, 1, ITERATIONS] {
            let f = fit(
                &samples,
                &Options {
                    iterations,
                    ..options(3)
                },
            );
            assert!(f.model.terms.iter().all(|t| t.pole.re() < 0.0), "{f:?}");
            assert!(f.model.error(&samples) > 1e-3);
            assert!(iterations > 1 || !f.converged);
        }
    }

    #[test]
    fn high_order_over_many_decades() {
        // 15 resonances from 1 kHz to 300 MHz and 2 real poles.
        let mut want = Model {
            terms: vec![real(-1e2, 1e3), real(-3e4, 1e5)],
            direct: 2.0,
            slope: 0.0,
        };
        let mut w = 2.0 * PI * 1e3;
        for k in 0..15 {
            want.terms
                .push(pair(-0.02 * w, w, w * 0.1, w * 0.01 * f64::from(k % 3)));
            w *= 2.46;
        }
        let samples = sampled(10.0, 1e9, 1000, |w| want.at(w));
        let f = fit(&samples, &options(32));
        assert!(f.converged, "{}", f.iterations);
        assert!(
            f.model.error(&samples) < 1e-7,
            "{}",
            f.model.error(&samples)
        );
        assert!(distance(&f.model, &want) < 1e-3);
    }

    #[test]
    fn negligible_terms_are_left_out() {
        // A resistor alone: no pole has an effect.
        let samples = sampled(10.0, 1e6, 30, |_| Complex::new(47.0, 0.0));
        let f = fit(&samples, &options(3));
        assert_eq!((f.model.terms.len(), f.unused), (0, 3), "{f:?}");
        assert!((f.model.direct - 47.0).abs() < 1e-9 && f.model.slope == 0.0);
        // A falling reactance would need a negative inductor.
        let samples = sampled(10.0, 1e6, 30, |w| Complex::new(47.0, -1e-6 * w));
        let f = fit(&samples, &options(1));
        assert!(f.model.slope >= 0.0);
    }

    #[test]
    fn passivity_is_checked_and_enforced() {
        let good = four();
        let samples = sampled(10.0, 10e6, 200, |w| good.at(w));
        assert!(passivity(&good, &samples).passive);
        assert_eq!(passive(&good, &samples), good);
        // Narrow range below 0 beside a resonance.
        let bad = Model {
            terms: vec![pair(-1e3, 1e6, 1e3, 2e3), real(-1e4, 1e4)],
            direct: 0.5,
            slope: 1e-9,
        };
        let samples = sampled(10.0, 10e6, 200, |w| bad.at(w));
        let p = passivity(&bad, &samples);
        assert!(!p.passive && p.lowest.0 < 0.0, "{p:?}");
        assert!((p.lowest.1 / 1e6 - 1.0).abs() < 0.01, "{p:?}");
        let m = passive(&bad, &samples);
        let p = passivity(&m, &samples);
        assert!(p.passive && m.slope >= 0.0, "{p:?}");
        // Much nearer than a resistor in series that lifts the whole curve.
        let mut lifted = bad.clone();
        lifted.direct -= passivity(&bad, &samples).lowest.0;
        assert!(m.error(&samples) < 0.5 * lifted.error(&samples));
        // A grid 50 times finer around the resonance.
        for k in -100_000..100_000 {
            let w = 1e6 + f64::from(k);
            assert!(m.at(w).re >= -1e-9, "{w}: {:?}", m.at(w));
        }
        // Negative constant, negative everywhere.
        for bad in [
            Model {
                direct: -0.1,
                ..four()
            },
            Model {
                terms: vec![real(-1e4, -1e6)],
                direct: -3.0,
                slope: 0.0,
            },
        ] {
            let samples = sampled(10.0, 10e6, 200, |w| bad.at(w));
            assert!(!passivity(&bad, &samples).passive);
            assert!(passivity(&passive(&bad, &samples), &samples).passive);
        }
    }
}
