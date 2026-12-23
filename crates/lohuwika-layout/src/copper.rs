// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tracks, vias and pads of one net as a graph, for the shortest way along the copper
//! (LoHuWiKa#085). Zones are areas, not ways: they are part of the graph only on request, as straight
//! ways between everything that they join (LoHuWiKa#033).

use crate::board::{Board, Footprint, Pad, Zone};
use crate::geom::{self, Pt};

/// Longest straight piece of an arc track, mm.
const ARC_STEP: f64 = 0.1;
/// Points closer than this are the same place.
pub const SAME: f64 = 1e-3;
/// A track cut in two bends by less than this: KiCad rounds places to 1 nm.
const CUT: f64 = 2e-6;
/// Pieces looked at to see whether two tracks hang together without a cut.
const CHAIN: usize = 20;

/// Straight piece of a track.
#[derive(Clone, Copy, PartialEq)]
struct Piece {
    a: Pt,
    b: Pt,
    width: f64,
    layer: usize,
}

impl Piece {
    /// Distance of `at` from the middle line.
    fn off(&self, at: Pt) -> f64 {
        geom::dist(at, geom::foot(at, self.a, self.b))
    }

    /// Whether one of the two ends on the other.
    fn touches(&self, other: &Piece) -> bool {
        [self.a, self.b].iter().any(|e| other.off(*e) < SAME)
            || [other.a, other.b].iter().any(|e| self.off(*e) < SAME)
    }

    /// The straight track that was cut into this piece and `other`, and the place of the cut.
    fn joined(&self, other: &Piece) -> Option<(Pt, Piece)> {
        if self.layer != other.layer || (self.width - other.width).abs() > 1e-9 {
            return None;
        }
        [(self.a, self.b), (self.b, self.a)]
            .into_iter()
            .flat_map(|(a, cut)| [(a, cut, other.a, other.b), (a, cut, other.b, other.a)])
            .filter(|(_, cut, same, _)| geom::dist(*cut, *same) < CUT)
            .map(|(a, cut, _, b)| (cut, Piece { a, b, ..*self }))
            .find(|(cut, long)| {
                let part = geom::dist(long.a, *cut).max(geom::dist(*cut, long.b));
                long.off(*cut) < CUT && part < geom::dist(long.a, long.b)
            })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    pub pos: Pt,
    /// Index into [`Graph::layers`].
    pub layer: usize,
    /// Index into [`Graph::pads`] for the centre of a pad.
    pub pad: Option<usize>,
    /// Index into [`Graph::widths`] for a place on a straight piece of a track.
    pub piece: Option<usize>,
}

/// Copper of one net.
pub struct Graph<'a> {
    pub layers: Vec<&'a str>,
    pub pads: Vec<(&'a Footprint, &'a Pad)>,
    pub nodes: Vec<Node>,
    /// Neighbours of every node with the distance in mm.
    pub edges: Vec<Vec<(usize, f64)>>,
    /// Widths of the straight pieces of the tracks, mm.
    pub widths: Vec<f64>,
    /// Nodes that one filled area joins.
    areas: Vec<Vec<usize>>,
}

/// What can hang on the pieces of one net.
struct Hung<'a> {
    /// Pads and the layers they are on.
    pads: Vec<(&'a Pad, Vec<usize>)>,
    /// Vias: place, first and last layer.
    vias: Vec<(Pt, usize, usize)>,
}

