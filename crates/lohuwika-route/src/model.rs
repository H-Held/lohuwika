// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Routing problem read from a `.kicad_pcb` (R2): copper items with net and shape, holes,
//! keepouts, plane zones, board edge, design rules per net.

use std::collections::BTreeMap;
use std::path::Path;

use lohuwika_layout::board::MIN_VERSION;
use lohuwika_layout::geom::{self, Pt};
use lohuwika_layout::sexpr::{self, Sx};

use crate::rules::{NetRule, Rules};
use crate::shape::Shape;
use crate::RouteError;

/// What a copper item is; pads are connection targets, the rest only obstacles or existing
/// connections of their net.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pad,
    Track,
    Via,
    Graphic,
}

/// Copper on a set of layers (bit k = copper layer k).
#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub net: Option<usize>,
    pub layers: u64,
    pub shape: Shape,
    /// Shape that surely is copper (custom pads: the anchor only); target cells lie in it.
    pub core: Shape,
    /// Local clearance override of a pad or footprint, 0 if none.
    pub clearance: f64,
    pub kind: Kind,
    /// `REF.PAD` for pads, for messages.
    pub label: String,
}

/// Drilled hole (pads, vias, mechanical holes).
#[derive(Clone, Debug, PartialEq)]
pub struct Hole {
    pub c: Pt,
    pub r: f64,
    /// Plated holes carry copper; mechanical holes do not.
    pub plated: bool,
}

/// Rule area that forbids tracks and/or vias on its layers.
#[derive(Clone, Debug, PartialEq)]
pub struct Keepout {
    pub layers: u64,
    pub pts: Vec<Pt>,
    pub tracks: bool,
    pub vias: bool,
}

/// Copper zone of a net on a plane (blocked) layer: reached with a via.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub net: usize,
    pub layer: usize,
    pub pts: Vec<Pt>,
}

/// Copper layer and whether tracks may use it (R3).
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    pub route: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    pub name: String,
    pub rule: NetRule,
    /// Items (pads, existing tracks and vias) of this net.
    pub items: Vec<usize>,
}

/// Everything the router needs.
#[derive(Clone, Debug)]
pub struct Problem {
    pub layers: Vec<Layer>,
    pub nets: Vec<Net>,
    pub items: Vec<Item>,
    pub holes: Vec<Hole>,
    pub keepouts: Vec<Keepout>,
    pub zones: Vec<Zone>,
    /// Board edge as segments (centre lines).
    pub edges: Vec<(Pt, Pt)>,
    pub bbox: (Pt, Pt),
    pub rules: Rules,
    pub warnings: Vec<String>,
    /// Differential pairs: their gap counts between them, not the clearance.
    pub pairs: Vec<crate::pairs::Pair>,
}

impl Problem {
    /// Clearance between copper of two nets that is `need` without a pair.
    pub fn pair_clearance(&self, a: usize, b: Option<usize>, need: f64) -> f64 {
        let is = |x: &&crate::pairs::Pair| Some(x.n) == b && x.p == a || Some(x.p) == b && x.n == a;
        (self.pairs.iter().find(is)).map_or(need, |x| need.min(self.gap(*x)))
    }

    /// Gap between the two tracks of a pair. KiCad allows less than the clearance only for pairs
    /// that it knows by their names.
    pub fn gap(&self, x: crate::pairs::Pair) -> f64 {
        let (p, n) = (&self.nets[x.p], &self.nets[x.n]);
        let gap = p.rule.pair_gap.max(n.rule.pair_gap);
        let known = crate::pairs::partner(&p.name).is_some_and(|(other, _)| other == n.name);
        if known {
            gap
        } else {
            gap.max(p.rule.clearance).max(n.rule.clearance)
        }
    }
}

/// Board file bytes and parsed tree.
pub struct BoardFile {
    pub bytes: Vec<u8>,
    pub root: Sx,
}

/// E1360 for `path`: `cannot read board '<file>': <why>`.
pub fn board_error(path: &Path, why: String) -> RouteError {
    RouteError::input(
        "E1360",
        format!("cannot read board '{}': {why}", path.display()),
    )
}

