// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Plane geometry in KiCad coordinates: mm, y down, angles in degrees, counter-clockwise on
//! screen.
//!
//! Trigonometry only through `lohuwika-math` (LoHuWiKa#009): the JSON must be byte-identical on
//! Windows and Linux (R5). `atan2` is built from `atan`, distances from `sqrt`, for the same
//! reason.

use lohuwika_math::{atan, cos, sin};

/// A point in mm.
pub type Pt = (f64, f64);

/// Rotate a footprint-local offset by the footprint angle, as KiCad does
/// (`x' = x cos a + y sin a`, `y' = -x sin a + y cos a`; checked against KiCad 10 `pcbnew`).
pub fn rotate((x, y): Pt, deg: f64) -> Pt {
    if deg == 0.0 {
        return (x, y);
    }
    let r = deg.to_radians();
    let (s, c) = (sin(r), cos(r));
    (x * c + y * s, -x * s + y * c)
}

/// Footprint-local point to board coordinates.
pub fn to_board(local: Pt, origin: Pt, deg: f64) -> Pt {
    let (x, y) = rotate(local, deg);
    (origin.0 + x, origin.1 + y)
}

/// Distance of two points.
pub fn dist(a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    (dx * dx + dy * dy).sqrt()
}

/// `atan2(y, x)` in (-pi, pi] from `lohuwika_math::atan`.
pub fn atan2(y: f64, x: f64) -> f64 {
    use std::f64::consts::{FRAC_PI_2, PI};
    if x > 0.0 {
        atan(y / x)
    } else if x < 0.0 {
        if y >= 0.0 {
            atan(y / x) + PI
        } else {
            atan(y / x) - PI
        }
    } else if y > 0.0 {
        FRAC_PI_2
    } else if y < 0.0 {
        -FRAC_PI_2
    } else {
        0.0
    }
}

/// Circle through three points: centre and radius. `None` when the points are on one line.
pub fn circle3(a: Pt, b: Pt, c: Pt) -> Option<(Pt, f64)> {
    let d = 2.0 * (a.0 * (b.1 - c.1) + b.0 * (c.1 - a.1) + c.0 * (a.1 - b.1));
    if d.abs() < 1e-12 {
        return None;
    }
    let sq = |p: Pt| p.0 * p.0 + p.1 * p.1;
    let ux = (sq(a) * (b.1 - c.1) + sq(b) * (c.1 - a.1) + sq(c) * (a.1 - b.1)) / d;
    let uy = (sq(a) * (c.0 - b.0) + sq(b) * (a.0 - c.0) + sq(c) * (b.0 - a.0)) / d;
    Some(((ux, uy), dist((ux, uy), a)))
}

/// Arc start, mid, end: centre, radius, start angle and signed sweep (radians, math sense).
/// `None` for a degenerate arc (points on one line).
fn arc_params(start: Pt, mid: Pt, end: Pt) -> Option<(Pt, f64, f64, f64)> {
    let (c, r) = circle3(start, mid, end)?;
    let ang = |p: Pt| atan2(p.1 - c.1, p.0 - c.0);
    let (a0, am, a1) = (ang(start), ang(mid), ang(end));
    let tau = std::f64::consts::TAU;
    let ccw = |from: f64, to: f64| (to - from).rem_euclid(tau);
    // Sweep direction: the one that passes the mid point.
    let sweep = if ccw(a0, am) <= ccw(a0, a1) {
        ccw(a0, a1)
    } else {
        -(tau - ccw(a0, a1))
    };
    Some((c, r, a0, sweep))
}

/// Length of an arc through start, mid, end. Degenerate arc: length of the straight path.
pub fn arc_length(start: Pt, mid: Pt, end: Pt) -> f64 {
    match arc_params(start, mid, end) {
        Some((_, r, _, sweep)) => r * sweep.abs(),
        None => dist(start, mid) + dist(mid, end),
    }
}

/// `n + 1` points along an arc, start and end included. Degenerate arc: start, mid, end.
pub fn arc_points(start: Pt, mid: Pt, end: Pt, n: usize) -> Vec<Pt> {
    let Some((c, r, a0, sweep)) = arc_params(start, mid, end) else {
        return vec![start, mid, end];
    };
    let mut out = vec![start];
    out.extend((1..n).map(|k| {
        let a = a0 + sweep * k as f64 / n as f64;
        (c.0 + r * cos(a), c.1 + r * sin(a))
    }));
    out.push(end);
    out
}

/// Nearest point to `p` on the segment `a`-`b`.
pub fn foot(p: Pt, a: Pt, b: Pt) -> Pt {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let square = dx * dx + dy * dy;
    if square == 0.0 {
        return a;
    }
    let t = ((p.0 - a.0) * dx + (p.1 - a.1) * dy) / square;
    let t = t.clamp(0.0, 1.0);
    (a.0 + t * dx, a.1 + t * dy)
}

