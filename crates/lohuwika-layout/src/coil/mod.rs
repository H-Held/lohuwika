// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `coil` (LoHuWiKa#178): inductance and resistance of a piece of copper from its tracks and
//! zones, as values for a simulation.
//!
//! The solver of the tool `dc` gives the distribution of 1 A between the two ends. The magnetic
//! energy of this distribution, with the partial inductances of its pieces, gives `L = 2 W / I²`.
//! Limits of the model: `docs/api/layout.md`.

pub(crate) mod energy;
pub(crate) mod shapes;

use std::collections::BTreeSet;
use std::path::Path;

use crate::board::{self, Board, Footprint};
use crate::config::{self, Coil, DcConfig, DcPlace, DcPort};
use crate::dc::raster::{self, Grid, Raster, NONE};
use crate::dc::{self, solver, Solution};
use crate::geom::{self, BBox, Pt};
use crate::json::J;
use crate::{sha256, Direction, LayoutError, ToolOutput};
use energy::Barrel;
pub use energy::Field;
use shapes::Shape;

/// Most copper cells of a coil (E1484). The time grows with the square of their number.
pub const MAX_PIECES: usize = 150_000;
/// Most cells of the grid around a coil (E0901): about 400 MB.
pub const MAX_COIL_CELLS: f64 = 4e6;
/// Part of the current from which copper belongs to the coil, not to a dead end.
const CARRIES: f64 = 1e-3;
/// The same for a track, and the length in track widths over which it must carry that.
const TRACK_CARRIES: f64 = 1e-2;
const BRANCH_WIDTHS: f64 = 3.0;
/// Grid cells in the width of a track at an angle, below which its steps make the resistance
/// clearly too high, and the part of the track length from which that is a warning.
const ANGLE_CELLS: f64 = 10.0;
const ANGLE_PART: f64 = 0.05;
const FROM: &str = "from";
const TO: &str = "to";
/// Warning without `[[coil]]`.
const NO_COILS: &str = "no [[coil]] in the config";

/// The values of one coil.
#[derive(Clone, Debug, PartialEq)]
pub struct CoilValues {
    pub name: String,
    pub inductance_h: f64,
    pub resistance_ohm: f64,
    pub track_length_mm: f64,
    pub zone_area_mm2: f64,
    pub vias: usize,
    /// Copper layers with current, from the front to the back.
    pub layers: Vec<String>,
    /// Copper cells of the net of the coil.
    pub pieces: usize,
    pub warnings: Vec<String>,
}

fn error(code: &'static str, coil: &Coil, what: &str) -> LayoutError {
    LayoutError::input(code, format!("coil '{}': {what}", coil.name))
}

/// `L1.1`, or `area F.Cu (1, 2)-(3, 4)`.
fn place_text(p: &DcPlace) -> String {
    match p {
        DcPlace::Pad(a) => a.clone(),
        DcPlace::Area { layer, from, to } => {
            format!("area {layer} ({}, {})-({}, {})", from.0, from.1, to.0, to.1)
        }
    }
}

/// `board` with only the kinds of copper that count for `coil`.
fn chosen(board: &Board, coil: &Coil) -> Board {
    let mut b = board.clone();
    if !coil.tracks {
        b.tracks.clear();
    }
    if !coil.zones {
        b.zones.clear();
    }
    b
}

/// `board` with only the copper of `net` (`""`: without a net).
pub(crate) fn only_net(board: &Board, net: &str) -> Board {
    let on = |n: &Option<String>| n.as_deref().unwrap_or("") == net;
    let mut b = board.clone();
    b.tracks.retain(|t| on(&t.net));
    b.vias.retain(|v| on(&v.net));
    b.zones.retain(|z| on(&z.net) && !z.rule_area);
    for f in &mut b.footprints {
        f.pads.retain(|p| on(&p.net));
    }
    b.footprints.retain(|f: &Footprint| !f.pads.is_empty());
    b
}

