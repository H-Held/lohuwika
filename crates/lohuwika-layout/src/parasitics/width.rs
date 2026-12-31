// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tracks on a coarse grid with the resistance of their real width (LoHuWiKa#360).
//!
//! A track of 0.5 mm covers five or six cells of 0.1 mm, and one at an angle has steps. For the
//! nets of a whole board a grid that makes both small is too fine. So the cells of a track get
//! the conductivity that makes its resistance right. Along the grid it follows from the number of
//! cells side by side. At an angle a long straight track with the same width, direction and place
//! on the grid is solved once. The solver of `dc` takes a
//! temperature per cell, so the conductivity goes in as one.

use std::collections::{BTreeMap, BTreeSet};

use crate::board::{Board, Footprint, Pad, Side, Track};
use crate::config::{DcConfig, DcPlace, DcPort};
use crate::dc::raster::{self, Raster, NONE};
use crate::dc::{self, solver};
use crate::geom::{self, BBox, Pt};

/// Length of the straight track in widths and in cells.
const LONG: (f64, f64) = (12.0, 40.0);
/// Widths in cells above which a track is right as it is, within 1 %.
const WIDE: f64 = 100.0;
/// Directions of an arc, in one turn.
const TURNS: f64 = 72.0;

/// Temperature with `factor` times the conductivity at `t_c`.
fn like(t_c: f64, factor: f64) -> f64 {
    20.0 + ((1.0 + dc::ALPHA * (t_c - 20.0)) / factor - 1.0) / dc::ALPHA
}

/// Temperature per cell of `r`: `dc.temperature_c`, on the tracks that with the right factor.
pub(super) fn temperatures(own: &Board, dc: &DcConfig, r: &Raster) -> Vec<f64> {
    let g = &r.grid;
    let mut out = vec![dc.temperature_c; g.cells()];
    let mut known: BTreeMap<[u64; 5], f64> = BTreeMap::new();
    for t in &own.tracks {
        let Some(l) = g.layer(&t.layer) else { continue };
        if t.width >= WIDE * g.h {
            continue;
        }
        let points = raster::track_pieces(t.start, t.mid, t.end, g.h / 2.0);
        for p in points.windows(2) {
            let (dx, dy) = (p[1].0 - p[0].0, p[1].1 - p[0].1);
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            let mut angle = geom::atan2(dy, dx);
            let place = |v: f64, from: f64| {
                let cells = (v - from) / g.h;
                (cells - cells.floor()) * g.h
            };
            let mut at = (place(p[0].0, g.origin.0), place(p[0].1, g.origin.1));
            if t.mid.is_some() {
                let step = 2.0 * std::f64::consts::PI / TURNS;
                angle = (angle / step).round() * step;
                at = (0.0, 0.0);
            }
            let own = cells(r, l, (p[0], p[1]), t.width / 2.0);
            let straight = t.mid.is_none() && (dx == 0.0 || dy == 0.0);
            let key = [t.width, angle, at.0, at.1, l as f64].map(f64::to_bits);
            let factor = if straight {
                // The cells side by side at its middle: rounding decides about those on the edge.
                let at = g.cell_of(((p[0].0 + p[1].0) / 2.0, (p[0].1 + p[1].1) / 2.0));
                let side: BTreeSet<usize> = own
                    .iter()
                    .copied()
                    .filter(|c| {
                        let (_, ix, iy) = g.split(*c);
                        if dy == 0.0 {
                            ix == at.0
                        } else {
                            iy == at.1
                        }
                    })
                    .collect();
                t.width / (side.len().max(1) as f64 * g.h)
            } else {
                let solved = || factor(t, at, angle, g.h, dc).unwrap_or(1.0);
                *known.entry(key).or_insert_with(solved)
            };
            let warm = like(dc.temperature_c, factor);
            for c in own {
                if r.net[c] != NONE && r.group[c] == NONE {
                    out[c] = warm;
                }
            }
        }
    }
    out
}

/// The cells that `dc` paints for a straight piece of a track.
fn cells(r: &Raster, l: usize, (a, b): (Pt, Pt), half: f64) -> Vec<usize> {
    let g = &r.grid;
    let mut out = Vec::new();
    let lo = (a.0.min(b.0) - half, a.1.min(b.1) - half);
    let hi = (a.0.max(b.0) + half, a.1.max(b.1) + half);
    if let Some((x0, x1, y0, y1)) = g.range(lo, hi) {
        for iy in y0..=y1 {
            for ix in x0..=x1 {
                if raster::seg_dist(g.centre(ix, iy), a, b) <= half {
                    out.push(g.index(l, ix, iy));
                }
            }
        }
    }
    let n = (geom::dist(a, b) / (g.h / 2.0)).ceil().max(1.0) as usize;
    for k in 0..=n {
        let f = k as f64 / n as f64;
        let (ix, iy) = g.cell_of((a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1)));
        out.push(g.index(l, ix, iy));
    }
    out
}

