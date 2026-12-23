// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `kelvin` (LoHuWiKa#085): does the sense connection of a current shunt start at the
//! middle of the inner pad edges, symmetric, and run as a close pair? Rule and fixes:
//! `docs/layout/kelvin.md`.
//!
//! [`run_dc`] (LoHuWiKa#086) adds what a wrong tap costs: the sense error of shunts in percent and of
//! voltage taps in mV, from the potentials of the tool `dc`.

use std::collections::BTreeSet;

use crate::board::{Board, Footprint, Pad};
use crate::config::{DcConfig, DcElement, KelvinShunt, SenseTap};
use crate::copper::{in_polygon, inside, Graph, SAME};
use crate::dc::{self, raster, Solution};
use crate::geom::{self, Pt};
use crate::info::natural_cmp;
use crate::json::{fmt4, J};
use crate::{Direction, LayoutError, ToolOutput};

/// Deepest good tap below the inner edge, mm.
pub const MAX_DEPTH_MM: f64 = 0.5;
/// Distance of the points for the mean gap of the pair, mm.
const GAP_STEP: f64 = 0.1;
/// Largest change of direction in one straight track, as a tangent: KiCad rounds places to 1 nm.
const STRAIGHT: f64 = 1e-3;
/// Largest value that [`suggest`] takes for a shunt, ohm.
const MAX_SHUNT_OHM: f64 = 0.1;
/// Below this ideal voltage a shunt has no current, V.
const MIN_IDEAL_V: f64 = 1e-6;

type Place<'a> = (&'a Footprint, &'a Pad);

fn address((f, p): Place<'_>) -> String {
    format!("{}.{}", f.reference, p.number)
}

/// Corners of `a` that lie in the convex polygon `b`, plus the crossings: the common area.
fn overlap(a: &[Pt], b: &[Pt]) -> Vec<Pt> {
    // Twice the signed area gives the turning direction of `b`.
    let turn = |p: Pt, q: Pt, r: Pt| (q.0 - p.0) * (r.1 - p.1) - (q.1 - p.1) * (r.0 - p.0);
    let sign = turn(b[0], b[1], b[2]).signum();
    let mut out = a.to_vec();
    for k in 0..b.len() {
        let (p, q) = (b[k], b[(k + 1) % b.len()]);
        let from = std::mem::take(&mut out);
        for (i, &s) in from.iter().enumerate() {
            let e = from[(i + 1) % from.len()];
            let (ds, de) = (sign * turn(p, q, s), sign * turn(p, q, e));
            if ds >= 0.0 {
                out.push(s);
            }
            if ds * de < 0.0 {
                let t = ds / (ds - de);
                out.push((s.0 + t * (e.0 - s.0), s.1 + t * (e.1 - s.1)));
            }
        }
    }
    out
}

/// Centre of a polygon; `None` for one without an area.
fn centre(p: &[Pt]) -> Option<Pt> {
    let (mut area, mut x, mut y) = (0.0, 0.0, 0.0);
    let origin = *p.first()?;
    for (i, a) in p.iter().enumerate() {
        let b = p[(i + 1) % p.len()];
        let (a, b) = (
            (a.0 - origin.0, a.1 - origin.1),
            (b.0 - origin.0, b.1 - origin.1),
        );
        let c = a.0 * b.1 - b.0 * a.1;
        area += c;
        x += (a.0 + b.0) * c;
        y += (a.1 + b.1) * c;
    }
    (area.abs() > 1e-9).then(|| (origin.0 + x / (3.0 * area), origin.1 + y / (3.0 * area)))
}

/// A net tie on a shunt pad.
struct Tie<'a> {
    /// Its pad on the sense net.
    sense: Place<'a>,
    /// Centre of the area it shares with the shunt pad.
    tap: Pt,
}

/// Pad pairs of net ties between `net` and another net: current side, sense side.
fn tie_pads<'a>(board: &'a Board, net: Option<&'a str>) -> Vec<(Place<'a>, Place<'a>)> {
    let mut out = Vec::new();
    for f in &board.footprints {
        for group in &f.net_ties {
            let of_group = f.pads.iter().filter(|p| group.contains(&p.number));
            let (current, sense): (Vec<_>, Vec<_>) =
                of_group.partition(|p| net.is_some() && p.net.as_deref() == net);
            for c in current {
                let other = sense.iter().filter(|s| s.net.is_some());
                out.extend(other.map(|s| ((f, c), (f, *s))));
            }
        }
    }
    out
}

/// Net ties that overlap `pad`.
fn ties<'a>(board: &'a Board, shunt: &Footprint, pad: &'a Pad) -> Vec<Tie<'a>> {
    let corners = pad.corners();
    let shared = |p: &Pad| {
        let layer = board
            .copper_layers()
            .any(|l| pad.on_layer(&l.name) && p.on_layer(&l.name));
        layer.then(|| centre(&overlap(&p.corners(), &corners)))?
    };
    tie_pads(board, pad.net.as_deref())
        .into_iter()
        .filter(|((f, _), _)| f.reference != shunt.reference)
        .filter_map(|(current, sense)| {
            let tap = shared(current.1).or_else(|| shared(sense.1))?;
            Some(Tie { sense, tap })
        })
        .collect()
}

/// `pads` in the order of the two shunt pads: the order that fits their nets better.
fn in_order<'a>(
    board: &'a Board,
    shunt: &Footprint,
    pads: [&'a Pad; 2],
    wanted: &[String; 2],
) -> [Place<'a>; 2] {
    let [a, b] = [&wanted[0], &wanted[1]].map(|w| board.pad(w).expect("name checked"));
    let fits = |pad: &'a Pad, w: Place<'_>| {
        let net = w.1.net.as_deref();
        let on_pad = ties(board, shunt, pad);
        if on_pad.iter().any(|t| t.sense.1.net.as_deref() == net) {
            return 2;
        }
        let tied = tie_pads(board, pad.net.as_deref());
        let near = tied.iter().any(|t| t.1 .1.net.as_deref() == net);
        i32::from(net.is_some() && (net == pad.net.as_deref() || near))
    };
    if fits(pads[0], a) + fits(pads[1], b) >= fits(pads[0], b) + fits(pads[1], a) {
        [a, b]
    } else {
        [b, a]
    }
}

