// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Capacitance of the traces to planes and to each other (LoHuWiKa#361), for `[parasitics]
//! capacitance = "plane"|"full"`. Format and limits: `docs/api/pcb-coils.md`.
//!
//! Each track is cut into short pieces. A piece has a cross-section: itself, the nearest zone of
//! another net over and under it, and with `full` the parallel tracks next to it. The field of
//! [`section`](super::section) gives its capacitance per length. The sum over the pieces of a
//! branch goes half to each of its ends, that of copper without current to its node.

use std::collections::{BTreeMap, BTreeSet};

use super::section::{Section, Strip, Values};
use super::{short, Owner, Owners, Row};
use crate::board::Board;
use crate::coil::shapes::{self, Shape};
use crate::config::Capacitance;
use crate::dc::raster::{self, track_pieces};
use crate::geom::Pt;
use crate::LayoutError;

/// Length of a piece, mm.
const STEP: f64 = 0.1;
/// Smallest capacitance of a pair, F.
const LEAST: f64 = 1e-15;
/// Tracks count as parallel up to 30 degrees: least cosine.
const PARALLEL: f64 = 0.866;
/// Tracks farther away than this many heights over the plane do not count.
const REACH: f64 = 10.0;

/// A node of a net: its name in the netlist and the number in its tree (0 for ideal nets).
pub type Node = (String, usize);

/// A capacitor of the copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Cap {
    pub a: Node,
    pub b: Node,
    pub farads: f64,
}

/// All capacitances of the nets with a tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Caps {
    pub all: Vec<Cap>,
    /// Lines of the table.
    pub(super) lines: Vec<String>,
    pub(super) warnings: Vec<String>,
}

/// A copper layer in the stack-up, mm from the top.
struct Level {
    name: String,
    top: f64,
    thickness: f64,
}

/// Heights of the copper layers and the dielectric around them.
struct Stack {
    levels: Vec<Level>,
    slabs: Vec<(f64, f64, f64)>,
}

fn stack(board: &Board) -> Result<Stack, LayoutError> {
    let missing = |what: String| {
        let what = format!("capacitance needs the stack-up of the board: {what} is missing");
        LayoutError::input("E1551", what)
    };
    if board.stackup.is_empty() {
        return Err(missing("(stackup ...)".to_owned()));
    }
    let copper = raster::physical_layers(board);
    let is_copper = |name: &str| copper.iter().find(|c| c.0 == name);
    for (name, _) in &copper {
        if !board.stackup.iter().any(|l| l.name == *name) {
            return Err(missing(format!("layer '{name}'")));
        }
    }
    // Without copper there is no trace.
    for l in board.layers.iter().filter(|l| is_copper(&l.name).is_some()) {
        if l.thickness_mm.is_some_and(|t| t <= 0.0) {
            return Err(missing(format!("thickness of '{}'", l.name)));
        }
    }
    let place = |l: &crate::board::StackLayer| is_copper(&l.name).is_some();
    let first = board.stackup.iter().position(place).unwrap_or(0);
    let last = board.stackup.iter().rposition(place).unwrap_or(0);
    let mut out = Stack {
        levels: Vec::new(),
        slabs: Vec::new(),
    };
    let mut y = 0.0;
    // Soft layers flow around the inner copper; a core does not.
    let mut soft: Vec<bool> = Vec::new();
    for l in &board.stackup[first..=last] {
        if let Some((name, thickness)) = is_copper(&l.name) {
            out.levels.push(Level {
                name: name.clone(),
                top: y,
                thickness: *thickness,
            });
            y += thickness;
            continue;
        }
        let parts = if l.parts.is_empty() {
            &[(None, None)][..]
        } else {
            &l.parts[..]
        };
        for (thickness, epsilon) in parts {
            let of = |what: &str| missing(format!("{what} of '{}'", l.name));
            let t = thickness.filter(|t| *t > 0.0);
            let t = t.ok_or_else(|| of("thickness"))?;
            let e = epsilon.filter(|e| *e >= 1.0);
            out.slabs
                .push((y, y + t, e.ok_or_else(|| of("epsilon_r"))?));
            soft.push(l.kind != "core");
            y += t;
        }
    }
    for k in 1..out.levels.len().saturating_sub(1) {
        let (top, end) = (
            out.levels[k].top,
            out.levels[k].top + out.levels[k].thickness,
        );
        let over = out.slabs.iter().position(|s| (s.1 - top).abs() < 1e-9);
        let under = out.slabs.iter().position(|s| (s.0 - end).abs() < 1e-9);
        match (over, under) {
            (Some(a), Some(b)) if soft[b] && !soft[a] => out.slabs[b].0 = top,
            (Some(a), _) => out.slabs[a].1 = end,
            (None, Some(b)) => out.slabs[b].0 = top,
            (None, None) => {}
        }
    }
    Ok(out)
}