/// Resistance of a long straight track like `t` on the grid, as part of the one it should have. `at`: a point of
/// its middle line in a cell.
fn factor(t: &Track, at: Pt, angle: f64, h: f64, dc: &DcConfig) -> Option<f64> {
    let long = (LONG.0 * t.width).max(LONG.1 * h);
    let way = (lohuwika_math::cos(angle), lohuwika_math::sin(angle));
    // Whole cells away from the corner, so that the place in the cell stays.
    let room = ((t.width + 2.0 * h) / h).ceil() * h;
    let shift = |d: f64| {
        let back = if d < 0.0 {
            ((-d * long) / h).ceil() * h
        } else {
            0.0
        };
        room + back
    };
    let a = (at.0 + shift(way.0), at.1 + shift(way.1));
    let b = (a.0 + way.0 * long, a.1 + way.1 * long);
    let pad = |number: &str, pos: Pt| Pad {
        number: number.to_owned(),
        net: None,
        kind: "smd".to_owned(),
        shape: "circle".to_owned(),
        size: (t.width, t.width),
        pos,
        rotation: 0.0,
        layers: vec![t.layer.clone()],
        drill: None,
    };
    let end = |v: f64| (((v + room) / h).ceil() - 0.5) * h;
    let board = Board {
        layers: vec![crate::board::Layer {
            name: t.layer.clone(),
            kind: "signal".to_owned(),
            thickness_mm: None,
        }],
        footprints: vec![Footprint {
            reference: "T".to_owned(),
            value: String::new(),
            lib_id: String::new(),
            pos: (0.0, 0.0),
            rotation: 0.0,
            side: Side::Front,
            pads: vec![pad("1", a), pad("2", b)],
            net_ties: Vec::new(),
        }],
        tracks: vec![Track {
            start: a,
            end: b,
            mid: None,
            width: t.width,
            layer: t.layer.clone(),
            net: None,
        }],
        outline: Some(BBox {
            min: (0.0, 0.0),
            max: (end(a.0.max(b.0)), end(a.1.max(b.1))),
        }),
        ..Board::default()
    };
    let port = |name: &str, current: Option<f64>| DcPort {
        name: name.to_owned(),
        place: DcPlace::Pad(name.to_owned()),
        current,
        voltage: current.is_none().then_some(0.0),
        resistance: None,
        line: 0,
    };
    let setup = DcConfig {
        grid_mm: h,
        sources: vec![port("T.1", Some(1.0))],
        sinks: vec![port("T.2", None)],
        elements: Vec::new(),
        ..dc.clone()
    };
    let s = dc::solve_with(&board, &setup, None, solver::solve).ok()?;
    // Slope of the voltage along the track, by least squares over its middle half.
    let mut all: Vec<(f64, f64)> = Vec::new();
    for (c, v) in s.voltage.iter().enumerate().filter(|(_, v)| !v.is_nan()) {
        let (_, ix, iy) = s.grid.split(c);
        let p = s.grid.centre(ix, iy);
        let along = (p.0 - a.0) * way.0 + (p.1 - a.1) * way.1;
        if along > long / 4.0 && along < long * 0.75 {
            all.push((along, *v));
        }
    }
    let n = all.len() as f64;
    let mean = |of: &dyn Fn(&(f64, f64)) -> f64| all.iter().map(of).sum::<f64>() / n;
    let (x, y) = (mean(&|p| p.0), mean(&|p| p.1));
    let slope = mean(&|p| (p.0 - x) * (p.1 - y)) / mean(&|p| (p.0 - x) * (p.0 - x));
    let thickness = raster::DEFAULT_THICKNESS_MM * 1e-3;
    let real = 1.0 / (dc::sigma(dc.temperature_c) * t.width * thickness);
    let factor = -slope / real;
    (factor.is_finite() && factor > 0.0).then_some(factor)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(width: f64) -> Track {
        Track {
            start: (0.0, 0.0),
            end: (1.0, 0.0),
            mid: None,
            width,
            layer: "F.Cu".to_owned(),
            net: None,
        }
    }

    #[test]
    fn the_factor_is_the_width_in_cells() {
        let dc = DcConfig::default();
        let of = |w: f64, y: f64| factor(&track(w), (0.0, y), 0.0, 0.1, &dc).expect("factor");
        // The middle line on a cell centre: 5 cells of 0.1 mm for 0.52 mm, 3 for 0.36 mm.
        assert!((of(0.52, 0.05) - 0.52 / 0.5).abs() < 1e-6);
        assert!((of(0.36, 0.05) - 0.36 / 0.3).abs() < 1e-6);
        assert!((of(0.36, 0.0) - 0.36 / 0.4).abs() < 1e-6);
    }

    /// At an angle the steps cost more than the cells give; a finer grid makes the factor smaller.
    #[test]
    fn steps_have_a_factor_too() {
        let dc = DcConfig::default();
        let turn = std::f64::consts::FRAC_PI_4;
        let of = |h: f64| factor(&track(0.5), (0.0, 0.0), turn, h, &dc).expect("factor");
        assert!(of(0.1) > 1.05, "{}", of(0.1));
        assert!((of(0.02) - 1.0).abs() < (of(0.1) - 1.0).abs() / 2.0);
    }

    #[test]
    fn a_temperature_stands_for_a_factor() {
        for (t, f) in [(20.0, 1.2), (85.0, 0.8)] {
            assert!((dc::sigma(like(t, f)) / dc::sigma(t) / f - 1.0).abs() < 1e-12);
        }
    }
}
