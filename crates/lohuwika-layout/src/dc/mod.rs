// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `dc` (LoHuWiKa#036): DC current distribution and voltage drop in the copper.
//!
//! Finite volumes on a square grid per copper layer: neighbour cells of the same net are
//! joined by the sheet conductance `σ·t` (face length = distance = `grid_mm`). Pads, via
//! lands and source/sink areas are ideal conductors (one node each). Via barrels are
//! resistors between the lands of neighbouring layers. Parts between two pads are
//! resistors (`[[dc_element]]`). The network is solved by conjugate gradients.
//!
//! [`solve`] takes an optional temperature per cell (`ρ(T) = ρ20·(1 + 0.00393·(T − 20))`);
//! LoHuWiKa#037 uses it. Format and codes: `docs/api/layout.md`.

pub mod ipc;
pub mod raster;
pub mod solver;

use std::collections::BTreeMap;
use std::path::Path;

use crate::board::Board;
use crate::config::{DcConfig, DcPlace, DcPort};
use crate::geom::{BBox, Pt};
use crate::json::J;
use crate::{png, Direction, LayoutError, ToolOutput};
use raster::{Grid, Raster, NONE};

/// Conductivity of copper at 20 °C in S/m (R1).
pub const SIGMA_20: f64 = 5.96e7;
/// Temperature coefficient of the copper resistance per K (R4).
pub const ALPHA: f64 = 0.00393;
/// Largest grid (cells of all layers) before E0901 `(assumed)`.
pub const MAX_CELLS: f64 = 50e6;
/// Board thickness when the file has none, in mm ([`Board::height_mm`]).
pub const DEFAULT_BOARD_MM: f64 = 1.6;
/// Relative residual the solver aims for.
pub const TOLERANCE: f64 = 1e-13;
/// Relative residual accepted when round-off stops the solver above [`TOLERANCE`] (very
/// different conductances, e.g. a 1 ohm sink next to copper). Current conservation stays
/// far below 10⁻⁹ (R5).
pub const FLOOR: f64 = 1e-10;

/// Conductivity at `t_c` °C in S/m.
pub fn sigma(t_c: f64) -> f64 {
    SIGMA_20 / (1.0 + ALPHA * (t_c - 20.0))
}

/// Barrel resistance in ohm of a via piece `length_mm` long (R1):
/// `R = ρ·h / (π·(r_o² − r_i²))`, `r_o` = drill / 2, `r_i` = `r_o` − plating (solid when the
/// plating fills the hole).
pub fn via_resistance(drill_mm: f64, plating_um: f64, length_mm: f64, t_c: f64) -> f64 {
    let ro = drill_mm / 2.0 * 1e-3;
    let ri = (ro - plating_um * 1e-6).max(0.0);
    let area = std::f64::consts::PI * (ro * ro - ri * ri);
    length_mm * 1e-3 / (sigma(t_c) * area)
}

/// Result of one port (source or sink).
#[derive(Clone, Debug, PartialEq)]
pub struct PortResult {
    pub name: String,
    pub source: bool,
    /// Source: current into the copper. Sink: current out of the copper. A.
    pub current_a: f64,
    pub voltage_v: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElementResult {
    pub name: String,
    /// From `pads[0]` to `pads[1]`, A.
    pub current_a: f64,
    pub voltage_drop_v: f64,
    pub loss_w: f64,
}

/// One ideal conductor of the solution: a pad, a via land on one layer, or a port area.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    /// `REF.PAD`, `via <n>` (index in the board's via list) or the area name.
    pub name: String,
    /// Area of a source or sink (`from`/`to` in the config), not a pad or via.
    pub area: bool,
    /// Via index in the board's via list; `None` for pads and areas.
    pub via: Option<usize>,
    /// Layer of a via land; `None` for pads (all their layers) and areas.
    pub layer: Option<usize>,
    /// Net current from the group into the copper around it, A (negative: copper into
    /// the group). Equals what reaches the group from outside: port, part or via barrel.
    pub current_a: f64,
    /// Number of cells; 0 when the group touches no copper.
    pub cells: usize,
}

/// Everything [`solve`] finds.
#[derive(Clone, Debug, PartialEq)]
pub struct Solution {
    pub grid: Grid,
    /// Voltage per cell in V; NaN without copper or on copper without a sink.
    pub voltage: Vec<f64>,
    /// Loss per cell in W (half of every conductance's loss to each of its cells).
    pub loss: Vec<f64>,
    /// Current density per cell in A/mm²; NaN without copper, 0 in pads, vias and areas.
    pub density: Vec<f64>,
    /// x and y part of the current density per cell in A/mm² (board axes: x right, y
    /// down); NaN and 0 as [`Solution::density`] (LoHuWiKa#046).
    pub jx: Vec<f64>,
    pub jy: Vec<f64>,
    /// Net index per cell into [`Solution::nets`]; [`raster::NONE`] without copper.
    pub cell_net: Vec<u32>,
    pub nets: Vec<String>,
    /// Group index per cell into [`Solution::groups`]; [`raster::NONE`] for free copper.
    pub cell_group: Vec<u32>,
    pub groups: Vec<Group>,
    pub ports: Vec<PortResult>,
    pub elements: Vec<ElementResult>,
    /// Largest barrel current of every via of the board, A; 0 when it joins no layers or lies
    /// in a pad that joins them itself.
    pub via_current: Vec<f64>,
    /// `REF.PAD` and voltage in V of every pad on solved copper.
    pub pads: Vec<(String, f64)>,
    pub copper_loss_w: f64,
    /// Largest density, its cell (layer, x, y).
    pub max_density: (f64, String, Pt),
    /// Power that the ports give to the copper and the parts, W: Σ V·I of the sources less that of
    /// the sinks, from the values at the ports only (LoHuWiKa#037).
    pub port_power_w: f64,
    /// `|Σ in − Σ out| / Σ |in|`.
    pub conservation_error: f64,
    pub iterations: usize,
    pub unknowns: usize,
    pub copper_cells: usize,
    pub warnings: Vec<String>,
}

fn setup(message: String) -> LayoutError {
    LayoutError::input("E0903", message)
}