/// A zone with its edges sorted into stripes along x: a test looks at one stripe only.
struct Area {
    low: f64,
    stripe: f64,
    edges: Vec<Vec<(Pt, Pt)>>,
}

impl Area {
    fn new(shape: &Shape) -> Self {
        let all = shape.pieces();
        let ends = all.iter().flat_map(|e| [e.0 .1, e.1 .1]);
        let (low, high) = ends.fold((f64::INFINITY, f64::NEG_INFINITY), |a, y| {
            (a.0.min(y), a.1.max(y))
        });
        let count = all.len().clamp(1, 1000);
        let stripe = ((high - low) / count as f64).max(1e-9);
        let mut out = Self {
            low,
            stripe,
            edges: vec![Vec::new(); count],
        };
        for (a, b) in all {
            let from = out.number(a.1.min(b.1));
            let to = out.number(a.1.max(b.1));
            for stripe in &mut out.edges[from..=to] {
                stripe.push((a, b));
            }
        }
        out
    }

    fn number(&self, y: f64) -> usize {
        // Below 0 is 0.
        (((y - self.low) / self.stripe) as usize).min(self.edges.len() - 1)
    }

    /// As [`raster::in_polygon`].
    fn contains(&self, p: Pt) -> bool {
        let crossed = self.edges[self.number(p.1)].iter().filter(|(a, b)| {
            (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0
        });
        crossed.count() % 2 == 1
    }
}

/// Straight copper of a track.
struct Bar<'a> {
    number: usize,
    net: &'a str,
    level: usize,
    a: Pt,
    b: Pt,
    width: f64,
}

impl Bar<'_> {
    fn length(&self) -> f64 {
        (self.b.0 - self.a.0).hypot(self.b.1 - self.a.1)
    }

    /// Unit vector along the bar.
    fn way(&self) -> Pt {
        let l = self.length();
        ((self.b.0 - self.a.0) / l, (self.b.1 - self.a.1) / l)
    }

    /// The place `p` of another bar with the direction across `n` is on this one too.
    fn covers(&self, p: Pt, n: Pt) -> bool {
        self.meets(p, n).is_some_and(|x| x.abs() < self.width / 2.0)
    }

    /// Where both lie, this one counts and `other` does not.
    fn hides(&self, other: &Bar) -> bool {
        let rank = |b: &Bar| (b.width, std::cmp::Reverse(b.number));
        self.net == other.net
            && self.level == other.level
            && rank(self) > rank(other)
            && self.near(other, self.width)
    }

    /// The boxes around both are at most `reach` apart.
    fn near(&self, other: &Bar, reach: f64) -> bool {
        let apart = |of: fn(Pt) -> f64| {
            let ends = |b: &Bar| (of(b.a).min(of(b.b)), of(b.a).max(of(b.b)));
            let (own, far) = (ends(self), ends(other));
            (far.0 - own.1).max(own.0 - far.1)
        };
        apart(|p| p.0) <= reach && apart(|p| p.1) <= reach
    }

    /// Where the line through `p` along `n` meets the middle of the bar, if they are about at a
    /// right angle.
    fn meets(&self, p: Pt, n: Pt) -> Option<f64> {
        let d = self.way();
        let cross = n.0 * d.1 - n.1 * d.0;
        if cross.abs() < PARALLEL {
            return None;
        }
        let (dx, dy) = (self.a.0 - p.0, self.a.1 - p.1);
        let along = (dx * n.1 - dy * n.0) / cross;
        let at = (dx * d.1 - dy * d.0) / cross;
        (along >= 0.0 && along < self.length()).then_some(at)
    }
}

