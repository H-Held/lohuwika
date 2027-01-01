// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Routing grid and static obstacle maps.
//!
//! Track centre lines run through cell centres in 8 directions. A cell is free for an item
//! of half width `r` when its centre keeps `r + clearance + margin` from foreign copper. The
//! margin covers the points between two cell centres: for a step of length `s <= g * sqrt 2`
//! and a required distance `h`, the distance in the middle of the step is at least
//! `sqrt((h + m)^2 - s^2 / 4) >= h` when `2 h m + m^2 >= g^2 / 2`, true for
//! `m >= g^2 / (4 h)` and for the root `m = sqrt(h^2 + g^2 / 2) - h` (parallelogram law). The same
//! bound holds between two routed tracks, because the distance of two segments is reached at
//! an end point of one of them.

use lohuwika_layout::geom::Pt;

use crate::model::Problem;
use crate::shape::{self, Shape};

/// Owner value: free for every net.
pub const FREE: u16 = 0;
/// Owner value: blocked for every net.
pub const BLOCKED: u16 = u16::MAX;
/// Highest net index the owner maps can hold.
pub const MAX_NETS: usize = (u16::MAX - 2) as usize;

/// Distance margin for a required distance `h` on grid `g` (module docs), plus 2 um for
/// KiCad's 1 nm rounding. `g^2 / (4 max(h, g))` covers `h >= 0.875 g` only; below, the root
/// `sqrt(h^2 + g^2 / 2) - h` is larger and taken (LoHuWiKa#125: grid 0.1 mm, 0.15 mm track
/// at a keepout, `h = 0.075 mm`, gave 0.027 mm instead of 0.0281 mm). Above `0.875 g` the
/// first term is kept, so routes there stay as they were.
pub fn margin(g: f64, h: f64) -> f64 {
    let root = (h * h + g * g / 2.0).sqrt() - h;
    (g * g / (4.0 * h.max(g))).max(root) + 0.002
}

/// Owner after adding an item of `net` (`None`: no net, blocks all).
pub fn combine(old: u16, net: Option<usize>) -> u16 {
    match net {
        None => BLOCKED,
        Some(n) => {
            let v = (n + 1) as u16;
            if old == FREE || old == v {
                v
            } else {
                BLOCKED
            }
        }
    }
}

/// Whether `net` may use a cell with this owner.
#[inline]
pub fn allowed(owner: u16, net: usize) -> bool {
    owner == FREE || owner as usize == net + 1
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    pub x0: f64,
    pub y0: f64,
    pub g: f64,
    pub nx: usize,
    pub ny: usize,
}

impl Grid {
    /// Grid over the board box with one free cell around it; origin on a multiple of `g`.
    /// Call [`Grid::count`] first: on a very fine grid the cell numbers do not fit `usize`.
    pub fn new(bbox: (Pt, Pt), g: f64) -> Grid {
        let (x0, y0, nx, ny) = Self::dims(bbox, g);
        Grid {
            x0,
            y0,
            g,
            nx: nx as usize,
            ny: ny as usize,
        }
    }

    /// Origin and cell numbers per axis of [`Grid::new`], the numbers as `f64` (no overflow).
    fn dims(bbox: (Pt, Pt), g: f64) -> (f64, f64, f64, f64) {
        let x0 = (bbox.0 .0 / g).floor() * g - g;
        let y0 = (bbox.0 .1 / g).floor() * g - g;
        let nx = ((bbox.1 .0 - x0) / g).ceil() + 2.0;
        let ny = ((bbox.1 .1 - y0) / g).ceil() + 2.0;
        (x0, y0, nx, ny)
    }

    /// Cells of [`Grid::new`] times `layers`, exact; `None` when the number does not fit
    /// `u128` (LoHuWiKa#126: `--grid 1e-300` overflowed `usize` and hung).
    pub fn count(bbox: (Pt, Pt), g: f64, layers: usize) -> Option<u128> {
        let (_, _, nx, ny) = Self::dims(bbox, g);
        // 2^64: above it `f64 as u64` saturates; both factors below it fit the product.
        const LIMIT: f64 = 18_446_744_073_709_551_616.0;
        if !(nx < LIMIT && ny < LIMIT) {
            return None;
        }
        (nx as u128 * ny as u128).checked_mul(layers as u128)
    }

