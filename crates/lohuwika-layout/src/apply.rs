// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `decoupling --reference --apply` (LoHuWiKa#102): which capacitors move to the position of the
//! reference layout, and which do not. This module only reads the board; `lohuwika` moves them
//! through KiCad.

use std::collections::BTreeMap;

use crate::board::{self, Board, Footprint, Side};
use crate::config;
use crate::geom::{self, Pt};
use crate::json::J;
use crate::mech::outline::{self, Shape};
use crate::reference::{self, angle};
use crate::sexpr::{self, Sx};
use crate::{LayoutError, Options, ToolOutput};

/// Nearer than this a capacitor stays where it is.
const SAME_MM: f64 = 1e-3;
const SAME_DEG: f64 = 0.01;
/// Courtyards and outlines may touch.
const TOUCH_MM: f64 = 1e-6;

/// Position in mm and orientation in degrees.
pub type Place = (Pt, f64);

/// One capacitor that moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    /// `<IC>:<role>`.
    pub name: String,
    pub reference: String,
    pub uuid: String,
    pub from: Place,
    pub to: Place,
    /// A track or a via ends at one of its pads.
    pub routed: bool,
}

/// One capacitor that stays because its place is not free.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocked {
    /// `<IC>:<role>`.
    pub name: String,
    pub reference: String,
    pub reason: String,
}

/// What `--apply` does with a board.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub moves: Vec<Move>,
    pub blocked: Vec<Blocked>,
    /// `--dry-run`: nothing was moved.
    pub dry_run: bool,
}

impl Plan {
    /// `apply: 2 moved, 0 blocked, 0 deviations left`, from the findings of the check after it.
    pub(crate) fn summary(&self, findings: &[J]) -> String {
        let (n, k) = (self.moves.len(), self.blocked.len());
        let deviations = deviations(findings);
        if self.dry_run {
            format!("apply: {n} to move, {k} blocked, nothing changed (--dry-run)")
        } else {
            format!("apply: {n} moved, {k} blocked, {deviations} deviations left")
        }
    }

    /// Add the plan to the answer of the tool.
    pub(crate) fn add(&self, out: &mut ToolOutput) {
        for b in &self.blocked {
            let text = format!("reference_apply_blocked: {}: {}", b.reference, b.reason);
            let finding = J::finding("reference_apply_blocked", &b.name, text);
            out.findings.push(finding);
        }
        for m in self.moves.iter().filter(|m| m.routed) {
            let text = format!("reroute_needed: {}", m.reference);
            let finding = J::finding("reroute_needed", &m.name, text);
            out.findings.push(finding);
        }
        let place = |((x, y), deg): Place| {
            J::obj([
                ("x_mm", J::Num(x)),
                ("y_mm", J::Num(y)),
                ("rotation_deg", J::Num(deg)),
            ])
        };
        let moves = self.moves.iter().map(|m| {
            J::obj([
                ("name", J::str(&m.name)),
                ("cap", J::str(&m.reference)),
                ("from", place(m.from)),
                ("to", place(m.to)),
            ])
        });
        let apply = J::obj([
            ("dry_run", J::Bool(self.dry_run)),
            ("moves", J::Arr(moves.collect())),
            ("blocked", J::count(self.blocked.len())),
            ("deviations_left", J::count(deviations(&out.findings))),
        ]);
        if let J::Obj(results) = &mut out.results {
            results.insert("apply".to_owned(), apply);
        }
    }
}

fn deviations(findings: &[J]) -> usize {
    let of_kind = |f: &&J| f.get("kind").and_then(J::as_str) == Some("reference_deviation");
    findings.iter().filter(of_kind).count()
}

/// Four corners, in order.
type Quad = [Pt; 4];

fn quad((a, b): (Pt, Pt)) -> Quad {
    [a, (b.0, a.1), b, (a.0, b.1)]
}

/// What the plan needs of a footprint and [`Board`] does not have.
#[derive(Default)]
struct Extra {
    uuid: String,
    locked: bool,
    /// Box of the courtyard in the footprint, on the front and on the back.
    courtyard: [Option<Quad>; 2],
}

fn side_index(side: Side) -> usize {
    match side {
        Side::Front => 0,
        Side::Back => 1,
    }
}

fn bounds(points: impl IntoIterator<Item = Pt>) -> Option<Quad> {
    let mut points = points.into_iter();
    let mut b = geom::BBox::of(points.next()?);
    points.for_each(|p| b.add(p));
    Some(quad((b.min, b.max)))
}