impl Hung<'_> {
    /// Whether the `rest` of the pieces, the pads and vias still hang together with `long` when its
    /// two parts no longer meet at `cut`.
    fn stays(&self, long: &Piece, cut: Pt, rest: &[&Piece]) -> bool {
        let crossed: Vec<&Piece> = rest.iter().copied().filter(|p| p.off(cut) < SAME).collect();
        // A pad with ends of other tracks or vias does not join a track that only passes it.
        let passed = |(pad, layers): &&(&Pad, Vec<usize>)| {
            let on = |at: Pt| inside(pad, at);
            layers.contains(&long.layer) && on(cut) && !on(long.a) && !on(long.b)
        };
        let end = |pad: &Pad, p: &Piece| inside(pad, p.a) || inside(pad, p.b);
        let via = |pad: &Pad| {
            let on = |v: &(Pt, usize, usize)| (v.1..=v.2).contains(&long.layer) && inside(pad, v.0);
            self.vias.iter().any(on)
        };
        // The usual case first: nothing else on the pad, or a track that touches the whole one.
        let open = |pad: &&Pad| {
            let mut ends = rest.iter().filter(|p| end(pad, p)).peekable();
            (ends.peek().is_some() || via(pad)) && !ends.any(|p| p.touches(long))
        };
        let pads = self.pads.iter().filter(passed).map(|p| p.0);
        let pads: Vec<&Pad> = pads.filter(open).collect();
        if pads.is_empty() && crossed.iter().all(|p| p.touches(long)) {
            return true;
        }
        // What hangs on the whole track over a few others.
        let (mut near, mut far) = (vec![long], rest.to_vec());
        let mut k = 0;
        while k < near.len().min(CHAIN) {
            let (more, left) = far.into_iter().partition(|p| p.touches(near[k]));
            near.extend::<Vec<&Piece>>(more);
            far = left;
            k += 1;
        }
        let kept = |pad: &&Pad| near.iter().any(|p| end(pad, p));
        !crossed.iter().any(|p| far.contains(p)) && pads.iter().all(kept)
    }
}

/// `pieces` with every straight track in one piece, however it was cut, in a fixed order and
/// direction (LoHuWiKa#284). A cut stays where something hangs on it that the whole track would lose.
fn whole(mut pieces: Vec<Piece>, hung: &Hung<'_>) -> Vec<Piece> {
    let order = |a: &Pt, b: &Pt| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1));
    let sort = |pieces: &mut Vec<Piece>| {
        for p in pieces.iter_mut() {
            if order(&p.a, &p.b).is_gt() {
                (p.a, p.b) = (p.b, p.a);
            }
        }
        pieces.sort_by(|p, q| {
            let width = p.layer.cmp(&q.layer).then(p.width.total_cmp(&q.width));
            width.then(order(&p.a, &q.a)).then(order(&p.b, &q.b))
        });
    };
    sort(&mut pieces);
    let mut k = 0;
    while k < pieces.len() {
        let joined = (k + 1..pieces.len()).find_map(|j| {
            let (cut, long) = pieces[k].joined(&pieces[j])?;
            let others = pieces.iter().enumerate();
            let rest: Vec<&Piece> = others
                .filter(|(i, p)| *i != k && *i != j && p.layer == long.layer)
                .map(|(_, p)| p)
                .collect();
            hung.stays(&long, cut, &rest).then_some((j, long))
        });
        match joined {
            // The longer track may go on.
            Some((j, long)) => {
                pieces[k] = long;
                pieces.remove(j);
            }
            None => k += 1,
        }
    }
    sort(&mut pieces);
    pieces
}

impl<'a> Graph<'a> {
    pub fn new(board: &'a Board, net: &str) -> Self {
        Self::of(board, net, false)
    }

    /// As [`Graph::new`], but the number of pieces of a straight track, their order and their
    /// direction do not count (LoHuWiKa#284).
    pub fn of_whole_tracks(board: &'a Board, net: &str) -> Self {
        Self::of(board, net, true)
    }

