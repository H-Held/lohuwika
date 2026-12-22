// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Copper on a square grid (LoHuWiKa#036 R1): one cell per `grid_mm` and copper layer. A cell
//! is copper when its centre lies in a pad, via land, track or zone fill. Every copper cell
//! belongs to one net; cells of different nets never conduct.

use std::collections::BTreeMap;

use lohuwika_math::{cos, sin};

use crate::board::{Board, Pad};
use crate::geom::{self, Pt};

/// No copper / no group.
pub const NONE: u32 = u32::MAX;

/// The grid: cell `(l, iy, ix)` has index `(l * ny + iy) * nx + ix` and its centre at
/// `origin + ((ix + 0.5) * h, (iy + 0.5) * h)`. Units mm.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub origin: Pt,
    pub h: f64,
    pub nx: usize,
    pub ny: usize,
    /// Copper layers in physical order (F.Cu, In1.Cu, ..., B.Cu).
    pub layers: Vec<String>,
    /// Copper thickness per layer in mm.
    pub thickness_mm: Vec<f64>,
}

impl Grid {
    pub fn cells(&self) -> usize {
        self.nx * self.ny * self.layers.len()
    }

    pub fn index(&self, l: usize, ix: usize, iy: usize) -> usize {
        (l * self.ny + iy) * self.nx + ix
    }

    /// `(layer, ix, iy)` of a cell index.
    pub fn split(&self, c: usize) -> (usize, usize, usize) {
        let per = self.nx * self.ny;
        let r = c % per;
        (c / per, r % self.nx, r / self.nx)
    }

    pub fn centre(&self, ix: usize, iy: usize) -> Pt {
        (
            self.origin.0 + (ix as f64 + 0.5) * self.h,
            self.origin.1 + (iy as f64 + 0.5) * self.h,
        )
    }

    pub fn layer(&self, name: &str) -> Option<usize> {
        self.layers.iter().position(|l| l == name)
    }

    /// Cell column and row that contain `p`, clamped to the grid.
    pub fn cell_of(&self, p: Pt) -> (usize, usize) {
        let f = |v: f64, o: f64, n: usize| {
            let k = ((v - o) / self.h).floor();
            if k < 0.0 {
                0
            } else {
                (k as usize).min(n - 1)
            }
        };
        (
            f(p.0, self.origin.0, self.nx),
            f(p.1, self.origin.1, self.ny),
        )
    }

    /// Column and row ranges whose centres can lie in the box `[lo, hi]`.
    pub(crate) fn range(&self, lo: Pt, hi: Pt) -> Option<(usize, usize, usize, usize)> {
        let r = |a: f64, b: f64, o: f64, n: usize| -> Option<(usize, usize)> {
            let first = ((a - o) / self.h - 0.5).ceil().max(0.0);
            let last = ((b - o) / self.h - 0.5).floor();
            if last < 0.0 || first > last || first >= n as f64 {
                return None;
            }
            Some((first as usize, (last as usize).min(n - 1)))
        };
        let (x0, x1) = r(lo.0, hi.0, self.origin.0, self.nx)?;
        let (y0, y1) = r(lo.1, hi.1, self.origin.1, self.ny)?;
        Some((x0, x1, y0, y1))
    }
}

/// Copper layers in physical order: `F.Cu`, `In<n>.Cu` by n, `B.Cu`.
pub fn physical_layers(board: &Board) -> Vec<(String, f64)> {
    let rank = |n: &str| -> (u32, u32) {
        match n {
            "F.Cu" => (0, 0),
            "B.Cu" => (2, 0),
            _ => (
                1,
                n.trim_start_matches("In")
                    .trim_end_matches(".Cu")
                    .parse()
                    .unwrap_or(u32::MAX),
            ),
        }
    };
    let mut v: Vec<(String, f64)> = board
        .copper_layers()
        .map(|l| {
            (
                l.name.clone(),
                l.thickness_mm.unwrap_or(DEFAULT_THICKNESS_MM),
            )
        })
        .collect();
    v.sort_by(|a, b| rank(&a.0).cmp(&rank(&b.0)).then(a.0.cmp(&b.0)));
    v
}

/// Copper thickness without stackup (R1).
pub const DEFAULT_THICKNESS_MM: f64 = 0.035;

