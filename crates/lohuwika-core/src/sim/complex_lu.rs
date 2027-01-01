// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Sparse LU of a complex matrix for the small-signal analysis (LoHuWiKa#065).
//!
//! The method of [`sparse_lu`](super::sparse_lu): minimum-degree column order, left-looking LU
//! with threshold partial pivoting, the pivot order kept for new values of the same pattern. The
//! pattern is a list of entries, never an `n x n` mask. Sizes are compared by `|re| + |im|`.

use lohuwika_math::complex::Complex;

use super::sparse_lu::{eliminate, singular, PIVOT_TOL, REFACTOR_TOL};
use crate::error::{invalid, Result};

const NONE: usize = usize::MAX;

/// LU factors of a sparse complex matrix.
///
/// ```
/// use lohuwika_core::sim::complex_lu::ComplexLu;
/// use lohuwika_math::complex::Complex;
/// // [0 2j; 1 3] x = [2j; 4]  ->  x = [1; 1]
/// let mut lu = ComplexLu::new(2, &[(0, 1), (1, 0), (1, 1)]).unwrap();
/// lu.factor(&[Complex::new(0.0, 2.0), Complex::ONE, Complex::new(3.0, 0.0)]).unwrap();
/// let mut x = [Complex::new(0.0, 2.0), Complex::new(4.0, 0.0)];
/// lu.solve(&mut x);
/// assert_eq!(x, [Complex::ONE; 2]);
/// ```
#[derive(Debug, Clone, Default)]
pub struct ComplexLu {
    n: usize,
    /// Pattern by column: rows, and the index of each entry in the values.
    a_ptr: Vec<usize>,
    a_row: Vec<usize>,
    a_src: Vec<usize>,
    /// Step `k` eliminates column `q[k]` with the pivot in row `perm[k]`; `pinv` is the inverse
    /// of `perm` (`NONE` while not pivoted).
    q: Vec<usize>,
    perm: Vec<usize>,
    pinv: Vec<usize>,
    /// `L` without its unit diagonal by step: original rows, then step rows for the solve.
    l_ptr: Vec<usize>,
    l_row: Vec<usize>,
    l_step: Vec<usize>,
    l_val: Vec<Complex>,
    /// `U` without its diagonal by step, rows in topological order.
    u_ptr: Vec<usize>,
    u_row: Vec<usize>,
    u_step: Vec<usize>,
    u_val: Vec<Complex>,
    u_diag: Vec<Complex>,
    /// Pivot order and structure are known; the factors are valid.
    analyzed: bool,
    ready: bool,
    /// Work vector by original row, zero between calls.
    x: Vec<Complex>,
    /// Largest term summed up in each value of `x`.
    term: Vec<f64>,
    mark: Vec<usize>,
    stack: Vec<(usize, usize)>,
    reach: Vec<usize>,
    z: Vec<Complex>,
}

impl ComplexLu {
    /// Matrix of the size `n` with values only at `entries` (row, column), each once.
    ///
    /// # Errors
    /// `invalid MNA matrix dimensions` for `n == 0` or an entry outside.
    pub fn new(n: usize, entries: &[(usize, usize)]) -> Result<Self> {
        if n == 0 || entries.iter().any(|&(r, c)| r >= n || c >= n) {
            return invalid("invalid MNA matrix dimensions");
        }
        let mut order: Vec<usize> = (0..entries.len()).collect();
        order.sort_unstable_by_key(|&k| (entries[k].1, entries[k].0));
        let mut a_ptr = vec![0; n + 1];
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
        for &(r, c) in entries {
            a_ptr[c + 1] += 1;
            if r != c {
                adj[r].push(c);
                adj[c].push(r);
            }
        }
        for k in 0..n {
            a_ptr[k + 1] += a_ptr[k];
        }
        for list in &mut adj {
            list.sort_unstable();
            list.dedup();
        }
        Ok(Self {
            n,
            a_ptr,
            a_row: order.iter().map(|&k| entries[k].0).collect(),
            a_src: order,
            q: eliminate(adj),
            x: vec![Complex::ZERO; n],
            term: vec![0.0; n],
            z: vec![Complex::ZERO; n],
            ..Self::default()
        })
    }

