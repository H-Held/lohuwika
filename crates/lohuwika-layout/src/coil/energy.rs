// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Magnetic energy of the currents on the grid (LoHuWiKa#178): the sum over all pairs of bars.
//!
//! Every cell face with a current is a bar from cell centre to cell centre, as wide as a cell.
//! All bars of one direction have the same size, so the mutual partial inductance depends only
//! on the offset in cells and on the layers: one table per pair of layers. Bars at a right angle
//! have none. The formulas are those of the tool `hf` ([`crate::peec::partial`]).

use crate::dc::raster::Grid;
use crate::peec::partial::{filaments, Means, MU0_4PI};

/// Partial sums per row that the compiler can add at once.
const LANES: usize = 4;

/// Currents next to each other in one row.
struct Run {
    layer: usize,
    row: usize,
    start: usize,
    amps: Vec<f64>,
}

/// Current through a barrel along z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Barrel {
    pub at: (f64, f64),
    /// Depth of both ends, mm, first the end where a positive current goes in.
    pub z: (f64, f64),
    pub radius: f64,
    pub amps: f64,
}

/// The currents of `amps` (one per cell of the grid) as rows without gaps.
fn runs(g: &Grid, amps: &[f64]) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    for (k, row) in amps.chunks_exact(g.nx).enumerate() {
        let mut open = false;
        for (x, i) in row.iter().enumerate() {
            if *i == 0.0 {
                open = false;
                continue;
            }
            if !open {
                out.push(Run {
                    layer: k / g.ny,
                    row: k % g.ny,
                    start: x,
                    amps: Vec::new(),
                });
                open = true;
            }
            if let Some(r) = out.last_mut() {
                r.amps.push(*i);
            }
        }
    }
    out
}

/// Sum of the products, always in the same order.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let mut sums = [0.0; LANES];
    let (ca, cb) = (a.chunks_exact(LANES), b.chunks_exact(LANES));
    let rest: f64 = ca
        .remainder()
        .iter()
        .zip(cb.remainder())
        .map(|(x, y)| x * y)
        .sum();
    for (x, y) in ca.zip(cb) {
        for k in 0..LANES {
            sums[k] += x[k] * y[k];
        }
    }
    sums.iter().sum::<f64>() + rest
}

/// Extent of the runs in columns and rows.
fn extent(runs: &[Run]) -> (usize, usize) {
    let ends = |f: &dyn Fn(&Run) -> (usize, usize)| {
        let lo = runs.iter().map(|r| f(r).0).min().unwrap_or(0);
        let hi = runs.iter().map(|r| f(r).1).max().unwrap_or(0);
        hi - lo + 1
    };
    (
        ends(&|r| (r.start, r.start + r.amps.len() - 1)),
        ends(&|r| (r.row, r.row)),
    )
}

/// `L = 2 W / I²` in H for the currents `x` and `y` (A, per cell: through its right and its
/// lower face, for 1 A in the coil) and `barrels`. `depth`: middle of each layer, mm.
pub(super) fn inductance(g: &Grid, depth: &[f64], x: &[f64], y: &[f64], barrels: &[Barrel]) -> f64 {
    let both = [runs(g, x), runs(g, y)];
    let (mut nx, mut ny) = (1, 1);
    for r in &both {
        let (a, b) = extent(r);
        (nx, ny) = (nx.max(a), ny.max(b));
    }
    let nl = depth.len();
    let used: Vec<bool> = (0..nl)
        .map(|l| both.iter().flatten().any(|r| r.layer == l))
        .collect();
    // Row `dy` holds the offsets -(nx - 1) to nx - 1: the way through it is without a jump.
    let width = 2 * nx - 1;
    let mut table = vec![0.0; width * ny];
    let means = Means::default();
    let mut sum = 0.0;
    for a in (0..nl).filter(|l| used[*l]) {
        for b in (a..nl).filter(|l| used[*l]) {
            let t = (g.thickness_mm[a], g.thickness_mm[b]);
            for dy in 0..ny {
                let row = &mut table[dy * width..(dy + 1) * width];
                for dx in 0..nx {
                    let d = (dx as f64 * g.h, dy as f64 * g.h, depth[b] - depth[a]);
                    let m = means.prisms(g.h, t, d);
                    row[nx - 1 + dx] = m;
                    row[nx - 1 - dx] = m;
                }
            }
            for list in &both {
                let of = |l: usize| list.iter().filter(move |r| r.layer == l);
                for (k, p) in of(a).enumerate() {
                    // One layer: every pair once, counted twice.
                    let skip = if a == b { k } else { 0 };
                    for (n, q) in of(b).enumerate().skip(skip) {
                        let weight = if a == b && n == k { 1.0 } else { 2.0 };
                        let row = p.row.abs_diff(q.row) * width + nx - 1;
                        let mut part = 0.0;
                        for (i, amps) in p.amps.iter().enumerate() {
                            let from = row + q.start - (p.start + i);
                            part += amps * dot(&q.amps, &table[from..from + q.amps.len()]);
                        }
                        sum += weight * part;
                    }
                }
            }
        }
    }
    // Every bar is `h` long; mm to m.
    let flat = MU0_4PI * sum * g.h * g.h * 1e-3;
    let m = |v: f64| v * 1e-3;
    let mut upright = 0.0;
    for (k, p) in barrels.iter().enumerate() {
        for (n, q) in barrels.iter().enumerate().skip(k) {
            let (dx, dy) = (p.at.0 - q.at.0, p.at.1 - q.at.1);
            let apart = (dx * dx + dy * dy).sqrt().max(p.radius.max(q.radius));
            let ends = |b: &Barrel| (m(b.z.0), m(b.z.1));
            let weight = if n == k { 1.0 } else { 2.0 };
            upright += weight * p.amps * q.amps * filaments(ends(p), ends(q), m(apart));
        }
    }
    flat + upright
}