/// The net that both ends touch (E1480, E1481, E1485).
fn net_of(
    board: &Board,
    copper: &[(Option<String>, Shape)],
    coil: &Coil,
) -> Result<String, LayoutError> {
    let nets = |p: &DcPlace| match p {
        DcPlace::Pad(a) => board
            .pad(a)
            .filter(|(_, p)| p.is_copper())
            .map(|(_, p)| vec![p.net.clone().unwrap_or_default()])
            .unwrap_or_default(),
        DcPlace::Area { layer, from, to } => shapes::nets_under(copper, layer, *from, *to),
    };
    let (a, b) = (nets(&coil.from), nets(&coil.to));
    if a.is_empty() || b.is_empty() {
        return Err(no_path(coil));
    }
    let both: Vec<&String> = a.iter().filter(|n| b.contains(n)).collect();
    match both[..] {
        [net] => Ok(net.clone()),
        [] => {
            let (from, to) = (place_text(&coil.from), place_text(&coil.to));
            let what = format!(
                "{from} is on net '{}', {to} on net '{}'",
                a.join("', '"),
                b.join("', '")
            );
            Err(error("E1481", coil, &what))
        }
        [first, second, ..] => {
            let what = format!(
                "both ends touch the nets '{first}' and '{second}'; make the areas smaller"
            );
            Err(error("E1485", coil, &what))
        }
    }
}

/// Copper layers from the front to the back.
pub(crate) fn layer_names(board: &Board) -> Vec<String> {
    let layers = raster::physical_layers(board).into_iter();
    layers.map(|l| l.0).collect()
}

/// The net of the copper of `coil`.
pub(crate) fn net_name(board: &Board, coil: &Coil) -> Result<String, LayoutError> {
    let used = chosen(board, coil);
    net_of(&used, &shapes::shapes(&used, &layer_names(board)), coil)
}

fn no_path(coil: &Coil) -> LayoutError {
    let (from, to) = (place_text(&coil.from), place_text(&coil.to));
    error(
        "E1480",
        coil,
        &format!("no copper path from {from} to {to}"),
    )
}

/// Give `own` an outline so that its grid is the part of the grid of the whole board around its
/// copper `shapes`: the cells of the tool `dc`. Copper beyond the edge of the board gets more
/// cells of the same grid.
pub(crate) fn crop(
    own: &mut Board,
    shapes: &[&Shape],
    board: &Board,
    h: f64,
) -> Result<(), LayoutError> {
    let setup = || LayoutError::input("E0903", "board has no copper".to_owned());
    let whole = dc::extent(board).ok_or_else(setup)?;
    let mut copper = BBox::of(shapes.first().ok_or_else(setup)?.bounds.0);
    for s in shapes {
        copper.add(s.bounds.0);
        copper.add(s.bounds.1);
    }
    // Cells before and up to the end of the copper, with a free cell around.
    let range = |lo: f64, hi: f64, from: f64| {
        let first = ((lo - from) / h).floor() - 1.0;
        (first, ((hi - from) / h).ceil() + 1.0)
    };
    let (mut x0, x1) = range(copper.min.0, copper.max.0, whole.min.0);
    let (mut y0, y1) = range(copper.min.1, copper.max.1, whole.min.1);
    let layers = board.copper_layers().count() as f64;
    // From the corner of the board, if that is not too much: the same rounding as in `dc` for
    // cells whose centre is on the edge of the copper.
    let corner = (x0.min(0.0), y0.min(0.0));
    if (x1 - corner.0) * (y1 - corner.1) * layers <= MAX_COIL_CELLS {
        (x0, y0) = corner;
    }
    let n = (x1 - x0) * (y1 - y0) * layers;
    if n > MAX_COIL_CELLS {
        let what = format!("grid has {n:.0} cells; raise grid_mm");
        return Err(LayoutError::input("E0901", what));
    }
    let min = (whole.min.0 + x0 * h, whole.min.1 + y0 * h);
    // Half a cell less: rounding must not add one.
    let max = (min.0 + (x1 - x0 - 0.5) * h, min.1 + (y1 - y0 - 0.5) * h);
    own.outline = Some(BBox { min, max });
    Ok(())
}

/// The currents on the grid for 1 A in the coil.
pub(crate) struct Currents {
    /// Per cell through its right and its lower face, as parts of a whole bar.
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub barrels: Vec<Barrel>,
    /// Current of every via of the board, A.
    vias: Vec<f64>,
}

impl Currents {
    /// Current of cell `c`, mean of its faces, A.
    fn of_cell(&self, g: &Grid, c: usize) -> f64 {
        let (_, ix, iy) = g.split(c);
        let left = if ix > 0 { self.x[c - 1] } else { 0.0 };
        let above = if iy > 0 { self.y[c - g.nx] } else { 0.0 };
        let (x, y) = ((left + self.x[c]) / 2.0, (above + self.y[c]) / 2.0);
        (x * x + y * y).sqrt()
    }
}

