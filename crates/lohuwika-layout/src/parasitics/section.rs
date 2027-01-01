// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Capacitance per length of conductors in the cross-section of a board (LoHuWiKa#361).
//!
//! The electrostatic field in the plane across a trace, by finite differences on a grid that is
//! fine at the edges of the copper and coarse far away. One conductor has 1 V, all others and the
//! planes 0 V; the charge on each of them is its capacitance to the first one.

/// Permittivity of the vacuum, F/m.
const EPS0: f64 = 8.854_187_812_8e-12;
/// Growth of the cells away from an edge.
const GROWTH: f64 = 1.2;
/// Cells in the thickness of the copper and in every other narrow place.
const FINE: f64 = 8.0;
/// Distance of the border without a plane, in heights over the plane or widths of the copper.
const FAR: f64 = 12.0;

/// A conductor: middle, width, upper face and thickness. All lengths in mm, y down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Strip {
    pub x: f64,
    pub width: f64,
    pub top: f64,
    pub thickness: f64,
}

/// A cross-section.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Section<'a> {
    pub strips: Vec<Strip>,
    /// Face of the plane over and under the strips.
    pub above: Option<f64>,
    pub below: Option<f64>,
    /// Upper and lower end and relative permittivity; air elsewhere.
    pub slabs: &'a [(f64, f64, f64)],
}

/// Capacitance to the first strip, F/m.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Values {
    /// Of the other strips, in their order.
    pub strips: Vec<f64>,
    pub above: f64,
    pub below: f64,
}

/// Grid lines through all of `points` (ascending), with cells of `fine` at those marked and
/// growing cells away from them.
fn lines(points: &[(f64, bool)], fine: f64) -> Vec<f64> {
    let mut out = vec![points[0].0];
    for w in points.windows(2) {
        let ((a, start), (b, end)) = (w[0], w[1]);
        let whole = b - a;
        // Cells from both ends towards the middle; without copper at an end they only grow.
        let first = fine.min(whole / 3.0);
        let (mut left, mut right) = (Vec::new(), Vec::new());
        let (mut from, mut to) = (first, first);
        let mut sum = 0.0;
        while sum < whole {
            let by_left = match (start, end) {
                (true, false) => true,
                (false, true) => false,
                _ => from <= to,
            };
            let (list, size) = if by_left {
                (&mut left, &mut from)
            } else {
                (&mut right, &mut to)
            };
            list.push(*size);
            sum += *size;
            *size *= GROWTH;
        }
        let mut at = a;
        for size in left.iter().chain(right.iter().rev()) {
            at += size * whole / sum;
            out.push(at);
        }
        // Exactly on the point.
        if let Some(last) = out.last_mut() {
            *last = b;
        }
    }
    out
}

/// Points in ascending order, equal ones once.
fn sorted(mut points: Vec<(f64, bool)>) -> Vec<(f64, bool)> {
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<(f64, bool)> = Vec::new();
    for p in points {
        match out.last_mut() {
            Some(l) if p.0 - l.0 < 1e-7 => l.1 |= p.1,
            _ => out.push(p),
        }
    }
    out
}

/// Eight sums side by side: the same result on every machine, and fast.
fn dot(a: &[f64], b: &[f64]) -> f64 {
    let (mut x, mut y) = (a.chunks_exact(8), b.chunks_exact(8));
    let mut sums = [0.0; 8];
    for (x, y) in (&mut x).zip(&mut y) {
        for ((s, x), y) in sums.iter_mut().zip(x).zip(y) {
            *s += x * y;
        }
    }
    let rest = x.remainder().iter().zip(y.remainder());
    sums.iter().sum::<f64>() + rest.map(|(x, y)| x * y).sum::<f64>()
}

