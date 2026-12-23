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
use crate::copper::{Graph, SAME};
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
    let n = points.len();
    let mut meet = Vec::new();
    for i in 0..n {
        for k in i + 2..n {
            let (c, d) = (points[k], points[(k + 1) % n]);
            meet.extend(crossing(points[i], points[i + 1], c, d));
        }
    }
    let crossed = changes_sides(&corners(points, &meet));
    if crossed {
        (area_by_turns(points, &meet), true)
    } else {
        (geom::polygon_area(points), false)
    }
}

/// The closed line with a corner at every place where it meets itself, and without the pieces
/// that it runs there and back (LoHuWiKa#265). Corners at one place are equal.
fn corners(points: &[Pt], meet: &[Pt]) -> Vec<Pt> {
    let mut places: Vec<Pt> = Vec::new();
    let mut place = |p: &Pt| {
        let known = places.iter().find(|q| geom::dist(**q, *p) < SAME);
        known.copied().unwrap_or_else(|| {
            places.push(*p);
            *p
        })
    };
    let ends: Vec<Pt> = points.iter().map(&mut place).collect();
    meet.iter().for_each(|p| {
        place(p);
    });
    let mut out: Vec<Pt> = Vec::new();
    for (i, &a) in ends.iter().enumerate() {
        let b = ends[(i + 1) % ends.len()];
        let mut on: Vec<(f64, Pt)> = places
            .iter()
            .map(|p| (geom::foot(*p, a, b), *p))
            .filter(|(foot, p)| geom::dist(*foot, *p) < SAME)
            .map(|(foot, p)| (geom::dist(a, foot), p))
            .collect();
        on.sort_by(|x, y| x.0.total_cmp(&y.0));
        for (_, p) in on {
            if out.len() > 1 && out[out.len() - 2] == p {
                out.pop();
            } else if out.last() != Some(&p) {
                out.push(p);
            }
        }
    }
    // The same where the end meets the start.
    let mut from = 0;
    while out.len() > from + 1 {
        let last = out.len() - 1;
        if out[last] == out[from] || out[last - 1] == out[from] {
            out.pop();
        } else if out[last] == out[from + 1] {
            from += 1;
        } else {
            break;
        }
    }
    out.split_off(from)
}

/// Whether two parts of the closed line of [`corners`] change sides where they meet: in one
/// corner, or along a piece that both take. A line that only touches itself stays on its side.
fn changes_sides(p: &[Pt]) -> bool {
    let n = p.len();
    // Step `k` from corner `i`, forwards or backwards.
    let at = |i: usize, k: usize, forwards: bool| {
        p[if forwards {
            i + k
        } else {
            i + n * (k / n + 1) - k
        } % n]
    };
    // Around `c` in the direction from x to y, starting at `s`: whether `u` comes before `v`.
    let before = |c: Pt, s: Pt, u: Pt, v: Pt| {
        let turn = |a: Pt, b: Pt| (a.0 - c.0) * (b.1 - c.1) - (a.1 - c.1) * (b.0 - c.0);
        let far = |a: Pt| turn(s, a) < 0.0;
        if far(u) == far(v) {
            turn(u, v) > 0.0
        } else {
            far(v)
        }
    };
    let meets = |i: usize, k: usize, same: bool| {
        // One part goes a, start ... end, b. The other one: c, start ... end, d.
        let (a, c) = (at(i, 1, false), at(k, 1, !same));
        if a == c {
            // Not the start of the common piece.
            return false;
        }
        let common = (1..n).take_while(|m| at(i, *m, true) == at(k, *m, same));
        let m = common.count();
        let (b, d) = (at(i, m + 1, true), at(k, m + 1, same));
        let (start, end) = (p[i], at(i, m, true));
        if m > 0 {
            before(start, at(i, 1, true), a, c) == before(end, at(i, m - 1, true), b, d)
        } else {
            // A common piece in the other direction is found with the other `same`.
            same && a != d && b != c && before(start, a, c, b) != before(start, a, d, b)
        }
    };
    (0..n).any(|i| {
        let mut others = (0..n).filter(|k| *k != i && p[*k] == p[i]);
        others.any(|k| meets(i, k, true) || meets(i, k, false))
    })
}

