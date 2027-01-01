// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `hf` (LoHuWiKa#049): current distribution in the copper at high frequency, by PEEC.
//!
//! The copper is the raster of `dc` (LoHuWiKa#036) with the grid `peec_grid_mm` of `[hf]`. Every
//! conductance of `dc` between two cells becomes a segment: a bar `h × h × t` from one cell centre
//! to the next, with the resistance of `dc` and partial self and mutual inductances of all
//! parallel segments, also across layers ([`partial`]). Via barrels are segments along z. Parts
//! (`[[dc_element]]`) stay resistors. Per frequency the solver finds the segment currents `I` and
//! the node voltages `φ` of `(R + jωL)·I = Aᵀφ`, `A·I = sources` with dense complex matrices
//! ([`dense`]). Frequency 0 is the `dc` solution. Format and codes: `docs/api/layout.md`.

pub mod dense;
pub mod partial;
pub mod prima;

use std::collections::{BTreeMap, HashMap};

use crate::board::Board;
use crate::config::{Config, DcConfig, DcPlace, DcPort};
use crate::dc::raster::{Grid, NONE};
use crate::dc::{self, GroupKind};
use crate::geom;
use crate::json::J;
use crate::{Direction, LayoutError, ToolOutput};
use dense::{packed_len, Ldlt, Lu, C};

/// Default segment size in mm (R1).
pub const PEEC_GRID_MM: f64 = 0.5;
/// Largest memory of the dense matrices in bytes (R5): 4 GB.
pub const LIMIT_BYTES: f64 = 4e9;
/// Condition number of the inductance matrix above which a warning is given (R5).
pub const COND_LIMIT: f64 = 1e12;
/// Most frequencies of one call `(assumed)`.
pub const MAX_FREQUENCIES: usize = 1000;

/// `[hf]` of the config.
#[derive(Clone, Debug, PartialEq)]
pub struct HfConfig {
    pub peec_grid_mm: f64,
}

impl Default for HfConfig {
    fn default() -> Self {
        Self {
            peec_grid_mm: PEEC_GRID_MM,
        }
    }
}

fn negative() -> LayoutError {
    LayoutError::input("E0951", "frequency must be >= 0 Hz".to_owned())
}

fn unreadable(text: &str) -> LayoutError {
    LayoutError::input(
        "E0952",
        format!(
            "cannot read --freq '{text}'; use a list of frequencies in Hz or \
             log:<from>:<to>:<per_decade>"
        ),
    )
}

/// Frequencies of `--freq` (R3): a list `1e3,1e6` in Hz or `log:<from>:<to>:<per_decade>`
/// (`from` to `to` with `per_decade` points per decade, both ends included when on the steps).
///
/// ```
/// use lohuwika_layout::peec::frequencies;
/// assert_eq!(frequencies("log:1e3:1e6:1").unwrap(), [1e3, 1e4, 1e5, 1e6]);
/// assert_eq!(frequencies("0, 5e6").unwrap(), [0.0, 5e6]);
/// assert_eq!(frequencies("-5").unwrap_err().code, "E0951");
/// ```
pub fn frequencies(text: &str) -> Result<Vec<f64>, LayoutError> {
    let number = |s: &str| -> Result<f64, LayoutError> {
        match s.trim().parse::<f64>() {
            Ok(v) if v.is_finite() && v < 0.0 => Err(negative()),
            Ok(v) if v.is_finite() => Ok(v),
            _ => Err(unreadable(text)),
        }
    };
    let list = if let Some(rest) = text.trim().strip_prefix("log:") {
        let parts: Vec<&str> = rest.split(':').collect();
        let [from, to, per] = parts[..] else {
            return Err(unreadable(text));
        };
        let (from, to) = (number(from)?, number(to)?);
        let per = per
            .trim()
            .parse::<u32>()
            .ok()
            .filter(|p| *p >= 1)
            .ok_or_else(|| unreadable(text))?;
        if !(from > 0.0 && to >= from) {
            return Err(unreadable(text));
        }
        let steps = lohuwika_math::ln(to / from) / lohuwika_math::ln(10.0) * f64::from(per);
        let n = (steps + 1e-9).floor();
        if n >= MAX_FREQUENCIES as f64 {
            return Err(too_many(n as usize + 1));
        }
        let n = n as u32;
        (0..=n)
            .map(|k| {
                let (q, r) = (k / per, k % per);
                let mut f = from * lohuwika_math::powi(10.0, q as i32);
                if r > 0 {
                    f *= lohuwika_math::powf(10.0, f64::from(r) / f64::from(per));
                }
                f
            })
            .collect()
    } else {
        let items: Vec<&str> = text.split(',').filter(|s| !s.trim().is_empty()).collect();
        if items.is_empty() {
            return Err(unreadable(text));
        }
        items
            .into_iter()
            .map(number)
            .collect::<Result<Vec<f64>, _>>()?
    };
    if list.len() > MAX_FREQUENCIES {
        return Err(too_many(list.len()));
    }
    Ok(list)
}

