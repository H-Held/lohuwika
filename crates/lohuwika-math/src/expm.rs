// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Matrix exponential of a small dense real matrix (LoHuWiKa#081): Padé approximant of degree
//! 13 with scaling and squaring. Only basic operations, so the result bits are the same on every
//! system.
//!
//! Method, written from the paper: N. J. Higham, "The scaling and squaring method for the matrix
//! exponential revisited", SIAM J. Matrix Anal. Appl. 26 (2005): `A` is scaled by `2^-s` until
//! its 1-norm is at most `theta_13 = 5.37`, where the Padé (13, 13) approximant has a backward
//! error below the unit round-off; the result is squared `s` times.

/// Coefficients `b_0 .. b_13` of the Padé (13, 13) approximant of `exp`.
const B: [f64; 14] = [
    64_764_752_532_480_000.0,
    32_382_376_266_240_000.0,
    7_771_770_303_897_600.0,
    1_187_353_796_428_800.0,
    129_060_195_264_000.0,
    10_559_470_521_600.0,
    670_442_572_800.0,
    33_522_128_640.0,
    1_323_241_920.0,
    40_840_800.0,
    960_960.0,
    16_380.0,
    182.0,
    1.0,
];

/// Largest 1-norm for the Padé (13, 13) approximant without scaling.
const THETA_13: f64 = 5.371_920_351_148_152;

fn matmul(a: &[f64], b: &[f64], n: usize) -> Vec<f64> {
    let mut out = vec![0.0; n * n];
    for i in 0..n {
        for k in 0..n {
            let aik = a[i * n + k];
            if aik == 0.0 {
                continue;
            }
            for j in 0..n {
                out[i * n + j] += aik * b[k * n + j];
            }
        }
    }
    out
}

fn norm1(a: &[f64], n: usize) -> f64 {
    (0..n)
        .map(|j| (0..n).map(|i| a[i * n + j].abs()).sum::<f64>())
        .fold(0.0, f64::max)
}

/// `X` with `p X = q`, both `n x n` row-major, by LU with partial pivoting; `None` if `p` is
/// singular.
fn solve(mut p: Vec<f64>, mut q: Vec<f64>, n: usize) -> Option<Vec<f64>> {
    for k in 0..n {
        let pivot = (k..n).max_by(|&a, &b| p[a * n + k].abs().total_cmp(&p[b * n + k].abs()))?;
        if p[pivot * n + k] == 0.0 || !p[pivot * n + k].is_finite() {
            return None;
        }
        if pivot != k {
            for j in 0..n {
                p.swap(k * n + j, pivot * n + j);
                q.swap(k * n + j, pivot * n + j);
            }
        }
        let d = p[k * n + k];
        for i in k + 1..n {
            let f = p[i * n + k] / d;
            if f == 0.0 {
                continue;
            }
            for j in k..n {
                p[i * n + j] -= f * p[k * n + j];
            }
            for j in 0..n {
                q[i * n + j] -= f * q[k * n + j];
            }
        }
    }
    for k in (0..n).rev() {
        let d = p[k * n + k];
        for j in 0..n {
            let mut acc = q[k * n + j];
            for l in k + 1..n {
                acc -= p[k * n + l] * q[l * n + j];
            }
            q[k * n + j] = acc / d;
        }
    }
    Some(q)
}