/// Axis-aligned box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: Pt,
    pub max: Pt,
}

impl BBox {
    pub fn of(p: Pt) -> Self {
        Self { min: p, max: p }
    }

    pub fn add(&mut self, p: Pt) {
        self.min = (self.min.0.min(p.0), self.min.1.min(p.1));
        self.max = (self.max.0.max(p.0), self.max.1.max(p.1));
    }

    pub fn merge(&mut self, o: &BBox) {
        self.add(o.min);
        self.add(o.max);
    }

    pub fn width(&self) -> f64 {
        self.max.0 - self.min.0
    }

    pub fn height(&self) -> f64 {
        self.max.1 - self.min.1
    }
}

/// Box of an arc: end points plus every axis extreme inside the sweep.
pub fn arc_bbox(start: Pt, mid: Pt, end: Pt) -> BBox {
    let mut b = BBox::of(start);
    b.add(mid);
    b.add(end);
    if let Some((c, r, a0, sweep)) = arc_params(start, mid, end) {
        let half_pi = std::f64::consts::FRAC_PI_2;
        for k in 0..4 {
            let a = f64::from(k) * half_pi;
            let rel = if sweep >= 0.0 {
                (a - a0).rem_euclid(std::f64::consts::TAU)
            } else {
                (a0 - a).rem_euclid(std::f64::consts::TAU)
            };
            if rel <= sweep.abs() {
                b.add((c.0 + r * cos(a), c.1 + r * sin(a)));
            }
        }
    }
    b
}

/// Area of a simple polygon (shoelace), always positive.
pub fn polygon_area(pts: &[Pt]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (pts[i], pts[(i + 1) % n]);
        s += a.0 * b.1 - b.0 * a.1;
    }
    (s / 2.0).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn rotation_matches_kicad() {
        // KiCad 10 pcbnew: SOIC-8 at (10, 20), pad 1 local (-2.475, -1.905); 90 deg ->
        // (8.095, 22.475); 30 deg -> (6.904087, 19.587722).
        let p = to_board((-2.475, -1.905), (10.0, 20.0), 90.0);
        assert!(close(p.0, 8.095) && close(p.1, 22.475), "{p:?}");
        let p = to_board((-2.475, -1.905), (10.0, 20.0), 30.0);
        assert!(
            (p.0 - 6.904087).abs() < 1e-6 && (p.1 - 19.587722).abs() < 1e-6,
            "{p:?}"
        );
    }

    #[test]
    fn quarter_arc_length_and_box() {
        // Quarter circle r = 5 around (5, 15): start (5, 10), mid (1.464466, 11.464466), end (0, 15).
        let (s, m, e) = ((5.0, 10.0), (1.464_466_094, 11.464_466_094), (0.0, 15.0));
        assert!((arc_length(s, m, e) - 5.0 * std::f64::consts::FRAC_PI_2).abs() < 1e-6);
        let b = arc_bbox(s, m, e);
        assert!(
            close(b.min.0, 0.0)
                && close(b.min.1, 10.0)
                && close(b.max.0, 5.0)
                && close(b.max.1, 15.0)
        );
        // Half circle through the leftmost point: box includes x = 0.
        let b = arc_bbox((5.0, 10.0), (0.0, 15.0), (5.0, 20.0));
        assert!(close(b.min.0, 0.0) && close(b.max.1, 20.0), "{b:?}");
    }

    #[test]
    fn degenerate_arc_is_a_straight_path() {
        assert!(close(arc_length((0.0, 0.0), (1.0, 0.0), (3.0, 0.0)), 3.0));
        assert_eq!(circle3((0.0, 0.0), (1.0, 1.0), (2.0, 2.0)), None);
    }

    #[test]
    fn atan2_quadrants() {
        use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI};
        for (y, x, want) in [
            (1.0, 1.0, FRAC_PI_4),
            (1.0, -1.0, 3.0 * FRAC_PI_4),
            (-1.0, -1.0, -3.0 * FRAC_PI_4),
            (-1.0, 1.0, -FRAC_PI_4),
            (0.0, -1.0, PI),
            (1.0, 0.0, FRAC_PI_2),
            (-1.0, 0.0, -FRAC_PI_2),
            (0.0, 0.0, 0.0),
        ] {
            assert!((atan2(y, x) - want).abs() < 1e-15, "atan2({y}, {x})");
        }
    }

    #[test]
    fn polygon_areas() {
        let sq = [(1.0, 1.0), (39.0, 1.0), (39.0, 29.0), (1.0, 29.0)];
        assert!(close(polygon_area(&sq), 38.0 * 28.0));
        assert_eq!(polygon_area(&sq[..2]), 0.0);
    }
}