fn too_many(n: usize) -> LayoutError {
    LayoutError::input(
        "E0952",
        format!("--freq gives {n} frequencies (limit {MAX_FREQUENCIES})"),
    )
}

/// Bytes of the dense matrices for `nb` segments and `nn` unknown voltages (R5): the inductance
/// matrix (packed real) and, the larger of, its Cholesky factor for the condition number or the
/// impedance matrix (packed complex) with the full complex node matrix.
pub fn matrix_bytes(nb: usize, nn: usize) -> f64 {
    let p = packed_len(nb) as f64;
    let nn = nn as f64;
    8.0 * p + (8.0 * p).max(16.0 * p + 16.0 * nn * nn)
}

/// E0950 when `bytes` is above [`LIMIT_BYTES`]. The memory falls with `h⁻⁴`: the hint is the
/// grid with `bytes` at the limit, rounded up to 0.01 mm.
fn guard(bytes: f64, h: f64) -> Result<(), LayoutError> {
    if bytes <= LIMIT_BYTES {
        return Ok(());
    }
    let x = h * lohuwika_math::powf(bytes / LIMIT_BYTES, 0.25);
    let x = ((x * 100.0).ceil() / 100.0).max(h + 0.01);
    Err(LayoutError::input(
        "E0950",
        format!(
            "PEEC matrix needs {:.1} GB (limit 4 GB); raise peec_grid_mm to at least {x:.2} mm",
            bytes / 1e9
        ),
    ))
}

/// Copper layers of an item's layer list (`*.Cu`, `F&B.Cu`, names).
fn layer_count(names: &[String], copper: usize) -> f64 {
    let n: usize = names
        .iter()
        .map(|n| match n.as_str() {
            "*.Cu" => copper,
            "F&B.Cu" => 2,
            n if n.ends_with(".Cu") => 1,
            _ => 0,
        })
        .sum();
    n.min(copper) as f64
}

/// Copper area of all layers in mm², without painting: the size estimate before the grid exists.
fn copper_area(board: &Board) -> f64 {
    let copper = dc::raster::physical_layers(board).len();
    let mut area = 0.0;
    for t in &board.tracks {
        let length = match t.mid {
            Some(m) => geom::arc_length(t.start, m, t.end),
            None => geom::dist(t.start, t.end),
        };
        area += length * t.width + std::f64::consts::PI * t.width * t.width / 4.0;
    }
    for z in board.zones.iter().filter(|z| !z.rule_area) {
        if z.fills.is_empty() {
            area += geom::polygon_area(&z.outline).abs() * layer_count(&z.layers, copper);
        } else {
            area += z
                .fills
                .iter()
                .map(|(_, p)| geom::polygon_area(p).abs())
                .sum::<f64>();
        }
    }
    for f in &board.footprints {
        for p in f.pads.iter().filter(|p| p.kind != "np_thru_hole") {
            area += p.size.0 * p.size.1 * layer_count(&p.layers, copper);
        }
    }
    for v in &board.vias {
        area += std::f64::consts::PI * v.size * v.size / 4.0 * layer_count(&v.layers, copper);
    }
    area
}

/// Direction of a segment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Dir {
    /// From cell `(ix, iy)` to `(ix + 1, iy)`.
    X,
    /// From cell `(ix, iy)` to `(ix, iy + 1)`.
    Y,
    /// Via barrel from layer `layer` to `layer + 1`; `via`: index in the board's list.
    Z { via: usize },
}