/// Read and check a board (E1360).
pub fn read_board(path: &Path) -> Result<BoardFile, RouteError> {
    let fail = |why: String| board_error(path, why);
    let bytes = std::fs::read(path).map_err(|e| fail(e.to_string()))?;
    let text = String::from_utf8_lossy(&bytes);
    let root = sexpr::parse(&text).map_err(fail)?;
    if root.head() != Some("kicad_pcb") {
        return Err(fail("not a KiCad board".to_owned()));
    }
    let version = root
        .child("version")
        .and_then(|v| v.str_arg(0))
        .and_then(|v| v.parse::<i64>().ok());
    match version {
        Some(v) if v >= MIN_VERSION => Ok(BoardFile { bytes, root }),
        Some(v) => Err(fail(format!("not a KiCad 10 board (version {v})"))),
        None => Err(fail("not a KiCad 10 board (version none)".to_owned())),
    }
}

/// Net name of a board item (`(net "x")`), `None` without a net.
pub fn net_name(item: &Sx) -> Option<String> {
    let n = item.child("net")?;
    let name = n.items().iter().skip(1).rev().find_map(|x| match x {
        Sx::Str(s) => Some(s.clone()),
        _ => None,
    })?;
    (!name.is_empty()).then_some(name)
}

/// Layer names of a board item (`(layers ...)` or `(layer ...)`).
pub fn layer_names(item: &Sx) -> Vec<String> {
    if let Some(l) = item.child("layers") {
        return l
            .items()
            .iter()
            .skip(1)
            .filter_map(|x| x.text().map(str::to_owned))
            .collect();
    }
    item.child("layer")
        .and_then(|l| l.str_arg(0))
        .map(|l| vec![l.to_owned()])
        .unwrap_or_default()
}