/// Where the sense signal leaves a shunt pad.
struct Tap<'a> {
    at: Pt,
    /// Pad where the sense net starts, and the way from the tap to it.
    start: Place<'a>,
    way: Vec<Pt>,
}

enum Search<'a> {
    Found(Tap<'a>),
    /// The sense pad is on the current net and shares its copper.
    Shared(Place<'a>),
    Nothing,
}

/// Tap on `pad` (R3, R7). `known`: pads that belong to the measurement, not to the load.
fn find_tap<'a>(
    board: &'a Board,
    shunt: &Footprint,
    pad: &'a Pad,
    sense: Option<Place<'a>>,
    known: &[String],
) -> Search<'a> {
    let net = pad.net.as_deref();
    let wanted = |p: Place<'_>| sense.map_or(true, |s| s.1.net == p.1.net);
    if let Some(t) = ties(board, shunt, pad)
        .into_iter()
        .find(|t| wanted(t.sense))
    {
        return Search::Found(Tap {
            at: t.tap,
            start: t.sense,
            way: vec![t.tap, t.sense.1.pos],
        });
    }
    let (Some(sense), Some(net)) = (sense, net) else {
        return Search::Nothing;
    };
    // No net tie on the pad: a track of the current net leads to the sense pad, or to a net
    // tie further away.
    let (from, start) = if sense.1.net.as_deref() == Some(net) {
        (sense, sense)
    } else {
        let mut far = tie_pads(board, Some(net));
        far.retain(|t| wanted(t.1));
        // The net tie of the config first.
        far.sort_by_key(|t| t.1 .0.reference != sense.0.reference);
        match far.first() {
            Some(t) => *t,
            None => return Search::Nothing,
        }
    };
    let g = Graph::of_whole_tracks(board, net);
    let node = |(f, p): Place<'_>| g.pad_node(&f.reference, &p.number);
    let way = match (node(from), node((shunt, pad))) {
        (Some(a), Some(b)) => g.path(a, b),
        _ => None,
    };
    match way {
        Some(way) if own(board, net, &g, &way, pad, known, from) => {
            // The last nodes are the centre of the shunt pad, one per layer of a hole.
            let centre = |k: &usize| {
                let on = g.nodes[*k].pad.map(|p| g.pads[p]);
                on.is_some_and(|(f, p)| f.reference == shunt.reference && p.number == pad.number)
            };
            let own = way.iter().position(centre).unwrap_or(way.len() - 1);
            let mut way = to_track_end(&g, pad, &way[..own.max(1)]);
            way.reverse();
            if start.1 != from.1 {
                way.push(start.1.pos);
            }
            Search::Found(Tap {
                at: way[0],
                start,
                way,
            })
        }
        None if start.1 != from.1 => Search::Nothing,
        _ => Search::Shared(from),
    }
}