    pub fn cells(&self) -> usize {
        self.nx * self.ny
    }

    #[inline]
    pub fn centre(&self, c: usize) -> Pt {
        let (j, i) = (c / self.nx, c % self.nx);
        (self.x0 + i as f64 * self.g, self.y0 + j as f64 * self.g)
    }

    /// Cell range `(i0, i1, j0, j1)` (inclusive) covering a box grown by `r`.
    pub fn range(&self, lo: Pt, hi: Pt, r: f64) -> (usize, usize, usize, usize) {
        let f = |v: f64, o: f64, n: usize| -> usize {
            (((v - o) / self.g).floor().max(0.0) as usize).min(n - 1)
        };
        let c = |v: f64, o: f64, n: usize| -> usize {
            (((v - o) / self.g).ceil().max(0.0) as usize).min(n - 1)
        };
        (
            f(lo.0 - r, self.x0, self.nx),
            c(hi.0 + r, self.x0, self.nx),
            f(lo.1 - r, self.y0, self.ny),
            c(hi.1 + r, self.y0, self.ny),
        )
    }

    /// Cells whose centre is closer than `r` to the shape (signed distance `< r`).
    pub fn cover(&self, s: &Shape, r: f64, mut f: impl FnMut(usize)) {
        let (lo, hi) = s.bbox();
        let (i0, i1, j0, j1) = self.range(lo, hi, r);
        for j in j0..=j1 {
            for i in i0..=i1 {
                let c = j * self.nx + i;
                if s.dist(self.centre(c)) < r {
                    f(c);
                }
            }
        }
    }

    /// Disc of cell offsets `(dj, di)` with centre distance `< r`.
    pub fn disc(&self, r: f64) -> Vec<(i32, i32)> {
        let k = (r / self.g).ceil() as i32;
        let mut v = Vec::new();
        for dj in -k..=k {
            for di in -k..=k {
                let d = self.g * f64::from(dj * dj + di * di).sqrt();
                if d < r {
                    v.push((dj, di));
                }
            }
        }
        v
    }
}

/// An item kind to place: half width, clearance of its net, via drill radius (vias only).
#[derive(Clone, Debug, PartialEq)]
pub struct Probe {
    pub half: f64,
    pub clearance: f64,
    pub via: bool,
    pub drill: f64,
}

/// Owner maps per probe: track probes per routing layer, via probes over all layers.
pub struct StaticMaps {
    /// `[probe][route layer * cells + cell]`.
    pub track: Vec<Vec<u16>>,
    /// `[probe][cell]`.
    pub via: Vec<Vec<u16>>,
    /// Cells outside the board outline.
    pub outside: Vec<bool>,
}

/// Cells outside the outline: 4-connected flood from the grid border through cells farther
/// than `0.75 g` from every edge segment (a 4-step across a line always has one end within
/// `g / 2` of it).
fn outside(p: &Problem, grid: &Grid) -> Vec<bool> {
    let n = grid.cells();
    let mut wall = vec![false; n];
    for (a, b) in &p.edges {
        let s = Shape::Capsule {
            a: *a,
            b: *b,
            r: 0.0,
        };
        grid.cover(&s, 0.75 * grid.g, |c| wall[c] = true);
    }
    let mut out = vec![false; n];
    if p.edges.is_empty() {
        return out;
    }
    let mut stack = Vec::new();
    for i in 0..grid.nx {
        stack.push(i);
        stack.push((grid.ny - 1) * grid.nx + i);
    }
    for j in 0..grid.ny {
        stack.push(j * grid.nx);
        stack.push(j * grid.nx + grid.nx - 1);
    }
    while let Some(c) = stack.pop() {
        if out[c] || wall[c] {
            continue;
        }
        out[c] = true;
        let (j, i) = (c / grid.nx, c % grid.nx);
        if i > 0 {
            stack.push(c - 1);
        }
        if i + 1 < grid.nx {
            stack.push(c + 1);
        }
        if j > 0 {
            stack.push(c - grid.nx);
        }
        if j + 1 < grid.ny {
            stack.push(c + grid.nx);
        }
    }
    out
}

