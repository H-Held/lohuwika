// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `loops` (LoHuWiKa#033): area, length and estimated inductance of a current loop, given by
//! its pads in order. Once through the pad centres (before routing) and once along the copper.
//! The inductance is an estimate for the trend, not a field solution.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::path::Path;

use crate::board::{Board, Footprint, Pad};
use crate::config::CurrentLoop;
use crate::copper::Graph;
use crate::geom::{self, Pt};
use crate::info::natural_cmp;
use crate::json::{fmt4, J};
use crate::{Direction, LayoutError, ToolOutput};

/// Permeability of vacuum, nH per mm.
const MU0: f64 = 0.4 * PI;
/// Shortest time for the slope of a current, s: a solver may put two rows almost at the same time.
const SHORTEST: f64 = 1e-12;

/// Way of a loop in the plane.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    pub points: Vec<Pt>,
    pub vias: usize,
    /// Narrowest track, mm; `None`: no track.
    pub width: Option<f64>,
}

/// Where the segments `a b` and `c d` cross, both ends excluded.
fn crossing(a: Pt, b: Pt, c: Pt, d: Pt) -> Option<Pt> {
    let side = |a: Pt, b: Pt, p: Pt| (b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0);
    let apart = |x: f64, y: f64| x.min(y) < -1e-9 && x.max(y) > 1e-9;
    let (c1, d1) = (side(a, b, c), side(a, b, d));
    if !apart(c1, d1) || !apart(side(c, d, a), side(c, d, b)) {
        return None;
    }
    let f = c1 / (c1 - d1);
    Some((c.0 + f * (d.0 - c.0), c.1 + f * (d.1 - c.1)))
}

/// Area of a closed line, and whether it crosses itself: then the sum of the parts, each
/// positive.
pub fn area(points: &[Pt]) -> (f64, bool) {
    let mut open = vec![points.to_vec()];
    let (mut sum, mut crossed) = (0.0, false);
    'next: while let Some(p) = open.pop() {
        let n = p.len();
        for i in 0..n {
            for k in i + 2..n {
                if let Some(at) = crossing(p[i], p[i + 1], p[k], p[(k + 1) % n]) {
                    // Two loops that meet in the crossing.
                    let mut inner = vec![at];
                    inner.extend(&p[i + 1..=k]);
                    let mut outer = p[..=i].to_vec();
                    outer.push(at);
                    outer.extend(&p[k + 1..]);
                    open.extend([inner, outer]);
                    crossed = true;
                    continue 'next;
                }
            }
        }
        sum += geom::polygon_area(&p).abs();
    }
    (sum, crossed)
}

/// Length of a closed line.
fn length(points: &[Pt]) -> f64 {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(a, b)| geom::dist(*a, *b))
        .sum()
}

/// Inductance in nH of a round loop with the same area (mm²) and a wire of radius `width / 2`.
/// `None`: the loop is smaller than the wire.
pub fn inductance(area: f64, width: f64) -> Option<f64> {
    let (r, a) = ((area / PI).sqrt(), width / 2.0);
    (r >= a).then(|| MU0 * r * (lohuwika_math::ln(8.0 * r / a) - 2.0))
}

pub(crate) type Place<'a> = (&'a Footprint, &'a Pad);

/// Way along the copper. `Err`: the two pads that are not connected.
pub(crate) fn routed<'a>(
    board: &'a Board,
    pads: &[(&str, Place<'a>)],
    nets: &mut BTreeMap<&'a str, Graph<'a>>,
) -> Result<Way, (String, String)> {
    let mut way = Way::default();
    for (k, (from, a)) in pads.iter().enumerate() {
        let (to, b) = &pads[(k + 1) % pads.len()];
        way.points.push(a.1.pos);
        if std::ptr::eq(a.0, b.0) && a.1.net != b.1.net {
            // The current goes through the part.
            continue;
        }
        let gap = || ((*from).to_owned(), (*to).to_owned());
        let net = a.1.net.as_deref().filter(|_| a.1.net == b.1.net);
        let net = net.ok_or_else(gap)?;
        let g = nets
            .entry(net)
            .or_insert_with(|| Graph::with_zones(board, net));
        let node = |(f, p): &Place<'_>| {
            // Several pads of a part may have the same number.
            let same = |k: usize| std::ptr::eq(g.pads[k].1, *p);
            let own = g.nodes.iter().position(|n| n.pad.is_some_and(same));
            own.or_else(|| g.pad_node(&f.reference, &p.number))
        };
        let ends = node(a).zip(node(b));
        let nodes = ends.and_then(|(a, b)| g.path(a, b)).ok_or_else(gap)?;
        let mut in_via = false;
        for w in nodes.windows(2) {
            let (n, m) = (g.nodes[w[0]], g.nodes[w[1]]);
            // A plated hole of a pad is no via.
            let via = n.layer != m.layer && n.pad.is_none() && m.pad.is_none();
            way.vias += usize::from(via && !in_via);
            in_via = via;
            if n.piece == m.piece && geom::dist(n.pos, m.pos) > 0.0 {
                if let Some(width) = n.piece.map(|p| g.widths[p]) {
                    way.width = Some(way.width.map_or(width, |w| w.min(width)));
                }
            }
            way.points.push(m.pos);
        }
        way.points.pop();
    }
    way.points.dedup_by(|a, b| geom::dist(*a, *b) < 1e-9);
    Ok(way)
}