/// Place on the straight line `a` `b` next to the centre of `pad`, of its part on the pad.
fn next_to_centre(pad: &Pad, a: Pt, b: Pt) -> Option<Pt> {
    let local = |p: Pt| geom::rotate((p.0 - pad.pos.0, p.1 - pad.pos.1), -pad.rotation);
    let (p, q) = (local(a), local(b));
    // Part of the line within both pairs of edges.
    let (mut from, mut to) = (0.0_f64, 1.0_f64);
    for (p, q, half) in [(p.0, q.0, pad.size.0 / 2.0), (p.1, q.1, pad.size.1 / 2.0)] {
        if p == q {
            if p.abs() > half {
                return None;
            }
        } else {
            let (x, y) = ((-half - p) / (q - p), (half - p) / (q - p));
            from = from.max(x.min(y));
            to = to.min(x.max(y));
        }
    }
    let at = |t: f64| (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
    (from <= to).then(|| geom::foot(pad.pos, at(from), at(to)))
}

/// Places of `way` up to the end of its track on `pad`: the shortest way to the centre of the pad
/// leaves the track at its first corner there, or where the track of the load touches it
/// (LoHuWiKa#258). In how many pieces the tracks are cut does not count (LoHuWiKa#269).
///
/// The track ends where it branches. If it leaves the pad again, it became the track of the load
/// where its width changed on the pad. With one width its place next to the centre counts.
fn to_track_end(g: &Graph<'_>, pad: &Pad, way: &[usize]) -> Vec<Pt> {
    let pos = |k: usize| g.nodes[k].pos;
    let places = |way: &[usize]| -> Vec<Pt> { way.iter().map(|k| pos(*k)).collect() };
    let same = |a: usize, b: usize| {
        g.nodes[a].layer == g.nodes[b].layer && geom::dist(pos(a), pos(b)) < SAME
    };
    let piece = |k: usize| g.nodes[k].piece;
    let width = |piece: Option<usize>| piece.map_or(0.0, |p| g.widths[p]);
    let one_width = |a: Option<usize>, b: Option<usize>| (width(a) - width(b)).abs() < 1e-9;
    let on_pad = |k: usize| {
        let n = g.nodes[k];
        n.piece.is_some() && pad.on_layer(g.layers[n.layer]) && inside(pad, n.pos)
    };
    let Some(first) = way.iter().position(|k| on_pad(*k)) else {
        return places(way);
    };
    // From the last place before the pad: the next one can be on another track.
    let start = first - usize::from(first > 0 && piece(way[first - 1]).is_some());
    let mut out = way[..=start].to_vec();
    let mut entered = (start == first).then_some(first);
    let mut at = way[start];
    // The piece the way is on.
    let mut on = piece(at);
    // Width of the track on the pad, and how many places it has: then another width starts.
    let mut sense = None;
    let mut changed = None;
    loop {
        // Pieces that meet here have a node each.
        let mut here = vec![at];
        let mut k = 0;
        while k < here.len() {
            for &(n, _) in &g.edges[here[k]] {
                if piece(n).is_some() && same(n, at) && !here.contains(&n) {
                    here.push(n);
                }
            }
            k += 1;
        }
        // The next places along the pieces that meet here, without the way back.
        let next: BTreeSet<usize> = here
            .iter()
            .flat_map(|&h| g.edges[h].iter().map(move |e| (h, e.0)))
            .filter(|(h, n)| piece(*n).is_some() && piece(*n) == piece(*h) && !here.contains(n))
            .map(|(_, n)| n)
            .filter(|n| !out.iter().any(|p| same(*p, *n)))
            .collect();
        // The same track in another piece: same width and direction.
        let before = out.iter().rev().find(|p| !same(**p, at)).copied();
        let goes_on = |n: usize| {
            before.is_some_and(|b| {
                let (p, q, r) = (pos(b), pos(at), pos(n));
                let (u, v) = ((q.0 - p.0, q.1 - p.1), (r.0 - q.0, r.1 - q.1));
                let (along, across) = (u.0 * v.0 + u.1 * v.1, u.0 * v.1 - u.1 * v.0);
                one_width(piece(n), on) && across.abs() < STRAIGHT * along
            })
        };
        let own = next.iter().find(|n| piece(**n) == on);
        let straight = own.or_else(|| next.iter().find(|n| goes_on(**n)));
        let n = match (straight, next.len()) {
            (Some(n), _) => *n,
            (None, 1) => next.into_iter().next().expect("one"),
            (None, 0) => break,
            _ => {
                // Behind another width only the track of the load branches.
                out.truncate(changed.unwrap_or(out.len()));
                break;
            }
        };
        if entered.is_some() || on_pad(n) {
            let sense = *sense.get_or_insert(piece(n));
            if changed.is_none() && !one_width(sense, piece(n)) {
                changed = Some(out.len());
            }
        }
        match entered {
            None if on_pad(n) => entered = Some(out.len()),
            Some(entered) if !on_pad(n) => {
                if let Some(changed) = changed {
                    return places(&out[..changed]);
                }
                // All lines on the pad: from the one that comes in to the one that goes out.
                let from = start.max(entered.saturating_sub(1));
                out.push(n);
                let line = places(&out[from..]);
                let near = line
                    .windows(2)
                    .enumerate()
                    .filter_map(|(k, w)| Some((k, next_to_centre(pad, w[0], w[1])?)));
                let depth = |p: Pt| geom::dist(p, pad.pos);
                let nearest = near.min_by(|a, b| depth(a.1).total_cmp(&depth(b.1)));
                let (k, tap) = nearest.unwrap_or((entered - from, pos(out[entered])));
                let mut way = places(&out[..=from + k]);
                if geom::dist(way[from + k], tap) >= SAME {
                    way.push(tap);
                }
                return way;
            }
            _ => {}
        }
        out.push(n);
        (at, on) = (n, piece(n));
    }
    places(if entered.is_some() { &out } else { way })
}

/// Whether the way of `nodes` to the shunt `pad` carries only the sense signal: outside of the
/// pad no branch leads to a pad of the load and no zone covers it.
fn own(
    board: &Board,
    net: &str,
    g: &Graph<'_>,
    way: &[usize],
    pad: &Pad,
    known: &[String],
    from: Place<'_>,
) -> bool {
    let on_shunt = |k: usize| {
        let n = g.nodes[k];
        pad.on_layer(g.layers[n.layer]) && inside(pad, n.pos)
    };
    let load = |k: usize| {
        g.nodes[k].pad.is_some_and(|p| {
            let a = address(g.pads[p]);
            a != address(from) && !known.contains(&a)
        })
    };
    let in_zone = |k: usize| {
        let (at, layer) = (g.nodes[k].pos, g.layers[g.nodes[k].layer]);
        let zones = board.zones.iter().filter(|z| !z.rule_area);
        zones.filter(|z| z.net.as_deref() == Some(net)).any(|z| {
            if z.fills.is_empty() {
                z.layers.iter().any(|l| l == layer)
                    && z.outline.len() > 2
                    && in_polygon(at, &z.outline)
            } else {
                let mut fills = z.fills.iter().filter(|f| f.0 == layer);
                fills.any(|f| in_polygon(at, &f.1))
            }
        })
    };
    let on_way: BTreeSet<usize> = way.iter().copied().collect();
    let closed = |k: usize| on_way.contains(&k) || on_shunt(k);
    way[..way.len() - 1]
        .iter()
        .filter(|k| !on_shunt(**k))
        .all(|&k| !in_zone(k) && !g.reach(k, &closed).into_iter().any(load))
}

/// Position of a tap: signed distance from the middle of the inner edge as a part of its
/// length, and depth below the edge in mm. `towards`: centre of the other pad, `side`: positive
/// direction along the edge.
fn position(pad: &Pad, tap: Pt, towards: Pt, side: Pt) -> (f64, f64) {
    let c = pad.corners();
    let to = (towards.0 - pad.pos.0, towards.1 - pad.pos.1);
    let mid = |k: usize| {
        (
            (c[k].0 + c[(k + 1) % 4].0) / 2.0,
            (c[k].1 + c[(k + 1) % 4].1) / 2.0,
        )
    };
    // The edge whose outward direction points best to the other pad.
    let out = |k: usize| {
        let (m, p) = (mid(k), pad.pos);
        let d = geom::dist(m, p).max(f64::MIN_POSITIVE);
        ((m.0 - p.0) / d, (m.1 - p.1) / d)
    };
    let dot = |a: Pt, b: Pt| a.0 * b.0 + a.1 * b.1;
    let k = (0..4)
        .max_by(|a, b| dot(out(*a), to).total_cmp(&dot(out(*b), to)))
        .expect("four edges");
    let (m, n) = (mid(k), out(k));
    let mut along = (-n.1, n.0);
    if dot(along, side) < 0.0 {
        along = (n.1, -n.0);
    }
    let length = geom::dist(c[k], c[(k + 1) % 4]);
    let d = (tap.0 - m.0, tap.1 - m.1);
    (dot(d, along) / length, -dot(d, n))
}

fn length(way: &[Pt]) -> f64 {
    way.windows(2).map(|w| geom::dist(w[0], w[1])).sum()
}

/// Mean distance of points every [`GAP_STEP`] on `a` to the line `b`.
fn mean_gap(a: &[Pt], b: &[Pt]) -> f64 {
    let gap = |p: Pt| {
        let pieces = b
            .windows(2)
            .map(|w| geom::dist(p, geom::foot(p, w[0], w[1])));
        pieces.fold(f64::INFINITY, f64::min)
    };
    let (mut sum, mut n) = (gap(a[0]), 1.0);
    // Distance of the next point from the start of the piece.
    let mut next = GAP_STEP;
    for w in a.windows(2) {
        let l = geom::dist(w[0], w[1]);
        while next <= l {
            let t = next / l;
            sum += gap((
                w[0].0 + t * (w[1].0 - w[0].0),
                w[0].1 + t * (w[1].1 - w[0].1),
            ));
            n += 1.0;
            next += GAP_STEP;
        }
        next -= l;
    }
    sum / n
}

/// Metrics of the sense pair (R6).
struct Pair {
    len: [f64; 2],
    gap: f64,
    area: f64,
}

/// Way of a tap to its pad of the measuring part.
fn to_meas(
    board: &Board,
    tap: &Tap<'_>,
    meas: [Place<'_>; 2],
    first: usize,
) -> Result<Vec<Pt>, String> {
    let net = tap.start.1.net.as_deref();
    let end = [meas[first], meas[1 - first]]
        .into_iter()
        .find(|m| m.1.net.as_deref() == net)
        .unwrap_or(meas[first]);
    let mut way = tap.way.clone();
    if end.1 != tap.start.1 {
        let g = Graph::of_whole_tracks(board, net.unwrap_or_default());
        let node = |(f, p): Place<'_>| g.pad_node(&f.reference, &p.number);
        let found = match (node(tap.start), node(end)) {
            (Some(a), Some(b)) => g.path(a, b),
            _ => None,
        };
        let found = found.ok_or_else(|| address(end))?;
        way.extend(found[1..].iter().map(|k| g.nodes[*k].pos));
    }
    Ok(way)
}

/// Pads of a 4-terminal shunt that carry the sense signal: on the net of `sense` or `meas`,
/// else the two smaller ones.
fn four_terminal<'a>(board: &Board, pads: &[&'a Pad], k: &KelvinShunt) -> Option<[&'a Pad; 2]> {
    for wanted in [&k.sense, &k.meas].into_iter().flatten() {
        let nets = wanted
            .iter()
            .map(|a| board.pad(a).and_then(|p| p.1.net.as_deref()));
        let nets: Vec<&str> = nets.flatten().collect();
        let on: Vec<&Pad> = pads
            .iter()
            .copied()
            .filter(|p| p.net.as_deref().is_some_and(|n| nets.contains(&n)))
            .collect();
        if let [a, b] = on[..] {
            return Some([a, b]);
        }
    }
    let area = |p: &Pad| p.size.0 * p.size.1;
    let mut by_area = pads.to_vec();
    by_area.sort_by(|a, b| area(a).total_cmp(&area(b)));
    let [a, b, c, _] = by_area[..] else {
        return None;
    };
    (area(b) < 0.99 * area(c)).then(|| {
        let mut two = [a, b];
        two.sort_by(|x, y| natural_cmp(&x.number, &y.number));
        two
    })
}