/// Outline points of a zone (`polygon` with `xy` and `arc` items).
pub fn zone_outline(item: &Sx) -> Vec<Pt> {
    item.child("polygon")
        .and_then(|p| p.child("pts"))
        .map(|pts| {
            pts.items()
                .iter()
                .skip(1)
                .flat_map(|x| match x.head() {
                    Some("xy") => match (x.num(0), x.num(1)) {
                        (Some(a), Some(c)) => vec![(a, c)],
                        _ => vec![],
                    },
                    Some("arc") => match (x.point("start"), x.point("mid"), x.point("end")) {
                        (Some(s), Some(m), Some(e)) => arc_points(s, m, e, 8),
                        _ => vec![],
                    },
                    _ => vec![],
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Physical order of copper layers: F.Cu, In1.Cu ... InN.Cu, B.Cu.
fn layer_rank(name: &str) -> u32 {
    match name {
        "F.Cu" => 0,
        "B.Cu" => 1000,
        n => n
            .strip_prefix("In")
            .and_then(|r| r.strip_suffix(".Cu"))
            .and_then(|k| k.parse().ok())
            .unwrap_or(999),
    }
}

/// Points along an arc through start, mid, end (`n` + 1 points).
pub fn arc_points(s: Pt, m: Pt, e: Pt, n: usize) -> Vec<Pt> {
    let Some((c, r)) = geom::circle3(s, m, e) else {
        return vec![s, m, e];
    };
    let ang = |p: Pt| geom::atan2(p.1 - c.1, p.0 - c.0);
    let (a0, am, a1) = (ang(s), ang(m), ang(e));
    let tau = std::f64::consts::TAU;
    let ccw = |f: f64, t: f64| (t - f).rem_euclid(tau);
    let sweep = if ccw(a0, am) <= ccw(a0, a1) {
        ccw(a0, a1)
    } else {
        -(tau - ccw(a0, a1))
    };
    (0..=n)
        .map(|k| {
            let a = a0 + sweep * k as f64 / n as f64;
            (
                c.0 + r * lohuwika_math::cos(a),
                c.1 + r * lohuwika_math::sin(a),
            )
        })
        .collect()
}

struct Builder<'a> {
    copper: Vec<String>,
    nets: BTreeMap<String, usize>,
    net_list: Vec<String>,
    items: Vec<Item>,
    holes: Vec<Hole>,
    keepouts: Vec<Keepout>,
    zones: Vec<(String, Vec<String>, Vec<Pt>)>,
    edges: Vec<(Pt, Pt)>,
    warnings: Vec<String>,
    _root: &'a Sx,
}

/// Bit k is set when copper layer k (in `copper` order) is one of `names`; `*.Cu` and
/// `F&B.Cu` as KiCad writes them.
pub(crate) fn layer_mask<'a>(copper: impl Iterator<Item = &'a str>, names: &[String]) -> u64 {
    let mut m = 0u64;
    for (k, c) in copper.enumerate() {
        let hit = names.iter().any(|n| match n.as_str() {
            "*.Cu" => true,
            "F&B.Cu" => c == "F.Cu" || c == "B.Cu",
            other => other == c,
        });
        if hit {
            m |= 1 << k;
        }
    }
    m
}

impl Builder<'_> {
    fn layer_mask(&self, names: &[String]) -> u64 {
        layer_mask(self.copper.iter().map(String::as_str), names)
    }

    fn net(&mut self, name: Option<String>) -> Option<usize> {
        let name = name?;
        if let Some(k) = self.nets.get(&name) {
            return Some(*k);
        }
        let k = self.net_list.len();
        self.nets.insert(name.clone(), k);
        self.net_list.push(name);
        Some(k)
    }

    fn push_segments(&mut self, pts: &[Pt], closed: bool, r: f64, net: Option<usize>, layers: u64) {
        let n = pts.len();
        let last = if closed { n } else { n.saturating_sub(1) };
        for k in 0..last {
            let shape = Shape::Capsule {
                a: pts[k],
                b: pts[(k + 1) % n],
                r,
            };
            self.items.push(Item {
                net,
                layers,
                core: shape.clone(),
                shape,
                clearance: 0.0,
                kind: Kind::Graphic,
                label: String::new(),
            });
        }
    }

    /// `gr_*` / `fp_*` shape as outline points (closed?) and fill flag.
    fn graphic(g: &Sx, map: &dyn Fn(Pt) -> Pt) -> Option<(Vec<Pt>, bool, bool)> {
        let head = g.head()?;
        let kind = head.trim_start_matches("gr_").trim_start_matches("fp_");
        let filled = g
            .child("fill")
            .and_then(|f| f.str_arg(0))
            .is_some_and(|f| f == "yes" || f == "solid");
        match kind {
            "line" => Some((
                vec![map(g.point("start")?), map(g.point("end")?)],
                false,
                false,
            )),
            "rect" => {
                let (s, e) = (g.point("start")?, g.point("end")?);
                let pts = [s, (e.0, s.1), e, (s.0, e.1)]
                    .iter()
                    .map(|p| map(*p))
                    .collect();
                Some((pts, true, filled))
            }
            "arc" => {
                let pts = arc_points(g.point("start")?, g.point("mid")?, g.point("end")?, 16);
                Some((pts.into_iter().map(map).collect(), false, false))
            }
            "circle" => {
                let (c, e) = (g.point("center")?, g.point("end")?);
                let r = geom::dist(c, e);
                let pts = (0..32)
                    .map(|k| {
                        let a = std::f64::consts::TAU * f64::from(k) / 32.0;
                        map((
                            c.0 + r * lohuwika_math::cos(a),
                            c.1 + r * lohuwika_math::sin(a),
                        ))
                    })
                    .collect();
                Some((pts, true, filled))
            }
            "poly" => {
                let pts = g
                    .child("pts")?
                    .children("xy")
                    .filter_map(|x| Some(map((x.num(0)?, x.num(1)?))))
                    .collect();
                Some((pts, true, filled))
            }
            _ => None,
        }
    }

    fn stroke(g: &Sx) -> f64 {
        g.child("stroke")
            .and_then(|s| s.child("width"))
            .and_then(|w| w.num(0))
            .or_else(|| g.child("width").and_then(|w| w.num(0)))
            .unwrap_or(0.0)
    }

    fn add_graphic(&mut self, g: &Sx, map: &dyn Fn(Pt) -> Pt) {
        let names = layer_names(g);
        if names.iter().any(|n| n == "Edge.Cuts") {
            if let Some((pts, closed, _)) = Self::graphic(g, map) {
                let n = pts.len();
                let last = if closed { n } else { n.saturating_sub(1) };
                for k in 0..last {
                    self.edges.push((pts[k], pts[(k + 1) % n]));
                }
            }
            return;
        }
        let layers = self.layer_mask(&names);
        if layers == 0 {
            return;
        }
        let Some((pts, closed, filled)) = Self::graphic(g, map) else {
            return;
        };
        let net = self.net(net_name(g));
        self.push_segments(&pts, closed, Self::stroke(g) / 2.0, net, layers);
        if filled && pts.len() >= 3 {
            let shape = Shape::Polygon { pts };
            self.items.push(Item {
                net,
                layers,
                core: shape.clone(),
                shape,
                clearance: 0.0,
                kind: Kind::Graphic,
                label: String::new(),
            });
        }
    }

    fn footprint(&mut self, fp: &Sx) {
        let Some(at) = fp.child("at") else { return };
        let (Some(x), Some(y)) = (at.num(0), at.num(1)) else {
            return;
        };
        let (pos, rot) = ((x, y), at.num(2).unwrap_or(0.0));
        let reference = fp
            .children("property")
            .find(|p| p.str_arg(0) == Some("Reference"))
            .and_then(|p| p.str_arg(1))
            .unwrap_or("")
            .to_owned();
        let fp_clearance = fp.child("clearance").and_then(|c| c.num(0)).unwrap_or(0.0);
        for p in fp.children("pad") {
            self.pad(p, pos, rot, &reference, fp_clearance);
        }
        for g in fp.items().iter().skip(1) {
            if g.head().is_some_and(|h| h.starts_with("fp_")) {
                self.add_graphic(g, &|q| geom::to_board(q, pos, rot));
            }
        }
    }

    fn pad(&mut self, p: &Sx, fpos: Pt, frot: f64, reference: &str, fp_clearance: f64) {
        let Some(pat) = p.child("at") else { return };
        let local = (pat.num(0).unwrap_or(0.0), pat.num(1).unwrap_or(0.0));
        let c = geom::to_board(local, fpos, frot);
        let rot = pat.num(2).unwrap_or(0.0);
        let kind = p.str_arg(1).unwrap_or("");
        let shape_name = p.str_arg(2).unwrap_or("");
        let size = p.child("size").map_or((0.0, 0.0), |s| {
            (s.num(0).unwrap_or(0.0), s.num(1).unwrap_or(0.0))
        });
        let (hw, hh) = (size.0 / 2.0, size.1 / 2.0);
        let number = p.str_arg(0).unwrap_or("");
        let label = format!("{reference}.{number}");
        if let Some(d) = p.child("drill") {
            // `(drill 0.8)` or `(drill oval 0.8 1.2)`: the largest number (conservative).
            let r = d
                .items()
                .iter()
                .skip(1)
                .filter_map(|x| x.text()?.parse::<f64>().ok())
                .fold(0.0, f64::max)
                / 2.0;
            if r > 0.0 {
                self.holes.push(Hole {
                    c,
                    r,
                    plated: kind == "thru_hole",
                });
            }
        }
        if kind == "np_thru_hole" {
            return;
        }
        let rr = |r: f64| Shape::RoundRect {
            c,
            hw,
            hh,
            r: r.min(hw).min(hh),
            rot,
        };
        let anchor = match shape_name {
            "circle" => rr(hw.max(hh)),
            "oval" => rr(hw.min(hh)),
            "roundrect" => {
                let ratio = p
                    .child("roundrect_rratio")
                    .and_then(|r| r.num(0))
                    .unwrap_or(0.25);
                rr(ratio * 2.0 * hw.min(hh))
            }
            "trapezoid" => {
                let d = p.child("rect_delta").map_or((0.0, 0.0), |d| {
                    (d.num(0).unwrap_or(0.0), d.num(1).unwrap_or(0.0))
                });
                Shape::RoundRect {
                    c,
                    hw: hw + d.1.abs() / 2.0,
                    hh: hh + d.0.abs() / 2.0,
                    r: 0.0,
                    rot,
                }
            }
            _ => rr(0.0),
        };
        let shape = if shape_name == "custom" {
            // Box of anchor and primitives (local, unrotated), conservative.
            let (mut lo, mut hi) = ((-hw, -hh), (hw, hh));
            if let Some(prims) = p.child("primitives") {
                for g in prims.items().iter().skip(1) {
                    let grow = Self::stroke(g) / 2.0;
                    if let Some((pts, _, _)) = Self::graphic(g, &|q| q) {
                        for q in pts {
                            lo = (lo.0.min(q.0 - grow), lo.1.min(q.1 - grow));
                            hi = (hi.0.max(q.0 + grow), hi.1.max(q.1 + grow));
                        }
                    }
                }
            }
            let mid = geom::rotate(((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0), rot);
            Shape::RoundRect {
                c: (c.0 + mid.0, c.1 + mid.1),
                hw: (hi.0 - lo.0) / 2.0,
                hh: (hi.1 - lo.1) / 2.0,
                r: 0.0,
                rot,
            }
        } else {
            anchor.clone()
        };
        let layers = self.layer_mask(&layer_names(p));
        if layers == 0 {
            return;
        }
        let net = self.net(net_name(p));
        let clearance = p
            .child("clearance")
            .and_then(|c| c.num(0))
            .unwrap_or(fp_clearance);
        self.items.push(Item {
            net,
            layers,
            shape,
            core: anchor,
            clearance,
            kind: Kind::Pad,
            label,
        });
    }
}

/// Most copper layers of a board (bit k of a `u64` layer mask = copper layer k).
const MAX_COPPER: usize = 63;

/// Build the problem from a parsed board, its rules and the layer modes (`blocked` names).
/// `Err`: the reason of an invalid item (E1360 with [`board_error`]).
pub fn build(root: &Sx, rules: Rules, blocked: &[String]) -> Result<Problem, String> {
    let mut copper: Vec<String> = root
        .child("layers")
        .map(|ls| {
            ls.items()
                .iter()
                .skip(1)
                .filter_map(|l| {
                    let it = l.items();
                    let name = it.get(1).and_then(Sx::text)?;
                    let kind = it.get(2).and_then(Sx::text)?;
                    matches!(kind, "signal" | "power" | "mixed" | "jumper").then(|| name.to_owned())
                })
                .collect()
        })
        .unwrap_or_default();
    // Layer masks are `u64`; 63 keeps the through-via mask `(1 << n) - 1` in range
    // (LoHuWiKa#139). KiCad allows 32.
    if copper.len() > MAX_COPPER {
        return Err(format!(
            "{} copper layers; at most {MAX_COPPER} are supported",
            copper.len()
        ));
    }
    copper.sort_by_key(|n| layer_rank(n));
    let mut b = Builder {
        copper,
        nets: BTreeMap::new(),
        net_list: Vec::new(),
        items: Vec::new(),
        holes: Vec::new(),
        keepouts: Vec::new(),
        zones: Vec::new(),
        edges: Vec::new(),
        warnings: Vec::new(),
        _root: root,
    };
    for item in root.items().iter().skip(1) {
        match item.head() {
            Some("footprint") => b.footprint(item),
            Some("segment") | Some("arc") => {
                let (Some(s), Some(e)) = (item.point("start"), item.point("end")) else {
                    continue;
                };
                let pts = match item.point("mid") {
                    Some(m) if item.head() == Some("arc") => arc_points(s, m, e, 16),
                    _ => vec![s, e],
                };
                let w = item.child("width").and_then(|w| w.num(0)).unwrap_or(0.0);
                let layers = b.layer_mask(&layer_names(item));
                let net = b.net(net_name(item));
                let start = b.items.len();
                b.push_segments(&pts, false, w / 2.0, net, layers);
                for it in &mut b.items[start..] {
                    it.kind = Kind::Track;
                }
            }
            Some("via") => {
                let Some(c) = item.point("at") else { continue };
                let size = item.child("size").and_then(|s| s.num(0)).unwrap_or(0.0);
                let drill = item.child("drill").and_then(|s| s.num(0)).unwrap_or(0.0);
                // Blind and buried vias: their layer pair; through vias: all layers.
                let names = layer_names(item);
                let mut layers = b.layer_mask(&names);
                if names.len() == 2 && (item.has_atom("blind") || item.has_atom("buried")) {
                    if layers == 0 {
                        // LoHuWiKa#126: mask 0 underflowed `63 - leading_zeros` below.
                        return Err(format!(
                            "via at ({}, {}): layers '{}', '{}' are not copper layers",
                            c.0, c.1, names[0], names[1]
                        ));
                    }
                    let (lo, hi) = (layers.trailing_zeros(), 63 - layers.leading_zeros());
                    layers = (lo..=hi).fold(0, |m, k| m | (1 << k));
                } else {
                    layers = (1u64 << b.copper.len()) - 1;
                }
                let net = b.net(net_name(item));
                let shape = Shape::disc(c, size / 2.0);
                b.items.push(Item {
                    net,
                    layers,
                    core: shape.clone(),
                    shape,
                    clearance: 0.0,
                    kind: Kind::Via,
                    label: String::new(),
                });
                b.holes.push(Hole {
                    c,
                    r: drill / 2.0,
                    plated: true,
                });
            }
            Some("zone") => {
                let pts = zone_outline(item);
                if pts.len() < 3 {
                    continue;
                }
                let names = layer_names(item);
                if let Some(k) = item.child("keepout") {
                    let no = |what: &str| {
                        k.child(what).and_then(|c| c.str_arg(0)) == Some("not_allowed")
                    };
                    let (tracks, vias) = (no("tracks"), no("vias"));
                    if tracks || vias {
                        let layers = b.layer_mask(&names);
                        b.keepouts.push(Keepout {
                            layers,
                            pts,
                            tracks,
                            vias,
                        });
                    }
                } else if let Some(n) = net_name(item) {
                    b.zones.push((n, names, pts));
                }
            }
            Some(h) if h.starts_with("gr_") => b.add_graphic(item, &|p| p),
            _ => {}
        }
    }
    let layers: Vec<Layer> = b
        .copper
        .iter()
        .map(|n| Layer {
            name: n.clone(),
            route: !blocked.contains(n),
        })
        .collect();
    let mut zones = Vec::new();
    for (name, names, pts) in std::mem::take(&mut b.zones) {
        let net = b.net(Some(name));
        let mask = b.layer_mask(&names);
        for (k, l) in layers.iter().enumerate() {
            if mask & (1 << k) != 0 && !l.route {
                if let Some(net) = net {
                    zones.push(Zone {
                        net,
                        layer: k,
                        pts: pts.clone(),
                    });
                }
            }
        }
    }
    let mut lo = (f64::INFINITY, f64::INFINITY);
    let mut hi = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    for (a, c) in &b.edges {
        for p in [a, c] {
            lo = (lo.0.min(p.0), lo.1.min(p.1));
            hi = (hi.0.max(p.0), hi.1.max(p.1));
        }
    }
    if b.edges.is_empty() {
        // No outline: box of all items plus 1 mm.
        for it in &b.items {
            let (l, h) = it.shape.bbox();
            lo = (lo.0.min(l.0 - 1.0), lo.1.min(l.1 - 1.0));
            hi = (hi.0.max(h.0 + 1.0), hi.1.max(h.1 + 1.0));
        }
        b.warnings
            .push("board has no Edge.Cuts outline; routing inside the box of all items".to_owned());
    }
    if !lo.0.is_finite() {
        lo = (0.0, 0.0);
        hi = (1.0, 1.0);
    }
    let mut nets: Vec<Net> = b
        .net_list
        .iter()
        .map(|n| Net {
            name: n.clone(),
            rule: rules.for_net(n),
            items: Vec::new(),
        })
        .collect();
    for (k, it) in b.items.iter().enumerate() {
        if let Some(n) = it.net {
            if it.kind != Kind::Graphic {
                nets[n].items.push(k);
            }
        }
    }
    let mut warnings = rules.warnings.clone();
    warnings.append(&mut b.warnings);
    Ok(Problem {
        pairs: Vec::new(),
        layers,
        nets,
        items: b.items,
        holes: b.holes,
        keepouts: b.keepouts,
        zones,
        edges: b.edges,
        bbox: (lo, hi),
        rules,
        warnings,
    })
}

impl Problem {
    pub fn net_index(&self, name: &str) -> Option<usize> {
        self.nets.iter().position(|n| n.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn built(items: &str, blocked: &[&str]) -> Problem {
        let text = format!(
            "(kicad_pcb (layers (0 \"F.Cu\" signal) (1 \"In1.Cu\" power) (31 \"B.Cu\" signal) \
             (44 \"Edge.Cuts\" user)) {items})"
        );
        let root = sexpr::parse(&text).expect("parse");
        let blocked: Vec<String> = blocked.iter().map(|s| (*s).to_owned()).collect();
        build(&root, Rules::default(), &blocked).expect("build")
    }

    fn close(a: Pt, b: Pt) -> bool {
        geom::dist(a, b) < 1e-9
    }

    #[test]
    fn an_arc_goes_through_its_middle_point_in_both_directions() {
        // Unit half circle from (1, 0) to (-1, 0), over the top and over the bottom.
        for side in [1.0, -1.0] {
            let p = arc_points((1.0, 0.0), (0.0, side), (-1.0, 0.0), 4);
            assert_eq!(p.len(), 5, "{side}");
            assert!(close(p[2], (0.0, side)), "{side}: {p:?}");
            assert!(close(p[4], (-1.0, 0.0)), "{side}: {p:?}");
        }
    }

    #[test]
    fn three_points_on_a_line_are_no_arc() {
        let p = arc_points((0.0, 0.0), (1.0, 0.0), (2.0, 0.0), 8);
        assert_eq!(p, [(0.0, 0.0), (1.0, 0.0), (2.0, 0.0)]);
    }

    #[test]
    fn copper_layers_sort_from_front_to_back() {
        let mut names = ["B.Cu", "In10.Cu", "F.Cu", "In2.Cu"];
        names.sort_by_key(|n| layer_rank(n));
        assert_eq!(names, ["F.Cu", "In2.Cu", "In10.Cu", "B.Cu"]);
    }

    #[test]
    fn layer_wildcards_select_their_bits() {
        let copper = ["F.Cu", "In1.Cu", "B.Cu"];
        for (name, mask) in [
            ("*.Cu", 0b111),
            ("F&B.Cu", 0b101),
            ("In1.Cu", 0b010),
            ("F.Mask", 0),
        ] {
            let got = layer_mask(copper.into_iter(), &[name.to_owned()]);
            assert_eq!(got, mask, "{name}");
        }
    }

    #[test]
    fn net_and_layer_names_of_an_item() {
        let item = |t: &str| sexpr::parse(t).expect("parse");
        let x = item("(segment (layer \"F.Cu\") (net 3 \"A\"))");
        assert_eq!(net_name(&x).as_deref(), Some("A"));
        assert_eq!(layer_names(&x), ["F.Cu"]);
        for none in ["(segment)", "(segment (net 0 \"\"))", "(segment (net 0))"] {
            assert_eq!(net_name(&item(none)), None, "{none}");
        }
        assert!(layer_names(&item("(segment)")).is_empty());
    }

    #[test]
    fn a_board_without_outline_gets_the_box_of_its_items_plus_1_mm() {
        // Via of size 0.6 at (5, 5): copper 4.7..5.3, box 3.7..6.3.
        let p = built("(via (at 5 5) (size 0.6) (drill 0.3) (net \"A\"))", &[]);
        assert!(close(p.bbox.0, (3.7, 3.7)) && close(p.bbox.1, (6.3, 6.3)));
        assert_eq!(
            p.warnings,
            ["board has no Edge.Cuts outline; routing inside the box of all items"]
        );
    }

    #[test]
    fn an_empty_board_gets_a_unit_box() {
        let p = built("", &[]);
        assert_eq!(p.bbox, ((0.0, 0.0), (1.0, 1.0)));
        assert!(p.nets.is_empty() && p.items.is_empty());
    }

    #[test]
    fn a_zone_counts_only_on_a_blocked_layer() {
        let zone = "(zone (net \"GND\") (layer \"In1.Cu\") \
                    (polygon (pts (xy 0 0) (xy 4 0) (xy 4 4))))";
        assert!(built(zone, &[]).zones.is_empty());
        let p = built(zone, &["In1.Cu"]);
        assert_eq!(p.zones.len(), 1);
        assert_eq!((p.zones[0].net, p.zones[0].layer), (0, 1));
        assert!(!p.layers[1].route);
    }

    #[test]
    fn a_rule_area_that_allows_everything_is_no_keepout() {
        let area = |tracks: &str| {
            let text = format!(
                "(zone (layer \"F.Cu\") (keepout (tracks {tracks}) (vias allowed)) \
                 (polygon (pts (xy 0 0) (xy 4 0) (xy 4 4))))"
            );
            built(&text, &[]).keepouts
        };
        assert!(area("allowed").is_empty());
        let k = area("not_allowed");
        assert_eq!((k[0].layers, k[0].tracks, k[0].vias), (1, true, false));
    }

    #[test]
    fn only_a_blind_or_buried_via_stops_at_its_layer_pair() {
        let mask = |kind: &str, from: &str, to: &str| {
            let text = format!(
                "(kicad_pcb (layers (0 \"F.Cu\" signal) (1 \"In1.Cu\" signal) \
                 (2 \"In2.Cu\" signal) (31 \"B.Cu\" signal)) (via {kind} (at 1 1) (size 0.6) \
                 (drill 0.3) (layers \"{from}\" \"{to}\") (net \"A\")))"
            );
            let root = sexpr::parse(&text).expect("parse");
            build(&root, Rules::default(), &[]).expect("build").items[0].layers
        };
        // Bit 0 is the front; the layers between the pair belong to the via.
        assert_eq!(mask("blind", "F.Cu", "In2.Cu"), 0b0111);
        assert_eq!(mask("buried", "In1.Cu", "In2.Cu"), 0b0110);
        assert_eq!(mask("", "F.Cu", "In2.Cu"), 0b1111);
    }

    #[test]
    fn a_drill_gives_a_hole_of_half_its_largest_size() {
        let radii = |drill: &str| {
            let text = format!(
                "(footprint \"p\" (at 1 1) (pad \"1\" thru_hole oval (at 0 0) (size 2 2) \
                 {drill} (layers \"*.Cu\") (net \"A\")))"
            );
            let holes = built(&text, &[]).holes;
            holes.iter().map(|h| h.r).collect::<Vec<_>>()
        };
        assert_eq!(radii("(drill oval 1.2 0.8)"), [0.6]);
        assert_eq!(radii("(drill oval 0.8 1.2)"), [0.6]);
        assert!(radii("(drill 0)").is_empty());
    }

    #[test]
    fn a_zone_outline_needs_complete_points() {
        let pts = |t: &str| zone_outline(&sexpr::parse(t).expect("parse"));
        assert_eq!(
            pts("(zone (polygon (pts (xy 1 2) (xy 3) (arc (start 0 0)) (xy 4 5))))"),
            [(1.0, 2.0), (4.0, 5.0)]
        );
        assert!(pts("(zone)").is_empty());
    }
}
