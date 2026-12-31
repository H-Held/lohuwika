// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Heat in the board (LoHuWiKa#037 R1, R2): one temperature per cell and copper layer on the grid of
//! `dc`, conduction in the layers and through the board, convection and radiation on both sides,
//! places with a fixed temperature.
//!
//! [`Model::advance`] solves one implicit step or the steady state. [`Model::balance`] counts the
//! energy again from the temperatures alone.

use crate::board::Board;
use crate::config::{Config, DcPlace};
use crate::dc::raster::{Grid, NONE};
use crate::dc::solver::{self, Csr};
use crate::dc::{self, GroupKind, Painted};
use crate::mech::outline::Shape;
use crate::LayoutError;

use super::{setup, ABSOLUTE_ZERO_C};

/// Stefan-Boltzmann constant, W/(m²·K⁴) (exact SI value, rounded).
pub const SIGMA_SB: f64 = 5.670_374_419e-8;
/// Remaining heat flow error of a step, relative to the heat flows of the step.
const TOLERANCE: f64 = 1e-10;
/// The same when round-off stops the solver earlier.
const FLOOR: f64 = 1e-8;
/// A temperature error that never matters, K. It limits the tolerance when nearly no heat flows.
const SMALL_K: f64 = 1e-3;
/// Most Newton steps for the radiation of one thermal solution.
const MAX_NEWTON: usize = 50;

/// The board as a network of heat conductances. Fields are public for tests of the model.
#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub grid: Grid,
    /// Conductance to the next cell in +x, in +y and on the next layer, W/K.
    pub right: Vec<f64>,
    pub down: Vec<f64>,
    pub below: Vec<f64>,
    /// J/K.
    pub capacity: Vec<f64>,
    /// Is there board (or copper) in the cell?
    pub board: Vec<bool>,
    /// Held temperature, °C; NaN: free.
    pub fixed: Vec<f64>,
    /// Front and back: convection in W/(m²·K), emissivity.
    pub h: [f64; 2],
    pub emissivity: [f64; 2],
    pub ambient_c: f64,
}

/// Energy of one step (J), or power of a steady state (W).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    /// From the current: power at the ports.
    pub electrical: f64,
    /// `[[heat_source]]`.
    pub parts: f64,
    pub stored: f64,
    /// Out of the board.
    pub convection: f64,
    pub radiation: f64,
    /// Into places with a fixed temperature; negative when they heat the board.
    pub fixed: f64,
    /// Smallest value that counts as input in [`Balance::error`].
    pub least: f64,
}