/// In the order of [`Board::footprints`].
fn extras(root: &Sx) -> Vec<Extra> {
    let footprints = root.items().iter().skip(1);
    let footprints = footprints.filter(|i| matches!(i.head(), Some("footprint" | "module")));
    // As in `board::parse_footprint`: one without a position is no footprint of the board.
    let placed = |i: &&Sx| i.point("at").is_some();
    footprints
        .filter(placed)
        .map(|item| {
            let yes = |l: &Sx| l.items().len() == 1 || l.str_arg(0) == Some("yes");
            let courtyard = ["F.CrtYd", "B.CrtYd"].map(|layer| {
                let (mut open, mut closed) = (Vec::new(), Vec::new());
                for g in item.items().iter().skip(1) {
                    let shape = g.head().is_some_and(|h| h.starts_with("fp_"));
                    if shape && outline::layer(g) == Some(layer) {
                        outline::shape(g, &|p| p, &mut open, &mut closed);
                    }
                }
                bounds(open.into_iter().chain(closed).flatten())
            });
            Extra {
                uuid: item
                    .child("uuid")
                    .or_else(|| item.child("tstamp"))
                    .and_then(|u| u.str_arg(0))
                    .unwrap_or_default()
                    .to_owned(),
                locked: item.child("locked").is_some_and(yes) || item.has_atom("locked"),
                courtyard,
            }
        })
        .collect()
}

/// Courtyard of `f` on `side` at `place`; without one the box of its pads there.
fn area(f: &Footprint, extra: &Extra, side: Side, place: Place) -> Option<Quad> {
    let copper = ["F.Cu", "B.Cu"][side_index(side)];
    let local = |p: Pt| geom::rotate((p.0 - f.pos.0, p.1 - f.pos.1), -f.rotation);
    let pads = || {
        let there = f.pads.iter().filter(|p| p.on_layer(copper));
        bounds(there.flat_map(board::Pad::corners).map(local))
    };
    let none = extra.courtyard.iter().all(Option::is_none);
    let q = extra.courtyard[side_index(side)].or_else(|| none.then(pads).flatten())?;
    Some(q.map(|p| geom::to_board(p, place.0, place.1)))
}

/// Whether two rectangles overlap by more than a touch.
fn overlap(a: &Quad, b: &Quad) -> bool {
    let apart = |a: &Quad, b: &Quad| {
        (0..2).any(|k| {
            let (p, q) = (a[k], a[k + 1]);
            let axis = (q.0 - p.0, q.1 - p.1);
            let length = geom::dist(p, q);
            if length == 0.0 {
                return false;
            }
            let range = |quad: &Quad| {
                let along = quad.map(|c| (c.0 * axis.0 + c.1 * axis.1) / length);
                let low = along.iter().fold(f64::INFINITY, |m, v| m.min(*v));
                let high = along.iter().fold(f64::NEG_INFINITY, |m, v| m.max(*v));
                (low, high)
            };
            let (a, b) = (range(a), range(b));
            a.1 - b.0 <= TOUCH_MM || b.1 - a.0 <= TOUCH_MM
        })
    };
    !apart(a, b) && !apart(b, a)
}

/// Whether `quad` is on the board: inside the outline, no cutout in it.
fn on_board(quad: &Quad, shape: &Shape) -> bool {
    let middle = ((quad[0].0 + quad[2].0) / 2.0, (quad[0].1 + quad[2].1) / 2.0);
    // It may touch the edge.
    let inner = quad.map(|p| {
        let d = geom::dist(p, middle).max(TOUCH_MM);
        let k = 1.0 - (TOUCH_MM / d).min(1.0);
        (
            middle.0 + (p.0 - middle.0) * k,
            middle.1 + (p.1 - middle.1) * k,
        )
    });
    let side = |p: Pt, a: Pt, b: Pt| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let cross = |a: Pt, b: Pt, c: Pt, d: Pt| {
        side(a, c, d) * side(b, c, d) < 0.0 && side(c, a, b) * side(d, a, b) < 0.0
    };
    let edge_in = |ring: &Vec<Pt>| {
        (0..ring.len()).any(|k| {
            let (c, d) = (ring[k], ring[(k + 1) % ring.len()]);
            outline::inside(&inner, c) || (0..4).any(|i| cross(inner[i], inner[(i + 1) % 4], c, d))
        })
    };
    let rings = || std::iter::once(&shape.outline).chain(&shape.cutouts);
    inner.iter().all(|p| shape.contains(*p)) && !rings().any(edge_in)
}

