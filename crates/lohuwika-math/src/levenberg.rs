// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Nonlinear least squares with bounds, `min sum r(x)^2` (LoHuWiKa#013): Levenberg-Marquardt with
//! derivatives from differences, and what the data say about every unknown.
//!
//! Own code after the published methods:
//! - K. Levenberg 1944, D. W. Marquardt 1963: damping with the diagonal of `J^T J`.
//! - J. J. Moré, "The Levenberg-Marquardt algorithm: implementation and theory", 1978: the diagonal
//!   never shrinks.
//! - H. B. Nielsen, "Damping parameter in Marquardt's method", 1999: change of the damping.
//! - M. R. Hestenes 1958: singular values by rotations of the columns.
//!
//! An unknown with a lower bound above 0 is searched on a logarithmic scale.
//!
//! ```
//! use lohuwika_math::levenberg::{fit, Stop, Unknown};
//! // y = a * x + b through (0, 1), (1, 3), (2, 5)
//! let line = |p: &[f64]| Ok((0..3).map(|k| p[0] * f64::from(k) + p[1] - f64::from(1 + 2 * k)).collect());
//! let unknown = Unknown { start: 0.5, min: -10.0, max: 10.0 };
//! let f = fit(&[unknown, unknown], 50, |points| points.iter().map(|p| line(p)).collect()).unwrap();
//! assert_eq!(f.stop, Stop::Converged);
//! assert!((f.values[0] - 2.0).abs() < 1e-6 && (f.values[1] - 1.0).abs() < 1e-6);
//! ```

use crate::linalg::LeastSquares;

/// Step of the differences, relative to the size of the unknown.
const STEP: f64 = 1e-3;
/// Relative change of the cost or of the unknowns that counts as none.
const SMALL: f64 = 1e-10;
/// Steps in a row with a [`SMALL`] change of the cost before the end.
const QUIET: usize = 3;
/// Relative change of an unknown below the accuracy of a simulation: no reason to go on.
const SETTLED: f64 = 1e-4;
/// Ratio of singular values of `J`: `J^T J` has its square, 1e-12.
const DEPENDENT: f64 = 1e-6;
/// Share of an unknown in a dependent direction from which on it is part of it.
const SHARE: f64 = 0.1;
/// Largest step on the logarithmic scale: a factor of 10.
const LOG_LIMIT: f64 = std::f64::consts::LN_10;
/// Largest step of the other unknowns, relative to their size.
const LINEAR_LIMIT: f64 = 10.0;

/// One unknown; without a bound `min` or `max` is infinite. `min <= start <= max`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Unknown {
    /// First value.
    pub start: f64,
    /// Lowest value.
    pub min: f64,
    /// Highest value.
    pub max: f64,
}

/// Why the search ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The cost does not change any more.
    Converged,
    /// The limit of iterations.
    MaxIter,
    /// No smaller step lowers the cost, although the derivatives promise it.
    StepTooSmall,
}

/// Why the data do not give an unknown.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doubt {
    /// The value is at a bound: the best one can be outside.
    Bound,
    /// The unknown changes nothing.
    NoInfluence,
    /// The unknowns with these indices can make up for a change.
    Depends(Vec<usize>),
    /// The standard error is larger than a factor of `e`.
    Uncertain,
}

/// Result of [`fit`].
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Best values.
    pub values: Vec<f64>,
    /// Residuals of the best values.
    pub residuals: Vec<f64>,
    /// Sum of the squares of the residuals.
    pub cost: f64,
    /// Number of derivatives of the search.
    pub iterations: usize,
    /// Why it ended.
    pub stop: Stop,
    /// Linear estimate of the standard error; `None`: the data do not give it.
    pub std_err: Vec<Option<f64>>,
    /// The value is within 1e-6 (relative) of a bound.
    pub at_bound: Vec<bool>,
    /// `None`: the data give the value.
    pub doubt: Vec<Option<Doubt>>,
}

/// Residuals of one point, or why there are none.
pub type Residuals = Result<Vec<f64>, String>;

/// An unknown on its scale.
struct Axis {
    log: bool,
    /// Bounds on the scale.
    low: f64,
    high: f64,
    of: Unknown,
    /// Smallest size for steps.
    size: f64,
}

impl Axis {
    fn new(of: Unknown) -> Self {
        let log = of.min > 0.0;
        let to = |v: f64| {
            if log && v.is_finite() {
                crate::ln(v)
            } else {
                v
            }
        };
        Self {
            log,
            low: to(of.min),
            high: to(of.max),
            of,
            size: of.start.abs(),
        }
    }