/// The grid of a board for `dc` (E0901, E0903). LoHuWiKa#037 uses it for its temperature
/// field.
pub fn grid(board: &Board, dc: &DcConfig) -> Result<Grid, LayoutError> {
    let layers = raster::physical_layers(board);
    if layers.is_empty() {
        return Err(setup("board has no copper layer".to_owned()));
    }
    let extent = extent(board).ok_or_else(|| setup("board has no copper".to_owned()))?;
    let h = dc.grid_mm;
    let nx = (extent.width() / h).ceil().max(1.0);
    let ny = (extent.height() / h).ceil().max(1.0);
    let cells = nx * ny * layers.len() as f64;
    if cells > MAX_CELLS {
        return Err(LayoutError::input(
            "E0901",
            format!("grid has {cells:.0} cells; raise grid_mm"),
        ));
    }
    Ok(Grid {
        origin: extent.min,
        h,
        nx: nx as usize,
        ny: ny as usize,
        layers: layers.iter().map(|l| l.0.clone()).collect(),
        thickness_mm: layers.iter().map(|l| l.1).collect(),
    })
}

/// The part of the plane that the grid covers: the outline, else the box of the copper.
pub(crate) fn extent(board: &Board) -> Option<BBox> {
    board.outline.or_else(|| copper_box(board))
}

/// Box of all copper items (board without outline).
fn copper_box(board: &Board) -> Option<BBox> {
    let mut b: Option<BBox> = None;
    let mut add = |p: Pt, r: f64| {
        for q in [(p.0 - r, p.1 - r), (p.0 + r, p.1 + r)] {
            match &mut b {
                Some(x) => x.add(q),
                None => b = Some(BBox::of(q)),
            }
        }
    };
    for f in &board.footprints {
        for p in &f.pads {
            add(p.pos, p.size.0.max(p.size.1));
        }
    }
    for t in &board.tracks {
        add(t.start, t.width / 2.0);
        add(t.end, t.width / 2.0);
        if let Some(m) = t.mid {
            add(m, t.width / 2.0);
        }
    }
    for v in &board.vias {
        add(v.pos, v.size / 2.0);
    }
    for z in &board.zones {
        for (_, pts) in &z.fills {
            for p in pts {
                add(*p, 0.0);
            }
        }
    }
    b
}

/// What a group of cells stands for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum GroupKind {
    Pad(String),
    Via { via: usize, layer: usize },
    Area(String),
}

/// Which cell faces an edge crosses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// Right face of `ca`, left face of `cb` (flow in +x).
    X,
    /// Lower face of `ca`, upper face of `cb` (flow in +y).
    Y,
    /// No face: via barrel or part.
    Other,
}

/// A conductance between two nodes; `ca`, `cb` are the cells that get its loss (`NONE`:
/// a part, not copper).
#[derive(Clone, Copy, Debug)]
struct Edge {
    a: usize,
    b: usize,
    g: f64,
    ca: usize,
    cb: usize,
    dir: Face,
}

/// E0900 for source `name`.
fn no_path(name: &str) -> LayoutError {
    LayoutError::input("E0900", format!("no path from source '{name}' to any sink"))
}

/// Painted board. The same for every temperature, so that LoHuWiKa#037 paints only once.
pub(crate) struct Painted {
    pub raster: Raster,
    /// Kind of each group.
    pub kinds: Vec<GroupKind>,
    /// Cells of each group.
    pub cells: Vec<Vec<usize>>,
    pub warnings: Vec<String>,
}

impl Painted {
    /// The groups with the current from each into the copper around it.
    pub fn groups(&self, current: &[f64]) -> Vec<Group> {
        let named = self.kinds.iter().zip(&self.cells).zip(current);
        named
            .map(|((k, cells), current)| {
                let (name, via, layer) = match k {
                    GroupKind::Pad(n) | GroupKind::Area(n) => (n.clone(), None, None),
                    GroupKind::Via { via, layer } => {
                        (format!("via {via}"), Some(*via), Some(*layer))
                    }
                };
                Group {
                    name,
                    area: matches!(k, GroupKind::Area(_)),
                    via,
                    layer,
                    current_a: *current,
                    cells: cells.len(),
                }
            })
            .collect()
    }
}

