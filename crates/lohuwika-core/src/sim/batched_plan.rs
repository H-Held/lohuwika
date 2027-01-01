// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Port of `sim/batched_plan.hpp` and `src/sim/batched_plan.cpp` (feasibility study for the
//! batch benchmark): the operation list of one [`SparsePlan`] applied to `w` matrices with the
//! same pattern at once.
//!
//! Values are stored structure-of-arrays: slot `s` of variant `j` lives at `v[s * w + j]`, the
//! right-hand side at `rhs[r * w + j]`. Each operation is one lane loop over the `w` variants
//! (see [`crate::sim::plan_kernel`]). The arithmetic per variant is the arithmetic of
//! [`SparsePlan::factor`] and [`SparsePlan::solve`]; the C++ scalar/SIMD kernel switch is not
//! ported (one kernel: SSE2 on x86_64, plain loops elsewhere).

#![allow(clippy::needless_range_loop)]
// index loops mirror the C++ loops over several arrays
// The lane kernels use unchecked row access (solver kernel). Index ranges are checked by
// `SparsePlan::build`; `BatchedPlan::new` checks that the rows of each operation are distinct.
#![allow(unsafe_code)]

use crate::error::{invalid, Result};
use crate::sim::plan_kernel::{div_rows, sub_prod_rows};
use crate::sim::sparse_plan::SparsePlan;
use std::cell::RefCell;

thread_local! {
    // Scratch vectors of factor() and solve(): reused per thread, as the C++ thread_local
    // buffers (no allocation per call, which contends on the heap with many threads).
    static FACTOR_SCRATCH: RefCell<(Vec<f64>, Vec<u8>)> = const { RefCell::new((Vec::new(), Vec::new())) };
    static SOLVE_WORK: RefCell<Vec<f64>> = const { RefCell::new(Vec::new()) };
}

/// Batched fixed-structure LU over `w` variants with the operation lists of one plan.
///
/// ```
/// use lohuwika_core::sim::batched_plan::BatchedPlan;
/// use lohuwika_core::sim::sparse_plan::{Pattern, SparsePlan};
/// let p = Pattern { n: 2, row: vec![0, 0, 1, 1], col: vec![0, 1, 0, 1] };
/// let plan = SparsePlan::build(&p, &[2.0, 1.0, 1.0, 3.0]).unwrap();
/// let batch = BatchedPlan::new(&plan).unwrap();
/// // two variants: [2 1; 1 3] and [4 0; 0 2], slot-major layout v[s * 2 + j]
/// let a0 = [2.0, 4.0]; let a1 = [1.0, 0.0]; let a2 = [1.0, 0.0]; let a3 = [3.0, 2.0];
/// let mut v = vec![0.0; plan.slots() * 2];
/// for (s, row) in [a0, a1, a2, a3].iter().enumerate() {
///     v[s * 2..s * 2 + 2].copy_from_slice(row);
/// }
/// let mut ok = [false; 2];
/// assert_eq!(batch.factor(&mut v, 2, &mut ok).unwrap(), 2);
/// // b0 = [3; 4], b1 = [8; 4]  ->  x0 = [1; 1], x1 = [2; 2]
/// let mut rhs = vec![3.0, 8.0, 4.0, 4.0];
/// batch.solve(&v, 2, &mut rhs).unwrap();
/// assert!((rhs[0] - 1.0).abs() < 1e-12 && (rhs[1] - 2.0).abs() < 1e-12);
/// ```
#[derive(Debug, Clone)]
pub struct BatchedPlan {
    n: usize,
    nnz: usize,
    slots: usize,
    perm_r: Vec<usize>,
    perm_c: Vec<usize>,
    diag: Vec<usize>,
    orig_row_ptr: Vec<usize>,
    build_ratio: Vec<f64>,
    ldiv_ptr: Vec<usize>,
    ldiv: Vec<usize>,
    upd_ptr: Vec<usize>,
    upd: Vec<usize>,
    fwd_ptr: Vec<usize>,
    fwd: Vec<usize>,
    bwd_ptr: Vec<usize>,
    bwd: Vec<usize>,
}

