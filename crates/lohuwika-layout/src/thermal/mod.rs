// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `thermal` (LoHuWiKa#037): temperature of the board over time from the losses of the copper
//! (`dc`, LoHuWiKa#036) and of the parts. Hotter copper has more resistance and moves the current:
//! every time step repeats current and temperature until they fit. Format: `docs/api/layout.md`.
//!
//! [`model`] holds the heat network, this module the coupling, [`output`] the files and the JSON.

pub mod config;
pub mod model;
pub mod output;

use std::path::Path;

use crate::board::{Board, Side};
use crate::config::{Config, DcConfig};
use crate::dc::raster::Grid;
use crate::dc::{self, GroupKind, Painted, Solution};
use crate::geom::{BBox, Pt};
use crate::info::natural_cmp;
use crate::mech::outline;
use crate::sexpr::Sx;
use crate::{Direction, LayoutError, ToolOutput};

use model::{cells_in, pad_cells, Balance, Model};

/// 0 K in °C.
pub const ABSOLUTE_ZERO_C: f64 = -273.15;
/// Above it the model is not valid (E0911): FR4 is gone, copper melts at 1085 °C.
pub const MAX_C: f64 = 1000.0;
/// Current and temperature fit when no cell changes more than this between two rounds, K.
pub const COUPLING_K: f64 = 0.01;
/// Residual of the current after t = 0, relative to the injected current: tolerance and what round-off
/// may leave. Far below the 1e-6 of the energy balance.
const CURRENT_LIMITS: (f64, f64) = (1e-10, 1e-9);
/// Most rounds of current and temperature in one time step (E0910).
pub const MAX_COUPLING: usize = 50;
/// Largest grid (cells of all layers) of this tool; a run needs about 1 kB per cell.
pub const MAX_CELLS: usize = 5_000_000;
/// Most time steps of one run.
pub const MAX_STEPS: f64 = 1e7;

/// A problem of the set-up (E0903), as in `dc`.
fn setup(message: String) -> LayoutError {
    LayoutError::input("E0903", message)
}

/// Part of the board that `CSV` and JSON name: a footprint and its area.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub name: String,
    pub layer: usize,
    /// Box around the pads.
    pub area: BBox,
    cells: Vec<usize>,
}

/// The board at one time.
#[derive(Clone, Debug)]
pub struct State {
    /// `None`: steady state.
    pub t_s: Option<f64>,
    /// °C per cell; NaN beside the board.
    pub temperature: Vec<f64>,
    /// `None` without a `[[dc_source]]`.
    pub current: Option<Solution>,
    /// Of the time step that ends here (J), or of the steady state (W).
    pub balance: Balance,
    /// Loss in the copper in the same unit, from the cells.
    pub joule: f64,
    /// Rounds of current and temperature.
    pub rounds: usize,
}

impl State {
    /// Highest temperature and its cell.
    pub fn hottest(&self) -> (f64, usize) {
        hottest(&self.temperature)
    }
}

fn hottest(t: &[f64]) -> (f64, usize) {
    let cells = t.iter().enumerate().filter(|(_, t)| !t.is_nan());
    cells.fold((f64::NEG_INFINITY, 0), |best, (c, t)| {
        if *t > best.0 {
            (*t, c)
        } else {
            best
        }
    })
}

/// Sums over all time steps.
#[derive(Clone, Debug, Default)]
pub struct Totals {
    pub steps: usize,
    pub energy: Balance,
    pub joule: f64,
    /// Largest [`Balance::error`] of a step.
    pub error: f64,
    pub rounds: usize,
}

/// Number of steps to `t_end`; the last one may be shorter.
pub fn steps(t_end: f64, dt: f64) -> f64 {
    (t_end / dt - 1e-9).ceil().max(1.0)
}

/// `t` without the rounding noise of `n · dt`.
pub fn time_text(t: f64) -> String {
    let rounded: f64 = format!("{t:.11e}").parse().unwrap_or(t);
    rounded.to_string()
}

/// Parts whose resistance follows from the run (fuses of `scenario`, LoHuWiKa#039).
pub(crate) trait Devices {
    /// Ports and parts with the resistances of now.
    fn dc(&self) -> &DcConfig;
    /// Set the resistances for the end of the step from its current and its temperatures. Returns the
    /// largest relative difference between a wanted resistance and the one that `s` used.
    fn update(&mut self, s: &Solution, t: &[f64]) -> f64;
}

/// The resistances of the config.
struct Constant<'a>(&'a DcConfig);

impl Devices for Constant<'_> {
    fn dc(&self) -> &DcConfig {
        self.0
    }
    fn update(&mut self, _: &Solution, _: &[f64]) -> f64 {
        0.0
    }
}

/// Resistances fit when none changes more than this between two rounds, relative.
const DEVICES_FIT: f64 = 1e-7;

