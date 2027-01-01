// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Outlines of copper items: what lies under an area, and gaps that the grid closes. Two turns
//! with a gap below the cell size become one piece of copper on the grid; the inductance would be
//! far too small without any sign of it.

use crate::board::{Board, Pad, Zone};
use crate::dc::raster::{self, Grid, Raster, NONE};
use crate::geom::{self, BBox, Pt};

/// Longest straight piece of an arc track, mm.
const ARC_STEP: f64 = 0.05;
/// A gap whose two sides are joined by less than this many cells of edge is only a notch.
const NOTCH_CELLS: f64 = 10.0;
/// Gaps below this are rounding, mm.
const SAME: f64 = 1e-6;

/// Outline of one item on one layer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Outline {
    /// Line through the points with round ends and corners, and its half width.
    Line(Vec<Pt>, f64),
    Polygon(Vec<Pt>),
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shape {
    pub layer: String,
    pub outline: Outline,
    pub bounds: (Pt, Pt),
}

/// Where a cut enters or leaves a shape: place along the cut, index of the shape and way along
/// its outline or middle line.
#[derive(Clone, Copy, Debug)]
struct End {
    at: f64,
    shape: usize,
    way: f64,
}

/// Distance of two straight pieces; 0 when they cross.
fn pieces_distance(a: (Pt, Pt), b: (Pt, Pt)) -> f64 {
    let side = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    if side(a.0, a.1, b.0) * side(a.0, a.1, b.1) < 0.0
        && side(b.0, b.1, a.0) * side(b.0, b.1, a.1) < 0.0
    {
        return 0.0;
    }
    [
        raster::seg_dist(a.0, b.0, b.1),
        raster::seg_dist(a.1, b.0, b.1),
        raster::seg_dist(b.0, a.0, a.1),
        raster::seg_dist(b.1, a.0, a.1),
    ]
    .into_iter()
    .fold(f64::INFINITY, f64::min)
}

/// Sum of the lengths of the pieces before each point.
fn ways(points: &[Pt]) -> Vec<f64> {
    let mut sum = 0.0;
    let mut out = vec![0.0];
    for p in points.windows(2) {
        sum += geom::dist(p[0], p[1]);
        out.push(sum);
    }
    out
}

impl Shape {
    fn new(layer: &str, outline: Outline) -> Option<Self> {
        let (points, r) = match &outline {
            Outline::Line(p, r) => (p, *r),
            Outline::Polygon(p) => (p, 0.0),
        };
        if points.is_empty() {
            return None;
        }
        let (lo, hi) = raster::bounds(points);
        let bounds = ((lo.0 - r, lo.1 - r), (hi.0 + r, hi.1 + r));
        Some(Self {
            layer: layer.to_owned(),
            outline,
            bounds,
        })
    }

    pub fn pieces(&self) -> Vec<(Pt, Pt)> {
        match &self.outline {
            Outline::Line(p, _) if p.len() == 1 => vec![(p[0], p[0])],
            Outline::Line(p, _) => p.windows(2).map(|w| (w[0], w[1])).collect(),
            Outline::Polygon(p) => (0..p.len()).map(|k| (p[k], p[(k + 1) % p.len()])).collect(),
        }
    }

    fn radius(&self) -> f64 {
        match self.outline {
            Outline::Line(_, r) => r,
            Outline::Polygon(_) => 0.0,
        }
    }

    pub fn contains(&self, p: Pt) -> bool {
        let (lo, hi) = self.bounds;
        if p.0 < lo.0 || p.0 > hi.0 || p.1 < lo.1 || p.1 > hi.1 {
            return false;
        }
        match &self.outline {
            Outline::Line(..) => {
                let near = |s: &(Pt, Pt)| raster::seg_dist(p, s.0, s.1) <= self.radius();
                self.pieces().iter().any(near)
            }
            Outline::Polygon(pts) => raster::in_polygon(pts, p),
        }
    }