/// What a net of the board is in the netlist.
#[derive(Clone, Copy)]
enum Known<'a> {
    /// Number of the tree.
    Tree(usize),
    Ideal(&'a str),
}

/// One side of a capacitance.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    /// Tree and branch.
    Branch(usize, usize),
    /// Tree and node.
    Node(usize, usize),
    Net(String),
}

/// A piece of a track with its cross-section.
struct Piece {
    end: End,
    length: f64,
    section: usize,
    /// The other conductors of the section: over, under, and the strips.
    above: Option<End>,
    below: Option<End>,
    strips: Vec<Option<End>>,
}

/// Length of all tracks, of those without a plane, and the places of these: level and ends.
type Bare = (f64, f64, Vec<(usize, Pt, Pt)>);

/// The distance `x` between the middles of two tracks for a section; `half`: half of both widths.
/// Next to a track that is not parallel it goes in steps of 5 %, so that the same sections come
/// back; their errors have both signs along the track.
fn stepped(x: f64, half: f64, slanted: bool) -> f64 {
    let fine = |v: f64| (v * 1e6).round() / 1e6;
    if !slanted {
        return fine(x);
    }
    let gap = x.abs() - half;
    if gap <= 0.0 {
        // One over the other.
        let unit = half / 20.0;
        return fine((x / unit).round() * unit);
    }
    let mut step = 1e-3;
    while step < gap {
        step *= 1.05;
    }
    // The nearer one of two steps.
    let near = if step - gap > gap - step / 1.05 {
        step / 1.05
    } else {
        step
    };
    fine((half + near).copysign(x))
}

fn key(s: &Section) -> Vec<u64> {
    let strips = s.strips.iter();
    let numbers = strips.flat_map(|s| [s.x, s.width, s.top, s.thickness]);
    let planes = [s.above, s.below].map(|p| p.unwrap_or(f64::NAN));
    numbers.chain(planes).map(f64::to_bits).collect()
}

/// The values of all `sections`, on several cores.
fn solve(sections: &[Section]) -> Vec<Values> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let cores = cores.min(sections.len()).max(1);
    let mut out: Vec<Option<Values>> = vec![None; sections.len()];
    let work = |w: usize| {
        let mine = (w..sections.len()).step_by(cores);
        mine.map(|k| (k, sections[k].solve())).collect::<Vec<_>>()
    };
    std::thread::scope(|scope| {
        let work = &work;
        let all: Vec<_> = (0..cores).map(|w| scope.spawn(move || work(w))).collect();
        for t in all {
            for (k, v) in t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)) {
                out[k] = Some(v);
            }
        }
    });
    out.into_iter().flatten().collect()
}

