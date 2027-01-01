// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `dc` against exact solutions of the Laplace equation in a flat conductor.
//!
//! All values are in "squares": R / Rs with the sheet resistance Rs = ρ/t. Electrodes are
//! source and sink areas (ideal conductors); their edge is the face of their last cell.
//! Expected values come from the formulas here, never from the program.

use std::f64::consts::{LN_2, PI};

use lohuwika_layout::board::{Board, Footprint, Layer, Pad, Side, Zone};
use lohuwika_layout::config::{DcConfig, DcPlace, DcPort};
use lohuwika_layout::dc;
use lohuwika_layout::geom::{BBox, Pt};
use lohuwika_math::ln;

/// Sheet resistance of 35 um copper in ohm: ρ/t = 1 / (5.96e7 S/m · 35e-6 m).
const RS: f64 = 1.0 / (5.96e7 * 35e-6);

/// Length of the electrode areas at the ends of the arms, mm.
const E: f64 = 1.0;

/// One-layer board (35 um by default) with one filled zone and the given footprints.
fn board(poly: &[Pt], footprints: Vec<Footprint>) -> Board {
    let mut outline = BBox::of(poly[0]);
    for p in poly {
        outline.add(*p);
    }
    Board {
        stackup: Vec::new(),
        version: 20_260_206,
        layers: vec![Layer {
            name: "F.Cu".into(),
            kind: "signal".into(),
            thickness_mm: None,
        }],
        thickness_mm: Some(1.6),
        footprints,
        tracks: Vec::new(),
        vias: Vec::new(),
        zones: vec![Zone {
            net: Some("S".into()),
            layers: vec!["F.Cu".into()],
            outline: poly.to_vec(),
            rule_area: false,
            fills: vec![("F.Cu".into(), poly.to_vec())],
        }],
        outline: Some(outline),
    }
}

fn port(name: String, place: DcPlace, current: Option<f64>) -> DcPort {
    DcPort {
        name,
        place,
        current,
        voltage: None,
        resistance: None,
        line: 1,
    }
}

fn area(name: String, from: Pt, to: Pt, current: Option<f64>) -> DcPort {
    let place = DcPlace::Area {
        layer: "F.Cu".into(),
        from,
        to,
    };
    port(name, place, current)
}

/// R / Rs from 1 A of `source` to the sinks, all held at 0 V.
fn squares(b: &Board, h: f64, source: DcPort, sinks: Vec<DcPort>) -> f64 {
    let c = DcConfig {
        grid_mm: h,
        sources: vec![source],
        sinks,
        ..DcConfig::default()
    };
    let s = dc::solve(b, &c, None).expect("dc solve");
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let p = s.ports.iter().find(|p| p.source).expect("source");
    p.voltage_v / p.current_a / RS
}

/// Relative error of `got`.
fn error(got: f64, exact: f64) -> f64 {
    (got / exact - 1.0).abs()
}

// 1. Rectangle of length l (between the electrodes) and width w, current over the full
// width: the potential is linear, R = ρ·l/(w·t) = Rs · l/w. A square has R = Rs at any size.
// Finite volumes are exact for a linear potential, so only round-off remains (CG residual
// 1e-13). Largest measured error 4.4e-14: limit 1e-11.
fn rectangle(l: f64, w: f64) -> f64 {
    let x = l + 2.0 * E;
    let b = board(&[(0.0, 0.0), (x, 0.0), (x, w), (0.0, w)], Vec::new());
    let source = area("in".into(), (0.0, 0.0), (E, w), Some(1.0));
    let sink = area("out".into(), (x - E, 0.0), (x, w), None);
    squares(&b, 0.25, source, vec![sink])
}

#[test]
fn a_square_has_rho_over_t_at_every_size() {
    for a in [2.0, 5.0, 20.0] {
        let got = rectangle(a, a);
        assert!(error(got, 1.0) < 1e-11, "{a} mm: {got}");
    }
}

#[test]
fn a_rectangle_counts_length_over_width_squares() {
    for (l, w) in [(15.0, 5.0), (5.0, 20.0), (20.0, 2.0)] {
        let got = rectangle(l, w);
        assert!(error(got, l / w) < 1e-11, "{l} x {w}: {got}");
    }
}