impl Balance {
    /// `|in − stored − out| / in`. Air and fixed places that heat the board count as input. 0 when
    /// nothing is missing, also without any energy (t = 0).
    pub fn error(&self) -> f64 {
        let out = [self.convection, self.radiation, self.fixed];
        let into = self.electrical + self.parts;
        let missing = into - self.stored - out.iter().sum::<f64>();
        if missing == 0.0 {
            return 0.0;
        }
        let into = into - out.iter().map(|v| v.min(0.0)).sum::<f64>();
        missing.abs() / into.max(self.least)
    }
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Series connection of two halves.
fn harmonic(a: f64, b: f64) -> f64 {
    if a + b > 0.0 {
        2.0 * a * b / (a + b)
    } else {
        0.0
    }
}

impl Model {
    /// Build the network. `shape`: outline of the board; `None`: the whole grid is board.
    pub(crate) fn new(
        board: &Board,
        cfg: &Config,
        painted: &Painted,
        shape: Option<&Shape>,
    ) -> Result<Self, LayoutError> {
        let (raster, t) = (&painted.raster, &cfg.thermal);
        let grid = raster.grid.clone();
        let (n, nl) = (grid.cells(), grid.layers.len());
        let area = grid.h * grid.h * 1e-6;
        let copper = |c: usize| raster.net[c] != NONE;
        let inside: Vec<bool> = (0..grid.nx * grid.ny)
            .map(|k| shape.map_or(true, |s| s.contains(grid.centre(k % grid.nx, k / grid.nx))))
            .collect();
        // Copper joins the layers, so one copper cell keeps its whole column.
        let column = |k: usize| inside[k] || (0..nl).any(|l| copper(l * inside.len() + k));
        let column: Vec<bool> = (0..inside.len()).map(column).collect();
        let on_board: Vec<bool> = (0..n).map(|c| column[c % column.len()]).collect();

        // Each layer gets half of the FR4 to its neighbours.
        let total = board.height_mm() * 1e-3;
        let gap = total / (nl.max(2) - 1) as f64;
        let fr4 = |l: usize| match nl {
            1 => total,
            _ if l == 0 || l == nl - 1 => gap / 2.0,
            _ => gap,
        };
        let copper_m = |l: usize| grid.thickness_mm[l] * 1e-3;
        let mut capacity = vec![0.0; n];
        for c in (0..n).filter(|c| on_board[*c]) {
            let (l, _, _) = grid.split(c);
            let metal = if copper(c) { copper_m(l) } else { 0.0 };
            capacity[c] = area * (t.cv_copper * metal + t.cv_fr4 * fr4(l));
        }
        // Between two cells of one layer. Copper of two nets has a gap that is smaller than a cell.
        let side = |c: usize, d: usize| {
            if !on_board[c] || !on_board[d] {
                return 0.0;
            }
            let (l, _, _) = grid.split(c);
            let split = copper(c) && copper(d) && raster.net[c] != raster.net[d];
            let sheet = |c: usize| {
                let metal = if copper(c) && !split {
                    copper_m(l)
                } else {
                    0.0
                };
                t.k_copper * metal + t.k_fr4_in_plane * fr4(l)
            };
            harmonic(sheet(c), sheet(d))
        };
        let mut model = Model {
            right: vec![0.0; n],
            down: vec![0.0; n],
            below: vec![0.0; n],
            capacity,
            fixed: vec![f64::NAN; n],
            h: [t.h; 2],
            emissivity: [t.emissivity; 2],
            ambient_c: t.ambient_c,
            board: Vec::new(),
            grid: grid.clone(),
        };
        for c in 0..n {
            let (l, ix, iy) = grid.split(c);
            if ix + 1 < grid.nx {
                model.right[c] = side(c, c + 1);
            }
            if iy + 1 < grid.ny {
                model.down[c] = side(c, c + grid.nx);
            }
            if l + 1 < nl && on_board[c] {
                model.below[c] = t.k_fr4_through * area / gap;
            }
        }
        // Barrels of vias and of plated pad holes, spread over the cells of the hole.
        let vias = board
            .vias
            .iter()
            .map(|v| (v.pos, v.drill, dc::via_span(&grid, &v.layers)));
        let pads = board.footprints.iter().flat_map(|f| &f.pads);
        let holes = pads.filter(|p| p.is_copper()).filter_map(|p| {
            let layers = dc::via_span(&grid, &p.layers);
            p.drill.map(|d| (p.pos, d, layers))
        });
        for (at, drill, span) in vias.chain(holes).filter(|h| h.1 > 0.0) {
            let wall = |length_m: f64| {
                let outer = drill / 2.0 * 1e-3;
                let inner = (outer - cfg.dc.plating_um * 1e-6).max(0.0);
                let ring = std::f64::consts::PI * (outer * outer - inner * inner);
                t.k_copper * ring / length_m
            };
            let r = drill / 2.0;
            let mut cells = cells_in(&grid, (at.0 - r, at.1 - r), (at.0 + r, at.1 + r));
            cells.retain(|(ix, iy)| crate::geom::dist(grid.centre(*ix, *iy), at) <= r);
            if cells.is_empty() {
                cells.push(grid.cell_of(at));
            }
            let g = wall(gap) / cells.len() as f64;
            for l in span.iter().take(span.len().saturating_sub(1)) {
                for (ix, iy) in &cells {
                    let c = grid.index(*l, *ix, *iy);
                    if on_board[c] {
                        model.below[c] += g;
                    }
                }
            }
        }
        model.board = on_board;
        model.hold(cfg, painted)?;
        Ok(model)
    }