impl BatchedPlan {
    /// Copy the operation lists of a built [`SparsePlan`].
    ///
    /// # Errors
    /// [`crate::Error::InvalidArgument`] if the plan has dimension zero, or if an operation
    /// reads and writes the same row (not produced by [`SparsePlan::build`]).
    pub fn new(plan: &SparsePlan) -> Result<Self> {
        let p = plan.raw_parts();
        if p.n == 0 {
            return invalid("BatchedPlan: plan not built");
        }
        let batch = Self {
            n: p.n,
            nnz: p.nnz,
            slots: p.slots,
            perm_r: p.perm_r.to_vec(),
            perm_c: p.perm_c.to_vec(),
            diag: p.diag.to_vec(),
            orig_row_ptr: p.orig_row_ptr.to_vec(),
            build_ratio: p.build_ratio.to_vec(),
            ldiv_ptr: p.ldiv_ptr.to_vec(),
            ldiv: p.ldiv.to_vec(),
            upd_ptr: p.upd_ptr.to_vec(),
            upd: p.upd.to_vec(),
            fwd_ptr: p.fwd_ptr.to_vec(),
            fwd: p.fwd.to_vec(),
            bwd_ptr: p.bwd_ptr.to_vec(),
            bwd: p.bwd.to_vec(),
        };
        batch.check_distinct_rows()?;
        Ok(batch)
    }

    /// The lane kernels write one row while reading others: the written row must differ from
    /// the read rows of the same operation (the index ranges themselves are checked by
    /// [`SparsePlan::build`]).
    fn check_distinct_rows(&self) -> Result<()> {
        let ok_slot = (0..self.n).all(|k| {
            let ldiv = self.ldiv_ptr[k]..self.ldiv_ptr[k + 1];
            let upd = self.upd_ptr[k]..self.upd_ptr[k + 1];
            let fwd = self.fwd_ptr[k]..self.fwd_ptr[k + 1];
            let bwd = self.bwd_ptr[k]..self.bwd_ptr[k + 1];
            self.ldiv[ldiv].iter().all(|&i| i != self.diag[k])
                && self.upd[upd]
                    .chunks_exact(3)
                    .all(|t| t[0] != t[1] && t[0] != t[2])
                && self.fwd[fwd].chunks_exact(2).all(|p| p[1] != k)
                && self.bwd[bwd].chunks_exact(2).all(|p| p[1] != k)
        });
        if ok_slot {
            Ok(())
        } else {
            invalid("BatchedPlan: an operation reads and writes the same row")
        }
    }

    /// Factor `w` matrices in place (layout `v[s * w + j]`).
    ///
    /// The same operations and pivot checks as [`SparsePlan::factor`] run for every variant. A
    /// failing variant does not stop the others; its `ok` flag is `false` and its values are
    /// meaningless. The fill-in slots are cleared here.
    ///
    /// # Errors
    /// [`crate::Error::InvalidArgument`] if `w` is zero or the buffers are too short.
    pub fn factor(&self, v: &mut [f64], w: usize, ok: &mut [bool]) -> Result<usize> {
        let fits = |len: usize, per: usize| per.checked_mul(w).is_some_and(|need| len >= need);
        if w < 1 || !fits(v.len(), self.slots) || ok.len() < w {
            return invalid("BatchedPlan::factor: bad arguments");
        }
        FACTOR_SCRATCH.with(|cell| {
            let (scale, mask) = &mut *cell.borrow_mut();
            self.factor_with(v, w, scale, mask);
            for (f, &m) in ok[..w].iter_mut().zip(mask.iter()) {
                *f = m != 0;
            }
        });
        Ok(ok[..w].iter().filter(|&&f| f).count())
    }