/// Values of one way for the answer: its area, whether it crosses itself, and the JSON. `slope`:
/// of the current, A/ns.
pub(crate) fn values(
    way: &Way,
    length_key: &str,
    default_width: f64,
    slope: Option<f64>,
) -> (f64, bool, BTreeMap<String, J>) {
    let (area, crossed) = area(&way.points);
    let width = way.width.unwrap_or(default_width);
    // Two decimals: it is an estimate.
    let nh = inductance(area, width).map(|v| (v * 100.0).round() / 100.0);
    let mut v = BTreeMap::from([
        ("area_mm2".to_owned(), J::Num(area)),
        (length_key.to_owned(), J::Num(length(&way.points))),
        ("width_mm".to_owned(), J::Num(width)),
        ("L_nH".to_owned(), J::opt_num(nh)),
        ("estimate".to_owned(), J::Bool(true)),
    ]);
    if let Some(slope) = slope {
        v.insert("score".to_owned(), J::opt_num(nh.map(|l| l * slope)));
    }
    (area, crossed, v)
}

/// Straight lines through the pad centres.
pub(crate) fn placement(pads: &[(&str, Place<'_>)]) -> Way {
    Way {
        points: pads.iter().map(|(_, (_, p))| p.pos).collect(),
        ..Way::default()
    }
}

/// Whether some pads are only on the front and others only on the back.
pub(crate) fn both_sides(pads: &[(&str, Place<'_>)]) -> bool {
    let only = |p: &Pad, on: &str, off: &str| p.on_layer(on) && !p.on_layer(off);
    let side = |on, off| pads.iter().any(|(_, (_, p))| only(p, on, off));
    side("F.Cu", "B.Cu") && side("B.Cu", "F.Cu")
}

/// Largest slope of `signal` in the CSV of `lohuwika run`, A/ns.
struct Simulation {
    file: String,
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Simulation {
    fn read(path: &Path) -> Result<Self, LayoutError> {
        let file = path.display().to_string();
        let bad = |why: String| {
            LayoutError::input(
                "E0712",
                format!("cannot read simulation result '{file}': {why}"),
            )
        };
        let text = std::fs::read_to_string(path).map_err(|e| bad(e.to_string()))?;
        let mut lines = text
            .lines()
            .enumerate()
            .filter(|(_, l)| !l.starts_with('#'));
        let names = lines.next().map_or("", |l| l.1).split(',');
        let names: Vec<String> = names.map(|n| n.trim().to_owned()).collect();
        if names[0] != "time" {
            return Err(bad("the first column is not 'time'".to_owned()));
        }
        let mut rows = Vec::new();
        for (k, l) in lines {
            let row: Result<Vec<f64>, _> = l.split(',').map(|v| v.trim().parse()).collect();
            match row {
                Ok(r) if r.len() == names.len() => rows.push(r),
                _ => return Err(bad(format!("line {} is no row of numbers", k + 1))),
            }
        }
        Ok(Self { file, names, rows })
    }

    fn slope(&self, signal: &str) -> Result<f64, LayoutError> {
        let same = |n: &String| n.eq_ignore_ascii_case(signal);
        let Some(k) = self.names.iter().position(same) else {
            let text = format!("signal '{signal}' not in '{}'", self.file);
            return Err(LayoutError::input("E0711", text));
        };
        let mut steepest = 0.0_f64;
        let mut from = 0;
        for r in &self.rows {
            let time = r[0] - self.rows[from][0];
            if time >= SHORTEST {
                steepest = steepest.max(((r[k] - self.rows[from][k]) / time).abs());
                from += 1;
                while self.rows[from][0] < r[0] {
                    from += 1;
                }
            }
        }
        Ok(steepest * 1e-9)
    }
}

/// Smaller is better for area, length and what follows from them.
pub fn direction(key: &str) -> Direction {
    match key {
        "area_mm2" | "perimeter_mm" | "length_mm" | "vias" | "L_nH" | "score" => Direction::Lower,
        _ => Direction::None,
    }
}

/// Check the loops of the config; `sim`: CSV with their currents.
pub fn run(
    board: &Board,
    loops: &[&CurrentLoop],
    sim: Option<&Path>,
) -> Result<ToolOutput, LayoutError> {
    let sim = sim.map(Simulation::read).transpose()?;
    let mut nets = BTreeMap::new();
    let mut all = Vec::new();
    let (mut findings, mut warnings) = (Vec::new(), Vec::new());
    if loops.is_empty() {
        warnings.push("no loop entries in config; --suggest --nets lists the pads".to_owned());
    }
    for l in loops {
        let name = &l.name;
        // Checked by `Config::check_names`.
        let pads: Vec<(&str, Place<'_>)> = l
            .pads
            .iter()
            .filter_map(|p| Some((p.as_str(), board.pad(p)?)))
            .collect();
        let slope = match (&sim, &l.current_signal) {
            (Some(s), Some(signal)) => Some(s.slope(signal)?),
            _ => None,
        };
        if both_sides(&pads) {
            warnings.push(format!(
                "loop '{name}' uses both sides; area is the projection"
            ));
        }
        let values = |way: &Way, key: &str| values(way, key, l.default_width_mm, slope);
        let (mut decisive, crossed, placement) = values(&placement(&pads), "perimeter_mm");
        if crossed {
            warnings.push(format!("loop '{name}' crosses itself; check pad order"));
        }
        let before = findings.len();
        let mut finding = |kind: &str, message: String| {
            findings.push(J::obj([
                ("kind", J::str(kind)),
                ("item", J::str(name)),
                ("message", J::Str(message)),
            ]));
        };
        let routed = match routed(board, &pads, &mut nets) {
            Ok(way) => {
                let (area, _, mut v) = values(&way, "length_mm");
                v.insert("vias".to_owned(), J::count(way.vias));
                decisive = area;
                J::Obj(v)
            }
            Err((a, b)) => {
                let message = format!("pads {a} and {b} not connected on copper");
                finding("loop_open", message);
                J::Null
            }
        };
        if let Some(max) = l.max_area_mm2.filter(|m| decisive > *m) {
            let area = fmt4(decisive);
            let message = format!("loop '{name}' area {area} mm² exceeds {max} mm²");
            finding("loop_area", message);
        }
        let mut row = BTreeMap::from([
            ("name".to_owned(), J::str(name)),
            (
                "pads".to_owned(),
                J::Arr(l.pads.iter().map(|p| J::str(p)).collect()),
            ),
            ("placement".to_owned(), J::Obj(placement)),
            ("routed".to_owned(), routed),
        ]);
        if let Some(slope) = slope {
            row.insert("max_di_dt".to_owned(), J::Num(slope));
        }
        all.push((findings.len() == before, decisive, J::Obj(row)));
    }
    // Worst first: with a finding, then the largest.
    all.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
    Ok(ToolOutput {
        results: J::Arr(all.into_iter().map(|r| r.2).collect()),
        findings,
        warnings,
    })
}

/// `--suggest --nets`: the pads of `nets` per footprint, as text and as JSON.
pub fn suggest(board: &Board, nets: &[String]) -> Result<(String, J), LayoutError> {
    let known = board.nets();
    if let Some(n) = nets.iter().find(|n| !known.contains(n.as_str())) {
        return Err(LayoutError::input("E0703", format!("unknown net '{n}'")));
    }
    let mut parts: Vec<&Footprint> = board.footprints.iter().collect();
    parts.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    let (mut text, mut rows) = (String::new(), Vec::new());
    for f in parts {
        let on = |p: &&Pad| p.is_copper() && p.net.as_ref().is_some_and(|n| nets.contains(n));
        let mut pads: Vec<&Pad> = f.pads.iter().filter(on).collect();
        if pads.is_empty() {
            continue;
        }
        pads.sort_by(|a, b| natural_cmp(&a.number, &b.number));
        let mut list = Vec::new();
        text += &format!(
            "{} ({}):",
            f.reference,
            f.value.replace(char::is_control, " ")
        );
        for p in pads {
            let (pad, net) = (
                format!("{}.{}", f.reference, p.number),
                p.net.as_deref().unwrap_or_default(),
            );
            text += &format!(" {pad} {net}");
            list.push(J::obj([
                ("pad", J::Str(pad)),
                ("net", J::str(net)),
                ("x_mm", J::Num(p.pos.0)),
                ("y_mm", J::Num(p.pos.1)),
            ]));
        }
        text.push('\n');
        rows.push(J::obj([
            ("ref", J::str(&f.reference)),
            ("value", J::str(&f.value)),
            ("pads", J::Arr(list)),
        ]));
    }
    Ok((text, J::Arr(rows)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn area_of_simple_and_crossing_lines() {
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        assert_eq!(area(&square), (100.0, false));
        // The last two corners swapped: two triangles of 25 mm² each. The plain formula says 0.
        let eight = [square[0], square[1], square[3], square[2]];
        let (a, crossed) = area(&eight);
        assert!(crossed && (a - 50.0).abs() < 1e-9, "{a}");
        assert!(geom::polygon_area(&eight).abs() < 1e-9);
        // There and back on the same line.
        let line = [(0.0, 0.0), (5.0, 0.0), (9.0, 0.0), (5.0, 0.0)];
        assert_eq!(area(&line), (0.0, false));
    }

    #[test]
    fn inductance_of_a_round_loop() {
        // By hand: R = 10 mm, a = 0.5 mm: 4 pi (ln 160 - 2) nH.
        let l = inductance(100.0 * PI, 1.0).expect("value");
        assert!((l - 38.644).abs() < 1e-3, "{l}");
        assert_eq!(inductance(0.01, 1.0), None);
        assert_eq!(inductance(0.0, 1.0), None);
    }
}
