// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `field --freq` (LoHuWiKa#047): high-frequency current from the PEEC model of LoHuWiKa#049, the
//! magnetic near field above the board ([`crate::nearfield`]) and EMC hotspots per frequency:
//! return path interruptions, slot crossings, layer changes without a return via, near-field
//! maxima. Format: `docs/api/layout.md`, tool `field`.

use std::collections::{BTreeMap, BTreeSet};

use crate::board::Board;
use crate::config::Config;
use crate::dc::raster::{Grid, NONE};
use crate::geom::{self, Pt};
use crate::json::J;
use crate::nearfield;
use crate::peec::dense::C;
use crate::peec::{self, Dir, Hf, Network, Solved};
use crate::LayoutError;

/// Frequencies of `--freq default` (R1, assumed in the ticket).
pub const DEFAULT_FREQ_HZ: [f64; 4] = [1e3, 1e6, 1e7, 1e8];
/// "Under the trace": copper within this distance of the centre line, mm (R4) ...
pub const UNDER_MM: f64 = 2.0;
/// ... or this many distances between track and reference layer, if that is more `(assumed)`:
/// over a full plane the share within ±x is about `2/π · atan(x / distance)`, 80 % at 3.
pub const UNDER_DISTANCES: f64 = 3.0;
/// At a corner sharper than this (cosine of 30°) the cut across the track is not defined.
const CORNER_COS: f64 = 0.866;
/// A sample of a track is a return path interruption when less than this share of the track
/// current flows back under it `(assumed)`.
pub const RETURN_SHARE: f64 = 0.5;
/// A track sample or via barrel carries signal current from this share of the largest port
/// current on `(assumed)`.
pub const SIGNAL_SHARE: f64 = 0.1;
/// A layer change needs a via or plated pad of the return net within this distance (centre to centre), mm (R4).
pub const RETURN_VIA_MM: f64 = 1.0;

fn no_frequency() -> LayoutError {
    LayoutError::input("E0944", "no frequency given".to_owned())
}

/// Frequencies of `field --freq` (R1): `default` for [`DEFAULT_FREQ_HZ`], otherwise the syntax of
/// `hf` ([`peec::frequencies`], errors E0951, E0952). An empty list is E0944.
///
/// ```
/// use lohuwika_layout::field::emc::frequencies;
/// assert_eq!(frequencies("default").unwrap(), [1e3, 1e6, 1e7, 1e8]);
/// assert_eq!(frequencies("1e7").unwrap(), [1e7]);
/// assert_eq!(frequencies(" , ").unwrap_err().to_string(), "error E0944: no frequency given");
/// ```
pub fn frequencies(text: &str) -> Result<Vec<f64>, LayoutError> {
    let t = text.trim();
    if t.split(',').all(|s| s.trim().is_empty()) {
        return Err(no_frequency());
    }
    if t == "default" {
        return Ok(DEFAULT_FREQ_HZ.to_vec());
    }
    peec::frequencies(t)
}

/// E0943 for a near-field plane at or below the copper (`[field] nearfield_mm`).
pub(crate) fn check_height(mm: f64) -> Result<f64, LayoutError> {
    if mm.is_finite() && mm > 0.0 {
        Ok(mm)
    } else {
        Err(LayoutError::input(
            "E0943",
            "near-field height must be > 0 mm above the copper".to_owned(),
        ))
    }
}

/// Short name of a frequency for the viewer: `DC`, `1 kHz`, `2.5 MHz`.
pub fn label(f: Option<f64>) -> String {
    let Some(f) = f else {
        return "DC".to_owned();
    };
    let (scale, unit) = if f >= 1e9 {
        (1e9, "GHz")
    } else if f >= 1e6 {
        (1e6, "MHz")
    } else if f >= 1e3 {
        (1e3, "kHz")
    } else {
        (1.0, "Hz")
    };
    let s = format!("{:.3}", f / scale);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s} {unit}")
}

/// One solution in the view: DC on the PEEC grid or one frequency.
pub struct View {
    /// `None`: DC.
    pub freq: Option<f64>,
    /// Per cell: |J| = sqrt(|Jx|² + |Jy|²) in A/mm² along the direction of the current at its
    /// phase, and that phase in degrees (−90 to 90). Zero in pads, via lands and areas.
    pub jx: Vec<f64>,
    pub jy: Vec<f64>,
    pub phase: Vec<f64>,
    /// |H| in A/m per cell centre of one layer (row by row).
    pub h: Vec<f64>,
    pub j_max: (f64, String, Pt),
    pub h_max: (f64, Pt),
    pub hotspots: Vec<J>,
}