    /// Factor with the lane flags as bytes (`1` good, `0` failed): byte masks let the compiler
    /// vectorise the scale and pivot loops, as the C++ `uint8_t` flags do.
    fn factor_with(&self, v: &mut [f64], w: usize, scale: &mut Vec<f64>, mask: &mut Vec<u8>) {
        scale.clear();
        scale.resize(self.n * w, 0.0);
        mask.clear();
        mask.resize(w, 1);
        let ok = &mut mask[..w];
        // Row scale and finiteness of the original entries, per variant.
        for r in 0..self.n {
            let sc = &mut scale[r * w..(r + 1) * w];
            for s in self.orig_row_ptr[r]..self.orig_row_ptr[r + 1] {
                let x = &v[s * w..(s + 1) * w];
                for ((sc, f), &x) in sc.iter_mut().zip(ok.iter_mut()).zip(x) {
                    let a = x.abs();
                    *sc = if a > *sc { a } else { *sc };
                    *f &= u8::from(a <= f64::MAX);
                }
            }
        }
        v[self.nnz * w..self.slots * w].fill(0.0);
        for k in 0..self.n {
            let g = SparsePlan::GROWTH_TOL * self.build_ratio[k];
            let pv = &v[self.diag[k] * w..(self.diag[k] + 1) * w];
            let sc = &scale[self.perm_r[k] * w..(self.perm_r[k] + 1) * w];
            for ((f, &x), &s) in ok.iter_mut().zip(pv).zip(sc) {
                // Same acceptance test as SparsePlan::factor(), without branches.
                let a = x.abs();
                let good = (a <= f64::MAX)
                    & (a != 0.0)
                    & (a >= SparsePlan::ROW_SCALE_TOL * s)
                    & (a >= g * s);
                *f &= u8::from(good);
            }
            // No safe reference into `v` is used below: the lane kernels write through `p`.
            let p = v.as_mut_ptr();
            for &dst in &self.ldiv[self.ldiv_ptr[k]..self.ldiv_ptr[k + 1]] {
                // SAFETY: the row `dst` is a slot below `slots` (checked by `SparsePlan::build`),
                // it differs from the pivot row `diag[k]` (checked by `new`), and `v` holds
                // `slots * w` values (checked above).
                unsafe { div_rows(p, dst, p.cast_const(), self.diag[k], w) };
            }
            for t in self.upd[self.upd_ptr[k]..self.upd_ptr[k + 1]].chunks_exact(3) {
                // SAFETY: as above; the destination row differs from both source rows (checked
                // by `new`), so the lane slices do not overlap.
                unsafe {
                    sub_prod_rows(p, t[0], p.cast_const(), t[1], p.cast_const(), t[2], w);
                };
            }
        }
    }

    /// Solve `A_j x_j = b_j` for all `w` variants after [`factor`](Self::factor).
    ///
    /// `rhs` holds `n * w` entries `rhs[r * w + j]`: `b` on entry, `x` on exit.
    ///
    /// # Errors
    /// [`crate::Error::InvalidArgument`] if `w` is zero or the buffers are too short.
    pub fn solve(&self, v: &[f64], w: usize, rhs: &mut [f64]) -> Result<()> {
        // Checked products: a huge `w` must not wrap the length checks that guard the kernels.
        let fits = |len: usize, per: usize| per.checked_mul(w).is_some_and(|need| len >= need);
        if w < 1 || !fits(v.len(), self.slots) || !fits(rhs.len(), self.n) {
            return invalid("BatchedPlan::solve: bad arguments");
        }
        SOLVE_WORK.with(|cell| self.solve_with(v, w, rhs, &mut cell.borrow_mut()));
        Ok(())
    }

    fn solve_with(&self, v: &[f64], w: usize, rhs: &mut [f64], work: &mut Vec<f64>) {
        // Every row of `work` is written before it is read (forward sweep, row k first).
        work.resize(self.n * w, 0.0);
        let vp = v.as_ptr();
        for k in 0..self.n {
            // L z = P b, unit diagonal.
            let src = self.perm_r[k] * w;
            work[k * w..(k + 1) * w].copy_from_slice(&rhs[src..src + w]);
            let wp = work.as_mut_ptr();
            for pr in self.fwd[self.fwd_ptr[k]..self.fwd_ptr[k + 1]].chunks_exact(2) {
                // SAFETY: `work` (row `k`) is written and the source row `pr[1]` is read from the
                // same buffer; they differ (checked by `new`). `v` is another buffer and its row
                // index `pr[0]` is below `slots` (checked by `SparsePlan::build`).
                unsafe { sub_prod_rows(wp, k, vp, pr[0], wp.cast_const(), pr[1], w) };
            }
        }
        for k in (0..self.n).rev() {
            // U y = z.
            let wp = work.as_mut_ptr();
            for pr in self.bwd[self.bwd_ptr[k]..self.bwd_ptr[k + 1]].chunks_exact(2) {
                // SAFETY: as in the forward sweep (source rows differ from `k`, checked by `new`;
                // the factor row is in the other buffer).
                unsafe { sub_prod_rows(wp, k, vp, pr[0], wp.cast_const(), pr[1], w) };
            }
            // SAFETY: the pivot row `diag[k]` of `v` is below `slots` and `work` row `k` is
            // written; they are different buffers.
            unsafe { div_rows(work.as_mut_ptr(), k, vp, self.diag[k], w) };
        }
        for k in 0..self.n {
            let dst = self.perm_c[k] * w;
            rhs[dst..dst + w].copy_from_slice(&work[k * w..(k + 1) * w]);
        }
    }

