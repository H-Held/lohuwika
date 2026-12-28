// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Partial inductances of straight conductors (LoHuWiKa#178; LoHuWiKa#049 can use them too).
//!
//! Two parallel bars with even current density have the mutual partial inductance
//! `M = mu0/4pi * l1 * l2 * <1/r>`, with the mean of `1/r` over both volumes (Neumann's formula
//! for bars). A bar with itself: its partial self-inductance. For equal squares seen from above
//! the mean has a closed form (Hoer and Love, "Exact inductance equations for rectangular
//! conductors", 1965); the thickness is a sum over a few heights.

use lohuwika_math::{atan, ln};

/// Permeability of vacuum over 4 pi, H/m.
pub const MU0_4PI: f64 = 1e-7;

/// Distance in sizes of a square above which the first terms of a series replace the closed
/// form. Its error is below 1e-5 there and falls with the fourth power of the distance.
const FAR: f64 = 10.0;

/// Points and weights of Gauss-Legendre integration on 0 to 1, 8 points.
const GAUSS_8: [(f64, f64); 8] = [
    (0.019_855_071_751_231_88, 0.050_614_268_145_188_13),
    (0.101_666_761_293_186_64, 0.111_190_517_226_687_24),
    (0.237_233_795_041_835_5, 0.156_853_322_938_943_64),
    (0.408_282_678_752_175_1, 0.181_341_891_689_181),
    (0.591_717_321_247_825, 0.181_341_891_689_181),
    (0.762_766_204_958_164_5, 0.156_853_322_938_943_64),
    (0.898_333_238_706_813_4, 0.111_190_517_226_687_24),
    (0.980_144_928_248_768_1, 0.050_614_268_145_188_13),
];

/// `|a| * asinh(|a| / rho)` with `r = sqrt(a² + rho²)`.
fn a_asinh(a: f64, rho: f64, r: f64) -> f64 {
    let a = a.abs();
    if a == 0.0 {
        return 0.0;
    }
    a * ln((a + r) / rho)
}

/// Function whose derivative `d⁴/dx²dy²` is `1 / sqrt(x² + y² + z²)`; even in `x`, `y` and `z`.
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

/// Mean of `1/r` between two flat squares with sides of 1, moved by `(dx, dy)`, `z` apart.
fn squares(dx: f64, dy: f64, z: f64) -> f64 {
    const SECOND: [(f64, f64); 3] = [(-1.0, 1.0), (0.0, -2.0), (1.0, 1.0)];
    let mut sum = 0.0;
    for (i, a) in SECOND {
        for (j, b) in SECOND {
            sum += a * b * corner(dx + i, dy + j, z);
        }
    }
    sum
}

/// Mean of `1/r` between two square prisms with the side `h` and the heights `t1` and `t2`,
/// their centres `(dx, dy, dz)` apart. All lengths in one unit, the result in 1 / unit.
///
/// The prisms are the same (`dz` = 0 and `t1 == t2`), or one is above the other.
///
/// ```
/// use lohuwika_layout::inductance::mean_inverse_distance;
/// // Far away: 1 / distance.
/// let far = mean_inverse_distance(1.0, (0.1, 0.1), (300.0, 400.0, 0.0));
/// assert!((far * 500.0 - 1.0).abs() < 1e-5);
/// ```
#[must_use]
pub fn mean_inverse_distance(h: f64, (t1, t2): (f64, f64), (dx, dy, dz): (f64, f64, f64)) -> f64 {
    let square = dx * dx + dy * dy + dz * dz;
    let size = FAR * h.max(t1).max(t2);
    if square > size * size {
        // Second moments of the prisms; the Laplacian of 1/r is 0.
        let spread = h * h / 12.0 - (t1 * t1 + t2 * t2) / 24.0;
        let r = square.sqrt();
        return (1.0 - spread * (3.0 * dz * dz - square) / (square * square)) / r;
    }
    let (x, y) = (dx / h, dy / h);
    let mut mean = 0.0;
    if dz == 0.0 {
        // Two heights in one layer are `u` apart with the density 2 (t - u) / t².
        for (p, w) in GAUSS_8 {
            mean += w * 2.0 * (1.0 - p) * squares(x, y, p * t1 / h);
        }
    } else {
        for (p, w) in GAUSS_8 {
            for (q, v) in GAUSS_8 {
                let z = dz.abs() + (p - 0.5) * t1 + (q - 0.5) * t2;
                mean += w * v * squares(x, y, z / h);
            }
        }
    }
    mean / h
}