/// Result of the HF part of `field`.
pub struct Emc {
    pub(crate) hf: Hf,
    pub height_mm: f64,
    /// `views[0]` is DC, then one per frequency in the order of `--freq`.
    pub views: Vec<View>,
}

/// Solve and analyse the frequencies `list` (R1, R3, R4).
pub(crate) fn analyse(board: &Board, cfg: &Config, list: &[f64]) -> Result<Emc, LayoutError> {
    let height = check_height(cfg.field.nearfield_mm)?;
    // Also for 0 Hz alone: the near field takes every segment at every point.
    peec::check_size(board, cfg)?;
    let mut hf = peec::solve(board, cfg, list)?;
    let all: Vec<(Option<f64>, &Solved)> = std::iter::once((None, &hf.dc))
        .chain(hf.list.iter().zip(&hf.solved).map(|(f, s)| (Some(*f), s)))
        .collect();
    let currents: Vec<&[C]> = all.iter().map(|(_, s)| s.current.as_slice()).collect();
    let maps = nearfield::maps(&hf.net, &currents, height);
    let mut views = Vec::with_capacity(all.len());
    let mut idle = BTreeSet::new();
    for ((freq, s), h) in all.into_iter().zip(maps) {
        views.push(view(board, &hf.net, freq, s, h, &mut idle));
    }
    hf.warnings.extend(idle);
    Ok(Emc {
        hf,
        height_mm: height,
        views,
    })
}

fn view(
    board: &Board,
    net: &Network,
    freq: Option<f64>,
    s: &Solved,
    h: Vec<f64>,
    idle: &mut BTreeSet<String>,
) -> View {
    let g = &net.grid;
    let density = peec::cell_density(net, &s.current);
    let n = g.cells();
    let (mut jx, mut jy, mut phase) = (vec![0.0; n], vec![0.0; n], vec![0.0; n]);
    let mut j_max = (0.0, String::new(), (0.0, 0.0));
    for c in 0..n {
        if !free(net, c) {
            continue;
        }
        let (x, y) = density[c];
        let (v, ph) = polarised(x, y);
        let mag = (x.norm_sqr() + y.norm_sqr()).sqrt();
        let len = (v.0 * v.0 + v.1 * v.1).sqrt();
        if len > 0.0 {
            jx[c] = v.0 / len * mag;
            jy[c] = v.1 / len * mag;
        }
        phase[c] = ph;
        if mag > j_max.0 {
            let (l, ix, iy) = g.split(c);
            j_max = (mag, g.layers[l].clone(), g.centre(ix, iy));
        }
    }
    let mut h_max = (0.0, (0.0, 0.0));
    for (k, v) in h.iter().enumerate() {
        if *v > h_max.0 {
            h_max = (*v, g.centre(k % g.nx, k / g.nx));
        }
    }
    let hotspots = hotspots(board, net, s, &h, idle);
    View {
        freq,
        jx,
        jy,
        phase,
        h,
        j_max,
        h_max,
        hotspots,
    }
}

/// Solved copper cell outside pads, via lands and areas.
fn free(net: &Network, c: usize) -> bool {
    let n = net.cell_node[c];
    n != usize::MAX && net.solved[n] && !net.cell_group[c]
}

/// Direction and phase of a complex vector `(x, y)`: the phase `φ` in (−90°, 90°] at which the
/// real vector `Re(J·e^(−jφ))` is longest, and that vector. `φ = arg(x² + y²) / 2`.
fn polarised(x: C, y: C) -> ((f64, f64), f64) {
    let s = x * x + y * y;
    let phi = if s == C::ZERO {
        0.0
    } else {
        geom::atan2(s.im, s.re) / 2.0
    };
    let (c, sn) = (lohuwika_math::cos(phi), lohuwika_math::sin(phi));
    let v = (x.re * c + x.im * sn, y.re * c + y.im * sn);
    (v, phi * 180.0 / std::f64::consts::PI)
}

/// Largest current of a port at this frequency, A.
fn reference_current(s: &Solved) -> f64 {
    s.ports.iter().map(|p| p.2.abs()).fold(0.0, f64::max)
}

/// Segment currents by cell: to the next cell in x and in y.
struct Lateral {
    right: Vec<C>,
    down: Vec<C>,
}