    /// Both have common copper or touch. The layer does not count.
    pub fn touches(&self, other: &Shape) -> bool {
        let ((alo, ahi), (blo, bhi)) = (self.bounds, other.bounds);
        if alo.0 > bhi.0 + SAME
            || blo.0 > ahi.0 + SAME
            || alo.1 > bhi.1 + SAME
            || blo.1 > ahi.1 + SAME
        {
            return false;
        }
        let reach = self.radius() + other.radius() + SAME;
        let (a, b) = (self.pieces(), other.pieces());
        self.contains(b[0].0)
            || other.contains(a[0].0)
            || a.iter()
                .any(|p| b.iter().any(|q| pieces_distance(*p, *q) <= reach))
    }

    /// Copper of this shape on the line `cross` = `at` (`cross` is y, or x with `swap`), as
    /// pairs of ends along the line.
    fn cut(&self, at: f64, swap: bool, shape: usize, out: &mut Vec<(End, End)>) {
        let turn = |p: Pt| if swap { (p.1, p.0) } else { p };
        let (lo, hi) = (turn(self.bounds.0), turn(self.bounds.1));
        if at < lo.1 || at > hi.1 {
            return;
        }
        let end = |at: f64, way: f64| End { at, shape, way };
        match &self.outline {
            Outline::Line(points, r) => {
                let points: Vec<Pt> = points.iter().map(|p| turn(*p)).collect();
                let way = ways(&points);
                for (k, (a, b)) in self.pieces().into_iter().enumerate() {
                    let (a, b) = (turn(a), turn(b));
                    let mut range = (f64::INFINITY, f64::NEG_INFINITY);
                    let mut add = |x: f64| range = (range.0.min(x), range.1.max(x));
                    for c in [a, b] {
                        let left = r * r - (at - c.1) * (at - c.1);
                        if left >= 0.0 {
                            add(c.0 - left.sqrt());
                            add(c.0 + left.sqrt());
                        }
                    }
                    let length = geom::dist(a, b);
                    if length > 0.0 {
                        let n = (-(b.1 - a.1) / length * r, (b.0 - a.0) / length * r);
                        let corners = [
                            (a.0 + n.0, a.1 + n.1),
                            (b.0 + n.0, b.1 + n.1),
                            (b.0 - n.0, b.1 - n.1),
                            (a.0 - n.0, a.1 - n.1),
                        ];
                        for i in 0..4 {
                            let (p, q) = (corners[i], corners[(i + 1) % 4]);
                            if (p.1 > at) != (q.1 > at) {
                                add(p.0 + (q.0 - p.0) * (at - p.1) / (q.1 - p.1));
                            }
                        }
                    }
                    if range.0 <= range.1 {
                        let middle = way[k] + length / 2.0;
                        out.push((end(range.0, middle), end(range.1, middle)));
                    }
                }
            }
            Outline::Polygon(points) => {
                let mut ends = Vec::new();
                let mut way = 0.0;
                for k in 0..points.len() {
                    let (p, q) = (turn(points[k]), turn(points[(k + 1) % points.len()]));
                    if (p.1 > at) != (q.1 > at) {
                        let f = (at - p.1) / (q.1 - p.1);
                        let along = way + f * geom::dist(p, q);
                        ends.push(end(p.0 + (q.0 - p.0) * f, along));
                    }
                    way += geom::dist(p, q);
                }
                ends.sort_by(|a, b| a.at.total_cmp(&b.at));
                out.extend(ends.chunks_exact(2).map(|e| (e[0], e[1])));
            }
        }
    }

    /// Way from one place to another along the outline or the middle line.
    fn way_between(&self, a: f64, b: f64) -> f64 {
        let direct = (a - b).abs();
        match &self.outline {
            Outline::Line(..) => direct,
            Outline::Polygon(p) => {
                let around: f64 = (0..p.len())
                    .map(|k| geom::dist(p[k], p[(k + 1) % p.len()]))
                    .sum();
                direct.min(around - direct)
            }
        }
    }
}

/// The outline of a pad as the grid sees it (corners as [`raster::in_pad`]).
fn pad_outline(p: &Pad) -> Outline {
    let (w, h) = (p.size.0 / 2.0, p.size.1 / 2.0);
    match p.shape.as_str() {
        "circle" => Outline::Line(vec![p.pos], w),
        "oval" => {
            let r = w.min(h);
            let ends = [(-(w - r), -(h - r)), (w - r, h - r)];
            let ends = ends.map(|e| geom::to_board(e, p.pos, p.rotation));
            Outline::Line(ends.to_vec(), r)
        }
        _ => Outline::Polygon(p.corners().to_vec()),
    }
}

