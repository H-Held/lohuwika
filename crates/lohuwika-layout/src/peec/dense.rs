// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Dense complex and real solvers of the PEEC equations (LoHuWiKa#049 R2, R5). One thread, fixed
//! order of every sum: the same input gives the same bits (R6).
//!
//! Symmetric matrices are kept as packed lower triangles by rows: entry `(i, j)`, `j <= i`, at
//! `i (i + 1) / 2 + j`.

use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// Complex number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct C {
    pub re: f64,
    pub im: f64,
}

impl C {
    pub const ZERO: C = C { re: 0.0, im: 0.0 };

    pub fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    pub fn real(re: f64) -> Self {
        Self { re, im: 0.0 }
    }

    pub fn norm_sqr(self) -> f64 {
        self.re * self.re + self.im * self.im
    }

    pub fn abs(self) -> f64 {
        self.norm_sqr().sqrt()
    }
}

impl Add for C {
    type Output = C;
    fn add(self, o: C) -> C {
        C::new(self.re + o.re, self.im + o.im)
    }
}

impl Sub for C {
    type Output = C;
    fn sub(self, o: C) -> C {
        C::new(self.re - o.re, self.im - o.im)
    }
}

impl Mul for C {
    type Output = C;
    fn mul(self, o: C) -> C {
        C::new(
            self.re * o.re - self.im * o.im,
            self.re * o.im + self.im * o.re,
        )
    }
}

impl Mul<f64> for C {
    type Output = C;
    fn mul(self, k: f64) -> C {
        C::new(self.re * k, self.im * k)
    }
}

impl Div for C {
    type Output = C;
    fn div(self, o: C) -> C {
        let d = o.norm_sqr();
        C::new(
            (self.re * o.re + self.im * o.im) / d,
            (self.im * o.re - self.re * o.im) / d,
        )
    }
}

impl Neg for C {
    type Output = C;
    fn neg(self) -> C {
        C::new(-self.re, -self.im)
    }
}

impl AddAssign for C {
    fn add_assign(&mut self, o: C) {
        self.re += o.re;
        self.im += o.im;
    }
}

impl SubAssign for C {
    fn sub_assign(&mut self, o: C) {
        self.re -= o.re;
        self.im -= o.im;
    }
}

/// Entries of a packed triangle of order `n`.
pub fn packed_len(n: usize) -> usize {
    n * (n + 1) / 2
}

fn row(i: usize) -> usize {
    i * (i + 1) / 2
}

/// `L D Lᵀ` of a complex symmetric matrix without pivoting. Stable when the real or the imaginary
/// part is positive definite (Higham 1998): `Z = R + jωL` has both.
pub struct Ldlt {
    n: usize,
    /// Packed: `L` below the diagonal, `D` on it.
    a: Vec<C>,
}

impl Ldlt {
    /// Factor the packed matrix `a` in place. `None` when a pivot is 0 or not finite.
    pub fn new(n: usize, mut a: Vec<C>) -> Option<Self> {
        let mut u = vec![C::ZERO; n];
        for i in 0..n {
            let ri = row(i);
            for j in 0..i {
                let rj = row(j);
                let mut s = a[ri + j];
                for k in 0..j {
                    s -= u[k] * a[rj + k];
                }
                u[j] = s;
                a[ri + j] = s / a[rj + j];
            }
            let mut d = a[ri + i];
            for k in 0..i {
                d -= u[k] * a[ri + k];
            }
            if !(d.abs() > 0.0 && d.re.is_finite() && d.im.is_finite()) {
                return None;
            }
            a[ri + i] = d;
        }
        Some(Self { n, a })
    }

    /// Solve `A x = b` in place. `first`: index of the first non-zero entry of `b`.
    pub fn solve(&self, x: &mut [C], first: usize) {
        let n = self.n;
        for i in first..n {
            let ri = row(i);
            let mut s = x[i];
            for k in first..i {
                s -= self.a[ri + k] * x[k];
            }
            x[i] = s;
        }
        for i in 0..n {
            x[i] = x[i] / self.a[row(i) + i];
        }
        for i in (0..n).rev() {
            let ri = row(i);
            let xi = x[i];
            for k in 0..i {
                let l = self.a[ri + k];
                x[k] -= l * xi;
            }
        }
    }
}

