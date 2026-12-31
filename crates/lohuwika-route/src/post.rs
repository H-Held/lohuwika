// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Post steps on an existing board (LoHuWiKa#240): via pullback, one via per SMD pad of a zone
//! net, shield vias between two tracks, via stitching of a zone net. No routing. Every new or
//! moved via and every connecting track passes the exact check of [`crate::check`] against all
//! copper of the board and the copper added before. Format: `docs/api/route.md`.

use std::io::Write;

use lohuwika_layout::geom::{self, Pt};
use lohuwika_layout::sha256;
use serde_json::{json, Value};

use crate::config::PostConfig;
use crate::model::{self, Hole, Item, Kind, Problem};
use crate::shape::{self, Shape};
use crate::smooth::{TrackOut, ViaOut};
use crate::{Options, Report, RouteError, EXIT_OK, EXIT_UNROUTED};

/// Numerical slack, mm.
const TOL: f64 = 1e-6;
/// Tracks closer to parallel than this (sine of the angle, 5°) count as side by side.
const PARALLEL_SIN: f64 = 0.087_155_742_747_658_17;
/// Largest centre distance of two tracks that run side by side, mm.
pub const SHIELD_MAX_GAP_MM: f64 = 5.0;
/// Pullback: search step and largest distance from the old via centre, mm.
const PULLBACK_STEP: f64 = 0.05;
const PULLBACK_MAX: f64 = 3.0;
/// Zone vias: extra distance tried beyond the rework clearance, mm.
const ZONE_VIA_STEP: f64 = 0.05;
const ZONE_VIA_EXTRA: f64 = 1.0;

/// Which post steps run (options `--via-pullback`, `--zone-vias`, `--shield`, `--stitch`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PostSteps {
    pub via_pullback: bool,
    pub zone_vias: bool,
    /// `(victim, aggressor)`.
    pub shield: Option<(String, String)>,
    pub stitch: Option<String>,
}

impl PostSteps {
    /// True when at least one step is asked for: then the board is not routed.
    pub fn any(&self) -> bool {
        self.via_pullback || self.zone_vias || self.shield.is_some() || self.stitch.is_some()
    }
}

/// Copper zone of a net, all layers (the router keeps only zones on blocked layers).
#[derive(Clone, Debug, PartialEq)]
pub struct CuZone {
    pub net: usize,
    pub layers: u64,
    pub pts: Vec<Pt>,
}

/// Copper zones of the board with a net.
pub fn zones(root: &lohuwika_layout::sexpr::Sx, p: &Problem) -> Vec<CuZone> {
    let mut out = Vec::new();
    for item in root.items().iter().skip(1) {
        if item.head() != Some("zone") || item.child("keepout").is_some() {
            continue;
        }
        let Some(net) = model::net_name(item).and_then(|n| p.net_index(&n)) else {
            continue;
        };
        let pts = model::zone_outline(item);
        let layers = mask(p, &model::layer_names(item));
        if pts.len() >= 3 && layers != 0 {
            out.push(CuZone { net, layers, pts });
        }
    }
    out
}

fn mask(p: &Problem, names: &[String]) -> u64 {
    model::layer_mask(p.layers.iter().map(|l| l.name.as_str()), names)
}