    fn of(board: &'a Board, net: &str, join: bool) -> Self {
        let layers: Vec<&str> = board.copper_layers().map(|l| l.name.as_str()).collect();
        let index = |name: &str| layers.iter().position(|l| *l == name);
        let mut pieces = Vec::new();
        for t in board
            .tracks
            .iter()
            .filter(|t| t.net.as_deref() == Some(net))
        {
            let Some(layer) = index(&t.layer) else {
                continue;
            };
            let points = match t.mid {
                None => vec![t.start, t.end],
                Some(mid) => {
                    let n = (t.length() / ARC_STEP).ceil().max(2.0) as usize;
                    geom::arc_points(t.start, mid, t.end, n)
                }
            };
            pieces.extend(points.windows(2).map(|p| Piece {
                a: p[0],
                b: p[1],
                width: t.width,
                layer,
            }));
        }
        let of_net = |n: &Option<String>| n.as_deref() == Some(net);
        if join {
            let of_layers = |p: &Pad| {
                (0..layers.len())
                    .filter(|l| p.on_layer(layers[*l]))
                    .collect()
            };
            let pads = board.footprints.iter().flat_map(|f| &f.pads);
            let pads = pads.filter(|p| of_net(&p.net) && p.is_copper());
            let vias = board.vias.iter().filter(|v| of_net(&v.net));
            let hung = Hung {
                pads: pads.map(|p| (p, of_layers(p))).collect(),
                vias: vias
                    .filter_map(|v| {
                        let ends = v.layers.iter().filter_map(|l| index(l));
                        Some((v.pos, ends.clone().min()?, ends.max()?))
                    })
                    .collect(),
            };
            pieces = whole(pieces, &hung);
        }
        let mut g = Graph {
            layers,
            pads: Vec::new(),
            nodes: Vec::new(),
            edges: Vec::new(),
            widths: pieces.iter().map(|p| p.width).collect(),
            areas: Vec::new(),
        };
        // Both ends of every piece: nodes 2k and 2k + 1.
        for (k, p) in pieces.iter().enumerate() {
            for end in [p.a, p.b] {
                let n = g.node(end, p.layer, None);
                g.nodes[n].piece = Some(k);
            }
        }
        // Places on a piece where something joins it: distance from its start, node.
        let mut joints: Vec<Vec<(f64, usize)>> = pieces
            .iter()
            .enumerate()
            .map(|(k, p)| vec![(0.0, 2 * k), (geom::dist(p.a, p.b), 2 * k + 1)])
            .collect();
        for k in 0..2 * pieces.len() {
            let own = &pieces[k / 2];
            let at = g.nodes[k].pos;
            let near: Vec<(usize, Pt, f64)> = pieces
                .iter()
                .enumerate()
                .filter(|(j, p)| *j != k / 2 && p.layer == own.layer)
                .map(|(j, p)| (j, geom::foot(at, p.a, p.b)))
                .map(|(j, f)| (j, f, geom::dist(at, f)))
                .filter(|(j, _, d)| *d < (own.width + pieces[*j].width) / 2.0)
                .collect();
            // An end that sits on another track joins only there; other overlaps would be
            // short cuts at every bend.
            let exact = near.iter().any(|n| n.2 < SAME);
            for (j, f, d) in near {
                if !exact || d < SAME {
                    g.join(&mut joints[j], (j, pieces[j].a), f, k);
                }
            }
        }
        for v in board.vias.iter().filter(|v| v.net.as_deref() == Some(net)) {
            let ends: Vec<usize> = v
                .layers
                .iter()
                .filter_map(|l| g.layers.iter().position(|x| x == l))
                .collect();
            let (Some(&low), Some(&high)) = (ends.iter().min(), ends.iter().max()) else {
                continue;
            };
            let mut above = None;
            for layer in low..=high {
                let k = g.node(v.pos, layer, None);
                if let Some(above) = above.replace(k) {
                    g.edge(above, k, 0.0);
                }
                g.touch(&pieces, &mut joints, k, v.size / 2.0);
            }
        }
        let vias = 2 * pieces.len()..g.nodes.len();
        for f in &board.footprints {
            for p in &f.pads {
                if p.net.as_deref() != Some(net) || !p.is_copper() {
                    continue;
                }
                let number = g.pads.len();
                g.pads.push((f, p));
                let mut first = None;
                for layer in 0..g.layers.len() {
                    if !p.on_layer(g.layers[layer]) {
                        continue;
                    }
                    let k = g.node(p.pos, layer, Some(number));
                    // A pad on several layers is a plated hole.
                    match first {
                        None => first = Some(k),
                        Some(first) => g.edge(first, k, 0.0),
                    }
                    let mut touched = false;
                    for e in (0..2 * pieces.len()).chain(vias.clone()) {
                        if g.nodes[e].layer == layer && inside(p, g.nodes[e].pos) {
                            g.edge(e, k, geom::dist(g.nodes[e].pos, p.pos));
                            touched = true;
                        }
                    }
                    if !touched {
                        g.touch(&pieces, &mut joints, k, 0.0);
                    }
                }
            }
        }
        for mut list in joints {
            list.sort_by(|a, b| a.0.total_cmp(&b.0));
            for w in list.windows(2) {
                g.edge(w[0].1, w[1].1, w[1].0 - w[0].0);
            }
        }
        g
    }