/// LU with partial pivoting of a full complex matrix (rows).
pub struct Lu {
    n: usize,
    a: Vec<C>,
    perm: Vec<usize>,
}

impl Lu {
    /// `None` when the matrix is singular.
    pub fn new(n: usize, mut a: Vec<C>) -> Option<Self> {
        let mut perm: Vec<usize> = (0..n).collect();
        for k in 0..n {
            // First row with the largest pivot: the same choice on every system.
            let mut p = k;
            let mut best = a[k * n + k].abs();
            for i in k + 1..n {
                let v = a[i * n + k].abs();
                if v > best {
                    best = v;
                    p = i;
                }
            }
            if !(best > 0.0 && best.is_finite()) {
                return None;
            }
            if p != k {
                for j in 0..n {
                    a.swap(k * n + j, p * n + j);
                }
                perm.swap(k, p);
            }
            let piv = a[k * n + k];
            for i in k + 1..n {
                let f = a[i * n + k] / piv;
                a[i * n + k] = f;
                if f == C::ZERO {
                    continue;
                }
                for j in k + 1..n {
                    let v = a[k * n + j];
                    a[i * n + j] -= f * v;
                }
            }
        }
        Some(Self { n, a, perm })
    }

    pub fn solve(&self, b: &[C]) -> Vec<C> {
        let n = self.n;
        let mut x: Vec<C> = self.perm.iter().map(|p| b[*p]).collect();
        for i in 0..n {
            let mut s = x[i];
            for k in 0..i {
                s -= self.a[i * n + k] * x[k];
            }
            x[i] = s;
        }
        for i in (0..n).rev() {
            let mut s = x[i];
            for k in i + 1..n {
                s -= self.a[i * n + k] * x[k];
            }
            x[i] = s / self.a[i * n + i];
        }
        x
    }
}

/// Cholesky factor of a real symmetric matrix (packed).
struct Cholesky {
    n: usize,
    g: Vec<f64>,
}

impl Cholesky {
    /// `None` when the matrix is not positive definite in floating point.
    fn new(n: usize, mut g: Vec<f64>) -> Option<Self> {
        for i in 0..n {
            let ri = row(i);
            for j in 0..i {
                let rj = row(j);
                let mut s = g[ri + j];
                for k in 0..j {
                    s -= g[ri + k] * g[rj + k];
                }
                g[ri + j] = s / g[rj + j];
            }
            let mut d = g[ri + i];
            for k in 0..i {
                d -= g[ri + k] * g[ri + k];
            }
            if !(d > 0.0 && d.is_finite()) {
                return None;
            }
            g[ri + i] = d.sqrt();
        }
        Some(Self { n, g })
    }

    fn solve(&self, x: &mut [f64]) {
        let n = self.n;
        for i in 0..n {
            let ri = row(i);
            let mut s = x[i];
            for k in 0..i {
                s -= self.g[ri + k] * x[k];
            }
            x[i] = s / self.g[ri + i];
        }
        for i in (0..n).rev() {
            let ri = row(i);
            x[i] /= self.g[ri + i];
            let xi = x[i];
            for k in 0..i {
                x[k] -= self.g[ri + k] * xi;
            }
        }
    }
}