// 2. Right-angle bend of two arms of width w, lengths a, b from the inner corner.
// Schwarz-Christoffel: the upper half plane z is mapped onto the L with the arm ends at
// z = 0 and ∞, the outer corner at -1 and the inner corner at 1:
//   f'(z) = (w/π) · sqrt((z-1)/(z+1)) / z. With t = sqrt((z-1)/(z+1)):
//   f = (w/π) · [ln((1+t)/(1-t)) - 2·atan t].
// Far in the arms: a = (w/π)(ln R + ln 2 - π/2), b = (w/π)(ln(1/r) + ln 2 - π/2).
// Complex potential (Rs/π)·ln z, so R = (Rs/π)·ln(R/r) = Rs·(a/w + b/w + 1 - 2·ln2/π):
// the corner square counts 0.5587. The higher modes of an arm fall off as e^(-2π·a/w).
fn corner_exact() -> f64 {
    1.0 - 2.0 * LN_2 / PI
}

/// The corner square of a bend with w = 4 mm and arms of `n` widths, on a grid of `h` mm.
fn corner(n: f64, h: f64) -> f64 {
    let w = 4.0;
    let l = n * w;
    let x = w + l + E;
    let b = board(
        &[(0.0, 0.0), (x, 0.0), (x, w), (w, w), (w, x), (0.0, x)],
        Vec::new(),
    );
    let source = area("in".into(), (x - E, 0.0), (x, w), Some(1.0));
    let sink = area("out".into(), (0.0, x - E), (w, x), None);
    squares(&b, h, source, vec![sink]) - 2.0 * n
}

#[test]
fn the_arms_of_the_bend_are_long_enough() {
    // e^(-2π·4) = 1e-11: longer arms do not change the corner square (measured 1.5e-12).
    let (short, long) = (corner(4.0, 0.5), corner(6.0, 0.5));
    assert!((short - long).abs() < 1e-10, "{short} {long}");
}

/// Errors on grids `h`, `h/2`, `h/4` fall with order 4/3: the field at a reflex corner of
/// 270 degrees goes as r^(-1/3), so the error of the resistance goes as h^(2·2/3).
fn converges_with_order_4_3(e: [f64; 3]) {
    for k in 0..2 {
        let order = ln(e[k] / e[k + 1]) / LN_2;
        assert!((order - 4.0 / 3.0).abs() < 0.05, "{e:?}: order {order}");
    }
}

#[test]
fn a_bend_counts_0_559_squares_and_converges() {
    // w/h = 8, 16, 32. Measured: errors of the corner square 3.93e-2, 1.533e-2, 6.02e-3
    // (relative), order 1.36, 1.35. The result is deterministic: the limits are these values,
    // rounded up by 2 % at most. A separate vertex-centred grid with Richardson
    // extrapolation also gives the corner square 0.5587.
    let e = [0.5, 0.25, 0.125].map(|h| error(corner(4.0, h), corner_exact()));
    for (e, limit) in e.iter().zip([4.0e-2, 1.55e-2, 6.1e-3]) {
        assert!(*e < limit, "{e} >= {limit}");
    }
    converges_with_order_4_3(e);
}

// 3. Ring between the radii ri (source) and ra (sink), radial current:
// R = ∫ρ dr / (2π·r·t) = Rs/(2π) · ln(ra/ri).
// The inner electrode is a round pad. The outer one is everything beyond ra: two areas per
// cell row, all at 0 V. Both circles are staircases, so the error falls about as h but
// unevenly.
fn ring(h: f64) -> f64 {
    let (ri, ra, c) = (2.0, 10.0, 11.0);
    let x = 2.0 * c;
    let pad = Footprint {
        reference: "J1".into(),
        value: String::new(),
        lib_id: String::new(),
        net_ties: Vec::new(),
        pos: (c, c),
        rotation: 0.0,
        side: Side::Front,
        pads: vec![Pad {
            number: "1".into(),
            net: Some("S".into()),
            kind: "smd".into(),
            shape: "circle".into(),
            size: (2.0 * ri, 2.0 * ri),
            pos: (c, c),
            rotation: 0.0,
            layers: vec!["F.Cu".into()],
            drill: None,
        }],
    };
    let b = board(&[(0.0, 0.0), (x, 0.0), (x, x), (0.0, x)], vec![pad]);
    let mut sinks = Vec::new();
    for row in 0..(x / h).round() as usize {
        let y = (row as f64 + 0.5) * h;
        let dy: f64 = y - c;
        let spans = if dy.abs() < ra {
            let half = (ra * ra - dy * dy).sqrt();
            vec![(0.0, c - half), (c + half, x)]
        } else {
            vec![(0.0, x)]
        };
        for (k, (x0, x1)) in spans.into_iter().enumerate() {
            let from = (x0, y - h / 4.0);
            sinks.push(area(format!("r{row}.{k}"), from, (x1, y + h / 4.0), None));
        }
    }
    let source = port("in".into(), DcPlace::Pad("J1.1".into()), Some(1.0));
    squares(&b, h, source, sinks)
}

