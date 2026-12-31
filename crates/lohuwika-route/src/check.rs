// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Exact geometric check of the new copper (independent of the grid): clearances to copper
//! of other nets, keepouts, board edge, holes; and connectivity per net. The router drops a
//! net whose copper fails the check; the tests use both functions as a DRC that runs
//! without KiCad.

use std::collections::BTreeMap;

use lohuwika_layout::geom::{self, Pt};

use crate::model::{Item, Kind, Problem};
use crate::shape::{self, Shape};
use crate::smooth::{TrackOut, ViaOut};

/// Numerical slack, mm.
const TOL: f64 = 1e-6;
/// Bucket size of the spatial index, mm.
const BUCKET: f64 = 2.0;

/// A failed check of new copper of `net`.
#[derive(Clone, Debug, PartialEq)]
pub struct Violation {
    pub net: usize,
    pub what: String,
}

struct Obj {
    net: Option<usize>,
    layers: u64,
    shape: Shape,
    clearance: f64,
    new: bool,
    hole: Option<(Pt, f64)>,
}

fn objects(p: &Problem, tracks: &[TrackOut], vias: &[ViaOut]) -> Vec<Obj> {
    let all = (1u64 << p.layers.len()) - 1;
    let mut v: Vec<Obj> = p
        .items
        .iter()
        .map(|it: &Item| Obj {
            net: it.net,
            layers: it.layers,
            shape: it.shape.clone(),
            clearance: it.clearance,
            new: false,
            hole: None,
        })
        .collect();
    // Holes of pads and old vias (layers 0: only hole checks). Plated holes sit in their own
    // copper, which the copper check covers; only mechanical holes need hole clearance.
    for h in &p.holes {
        v.push(Obj {
            net: None,
            layers: 0,
            shape: Shape::Capsule {
                a: h.c,
                b: h.c,
                r: h.r,
            },
            clearance: if h.plated { -1.0 } else { 0.0 },
            new: false,
            hole: Some((h.c, h.r)),
        });
    }
    for t in tracks {
        v.push(Obj {
            net: Some(t.net),
            layers: 1 << t.layer,
            shape: Shape::Capsule {
                a: t.a,
                b: t.b,
                r: t.width / 2.0,
            },
            clearance: 0.0,
            new: true,
            hole: None,
        });
    }
    for w in vias {
        v.push(Obj {
            net: Some(w.net),
            layers: all,
            shape: Shape::Capsule {
                a: w.at,
                b: w.at,
                r: w.size / 2.0,
            },
            clearance: 0.0,
            new: true,
            hole: Some((w.at, w.drill / 2.0)),
        });
    }
    v
}

fn buckets(objs: &[Obj], grow: f64) -> BTreeMap<(i64, i64), Vec<usize>> {
    let mut m: BTreeMap<(i64, i64), Vec<usize>> = BTreeMap::new();
    for (k, o) in objs.iter().enumerate() {
        let (lo, hi) = o.shape.bbox();
        let f = |v: f64| (v / BUCKET).floor() as i64;
        for bj in f(lo.1 - grow)..=f(hi.1 + grow) {
            for bi in f(lo.0 - grow)..=f(hi.0 + grow) {
                m.entry((bi, bj)).or_default().push(k);
            }
        }
    }
    m
}

