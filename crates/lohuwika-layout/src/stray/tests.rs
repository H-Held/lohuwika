// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
use super::*;

/// A vertical dipole of 1 m² at the origin.
const UP: Source = Source::Dipole {
    moment: [0.0, 0.0, 1.0],
    at: [0.0; 3],
};

fn wire(from: V3, to: V3) -> Source {
    Source::Wire {
        current: 1.0,
        from,
        to,
        radius: 0.0,
    }
}

#[test]
fn a_dipole_couples_into_a_straight_line_as_the_closed_integral() {
    // Line y = d from x = -l to l: A_x = -mu0/4pi d / (x² + d²)^1.5, so the integral is
    // -mu0/4pi 2l / (d sqrt(l² + d²)). 1e-12: a few rounding steps.
    let (l, d) = (0.03_f64, 0.04_f64);
    let want = -1e-7 * 2.0 * l / (d * (l * l + d * d).sqrt());
    let got = UP.coupling([-l, d, 0.0], [l, d, 0.0]);
    assert!((got / want - 1.0).abs() < 1e-12, "{got} {want}");
    let back = UP.coupling([l, d, 0.0], [-l, d, 0.0]);
    assert!((back / want + 1.0).abs() < 1e-12, "{back}");
}

#[test]
fn a_line_without_length_or_through_the_dipole_gets_nothing() {
    assert_eq!(UP.coupling([0.01, 0.0, 0.0], [0.01, 0.0, 0.0]), 0.0);
    assert_eq!(UP.coupling([0.01, 0.0, 0.0], [0.02, 0.0, 0.0]), 0.0);
}

#[test]
fn two_parallel_wires_have_the_mutual_inductance_of_neumann() {
    // M = mu0/2pi l (ln(l/d + sqrt(1 + l²/d²)) - sqrt(1 + d²/l²) + d/l).
    let (l, d) = (0.02_f64, 0.005_f64);
    let k = l / d;
    let want = 2e-7 * l * (ln(k + (1.0 + k * k).sqrt()) - (1.0 + 1.0 / (k * k)).sqrt() + 1.0 / k);
    let got = wire([0.0; 3], [l, 0.0, 0.0]).coupling([0.0, d, 0.0], [l, d, 0.0]);
    // Midpoint sum in steps of 0.1 mm at 5 mm distance: error of order (0.1 / 5)² / 24 = 2e-5.
    assert!((got / want - 1.0).abs() < 1e-4, "{got} {want}");
}

#[test]
fn wires_at_a_right_angle_or_without_length_do_not_couple() {
    let line = ([0.0, 0.005, 0.0], [0.02, 0.005, 0.0]);
    let across = wire([0.0; 3], [0.0, 0.02, 0.0]);
    assert_eq!(across.coupling(line.0, line.1), 0.0);
    assert_eq!(wire([0.0; 3], [0.0; 3]).coupling(line.0, line.1), 0.0);
}

#[test]
fn a_source_and_its_image_give_no_field_along_the_plane() {
    let h = 0.002;
    let dipole = |moment| Source::Dipole {
        moment,
        at: [0.001, 0.002, h],
    };
    let sources = [
        dipole([0.0, 0.0, 1e-4]),
        dipole([1e-4, 0.0, 0.0]),
        wire([0.0, 0.0, h], [0.0, 0.01, h]),
    ];
    let (a, b) = ([-0.01, 0.004, 0.0], [0.01, 0.009, 0.0]);
    for s in sources {
        let alone = s.coupling(a, b);
        assert!(alone != 0.0, "{s:?}");
        // Rounding only: far below the value of the source alone.
        let both = alone + s.image(0.0).coupling(a, b);
        assert!(both.abs() < 1e-9 * alone.abs(), "{s:?} {both}");
    }
}

#[test]
fn only_l_and_a_number_is_an_inductor_by_name() {
    for (name, yes) in [
        ("L1", true),
        ("L12A", true),
        ("L", false),
        ("LED1", false),
        ("R1", false),
    ] {
        assert_eq!(is_inductor(name), yes, "{name}");
    }
}

#[test]
fn the_distance_of_crossing_pieces_is_zero_else_that_of_an_end() {
    let a = ((0.0, 0.0), (2.0, 0.0));
    assert_eq!(apart(a, ((1.0, -1.0), (1.0, 1.0))), 0.0);
    // 3 right and 4 up of the end (2, 0).
    assert_eq!(apart(a, ((5.0, 4.0), (5.0, 9.0))), 5.0);
    assert_eq!(apart(a, ((1.0, 0.5), (1.0, 1.0))), 0.5);
}