/// Middle of layer `l`, mm below the first one: the distances of the via barrels in `dc`.
pub(crate) fn depth(board: &Board, g: &Grid, l: usize) -> f64 {
    let thickness = board.height_mm();
    thickness / (g.layers.len().max(2) - 1) as f64 * l as f64
}

/// Number of the group that `place` stands for, as `dc` chooses it.
pub(crate) fn end_group(s: &Solution, port: &str, place: &DcPlace) -> Option<usize> {
    s.groups.iter().rposition(|g| {
        let same = match place {
            DcPlace::Pad(a) => !g.area && g.name == *a,
            DcPlace::Area { .. } => g.area && g.name == port,
        };
        same && g.via.is_none() && g.cells > 0
    })
}

/// The currents of the solution `s`. `dc` takes pads, via lands and areas as ideal conductors;
/// in those between the ends the current gets a way of its own, so that it has no gaps.
/// `temperature`: as `dc` got it.
pub(crate) fn currents(
    board: &Board,
    dc: &DcConfig,
    s: &Solution,
    ends: [usize; 2],
    temperature: Option<&[f64]>,
) -> Result<Currents, LayoutError> {
    let g = &s.grid;
    let n = g.cells();
    let mut out = Currents {
        x: vec![0.0; n],
        y: vec![0.0; n],
        barrels: Vec::new(),
        vias: vec![0.0; board.vias.len()],
    };
    let sigma = dc::sigma(dc.temperature_c);
    let group = |c: usize| s.cell_group[c];
    let is_end = |c: usize| ends.contains(&(group(c) as usize));
    // Cells of groups between the ends, and what flows into each from outside.
    let mut number = vec![usize::MAX; n];
    let mut inner: Vec<usize> = Vec::new();
    for (c, k) in number.iter_mut().enumerate() {
        if group(c) != NONE && !is_end(c) && !s.voltage[c].is_nan() {
            *k = inner.len();
            inner.push(c);
        }
    }
    let mut gain = vec![0.0; inner.len()];
    let mut links = Vec::new();
    for c in 0..n {
        if s.voltage[c].is_nan() {
            continue;
        }
        let (l, ix, iy) = g.split(c);
        let sheet = sigma * g.thickness_mm[l] * 1e-3;
        let right = (ix + 1 < g.nx).then_some((c + 1, true));
        let down = (iy + 1 < g.ny).then_some((c + g.nx, false));
        for (d, along_x) in [right, down].into_iter().flatten() {
            if s.cell_net[d] != s.cell_net[c] || s.voltage[d].is_nan() {
                continue;
            }
            let (gc, gd) = (group(c), group(d));
            if gc != NONE && gc == gd {
                if number[c] != usize::MAX {
                    links.push((number[c], number[d], 1.0));
                }
                continue;
            }
            let free = gc == NONE && gd == NONE;
            let siemens = match temperature {
                None if free => sheet,
                None => 2.0 * sheet,
                Some(t) => {
                    // The conductance that `dc` put between the two cells.
                    let of = |c: usize| dc::sigma(t[c]) * g.thickness_mm[l] * 1e-3;
                    match (gc != NONE, gd != NONE) {
                        (false, false) => 2.0 * of(c) * of(d) / (of(c) + of(d)),
                        (true, false) => 2.0 * of(d),
                        (false, true) => 2.0 * of(c),
                        (true, true) => 2.0 * of(c).min(of(d)),
                    }
                }
            };
            let amps = (s.voltage[c] - s.voltage[d]) * siemens;
            for (cell, into) in [(c, -amps), (d, amps)] {
                if number[cell] != usize::MAX {
                    gain[number[cell]] += into;
                }
            }
            // At an end the current stops at the face, half a cell before the centre.
            let length = match (is_end(c), is_end(d)) {
                (false, false) => 1.0,
                (true, true) => 0.0,
                _ => 0.5,
            };
            let bars = if along_x { &mut out.x } else { &mut out.y };
            bars[c] = amps * length;
        }
    }
    // Via barrels, as `dc` puts them between the lands or the pads over them.
    let step = depth(board, g, 1);
    for (k, v) in board.vias.iter().enumerate().filter(|(_, v)| v.drill > 0.0) {
        let span = dc::via_span(g, &v.layers);
        let ohms = dc::via_resistance(v.drill, dc.plating_um, step, dc.temperature_c);
        for w in span.windows(2) {
            let (ix, iy) = g.cell_of(v.pos);
            let (a, b) = (g.index(w[0], ix, iy), g.index(w[1], ix, iy));
            let apart = group(a) != NONE && group(b) != NONE && group(a) != group(b);
            let amps = (s.voltage[a] - s.voltage[b]) / ohms;
            if !apart || amps.is_nan() {
                continue;
            }
            for (cell, into) in [(a, -amps), (b, amps)] {
                if number[cell] != usize::MAX {
                    gain[number[cell]] += into;
                }
            }
            out.vias[k] = out.vias[k].max(amps.abs());
            out.barrels.push(Barrel {
                at: v.pos,
                z: (depth(board, g, w[0]), depth(board, g, w[1])),
                radius: v.drill / 2.0,
                amps,
            });
        }
    }
    // Pieces of the groups that hang together. What is left over in one goes to another layer
    // of its pad, through the hole.
    let mut parent: Vec<usize> = (0..inner.len()).collect();
    for (a, b, _) in &links {
        let (a, b) = (dc::root(&mut parent, *a), dc::root(&mut parent, *b));
        parent[a.max(b)] = a.min(b);
    }
    let mut left = vec![0.0; inner.len()];
    for k in 0..inner.len() {
        left[dc::root(&mut parent, k)] += gain[k];
    }
    let mut ground = vec![0.0; inner.len()];
    let mut through: Vec<(u32, usize, f64)> = Vec::new();
    let places = hole_places(board, s);
    for k in 0..inner.len() {
        if parent[k] != k {
            continue;
        }
        ground[k] = 1.0;
        let (l, _, _) = g.split(inner[k]);
        let of = group(inner[k]);
        let centre = places.iter().find(|p| p.group == of).map(|p| {
            let (ix, iy) = g.cell_of(p.at);
            number[g.index(l, ix, iy)]
        });
        let at = centre
            .filter(|c| *c != usize::MAX && dc::root(&mut parent, *c) == k)
            .unwrap_or(k);
        gain[at] -= left[k];
        through.push((of, l, left[k]));
    }
    for p in places.iter().filter(|p| p.radius > 0.0) {
        let mut amps = 0.0;
        for l in 0..g.layers.len() - 1 {
            let on = through.iter().filter(|t| t.0 == p.group && t.1 == l);
            amps += on.map(|t| t.2).sum::<f64>();
            if amps.abs() > 1e-9 {
                out.barrels.push(Barrel {
                    at: p.at,
                    z: (depth(board, g, l), depth(board, g, l + 1)),
                    radius: p.radius,
                    amps,
                });
            }
        }
    }
    // Even copper: the way in each piece is again a problem for the solver.
    let a = solver::Csr::from_edges(inner.len(), &links, ground);
    let res = solver::solve(&a, &gain, dc::TOLERANCE, dc::FLOOR, dc.max_iterations);
    if !res.converged {
        let what = format!("solver did not converge (residual {:.3e})", res.residual);
        return Err(LayoutError::input("E0902", what));
    }
    for (a, b, _) in links {
        let bars = if inner[b] == inner[a] + 1 {
            &mut out.x
        } else {
            &mut out.y
        };
        bars[inner[a]] = res.x[a] - res.x[b];
    }
    Ok(out)
}

