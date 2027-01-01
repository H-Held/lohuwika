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
        // The entries of every row in input order; `end`: where the next one goes.
        let mut first = vec![0usize; n + 1];
        for &(i, j, _) in edges {
            first[i + 1] += 1;
            first[j + 1] += 1;
        }
        for r in 0..n {
            first[r + 1] += first[r];
        }
        let mut end = first.clone();
        let mut entries = vec![(0usize, 0.0f64); edges.len() * 2];
        for &(i, j, g) in edges {
            for (r, c) in [(i, j), (j, i)] {
                entries[end[r]] = (c, g);
                end[r] += 1;
            }
        }
        let mut start = Vec::with_capacity(n + 1);
        start.push(0);
        let mut col = Vec::with_capacity(entries.len());
        let mut val: Vec<f64> = Vec::with_capacity(entries.len());
        for r in 0..n {
            let row = &mut entries[first[r]..first[r + 1]];
            // Stable sort keeps the order of equal positions.
            row.sort_by_key(|&(c, _)| c);
            let mut last = None;
            for &(c, v) in row.iter() {
                if last == Some(c) {
                    *val.last_mut().expect("entry") += v;
                } else {
                    col.push(c);
                    val.push(v);
                    last = Some(c);
                }
            }
            start.push(col.len());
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
            let (row, here) = (self.start[r]..self.start[r + 1], x[r]);
            let mut s = self.ground[r] * here;
            for (g, c) in self.g[row.clone()].iter().zip(&self.col[row]) {
                s += g * (here - x[*c]);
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
    /// Where the earlier unknowns end and the later ones start in every row.
    middle: Vec<(usize, usize)>,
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
        let middle = (0..a.n).map(|r| {
            let row = &a.col[a.start[r]..a.start[r + 1]];
            let at = |n: usize| a.start[r] + n;
            let earlier = row.partition_point(|c| *c < r);
            (at(earlier), at(row.partition_point(|c| *c <= r)))
        });
        let middle = middle.collect();
        Cholesky { a, inv, middle }
    }

    /// `z = M⁻¹ r`.
    fn apply(&self, r: &[f64], z: &mut [f64]) {
        let (a, n) = (self.a, r.len());
        for i in 0..n {
            let mut s = r[i];
            let row = a.start[i]..self.middle[i].0;
            for (g, c) in a.g[row.clone()].iter().zip(&a.col[row]) {
                s += g * z[*c];
            }
            z[i] = s * self.inv[i];
        }
        for i in (0..n).rev() {
            let mut s = 0.0;
            let row = self.middle[i].1..a.start[i + 1];
            for (g, c) in a.g[row.clone()].iter().zip(&a.col[row]).rev() {
                s += g * z[*c];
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

    /// The definition of the rows, products and preconditioner, with the sums in this order: the
    /// solver gives the same bits, also with parallel edges, groups of many cells and loops.
    #[test]
    fn sums_are_those_of_the_definition() {
        let n = 40;
        let mut random = lohuwika_math::random::Random::new(178);
        let mut next = |k: usize| (random.uniform() * k as f64) as usize % k;
        let mut edges = Vec::new();
        for _ in 0..200 {
            // Node 3 as a pad: many neighbours.
            let i = if next(4) == 0 { 3 } else { next(n) };
            edges.push((i, next(n), 0.1 + next(1000) as f64 / 7.0));
        }
        let ground: Vec<f64> = (0..n).map(|k| k as f64 / 3.0).collect();
        let a = Csr::from_edges(n, &edges, ground.clone());
        let mut sorted: Vec<(usize, usize, f64)> = edges
            .iter()
            .flat_map(|&(i, j, g)| [(i, j, g), (j, i, g)])
            .collect();
        sorted.sort_by_key(|&(r, c, _)| (r, c));
        let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for (r, c, g) in sorted {
            match rows[r].last_mut() {
                Some(e) if e.0 == c => e.1 += g,
                _ => rows[r].push((c, g)),
            }
        }
        assert!(rows
            .iter()
            .enumerate()
            .any(|(r, l)| l.iter().any(|e| e.0 == r)));
        let of = |r: usize| (a.start[r]..a.start[r + 1]).map(|k| (a.col[k], a.g[k]));
        for (r, row) in rows.iter().enumerate() {
            assert_eq!(&of(r).collect::<Vec<_>>(), row, "row {r}");
        }
        let x: Vec<f64> = (0..n).map(|_| next(1000) as f64 / 11.0).collect();
        let m = Cholesky::new(&a);
        let (mut product, mut z) = (vec![0.0; n], vec![0.0; n]);
        a.mul(&x, &mut product);
        m.apply(&x, &mut z);
        let mut want = vec![0.0; n];
        for r in 0..n {
            let terms = rows[r].iter().map(|(c, g)| g * (x[r] - x[*c]));
            assert_eq!(product[r], terms.fold(ground[r] * x[r], |s, t| s + t));
            let earlier = rows[r].iter().filter(|e| e.0 < r);
            want[r] = earlier.fold(x[r], |s, (c, g)| s + g * want[*c]) * m.inv[r];
        }
        for r in (0..n).rev() {
            let later = rows[r].iter().rev().filter(|e| e.0 > r);
            want[r] += later.fold(0.0, |s, (c, g)| s + g * want[*c]) * m.inv[r];
        }
        assert_eq!(z, want);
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

    #[test]
    fn a_matrix_that_is_not_positive_definite_has_no_factor() {
        let pair = |ground: [f64; 2]| Csr::from_edges(2, &[(0, 1, 1.0)], ground.to_vec());
        // Without ground the second pivot is 1 - 1 = 0; below 0 and NaN also fail.
        for ground in [[0.0, 0.0], [-0.5, 0.0], [f64::NAN, 0.0]] {
            assert!(Factor::new(&pair(ground)).is_none(), "{ground:?}");
        }
        // 1 A into node 1, 1 S to node 0 and from there 1 S to ground: 1 V and 2 V.
        let factor = Factor::new(&pair([1.0, 0.0])).expect("positive definite");
        // The factor has square roots of 2: a few units of rounding.
        for (x, want) in factor.solve(&[0.0, 1.0]).iter().zip([1.0, 2.0]) {
            assert!((x - want).abs() < 1e-14, "{x} {want}");
        }
    }

    #[test]
    fn a_matrix_with_too_much_work_has_no_factor() {
        // A star: in the order of the factor all rows but two are as long as their number, so
        // the work is about n^3 / 3: 4.0004e9 for 2290 unknowns, above the limit of 4e9.
        let star = |n: usize| {
            let edges: Vec<(usize, usize, f64)> = (1..n).map(|k| (0, k, 1.0)).collect();
            let mut ground = vec![0.0; n];
            ground[0] = 1.0;
            Csr::from_edges(n, &edges, ground)
        };
        assert!(Factor::new(&star(200)).is_some());
        assert!(Factor::new(&star(2290)).is_none());
    }
}