    /// Set the cells of `[[fixed_temperature]]`.
    fn hold(&mut self, cfg: &Config, p: &Painted) -> Result<(), LayoutError> {
        let mut owner: Vec<Option<&str>> = vec![None; self.board.len()];
        for f in &cfg.thermal.fixed {
            let cells: Vec<usize> = match &f.place {
                DcPlace::Pad(name) => pad_cells(p, name),
                DcPlace::Area { layer, from, to } => {
                    let lo = (from.0.min(to.0), from.1.min(to.1));
                    let hi = (from.0.max(to.0), from.1.max(to.1));
                    let l = self.grid.layer(layer).expect("checked layer");
                    let all = cells_in(&self.grid, lo, hi);
                    let all = all.iter().map(|(ix, iy)| self.grid.index(l, *ix, *iy));
                    all.filter(|c| self.board[*c]).collect()
                }
            };
            if cells.is_empty() {
                let what = format!(
                    "fixed_temperature '{}' touches no cell of the board",
                    f.name
                );
                return Err(setup(what));
            }
            for c in cells {
                if let Some(other) = owner[c].replace(&f.name) {
                    let what = format!("'{other}' and '{}' hold the same place", f.name);
                    return Err(setup(what));
                }
                self.fixed[c] = f.temperature_c.unwrap_or(self.ambient_c);
            }
        }
        Ok(())
    }

    /// Is the temperature of cell `c` an unknown?
    pub fn is_free(&self, c: usize) -> bool {
        self.board[c] && self.fixed[c].is_nan()
    }

    /// Does any heat leave the board in a steady state?
    pub fn has_exit(&self) -> bool {
        self.h.iter().chain(&self.emissivity).any(|v| *v > 0.0)
            || self.fixed.iter().any(|t| !t.is_nan())
    }

    /// Start temperatures: `start` in free cells, the held value in fixed ones, NaN beside the board.
    pub fn start(&self, start: f64) -> Vec<f64> {
        let cells = self.board.iter().zip(&self.fixed);
        cells
            .map(|(board, fixed)| match (board, fixed.is_nan()) {
                (false, _) => f64::NAN,
                (true, true) => start,
                (true, false) => *fixed,
            })
            .collect()
    }

    /// Every conductance between two cells.
    fn each_link(&self, mut f: impl FnMut(usize, usize, f64)) {
        let layer = self.grid.nx * self.grid.ny;
        for (list, step) in [
            (&self.right, 1),
            (&self.down, self.grid.nx),
            (&self.below, layer),
        ] {
            for (c, g) in list.iter().enumerate().filter(|(_, g)| **g > 0.0) {
                f(c, c + step, *g);
            }
        }
    }

    /// Add the heat that conduction takes out of every cell to `y`.
    fn conduct(&self, t: &[f64], y: &mut [f64]) {
        self.each_link(|a, b, g| {
            let q = g * (t[a] - t[b]);
            y[a] += q;
            y[b] -= q;
        });
    }

    /// The matrix of one Newton step: conduction and `ground`, only between free cells.
    fn matrix(&self, free: &[bool], mut ground: Vec<f64>) -> Csr {
        let (n, nx, layer) = (free.len(), self.grid.nx, self.grid.nx * self.grid.ny);
        let (mut start, mut col, mut g) = (vec![0], Vec::new(), Vec::new());
        for c in 0..n {
            // The six neighbours in the order of their cells.
            let before = [(&self.below, layer), (&self.down, nx), (&self.right, 1)];
            let before = before.map(|(list, step)| c.checked_sub(step).map(|d| (d, list[d])));
            let after = [(&self.right, 1), (&self.down, nx), (&self.below, layer)];
            let after = after.map(|(list, step)| Some((c + step, list[c])));
            let near = before.into_iter().chain(after).flatten();
            for (d, link) in near.filter(|(_, link)| free[c] && *link > 0.0) {
                if free[d] {
                    col.push(d);
                    g.push(link);
                } else {
                    ground[c] += link;
                }
            }
            start.push(col.len());
        }
        Csr {
            n,
            ground,
            start,
            col,
            g,
        }
    }