/// Whether a track or a via ends at a pad of `cap`.
fn routed(board: &Board, cap: &Footprint) -> bool {
    cap.pads.iter().any(|pad| {
        let corners = pad.corners();
        let at = |p: Pt| outline::inside(&corners, p) || geom::dist(p, pad.pos) <= TOUCH_MM;
        let track = |t: &board::Track| {
            t.net == pad.net && pad.on_layer(&t.layer) && (at(t.start) || at(t.end))
        };
        let via = |v: &board::Via| v.net == pad.net && at(v.pos);
        board.tracks.iter().any(track) || board.vias.iter().any(via)
    })
}

/// What `--apply` does with the board of `opts`, and the bytes of the board file that it was made
/// for. Reads only.
///
/// # Errors
/// Those of the tool `decoupling` for the board and the config; E1330 for an outline that is not
/// closed.
pub fn plan(opts: &Options) -> Result<(Plan, Vec<u8>), LayoutError> {
    let (board, bytes) = board::read(&opts.board)?;
    let cfg = config::load(opts.config.as_deref(), &opts.board)?;
    cfg.check_names(&board)?;
    let root = sexpr::parse(&String::from_utf8_lossy(&bytes))
        .map_err(|e| LayoutError::input("E0701", e))?;
    let shape = match board.outline {
        Some(_) => Some(outline::read(&root)?.0),
        None => None,
    };
    let extras = extras(&root);
    let list = cfg.decoupling_for(opts.group.as_deref())?;
    let mut plan = Plan::default();
    // Capacitor (place in the list of footprints), name and target of each that wants to move.
    let mut wanted: BTreeMap<usize, (String, Place)> = BTreeMap::new();
    for (name, ic, cap, (to, rotation)) in reference::targets(&board, &cfg, &list)? {
        let index = board.footprints.iter().position(|f| std::ptr::eq(f, cap));
        let Some((k, extra)) = index.and_then(|k| Some((k, extras.get(k)?))) else {
            continue;
        };
        let to = (to, rotation.unwrap_or(cap.rotation).rem_euclid(360.0));
        let reason = if cap.side != ic.side {
            Some("on the other side of the board than the IC".to_owned())
        } else if geom::dist(cap.pos, to.0) <= SAME_MM && angle(cap.rotation, to.1) <= SAME_DEG {
            continue;
        } else if extra.locked {
            Some("the footprint is locked".to_owned())
        } else if extra.uuid.is_empty() {
            Some("the footprint has no UUID".to_owned())
        } else if let Some((other, _)) = wanted.get(&k) {
            Some(format!("it is the capacitor of {other} too"))
        } else {
            None
        };
        match reason {
            Some(reason) => plan.blocked.push(Blocked {
                name,
                reference: cap.reference.clone(),
                reason,
            }),
            None => {
                wanted.insert(k, (name, to));
            }
        }
    }
    // One that stays can be in the way of the next one: again until nothing changes.
    while let Some((k, reason)) = first_blocked(&board, &extras, shape.as_ref(), &wanted) {
        if let Some((name, _)) = wanted.remove(&k) {
            let reference = board.footprints[k].reference.clone();
            plan.blocked.push(Blocked {
                name,
                reference,
                reason,
            });
        }
    }
    for (k, (name, to)) in wanted {
        let cap = &board.footprints[k];
        plan.moves.push(Move {
            name,
            reference: cap.reference.clone(),
            uuid: extras[k].uuid.clone(),
            from: (cap.pos, cap.rotation),
            to,
            routed: routed(&board, cap),
        });
    }
    plan.moves
        .sort_by(|a, b| crate::info::natural_cmp(&a.name, &b.name));
    plan.blocked
        .sort_by(|a, b| crate::info::natural_cmp(&a.name, &b.name));
    Ok((plan, bytes))
}

