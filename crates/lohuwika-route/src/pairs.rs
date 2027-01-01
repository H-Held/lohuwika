// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Differential pairs (LoHuWiKa#108): both nets of a pair get one coupled section before the
//! other nets are routed. The section is a path of its centre line on the grid, as wide as both
//! tracks with their gap; the two tracks lie exactly beside it. Short straight tracks lead to
//! the pads. Whatever is left (more pads, pads on another layer) goes to the router, which takes
//! the section as existing copper.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::hash::{BuildHasherDefault, Hasher};

use lohuwika_layout::geom::{dist, Pt};

use crate::config::PairConfig;
use crate::grid::{self, Grid, Probe};
use crate::model::{Kind, Problem};
use crate::post::centre;
use crate::router::VIA_COST_MM;
use crate::shape::Shape;
use crate::smooth::TrackOut;

/// Farthest start of the coupled section from the middle between the two pads, mm.
const REACH_MM: f64 = 3.0;
/// Cost of a corner in mm of track.
const CORNER_COST_MM: f64 = 0.5;
/// Cost of 1 mm between the pads and the section, in mm of section.
const LEAD_COST: f32 = 1.5;

/// States of one search; more need too much memory (about 50 bytes each).
const MAX_STATES: usize = 6_000_000;

/// The unit steps of the grid, each 45 degrees after the one before.
const DIRS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Two nets of a pair, problem net indices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    pub p: usize,
    pub n: usize,
}

/// Name of the partner net: `_P` with `_N`, `+` with `-`. The flag tells the positive one.
pub fn partner(name: &str) -> Option<(String, bool)> {
    for (suffix, other, positive) in [
        ("_P", "_N", true),
        ("_N", "_P", false),
        ("+", "-", true),
        ("-", "+", false),
    ] {
        if let Some(base) = name.strip_suffix(suffix) {
            // A bare `+` or `/-` is no name.
            return (!base.is_empty() && !base.ends_with('/'))
                .then(|| (format!("{base}{other}"), positive));
        }
    }
    None
}

/// Pairs of the board: those of the config, then those by name. Second: nets whose name asks for
/// a partner that does not exist. A lone `_N` is no such net: most of them are active low.
pub fn find(p: &Problem, cfg: &PairConfig) -> (Vec<Pair>, Vec<usize>) {
    let mut pairs = Vec::new();
    let mut used = vec![false; p.nets.len()];
    for (a, b) in &cfg.nets {
        if let (Some(a), Some(b)) = (p.net_index(a), p.net_index(b)) {
            if a != b && !used[a] && !used[b] {
                used[a] = true;
                used[b] = true;
                pairs.push(Pair { p: a, n: b });
            }
        }
    }
    let mut alone = Vec::new();
    if !cfg.by_name {
        return (pairs, alone);
    }
    for (k, net) in p.nets.iter().enumerate() {
        if used[k] {
            continue;
        }
        let Some((other, positive)) = partner(&net.name) else {
            continue;
        };
        match p.net_index(&other) {
            Some(o) if positive && !used[o] => pairs.push(Pair { p: k, n: o }),
            Some(_) => {}
            None if positive => alone.push(k),
            None => {}
        }
    }
    (pairs, alone)
}

/// The coupled section of one pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Coupled {
    pub tracks: Vec<TrackOut>,
    /// Length of the two parallel tracks, first the one of the positive net.
    pub coupled: [f64; 2],
}

/// Middle between a pad of each net, and the pads.
#[derive(Clone, Copy, Debug)]
struct End {
    mid: Pt,
    p: Pt,
    n: Pt,
    layers: u64,
    items: [usize; 2],
}

/// The two ends of a pair that lie farthest apart. `None`: a net with less than two pads or with
/// tracks already.
fn ends(p: &Problem, pair: Pair) -> Option<[End; 2]> {
    let pads = |net: usize| -> Option<Vec<usize>> {
        let items = &p.nets[net].items;
        let pads: Vec<usize> = (items.iter().copied())
            .filter(|&i| p.items[i].kind == Kind::Pad)
            .collect();
        (pads.len() == items.len() && pads.len() >= 2).then_some(pads)
    };
    let (ps, ns) = (pads(pair.p)?, pads(pair.n)?);
    let at = |i: usize| centre(&p.items[i].core);
    let all: Vec<End> = ps
        .iter()
        .filter_map(|&a| {
            let b = ns.iter().copied().min_by(|&x, &y| {
                let (dx, dy) = (dist(at(a), at(x)), dist(at(a), at(y)));
                dx.total_cmp(&dy).then(x.cmp(&y))
            })?;
            let (pp, pn) = (at(a), at(b));
            Some(End {
                mid: ((pp.0 + pn.0) / 2.0, (pp.1 + pn.1) / 2.0),
                p: pp,
                n: pn,
                layers: p.items[a].layers & p.items[b].layers,
                items: [a, b],
            })
        })
        .collect();
    let mut best: Option<(f64, [End; 2])> = None;
    for (k, a) in all.iter().enumerate() {
        for b in &all[k + 1..] {
            let d = dist(a.mid, b.mid);
            if a.items[1] != b.items[1] && best.as_ref().map_or(true, |x| d > x.0) {
                best = Some((d, [*a, *b]));
            }
        }
    }
    best.map(|(_, e)| e)
}

