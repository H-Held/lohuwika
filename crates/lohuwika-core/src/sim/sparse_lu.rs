// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Sparse LU for MNA matrices: own code, no external library.
//!
//! - Analysis, once per sparsity pattern: minimum-degree column order on the pattern of
//!   `A + A^T`.
//! - [`SparseLu::analyze`]: left-looking LU (Gilbert-Peierls) in that column order with
//!   threshold partial pivoting. A diagonal pivot is kept while it is at least
//!   [`PIVOT_TOL`] times the largest candidate of its column. Fixes the pivot order and the
//!   structure of `L` and `U`. Explicit zeros stay in the structure, so the structure depends
//!   only on the pattern and the pivot order.
//! - [`SparseLu::refactor`]: new values, same pattern: same pivot order and structure, no
//!   graph search. Fails ("bad pivot") when a pivot falls below [`REFACTOR_TOL`] times the
//!   largest candidate of its column, or is zero or not finite. The caller then analyzes
//!   again, and uses dense LU when that fails too.

use crate::error::{invalid, Error, Result};

/// A diagonal pivot is kept while `|a_jj| >= PIVOT_TOL * max |a_ij|` over the candidates of
/// column `j`. 0.1 keeps the element growth small (residual limit 1e-12 of LoHuWiKa#006 R3)
/// and keeps most MNA diagonals, which keeps the fill of the minimum-degree order.
pub const PIVOT_TOL: f64 = 0.1;

/// A reused pivot is bad when `|pivot| < REFACTOR_TOL * max |candidate|` of its column.
pub const REFACTOR_TOL: f64 = 0.01;

const NONE: usize = usize::MAX;

/// Sparse LU factors with a fixed column order.
///
/// ```
/// use lohuwika_core::sim::sparse_lu::SparseLu;
/// // [0 2; 1 3] x = [2; 4]  ->  x = [1; 1]   (zero diagonal: row exchange)
/// let a = [0.0, 2.0, 1.0, 3.0];
/// let mut lu = SparseLu::new(2, &[true; 4]).unwrap();
/// lu.analyze(&a).unwrap();
/// let mut x = vec![2.0, 4.0];
/// lu.solve(&mut x);
/// assert!((x[0] - 1.0).abs() < 1e-15 && (x[1] - 1.0).abs() < 1e-15);
/// ```
#[derive(Debug, Clone, Default)]
pub struct SparseLu {
    n: usize,
    /// Pattern of `A` by column (CSC): rows and the dense row-major index of each entry.
    a_colptr: Vec<usize>,
    a_row: Vec<usize>,
    a_src: Vec<usize>,
    /// Length of the matrix slice `a_src` points into: `n * n`, or the entries given to
    /// [`SparseLu::from_entries`].
    a_len: usize,
    /// Column order: step `k` eliminates column `q[k]`.
    q: Vec<usize>,
    /// Row of the pivot of step `k`, and its inverse (`NONE` while not pivoted).
    perm: Vec<usize>,
    pinv: Vec<usize>,
    /// `L` without its unit diagonal, by step: original rows, then step rows for the solve.
    l_ptr: Vec<usize>,
    l_row: Vec<usize>,
    l_step: Vec<usize>,
    l_val: Vec<f64>,
    /// `U` without its diagonal, by step, rows in topological order of the analysis.
    u_ptr: Vec<usize>,
    u_row: Vec<usize>,
    u_step: Vec<usize>,
    u_val: Vec<f64>,
    u_diag: Vec<f64>,
    /// Factors valid.
    ready: bool,
    /// Pivot order and structure valid (last [`analyze`](Self::analyze) succeeded).
    analyzed: bool,
    /// Dense work vector indexed by original row; all zero between calls.
    x: Vec<f64>,
    /// Graph search state.
    mark: Vec<usize>,
    stack: Vec<(usize, usize)>,
    reach: Vec<usize>,
    z: Vec<f64>,
}

impl SparseLu {
    /// Bytes held on the heap (vector lengths), for snapshot sizes (LoHuWiKa#029).
    pub(crate) fn heap_bytes(&self) -> usize {
        use std::mem::size_of_val as b;
        b(&self.a_colptr[..])
            + b(&self.a_row[..])
            + b(&self.a_src[..])
            + b(&self.q[..])
            + b(&self.perm[..])
            + b(&self.pinv[..])
            + b(&self.l_ptr[..])
            + b(&self.l_row[..])
            + b(&self.l_step[..])
            + b(&self.l_val[..])
            + b(&self.u_ptr[..])
            + b(&self.u_row[..])
            + b(&self.u_step[..])
            + b(&self.u_val[..])
            + b(&self.u_diag[..])
            + b(&self.x[..])
            + b(&self.mark[..])
            + b(&self.stack[..])
            + b(&self.reach[..])
            + b(&self.z[..])
    }

