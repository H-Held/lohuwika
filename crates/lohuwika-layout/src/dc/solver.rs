// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Conjugate gradients with Jacobi preconditioner on a symmetric positive definite sparse
//! matrix (LoHuWiKa#036). Fixed order of every sum: same input, same bits (R7).
//! [`cg_from`] has a stronger preconditioner for the many similar matrices of a run over time
//! (LoHuWiKa#037).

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
    let inv: Vec<f64> = a
        .diag()
        .iter()
        .map(|d| if *d > 0.0 { 1.0 / d } else { 1.0 })
        .collect();
    let jacobi = |r: &[f64], z: &mut [f64]| {
        for (z, (r, i)) in z.iter_mut().zip(r.iter().zip(&inv)) {
            *z = r * i;
        }
    };
    iterate(a, b, (tol, floor), max_iter, stop, &jacobi)
}

/// The steps of [`cg_until`]; `precondition` gives `z = M⁻¹ r`.
fn iterate(
    a: &Csr,
    b: &[f64],
    (tol, floor): (f64, f64),
    max_iter: usize,
    stop: &dyn Fn() -> bool,
    precondition: &dyn Fn(&[f64], &mut [f64]),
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
    let mut x = vec![0.0; n];
    let mut r = b.to_vec();
    let mut z = vec![0.0; n];
    precondition(&r, &mut z);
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
            }
            precondition(&r, &mut z);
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
        }
        precondition(&r, &mut z);
        let rz_new = dot(&r, &z);
        let beta = rz_new / rz;
        rz = rz_new;
        for i in 0..n {
            p[i] = z[i] + beta * p[i];
        }
        it += 1;
    }
}

/// Part of the dropped fill that [`Cholesky`] puts on the diagonal. 1 is best on fine grids, a little
/// less keeps every pivot above 0.
const FILL: f64 = 0.97;

/// Modified incomplete Cholesky factor without fill, `M = (D − L) D⁻¹ (D − Lᵀ)`; `L` holds the
/// conductances of the matrix, so only the pivots `D` are stored. On grids it needs far fewer steps
/// than the diagonal alone.
struct Cholesky<'a> {
    a: &'a Csr,
    /// 1 / pivot.
    inv: Vec<f64>,
}

impl<'a> Cholesky<'a> {
    fn new(a: &'a Csr) -> Self {
        let mut inv = a.diag();
        let row = |r: usize| (a.start[r]..a.start[r + 1]).map(|k| (a.col[k], a.g[k]));
        // Conductance to later unknowns.
        let later = |r: usize| row(r).filter(|(c, _)| *c > r).map(|(_, g)| g).sum::<f64>();
        let later: Vec<f64> = (0..a.n).map(later).collect();
        for r in 0..a.n {
            let less = row(r).filter(|(c, _)| *c < r);
            let less = less.map(|(c, g)| g * inv[c] * (g + FILL * (later[c] - g)));
            let pivot = inv[r] - less.sum::<f64>();
            let pivot = if pivot > 0.0 { pivot } else { inv[r] };
            inv[r] = if pivot > 0.0 { 1.0 / pivot } else { 1.0 };
        }
        Cholesky { a, inv }
    }

    /// `z = M⁻¹ r`.
    fn apply(&self, r: &[f64], z: &mut [f64]) {
        let (a, n) = (self.a, r.len());
        for i in 0..n {
            let mut s = r[i];
            for k in a.start[i]..a.start[i + 1] {
                if a.col[k] >= i {
                    break;
                }
                s += a.g[k] * z[a.col[k]];
            }
            z[i] = s * self.inv[i];
        }
        for i in (0..n).rev() {
            let mut s = 0.0;
            for k in (a.start[i]..a.start[i + 1]).rev() {
                if a.col[k] <= i {
                    break;
                }
                s += a.g[k] * z[a.col[k]];
            }
            z[i] += s * self.inv[i];
        }
    }
}

/// As [`cg_until`], from the approximate solution `x` and with [`Cholesky`]. `tol`, `floor` and the
/// residual of the result are relative to `|b|` as there.
pub fn cg_from(
    a: &Csr,
    b: &[f64],
    mut x: Vec<f64>,
    (tol, floor): (f64, f64),
    max_iter: usize,
    stop: &dyn Fn() -> bool,
) -> CgResult {
    let mut r = vec![0.0; a.n];
    a.mul(&x, &mut r);
    for (r, b) in r.iter_mut().zip(b) {
        *r = b - *r;
    }
    let (bnorm, rnorm) = (dot(b, b).sqrt(), dot(&r, &r).sqrt());
    if bnorm == 0.0 || rnorm == 0.0 {
        if bnorm == 0.0 {
            x.fill(0.0);
        }
        return CgResult {
            x,
            iterations: 0,
            residual: 0.0,
            converged: true,
        };
    }
    let k = bnorm / rnorm;
    let m = Cholesky::new(a);
    let limits = (tol * k, floor * k);
    let mut res = iterate(a, &r, limits, max_iter, stop, &|r, z| m.apply(r, z));
    for (x, d) in x.iter_mut().zip(&res.x) {
        *x += d;
    }
    res.x = x;
    res.residual /= k;
    res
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

    /// Square grid of `n` x `n` unknowns; the first row is tied to ground, the last one gets 1 A.
    fn grid(n: usize) -> (Csr, Vec<f64>) {
        let mut edges = Vec::new();
        for i in 0..n * n {
            // Conductances from 1 to 4 S.
            let g = 1.0 + (i % 7) as f64 / 2.0;
            if i % n + 1 < n {
                edges.push((i, i + 1, g));
            }
            if i + n < n * n {
                edges.push((i, i + n, g));
            }
        }
        let ground = (0..n * n).map(|i| f64::from(u8::from(i < n))).collect();
        let b = (0..n * n)
            .map(|i| f64::from(u8::from(i >= n * (n - 1))))
            .collect();
        (Csr::from_edges(n * n, &edges, ground), b)
    }

    #[test]
    fn cg_from_finds_the_same_solution_in_fewer_steps() {
        let (a, b) = grid(60);
        let limits = (1e-12, 1e-10);
        let plain = cg(&a, &b, limits.0, limits.1, 10_000);
        let cold = cg_from(&a, &b, vec![0.0; a.n], limits, 10_000, &|| false);
        assert!(plain.converged && cold.converged && cold.residual <= limits.0);
        let steps = (plain.iterations, cold.iterations);
        assert!(4 * steps.1 < steps.0, "{steps:?}");
        for (p, c) in plain.x.iter().zip(&cold.x) {
            assert!((p / c - 1.0).abs() < 1e-9, "{p} {c}");
        }
        // A good start needs fewer still; its own error does not stay.
        let near: Vec<f64> = plain.x.iter().map(|v| v * (1.0 + 1e-6)).collect();
        let warm = cg_from(&a, &b, near, limits, 10_000, &|| false);
        assert!(warm.converged && warm.iterations < steps.1);
        assert!((warm.x[70] / plain.x[70] - 1.0).abs() < 1e-9);
        // Too few steps are not hidden.
        let short = cg_from(&a, &b, vec![0.0; a.n], limits, 3, &|| false);
        assert!(!short.converged && short.residual > 1e-3);
        // Nothing drives the network; the start is the solution.
        let none = cg_from(&a, &vec![0.0; a.n], vec![1.0; a.n], limits, 9, &|| false);
        assert!(none.converged && none.x.iter().all(|x| *x == 0.0));
        let done = cg_from(&a, &b, plain.x.clone(), limits, 9, &|| false);
        assert!(done.converged && done.iterations == 0);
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