/// Outlines of a copper zone: its fills, or its outline as long as it is not filled.
pub(crate) fn zone_shapes(z: &Zone, layers: &[String]) -> Vec<Shape> {
    if z.rule_area {
        return Vec::new();
    }
    let polygon = |layer: &str, p: &Vec<Pt>| {
        let enough = p.len() >= 3;
        enough.then(|| Shape::new(layer, Outline::Polygon(p.clone())))?
    };
    if !z.fills.is_empty() {
        let fills = z.fills.iter();
        return fills.filter_map(|(l, p)| polygon(l, p)).collect();
    }
    let on = layers.iter().filter(|l| on_layer(&z.layers, l));
    on.filter_map(|l| polygon(l, &z.outline)).collect()
}

/// Whether `names` (`F.Cu`, `*.Cu`, `F&B.Cu`) mean `layer`.
fn on_layer(names: &[String], layer: &str) -> bool {
    names.iter().any(|n| match n.as_str() {
        "*.Cu" => true,
        "F&B.Cu" => layer == "F.Cu" || layer == "B.Cu",
        n => n == layer,
    })
}

/// Outlines of all copper of `board` with their nets.
pub(crate) fn shapes(board: &Board, layers: &[String]) -> Vec<(Option<String>, Shape)> {
    let mut out = Vec::new();
    for t in &board.tracks {
        let points = raster::track_pieces(t.start, t.mid, t.end, ARC_STEP);
        let shape = Shape::new(&t.layer, Outline::Line(points, t.width / 2.0));
        out.extend(shape.map(|s| (t.net.clone(), s)));
    }
    for v in &board.vias {
        let place = |l: &String| layers.iter().position(|x| x == l);
        let ends: Vec<usize> = match v.layers.first() {
            Some(l) if l == "*.Cu" => vec![0, layers.len() - 1],
            _ => v.layers.iter().filter_map(place).collect(),
        };
        if let (Some(a), Some(b)) = (ends.iter().min(), ends.iter().max()) {
            for l in &layers[*a..=*b] {
                let shape = Shape::new(l, Outline::Line(vec![v.pos], v.size / 2.0));
                out.extend(shape.map(|s| (v.net.clone(), s)));
            }
        }
    }
    let pads = board.footprints.iter().flat_map(|f| &f.pads);
    for p in pads.filter(|p| p.is_copper()) {
        for l in layers.iter().filter(|l| on_layer(&p.layers, l)) {
            out.extend(Shape::new(l, pad_outline(p)).map(|s| (p.net.clone(), s)));
        }
    }
    for z in &board.zones {
        out.extend(
            zone_shapes(z, layers)
                .into_iter()
                .map(|s| (z.net.clone(), s)),
        );
    }
    out
}

/// The nets of the shapes that touch the box from `a` to `b` on `layer`, sorted.
pub(super) fn nets_under(
    shapes: &[(Option<String>, Shape)],
    layer: &str,
    a: Pt,
    b: Pt,
) -> Vec<String> {
    let mut area = BBox::of(a);
    area.add(b);
    let ((x0, y0), (x1, y1)) = (area.min, area.max);
    let corners = vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let Some(area) = Shape::new(layer, Outline::Polygon(corners)) else {
        return Vec::new();
    };
    let under = shapes
        .iter()
        .filter(|(_, s)| s.layer == layer && s.touches(&area));
    let mut nets: Vec<String> = under.map(|(n, _)| n.clone().unwrap_or_default()).collect();
    nets.sort();
    nets.dedup();
    nets
}

/// A gap that the grid closes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Closed {
    pub width: f64,
    pub layer: usize,
    pub at: Pt,
}

/// What the user can do about `gap`.
pub(crate) fn closes(g: &Grid, gap: &Closed) -> String {
    format!(
        "grid_mm {} closes a gap of {:.3} mm in the copper on {} at ({:.2}, {:.2}); lower grid_mm",
        g.h, gap.width, g.layers[gap.layer], gap.at.0, gap.at.1
    )
}

