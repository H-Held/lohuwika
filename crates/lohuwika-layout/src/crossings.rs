// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `crossings` (LoHuWiKa#035): every needed connection as a straight stick between two
//! pads, like Mikado. Counts sticks of different nets that cross or come too close: a score for
//! a placement before routing. Routed copper does not matter.

use std::collections::{BTreeMap, BTreeSet};

use crate::board::Board;
use crate::config::{CrossingsConfig, NetClass};
use crate::geom::{self, Pt};
use crate::info::natural_cmp;
use crate::ipc2221::{area_mm2, K_OUTER};
use crate::json::J;
use crate::{Direction, ToolOutput};

/// Pairs in the list `worst`.
pub const WORST: usize = 20;
/// Closer than this (mm) counts as touching: far below any board dimension.
const TOUCH: f64 = 1e-9;

/// A straight connection between two pads of a net.
#[derive(Clone, Debug, PartialEq)]
pub struct Stick {
    pub net: String,
    /// `REF.PAD` of both ends.
    pub pads: [String; 2],
    pub a: Pt,
    pub b: Pt,
    pub width: f64,
}

/// Two sticks of different nets that cross or are too close.
#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    /// Indices into [`Found::sticks`].
    pub sticks: [usize; 2],
    pub crossing: bool,
    /// Between the centre lines, mm; 0 for a crossing.
    pub distance: f64,
    /// Missing distance: half widths plus clearance minus `distance`.
    pub missing: f64,
    pub at: Pt,
}

/// Everything [`analyse`] finds.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub sticks: Vec<Stick>,
    /// Crossings first, then by missing distance, largest first.
    pub pairs: Vec<Pair>,
    /// Pads per net that has sticks or could have them.
    pub nets: BTreeMap<String, usize>,
    pub excluded: BTreeSet<String>,
    pub warnings: Vec<String>,
}

/// Edges of the shortest tree that joins all points (Prim). Equal lengths: the first point wins.
fn shortest_tree(points: &[Pt]) -> Vec<(usize, usize)> {
    let n = points.len();
    let mut out = Vec::with_capacity(n.saturating_sub(1));
    // Nearest tree point of every point that is not in the tree yet.
    let mut near: Vec<(f64, usize)> = points
        .iter()
        .map(|p| (geom::dist(points[0], *p), 0))
        .collect();
    let mut open: BTreeSet<usize> = (1..n).collect();
    while let Some(k) = open
        .iter()
        .copied()
        .min_by(|a, b| near[*a].0.total_cmp(&near[*b].0))
    {
        open.remove(&k);
        out.push((near[k].1, k));
        for j in &open {
            let d = geom::dist(points[k], points[*j]);
            if d < near[*j].0 {
                near[*j] = (d, k);
            }
        }
    }
    out
}

/// Distance of two segments and the point between the nearest places; 0 and the crossing point
/// when they cross.
fn between(s: &Stick, t: &Stick) -> (f64, Pt) {
    let side = |a: Pt, b: Pt, p: Pt| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let (s1, s2) = (side(s.a, s.b, t.a), side(s.a, s.b, t.b));
    let (t1, t2) = (side(t.a, t.b, s.a), side(t.a, t.b, s.b));
    if s1 * s2 < 0.0 && t1 * t2 < 0.0 {
        let f = t1 / (t1 - t2);
        let at = (s.a.0 + f * (s.b.0 - s.a.0), s.a.1 + f * (s.b.1 - s.a.1));
        return (0.0, at);
    }
    // Not crossing: one of the ends is nearest.
    [
        (s.a, geom::foot(s.a, t.a, t.b)),
        (s.b, geom::foot(s.b, t.a, t.b)),
        (t.a, geom::foot(t.a, s.a, s.b)),
        (t.b, geom::foot(t.b, s.a, s.b)),
    ]
    .map(|(p, q)| (geom::dist(p, q), ((p.0 + q.0) / 2.0, (p.1 + q.1) / 2.0)))
    .into_iter()
    .min_by(|x, y| x.0.total_cmp(&y.0))
    .expect("four ends")
}

/// Stick width of `net`: the default, or the largest of its classes (R2).
fn width(net: &str, c: &CrossingsConfig) -> f64 {
    let of = |x: &NetClass| {
        let by_current = x
            .current_a
            .map(|i| area_mm2(K_OUTER, c.delta_t_k, i) / (c.copper_um * 1e-3));
        by_current.into_iter().chain(x.width_mm).fold(0.0, f64::max)
    };
    let classes = c.classes.iter().filter(|x| x.nets.iter().any(|n| n == net));
    let w = classes.map(of).fold(0.0, f64::max);
    if w > 0.0 {
        w
    } else {
        c.default_width_mm
    }
}

