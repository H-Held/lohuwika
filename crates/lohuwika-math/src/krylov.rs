// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tools of the model order reduction (LoHuWiKa#080): an orthonormal basis that grows by block
//! Arnoldi steps with deflation, and the eigen decomposition of a small symmetric matrix.

/// Orthonormal vectors of length `n`, built one at a time (block Arnoldi with deflation).
///
/// ```
/// use lohuwika_math::krylov::Basis;
/// let mut b = Basis::new(3);
/// assert!(b.add(vec![3.0, 4.0, 0.0]));
/// assert!(b.add(vec![1.0, 0.0, 0.0]));
/// // Lies in the span of the first two: deflated.
/// assert!(!b.add(vec![2.0, 1.0, 0.0]));
/// assert_eq!(b.len(), 2);
/// let dot: f64 = b.vectors()[0].iter().zip(&b.vectors()[1]).map(|(x, y)| x * y).sum();
/// assert!(dot.abs() < 1e-15);
/// ```
#[derive(Clone, Debug)]
pub struct Basis {
    n: usize,
    vectors: Vec<Vec<f64>>,
}

/// A candidate is deflated when less than this part of its length is left after the
/// orthogonalisation against the basis.
pub const DEFLATION: f64 = 1e-10;

impl Basis {
    pub fn new(n: usize) -> Self {
        Self {
            n,
            vectors: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.vectors.len()
    }

    pub fn is_empty(&self) -> bool {
        self.vectors.is_empty()
    }

    pub fn vectors(&self) -> &[Vec<f64>] {
        &self.vectors
    }

    /// Remove and return the last vector.
    pub fn pop(&mut self) -> Option<Vec<f64>> {
        self.vectors.pop()
    }

    /// Orthogonalise `v` against the basis (modified Gram-Schmidt, twice) and add it with unit
    /// length. `false` (not added): `v` has the wrong length, is not finite, or is deflated (less
    /// than [`DEFLATION`] of its length is left).
    pub fn add(&mut self, mut v: Vec<f64>) -> bool {
        if v.len() != self.n || v.iter().any(|x| !x.is_finite()) {
            return false;
        }
        let start = norm(&v);
        if start == 0.0 {
            return false;
        }
        for _ in 0..2 {
            for q in &self.vectors {
                let d = dot(q, &v);
                for (x, y) in v.iter_mut().zip(q) {
                    *x -= d * y;
                }
            }
        }
        let left = norm(&v);
        // Values are finite here, so `<=` is the exact complement of `>`.
        if left <= DEFLATION * start {
            return false;
        }
        v.iter_mut().for_each(|x| *x /= left);
        self.vectors.push(v);
        true
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn norm(a: &[f64]) -> f64 {
    dot(a, a).sqrt()
}

/// Eigenvalues and eigenvectors of the symmetric row-major `n x n` matrix `a` (cyclic Jacobi).
/// Returns `(values, vectors)`: `vectors` is row-major with eigenvector `k` in column `k`;
/// values in ascending order. Only the lower triangle is read. `None`: wrong length, a value
/// that is not finite, or no convergence in 100 sweeps.
///
/// ```
/// use lohuwika_math::krylov::symmetric_eigen;
/// let (w, v) = symmetric_eigen(&[2.0, 1.0, 1.0, 2.0], 2).unwrap();
/// assert!((w[0] - 1.0).abs() < 1e-15 && (w[1] - 3.0).abs() < 1e-15);
/// // A v = w v for the first column.
/// assert!((2.0 * v[0] + v[2] - w[0] * v[0]).abs() < 1e-15);
/// ```
pub fn symmetric_eigen(a: &[f64], n: usize) -> Option<(Vec<f64>, Vec<f64>)> {
    if a.len() != n * n || a.iter().any(|x| !x.is_finite()) {
        return None;
    }
    let mut m = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            m[i * n + j] = a[i * n + j];
            m[j * n + i] = a[i * n + j];
        }
    }
    let mut v = vec![0.0; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    let total: f64 = m.iter().map(|x| x * x).sum::<f64>().sqrt();
    let mut converged = false;
    for _ in 0..100 {
        let off: f64 = (0..n)
            .flat_map(|i| (0..i).map(move |j| (i, j)))
            .map(|(i, j)| m[i * n + j] * m[i * n + j])
            .sum::<f64>()
            .sqrt();
        if off <= 1e-15 * total || total == 0.0 {
            converged = true;
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                let apq = m[p * n + q];
                if apq == 0.0 {
                    continue;
                }
                let (app, aqq) = (m[p * n + p], m[q * n + q]);
                let theta = (aqq - app) / (2.0 * apq);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let t = if theta == 0.0 { 1.0 } else { t };
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for k in 0..n {
                    let (mkp, mkq) = (m[k * n + p], m[k * n + q]);
                    m[k * n + p] = c * mkp - s * mkq;
                    m[k * n + q] = s * mkp + c * mkq;
                }
                for k in 0..n {
                    let (mpk, mqk) = (m[p * n + k], m[q * n + k]);
                    m[p * n + k] = c * mpk - s * mqk;
                    m[q * n + k] = s * mpk + c * mqk;
                }
                m[p * n + q] = 0.0;
                m[q * n + p] = 0.0;
                for k in 0..n {
                    let (vkp, vkq) = (v[k * n + p], v[k * n + q]);
                    v[k * n + p] = c * vkp - s * vkq;
                    v[k * n + q] = s * vkp + c * vkq;
                }
            }
        }
    }
    if !converged {
        return None;
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|x, y| m[x * n + x].total_cmp(&m[y * n + y]));
    let values = order.iter().map(|k| m[k * n + k]).collect();
    let mut vectors = vec![0.0; n * n];
    for (col, k) in order.iter().enumerate() {
        for i in 0..n {
            vectors[i * n + col] = v[i * n + k];
        }
    }
    Some((values, vectors))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eigen_of_a_known_matrix() {
        // Tridiagonal (2, -1): eigenvalues 2 - 2 cos(k pi / (n + 1)).
        let n = 8;
        let mut a = vec![0.0; n * n];
        for i in 0..n {
            a[i * n + i] = 2.0;
            if i > 0 {
                a[i * n + i - 1] = -1.0;
                a[(i - 1) * n + i] = -1.0;
            }
        }
        let (w, v) = symmetric_eigen(&a, n).expect("eigen");
        for (k, wk) in w.iter().enumerate() {
            let exact = 2.0 - 2.0 * crate::cos((k + 1) as f64 * std::f64::consts::PI / 9.0);
            assert!((wk - exact).abs() < 1e-13, "{k}: {wk} {exact}");
            // Residual A v - w v.
            for i in 0..n {
                let av: f64 = (0..n).map(|j| a[i * n + j] * v[j * n + k]).sum();
                assert!((av - wk * v[i * n + k]).abs() < 1e-13);
            }
        }
        // Orthonormal vectors.
        for p in 0..n {
            for q in 0..n {
                let d: f64 = (0..n).map(|i| v[i * n + p] * v[i * n + q]).sum();
                let want = if p == q { 1.0 } else { 0.0 };
                assert!((d - want).abs() < 1e-13);
            }
        }
    }

    #[test]
    fn eigen_rejects_bad_input() {
        assert!(symmetric_eigen(&[1.0, 2.0, 3.0], 2).is_none());
        assert!(symmetric_eigen(&[f64::NAN], 1).is_none());
        assert_eq!(symmetric_eigen(&[], 0), Some((vec![], vec![])));
    }

    #[test]
    fn basis_deflates_dependent_vectors() {
        let mut b = Basis::new(4);
        assert!(b.add(vec![1.0, 1.0, 0.0, 0.0]));
        assert!(b.add(vec![1.0, -1.0, 1e-3, 0.0]));
        // Dependent up to 1e-12 of its length: deflated.
        assert!(!b.add(vec![2.0, 0.0, 1e-3 + 1e-12, 0.0]));
        assert!(!b.add(vec![0.0; 4]));
        assert!(!b.add(vec![1.0; 3]));
        assert!(!b.add(vec![f64::INFINITY, 0.0, 0.0, 0.0]));
        assert!(b.add(vec![0.0, 0.0, 0.0, 5.0]));
        assert_eq!(b.len(), 3);
        for p in b.vectors() {
            for q in b.vectors() {
                let d = dot(p, q);
                assert!(d.abs() < 1e-15 || (d - 1.0).abs() < 1e-15);
            }
        }
    }
}
