// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Modified Wheeler formula, table 1 of the paper; the square spiral is in `tests/public_api.rs`.

use super::modified_wheeler;

#[test]
fn hexagonal_and_octagonal_spirals_have_their_own_coefficients() {
    // d_in 4 mm, d_out 12 mm: d_avg = 8 mm, rho = 0.5; 10 turns.
    for (shape, k1, k2) in [("hexagonal", 2.33, 3.82), ("octagonal", 2.25, 3.55)] {
        let got = modified_wheeler(shape, 10.0, 0.004, 0.012).expect(shape);
        let want = k1 * 4e-7 * std::f64::consts::PI * 100.0 * 0.008 / (1.0 + k2 * 0.5);
        // A few rounded operations on a value near 1e-6 H.
        assert!((got - want).abs() <= 1e-12 * want, "{shape}: {got}");
    }
}

#[test]
fn a_spiral_may_fill_to_the_centre_but_has_no_negative_diameter() {
    assert!(modified_wheeler("square", 1.0, 0.0, 0.01).is_some());
    assert_eq!(modified_wheeler("square", 1.0, -0.001, 0.01), None);
    assert_eq!(modified_wheeler("square", 1.0, f64::NAN, 0.01), None);
}