/// The first capacitor of `wanted` whose place is not free, and why.
fn first_blocked(
    board: &Board,
    extras: &[Extra],
    shape: Option<&Shape>,
    wanted: &BTreeMap<usize, (String, Place)>,
) -> Option<(usize, String)> {
    for (&k, (_, to)) in wanted {
        let cap = &board.footprints[k];
        let Some(own) = area(cap, &extras[k], cap.side, *to) else {
            continue;
        };
        if shape.is_some_and(|s| !on_board(&own, s)) {
            return Some((k, "outside the board outline".to_owned()));
        }
        for (j, other) in board.footprints.iter().enumerate() {
            let place = wanted
                .get(&j)
                .map_or((other.pos, other.rotation), |(_, to)| *to);
            // Of two that want the same place the first one gets it.
            if j == k || wanted.contains_key(&j) && j > k {
                continue;
            }
            let there = extras.get(j).and_then(|e| area(other, e, cap.side, place));
            if there.is_some_and(|q| overlap(&own, &q)) {
                let text = format!("courtyard collision with {}", other.reference);
                return Some((k, text));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f64, y: f64, deg: f64) -> Quad {
        quad(((-1.0, -0.5), (1.0, 0.5))).map(|p| geom::to_board(p, (x, y), deg))
    }

    #[test]
    fn touching_is_no_overlap() {
        assert!(!overlap(&at(0.0, 0.0, 0.0), &at(2.0, 0.0, 0.0)));
        assert!(overlap(&at(0.0, 0.0, 0.0), &at(1.99, 0.0, 0.0)));
        assert!(!overlap(&at(0.0, 0.0, 0.0), &at(1.5, 0.0, 90.0)));
        assert!(overlap(&at(0.0, 0.0, 0.0), &at(1.49, 0.0, 90.0)));
        // The boxes along the axes overlap, the turned rectangles do not.
        assert!(!overlap(&at(0.0, 0.0, 45.0), &at(1.2, 1.2, 45.0)));
        // One in the other.
        assert!(overlap(&at(0.0, 0.0, 0.0), &at(0.0, 0.0, 0.0)));
    }

    #[test]
    fn cutouts_and_edges_are_not_on_the_board() {
        let ring = |a, b| quad((a, b)).to_vec();
        let shape = Shape {
            outline: ring((0.0, 0.0), (20.0, 10.0)),
            cutouts: vec![ring((9.9, 4.9), (10.1, 5.1))],
        };
        assert!(on_board(&at(1.0, 0.5, 0.0), &shape));
        assert!(!on_board(&at(0.9, 0.5, 0.0), &shape));
        assert!(!on_board(&at(30.0, 5.0, 0.0), &shape));
        // Around the whole cutout.
        assert!(!on_board(&at(10.0, 5.0, 0.0), &shape));
        assert!(on_board(&at(10.0, 6.0, 0.0), &shape));
    }

    #[test]
    fn the_summary_counts_only_deviation_findings() {
        let kind = |k: &str| J::finding(k, "U1:cin", String::new());
        // Two deviations and one other finding: 2.
        let findings = [
            kind("reference_deviation"),
            kind("reroute_needed"),
            kind("reference_deviation"),
        ];
        let mut plan = Plan::default();
        let want = "apply: 0 moved, 0 blocked, 2 deviations left";
        assert_eq!(plan.summary(&findings), want);
        plan.dry_run = true;
        let want = "apply: 0 to move, 0 blocked, nothing changed (--dry-run)";
        assert_eq!(plan.summary(&findings), want);
    }

    #[test]
    fn a_footprint_with_a_courtyard_on_one_side_has_no_area_on_the_other() {
        let text = "(kicad_pcb (version 20260206) (footprint \"c\" (at 0 0) \
                    (pad \"1\" smd rect (at 0 0) (size 2 1) (layers \"F.Cu\" \"B.Cu\"))))";
        let board = board::parse(text.as_bytes(), std::path::Path::new("b")).expect("valid");
        let cap = &board.footprints[0];
        let moved = ((5.0, 5.0), 0.0);
        // Without a courtyard the pads count on both sides.
        let none = Extra::default();
        let want = quad(((4.0, 4.5), (6.0, 5.5)));
        assert_eq!(area(cap, &none, Side::Back, moved), Some(want));
        let front = Extra {
            courtyard: [Some(quad(((-2.0, -2.0), (2.0, 2.0)))), None],
            ..Extra::default()
        };
        let want = quad(((3.0, 3.0), (7.0, 7.0)));
        assert_eq!(area(cap, &front, Side::Front, moved), Some(want));
        assert_eq!(area(cap, &front, Side::Back, moved), None);
    }
}
