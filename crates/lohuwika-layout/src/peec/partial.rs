// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Partial inductances of the PEEC segments (LoHuWiKa#049 R1).
//!
//! A segment of the board is a bar with a square footprint `h × h` and the copper thickness `t`,
//! from one cell centre to the next. Two parallel bars with even current density have the partial
//! mutual inductance `M = μ0/4π · l1 · l2 · ⟨1/r⟩`, with the mean of `1/r` over both volumes
//! (Ruehli 1972). For equal squares seen from above the mean has a closed form (Hoer and Love,
//! "Exact inductance equations for rectangular conductors", 1965); the thickness is a Gauss sum.
//! Far apart, two terms of the multipole series replace the closed form. Via barrels are thin
//! tubes along z: the closed formula of two parallel filaments (Grover), with the radius as the
//! distance of a tube to itself.

use lohuwika_math::{atan, ln};

/// Permeability of vacuum over 4π, H/m.
pub const MU0_4PI: f64 = 1e-7;

/// Distance in bar sizes above which the multipole series replaces the closed form. Its error is
/// below 1e-5 there and falls with the fourth power of the distance.
const FAR: f64 = 10.0;

/// Gauss-Legendre points and weights on 0 to 1.
fn gauss(n: usize) -> Vec<(f64, f64)> {
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        // Newton on P_n from the Chebyshev guess; same steps on every system.
        let mut x = lohuwika_math::cos(std::f64::consts::PI * (i as f64 + 0.75) / (n as f64 + 0.5));
        let mut d = 0.0;
        for _ in 0..100 {
            let (mut p0, mut p1) = (1.0, x);
            for k in 2..=n {
                let p2 = ((2 * k - 1) as f64 * x * p1 - (k - 1) as f64 * p0) / k as f64;
                p0 = p1;
                p1 = p2;
            }
            d = n as f64 * (x * p1 - p0) / (x * x - 1.0);
            let step = p1 / d;
            x -= step;
            if step.abs() < 1e-16 {
                break;
            }
        }
        let w = 2.0 / ((1.0 - x * x) * d * d);
        out.push(((1.0 - x) / 2.0, w / 2.0));
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// `a · asinh(a / rho)` for `rho` > 0, even in `a`; `r` = `sqrt(a² + rho²)`.
fn a_asinh(a: f64, rho: f64, r: f64) -> f64 {
    let a = a.abs();
    if a == 0.0 {
        return 0.0;
    }
    a * ln((a + r) / rho)
}

/// `F(x, y, z)` with `∂⁴F / ∂x² ∂y² = 1 / sqrt(x² + y² + z²)`, even in `x`, `y` and `z`.
fn corner(x: f64, y: f64, z: f64) -> f64 {
    let (xx, yy, zz) = (x * x, y * y, z * z);
    let r = (xx + yy + zz).sqrt();
    let mut f = -(xx + yy - 2.0 * zz) * r / 6.0;
    // With `rho` = 0 the factor in front is 0 too.
    if xx + zz > 0.0 {
        f += (xx - zz) / 2.0 * a_asinh(y, (xx + zz).sqrt(), r);
    }
    if yy + zz > 0.0 {
        f += (yy - zz) / 2.0 * a_asinh(x, (yy + zz).sqrt(), r);
    }
    if z != 0.0 && r > 0.0 {
        f -= x * y * z * atan(x * y / (z * r));
    }
    f
}

/// Mean of `1/r` between two flat unit squares, moved by `(dx, dy)` and `z` apart.
fn flat(dx: f64, dy: f64, z: f64) -> f64 {
    // Second difference of the triangle of two unit intervals: weights 1, -2, 1.
    const W: [(f64, f64); 3] = [(-1.0, 1.0), (0.0, -2.0), (1.0, 1.0)];
    let mut sum = 0.0;
    for (i, a) in W {
        for (j, b) in W {
            sum += a * b * corner(dx + i, dy + j, z);
        }
    }
    sum
}

/// Rule of the mean over the thickness: 16 points, enough for the log terms of touching bars.
pub(crate) struct Means {
    points: Vec<(f64, f64)>,
}

impl Default for Means {
    fn default() -> Self {
        Self { points: gauss(16) }
    }
}

impl Means {
    /// Mean of `1/r` in 1/m between two prisms with the footprint `h × h` and the heights `t1`,
    /// `t2`, their centres `(dx, dy, dz)` apart; lengths in m. The heights may overlap.
    pub(crate) fn prisms(
        &self,
        h: f64,
        (t1, t2): (f64, f64),
        (dx, dy, dz): (f64, f64, f64),
    ) -> f64 {
        let square = dx * dx + dy * dy + dz * dz;
        let size = FAR * h.max(t1).max(t2);
        if square > size * size {
            // 1/R plus the second moments (variance h²/6 across, (t1² + t2²)/12 in z).
            let spread = h * h / 12.0 - (t1 * t1 + t2 * t2) / 24.0;
            return (1.0 + spread * (square - 3.0 * dz * dz) / (square * square)) / square.sqrt();
        }
        let (x, y) = (dx / h, dy / h);
        // Two heights are `dz + s` apart; `s` has a trapezoid density. Gauss sums between its
        // corners and the kink of `flat` at height 0: every piece is smooth.
        let half = (t1 + t2) / 2.0;
        let step = (t1 - t2).abs() / 2.0;
        let density = |s: f64| {
            let top = (t1 / 2.0).min(s + t2 / 2.0);
            let bottom = (-t1 / 2.0).max(s - t2 / 2.0);
            (top - bottom).max(0.0) / (t1 * t2)
        };
        let mut cuts = vec![-half, -step, step, half];
        if -dz > -half && -dz < half {
            cuts.push(-dz);
        }
        cuts.sort_by(f64::total_cmp);
        let mut mean = 0.0;
        for w in cuts.windows(2) {
            let len = w[1] - w[0];
            if len <= 0.0 {
                continue;
            }
            for &(p, g) in &self.points {
                let s = w[0] + p * len;
                mean += g * len * density(s) * flat(x, y, (dz + s) / h);
            }
        }
        mean / h
    }
}

/// Partial mutual inductance in H of two parallel filaments along one axis, on `a.0` to `a.1` and
/// `b.0` to `b.1` (m), `distance` > 0 apart (m). With the radius as distance: a thin tube.
pub fn filaments(a: (f64, f64), b: (f64, f64), distance: f64) -> f64 {
    let part = |u: f64| {
        let r = (u * u + distance * distance).sqrt();
        a_asinh(u, distance, r) - r
    };
    MU0_4PI * (part(a.1 - b.0) + part(a.0 - b.1) - part(a.1 - b.1) - part(a.0 - b.0))
}

/// Partial self-inductance in H of a straight rectangular bar `l × w × t` (m) with even current,
/// Ruehli's closed formula for `l` much longer than `w + t`:
/// `μ0 l / 2π · (ln(2l / (w + t)) + 1/2 + 0.2235 (w + t) / l)`.
///
/// ```
/// use lohuwika_layout::peec::partial::ruehli_bar;
/// // 20 mm × 1 mm × 35 µm: about 16.6 nH.
/// let l = ruehli_bar(0.02, 1e-3, 35e-6);
/// assert!((l * 1e9 - 16.6).abs() < 0.1);
/// ```
pub fn ruehli_bar(l: f64, w: f64, t: f64) -> f64 {
    let s = w + t;
    2.0 * MU0_4PI * l * (ln(2.0 * l / s) + 0.5 + 0.2235 * s / l)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean of `1/r` from a midpoint sum with `n` points per direction (different in both bars).
    fn by_sums(h: f64, t: f64, d: (f64, f64, f64), n: usize) -> f64 {
        let m = n + 1;
        let at = |k: usize, n: usize, size: f64| ((k as f64 + 0.5) / n as f64 - 0.5) * size;
        let offsets = |size: f64| -> Vec<f64> {
            let mut o = Vec::new();
            for i in 0..n {
                for j in 0..m {
                    o.push(at(i, n, size) - at(j, m, size));
                }
            }
            o
        };
        let (flat, high) = (offsets(h), offsets(t));
        let w = 1.0 / (flat.len() * flat.len() * high.len()) as f64;
        let mut sum = 0.0;
        for x in &flat {
            for y in &flat {
                for z in &high {
                    let r = [x + d.0, y + d.1, z + d.2];
                    sum += w / (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
                }
            }
        }
        sum
    }

    #[test]
    fn corner_has_the_fourth_derivative_one_over_r() {
        let e = 1e-2;
        for (x, y, z) in [(1.3, 0.7, 0.4), (2.0, -1.1, 0.0), (0.5, 0.9, 1.7)] {
            let mut d = 0.0;
            for (i, a) in [(-1.0, 1.0), (0.0, -2.0), (1.0, 1.0)] {
                for (j, b) in [(-1.0, 1.0), (0.0, -2.0), (1.0, 1.0)] {
                    d += a * b * corner(x + i * e, y + j * e, z);
                }
            }
            let want = 1.0 / (x * x + y * y + z * z).sqrt();
            assert!(
                (d / lohuwika_math::powi(e, 4) / want - 1.0).abs() < 1e-3,
                "{x} {y} {z}"
            );
        }
    }

    #[test]
    fn mean_equals_a_sum_over_points() {
        let m = Means::default();
        // The midpoint sums converge slowly where the bars touch or overlap.
        for (d, within) in [
            ((1.0, 0.0, 0.0), 2e-3),
            ((1.0, 1.0, 0.0), 2e-3),
            ((3.0, -2.0, 0.0), 2e-3),
            ((0.0, 0.0, 1.5), 2e-3),
            ((-2.0, 1.0, 0.8), 2e-3),
            ((1.0, 0.0, 0.2), 2e-3),
            ((0.0, 0.0, 0.0), 0.01),
            ((0.0, 1.0, 0.05), 0.01),
        ] {
            let exact = m.prisms(1.0, (0.4, 0.4), d);
            let sum = by_sums(1.0, 0.4, d, 12);
            assert!((exact / sum - 1.0).abs() < within, "{d:?}: {exact} {sum}");
        }
        // Self term: the sums come closer with more points.
        let exact = m.prisms(1.0, (0.4, 0.4), (0.0, 0.0, 0.0));
        let coarse = (by_sums(1.0, 0.4, (0.0, 0.0, 0.0), 6) - exact).abs();
        let fine = (by_sums(1.0, 0.4, (0.0, 0.0, 0.0), 12) - exact).abs();
        assert!(fine < coarse / 1.5, "{coarse} {fine}");
    }

    #[test]
    fn flat_square_has_the_known_mean() {
        // Unit square with itself: 4 ln(1 + sqrt 2) - 4 (sqrt 2 - 1) / 3 = 2.973 21.
        let exact = 4.0 * ln(1.0 + 2f64.sqrt()) - 4.0 * (2f64.sqrt() - 1.0) / 3.0;
        let mean = Means::default().prisms(1.0, (1e-9, 1e-9), (0.0, 0.0, 0.0));
        assert!((mean - exact).abs() < 1e-6, "{mean} {exact}");
    }

    #[test]
    fn series_and_closed_form_meet() {
        let m = Means::default();
        for (z, t) in [(0.0, 0.07), (1.6, 0.07), (6.0, 0.9)] {
            for (x, y) in [(10.1, 0.0), (7.3, 7.1), (0.5, 10.02)] {
                let far = m.prisms(1.0, (t, t), (x, y, z));
                let mut near = 0.0;
                for &(p, w) in &m.points {
                    for &(q, v) in &m.points {
                        near += w * v * flat(x, y, z + (p - q) * t);
                    }
                }
                assert!((far / near - 1.0).abs() < 1e-5, "{x} {y} {z}: {far} {near}");
            }
        }
    }

    #[test]
    fn filaments_match_grover() {
        // Grover: 2e-7 l (ln(l/d + sqrt(1 + l²/d²)) - sqrt(1 + d²/l²) + d/l), l = 1, d = 0.1.
        let q = 101f64.sqrt();
        let side = 2e-7 * (ln(10.0 + q) - q / 10.0 + 0.1);
        let m = filaments((0.0, 1.0), (0.0, 1.0), 0.1);
        assert!((m / side - 1.0).abs() < 1e-12, "{m} {side}");
        // Two halves give the whole line.
        let half = filaments((0.0, 0.5), (0.0, 0.5), 0.1);
        let both = filaments((0.0, 0.5), (0.5, 1.0), 0.1);
        assert!((2.0 * (half + both) / side - 1.0).abs() < 1e-12);
        // A wrong sign of the cross terms is found.
        let wrong = half - both;
        assert!((2.0 * wrong / side - 1.0).abs() > 0.1);
    }

    #[test]
    fn gauss_rule_integrates_polynomials() {
        let g = gauss(16);
        let sum: f64 = g.iter().map(|(x, w)| w * lohuwika_math::powi(*x, 31)).sum();
        assert!((sum - 1.0 / 32.0).abs() < 1e-14, "{sum}");
        let total: f64 = g.iter().map(|(_, w)| w).sum();
        assert!((total - 1.0).abs() < 1e-14);
    }
}