/// Place where a sense signal takes its voltage: a point on the copper of a pad.
struct Spot {
    /// `REF.PAD`
    pad: String,
    at: Pt,
}

impl Spot {
    fn of(p: Place<'_>, at: Pt) -> Self {
        Spot {
            pad: address(p),
            at,
        }
    }
}

/// Answer for one shunt.
struct Checked {
    row: J,
    findings: Vec<J>,
    /// Largest offset, for the order of the list.
    worst: f64,
    name: String,
    /// Tap of each pad; for a sense pad on the current net that pad itself.
    spots: [Option<Spot>; 2],
    /// `REF.PAD` of the shunt pads that `spots` belong to; empty without spots.
    pads: Vec<String>,
    /// The taps are sense pads of a 4-terminal shunt.
    four: bool,
}

fn check(
    board: &Board,
    k: &KelvinShunt,
    warnings: &mut Vec<String>,
) -> Result<Checked, LayoutError> {
    let shunt = board.footprint(&k.shunt).expect("name checked");
    let r = &shunt.reference;
    let mut pads: Vec<&Pad> = shunt.pads.iter().filter(|p| p.is_copper()).collect();
    pads.sort_by(|a, b| natural_cmp(&a.number, &b.number));
    if ![2, 4].contains(&pads.len()) {
        let n = pads.len();
        let what = format!("kelvin '{}': shunt {r} has {n} pads; need 2 or 4", k.name);
        return Err(LayoutError::input("E0740", what));
    }
    let mut findings = Vec::new();
    let mut find = |kind: &str, message: String| {
        findings.push(J::obj([
            ("kind", J::str(kind)),
            ("item", J::str(r)),
            ("message", J::Str(message)),
        ]));
    };
    let known: Vec<String> = k.sense.iter().chain(&k.meas).flatten().cloned().collect();
    let four = pads.len() == 4;
    let two = if four {
        four_terminal(board, &pads, k)
    } else {
        Some([pads[0], pads[1]])
    };
    let mut taps: [Option<Tap<'_>>; 2] = [None, None];
    let mut spots = [None, None];
    let mut offsets = [None, None];
    let mut rows = Vec::new();
    if let Some(two) = two {
        let sense = k.sense.as_ref().or(k.meas.as_ref());
        let sense = sense.map(|s| in_order(board, shunt, two, s));
        // Along the edges, the same for both pads: a mirrored pair has equal offsets.
        let axis = (two[1].pos.0 - two[0].pos.0, two[1].pos.1 - two[0].pos.1);
        let side = (axis.1, -axis.0);
        for i in 0..2 {
            let pad = two[i];
            let found = if four {
                Search::Found(Tap {
                    at: pad.pos,
                    start: (shunt, pad),
                    way: vec![pad.pos],
                })
            } else {
                find_tap(board, shunt, pad, sense.map(|s| s[i]), &known)
            };
            let mut depth = None;
            match found {
                Search::Found(tap) => {
                    if !four {
                        let (o, d) = position(pad, tap.at, two[1 - i].pos, side);
                        if o.abs() > k.center_tol || d > MAX_DEPTH_MM {
                            find(
                                "kelvin_tap_position",
                                format!(
                                    "shunt {r} pad {}: tap {} % off the inner edge middle, {} mm \
                                     inside (limit {} %, {} mm)",
                                    pad.number,
                                    fmt4(o.abs() * 100.0),
                                    fmt4(d),
                                    fmt4(k.center_tol * 100.0),
                                    fmt4(MAX_DEPTH_MM)
                                ),
                            );
                        }
                        (offsets[i], depth) = (Some(o), Some(d));
                    }
                    spots[i] = Some(Spot::of((shunt, pad), tap.at));
                    taps[i] = Some(tap);
                }
                Search::Shared(p) => {
                    // No current flows to a sense pad: it has the voltage of its tap.
                    spots[i] = Some(Spot::of(p, p.1.pos));
                    find(
                        "kelvin_shared_net",
                        format!(
                            "shunt {r}: sense pad {} is on current net {}; tap position unknown, \
                             use a net tie or a 4-terminal shunt",
                            address(p),
                            p.1.net.as_deref().unwrap_or_default()
                        ),
                    );
                }
                Search::Nothing => find(
                    "kelvin_no_tap",
                    format!("shunt {r} pad {}: no sense tap found", pad.number),
                ),
            }
            let at = taps[i].as_ref().map(|t| t.at);
            rows.push(J::obj([
                ("pad", J::str(&pad.number)),
                ("x_mm", J::opt_num(at.map(|p| p.0))),
                ("y_mm", J::opt_num(at.map(|p| p.1))),
                (
                    "offset_pct",
                    J::opt_num(offsets[i].map(|o: f64| o.abs() * 100.0)),
                ),
                ("depth_mm", J::opt_num(depth)),
            ]));
        }
    } else {
        let numbers: Vec<&str> = pads.iter().map(|p| p.number.as_str()).collect();
        let numbers = numbers.join(", ");
        find(
            "kelvin_no_tap",
            format!("shunt {r} pad {numbers}: no sense tap found"),
        );
    }
    if let [Some(a), Some(b)] = offsets {
        if (a - b).abs() > k.center_tol {
            let [a, b] = [a, b].map(|o| fmt4(o * 100.0));
            find(
                "kelvin_asymmetric",
                format!("shunt {r}: taps not symmetric ({a} % / {b} %)"),
            );
        }
    }
    let mut pair = None;
    if let (Some(m), Some(two)) = (&k.meas, two) {
        if let [Some(a), Some(b)] = &taps {
            let m = in_order(board, shunt, two, m);
            match (to_meas(board, a, m, 0), to_meas(board, b, m, 1)) {
                (Ok(a), Ok(b)) => {
                    let len = [length(&a), length(&b)];
                    let gap = if len[0] <= len[1] {
                        mean_gap(&a, &b)
                    } else {
                        mean_gap(&b, &a)
                    };
                    let round: Vec<Pt> = a.iter().chain(b.iter().rev()).copied().collect();
                    let area = geom::polygon_area(&round);
                    pair = Some(Pair { len, gap, area });
                }
                (a, b) => warnings.extend([a, b].into_iter().filter_map(Result::err).map(|p| {
                    format!("shunt {r}: no track to meas pad {p}; sense pair not checked")
                })),
            }
        }
    } else if k.meas.is_none() {
        warnings.push(format!("shunt {r}: no meas pads; sense pair not checked"));
    }
    if let Some(p) = &pair {
        let diff = (p.len[0] - p.len[1]).abs();
        for (kind, quantity, value, limit, unit) in [
            ("kelvin_pair_gap", "gap", p.gap, k.max_gap_mm, "mm"),
            (
                "kelvin_pair_length",
                "length difference",
                diff,
                k.max_length_diff_mm,
                "mm",
            ),
            (
                "kelvin_pair_area",
                "area",
                p.area,
                k.max_pair_area_mm2,
                "mm2",
            ),
        ] {
            if value > limit {
                let (value, limit) = (fmt4(value), fmt4(limit));
                find(
                    kind,
                    format!(
                        "shunt {r}: sense pair {quantity} {value} {unit} exceeds {limit} {unit}"
                    ),
                );
            }
        }
    }
    let pair = pair.map_or(J::Null, |p| {
        J::obj([
            ("len1_mm", J::Num(p.len[0])),
            ("len2_mm", J::Num(p.len[1])),
            ("diff_mm", J::Num((p.len[0] - p.len[1]).abs())),
            ("gap_mm", J::Num(p.gap)),
            ("area_mm2", J::Num(p.area)),
        ])
    });
    Ok(Checked {
        row: J::obj([
            ("name", J::str(&k.name)),
            ("shunt", J::str(r)),
            ("taps", J::Arr(rows)),
            ("pair", pair),
            ("ok", J::Bool(findings.is_empty())),
        ]),
        findings,
        worst: offsets
            .iter()
            .flatten()
            .fold(0.0, |a: f64, o| a.max(o.abs())),
        name: k.name.clone(),
        spots,
        pads: two.map_or_else(Vec::new, |t| t.map(|p| address((shunt, p))).into()),
        four,
    })
}

/// Voltage at `spot`, V: the cell below it, or its pad when the grid gives that cell to another
/// net. `None` on copper without a way to a sink.
fn voltage(board: &Board, s: &Solution, spot: &Spot) -> Option<f64> {
    let (_, pad) = board.pad(&spot.pad)?;
    let net = pad.net.as_deref().unwrap_or("");
    let (ix, iy) = s.grid.cell_of(spot.at);
    let mut cells = raster::resolve_layers(&s.grid, &pad.layers)
        .into_iter()
        .map(|l| s.grid.index(l, ix, iy));
    let cell = cells.find(|&c| {
        s.nets.get(s.cell_net[c] as usize).is_some_and(|n| n == net) && s.voltage[c].is_finite()
    });
    let of_pad = || s.pads.iter().find(|p| p.0 == spot.pad).map(|p| p.1);
    cell.map(|c| s.voltage[c]).or_else(of_pad)
}

/// The `[[dc_element]]` between two pads of the shunt, with its index (E0743).
fn element_of<'a>(
    board: &Board,
    dc: &'a DcConfig,
    k: &KelvinShunt,
) -> Result<(usize, &'a DcElement), LayoutError> {
    let on_shunt = |a: &String| board.pad(a).is_some_and(|p| p.0.reference == k.shunt);
    let mut all = dc.elements.iter().enumerate();
    all.find(|(_, e)| e.pads.iter().all(on_shunt))
        .ok_or_else(|| {
            let what = format!("kelvin '{}': no dc_element for shunt {}", k.name, k.shunt);
            LayoutError::input("E0743", what)
        })
}