/// 1-norm condition number of a real symmetric positive definite matrix (packed), with the
/// estimate of `‖A⁻¹‖₁` by Hager and Higham. Infinite when the matrix is not positive definite.
pub fn condition(n: usize, a: &[f64]) -> f64 {
    if n == 0 {
        return 1.0;
    }
    let mut sums = vec![0.0f64; n];
    for i in 0..n {
        for j in 0..=i {
            let v = a[row(i) + j].abs();
            sums[i] += v;
            if j != i {
                sums[j] += v;
            }
        }
    }
    let norm = sums.iter().copied().fold(0.0, f64::max);
    let Some(c) = Cholesky::new(n, a.to_vec()) else {
        return f64::INFINITY;
    };
    let mut x = vec![1.0 / n as f64; n];
    let mut estimate = 0.0f64;
    let mut last = usize::MAX;
    for _ in 0..5 {
        let mut y = x.clone();
        c.solve(&mut y);
        estimate = estimate.max(y.iter().map(|v| v.abs()).sum());
        let mut z: Vec<f64> = y
            .iter()
            .map(|v| if *v < 0.0 { -1.0 } else { 1.0 })
            .collect();
        c.solve(&mut z);
        let zx: f64 = z.iter().zip(&x).map(|(a, b)| a * b).sum();
        let (j, zj) =
            z.iter().enumerate().fold(
                (0, 0.0f64),
                |b, (k, v)| if v.abs() > b.1 { (k, v.abs()) } else { b },
            );
        if zj <= zx || j == last {
            break;
        }
        last = j;
        x = vec![0.0; n];
        x[j] = 1.0;
    }
    norm * estimate
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packed symmetric test matrix: real part `R` on the diagonal, imaginary part a kernel.
    fn matrix(n: usize) -> Vec<C> {
        let mut a = vec![C::ZERO; packed_len(n)];
        for i in 0..n {
            for j in 0..=i {
                let k = 1.0 / (1.0 + (i as f64 - j as f64).abs());
                a[row(i) + j] = C::new(if i == j { 0.3 } else { 0.0 }, k);
            }
        }
        a
    }

    fn mul(n: usize, a: &[C], x: &[C]) -> Vec<C> {
        let mut y = vec![C::ZERO; n];
        for i in 0..n {
            for j in 0..n {
                let v = if j <= i { a[row(i) + j] } else { a[row(j) + i] };
                y[i] += v * x[j];
            }
        }
        y
    }

    #[test]
    fn ldlt_solves_a_complex_symmetric_system() {
        let n = 30;
        let a = matrix(n);
        let x: Vec<C> = (0..n)
            .map(|k| C::new(k as f64, 1.0 - k as f64 / 7.0))
            .collect();
        let b = mul(n, &a, &x);
        let f = Ldlt::new(n, a).expect("factor");
        let mut y = b.clone();
        f.solve(&mut y, 0);
        for (p, q) in x.iter().zip(&y) {
            assert!((*p - *q).abs() < 1e-10, "{p:?} {q:?}");
        }
        // Right side with leading zeros.
        let mut e = vec![C::ZERO; n];
        e[20] = C::real(1.0);
        let mut full = e.clone();
        f.solve(&mut full, 0);
        f.solve(&mut e, 20);
        assert_eq!(full, e);
    }

    #[test]
    fn zero_pivot_is_refused() {
        assert!(Ldlt::new(2, vec![C::ZERO, C::real(1.0), C::real(1.0)]).is_none());
        assert!(Lu::new(
            2,
            vec![C::real(1.0), C::real(2.0), C::real(2.0), C::real(4.0)]
        )
        .is_none());
    }

    #[test]
    fn lu_solves_with_pivoting() {
        let a = vec![C::ZERO, C::real(2.0), C::new(1.0, 1.0), C::real(1.0)];
        let f = Lu::new(2, a).expect("lu");
        let x = f.solve(&[C::real(2.0), C::new(2.0, 1.0)]);
        // 2 x1 = 2; (1 + j) x0 + x1 = 2 + j.
        assert!((x[1] - C::real(1.0)).abs() < 1e-15);
        assert!((x[0] - C::real(1.0) / C::new(1.0, 1.0) * C::new(1.0, 1.0)).abs() < 1e-15);
    }

    #[test]
    fn condition_of_known_matrices() {
        // diag(1, 1e-6): 1e6.
        let c = condition(2, &[1.0, 0.0, 1e-6]);
        assert!((c / 1e6 - 1.0).abs() < 1e-12, "{c}");
        // [[2, 1], [1, 2]]: ‖A‖₁ = 3, ‖A⁻¹‖₁ = 1: 3.
        let c = condition(2, &[2.0, 1.0, 2.0]);
        assert!((c - 3.0).abs() < 1e-12, "{c}");
        // Singular: infinite.
        assert!(condition(2, &[1.0, 1.0, 1.0]).is_infinite());
    }
}