/// On which side of the direction `dir` the positive pad lies: 1 left, -1 right (with y down:
/// the other way round, which does not matter), 0 when the pads lie one behind the other.
fn side(e: &End, dir: usize) -> i32 {
    let (dx, dy) = unit(dir);
    let v = (e.p.0 - e.n.0, e.p.1 - e.n.1);
    let c = (-dy * v.0 + dx * v.1) / (v.0 * v.0 + v.1 * v.1).sqrt().max(1e-9);
    if c > 0.3 {
        1
    } else if c < -0.3 {
        -1
    } else {
        0
    }
}

fn unit(dir: usize) -> Pt {
    let (x, y) = (f64::from(DIRS[dir].0), f64::from(DIRS[dir].1));
    let l = (x * x + y * y).sqrt();
    (x / l, y / l)
}

#[derive(Copy, Clone, PartialEq)]
struct Node {
    f: f32,
    d: f32,
    s: u64,
}

impl Eq for Node {}

impl Ord for Node {
    fn cmp(&self, o: &Self) -> Ordering {
        o.f.total_cmp(&self.f).then_with(|| o.s.cmp(&self.s))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

/// Hash of a state. The one of the standard library is made against hostile keys and takes most of
/// the time of a search (LoHuWiKa#383).
#[derive(Default)]
struct Mix(u64);

type Mixed = BuildHasherDefault<Mix>;

impl Hasher for Mix {
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }

    fn write_u64(&mut self, v: u64) {
        // 2^64 divided by the golden ratio.
        let x = (self.0 ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = x ^ (x >> 32);
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

/// Free cells of the centre line on one layer.
struct Area<'a> {
    grid: &'a Grid,
    free: &'a [bool],
    /// Steps between two corners, so that the inner track keeps a straight piece.
    run: u64,
}

impl Area<'_> {
    /// Cheapest centre line with corners of 45 degrees and the positive net on `side`.
    fn search(&self, ends: &[End; 2], side_wanted: i32) -> Option<(f32, Vec<Pt>)> {
        let g = self.grid.g;
        let (nx, ny) = (self.grid.nx as i32, self.grid.ny as i32);
        let radix = self.run + 1;
        let code = |c: usize, dir: usize, run: u64| (c as u64 * 8 + dir as u64) * radix + run;
        let goal = u64::MAX;
        let corner = (CORNER_COST_MM / g) as f32;
        let far = |c: usize, e: &End| (dist(self.grid.centre(c), e.mid) / g) as f32;
        let reach = (REACH_MM / g) as f32;
        // Steps go in 8 directions, so this is never more than what is left (LoHuWiKa#383).
        let left_over = |c: usize| {
            let at = self.grid.centre(c);
            let (x, y) = ((at.0 - ends[1].mid.0).abs(), (at.1 - ends[1].mid.1).abs());
            ((x.max(y) + (std::f64::consts::SQRT_2 - 1.0) * x.min(y)) / g) as f32
        };
        let mut seen: HashMap<u64, (f32, u64), Mixed> = HashMap::default();
        let mut heap = BinaryHeap::new();
        let near = Shape::disc(ends[0].mid, REACH_MM);
        self.grid.cover(&near, 0.0, |c| {
            if !self.free[c] {
                return;
            }
            let at = self.grid.centre(c);
            let away = (at.0 - ends[0].mid.0, at.1 - ends[0].mid.1);
            for dir in 0..8 {
                let u = unit(dir);
                if side(&ends[0], dir) == side_wanted && away.0 * u.0 + away.1 * u.1 >= -1e-9 {
                    let (s, d) = (code(c, dir, 0), LEAD_COST * far(c, &ends[0]));
                    seen.insert(s, (d, s));
                    heap.push(Node {
                        f: d + left_over(c),
                        d,
                        s,
                    });
                }
            }
        });
        while let Some(Node { d, s, .. }) = heap.pop() {
            if d > seen.get(&s)?.0 {
                continue;
            }
            if seen.len() > MAX_STATES {
                return None;
            }
            if s == goal {
                let mut points = Vec::new();
                let mut at = seen.get(&goal)?.1;
                loop {
                    points.push(self.grid.centre((at / radix / 8) as usize));
                    let before = seen.get(&at)?.1;
                    if before == at {
                        break;
                    }
                    at = before;
                }
                points.reverse();
                return Some((d, points));
            }
            let run = s % radix;
            let (c, dir) = ((s / radix / 8) as usize, (s / radix % 8) as usize);
            let mut relax = |t: u64, nd: f32, h: f32| {
                let old = seen.get(&t).map_or(f32::INFINITY, |x| x.0);
                if nd < old {
                    seen.insert(t, (nd, s));
                    heap.push(Node {
                        f: nd + h,
                        d: nd,
                        s: t,
                    });
                }
            };
            let left = far(c, &ends[1]);
            if run == self.run && left <= reach && side(&ends[1], dir) == side_wanted {
                let (at, u) = (self.grid.centre(c), unit(dir));
                let to = (ends[1].mid.0 - at.0, ends[1].mid.1 - at.1);
                if to.0 * u.0 + to.1 * u.1 >= -1e-9 {
                    relax(goal, d + LEAD_COST * left, 0.0);
                }
            }
            let turns = [(dir, 0.0), ((dir + 1) % 8, corner), ((dir + 7) % 8, corner)];
            for (to, extra) in turns {
                if to != dir && run < self.run {
                    continue;
                }
                let (i, j) = (c as i32 % nx + DIRS[to].0, c as i32 / nx + DIRS[to].1);
                if i < 0 || j < 0 || i >= nx || j >= ny {
                    continue;
                }
                let t = (j * nx + i) as usize;
                if !self.free[t] {
                    continue;
                }
                let length = if to % 2 == 0 {
                    1.0
                } else {
                    std::f32::consts::SQRT_2
                };
                let steps = if to == dir {
                    (run + 1).min(self.run)
                } else {
                    1
                };
                relax(code(t, to, steps), d + length + extra, left_over(t));
            }
        }
        None
    }
}

/// Corners of a line of grid points.
fn corners(points: &[Pt]) -> Vec<Pt> {
    let mut v: Vec<Pt> = Vec::new();
    for (k, &at) in points.iter().enumerate() {
        let straight = k > 0 && k + 1 < points.len() && {
            let (a, b) = (points[k - 1], points[k + 1]);
            ((at.0 - a.0) - (b.0 - at.0)).abs() < 1e-9 && ((at.1 - a.1) - (b.1 - at.1)).abs() < 1e-9
        };
        if !straight {
            v.push(at);
        }
    }
    v
}

/// `line` without its first `cut` mm; `None` when nothing is left.
fn trimmed(line: &[Pt], mut cut: f64) -> Option<Vec<Pt>> {
    for k in 1..line.len() {
        let (a, b) = (line[k - 1], line[k]);
        let l = dist(a, b);
        if cut < l - 1e-9 {
            let f = cut / l;
            let mut v = vec![(a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)];
            v.extend_from_slice(&line[k..]);
            return Some(v);
        }
        cut -= l;
    }
    None
}

fn reversed(line: &[Pt]) -> Vec<Pt> {
    line.iter().rev().copied().collect()
}

/// The line `off` mm to the left of `line`, with mitred corners.
fn beside(line: &[Pt], off: f64) -> Vec<Pt> {
    let normal = |k: usize| {
        let (a, b) = (line[k], line[k + 1]);
        let l = dist(a, b).max(1e-12);
        (-(b.1 - a.1) / l, (b.0 - a.0) / l)
    };
    let last = line.len() - 1;
    (0..line.len())
        .map(|k| {
            let (n1, n2) = (normal(k.max(1) - 1), normal(k.min(last - 1)));
            let f = off / (1.0 + n1.0 * n2.0 + n1.1 * n2.1);
            (line[k].0 + (n1.0 + n2.0) * f, line[k].1 + (n1.1 + n2.1) * f)
        })
        .collect()
}

fn length(line: &[Pt]) -> f64 {
    line.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// How the tracks go on after the section.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Finish {
    /// Straight to the pads.
    Pads,
    /// 45 degrees apart by this much per track, so that the router can go on from there.
    Apart(f64),
}

/// Ends of both tracks beyond `line[0]`: the first one of the positive net.
fn finish(e: &End, lines: [&[Pt]; 2], how: Finish) -> [Vec<Pt>; 2] {
    let (p, n) = (lines[0], lines[1]);
    match how {
        Finish::Pads => [vec![e.p, p[0]], vec![e.n, n[0]]],
        Finish::Apart(by) if by > 0.0 => {
            let back = {
                let l = dist(p[0], p[1]).max(1e-12);
                ((p[0].0 - p[1].0) / l, (p[0].1 - p[1].1) / l)
            };
            let l = dist(p[0], n[0]).max(1e-12);
            let out = ((p[0].0 - n[0].0) / l, (p[0].1 - n[0].1) / l);
            let to = |at: Pt, s: f64| {
                (
                    at.0 + (back.0 + s * out.0) * by,
                    at.1 + (back.1 + s * out.1) * by,
                )
            };
            [vec![to(p[0], 1.0), p[0]], vec![to(n[0], -1.0), n[0]]]
        }
        Finish::Apart(_) => [vec![], vec![]],
    }
}

/// Whether both nets have a class with a track that is more than twice as wide as the one of a
/// pair: supply nets such as `BAT+` and `BAT-`.
pub fn too_thin(p: &Problem, x: Pair) -> bool {
    [x.p, x.n].iter().any(|&k| {
        let rule = &p.nets[k].rule;
        rule.track_width > 2.0 * rule.pair_width + 1e-9
    })
}

/// Route the coupled section of `pair`. `None`: there is no place for one, or the pads do not
/// allow it; the router then routes both nets alone.
pub fn route(p: &Problem, g: f64, pair: Pair) -> Option<Coupled> {
    let ends = ends(p, pair)?;
    let (rp, rn) = (&p.nets[pair.p].rule, &p.nets[pair.n].rule);
    let width = rp.pair_width.max(rn.pair_width);
    let gap = p.gap(pair);
    let off = (width + gap) / 2.0;
    let clearance = rp.clearance.max(rn.clearance);
    let grid = Grid::new(p.bbox, g);
    let cells = grid.cells();
    // All copper but the four pads of the ends blocks the section, also pads of the two nets.
    let mut around = p.clone();
    let own = |i: usize| ends.iter().any(|e| e.items.contains(&i));
    around.items = (p.items.iter().enumerate())
        .filter(|(i, _)| !own(*i))
        .map(|(_, it)| it.clone())
        .collect();
    let layers: Vec<usize> = (0..p.layers.len()).filter(|&l| p.layers[l].route).collect();
    let probe = Probe {
        half: width / 2.0 + off,
        clearance,
        via: false,
        drill: 0.0,
    };
    let maps = grid::build_static(&around, &grid, &layers, &[probe], &[]);
    // The inner track loses `2 off tan(22.5 deg)` between two corners to the same side.
    let run = (2.0 * off * 0.4143 / g).ceil() as u64 + 1;
    let mut found: Vec<(f32, usize, i32, Vec<Pt>)> = Vec::new();
    for (lr, &layer) in layers.iter().enumerate() {
        let free: Vec<bool> = (maps.track[0][lr * cells..(lr + 1) * cells].iter())
            .map(|&o| o == grid::FREE)
            .collect();
        let area = Area {
            grid: &grid,
            free: &free,
            run,
        };
        let away = ends.iter().filter(|e| e.layers & (1 << layer) == 0).count();
        let vias = (away as f64 * 2.0 * VIA_COST_MM / g) as f32;
        for s in [1, -1] {
            if let Some((cost, line)) = area.search(&ends, s) {
                found.push((cost + vias, layer, s, corners(&line)));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    (found.into_iter()).find_map(|(_, layer, s, line)| {
        let place = Place {
            p,
            pair,
            ends: &ends,
            layer,
            width,
            off: off * f64::from(s),
            clearance,
            g,
        };
        place.tracks(line)
    })
}

/// A centre line that becomes two tracks.
struct Place<'a> {
    p: &'a Problem,
    pair: Pair,
    ends: &'a [End; 2],
    layer: usize,
    width: f64,
    /// Offset of the positive track to the left.
    off: f64,
    clearance: f64,
    g: f64,
}

impl Place<'_> {
    fn pieces(&self, net: usize, line: &[Pt], out: &mut Vec<TrackOut>) {
        for w in line.windows(2) {
            if dist(w[0], w[1]) > 1e-6 {
                out.push(TrackOut {
                    a: w[0],
                    b: w[1],
                    width: self.width,
                    layer: self.layer,
                    net,
                });
            }
        }
    }

    fn clean(&self, tracks: &[TrackOut]) -> bool {
        crate::check::violations(self.p, tracks, &[]).is_empty()
    }

    /// Shortest cut at the start of `line` that leaves room for the way to the pads of `e`.
    fn cut(&self, line: &[Pt], e: &End, off: f64) -> Option<(f64, Finish)> {
        let rule = &self.p.nets[self.pair.p].rule;
        let on_layer = e.layers & (1 << self.layer) != 0;
        let item = if on_layer {
            rule.track_width
        } else {
            rule.via_diameter
        };
        let need = item + self.clearance;
        let need = need + grid::margin(self.g, need) + 2.0 * self.g;
        let apart = Finish::Apart((need - 2.0 * off.abs()) / 2.0);
        let steps = (REACH_MM / self.g) as usize;
        let kinds = [Finish::Pads, apart];
        for how in &kinds[usize::from(!on_layer)..] {
            for k in 0..=steps {
                let cut = k as f64 * self.g;
                let Some(rest) = trimmed(line, cut) else {
                    break;
                };
                // Only the first straight piece: the other end is checked on its own.
                let (lp, ln) = (beside(&rest, off), beside(&rest, -off));
                let mut tracks = Vec::new();
                let [fp, fn_] = finish(e, [&lp, &ln], *how);
                self.pieces(self.pair.p, &fp, &mut tracks);
                self.pieces(self.pair.n, &fn_, &mut tracks);
                self.pieces(self.pair.p, &lp[..2], &mut tracks);
                self.pieces(self.pair.n, &ln[..2], &mut tracks);
                if self.clean(&tracks) {
                    return Some((cut, *how));
                }
            }
        }
        None
    }

    fn tracks(&self, line: Vec<Pt>) -> Option<Coupled> {
        if line.len() < 2 {
            return None;
        }
        let (first, start) = self.cut(&line, &self.ends[0], self.off)?;
        let line = reversed(&trimmed(&line, first)?);
        // Backwards the sides change.
        let (second, stop) = self.cut(&line, &self.ends[1], -self.off)?;
        let line = reversed(&trimmed(&line, second)?);
        let (lp, ln) = (beside(&line, self.off), beside(&line, -self.off));
        let (rp, rn) = (reversed(&lp), reversed(&ln));
        let [sp, sn] = finish(&self.ends[0], [&lp, &ln], start);
        let [ep, en] = finish(&self.ends[1], [&rp, &rn], stop);
        let mut tracks = Vec::new();
        for (net, parts) in [
            (self.pair.p, [&sp, &lp, &reversed(&ep)]),
            (self.pair.n, [&sn, &ln, &reversed(&en)]),
        ] {
            for part in parts {
                self.pieces(net, part, &mut tracks);
            }
        }
        self.clean(&tracks).then(|| Coupled {
            tracks,
            coupled: [length(&lp), length(&ln)],
        })
    }
}

/// Tracks become copper of the board: obstacles for other nets, a start for their own.
pub fn add_tracks(p: &mut Problem, tracks: &[TrackOut]) {
    for t in tracks {
        p.nets[t.net].items.push(p.items.len());
        p.items.push(t.item());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partners_by_name() {
        let name = |n: &str| partner(n);
        assert_eq!(name("USB_P"), Some(("USB_N".to_owned(), true)));
        assert_eq!(name("/usb/D-"), Some(("/usb/D+".to_owned(), false)));
        for none in ["USB_DP", "+", "/-", "_P", "+5V", "GND", "Net-(D1-K)"] {
            assert_eq!(name(none), None, "{none}");
        }
    }

    #[test]
    fn parallel_lines_keep_their_distance_at_a_corner() {
        let line = [(0.0, 0.0), (5.0, 0.0), (8.0, 3.0)];
        let (a, b) = (beside(&line, 0.2), beside(&line, -0.2));
        for (x, y) in [(&a, &b), (&b, &a)] {
            for w in x.windows(2) {
                let mid = ((w[0].0 + w[1].0) / 2.0, (w[0].1 + w[1].1) / 2.0);
                let d = (y.windows(2))
                    .map(|v| crate::shape::seg_dist(mid, v[0], v[1]))
                    .fold(f64::INFINITY, f64::min);
                assert!((d - 0.4).abs() < 1e-9, "{d}");
            }
        }
    }

    #[test]
    fn cutting_a_line() {
        let line = [(0.0, 0.0), (1.0, 0.0), (1.0, 2.0)];
        assert_eq!(trimmed(&line, 0.0).as_deref(), Some(&line[..]));
        assert_eq!(trimmed(&line, 1.5), Some(vec![(1.0, 0.5), (1.0, 2.0)]));
        assert_eq!(trimmed(&line, 3.0), None);
    }
}
