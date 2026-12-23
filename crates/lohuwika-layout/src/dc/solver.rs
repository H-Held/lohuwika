// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Conjugate gradients with Jacobi preconditioner on a symmetric positive definite sparse
//! matrix (LoHuWiKa#036). Fixed order of every sum: same input, same bits (R7).

/// Conductance matrix of a resistor network: `(A x)_i = ground_i·x_i + Σ_j G_ij·(x_i − x_j)`.
/// The product is formed from differences, so a large common voltage (for example 1 V with
/// mV drops) loses no digits.
#[derive(Clone, Debug, PartialEq)]
pub struct Csr {
    pub n: usize,
    /// Conductance of node `i` to fixed voltages (sinks, sources).
    pub ground: Vec<f64>,
    pub start: Vec<usize>,
    pub col: Vec<usize>,
    /// Conductance to `col` (> 0); every edge is stored in both rows.
    pub g: Vec<f64>,
}

impl Csr {
    /// From edges `(i, j, G)` between unknowns (`i != j`) and the conductance to ground per
    /// unknown. Parallel edges are added in input order (deterministic sums).
    pub fn from_edges(n: usize, edges: &[(usize, usize, f64)], ground: Vec<f64>) -> Self {
        let mut t: Vec<(usize, usize, f64)> = Vec::with_capacity(edges.len() * 2);
        for &(i, j, g) in edges {
            t.push((i, j, g));
            t.push((j, i, g));
        }
        // Stable sort keeps the order of equal positions.
        t.sort_by_key(|&(r, c, _)| (r, c));
        let mut start = vec![0usize; n + 1];
        let mut col = Vec::with_capacity(t.len());
        let mut val: Vec<f64> = Vec::with_capacity(t.len());
        let mut last: Option<(usize, usize)> = None;
        for (r, c, v) in t {
            if last == Some((r, c)) {
                *val.last_mut().expect("entry") += v;
            } else {
                col.push(c);
                val.push(v);
                start[r + 1] += 1;
                last = Some((r, c));
            }
        }
        for r in 0..n {
            start[r + 1] += start[r];
        }
        Csr {
            n,
            ground,
            start,
            col,
            g: val,
        }
    }

    pub fn mul(&self, x: &[f64], y: &mut [f64]) {
        for r in 0..self.n {
            let mut s = self.ground[r] * x[r];
            for k in self.start[r]..self.start[r + 1] {
                s += self.g[k] * (x[r] - x[self.col[k]]);
            }
            y[r] = s;
        }
    }

    pub fn diag(&self) -> Vec<f64> {
        (0..self.n)
            .map(|r| self.ground[r] + self.g[self.start[r]..self.start[r + 1]].iter().sum::<f64>())
            .collect()
    }
}