    /// Factor the matrix with `values` in the order of the entries. Returns the smallest pivot
    /// relative to the largest term of the sum it comes from: near 1e-16 the terms cancel, and
    /// what is left is their rounding.
    ///
    /// # Errors
    /// `MNA singular or ill-conditioned matrix` when a column has no pivot other than 0, or for
    /// values that are not finite. `invalid MNA matrix dimensions`: wrong number of values.
    pub fn factor(&mut self, values: &[Complex]) -> Result<f64> {
        if values.len() != self.a_src.len() {
            return invalid("invalid MNA matrix dimensions");
        }
        self.ready = false;
        let known = self.analyzed.then(|| self.refactor(values)).flatten();
        let least = match known {
            Some(least) => least,
            None => {
                self.x.fill(Complex::ZERO);
                self.term.fill(0.0);
                self.analyze(values)?
            }
        };
        self.ready = true;
        Ok(least)
    }

    /// Put column `j` into the work vector.
    fn load(&mut self, j: usize, values: &[Complex]) {
        for p in self.a_ptr[j]..self.a_ptr[j + 1] {
            let v = values[self.a_src[p]];
            self.x[self.a_row[p]] = v;
            self.term[self.a_row[p]] = v.size();
        }
    }

    /// Subtract column `s` of `L` times `xr` from the work vector.
    #[inline]
    fn eliminate_with(&mut self, s: usize, xr: Complex) {
        for p in self.l_ptr[s]..self.l_ptr[s + 1] {
            let (row, part) = (self.l_row[p], self.l_val[p] * xr);
            self.x[row] -= part;
            self.term[row] = self.term[row].max(part.size());
        }
    }

    /// Factors with a search for the pivots.
    fn analyze(&mut self, values: &[Complex]) -> Result<f64> {
        let n = self.n;
        self.analyzed = false;
        for list in [&mut self.mark, &mut self.perm, &mut self.pinv] {
            list.clear();
            list.resize(n, NONE);
        }
        for list in [&mut self.l_ptr, &mut self.u_ptr] {
            list.clear();
            list.push(0);
        }
        self.l_row.clear();
        self.u_row.clear();
        self.l_val.clear();
        self.u_val.clear();
        self.u_diag.clear();
        let mut least = f64::INFINITY;
        for k in 0..n {
            let j = self.q[k];
            self.column_reach(j, k);
            self.load(j, values);
            // The reach is in reverse topological order: last entry first.
            for at in (0..self.reach.len()).rev() {
                let r = self.reach[at];
                let s = self.pinv[r];
                if s != NONE {
                    self.eliminate_with(s, self.x[r]);
                }
            }
            let (mut best, mut largest) = (NONE, 0.0_f64);
            for &r in self.reach.iter().rev().filter(|&&r| self.pinv[r] == NONE) {
                let size = self.x[r].size();
                if !size.is_finite() {
                    return singular();
                }
                if size > largest {
                    (best, largest) = (r, size);
                }
            }
            if best == NONE {
                return singular();
            }
            // Keep the diagonal while it is large enough: less fill.
            if self.pinv[j] == NONE && self.mark[j] == k && self.x[j].size() >= PIVOT_TOL * largest
            {
                best = j;
            }
            let pivot = self.x[best];
            least = least.min(pivot.size() / self.term[best]);
            self.pinv[best] = k;
            self.perm[k] = best;
            self.u_diag.push(pivot);
            for &r in self.reach.iter().rev() {
                if r == best {
                    // stored in `u_diag`
                } else if self.pinv[r] == NONE {
                    self.l_row.push(r);
                    self.l_val.push(self.x[r] / pivot);
                } else {
                    self.u_row.push(r);
                    self.u_val.push(self.x[r]);
                }
                self.x[r] = Complex::ZERO;
                self.term[r] = 0.0;
            }
            self.l_ptr.push(self.l_row.len());
            self.u_ptr.push(self.u_row.len());
        }
        self.l_step = self.l_row.iter().map(|&r| self.pinv[r]).collect();
        self.u_step = self.u_row.iter().map(|&r| self.pinv[r]).collect();
        self.analyzed = true;
        Ok(least)
    }