/// The capacitances of the trees in `rows`. `names`: the nets of the board for each row, none for
/// copper that has no single node. `owners`: for each tree in the order of `rows`.
pub(super) fn find(
    board: &Board,
    kind: Capacitance,
    rows: &[Row],
    names: &[Vec<&str>],
    owners: &[Owners],
) -> Result<Caps, LayoutError> {
    let mut out = Caps::default();
    if kind == Capacitance::Off {
        return Ok(out);
    }
    let stack = stack(board)?;
    let mut known: BTreeMap<&str, Known> = BTreeMap::new();
    let mut trees = Vec::new();
    for (row, names) in rows.iter().zip(names) {
        let what = match row {
            Row::Tree(t) => {
                trees.push(t);
                Known::Tree(trees.len() - 1)
            }
            Row::Ideal { net, .. } => Known::Ideal(net),
        };
        known.extend(names.iter().map(|n| (*n, what)));
    }
    let level = |name: &str| stack.levels.iter().position(|l| l.name == name);
    let mut bars: Vec<Bar> = Vec::new();
    for t in &board.tracks {
        let (Some(level), Some(net)) = (level(&t.layer), t.net.as_deref()) else {
            continue;
        };
        for w in track_pieces(t.start, t.mid, t.end, STEP).windows(2) {
            let bar = Bar {
                number: bars.len(),
                net,
                level,
                a: w[0],
                b: w[1],
                width: t.width,
            };
            if bar.length() > 0.0 && bar.width > 0.0 {
                bars.push(bar);
            }
        }
    }
    let layers: Vec<String> = stack.levels.iter().map(|l| l.name.clone()).collect();
    let zones = board.zones.iter();
    let planes: Vec<(usize, &str, Area)> = zones
        .flat_map(|z| {
            let net = z.net.as_deref().unwrap_or("");
            let shapes = shapes::zone_shapes(z, &layers).into_iter();
            shapes.filter_map(move |s| Some((level(&s.layer)?, net, Area::new(&s))))
        })
        .collect();
    let height = stack.levels.last().map_or(0.0, |l| l.top + l.thickness);
    let mut found: BTreeMap<Vec<u64>, usize> = BTreeMap::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut pieces: Vec<Piece> = Vec::new();
    let mut strange: BTreeSet<&str> = BTreeSet::new();
    let end = |net: &str, level: usize, p: Pt| match known.get(net)? {
        Known::Ideal(n) => Some(End::Net((*n).to_owned())),
        Known::Tree(t) => match owners[*t].at(&layers[level], p)? {
            Owner::Branch(k) => Some(End::Branch(*t, k)),
            Owner::Node(k) => Some(End::Node(*t, k)),
        },
    };
    // Per tree: length, length without a plane and the places of it.
    let mut bare: Vec<Bare> = vec![(0.0, 0.0, Vec::new()); trees.len()];
    for bar in &bars {
        let Some(Known::Tree(tree)) = known.get(bar.net) else {
            continue;
        };
        let (d, own) = (bar.way(), &stack.levels[bar.level]);
        // The same side for both drawing directions.
        let n = if d.0 > 0.0 || (d.0 == 0.0 && d.1 > 0.0) {
            (-d.1, d.0)
        } else {
            (d.1, -d.0)
        };
        let twins: Vec<&Bar> = bars.iter().filter(|b| b.hides(bar)).collect();
        let count = (bar.length() / STEP).ceil().max(1.0);
        // Only what can be next to this bar.
        let around: Vec<&Bar> = match kind {
            Capacitance::Full => bars
                .iter()
                .filter(|b| b.near(bar, REACH * height + (b.width + bar.width) / 2.0))
                .collect(),
            _ => Vec::new(),
        };
        let length = bar.length() / count;
        for k in 0..count as usize {
            let at = |along: f64, side: f64| {
                let x = bar.a.0 + along * d.0 + side * n.0;
                (x, bar.a.1 + along * d.1 + side * n.1)
            };
            let middle = (k as f64 + 0.5) * length;
            let p = at(middle, 0.0);
            if twins.iter().any(|b| b.covers(p, n)) {
                continue;
            }
            let across = [0.0, -bar.width / 2.0, bar.width / 2.0].map(|s| at(middle, s));
            let plane = |level: usize| {
                // Zones of one net may share the place.
                let on = |p: &Pt| {
                    let mut on = planes.iter().filter(|z| z.0 == level && z.1 != bar.net);
                    on.find(|z| z.2.contains(*p))
                };
                let first = on(&across[0])?;
                let whole = across.iter().all(|p| on(p).is_some_and(|z| z.1 == first.1));
                whole.then_some(first)
            };
            let above = (0..bar.level).rev().find_map(plane);
            let below = (bar.level + 1..stack.levels.len()).find_map(plane);
            let total = &mut bare[*tree];
            total.0 += length;
            if above.is_none() && below.is_none() {
                total.1 += length;
                let (from, to) = (
                    at(middle - length / 2.0, 0.0),
                    at(middle + length / 2.0, 0.0),
                );
                match total.2.last_mut() {
                    Some(l) if l.0 == bar.level && near(l.2, from) => l.2 = to,
                    _ => total.2.push((bar.level, from, to)),
                }
                if kind == Capacitance::Plane {
                    continue;
                }
            }
            for z in [above, below].into_iter().flatten() {
                if !known.contains_key(z.1) {
                    strange.insert(z.1);
                }
            }
            let mut section = Section {
                strips: vec![Strip {
                    x: 0.0,
                    width: bar.width,
                    top: own.top,
                    thickness: own.thickness,
                }],
                above: above.map(|z| stack.levels[z.0].top + stack.levels[z.0].thickness),
                below: below.map(|z| stack.levels[z.0].top),
                slabs: stack.slabs.clone(),
            };
            let mut strips = Vec::new();
            if kind == Capacitance::Full {
                let gaps = [
                    section.above.map(|y| own.top - y),
                    section.below.map(|y| y - own.top - own.thickness),
                ];
                let gap = gaps.into_iter().flatten().fold(f64::NAN, f64::min);
                let reach = REACH * if gap.is_nan() { height } else { gap };
                let first = bar
                    .level
                    .saturating_sub(1)
                    .max(above.map_or(0, |z| z.0 + 1));
                let last = (bar.level + 1).min(below.map_or(layers.len(), |z| z.0) - 1);
                let levels = stack.levels.iter().enumerate();
                for (level, l) in levels.take(last + 1).skip(first) {
                    let sides = beside(&around, bar, level, p, n, reach, &|net| {
                        known.contains_key(net)
                    });
                    for (x, other) in sides {
                        section.strips.push(Strip {
                            x,
                            width: other.width,
                            top: l.top,
                            thickness: l.thickness,
                        });
                        strips.push(end(other.net, level, (p.0 + x * n.0, p.1 + x * n.1)));
                    }
                }
            }
            if above.is_none() && below.is_none() && strips.is_empty() {
                continue;
            }
            let Some(own) = end(bar.net, bar.level, p) else {
                continue;
            };
            let number = *found.entry(key(&section)).or_insert_with(|| {
                sections.push(section);
                sections.len() - 1
            });
            pieces.push(Piece {
                end: own,
                length,
                section: number,
                above: above.and_then(|z| end(z.1, z.0, p)),
                below: below.and_then(|z| end(z.1, z.0, p)),
                strips,
            });
        }
    }
    let values = solve(&sections);
    // From the pieces of the first to the second.
    let mut seen: BTreeMap<(End, End), f64> = BTreeMap::new();
    for p in pieces {
        let v = &values[p.section];
        let mut add = |to: Option<End>, farads: f64| {
            if let Some(to) = to {
                let key = (p.end.clone(), to);
                *seen.entry(key).or_insert(0.0) += farads * p.length * 1e-3;
            }
        };
        add(p.above, v.above);
        add(p.below, v.below);
        for (to, farads) in p.strips.into_iter().zip(&v.strips) {
            add(to, *farads);
        }
    }
    // Two traces have the capacitance of both views, about the same. A wide one may not see all
    // others: the larger value of two nets counts.
    let tree = |e: &End| match e {
        End::Branch(t, _) | End::Node(t, _) => Some(*t),
        End::Net(_) => None,
    };
    let mut views: BTreeMap<(usize, usize), f64> = BTreeMap::new();
    for ((a, b), farads) in &seen {
        if let (Some(a), Some(b)) = (tree(a), tree(b)) {
            *views.entry((a, b)).or_insert(0.0) += farads;
        }
    }
    let mut pairs: BTreeMap<(End, End), f64> = BTreeMap::new();
    for ((a, b), farads) in seen {
        if let (Some(t), Some(u)) = (tree(&a), tree(&b)) {
            let view = |k: (usize, usize)| views.get(&k).copied().unwrap_or(0.0);
            let (own, other) = (view((t, u)), view((u, t)));
            if own < other || (own == other && t > u) {
                continue;
            }
        }
        let key = if a <= b { (a, b) } else { (b, a) };
        *pairs.entry(key).or_insert(0.0) += farads;
    }
    let before = pairs.len();
    pairs.retain(|_, farads| *farads >= LEAST);
    let left_out = before - pairs.len();
    let net = |e: &End| match e {
        End::Branch(t, _) | End::Node(t, _) => trees[*t].net.clone(),
        End::Net(n) => n.clone(),
    };
    let nodes = |e: &End| match e {
        End::Branch(t, k) => {
            let b = &trees[*t].branches[*k];
            vec![(net(e), b.a), (net(e), b.b)]
        }
        End::Node(_, k) => vec![(net(e), *k)],
        End::Net(n) => vec![(n.clone(), 0)],
    };
    let mut caps: BTreeMap<(Node, Node), f64> = BTreeMap::new();
    let mut sums: BTreeMap<(String, String), f64> = BTreeMap::new();
    for ((a, b), farads) in &pairs {
        *sums.entry((net(a), net(b))).or_insert(0.0) += farads;
        let (from, to) = (nodes(a), nodes(b));
        let part = farads / (from.len() * to.len()) as f64;
        for a in &from {
            for b in &to {
                *caps.entry((a.clone(), b.clone())).or_insert(0.0) += part;
            }
        }
    }
    let caps = caps.into_iter();
    out.all = caps.map(|((a, b), farads)| Cap { a, b, farads }).collect();
    let what = match kind {
        Capacitance::Full => "to planes and to parallel traces",
        _ => "to planes",
    };
    out.lines.push(format!(
        "capacitance {what}, from the cross-sections of the traces"
    ));
    for ((a, b), farads) in &sums {
        out.lines
            .push(format!("{a} to {b}: {} pF", short(farads * 1e12)));
    }
    for (t, (all, without, places)) in trees.iter().zip(&bare) {
        if places.is_empty() {
            continue;
        }
        let one = |(l, a, b): &(usize, Pt, Pt)| {
            let (x, y) = (
                format!("({:.2}, {:.2})", a.0, a.1),
                format!("({:.2}, {:.2})", b.0, b.1),
            );
            format!("{} {x} to {y}", layers[*l])
        };
        let mut text: Vec<String> = places.iter().take(4).map(one).collect();
        if places.len() > text.len() {
            text.push(format!("{} more", places.len() - text.len()));
        }
        out.lines.push(format!(
            "{}: no plane over or under {without:.2} of {all:.2} mm: {}",
            t.net,
            text.join("; ")
        ));
    }
    if left_out > 0 {
        out.lines
            .push(format!("{left_out} pairs below 1 fF left out"));
    }
    for n in strange {
        let what = "is no node of the netlist; the capacitance to it is left out";
        let plane = if n.is_empty() {
            "a plane without a net".to_owned()
        } else {
            format!("plane '{n}'")
        };
        out.warnings.push(format!("{plane} {what}"));
    }
    Ok(out)
}

