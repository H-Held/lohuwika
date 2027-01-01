// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Board shape for the plate model (LoHuWiKa#103 R2): closed `Edge.Cuts` loops (outline and
//! cutouts), and per footprint the courtyard box and the `mass_g` property (R4).

use std::collections::BTreeMap;

use crate::geom::{self, BBox, Pt};
use crate::sexpr::Sx;
use crate::LayoutError;

/// Two end points closer than this (mm) are joined.
pub const JOIN_MM: f64 = 1e-3;
/// Largest angle step (degrees) when arcs and circles become polygons.
const ARC_STEP_DEG: f64 = 5.0;

/// Closed loops of `Edge.Cuts`: the largest is the outline, the others are cutouts.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    pub outline: Vec<Pt>,
    pub cutouts: Vec<Vec<Pt>>,
}

impl Shape {
    pub fn bbox(&self) -> BBox {
        let mut b = BBox::of(self.outline[0]);
        for p in &self.outline {
            b.add(*p);
        }
        b
    }

    /// Inside the outline and outside every cutout.
    pub fn contains(&self, p: Pt) -> bool {
        inside(&self.outline, p) && !self.cutouts.iter().any(|c| inside(c, p))
    }
}

/// Point in polygon (even-odd rule).
pub fn inside(poly: &[Pt], p: Pt) -> bool {
    let mut c = false;
    let n = poly.len();
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        if (a.1 > p.1) != (b.1 > p.1) {
            let x = a.0 + (p.1 - a.1) / (b.1 - a.1) * (b.0 - a.0);
            if p.0 < x {
                c = !c;
            }
        }
    }
    c
}

/// Per footprint (by reference): courtyard box and `mass_g` property.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extra {
    pub courtyard: Option<BBox>,
    /// Text of the `mass_g` property (number check by the caller).
    pub mass_g: Option<String>,
}

/// Board shape and footprint extras from the parsed file.
pub fn read(root: &Sx) -> Result<(Shape, BTreeMap<String, Extra>), LayoutError> {
    let mut open: Vec<Vec<Pt>> = Vec::new();
    let mut closed: Vec<Vec<Pt>> = Vec::new();
    let mut extras = BTreeMap::new();
    for item in root.items().iter().skip(1) {
        match item.head() {
            Some("footprint") | Some("module") => {
                let Some(at) = item.child("at") else { continue };
                let (Some(x), Some(y)) = (at.num(0), at.num(1)) else {
                    continue;
                };
                let (pos, rot) = ((x, y), at.num(2).unwrap_or(0.0));
                let map = |p: Pt| geom::to_board(p, pos, rot);
                let mut extra = Extra::default();
                let mut reference = String::new();
                for p in item.children("property") {
                    match p.str_arg(0) {
                        Some("Reference") => reference = p.str_arg(1).unwrap_or("").to_owned(),
                        Some("mass_g") => extra.mass_g = p.str_arg(1).map(str::to_owned),
                        _ => {}
                    }
                }
                if reference.is_empty() {
                    if let Some(t) = item
                        .children("fp_text")
                        .find(|t| t.str_arg(0) == Some("reference"))
                    {
                        reference = t.str_arg(1).unwrap_or("").to_owned();
                    }
                }
                for g in item.items().iter().skip(1) {
                    if !g.head().is_some_and(|h| h.starts_with("fp_")) {
                        continue;
                    }
                    match layer(g) {
                        Some("Edge.Cuts") => shape(g, &map, &mut open, &mut closed),
                        Some("F.CrtYd") | Some("B.CrtYd") => {
                            let mut o = Vec::new();
                            let mut c = Vec::new();
                            shape(g, &map, &mut o, &mut c);
                            for p in o.iter().chain(&c).flatten() {
                                match &mut extra.courtyard {
                                    Some(b) => b.add(*p),
                                    None => extra.courtyard = Some(BBox::of(*p)),
                                }
                            }
                        }
                        _ => {}
                    }
                }
                extras.insert(reference, extra);
            }
            Some(h) if h.starts_with("gr_") && layer(item) == Some("Edge.Cuts") => {
                shape(item, &|p| p, &mut open, &mut closed);
            }
            _ => {}
        }
    }
    closed.extend(chain(open)?);
    if closed.is_empty() {
        return Err(LayoutError::input(
            "E1330",
            "board has no outline on Edge.Cuts".to_owned(),
        ));
    }
    let k = (0..closed.len())
        .max_by(|&a, &b| geom::polygon_area(&closed[a]).total_cmp(&geom::polygon_area(&closed[b])))
        .unwrap_or(0);
    let outline = closed.remove(k);
    Ok((
        Shape {
            outline,
            cutouts: closed,
        },
        extras,
    ))
}

pub(crate) fn layer(item: &Sx) -> Option<&str> {
    item.child("layer").and_then(|l| l.str_arg(0))
}