#[test]
fn a_part_on_the_back_counts_depths_from_the_back() {
    assert_eq!(from_side(Side::Front, 0.4, 1.6), 0.4);
    assert_eq!(from_side(Side::Back, 0.4, 1.6), 1.6 - 0.4);
}

#[test]
fn an_air_gap_names_the_data_that_is_missing() {
    let info = |place: Option<&str>, width: Option<f64>| InductorInfo {
        gap_position: place.map(str::to_owned),
        gap_width_mm: width,
        ..InductorInfo::default()
    };
    let missing = |i: &InductorInfo| missing_gap_data(i).join(",");
    assert_eq!(
        missing(&info(Some("center_leg"), None)),
        "gap_width_mm,l_vs_current"
    );
    assert_eq!(missing(&info(None, Some(0.5))), "gap_position,l_vs_current");
    // No gap at all: nothing is missing.
    for none in [
        info(None, None),
        info(Some("none"), Some(0.5)),
        info(Some("center_leg"), Some(0.0)),
    ] {
        assert_eq!(missing(&none), "", "{none:?}");
    }
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Pt> {
    vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
}

fn plane<'a>(fills: &'a [Vec<Pt>]) -> Plane<'a> {
    Plane {
        layer: "B.Cu",
        depth: 1.6,
        fills: fills.iter().map(Vec::as_slice).collect(),
    }
}

/// What a plane of `fills` has under a body of 10 mm x 10 mm at the origin.
fn under(fills: &[Vec<Pt>]) -> Under {
    let part = Footprint {
        reference: "L1".to_owned(),
        value: String::new(),
        lib_id: String::new(),
        pos: (0.0, 0.0),
        rotation: 0.0,
        side: Side::Front,
        pads: Vec::new(),
        net_ties: Vec::new(),
    };
    let frame = Frame {
        part: &part,
        centre: (0.0, 0.0),
        body: (10.0, 10.0),
        height: 1.0,
    };
    plane(fills).under(&frame)
}

/// Copper around a square opening from -`h` to `h`.
fn around(h: f64) -> Vec<Vec<Pt>> {
    vec![
        rect(-6.0, -6.0, -h, 6.0),
        rect(h, -6.0, 6.0, 6.0),
        rect(-h, -6.0, h, -h),
        rect(-h, h, h, 6.0),
    ]
}

#[test]
fn an_opening_counts_only_above_3_mm() {
    // The diagonal of 2 mm x 2 mm is 2.83 mm, of 2.4 mm x 2.4 mm 3.39 mm.
    assert_eq!(under(&around(1.0)), Under::Solid);
    let Under::Open(mm) = under(&around(1.2)) else {
        panic!("{:?}", under(&around(1.2)));
    };
    // Whole cells of 0.1 mm, so only rounding.
    assert!((mm - 2.4 * 2.0_f64.sqrt()).abs() < 1e-9, "{mm}");
}

#[test]
fn copper_under_less_than_half_of_the_body_is_no_plane() {
    assert_eq!(under(&[rect(-5.0, -5.0, -0.1, 5.0)]), Under::Missing);
    assert!(matches!(
        under(&[rect(-5.0, -5.0, 0.0, 5.0)]),
        Under::Open(_)
    ));
}

#[test]
fn a_plane_follows_a_track_over_an_opening_of_up_to_3_mm() {
    let along = |gap: f64| {
        let fills = [rect(-1.0, -1.0, 9.0, 1.0), rect(9.0 + gap, -1.0, 21.0, 1.0)];
        plane(&fills).follows(&[(0.0, 0.0), (20.0, 0.0)])
    };
    assert!(along(2.8));
    assert!(!along(3.2));
}

#[test]
fn a_plane_under_less_than_half_of_a_short_track_does_not_follow_it() {
    // 4 mm track with 2.5 mm or 1.5 mm beside the copper: both below 3 mm.
    let fills = [rect(-1.0, -1.0, 1.5, 1.0)];
    assert!(!plane(&fills).follows(&[(0.0, 0.0), (4.0, 0.0)]));
    let fills = [rect(-1.0, -1.0, 2.5, 1.0)];
    assert!(plane(&fills).follows(&[(0.0, 0.0), (4.0, 0.0)]));
}