/// Layers of an item (`*.Cu`, `F&B.Cu` or names) as grid layer indices.
pub fn resolve_layers(grid: &Grid, names: &[String]) -> Vec<usize> {
    let mut out = Vec::new();
    for n in names {
        match n.as_str() {
            "*.Cu" => out.extend(0..grid.layers.len()),
            "F&B.Cu" => out.extend(["F.Cu", "B.Cu"].iter().filter_map(|x| grid.layer(x))),
            other => out.extend(grid.layer(other)),
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// Painted copper: net and group per cell.
#[derive(Clone, Debug)]
pub struct Raster {
    pub grid: Grid,
    /// Net index per cell into `nets`, or [`NONE`] (no copper).
    pub net: Vec<u32>,
    /// Equipotential group per cell (pad, via land, area), or [`NONE`].
    pub group: Vec<u32>,
    /// Net names; `""` = copper without net.
    pub nets: Vec<String>,
    /// Cells that got copper of two or more nets (the later item wins).
    pub conflicts: usize,
    /// Cells counted in `conflicts`.
    in_conflict: Vec<bool>,
}

impl Raster {
    pub fn new(grid: Grid) -> Self {
        let n = grid.cells();
        Raster {
            grid,
            net: vec![NONE; n],
            group: vec![NONE; n],
            nets: Vec::new(),
            conflicts: 0,
            in_conflict: vec![false; n],
        }
    }

    pub fn net_id(&mut self, name: Option<&str>) -> u32 {
        let name = name.unwrap_or("");
        match self.nets.iter().position(|n| n == name) {
            Some(i) => i as u32,
            None => {
                self.nets.push(name.to_owned());
                (self.nets.len() - 1) as u32
            }
        }
    }

    fn set(&mut self, c: usize, net: u32, group: u32) {
        if self.net[c] != NONE && self.net[c] != net && !self.in_conflict[c] {
            self.in_conflict[c] = true;
            self.conflicts += 1;
        }
        self.net[c] = net;
        if group != NONE {
            self.group[c] = group;
        }
    }

    /// Paint every cell of `layer` whose centre is inside (`inside`) the box `[lo, hi]`.
    /// Returns the painted cells.
    pub fn paint(
        &mut self,
        layer: usize,
        lo: Pt,
        hi: Pt,
        net: u32,
        group: u32,
        inside: &dyn Fn(Pt) -> bool,
    ) -> Vec<usize> {
        let mut done = Vec::new();
        let Some((x0, x1, y0, y1)) = self.grid.range(lo, hi) else {
            return done;
        };
        for iy in y0..=y1 {
            for ix in x0..=x1 {
                if inside(self.grid.centre(ix, iy)) {
                    let c = self.grid.index(layer, ix, iy);
                    self.set(c, net, group);
                    done.push(c);
                }
            }
        }
        done
    }

    /// Paint the cell that contains `p` (keeps narrow items connected).
    pub fn paint_point(&mut self, layer: usize, p: Pt, net: u32, group: u32) -> usize {
        let (ix, iy) = self.grid.cell_of(p);
        let c = self.grid.index(layer, ix, iy);
        self.set(c, net, group);
        c
    }
}

/// Distance of `p` to the segment `a`-`b`.
pub fn seg_dist(p: Pt, a: Pt, b: Pt) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / l2).clamp(0.0, 1.0)
    };
    geom::dist(p, (a.0 + t * dx, a.1 + t * dy))
}

/// Track as straight pieces: the segment, or the arc split into pieces of at most `step`.
pub fn track_pieces(start: Pt, mid: Option<Pt>, end: Pt, step: f64) -> Vec<Pt> {
    let Some(m) = mid else {
        return vec![start, end];
    };
    let Some((c, r)) = geom::circle3(start, m, end) else {
        return vec![start, m, end];
    };
    let ang = |p: Pt| geom::atan2(p.1 - c.1, p.0 - c.0);
    let (a0, am, a1) = (ang(start), ang(m), ang(end));
    let tau = 2.0 * std::f64::consts::PI;
    let norm = |a: f64| ((a % tau) + tau) % tau;
    // Sweep from start through mid to end, counter-clockwise or clockwise.
    let ccw = norm(am - a0) < norm(a1 - a0);
    let sweep = if ccw { norm(a1 - a0) } else { -norm(a0 - a1) };
    let n = ((sweep.abs() * r / step).ceil() as usize).max(2);
    let mut pts: Vec<Pt> = (0..=n)
        .map(|k| {
            let a = a0 + sweep * k as f64 / n as f64;
            (c.0 + r * cos(a), c.1 + r * sin(a))
        })
        .collect();
    pts[0] = start;
    pts[n] = end;
    pts
}