/// A pad with its hole.
struct HolePlace {
    group: u32,
    at: Pt,
    radius: f64,
}

/// The pads as groups of the solution, in the order in which `dc` makes them.
fn hole_places(board: &Board, s: &Solution) -> Vec<HolePlace> {
    let pads = board.footprints.iter().flat_map(|f| &f.pads);
    let pads = pads.filter(|p| {
        p.kind != "np_thru_hole" && !raster::resolve_layers(&s.grid, &p.layers).is_empty()
    });
    let groups = s.groups.iter().enumerate();
    let groups = groups.filter(|(_, g)| g.via.is_none() && !g.area);
    groups
        .zip(pads)
        .map(|((k, _), p)| HolePlace {
            group: k as u32,
            at: p.pos,
            radius: p.drill.unwrap_or(0.0) / 2.0,
        })
        .collect()
}

/// `dc` with 1 A into the first place and 0 V at the second one, each with its name. `line`: of both in the config.
pub(crate) fn one_amp(
    dc: &DcConfig,
    from: (&str, &DcPlace),
    to: (&str, &DcPlace),
    line: usize,
) -> DcConfig {
    let port = |(name, place): (&str, &DcPlace), current: Option<f64>| DcPort {
        name: name.to_owned(),
        place: place.clone(),
        current,
        voltage: current.is_none().then_some(0.0),
        resistance: None,
        line,
    };
    DcConfig {
        sources: vec![port(from, Some(1.0))],
        sinks: vec![port(to, None)],
        ..dc.clone()
    }
}