/// Measured and ideal voltage, V, and the error in the unit of its limit.
struct Measured {
    sense: Option<f64>,
    ideal: Option<f64>,
    error: Option<f64>,
}

/// Sense voltage of a shunt (R1). Both voltages count from the first to the second pad of its
/// `[[dc_element]]`. `None` without a tap on each side.
fn shunt_error(
    board: &Board,
    s: &Solution,
    k: &KelvinShunt,
    c: &Checked,
    (index, element): (usize, &DcElement),
    warnings: &mut Vec<String>,
) -> Option<Measured> {
    let [Some(a), Some(b)] = &c.spots else {
        return None;
    };
    let drop = s.elements[index].current_a * element.resistance;
    let ideal = drop.is_finite().then_some(drop);
    // The taps in the order of the pads of the element: a tap belongs to its shunt pad, wherever the
    // sense pad is (LoHuWiKa#284). The sense pads of a 4-terminal shunt are next to them.
    let pad = |name: &String| board.pad(name).expect("name checked").1;
    let way = |i: usize, k: usize| geom::dist(pad(&c.pads[i]).pos, pad(&element.pads[k]).pos);
    let [a, b] = if way(0, 0) + way(1, 1) <= way(0, 1) + way(1, 0) {
        [a, b]
    } else {
        [b, a]
    };
    let sense = match (voltage(board, s, a), voltage(board, s, b)) {
        (Some(a), Some(b)) => Some(a - b),
        // The sense pads are connected to the resistor inside the part.
        (None, None) if c.four => ideal,
        _ => None,
    };
    let current = ideal.filter(|v| v.abs() >= MIN_IDEAL_V);
    let why = match (current, sense) {
        (None, _) => "no current",
        (_, None) => "a sense pad has no copper to a dc_sink",
        _ => "",
    };
    if !why.is_empty() {
        warnings.push(format!("shunt {}: {why}; error not defined", k.shunt));
    }
    let error = current.zip(sense).map(|(i, v)| (v - i) / i * 100.0);
    Some(Measured {
        sense,
        ideal,
        error,
    })
}

