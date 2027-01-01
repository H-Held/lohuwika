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
/// Clearance of a plane around a via or pad of another net, mm `(assumed)`: the default of KiCad.
const CLEARANCE_MM: f64 = 0.5;
/// Between parallel tracks with current a full plane carries less than the whole return current
/// under each one. Below this share the check says nothing `(assumed)`.
const LEAST_FULL_SHARE: f64 = 0.25;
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

/// Part of `d` in the direction `t`, and to the side of it.
fn along(d: Pt, t: Pt) -> f64 {
    d.0 * t.0 + d.1 * t.1
}

fn beside(d: Pt, t: Pt) -> f64 {
    -d.0 * t.1 + d.1 * t.0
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
    /// `reach` mm (negative side, positive side) beside the centre line: the sum of the segments from one side of the line to
    /// the other. By Kirchhoff's law exact in every direction when the line cuts all of a
    /// conductor. `only`: only copper of this net.
    fn across(
        &self,
        net: &Network,
        l: usize,
        (p, t): (Pt, Pt),
        reach: (f64, f64),
        only: Option<u32>,
    ) -> C {
        let g = &net.grid;
        let r = reach.0.max(reach.1) + g.h;
        let (x0, y0) = g.cell_of((p.0 - r, p.1 - r));
        let (x1, y1) = g.cell_of((p.0 + r, p.1 + r));
        let place = |ix: usize, iy: usize| {
            let q = g.centre(ix, iy);
            let d = (q.0 - p.0, q.1 - p.1);
            (along(d, t), beside(d, t))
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
                    let middle = (side + other) / 2.0;
                    if (a < 0.0) == (b < 0.0) || middle < -reach.0 || middle > reach.1 {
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

/// End of a track: its place, the track, its node.
type End<'a> = (Pt, usize, &'a Node);

/// Free ends of tracks that lie on another track of the net and layer without a common end point.
/// Two free ends are one joint when they are within half the larger width of each other, or when each
/// lies on the other track and the tracks go on in the same direction: the second node gets the name
/// of the first. Any other one is a branch.
fn joints(
    board: &Board,
    g: &Grid,
    ends: &BTreeMap<Node, Vec<usize>>,
) -> (BTreeMap<Node, Node>, BTreeSet<Node>) {
    let mut free: BTreeMap<(usize, &str), Vec<End>> = BTreeMap::new();
    for (n, list) in ends {
        if let [k] = list[..] {
            let t = &board.tracks[k];
            let p = if (um(t.start.0), um(t.start.1)) == (n.2, n.3) {
                t.start
            } else {
                t.end
            };
            free.entry((n.0, n.1.as_str())).or_default().push((p, k, n));
        }
    }
    let (mut same, mut branch) = (BTreeMap::new(), BTreeSet::new());
    for ((l, name), list) in &free {
        let tracks: Vec<(usize, Vec<Pt>)> = board
            .tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.net.as_deref().unwrap_or("") == *name)
            .filter(|(_, t)| g.layer(&t.layer) == Some(*l))
            .map(|(k, t)| (k, pieces(t, g)))
            .collect();
        let on = |p: Pt, (k, pts): &(usize, Vec<Pt>)| {
            let half = board.tracks[*k].width / 2.0;
            pts.windows(2).any(|w| distance(p, w[0], w[1]) <= half)
        };
        // Free ends that overlap: each on the other track, out of it in opposite directions.
        let overlap = |a: &End, b: &End| {
            let of = |k: usize| tracks.iter().find(|t| t.0 == k);
            let (Some(ta), Some(tb)) = (of(a.1), of(b.1)) else {
                return false;
            };
            let (oa, ob) = (outward(&ta.1, a.0), outward(&tb.1, b.0));
            on(a.0, tb) && on(b.0, ta) && along(oa, ob) < -CORNER_COS
        };
        let mut near = Vec::new();
        for (i, a) in list.iter().enumerate() {
            for (j, b) in list.iter().enumerate().skip(i + 1) {
                let half = board.tracks[a.1].width.max(board.tracks[b.1].width) / 2.0;
                let d = geom::dist(a.0, b.0);
                if a.1 != b.1 && (d <= half || overlap(a, b)) {
                    near.push((d, i, j));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let mut joined = vec![false; list.len()];
        for (_, i, j) in near {
            if !joined[i] && !joined[j] {
                (joined[i], joined[j]) = (true, true);
                same.insert(list[j].2.clone(), list[i].2.clone());
            }
        }
        for ((p, k, n), joined) in list.iter().zip(&joined) {
            let other = |o: &(usize, Vec<Pt>)| {
                let t = &board.tracks[*k];
                // Not the next track of the chain: a wide one reaches over a short one.
                let next = [t.start, t.end].iter().any(|e| {
                    let place = (*l, (*name).to_owned(), um(e.0), um(e.1));
                    ends[&place].contains(&o.0)
                });
                o.0 != *k && !next && on(*p, o)
            };
            if !joined && tracks.iter().any(other) {
                branch.insert((*n).clone());
            }
        }
    }
    (same, branch)
}

fn pieces(t: &crate::board::Track, g: &Grid) -> Vec<Pt> {
    crate::dc::raster::track_pieces(t.start, t.mid, t.end, g.h / 2.0)
}

/// Unit direction out of a track at its end `p`.
fn outward(pts: &[Pt], p: Pt) -> Pt {
    let n = pts.len();
    let (a, b) = if p == pts[0] {
        (pts[1], pts[0])
    } else {
        (pts[n - 2], pts[n - 1])
    };
    let len = geom::dist(a, b);
    if len > 0.0 {
        ((b.0 - a.0) / len, (b.1 - a.1) / len)
    } else {
        (0.0, 0.0)
    }
}

/// Distance of `p` to the line from `a` to `b`.
fn distance(p: Pt, a: Pt, b: Pt) -> f64 {
    let (d, q) = ((b.0 - a.0, b.1 - a.1), (p.0 - a.0, p.1 - a.1));
    let len2 = along(d, d);
    let u = if len2 > 0.0 {
        (along(q, d) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    geom::dist(p, (a.0 + u * d.0, a.1 + u * d.1))
}

fn um(v: f64) -> i64 {
    (v * 1e3).round() as i64
}

/// Layer, net, ends and middle of a track.
type Twin = (String, Option<String>, Vec<(i64, i64)>);

/// The same for two tracks at the same place, also in the other direction.
fn twin(t: &crate::board::Track) -> Twin {
    let at = |p: Pt| (um(p.0), um(p.1));
    let mut ends = [at(t.start), at(t.end)];
    ends.sort_unstable();
    let pts = ends.into_iter().chain(t.mid.map(at)).collect();
    (t.layer.clone(), t.net.clone(), pts)
}

/// Chains in the order of their first track, in the direction of that track.
fn chains(board: &Board, g: &Grid) -> Vec<Chain> {
    let net = |k: usize| board.tracks[k].net.clone().unwrap_or_default();
    let node = |k: usize, l: usize, p: Pt| -> Node { (l, net(k), um(p.0), um(p.1)) };
    let mut ends: BTreeMap<Node, Vec<usize>> = BTreeMap::new();
    let mut used = vec![false; board.tracks.len()];
    // The same track twice, a common leftover, counts once: the widest one.
    let mut widest: BTreeMap<Twin, usize> = BTreeMap::new();
    for (k, t) in board.tracks.iter().enumerate() {
        let one = widest.entry(twin(t)).or_insert(k);
        if t.width > board.tracks[*one].width {
            *one = k;
        }
    }
    for (k, t) in board.tracks.iter().enumerate() {
        match g.layer(&t.layer) {
            Some(l) if (t.start != t.end || t.mid.is_some()) && widest[&twin(t)] == k => {
                ends.entry(node(k, l, t.start)).or_default().push(k);
                ends.entry(node(k, l, t.end)).or_default().push(k);
            }
            _ => used[k] = true,
        }
    }
    let (same, touching) = joints(board, g, &ends);
    for (from, to) in &same {
        let list = ends.remove(from).unwrap_or_default();
        ends.entry(to.clone()).or_default().extend(list);
    }
    let node = |k: usize, l: usize, p: Pt| -> Node {
        let n = node(k, l, p);
        same.get(&n).cloned().unwrap_or(n)
    };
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
                let place = node(k, l, at);
                let here = &ends[&place];
                let next = here.iter().copied().find(|n| !used[*n]);
                let (2, Some(n)) = (here.len(), next) else {
                    // One track: a free end. Two and none left: a closed loop.
                    return (list, here.len() > 1 || touching.contains(&place));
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
            let mut piece = pieces(t, g);
            if !forward {
                piece.reverse();
            }
            width.extend(std::iter::repeat(t.width).take(piece.len() - 1));
            if let Some(last) = pts.last_mut() {
                // Ends of an overlap: the joint is in the middle.
                let first = piece.remove(0);
                if *last != first {
                    *last = ((last.0 + first.0) / 2.0, (last.1 + first.1) / 2.0);
                }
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

/// Points every `step` mm along `c`, and the distance of each of its points from its start.
fn samples(c: &Chain, step: f64) -> (Vec<Sample>, Vec<f64>) {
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
            return (out, start);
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

/// Vias and pads of a net on a layer: centre and half of the larger size.
fn own_lands(board: &Board, g: &Grid, name: &str, layer: usize) -> Vec<(Pt, f64)> {
    let is = |n: &Option<String>| n.as_deref().unwrap_or("") == name;
    let vias = board.vias.iter().filter(|v| is(&v.net));
    let pads = board.footprints.iter().flat_map(|f| &f.pads);
    vias.filter(|v| crate::dc::via_span(g, &v.layers).contains(&layer))
        .map(|v| (v.pos, v.size / 2.0))
        .chain(
            pads.filter(|p| is(&p.net))
                .filter(|p| crate::dc::raster::resolve_layers(g, &p.layers).contains(&layer))
                .map(|p| (p.pos, p.size.0.max(p.size.1) / 2.0)),
        )
        .collect()
}

/// A chain with its samples and the current through it at each one.
struct Route {
    chain: Chain,
    start: Vec<f64>,
    smp: Vec<Sample>,
    /// Copper of the net beside each sample that touches the track, mm to both sides: one
    /// conductor.
    edge: Vec<(f64, f64)>,
    /// Of the whole conductor.
    current: Vec<C>,
}

fn routes(board: &Board, net: &Network, lateral: &Lateral) -> Vec<Route> {
    let g = &net.grid;
    let mut all: Vec<Route> = chains(board, g)
        .into_iter()
        .map(|chain| {
            let (smp, start) = samples(&chain, g.h);
            Route {
                chain,
                start,
                smp,
                edge: Vec::new(),
                current: Vec::new(),
            }
        })
        .collect();
    for k in 0..all.len() {
        let c = &all[k].chain;
        let of = net.nets.iter().position(|n| *n == c.net);
        let of = of.map(|n| n as u32);
        let edge: Vec<(f64, f64)> = all[k].smp.iter().map(|q| conductor(&all, k, q)).collect();
        let current = all[k]
            .smp
            .iter()
            .zip(&edge)
            .map(|(q, e)| lateral.across(net, c.layer, (q.pos, q.dir), (e.0 + g.h, e.1 + g.h), of))
            .collect();
        (all[k].edge, all[k].current) = (edge, current);
    }
    all
}

/// A track over the line across a sample.
struct Crossing {
    /// Distance beside the sample, width.
    x: f64,
    width: f64,
    /// Place along the chain of the track.
    s: f64,
    /// It runs in the direction of the sample.
    with: bool,
}

fn crossings(r: &Route, q: &Sample) -> Vec<Crossing> {
    let from = |p: Pt| (p.0 - q.pos.0, p.1 - q.pos.1);
    let mut out = Vec::new();
    for (j, w) in r.chain.pts.windows(2).enumerate() {
        let (a, b) = (from(w[0]), from(w[1]));
        let (u, v) = (along(a, q.dir), along(b, q.dir));
        if (u < 0.0) == (v < 0.0) {
            continue;
        }
        let part = u / (u - v);
        out.push(Crossing {
            x: beside(a, q.dir) * (1.0 - part) + beside(b, q.dir) * part,
            width: r.chain.width[j],
            s: r.start[j] + part * (r.start[j + 1] - r.start[j]),
            with: u < 0.0,
        });
    }
    out
}

/// Edges of the conductor at `q`: its track and the tracks of the net on the layer that touch it
/// there, mm to both sides.
fn conductor(all: &[Route], own: usize, q: &Sample) -> (f64, f64) {
    let c = &all[own].chain;
    let mut list: Vec<(f64, f64)> = all
        .iter()
        .filter(|r| r.chain.layer == c.layer && r.chain.net == c.net)
        .flat_map(|r| crossings(r, q))
        .map(|x| (x.x - x.width / 2.0, x.x + x.width / 2.0))
        .collect();
    let (mut low, mut high) = (-q.width / 2.0, q.width / 2.0);
    loop {
        let before = list.len();
        list.retain(|(a, b)| {
            let touches = *a <= high + 1e-9 && *b >= low - 1e-9;
            if touches {
                (low, high) = (low.min(*a), high.max(*b));
            }
            !touches
        });
        if list.len() == before {
            return (-low, high);
        }
    }
}

/// Other conductors on the layer of sample `k` of `own` over the line across it, at most `reach`
/// mm beside it: place beside the sample, current in its direction. Also another leg of the own
/// chain. Only currents of at least `least`, and not the return net `plane`: its tracks carry a
/// part of the return current. `None`: one of them turns or ends at the line.
fn neighbours(
    all: &[Route],
    (own, k): (usize, usize),
    plane: &str,
    reach: f64,
    step: f64,
    least: f64,
) -> Option<Vec<(f64, C)>> {
    let (me, q, edge) = (&all[own].chain, &all[own].smp[k], all[own].edge[k]);
    let same = |r: &Route, x: f64, half: f64| {
        r.chain.net == me.net && x + half >= -edge.0 - 1e-9 && x - half <= edge.1 + 1e-9
    };
    let mut out: Vec<(f64, C)> = Vec::new();
    for r in all {
        let returns = !plane.is_empty() && r.chain.net == plane;
        if r.chain.layer != me.layer || r.smp.is_empty() || returns {
            continue;
        }
        let last = r.smp.len() - 1;
        for (j, e) in r.smp.iter().enumerate() {
            let d = (e.pos.0 - q.pos.0, e.pos.1 - q.pos.1);
            let x = beside(d, q.dir);
            if (e.corner || j == 0 || j == last)
                && along(d, q.dir).abs() < step
                && x.abs() <= reach
                && !same(r, x, e.width / 2.0)
                && r.current[j].abs() >= least
            {
                return None;
            }
        }
        // Tracks of one conductor count once.
        let mut seen: Vec<(f64, f64)> = Vec::new();
        for c in crossings(r, q) {
            let half = c.width / 2.0;
            let i = r.current[((c.s / step).round() as usize).min(last)];
            if same(r, c.x, half) || c.x.abs() > reach || i.abs() < least {
                continue;
            }
            if seen.iter().any(|(x, w)| (x - c.x).abs() <= w + half) {
                continue;
            }
            seen.push((c.x, half));
            out.push((c.x, if c.with { i } else { C::ZERO - i }));
        }
    }
    Some(out)
}

/// Where the return current of a track with the current `i` is looked for between its
/// `neighbours`, and the share of it that a full plane at `distance` mm carries there, at most 1:
/// each side `reach` mm from the centre line, or to the middle between the two tracks. `None`: too close for the grid or for a
/// statement.
fn window(
    i: C,
    neighbours: &[(f64, C)],
    reach: (f64, f64),
    distance: f64,
    step: f64,
) -> Option<((f64, f64), f64)> {
    if neighbours.is_empty() {
        return Some((reach, 1.0));
    }
    let side = |sign: f64, reach: f64| {
        let on = neighbours.iter().map(|(x, _)| x * sign);
        on.filter(|x| *x >= 0.0).fold(reach, |r, x| r.min(x / 2.0))
    };
    let (low, high) = (side(-1.0, reach.0), side(1.0, reach.1));
    if low < step || high < step {
        return None;
    }
    // Current density in a full plane under a line current at x: I/π · d / (d² + (x' − x)²).
    let under = |x: f64| {
        let to = |edge: f64| geom::atan2(edge - x, distance);
        (to(high) - to(-low)) / std::f64::consts::PI
    };
    let others = neighbours.iter().map(|(x, o)| {
        let same = (*o * C::new(i.re, -i.im)).re / i.norm_sqr();
        same * under(*x)
    });
    let full = (under(0.0) + others.sum::<f64>()).min(1.0);
    (full >= LEAST_FULL_SHARE).then_some(((low, high), full))
}

/// Net of the copper in a cell.
fn under_net(net: &Network, c: usize) -> Option<&str> {
    (net.cell_net[c] != NONE).then(|| net_name(net, c))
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
        let all = routes(board, net, &lateral);
        for (own, r) in all.iter().enumerate() {
            let (t, smp, current) = (&r.chain, &r.smp, &r.current);
            let (lt, name) = (t.layer, t.net.as_str());
            let carry: Vec<bool> = current
                .iter()
                .map(|i| i.abs() >= SIGNAL_SHARE * i_ref)
                .collect();
            if !carry.contains(&true) {
                continue;
            }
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
            let under: Vec<bool> = smp.iter().map(|q| copper(lr, q.pos)).collect();
            // The net of the reference layer: most samples; filled zones only are a plane.
            let mut count: BTreeMap<&str, usize> = BTreeMap::new();
            for q in smp.iter().filter(|q| copper(lr, q.pos)) {
                *count.entry(net_name(net, cell(lr, q.pos))).or_default() += 1;
            }
            // Over copper of its own net a track carries a part of the same current.
            let is_own =
                |q: &Sample| !name.is_empty() && under_net(net, cell(lr, q.pos)) == Some(name);
            if !name.is_empty() {
                count.remove(name);
            }
            let plane = count
                .iter()
                .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
                .map_or("", |x| *x.0);
            let zone = |n: &str| {
                let of = |z: &crate::board::Zone| z.net.as_deref().unwrap_or("") == n;
                board.zones.iter().any(|z| !z.rule_area && of(z))
            };
            if !count.is_empty() && plane != name && zone(plane) {
                planes.insert(plane);
            }
            // Slot crossing: no copper under the track between copper before and after. A gap
            // around a via or pad of the own net is its clearance.
            let lands = own_lands(board, g, name, lr);
            let gaps: Vec<bool> = under.iter().map(|u| !u).collect();
            for (a, b) in runs(&gaps) {
                if a == 0 || b + 1 == smp.len() || !(a..=b).any(|k| carry[k]) {
                    continue;
                }
                let clear = |q: &Sample| {
                    let of = |r: f64| r + CLEARANCE_MM + g.h / 2.0;
                    lands.iter().any(|(p, r)| geom::dist(q.pos, *p) <= of(*r))
                };
                let m = (a + b) / 2;
                // A wider one: around a land in its middle, with copper all around.
                let half = (b - a + 1) as f64 * g.h / 2.0;
                let closed = || {
                    let middle = (
                        (smp[a].pos.0 + smp[b].pos.0) / 2.0,
                        (smp[a].pos.1 + smp[b].pos.1) / 2.0,
                    );
                    // To the corners of a square hole it is 1.4 times as far.
                    let steps = ((1.5 * half + g.h) / (g.h / 2.0)).ceil() as usize;
                    let wall = |k: usize| {
                        let a = std::f64::consts::PI * k as f64 / 8.0;
                        let (x, y) = (lohuwika_math::cos(a), lohuwika_math::sin(a));
                        (1..=steps).any(|n| {
                            let d = n as f64 * g.h / 2.0;
                            copper(lr, (middle.0 + x * d, middle.1 + y * d))
                        })
                    };
                    lands.iter().any(|(l, _)| geom::dist(*l, middle) <= g.h) && (0..16).all(wall)
                };
                let own_copper = is_own(&smp[a - 1]) && is_own(&smp[b + 1]);
                if own_copper || smp[a..=b].iter().all(clear) || closed() {
                    continue;
                }
                let before = net_name(net, cell(lr, smp[a - 1].pos)).to_owned();
                let mut items = vec![
                    ("kind", J::str("slot crossing")),
                    ("layer", J::str(&g.layers[lt])),
                    ("net", J::str(name)),
                    ("plane_layer", J::str(&g.layers[lr])),
                    ("plane_net", J::Str(before)),
                    ("gap_mm", J::Num((b - a + 1) as f64 * g.h)),
                    ("track_current_ma", J::Num(current[m].abs() * 1e3)),
                ];
                items.extend(at(smp[m].pos));
                slots.push(object(items));
            }
            // Return path interruption: copper under the track, but the current does not follow.
            // Not where the current enters or leaves: free ends, pads and vias of the net.
            let lands = own_lands(board, g, name, lt);
            let total = r.start[r.start.len() - 1];
            let inner = |q: &Sample| {
                (t.branch.0 || q.s >= reach - 1e-9)
                    && (t.branch.1 || total - q.s >= reach - 1e-9)
                    && lands
                        .iter()
                        .all(|(p, _)| geom::dist(*p, q.pos) >= reach - 1e-9)
            };
            let mut share = vec![0.0; smp.len()];
            let mut weak = vec![false; smp.len()];
            let mut dead = vec![false; smp.len()];
            let mut close = vec![false; smp.len()];
            for (k, q) in smp.iter().enumerate() {
                if !carry[k] || !under[k] {
                    continue;
                }
                if is_own(q) {
                    continue;
                }
                let n = net.cell_node[cell(lr, q.pos)];
                dead[k] = n == usize::MAX || !net.solved[n];
                if dead[k] || q.corner || !inner(q) {
                    continue;
                }
                let i_t = current[k];
                let least = SIGNAL_SHARE * i_ref;
                let Some(near) = neighbours(&all, (own, k), plane, 2.0 * reach, g.h, least) else {
                    continue;
                };
                // Beside a track of the same conductor the window begins at the edge of that one.
                let (edge, half) = (r.edge[k], q.width / 2.0);
                let from = (reach + edge.0 - half, reach + edge.1 - half);
                let Some((sides, full)) = window(i_t, &near, from, distance, g.h) else {
                    close[k] = true;
                    continue;
                };
                let mut i_r = C::ZERO;
                for l in (0..g.layers.len()).filter(|l| *l != lt) {
                    i_r += lateral.across(net, l, (q.pos, q.dir), sides, None);
                }
                // Share of the track current that flows back under it (opposite direction).
                let back = i_r * C::new(i_t.re, -i_t.im);
                share[k] = -back.re / i_t.norm_sqr();
                weak[k] = share[k] < RETURN_SHARE * full;
            }
            // One warning per net. A short piece without a port is a track that crosses below.
            let long = |(a, b): &(usize, usize)| {
                let n = net_name(net, cell(lr, smp[*a].pos));
                zone(n) || (b - a + 1) as f64 * g.h > reach
            };
            for (a, b) in runs(&dead).into_iter().filter(long) {
                for q in &smp[a..=b] {
                    idle.insert(format!(
                        "no port on the copper of net '{}' on {} under track(s) of net \
                         '{name}': its current is not calculated, return path not checked",
                        net_name(net, cell(lr, q.pos)),
                        g.layers[lr]
                    ));
                }
            }
            if close.contains(&true) {
                idle.insert(format!(
                    "tracks with current beside track(s) of net '{name}' on {} are too close: \
                     return path not checked there",
                    g.layers[lt]
                ));
            }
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
                    ("track_current_ma", J::Num(current[m].abs() * 1e3)),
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
            if nearest <= RETURN_VIA_MM + 1e-9 {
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

    /// Opposite currents 1.5 mm to both sides, plane 0.4 mm away: by the image of a line current
    /// the plane carries 2/π·atan(0.75/0.4) − 2·(atan(2.25/0.4) − atan(0.75/0.4))/π = 0.488.
    #[test]
    fn window_between_neighbours() {
        let (i, back) = (C::new(0.0, 2.0), C::new(0.0, -2.0));
        let reach = (2.0, 2.0);
        assert_eq!(window(i, &[], reach, 0.4, 0.5), Some((reach, 1.0)));
        let both = [(-1.5, back), (1.5, back)];
        let (sides, full) = window(i, &both, reach, 0.4, 0.5).expect("window");
        assert_eq!(sides, (0.75, 0.75));
        assert!((full - 0.488).abs() < 1e-3, "{full}");
        // One side only; the same direction adds, at most the whole current.
        let (sides, full) = window(i, &[(1.5, i)], reach, 0.4, 0.5).expect("window");
        assert_eq!(sides, (2.0, 0.75));
        assert!(full > 0.488 && full <= 1.0, "{full}");
        // Closer than two grid steps; so far away that little is left for the plane.
        assert_eq!(window(i, &[(0.9, back)], reach, 0.4, 0.5), None);
        assert_eq!(window(i, &both, reach, 1.6, 0.5), None);
    }

    /// An end on the middle of another track is a branch there, no joint; beside it a free end.
    #[test]
    fn ends_on_another_track() {
        let track = |start: Pt, end: Pt| crate::board::Track {
            start,
            end,
            mid: None,
            width: 1.0,
            layer: "F.Cu".to_owned(),
            net: Some("A".to_owned()),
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
        let through = track((0.0, 0.0), (10.0, 0.0));
        let c = list(vec![through.clone(), track((5.0, 0.4), (5.0, 8.0))]);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].branch, c[1].branch), ((false, false), (true, false)));
        let c = list(vec![through.clone(), track((5.0, 0.6), (5.0, 8.0))]);
        assert_eq!(c[1].branch, (false, false));
        // Overlap: one chain, the joint in the middle of the two ends.
        let c = list(vec![through, track((9.6, 0.0), (15.0, 0.0))]);
        assert_eq!((c.len(), c[0].pts.len()), (1, 3));
        assert!(geom::dist(c[0].pts[1], (9.8, 0.0)) < 1e-12);
        assert_eq!(c[0].branch, (false, false));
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
        let (s, start) = samples(&c, 1.0);
        assert_eq!(start, [0.0, 1.5, 5.0, 8.0]);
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