#[test]
fn a_ring_has_ln_of_the_radii_over_2_pi_and_converges() {
    // ri/h = 8, 16, 32. Measured: errors 1.377e-2, 5.03e-3, 2.30e-3, order 1.45 and 1.13.
    // Limits: these, rounded up by 2 % at most.
    let exact = ln(10.0 / 2.0) / (2.0 * PI);
    let e = [0.25, 0.125, 0.0625].map(|h| error(ring(h), exact));
    for (e, limit) in e.iter().zip([1.4e-2, 5.1e-3, 2.33e-3]) {
        assert!(*e < limit, "{e} >= {limit}");
    }
    assert!(e[1] < e[0] && e[2] < e[1], "{e:?}");
}

// 4. Step from width w1 to w2 = α·w1, one edge straight. Schwarz-Christoffel with the ends
// at z = 0 (narrow) and ∞ (wide), the step corners at 1 and b = 1/α²:
//   f'(z) = (w1/π) · sqrt((z-1)/(z-b)) / z. With s = sqrt((z-1)/(z-b)):
//   f = (w1/π) · [α·ln((α-s)/(α+s)) + ln((1+s)/(1-s))].
// With the lengths l1, l2 from the step plane: R/Rs = l1/w1 + l2/w2 + excess,
//   excess = (1/π) · [(α + 1/α)·ln((1+α)/(1-α)) + 2·ln((1-α²)/(4α))].
// A step in the middle of the strip is two such halves in parallel.
fn step_exact(alpha: f64) -> f64 {
    let a = alpha;
    ((a + 1.0 / a) * ln((1.0 + a) / (1.0 - a)) + 2.0 * ln((1.0 - a * a) / (4.0 * a))) / PI
}

/// The excess of the step from 8 mm to 8·α mm; `centred`: narrow arm in the middle.
fn step(alpha: f64, centred: bool, h: f64) -> f64 {
    let (w1, w2) = (8.0, 8.0 * alpha);
    // Arms of 4 widths: the end effects are e^(-2π·4) = 1e-11.
    let (l1, l2) = (4.0 * w1, 4.0 * w2);
    let (xs, x) = (E + l1, E + l1 + l2 + E);
    let y0 = if centred { (w1 - w2) / 2.0 } else { 0.0 };
    let y1 = y0 + w2;
    let mut poly = vec![(0.0, 0.0), (xs, 0.0), (xs, y0), (x, y0)];
    poly.extend([(x, y1), (xs, y1), (xs, w1), (0.0, w1)]);
    poly.dedup();
    let b = board(&poly, Vec::new());
    let source = area("in".into(), (0.0, 0.0), (E, w1), Some(1.0));
    let sink = area("out".into(), (x - E, y0), (x, y1), None);
    squares(&b, h, source, vec![sink]) - l1 / w1 - l2 / w2
}

#[test]
fn a_width_step_matches_the_conformal_map_and_converges() {
    // α = 1/2: excess 0.2498, w2/h = 8, 16, 32. Measured errors of the excess 4.44e-2,
    // 1.753e-2, 6.93e-3, order 1.34. α = 1/4: excess 0.6500, w2/h = 16, error 7.80e-3.
    // Limits: these, rounded up by 2 % at most.
    let exact = step_exact(0.5);
    let e = [0.5, 0.25, 0.125].map(|h| error(step(0.5, false, h), exact));
    for (e, limit) in e.iter().zip([4.5e-2, 1.78e-2, 7.0e-3]) {
        assert!(*e < limit, "{e} >= {limit}");
    }
    converges_with_order_4_3(e);
    let narrow = error(step(0.25, false, 0.125), step_exact(0.25));
    assert!(narrow < 7.9e-3, "{narrow}");
}

#[test]
fn a_centred_step_is_two_halves_in_parallel() {
    // Widths 8 and 4 mm: each half is a step 4 to 2 mm. R = R_half / 2, so the excess of
    // the whole strip is half of that of one half. Measured error 1.753e-2 (as α = 1/2 at
    // w2/h = 16).
    let got = step(0.5, true, 0.125);
    let exact = step_exact(0.5) / 2.0;
    assert!(error(got, exact) < 1.78e-2, "{got} vs {exact}");
}