/// A board that is ready to run.
pub struct Thermal<'a> {
    board: &'a Board,
    cfg: &'a Config,
    painted: Painted,
    pub model: Model,
    /// `REF.PAD` and its copper cells.
    pub pads: Vec<(String, Vec<usize>)>,
    pub parts: Vec<Part>,
    /// Heat of `[[heat_source]]` per cell, W.
    part_heat: Vec<f64>,
    /// Copper cells of the two pads of every `[[dc_element]]`.
    element_pads: Vec<[Vec<usize>; 2]>,
    pub warnings: Vec<String>,
}

impl<'a> Thermal<'a> {
    /// `root`: the parsed board file, for the shape of the outline.
    pub fn new(board: &'a Board, root: &Sx, cfg: &'a Config) -> Result<Self, LayoutError> {
        if has_current(cfg) {
            dc::check_ports(&cfg.dc)?;
        }
        let grid = dc::grid(board, &cfg.dc)?;
        if grid.cells() > MAX_CELLS {
            let what = format!("grid has {} cells; raise grid_mm", grid.cells());
            return Err(LayoutError::input("E0901", what));
        }
        let painted = dc::paint(board, &cfg.dc, grid);
        let mut warnings = painted.warnings.clone();
        let shape = match outline::read(root) {
            Ok((shape, _)) => Some(shape),
            Err(e) => {
                let what = format!("{}; the box of the grid counts as board", e.message);
                warnings.push(what);
                None
            }
        };
        let model = Model::new(board, cfg, &painted, shape.as_ref())?;
        let parts = parts(board, &model);
        let mut part_heat = vec![0.0; model.board.len()];
        for s in &cfg.thermal.heat_sources {
            let part = parts.iter().find(|p| p.name == s.reference);
            let part = part.ok_or_else(|| {
                let what = format!("heat_source '{}' has no area on the board", s.reference);
                setup(what)
            })?;
            for c in &part.cells {
                part_heat[*c] += s.power_w / part.cells.len() as f64;
            }
        }
        let mut pads: Vec<(String, Vec<usize>)> = Vec::new();
        for k in &painted.kinds {
            if let GroupKind::Pad(name) = k {
                let number = name.split_once('.').map_or("", |n| n.1);
                if !number.is_empty() && !pads.iter().any(|p| p.0 == *name) {
                    pads.push((name.clone(), pad_cells(&painted, name)));
                }
            }
        }
        pads.retain(|p| !p.1.is_empty());
        pads.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let both = |e: &crate::config::DcElement| e.pads.each_ref().map(|p| pad_cells(&painted, p));
        Ok(Thermal {
            element_pads: cfg.dc.elements.iter().map(both).collect(),
            board,
            cfg,
            painted,
            model,
            pads,
            parts,
            part_heat,
            warnings,
        })
    }

    pub(crate) fn painted(&self) -> &Painted {
        &self.painted
    }

    pub fn grid(&self) -> &Grid {
        &self.model.grid
    }

    /// Mean temperature of `cells`.
    pub fn mean(&self, t: &[f64], cells: &[usize]) -> f64 {
        cells.iter().map(|c| t[*c]).sum::<f64>() / cells.len() as f64
    }

    /// Current at the temperatures `t`; `near`: voltages near the solution.
    pub(crate) fn current(
        &self,
        dc: &DcConfig,
        t: &[f64],
        near: Option<&[f64]>,
    ) -> Result<Option<Solution>, LayoutError> {
        if !has_current(self.cfg) {
            return Ok(None);
        }
        // `dc` has a fixed temperature coefficient: give it the temperature with the same resistance.
        let k = self.cfg.thermal.tempco / dc::ALPHA;
        let same: Vec<f64> = t.iter().map(|t| 20.0 + k * (t - 20.0)).collect();
        let near = near.map(|v| (v, CURRENT_LIMITS));
        dc::solve_painted(self.board, dc, &self.painted, Some(&same), near, &|| false).map(Some)
    }

    /// Heat per cell, W: `[[heat_source]]`, loss of the copper, own loss of parts.
    fn heat(&self, current: Option<&Solution>) -> Vec<f64> {
        let mut q = self.part_heat.clone();
        let Some(s) = current else {
            return q;
        };
        for (q, loss) in q.iter_mut().zip(&s.loss) {
            *q += loss;
        }
        // Parts whose loss follows from their current: half of it goes into each pad. The fuses of
        // LoHuWiKa#039 belong here.
        for (e, pads) in s.elements.iter().zip(&self.element_pads) {
            for cells in pads {
                for c in cells {
                    q[*c] += e.loss_w / 2.0 / cells.len() as f64;
                }
            }
        }
        q
    }

