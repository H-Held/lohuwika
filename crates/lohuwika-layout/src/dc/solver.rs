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

/// Largest work and memory of [`Factor`]; above it [`solve`] iterates.
const MAX_WORK: f64 = 4e9;
const MAX_ENTRIES: usize = 40_000_000;
/// Corrections of a direct solution.
const CORRECTIONS: usize = 4;
/// Residual of a direct solution that round-off explains: the voltages are as exact as they get.
const DIRECT_FLOOR: f64 = 1e-8;

/// Cholesky factor with the rows from their first entry on (LoHuWiKa#178). A long thin conductor
/// needs as many iterations of [`cg`] as it has cells along it, but its matrix has a narrow band.
struct Factor {
    /// Place of every unknown in the factor.
    place: Vec<usize>,
    /// First column of every row, and where the row starts in `values`.
    first: Vec<usize>,
    start: Vec<usize>,
    values: Vec<f64>,
}

impl Factor {
    /// `None`: the band is too wide, or the matrix is not positive definite.
    fn new(a: &Csr) -> Option<Self> {
        let order = order(a);
        let mut place = vec![0; a.n];
        for (k, n) in order.iter().enumerate() {
            place[*n] = k;
        }
        let near = |n: usize| a.start[n]..a.start[n + 1];
        let first: Vec<usize> = order
            .iter()
            .enumerate()
            .map(|(k, n)| near(*n).map(|e| place[a.col[e]]).fold(k, usize::min))
            .collect();
        let width = |k: usize| k - first[k] + 1;
        let work: f64 = (0..a.n)
            .map(|k| (width(k) as f64) * (width(k) as f64))
            .sum();
        let entries: usize = (0..a.n).map(width).sum();
        if work > MAX_WORK || entries > MAX_ENTRIES {
            return None;
        }
        let mut start = Vec::with_capacity(a.n + 1);
        start.push(0);
        for k in 0..a.n {
            start.push(start[k] + width(k));
        }
        let mut values = vec![0.0; entries];
        let diag = a.diag();
        for (k, n) in order.iter().enumerate() {
            for e in near(*n) {
                let c = place[a.col[e]];
                if c < k {
                    values[start[k] + c - first[k]] = -a.g[e];
                }
            }
            values[start[k + 1] - 1] = diag[*n];
        }
        for k in 0..a.n {
            let (done, rest) = values.split_at_mut(start[k]);
            let row = &mut rest[..start[k + 1] - start[k]];
            let from = first[k];
            for c in from..k {
                let both = from.max(first[c]);
                let other = &done[start[c]..start[c + 1]];
                let known = lanes(
                    &row[both - from..c - from],
                    &other[both - first[c]..c - first[c]],
                );
                row[c - from] = (row[c - from] - known) / other[c - first[c]];
            }
            let known = lanes(&row[..k - from], &row[..k - from]);
            let left = row[k - from] - known;
            if left.is_nan() || left <= 0.0 {
                return None;
            }
            row[k - from] = left.sqrt();
        }
        Some(Self {
            place,
            first,
            start,
            values,
        })
    }

    fn solve(&self, b: &[f64]) -> Vec<f64> {
        let n = b.len();
        let mut x = vec![0.0; n];
        for (v, k) in b.iter().zip(&self.place) {
            x[*k] = *v;
        }
        let row = |k: usize| &self.values[self.start[k]..self.start[k + 1]];
        for k in 0..n {
            let (r, from) = (row(k), self.first[k]);
            x[k] = (x[k] - lanes(&r[..k - from], &x[from..k])) / r[k - from];
        }
        for k in (0..n).rev() {
            let (r, from) = (row(k), self.first[k]);
            x[k] /= r[k - from];
            let v = x[k];
            for (y, l) in x[from..k].iter_mut().zip(r) {
                *y -= l * v;
            }
        }
        self.place.iter().map(|k| x[*k]).collect()
    }
}