/// The first gap between copper of `shapes` (one net) that the raster closes although nothing
/// near joins its two sides. `counts`: whether a cell matters (carries current).
pub(crate) fn closed_gap(
    r: &Raster,
    shapes: &[&Shape],
    counts: &dyn Fn(usize) -> bool,
) -> Option<Closed> {
    let g = &r.grid;
    for (l, layer) in g.layers.iter().enumerate() {
        let own: Vec<&Shape> = shapes
            .iter()
            .copied()
            .filter(|s| s.layer == *layer)
            .collect();
        for swap in [false, true] {
            let (lines, along) = if swap { (g.nx, g.ny) } else { (g.ny, g.nx) };
            let (o_line, o_along) = if swap {
                g.origin
            } else {
                (g.origin.1, g.origin.0)
            };
            let start = o_along;
            for line in 0..lines {
                let at = o_line + (line as f64 + 0.5) * g.h;
                let mut cuts = Vec::new();
                for (k, s) in own.iter().enumerate() {
                    s.cut(at, swap, k, &mut cuts);
                }
                cuts.sort_by(|a, b| a.0.at.total_cmp(&b.0.at));
                let cell = |x: f64| ((x - start) / g.h).floor();
                let mut last: Option<End> = None;
                for (from, to) in cuts {
                    if let Some(end) = last.filter(|e| from.at > e.at + SAME) {
                        let (first, after) = (cell(end.at), cell(from.at));
                        if first >= 0.0 && after < along as f64 {
                            let mut cells = (first as usize..=after as usize).map(|k| {
                                let (ix, iy) = if swap { (line, k) } else { (k, line) };
                                g.index(l, ix, iy)
                            });
                            let joined = cells.clone().all(|c| r.net[c] != NONE);
                            if joined && cells.any(counts) && apart(&own, end, from, g.h) {
                                let x = (end.at + from.at) / 2.0;
                                return Some(Closed {
                                    width: from.at - end.at,
                                    layer: l,
                                    at: if swap { (at, x) } else { (x, at) },
                                });
                            }
                        }
                    }
                    if last.map_or(true, |e| to.at > e.at) {
                        last = Some(to);
                    }
                }
            }
        }
    }
    None
}

