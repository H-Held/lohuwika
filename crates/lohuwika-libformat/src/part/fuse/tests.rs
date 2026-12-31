// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Melting time against hand calculations of the one-node thermal model.

use super::*;

/// 1 A, 1 Ohm, 0.5 J/K, 100 K/W, melts 100 K above 25 degC.
fn element(tempco: f64) -> FuseElement {
    FuseElement {
        rating_a: 1.0,
        r_cold: 1.0,
        c_th: 0.5,
        r_th: 100.0,
        t_melt: 125.0,
        tempco,
    }
}

/// Relative 1e-12: a handful of rounded operations and one logarithm.
fn close(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-12 * want, "{got}, not {want}");
}

#[test]
fn without_tempco_the_time_is_that_of_an_rc_charge() {
    // 2 A give 4 W and 400 K at rest: t = R C ln(400 / (400 - 100)).
    close(element(0.0).t_blow(2.0, 25.0), 50.0 * (4.0f64 / 3.0).ln());
}

#[test]
fn an_element_that_only_reaches_its_melting_point_never_blows() {
    // 1 A gives exactly 100 K at rest.
    assert_eq!(element(0.0).t_blow(1.0, 25.0), f64::INFINITY);
    assert!(element(0.0).t_blow(1.01, 25.0).is_finite());
}

#[test]
fn an_ambient_at_the_melting_temperature_blows_at_once() {
    assert_eq!(element(0.0).t_blow(0.0, 125.0), 0.0);
    assert_eq!(element(0.0).t_blow(0.0, 200.0), 0.0);
    assert_eq!(element(0.0).t_blow(0.0, 25.0), f64::INFINITY);
}

#[test]
fn tempco_raises_the_power_with_the_temperature() {
    // At 75 degC and 2 A: 4.8 W, plus 0.016 W/K, minus 0.01 W/K of losses, 50 K to go.
    let want = 0.5 / 0.006 * (1.0f64 + 0.006 * 50.0 / 4.8).ln();
    close(element(0.004).t_blow(2.0, 75.0), want);
    // Tempco that just makes up the losses: C * 100 K / 1 W.
    close(element(0.01).t_blow(1.0, 25.0), 50.0);
}

#[test]
fn a_window_holds_from_its_first_to_its_last_rating() {
    let point = FusePoint {
        multiple: 2.0,
        t_min: 0.0,
        t_max: 1.0,
        ratings: (1.0, 10.0),
    };
    // Relative 1e-9 is the same rating.
    for rating in [1.0, 10.0, 10.0 * (1.0 + 1e-12), 1.0 - 1e-12] {
        assert!(point.applies(rating), "{rating}");
    }
    for rating in [1.0 - 1e-6, 10.0 * (1.0 + 1e-6)] {
        assert!(!point.applies(rating), "{rating}");
    }
}

#[test]
fn a_time_on_the_edge_of_the_window_passes_and_outside_it_is_named() {
    let e = element(0.0);
    let t = e.t_blow(2.0, 25.0);
    let point = |multiple, t_min, t_max| FusePoint {
        multiple,
        t_min,
        t_max,
        ratings: (1.0, 1.0),
    };
    assert_eq!(point(2.0, t, t).miss("f", &e), None);
    // 50 ln(4/3) = 14.384..., four digits.
    assert_eq!(
        point(2.0, 20.0, 30.0).miss("f", &e).as_deref(),
        Some("'f' 1 A misses curve point 2×I_N: blew at 14.38 s, allowed 20 to 30 s")
    );
    assert_eq!(
        point(1.0, 0.0, 5.0).miss("f", &e).as_deref(),
        Some("'f' 1 A misses curve point 1×I_N: did not blow, allowed 0 to 5 s")
    );
}

#[test]
fn only_a_listed_positive_rating_has_an_element() {
    let def = FuseDef {
        ratings: vec![
            element(0.0),
            FuseElement {
                rating_a: 2.5,
                ..element(0.0)
            },
        ],
        curve: Vec::new(),
    };
    let found = def.element("f", 2.5 * (1.0 + 1e-12)).expect("same rating");
    assert_eq!(found.rating_a, 2.5);
    assert_eq!(
        def.element("f", 3.0),
        Err((
            "E0920",
            "rating 3 A not available for 'f'; allowed: 1, 2.5".to_owned()
        ))
    );
    for amps in [0.0, -1.0, f64::NAN] {
        assert_eq!(
            def.element("f", amps),
            Err(("E0922", "rating must be > 0".to_owned())),
            "{amps}"
        );
    }
}

#[test]
fn a_fit_needs_two_different_multiples() {
    let e = element(0.0);
    assert_eq!(fit("f", &e, &[]), Err(None));
    assert_eq!(fit("f", &e, &[(2.0, 1.0)]), Err(None));
    assert_eq!(fit("f", &e, &[(2.0, 1.0), (2.0, 1.1)]), Err(None));
}