/// Unknowns in an order with a narrow band (Cuthill and McKee): neighbours next to each other,
/// from an end of the copper on.
fn order(a: &Csr) -> Vec<usize> {
    let degree = |n: usize| a.start[n + 1] - a.start[n];
    // 0: not reached; else the number of the pass.
    let mut seen = vec![0_usize; a.n];
    let mut pass = 0;
    let mut out: Vec<usize> = Vec::with_capacity(a.n);
    for n in 0..a.n {
        if seen[n] != 0 {
            continue;
        }
        let mut from = n;
        let begin = out.len();
        // The last one reached is far away: start there.
        for _ in 0..3 {
            out.truncate(begin);
            pass += 1;
            out.push(from);
            seen[from] = pass;
            let mut at = begin;
            while at < out.len() {
                let k = out[at];
                at += 1;
                let mut next: Vec<usize> = a.col[a.start[k]..a.start[k + 1]]
                    .iter()
                    .copied()
                    .filter(|c| seen[*c] != pass)
                    .collect();
                next.sort_by_key(|c| (degree(*c), *c));
                for c in next {
                    seen[c] = pass;
                    out.push(c);
                }
            }
            from = out[out.len() - 1];
        }
    }
    out
}

/// Scalar product with four sums that the compiler can add at once.
fn lanes(a: &[f64], b: &[f64]) -> f64 {
    let mut sums = [0.0; 4];
    let (ca, cb) = (a.chunks_exact(4), b.chunks_exact(4));
    let mut rest = 0.0;
    for (x, y) in ca.remainder().iter().zip(cb.remainder()) {
        rest += x * y;
    }
    for (x, y) in ca.zip(cb) {
        for k in 0..4 {
            sums[k] += x[k] * y[k];
        }
    }
    sums[0] + sums[1] + sums[2] + sums[3] + rest
}

/// As [`cg`], but direct when the matrix has a narrow band (LoHuWiKa#178).
pub fn solve(a: &Csr, b: &[f64], tol: f64, floor: f64, max_iter: usize) -> CgResult {
    let norm = dot(b, b).sqrt();
    let factor = if norm > 0.0 { Factor::new(a) } else { None };
    if let Some(f) = factor {
        let mut x = vec![0.0; a.n];
        let mut r = b.to_vec();
        let mut last = f64::INFINITY;
        for k in 1..=CORRECTIONS {
            for (x, d) in x.iter_mut().zip(f.solve(&r)) {
                *x += d;
            }
            a.mul(&x, &mut r);
            for (r, b) in r.iter_mut().zip(b) {
                *r = b - *r;
            }
            let residual = dot(&r, &r).sqrt() / norm;
            // Round-off: another correction changes nothing.
            let done = k == CORRECTIONS || residual > last / 2.0;
            if residual <= tol || (done && residual <= floor.max(DIRECT_FLOOR)) {
                return CgResult {
                    x,
                    iterations: k,
                    residual,
                    converged: true,
                };
            }
            last = residual;
        }
    }
    cg(a, b, tol, floor, max_iter)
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
        if it >= max_iter {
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

    /// A strip `long` x 3 with a sink at one end: both ways give the same voltages.
    #[test]
    fn direct_and_iterated_solutions_agree() {
        let (long, wide) = (200, 3);
        let mut edges = Vec::new();
        for x in 0..long {
            for y in 0..wide {
                let n = x * wide + y;
                if x + 1 < long {
                    edges.push((n, n + wide, 1.0 + 0.1 * y as f64));
                }
                if y + 1 < wide {
                    edges.push((n, n + 1, 2.0));
                }
            }
        }
        let n = long * wide;
        let mut ground = vec![0.0; n + 2];
        ground[0] = 3.0;
        // Two unknowns apart from the strip.
        edges.push((n, n + 1, 1.0));
        ground[n] = 1.0;
        let a = Csr::from_edges(n + 2, &edges, ground);
        let mut b = vec![0.0; n + 2];
        b[n - 1] = 1.0;
        b[n + 1] = 0.5;
        let direct = solve(&a, &b, 1e-12, 1e-10, 10_000);
        let iterated = cg(&a, &b, 1e-12, 1e-10, 10_000);
        assert!(direct.converged && direct.iterations <= CORRECTIONS);
        assert!(iterated.iterations > long / 2);
        for (x, y) in direct.x.iter().zip(&iterated.x) {
            assert!((x - y).abs() < 1e-8, "{x} {y}");
        }
        assert!((direct.x[n + 1] - 1.0).abs() < 1e-12);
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