/// Nothing near joins the two sides of the gap from `a` to `b`.
fn apart(shapes: &[&Shape], a: End, b: End, h: f64) -> bool {
    if a.shape == b.shape {
        let way = shapes[a.shape].way_between(a.way, b.way);
        let width = 2.0 * shapes[a.shape].radius();
        return way > NOTCH_CELLS * h + width;
    }
    !shapes[a.shape].touches(shapes[b.shape])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(a: Pt, b: Pt, half: f64) -> Shape {
        Shape::new("F.Cu", Outline::Line(vec![a, b], half)).expect("valid")
    }

    fn square(x: f64, side: f64) -> Shape {
        let pts = vec![(x, 0.0), (x + side, 0.0), (x + side, side), (x, side)];
        Shape::new("F.Cu", Outline::Polygon(pts)).expect("valid")
    }

    #[test]
    fn a_line_has_round_ends() {
        let s = line((0.0, 0.0), (2.0, 0.0), 0.5);
        // (2.3, 0.4) is 0.5 from the end; (2.4, 0.4) is 0.57, inside the box of the line only.
        assert!(s.contains((2.3, 0.4)));
        assert!(!s.contains((2.4, 0.4)));
    }

    #[test]
    fn two_lines_touch_up_to_the_sum_of_their_half_widths() {
        let a = line((0.0, 0.0), (2.0, 0.0), 0.5);
        // Diagonal lines, so that the boxes overlap and the distance decides.
        let d = line((0.0, 0.0), (2.0, 2.0), 0.5);
        // The same line moved by `gap` at a right angle to it.
        let beside = |gap: f64| {
            let u = gap / 2.0_f64.sqrt();
            line((-u, u), (2.0 - u, 2.0 + u), 0.3)
        };
        assert!(d.touches(&beside(0.8)));
        assert!(!d.touches(&beside(0.801)));
        // Crossing lines.
        assert!(a.touches(&line((1.0, -1.0), (1.0, 1.0), 0.0)));
    }

    #[test]
    fn a_shape_inside_a_polygon_touches_it() {
        let outer = square(0.0, 4.0);
        let inner = line((1.0, 1.0), (2.0, 1.0), 0.1);
        assert!(outer.touches(&inner));
        assert!(inner.touches(&outer));
        assert!(!outer.touches(&square(4.001, 1.0)));
    }

    #[test]
    fn an_empty_outline_is_no_shape() {
        assert_eq!(Shape::new("F.Cu", Outline::Line(Vec::new(), 1.0)), None);
    }

    /// Places of the copper on the line `cross` = `at`.
    fn cut(s: &Shape, at: f64, swap: bool) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        s.cut(at, swap, 0, &mut out);
        out.iter().map(|(a, b)| (a.at, b.at)).collect()
    }

    #[test]
    fn a_cut_gives_the_ends_of_the_copper_along_it() {
        // Line along x with half width 0.5: at y = 0 from -0.5 to 2.5, at y = 0.3 the round ends
        // reach sqrt(0.25 - 0.09) = 0.4.
        let s = line((0.0, 0.0), (2.0, 0.0), 0.5);
        assert_eq!(cut(&s, 0.0, false), [(-0.5, 2.5)]);
        let c = cut(&s, 0.3, false);
        assert!(
            (c[0].0 + 0.4).abs() < 1e-12 && (c[0].1 - 2.4).abs() < 1e-12,
            "{c:?}"
        );
        // Across at x = 1.
        assert_eq!(cut(&s, 1.0, true), [(-0.5, 0.5)]);
        assert!(cut(&s, 0.6, false).is_empty());
    }

    #[test]
    fn a_u_shaped_polygon_is_cut_into_two_pieces() {
        let pts = [(0.0, 0.0), (1.0, 0.0), (1.0, 2.0), (2.0, 2.0)];
        let pts = pts.into_iter();
        let rest = [(2.0, 0.0), (3.0, 0.0), (3.0, 3.0), (0.0, 3.0)];
        let u = Shape::new("F.Cu", Outline::Polygon(pts.chain(rest).collect())).expect("valid");
        assert_eq!(cut(&u, 1.0, false), [(0.0, 1.0), (2.0, 3.0)]);
        assert_eq!(cut(&u, 2.5, false), [(0.0, 3.0)]);
    }

    #[test]
    fn the_way_around_a_polygon_takes_the_shorter_side() {
        // Perimeter 4: from 0.5 to 3.5 is 3 one way and 1 the other.
        assert_eq!(square(0.0, 1.0).way_between(0.5, 3.5), 1.0);
        assert_eq!(line((0.0, 0.0), (9.0, 0.0), 0.1).way_between(0.5, 3.5), 3.0);
    }

    #[test]
    fn an_oval_pad_is_a_line_between_its_round_ends() {
        let pad = |shape: &str| Pad {
            number: "1".to_owned(),
            net: None,
            kind: "smd".to_owned(),
            shape: shape.to_owned(),
            size: (3.0, 1.0),
            pos: (10.0, 5.0),
            rotation: 0.0,
            layers: Vec::new(),
            drill: None,
        };
        // Half width 0.5, ends 1.5 - 0.5 = 1 from the centre.
        let oval = Outline::Line(vec![(9.0, 5.0), (11.0, 5.0)], 0.5);
        assert_eq!(pad_outline(&pad("oval")), oval);
        assert_eq!(
            pad_outline(&pad("circle")),
            Outline::Line(vec![(10.0, 5.0)], 1.5)
        );
        assert!(matches!(pad_outline(&pad("roundrect")), Outline::Polygon(p) if p.len() == 4));
    }

    #[test]
    fn a_box_names_each_net_under_it_once() {
        let at = |net: Option<&str>, x: f64| (net.map(str::to_owned), square(x, 1.0));
        let shapes = [
            at(Some("B"), 0.0),
            at(Some("A"), 0.5),
            at(Some("B"), 1.0),
            at(None, 9.0),
        ];
        // The box may be given by any two opposite corners.
        assert_eq!(
            nets_under(&shapes, "F.Cu", (2.0, 1.0), (0.0, 0.0)),
            ["A", "B"]
        );
        assert_eq!(nets_under(&shapes, "F.Cu", (9.5, 0.5), (9.6, 0.6)), [""]);
        assert!(nets_under(&shapes, "B.Cu", (0.0, 0.0), (10.0, 1.0)).is_empty());
    }
}