    /// Sides (0 front, 1 back) with which cell `c` touches the air.
    fn sides(&self, c: usize) -> impl Iterator<Item = usize> {
        let (l, last) = (self.grid.split(c).0, self.grid.layers.len() - 1);
        [(l == 0, 0), (l == last, 1)]
            .into_iter()
            .filter_map(|(is, side)| is.then_some(side))
    }

    fn cell_area(&self) -> f64 {
        self.grid.h * self.grid.h * 1e-6
    }

    /// Heat from cell `c` at `t` °C to the air by convection and by radiation, W.
    fn to_air(&self, c: usize, t: f64) -> (f64, f64) {
        let (k, ambient) = (t - ABSOLUTE_ZERO_C, self.ambient_c - ABSOLUTE_ZERO_C);
        let rise = t - self.ambient_c;
        // T⁴ − Ta⁴ without loss of digits near ambient.
        let fourth = (k * k + ambient * ambient) * (k + ambient) * rise;
        self.sides(c).fold((0.0, 0.0), |(conv, rad), s| {
            let area = self.cell_area();
            (
                conv + self.h[s] * area * rise,
                rad + self.emissivity[s] * SIGMA_SB * area * fourth,
            )
        })
    }

    /// Slope of [`Model::to_air`] over the temperature, W/K.
    fn to_air_slope(&self, c: usize, t: f64) -> f64 {
        let k = t - ABSOLUTE_ZERO_C;
        let slope = |s: usize| self.h[s] + 4.0 * self.emissivity[s] * SIGMA_SB * k * k * k;
        self.sides(c).map(|s| slope(s) * self.cell_area()).sum()
    }

    /// Heat that leaves every free cell less the heat `q` that it gets, W.
    fn excess(&self, t: &[f64], q: &[f64]) -> Vec<f64> {
        let mut r = vec![0.0; t.len()];
        self.conduct(t, &mut r);
        for c in 0..t.len() {
            if self.is_free(c) {
                let (conv, rad) = self.to_air(c, t[c]);
                r[c] += conv + rad - q[c];
            } else {
                r[c] = 0.0;
            }
        }
        r
    }

    /// Temperatures at the end of a step of `dt` seconds from `before` (backward Euler), or without
    /// `step` the steady state. `q`: heat per cell in W. `t`: first guess, then the result. Newton
    /// steps for the radiation, each solved by conjugate gradients (E0902).
    pub fn advance(
        &self,
        step: Option<(&[f64], f64)>,
        q: &[f64],
        t: &mut [f64],
        max_iterations: usize,
    ) -> Result<(), LayoutError> {
        let free: Vec<bool> = (0..t.len()).map(|c| self.is_free(c)).collect();
        let heat: Vec<f64> = q
            .iter()
            .zip(&free)
            .map(|(q, f)| if *f { *q } else { 0.0 })
            .collect();
        let per_k = |c: usize| step.map_or(0.0, |(_, dt)| self.capacity[c] / dt);
        let mut scale = 0.0;
        let mut last = f64::INFINITY;
        for _ in 0..MAX_NEWTON {
            let mut r = self.excess(t, q);
            if let Some((before, _)) = step {
                for c in (0..t.len()).filter(|c| free[*c]) {
                    r[c] += per_k(c) * (t[c] - before[c]);
                }
            }
            let extra = |c: usize| {
                if free[c] {
                    per_k(c) + self.to_air_slope(c, t[c])
                } else {
                    0.0
                }
            };
            let extra: Vec<f64> = (0..t.len()).map(extra).collect();
            let matrix = self.matrix(&free, extra);
            if scale == 0.0 {
                let start = step.map_or(0.0, |(before, _)| norm(&self.excess(before, q)));
                scale = norm(&heat) + start + SMALL_K * norm(&matrix.diag());
            }
            let left = norm(&r);
            if left <= TOLERANCE * scale || (left <= FLOOR * scale && left >= last) {
                return Ok(());
            }
            last = left;
            for r in &mut r {
                *r = -*r;
            }
            // A little below the limit: the next residual is counted again from the temperatures.
            let limits = (
                (0.5 * TOLERANCE * scale / left).min(0.1),
                (0.5 * FLOOR * scale / left).min(0.1),
            );
            let res = solver::cg_from(
                &matrix,
                &r,
                vec![0.0; t.len()],
                limits,
                max_iterations,
                &|| false,
            );
            if !res.converged {
                return Err(no_convergence(res.residual));
            }
            for (t, d) in t.iter_mut().zip(&res.x).filter(|(t, _)| !t.is_nan()) {
                *t += d;
            }
        }
        Err(no_convergence(last / scale))
    }

