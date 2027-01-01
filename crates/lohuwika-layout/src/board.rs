// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Board model and reader for `.kicad_pcb` of KiCad 10 (R1). Units mm. Unknown tokens are
//! skipped.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::geom::{self, BBox, Pt};
use crate::sexpr::{self, Sx};
use crate::LayoutError;

/// Oldest accepted file format version. KiCad 9.0 writes 20241229, KiCad 10.0.8 writes
/// 20260206 (checked 2026-12-09 with `pcbnew` 10.0.8); KiCad 10 development files start in 2025.
pub const MIN_VERSION: i64 = 20_250_000;

/// Footprint side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Front,
    Back,
}

impl Side {
    pub fn as_str(self) -> &'static str {
        match self {
            Side::Front => "front",
            Side::Back => "back",
        }
    }
}

/// A layer of the `(layers ...)` table.
#[derive(Clone, Debug, PartialEq)]
pub struct Layer {
    pub name: String,
    /// `signal`, `power`, `mixed`, `jumper` (copper) or `user`.
    pub kind: String,
    /// Copper thickness from the stackup, if given.
    pub thickness_mm: Option<f64>,
}

impl Layer {
    pub fn is_copper(&self) -> bool {
        matches!(self.kind.as_str(), "signal" | "power" | "mixed" | "jumper")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pad {
    /// Pad number; empty for unnamed (mechanical) pads.
    pub number: String,
    pub net: Option<String>,
    /// `smd`, `thru_hole`, `np_thru_hole`, `connect`.
    pub kind: String,
    /// `circle`, `rect`, `oval`, `roundrect`, `trapezoid`, `custom`.
    pub shape: String,
    pub size: (f64, f64),
    /// Absolute position on the board.
    pub pos: Pt,
    /// Absolute orientation in degrees.
    pub rotation: f64,
    pub layers: Vec<String>,
    pub drill: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Footprint {
    pub reference: String,
    /// `(property "Value" ..)`; empty without one.
    pub value: String,
    pub lib_id: String,
    pub pos: Pt,
    pub rotation: f64,
    pub side: Side,
    pub pads: Vec<Pad>,
    /// Pad numbers that a net tie connects, per `(net_tie_pad_groups "1, 2" ..)`.
    pub net_ties: Vec<Vec<String>>,
}

impl Pad {
    /// Corners of the box `size` around the pad, turned with it.
    pub fn corners(&self) -> [Pt; 4] {
        let (w, h) = (self.size.0 / 2.0, self.size.1 / 2.0);
        [(-w, -h), (w, -h), (w, h), (-w, h)].map(|p| geom::to_board(p, self.pos, self.rotation))
    }

    /// Whether the pad has copper on `layer`: `F.Cu`, or a pattern like `*.Cu` and `F&B.Cu`.
    pub fn on_layer(&self, layer: &str) -> bool {
        self.layers.iter().any(|l| match l.as_str() {
            "*.Cu" => layer.ends_with(".Cu"),
            "F&B.Cu" => layer == "F.Cu" || layer == "B.Cu",
            l => l == layer,
        })
    }

    /// Whether the pad has copper at all (not only paste, mask or a hole).
    pub fn is_copper(&self) -> bool {
        self.kind != "np_thru_hole" && self.layers.iter().any(|l| l.ends_with(".Cu"))
    }
}

/// A straight track or an arc track.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub start: Pt,
    pub end: Pt,
    pub mid: Option<Pt>,
    pub width: f64,
    pub layer: String,
    pub net: Option<String>,
}

impl Track {
    pub fn length(&self) -> f64 {
        match self.mid {
            Some(m) => geom::arc_length(self.start, m, self.end),
            None => geom::dist(self.start, self.end),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Via {
    pub pos: Pt,
    pub size: f64,
    pub drill: f64,
    pub layers: Vec<String>,
    pub net: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub net: Option<String>,
    pub layers: Vec<String>,
    /// Outline corners; arc corners are approximated by their start, mid and end point.
    pub outline: Vec<Pt>,
    /// Keepout / rule area instead of a copper zone.
    pub rule_area: bool,
    /// Copper as KiCad filled it: `(filled_polygon (layer ..) (pts ..))`, per layer. Empty
    /// when the zone was never filled (LoHuWiKa#036 then uses the outline).
    pub fills: Vec<(String, Vec<Pt>)>,
}

/// A layer of the `(stackup ...)` table, copper or not.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StackLayer {
    pub name: String,
    /// `copper`, `core`, `prepreg`, ...
    pub kind: String,
    /// Thickness in mm and relative permittivity of each sublayer, from top to bottom.
    pub parts: Vec<(Option<f64>, Option<f64>)>,
}

/// Everything 032 reads from a board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Board {
    pub version: i64,
    pub layers: Vec<Layer>,
    /// Board thickness from `(general (thickness ..))`.
    pub thickness_mm: Option<f64>,
    /// From top to bottom; empty without `(stackup ...)`.
    pub stackup: Vec<StackLayer>,
    pub footprints: Vec<Footprint>,
    pub tracks: Vec<Track>,
    pub vias: Vec<Via>,
    pub zones: Vec<Zone>,
    /// Box of all `Edge.Cuts` shapes (centre lines, without line width); `None`: no outline.
    pub outline: Option<BBox>,
}

impl Board {
    /// Thickness in mm; 1.6 mm when the file has none above 0 (LoHuWiKa#372).
    pub fn height_mm(&self) -> f64 {
        let given = self.thickness_mm.filter(|t| *t > 0.0);
        given.unwrap_or(crate::dc::DEFAULT_BOARD_MM)
    }

    pub fn copper_layers(&self) -> impl Iterator<Item = &Layer> {
        self.layers.iter().filter(|l| l.is_copper())
    }

    /// All net names in use (pads, tracks, vias, zones), sorted.
    pub fn nets(&self) -> BTreeSet<&str> {
        let mut s = BTreeSet::new();
        let pads = self
            .footprints
            .iter()
            .flat_map(|f| &f.pads)
            .filter_map(|p| p.net.as_deref());
        s.extend(pads);
        s.extend(self.tracks.iter().filter_map(|t| t.net.as_deref()));
        s.extend(self.vias.iter().filter_map(|v| v.net.as_deref()));
        s.extend(self.zones.iter().filter_map(|z| z.net.as_deref()));
        s
    }

    pub fn footprint(&self, reference: &str) -> Option<&Footprint> {
        self.footprints.iter().find(|f| f.reference == reference)
    }

    /// Pad by `REF.PAD` (R4). The pad number may contain dots; the ref may not.
    pub fn pad(&self, address: &str) -> Option<(&Footprint, &Pad)> {
        let (r, n) = address.split_once('.')?;
        let fp = self.footprint(r)?;
        fp.pads.iter().find(|p| p.number == n).map(|p| (fp, p))
    }

    /// Pads per net name.
    pub fn pads_by_net(&self) -> BTreeMap<&str, Vec<(&Footprint, &Pad)>> {
        let mut m: BTreeMap<&str, Vec<(&Footprint, &Pad)>> = BTreeMap::new();
        for f in &self.footprints {
            for p in &f.pads {
                if let Some(n) = p.net.as_deref() {
                    m.entry(n).or_default().push((f, p));
                }
            }
        }
        m
    }
}

/// Read and check a board file (E0700, E0701).
pub fn read(path: &Path) -> Result<(Board, Vec<u8>), LayoutError> {
    let bytes = std::fs::read(path).map_err(|e| {
        LayoutError::input(
            "E0700",
            format!("cannot read board '{}': {e}", path.display()),
        )
    })?;
    let board = parse(&bytes, path)?;
    Ok((board, bytes))
}

/// The board in `bytes`, the content of the file `path` (E0701).
pub fn parse(bytes: &[u8], path: &Path) -> Result<Board, LayoutError> {
    let text = String::from_utf8_lossy(bytes);
    let not_board = |why: String| {
        LayoutError::input(
            "E0701",
            format!("'{}' is not a KiCad 10 board ({why})", path.display()),
        )
    };
    let root = sexpr::parse(&text).map_err(not_board)?;
    if root.head() != Some("kicad_pcb") {
        return Err(not_board("version none".to_owned()));
    }
    let version = root
        .child("version")
        .and_then(|v| v.str_arg(0))
        .and_then(|v| v.parse::<i64>().ok());
    match version {
        Some(v) if v >= MIN_VERSION => Ok(parse_board(&root, v)),
        Some(v) => Err(not_board(format!("version {v}"))),
        None => Err(not_board("version none".to_owned())),
    }
}

/// Net of an item: `(net "name")` (KiCad 10); empty name = no net.
fn net_of(item: &Sx) -> Option<String> {
    let n = item.child("net")?;
    let name = n.items().iter().skip(1).rev().find_map(|x| match x {
        Sx::Str(s) => Some(s.clone()),
        _ => None,
    })?;
    (!name.is_empty()).then_some(name)
}

fn layers_of(item: &Sx) -> Vec<String> {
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

fn layer_of(item: &Sx) -> Option<&str> {
    item.child("layer").and_then(|l| l.str_arg(0))
}

/// A `segment` (`mid` `None`) or `arc` track: width, layer and net of `item`.
fn track(item: &Sx, start: Pt, end: Pt, mid: Option<Pt>) -> Track {
    Track {
        start,
        end,
        mid,
        width: item.child("width").and_then(|w| w.num(0)).unwrap_or(0.0),
        layer: layer_of(item).unwrap_or("").to_owned(),
        net: net_of(item),
    }
}

/// A layer of the stack-up. `addsublayer` stands in front of each further sublayer.
fn stack_layer(l: &Sx) -> StackLayer {
    let mut parts = vec![(None, None)];
    for item in l.items().iter().skip(1) {
        if item.text() == Some("addsublayer") {
            parts.push((None, None));
        }
        let part = parts.last_mut();
        match (item.head(), part) {
            (Some("thickness"), Some(p)) => p.0 = item.num(0),
            (Some("epsilon_r"), Some(p)) => p.1 = item.num(0),
            _ => {}
        }
    }
    StackLayer {
        name: l.str_arg(0).unwrap_or("").to_owned(),
        kind: l
            .child("type")
            .and_then(|t| t.str_arg(0))
            .unwrap_or("")
            .to_owned(),
        parts,
    }
}

fn parse_board(root: &Sx, version: i64) -> Board {
    let mut b = Board {
        version,
        thickness_mm: root
            .child("general")
            .and_then(|g| g.child("thickness"))
            .and_then(|t| t.num(0)),
        ..Board::default()
    };
    let mut copper_thickness: BTreeMap<String, f64> = BTreeMap::new();
    if let Some(stack) = root.child("setup").and_then(|s| s.child("stackup")) {
        for l in stack.children("layer") {
            b.stackup.push(stack_layer(l));
            if let (Some(name), Some(t)) =
                (l.str_arg(0), l.child("thickness").and_then(|t| t.num(0)))
            {
                copper_thickness.insert(name.to_owned(), t);
            }
        }
    }
    if let Some(layers) = root.child("layers") {
        for l in layers.items().iter().skip(1) {
            let items = l.items();
            if let (Some(name), Some(kind)) = (
                items.get(1).and_then(Sx::text),
                items.get(2).and_then(Sx::text),
            ) {
                b.layers.push(Layer {
                    name: name.to_owned(),
                    kind: kind.to_owned(),
                    thickness_mm: copper_thickness.get(name).copied(),
                });
            }
        }
    }
    let mut outline: Option<BBox> = None;
    for item in root.items().iter().skip(1) {
        match item.head() {
            Some("footprint") | Some("module") => {
                if let Some(fp) = parse_footprint(item, &mut outline) {
                    b.footprints.push(fp);
                }
            }
            Some("segment") => {
                if let (Some(start), Some(end)) = (item.point("start"), item.point("end")) {
                    b.tracks.push(track(item, start, end, None));
                }
            }
            Some("arc") => {
                if let (Some(start), Some(mid), Some(end)) =
                    (item.point("start"), item.point("mid"), item.point("end"))
                {
                    b.tracks.push(track(item, start, end, Some(mid)));
                }
            }
            Some("via") => {
                if let Some(pos) = item.point("at") {
                    b.vias.push(Via {
                        pos,
                        size: item.child("size").and_then(|s| s.num(0)).unwrap_or(0.0),
                        drill: item.child("drill").and_then(|s| s.num(0)).unwrap_or(0.0),
                        layers: layers_of(item),
                        net: net_of(item),
                    });
                }
            }
            Some("zone") => b.zones.push(parse_zone(item)),
            Some(h) if h.starts_with("gr_") && layer_of(item) == Some("Edge.Cuts") => {
                add_edge(&mut outline, item, &|p| p);
            }
            _ => {}
        }
    }
    b.outline = outline;
    b
}

fn parse_footprint(item: &Sx, outline: &mut Option<BBox>) -> Option<Footprint> {
    let at = item.child("at")?;
    let pos = (at.num(0)?, at.num(1)?);
    let rotation = at.num(2).unwrap_or(0.0);
    let side = if layer_of(item) == Some("B.Cu") {
        Side::Back
    } else {
        Side::Front
    };
    let property = |name: &str| {
        item.children("property")
            .find(|p| p.str_arg(0) == Some(name))
            .and_then(|p| p.str_arg(1))
    };
    let reference = property("Reference")
        .or_else(|| {
            item.children("fp_text")
                .find(|t| t.str_arg(0) == Some("reference"))
                .and_then(|t| t.str_arg(1))
        })
        .unwrap_or("")
        .to_owned();
    let mut pads = Vec::new();
    for p in item.children("pad") {
        let Some(pat) = p.child("at") else { continue };
        let local = (pat.num(0).unwrap_or(0.0), pat.num(1).unwrap_or(0.0));
        let size = p.child("size").map_or((0.0, 0.0), |s| {
            (s.num(0).unwrap_or(0.0), s.num(1).unwrap_or(0.0))
        });
        let drill = p.child("drill").and_then(|d| {
            // `(drill 0.8)` or `(drill oval 0.8 1.2)`: the first number.
            d.items()
                .iter()
                .skip(1)
                .find_map(|x| x.text()?.parse::<f64>().ok())
        });
        pads.push(Pad {
            number: p.str_arg(0).unwrap_or("").to_owned(),
            net: net_of(p),
            kind: p.str_arg(1).unwrap_or("").to_owned(),
            shape: p.str_arg(2).unwrap_or("").to_owned(),
            size,
            pos: geom::to_board(local, pos, rotation),
            rotation: pat.num(2).unwrap_or(rotation),
            layers: layers_of(p),
            drill,
        });
    }
    for g in item.items().iter().skip(1) {
        if g.head().is_some_and(|h| h.starts_with("fp_")) && layer_of(g) == Some("Edge.Cuts") {
            add_edge(outline, g, &|p| geom::to_board(p, pos, rotation));
        }
    }
    let net_ties = item.child("net_tie_pad_groups").map_or(Vec::new(), |g| {
        let groups = g.items().iter().skip(1).filter_map(Sx::text);
        groups
            .map(|g| g.split(',').map(|n| n.trim().to_owned()).collect())
            .collect()
    });
    Some(Footprint {
        reference,
        value: property("Value").unwrap_or("").to_owned(),
        lib_id: item.str_arg(0).unwrap_or("").to_owned(),
        pos,
        rotation,
        side,
        pads,
        net_ties,
    })
}

fn parse_zone(item: &Sx) -> Zone {
    let mut outline = Vec::new();
    if let Some(pts) = item.child("polygon").and_then(|p| p.child("pts")) {
        for x in pts.items().iter().skip(1) {
            match x.head() {
                Some("xy") => {
                    if let (Some(a), Some(b)) = (x.num(0), x.num(1)) {
                        outline.push((a, b));
                    }
                }
                Some("arc") => {
                    for k in ["start", "mid", "end"] {
                        if let Some(p) = x.point(k) {
                            outline.push(p);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let fills = item
        .children("filled_polygon")
        .filter_map(|f| {
            let layer = layer_of(f)?.to_owned();
            let pts = f
                .child("pts")?
                .children("xy")
                .filter_map(|x| Some((x.num(0)?, x.num(1)?)))
                .collect::<Vec<Pt>>();
            (pts.len() >= 3).then_some((layer, pts))
        })
        .collect();
    Zone {
        net: net_of(item),
        layers: layers_of(item),
        outline,
        rule_area: item.child("keepout").is_some() || item.child("rule_area").is_some(),
        fills,
    }
}

/// Add one `Edge.Cuts` shape to the outline box. `map`: local to board coordinates.
fn add_edge(outline: &mut Option<BBox>, g: &Sx, map: &dyn Fn(Pt) -> Pt) {
    let head = g.head().unwrap_or("");
    let kind = head.trim_start_matches("gr_").trim_start_matches("fp_");
    let mut b: Option<BBox> = None;
    let mut add = |p: Pt| match &mut b {
        Some(bb) => bb.add(p),
        None => b = Some(BBox::of(p)),
    };
    match kind {
        "line" => {
            if let (Some(s), Some(e)) = (g.point("start"), g.point("end")) {
                add(map(s));
                add(map(e));
            }
        }
        "rect" => {
            if let (Some(s), Some(e)) = (g.point("start"), g.point("end")) {
                for p in [s, (e.0, s.1), e, (s.0, e.1)] {
                    add(map(p));
                }
            }
        }
        "arc" => {
            if let (Some(s), Some(m), Some(e)) = (g.point("start"), g.point("mid"), g.point("end"))
            {
                let ab = geom::arc_bbox(map(s), map(m), map(e));
                add(ab.min);
                add(ab.max);
            }
        }
        "circle" => {
            if let (Some(c), Some(e)) = (g.point("center"), g.point("end")) {
                let (c, r) = (map(c), geom::dist(c, e));
                add((c.0 - r, c.1 - r));
                add((c.0 + r, c.1 + r));
            }
        }
        "poly" | "curve" => {
            if let Some(pts) = g.child("pts") {
                for x in pts.children("xy") {
                    if let (Some(a), Some(c)) = (x.num(0), x.num(1)) {
                        add(map((a, c)));
                    }
                }
            }
        }
        _ => {}
    }
    if let Some(bb) = b {
        match outline {
            Some(o) => o.merge(&bb),
            None => *outline = Some(bb),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn board(body: &str) -> Board {
        let text = format!("(kicad_pcb (version {MIN_VERSION}) {body})");
        parse(text.as_bytes(), Path::new("b")).expect("valid")
    }

    fn pad(kind: &str, layers: &[&str]) -> Pad {
        Pad {
            number: "1".to_owned(),
            net: None,
            kind: kind.to_owned(),
            shape: "rect".to_owned(),
            size: (1.0, 1.0),
            pos: (0.0, 0.0),
            rotation: 0.0,
            layers: layers.iter().map(|l| (*l).to_owned()).collect(),
            drill: None,
        }
    }

    #[test]
    fn the_first_version_before_the_oldest_accepted_one_is_refused() {
        assert_eq!(board("").version, MIN_VERSION);
        let text = format!("(kicad_pcb (version {}))", MIN_VERSION - 1);
        let e = parse(text.as_bytes(), Path::new("b")).expect_err("refused");
        let want = "'b' is not a KiCad 10 board (version 20249999)";
        assert_eq!((e.code, e.message.as_str()), ("E0701", want));
    }

    #[test]
    fn a_layer_pattern_covers_its_copper_layers_only() {
        for (pattern, layer, on) in [
            ("*.Cu", "In1.Cu", true),
            ("*.Cu", "F.Mask", false),
            ("F&B.Cu", "B.Cu", true),
            ("F&B.Cu", "In1.Cu", false),
            ("F.Cu", "B.Cu", false),
        ] {
            let p = pad("smd", &[pattern]);
            assert_eq!(p.on_layer(layer), on, "{pattern} {layer}");
        }
    }

    #[test]
    fn a_hole_without_plating_or_a_paste_pad_is_no_copper() {
        assert!(pad("smd", &["F.Cu", "F.Paste"]).is_copper());
        assert!(!pad("np_thru_hole", &["*.Cu"]).is_copper());
        assert!(!pad("smd", &["F.Paste"]).is_copper());
    }

    #[test]
    fn a_pad_address_splits_at_its_first_dot() {
        let b = board(
            "(footprint \"x\" (at 0 0) (property \"Reference\" \"U1\") \
             (pad \"A.1\" smd rect (at 0 0) (size 1 1) (net \"\")))",
        );
        assert_eq!(b.pad("U1.A.1").map(|p| p.1.number.as_str()), Some("A.1"));
        assert!(b.pad("U1.A").is_none());
        assert!(b.pad("U1").is_none());
        // The empty net name stands for no net.
        assert!(b.nets().is_empty());
    }

    #[test]
    fn a_board_thickness_of_zero_or_none_gives_the_default() {
        for body in ["", "(general (thickness 0))", "(general (thickness -1))"] {
            assert_eq!(board(body).height_mm(), 1.6, "{body}");
        }
        assert_eq!(board("(general (thickness 0.8))").height_mm(), 0.8);
    }

    #[test]
    fn a_circle_and_a_footprint_edge_widen_the_outline() {
        // Circle: centre (10, 10), radius 5 -> 5..15. Footprint at (20, 0) turned 90°:
        // the local point (0, 2) is at (22, 0), (0, 0) at (20, 0).
        let b = board(
            "(gr_circle (center 10 10) (end 13 14) (layer \"Edge.Cuts\")) \
             (footprint \"x\" (at 20 0 90) \
             (fp_line (start 0 0) (end 0 2) (layer \"Edge.Cuts\")))",
        );
        let o = b.outline.expect("valid");
        // 1e-12: rounding of cos 90°.
        for (got, want) in [
            (o.min.0, 5.0),
            (o.min.1, 0.0),
            (o.max.0, 22.0),
            (o.max.1, 15.0),
        ] {
            assert!((got - want).abs() < 1e-12, "{got} {want}");
        }
    }

    #[test]
    fn a_shape_on_another_layer_gives_no_outline() {
        let b = board("(gr_rect (start 0 0) (end 1 1) (layer \"F.SilkS\"))");
        assert_eq!(b.outline, None);
    }

    #[test]
    fn a_filled_polygon_of_two_points_is_dropped() {
        let fill = |pts: &str| {
            let b = board(&format!(
                "(zone (layers \"F.Cu\") (filled_polygon (layer \"F.Cu\") (pts {pts})))"
            ));
            b.zones[0].fills.len()
        };
        assert_eq!(fill("(xy 0 0) (xy 1 0)"), 0);
        assert_eq!(fill("(xy 0 0) (xy 1 0) (xy 0 1)"), 1);
    }
}