/// Sticks of all nets and the pairs that cross or are too close.
pub fn analyse(board: &Board, c: &CrossingsConfig) -> Found {
    let mut out = Found::default();
    let pads = board.pads_by_net();
    // Pour nets connect everywhere; as sticks they would dominate the count (R3).
    let zones = board.zones.iter().filter(|z| !z.rule_area);
    out.excluded = zones
        .filter_map(|z| z.net.clone())
        .chain(c.exclude_nets.iter().cloned())
        .collect();
    for (net, list) in &pads {
        if out.excluded.contains(*net) {
            continue;
        }
        out.nets.insert((*net).to_owned(), list.len());
        let mut ends: Vec<(String, Pt)> = list
            .iter()
            .map(|(f, p)| (format!("{}.{}", f.reference, p.number), p.pos))
            .collect();
        ends.sort_by(|a, b| natural_cmp(&a.0, &b.0));
        let points: Vec<Pt> = ends.iter().map(|e| e.1).collect();
        let width = width(net, c);
        let mut zero = false;
        for (i, k) in shortest_tree(&points) {
            if geom::dist(points[i], points[k]) < TOUCH {
                zero = true;
                continue;
            }
            out.sticks.push(Stick {
                net: (*net).to_owned(),
                pads: [ends[i].0.clone(), ends[k].0.clone()],
                a: points[i],
                b: points[k],
                width,
            });
        }
        if zero {
            out.warnings
                .push(format!("zero-length stick in net '{net}'"));
        }
    }

    // Sweep over x: only sticks whose boxes, widened by the largest limit, overlap.
    let widest = out.sticks.iter().map(|s| s.width).fold(0.0, f64::max);
    let reach = widest + c.clearance_mm + TOUCH;
    let low = |k: usize| out.sticks[k].a.0.min(out.sticks[k].b.0);
    let high = |k: usize| out.sticks[k].a.0.max(out.sticks[k].b.0);
    let mut order: Vec<usize> = (0..out.sticks.len()).collect();
    order.sort_by(|a, b| low(*a).total_cmp(&low(*b)));
    let mut pairs = Vec::new();
    for (n, &i) in order.iter().enumerate() {
        for &k in &order[n + 1..] {
            if low(k) > high(i) + reach {
                break;
            }
            let (s, t) = (&out.sticks[i], &out.sticks[k]);
            if s.net == t.net {
                continue;
            }
            let limit = (s.width + t.width) / 2.0 + c.clearance_mm;
            let (d, at) = between(s, t);
            let crossing = d < TOUCH;
            if crossing || d + TOUCH < limit {
                let distance = if crossing { 0.0 } else { d };
                pairs.push(Pair {
                    sticks: [i.min(k), i.max(k)],
                    crossing,
                    distance,
                    missing: limit - distance,
                    at,
                });
            }
        }
    }
    pairs.sort_by(|a, b| {
        b.crossing
            .cmp(&a.crossing)
            .then(b.missing.total_cmp(&a.missing))
            .then(a.sticks.cmp(&b.sticks))
    });
    out.pairs = pairs;
    out
}

/// Values of `crossings` with a direction for `--compare` (R5).
pub fn direction(key: &str) -> Direction {
    match key {
        "crossings" | "collisions" | "total_length_mm" | "length_mm" => Direction::Lower,
        _ => Direction::None,
    }
}