fn near(a: Pt, b: Pt) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) < 1e-6
}

/// Most tracks of a neighbouring layer in one section.
const MOST: usize = 6;

/// The parallel tracks of other nets on `level` at the place `p` of `own`, with their distance
/// along `n`. On the own layer the nearest one on each side; copper of the own net ends the view.
/// On another layer the nearest ones, as far as they do not touch each other.
fn beside<'a>(
    bars: &[&'a Bar<'a>],
    own: &Bar,
    level: usize,
    p: Pt,
    n: Pt,
    reach: f64,
    counts: &dyn Fn(&str) -> bool,
) -> Vec<(f64, &'a Bar<'a>)> {
    let same = level == own.level;
    let mut found: Vec<(f64, &Bar)> = Vec::new();
    for b in bars.iter().copied().filter(|b| b.level == level) {
        let Some(x) = b.meets(p, n) else { continue };
        let gap = x.abs() - (own.width + b.width) / 2.0;
        // On the own layer copper that touches is no neighbour.
        if gap > reach || (same && gap <= 0.0) {
            continue;
        }
        if if same {
            b.net == own.net || counts(b.net)
        } else {
            b.net != own.net && counts(b.net)
        } {
            let w = own.way();
            let d = b.way();
            let slanted = (w.0 * d.1 - w.1 * d.0).abs() > 1e-9;
            found.push((stepped(x, (own.width + b.width) / 2.0, slanted), b));
        }
    }
    let face = |x: &(f64, &Bar)| x.0.abs() - x.1.width / 2.0;
    found.sort_by(|a, b| face(a).total_cmp(&face(b)).then(a.0.total_cmp(&b.0)));
    if same {
        let side = |right: bool| found.iter().find(|x| (x.0 > 0.0) == right).copied();
        let sides = [side(false), side(true)].into_iter().flatten();
        return sides.filter(|s| s.1.net != own.net).collect();
    }
    let mut out: Vec<(f64, &Bar)> = Vec::new();
    for x in found {
        let apart = |y: &(f64, &Bar)| (x.0 - y.0).abs() > (x.1.width + y.1.width) / 2.0;
        if out.len() < MOST && out.iter().all(apart) {
            out.push(x);
        }
    }
    out
}
