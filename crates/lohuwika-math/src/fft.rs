// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Discrete Fourier transform for lengths that are powers of 2 (LoHuWiKa#060), after Cooley and
//! Tukey (1965). Own code with [`sin`](crate::sin) and [`cos`](crate::cos) of this crate: the
//! same result bits on every system.

use std::f64::consts::PI;

/// Replaces `re + j im` by its transform `X[k] = sum x[n] exp(-2 pi j k n / N)`, not scaled.
///
/// ```
/// let (mut re, mut im) = ([1.0, 0.0, -1.0, 0.0], [0.0; 4]);
/// lohuwika_math::fft::transform(&mut re, &mut im);
/// assert_eq!(re, [0.0, 2.0, 0.0, 2.0]);
/// ```
///
/// # Panics
/// If the lengths differ or are not a power of 2.
pub fn transform(re: &mut [f64], im: &mut [f64]) {
    assert!(im.len() == re.len(), "length not a power of 2");
    Plan::new(re.len()).transform(re, im);
}

/// The angles of one length, for many transforms of this length (LoHuWiKa#105).
///
/// ```
/// let plan = lohuwika_math::fft::Plan::new(4);
/// let (mut re, mut im) = ([1.0, 0.0, -1.0, 0.0], [0.0; 4]);
/// plan.transform(&mut re, &mut im);
/// assert_eq!(re, [0.0, 2.0, 0.0, 2.0]);
/// ```
#[derive(Clone, Debug)]
pub struct Plan {
    n: usize,
    /// `exp(-2 pi j k / n)`, every value from its own angle: errors do not add up.
    turn: Vec<(f64, f64)>,
}

impl Plan {
    /// Angles for `n` values.
    ///
    /// # Panics
    /// If `n` is not a power of 2.
    pub fn new(n: usize) -> Self {
        assert!(n.is_power_of_two(), "length not a power of 2");
        let turn = (0..n / 2)
            .map(|k| {
                let a = 2.0 * PI * k as f64 / n as f64;
                (crate::cos(a), -crate::sin(a))
            })
            .collect();
        Self { n, turn }
    }

    /// As [`transform`].
    ///
    /// # Panics
    /// If a length is not the one of the plan.
    pub fn transform(&self, re: &mut [f64], im: &mut [f64]) {
        let n = self.n;
        assert!(
            re.len() == n && im.len() == n,
            "length not the one of the plan"
        );
        if n == 1 {
            return;
        }
        let shift = usize::BITS - n.trailing_zeros();
        for k in 0..n {
            let j = k.reverse_bits() >> shift;
            if k < j {
                re.swap(k, j);
                im.swap(k, j);
            }
        }
        let mut half = 1;
        while half < n {
            let step = n / (2 * half);
            for start in (0..n).step_by(2 * half) {
                for k in 0..half {
                    let (c, s) = self.turn[k * step];
                    let (a, b) = (start + k, start + k + half);
                    let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    (re[b], im[b]) = (re[a] - x, im[a] - y);
                    (re[a], im[a]) = (re[a] + x, im[a] + y);
                }
            }
            half *= 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{transform, Plan};
    use crate::random::Random;
    use std::f64::consts::PI;

    /// Against the sum of the definition, for every length up to 256.
    #[test]
    fn equals_the_definition() {
        let mut r = Random::new(60);
        for bits in 0..=8 {
            let n = 1_usize << bits;
            let x: Vec<(f64, f64)> = (0..n).map(|_| (r.uniform(), r.uniform())).collect();
            let (mut re, mut im): (Vec<f64>, Vec<f64>) = x.iter().copied().unzip();
            transform(&mut re, &mut im);
            for k in 0..n {
                let (mut a, mut b) = (0.0, 0.0);
                for (t, (u, v)) in x.iter().enumerate() {
                    let w = -2.0 * PI * ((k * t) % n) as f64 / n as f64;
                    let (s, c) = (crate::sin(w), crate::cos(w));
                    a += u * c - v * s;
                    b += u * s + v * c;
                }
                assert!((re[k] - a).abs() < 1e-11, "{n} {k}: {} {a}", re[k]);
                assert!((im[k] - b).abs() < 1e-11, "{n} {k}: {} {b}", im[k]);
            }
        }
    }

    #[test]
    #[should_panic(expected = "length not a power of 2")]
    fn other_lengths_are_refused() {
        transform(&mut [0.0; 6], &mut [0.0; 6]);
    }

    #[test]
    #[should_panic(expected = "length not a power of 2")]
    fn different_lengths_are_refused() {
        transform(&mut [0.0; 4], &mut [0.0; 2]);
    }

    #[test]
    #[should_panic(expected = "length not the one of the plan")]
    fn a_plan_refuses_another_length() {
        Plan::new(4).transform(&mut [0.0; 8], &mut [0.0; 8]);
    }
}