/// Paint the board into a raster with groups (pads, via lands, areas).
pub(crate) fn paint(board: &Board, dc: &DcConfig, grid: Grid) -> Painted {
    let mut warnings = Vec::new();
    let mut r = Raster::new(grid);
    let h = r.grid.h;
    let mut kinds: Vec<GroupKind> = Vec::new();
    // Zones first: tracks, vias and pads win where they overlap.
    let mut unfilled = 0;
    for z in board.zones.iter().filter(|z| !z.rule_area) {
        let net = r.net_id(z.net.as_deref());
        let polys: Vec<(Vec<usize>, &Vec<Pt>)> = if z.fills.is_empty() {
            if z.outline.len() >= 3 {
                unfilled += 1;
            }
            vec![(raster::resolve_layers(&r.grid, &z.layers), &z.outline)]
        } else {
            z.fills
                .iter()
                .map(|(l, p)| (raster::resolve_layers(&r.grid, std::slice::from_ref(l)), p))
                .collect()
        };
        for (layers, pts) in polys {
            if pts.len() < 3 {
                continue;
            }
            let (lo, hi) = raster::bounds(pts);
            for l in layers {
                r.paint(l, lo, hi, net, NONE, &|p| raster::in_polygon(pts, p));
            }
        }
    }
    if unfilled > 0 {
        warnings.push(format!(
            "{unfilled} zones are not filled; their outline is used (fill zones in KiCad)"
        ));
    }
    let mut narrow = 0;
    for t in &board.tracks {
        let Some(l) = r.grid.layer(&t.layer) else {
            continue;
        };
        let net = r.net_id(t.net.as_deref());
        if t.width < 2.0 * h {
            narrow += 1;
        }
        let w2 = t.width / 2.0;
        let pts = raster::track_pieces(t.start, t.mid, t.end, h / 2.0);
        for s in pts.windows(2) {
            let (a, b) = (s[0], s[1]);
            let lo = (a.0.min(b.0) - w2, a.1.min(b.1) - w2);
            let hi = (a.0.max(b.0) + w2, a.1.max(b.1) + w2);
            r.paint(l, lo, hi, net, NONE, &|p| raster::seg_dist(p, a, b) <= w2);
            let n = (crate::geom::dist(a, b) / (h / 2.0)).ceil() as usize;
            for k in 0..=n {
                let f = if n == 0 { 0.0 } else { k as f64 / n as f64 };
                r.paint_point(l, (a.0 + f * (b.0 - a.0), a.1 + f * (b.1 - a.1)), net, NONE);
            }
        }
    }
    if narrow > 0 {
        warnings.push(format!(
            "{narrow} tracks are narrower than 2 grid cells; lower grid_mm for exact values"
        ));
    }
    for (vi, v) in board.vias.iter().enumerate() {
        let net = r.net_id(v.net.as_deref());
        let span = via_span(&r.grid, &v.layers);
        let rad = v.size / 2.0;
        for l in span {
            let g = kinds.len() as u32;
            kinds.push(GroupKind::Via { via: vi, layer: l });
            let lo = (v.pos.0 - rad, v.pos.1 - rad);
            let hi = (v.pos.0 + rad, v.pos.1 + rad);
            let c = v.pos;
            r.paint(l, lo, hi, net, g, &|p| crate::geom::dist(p, c) <= rad);
            r.paint_point(l, v.pos, net, g);
        }
    }
    for f in &board.footprints {
        for p in &f.pads {
            if p.kind == "np_thru_hole" {
                continue;
            }
            let layers = raster::resolve_layers(&r.grid, &p.layers);
            if layers.is_empty() {
                continue;
            }
            let net = r.net_id(p.net.as_deref());
            let g = kinds.len() as u32;
            kinds.push(GroupKind::Pad(format!("{}.{}", f.reference, p.number)));
            let rad = (p.size.0 * p.size.0 + p.size.1 * p.size.1).sqrt() / 2.0;
            let lo = (p.pos.0 - rad, p.pos.1 - rad);
            let hi = (p.pos.0 + rad, p.pos.1 + rad);
            for l in layers {
                r.paint(l, lo, hi, net, g, &|q| raster::in_pad(p, q));
                r.paint_point(l, p.pos, net, g);
            }
        }
    }
    // Areas of sources and sinks: existing copper only.
    for port in dc.sources.iter().chain(&dc.sinks) {
        if let DcPlace::Area { layer, from, to } = &port.place {
            let l = r.grid.layer(layer).expect("checked layer");
            let g = kinds.len() as u32;
            kinds.push(GroupKind::Area(port.name.clone()));
            let lo = (from.0.min(to.0), from.1.min(to.1));
            let hi = (from.0.max(to.0), from.1.max(to.1));
            if let Some((x0, x1, y0, y1)) = r.grid.range(lo, hi) {
                for iy in y0..=y1 {
                    for ix in x0..=x1 {
                        let c = r.grid.index(l, ix, iy);
                        if r.net[c] != NONE && r.group[c] == NONE {
                            r.group[c] = g;
                        }
                    }
                }
            }
        }
    }
    if r.conflicts > 0 {
        warnings.push(format!(
            "{} cells have copper of two nets; lower grid_mm",
            r.conflicts
        ));
    }
    let mut cells: Vec<Vec<usize>> = vec![Vec::new(); kinds.len()];
    for (c, g) in r.group.iter().enumerate() {
        if *g != NONE {
            cells[*g as usize].push(c);
        }
    }
    Painted {
        raster: r,
        kinds,
        cells,
        warnings,
    }
}

/// Copper layers a via connects: all layers from its first to its last.
pub(crate) fn via_span(grid: &Grid, names: &[String]) -> Vec<usize> {
    let l = raster::resolve_layers(grid, names);
    match (l.first(), l.last()) {
        (Some(a), Some(b)) => (*a..=*b).collect(),
        _ => Vec::new(),
    }
}

/// Union-find root.
pub(crate) fn root(p: &mut [usize], mut i: usize) -> usize {
    while p[i] != i {
        p[i] = p[p[i]];
        i = p[i];
    }
    i
}

/// Solve the DC problem of `dc` on `board`. `temperature`: °C per grid cell (see [`grid`]);
/// `None`: `dc.temperature_c` everywhere.
pub fn solve(
    board: &Board,
    dc: &DcConfig,
    temperature: Option<&[f64]>,
) -> Result<Solution, LayoutError> {
    solve_until(board, dc, temperature, &|| false)
}

/// As [`solve`]. The solver ends early with E0902 as soon as `stop` says so.
pub fn solve_until(
    board: &Board,
    dc: &DcConfig,
    temperature: Option<&[f64]>,
    stop: &dyn Fn() -> bool,
) -> Result<Solution, LayoutError> {
    check_ports(dc)?;
    let painted = paint(board, dc, grid(board, dc)?);
    solve_painted(board, dc, &painted, temperature, None, stop)
}

/// E0903 without a source, E0900 without a sink.
pub(crate) fn check_ports(dc: &DcConfig) -> Result<(), LayoutError> {
    if dc.sources.is_empty() {
        return Err(setup(
            "dc needs at least one [[dc_source]] in the config".to_owned(),
        ));
    }
    if dc.sinks.is_empty() {
        // Eval C8: without a sink no source has a path to one.
        return Err(no_path(&dc.sources[0].name));
    }
    Ok(())
}

/// A solver for the voltages: matrix, currents, wanted and still good residual, iterations.
pub(crate) type Solver = fn(&solver::Csr, &[f64], f64, f64, usize) -> solver::CgResult;

/// As [`solve`], with another solver (LoHuWiKa#178).
pub(crate) fn solve_with(
    board: &Board,
    dc: &DcConfig,
    temperature: Option<&[f64]>,
    solver: Solver,
) -> Result<Solution, LayoutError> {
    check_ports(dc)?;
    let painted = paint(board, dc, grid(board, dc)?);
    solve_painted_with(board, dc, &painted, temperature, solver)
}

