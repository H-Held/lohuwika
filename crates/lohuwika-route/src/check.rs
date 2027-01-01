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
            shape: Shape::disc(h.c, h.r),
            clearance: if h.plated { -1.0 } else { 0.0 },
            new: false,
            hole: Some((h.c, h.r)),
        });
    }
    for t in tracks {
        v.push(Obj {
            net: Some(t.net),
            layers: 1 << t.layer,
            shape: t.shape(),
            clearance: 0.0,
            new: true,
            hole: None,
        });
    }
    for w in vias {
        v.push(Obj {
            net: Some(w.net),
            layers: all,
            shape: w.shape(),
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
                            let d = oa.shape.dist_to(&Shape::disc(c, r));
                            if d < rules.hole_clearance - TOL {
                                bad(format!("hole clearance {d:.4} mm"));
                            }
                        }
                    }
                    // New via hole to copper of another net.
                    if let (Some((c, r)), true) = (oa.hole, ob.layers != 0) {
                        let d = ob.shape.dist_to(&Shape::disc(c, r));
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::Rules;

    /// 20 x 10 mm board (default rules: clearance 0.2, width 0.2, edge 0.5, hole to hole
    /// 0.25) with a 1 x 1 mm pad of net A at (2, 5) and one of net B at (10, 5).
    fn board(more: &str) -> Problem {
        let pad = |x: f64, net: &str| {
            format!(
                "(footprint \"p\" (at {x} 5) (pad \"1\" smd rect (at 0 0) (size 1 1) \
                 (layers \"F.Cu\") (net \"{net}\")))"
            )
        };
        let text = format!(
            "(kicad_pcb (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal)) \
             (gr_rect (start 0 0) (end 20 10) (layer \"Edge.Cuts\")) {}{}{more})",
            pad(2.0, "A"),
            pad(10.0, "B"),
        );
        let root = lohuwika_layout::sexpr::parse(&text).expect("parse");
        crate::model::build(&root, Rules::default(), &[]).expect("build")
    }

    /// Horizontal track of net A (index 0).
    fn track(x0: f64, x1: f64, y: f64, width: f64, layer: usize) -> TrackOut {
        TrackOut {
            a: (x0, y),
            b: (x1, y),
            width,
            layer,
            net: 0,
        }
    }

    fn found(p: &Problem, t: TrackOut) -> Vec<String> {
        violations(p, &[t], &[])
            .into_iter()
            .map(|v| v.what)
            .collect()
    }

    #[test]
    fn the_clearance_to_another_net_ends_at_the_rule() {
        let p = board("");
        // Pad B starts at y = 4.5; half width 0.1: gap = 4.4 - y.
        assert_eq!(found(&p, track(9.0, 11.0, 4.2, 0.2, 0)), [""; 0]);
        assert_eq!(
            found(&p, track(9.0, 11.0, 4.201, 0.2, 0)),
            ["0.1990 mm to copper of another net (need 0.2)"]
        );
    }

    #[test]
    fn a_track_below_the_minimum_width_is_named() {
        let p = board("");
        assert_eq!(found(&p, track(3.0, 6.0, 2.0, 0.2, 0)), [""; 0]);
        assert_eq!(
            found(&p, track(3.0, 6.0, 2.0, 0.1, 0)),
            ["track width 0.1 below the minimum"]
        );
    }

    #[test]
    fn copper_near_the_board_edge_is_named() {
        let p = board("");
        // Edge at y = 0, clearance 0.5, half width 0.1.
        assert_eq!(found(&p, track(3.0, 6.0, 0.6, 0.2, 0)), [""; 0]);
        assert_eq!(
            found(&p, track(3.0, 6.0, 0.55, 0.2, 0)),
            ["0.4500 mm to the board edge"]
        );
    }

    #[test]
    fn a_keepout_counts_on_its_layers_only() {
        let p = board(
            "(zone (layer \"F.Cu\") (keepout (tracks not_allowed) (vias allowed)) \
             (polygon (pts (xy 4 1) (xy 5 1) (xy 5 3) (xy 4 3))))",
        );
        assert_eq!(
            found(&p, track(3.0, 6.0, 2.0, 0.2, 0)),
            ["copper in a keepout"]
        );
        assert_eq!(found(&p, track(3.0, 6.0, 2.0, 0.2, 1)), [""; 0]);
    }

    #[test]
    fn two_holes_of_one_net_keep_the_hole_distance() {
        let p = board("");
        let via = |x: f64| ViaOut {
            at: (x, 2.0),
            size: 0.6,
            drill: 0.3,
            net: 0,
        };
        // Drill radii 0.15 + 0.15 + 0.25: least centre distance 0.55.
        assert_eq!(violations(&p, &[], &[via(5.0), via(5.55)]), []);
        assert_eq!(
            violations(&p, &[], &[via(5.0), via(5.54)]),
            [Violation {
                net: 0,
                what: "hole to hole 0.2400 mm".to_owned()
            }]
        );
    }

    #[test]
    fn new_copper_keeps_the_hole_clearance_to_a_mechanical_hole() {
        // Hole of radius 0.5 at (6, 2), half width 0.1, hole clearance 0.25: |y - 2| >= 0.85.
        let p = board(
            "(footprint \"h\" (at 6 2) (pad \"\" np_thru_hole circle (at 0 0) (size 1 1) \
             (drill 1) (layers \"*.Cu\")))",
        );
        assert_eq!(found(&p, track(3.0, 9.0, 2.85, 0.2, 0)), [""; 0]);
        assert_eq!(
            found(&p, track(3.0, 9.0, 2.84, 0.2, 0)),
            ["hole clearance 0.2400 mm"]
        );
    }

    #[test]
    fn a_new_via_hole_keeps_the_hole_clearance_to_another_net() {
        let mut p = board("");
        // Above the copper clearance of 0.2, so only the hole rule can fail.
        p.rules.hole_clearance = 0.5;
        let via = |x: f64| ViaOut {
            at: (x, 5.0),
            size: 0.6,
            drill: 0.3,
            net: 0,
        };
        // Pad B starts at x = 9.5; drill radius 0.15: x <= 9.5 - 0.15 - 0.5 = 8.85.
        assert_eq!(violations(&p, &[], &[via(8.85)]), []);
        assert_eq!(
            violations(&p, &[], &[via(8.86)]),
            [Violation {
                net: 0,
                what: "hole clearance 0.4900 mm".to_owned()
            }]
        );
    }

    #[test]
    fn a_net_is_unconnected_until_a_track_joins_its_pads() {
        let p = board(
            "(footprint \"p\" (at 2 8) (pad \"1\" smd rect (at 0 0) (size 1 1) \
             (layers \"F.Cu\") (net \"A\")))",
        );
        assert_eq!(unconnected(&p, &[], &[]), ["A"]);
        let joint = TrackOut {
            a: (2.0, 5.0),
            b: (2.0, 8.0),
            width: 0.2,
            layer: 0,
            net: 0,
        };
        assert_eq!(unconnected(&p, std::slice::from_ref(&joint), &[]), [""; 0]);
        // The same track on the back does not touch the front pads.
        let back = TrackOut { layer: 1, ..joint };
        assert_eq!(unconnected(&p, &[back], &[]), ["A"]);
    }
}