/// One `gr_*` / `fp_*` shape: open paths (line, arc) or closed loops (rect, circle, poly).
pub(crate) fn shape(
    g: &Sx,
    map: &dyn Fn(Pt) -> Pt,
    open: &mut Vec<Vec<Pt>>,
    closed: &mut Vec<Vec<Pt>>,
) {
    let head = g.head().unwrap_or("");
    let kind = head.trim_start_matches("gr_").trim_start_matches("fp_");
    match kind {
        "line" => {
            if let (Some(s), Some(e)) = (g.point("start"), g.point("end")) {
                open.push(vec![map(s), map(e)]);
            }
        }
        "arc" => {
            if let (Some(s), Some(m), Some(e)) = (g.point("start"), g.point("mid"), g.point("end"))
            {
                open.push(arc(map(s), map(m), map(e)));
            }
        }
        "rect" => {
            if let (Some(s), Some(e)) = (g.point("start"), g.point("end")) {
                closed.push([s, (e.0, s.1), e, (s.0, e.1)].map(map).to_vec());
            }
        }
        "circle" => {
            if let (Some(c), Some(e)) = (g.point("center"), g.point("end")) {
                let (c, r) = (map(c), geom::dist(c, e));
                let n = (360.0 / ARC_STEP_DEG) as usize;
                closed.push(
                    (0..n)
                        .map(|k| {
                            let a = (k as f64 / n as f64) * std::f64::consts::TAU;
                            (
                                c.0 + r * lohuwika_math::cos(a),
                                c.1 + r * lohuwika_math::sin(a),
                            )
                        })
                        .collect(),
                );
            }
        }
        "poly" => {
            if let Some(pts) = g.child("pts") {
                let p: Vec<Pt> = pts
                    .children("xy")
                    .filter_map(|x| Some(map((x.num(0)?, x.num(1)?))))
                    .collect();
                if p.len() >= 3 {
                    closed.push(p);
                }
            }
        }
        _ => {}
    }
}

/// Arc through start, mid, end as a polyline from start to end.
fn arc(s: Pt, m: Pt, e: Pt) -> Vec<Pt> {
    let Some((c, r)) = geom::circle3(s, m, e) else {
        return vec![s, m, e];
    };
    let ang = |p: Pt| geom::atan2(p.1 - c.1, p.0 - c.0);
    let tau = std::f64::consts::TAU;
    let (a0, am, a1) = (ang(s), ang(m), ang(e));
    let ccw = |from: f64, to: f64| (to - from).rem_euclid(tau);
    let sweep = if ccw(a0, am) <= ccw(a0, a1) {
        ccw(a0, a1)
    } else {
        -(tau - ccw(a0, a1))
    };
    let n = ((sweep.abs().to_degrees() / ARC_STEP_DEG).ceil() as usize).max(2);
    let mut out = vec![s];
    for k in 1..n {
        let a = a0 + sweep * k as f64 / n as f64;
        out.push((
            c.0 + r * lohuwika_math::cos(a),
            c.1 + r * lohuwika_math::sin(a),
        ));
    }
    out.push(e);
    out
}

fn near(a: Pt, b: Pt) -> bool {
    geom::dist(a, b) <= JOIN_MM
}

/// Join open paths into closed loops; E1330 at the first end without a partner.
fn chain(mut open: Vec<Vec<Pt>>) -> Result<Vec<Vec<Pt>>, LayoutError> {
    // First unmatched end in file order: every end must meet exactly one other end.
    let ends: Vec<Pt> = open.iter().flat_map(|p| [p[0], p[p.len() - 1]]).collect();
    for (k, &p) in ends.iter().enumerate() {
        let partners = ends
            .iter()
            .enumerate()
            .filter(|&(j, &q)| j != k && near(p, q))
            .count();
        if partners == 0 {
            return Err(not_closed(p));
        }
    }
    let mut loops = Vec::new();
    while let Some(first) = open.pop() {
        let mut path = first;
        loop {
            let end = path[path.len() - 1];
            if path.len() > 2 && near(end, path[0]) {
                path.pop();
                break;
            }
            let Some(k) = open
                .iter()
                .position(|p| near(p[0], end) || near(p[p.len() - 1], end))
            else {
                return Err(not_closed(end));
            };
            let mut next = open.swap_remove(k);
            if !near(next[0], end) {
                next.reverse();
            }
            path.extend_from_slice(&next[1..]);
        }
        loops.push(path);
    }
    Ok(loops)
}

fn not_closed(p: Pt) -> LayoutError {
    LayoutError::input(
        "E1330",
        format!(
            "board outline is not closed at ({}, {}) mm",
            crate::json::fmt4(p.0),
            crate::json::fmt4(p.1)
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(pts: &[Pt]) -> Vec<Vec<Pt>> {
        (0..pts.len())
            .map(|k| vec![pts[k], pts[(k + 1) % pts.len()]])
            .collect()
    }

    #[test]
    fn four_lines_make_one_loop() {
        let mut segs = lines(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]);
        segs[1].reverse();
        let loops = chain(segs).expect("closed");
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].len(), 4);
        assert!((geom::polygon_area(&loops[0]) - 50.0).abs() < 1e-12);
    }

    #[test]
    fn open_outline_names_the_gap() {
        let mut segs = lines(&[(0.0, 0.0), (10.0, 0.0), (10.0, 5.0), (0.0, 5.0)]);
        segs.pop();
        let e = chain(segs).expect_err("open");
        assert_eq!(e.code, "E1330");
        assert_eq!(
            e.to_string(),
            "error E1330: board outline is not closed at (0.0000, 0.0000) mm"
        );
    }

    #[test]
    fn point_in_polygon() {
        let sq = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        assert!(inside(&sq, (5.0, 5.0)));
        assert!(!inside(&sq, (15.0, 5.0)));
    }
}