/// Is `p` inside the pad (absolute position and rotation)? Rounded corners count as
/// rectangle corners `(assumed)`.
pub fn in_pad(pad: &Pad, p: Pt) -> bool {
    let (dx, dy) = (p.0 - pad.pos.0, p.1 - pad.pos.1);
    let r = pad.rotation.to_radians();
    let (s, c) = (sin(r), cos(r));
    // Inverse of geom::to_board: local = R(a)^T * (p - pos).
    let (lx, ly) = (c * dx - s * dy, s * dx + c * dy);
    let (w, h) = (pad.size.0 / 2.0, pad.size.1 / 2.0);
    match pad.shape.as_str() {
        "circle" => lx * lx + ly * ly <= w * w,
        "oval" => {
            let rr = w.min(h);
            let (ax, ay) = (w - rr, h - rr);
            seg_dist((lx, ly), (-ax, -ay), (ax, ay)) <= rr
        }
        _ => lx.abs() <= w && ly.abs() <= h,
    }
}

/// Even-odd point in polygon.
pub fn in_polygon(pts: &[Pt], p: Pt) -> bool {
    let mut inside = false;
    let n = pts.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Box of a point list.
pub fn bounds(pts: &[Pt]) -> (Pt, Pt) {
    let mut lo = pts[0];
    let mut hi = pts[0];
    for p in pts {
        lo = (lo.0.min(p.0), lo.1.min(p.1));
        hi = (hi.0.max(p.0), hi.1.max(p.1));
    }
    (lo, hi)
}

/// Pads by `REF.PAD` in board order, for stable group numbers.
pub fn pad_names(board: &Board) -> BTreeMap<String, (usize, usize)> {
    let mut m = BTreeMap::new();
    for (fi, f) in board.footprints.iter().enumerate() {
        for (pi, p) in f.pads.iter().enumerate() {
            if !p.number.is_empty() {
                m.entry(format!("{}.{}", f.reference, p.number))
                    .or_insert((fi, pi));
            }
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pad(shape: &str, size: Pt, rot: f64) -> Pad {
        Pad {
            number: "1".into(),
            net: None,
            kind: "smd".into(),
            shape: shape.into(),
            size,
            pos: (10.0, 10.0),
            rotation: rot,
            layers: vec!["F.Cu".into()],
            drill: None,
        }
    }

    #[test]
    fn pad_shapes_and_rotation() {
        let r = pad("rect", (4.0, 2.0), 0.0);
        assert!(in_pad(&r, (11.9, 10.9)));
        assert!(!in_pad(&r, (10.0, 11.5)));
        let r90 = pad("rect", (4.0, 2.0), 90.0);
        assert!(in_pad(&r90, (10.0, 11.9)));
        assert!(!in_pad(&r90, (11.5, 10.0)));
        let c = pad("circle", (2.0, 2.0), 0.0);
        assert!(in_pad(&c, (10.7, 10.7)));
        assert!(!in_pad(&c, (10.8, 10.8)));
        let o = pad("oval", (4.0, 2.0), 0.0);
        assert!(in_pad(&o, (11.9, 10.0)));
        assert!(!in_pad(&o, (11.9, 10.9)));
    }

    #[test]
    fn polygon_even_odd() {
        let sq = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (0.0, 4.0)];
        assert!(in_polygon(&sq, (1.0, 1.0)));
        assert!(!in_polygon(&sq, (5.0, 1.0)));
    }

    #[test]
    fn arc_pieces_follow_the_circle() {
        // Quarter circle radius 5 around (0, 0) from (5, 0) via (3.5355, 3.5355) to (0, 5).
        let m = (5.0 / 2f64.sqrt(), 5.0 / 2f64.sqrt());
        let pts = track_pieces((5.0, 0.0), Some(m), (0.0, 5.0), 0.1);
        assert!(pts.len() > 70);
        for p in &pts {
            assert!((geom::dist(*p, (0.0, 0.0)) - 5.0).abs() < 1e-9);
            assert!(p.0 >= -1e-9 && p.1 >= -1e-9, "{p:?}");
        }
        assert_eq!(pts.last(), Some(&(0.0, 5.0)));
    }

    #[test]
    fn grid_range_and_index() {
        let g = Grid {
            origin: (0.0, 0.0),
            h: 0.5,
            nx: 10,
            ny: 4,
            layers: vec!["F.Cu".into(), "B.Cu".into()],
            thickness_mm: vec![0.035, 0.035],
        };
        assert_eq!(g.range((1.0, 0.0), (2.0, 2.0)), Some((2, 3, 0, 3)));
        assert_eq!(g.range((20.0, 0.0), (30.0, 1.0)), None);
        let c = g.index(1, 3, 2);
        assert_eq!(g.split(c), (1, 3, 2));
        assert_eq!(g.cell_of((4.9, 1.1)), (9, 2));
    }
}