    /// Energy of the step from `before` to `after` in `dt` seconds, counted from the temperatures.
    /// Without `before` the power of the steady state `after`. `q` counts only in fixed cells; the
    /// caller adds the input.
    pub fn balance(&self, before: Option<&[f64]>, after: &[f64], q: &[f64], dt: f64) -> Balance {
        let mut b = Balance::default();
        for c in (0..after.len()).filter(|c| self.board[*c]) {
            if !self.is_free(c) {
                // Heat made in a held cell goes straight into the holder.
                b.fixed += q[c] * dt;
                continue;
            }
            if let Some(before) = before {
                b.stored += self.capacity[c] * (after[c] - before[c]);
            }
            let (conv, rad) = self.to_air(c, after[c]);
            b.convection += conv * dt;
            b.radiation += rad * dt;
            b.least += 1e-6 * self.capacity[c];
        }
        self.each_link(|x, y, g| {
            let flow = g * (after[x] - after[y]) * dt;
            match (self.is_free(x), self.is_free(y)) {
                (true, false) => b.fixed += flow,
                (false, true) => b.fixed -= flow,
                _ => {}
            }
        });
        b
    }
}

fn no_convergence(residual: f64) -> LayoutError {
    let what = format!("solver did not converge (residual {residual:.3e})");
    LayoutError::input("E0902", what)
}

/// Columns and rows of the cells with their centre in the box.
pub(crate) fn cells_in(
    grid: &Grid,
    lo: crate::geom::Pt,
    hi: crate::geom::Pt,
) -> Vec<(usize, usize)> {
    let Some((x0, x1, y0, y1)) = grid.range(lo, hi) else {
        return Vec::new();
    };
    (y0..=y1)
        .flat_map(|iy| (x0..=x1).map(move |ix| (ix, iy)))
        .collect()
}

/// Copper cells of all pads with the name `REF.PAD`.
pub(crate) fn pad_cells(p: &Painted, name: &str) -> Vec<usize> {
    let pads = p.kinds.iter().zip(&p.cells);
    pads.filter(|(k, _)| matches!(k, GroupKind::Pad(n) if n == name))
        .flat_map(|(_, cells)| cells.iter().copied())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One layer of `nx` cells of 1 mm in a row, at 25 °C air, without radiation.
    fn row(nx: usize, h: f64) -> Model {
        Model {
            grid: Grid {
                origin: (0.0, 0.0),
                h: 1.0,
                nx,
                ny: 1,
                layers: vec!["F.Cu".to_owned()],
                thickness_mm: vec![0.035],
            },
            right: vec![0.0; nx],
            down: vec![0.0; nx],
            below: vec![0.0; nx],
            capacity: vec![2.0; nx],
            board: vec![true; nx],
            fixed: vec![f64::NAN; nx],
            h: [h; 2],
            emissivity: [0.0; 2],
            ambient_c: 25.0,
        }
    }

    #[test]
    fn the_harmonic_mean_of_two_sheets_is_zero_without_either() {
        assert_eq!(harmonic(1.0, 3.0), 1.5);
        assert_eq!(harmonic(0.0, 3.0), 0.0);
        assert_eq!(harmonic(0.0, 0.0), 0.0);
    }

    #[test]
    fn one_cell_in_air_reaches_the_temperature_of_newton_cooling() {
        // Both faces of 1 mm² with h = 10: G = 2e-5 W/K, so 0.001 W gives 50 K.
        let m = row(1, 10.0);
        let mut t = m.start(25.0);
        m.advance(None, &[1e-3], &mut t, 100).expect("valid");
        // Solver tolerance 1e-10 of the heat.
        assert!((t[0] - 75.0).abs() < 1e-6, "{t:?}");
    }

    #[test]
    fn one_backward_euler_step_shares_the_heat_with_store_and_air() {
        // C/dt (T - 25) + G (T - 25) = q with C = 2 J/K, dt = 1000 s: (2e-3 + 2e-5) x = 1e-3.
        let m = row(1, 10.0);
        let before = m.start(25.0);
        let mut t = before.clone();
        m.advance(Some((&before, 1000.0)), &[1e-3], &mut t, 100)
            .expect("valid");
        let rise = 1e-3 / (2e-3 + 2e-5);
        assert!((t[0] - 25.0 - rise).abs() < 1e-6, "{t:?}");
        let b = m.balance(Some(&before), &t, &[1e-3], 1000.0);
        assert!((b.stored - 2.0 * rise).abs() < 1e-5, "{b:?}");
        assert!((b.convection - 2e-5 * rise * 1000.0).abs() < 1e-7, "{b:?}");
    }

    #[test]
    fn a_held_cell_keeps_its_temperature_and_takes_the_heat() {
        // 1 W into the free cell, 0.5 W/K to the held one, no air: 2 K above it.
        let mut m = row(2, 0.0);
        m.right[0] = 0.5;
        m.fixed[1] = 40.0;
        assert!(m.has_exit());
        let mut t = m.start(25.0);
        assert_eq!(t, [25.0, 40.0]);
        m.advance(None, &[1.0, 7.0], &mut t, 100).expect("valid");
        assert!((t[0] - 42.0).abs() < 1e-6 && t[1] == 40.0, "{t:?}");
        let b = m.balance(None, &t, &[1.0, 0.0], 1.0);
        assert!((b.fixed - 1.0).abs() < 1e-6, "{b:?}");
        // The same with the held cell first in the link.
        (m.fixed[0], m.fixed[1]) = (40.0, f64::NAN);
        let mut t = m.start(25.0);
        m.advance(None, &[0.0, 1.0], &mut t, 100).expect("valid");
        let b = m.balance(None, &t, &[0.0, 1.0], 1.0);
        assert!((b.fixed - 1.0).abs() < 1e-6, "{b:?}");
    }

    #[test]
    fn a_board_without_air_or_held_cell_has_no_exit_and_holes_have_no_temperature() {
        let mut m = row(2, 0.0);
        m.board[1] = false;
        assert!(!m.has_exit());
        assert!(!m.is_free(1));
        assert!(m.start(30.0)[1].is_nan());
    }

    #[test]
    fn the_error_of_a_balance_is_the_missing_part_of_all_that_went_in() {
        let b = Balance {
            electrical: 3.0,
            parts: 1.0,
            stored: 1.0,
            convection: 4.0,
            radiation: -1.0,
            fixed: 0.0,
            least: 0.0,
        };
        // In: 3 + 1 + 1 (radiation coming in) = 5; missing: 4 - 1 - (4 - 1) = 0.
        assert_eq!(b.error(), 0.0);
        let off = Balance { stored: 0.5, ..b };
        assert_eq!(off.error(), 0.5 / 5.0);
        // A run that moves hardly any heat is measured against `least`.
        let small = Balance {
            stored: -1e-9,
            least: 1.0,
            ..Balance::default()
        };
        assert_eq!(small.error(), 1e-9);
    }
}