/// All violations of new tracks and vias.
pub fn violations(p: &Problem, tracks: &[TrackOut], vias: &[ViaOut]) -> Vec<Violation> {
    let objs = objects(p, tracks, vias);
    let rules = &p.rules;
    // Once, not per object: `default_clearance` matches the net patterns.
    let default_clr = rules.default_clearance();
    let keepouts: Vec<Shape> = p
        .keepouts
        .iter()
        .map(|k| Shape::Polygon { pts: k.pts.clone() })
        .collect();
    let clr = |o: &Obj| -> f64 {
        let net = o.net.map_or(default_clr, |k| p.nets[k].rule.clearance);
        net.max(o.clearance.max(0.0))
    };
    let max_clr = objs
        .iter()
        .map(&clr)
        .fold(rules.hole_to_hole.max(rules.hole_clearance), f64::max);
    let index = buckets(&objs, max_clr);
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (a, oa) in objs.iter().enumerate() {
        if !oa.new {
            continue;
        }
        let Some(net) = oa.net else { continue };
        let mut bad = |what: String| out.push(Violation { net, what });
        if let Shape::Capsule { r, a: s, b: e } = &oa.shape {
            if oa.hole.is_none() && 2.0 * r < rules.min_track_width - TOL {
                bad(format!("track width {} below the minimum", 2.0 * r));
            }
            for (k, poly) in p.keepouts.iter().zip(&keepouts) {
                let forbidden = if oa.hole.is_some() { k.vias } else { k.tracks };
                if forbidden && k.layers & oa.layers != 0 && poly.seg_dist(*s, *e) - r < -TOL {
                    bad("copper in a keepout".to_owned());
                }
            }
            for (x, y) in &p.edges {
                let d = shape::seg_seg_dist(*s, *e, *x, *y) - r;
                if d < rules.edge_clearance - TOL {
                    bad(format!("{d:.4} mm to the board edge"));
                }
            }
        }
        let (lo, hi) = oa.shape.bbox();
        let f = |v: f64| (v / BUCKET).floor() as i64;
        for bj in f(lo.1)..=f(hi.1) {
            for bi in f(lo.0)..=f(hi.0) {
                let Some(list) = index.get(&(bi, bj)) else {
                    continue;
                };
                for &b in list {
                    if b == a || (objs[b].new && b < a) || !seen.insert((a.min(b), a.max(b))) {
                        continue;
                    }
                    let ob = &objs[b];
                    // Holes: hole to hole for every pair, hole to foreign copper.
                    if let (Some((ca, ra)), Some((cb, rb))) = (oa.hole, ob.hole) {
                        let d = geom::dist(ca, cb) - ra - rb;
                        if d < rules.hole_to_hole - TOL {
                            bad(format!("hole to hole {d:.4} mm"));
                        }
                    }
                    if ob.net == Some(net) {
                        continue;
                    }
                    if ob.layers & oa.layers != 0 {
                        let need = p.pair_clearance(net, ob.net, clr(oa).max(clr(ob)));
                        let d = oa.shape.dist_to(&ob.shape);
                        if d < need - TOL {
                            bad(format!("{d:.4} mm to copper of another net (need {need})"));
                        }
                    }
                    // Mechanical hole (clearance 0, no layers) to new copper.
                    if ob.layers == 0 && ob.clearance == 0.0 {
                        if let Some((c, r)) = ob.hole {
                            let d = oa.shape.dist_to(&Shape::Capsule { a: c, b: c, r });
                            if d < rules.hole_clearance - TOL {
                                bad(format!("hole clearance {d:.4} mm"));
                            }
                        }
                    }
                    // New via hole to copper of another net.
                    if let (Some((c, r)), true) = (oa.hole, ob.layers != 0) {
                        let d = ob.shape.dist_to(&Shape::Capsule { a: c, b: c, r });
                        if d < rules.hole_clearance - TOL {
                            bad(format!("hole clearance {d:.4} mm"));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Nets whose copper (pads, old and new tracks and vias, plane zones) is not one piece.
pub fn unconnected(p: &Problem, tracks: &[TrackOut], vias: &[ViaOut]) -> Vec<String> {
    let objs = objects(p, tracks, vias);
    let mut bad = Vec::new();
    for (k, net) in p.nets.iter().enumerate() {
        let mut members: Vec<usize> = (0..objs.len())
            .filter(|&o| objs[o].net == Some(k) && objs[o].layers != 0)
            .filter(|&o| o >= p.items.len() || p.items[o].kind != Kind::Graphic)
            .collect();
        let zones: Vec<_> = p.zones.iter().filter(|z| z.net == k).collect();
        if !members
            .iter()
            .any(|&o| o < p.items.len() && p.items[o].kind == Kind::Pad)
        {
            continue;
        }
        let n = members.len() + zones.len();
        let mut parent: Vec<usize> = (0..n).collect();
        fn root(p: &mut [usize], mut k: usize) -> usize {
            while p[k] != k {
                p[k] = p[p[k]];
                k = p[k];
            }
            k
        }
        let join = |a: usize, b: usize, parent: &mut Vec<usize>| {
            let (ra, rb) = (root(parent, a), root(parent, b));
            if ra != rb {
                parent[ra.max(rb)] = ra.min(rb);
            }
        };
        members.sort_unstable();
        for a in 0..members.len() {
            for b in a + 1..members.len() {
                let (x, y) = (&objs[members[a]], &objs[members[b]]);
                if x.layers & y.layers != 0 && x.shape.dist_to(&y.shape) <= 1e-6 {
                    join(a, b, &mut parent);
                }
            }
            for (zi, z) in zones.iter().enumerate() {
                let x = &objs[members[a]];
                let (lo, hi) = x.shape.bbox();
                let c = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
                if x.layers & (1 << z.layer) != 0 && shape::inside(c, &z.pts) {
                    join(a, members.len() + zi, &mut parent);
                }
            }
        }
        let roots: std::collections::BTreeSet<usize> =
            (0..n).map(|x| root(&mut parent, x)).collect();
        if roots.len() > 1 {
            bad.push(net.name.clone());
        }
    }
    bad
}

/// Check a whole board file: every track and via counts as new copper. Rules and
/// `[route.layers]` as for routing. Returns violations and unconnected nets (a DRC without
/// KiCad, used by the tests).
pub fn check_board(
    board: &std::path::Path,
    config: Option<&std::path::Path>,
) -> Result<(Vec<Violation>, Vec<String>), crate::RouteError> {
    let file = crate::model::read_board(board)?;
    let rules = crate::rules::Rules::load(board)?;
    let cfg = crate::config::load(config, board)?;
    let mut p = crate::model::build(&file.root, rules, &cfg.blocked())
        .map_err(|why| crate::model::board_error(board, why))?;
    p.pairs = crate::pairs::find(&p, &cfg.pairs).0;
    let mut tracks = Vec::new();
    let mut vias = Vec::new();
    for it in &p.items {
        let Some(net) = it.net else { continue };
        match (it.kind, &it.shape) {
            (Kind::Track, Shape::Capsule { a, b, r }) => tracks.push(TrackOut {
                a: *a,
                b: *b,
                width: 2.0 * r,
                layer: it.layers.trailing_zeros() as usize,
                net,
            }),
            (Kind::Via, Shape::Capsule { a, r, .. }) => {
                let drill = p
                    .holes
                    .iter()
                    .find(|h| h.plated && h.c == *a)
                    .map_or(0.0, |h| 2.0 * h.r);
                vias.push(ViaOut {
                    at: *a,
                    size: 2.0 * r,
                    drill,
                    net,
                });
            }
            _ => {}
        }
    }
    let via_at: Vec<Pt> = vias.iter().map(|v| v.at).collect();
    p.items
        .retain(|it| !matches!(it.kind, Kind::Track | Kind::Via));
    p.holes.retain(|h| !(h.plated && via_at.contains(&h.c)));
    // Item indices of nets changed: rebuild them.
    for n in &mut p.nets {
        n.items.clear();
    }
    for (k, it) in p.items.iter().enumerate() {
        if let (Some(n), true) = (it.net, it.kind != Kind::Graphic) {
            p.nets[n].items.push(k);
        }
    }
    Ok((
        violations(&p, &tracks, &vias),
        unconnected(&p, &tracks, &vias),
    ))
}