/// Run the tool: JSON results of [`analyse`].
pub fn run(board: &Board, c: &CrossingsConfig) -> ToolOutput {
    let f = analyse(board, c);
    // Per net: sticks, their length, crossings, collisions.
    let mut sums: BTreeMap<&str, (usize, f64, usize, usize)> = BTreeMap::new();
    for s in &f.sticks {
        let e = sums.entry(&s.net).or_default();
        e.0 += 1;
        e.1 += geom::dist(s.a, s.b);
    }
    for p in &f.pairs {
        // The two sticks are of different nets.
        for k in p.sticks {
            let e = sums.entry(&f.sticks[k].net).or_default();
            *(if p.crossing { &mut e.2 } else { &mut e.3 }) += 1;
        }
    }
    let mut nets: Vec<(usize, usize, &str, J)> = f
        .nets
        .iter()
        .map(|(net, pads)| {
            let (sticks, length, x, near) = sums.get(net.as_str()).copied().unwrap_or_default();
            let row = J::obj([
                ("name", J::str(net)),
                ("pads", J::count(*pads)),
                ("sticks", J::count(sticks)),
                ("width_mm", J::Num(width(net, c))),
                ("length_mm", J::Num(length)),
                ("crossings", J::count(x)),
                ("collisions", J::count(near)),
            ]);
            (x, near, net.as_str(), row)
        })
        .collect();
    nets.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)).then(natural_cmp(a.2, b.2)));
    let worst = f
        .pairs
        .iter()
        .take(WORST)
        .map(|p| {
            let [s, t] = p.sticks.map(|k| &f.sticks[k]);
            let end = |s: &Stick| format!("{} {}-{}", s.net, s.pads[0], s.pads[1]);
            let kind = if p.crossing { "crossing" } else { "collision" };
            J::obj([
                ("name", J::Str(format!("{} / {}", end(s), end(t)))),
                ("kind", J::str(kind)),
                ("x_mm", J::Num(p.at.0)),
                ("y_mm", J::Num(p.at.1)),
                ("distance_mm", J::Num(p.distance)),
                ("missing_mm", J::Num(p.missing)),
            ])
        })
        .collect();
    let crossings = f.pairs.iter().filter(|p| p.crossing).count();
    let total: f64 = f.sticks.iter().map(|s| geom::dist(s.a, s.b)).sum();
    let results = J::obj([
        ("crossings", J::count(crossings)),
        ("collisions", J::count(f.pairs.len() - crossings)),
        ("sticks", J::count(f.sticks.len())),
        ("total_length_mm", J::Num(total)),
        ("nets", J::Arr(nets.into_iter().map(|n| n.3).collect())),
        ("worst", J::Arr(worst)),
        (
            "excluded_nets",
            J::Arr(f.excluded.iter().map(|n| J::str(n)).collect()),
        ),
    ]);
    ToolOutput {
        results,
        findings: Vec::new(),
        warnings: f.warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick(a: Pt, b: Pt) -> Stick {
        Stick {
            net: String::new(),
            pads: [String::new(), String::new()],
            a,
            b,
            width: 0.25,
        }
    }

    #[test]
    fn distance_of_segments() {
        let s = stick((0.0, 0.0), (10.0, 0.0));
        for (a, b, want, at) in [
            ((5.0, -1.0), (5.0, 3.0), 0.0, (5.0, 0.0)),
            // Parallel, above the end, beside the end (3-4-5), touching, on one line.
            ((2.0, 3.0), (4.0, 3.0), 3.0, (2.0, 1.5)),
            ((10.0, 2.0), (10.0, 9.0), 2.0, (10.0, 1.0)),
            ((13.0, 4.0), (20.0, 9.0), 5.0, (11.5, 2.0)),
            ((5.0, 0.0), (5.0, 9.0), 0.0, (5.0, 0.0)),
            ((12.0, 0.0), (15.0, 0.0), 2.0, (11.0, 0.0)),
        ] {
            assert_eq!(between(&s, &stick(a, b)), (want, at), "{a:?} {b:?}");
            // Turned round or swapped: same distance; parallel sticks have several places.
            assert_eq!(between(&s, &stick(b, a)).0, want, "{a:?} {b:?}");
            assert_eq!(between(&stick(a, b), &s).0, want, "{a:?} {b:?}");
        }
        // Overlap on one line: they touch.
        assert_eq!(between(&s, &stick((5.0, 0.0), (15.0, 0.0))).0, 0.0);
    }

    #[test]
    fn tree_joins_every_point_once_and_is_the_shortest() {
        assert_eq!(shortest_tree(&[(1.0, 1.0)]), []);
        // All trees of 5 points (Pruefer codes) compared with the result.
        let p = [(0.0, 0.0), (4.0, 1.0), (1.0, 5.0), (6.0, 6.0), (3.0, 2.5)];
        let of =
            |e: &[(usize, usize)]| -> f64 { e.iter().map(|(a, b)| geom::dist(p[*a], p[*b])).sum() };
        let got = shortest_tree(&p);
        assert_eq!(got.len(), 4);
        let mut best = f64::INFINITY;
        for code in 0..125 {
            let code = [code / 25, code / 5 % 5, code % 5];
            let mut degree = [1; 5];
            code.iter().for_each(|c| degree[*c] += 1);
            let mut edges = Vec::new();
            for c in code {
                let leaf = degree.iter().position(|d| *d == 1).expect("leaf");
                edges.push((leaf, c));
                degree[leaf] -= 1;
                degree[c] -= 1;
            }
            let last: Vec<usize> = (0..5).filter(|k| degree[*k] == 1).collect();
            edges.push((last[0], last[1]));
            best = best.min(of(&edges));
        }
        assert!((of(&got) - best).abs() < 1e-12, "{} {best}", of(&got));
    }

    fn class(nets: &str, width_mm: Option<f64>, current_a: Option<f64>) -> NetClass {
        NetClass {
            name: "c".to_owned(),
            nets: vec![nets.to_owned()],
            width_mm,
            current_a,
            line: 1,
        }
    }

    #[test]
    fn a_net_takes_the_widest_of_its_classes_or_else_the_default() {
        let cfg = CrossingsConfig {
            classes: vec![
                class("A", Some(0.5), None),
                class("A", Some(1.5), Some(0.001)),
                class("B", None, Some(2.0)),
            ],
            ..CrossingsConfig::default()
        };
        assert_eq!(width("A", &cfg), 1.5);
        assert_eq!(width("C", &cfg), 0.25);
        // IPC-2221 outside, 2 A, 10 K, 35 um: 0.781 mm (as in the dc test of the same rule).
        assert!(
            (width("B", &cfg) - 0.781).abs() < 0.001,
            "{}",
            width("B", &cfg)
        );
    }
}