impl Lateral {
    fn new(net: &Network, current: &[C]) -> Self {
        let n = net.grid.cells();
        let (mut right, mut down) = (vec![C::ZERO; n], vec![C::ZERO; n]);
        for (seg, i) in net.segments.iter().zip(current) {
            match seg.dir {
                Dir::X => right[seg.ca] = *i,
                Dir::Y => down[seg.ca] = *i,
                Dir::Z { .. } => {}
            }
        }
        Self { right, down }
    }

    /// Current in direction `t` over the line across the track at `p`, on layer `l`, at most
    /// `reach` mm beside the centre line: the sum of the segments from one side of the line to
    /// the other. By Kirchhoff's law exact in every direction when the line cuts all of a
    /// conductor. `net`: only copper of this net.
    fn across(&self, net: &Network, l: usize, p: Pt, t: Pt, reach: f64, only: Option<u32>) -> C {
        let g = &net.grid;
        let r = reach + g.h;
        let (x0, y0) = g.cell_of((p.0 - r, p.1 - r));
        let (x1, y1) = g.cell_of((p.0 + r, p.1 + r));
        let place = |ix: usize, iy: usize| {
            let q = g.centre(ix, iy);
            let d = (q.0 - p.0, q.1 - p.1);
            (d.0 * t.0 + d.1 * t.1, -d.0 * t.1 + d.1 * t.0)
        };
        let mut sum = C::ZERO;
        for iy in y0..=y1 {
            for ix in x0..=x1 {
                let c = g.index(l, ix, iy);
                if only.is_some_and(|n| net.cell_net[c] != n) {
                    continue;
                }
                let (a, side) = place(ix, iy);
                for (jx, jy, i) in [(ix + 1, iy, self.right[c]), (ix, iy + 1, self.down[c])] {
                    let (b, other) = place(jx, jy);
                    if (a < 0.0) == (b < 0.0) || ((side + other) / 2.0).abs() > reach {
                        continue;
                    }
                    if a < 0.0 {
                        sum += i;
                    } else {
                        sum -= i;
                    }
                }
            }
        }
        sum
    }
}

/// Connected tracks of one net on one layer, end to end: a router leaves a straight line in many
/// short pieces. The chain ends at a branch and at a free end.
struct Chain {
    layer: usize,
    net: String,
    /// Points, and the width of the piece after each point but the last.
    pts: Vec<Pt>,
    width: Vec<f64>,
    /// First and last point: a branch or a closed loop (the conductor goes on).
    branch: (bool, bool),
}

type Node = (usize, String, i64, i64);

/// Chains in the order of their first track, in the direction of that track.
fn chains(board: &Board, g: &Grid) -> Vec<Chain> {
    let um = |v: f64| (v * 1e3).round() as i64;
    let net = |k: usize| board.tracks[k].net.clone().unwrap_or_default();
    let node = |k: usize, l: usize, p: Pt| -> Node { (l, net(k), um(p.0), um(p.1)) };
    let mut ends: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    let mut used = vec![false; board.tracks.len()];
    for (k, t) in board.tracks.iter().enumerate() {
        match g.layer(&t.layer) {
            Some(l) if t.start != t.end || t.mid.is_some() => {
                ends.entry(node(k, l, t.start)).or_default().push(k);
                ends.entry(node(k, l, t.end)).or_default().push(k);
            }
            _ => used[k] = true,
        }
    }
    let mut out = Vec::new();
    for k in 0..board.tracks.len() {
        if used[k] {
            continue;
        }
        used[k] = true;
        let Some(l) = g.layer(&board.tracks[k].layer) else {
            continue;
        };
        // Tracks after (false) and before (true) the first one: index and "start to end".
        let mut walk = |back: bool| {
            let first = &board.tracks[k];
            let mut at = if back { first.start } else { first.end };
            let mut list = Vec::new();
            loop {
                let here = &ends[&node(k, l, at)];
                let next = here.iter().copied().find(|n| !used[*n]);
                let (2, Some(n)) = (here.len(), next) else {
                    // One track: a free end. Two and none left: a closed loop.
                    return (list, here.len() > 1);
                };
                used[n] = true;
                let t = &board.tracks[n];
                let forward = node(k, l, t.start) == node(k, l, at);
                at = if forward { t.end } else { t.start };
                list.push((n, forward));
            }
        };
        let (after, branch_after) = walk(false);
        let (before, branch_before) = walk(true);
        let order: Vec<(usize, bool)> = before
            .into_iter()
            .rev()
            .map(|(n, forward)| (n, !forward))
            .chain(std::iter::once((k, true)))
            .chain(after)
            .collect();
        let (mut pts, mut width): (Vec<Pt>, Vec<f64>) = (Vec::new(), Vec::new());
        for (n, forward) in order {
            let t = &board.tracks[n];
            let mut piece = crate::dc::raster::track_pieces(t.start, t.mid, t.end, g.h / 2.0);
            if !forward {
                piece.reverse();
            }
            width.extend(std::iter::repeat(t.width).take(piece.len() - 1));
            if !pts.is_empty() {
                piece.remove(0);
            }
            pts.extend(piece);
        }
        out.push(Chain {
            layer: l,
            net: net(k),
            pts,
            width,
            branch: (branch_before, branch_after),
        });
    }
    out
}