/// One segment of the PEEC model.
#[derive(Clone, Debug)]
pub(crate) struct Segment {
    /// Nodes at the start and the end; the current flows from `a` to `b`.
    pub(crate) a: usize,
    pub(crate) b: usize,
    pub(crate) ohm: f64,
    pub(crate) dir: Dir,
    pub(crate) layer: usize,
    /// Cells at both ends.
    pub(crate) ca: usize,
    pub(crate) cb: usize,
    /// X, Y: column and row of `ca`. Z: unused.
    pub(crate) ix: usize,
    pub(crate) iy: usize,
    /// Z: centre in mm, ends in m (z down), radius in m.
    pub(crate) at: geom::Pt,
    pub(crate) z: (f64, f64),
    pub(crate) radius: f64,
}

/// A port of the network.
#[derive(Clone, Debug)]
pub(crate) struct Port {
    name: String,
    source: bool,
    node: usize,
    current: Option<f64>,
    /// Sink with a resistance: conductance and voltage of its node.
    tied: Option<(f64, f64)>,
}

/// The PEEC network of a board.
pub(crate) struct Network {
    pub(crate) grid: Grid,
    /// Node of every copper cell, `usize::MAX` without copper.
    pub(crate) cell_node: Vec<usize>,
    /// Cell is part of a pad, via land or port area.
    pub(crate) cell_group: Vec<bool>,
    /// Net of every cell (index in `nets`), `NONE` without copper.
    pub(crate) cell_net: Vec<u32>,
    pub(crate) nets: Vec<String>,
    pub(crate) nodes: usize,
    pub(crate) segments: Vec<Segment>,
    /// `[[dc_element]]`: nodes and conductance.
    pub(crate) elements: Vec<(usize, usize, f64)>,
    pub(crate) fixed: BTreeMap<usize, f64>,
    pub(crate) ports: Vec<Port>,
    /// Index of every node among the unknowns, `usize::MAX` for fixed nodes and copper without a
    /// sink.
    pub(crate) unknown: Vec<usize>,
    pub(crate) count: usize,
    /// Node belongs to copper with a sink.
    pub(crate) solved: Vec<bool>,
    /// Depth of every layer in m, thickness in m.
    pub(crate) depth: Vec<f64>,
    pub(crate) thickness: Vec<f64>,
}

fn setup(message: String) -> LayoutError {
    LayoutError::input("E0903", message)
}