/// Inductance, resistance and copper of `coil` (E1480, E1481, E1484 to E1486 and errors of `dc`).
///
/// ```no_run
/// use std::path::Path;
/// use lohuwika_layout::{board, coil, config};
/// let path = Path::new("board.kicad_pcb");
/// let (b, _) = board::read(path).expect("board");
/// let cfg = config::load(None, path).expect("config");
/// let v = coil::solve(&b, &cfg.coils[0], &cfg.dc).expect("coil");
/// println!("{} nH, {} mOhm", v.inductance_h * 1e9, v.resistance_ohm * 1e3);
/// ```
pub fn solve(board: &Board, coil: &Coil, dc: &DcConfig) -> Result<CoilValues, LayoutError> {
    Ok(solve_field(board, coil, dc)?.0)
}

/// [`solve`] with the currents of the coil, for [`Field::mutual`].
pub fn solve_field(
    board: &Board,
    coil: &Coil,
    dc: &DcConfig,
) -> Result<(CoilValues, Field), LayoutError> {
    let layers = layer_names(board);
    let used = chosen(board, coil);
    let copper = shapes::shapes(&used, &layers);
    let net = net_of(&used, &copper, coil)?;
    let mut own = only_net(&used, &net);
    let shapes: Vec<&Shape> = copper
        .iter()
        .filter(|(n, _)| n.as_deref().unwrap_or("") == net)
        .map(|(_, s)| s)
        .collect();
    crop(&mut own, &shapes, board, dc.grid_mm)?;
    let setup = DcConfig {
        elements: Vec::new(),
        ..one_amp(dc, (FROM, &coil.from), (TO, &coil.to), coil.line)
    };
    let painted = dc::paint(&own, &setup, dc::grid(&own, &setup)?);
    let r = &painted.raster;
    let pieces = r.net.iter().filter(|n| **n != NONE).count();
    if pieces > MAX_PIECES {
        let what = format!(
            "coil '{}' has {pieces} conductor pieces (limit {MAX_PIECES}); raise grid_mm",
            coil.name
        );
        return Err(LayoutError::input("E1484", what));
    }
    let s =
        dc::solve_painted_with(&own, &setup, &painted, None, solver::solve).map_err(|e| match e
            .code
        {
            "E0900" => no_path(coil),
            // The copper is there, but between the centres of the cells.
            "E0903" if e.message.contains("touches no copper") => {
                let end = [(FROM, &coil.from), (TO, &coil.to)]
                    .into_iter()
                    .find(|(n, _)| e.message.starts_with(&format!("'{n}'")))
                    .map_or_else(String::new, |(_, p)| place_text(p));
                let what = format!(
                "{end} holds no copper cell at grid_mm {}; lower grid_mm or make the area larger",
                dc.grid_mm
            );
                error("E1486", coil, &what)
            }
            _ => LayoutError::input(e.code, format!("coil '{}': {}", coil.name, e.message)),
        })?;
    let ends = [(FROM, &coil.from), (TO, &coil.to)].map(|(n, p)| end_group(&s, n, p));
    let [Some(from), Some(to)] = ends else {
        return Err(no_path(coil));
    };
    let flow = currents(&own, &setup, &s, [from, to], None)?;
    let g = &s.grid;
    check_gaps(coil, r, &shapes, &flow)?;
    let depths: Vec<f64> = (0..g.layers.len()).map(|l| depth(&own, g, l)).collect();
    let inductance_h = energy::inductance(g, &depths, &flow.x, &flow.y, &flow.barrels);
    let resistance_ohm = s
        .ports
        .iter()
        .find(|p| p.source)
        .map_or(0.0, |p| p.voltage_v);
    let mut warnings = s.warnings.clone();
    warnings.extend(steps(&own, coil, g.h));
    warnings.extend(overlaps(board, coil, &net, &layers, g, &flow));
    let (track_length_mm, zone_area_mm2) = lengths(&own, &layers, g, &flow);
    let per_layer = g.nx * g.ny;
    let carries =
        |l: &usize| (l * per_layer..(l + 1) * per_layer).any(|c| significant(g, &flow, c));
    let values = CoilValues {
        name: coil.name.clone(),
        inductance_h,
        resistance_ohm,
        track_length_mm,
        zone_area_mm2,
        vias: flow.vias.iter().filter(|i| **i >= CARRIES).count(),
        layers: (0..g.layers.len())
            .filter(carries)
            .map(|l| g.layers[l].clone())
            .collect(),
        pieces,
        warnings,
    };
    let field = Field::new(g, depths, &flow.x, &flow.y, flow.barrels);
    Ok((values, field))
}