    /// Rows that column `j` reaches through the columns of `L`, marked with `k`, in reverse
    /// topological order.
    fn column_reach(&mut self, j: usize, k: usize) {
        self.reach.clear();
        for p in self.a_ptr[j]..self.a_ptr[j + 1] {
            let start = self.a_row[p];
            if self.mark[start] == k {
                continue;
            }
            self.mark[start] = k;
            self.stack.push((start, 0));
            while let Some(&mut (r, ref mut next)) = self.stack.last_mut() {
                let s = self.pinv[r];
                let below = if s == NONE {
                    &[][..]
                } else {
                    &self.l_row[self.l_ptr[s]..self.l_ptr[s + 1]]
                };
                let child = below[*next..].iter().position(|&c| self.mark[c] != k);
                if let Some(ahead) = child {
                    let c = below[*next + ahead];
                    *next += ahead + 1;
                    self.mark[c] = k;
                    self.stack.push((c, 0));
                } else {
                    self.stack.pop();
                    self.reach.push(r);
                }
            }
        }
    }

    /// Factors with the known pivots; `None`: one of them is too small now.
    fn refactor(&mut self, values: &[Complex]) -> Option<f64> {
        let mut least = f64::INFINITY;
        for k in 0..self.n {
            self.load(self.q[k], values);
            for p in self.u_ptr[k]..self.u_ptr[k + 1] {
                let r = self.u_row[p];
                let xr = std::mem::take(&mut self.x[r]);
                self.u_val[p] = xr;
                self.term[r] = 0.0;
                self.eliminate_with(self.pinv[r], xr);
            }
            let pivot = std::mem::take(&mut self.x[self.perm[k]]);
            let term = std::mem::take(&mut self.term[self.perm[k]]);
            // A sum: NaN and infinity stay visible.
            let mut below = 0.0;
            for p in self.l_ptr[k]..self.l_ptr[k + 1] {
                let v = std::mem::take(&mut self.x[self.l_row[p]]);
                self.term[self.l_row[p]] = 0.0;
                below += v.size();
                self.l_val[p] = v / pivot;
            }
            let size = pivot.size();
            if !(size > 0.0 && size >= REFACTOR_TOL * below && (size + below).is_finite()) {
                return None;
            }
            least = least.min(size / term);
            self.u_diag[k] = pivot;
        }
        Some(least)
    }

    /// Derivative of `ln det A` when the derivatives of the values are `slopes`, in the order of
    /// the entries: the elimination of [`factor`](Self::factor), differentiated. NaN without
    /// valid factors or for a wrong number of slopes.
    ///
    /// ```
    /// use lohuwika_core::sim::complex_lu::ComplexLu;
    /// use lohuwika_math::complex::Complex;
    /// // det [s 1; 1 s] = s^2 - 1, at s = 2: 2 s / (s^2 - 1)
    /// let mut lu = ComplexLu::new(2, &[(0, 0), (0, 1), (1, 0), (1, 1)]).unwrap();
    /// let s = Complex::from(2.0);
    /// lu.factor(&[s, Complex::ONE, Complex::ONE, s]).unwrap();
    /// let slope = lu.log_derivative(&[1.0, 0.0, 0.0, 1.0]);
    /// assert!((slope - Complex::from(4.0 / 3.0)).abs() < 1e-15);
    /// ```
    pub fn log_derivative(&mut self, slopes: &[f64]) -> Complex {
        if !self.ready || slopes.len() != self.a_src.len() {
            return Complex::new(f64::NAN, f64::NAN);
        }
        let mut l_slope = vec![Complex::ZERO; self.l_val.len()];
        let mut sum = Complex::ZERO;
        for k in 0..self.n {
            let j = self.q[k];
            for p in self.a_ptr[j]..self.a_ptr[j + 1] {
                self.x[self.a_row[p]] = Complex::from(slopes[self.a_src[p]]);
            }
            for p in self.u_ptr[k]..self.u_ptr[k + 1] {
                let r = self.u_row[p];
                let (value, slope) = (self.u_val[p], std::mem::take(&mut self.x[r]));
                let s = self.pinv[r];
                for m in self.l_ptr[s]..self.l_ptr[s + 1] {
                    self.x[self.l_row[m]] -= l_slope[m] * value + self.l_val[m] * slope;
                }
            }
            let pivot = self.u_diag[k];
            let slope = std::mem::take(&mut self.x[self.perm[k]]);
            for (own, m) in l_slope[self.l_ptr[k]..self.l_ptr[k + 1]]
                .iter_mut()
                .zip(self.l_ptr[k]..)
            {
                let v = std::mem::take(&mut self.x[self.l_row[m]]);
                *own = (v - self.l_val[m] * slope) / pivot;
            }
            sum += slope / pivot;
        }
        sum
    }