/// Error of a voltage tap (R4).
fn tap_error(board: &Board, s: &Solution, t: &SenseTap, warnings: &mut Vec<String>) -> Measured {
    let mut at = |a: &String| {
        let p = board.pad(a).expect("name checked");
        let v = voltage(board, s, &Spot::of(p, p.1.pos));
        if v.is_none() {
            warnings.push(format!(
                "sense '{}': pad {a} has no copper to a dc_sink; error not defined",
                t.name
            ));
        }
        v
    };
    let (tap, reference) = (at(&t.tap), at(&t.reference));
    let gnd = t.gnd.as_ref().map(|[a, b]| (at(a), at(b)));
    let (gnd_tap, gnd_ref) = gnd.unwrap_or((Some(0.0), Some(0.0)));
    let minus = |a: Option<f64>, b: Option<f64>| a.zip(b).map(|(a, b)| a - b);
    let (sense, ideal) = (minus(tap, gnd_tap), minus(reference, gnd_ref));
    Measured {
        sense,
        ideal,
        error: minus(sense, ideal).map(|v| v * 1e3),
    }
}

/// `--dc` (LoHuWiKa#086): the check of [`run`] and the sense errors from the current distribution
/// of `dc`; the largest error compared with its limit first.
pub fn run_dc(
    board: &Board,
    shunts: &[&KelvinShunt],
    taps: &[&SenseTap],
    dc: &DcConfig,
) -> Result<ToolOutput, LayoutError> {
    if dc.sources.is_empty() || dc.sinks.is_empty() {
        let what = "kelvin --dc needs [[dc_source]] and [[dc_sink]] items in the config";
        return Err(LayoutError::input("E0742", what.to_owned()));
    }
    let mut warnings = Vec::new();
    if shunts.is_empty() && taps.is_empty() {
        warnings.push("no kelvin entries in config; try --suggest".to_owned());
    }
    let mut checked = Vec::new();
    for k in shunts {
        let c = check(board, k, &mut warnings)?;
        checked.push((*k, c, element_of(board, dc, k)?));
    }
    let s = dc::solve(board, dc, None)?;
    warnings.extend(s.warnings.iter().cloned());

    // Order, name, row (none without a tap) and findings of every entry.
    let mut all: Vec<(f64, &str, Option<J>, Vec<J>)> = Vec::new();
    let mut add = |name, mut fields: Vec<(&str, J)>, m: Measured, limit: f64, finding: J, more| {
        let mut findings: Vec<J> = more;
        let over = m.error.is_some_and(|e| e.abs() > limit);
        if over {
            findings.push(finding);
        }
        let ok = match m.error {
            None if findings.is_empty() => J::Null,
            _ => J::Bool(findings.is_empty()),
        };
        let mv = |v: Option<f64>| J::opt_num(v.map(|v| v * 1e3));
        fields.extend([
            ("name", J::str(name)),
            ("v_sense_mv", mv(m.sense)),
            ("v_ideal_mv", mv(m.ideal)),
            ("ok", ok),
        ]);
        let row = fields.into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
        let worst = m.error.map_or(-1.0, |e| e.abs() / limit);
        all.push((worst, name, Some(J::Obj(row)), findings));
    };
    let mut skipped = Vec::new();
    for (k, c, element) in checked {
        let Some(m) = shunt_error(board, &s, k, &c, element, &mut warnings) else {
            skipped.push((f64::INFINITY, k.name.as_str(), None, c.findings));
            continue;
        };
        let mv = |v: Option<f64>| fmt4(v.unwrap_or(f64::NAN) * 1e3);
        let message = format!(
            "shunt {}: sense error {} % ({} mV measured, {} mV ideal)",
            k.shunt,
            fmt4(m.error.unwrap_or(f64::NAN)),
            mv(m.sense),
            mv(m.ideal)
        );
        let finding = J::obj([
            ("kind", J::str("kelvin_error")),
            ("item", J::str(&k.shunt)),
            ("message", J::Str(message)),
        ]);
        let part = |key: &'static str| (key, c.row.get(key).cloned().unwrap_or(J::Null));
        let fields = vec![
            ("kind", J::str("shunt")),
            ("error_pct", J::opt_num(m.error)),
            part("shunt"),
            part("taps"),
            part("pair"),
        ];
        add(&k.name, fields, m, k.max_error_pct, finding, c.findings);
    }
    for t in taps {
        let m = tap_error(board, &s, t, &mut warnings);
        let message = format!(
            "sense '{}': {} mV between tap and reference (limit {} mV)",
            t.name,
            fmt4(m.error.unwrap_or(f64::NAN)),
            fmt4(t.max_error_mv)
        );
        let finding = J::obj([
            ("kind", J::str("sense_error")),
            ("item", J::str(&t.name)),
            ("message", J::Str(message)),
        ]);
        let fields = vec![("kind", J::str("sense")), ("error_mv", J::opt_num(m.error))];
        add(&t.name, fields, m, t.max_error_mv, finding, Vec::new());
    }
    all.extend(skipped);
    all.sort_by(|a, b| b.0.total_cmp(&a.0).then(natural_cmp(a.1, b.1)));
    let mut rows = Vec::new();
    let mut findings = Vec::new();
    for (_, _, row, found) in all {
        rows.extend(row);
        findings.extend(found);
    }
    Ok(ToolOutput {
        results: J::Arr(rows),
        findings,
        warnings,
    })
}