/// The cell carries more than numerical noise: a copper strip as wide as the grid with this
/// density would carry a noticeable part of the current.
pub(crate) fn significant(g: &Grid, flow: &Currents, c: usize) -> bool {
    flow.of_cell(g, c) * g.nx.max(g.ny) as f64 >= CARRIES
}

/// E1486 when the grid joins copper with a gap in between.
fn check_gaps(
    coil: &Coil,
    r: &Raster,
    shapes: &[&Shape],
    flow: &Currents,
) -> Result<(), LayoutError> {
    let g = &r.grid;
    let Some(gap) = shapes::closed_gap(r, shapes, &|c| significant(g, flow, c)) else {
        return Ok(());
    };
    let what = shapes::closes(g, &gap);
    Err(error("E1486", coil, &what))
}

/// Warning for tracks at an angle and arcs that have few cells in their width.
fn steps(own: &Board, coil: &Coil, h: f64) -> Option<String> {
    let all: f64 = own.tracks.iter().map(|t| t.length()).sum();
    let slanted = own.tracks.iter().filter(|t| {
        let (dx, dy) = (t.end.0 - t.start.0, t.end.1 - t.start.1);
        let straight = t.mid.is_none() && dx.abs().min(dy.abs()) < h;
        !straight && t.width < (ANGLE_CELLS - 0.5) * h
    });
    let part = slanted.map(|t| t.length()).sum::<f64>() / all.max(h);
    (part > ANGLE_PART).then(|| {
        format!(
            "coil '{}': {:.0} % of the tracks run at an angle with fewer than {ANGLE_CELLS} grid \
             cells in their width; the resistance is too high; lower grid_mm",
            coil.name,
            part * 100.0
        )
    })
}

/// One warning per net and layer whose zone lies over or under copper of the coil.
fn overlaps(
    board: &Board,
    coil: &Coil,
    net: &str,
    layers: &[String],
    g: &Grid,
    flow: &Currents,
) -> Vec<String> {
    let cells: Vec<(usize, Pt)> = (0..g.cells())
        .filter(|c| significant(g, flow, *c))
        .map(|c| {
            let (l, ix, iy) = g.split(c);
            (l, g.centre(ix, iy))
        })
        .collect();
    let mut found: BTreeSet<(usize, &str)> = BTreeSet::new();
    for z in &board.zones {
        let other = z.net.as_deref().unwrap_or("");
        if other == net {
            continue;
        }
        for shape in shapes::zone_shapes(z, layers) {
            let Some(on) = layers.iter().position(|l| *l == shape.layer) else {
                continue;
            };
            if !found.contains(&(on, other))
                && cells.iter().any(|(l, p)| *l != on && shape.contains(*p))
            {
                found.insert((on, other));
            }
        }
    }
    let text = |(l, other): (usize, &str)| {
        format!(
            "coil '{}': copper of net '{other}' overlaps on {}; real inductance is lower",
            coil.name, layers[l]
        )
    };
    found.into_iter().map(text).collect()
}

/// Length of the tracks and area of the zone fills that carry current.
fn lengths(own: &Board, layers: &[String], g: &Grid, flow: &Currents) -> (f64, f64) {
    let mut length = 0.0;
    for t in &own.tracks {
        let Some(l) = g.layer(&t.layer) else { continue };
        let points = raster::track_pieces(t.start, t.mid, t.end, g.h);
        // At a branch the current of the neighbour spreads into the first piece of a dead end.
        let strong = |p: Pt| {
            let (ix, iy) = g.cell_of(p);
            flow.of_cell(g, g.index(l, ix, iy)) * t.width.max(g.h) / g.h >= TRACK_CARRIES
        };
        let mut on = 0.0;
        for w in points.windows(2) {
            let step = geom::dist(w[0], w[1]);
            let n = (step / g.h).ceil().max(1.0) as usize;
            for k in 0..n {
                let f = (k as f64 + 0.5) / n as f64;
                let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                if strong((w[0].0 + dx * f, w[0].1 + dy * f)) {
                    on += step / n as f64;
                }
            }
        }
        let used = on > 0.0 && on >= (t.length() / 2.0).min(BRANCH_WIDTHS * t.width);
        if used {
            length += t.length();
        }
    }
    let mut area = 0.0;
    for shape in own
        .zones
        .iter()
        .flat_map(|z| shapes::zone_shapes(z, layers))
    {
        let (shapes::Outline::Polygon(p), Some(l)) = (&shape.outline, g.layer(&shape.layer)) else {
            continue;
        };
        let cells = l * g.nx * g.ny..(l + 1) * g.nx * g.ny;
        let used = cells.into_iter().any(|c| {
            let (_, ix, iy) = g.split(c);
            significant(g, flow, c) && shape.contains(g.centre(ix, iy))
        });
        if used {
            let twice: f64 = (0..p.len())
                .map(|k| (p[k], p[(k + 1) % p.len()]))
                .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                .sum();
            area += twice.abs() / 2.0;
        }
    }
    (length, area)
}