    /// Number of slots per variant including fill-in.
    #[must_use]
    pub fn slots(&self) -> usize {
        self.slots
    }

    /// Number of original pattern entries per variant.
    #[must_use]
    pub fn nnz(&self) -> usize {
        self.nnz
    }

    /// Matrix dimension.
    #[must_use]
    pub fn size(&self) -> usize {
        self.n
    }

    /// Multiply-subtract updates per variant and factor.
    #[must_use]
    pub fn update_count(&self) -> usize {
        self.upd.len() / 3
    }

    /// Divisions by a pivot per variant and factor.
    #[must_use]
    pub fn division_count(&self) -> usize {
        self.ldiv.len()
    }

    /// Multiply-subtract operations per variant and solve (L and U together).
    #[must_use]
    pub fn solve_mac_count(&self) -> usize {
        (self.fwd.len() + self.bwd.len()) / 2
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::sparse_plan::Pattern;

    /// Plan of [2 1; 1 3].
    fn two_by_two() -> BatchedPlan {
        let p = Pattern {
            n: 2,
            row: vec![0, 0, 1, 1],
            col: vec![0, 1, 0, 1],
        };
        let plan = SparsePlan::build(&p, &[2.0, 1.0, 1.0, 3.0]).expect("plan");
        BatchedPlan::new(&plan).expect("batch")
    }

    #[test]
    fn a_flag_or_right_side_one_short_of_the_width_is_rejected() {
        let batch = two_by_two();
        let mut v = vec![0.0; batch.slots() * 2];
        for (s, x) in [2.0, 1.0, 1.0, 3.0].into_iter().enumerate() {
            v[2 * s..2 * s + 2].fill(x);
        }
        let err = batch
            .factor(&mut v.clone(), 2, &mut [false])
            .expect_err("refused");
        assert_eq!(err.message(), "BatchedPlan::factor: bad arguments");
        assert_eq!(batch.factor(&mut v, 2, &mut [false; 2]).expect("fits"), 2);
        let err = batch.solve(&v, 2, &mut [1.0; 3]).expect_err("refused");
        assert_eq!(err.message(), "BatchedPlan::solve: bad arguments");
        // x = (1, 1) for b = (3, 4) in both lanes.
        let mut rhs = [3.0, 3.0, 4.0, 4.0];
        batch.solve(&v, 2, &mut rhs).expect("fits");
        // One rounding in each of the few operations.
        assert!(rhs.iter().all(|x| (x - 1.0).abs() < 1e-14), "{rhs:?}");
    }

    #[test]
    fn an_operation_that_writes_the_row_it_reads_is_refused() {
        let batch = two_by_two();
        assert!(batch.check_distinct_rows().is_ok());
        // Make one row of an update, forward or backward operation both written and read.
        // `upd` holds (written, read, read), `fwd` and `bwd` hold (slot, read row); the only
        // forward pair belongs to step 1, the only backward pair to step 0.
        type Fault = fn(&mut BatchedPlan);
        let faults: [(&str, Fault); 4] = [
            ("upd, first source", |b| b.upd[1] = b.upd[0]),
            ("upd, second source", |b| b.upd[2] = b.upd[0]),
            ("fwd", |b| b.fwd[1] = 1),
            ("bwd", |b| b.bwd[1] = 0),
        ];
        for (name, fault) in faults {
            let mut b = batch.clone();
            fault(&mut b);
            assert_eq!(
                b.check_distinct_rows().expect_err(name).message(),
                "BatchedPlan: an operation reads and writes the same row",
                "{name}"
            );
        }
    }
}