/// The network of `dc` on its own grid, with the same conductances as [`dc::solve`].
fn network(board: &Board, dc: &DcConfig) -> Result<Network, LayoutError> {
    let grid = dc::grid(board, dc)?;
    let painted = dc::paint(board, dc, grid);
    let (r, kinds, group_cells) = (painted.raster, painted.kinds, painted.cells);
    let grid = r.grid.clone();
    let sheet = |c: usize| {
        let (l, _, _) = grid.split(c);
        dc::sigma(dc.temperature_c) * grid.thickness_mm[l] * 1e-3
    };
    let ng = kinds.len();
    let mut node = vec![usize::MAX; grid.cells()];
    let mut free = 0;
    for c in 0..grid.cells() {
        if r.net[c] == NONE {
            continue;
        }
        node[c] = if r.group[c] != NONE {
            r.group[c] as usize
        } else {
            free += 1;
            ng + free - 1
        };
    }
    let nodes = ng + free;
    let nl = grid.layers.len();
    let board_mm = board.height_mm();
    let seg_m = board_mm / (nl.max(2) - 1) as f64 * 1e-3;
    let depth: Vec<f64> = (0..nl).map(|l| l as f64 * seg_m).collect();
    let thickness: Vec<f64> = grid.thickness_mm.iter().map(|t| t * 1e-3).collect();

    let mut segments = Vec::new();
    for c in 0..grid.cells() {
        if r.net[c] == NONE {
            continue;
        }
        let (l, ix, iy) = grid.split(c);
        let right = (ix + 1 < grid.nx).then_some((c + 1, Dir::X));
        let down = (iy + 1 < grid.ny).then_some((c + grid.nx, Dir::Y));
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
            segments.push(Segment {
                a: node[c],
                b: node[d],
                ohm: 1.0 / g,
                dir,
                layer: l,
                ca: c,
                cb: d,
                ix,
                iy,
                at: (0.0, 0.0),
                z: (0.0, 0.0),
                radius: 0.0,
            });
        }
    }
    // Via barrels, as in `dc`, also for a via in a pad (LoHuWiKa#090).
    let mut lands: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (g, k) in kinds.iter().enumerate() {
        if let GroupKind::Via { via, layer } = k {
            if !group_cells[g].is_empty() {
                lands.insert((*via, *layer), g);
            }
        }
    }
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
    for (vi, v) in board.vias.iter().enumerate() {
        if v.drill <= 0.0 {
            continue;
        }
        let span = dc::via_span(&grid, &v.layers);
        for w in span.windows(2) {
            let (Some(ga), Some(gb)) = (land(vi, w[0]), land(vi, w[1])) else {
                continue;
            };
            if ga == gb {
                continue;
            }
            let (ix, iy) = grid.cell_of(v.pos);
            let res = dc::via_resistance(v.drill, dc.plating_um, seg_m * 1e3, dc.temperature_c);
            segments.push(Segment {
                a: ga,
                b: gb,
                ohm: res,
                dir: Dir::Z { via: vi },
                layer: w[0],
                ca: grid.index(w[0], ix, iy),
                cb: grid.index(w[1], ix, iy),
                ix,
                iy,
                at: v.pos,
                z: (depth[w[0]], depth[w[1]]),
                radius: v.drill / 2.0 * 1e-3,
            });
        }
    }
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
    let mut elements = Vec::new();
    for e in &dc.elements {
        elements.push((
            pad_node(&e.pads[0], &e.name)?,
            pad_node(&e.pads[1], &e.name)?,
            1.0 / e.resistance,
        ));
    }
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
    let mut fixed = BTreeMap::new();
    let mut ports = Vec::new();
    for (p, source) in dc
        .sources
        .iter()
        .map(|p| (p, true))
        .chain(dc.sinks.iter().map(|p| (p, false)))
    {
        let n = port_node(p)?;
        let mut port = Port {
            name: p.name.clone(),
            source,
            node: n,
            current: None,
            tied: None,
        };
        match (source, p.current, p.resistance) {
            (true, Some(i), _) => port.current = Some(i),
            (_, _, Some(res)) => port.tied = Some((1.0 / res, p.voltage.unwrap_or(0.0))),
            _ => {
                fixed.insert(n, p.voltage.unwrap_or(0.0));
            }
        }
        ports.push(port);
    }
    // Copper with a sink: the components that hold a fixed or tied node.
    let mut parent: Vec<usize> = (0..nodes).collect();
    let pairs = segments
        .iter()
        .map(|s| (s.a, s.b))
        .chain(elements.iter().map(|e| (e.0, e.1)));
    for (a, b) in pairs {
        let (a, b) = (dc::root(&mut parent, a), dc::root(&mut parent, b));
        if a != b {
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut anchored = vec![false; nodes];
    for n in fixed
        .keys()
        .copied()
        .chain(ports.iter().filter(|p| p.tied.is_some()).map(|p| p.node))
    {
        let c = dc::root(&mut parent, n);
        anchored[c] = true;
    }
    let solved: Vec<bool> = (0..nodes)
        .map(|n| anchored[dc::root(&mut parent, n)])
        .collect();
    let mut unknown = vec![usize::MAX; nodes];
    let mut count = 0;
    for n in 0..nodes {
        if solved[n] && !fixed.contains_key(&n) {
            unknown[n] = count;
            count += 1;
        }
    }
    segments.retain(|s| solved[s.a]);
    Ok(Network {
        cell_group: r.group.iter().map(|g| *g != NONE).collect(),
        cell_net: r.net.clone(),
        nets: r.nets.clone(),
        grid,
        cell_node: node,
        nodes,
        segments,
        elements,
        fixed,
        ports,
        unknown,
        count,
        solved,
        depth,
        thickness,
    })
}

/// Partial inductance matrix in H (packed). Segments on the grid repeat their offsets: every
/// mean is computed once per layer pair and offset.
fn inductances(net: &Network) -> Vec<f64> {
    let means = partial::Means::default();
    let h = net.grid.h * 1e-3;
    let mut cache: HashMap<(usize, usize, usize, usize), f64> = HashMap::new();
    let segs = &net.segments;
    let mut l = vec![0.0; packed_len(segs.len())];
    let mut k = 0;
    for (i, s) in segs.iter().enumerate() {
        for t in &segs[..=i] {
            l[k] = match (s.dir, t.dir) {
                (Dir::X, Dir::X) | (Dir::Y, Dir::Y) => {
                    let (la, lb) = (s.layer.min(t.layer), s.layer.max(t.layer));
                    let dx = s.ix.abs_diff(t.ix);
                    let dy = s.iy.abs_diff(t.iy);
                    let key = (la, lb, dx.min(dy), dx.max(dy));
                    *cache.entry(key).or_insert_with(|| {
                        let dz = net.depth[lb] - net.depth[la];
                        let off = (dx as f64 * h, dy as f64 * h, dz);
                        let th = (net.thickness[la], net.thickness[lb]);
                        partial::MU0_4PI * h * h * means.prisms(h, th, off)
                    })
                }
                (Dir::Z { .. }, Dir::Z { .. }) => {
                    let d = geom::dist(s.at, t.at) * 1e-3;
                    partial::filaments(s.z, t.z, d.max(s.radius).max(t.radius))
                }
                _ => 0.0,
            };
            k += 1;
        }
    }
    l
}

/// Current of every segment and the values of the ports at one frequency.
pub(crate) struct Solved {
    pub(crate) current: Vec<C>,
    pub(crate) ports: Vec<(String, bool, C, C)>,
}

fn failed(f: f64) -> LayoutError {
    LayoutError::input(
        "E0902",
        format!("solver did not converge (PEEC matrix singular at {f} Hz)"),
    )
}

/// Solve the network at `f` > 0 Hz with the inductance matrix `l`.
fn solve_at(net: &Network, l: &[f64], f: f64) -> Result<Solved, LayoutError> {
    let w = 2.0 * std::f64::consts::PI * f;
    let nb = net.segments.len();
    let nn = net.count;
    let mut z = Vec::with_capacity(l.len());
    for (i, seg) in net.segments.iter().enumerate() {
        let ri = i * (i + 1) / 2;
        for j in 0..=i {
            let re = if i == j { seg.ohm } else { 0.0 };
            z.push(C::new(re, w * l[ri + j]));
        }
    }
    let zf = Ldlt::new(nb, z).ok_or_else(|| failed(f))?;
    let u = |n: usize| net.unknown[n];
    let fixed = |n: usize| net.fixed.get(&n).copied();
    // Right side of the segments from the fixed voltages.
    let c: Vec<C> = net
        .segments
        .iter()
        .map(|s| C::real(fixed(s.a).unwrap_or(0.0) - fixed(s.b).unwrap_or(0.0)))
        .collect();
    let mut y = vec![C::ZERO; nn * nn];
    let mut rhs = vec![C::ZERO; nn];
    for &(a, b, g) in &net.elements {
        match (u(a) != usize::MAX, u(b) != usize::MAX) {
            (true, true) => {
                let (p, q) = (u(a), u(b));
                y[p * nn + p] += C::real(g);
                y[q * nn + q] += C::real(g);
                y[p * nn + q] -= C::real(g);
                y[q * nn + p] -= C::real(g);
            }
            (true, false) => {
                y[u(a) * nn + u(a)] += C::real(g);
                rhs[u(a)] += C::real(g * fixed(b).unwrap_or(0.0));
            }
            (false, true) => {
                y[u(b) * nn + u(b)] += C::real(g);
                rhs[u(b)] += C::real(g * fixed(a).unwrap_or(0.0));
            }
            (false, false) => {}
        }
    }
    for p in &net.ports {
        let n = u(p.node);
        if n == usize::MAX {
            continue;
        }
        if let Some((g, v)) = p.tied {
            y[n * nn + n] += C::real(g);
            rhs[n] += C::real(g * v);
        }
        if let Some(i) = p.current {
            rhs[n] += C::real(i);
        }
    }
    // Y += A Z⁻¹ Aᵀ, one column per unknown node; A has +1 at the start of a segment.
    let mut touching: Vec<Vec<(usize, f64)>> = vec![Vec::new(); nn];
    for (k, s) in net.segments.iter().enumerate() {
        if u(s.a) != usize::MAX {
            touching[u(s.a)].push((k, 1.0));
        }
        if u(s.b) != usize::MAX {
            touching[u(s.b)].push((k, -1.0));
        }
    }
    let gather = |x: &[C], y: &mut [C], col: usize| {
        for (k, s) in net.segments.iter().enumerate() {
            if u(s.a) != usize::MAX {
                y[u(s.a) * nn + col] += x[k];
            }
            if u(s.b) != usize::MAX {
                y[u(s.b) * nn + col] -= x[k];
            }
        }
    };
    let mut x = vec![C::ZERO; nb];
    for (col, list) in touching.iter().enumerate() {
        x.iter_mut().for_each(|v| *v = C::ZERO);
        let mut first = nb;
        for &(k, sign) in list {
            x[k] = C::real(sign);
            first = first.min(k);
        }
        if first == nb {
            continue;
        }
        zf.solve(&mut x, first);
        gather(&x, &mut y, col);
    }
    let mut x0 = c.clone();
    zf.solve(&mut x0, 0);
    for (k, s) in net.segments.iter().enumerate() {
        if u(s.a) != usize::MAX {
            rhs[u(s.a)] -= x0[k];
        }
        if u(s.b) != usize::MAX {
            rhs[u(s.b)] += x0[k];
        }
    }
    let phi = if nn > 0 {
        Lu::new(nn, y).ok_or_else(|| failed(f))?.solve(&rhs)
    } else {
        Vec::new()
    };
    let voltage: Vec<C> = (0..net.nodes)
        .map(|n| match (fixed(n), u(n)) {
            (Some(v), _) => C::real(v),
            (None, k) if k != usize::MAX => phi[k],
            _ => C::new(f64::NAN, f64::NAN),
        })
        .collect();
    let mut current: Vec<C> = net
        .segments
        .iter()
        .map(|s| voltage[s.a] - voltage[s.b])
        .collect();
    zf.solve(&mut current, 0);
    let ports = port_values(net, &voltage, &current);
    Ok(Solved { current, ports })
}

/// Current and voltage of every port, as in `dc`: a source gives its current into the copper, a
/// sink takes its current out of it.
fn port_values(net: &Network, voltage: &[C], current: &[C]) -> Vec<(String, bool, C, C)> {
    let mut out_flow = vec![C::ZERO; net.nodes];
    for (s, i) in net.segments.iter().zip(current) {
        out_flow[s.a] += *i;
        out_flow[s.b] -= *i;
    }
    for &(a, b, g) in &net.elements {
        let i = (voltage[a] - voltage[b]) * g;
        out_flow[a] += i;
        out_flow[b] -= i;
    }
    net.ports
        .iter()
        .map(|p| {
            let v = voltage[p.node];
            let i = match (p.source, p.current, p.tied) {
                (true, Some(i), _) => C::real(i),
                (true, None, _) => out_flow[p.node],
                (false, _, Some((g, v0))) => (v - C::real(v0)) * g,
                (false, _, None) => -out_flow[p.node],
            };
            (p.name.clone(), p.source, i, v)
        })
        .collect()
}

/// The `dc` solution in the form of [`Solved`] (frequency 0, R2 edge case).
fn from_dc(net: &Network, s: &dc::Solution) -> Solved {
    let mut voltage = vec![C::new(f64::NAN, f64::NAN); net.nodes];
    for (c, n) in net.cell_node.iter().enumerate() {
        if *n != usize::MAX && net.solved[*n] {
            voltage[*n] = C::real(s.voltage[c]);
        }
    }
    let current = net
        .segments
        .iter()
        .map(|g| (voltage[g.a] - voltage[g.b]) * (1.0 / g.ohm))
        .collect();
    let ports = s
        .ports
        .iter()
        .map(|p| {
            (
                p.name.clone(),
                p.source,
                C::real(p.current_a),
                C::real(p.voltage_v),
            )
        })
        .collect();
    Solved { current, ports }
}

/// Phase in degrees.
fn phase(c: C) -> f64 {
    if c == C::ZERO {
        0.0
    } else {
        geom::atan2(c.im, c.re) * 180.0 / std::f64::consts::PI
    }
}

/// Complex current density `(Jx, Jy)` of every cell in A/mm²: the mean of the segment currents
/// through its two faces in x and in y over the cross-section `h · t`. Zero without a segment.
pub(crate) fn cell_density(net: &Network, current: &[C]) -> Vec<(C, C)> {
    let g = &net.grid;
    let mut face = vec![[C::ZERO; 4]; g.cells()];
    for (seg, i) in net.segments.iter().zip(current) {
        match seg.dir {
            Dir::X => {
                face[seg.ca][1] = *i;
                face[seg.cb][0] = *i;
            }
            Dir::Y => {
                face[seg.ca][3] = *i;
                face[seg.cb][2] = *i;
            }
            Dir::Z { .. } => {}
        }
    }
    face.iter()
        .enumerate()
        .map(|(c, f)| {
            let area = g.h * g.thickness_mm[g.split(c).0];
            ((f[0] + f[1]) * (0.5 / area), (f[2] + f[3]) * (0.5 / area))
        })
        .collect()
}

/// JSON of one frequency (units: mA, mV, A/mm², degrees, mm).
fn frequency_json(net: &Network, f: f64, s: &Solved) -> J {
    let g = &net.grid;
    let ma = |c: C| c * 1e3;
    let ports = s
        .ports
        .iter()
        .map(|(name, source, i, v)| {
            let (i, v) = (ma(*i), ma(*v));
            J::obj([
                ("name", J::str(name)),
                ("kind", J::str(if *source { "source" } else { "sink" })),
                ("current_ma", J::Num(i.abs())),
                ("current_re_ma", J::Num(i.re)),
                ("current_im_ma", J::Num(i.im)),
                ("current_phase_deg", J::Num(phase(i))),
                ("voltage_mv", J::Num(v.abs())),
                ("voltage_re_mv", J::Num(v.re)),
                ("voltage_im_mv", J::Num(v.im)),
            ])
        })
        .collect();
    let mut segments = Vec::with_capacity(net.segments.len());
    for (seg, i) in net.segments.iter().zip(&s.current) {
        let (dir, at) = match seg.dir {
            Dir::X => {
                let c = g.centre(seg.ix, seg.iy);
                ("x", (c.0 + g.h / 2.0, c.1))
            }
            Dir::Y => {
                let c = g.centre(seg.ix, seg.iy);
                ("y", (c.0, c.1 + g.h / 2.0))
            }
            Dir::Z { .. } => ("z", seg.at),
        };
        let mut m = BTreeMap::new();
        m.insert("layer".to_owned(), J::str(&g.layers[seg.layer]));
        m.insert("dir".to_owned(), J::str(dir));
        m.insert("x_mm".to_owned(), J::Num(at.0));
        m.insert("y_mm".to_owned(), J::Num(at.1));
        let i = ma(*i);
        m.insert("current_ma".to_owned(), J::Num(i.abs()));
        m.insert("current_re_ma".to_owned(), J::Num(i.re));
        m.insert("current_im_ma".to_owned(), J::Num(i.im));
        if let Dir::Z { via } = seg.dir {
            m.insert("to_layer".to_owned(), J::str(&g.layers[seg.layer + 1]));
            m.insert("via".to_owned(), J::count(via));
        }
        segments.push(J::Obj(m));
    }
    let density = cell_density(net, &s.current);
    let mut cells = Vec::new();
    let mut best = (0.0, String::new(), (0.0, 0.0));
    for (c, n) in net.cell_node.iter().enumerate() {
        if *n == usize::MAX || !net.solved[*n] {
            continue;
        }
        let (l, ix, iy) = g.split(c);
        let at = g.centre(ix, iy);
        let (j, ph) = if net.cell_group[c] {
            (0.0, 0.0)
        } else {
            let (jx, jy) = density[c];
            let main = if jx.abs() >= jy.abs() { jx } else { jy };
            ((jx.norm_sqr() + jy.norm_sqr()).sqrt(), phase(main))
        };
        if j > best.0 {
            best = (j, g.layers[l].clone(), at);
        }
        cells.push(J::obj([
            ("layer", J::str(&g.layers[l])),
            ("x_mm", J::Num(at.0)),
            ("y_mm", J::Num(at.1)),
            ("j_a_mm2", J::Num(j)),
            ("phase_deg", J::Num(ph)),
        ]));
    }
    J::obj([
        ("freq_hz", J::Num(f)),
        ("ports", J::Arr(ports)),
        ("segments", J::Arr(segments)),
        ("cells", J::Arr(cells)),
        ("max_current_density_a_mm2", J::Num(best.0)),
        (
            "max_current_density_at",
            J::obj([
                ("layer", J::str(&best.1)),
                ("x_mm", J::Num(best.2 .0)),
                ("y_mm", J::Num(best.2 .1)),
            ]),
        ),
    ])
}

/// Values of `hf` with a direction for `--compare`: none, a change is `changed`.
pub fn direction(_key: &str) -> Direction {
    Direction::None
}

/// The network of a board and its solution at every frequency of a list.
pub(crate) struct Hf {
    pub(crate) net: Network,
    pub(crate) list: Vec<f64>,
    /// One per entry of `list`.
    pub(crate) solved: Vec<Solved>,
    /// The `dc` solution on the PEEC grid (frequency 0).
    pub(crate) dc: Solved,
    /// Memory of the dense matrices, 0 without a frequency above 0.
    pub(crate) bytes: f64,
    pub(crate) cond: Option<f64>,
    pub(crate) warnings: Vec<String>,
}

/// E0950 from the copper area alone, two segments per cell: before the grid exists.
pub(crate) fn check_size(board: &Board, cfg: &Config) -> Result<(), LayoutError> {
    let h = cfg.hf.peec_grid_mm;
    let cells = copper_area(board) / (h * h);
    guard(matrix_bytes((2.0 * cells) as usize, cells as usize), h)
}

/// Solve the board at every frequency of `list` (R1 to R5): size guard, network, inductances,
/// one solve per frequency above 0. Errors E0950, E0902 and those of `dc` pass through.
pub(crate) fn solve(board: &Board, cfg: &Config, list: &[f64]) -> Result<Hf, LayoutError> {
    let mut dc_cfg = cfg.dc.clone();
    dc_cfg.grid_mm = cfg.hf.peec_grid_mm;
    let h = dc_cfg.grid_mm;
    let ac = list.iter().any(|f| *f > 0.0);
    if ac {
        check_size(board, cfg)?;
    }
    // Checks the ports and gives the solution at 0 Hz.
    let dc_solution = dc::solve(board, &dc_cfg, None).map_err(|mut e| {
        if e.code == "E0901" {
            // The grid of `dc` has another key here.
            e.message = e.message.replace("grid_mm", "peec_grid_mm");
        }
        e
    })?;
    let mut warnings = dc_solution.warnings.clone();
    let net = network(board, &dc_cfg)?;
    let (nb, nn) = (net.segments.len(), net.count);
    let bytes = matrix_bytes(nb, nn);
    let mut cond = None;
    let mut l = Vec::new();
    if ac {
        guard(bytes, h)?;
        l = inductances(&net);
        let c = dense::condition(nb, &l);
        if c > COND_LIMIT {
            warnings.push(format!(
                "PEEC matrix ill-conditioned (cond {c:.3e}); results may be inaccurate"
            ));
        }
        cond = Some(c);
    }
    let mut solved = Vec::with_capacity(list.len());
    for f in list {
        solved.push(if *f > 0.0 {
            solve_at(&net, &l, *f)?
        } else {
            from_dc(&net, &dc_solution)
        });
    }
    let dc = from_dc(&net, &dc_solution);
    Ok(Hf {
        net,
        list: list.to_vec(),
        solved,
        dc,
        bytes: if ac { bytes } else { 0.0 },
        cond,
        warnings,
    })
}

/// Run the tool for the frequencies of `--freq`.
pub fn run(board: &Board, cfg: &Config, freq: &str) -> Result<ToolOutput, LayoutError> {
    let list = frequencies(freq)?;
    let hf = solve(board, cfg, &list)?;
    let net = &hf.net;
    let out: Vec<J> = hf
        .list
        .iter()
        .zip(&hf.solved)
        .map(|(f, s)| frequency_json(net, *f, s))
        .collect();
    let g = &net.grid;
    let results = J::obj([
        (
            "grid",
            J::obj([
                ("peec_grid_mm", J::Num(g.h)),
                ("nx", J::count(g.nx)),
                ("ny", J::count(g.ny)),
                ("layers", J::count(g.layers.len())),
                ("segments", J::count(net.segments.len())),
                ("unknowns", J::count(net.count)),
                ("matrix_gb", J::Num(hf.bytes / 1e9)),
                ("inductance_condition", J::opt_num(hf.cond)),
            ]),
        ),
        ("frequencies", J::Arr(out)),
    ]);
    Ok(ToolOutput {
        results,
        findings: Vec::new(),
        warnings: hf.warnings,
    })
}