/// Solution of the symmetric positive system with `band` values per row left of and on the
/// diagonal (`a[row * band + k]`: column `row + 1 - band + k`), by Cholesky.
fn solve_banded(a: &mut [f64], band: usize, b: &mut [f64]) {
    let n = b.len();
    let start = |i: usize| (i + 1).saturating_sub(band);
    for i in 0..n {
        for j in start(i)..=i {
            let from = start(i).max(start(j));
            // Row `i` and row `j`, columns `from` to `j - 1`.
            let (pi, pj) = (
                i * band + from + band - 1 - i,
                j * band + from + band - 1 - j,
            );
            let count = j - from;
            let sum = dot(&a[pi..pi + count], &a[pj..pj + count]);
            let at = i * band + j + band - 1 - i;
            a[at] = if i == j {
                (a[at] - sum).sqrt()
            } else {
                (a[at] - sum) / a[j * band + band - 1]
            };
        }
    }
    for i in 0..n {
        let mut v = b[i];
        for j in start(i)..i {
            v -= a[i * band + j + band - 1 - i] * b[j];
        }
        b[i] = v / a[i * band + band - 1];
    }
    for i in (0..n).rev() {
        b[i] /= a[i * band + band - 1];
        let v = b[i];
        for j in start(i)..i {
            b[j] -= a[i * band + j + band - 1 - i] * v;
        }
    }
}

const FREE: usize = usize::MAX;