    fn start(&self) -> f64 {
        if self.log {
            crate::ln(self.of.start)
        } else {
            self.of.start
        }
    }

    fn value(&self, u: f64) -> f64 {
        if u <= self.low {
            self.of.min
        } else if u >= self.high {
            self.of.max
        } else if !self.log {
            u
        } else if u == self.start() {
            // Without the rounding of the logarithm.
            self.of.start
        } else {
            crate::exp(u).clamp(self.of.min, self.of.max)
        }
    }

    /// Size of the unknown at `u` that relative steps refer to.
    fn typical(&self, u: f64) -> f64 {
        if self.log {
            1.0
        } else {
            u.abs().max(self.size)
        }
    }

    fn limit(&self, u: f64) -> f64 {
        if self.log {
            LOG_LIMIT
        } else {
            LINEAR_LIMIT * self.typical(u)
        }
    }

    fn at_bound(&self, u: f64) -> bool {
        let x = self.value(u);
        let near = |b: f64| {
            let size = if b == 0.0 { self.typical(u) } else { b.abs() };
            b.is_finite() && (x - b).abs() <= 1e-6 * size
        };
        near(self.of.min) || near(self.of.max)
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// The function with its axes.
struct Problem<F> {
    axes: Vec<Axis>,
    eval: F,
    rows: usize,
}

impl<F: Fn(&[Vec<f64>]) -> Vec<Residuals>> Problem<F> {
    fn at(&self, points: &[Vec<f64>]) -> Vec<Option<Vec<f64>>> {
        let values = |p: &Vec<f64>| p.iter().zip(&self.axes).map(|(&u, a)| a.value(u)).collect();
        let points: Vec<Vec<f64>> = points.iter().map(values).collect();
        let good = |r: Residuals| {
            r.ok()
                .filter(|r| r.len() == self.rows && r.iter().all(|v| v.is_finite()))
        };
        let mut out: Vec<_> = (self.eval)(&points).into_iter().map(good).collect();
        out.resize(points.len(), None);
        out
    }

    /// Columns of the derivatives at `u` with steps of `step`; zeros where no neighbour can be
    /// computed.
    fn jacobian(&self, u: &[f64], r: &[f64], step: f64) -> Vec<Vec<f64>> {
        let mut points = Vec::new();
        let mut sides = Vec::new();
        for (k, a) in self.axes.iter().enumerate() {
            for sign in [1.0, -1.0] {
                let moved = (u[k] + sign * step * a.typical(u[k])).clamp(a.low, a.high);
                if moved != u[k] {
                    let mut p = u.to_vec();
                    p[k] = moved;
                    points.push(p);
                    sides.push((k, moved));
                }
            }
        }
        let mut found: Vec<Vec<(f64, Vec<f64>)>> = vec![Vec::new(); u.len()];
        for ((k, at), r) in sides.into_iter().zip(self.at(&points)) {
            if let Some(r) = r {
                found[k].push((at, r));
            }
        }
        let column = |(k, mut f): (usize, Vec<(f64, Vec<f64>)>)| {
            if f.len() == 1 {
                f.push((u[k], r.to_vec()));
            }
            let [(a, ra), (b, rb)] = &f[..] else {
                return vec![0.0; r.len()];
            };
            ra.iter().zip(rb).map(|(x, y)| (x - y) / (a - b)).collect()
        };
        found.into_iter().enumerate().map(column).collect()
    }

    /// A size for unknowns that start at 0: a step of it changes the residuals by about 1 %.
    fn sizes(&mut self, u: &[f64], r: &[f64]) {
        for k in 0..u.len() {
            let a = &self.axes[k];
            if a.log || a.size > 0.0 {
                continue;
            }
            let range = a.of.max - a.of.min;
            let mut size = if range.is_finite() { range } else { 1.0 };
            // Down until the change is small, up while there is none.
            let mut last = 0;
            for _ in 0..60 {
                let mut p = u.to_vec();
                let up = STEP * size;
                p[k] = if up <= a.high { up } else { (-up).max(a.low) };
                let point = self.at(&[p]).pop().flatten();
                let change = point.map_or(f64::INFINITY, |p| {
                    let sum: f64 = p.iter().zip(r).map(|(a, b)| (a - b) * (a - b)).sum();
                    (sum / r.len() as f64).sqrt()
                });
                let go = if change > 1e-2 {
                    -1
                } else if change < 1e-5 && !range.is_finite() {
                    1
                } else {
                    0
                };
                if go == 0 || go == -last {
                    break;
                }
                last = go;
                size *= if go > 0 { 10.0 } else { 0.1 };
            }
            self.axes[k].size = size;
        }
    }

    /// The step that lowers `|r + J d|^2 + damping * |D d|^2` inside of the bounds, and how much
    /// the linear model promises.
    fn step(
        &self,
        u: &[f64],
        r: &[f64],
        j: &[Vec<f64>],
        d: &[f64],
        damping: f64,
    ) -> (Vec<f64>, f64) {
        let n = u.len();
        let mut step = vec![0.0; n];
        let mut free: Vec<usize> = (0..n)
            .filter(|&k| {
                let slope = dot(&j[k], r);
                let out = u[k] <= self.axes[k].low && slope > 0.0
                    || u[k] >= self.axes[k].high && slope < 0.0;
                slope != 0.0 && !out
            })
            .collect();
        let rest = |step: &[f64]| -> Vec<f64> {
            let at = |i: usize| r[i] + (0..n).map(|k| j[k][i] * step[k]).sum::<f64>();
            (0..r.len()).map(at).collect()
        };
        while !free.is_empty() {
            let mut solver = LeastSquares::new(free.len());
            for (i, v) in rest(&step).iter().enumerate() {
                let row: Vec<f64> = free.iter().map(|&k| j[k][i]).collect();
                solver.push(&row, -v);
            }
            if damping > 0.0 {
                for (c, &k) in free.iter().enumerate() {
                    let mut row = vec![0.0; free.len()];
                    row[c] = damping.sqrt() * d[k];
                    solver.push(&row, 0.0);
                }
            }
            let found = solver.solve(if damping > 0.0 { 1e-14 } else { DEPENDENT });
            // An unknown that would leave its range stops there, the others adapt to it.
            let before = free.len();
            let mut inside = Vec::new();
            for (&k, &s) in free.iter().zip(&found) {
                let a = &self.axes[k];
                let low = (a.low - u[k]).max(-a.limit(u[k]));
                let high = (a.high - u[k]).min(a.limit(u[k]));
                if s < low || s > high {
                    step[k] = s.clamp(low, high);
                } else {
                    inside.push((k, s));
                }
            }
            if inside.len() == before {
                for (k, s) in inside {
                    step[k] = s;
                }
                break;
            }
            free = inside.into_iter().map(|(k, _)| k).collect();
        }
        let after = rest(&step);
        (step, dot(r, r) - dot(&after, &after))
    }

    fn relative(&self, u: &[f64], step: &[f64]) -> f64 {
        let size = |k: usize| step[k].abs() / self.axes[k].typical(u[k]);
        (0..u.len()).map(size).fold(0.0, f64::max)
    }

    /// Nothing worth a step is left: the promise or the step of the undamped model is tiny.
    fn settled(&self, u: &[f64], r: &[f64], j: &[Vec<f64>]) -> bool {
        let (step, promise) = self.step(u, r, j, &[], 0.0);
        promise <= 1e-6 * dot(r, r) || self.relative(u, &step) <= SETTLED
    }

    /// Standard errors and doubts at `u`.
    fn quality(&self, u: &[f64], r: &[f64]) -> (Vec<Option<f64>>, Vec<Option<Doubt>>) {
        let n = u.len();
        let j = self.jacobian(u, r, STEP);
        let fine = self.jacobian(u, r, STEP / 2.0);
        let size: Vec<f64> = j.iter().map(|c| norm(c)).collect();
        let error = |k: usize| {
            let difference: Vec<f64> = j[k].iter().zip(&fine[k]).map(|(a, b)| a - b).collect();
            norm(&difference) / size[k]
        };
        // Change of the residuals when the unknown changes by its own size.
        let influence: Vec<f64> = (0..n)
            .map(|k| size[k] * self.axes[k].typical(u[k]) / (r.len() as f64).sqrt())
            .collect();
        let largest = influence.iter().copied().fold(0.0, f64::max);
        let mut doubt: Vec<Option<Doubt>> = (0..n)
            .map(|k| {
                if influence[k] <= DEPENDENT * largest.max(1.0) || error(k) >= 0.5 {
                    Some(Doubt::NoInfluence)
                } else if self.axes[k].at_bound(u[k]) {
                    Some(Doubt::Bound)
                } else {
                    None
                }
            })
            .collect();
        let free: Vec<usize> = (0..n).filter(|&k| doubt[k].is_none()).collect();
        let unit = |&k: &usize| j[k].iter().map(|v| v / size[k]).collect();
        let (sigma, v) = singular(free.iter().map(unit).collect());
        // Differences closer to 0 than their own error say nothing.
        let noise = 3.0
            * free
                .iter()
                .map(|&k| error(k) * error(k))
                .sum::<f64>()
                .sqrt();
        let top = sigma.iter().copied().fold(0.0, f64::max);
        let weak = |s: f64| s <= top * DEPENDENT.max(noise);
        for (s, direction) in sigma.iter().zip(&v) {
            if !weak(*s) {
                continue;
            }
            let part: Vec<usize> = (0..free.len())
                .filter(|&i| direction[i].abs() > SHARE)
                .map(|i| free[i])
                .collect();
            for &k in &part {
                let others = part.iter().copied().filter(|&o| o != k);
                match &mut doubt[k] {
                    Some(Doubt::Depends(all)) => {
                        all.extend(others);
                        all.sort_unstable();
                        all.dedup();
                    }
                    other => *other = Some(Doubt::Depends(others.collect())),
                }
            }
        }
        let mut std_err = vec![None; n];
        if r.len() > free.len() {
            let variance = dot(r, r) / (r.len() - free.len()) as f64;
            for (i, &k) in free.iter().enumerate() {
                if doubt[k].is_some() {
                    continue;
                }
                let strong = sigma.iter().zip(&v).filter(|(s, _)| !weak(**s));
                let sum: f64 = strong.map(|(s, d)| (d[i] / s) * (d[i] / s)).sum();
                let e = (variance * sum).sqrt() / size[k];
                if self.axes[k].log && e > 1.0 {
                    doubt[k] = Some(Doubt::Uncertain);
                }
                let scale = if self.axes[k].log {
                    self.axes[k].value(u[k])
                } else {
                    1.0
                };
                std_err[k] = Some(e * scale);
            }
        }
        (std_err, doubt)
    }
}

/// Singular values of the matrix with these columns, and for each its right singular vector.
fn singular(mut columns: Vec<Vec<f64>>) -> (Vec<f64>, Vec<Vec<f64>>) {
    let n = columns.len();
    let mut v: Vec<Vec<f64>> = (0..n)
        .map(|k| (0..n).map(|i| f64::from(u8::from(i == k))).collect())
        .collect();
    for _ in 0..60 {
        let mut done = true;
        for a in 0..n {
            for b in a + 1..n {
                let (aa, bb) = (dot(&columns[a], &columns[a]), dot(&columns[b], &columns[b]));
                let ab = dot(&columns[a], &columns[b]);
                if ab == 0.0 || ab.abs() <= 1e-15 * (aa * bb).sqrt() {
                    continue;
                }
                done = false;
                let zeta = (bb - aa) / (2.0 * ab);
                let t = zeta.signum() / (zeta.abs() + (1.0 + zeta * zeta).sqrt());
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = c * t;
                for m in [&mut columns, &mut v] {
                    let (left, right) = m.split_at_mut(b);
                    for (x, y) in left[a].iter_mut().zip(&mut right[0]) {
                        (*x, *y) = (c * *x - s * *y, s * *x + c * *y);
                    }
                }
            }
        }
        if done {
            break;
        }
    }
    (columns.iter().map(|c| norm(c)).collect(), v)
}

/// The values of `unknowns` with the smallest sum of squares near the start. `eval` gives the
/// residuals of many points at once, in their order; it can compute them in parallel. A point without
/// residuals is never taken.
///
/// The end: three steps in a row that change the cost by less than 1e-10 (relative), a step below
/// 1e-10 (relative), or `max_iter` derivatives.
///
/// # Errors
/// The text of `eval` when the start has no residuals.
pub fn fit(
    unknowns: &[Unknown],
    max_iter: usize,
    eval: impl Fn(&[Vec<f64>]) -> Vec<Residuals>,
) -> Result<Fit, String> {
    let mut problem = Problem {
        axes: unknowns.iter().map(|&u| Axis::new(u)).collect(),
        eval,
        rows: 0,
    };
    let start: Vec<f64> = unknowns.iter().map(|u| u.start).collect();
    let none = || Err("no residuals".to_owned());
    let mut r = (problem.eval)(&[start]).pop().unwrap_or_else(none)?;
    if r.is_empty() || !r.iter().all(|v| v.is_finite()) {
        return Err("a value is not a finite number".to_owned());
    }
    problem.rows = r.len();
    let mut u: Vec<f64> = problem.axes.iter().map(Axis::start).collect();
    problem.sizes(&u, &r);
    let mut cost = dot(&r, &r);
    let mut d = vec![0.0_f64; u.len()];
    let (mut damping, mut growth) = (1e-3, 2.0);
    let (mut quiet, mut iterations) = (0, 0);
    let mut stop = None;
    while stop.is_none() {
        if iterations == max_iter {
            stop = Some(Stop::MaxIter);
            break;
        }
        iterations += 1;
        let j = problem.jacobian(&u, &r, STEP);
        for (d, c) in d.iter_mut().zip(&j) {
            *d = d.max(norm(c));
        }
        loop {
            let (step, promise) = problem.step(&u, &r, &j, &d, damping);
            if problem.relative(&u, &step) < SMALL {
                stop = Some(if problem.settled(&u, &r, &j) {
                    Stop::Converged
                } else {
                    Stop::StepTooSmall
                });
                break;
            }
            let trial: Vec<f64> = u.iter().zip(&step).map(|(u, s)| u + s).collect();
            let found = problem.at(std::slice::from_ref(&trial)).pop().flatten();
            let better = found.map(|r| (dot(&r, &r), r)).filter(|f| f.0 < cost);
            let Some((new, residuals)) = better else {
                damping *= growth;
                growth *= 2.0;
                continue;
            };
            let ratio = if promise > 0.0 {
                (cost - new) / promise
            } else {
                1.0
            };
            let turn = 2.0 * ratio - 1.0;
            damping = (damping * (1.0 - turn * turn * turn).max(1.0 / 3.0)).max(1e-15);
            growth = 2.0;
            quiet = if cost - new <= SMALL * cost {
                quiet + 1
            } else {
                0
            };
            (u, r, cost) = (trial, residuals, new);
            if quiet == QUIET || cost == 0.0 {
                stop = Some(Stop::Converged);
            }
            break;
        }
    }
    let (std_err, doubt) = problem.quality(&u, &r);
    let axes = || problem.axes.iter().zip(&u);
    Ok(Fit {
        values: axes().map(|(a, &u)| a.value(u)).collect(),
        at_bound: axes().map(|(a, &u)| a.at_bound(u)).collect(),
        residuals: r,
        cost,
        iterations,
        stop: stop.unwrap_or(Stop::MaxIter),
        std_err,
        doubt,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: Unknown = Unknown {
        start: 1.0,
        min: f64::NEG_INFINITY,
        max: f64::INFINITY,
    };

    /// [`fit`] of a function that is defined everywhere.
    fn fit_of(unknowns: &[Unknown], max_iter: usize, f: impl Fn(&[f64]) -> Vec<f64>) -> Fit {
        let all = |points: &[Vec<f64>]| points.iter().map(|p| Ok(f(p))).collect();
        fit(unknowns, max_iter, all).expect("start")
    }

    fn near(a: f64, b: f64, tolerance: f64) {
        assert!((a - b).abs() <= tolerance * b.abs(), "{a} instead of {b}");
    }

    /// The minimum of the Rosenbrock function is at (1, 1).
    #[test]
    fn curved_valley() {
        let start = |start| Unknown { start, ..FREE };
        let f = fit_of(&[start(-1.2), start(1.0)], 100, |p| {
            vec![10.0 * (p[1] - p[0] * p[0]), 1.0 - p[0]]
        });
        assert_eq!(f.stop, Stop::Converged);
        near(f.values[0], 1.0, 1e-6);
        near(f.values[1], 1.0, 1e-6);
        // As many unknowns as residuals: no standard error.
        assert_eq!(f.std_err, [None, None]);
    }

    /// Two decades away on the logarithmic scale.
    #[test]
    fn decay_with_a_logarithmic_scale() {
        let decay = |a: f64, tau: f64| -> Vec<f64> {
            let at = |k: i32| a * crate::exp(-f64::from(k) * 1e-3 / tau);
            (0..50).map(at).collect()
        };
        let want = decay(3.0, 0.02);
        let positive = |start| Unknown {
            start,
            min: 1e-6,
            max: 1e6,
        };
        let f = fit_of(&[positive(0.1), positive(2.0)], 50, |p| {
            let got = decay(p[0], p[1]);
            got.iter().zip(&want).map(|(a, b)| a - b).collect()
        });
        assert_eq!(f.stop, Stop::Converged);
        near(f.values[0], 3.0, 1e-6);
        near(f.values[1], 0.02, 1e-6);
        assert_eq!(f.doubt, [None, None]);
    }

    /// Straight line with errors: values and standard errors of the textbook formulas.
    #[test]
    fn standard_errors_of_a_line() {
        let y = [1.1, 2.9, 5.2, 6.8, 9.1];
        let n = y.len() as f64;
        let mx = 2.0;
        let my = y.iter().sum::<f64>() / n;
        let sxx = 10.0;
        let x = |k: usize| k as f64;
        let sxy: f64 = (0..5).map(|k| (x(k) - mx) * (y[k] - my)).sum();
        let slope = sxy / sxx;
        let offset = my - slope * mx;
        let rest: f64 = (0..5)
            .map(|k| y[k] - slope * x(k) - offset)
            .map(|e| e * e)
            .sum();
        let s2 = rest / (n - 2.0);
        let f = fit_of(&[FREE, FREE], 50, |p| {
            (0..5).map(|k| p[0] * x(k) + p[1] - y[k]).collect()
        });
        near(f.values[0], slope, 1e-8);
        near(f.values[1], offset, 1e-8);
        near(f.cost, rest, 1e-9);
        near(f.std_err[0].expect("known"), (s2 / sxx).sqrt(), 1e-6);
        let e = (s2 * (1.0 / n + mx * mx / sxx)).sqrt();
        near(f.std_err[1].expect("known"), e, 1e-6);
    }

    /// (x - 5)^2 + (x + y - 3)^2 with x <= 2: x = 2, y = 1.
    #[test]
    fn a_bound_holds_and_the_others_adapt() {
        let x = Unknown { max: 2.0, ..FREE };
        let f = fit_of(&[x, FREE], 50, |p| {
            assert!(p[0] <= 2.0, "outside of the bound: {}", p[0]);
            vec![p[0] - 5.0, p[0] + p[1] - 3.0, 0.0]
        });
        assert_eq!(f.stop, Stop::Converged);
        assert_eq!(f.values[0], 2.0);
        near(f.values[1], 1.0, 1e-6);
        assert_eq!(f.at_bound, [true, false]);
        assert_eq!(f.doubt, [Some(Doubt::Bound), None]);
        assert_eq!(f.std_err[0], None);
    }

    #[test]
    fn unknowns_that_the_data_do_not_give() {
        let x = |k: usize| k as f64 / 10.0;
        // Only a * b counts, c has no influence, d is well known.
        let unknown = |start| Unknown {
            start,
            min: 0.01,
            max: 100.0,
        };
        let f = fit_of(&[2.0, 3.0, 1.0, 1.0].map(unknown), 50, |p| {
            (0..20)
                .map(|k| p[0] * p[1] * x(k) + p[3] - 12.0 * x(k) - 4.0)
                .collect()
        });
        near(f.values[0] * f.values[1], 12.0, 1e-6);
        near(f.values[3], 4.0, 1e-6);
        let want = [
            Some(Doubt::Depends(vec![1])),
            Some(Doubt::Depends(vec![0])),
            Some(Doubt::NoInfluence),
            None,
        ];
        assert_eq!(f.doubt, want);
        let known: Vec<bool> = f.std_err.iter().map(Option::is_some).collect();
        assert_eq!(known, [false, false, false, true]);
        assert_eq!(f.values[2], 1.0, "stays at its start");
    }

    /// The columns of a sum of two reciprocals differ only by the error of the differences.
    #[test]
    fn dependent_only_beside_the_error_of_the_differences() {
        let f = fit_of(
            &[2.0, 3.0].map(|start| Unknown { start, ..FREE }),
            50,
            |p| {
                let sum = 1.0 / p[0] + 1.0 / p[1];
                (0..20).map(|k| (sum - 0.7) * f64::from(k)).collect()
            },
        );
        assert_eq!(
            f.doubt,
            [Some(Doubt::Depends(vec![1])), Some(Doubt::Depends(vec![0]))]
        );
    }

    /// The error is only at k = 0, where the unknown has no effect: the best value is 1, and the
    /// textbook formula gives its standard error, more than a factor of e.
    #[test]
    fn large_standard_error_is_a_doubt() {
        let decay = |k: usize, tau: f64| crate::exp(-(k as f64) / tau);
        let start = Unknown {
            start: 1.5,
            min: 1e-9,
            max: 1e9,
        };
        let f = fit_of(&[start], 50, |p| {
            let error = |k| if k == 0 { 5.0 } else { 0.0 };
            (0..30)
                .map(|k| decay(k, p[0]) - decay(k, 1.0) - error(k))
                .collect()
        });
        near(f.values[0], 1.0, 1e-4);
        assert_eq!(f.doubt, [Some(Doubt::Uncertain)]);
        let slope = |k: usize| k as f64 * decay(k, 1.0);
        let sum: f64 = (0..30).map(slope).map(|j| j * j).sum();
        near(
            f.std_err[0].expect("known"),
            (25.0 / 29.0 / sum).sqrt(),
            1e-3,
        );
    }

    #[test]
    fn limits_of_the_search() {
        let line = |p: &[f64]| vec![crate::exp(p[0]) - 100.0, 0.0];
        let f = fit_of(&[FREE], 1, line);
        assert_eq!((f.stop, f.iterations), (Stop::MaxIter, 1));
        // Steps of a stair: the difference over its edge promises what no small step gives.
        let ten = Unknown {
            start: 10.0,
            ..FREE
        };
        let f = fit_of(&[ten], 50, |p| vec![p[0].floor() - 20.0, 1.0]);
        assert_eq!((f.stop, f.values[0]), (Stop::StepTooSmall, 10.0));
        let e = fit(&[FREE], 5, |_| vec![Err("no run".to_owned())]);
        assert_eq!(e, Err("no run".to_owned()));
        let e = fit(&[FREE], 5, |_| vec![Ok(vec![f64::NAN])]);
        assert_eq!(e, Err("a value is not a finite number".to_owned()));
    }

    /// A trial without residuals is never taken; the search goes on with a smaller step.
    #[test]
    fn values_that_cannot_be_computed() {
        let start = Unknown { start: 0.5, ..FREE };
        let f = fit(&[start], 50, |points| {
            let at = |p: &Vec<f64>| {
                if p[0] > 2.5 {
                    return Err("singular".to_owned());
                }
                Ok(vec![1.0 / (3.0 - p[0]) - 1.0, 0.0])
            };
            points.iter().map(at).collect()
        });
        let f = f.expect("start");
        assert_eq!(f.stop, Stop::Converged);
        near(f.values[0], 2.0, 1e-6);
    }

    /// From 0 the size of a step comes from its effect.
    #[test]
    fn start_at_zero() {
        for (min, max, want) in [
            (-1e4, 1e4, 0.02),
            (f64::NEG_INFINITY, f64::INFINITY, 3e4),
            (0.0, 10.0, 1e-5),
        ] {
            let unknown = Unknown {
                start: 0.0,
                min,
                max,
            };
            let f = fit_of(&[unknown], 50, |p| {
                (1..10)
                    .map(|k| (p[0] / want - 1.0) * f64::from(k))
                    .collect()
            });
            assert_eq!(f.stop, Stop::Converged);
            near(f.values[0], want, 1e-6);
        }
    }

    /// Columns (3, 4) and (0, 5): `J^T J` has the eigenvalues 45 and 5.
    #[test]
    fn singular_values() {
        let (mut s, v) = singular(vec![vec![3.0, 4.0], vec![0.0, 5.0]]);
        near(dot(&v[0], &v[0]), 1.0, 1e-14);
        assert!(dot(&v[0], &v[1]).abs() < 1e-14);
        s.sort_by(f64::total_cmp);
        near(s[0], 5.0_f64.sqrt(), 1e-14);
        near(s[1], 45.0_f64.sqrt(), 1e-14);
    }

    #[test]
    fn dependent_columns_have_a_zero_singular_value() {
        // Rank 1: the sum of the squares of all entries, 10, goes into one value.
        let (mut s, v) = singular(vec![vec![1.0, 1.0], vec![2.0, 2.0]]);
        s.sort_by(f64::total_cmp);
        assert!(s[0] < 1e-14, "{s:?}");
        near(s[1], 10.0_f64.sqrt(), 1e-14);
        assert!(dot(&v[0], &v[1]).abs() < 1e-14);
    }
}