    /// Repeat current and temperature until they fit. `step`: temperatures before the step and its
    /// length; `None`: steady state. `guess`: first temperatures.
    pub(crate) fn couple(
        &self,
        devices: &mut dyn Devices,
        step: Option<(&[f64], f64)>,
        mut guess: Vec<f64>,
        near: Option<&[f64]>,
        t_s: Option<f64>,
    ) -> Result<State, LayoutError> {
        let mut last: Option<Solution> = None;
        for round in 1..=MAX_COUPLING {
            let start = last.as_ref().map(|s| &s.voltage[..]).or(near);
            let current = self.current(devices.dc(), &guess, start)?;
            let q = self.heat(current.as_ref());
            let mut t = guess.clone();
            let limit = self.cfg.dc.max_iterations;
            self.model.advance(step, &q, &mut t, limit)?;
            let (max, c) = hottest(&t);
            if max > MAX_C {
                let (_, ix, iy) = self.grid().split(c);
                let (x, y) = self.grid().centre(ix, iy);
                let what =
                    format!("temperature {max:.1} °C at ({x:.3}, {y:.3}) mm; model not valid");
                return Err(LayoutError::input("E0911", what));
            }
            let change = t.iter().zip(&guess).map(|(a, b)| (a - b).abs());
            let change = change.filter(|d| !d.is_nan()).fold(0.0, f64::max);
            let moved = current.as_ref().map_or(0.0, |s| devices.update(s, &t));
            if current.is_none() || change < COUPLING_K && moved < DEVICES_FIT {
                let dt = step.map_or(1.0, |s| s.1);
                let mut balance = self.model.balance(step.map(|s| s.0), &t, &q, dt);
                // Not from the cells: the balance then also checks how the heat was spread.
                balance.electrical = current.as_ref().map_or(0.0, |s| s.port_power_w) * dt;
                let parts = self.cfg.thermal.heat_sources.iter();
                // An empty sum is -0.
                balance.parts = (parts.map(|s| s.power_w).sum::<f64>() + 0.0) * dt;
                return Ok(State {
                    t_s,
                    joule: current.as_ref().map_or(0.0, |s| s.copper_loss_w) * dt,
                    temperature: t,
                    current,
                    balance,
                    rounds: round,
                });
            }
            guess = t;
            last = current;
        }
        let when = t_s.map_or("in the steady state".to_owned(), |t| {
            format!("at t = {} s", time_text(t))
        });
        let what = format!("electro-thermal coupling did not converge {when}");
        Err(LayoutError::input("E0910", what))
    }

    /// Run to `t_end` seconds, then to the steady state if wanted. `visit` gets the state at t = 0
    /// and after every step; returns the last state.
    pub fn run(
        &self,
        t_end: Option<f64>,
        steady: bool,
        visit: &mut dyn FnMut(&State) -> Result<(), LayoutError>,
    ) -> Result<(State, Totals), LayoutError> {
        let set = &self.cfg.thermal;
        if steady && !self.model.has_exit() {
            let what = "no steady state: no heat leaves the board (h and emissivity are 0, no \
                        [[fixed_temperature]])";
            return Err(setup(what.to_owned()));
        }
        let n = t_end.map_or(0.0, |end| steps(end, set.dt));
        if n > MAX_STEPS {
            return Err(setup(format!("{n:.0} time steps; raise dt")));
        }
        let constant = &mut Constant(&self.cfg.dc);
        let start = self.model.start(set.start_c.unwrap_or(set.ambient_c));
        let mut state = State {
            t_s: Some(0.0),
            current: self.current(&self.cfg.dc, &start, None)?,
            temperature: start,
            balance: Balance::default(),
            joule: 0.0,
            rounds: 0,
        };
        visit(&state)?;
        let mut totals = Totals::default();
        if let Some(end) = t_end {
            let mut before: Option<State> = None;
            for k in 1..=n as usize {
                let last = k == n as usize;
                let from = (k - 1) as f64 * set.dt;
                let (now, dt) = if last {
                    (end, end - from)
                } else {
                    (k as f64 * set.dt, set.dt)
                };
                // First guess: temperatures and voltages go on as in the step before.
                let ahead = |old: &[f64], older: &[f64]| -> Vec<f64> {
                    let pairs = old.iter().zip(older);
                    pairs.map(|(t, b)| t + (t - b) * dt / set.dt).collect()
                };
                let guess = match &before {
                    Some(b) => ahead(&state.temperature, &b.temperature),
                    None => state.temperature.clone(),
                };
                let volts = match (&state.current, before.and_then(|b| b.current)) {
                    (Some(s), Some(b)) => Some(ahead(&s.voltage, &b.voltage)),
                    (s, _) => s.as_ref().map(|s| s.voltage.clone()),
                };
                let step = Some((&state.temperature[..], dt));
                let new = self.couple(constant, step, guess, volts.as_deref(), Some(now))?;
                totals.add(&new);
                visit(&new)?;
                before = Some(std::mem::replace(&mut state, new));
            }
        }
        if steady {
            let guess = state.temperature.clone();
            let near = state.current.as_ref().map(|s| &s.voltage[..]);
            state = self.couple(constant, None, guess, near, None)?;
            visit(&state)?;
        }
        Ok((state, totals))
    }
}

