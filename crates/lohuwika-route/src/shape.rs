// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Copper and obstacle shapes in board coordinates (mm, y down) and their signed distance:
//! `> 0` outside, `<= 0` inside or on the edge.

use lohuwika_layout::geom::{self, Pt};

/// A shape. Rotation as in KiCad: degrees, counter-clockwise on screen.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    /// Segment `a`-`b` grown by `r` (track, line, round pad of size 0).
    Capsule { a: Pt, b: Pt, r: f64 },
    /// Rectangle with half sizes `hw`, `hh`, corner radius `r` (`r` = half the short side:
    /// oval; `r` = 0: rect), turned by `rot` degrees around `c`.
    RoundRect {
        c: Pt,
        hw: f64,
        hh: f64,
        r: f64,
        rot: f64,
    },
    /// Filled simple polygon (zones, keepouts, copper polygons).
    Polygon { pts: Vec<Pt> },
}

/// Distance of `p` to segment `a`-`b`.
pub fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    geom::dist(p, (a.0 + t * dx, a.1 + t * dy))
}

/// Whether segments `a`-`b` and `c`-`d` cross or touch.
fn seg_cross(a: Pt, b: Pt, c: Pt, d: Pt) -> bool {
    let o = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let (d1, d2, d3, d4) = (o(c, d, a), o(c, d, b), o(a, b, c), o(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    seg_dist(a, c, d) == 0.0
        || seg_dist(b, c, d) == 0.0
        || seg_dist(c, a, b) == 0.0
        || seg_dist(d, a, b) == 0.0
}

/// Distance of two segments (0 when they cross).
pub fn seg_seg_dist(a: Pt, b: Pt, c: Pt, d: Pt) -> f64 {
    if seg_cross(a, b, c, d) {
        return 0.0;
    }
    seg_dist(a, c, d)
        .min(seg_dist(b, c, d))
        .min(seg_dist(c, a, b))
        .min(seg_dist(d, a, b))
}

/// Even-odd point in polygon test.
pub fn inside(p: Pt, pts: &[Pt]) -> bool {
    let mut inside = false;
    let n = pts.len();
    for k in 0..n {
        let (a, b) = (pts[k], pts[(k + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if p.0 < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Distance of `p` to the outline of a polygon.
pub fn edge_dist(p: Pt, pts: &[Pt]) -> f64 {
    let n = pts.len();
    (0..n)
        .map(|k| seg_dist(p, pts[k], pts[(k + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

impl Shape {
    /// Circle around `c`.
    pub fn disc(c: Pt, r: f64) -> Shape {
        Shape::Capsule { a: c, b: c, r }
    }

    /// Signed distance of `p`: outside `> 0`, inside `<= 0` (polygons: minus the distance to
    /// the outline).
    pub fn dist(&self, p: Pt) -> f64 {
        match self {
            Shape::Capsule { a, b, r } => seg_dist(p, *a, *b) - r,
            Shape::RoundRect { c, hw, hh, r, rot } => {
                let q = geom::rotate((p.0 - c.0, p.1 - c.1), -rot);
                let dx = q.0.abs() - (hw - r);
                let dy = q.1.abs() - (hh - r);
                let (ox, oy) = (dx.max(0.0), dy.max(0.0));
                let out = (ox * ox + oy * oy).sqrt();
                out + dx.max(dy).min(0.0) - r
            }
            Shape::Polygon { pts } => {
                let d = edge_dist(p, pts);
                if inside(p, pts) {
                    -d
                } else {
                    d
                }
            }
        }
    }

    /// Bounding box `(min, max)`.
    pub fn bbox(&self) -> (Pt, Pt) {
        match self {
            Shape::Capsule { a, b, r } => (
                (a.0.min(b.0) - r, a.1.min(b.1) - r),
                (a.0.max(b.0) + r, a.1.max(b.1) + r),
            ),
            Shape::RoundRect { c, hw, hh, rot, .. } => {
                let mut lo = (f64::INFINITY, f64::INFINITY);
                let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
                for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    let q = geom::to_board((sx * hw, sy * hh), *c, *rot);
                    lo = (lo.0.min(q.0), lo.1.min(q.1));
                    hi = (hi.0.max(q.0), hi.1.max(q.1));
                }
                (lo, hi)
            }
            Shape::Polygon { pts } => pts.iter().fold(
                (
                    (f64::INFINITY, f64::INFINITY),
                    (f64::NEG_INFINITY, f64::NEG_INFINITY),
                ),
                |(lo, hi), p| {
                    (
                        (lo.0.min(p.0), lo.1.min(p.1)),
                        (hi.0.max(p.0), hi.1.max(p.1)),
                    )
                },
            ),
        }
    }

    /// Distance between two shapes; 0 when they overlap. Capsule pairs are exact; other pairs
    /// use the outline (polygons, round rectangles sampled at their corners and arcs).
    pub fn dist_to(&self, o: &Shape) -> f64 {
        match (self, o) {
            (Shape::Capsule { a, b, r }, Shape::Capsule { a: c, b: d, r: s }) => {
                (seg_seg_dist(*a, *b, *c, *d) - r - s).max(0.0)
            }
            (Shape::Capsule { a, b, r }, other) | (other, Shape::Capsule { a, b, r }) => {
                (other.seg_dist(*a, *b) - r).max(0.0)
            }
            (x, y) => {
                let (px, py) = (x.outline(), y.outline());
                if px.iter().any(|p| y.dist(*p) <= 0.0) || py.iter().any(|p| x.dist(*p) <= 0.0) {
                    return 0.0;
                }
                let mut best = f64::INFINITY;
                for k in 0..px.len() {
                    let (a, b) = (px[k], px[(k + 1) % px.len()]);
                    for m in 0..py.len() {
                        let (c, d) = (py[m], py[(m + 1) % py.len()]);
                        best = best.min(seg_seg_dist(a, b, c, d));
                    }
                }
                best
            }
        }
    }

    /// Distance of segment `a`-`b` to the shape (0 when it touches or enters it).
    pub fn seg_dist(&self, a: Pt, b: Pt) -> f64 {
        match self {
            Shape::Capsule { a: c, b: d, r } => (seg_seg_dist(a, b, *c, *d) - r).max(0.0),
            Shape::RoundRect { c, hw, hh, r, rot } => {
                // Distance to the inner rectangle (shrunk by r) minus r.
                let inner = Shape::Polygon {
                    pts: [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                        .iter()
                        .map(|(sx, sy)| geom::to_board((sx * (hw - r), sy * (hh - r)), *c, *rot))
                        .collect(),
                };
                (inner.seg_dist(a, b) - r).max(0.0)
            }
            Shape::Polygon { pts } => {
                if inside(a, pts) || inside(b, pts) {
                    return 0.0;
                }
                let n = pts.len();
                (0..n)
                    .map(|k| seg_seg_dist(a, b, pts[k], pts[(k + 1) % n]))
                    .fold(f64::INFINITY, f64::min)
            }
        }
    }

    /// Outline points (round corners as 8 points per quarter).
    fn outline(&self) -> Vec<Pt> {
        match self {
            Shape::Polygon { pts } => pts.clone(),
            Shape::Capsule { a, b, r } => {
                let s = Shape::RoundRect {
                    c: ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
                    hw: geom::dist(*a, *b) / 2.0 + r,
                    hh: *r,
                    r: *r,
                    rot: -geom::atan2(b.1 - a.1, b.0 - a.0).to_degrees(),
                };
                s.outline()
            }
            Shape::RoundRect { c, hw, hh, r, rot } => {
                let mut v = Vec::new();
                let corners = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)];
                for (k, (sx, sy)) in corners.iter().enumerate() {
                    let cc = (sx * (hw - r), sy * (hh - r));
                    for s in 0..=8 {
                        let ang = (k as f64 + f64::from(s) / 8.0) * std::f64::consts::FRAC_PI_2;
                        let local = (
                            cc.0 + r * lohuwika_math::cos(ang),
                            cc.1 + r * lohuwika_math::sin(ang),
                        );
                        v.push(geom::to_board(local, *c, *rot));
                    }
                }
                v
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn capsule_and_round_rect_distances() {
        let c = Shape::Capsule {
            a: (0.0, 0.0),
            b: (10.0, 0.0),
            r: 0.5,
        };
        assert!(close(c.dist((5.0, 2.0)), 1.5));
        assert!(close(c.dist((-3.0, 4.0)), 4.5));
        assert!(c.dist((5.0, 0.2)) < 0.0);
        let r = Shape::RoundRect {
            c: (0.0, 0.0),
            hw: 2.0,
            hh: 1.0,
            r: 0.0,
            rot: 90.0,
        };
        // Turned by 90 degrees: 1 wide, 2 high.
        assert!(close(r.dist((3.0, 0.0)), 2.0));
        assert!(close(r.dist((0.0, 3.0)), 1.0));
        assert!(r.dist((0.5, 1.5)) < 0.0);
        let oval = Shape::RoundRect {
            c: (0.0, 0.0),
            hw: 2.0,
            hh: 1.0,
            r: 1.0,
            rot: 0.0,
        };
        // Corner region: distance to the arc centre (1, 0) minus 1.
        assert!(close(oval.dist((4.0, 4.0)), 5.0 - 1.0));
    }

    #[test]
    fn polygon_inside_outside_and_segments() {
        let sq = Shape::Polygon {
            pts: vec![(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)],
        };
        assert!(close(sq.dist((2.0, 1.0)), -1.0));
        assert!(close(sq.dist((6.0, 2.0)), 2.0));
        assert!(close(sq.seg_dist((5.0, -1.0), (5.0, 5.0)), 1.0));
        assert_eq!(sq.seg_dist((-1.0, 2.0), (5.0, 2.0)), 0.0);
        assert!(close(
            seg_seg_dist((0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)),
            1.0
        ));
        assert_eq!(
            seg_seg_dist((0.0, 0.0), (2.0, 2.0), (0.0, 2.0), (2.0, 0.0)),
            0.0
        );
    }

    #[test]
    fn shape_pairs() {
        let a = Shape::Capsule {
            a: (0.0, 0.0),
            b: (0.0, 10.0),
            r: 0.1,
        };
        let pad = Shape::RoundRect {
            c: (1.0, 5.0),
            hw: 0.3,
            hh: 0.5,
            r: 0.0,
            rot: 0.0,
        };
        assert!(close(a.dist_to(&pad), 0.6));
        let pad2 = Shape::RoundRect {
            c: (2.0, 5.0),
            hw: 0.3,
            hh: 0.5,
            r: 0.0,
            rot: 0.0,
        };
        assert!((pad.dist_to(&pad2) - 0.4).abs() < 1e-9);
        assert_eq!(pad.dist_to(&pad), 0.0);
    }
}