    /// Solve `A x = b` in place. Without valid factors `b` stays as it is.
    pub fn solve(&mut self, b: &mut [Complex]) {
        if !self.ready || b.len() != self.n {
            return;
        }
        let z = &mut self.z;
        for (z, &row) in z.iter_mut().zip(&self.perm) {
            *z = b[row];
        }
        for k in 0..self.n {
            let zk = z[k];
            for p in self.l_ptr[k]..self.l_ptr[k + 1] {
                z[self.l_step[p]] -= self.l_val[p] * zk;
            }
        }
        for k in (0..self.n).rev() {
            let zk = z[k] / self.u_diag[k];
            z[k] = zk;
            for p in self.u_ptr[k]..self.u_ptr[k + 1] {
                z[self.u_step[p]] -= self.u_val[p] * zk;
            }
        }
        for (&z, &column) in z.iter().zip(&self.q) {
            b[column] = z;
        }
    }

    /// Solve `A^T x = b` (transposed, not conjugated) in place with the factors of `A`. Without
    /// valid factors `b` stays as it is.
    ///
    /// ```
    /// use lohuwika_core::sim::complex_lu::ComplexLu;
    /// use lohuwika_math::complex::Complex;
    /// // A = [0 2j; 1 3], A^T x = [1; 3 + 2j]  ->  x = [1; 1]
    /// let mut lu = ComplexLu::new(2, &[(0, 1), (1, 0), (1, 1)]).unwrap();
    /// lu.factor(&[Complex::new(0.0, 2.0), Complex::ONE, Complex::new(3.0, 0.0)]).unwrap();
    /// let mut x = [Complex::ONE, Complex::new(3.0, 2.0)];
    /// lu.solve_transposed(&mut x);
    /// assert_eq!(x, [Complex::ONE; 2]);
    /// ```
    pub fn solve_transposed(&mut self, b: &mut [Complex]) {
        if !self.ready || b.len() != self.n {
            return;
        }
        let z = &mut self.z;
        for (z, &column) in z.iter_mut().zip(&self.q) {
            *z = b[column];
        }
        for k in 0..self.n {
            let mut sum = z[k];
            for p in self.u_ptr[k]..self.u_ptr[k + 1] {
                sum -= self.u_val[p] * z[self.u_step[p]];
            }
            z[k] = sum / self.u_diag[k];
        }
        for k in (0..self.n).rev() {
            let mut sum = z[k];
            for p in self.l_ptr[k]..self.l_ptr[k + 1] {
                sum -= self.l_val[p] * z[self.l_step[p]];
            }
            z[k] = sum;
        }
        for (&z, &row) in z.iter().zip(&self.perm) {
            b[row] = z;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_math::random::Random;

    /// Largest error of `A x = b`, relative to the sizes in its row.
    fn residual(
        n: usize,
        at: &[(usize, usize)],
        a: &[Complex],
        x: &[Complex],
        b: &[Complex],
    ) -> f64 {
        let mut sum: Vec<Complex> = b.iter().map(|&b| -b).collect();
        let mut size: Vec<f64> = b.iter().map(|b| b.size()).collect();
        for (&(r, c), &v) in at.iter().zip(a) {
            sum[r] += v * x[c];
            size[r] += v.size() * x[c].size();
        }
        (0..n).map(|k| sum[k].size() / size[k]).fold(0.0, f64::max)
    }

    #[test]
    fn random_matrices_and_new_values() {
        let mut random = Random::new(65);
        for n in [1_usize, 2, 7, 60] {
            let mut at: Vec<(usize, usize)> = Vec::new();
            for r in 0..n {
                // No diagonal: the pivots need row exchanges.
                at.push((r, (r + 1) % n));
                for _ in 0..3 {
                    let c = (random.uniform() * n as f64) as usize;
                    if !at.contains(&(r, c)) {
                        at.push((r, c));
                    }
                }
            }
            let mut lu = ComplexLu::new(n, &at).expect("pattern");
            for _ in 0..3 {
                let mut value = || Complex::new(random.uniform() - 0.5, random.uniform() - 0.5);
                let a: Vec<Complex> = at.iter().map(|_| value()).collect();
                let b: Vec<Complex> = (0..n).map(|_| value()).collect();
                let least = lu.factor(&a).expect("regular");
                assert!(least > 0.0);
                let mut x = b.clone();
                lu.solve(&mut x);
                assert!(residual(n, &at, &a, &x, &b) < 1e-12, "{n}");
                let turned: Vec<(usize, usize)> = at.iter().map(|&(r, c)| (c, r)).collect();
                let mut y = b.clone();
                lu.solve_transposed(&mut y);
                assert!(residual(n, &turned, &a, &y, &b) < 1e-12, "{n}");
                if n > 2 {
                    // The solution of the matrix itself is another one.
                    assert!(residual(n, &turned, &a, &x, &b) > 1e-3, "{n}");
                }
            }
        }
    }

    #[test]
    fn singular_and_bad_matrices() {
        let at = [(0, 0), (0, 1), (1, 0), (1, 1)];
        let mut lu = ComplexLu::new(2, &at).expect("pattern");
        let one = Complex::ONE;
        let text = "MNA singular or ill-conditioned matrix";
        assert_eq!(lu.factor(&[one; 4]).expect_err("rank 1").message(), text);
        let mut b = [one; 2];
        lu.solve(&mut b);
        lu.solve_transposed(&mut b);
        assert_eq!(b, [one; 2], "no factors, no change");
        // Regular values after it, then a pivot that needs a new order, then no number.
        let j = Complex::new(0.0, 1.0);
        lu.factor(&[one, j, j, one]).expect("regular");
        lu.factor(&[Complex::ZERO, j, j, one]).expect("exchange");
        lu.solve(&mut b);
        assert_eq!(b, [Complex::new(1.0, -1.0), -j]);
        let bad = Complex::new(f64::NAN, 0.0);
        assert_eq!(
            lu.factor(&[bad, j, j, one]).expect_err("NaN").message(),
            text
        );
        // Terms that cancel: the result says so.
        let near = Complex::new(1.0 + 1e-14, 0.0);
        assert!(lu.factor(&[one, one, one, near]).expect("regular") < 1e-13);
        let sizes = "invalid MNA matrix dimensions";
        assert_eq!(lu.factor(&[one]).expect_err("length").message(), sizes);
        for (n, at) in [(0, vec![]), (1, vec![(0, 1)])] {
            let e = ComplexLu::new(n, &at).expect_err("size");
            assert_eq!(e.message(), sizes);
        }
    }

    #[test]
    fn the_log_derivative_needs_factors_and_one_slope_per_entry() {
        let mut lu = ComplexLu::new(1, &[(0, 0)]).expect("pattern");
        let nan = |z: Complex| z.re.is_nan() && z.im.is_nan();
        assert!(nan(lu.log_derivative(&[1.0])), "no factors");
        lu.factor(&[Complex::new(4.0, 0.0)]).expect("factor");
        assert!(nan(lu.log_derivative(&[1.0, 1.0])), "two slopes");
        // d ln a / ds = a' / a = 1 / 4.
        assert_eq!(lu.log_derivative(&[1.0]), Complex::from(0.25));
    }

    #[test]
    fn a_right_side_of_another_length_is_left_unchanged() {
        let mut lu = ComplexLu::new(1, &[(0, 0)]).expect("pattern");
        lu.factor(&[Complex::new(2.0, 0.0)]).expect("factor");
        let mut b = [Complex::ONE; 2];
        lu.solve(&mut b);
        lu.solve_transposed(&mut b);
        assert_eq!(b, [Complex::ONE; 2]);
    }
}