    /// Pattern from a dense row-major stamp mask (`true` = entry may be non-zero), with the
    /// minimum-degree column order.
    ///
    /// # Errors
    /// [`Error::InvalidArgument`] `invalid MNA matrix dimensions` for `n == 0` or a mask
    /// length other than `n * n`.
    pub fn new(n: usize, stamped: &[bool]) -> Result<Self> {
        if n == 0 || stamped.len() != n * n {
            return invalid("invalid MNA matrix dimensions");
        }
        let mut a_colptr = vec![0; n + 1];
        let mut a_row = Vec::new();
        let mut a_src = Vec::new();
        for c in 0..n {
            for r in 0..n {
                if stamped[r * n + c] {
                    a_row.push(r);
                    a_src.push(r * n + c);
                }
            }
            a_colptr[c + 1] = a_row.len();
        }
        let q = minimum_degree(n, stamped);
        Ok(Self {
            n,
            a_colptr,
            a_row,
            a_src,
            a_len: n * n,
            q,
            x: vec![0.0; n],
            mark: vec![NONE; n],
            z: vec![0.0; n],
            ..Self::default()
        })
    }

    /// As [`new`](Self::new) for a matrix given by the values at the ascending row-major
    /// positions `at`: [`analyze`](Self::analyze) and [`refactor`](Self::refactor) then take
    /// these values instead of the `n x n` matrix.
    pub(crate) fn from_entries(n: usize, at: &[usize]) -> Result<Self> {
        let mut stamped = vec![false; n * n];
        for &i in at {
            stamped[i] = true;
        }
        let mut lu = Self::new(n, &stamped)?;
        for src in &mut lu.a_src {
            // Every stamped position is in `at`.
            *src = at.partition_point(|&i| i < *src);
        }
        lu.a_len = at.len();
        Ok(lu)
    }

    /// Dimension.
    #[must_use]
    pub fn size(&self) -> usize {
        self.n
    }

    /// Stored entries of `L` and `U`, diagonal included.
    #[must_use]
    pub fn factor_nnz(&self) -> usize {
        self.l_row.len() + self.u_row.len() + self.n
    }

    /// Factor the row-major `n x n` matrix with pivot search; fixes pivot order and
    /// structure for [`refactor`](Self::refactor). Entries outside the pattern are ignored.
    ///
    /// # Errors
    /// [`Error::InvalidArgument`] for a wrong matrix length, [`Error::Solver`]
    /// `MNA singular or ill-conditioned matrix` when a column has no usable pivot.
    pub fn analyze(&mut self, matrix: &[f64]) -> Result<()> {
        if matrix.len() != self.a_len {
            return invalid("invalid MNA matrix dimensions");
        }
        let n = self.n;
        self.ready = false;
        self.analyzed = false;
        self.mark.iter_mut().for_each(|m| *m = NONE);
        self.perm.clear();
        self.perm.resize(n, NONE);
        self.pinv.clear();
        self.pinv.resize(n, NONE);
        self.l_ptr.clear();
        self.l_row.clear();
        self.l_val.clear();
        self.u_ptr.clear();
        self.u_row.clear();
        self.u_val.clear();
        self.u_diag.clear();
        self.l_ptr.push(0);
        self.u_ptr.push(0);
        let result = self.analyze_columns(matrix);
        if result.is_err() {
            // Leave the work vector clean for the next call.
            self.x.iter_mut().for_each(|v| *v = 0.0);
            return result;
        }
        self.l_step.clear();
        self.l_step.extend(self.l_row.iter().map(|&r| self.pinv[r]));
        self.u_step.clear();
        self.u_step.extend(self.u_row.iter().map(|&r| self.pinv[r]));
        self.ready = true;
        self.analyzed = true;
        Ok(())
    }