impl Section<'_> {
    fn eps(&self, y: f64) -> f64 {
        let slab = self.slabs.iter().find(|s| s.0 <= y && y < s.1);
        slab.map_or(1.0, |s| s.2)
    }

    /// Grid lines along x and y.
    fn grid(&self) -> (Vec<f64>, Vec<f64>) {
        let fold = |f: fn(f64, f64) -> f64, from: f64, of: &dyn Fn(&Strip) -> f64| {
            self.strips.iter().map(of).fold(from, f)
        };
        let left = fold(f64::min, f64::INFINITY, &|s| s.x - s.width / 2.0);
        let right = fold(f64::max, f64::NEG_INFINITY, &|s| s.x + s.width / 2.0);
        let top = fold(f64::min, f64::INFINITY, &|s| s.top);
        let bottom = fold(f64::max, f64::NEG_INFINITY, &|s| s.top + s.thickness);
        let fine = fold(f64::min, f64::INFINITY, &|s| s.thickness.min(s.width)) / FINE;
        let near = [self.above.map(|y| top - y), self.below.map(|y| y - bottom)];
        let near = near.into_iter().flatten().fold(f64::NAN, f64::max);
        let deep = self.slabs.iter().map(|s| s.1 - s.0).sum::<f64>();
        // Without a plane the field ends only at the other conductors.
        let size = if near.is_nan() {
            (right - left).max(deep)
        } else {
            near
        };
        let margin = FAR * size;
        let mut xs = vec![(left - margin, false), (right + margin, false)];
        for s in &self.strips {
            xs.extend([(s.x - s.width / 2.0, true), (s.x + s.width / 2.0, true)]);
        }
        let mut ys = vec![
            (self.above.unwrap_or(top - margin), false),
            (self.below.unwrap_or(bottom + margin), false),
        ];
        for s in &self.strips {
            ys.extend([(s.top, true), (s.top + s.thickness, true)]);
        }
        let (lo, hi) = (ys[0].0, ys[1].0);
        let faces = self.slabs.iter().flat_map(|s| [s.0, s.1]);
        ys.extend(faces.filter(|y| *y > lo && *y < hi).map(|y| (y, false)));
        (lines(&sorted(xs), fine), lines(&sorted(ys), fine))
    }

    /// The capacitances to the first strip.
    pub fn solve(&self) -> Values {
        let (xs, ys) = self.grid();
        let (nx, ny) = (xs.len(), ys.len());
        let count = self.strips.len();
        let (above, below) = (count, count + 1);
        // The conductor at each node.
        let mut on = vec![FREE; nx * ny];
        for (j, y) in ys.iter().enumerate() {
            for (i, x) in xs.iter().enumerate() {
                let inside = |s: &Strip| {
                    let (dx, near) = ((x - s.x).abs(), 1e-7);
                    dx <= s.width / 2.0 + near
                        && *y >= s.top - near
                        && *y <= s.top + s.thickness + near
                };
                on[j * nx + i] = match self.strips.iter().position(inside) {
                    Some(k) => k,
                    None if j == 0 && self.above.is_some() => above,
                    None if j == ny - 1 && self.below.is_some() => below,
                    None => FREE,
                };
            }
        }
        let eps: Vec<f64> = ys
            .windows(2)
            .map(|w| self.eps((w[0] + w[1]) / 2.0))
            .collect();
        // Half a cell on each side of the line `k`.
        let half = |v: &[f64], k: usize| {
            let before = if k > 0 { v[k] - v[k - 1] } else { 0.0 };
            let after = if k + 1 < v.len() {
                v[k + 1] - v[k]
            } else {
                0.0
            };
            (before / 2.0, after / 2.0)
        };
        let across: Vec<f64> = (0..ny)
            .map(|j| {
                let (up, down) = half(&ys, j);
                let e = |k: Option<usize>| k.and_then(|k| eps.get(k)).copied().unwrap_or(0.0);
                up * e(j.checked_sub(1)) + down * e(Some(j))
            })
            .collect();
        let wide: Vec<f64> = (0..nx).map(|i| half(&xs, i)).map(|h| h.0 + h.1).collect();
        // The links of a node to the right and down.
        let links = |i: usize, j: usize| {
            let right = (i + 1 < nx).then(|| (i + 1, j, across[j] / (xs[i + 1] - xs[i])));
            let down = (j + 1 < ny).then(|| (i, j + 1, wide[i] * eps[j] / (ys[j + 1] - ys[j])));
            [right, down].into_iter().flatten()
        };
        // Numbers along the shorter side: a small band.
        let short = nx.min(ny);
        let number = |i: usize, j: usize| if ny <= nx { i * ny + j } else { j * nx + i };
        let band = short + 1;
        let mut a = vec![0.0; nx * ny * band];
        let mut b = vec![0.0; nx * ny];
        for j in 0..ny {
            for i in 0..nx {
                let (n, k) = (number(i, j), on[j * nx + i]);
                if k != FREE {
                    a[n * band + band - 1] = 1.0;
                    b[n] = if k == 0 { 1.0 } else { 0.0 };
                }
                for (i2, j2, g) in links(i, j) {
                    let (n2, k2) = (number(i2, j2), on[j2 * nx + i2]);
                    if k == FREE {
                        a[n * band + band - 1] += g;
                        b[n] += if k2 == 0 { g } else { 0.0 };
                    }
                    if k2 == FREE {
                        a[n2 * band + band - 1] += g;
                        b[n2] += if k == 0 { g } else { 0.0 };
                    }
                    if k == FREE && k2 == FREE {
                        let (low, high) = (n.min(n2), n.max(n2));
                        a[high * band + band - 1 - (high - low)] -= g;
                    }
                }
            }
        }
        solve_banded(&mut a, band, &mut b);
        let mut charge = vec![0.0; count + 2];
        for j in 0..ny {
            for i in 0..nx {
                for (i2, j2, g) in links(i, j) {
                    let (k, k2) = (on[j * nx + i], on[j2 * nx + i2]);
                    if k == k2 {
                        continue;
                    }
                    let flow = g * (b[number(i, j)] - b[number(i2, j2)]);
                    if k != FREE {
                        charge[k] -= flow;
                    }
                    if k2 != FREE {
                        charge[k2] += flow;
                    }
                }
            }
        }
        let farads = |k: usize| (charge[k] * EPS0).max(0.0);
        Values {
            strips: (1..count).map(farads).collect(),
            above: farads(above),
            below: farads(below),
        }
    }
}