/// Is there a current to calculate? Heat sources alone need none.
fn has_current(cfg: &Config) -> bool {
    !(cfg.dc.sources.is_empty() && cfg.dc.sinks.is_empty())
}

impl Totals {
    fn add(&mut self, s: &State) {
        let (sum, b) = (&mut self.energy, &s.balance);
        sum.electrical += b.electrical;
        sum.parts += b.parts;
        sum.stored += b.stored;
        sum.convection += b.convection;
        sum.radiation += b.radiation;
        sum.fixed += b.fixed;
        self.joule += s.joule;
        self.steps += 1;
        // Not `max`: it would hide a NaN.
        if b.error().is_nan() || b.error() > self.error {
            self.error = b.error();
        }
        self.rounds = self.rounds.max(s.rounds);
    }
}

/// Every footprint with pads that lies on the board, in natural order. A reference that several
/// footprints have names the first one, as [`Board::footprint`].
fn parts(board: &Board, model: &Model) -> Vec<Part> {
    let grid = &model.grid;
    let mut out: Vec<Part> = Vec::new();
    for f in &board.footprints {
        let mut corners = f.pads.iter().flat_map(|p| p.corners());
        let Some(first) = corners.next() else {
            continue;
        };
        if f.reference.is_empty() || out.iter().any(|p| p.name == f.reference) {
            continue;
        }
        let mut area = BBox::of(first);
        corners.for_each(|p: Pt| area.add(p));
        let layer = match f.side {
            Side::Front => 0,
            Side::Back => grid.layers.len() - 1,
        };
        let mut cells = cells_in(grid, area.min, area.max);
        let middle = (
            (area.min.0 + area.max.0) / 2.0,
            (area.min.1 + area.max.1) / 2.0,
        );
        let end = grid.centre(grid.nx, grid.ny);
        let inside = |v: f64, lo: f64, hi: f64| v >= lo && v < hi - grid.h / 2.0;
        if cells.is_empty()
            && inside(middle.0, grid.origin.0, end.0)
            && inside(middle.1, grid.origin.1, end.1)
        {
            // Smaller than a cell.
            cells.push(grid.cell_of(middle));
        }
        let cells = cells.iter().map(|(ix, iy)| grid.index(layer, *ix, *iy));
        let cells: Vec<usize> = cells.filter(|c| model.board[*c]).collect();
        if !cells.is_empty() {
            out.push(Part {
                name: f.reference.clone(),
                layer,
                area,
                cells,
            });
        }
    }
    out.sort_by(|a, b| natural_cmp(&a.name, &b.name));
    out
}

/// What the command line of `thermal` asks for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request<'a> {
    pub t_end: Option<f64>,
    pub steady: bool,
    pub csv: Option<&'a Path>,
    /// Time between two images and their folder.
    pub png: Option<(f64, &'a Path)>,
    pub view: Option<&'a Path>,
}

/// Values of `thermal` with a direction for `--compare`.
pub fn direction(key: &str) -> Direction {
    match key {
        "max_c" | "temperature_c" | "error_ppb" => Direction::Lower,
        _ => Direction::None,
    }
}

/// Run the tool.
pub fn run(
    board: &Board,
    root: &Sx,
    cfg: &Config,
    request: &Request<'_>,
) -> Result<ToolOutput, LayoutError> {
    let thermal = Thermal::new(board, root, cfg)?;
    let mut files = output::Files::new(&thermal, request)?;
    let (last, totals) = thermal.run(request.t_end, request.steady, &mut |s: &State| {
        files.visit(s)
    })?;
    files.finish(&last, &totals)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rest_below_a_rounding_error_adds_no_time_step() {
        for (end, dt, n) in [
            (1.0, 0.1, 10.0),
            (0.3, 0.1, 3.0),
            (1.01, 0.1, 11.0),
            (0.01, 0.1, 1.0),
            (2.1, 0.7, 3.0),
        ] {
            assert_eq!(steps(end, dt), n, "{end} {dt}");
        }
    }

    #[test]
    fn a_time_is_written_without_rounding_noise() {
        assert_eq!(time_text(0.1 + 0.2), "0.3");
        assert_eq!(time_text(12.5), "12.5");
    }

    #[test]
    fn the_hottest_cell_skips_cells_without_a_temperature() {
        assert_eq!(hottest(&[f64::NAN, 3.0, 9.0, f64::NAN, 9.0]), (9.0, 2));
    }
}