/// Values of `kelvin` with a direction for `--compare` (R9).
pub fn direction(key: &str) -> Direction {
    match key {
        "offset_pct" | "depth_mm" | "gap_mm" | "diff_mm" | "area_mm2" => Direction::Lower,
        "error_pct" | "error_mv" => Direction::NearZero,
        _ => Direction::None,
    }
}

/// Check `shunts`; the one with the most findings first.
pub fn run(board: &Board, shunts: &[&KelvinShunt]) -> Result<ToolOutput, LayoutError> {
    let mut warnings = Vec::new();
    if shunts.is_empty() {
        warnings.push("no kelvin entries in config; try --suggest".to_owned());
    }
    let mut all = Vec::new();
    for k in shunts {
        all.push(check(board, k, &mut warnings)?);
    }
    all.sort_by(|a, b| {
        let findings = b.findings.len().cmp(&a.findings.len());
        findings
            .then(b.worst.total_cmp(&a.worst))
            .then(natural_cmp(&a.name, &b.name))
    });
    let (rows, findings): (Vec<J>, Vec<Vec<J>>) =
        all.into_iter().map(|c| (c.row, c.findings)).unzip();
    Ok(ToolOutput {
        results: J::Arr(rows),
        findings: findings.concat(),
        warnings,
    })
}

/// Resistance in ohm of a value text: `5m`, `0R005`, `0.005`, `5mR`, `5 mΩ`, `5 mOhm 1%`.
fn resistance(value: &str) -> Option<f64> {
    let v = value.trim();
    let end = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(v.len());
    let (number, rest) = v.split_at(end);
    // `0R005`, `4m7`: the letter is the decimal point.
    let mut letters = rest.chars();
    if let Some(unit @ ('R' | 'r' | 'm')) = letters.next() {
        let digits: String = letters.take_while(char::is_ascii_digit).collect();
        if !digits.is_empty() && !number.contains('.') {
            let x: f64 = format!("0{number}.{digits}").parse().ok()?;
            return Some(if unit == 'm' { x * 1e-3 } else { x });
        }
    }
    let x: f64 = number.parse().ok()?;
    let unit = rest.split_whitespace().next().unwrap_or("");
    let unit = unit.split(['/', ',', ';']).next().unwrap_or("");
    let ohm = |u: &str| ["", "R", "r", "Ω", "\u{2126}", "Ohm", "ohm", "OHM", "Ohms"].contains(&u);
    match unit.strip_prefix('m') {
        Some(u) if ohm(u) => Some(x * 1e-3),
        None if ohm(unit) || unit.ends_with('%') => Some(x),
        _ => None,
    }
}