/// Build the owner maps of all probes.
pub fn build_static(
    p: &Problem,
    grid: &Grid,
    route_layers: &[usize],
    track_probes: &[Probe],
    via_probes: &[Probe],
) -> StaticMaps {
    let n = grid.cells();
    let g = grid.g;
    let rules = &p.rules;
    let default_clr = rules.default_clearance();
    let out = outside(p, grid);
    let item_clr = |it: &crate::model::Item| -> f64 {
        let net = it.net.map_or(default_clr, |k| p.nets[k].rule.clearance);
        net.max(it.clearance)
    };
    let mut track = Vec::new();
    for pr in track_probes {
        let mut m = vec![FREE; route_layers.len() * n];
        for (lr, &l) in route_layers.iter().enumerate() {
            let base = lr * n;
            let layer = &mut m[base..base + n];
            for (c, o) in out.iter().enumerate() {
                if *o {
                    layer[c] = BLOCKED;
                }
            }
            for it in &p.items {
                if it.layers & (1 << l) == 0 {
                    continue;
                }
                let h = pr.half + pr.clearance.max(item_clr(it));
                grid.cover(&it.shape, h + margin(g, h), |c| {
                    layer[c] = combine(layer[c], it.net);
                });
            }
            for hole in p.holes.iter().filter(|h| !h.plated) {
                let h = pr.half + pr.clearance.max(rules.hole_clearance);
                let s = Shape::disc(hole.c, hole.r);
                grid.cover(&s, h + margin(g, h), |c| layer[c] = BLOCKED);
            }
            for k in p
                .keepouts
                .iter()
                .filter(|k| k.tracks && k.layers & (1 << l) != 0)
            {
                let s = Shape::Polygon { pts: k.pts.clone() };
                let h = pr.half;
                grid.cover(&s, h + margin(g, h), |c| layer[c] = BLOCKED);
            }
            for (a, b) in &p.edges {
                let s = Shape::Capsule {
                    a: *a,
                    b: *b,
                    r: 0.0,
                };
                let h = pr.half + rules.edge_clearance;
                grid.cover(&s, h + margin(g, h), |c| layer[c] = BLOCKED);
            }
        }
        track.push(m);
    }
    let mut via = Vec::new();
    for pr in via_probes {
        let mut m: Vec<u16> = out
            .iter()
            .map(|o| if *o { BLOCKED } else { FREE })
            .collect();
        for it in &p.items {
            if it.layers == 0 {
                continue;
            }
            let h = (pr.half + pr.clearance.max(item_clr(it))).max(pr.drill + rules.hole_clearance);
            grid.cover(&it.shape, h + margin(g, h), |c| {
                m[c] = combine(m[c], it.net)
            });
        }
        for hole in &p.holes {
            // Hole to hole for every hole, also of the own net.
            let h = pr.drill + rules.hole_to_hole + hole.r;
            let s = Shape::disc(hole.c, 0.0);
            grid.cover(&s, h + margin(g, h), |c| m[c] = BLOCKED);
            if !hole.plated {
                let h = pr.half + pr.clearance.max(rules.hole_clearance) + hole.r;
                grid.cover(&s, h + margin(g, h), |c| m[c] = BLOCKED);
            }
        }
        for k in p.keepouts.iter().filter(|k| k.vias) {
            let s = Shape::Polygon { pts: k.pts.clone() };
            grid.cover(&s, pr.half + margin(g, pr.half), |c| m[c] = BLOCKED);
        }
        for (a, b) in &p.edges {
            let s = Shape::Capsule {
                a: *a,
                b: *b,
                r: 0.0,
            };
            let h = pr.half + rules.edge_clearance;
            grid.cover(&s, h + margin(g, h), |c| m[c] = BLOCKED);
        }
        via.push(m);
    }
    StaticMaps {
        track,
        via,
        outside: out,
    }
}

