// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! GMRES without restarts: solves `A x = b` with products of `A` only.

fn dot(a: &[f64], b: &[f64]) -> f64 {
    // Sums of every eighth product: a fixed order that a processor can do at once.
    let mut sums = [0.0; 8];
    let (whole, others) = (a.chunks_exact(8), b.chunks_exact(8));
    let rest = whole.remainder().iter().zip(others.remainder());
    let rest: f64 = rest.map(|(x, y)| x * y).sum();
    for (a, b) in whole.zip(others) {
        for ((sum, x), y) in sums.iter_mut().zip(a).zip(b) {
            *sum += x * y;
        }
    }
    sums.iter().sum::<f64>() + rest
}

fn subtract(from: &mut [f64], part: f64, of: &[f64]) {
    for (x, y) in from.iter_mut().zip(of) {
        *x -= part * y;
    }
}

/// The `x` with the least error of `apply(x) = b` after at most `most` products, and this error
/// relative to `b`. It ends early at the relative error `goal`.
pub(super) fn solve(
    b: &[f64],
    mut apply: impl FnMut(&[f64], &mut [f64]),
    goal: f64,
    most: usize,
) -> (Vec<f64>, f64) {
    let n = b.len();
    let size = dot(b, b).sqrt();
    // Not finite: the caller sees it in the answer.
    if size == 0.0 || !size.is_finite() {
        return (b.to_vec(), size);
    }
    let mut basis: Vec<Vec<f64>> = vec![b.iter().map(|v| v / size).collect()];
    // Columns of the triangle, the turns that made it, and the turned right side.
    let mut triangle: Vec<Vec<f64>> = Vec::new();
    let mut turns: Vec<(f64, f64)> = Vec::new();
    let mut right = vec![1.0];
    let mut error = 1.0_f64;
    while triangle.len() < most.min(n) && error > goal {
        let k = triangle.len();
        let mut next = vec![0.0; n];
        apply(&basis[k], &mut next);
        let before = dot(&next, &next).sqrt();
        let mut column = vec![0.0; k + 1];
        // Twice: once is not enough when most of the vector goes away.
        for _ in 0..2 {
            for (h, v) in column.iter_mut().zip(&basis) {
                let part = dot(&next, v);
                *h += part;
                subtract(&mut next, part, v);
            }
        }
        let rest = dot(&next, &next).sqrt();
        for (i, &(c, s)) in turns.iter().enumerate() {
            let (a, b) = (column[i], column[i + 1]);
            column[i] = c * a + s * b;
            column[i + 1] = c * b - s * a;
        }
        let length = (column[k] * column[k] + rest * rest).sqrt();
        if length == 0.0 || !length.is_finite() {
            break;
        }
        let (c, s) = (column[k] / length, rest / length);
        column[k] = length;
        turns.push((c, s));
        triangle.push(column);
        let last = right[k];
        right[k] = c * last;
        right.push(-s * last);
        error = (s * last).abs();
        if rest <= 1e-14 * before {
            break;
        }
        for v in &mut next {
            *v /= rest;
        }
        basis.push(next);
    }
    let mut x = vec![0.0; n];
    for k in (0..triangle.len()).rev() {
        let part = right[k] / triangle[k][k];
        for i in 0..k {
            right[i] -= part * triangle[k][i];
        }
        subtract(&mut x, -part * size, &basis[k]);
    }
    (x, error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_a_matrix_and_tells_the_error() {
        let a = [[4.0, 1.0, 0.0], [-2.0, 3.0, 5.0], [0.5, 0.0, -1.0]];
        let apply = |x: &[f64], y: &mut [f64]| {
            for (y, row) in y.iter_mut().zip(&a) {
                *y = dot(row, x);
            }
        };
        let b = [6.0, 19.0, -2.5];
        let (x, error) = solve(&b, apply, 1e-13, 9);
        for (got, want) in x.iter().zip([1.0, 2.0, 3.0]) {
            assert!((got - want).abs() < 1e-12, "{x:?}");
        }
        assert!(error < 1e-12);
        // Too few products: the error it tells is the true one.
        let (x, error) = solve(&b, apply, 1e-13, 2);
        let mut rest = [0.0; 3];
        apply(&x, &mut rest);
        for (r, b) in rest.iter_mut().zip(b) {
            *r -= b;
        }
        let truth = (dot(&rest, &rest) / dot(&b, &b)).sqrt();
        assert!(
            error > 1e-3 && (error - truth).abs() < 1e-12,
            "{error} {truth}"
        );
        assert_eq!(solve(&[0.0; 2], |_, _| (), 1e-9, 5), (vec![0.0; 2], 0.0));
    }

    #[test]
    fn a_singular_matrix_gives_the_least_error_and_no_nan() {
        // A = [1 1; 1 1], b = (1, 0): A x = (s, s), nearest to b at s = 1/2,
        // the rest (1/2, -1/2) has the relative length sqrt(1/2).
        let apply = |x: &[f64], y: &mut [f64]| y.fill(x[0] + x[1]);
        let (x, error) = solve(&[1.0, 0.0], apply, 1e-13, 9);
        assert!((error - 0.5_f64.sqrt()).abs() < 1e-15, "{error}");
        assert!((x[0] + x[1] - 0.5).abs() < 1e-15, "{x:?}");
    }
}