/// A point on a chain.
struct Sample {
    pos: Pt,
    /// Unit direction.
    dir: Pt,
    width: f64,
    /// Distance along the chain from its start.
    s: f64,
    /// Next to a corner.
    corner: bool,
}

/// Points every `step` mm along `c`, and the length of it.
fn samples(c: &Chain, step: f64) -> (Vec<Sample>, f64) {
    let mut start = vec![0.0];
    for w in c.pts.windows(2) {
        start.push(start[start.len() - 1] + geom::dist(w[0], w[1]));
    }
    let total = start[start.len() - 1];
    let dir = |k: usize| {
        let (a, b, len) = (c.pts[k], c.pts[k + 1], start[k + 1] - start[k]);
        (len > 0.0).then(|| ((b.0 - a.0) / len, (b.1 - a.1) / len))
    };
    let dirs: Vec<Option<Pt>> = (0..c.width.len()).map(dir).collect();
    let mut corners = Vec::new();
    let mut last: Option<Pt> = None;
    for (k, d) in dirs.iter().enumerate() {
        let Some(d) = d else { continue };
        if last.is_some_and(|e| e.0 * d.0 + e.1 * d.1 < CORNER_COS) {
            corners.push(start[k]);
        }
        last = Some(*d);
    }
    let mut out = Vec::new();
    let (mut k, mut n) = (0, 0);
    loop {
        let s = step * f64::from(n);
        if s > total + 1e-9 {
            return (out, total);
        }
        n += 1;
        while k + 1 < dirs.len() && (start[k + 1] < s || dirs[k].is_none()) {
            k += 1;
        }
        let Some(t) = dirs[k] else { continue };
        let u = (s - start[k]).clamp(0.0, start[k + 1] - start[k]);
        let width = c.width[k];
        out.push(Sample {
            pos: (c.pts[k].0 + t.0 * u, c.pts[k].1 + t.1 * u),
            dir: t,
            width,
            s,
            corner: corners.iter().any(|x| (x - s).abs() < width / 2.0 + step),
        });
    }
}

fn net_name(net: &Network, c: usize) -> &str {
    net.nets
        .get(net.cell_net[c] as usize)
        .map_or("", String::as_str)
}

/// Vias and pads of a net: centre and half of the larger size.
fn own_lands(board: &Board, name: &str) -> Vec<(Pt, f64)> {
    let is = |n: &Option<String>| n.as_deref().unwrap_or("") == name;
    let vias = board.vias.iter().filter(|v| is(&v.net));
    let pads = board.footprints.iter().flat_map(|f| &f.pads);
    vias.map(|v| (v.pos, v.size / 2.0))
        .chain(
            pads.filter(|p| is(&p.net))
                .map(|p| (p.pos, p.size.0.max(p.size.1) / 2.0)),
        )
        .collect()
}

/// Runs of consecutive `true` entries: (first, last).
fn runs(flags: &[bool]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < flags.len() {
        if flags[k] {
            let a = k;
            while k + 1 < flags.len() && flags[k + 1] {
                k += 1;
            }
            out.push((a, k));
        }
        k += 1;
    }
    out
}