/// `--suggest` (R8): `[[kelvin]]` blocks for the parts that look like current shunts, as text
/// for the config and as JSON.
pub fn suggest(board: &Board) -> (String, J) {
    let mut found: Vec<&Footprint> = board
        .footprints
        .iter()
        .filter(|f| {
            let n = f.pads.iter().filter(|p| p.is_copper()).count();
            let id = f.lib_id.to_lowercase();
            let kelvin = n == 4 && (id.contains("kelvin") || id.contains("4-terminal"));
            // Bare numbers are also values of other parts: 0.1 uF, 0.1 uH.
            let other = f.reference.starts_with(['C', 'L', 'D', 'F']);
            let low = resistance(&f.value).is_some_and(|r| r > 0.0 && r <= MAX_SHUNT_OHM);
            kelvin || (n == 2 || n == 4) && !other && low
        })
        .collect();
    found.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    let mut text = String::new();
    let mut rows = Vec::new();
    for f in found {
        let mut nets: Vec<&str> = f.pads.iter().filter_map(|p| p.net.as_deref()).collect();
        nets.sort_unstable();
        nets.dedup();
        let mut pads: Vec<&Pad> = f.pads.iter().filter(|p| p.is_copper()).collect();
        pads.sort_by(|a, b| natural_cmp(&a.number, &b.number));
        let on_pads: Vec<Vec<Tie<'_>>> = pads.iter().map(|p| ties(board, f, p)).collect();
        // Two net ties on one pad do not measure the shunt (LoHuWiKa#258).
        let one_each = on_pads.iter().all(|t| t.len() < 2);
        let on_pads = on_pads.iter().flatten();
        let sense: Vec<String> = on_pads.map(|t| address(t.sense)).collect();
        let quoted = |s: &str| format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""));
        let list: Vec<String> = sense.iter().map(|s| quoted(s)).collect();
        let list = list.join(", ");
        let r = quoted(&f.reference);
        let one_line = |s: &str| s.replace(char::is_control, " ");
        let mut block = format!(
            "# value {}, nets {}\n[[kelvin]]\nname = {r}\nshunt = {r}\n",
            one_line(&f.value),
            one_line(&nets.join(", "))
        );
        match sense.len() {
            0 => {}
            2 if one_each => block += &format!("sense = [{list}]\n"),
            2 => {
                let list = one_line(&list);
                block +=
                    &format!("# sense needs a net tie on each shunt pad, one pad has {list}\n");
            }
            _ => block += &format!("# sense needs 2 of the net tie pads {}\n", one_line(&list)),
        }
        if !text.is_empty() {
            text.push('\n');
        }
        text += &block;
        rows.push(J::obj([
            ("name", J::str(&f.reference)),
            ("shunt", J::str(&f.reference)),
            ("value", J::str(&f.value)),
            ("nets", J::Arr(nets.into_iter().map(J::str).collect())),
            ("sense", J::Arr(sense.iter().map(|s| J::str(s)).collect())),
            ("toml", J::Str(block)),
        ]));
    }
    if rows.is_empty() {
        text = "# no current shunt found\n".to_owned();
    }
    (text, J::Arr(rows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_of_resistors() {
        for (text, want) in [
            ("5m", 0.005),
            ("0R005", 0.005),
            ("R005", 0.005),
            ("4m7", 0.0047),
            ("0.005", 0.005),
            ("5mR", 0.005),
            ("5 mΩ", 0.005),
            ("5mOhm 1%", 0.005),
            ("0.1R/2W", 0.1),
            ("0.1 1%", 0.1),
            ("10", 10.0),
        ] {
            let got = resistance(text).expect(text);
            assert!((got - want).abs() < 1e-12, "{text}: {got}");
        }
        for text in [
            "", "5M", "10k", "100n", "0.1u", "NetTie_2", "INA219", "5mH", "R",
        ] {
            assert_eq!(resistance(text), None, "{text}");
        }
    }

    #[test]
    fn common_area_of_two_boxes() {
        let a = [(0.0, 0.0), (4.0, 0.0), (4.0, 2.0), (0.0, 2.0)];
        let b = [(3.0, 1.0), (6.0, 1.0), (6.0, 5.0), (3.0, 5.0)];
        assert_eq!(centre(&overlap(&a, &b)), Some((3.5, 1.5)));
        // The other turning direction.
        let mut back = b;
        back.reverse();
        assert_eq!(centre(&overlap(&a, &back)), Some((3.5, 1.5)));
        let far = b.map(|p| (p.0 + 2.0, p.1));
        assert_eq!(centre(&overlap(&a, &far)), None);
    }

    #[test]
    fn gap_of_a_pair() {
        // Parallel at 0.5 mm.
        let (a, b) = ([(0.0, 0.0), (0.0, 6.0)], [(0.5, 0.0), (0.5, 6.0)]);
        assert!((mean_gap(&a, &b) - 0.5).abs() < 1e-12);
        // From 0.5 to 2.5 mm: 1.5 mm in the middle, over a bend that is no multiple of the step.
        let c = [(0.5, 0.0), (2.5, 6.0)];
        let mid = (1.5, 3.0);
        let c = [c[0], (mid.0 + 0.01, mid.1 + 0.03), c[1]];
        assert!(
            (mean_gap(&c, &a) - 1.5).abs() < 0.02,
            "{}",
            mean_gap(&c, &a)
        );
    }
}