/// Mutual inductance in H of two parallel lines, from `a.0` to `a.1` and from `b.0` to `b.1`
/// along their direction, `distance` > 0 apart. All in m. With the radius as distance: the
/// self-inductance of a thin tube.
///
/// ```
/// use lohuwika_layout::inductance::parallel_lines;
/// // 1 m of wire with a radius of 1 mm, current on its surface: 2e-7 * (ln(2 / 0.001) - 1).
/// let l = parallel_lines((0.0, 1.0), (0.0, 1.0), 1e-3);
/// assert!((l - 1.3202e-6).abs() < 1e-9);
/// ```
#[must_use]
pub fn parallel_lines(a: (f64, f64), b: (f64, f64), distance: f64) -> f64 {
    let part = |u: f64| {
        let r = (u * u + distance * distance).sqrt();
        a_asinh(u, distance, r) - r
    };
    MU0_4PI * (part(a.1 - b.0) + part(a.0 - b.1) - part(a.1 - b.1) - part(a.0 - b.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean of `1/r` over two prisms from sums over `n` points per direction, all different.
    fn by_sums(h: f64, t: f64, d: (f64, f64, f64), n: usize) -> f64 {
        let m = n + 1;
        let at = |k: usize, n: usize, size: f64| ((k as f64 + 0.5) / n as f64 - 0.5) * size;
        let mut sum = 0.0;
        // The offsets in one direction have a triangular density: sum over offsets only.
        let offsets = |size: f64| -> Vec<(f64, f64)> {
            let mut o = Vec::new();
            for i in 0..n {
                for j in 0..m {
                    o.push((at(i, n, size) - at(j, m, size), 1.0 / (n * m) as f64));
                }
            }
            o
        };
        let (flat, high) = (offsets(h), offsets(t));
        for (x, p) in &flat {
            for (y, q) in &flat {
                for (z, w) in &high {
                    let r = [x + d.0, y + d.1, z + d.2];
                    sum += p * q * w / (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
                }
            }
        }
        sum
    }

    #[test]
    fn mean_equals_a_sum_over_points() {
        for (d, within) in [
            ((0.0, 0.0, 0.0), 0.03),
            ((1.0, 0.0, 0.0), 2e-3),
            ((1.0, 1.0, 0.0), 1e-3),
            ((3.0, -2.0, 0.0), 1e-3),
            ((0.0, 0.0, 1.5), 1e-3),
            ((-2.0, 1.0, 0.8), 1e-3),
        ] {
            let exact = mean_inverse_distance(1.0, (0.4, 0.4), d);
            let sum = by_sums(1.0, 0.4, d, 8);
            assert!((exact / sum - 1.0).abs() < within, "{d:?}: {exact} {sum}");
        }
    }

    #[test]
    fn a_flat_square_has_the_known_mean() {
        // Square with side 1: 4 ln(1 + sqrt 2) - 4 (sqrt 2 - 1) / 3 = 2.973 210.
        let exact = 4.0 * ln(1.0 + 2f64.sqrt()) - 4.0 * (2f64.sqrt() - 1.0) / 3.0;
        let mean = mean_inverse_distance(1.0, (1e-6, 1e-6), (0.0, 0.0, 0.0));
        assert!((mean - exact).abs() < 1e-5, "{mean} {exact}");
    }

    #[test]
    fn series_and_closed_form_meet() {
        for (z, t) in [(0.0, 0.14), (1.6, 0.14), (6.0, 0.9)] {
            for (x, y) in [(10.1, 0.0), (7.3, 7.1), (0.5, 10.02)] {
                let far = mean_inverse_distance(1.0, (t, t), (x, y, z));
                let mut near = 0.0;
                for (p, w) in GAUSS_8 {
                    for (q, v) in GAUSS_8 {
                        near += w * v * squares(x, y, z + (p - q) * t);
                    }
                }
                assert!((far / near - 1.0).abs() < 1e-5, "{x} {y} {z}: {far} {near}");
            }
        }
    }

    #[test]
    fn lines_side_by_side_and_one_after_the_other() {
        // Grover: 2e-7 l (ln(l/d + sqrt(1 + l²/d²)) - sqrt(1 + d²/l²) + d/l), l = 1, d = 0.1.
        let q = 101f64.sqrt();
        let side = 2e-7 * (ln(10.0 + q) - q / 10.0 + 0.1);
        let m = parallel_lines((0.0, 1.0), (0.0, 1.0), 0.1);
        assert!((m / side - 1.0).abs() < 1e-12, "{m} {side}");
        // Two halves: their self and mutual parts give the whole line.
        let half = parallel_lines((0.0, 0.5), (0.0, 0.5), 0.1);
        let both = parallel_lines((0.0, 0.5), (0.5, 1.0), 0.1);
        assert!((2.0 * (half + both) / side - 1.0).abs() < 1e-12);
        // Far apart: less, never negative.
        let far = parallel_lines((0.0, 0.5), (9.0, 9.5), 0.1);
        assert!(far > 0.0 && far < both / 10.0);
    }
}