    /// As [`Graph::new`], and every zone of `net` joins what lies in it by a straight way. Without
    /// a fill in the file its outline counts.
    pub fn with_zones(board: &'a Board, net: &str) -> Self {
        let mut g = Self::new(board, net);
        let of_net = |z: &&Zone| !z.rule_area && z.net.as_deref() == Some(net);
        for z in board.zones.iter().filter(of_net) {
            let outlines = z.layers.iter().map(|l| (l.as_str(), &z.outline));
            let fills = z.fills.iter().map(|(l, p)| (l.as_str(), p));
            let polygons: Vec<(&str, &Vec<Pt>)> = if z.fills.is_empty() {
                outlines.collect()
            } else {
                fills.collect()
            };
            for (layer, polygon) in polygons {
                let Some(layer) = g.layers.iter().position(|l| *l == layer) else {
                    continue;
                };
                if polygon.len() < 3 {
                    continue;
                }
                let joined = (0..g.nodes.len()).filter(|k| {
                    let n = g.nodes[*k];
                    // Thermal spokes end on the pad, its centre is outside of the fill.
                    let spoke = |p: usize| polygon.iter().any(|at| inside(g.pads[p].1, *at));
                    n.layer == layer && (in_polygon(n.pos, polygon) || n.pad.is_some_and(spoke))
                });
                let joined = joined.collect();
                g.areas.push(joined);
            }
        }
        g
    }

    fn node(&mut self, pos: Pt, layer: usize, pad: Option<usize>) -> usize {
        self.nodes.push(Node {
            pos,
            layer,
            pad,
            piece: None,
        });
        self.edges.push(Vec::new());
        self.nodes.len() - 1
    }

    fn edge(&mut self, a: usize, b: usize, length: f64) {
        self.edges[a].push((b, length));
        self.edges[b].push((a, length));
    }

    /// Join node `k` with the place `at` of `piece`: its number and where it starts.
    fn join(
        &mut self,
        joints: &mut Vec<(f64, usize)>,
        (piece, start): (usize, Pt),
        at: Pt,
        k: usize,
    ) {
        let new = self.node(at, self.nodes[k].layer, None);
        self.nodes[new].piece = Some(piece);
        joints.push((geom::dist(start, at), new));
        self.edge(new, k, geom::dist(at, self.nodes[k].pos));
    }

    /// Join node `k`, a round of radius `r`, with every piece it touches.
    fn touch(&mut self, pieces: &[Piece], joints: &mut [Vec<(f64, usize)>], k: usize, r: f64) {
        let n = self.nodes[k];
        for (i, (p, joints)) in pieces.iter().zip(joints).enumerate() {
            let f = geom::foot(n.pos, p.a, p.b);
            if p.layer == n.layer && geom::dist(n.pos, f) < p.width / 2.0 + r {
                self.join(joints, (i, p.a), f, k);
            }
        }
    }

    /// Node of the pad `number` of `reference`.
    pub fn pad_node(&self, reference: &str, number: &str) -> Option<usize> {
        self.nodes.iter().position(|n| {
            n.pad.is_some_and(|k| {
                let (f, p) = self.pads[k];
                f.reference == reference && p.number == number
            })
        })
    }

    /// Shortest way from `from` to `to`: its nodes, both included.
    pub fn path(&self, from: usize, to: usize) -> Option<Vec<usize>> {
        let mut best = vec![(f64::INFINITY, usize::MAX); self.nodes.len()];
        best[from].0 = 0.0;
        // Few nodes per net: a plain list instead of a heap.
        let mut open = vec![from];
        while let Some(at) = (0..open.len()).min_by(|a, b| {
            let d = |k: &usize| best[open[*k]].0;
            d(a).total_cmp(&d(b)).then(open[*a].cmp(&open[*b]))
        }) {
            let n = open.swap_remove(at);
            if n == to {
                let mut way = vec![to];
                while way[way.len() - 1] != from {
                    way.push(best[way[way.len() - 1]].1);
                }
                way.reverse();
                return Some(way);
            }
            let areas = self.areas.iter().filter(|a| a.contains(&n)).flatten();
            let straight = areas.map(|m| (*m, geom::dist(self.nodes[n].pos, self.nodes[*m].pos)));
            for (next, length) in self.edges[n].iter().copied().chain(straight) {
                let d = best[n].0 + length;
                if d < best[next].0 {
                    if best[next].0.is_infinite() {
                        open.push(next);
                    }
                    best[next] = (d, n);
                }
            }
        }
        None
    }