    fn analyze_columns(&mut self, matrix: &[f64]) -> Result<()> {
        for k in 0..self.n {
            let j = self.q[k];
            self.column_reach(j, k);
            for p in self.a_colptr[j]..self.a_colptr[j + 1] {
                self.x[self.a_row[p]] = matrix[self.a_src[p]];
            }
            // Reach is in reverse topological order: last entry first.
            for idx in (0..self.reach.len()).rev() {
                let r = self.reach[idx];
                let s = self.pinv[r];
                if s == NONE {
                    continue;
                }
                let xr = self.x[r];
                for p in self.l_ptr[s]..self.l_ptr[s + 1] {
                    self.x[self.l_row[p]] -= self.l_val[p] * xr;
                }
            }
            // Pivot: diagonal row `j` if large enough, else the first largest candidate.
            let mut best = NONE;
            let mut amax = 0.0_f64;
            for idx in (0..self.reach.len()).rev() {
                let r = self.reach[idx];
                if self.pinv[r] == NONE {
                    let a = self.x[r].abs();
                    if !a.is_finite() {
                        return singular();
                    }
                    if best == NONE || a > amax {
                        amax = a;
                        best = r;
                    }
                }
            }
            if best == NONE {
                return singular();
            }
            if self.pinv[j] == NONE
                && self.mark[j] == k
                && self.x[j] != 0.0
                && self.x[j].abs() >= PIVOT_TOL * amax
            {
                best = j;
            }
            let pivot = self.x[best];
            if pivot.abs() < PIVOT_MIN {
                return singular();
            }
            self.pinv[best] = k;
            self.perm[k] = best;
            self.u_diag.push(pivot);
            for idx in (0..self.reach.len()).rev() {
                let r = self.reach[idx];
                let s = self.pinv[r];
                if r == best {
                    // pivot, stored in `u_diag`
                } else if s == NONE {
                    self.l_row.push(r);
                    self.l_val.push(self.x[r] / pivot);
                } else {
                    self.u_row.push(r);
                    self.u_val.push(self.x[r]);
                }
                self.x[r] = 0.0;
            }
            self.l_ptr.push(self.l_row.len());
            self.u_ptr.push(self.u_row.len());
        }
        Ok(())
    }

    /// Rows reachable from the pattern of column `j` through the columns of `L` (depth-first,
    /// iterative), in reverse topological order in `self.reach`. Marks them with `k`.
    fn column_reach(&mut self, j: usize, k: usize) {
        self.reach.clear();
        for p in self.a_colptr[j]..self.a_colptr[j + 1] {
            let start = self.a_row[p];
            if self.mark[start] == k {
                continue;
            }
            self.mark[start] = k;
            self.stack.push((start, 0));
            while let Some(&mut (r, ref mut next)) = self.stack.last_mut() {
                let s = self.pinv[r];
                let mut child = NONE;
                if s != NONE {
                    let end = self.l_ptr[s + 1];
                    let mut p2 = self.l_ptr[s] + *next;
                    while p2 < end {
                        let c = self.l_row[p2];
                        p2 += 1;
                        if self.mark[c] != k {
                            child = c;
                            break;
                        }
                    }
                    *next = p2 - self.l_ptr[s];
                }
                if child == NONE {
                    self.stack.pop();
                    self.reach.push(r);
                } else {
                    self.mark[child] = k;
                    self.stack.push((child, 0));
                }
            }
        }
    }

    /// New values with the pattern, pivot order and structure of the last
    /// [`analyze`](Self::analyze).
    ///
    /// # Errors
    /// [`Error::InvalidArgument`] for a wrong matrix length or without analysis,
    /// [`Error::Solver`] `bad pivot` when a pivot is zero, not finite or below
    /// [`REFACTOR_TOL`] times the largest candidate of its column. The factors are invalid
    /// then; call [`analyze`](Self::analyze).
    pub fn refactor(&mut self, matrix: &[f64]) -> Result<()> {
        let n = self.n;
        if matrix.len() != self.a_len {
            return invalid("invalid MNA matrix dimensions");
        }
        if !self.analyzed {
            return invalid("sparse LU refactor without analysis");
        }
        self.ready = false;
        for k in 0..n {
            let j = self.q[k];
            for p in self.a_colptr[j]..self.a_colptr[j + 1] {
                self.x[self.a_row[p]] = matrix[self.a_src[p]];
            }
            for p in self.u_ptr[k]..self.u_ptr[k + 1] {
                let r = self.u_row[p];
                let xr = self.x[r];
                self.u_val[p] = xr;
                self.x[r] = 0.0;
                let s = self.pinv[r];
                for p2 in self.l_ptr[s]..self.l_ptr[s + 1] {
                    self.x[self.l_row[p2]] -= self.l_val[p2] * xr;
                }
            }
            let row = self.perm[k];
            let pivot = self.x[row];
            self.x[row] = 0.0;
            let mut amax = pivot.abs();
            // `f64::max` skips NaN: track non-finite candidates on their own, so a NaN from
            // `inf - inf` in the update is a bad pivot like in `analyze` (LoHuWiKa#052).
            let mut finite = pivot.is_finite();
            for p in self.l_ptr[k]..self.l_ptr[k + 1] {
                let v = self.x[self.l_row[p]].abs();
                finite &= v.is_finite();
                amax = amax.max(v);
            }
            #[allow(clippy::neg_cmp_op_on_partial_ord)] // NaN must count as bad
            let bad = !(pivot.abs() >= REFACTOR_TOL * amax)
                || pivot.abs() < PIVOT_MIN
                || !finite
                || !amax.is_finite();
            for p in self.l_ptr[k]..self.l_ptr[k + 1] {
                let r = self.l_row[p];
                self.l_val[p] = self.x[r] / pivot;
                self.x[r] = 0.0;
            }
            if bad {
                // Rows of later columns may still hold values: clear all.
                self.x.iter_mut().for_each(|v| *v = 0.0);
                return Err(Error::Solver("bad pivot".into()));
            }
            self.u_diag[k] = pivot;
        }
        self.ready = true;
        Ok(())
    }