/// Values of `coil` with a direction for `--compare`: none, a coil has the inductance it needs.
pub fn direction(_: &str) -> Direction {
    Direction::None
}

/// Run the tool for the entries `coils`; `netlist`: file for `--netlist`.
pub fn run(
    board: &Board,
    coils: &[&Coil],
    dc: &DcConfig,
    netlist: Option<(&Path, &str)>,
) -> Result<ToolOutput, LayoutError> {
    if let Some((path, _)) = netlist.filter(|_| coils.is_empty()) {
        let what = format!("no coil to write to '{}': {NO_COILS}", path.display());
        return Err(LayoutError::input("E1487", what));
    }
    let mut warnings: Vec<String> = Vec::new();
    let mut values = Vec::new();
    for c in coils {
        let v = solve(board, c, dc)?;
        for w in &v.warnings {
            if !warnings.contains(w) {
                warnings.push(w.clone());
            }
        }
        values.push(v);
    }
    if coils.is_empty() {
        warnings.push(NO_COILS.to_owned());
    }
    if let Some((path, name)) = netlist {
        dc::write_coded(path, subcircuits(&values, name).as_bytes(), "E1487")?;
    }
    let one = |v: &CoilValues| {
        J::obj([
            ("name", J::str(&v.name)),
            ("inductance_nh", J::Num(v.inductance_h * 1e9)),
            ("resistance_mohm", J::Num(v.resistance_ohm * 1e3)),
            ("track_length_mm", J::Num(v.track_length_mm)),
            ("zone_area_mm2", J::Num(v.zone_area_mm2)),
            ("vias", J::count(v.vias)),
            (
                "layers",
                J::Arr(v.layers.iter().map(|l| J::str(l)).collect()),
            ),
            ("pieces", J::count(v.pieces)),
        ])
    };
    Ok(ToolOutput {
        results: J::obj([
            ("coils", J::Arr(values.iter().map(one).collect())),
            ("grid_mm", J::Num(dc.grid_mm)),
            ("temperature_c", J::Num(dc.temperature_c)),
        ]),
        findings: Vec::new(),
        warnings,
    })
}

/// `--netlist`: one `.subckt <coil> p n` per coil, `p` is the end `from`.
fn subcircuits(values: &[CoilValues], board: &str) -> String {
    let board: String = board
        .chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect();
    let mut out = format!(
        "* Coils in the copper of {board}, written by 'lohuwika layout coil'.\n\
         * Direct current: no skin and proximity effect, no winding capacitance.\n"
    );
    for v in values {
        out += &format!(
            ".subckt {0} p n\nR1 p m {1:e}\nL1 m n {2:e}\n.ends {0}\n",
            v.name, v.resistance_ohm, v.inductance_h
        );
    }
    out
}

/// A board with its config, for the coils of a simulation.
#[derive(Clone, Debug, PartialEq)]
pub struct CoilBoard {
    pub(crate) board: Board,
    pub(crate) config: config::Config,
    /// Checksum of the board and its config.
    pub sha256: String,
}

impl CoilBoard {
    /// Read `board` and `explicit`, or the config next to the board (E0700 to E0705).
    pub fn read(board: &Path, explicit: Option<&Path>) -> Result<Self, LayoutError> {
        let (b, bytes) = board::read(board)?;
        let config = config::load(explicit, board)?;
        config.check_names(&b)?;
        let sha256 = format!("{}{}", sha256::hex(&bytes), config.sha256);
        Ok(Self {
            board: b,
            config,
            sha256,
        })
    }

    /// The config file; the place where it would be when there is none.
    pub fn config_path(&self, board: &Path) -> std::path::PathBuf {
        if self.config.path.as_os_str().is_empty() {
            board.with_file_name(config::DEFAULT_NAME)
        } else {
            self.config.path.clone()
        }
    }