/// Area inside of a closed line that crosses itself at the points `meet`: every part positive,
/// and as often as the line runs around it. In strips from crossing or corner to the next one:
/// inside of a strip no two pieces cross.
fn area_by_turns(points: &[Pt], meet: &[Pt]) -> f64 {
    let mut x: Vec<f64> = points.iter().chain(meet).map(|p| p.0).collect();
    x.sort_by(f64::total_cmp);
    x.dedup();
    let next = points.iter().cycle().skip(1);
    let pieces: Vec<(Pt, Pt)> = points.iter().copied().zip(next.copied()).collect();
    let mut sum = 0.0;
    for w in x.windows(2) {
        let middle = (w[0] + w[1]) / 2.0;
        // Where the pieces pass the middle of the strip, and their direction.
        let mut on: Vec<(f64, i32)> = pieces
            .iter()
            .filter(|(a, b)| a.0.min(b.0) <= w[0] && a.0.max(b.0) >= w[1])
            .map(|(a, b)| {
                let y = a.1 + (middle - a.0) / (b.0 - a.0) * (b.1 - a.1);
                (y, if a.0 < b.0 { 1 } else { -1 })
            })
            .collect();
        on.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut turns = 0;
        for k in on.windows(2) {
            turns += k[0].1;
            sum += f64::from(turns.abs()) * (k[1].0 - k[0].0) * (w[1] - w[0]);
        }
    }
    sum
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

/// `U1.7`: how the config names a pad.
pub(crate) fn address((f, p): Place<'_>) -> String {
    format!("{}.{}", f.reference, p.number)
}

/// Way along the copper. `Err`: the two pads that are not connected.
pub(crate) fn routed<'a, S: AsRef<str>>(
    board: &'a Board,
    pads: &[(S, Place<'a>)],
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
        let gap = || (from.as_ref().to_owned(), to.as_ref().to_owned());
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
pub(crate) fn placement<S>(pads: &[(S, Place<'_>)]) -> Way {
    Way {
        points: pads.iter().map(|(_, (_, p))| p.pos).collect(),
        ..Way::default()
    }
}

/// Whether some pads are only on the front and others only on the back.
pub(crate) fn both_sides<S>(pads: &[(S, Place<'_>)]) -> bool {
    let only = |p: &Pad, on: &str, off: &str| p.on_layer(on) && !p.on_layer(off);
    let side = |on, off| pads.iter().any(|(_, (_, p))| only(p, on, off));
    side("F.Cu", "B.Cu") && side("B.Cu", "F.Cu")
}

/// The CSV of `lohuwika run`.
pub(crate) struct Simulation {
    file: String,
    names: Vec<String>,
    /// Number of the line and its values.
    rows: Vec<(usize, Vec<f64>)>,
}

fn bad_result(file: &str, why: &str) -> LayoutError {
    LayoutError::input(
        "E0712",
        format!("cannot read simulation result '{file}': {why}"),
    )
}

impl Simulation {
    pub(crate) fn read(path: &Path) -> Result<Self, LayoutError> {
        let file = path.display().to_string();
        let bad = |why: String| bad_result(&file, &why);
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
                Ok(r) if r.len() == names.len() => rows.push((k + 1, r)),
                _ => return Err(bad(format!("line {} is no row of numbers", k + 1))),
            }
        }
        Ok(Self { file, names, rows })
    }

    /// Largest slope of `signal`, A/ns. E0712 when the file has none: a value that is not finite, or no
    /// two rows with a time between them (LoHuWiKa#307).
    pub(crate) fn slope(&self, signal: &str) -> Result<f64, LayoutError> {
        let same = |n: &String| n.eq_ignore_ascii_case(signal);
        let Some(k) = self.names.iter().position(same) else {
            let text = format!("signal '{signal}' not in '{}'", self.file);
            return Err(LayoutError::input("E0711", text));
        };
        let name = &self.names[k];
        for (line, r) in &self.rows {
            for c in [0, k] {
                if !r[c].is_finite() {
                    let why = format!(
                        "line {line}, column '{}': {} is no finite number",
                        self.names[c], r[c]
                    );
                    return Err(bad_result(&self.file, &why));
                }
            }
        }
        let mut steepest: Option<f64> = None;
        let mut from = 0;
        for (_, r) in &self.rows {
            let first = &self.rows[from].1;
            let time = r[0] - first[0];
            if time >= SHORTEST {
                let slope = ((r[k] - first[k]) / time).abs();
                steepest = Some(steepest.map_or(slope, |s| s.max(slope)));
                from += 1;
                while self.rows[from].1[0] < r[0] {
                    from += 1;
                }
            }
        }
        let why = match steepest {
            Some(s) if s.is_finite() => return Ok(s * 1e-9),
            Some(_) => format!("column '{name}': the slope is too large for a number"),
            None => {
                format!("column '{name}' has no slope: it needs two rows at least 1 ps apart")
            }
        };
        Err(bad_result(&self.file, &why))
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
            findings.push(J::finding(kind, name, message));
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

    /// Area by counting: the turns around the middle of each cell of a grid of 1 mm. For lines
    /// along the grid it is exact. Second result: whether all turns have one direction.
    fn counted(p: &[Pt]) -> (f64, bool) {
        let (mut sum, mut left, mut right) = (0, false, false);
        for x in -10..20 {
            for y in -10..20 {
                let c = (f64::from(x) + 0.5, f64::from(y) + 0.5);
                let mut turns = 0_i32;
                for (k, a) in p.iter().enumerate() {
                    let b = p[(k + 1) % p.len()];
                    if a.0 == b.0 && a.0 > c.0 && (a.1 > c.1) != (b.1 > c.1) {
                        turns += if b.1 > a.1 { 1 } else { -1 };
                    }
                }
                sum += turns.abs();
                left |= turns < 0;
                right |= turns > 0;
            }
        }
        (f64::from(sum), !(left && right))
    }

    /// The same line from another corner, backwards and mirrored gives the same.
    fn check(p: &[Pt], want: f64, crosses: bool) {
        let mut all = vec![p.to_vec()];
        all.push(p.iter().rev().copied().collect());
        all.push(p.iter().map(|q| (q.1, q.0)).collect());
        // Turned by an angle with the sides 3, 4, 5: no piece stays along an axis.
        let turned = |q: &Pt| (0.6 * q.0 - 0.8 * q.1, 0.8 * q.0 + 0.6 * q.1);
        all.push(p.iter().map(turned).collect());
        for mut q in all {
            for _ in 0..q.len() {
                q.rotate_left(1);
                let (a, crossed) = area(&q);
                assert!((a - want).abs() < 1e-9, "{a} {want} {q:?}");
                assert_eq!(crossed, crosses, "{q:?}");
                if !crosses {
                    assert_eq!(a.to_bits(), geom::polygon_area(&q).to_bits());
                }
            }
        }
    }

    /// LoHuWiKa#265 R1, R2.
    #[test]
    fn crossing_in_a_corner() {
        let (a, b, c, d, m) = (
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (5.0, 5.0),
        );
        // In a corner of one part, on the middle of the other; then in a corner of both.
        check(&[a, m, c, b, d], 50.0, true);
        check(&[a, m, c, b, m, d], 50.0, true);
        // Two crossings in corners: 4 + 4 + 4.
        let three = [
            (0.0, 0.0),
            (2.0, 0.0),
            (2.0, 2.0),
            (2.0, 4.0),
            (4.0, 4.0),
            (6.0, 4.0),
            (6.0, 6.0),
            (4.0, 6.0),
            (4.0, 4.0),
            (4.0, 2.0),
            (2.0, 2.0),
            (0.0, 2.0),
        ];
        check(&three, 12.0, true);
        assert_eq!(counted(&three).0, 12.0);
        // Three lines through one corner: six triangles, the line takes every second one.
        let star = [
            (-4.0, 0.0),
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 0.0),
            (-4.0, -4.0),
            (0.0, -4.0),
            (0.0, 0.0),
            (0.0, 4.0),
            (-4.0, 4.0),
        ];
        check(&star, 8.0 + 8.0 + 16.0, true);
        // Two squares on both ends of a piece that the way takes there and back. In one direction
        // both, then no crossing; else the way changes sides along the piece.
        let same = [
            (4.0, 0.0),
            (6.0, 0.0),
            (6.0, -2.0),
            (8.0, -2.0),
            (8.0, 0.0),
            (6.0, 0.0),
            (4.0, 0.0),
            (4.0, 2.0),
            (2.0, 2.0),
            (2.0, 0.0),
        ];
        let mut other = same;
        other[2..5].reverse();
        assert_eq!((counted(&same), counted(&other).0), ((8.0, true), 8.0));
        check(&same, 8.0, false);
        check(&other, 8.0, true);
        // Twice around the inner square, once around the outer one.
        let coil = [
            (0.0, 0.0),
            (6.0, 0.0),
            (6.0, 6.0),
            (2.0, 6.0),
            (2.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
        ];
        check(&coil, counted(&coil).0, true);
    }

    /// LoHuWiKa#265 R3: also the bits of the area stay.
    #[test]
    fn touching_is_no_crossing() {
        // Two triangles that touch in a corner.
        let m = (5.0, 5.0);
        let touch = [(0.0, 0.0), m, (10.0, 0.0), (10.0, 10.0), m, (0.0, 10.0)];
        check(&touch, 50.0, false);
        // A corner on the middle of another piece, from inside and from outside.
        let inside = [(0.0, 0.0), (8.0, 0.0), (8.0, 6.0), (4.0, 0.0), (0.0, 6.0)];
        check(&inside, 24.0, false);
        // To a corner and back the same way, also with a branch on it and across another piece.
        let square = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)];
        let mut back = square.to_vec();
        back.extend([(0.0, 5.0), (3.0, 5.0), (7.0, 5.0), (3.0, 5.0), (0.0, 5.0)]);
        check(&back, 100.0, false);
        back[6] = (15.0, 5.0);
        check(&back, 100.0, false);
        // All of the way there and back, and a loop taken twice.
        check(&[(0.0, 0.0), (5.0, 5.0), (9.0, 9.0), m], 0.0, false);
        check(&[square, square].concat(), 200.0, false);
        // A corner less than 1 um on the other side is the same place.
        let mut near = inside;
        near[3].1 = -1e-2;
        assert!(area(&near).1);
        near[3].1 = -1e-4;
        assert!(!area(&near).1);
        // Pads at one place, and too few of them.
        check(&[square[0], square[0], square[1], square[2]], 50.0, false);
        for n in 0..3 {
            assert_eq!(area(&square[..n]), (0.0, false));
        }
        assert_eq!(area(&[m; 5]), (0.0, false));
    }

    /// Random ways along a small grid meet themselves in corners and along pieces.
    #[test]
    fn area_of_random_ways_by_counting() {
        let mut state = 265_u32;
        let mut random = |n: u32| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            f64::from((state >> 16) % n)
        };
        let mut seen = [0; 2];
        for _ in 0..5_000 {
            let mut p = vec![(random(6), random(6))];
            for _ in 0..2 + random(5) as usize {
                let (x, y) = (random(6), random(6));
                p.extend([(x, p[p.len() - 1].1), (x, y)]);
            }
            // Back to the start along the grid.
            p.push((p[0].0, p[p.len() - 1].1));
            let ((a, crossed), (want, one_way)) = (area(&p), counted(&p));
            assert!((a - want).abs() < 1e-9, "{a} {want} {p:?}");
            assert!(crossed || one_way, "{p:?}");
            seen[usize::from(crossed)] += 1;
        }
        assert!(seen.iter().all(|n| *n > 500), "{seen:?}");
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