/// Result of [`cg`].
#[derive(Clone, Debug, PartialEq)]
pub struct CgResult {
    pub x: Vec<f64>,
    pub iterations: usize,
    /// `|b - A x| / |b|` of the returned `x`, recomputed at the end.
    pub residual: f64,
    pub converged: bool,
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Restarts at the round-off floor before [`cg`] accepts the best `x` (residual <= `floor`).
const RESTARTS: usize = 3;

/// Solve `A x = b` to `|b - A x| <= tol |b|` within `max_iter` steps. When the true residual
/// stops falling at round-off level (after [`RESTARTS`] restarts that each found the updated
/// residual below `tol` but the true one above), `x` is accepted if its residual is at most
/// `floor`.
pub fn cg(a: &Csr, b: &[f64], tol: f64, floor: f64, max_iter: usize) -> CgResult {
    cg_until(a, b, (tol, floor), max_iter, &|| false)
}

/// As [`cg`]; it also ends, not converged, as soon as `stop` says so (asked before every step).
pub fn cg_until(
    a: &Csr,
    b: &[f64],
    (tol, floor): (f64, f64),
    max_iter: usize,
    stop: &dyn Fn() -> bool,
) -> CgResult {
    let n = a.n;
    let bnorm = dot(b, b).sqrt();
    if n == 0 || bnorm == 0.0 {
        return CgResult {
            x: vec![0.0; n],
            iterations: 0,
            residual: 0.0,
            converged: true,
        };
    }
    let inv: Vec<f64> = a
        .diag()
        .iter()
        .map(|d| if *d > 0.0 { 1.0 / d } else { 1.0 })
        .collect();
    let mut x = vec![0.0; n];
    let mut r = b.to_vec();
    let mut z: Vec<f64> = r.iter().zip(&inv).map(|(r, i)| r * i).collect();
    let mut p = z.clone();
    let mut q = vec![0.0; n];
    let mut rz = dot(&r, &z);
    let mut it = 0;
    let mut restarts = 0;
    let true_residual = |x: &[f64], q: &mut [f64]| {
        a.mul(x, q);
        let s: f64 = b
            .iter()
            .zip(q.iter())
            .map(|(b, ax)| (b - ax) * (b - ax))
            .sum();
        s.sqrt() / bnorm
    };
    loop {
        if dot(&r, &r).sqrt() <= tol * bnorm {
            // The updated residual drifts from the true one: check, else go on.
            let res = true_residual(&x, &mut q);
            restarts += 1;
            if res <= tol || (restarts > RESTARTS && res <= floor) {
                return CgResult {
                    x,
                    iterations: it,
                    residual: res,
                    converged: true,
                };
            }
            a.mul(&x, &mut q);
            for i in 0..n {
                r[i] = b[i] - q[i];
                z[i] = r[i] * inv[i];
            }
            p.copy_from_slice(&z);
            rz = dot(&r, &z);
        }
        if it >= max_iter || stop() {
            let res = true_residual(&x, &mut q);
            return CgResult {
                x,
                iterations: it,
                residual: res,
                converged: res <= tol,
            };
        }
        a.mul(&p, &mut q);
        let pq = dot(&p, &q);
        if pq <= 0.0 {
            let res = true_residual(&x, &mut q);
            return CgResult {
                x,
                iterations: it,
                residual: res,
                converged: res <= tol,
            };
        }
        let alpha = rz / pq;
        for i in 0..n {
            x[i] += alpha * p[i];
            r[i] -= alpha * q[i];
            z[i] = r[i] * inv[i];
        }
        let rz_new = dot(&r, &z);
        let beta = rz_new / rz;
        rz = rz_new;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        it += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1D chain of `n` unit conductances, node 0 tied to ground by 1, current 1 into the last.
    fn chain(n: usize) -> (Csr, Vec<f64>) {
        let edges: Vec<(usize, usize, f64)> = (0..n - 1).map(|i| (i, i + 1, 1.0)).collect();
        let mut ground = vec![0.0; n];
        ground[0] = 1.0;
        let mut b = vec![0.0; n];
        b[n - 1] = 1.0;
        (Csr::from_edges(n, &edges, ground), b)
    }

    #[test]
    fn chain_gives_ohms_law() {
        let (a, b) = chain(50);
        let r = cg(&a, &b, 1e-14, 1e-12, 1000);
        assert!(r.converged);
        // Node k sits behind k + 1 unit resistors.
        for (k, v) in r.x.iter().enumerate() {
            assert!((v - (k + 1) as f64).abs() < 1e-10, "{k}: {v}");
        }
    }

    #[test]
    fn too_few_iterations_is_not_converged() {
        let (a, b) = chain(50);
        let r = cg(&a, &b, 1e-14, 1e-12, 3);
        assert!(!r.converged);
        assert!(r.residual > 1e-3);
    }

    #[test]
    fn parallel_edges_are_summed() {
        let a = Csr::from_edges(2, &[(0, 1, 2.0), (1, 0, 3.0)], vec![1.0, 0.0]);
        assert_eq!(a.diag(), vec![6.0, 5.0]);
        let mut y = vec![0.0; 2];
        a.mul(&[1.0, 1.0], &mut y);
        assert_eq!(y, vec![1.0, 0.0]);
    }
}