/// `exp(a)` of the row-major `n x n` matrix `a`.
///
/// Returns `None` for a wrong length, a value that is not finite, or a result that is not
/// finite.
///
/// ```
/// use lohuwika_math::expm::expm;
/// // Rotation generator: exp([[0, -t], [t, 0]]) = [[cos t, -sin t], [sin t, cos t]].
/// let e = expm(&[0.0, -1.0, 1.0, 0.0], 2).unwrap();
/// assert!((e[0] - lohuwika_math::cos(1.0)).abs() < 1e-15);
/// assert!((e[2] - lohuwika_math::sin(1.0)).abs() < 1e-15);
/// assert_eq!(expm(&[f64::NAN], 1), None);
/// ```
#[must_use]
pub fn expm(a: &[f64], n: usize) -> Option<Vec<f64>> {
    if a.len() != n * n || a.iter().any(|x| !x.is_finite()) {
        return None;
    }
    if n == 0 {
        return Some(Vec::new());
    }
    let norm = norm1(a, n);
    let mut s = 0_i32;
    while norm * crate::powi(0.5, s) > THETA_13 {
        s += 1;
    }
    let scale = crate::powi(0.5, s);
    let a: Vec<f64> = a.iter().map(|x| x * scale).collect();
    let a2 = matmul(&a, &a, n);
    let a4 = matmul(&a2, &a2, n);
    let a6 = matmul(&a4, &a2, n);
    let comb = |c6: f64, c4: f64, c2: f64, c0: f64| {
        let mut m = vec![0.0; n * n];
        for i in 0..n * n {
            m[i] = c6 * a6[i] + c4 * a4[i] + c2 * a2[i];
        }
        for i in 0..n {
            m[i * n + i] += c0;
        }
        m
    };
    // U = A [A6 (b13 A6 + b11 A4 + b9 A2) + b7 A6 + b5 A4 + b3 A2 + b1 I],
    // V = A6 (b12 A6 + b10 A4 + b8 A2) + b6 A6 + b4 A4 + b2 A2 + b0 I.
    let inner_u = matmul(&a6, &comb(B[13], B[11], B[9], 0.0), n);
    let tail_u = comb(B[7], B[5], B[3], B[1]);
    let sum_u: Vec<f64> = inner_u.iter().zip(&tail_u).map(|(x, y)| x + y).collect();
    let u = matmul(&a, &sum_u, n);
    let inner_v = matmul(&a6, &comb(B[12], B[10], B[8], 0.0), n);
    let tail_v = comb(B[6], B[4], B[2], B[0]);
    let v: Vec<f64> = inner_v.iter().zip(&tail_v).map(|(x, y)| x + y).collect();
    let p: Vec<f64> = v.iter().zip(&u).map(|(v, u)| v - u).collect();
    let q: Vec<f64> = v.iter().zip(&u).map(|(v, u)| v + u).collect();
    let mut e = solve(p, q, n)?;
    for _ in 0..s {
        e = matmul(&e, &e, n);
    }
    if e.iter().any(|x| !x.is_finite()) {
        return None;
    }
    Some(e)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn diagonal_gives_scalar_exponentials() {
        let e = expm(&[-3.0, 0.0, 0.0, 50.0], 2).unwrap();
        assert!((e[0] - crate::exp(-3.0)).abs() <= 1e-15 * crate::exp(-3.0) * 4.0);
        assert!((e[3] - crate::exp(50.0)).abs() <= 1e-13 * crate::exp(50.0));
        assert_eq!((e[1], e[2]), (0.0, 0.0));
    }

    #[test]
    fn nilpotent_series_ends() {
        // exp([[0, 1, 0], [0, 0, 1], [0, 0, 0]] t) = I + N t + N^2 t^2 / 2.
        let t = 7.0;
        let e = expm(&[0.0, t, 0.0, 0.0, 0.0, t, 0.0, 0.0, 0.0], 3).unwrap();
        let want = [1.0, t, t * t / 2.0, 0.0, 1.0, t, 0.0, 0.0, 1.0];
        for (g, w) in e.iter().zip(&want) {
            assert!((g - w).abs() <= 1e-13 * w.abs().max(1.0), "{g} vs {w}");
        }
    }

    #[test]
    fn stiff_decay_needs_squarings() {
        // Norm 1e6: 18 squarings; exp(-1e6) underflows to 0. The rounding of exp(-1 / 2^18)
        // grows by 2 in every squaring: limit 2^18 epsilon, relative.
        let e = expm(&[-1e6, 0.0, 0.0, -1.0], 2).unwrap();
        assert!(e[0].abs() < 1e-300);
        let want = crate::exp(-1.0);
        assert!((e[3] - want).abs() <= crate::powi(2.0, 18) * f64::EPSILON * want);
    }

    #[test]
    fn invalid_input_gives_none() {
        assert_eq!(expm(&[1.0, 2.0, 3.0], 2), None);
        assert_eq!(expm(&[f64::INFINITY], 1), None);
        // exp(1000) overflows.
        assert_eq!(expm(&[1000.0], 1), None);
        assert_eq!(expm(&[], 0), Some(Vec::new()));
    }
}