fn at(x: Pt) -> [(&'static str, J); 2] {
    [("x_mm", J::Num(x.0)), ("y_mm", J::Num(x.1))]
}

fn object(items: Vec<(&str, J)>) -> J {
    J::Obj(items.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// Hotspots of one solution (R4), in the order: return path, slot crossing, layer change,
/// near field. `idle`: warnings about planes without a calculated current.
fn hotspots(
    board: &Board,
    net: &Network,
    s: &Solved,
    h: &[f64],
    idle: &mut BTreeSet<String>,
) -> Vec<J> {
    let g = &net.grid;
    let i_ref = reference_current(s);
    let mut returns = Vec::new();
    let mut slots = Vec::new();
    let mut changes = Vec::new();
    if i_ref > 0.0 {
        let lateral = Lateral::new(net, &s.current);
        // Filled nets under tracks with current: the return nets.
        let mut planes: BTreeSet<&str> = BTreeSet::new();
        for t in chains(board, g) {
            let (lt, name) = (t.layer, t.net.as_str());
            let (smp, total) = samples(&t, g.h);
            let cell = |l: usize, p: Pt| {
                let (ix, iy) = g.cell_of(p);
                g.index(l, ix, iy)
            };
            // Copper of a layer under a point, without the lands of the own net.
            let copper = |l: usize, p: Pt| {
                let c = cell(l, p);
                net.cell_net[c] != NONE && !(net.cell_group[c] && net_name(net, c) == name)
            };
            // Reference layer: the nearest other layer with copper under half the samples.
            let reference = (0..g.layers.len())
                .filter(|l| *l != lt)
                .filter(|l| 2 * smp.iter().filter(|q| copper(*l, q.pos)).count() >= smp.len())
                .min_by_key(|l| (l.abs_diff(lt), *l));
            let (Some(lr), false) = (reference, smp.is_empty()) else {
                continue;
            };
            let distance = (net.depth[lr] - net.depth[lt]).abs() * 1e3;
            let reach = UNDER_MM.max(UNDER_DISTANCES * distance);
            let own = net.nets.iter().position(|n| n == name).map(|n| n as u32);
            let mut carry = Vec::with_capacity(smp.len());
            let mut under = Vec::with_capacity(smp.len());
            let mut share = Vec::with_capacity(smp.len());
            let mut current = Vec::with_capacity(smp.len());
            for q in &smp {
                let i_t = lateral.across(net, lt, q.pos, q.dir, q.width / 2.0 + g.h, own);
                let mut i_r = C::ZERO;
                for l in (0..g.layers.len()).filter(|l| *l != lt) {
                    i_r += lateral.across(net, l, q.pos, q.dir, reach, None);
                }
                let it2 = i_t.norm_sqr();
                carry.push(i_t.abs() >= SIGNAL_SHARE * i_ref);
                under.push(copper(lr, q.pos));
                // Share of the track current that flows back under it (opposite direction).
                let back = i_r * C::new(i_t.re, -i_t.im);
                share.push(if it2 > 0.0 { -back.re / it2 } else { 0.0 });
                current.push(i_t.abs());
            }
            if !carry.contains(&true) {
                continue;
            }
            // The net of the reference layer: most samples; filled zones only are a plane.
            let mut count: BTreeMap<&str, usize> = BTreeMap::new();
            let mut solved = 0;
            for q in smp.iter().filter(|q| copper(lr, q.pos)) {
                let c = cell(lr, q.pos);
                *count.entry(net_name(net, c)).or_default() += 1;
                let n = net.cell_node[c];
                solved += usize::from(n != usize::MAX && net.solved[n]);
            }
            let all: usize = count.values().sum();
            let plane = count
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                .map_or("", |x| *x.0);
            let zone = |n: &str| {
                let of = |z: &crate::board::Zone| z.net.as_deref().unwrap_or("") == n;
                board.zones.iter().any(|z| !z.rule_area && of(z))
            };
            if plane != name && zone(plane) {
                planes.insert(plane);
            }
            // Slot crossing: no copper under the track between copper before and after. A gap
            // around a via or pad of the own net is its clearance.
            let lands: Vec<(Pt, f64)> = own_lands(board, name);
            let gaps: Vec<bool> = under.iter().map(|u| !u).collect();
            for (a, b) in runs(&gaps) {
                if a == 0 || b + 1 == smp.len() || !(a..=b).any(|k| carry[k]) {
                    continue;
                }
                let inside = |p: Pt, r: f64| (a..=b).any(|k| geom::dist(smp[k].pos, p) <= r);
                if lands.iter().any(|(p, r)| inside(*p, r.max(g.h))) {
                    continue;
                }
                let m = (a + b) / 2;
                let before = net_name(net, cell(lr, smp[a - 1].pos)).to_owned();
                let mut items = vec![
                    ("kind", J::str("slot crossing")),
                    ("layer", J::str(&g.layers[lt])),
                    ("net", J::str(name)),
                    ("plane_layer", J::str(&g.layers[lr])),
                    ("plane_net", J::Str(before)),
                    ("gap_mm", J::Num((b - a + 1) as f64 * g.h)),
                    ("track_current_ma", J::Num(current[m] * 1e3)),
                ];
                items.extend(at(smp[m].pos));
                slots.push(object(items));
            }
            if 2 * solved < all {
                idle.insert(format!(
                    "no port on the copper of net '{plane}' on {} under track(s) of net \
                     '{name}': its current is not calculated, return path not checked",
                    g.layers[lr]
                ));
                continue;
            }
            // Return path interruption: copper under the track, but the current does not follow.
            // Not where the current enters or leaves: free ends, pads and vias of the net.
            let inner = |q: &Sample| {
                (t.branch.0 || q.s >= reach - 1e-9)
                    && (t.branch.1 || total - q.s >= reach - 1e-9)
                    && lands
                        .iter()
                        .all(|(p, _)| geom::dist(*p, q.pos) >= reach - 1e-9)
            };
            let weak: Vec<bool> = (0..smp.len())
                .map(|k| {
                    carry[k]
                        && under[k]
                        && share[k] < RETURN_SHARE
                        && !smp[k].corner
                        && inner(&smp[k])
                })
                .collect();
            for (a, b) in runs(&weak) {
                let m = (a..=b)
                    .min_by(|x, y| share[*x].total_cmp(&share[*y]).then(x.cmp(y)))
                    .unwrap_or(a);
                let mut items = vec![
                    ("kind", J::str("return path")),
                    ("layer", J::str(&g.layers[lt])),
                    ("net", J::str(name)),
                    ("plane_layer", J::str(&g.layers[lr])),
                    ("return_share", J::Num(share[m])),
                    ("length_mm", J::Num((b - a + 1) as f64 * g.h)),
                    ("track_current_ma", J::Num(current[m] * 1e3)),
                ];
                items.extend(at(smp[m].pos));
                returns.push(object(items));
            }
        }
        // Layer change: a via barrel with signal current and no via or plated pad of a return net
        // nearby. Without a plane under any track every other net counts.
        for (vi, v) in board.vias.iter().enumerate() {
            let mut most = 0.0;
            let mut span: Option<(usize, usize)> = None;
            for (seg, i) in net.segments.iter().zip(&s.current) {
                if seg.dir != (Dir::Z { via: vi }) || i.abs() < SIGNAL_SHARE * i_ref {
                    continue;
                }
                most = f64::max(most, i.abs());
                span = Some(match span {
                    Some((a, b)) => (a.min(seg.layer), b.max(seg.layer + 1)),
                    None => (seg.layer, seg.layer + 1),
                });
            }
            let Some((from, to)) = span else {
                continue;
            };
            let own = v.net.as_deref().unwrap_or("");
            if planes.contains(own) {
                // A via of the return net itself.
                continue;
            }
            let pads = board.footprints.iter().flat_map(|f| &f.pads);
            let nearest = board
                .vias
                .iter()
                .map(|o| (o.pos, &o.net, &o.layers))
                .chain(
                    pads.filter(|p| p.kind == "thru_hole")
                        .map(|p| (p.pos, &p.net, &p.layers)),
                )
                .filter(|(_, n, _)| {
                    let n = n.as_deref().unwrap_or("");
                    n != own && (planes.is_empty() || planes.contains(n))
                })
                .filter(|(_, _, layers)| {
                    let l = crate::dc::via_span(g, layers);
                    l.contains(&from) && l.contains(&to)
                })
                .map(|(p, _, _)| geom::dist(p, v.pos))
                .fold(f64::INFINITY, f64::min);
            if nearest <= RETURN_VIA_MM {
                continue;
            }
            let mut items = vec![
                ("kind", J::str("layer change")),
                ("via", J::count(vi)),
                ("net", J::str(own)),
                ("from_layer", J::str(&g.layers[from])),
                ("to_layer", J::str(&g.layers[to])),
                ("current_ma", J::Num(most * 1e3)),
                (
                    "nearest_return_via_mm",
                    J::opt_num(nearest.is_finite().then_some(nearest)),
                ),
            ];
            items.extend(at(v.pos));
            changes.push(object(items));
        }
    }
    let spacing = crate::field::TOP_SPACING_MM.max(2.0 * g.h);
    let near = nearfield::maxima(g, h, spacing).into_iter().map(|(p, v)| {
        let mut items = vec![("kind", J::str("near field")), ("h_a_m", J::Num(v))];
        items.extend(at(p));
        object(items)
    });
    returns
        .into_iter()
        .chain(slots)
        .chain(changes)
        .chain(near)
        .collect()
}

/// JSON of the HF part (key `hf` of the results; units mA, A/mm², A/m, degrees, mm).
pub(crate) fn results(e: &Emc) -> J {
    let net = &e.hf.net;
    let g = &net.grid;
    let frequencies = e.views[1..]
        .iter()
        .map(|v| {
            J::obj([
                ("freq_hz", J::opt_num(v.freq)),
                ("max_current_density_a_mm2", J::Num(v.j_max.0)),
                (
                    "max_current_density_at",
                    J::obj([
                        ("layer", J::str(&v.j_max.1)),
                        ("x_mm", J::Num(v.j_max.2 .0)),
                        ("y_mm", J::Num(v.j_max.2 .1)),
                    ]),
                ),
                ("max_h_a_m", J::Num(v.h_max.0)),
                (
                    "max_h_at",
                    J::obj([
                        ("x_mm", J::Num(v.h_max.1 .0)),
                        ("y_mm", J::Num(v.h_max.1 .1)),
                    ]),
                ),
                ("hotspots", J::Arr(v.hotspots.clone())),
            ])
        })
        .collect();
    J::obj([
        (
            "grid",
            J::obj([
                ("peec_grid_mm", J::Num(g.h)),
                ("nx", J::count(g.nx)),
                ("ny", J::count(g.ny)),
                ("segments", J::count(net.segments.len())),
                ("unknowns", J::count(net.count)),
                ("matrix_gb", J::Num(e.hf.bytes / 1e9)),
                ("inductance_condition", J::opt_num(e.hf.cond)),
            ]),
        ),
        ("nearfield_height_mm", J::Num(e.height_mm)),
        ("frequencies", J::Arr(frequencies)),
    ])
}

/// Data of the HF part of the viewer (key `hf` of the view data).
pub(crate) fn viewer_data(e: &Emc) -> J {
    let net = &e.hf.net;
    let g = &net.grid;
    let state: Vec<i32> = (0..g.cells())
        .map(|c| {
            let n = net.cell_node[c];
            if net.cell_net[c] == NONE {
                -1
            } else if n == usize::MAX || !net.solved[n] {
                0
            } else if net.cell_group[c] {
                2
            } else {
                1
            }
        })
        .collect();
    let f32s = |v: &[f64]| J::Str(super::b64_f32(v.iter().copied()));
    let views = e
        .views
        .iter()
        .map(|v| {
            J::obj([
                ("label", J::Str(label(v.freq))),
                ("freq_hz", J::opt_num(v.freq)),
                ("jx", f32s(&v.jx)),
                ("jy", f32s(&v.jy)),
                ("ph", f32s(&v.phase)),
                ("hmap", f32s(&v.h)),
                ("j_max", J::Num(v.j_max.0)),
                ("h_max", J::Num(v.h_max.0)),
                ("hotspots", J::Arr(v.hotspots.clone())),
            ])
        })
        .collect();
    J::obj([
        (
            "origin",
            J::Arr(vec![J::Num(g.origin.0), J::Num(g.origin.1)]),
        ),
        ("h", J::Num(g.h)),
        ("nx", J::count(g.nx)),
        ("ny", J::count(g.ny)),
        ("height_mm", J::Num(e.height_mm)),
        ("state", J::Str(super::b64_i32(state.into_iter()))),
        ("views", J::Arr(views)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_name_the_unit() {
        assert_eq!(label(None), "DC");
        assert_eq!(label(Some(1e3)), "1 kHz");
        assert_eq!(label(Some(2.5e6)), "2.5 MHz");
        assert_eq!(label(Some(1e8)), "100 MHz");
        assert_eq!(label(Some(0.001)), "0.001 Hz");
        assert_eq!(label(Some(3e9)), "3 GHz");
    }

    #[test]
    fn phase_of_a_linear_vector_and_its_direction() {
        // J = (1, 1) · e^(j 30°): phase 30°, direction 45°.
        let r = (30f64).to_radians();
        let e = C::new(lohuwika_math::cos(r), lohuwika_math::sin(r));
        let (v, ph) = polarised(e, e);
        assert!((ph - 30.0).abs() < 1e-9, "{ph}");
        assert!(
            (v.0 - 1.0).abs() < 1e-9 && (v.1 - 1.0).abs() < 1e-9,
            "{v:?}"
        );
        // Against the axis at 150°: same phase 150 - 180 = -30°, direction reversed.
        let r = (150f64).to_radians();
        let e = C::new(lohuwika_math::cos(r), lohuwika_math::sin(r));
        let (v, ph) = polarised(e, C::ZERO);
        assert!((ph + 30.0).abs() < 1e-9, "{ph}");
        assert!((v.0 + 1.0).abs() < 1e-9 && v.1.abs() < 1e-12, "{v:?}");
    }

    /// Tracks out of order and against each other, other widths, an arc, a branch, a loop.
    #[test]
    fn chains_join_tracks_end_to_end() {
        let track = |start: Pt, mid: Option<Pt>, end: Pt, width: f64, net: &str| {
            let (layer, net) = ("F.Cu".to_owned(), Some(net.to_owned()));
            crate::board::Track {
                start,
                end,
                mid,
                width,
                layer,
                net,
            }
        };
        let g = Grid {
            origin: (0.0, 0.0),
            h: 1.0,
            nx: 20,
            ny: 20,
            layers: vec!["F.Cu".to_owned()],
            thickness_mm: vec![0.035],
        };
        let list = |tracks: Vec<crate::board::Track>| {
            let board = Board {
                tracks,
                ..Board::default()
            };
            chains(&board, &g)
        };
        let c = list(vec![
            track((4.0, 0.0), None, (8.0, 0.0), 2.0, "A"),
            track((4.0, 0.0), None, (1.0, 0.0), 1.0, "A"),
            track((8.0, 0.0), None, (9.0, 0.0), 3.0, "A"),
            track((9.0, 0.0), None, (9.0, 5.0), 1.0, "B"),
        ]);
        assert_eq!(c.len(), 2);
        assert_eq!(c[0].pts, [(1.0, 0.0), (4.0, 0.0), (8.0, 0.0), (9.0, 0.0)]);
        assert_eq!(c[0].width, [1.0, 2.0, 3.0]);
        assert_eq!((c[0].branch, c[1].net.as_str()), ((false, false), "B"));
        // A branch at (4, 0) ends all three.
        let c = list(vec![
            track((0.0, 0.0), None, (4.0, 0.0), 1.0, "A"),
            track((4.0, 0.0), None, (8.0, 0.0), 1.0, "A"),
            track((4.0, 5.0), None, (4.0, 0.0), 1.0, "A"),
        ]);
        let b: Vec<(bool, bool)> = c.iter().map(|c| c.branch).collect();
        assert_eq!(b, [(false, true), (true, false), (false, true)]);
        // An arc from its end: its points run backwards; one width per piece.
        let s = std::f64::consts::FRAC_1_SQRT_2 * 4.0;
        let c = list(vec![
            track((0.0, 4.0), None, (-3.0, 4.0), 1.0, "A"),
            track((4.0, 0.0), Some((s, s)), (0.0, 4.0), 2.0, "A"),
        ]);
        assert_eq!(c.len(), 1);
        let n = c[0].pts.len();
        assert_eq!((c[0].pts[0], c[0].pts[n - 2]), ((4.0, 0.0), (0.0, 4.0)));
        assert_eq!((c[0].width.len(), c[0].width[n - 2]), (n - 1, 1.0));
        assert!(c[0].width[..n - 2].iter().all(|w| *w == 2.0));
        // A closed loop has no free end.
        let p = [(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)];
        let c = list(
            (0..3)
                .map(|k| track(p[k], None, p[(k + 1) % 3], 1.0, "A"))
                .collect(),
        );
        assert_eq!((c.len(), c[0].pts.len(), c[0].branch), (1, 4, (true, true)));
    }

    #[test]
    fn samples_of_a_chain_and_its_corners() {
        let c = Chain {
            layer: 0,
            net: String::new(),
            pts: vec![(0.0, 0.0), (1.5, 0.0), (5.0, 0.0), (5.0, 3.0)],
            width: vec![1.0, 1.0, 2.0],
            branch: (false, false),
        };
        let (s, total) = samples(&c, 1.0);
        assert_eq!(total, 8.0);
        let x: Vec<Pt> = s.iter().map(|q| q.pos).collect();
        assert_eq!(x[..4], [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0), (3.0, 0.0)]);
        assert_eq!(x[6..], [(5.0, 1.0), (5.0, 2.0), (5.0, 3.0)]);
        assert_eq!((s[7].dir, s[7].width), ((0.0, 1.0), 2.0));
        // Corner at 5 mm: within half the width and one step.
        let corner: Vec<bool> = s.iter().map(|q| q.corner).collect();
        assert_eq!(
            corner,
            [false, false, false, false, true, true, true, false, false]
        );
    }

    #[test]
    fn runs_of_flags() {
        assert_eq!(
            runs(&[true, true, false, true, false, false, true]),
            [(0, 1), (3, 3), (6, 6)]
        );
        assert!(runs(&[false, false]).is_empty());
    }
}