    /// Whether pivot order and structure exist for [`refactor`](Self::refactor).
    #[must_use]
    pub fn analyzed(&self) -> bool {
        self.analyzed
    }

    /// Whether the factors are valid (last [`analyze`](Self::analyze) or
    /// [`refactor`](Self::refactor) succeeded).
    #[must_use]
    pub fn ready(&self) -> bool {
        self.ready
    }

    /// Solve `A x = b` in place with the current factors. Without valid factors `b` is left
    /// unchanged.
    pub fn solve(&mut self, b: &mut [f64]) {
        let n = self.n;
        if !self.ready || b.len() != n {
            return;
        }
        let z = &mut self.z;
        for k in 0..n {
            z[k] = b[self.perm[k]];
        }
        for k in 0..n {
            let zk = z[k];
            for p in self.l_ptr[k]..self.l_ptr[k + 1] {
                z[self.l_step[p]] -= self.l_val[p] * zk;
            }
        }
        for k in (0..n).rev() {
            let zk = z[k] / self.u_diag[k];
            z[k] = zk;
            for p in self.u_ptr[k]..self.u_ptr[k + 1] {
                z[self.u_step[p]] -= self.u_val[p] * zk;
            }
        }
        for k in 0..n {
            b[self.q[k]] = z[k];
        }
    }
}

/// Smallest pivot magnitude accepted by the dense and the sparse LU.
pub(crate) const PIVOT_MIN: f64 = 1e-20;

/// Error of a singular or ill-conditioned matrix (dense and sparse LU, same text).
pub(crate) fn singular<T>() -> Result<T> {
    Err(Error::Solver(
        "MNA singular or ill-conditioned matrix".into(),
    ))
}

/// Minimum-degree order of the graph of `A + A^T` (diagonal ignored). Ties: lowest index.
/// Explicit elimination graph: fine for MNA sizes (analysis once per pattern).
fn minimum_degree(n: usize, stamped: &[bool]) -> Vec<usize> {
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); n];
    for r in 0..n {
        for c in 0..n {
            if r != c && (stamped[r * n + c] || stamped[c * n + r]) {
                adj[r].push(c);
            }
        }
    }
    eliminate(adj)
}

/// The order of [`minimum_degree`] for a graph given by the ascending neighbours of each node.
pub(crate) fn eliminate(mut adj: Vec<Vec<usize>>) -> Vec<usize> {
    let n = adj.len();
    let mut done = vec![false; n];
    let mut tag = vec![0_usize; n];
    let mut t = 0;
    let mut order = Vec::with_capacity(n);
    for _ in 0..n {
        let mut v = NONE;
        let mut best = usize::MAX;
        for (i, a) in adj.iter().enumerate() {
            if !done[i] && a.len() < best {
                best = a.len();
                v = i;
            }
        }
        done[v] = true;
        order.push(v);
        let nbrs = std::mem::take(&mut adj[v]);
        // Neighbours become a clique; `v` leaves the graph.
        for &a in &nbrs {
            t += 1;
            let list = &mut adj[a];
            list.retain(|&x| x != v);
            for &x in list.iter() {
                tag[x] = t;
            }
            for &b in &nbrs {
                if b != a && tag[b] != t {
                    tag[b] = t;
                    list.push(b);
                }
            }
        }
    }
    order
}

#[cfg(test)]
mod tests {
    use super::SparseLu;

    /// Row-major 4 x 4 matrix with zeros off the pattern, and its stamped positions.
    #[rustfmt::skip]
    fn sample(scale: f64) -> (Vec<f64>, Vec<usize>) {
        let matrix = vec![
            4.0 * scale, -1.0, 0.0, 0.0,
            -1.0, 5.0, -2.0, 0.0,
            0.0, -2.0, 6.0 * scale, -1.0,
            0.5, 0.0, -1.0, 3.0,
        ];
        let at = (0..16).filter(|&i| matrix[i] != 0.0).collect();
        (matrix, at)
    }