    /// Nodes that hang together with `from` without passing `closed` nodes.
    pub fn reach(&self, from: usize, closed: &dyn Fn(usize) -> bool) -> Vec<usize> {
        let mut seen = vec![false; self.nodes.len()];
        seen[from] = true;
        let mut out = vec![from];
        let mut k = 0;
        while k < out.len() {
            for &(next, _) in &self.edges[out[k]] {
                if !seen[next] && !closed(next) {
                    seen[next] = true;
                    out.push(next);
                }
            }
            k += 1;
        }
        out
    }
}

/// Whether `at` lies on the pad (its box of `size`).
pub fn inside(pad: &Pad, at: Pt) -> bool {
    let (x, y) = geom::rotate((at.0 - pad.pos.0, at.1 - pad.pos.1), -pad.rotation);
    x.abs() <= pad.size.0 / 2.0 + 1e-9 && y.abs() <= pad.size.1 / 2.0 + 1e-9
}

/// Whether `at` lies in the polygon (even-odd rule).
pub fn in_polygon(at: Pt, polygon: &[Pt]) -> bool {
    let mut odd = false;
    let mut a = polygon[polygon.len() - 1];
    for &b in polygon {
        if (a.1 > at.1) != (b.1 > at.1) && at.0 < (b.0 - a.0) * (at.1 - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
        a = b;
    }
    odd
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{Layer, Side, Track, Via};

    const NET: &str = "N";

    fn track(start: Pt, end: Pt, layer: &str) -> Track {
        Track {
            start,
            end,
            mid: None,
            width: 0.2,
            layer: layer.to_owned(),
            net: Some(NET.to_owned()),
        }
    }

    /// Pads J1 at (0, 0) and J2 at `end`, 1 x 1 mm on F.Cu.
    fn board(end: Pt, tracks: Vec<Track>, vias: Vec<Via>) -> Board {
        let pad = |r: &str, pos: Pt| Footprint {
            reference: r.to_owned(),
            value: String::new(),
            lib_id: String::new(),
            pos,
            rotation: 0.0,
            side: Side::Front,
            net_ties: Vec::new(),
            pads: vec![Pad {
                number: "1".to_owned(),
                net: Some(NET.to_owned()),
                kind: "smd".to_owned(),
                shape: "rect".to_owned(),
                size: (1.0, 1.0),
                pos,
                rotation: 0.0,
                layers: vec!["F.Cu".to_owned()],
                drill: None,
            }],
        };
        let layer = |name: &str| Layer {
            name: name.to_owned(),
            kind: "signal".to_owned(),
            thickness_mm: None,
        };
        Board {
            layers: vec![layer("F.Cu"), layer("B.Cu")],
            footprints: vec![pad("J1", (0.0, 0.0)), pad("J2", end)],
            tracks,
            vias,
            ..Board::default()
        }
    }

    /// Length of the way between the pads.
    fn length(b: &Board) -> Option<f64> {
        let g = Graph::new(b, NET);
        let ends = [g.pad_node("J1", "1"), g.pad_node("J2", "1")].map(|n| n.expect("pad"));
        let way = g.path(ends[0], ends[1])?;
        let pos = |k: usize| g.nodes[k].pos;
        Some(
            way.windows(2)
                .map(|w| geom::dist(pos(w[0]), pos(w[1])))
                .sum(),
        )
    }

    #[test]
    fn ways_over_bends_branches_and_layers() {
        let close = |b: &Board, want: f64| {
            let got = length(b).expect("a way");
            assert!((got - want).abs() < 1e-6, "{got} {want}");
        };
        // A bend with a dead end; the second track starts in the middle of the first.
        let t = vec![
            track((0.0, 0.0), (9.0, 0.0), "F.Cu"),
            track((5.0, 0.0), (5.0, 4.0), "F.Cu"),
        ];
        close(&board((5.0, 4.0), t.clone(), Vec::new()), 9.0);
        // Two ways: the shorter one.
        let mut two = t.clone();
        two.push(track((0.0, 0.0), (5.0, 4.0), "F.Cu"));
        close(&board((5.0, 4.0), two, Vec::new()), 41.0_f64.sqrt());
        // Over the back with two vias; without one of them there is no way.
        let via = |pos| Via {
            pos,
            size: 0.6,
            drill: 0.3,
            layers: vec!["F.Cu".to_owned(), "B.Cu".to_owned()],
            net: Some(NET.to_owned()),
        };
        let t = vec![
            track((0.0, 0.0), (2.0, 0.0), "F.Cu"),
            track((2.0, 0.0), (6.0, 0.0), "B.Cu"),
            track((6.0, 0.0), (8.0, 0.0), "F.Cu"),
        ];
        let vias = vec![via((2.0, 0.0)), via((6.0, 0.0))];
        close(&board((8.0, 0.0), t.clone(), vias.clone()), 8.0);
        assert_eq!(length(&board((8.0, 0.0), t, vias[..1].to_vec())), None);
        // Half a circle of radius 3.
        let mut arc = track((0.0, 0.0), (6.0, 0.0), "F.Cu");
        arc.mid = Some((3.0, 3.0));
        let got = length(&board((6.0, 0.0), vec![arc], Vec::new())).expect("a way");
        assert!((got - 3.0 * std::f64::consts::PI).abs() < 2e-3, "{got}");
        // A gap of 0.3 mm between two tracks of 0.2 mm.
        let t = vec![
            track((0.0, 0.0), (3.0, 0.0), "F.Cu"),
            track((3.3, 0.0), (6.0, 0.0), "F.Cu"),
        ];
        assert_eq!(length(&board((6.0, 0.0), t, Vec::new())), None);
    }

    /// LoHuWiKa#284: a cut stays when the whole track would lose a pad or a crossing track.
    #[test]
    fn whole_tracks_keep_what_hangs_on_a_cut() {
        let whole = |b: &Board| {
            let g = Graph::of_whole_tracks(b, NET);
            let ends = [g.pad_node("J1", "1"), g.pad_node("J2", "1")].map(|n| n.expect("pad"));
            (g.widths.len(), g.path(ends[0], ends[1]).is_some())
        };
        // J1 at (0, 0), J2 at (5, 4). One track with two cuts, in any direction.
        let t = vec![
            track((2.0, 0.0), (0.0, 0.0), "F.Cu"),
            track((5.0, 0.0), (2.0, 0.0), "F.Cu"),
            track((5.0, 0.0), (9.0, 0.0), "F.Cu"),
            track((5.0, 4.0), (5.0, 0.0), "F.Cu"),
        ];
        assert_eq!(whole(&board((5.0, 4.0), t.clone(), Vec::new())), (2, true));
        // Another width or a small bend is no cut.
        let mut wide = t.clone();
        wide[1].width = 0.3;
        assert_eq!(whole(&board((5.0, 4.0), wide, Vec::new())), (4, true));
        let mut bent = t.clone();
        (bent[0].start, bent[1].end) = ((2.0, 0.01), (2.0, 0.01));
        assert_eq!(whole(&board((5.0, 4.0), bent, Vec::new())), (4, true));
        // Two tracks cross at a cut: one of the cuts stays.
        let cross = vec![
            track((0.0, 0.0), (3.0, 0.0), "F.Cu"),
            track((3.0, 0.0), (6.0, 0.0), "F.Cu"),
            track((3.0, -4.0), (3.0, 0.0), "F.Cu"),
            track((3.0, 0.0), (3.0, 4.0), "F.Cu"),
        ];
        assert_eq!(whole(&board((3.0, 4.0), cross, Vec::new())), (3, true));
        // The cut is on J2, next to the end of a track that leads nowhere.
        let pad = vec![
            track((0.0, 0.0), (5.0, 0.0), "F.Cu"),
            track((5.0, 0.0), (9.0, 0.0), "F.Cu"),
            track((5.0, 0.4), (5.0, 3.0), "F.Cu"),
        ];
        assert_eq!(
            whole(&board((5.0, 0.0), pad.clone(), Vec::new())),
            (3, true)
        );
        assert_eq!(
            whole(&board((5.0, 0.0), pad[..2].to_vec(), Vec::new())),
            (1, true)
        );
    }

    #[test]
    fn points_in_a_polygon() {
        let p = [(0.0, 0.0), (4.0, 0.0), (4.0, 4.0), (2.0, 1.0), (0.0, 4.0)];
        assert!(in_polygon((1.0, 1.0), &p) && in_polygon((3.5, 2.0), &p));
        assert!(!in_polygon((2.0, 3.0), &p) && !in_polygon((5.0, 1.0), &p));
    }
}