/// Cells of a zone where a via of half size `half` lands fully inside the outline, keeping
/// `inset` from its edge.
pub fn zone_cells(grid: &Grid, pts: &[Pt], inset: f64) -> Vec<bool> {
    let mut m = vec![false; grid.cells()];
    let s = Shape::Polygon { pts: pts.to_vec() };
    grid.cover(&s, 0.0, |c| {
        if shape::edge_dist(grid.centre(c), pts) >= inset {
            m[c] = true;
        }
    });
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn owner_combination() {
        assert_eq!(combine(FREE, Some(3)), 4);
        assert_eq!(combine(4, Some(3)), 4);
        assert_eq!(combine(4, Some(2)), BLOCKED);
        assert_eq!(combine(FREE, None), BLOCKED);
        assert!(allowed(FREE, 7) && allowed(8, 7));
        assert!(!allowed(8, 6) && !allowed(BLOCKED, 7));
    }

    #[test]
    fn margin_covers_the_middle_of_a_diagonal_step() {
        // Point obstacle at distance h from the middle of a diagonal step: the cell centres
        // are sqrt(h^2 + s^2/4) away; the margin must not be larger than that excess.
        for (g, h) in [(0.1, 0.3), (0.1, 0.1), (0.05, 0.2), (0.25, 0.4)] {
            let s2: f64 = 2.0 * g * g;
            let excess = (h * h + s2 / 4.0).sqrt() - h;
            assert!(margin(g, h) >= excess, "g {g} h {h}");
        }
    }

    #[test]
    fn cell_count_without_overflow() {
        let b = ((0.0, 0.0), (1.0, 0.5));
        assert_eq!(Grid::count(b, 0.1, 1), Some(13 * 8));
        assert_eq!(Grid::count(b, 0.1, 4), Some(4 * 13 * 8));
        // About 1e12 and 5e11 cells per axis: over `u32`, exact in `u128`.
        let n = Grid::count(b, 1e-12, 2).expect("fits u128");
        assert!(n > 2 * 1_000_000_000_000 * 500_000_000_000, "{n}");
        assert!(n < 2 * 1_000_000_000_010 * 500_000_000_010, "{n}");
        assert_eq!(Grid::count(b, 1e-300, 1), None);
        assert_eq!(Grid::count(b, 1e-30, 1), None);
    }

    #[test]
    fn margin_covers_the_middle_of_a_diagonal_step_for_small_distances() {
        // LoHuWiKa#125: cell centres at distance h + margin from a point obstacle; the middle of
        // a diagonal step between two of them keeps at least h (the 2 um rounding not counted).
        for g in [0.05, 0.1, 0.25] {
            for k in 1..=200 {
                let h = g * f64::from(k) / 100.0;
                let d = h + margin(g, h) - 0.002;
                let mid = (d * d - g * g / 2.0).sqrt();
                assert!(mid >= h * (1.0 - 1e-12), "g {g} h {h}: middle {mid}");
            }
        }
        // The example of the ticket: grid 0.1 mm, h = 0.075 mm.
        assert!((margin(0.1, 0.075) - 0.002 - 0.028_078).abs() < 1e-6);
    }

    #[test]
    fn margin_is_unchanged_from_0_875_grid() {
        for (g, h) in [(0.1, 0.088), (0.1, 0.1), (0.1, 0.3), (0.25, 0.4)] {
            assert_eq!(
                margin(g, h),
                g * g / (4.0 * f64::max(h, g)) + 0.002,
                "g {g} h {h}"
            );
        }
    }

    #[test]
    fn grid_cells_and_discs() {
        let gr = Grid::new(((0.0, 0.0), (1.0, 0.5)), 0.1);
        assert!((gr.x0 + 0.1).abs() < 1e-12 && (gr.y0 + 0.1).abs() < 1e-12);
        assert_eq!((gr.nx, gr.ny), (13, 8));
        let c = 3 * gr.nx + 4;
        let p = gr.centre(c);
        assert!((p.0 - 0.3).abs() < 1e-12 && (p.1 - 0.2).abs() < 1e-12);
        // r = 0.15: offsets with distance 0, 0.1, 0.1414.
        assert_eq!(gr.disc(0.15).len(), 9);
        assert_eq!(gr.disc(0.1).len(), 1);
    }
}