    fn solve_bits(lu: &mut SparseLu) -> Vec<u64> {
        let mut b = vec![1.0, -2.0, 0.5, 3.0];
        lu.solve(&mut b);
        b.iter().map(|x| x.to_bits()).collect()
    }

    #[test]
    fn from_entries_solves_as_new_with_the_full_matrix() {
        let (matrix, at) = sample(1.0);
        let mut stamped = vec![false; 16];
        for &i in &at {
            stamped[i] = true;
        }
        let values: Vec<f64> = at.iter().map(|&i| matrix[i]).collect();
        let mut full = SparseLu::new(4, &stamped).expect("pattern");
        let mut entries = SparseLu::from_entries(4, &at).expect("entries");
        full.analyze(&matrix).expect("analyze");
        entries.analyze(&values).expect("analyze");
        assert_eq!(solve_bits(&mut full), solve_bits(&mut entries));

        let (matrix, _) = sample(2.5);
        let values: Vec<f64> = at.iter().map(|&i| matrix[i]).collect();
        full.refactor(&matrix).expect("refactor");
        entries.refactor(&values).expect("refactor");
        assert_eq!(solve_bits(&mut full), solve_bits(&mut entries));
    }

    const SINGULAR: &str = "MNA singular or ill-conditioned matrix";

    #[test]
    fn a_permutation_matrix_is_solved_exactly() {
        // x2 = 1, x0 = 2, x1 = 3.
        let a = [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let stamped: Vec<bool> = a.iter().map(|&v| v != 0.0).collect();
        let mut lu = SparseLu::new(3, &stamped).expect("pattern");
        lu.analyze(&a).expect("analyze");
        let mut b = vec![1.0, 2.0, 3.0];
        lu.solve(&mut b);
        assert_eq!(b, [2.0, 3.0, 1.0]);
        let mut short = vec![1.0, 2.0];
        lu.solve(&mut short);
        assert_eq!(short, [1.0, 2.0]);
    }

    #[test]
    fn the_diagonal_stays_pivot_down_to_a_tenth_of_the_column() {
        let mut lu = SparseLu::new(2, &[true; 4]).expect("pattern");
        lu.analyze(&[super::PIVOT_TOL, 1.0, 1.0, 1.0]).expect("at");
        assert_eq!(lu.perm, [0, 1]);
        lu.analyze(&[0.0999, 1.0, 1.0, 1.0]).expect("below");
        assert_eq!(lu.perm, [1, 0]);
    }

    #[test]
    fn a_reused_pivot_is_bad_below_a_hundredth_of_the_column() {
        let mut lu = SparseLu::new(2, &[true; 4]).expect("pattern");
        lu.analyze(&[1.0, 0.0, 1.0, 1.0]).expect("analyze");
        lu.refactor(&[super::REFACTOR_TOL, 0.0, 1.0, 1.0])
            .expect("at the limit");
        let err = lu.refactor(&[0.0099, 0.0, 1.0, 1.0]).expect_err("refused");
        assert_eq!(err.message(), "bad pivot");
        // The work vector is clean again: x = (1, 2) for the next values.
        lu.refactor(&[2.0, 0.0, 1.0, 1.0]).expect("refactor");
        let mut b = vec![2.0, 3.0];
        lu.solve(&mut b);
        assert_eq!(b, [1.0, 2.0]);
    }

    #[test]
    fn a_pivot_below_the_smallest_magnitude_is_singular() {
        let mut lu = SparseLu::new(1, &[true]).expect("pattern");
        lu.analyze(&[super::PIVOT_MIN]).expect("at the limit");
        let err = lu.analyze(&[0.9 * super::PIVOT_MIN]).expect_err("refused");
        assert_eq!(err.message(), SINGULAR);
        assert!(!lu.analyzed() && !lu.ready());
    }

    #[test]
    fn a_rank_deficient_matrix_is_singular() {
        // Row 1 is twice row 0.
        let mut lu = SparseLu::new(2, &[true; 4]).expect("pattern");
        let err = lu.analyze(&[1.0, 2.0, 2.0, 4.0]).expect_err("refused");
        assert_eq!(err.message(), SINGULAR);
    }

    #[test]
    fn minimum_degree_takes_leaves_before_the_hub() {
        // Star around node 0: leaves 1, 2; then 0 and 3 tie, the lower index wins.
        let adj = vec![vec![1, 2, 3], vec![0], vec![0], vec![0]];
        assert_eq!(super::eliminate(adj), [1, 2, 0, 3]);
    }
}