    /// The coil `name`; upper and lower case are the same, as in netlists.
    pub fn coil(&self, name: &str) -> Option<&Coil> {
        let mut coils = self.config.coils.iter();
        coils.find(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn solve(&self, coil: &Coil) -> Result<CoilValues, LayoutError> {
        solve(&self.board, coil, &self.config.dc)
    }

    /// As [`CoilBoard::solve`], with the currents for the coupling with other coils.
    pub fn solve_field(&self, coil: &Coil) -> Result<(CoilValues, Field), LayoutError> {
        solve_field(&self.board, coil, &self.config.dc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Track;

    fn coil() -> Coil {
        Coil {
            name: "c".to_owned(),
            from: DcPlace::Pad("A.1".to_owned()),
            to: DcPlace::Pad("A.2".to_owned()),
            tracks: true,
            zones: true,
            line: 1,
        }
    }

    fn track(start: Pt, end: Pt, width: f64) -> Track {
        Track {
            start,
            end,
            mid: None,
            width,
            layer: "F.Cu".to_owned(),
            net: None,
        }
    }

    /// The warning for a straight track of `straight` mm and a slanted one of `slanted` mm.
    fn warning(straight: f64, slanted: f64, width: f64) -> Option<String> {
        // A 3-4-5 direction: the length is exact.
        let tracks = vec![
            track((0.0, 0.0), (straight, 0.0), width),
            track((0.0, 0.0), (slanted * 0.6, slanted * 0.8), width),
        ];
        let board = Board {
            tracks,
            ..Board::default()
        };
        steps(&board, &coil(), 0.1)
    }

    #[test]
    fn more_than_5_percent_slanted_narrow_tracks_give_a_warning() {
        // 6 of 100 mm.
        let want = "coil 'c': 6 % of the tracks run at an angle with fewer than 10 grid cells in \
                    their width; the resistance is too high; lower grid_mm";
        assert_eq!(warning(94.0, 6.0, 0.5).as_deref(), Some(want));
        assert_eq!(warning(96.0, 4.0, 0.5), None);
    }

    #[test]
    fn a_slanted_track_of_ten_cells_in_width_gives_no_warning() {
        assert_eq!(warning(0.0, 10.0, 1.0), None);
        assert!(warning(0.0, 10.0, 0.9).is_some());
    }

    #[test]
    fn a_netlist_gets_one_subcircuit_with_r_and_l_per_coil() {
        let value = CoilValues {
            name: "L1".to_owned(),
            inductance_h: 2e-9,
            resistance_ohm: 0.5,
            track_length_mm: 0.0,
            zone_area_mm2: 0.0,
            vias: 0,
            layers: Vec::new(),
            pieces: 0,
            warnings: Vec::new(),
        };
        let out = subcircuits(&[value], "a\nb");
        // A line end in the board name must not start a netlist line.
        assert!(
            out.starts_with("* Coils in the copper of a?b, written by"),
            "{out}"
        );
        assert!(
            out.ends_with(".subckt L1 p n\nR1 p m 5e-1\nL1 m n 2e-9\n.ends L1\n"),
            "{out}"
        );
    }

    /// The box of a board of `w` x `w` mm with copper over all of it, cut in cells of 0.1 mm.
    fn cropped(w: f64) -> Result<(), LayoutError> {
        let mut board = Board {
            outline: Some(BBox {
                min: (0.0, 0.0),
                max: (w, w),
            }),
            ..Board::default()
        };
        board.layers.push(crate::board::Layer {
            name: "F.Cu".to_owned(),
            kind: "signal".to_owned(),
            thickness_mm: None,
        });
        let text = format!(
            "(kicad_pcb (version 20260206) (segment (start 0 0) (end {w} {w}) (width 0) \
             (layer \"F.Cu\")))"
        );
        let copper = board::parse(text.as_bytes(), Path::new("b"))?;
        let shapes = shapes::shapes(&copper, &["F.Cu".to_owned()]);
        let shapes: Vec<&Shape> = shapes.iter().map(|s| &s.1).collect();
        crop(&mut board.clone(), &shapes, &board, 0.1)
    }

    #[test]
    fn a_coil_grid_above_the_limit_is_refused() {
        assert_eq!(cropped(190.0), Ok(()));
        let e = cropped(200.0).expect_err("refused");
        // One cell of margin on each side of 2000 cells: 2002 x 2002.
        let want = "grid has 4008004 cells; raise grid_mm";
        assert_eq!((e.code, e.message.as_str()), ("E0901", want));
    }
}