/// Even-odd test against the board edge segments; no outline: inside.
fn inside_outline(c: Pt, edges: &[(Pt, Pt)]) -> bool {
    if edges.is_empty() {
        return true;
    }
    let mut inside = false;
    for (a, b) in edges {
        if (a.1 > c.1) != (b.1 > c.1) {
            let x = a.0 + (c.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if c.0 < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// Circle `c`, `r` lies in the zone outline.
fn in_zone(c: Pt, r: f64, z: &CuZone) -> bool {
    shape::inside(c, &z.pts) && shape::edge_dist(c, &z.pts) >= r - TOL
}

pub(crate) fn centre(s: &Shape) -> Pt {
    match s {
        Shape::RoundRect { c, .. } => *c,
        Shape::Capsule { a, b, .. } => ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0),
        Shape::Polygon { .. } => {
            let (lo, hi) = s.bbox();
            ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0)
        }
    }
}

fn dir(k: usize, n: usize) -> Pt {
    let a = std::f64::consts::TAU * k as f64 / n as f64;
    (lohuwika_math::cos(a), lohuwika_math::sin(a))
}

/// Board state while the steps run: accepted copper becomes part of `p`, so each new
/// candidate is checked against it.
struct Work {
    p: Problem,
    all_layers: u64,
    tracks: Vec<TrackOut>,
    vias: Vec<ViaOut>,
    /// (old centre, moved via).
    moved: Vec<(Pt, ViaOut)>,
}

/// Vias become copper and holes of the board.
pub(crate) fn add_vias(p: &mut Problem, vias: &[ViaOut]) {
    let all = (1u64 << p.layers.len()) - 1;
    for v in vias {
        let (it, hole) = Work::via_item(v, all);
        p.nets[v.net].items.push(p.items.len());
        p.items.push(it);
        p.holes.push(hole);
    }
}

impl Work {
    fn via_item(v: &ViaOut, all: u64) -> (Item, Hole) {
        let shape = v.shape();
        (
            Item {
                net: Some(v.net),
                layers: all,
                core: shape.clone(),
                shape,
                clearance: 0.0,
                kind: Kind::Via,
                label: String::new(),
            },
            Hole {
                c: v.at,
                r: v.drill / 2.0,
                plated: true,
            },
        )
    }

    fn add(&mut self, via: &ViaOut, stubs: &[TrackOut]) {
        let (it, h) = Self::via_item(via, self.all_layers);
        self.p.items.push(it);
        self.p.holes.push(h);
        for t in stubs {
            self.p.items.push(t.item());
        }
        self.tracks.extend_from_slice(stubs);
    }

    /// The via and its tracks keep every rule, lie inside the board and keep `pad_gap` from
    /// every pad edge (pads of other nets: at least their clearance anyway).
    fn fits(&self, via: &ViaOut, stubs: &[TrackOut], pad_gap: f64) -> bool {
        let r = via.size / 2.0;
        if !inside_outline(via.at, &self.p.edges) {
            return false;
        }
        let circle = Shape::disc(via.at, r);
        let near_pad = self
            .p
            .items
            .iter()
            .any(|it| it.kind == Kind::Pad && it.shape.dist_to(&circle) < pad_gap - TOL);
        if near_pad {
            return false;
        }
        crate::check::violations(&self.p, stubs, std::slice::from_ref(via)).is_empty()
    }
}

/// Result of one step for messages and JSON.
#[derive(Default)]
struct Step {
    added: usize,
    failed: Vec<String>,
}

fn via_for(p: &Problem, net: usize) -> (f64, f64) {
    let r = &p.nets[net].rule;
    (r.via_diameter, r.via_drill)
}

/// `--via-pullback`: every via that touches a pad moves to the nearest free place off all pads;
/// short tracks of the via's net join the old centre and the new place on every layer where
/// the via had a connection (a pad of its net or a track end).
fn pullback(w: &mut Work, zones: &[CuZone]) -> Step {
    let mut st = Step::default();
    let vias: Vec<usize> = (0..w.p.items.len())
        .filter(|&k| w.p.items[k].kind == Kind::Via)
        .collect();
    for k in vias {
        let it = w.p.items[k].clone();
        let (Some(net), Shape::Capsule { a: c, r, .. }) = (it.net, &it.shape) else {
            continue;
        };
        let (c, r) = (*c, *r);
        let in_pad: Vec<&Item> =
            w.p.items
                .iter()
                .filter(|o| o.kind == Kind::Pad && o.shape.dist_to(&it.shape) <= TOL)
                .collect();
        if in_pad.is_empty() {
            continue;
        }
        let mut conn = 0u64;
        for o in &in_pad {
            if o.net == Some(net) {
                conn |= o.layers;
            }
        }
        for o in &w.p.items {
            if let (Kind::Track, Some(n), Shape::Capsule { a, b, .. }) = (o.kind, o.net, &o.shape) {
                if n == net && (geom::dist(*a, c) <= r || geom::dist(*b, c) <= r) {
                    conn |= o.layers;
                }
            }
        }
        let my_zones: Vec<&CuZone> = zones
            .iter()
            .filter(|z| z.net == net && z.layers & !conn != 0 && in_zone(c, r, z))
            .collect();
        let hole =
            w.p.holes
                .iter()
                .position(|h| h.plated && h.c == c)
                .map(|i| w.p.holes.remove(i));
        let drill = hole.as_ref().map_or(0.0, |h| 2.0 * h.r);
        // The old via is no obstacle for its new place.
        let saved = std::mem::replace(
            &mut w.p.items[k],
            Item {
                net: None,
                layers: 0,
                shape: Shape::disc(c, 0.0),
                core: Shape::disc(c, 0.0),
                clearance: 0.0,
                kind: Kind::Graphic,
                label: String::new(),
            },
        );
        let width = w.p.nets[net].rule.track_width;
        let gap = w.p.nets[net].rule.clearance;
        let mut found = None;
        let steps = (PULLBACK_MAX / PULLBACK_STEP).round() as usize;
        'search: for s in 1..=steps {
            let dist = s as f64 * PULLBACK_STEP;
            for d in 0..16 {
                let u = dir(d, 16);
                let at = (c.0 + dist * u.0, c.1 + dist * u.1);
                let via = ViaOut {
                    at,
                    size: 2.0 * r,
                    drill,
                    net,
                };
                if !my_zones.iter().all(|z| in_zone(at, r, z)) {
                    continue;
                }
                let stubs: Vec<TrackOut> = (0..w.p.layers.len())
                    .filter(|l| conn & (1 << l) != 0)
                    .map(|layer| TrackOut {
                        a: c,
                        b: at,
                        width,
                        layer,
                        net,
                    })
                    .collect();
                if w.fits(&via, &stubs, gap) {
                    found = Some((via, stubs));
                    break 'search;
                }
            }
        }
        match found {
            Some((via, stubs)) => {
                w.add(&via, &stubs);
                w.moved.push((c, via));
                st.added += 1;
            }
            None => {
                w.p.items[k] = saved;
                if let Some(h) = hole {
                    w.p.holes.push(h);
                }
                st.failed.push(format!(
                    "({}, {})",
                    crate::output::mm(c.0),
                    crate::output::mm(c.1)
                ));
            }
        }
    }
    st
}

/// One track of `net` on a layer of `pad` goes from the pad to the via.
fn joined(p: &Problem, net: usize, pad: &Item, via: &Item) -> bool {
    p.items.iter().any(|t| {
        let Shape::Capsule { a, b, .. } = t.shape else {
            return false;
        };
        let ends = |from: Pt, to: Pt| pad.shape.dist(from) <= TOL && via.shape.dist(to) <= TOL;
        t.kind == Kind::Track
            && t.net == Some(net)
            && t.layers & pad.layers != 0
            && (ends(a, b) || ends(b, a))
    })
}

/// `--zone-vias`: one via per SMD pad of a net with a zone, `clearance` from every pad edge,
/// inside a zone of the net, joined to its pad by a track. Pads that already have a via of
/// their net within twice the clearance (from the input board) are left alone, and pads that a
/// track joins to a via of their net at the outer places of this step (LoHuWiKa#349).
fn zone_vias(w: &mut Work, zones: &[CuZone], clearance: f64) -> Step {
    let mut st = Step::default();
    let zone_nets: Vec<usize> = zones.iter().map(|z| z.net).collect();
    let via_items: Vec<usize> =
        w.p.items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.kind == Kind::Via)
            .map(|(k, _)| k)
            .collect();
    let pads: Vec<usize> = (0..w.p.items.len())
        .filter(|&k| {
            let it = &w.p.items[k];
            it.kind == Kind::Pad
                && it.net.is_some_and(|n| zone_nets.contains(&n))
                && it.layers.count_ones() == 1
        })
        .collect();
    for k in pads {
        let pad = w.p.items[k].clone();
        let Some(net) = pad.net else { continue };
        let has_via = via_items.iter().any(|&v| {
            let o = &w.p.items[v];
            let gap = o.shape.dist_to(&pad.shape);
            // Places are rounded in the file.
            let reach = clearance + ZONE_VIA_EXTRA + 1e-3;
            o.net == Some(net)
                && (gap <= 2.0 * clearance || (gap <= reach && joined(&w.p, net, &pad, o)))
        });
        if has_via {
            continue;
        }
        let (size, drill) = via_for(&w.p, net);
        let r = size / 2.0;
        let c = centre(&pad.core);
        let layer = pad.layers.trailing_zeros() as usize;
        let width = w.p.nets[net].rule.track_width;
        let mine: Vec<&CuZone> = zones.iter().filter(|z| z.net == net).collect();
        let mut found = None;
        let extras = (ZONE_VIA_EXTRA / ZONE_VIA_STEP).round() as usize;
        'search: for e in 0..=extras {
            // Pad edge to via edge: the clearance, a hair more against rounding.
            let want = clearance + r + e as f64 * ZONE_VIA_STEP + 1e-4;
            for d in 0..32 {
                let u = dir(d, 32);
                let (mut lo, mut hi) = (0.0, 50.0);
                if pad.shape.dist((c.0 + hi * u.0, c.1 + hi * u.1)) < want {
                    continue;
                }
                for _ in 0..60 {
                    let mid = (lo + hi) / 2.0;
                    if pad.shape.dist((c.0 + mid * u.0, c.1 + mid * u.1)) < want {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                let at = (c.0 + hi * u.0, c.1 + hi * u.1);
                if !mine.iter().any(|z| in_zone(at, r, z)) {
                    continue;
                }
                let via = ViaOut {
                    at,
                    size,
                    drill,
                    net,
                };
                let stub = [TrackOut {
                    a: c,
                    b: at,
                    width,
                    layer,
                    net,
                }];
                if w.fits(&via, &stub, clearance) {
                    found = Some((via, stub));
                    break 'search;
                }
            }
        }
        match found {
            Some((via, stub)) => {
                w.add(&via, &stub);
                w.vias.push(via);
                st.added += 1;
            }
            None => st.failed.push(pad.label.clone()),
        }
    }
    st
}

/// `--shield victim,aggressor`: vias of `gnd` on the middle line between every pair of tracks
/// of the two nets that run side by side on one layer (angle ≤ 5°, centre lines at most
/// [`SHIELD_MAX_GAP_MM`] apart), `pitch` apart, only along the stretch both tracks cover.
fn shield(
    w: &mut Work,
    zones: &[CuZone],
    victim: usize,
    aggressor: usize,
    gnd: usize,
    pitch: f64,
) -> Step {
    let mut st = Step::default();
    let segs = |net: usize| -> Vec<(Pt, Pt, u64)> {
        w.p.items
            .iter()
            .filter(|it| it.kind == Kind::Track && it.net == Some(net))
            .filter_map(|it| match it.shape {
                Shape::Capsule { a, b, .. } if geom::dist(a, b) > TOL => Some((a, b, it.layers)),
                _ => None,
            })
            .collect()
    };
    let (sv, sa) = (segs(victim), segs(aggressor));
    let (size, drill) = via_for(&w.p, gnd);
    let r = size / 2.0;
    let gap = w.p.nets[gnd].rule.clearance;
    let mine: Vec<&CuZone> = zones.iter().filter(|z| z.net == gnd).collect();
    let mut spots = Vec::new();
    for (va, vb, vl) in &sv {
        let len = geom::dist(*va, *vb);
        let u = ((vb.0 - va.0) / len, (vb.1 - va.1) / len);
        let cross = |p: Pt| u.0 * (p.1 - va.1) - u.1 * (p.0 - va.0);
        let along = |p: Pt| u.0 * (p.0 - va.0) + u.1 * (p.1 - va.1);
        for (aa, ab, al) in &sa {
            if vl & al == 0 {
                continue;
            }
            let alen = geom::dist(*aa, *ab);
            let ua = ((ab.0 - aa.0) / alen, (ab.1 - aa.1) / alen);
            if (u.0 * ua.1 - u.1 * ua.0).abs() > PARALLEL_SIN {
                continue;
            }
            let (t1, t2) = (along(*aa), along(*ab));
            let (d1, d2) = (cross(*aa), cross(*ab));
            let lo = t1.min(t2).max(0.0);
            let hi = t1.max(t2).min(len);
            if hi - lo < TOL || d1.abs().max(d2.abs()) > SHIELD_MAX_GAP_MM {
                continue;
            }
            let n = (-u.1, u.0);
            let count = ((hi - lo) / pitch + TOL).floor() as usize;
            let start = lo + ((hi - lo) - count as f64 * pitch) / 2.0;
            for k in 0..=count {
                let t = start + k as f64 * pitch;
                let d = d1 + (d2 - d1) * (t - t1) / (t2 - t1);
                spots.push((
                    va.0 + u.0 * t + n.0 * d / 2.0,
                    va.1 + u.1 * t + n.1 * d / 2.0,
                ));
            }
        }
    }
    for at in spots {
        if !mine.iter().any(|z| in_zone(at, r, z)) {
            continue;
        }
        let via = ViaOut {
            at,
            size,
            drill,
            net: gnd,
        };
        if w.fits(&via, &[], gap) {
            w.add(&via, &[]);
            w.vias.push(via);
            st.added += 1;
        }
    }
    st
}

/// `--stitch <net>`: vias of the net on the points `(i·pitch, j·pitch)` (board coordinates)
/// that lie inside zones of the net on two layers (one, if the net has zones on one layer only)
/// and keep every rule.
fn stitch(w: &mut Work, zones: &[CuZone], net: usize, pitch: f64) -> Step {
    let mut st = Step::default();
    let mine: Vec<&CuZone> = zones.iter().filter(|z| z.net == net).collect();
    let layers = mine.iter().fold(0u64, |m, z| m | z.layers);
    let need = layers.count_ones().min(2);
    let (size, drill) = via_for(&w.p, net);
    let r = size / 2.0;
    let gap = w.p.nets[net].rule.clearance;
    let (mut lo, mut hi) = (
        (f64::INFINITY, f64::INFINITY),
        (f64::NEG_INFINITY, f64::NEG_INFINITY),
    );
    for z in &mine {
        for p in &z.pts {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
    }
    let first = |v: f64| (v / pitch).ceil() as i64;
    let last = |v: f64| (v / pitch).floor() as i64;
    for j in first(lo.1)..=last(hi.1) {
        for i in first(lo.0)..=last(hi.0) {
            let at = (i as f64 * pitch, j as f64 * pitch);
            let covered = mine
                .iter()
                .filter(|z| in_zone(at, r, z))
                .fold(0u64, |m, z| m | z.layers);
            if covered.count_ones() < need {
                continue;
            }
            let via = ViaOut {
                at,
                size,
                drill,
                net,
            };
            if w.fits(&via, &[], gap) {
                w.add(&via, &[]);
                w.vias.push(via);
                st.added += 1;
            }
        }
    }
    st
}

/// Spans `(start, end)` of `(at x y)` of every top-level `via` with its point, in file order.
fn via_at_spans(text: &[u8]) -> Vec<(usize, usize, Pt)> {
    let mut out = Vec::new();
    let (mut depth, mut in_str, mut esc) = (0usize, false, false);
    let mut in_via = false;
    let mut at_start: Option<usize> = None;
    let token = |i: usize| -> &[u8] {
        let s = i + 1;
        let e = text[s..]
            .iter()
            .position(|b| b.is_ascii_whitespace() || *b == b'(' || *b == b')')
            .map_or(text.len(), |p| s + p);
        &text[s..e]
    };
    for (i, &b) in text.iter().enumerate() {
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
            continue;
        }
        match b {
            b'"' => in_str = true,
            b'(' => {
                depth += 1;
                if depth == 2 {
                    in_via = token(i) == b"via";
                } else if depth == 3 && in_via && token(i) == b"at" {
                    at_start = Some(i);
                }
            }
            b')' => {
                if depth == 3 {
                    if let Some(s) = at_start.take() {
                        let inner = String::from_utf8_lossy(&text[s + 3..i]);
                        let mut nums = inner.split_whitespace().map(str::parse::<f64>);
                        if let (Some(Ok(x)), Some(Ok(y))) = (nums.next(), nums.next()) {
                            out.push((s, i + 1, (x, y)));
                        }
                    }
                }
                if depth == 2 {
                    in_via = false;
                }
                depth = depth.saturating_sub(1);
            }
            _ => {}
        }
    }
    out
}

/// Original bytes with the `at` of the moved vias replaced.
fn patch_moved(original: &[u8], moved: &[(Pt, ViaOut)]) -> Vec<u8> {
    let spans = via_at_spans(original);
    let mut used = vec![false; spans.len()];
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    for (old, v) in moved {
        if let Some(k) = (0..spans.len()).find(|&k| !used[k] && spans[k].2 == *old) {
            used[k] = true;
            edits.push((
                spans[k].0,
                spans[k].1,
                format!(
                    "(at {} {})",
                    crate::output::mm(v.at.0),
                    crate::output::mm(v.at.1)
                ),
            ));
        }
    }
    edits.sort_by_key(|e| e.0);
    let mut out = Vec::with_capacity(original.len());
    let mut pos = 0;
    for (s, e, text) in edits {
        out.extend_from_slice(&original[pos..s]);
        out.extend_from_slice(text.as_bytes());
        pos = e;
    }
    out.extend_from_slice(&original[pos..]);
    out
}

fn net_of(p: &Problem, name: &str) -> Result<usize, RouteError> {
    p.net_index(name)
        .ok_or_else(|| RouteError::usage("E1364", format!("unknown net '{name}'")))
}

fn zone_net(p: &Problem, zones: &[CuZone], name: &str) -> Result<usize, RouteError> {
    let k = net_of(p, name)?;
    if zones.iter().any(|z| z.net == k) {
        Ok(k)
    } else {
        Err(RouteError::usage(
            "E1365",
            format!("net '{name}' has no zone"),
        ))
    }
}

/// Run the asked post steps on `opts.board` and write `opts.out_path()`.
pub fn run(opts: &Options, err: &mut dyn Write) -> Result<Report, RouteError> {
    let steps = &opts.post;
    let out_path = opts.out_path();
    let file = model::read_board(&opts.board)?;
    let board_sha = sha256::hex(&file.bytes);
    let rules = crate::rules::Rules::load(&opts.board)?;
    let cfg = crate::config::load(opts.config.as_deref(), &opts.board)?;
    let problem = model::build(&file.root, rules, &cfg.blocked())
        .map_err(|why| model::board_error(&opts.board, why))?;
    let zones = zones(&file.root, &problem);
    let post: &PostConfig = &cfg.post;
    // Every name first: no work and no file when one is wrong.
    let stitch_net = match &steps.stitch {
        Some(n) => Some(zone_net(&problem, &zones, n)?),
        None => None,
    };
    let shield_nets = match &steps.shield {
        Some((v, a)) => Some((
            net_of(&problem, v)?,
            net_of(&problem, a)?,
            zone_net(&problem, &zones, &post.shield_net)?,
        )),
        None => None,
    };
    for wn in &problem.warnings {
        let _ = writeln!(err, "route: warning: {wn}");
    }
    let all_layers = (1u64 << problem.layers.len()) - 1;
    let mut w = Work {
        p: problem.clone(),
        all_layers,
        tracks: Vec::new(),
        vias: Vec::new(),
        moved: Vec::new(),
    };
    let mut lines = Vec::new();
    let mut report = serde_json::Map::new();
    let mut failed_any = false;
    let mut record = |name: &str, label: String, st: &Step, what: &str, lines: &mut Vec<String>| {
        if st.added > 0 {
            lines.push(format!("route: {label}: {} vias {what}", st.added));
        }
        if !st.failed.is_empty() {
            failed_any = true;
        }
        report.insert(
            name.to_owned(),
            json!({"vias": st.added, "failed": st.failed}),
        );
    };
    if steps.via_pullback {
        let st = pullback(&mut w, &zones);
        record(
            "via_pullback",
            "via-pullback".into(),
            &st,
            "moved",
            &mut lines,
        );
        if !st.failed.is_empty() {
            lines.push(format!(
                "route: via-pullback: no free place for {} vias: {}",
                st.failed.len(),
                st.failed.join(", ")
            ));
        }
    }
    if steps.zone_vias {
        let st = zone_vias(&mut w, &zones, post.zone_via_clearance);
        record("zone_vias", "zone-vias".into(), &st, "added", &mut lines);
        if !st.failed.is_empty() {
            lines.push(format!(
                "route: zone-vias: no room at {} pads: {}",
                st.failed.len(),
                st.failed.join(", ")
            ));
        }
    }
    if let (Some((v, a, g)), Some((vn, an))) = (shield_nets, &steps.shield) {
        let st = shield(&mut w, &zones, v, a, g, post.shield_pitch);
        record(
            "shield",
            format!("shield {vn},{an}"),
            &st,
            "added",
            &mut lines,
        );
    }
    if let (Some(n), Some(name)) = (stitch_net, &steps.stitch) {
        let st = stitch(&mut w, &zones, n, post.stitch_pitch);
        record("stitch", format!("stitch {name}"), &st, "added", &mut lines);
    }
    let changed = !w.vias.is_empty() || !w.moved.is_empty();
    if !changed && !failed_any {
        lines.push("route: nothing to do".to_owned());
    }
    for l in &lines {
        let _ = writeln!(err, "{l}");
    }
    let patched = patch_moved(&file.bytes, &w.moved);
    let bytes = crate::output::write(&patched, &problem, &w.tracks, &w.vias, &board_sha);
    std::fs::write(&out_path, &bytes).map_err(|e| {
        RouteError::input(
            "E1366",
            format!("cannot write '{}': {e}", out_path.display()),
        )
    })?;
    let copied = crate::copy_project_files(&opts.board, &out_path);
    let exit = if failed_any { EXIT_UNROUTED } else { EXIT_OK };
    let json = json!({
        "board": opts.board.display().to_string(),
        "out": out_path.display().to_string(),
        "board_sha256": board_sha,
        "post": Value::Object(report),
        "tracks": w.tracks.len(),
        "vias": w.vias.len(),
        "vias_moved": w.moved.len(),
        "project_files_copied": copied.iter().map(|p| p.display().to_string()).collect::<Vec<_>>(),
        "warnings": problem.warnings,
    });
    if let Some(j) = &opts.json {
        let mut text = serde_json::to_string_pretty(&json).unwrap_or_default();
        text.push('\n');
        std::fs::write(j, text).map_err(|e| {
            RouteError::input("E1366", format!("cannot write '{}': {e}", j.display()))
        })?;
    }
    Ok(Report {
        findings: Vec::new(),
        exit,
        out: out_path,
        passes: 0,
        unrouted: Vec::new(),
        tracks: w.tracks.len(),
        vias: w.vias.len(),
        json,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn via_spans_and_patch() {
        let text = b"(kicad_pcb (via (at 1 2) (size 0.6) (net \"a)\")) (segment (start 1 2)) (via (at 3.5 4) (net \"b\")))";
        let s = via_at_spans(text);
        assert_eq!(
            s.iter().map(|x| x.2).collect::<Vec<_>>(),
            vec![(1.0, 2.0), (3.5, 4.0)]
        );
        let v = ViaOut {
            at: (5.25, 6.0),
            size: 0.6,
            drill: 0.3,
            net: 0,
        };
        let out = patch_moved(text, &[((3.5, 4.0), v)]);
        let out = String::from_utf8(out).expect("utf8");
        assert!(out.contains("(via (at 5.25 6) (net \"b\"))"), "{out}");
        assert!(out.contains("(via (at 1 2)"), "{out}");
        assert!(out.contains("(segment (start 1 2))"), "{out}");
    }

    #[test]
    fn outline_test() {
        let sq = [
            ((0.0, 0.0), (10.0, 0.0)),
            ((10.0, 0.0), (10.0, 10.0)),
            ((10.0, 10.0), (0.0, 10.0)),
            ((0.0, 10.0), (0.0, 0.0)),
        ];
        assert!(inside_outline((5.0, 5.0), &sq));
        assert!(!inside_outline((15.0, 5.0), &sq));
        assert!(inside_outline((15.0, 5.0), &[]));
    }

    #[test]
    fn only_the_at_of_a_top_level_via_is_found() {
        let text = b"(kicad_pcb (footprint \"f\" (at 1 2)) (footprint (via (at 1 1))) \
                     (via (at x 2)) (via (size 1)))";
        assert!(via_at_spans(text).is_empty());
    }

    #[test]
    fn a_move_from_another_place_changes_nothing() {
        let text = b"(kicad_pcb (via (at 1 2)))";
        let v = ViaOut {
            at: (5.0, 6.0),
            size: 0.6,
            drill: 0.3,
            net: 0,
        };
        assert_eq!(patch_moved(text, &[((1.0, 2.5), v)]), text);
    }

    #[test]
    fn a_via_lies_in_a_zone_up_to_its_radius() {
        let z = CuZone {
            net: 0,
            layers: 1,
            pts: vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)],
        };
        assert!(in_zone((0.3, 5.0), 0.3, &z));
        assert!(!in_zone((0.29, 5.0), 0.3, &z));
        assert!(!in_zone((-5.0, 5.0), 0.3, &z));
    }

    #[test]
    fn every_single_step_counts_as_a_post_run() {
        assert!(!PostSteps::default().any());
        let steps = [
            PostSteps {
                via_pullback: true,
                ..PostSteps::default()
            },
            PostSteps {
                zone_vias: true,
                ..PostSteps::default()
            },
            PostSteps {
                shield: Some(("a".to_owned(), "b".to_owned())),
                ..PostSteps::default()
            },
            PostSteps {
                stitch: Some("GND".to_owned()),
                ..PostSteps::default()
            },
        ];
        for s in steps {
            assert!(s.any(), "{s:?}");
        }
    }
}