/// [`solve_with`] on a painted board, for a `dc` that passed [`check_ports`].
pub(crate) fn solve_painted_with(
    board: &Board,
    dc: &DcConfig,
    painted: &Painted,
    temperature: Option<&[f64]>,
    solver: Solver,
) -> Result<Solution, LayoutError> {
    let never = || false;
    solve_nodes(board, dc, painted, temperature, None, &never, Some(solver))
}

/// As [`solve_until`] on a painted board, for a `dc` that passed [`check_ports`]. `start`: voltage
/// per cell near the solution and the limits (tolerance, floor) of the residual; without it the solver
/// starts at 0 with [`TOLERANCE`] and [`FLOOR`].
pub(crate) fn solve_painted(
    board: &Board,
    dc: &DcConfig,
    painted: &Painted,
    temperature: Option<&[f64]>,
    start: Option<(&[f64], (f64, f64))>,
    stop: &dyn Fn() -> bool,
) -> Result<Solution, LayoutError> {
    solve_nodes(board, dc, painted, temperature, start, stop, None)
}

/// [`solve_painted`]; a `solver` of its own gets neither `start` nor `stop`.
fn solve_nodes(
    board: &Board,
    dc: &DcConfig,
    painted: &Painted,
    temperature: Option<&[f64]>,
    start: Option<(&[f64], (f64, f64))>,
    stop: &dyn Fn() -> bool,
    solver: Option<Solver>,
) -> Result<Solution, LayoutError> {
    let (r, kinds, group_cells) = (&painted.raster, &painted.kinds, &painted.cells);
    let grid = r.grid.clone();
    if let Some(t) = temperature {
        if t.len() != grid.cells() {
            return Err(setup(format!(
                "temperature field has {} cells, grid has {}",
                t.len(),
                grid.cells()
            )));
        }
    }
    let mut warnings = painted.warnings.clone();
    let temp = |c: usize| temperature.map_or(dc.temperature_c, |t| t[c]);
    let sheet = |c: usize| {
        let (l, _, _) = grid.split(c);
        sigma(temp(c)) * grid.thickness_mm[l] * 1e-3
    };

    // Nodes: groups first, then free copper cells in cell order.
    let ng = kinds.len();
    let mut node = vec![usize::MAX; grid.cells()];
    let mut free_cells = Vec::new();
    for c in 0..grid.cells() {
        if r.net[c] == NONE {
            continue;
        }
        node[c] = if r.group[c] != NONE {
            r.group[c] as usize
        } else {
            free_cells.push(c);
            ng + free_cells.len() - 1
        };
    }
    let nodes = ng + free_cells.len();
    let copper_cells = r.net.iter().filter(|n| **n != NONE).count();

    // Copper conductances.
    let mut edges: Vec<Edge> = Vec::new();
    for c in 0..grid.cells() {
        if r.net[c] == NONE {
            continue;
        }
        let (_, ix, iy) = grid.split(c);
        let right = (ix + 1 < grid.nx).then_some((c + 1, Face::X));
        let down = (iy + 1 < grid.ny).then_some((c + grid.nx, Face::Y));
        for (d, dir) in [right, down].into_iter().flatten() {
            if r.net[d] != r.net[c] {
                continue;
            }
            let (gc, gd) = (r.group[c], r.group[d]);
            if gc != NONE && gc == gd {
                continue;
            }
            let (sc, sd) = (sheet(c), sheet(d));
            let g = match (gc != NONE, gd != NONE) {
                (false, false) => 2.0 * sc * sd / (sc + sd),
                (true, false) => 2.0 * sd,
                (false, true) => 2.0 * sc,
                (true, true) => 2.0 * sc.min(sd),
            };
            edges.push(Edge {
                a: node[c],
                b: node[d],
                g,
                ca: c,
                cb: d,
                dir,
            });
        }
    }
    // Via barrels between the lands of neighbouring layers.
    let nl = grid.layers.len();
    let seg_m = board.height_mm() / (nl.max(2) - 1) as f64 * 1e-3;
    let mut lands: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (g, k) in kinds.iter().enumerate() {
        if let GroupKind::Via { via, layer } = k {
            if !group_cells[g].is_empty() {
                lands.insert((*via, *layer), g);
            }
        }
    }
    // A via in a pad (LoHuWiKa#090): the pad covers its land and takes its place.
    let land = |vi: usize, l: usize| {
        lands.get(&(vi, l)).copied().or_else(|| {
            let v = &board.vias[vi];
            let (ix, iy) = grid.cell_of(v.pos);
            let c = grid.index(l, ix, iy);
            let same_net = r
                .nets
                .get(r.net[c] as usize)
                .is_some_and(|n| n == v.net.as_deref().unwrap_or(""));
            (same_net && r.group[c] != NONE).then_some(r.group[c] as usize)
        })
    };
    let mut barrels: Vec<(usize, usize)> = Vec::new();
    let mut no_drill = 0;
    for (vi, v) in board.vias.iter().enumerate() {
        let span = via_span(&grid, &v.layers);
        if v.drill <= 0.0 {
            no_drill += usize::from(span.len() > 1);
            continue;
        }
        for w in span.windows(2) {
            let (Some(ga), Some(gb)) = (land(vi, w[0]), land(vi, w[1])) else {
                continue;
            };
            if ga == gb {
                // Inside a pad that is on both layers.
                continue;
            }
            let (ix, iy) = grid.cell_of(v.pos);
            let ca = grid.index(w[0], ix, iy);
            let cb = grid.index(w[1], ix, iy);
            let t = (temp(ca) + temp(cb)) / 2.0;
            let res = via_resistance(v.drill, dc.plating_um, seg_m * 1e3, t);
            barrels.push((edges.len(), vi));
            edges.push(Edge {
                a: ga,
                b: gb,
                g: 1.0 / res,
                ca,
                cb,
                dir: Face::Other,
            });
        }
    }
    if no_drill > 0 {
        warnings.push(format!(
            "{no_drill} vias have no drill size; they do not join layers"
        ));
    }
    // Parts.
    let pad_group: BTreeMap<&str, usize> = kinds
        .iter()
        .enumerate()
        .filter_map(|(g, k)| match k {
            GroupKind::Pad(n) if !group_cells[g].is_empty() => Some((n.as_str(), g)),
            _ => None,
        })
        .collect();
    let pad_node = |name: &str, who: &str| {
        pad_group
            .get(name)
            .copied()
            .ok_or_else(|| setup(format!("'{who}' touches no copper (pad {name})")))
    };
    let copper_edges = edges.len();
    for e in &dc.elements {
        let a = pad_node(&e.pads[0], &e.name)?;
        let b = pad_node(&e.pads[1], &e.name)?;
        edges.push(Edge {
            a,
            b,
            g: 1.0 / e.resistance,
            ca: NONE as usize,
            cb: NONE as usize,
            dir: Face::Other,
        });
    }

    // Ports.
    let port_node = |p: &DcPort| -> Result<usize, LayoutError> {
        match &p.place {
            DcPlace::Pad(a) => pad_node(a, &p.name),
            DcPlace::Area { layer, .. } => kinds
                .iter()
                .position(|k| *k == GroupKind::Area(p.name.clone()))
                .filter(|g| !group_cells[*g].is_empty())
                .ok_or_else(|| setup(format!("'{}' touches no copper (area on {layer})", p.name))),
        }
    };
    let mut used: BTreeMap<usize, &str> = BTreeMap::new();
    let mut fixed: BTreeMap<usize, f64> = BTreeMap::new();
    let mut injected: Vec<(usize, f64)> = Vec::new();
    let mut tied: Vec<(usize, f64, f64)> = Vec::new();
    let mut port_nodes = Vec::new();
    for (p, source) in dc
        .sources
        .iter()
        .map(|p| (p, true))
        .chain(dc.sinks.iter().map(|p| (p, false)))
    {
        let n = port_node(p)?;
        if let Some(other) = used.insert(n, &p.name) {
            return Err(setup(format!(
                "'{other}' and '{}' use the same copper",
                p.name
            )));
        }
        match (source, p.current, p.resistance) {
            (true, Some(i), _) => injected.push((n, i)),
            (_, _, Some(res)) => tied.push((n, 1.0 / res, p.voltage.unwrap_or(0.0))),
            _ => {
                fixed.insert(n, p.voltage.unwrap_or(0.0));
            }
        }
        port_nodes.push((p, source, n));
    }

    // Connectivity (E0900).
    let mut parent: Vec<usize> = (0..nodes).collect();
    for e in &edges {
        let (a, b) = (root(&mut parent, e.a), root(&mut parent, e.b));
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut sink_comp = vec![false; nodes];
    let mut anchored = vec![false; nodes];
    for (_, source, n) in &port_nodes {
        let c = root(&mut parent, *n);
        if !source {
            sink_comp[c] = true;
        }
    }
    for n in fixed.keys().chain(tied.iter().map(|t| &t.0)) {
        let c = root(&mut parent, *n);
        anchored[c] = true;
    }
    for (p, source, n) in &port_nodes {
        let c = root(&mut parent, *n);
        if *source && !sink_comp[c] {
            return Err(no_path(&p.name));
        }
    }

    // Unknowns: nodes of anchored components that are not fixed.
    let mut unknown = vec![usize::MAX; nodes];
    let mut count = 0;
    for (n, u) in unknown.iter_mut().enumerate() {
        let c = root(&mut parent, n);
        if anchored[c] && !fixed.contains_key(&n) {
            *u = count;
            count += 1;
        }
    }
    let mut links: Vec<(usize, usize, f64)> = Vec::with_capacity(edges.len());
    let mut ground = vec![0.0; count];
    let mut rhs = vec![0.0; count];
    for e in &edges {
        let (ua, ub) = (unknown[e.a], unknown[e.b]);
        match (ua != usize::MAX, ub != usize::MAX) {
            (true, true) => links.push((ua, ub, e.g)),
            (true, false) => {
                if let Some(v) = fixed.get(&e.b) {
                    ground[ua] += e.g;
                    rhs[ua] += e.g * v;
                }
            }
            (false, true) => {
                if let Some(v) = fixed.get(&e.a) {
                    ground[ub] += e.g;
                    rhs[ub] += e.g * v;
                }
            }
            (false, false) => {}
        }
    }
    for (n, g, v) in &tied {
        if unknown[*n] != usize::MAX {
            ground[unknown[*n]] += g;
            rhs[unknown[*n]] += g * v;
        }
    }
    for (n, i) in &injected {
        if unknown[*n] != usize::MAX {
            rhs[unknown[*n]] += i;
        }
    }
    let a = solver::Csr::from_edges(count, &links, ground);
    let first = start.map(|(v, limits)| {
        let mut x = vec![0.0; count];
        for (n, u) in unknown
            .iter()
            .enumerate()
            .filter(|(_, u)| **u != usize::MAX)
        {
            let cell = match n.checked_sub(ng) {
                Some(k) => Some(free_cells[k]),
                None => group_cells[n].first().copied(),
            };
            x[*u] = cell.map(|c| v[c]).filter(|v| v.is_finite()).unwrap_or(0.0);
        }
        (x, limits)
    });
    let res = match (solver, first) {
        (Some(solve), _) => solve(&a, &rhs, TOLERANCE, FLOOR, dc.max_iterations),
        (None, Some((x, limits))) => solver::cg_from(&a, &rhs, x, limits, dc.max_iterations, stop),
        (None, None) => solver::cg_until(&a, &rhs, (TOLERANCE, FLOOR), dc.max_iterations, stop),
    };
    if !res.converged {
        return Err(LayoutError::input(
            "E0902",
            format!("solver did not converge (residual {:.3e})", res.residual),
        ));
    }
    let v_node: Vec<f64> = (0..nodes)
        .map(|n| match (fixed.get(&n), unknown[n]) {
            (Some(v), _) => *v,
            (None, u) if u != usize::MAX => res.x[u],
            _ => f64::NAN,
        })
        .collect();

    // Flows, losses, densities.
    let mut out_flow = vec![0.0; nodes];
    let mut copper_out = vec![0.0; ng];
    let mut loss = vec![0.0; grid.cells()];
    let mut face = vec![[0.0f64; 4]; grid.cells()];
    let mut copper_loss = 0.0;
    for (k, e) in edges.iter().enumerate() {
        let (va, vb) = (v_node[e.a], v_node[e.b]);
        if va.is_nan() || vb.is_nan() {
            continue;
        }
        let f = e.g * (va - vb);
        out_flow[e.a] += f;
        out_flow[e.b] -= f;
        if k < copper_edges && e.dir != Face::Other {
            if e.a < ng {
                copper_out[e.a] += f;
            }
            if e.b < ng {
                copper_out[e.b] -= f;
            }
        }
        if k < copper_edges {
            let p = e.g * (va - vb) * (va - vb);
            copper_loss += p;
            loss[e.ca] += p / 2.0;
            loss[e.cb] += p / 2.0;
            match e.dir {
                // Flow in +x through the right face of ca and the left face of cb.
                Face::X => {
                    face[e.ca][1] = f;
                    face[e.cb][0] = f;
                }
                Face::Y => {
                    face[e.ca][3] = f;
                    face[e.cb][2] = f;
                }
                Face::Other => {}
            }
        }
    }
    let mut via_current = vec![0.0f64; board.vias.len()];
    for (k, vi) in barrels {
        let e = &edges[k];
        let i = (e.g * (v_node[e.a] - v_node[e.b])).abs();
        // `max` keeps the old value for the NaN of copper without a sink.
        via_current[vi] = via_current[vi].max(i);
    }
    let mut density = vec![f64::NAN; grid.cells()];
    let mut jx_all = vec![f64::NAN; grid.cells()];
    let mut jy_all = vec![f64::NAN; grid.cells()];
    let mut voltage = vec![f64::NAN; grid.cells()];
    let mut best = (0.0, String::new(), (0.0, 0.0));
    for c in 0..grid.cells() {
        if r.net[c] == NONE {
            continue;
        }
        voltage[c] = v_node[node[c]];
        if r.group[c] != NONE {
            density[c] = 0.0;
            jx_all[c] = 0.0;
            jy_all[c] = 0.0;
            continue;
        }
        let (l, ix, iy) = grid.split(c);
        let area = grid.h * grid.thickness_mm[l];
        let jx = (face[c][0] + face[c][1]) / 2.0 / area;
        let jy = (face[c][2] + face[c][3]) / 2.0 / area;
        let j = (jx * jx + jy * jy).sqrt();
        density[c] = j;
        jx_all[c] = jx;
        jy_all[c] = jy;
        if j > best.0 {
            best = (j, grid.layers[l].clone(), grid.centre(ix, iy));
        }
    }

    let mut ports = Vec::new();
    let (mut sum_in, mut sum_out, mut sum_abs) = (0.0, 0.0, 0.0);
    // Power against the lowest port of the same copper: a large common voltage loses no digits.
    let mut lowest: BTreeMap<usize, f64> = BTreeMap::new();
    for (_, _, n) in &port_nodes {
        let low = lowest.entry(root(&mut parent, *n)).or_insert(f64::INFINITY);
        *low = low.min(v_node[*n]);
    }
    let mut port_power = 0.0;
    for (p, source, n) in &port_nodes {
        let v = v_node[*n];
        let current = if *source {
            p.current.unwrap_or(out_flow[*n])
        } else if let Some(res) = p.resistance {
            (v - p.voltage.unwrap_or(0.0)) / res
        } else {
            -out_flow[*n]
        };
        let power = current * (v - lowest[&root(&mut parent, *n)]);
        if *source {
            sum_in += current;
            sum_abs += current.abs();
            port_power += power;
        } else {
            sum_out += current;
            port_power -= power;
        }
        ports.push(PortResult {
            name: p.name.clone(),
            source: *source,
            current_a: current,
            voltage_v: v,
        });
    }
    let elements = dc
        .elements
        .iter()
        .zip(&edges[copper_edges..])
        .map(|(e, x)| {
            let drop = v_node[x.a] - v_node[x.b];
            let i = drop / e.resistance;
            ElementResult {
                name: e.name.clone(),
                current_a: i,
                voltage_drop_v: drop,
                loss_w: i * drop,
            }
        })
        .collect();
    let pads = kinds
        .iter()
        .enumerate()
        .filter_map(|(g, k)| match k {
            GroupKind::Pad(n) if !group_cells[g].is_empty() && !v_node[g].is_nan() => {
                Some((n.clone(), v_node[g]))
            }
            _ => None,
        })
        .collect();
    Ok(Solution {
        grid,
        voltage,
        loss,
        density,
        jx: jx_all,
        jy: jy_all,
        cell_net: r.net.clone(),
        nets: r.nets.clone(),
        cell_group: r.group.clone(),
        groups: painted.groups(&copper_out),
        ports,
        elements,
        via_current,
        pads,
        copper_loss_w: copper_loss,
        max_density: best,
        port_power_w: port_power,
        conservation_error: if sum_abs > 0.0 {
            (sum_in - sum_out).abs() / sum_abs
        } else {
            0.0
        },
        iterations: res.iterations,
        unknowns: count,
        copper_cells,
        warnings,
    })
}

/// Values of `dc` with a direction for `--compare`.
pub fn direction(key: &str) -> Direction {
    match key {
        "max_current_density_a_mm2"
        | "copper_loss_mw"
        | "loss_mw"
        | "conservation_error_ppb"
        | "required_mm" => Direction::Lower,
        _ => Direction::None,
    }
}

/// Run the tool: solve, write `--loss-out` and `--png`, build the JSON results. `ipc`: the
/// temperature rise of `--ipc-check`.
pub fn run(
    board: &Board,
    dc: &DcConfig,
    loss_out: Option<&Path>,
    png_out: Option<&Path>,
    ipc: Option<f64>,
) -> Result<ToolOutput, LayoutError> {
    let s = solve(board, dc, None)?;
    if let Some(p) = loss_out {
        write_file(p, &loss_file(&s))?;
    }
    if let Some(p) = png_out {
        write_file(p, &density_png(&s))?;
    }
    let mut out = results(&s, dc);
    if let Some(delta_t) = ipc {
        ipc::add(&mut out, board, &s, delta_t, dc.temperature_c);
    }
    Ok(out)
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), LayoutError> {
    write_coded(path, bytes, "E0904")
}

/// Write `bytes` to `path`; error `<code>: cannot write '<path>': <reason>` (E0904 of `dc`,
/// E0942 of `field`).
pub(crate) fn write_coded(
    path: &Path,
    bytes: &[u8],
    code: &'static str,
) -> Result<(), LayoutError> {
    std::fs::write(path, bytes)
        .map_err(|e| LayoutError::input(code, format!("cannot write '{}': {e}", path.display())))
}

/// Order by |current| descending, then by name in natural order (results lists).
pub(crate) fn by_abs_current(a_i: f64, a_name: &str, b_i: f64, b_name: &str) -> std::cmp::Ordering {
    b_i.abs()
        .total_cmp(&a_i.abs())
        .then(crate::info::natural_cmp(a_name, b_name))
}

/// `--loss-out`: one JSON header line, then the loss per cell as little-endian f64 in W,
/// order layer, row (y), column (x).
pub fn loss_file(s: &Solution) -> Vec<u8> {
    let g = &s.grid;
    let header = J::obj([
        ("format", J::str("lohuwika-dc-loss")),
        ("version", J::Int(1)),
        ("unit", J::str("W")),
        ("order", J::str("layer,y,x")),
        ("grid_mm", J::Num(g.h)),
        (
            "origin_mm",
            J::Arr(vec![J::Num(g.origin.0), J::Num(g.origin.1)]),
        ),
        ("nx", J::count(g.nx)),
        ("ny", J::count(g.ny)),
        (
            "layers",
            J::Arr(g.layers.iter().map(|l| J::str(l)).collect()),
        ),
        ("cells", J::count(g.cells())),
    ]);
    let mut out = header.to_text().trim_end().replace('\n', "").into_bytes();
    out.push(b'\n');
    for v in &s.loss {
        out.extend_from_slice(&v.to_le_bytes());
    }
    out
}

/// `--png`: current density per layer, layers one below the other with a 4 px gap. Grey:
/// no copper; black to yellow: 0 to the largest density, square-root scale (small currents
/// stay visible).
pub fn density_png(s: &Solution) -> Vec<u8> {
    let g = &s.grid;
    let gap = 4;
    let (w, h) = (g.nx, g.ny * g.layers.len() + gap * (g.layers.len() - 1));
    let max = s.max_density.0;
    let mut rgb = vec![255u8; w * h * 3];
    for l in 0..g.layers.len() {
        for iy in 0..g.ny {
            for ix in 0..g.nx {
                let c = g.index(l, ix, iy);
                let d = s.density[c];
                let px = if d.is_nan() {
                    [96, 96, 96]
                } else {
                    heat(if max > 0.0 { (d / max).sqrt() } else { 0.0 })
                };
                let y = l * (g.ny + gap) + iy;
                let k = (y * w + ix) * 3;
                rgb[k..k + 3].copy_from_slice(&px);
            }
        }
    }
    png::encode_rgb(w, h, &rgb)
}

/// Black, red, yellow for 0, 0.5, 1.
fn heat(x: f64) -> [u8; 3] {
    let x = x.clamp(0.0, 1.0);
    let r = (x * 2.0).min(1.0);
    let gg = (x * 2.0 - 1.0).max(0.0);
    [(r * 255.0).round() as u8, (gg * 255.0).round() as u8, 0]
}

/// JSON results of `dc` (units: A, mV, mW, A/mm²).
pub fn results(s: &Solution, dc: &DcConfig) -> ToolOutput {
    let mv = |v: f64| J::Num(v * 1e3);
    let mut sources: Vec<&PortResult> = s.ports.iter().filter(|p| p.source).collect();
    let mut sinks: Vec<&PortResult> = s.ports.iter().filter(|p| !p.source).collect();
    let by_current = |a: &&PortResult, b: &&PortResult| {
        by_abs_current(a.current_a, &a.name, b.current_a, &b.name)
    };
    sources.sort_by(by_current);
    sinks.sort_by(by_current);
    let port = |p: &&PortResult| {
        J::obj([
            ("name", J::str(&p.name)),
            ("current_a", J::Num(p.current_a)),
            ("voltage_mv", mv(p.voltage_v)),
        ])
    };
    let mut elements: Vec<&ElementResult> = s.elements.iter().collect();
    elements.sort_by(|a, b| by_abs_current(a.current_a, &a.name, b.current_a, &b.name));
    let mut pads: Vec<&(String, f64)> = s.pads.iter().collect();
    pads.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then(crate::info::natural_cmp(&a.0, &b.0))
    });
    let (jmax, layer, at) = &s.max_density;
    let results = J::obj([
        (
            "grid",
            J::obj([
                ("grid_mm", J::Num(s.grid.h)),
                ("nx", J::count(s.grid.nx)),
                ("ny", J::count(s.grid.ny)),
                ("layers", J::count(s.grid.layers.len())),
                ("copper_cells", J::count(s.copper_cells)),
                ("unknowns", J::count(s.unknowns)),
                ("iterations", J::count(s.iterations)),
            ]),
        ),
        ("temperature_c", J::Num(dc.temperature_c)),
        ("sources", J::Arr(sources.iter().map(port).collect())),
        ("sinks", J::Arr(sinks.iter().map(port).collect())),
        (
            "elements",
            J::Arr(
                elements
                    .iter()
                    .map(|e| {
                        J::obj([
                            ("name", J::str(&e.name)),
                            ("current_a", J::Num(e.current_a)),
                            ("voltage_drop_mv", mv(e.voltage_drop_v)),
                            ("loss_mw", J::Num(e.loss_w * 1e3)),
                        ])
                    })
                    .collect(),
            ),
        ),
        (
            "pads",
            J::Arr(
                pads.iter()
                    .map(|(n, v)| J::obj([("name", J::str(n)), ("voltage_mv", mv(*v))]))
                    .collect(),
            ),
        ),
        ("max_current_density_a_mm2", J::Num(*jmax)),
        (
            "max_current_density_at",
            J::obj([
                ("layer", J::str(layer)),
                ("x_mm", J::Num(at.0)),
                ("y_mm", J::Num(at.1)),
            ]),
        ),
        ("copper_loss_mw", J::Num(s.copper_loss_w * 1e3)),
        ("conservation_error_ppb", J::Num(s.conservation_error * 1e9)),
    ]);
    ToolOutput {
        results,
        findings: Vec::new(),
        warnings: s.warnings.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two 1 mm pads J1.1 at (1, 1) and J2.1 at (9, 1) on F.Cu, and `items`.
    fn board(items: &str) -> Board {
        let pad = |r: &str, x: f64| {
            format!(
                "(footprint \"t\" (at {x} 1) (property \"Reference\" \"{r}\") \
                 (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"S\")))"
            )
        };
        parsed(&format!(
            "(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) {}{}{items}",
            pad("J1", 1.0),
            pad("J2", 9.0)
        ))
    }

    fn parsed(body: &str) -> Board {
        let text = format!("(kicad_pcb (version 20260206) {body})");
        crate::board::parse(text.as_bytes(), Path::new("b")).expect("valid")
    }

    fn ports() -> DcConfig {
        let port = |name: &str, pad: &str, current: Option<f64>| DcPort {
            name: name.to_owned(),
            place: DcPlace::Pad(pad.to_owned()),
            current,
            voltage: None,
            resistance: None,
            line: 1,
        };
        DcConfig {
            sources: vec![port("in", "J1.1", Some(1.0))],
            sinks: vec![port("out", "J2.1", None)],
            ..DcConfig::default()
        }
    }

    const TRACK: &str = "(segment (start 1 1) (end 9 1) (width 1) (layer \"F.Cu\") (net \"S\"))";

    #[test]
    fn the_box_of_the_copper_includes_widths_and_via_radius() {
        // Track of width 1 from (0, 0) to (10, 0): half a width more; via of size 2 at (5, 5).
        let b = parsed(
            "(segment (start 0 0) (end 10 0) (width 1) (layer \"F.Cu\")) \
             (via (at 5 5) (size 2) (layers \"F.Cu\" \"B.Cu\"))",
        );
        let e = extent(&b).expect("valid");
        assert_eq!((e.min, e.max), ((-0.5, -0.5), (10.5, 6.0)));
        assert_eq!(extent(&parsed("")), None);
    }

    #[test]
    fn the_grid_rounds_the_extent_up_to_whole_cells() {
        // 1.6 mm x 1.1 mm in cells of 0.25 mm: ceil(6.4) = 7 by ceil(4.4) = 5.
        let b = parsed(
            "(layers (0 \"F.Cu\" signal)) \
             (gr_rect (start 0 0) (end 1.6 1.1) (layer \"Edge.Cuts\"))",
        );
        let g = grid(&b, &DcConfig::default()).expect("valid");
        assert_eq!((g.nx, g.ny, g.layers.len()), (7, 5, 1));
    }

    #[test]
    fn a_board_without_a_copper_layer_or_without_copper_has_no_grid() {
        for (body, what) in [
            ("", "board has no copper layer"),
            ("(layers (0 \"F.Cu\" signal))", "board has no copper"),
        ] {
            let e = grid(&parsed(body), &DcConfig::default()).expect_err("refused");
            assert_eq!((e.code, e.message.as_str()), ("E0903", what), "{body}");
        }
    }

    #[test]
    fn a_via_joins_all_layers_from_its_first_to_its_last() {
        let names = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].map(str::to_owned);
        let g = Grid {
            origin: (0.0, 0.0),
            h: 1.0,
            nx: 1,
            ny: 1,
            layers: names.to_vec(),
            thickness_mm: vec![0.035; 4],
        };
        let ends = [names[0].clone(), names[3].clone()];
        assert_eq!(via_span(&g, &ends), [0, 1, 2, 3]);
        assert_eq!(via_span(&g, &["F.Mask".to_owned()]), Vec::<usize>::new());
    }

    #[test]
    fn a_temperature_field_of_another_size_is_refused() {
        // Pads and track: 10 mm x 2 mm from the copper box, in 0.25 mm cells on 2 layers.
        let b = board(TRACK);
        let n = grid(&b, &ports()).expect("valid").cells();
        assert!(solve(&b, &ports(), Some(&vec![20.0; n])).is_ok());
        let e = solve(&b, &ports(), Some(&vec![20.0; n - 1])).expect_err("refused");
        let want = format!("temperature field has {} cells, grid has {n}", n - 1);
        assert_eq!((e.code, e.message), ("E0903", want));
    }

    #[test]
    fn a_part_on_a_pad_without_copper_is_refused() {
        let mut dc = ports();
        dc.elements.push(crate::config::DcElement {
            name: "r".to_owned(),
            pads: ["J1.1".to_owned(), "J9.1".to_owned()],
            resistance: 1.0,
            line: 1,
        });
        let e = solve(&board(TRACK), &dc, None).expect_err("refused");
        let want = "'r' touches no copper (pad J9.1)";
        assert_eq!((e.code, e.message.as_str()), ("E0903", want));
    }

    #[test]
    fn a_via_without_drill_is_named_in_a_warning() {
        let via = |drill: &str| {
            let item =
                format!("(via (at 5 1) (size 1) {drill} (layers \"F.Cu\" \"B.Cu\") (net \"S\"))");
            solve(&board(&format!("{TRACK}{item}")), &ports(), None).expect("valid")
        };
        let text = "1 vias have no drill size; they do not join layers";
        assert!(via("").warnings.iter().any(|w| w == text));
        // With a drill there is no such warning at all, whatever the count.
        let drilled = via("(drill 0.4)").warnings;
        let none = drilled.iter().all(|w| !w.contains("have no drill size"));
        assert!(none, "{drilled:?}");
    }

    #[test]
    fn the_heat_colours_go_from_black_over_red_to_yellow() {
        for (x, rgb) in [
            (-1.0, [0, 0, 0]),
            (0.0, [0, 0, 0]),
            (0.25, [128, 0, 0]),
            (0.5, [255, 0, 0]),
            (1.0, [255, 255, 0]),
            (2.0, [255, 255, 0]),
        ] {
            assert_eq!(heat(x), rgb, "{x}");
        }
    }
}
