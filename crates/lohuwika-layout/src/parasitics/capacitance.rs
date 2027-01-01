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
use super::{on_cores, short, NetTree, Owner, Owners, Row};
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
    length: f64,
    /// Unit vector along the bar.
    way: Pt,
}

impl Bar<'_> {
    /// Unit vector across the bar, to the same side for both drawing directions.
    fn across(&self) -> Pt {
        let d = self.way;
        if d.0 > 0.0 || (d.0 == 0.0 && d.1 > 0.0) {
            (-d.1, d.0)
        } else {
            (d.1, -d.0)
        }
    }

    /// The place `along` the bar and `side` of its middle along `n`.
    fn at(&self, along: f64, side: f64, n: Pt) -> Pt {
        let (a, d) = (self.a, self.way);
        (
            a.0 + along * d.0 + side * n.0,
            a.1 + along * d.1 + side * n.1,
        )
    }

    /// The place `p` of another bar with the direction across `n` is on this one too.
    fn covers(&self, p: Pt, n: Pt) -> bool {
        self.meets(p, n).is_some_and(|x| x.abs() < self.width / 2.0)
    }

    /// Where both lie, this one counts and `other` does not.
    fn hides(&self, other: &Bar) -> bool {
        let rank = |b: &Bar| (b.width, std::cmp::Reverse(b.number));
        self.level == other.level
            && self.near(other, self.width)
            && self.net == other.net
            && rank(self) > rank(other)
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
        let d = self.way;
        let cross = n.0 * d.1 - n.1 * d.0;
        if cross.abs() < PARALLEL {
            return None;
        }
        let (dx, dy) = (self.a.0 - p.0, self.a.1 - p.1);
        let along = (dx * n.1 - dy * n.0) / cross;
        let at = (dx * d.1 - dy * d.0) / cross;
        (along >= 0.0 && along < self.length).then_some(at)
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End<'a> {
    /// Tree and branch.
    Branch(usize, usize),
    /// Tree and node.
    Node(usize, usize),
    Net(&'a str),
}

/// A piece of a track with its cross-section.
struct Piece<'a> {
    end: End<'a>,
    length: f64,
    section: usize,
    /// The other conductors of the section: over, under, and the strips.
    above: Option<End<'a>>,
    below: Option<End<'a>>,
    strips: Vec<Option<End<'a>>>,
}

/// The tracks of a net and how much of them has no plane.
#[derive(Clone, Default)]
struct Bare {
    length: f64,
    without: f64,
    /// Places without a plane: level and ends.
    places: Vec<(usize, Pt, Pt)>,
}

impl Bare {
    /// Another piece without a plane, joined to the last one if it goes on there.
    fn add(&mut self, length: f64, level: usize, from: Pt, to: Pt) {
        self.without += length;
        match self.places.last_mut() {
            Some(l) if l.0 == level && same_place(l.2, from) => l.2 = to,
            _ => self.places.push((level, from, to)),
        }
    }

    /// The line of the table.
    fn text(&self, net: &str, layers: &[String]) -> String {
        let one = |(l, a, b): &(usize, Pt, Pt)| {
            format!(
                "{} ({:.2}, {:.2}) to ({:.2}, {:.2})",
                layers[*l], a.0, a.1, b.0, b.1
            )
        };
        let mut text: Vec<String> = self.places.iter().take(4).map(one).collect();
        if self.places.len() > text.len() {
            text.push(format!("{} more", self.places.len() - text.len()));
        }
        format!(
            "{net}: no plane over or under {:.2} of {:.2} mm: {}",
            self.without,
            self.length,
            text.join("; ")
        )
    }
}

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
    on_cores(sections.len(), |k| sections[k].solve())
}

/// The copper of the board as the sections see it.
struct Copper<'a> {
    stack: Stack,
    /// Names of the copper layers by level.
    layers: Vec<String>,
    /// Nets of the board that the netlist has.
    known: BTreeMap<&'a str, Known<'a>>,
    /// For each tree.
    owners: &'a [Owners],
    bars: Vec<Bar<'a>>,
    /// Level, net and shape of the zones.
    planes: Vec<(usize, &'a str, Area)>,
}

/// All pieces with their sections, each different section once.
struct Cut<'a, 'c> {
    sections: Vec<Section<'c>>,
    pieces: Vec<Piece<'a>>,
    /// For each tree.
    bare: Vec<Bare>,
    /// Nets of planes that are no node of the netlist.
    strange: BTreeSet<&'a str>,
}

impl<'a> Copper<'a> {
    fn new(
        board: &'a Board,
        known: BTreeMap<&'a str, Known<'a>>,
        owners: &'a [Owners],
    ) -> Result<Self, LayoutError> {
        let stack = stack(board)?;
        let level = |name: &str| stack.levels.iter().position(|l| l.name == name);
        let mut bars: Vec<Bar> = Vec::new();
        for t in &board.tracks {
            let (Some(level), Some(net)) = (level(&t.layer), t.net.as_deref()) else {
                continue;
            };
            for w in track_pieces(t.start, t.mid, t.end, STEP).windows(2) {
                let (a, b) = (w[0], w[1]);
                let length = (b.0 - a.0).hypot(b.1 - a.1);
                if length > 0.0 && t.width > 0.0 {
                    bars.push(Bar {
                        number: bars.len(),
                        net,
                        level,
                        a,
                        b,
                        width: t.width,
                        length,
                        way: ((b.0 - a.0) / length, (b.1 - a.1) / length),
                    });
                }
            }
        }
        let layers: Vec<String> = stack.levels.iter().map(|l| l.name.clone()).collect();
        let mut planes = Vec::new();
        for z in &board.zones {
            let net = z.net.as_deref().unwrap_or("");
            for s in shapes::zone_shapes(z, &layers) {
                planes.extend(level(&s.layer).map(|l| (l, net, Area::new(&s))));
            }
        }
        Ok(Self {
            stack,
            layers,
            known,
            owners,
            bars,
            planes,
        })
    }

    /// What the copper of `net` at `p` is in the netlist.
    fn end(&self, net: &str, level: usize, p: Pt) -> Option<End<'a>> {
        match self.known.get(net)? {
            Known::Ideal(n) => Some(End::Net(n)),
            Known::Tree(t) => match self.owners[*t].at(&self.layers[level], p)? {
                Owner::Branch(k) => Some(End::Branch(*t, k)),
                Owner::Node(k) => Some(End::Node(*t, k)),
            },
        }
    }

    /// Level and net of the zone of another net than `own` on `level` that holds all places
    /// `across` a track.
    fn plane(&self, own: &str, level: usize, across: &[Pt; 3]) -> Option<(usize, &'a str)> {
        // Zones of one net may share the place.
        let on = |p: &Pt| {
            let mut on = self.planes.iter().filter(|z| z.0 == level && z.1 != own);
            on.find(|z| z.2.contains(*p)).map(|z| z.1)
        };
        let first = on(&across[0])?;
        let whole = across.iter().all(|p| on(p) == Some(first));
        whole.then_some((level, first))
    }

    fn cut(&self, kind: Capacitance, trees: usize) -> Cut<'a, '_> {
        let levels = &self.stack.levels;
        let height = levels.last().map_or(0.0, |l| l.top + l.thickness);
        let mut out = Cut {
            sections: Vec::new(),
            pieces: Vec::new(),
            bare: vec![Bare::default(); trees],
            strange: BTreeSet::new(),
        };
        let mut found: BTreeMap<Vec<u64>, usize> = BTreeMap::new();
        for bar in &self.bars {
            let Some(Known::Tree(tree)) = self.known.get(bar.net) else {
                continue;
            };
            let n = bar.across();
            let twins: Vec<&Bar> = self.bars.iter().filter(|b| b.hides(bar)).collect();
            // Only what can be next to this bar.
            let around: Vec<&Bar> = if kind == Capacitance::Full {
                let reach = |b: &Bar| REACH * height + (b.width + bar.width) / 2.0;
                let all = self.bars.iter();
                all.filter(|b| b.near(bar, reach(b))).collect()
            } else {
                Vec::new()
            };
            let count = (bar.length / STEP).ceil().max(1.0);
            let length = bar.length / count;
            for k in 0..count as usize {
                let middle = (k as f64 + 0.5) * length;
                let p = bar.at(middle, 0.0, n);
                if twins.iter().any(|b| b.covers(p, n)) {
                    continue;
                }
                let across = [0.0, -bar.width / 2.0, bar.width / 2.0].map(|s| bar.at(middle, s, n));
                let plane = |level: usize| self.plane(bar.net, level, &across);
                let above = (0..bar.level).rev().find_map(plane);
                let below = (bar.level + 1..levels.len()).find_map(plane);
                let bare = &mut out.bare[*tree];
                bare.length += length;
                if above.is_none() && below.is_none() {
                    let end = |along: f64| bar.at(along, 0.0, n);
                    let (from, to) = (end(middle - length / 2.0), end(middle + length / 2.0));
                    bare.add(length, bar.level, from, to);
                    if kind == Capacitance::Plane {
                        continue;
                    }
                }
                let nets = [above, below].into_iter().flatten().map(|z| z.1);
                let strange = nets.filter(|net| !self.known.contains_key(net));
                out.strange.extend(strange);
                let (section, strips) = self.section(kind, bar, &around, (p, n), [above, below]);
                if above.is_none() && below.is_none() && strips.is_empty() {
                    continue;
                }
                let Some(own) = self.end(bar.net, bar.level, p) else {
                    continue;
                };
                let number = *found.entry(key(&section)).or_insert_with(|| {
                    out.sections.push(section);
                    out.sections.len() - 1
                });
                out.pieces.push(Piece {
                    end: own,
                    length,
                    section: number,
                    above: above.and_then(|z| self.end(z.1, z.0, p)),
                    below: below.and_then(|z| self.end(z.1, z.0, p)),
                    strips,
                });
            }
        }
        out
    }

    /// The section of `bar` at a place with the direction across, and the ends of its other
    /// strips. `planes`: over and under the bar.
    fn section(
        &self,
        kind: Capacitance,
        bar: &Bar,
        around: &[&Bar],
        (p, n): (Pt, Pt),
        planes: [Option<(usize, &str)>; 2],
    ) -> (Section<'_>, Vec<Option<End<'a>>>) {
        let levels = &self.stack.levels;
        let own = &levels[bar.level];
        let [above, below] = planes.map(|z| z.map(|z| z.0));
        let mut section = Section {
            strips: vec![Strip {
                x: 0.0,
                width: bar.width,
                top: own.top,
                thickness: own.thickness,
            }],
            above: above.map(|z| levels[z].top + levels[z].thickness),
            below: below.map(|z| levels[z].top),
            slabs: &self.stack.slabs,
        };
        let mut ends = Vec::new();
        if kind != Capacitance::Full {
            return (section, ends);
        }
        let gaps = [
            section.above.map(|y| own.top - y),
            section.below.map(|y| y - own.top - own.thickness),
        ];
        let gap = gaps.into_iter().flatten().fold(f64::NAN, f64::min);
        let height = levels.last().map_or(0.0, |l| l.top + l.thickness);
        let reach = REACH * if gap.is_nan() { height } else { gap };
        // The own layer and its neighbours, as far as no plane is between.
        let first = bar.level.saturating_sub(1).max(above.map_or(0, |z| z + 1));
        let last = (bar.level + 1).min(below.unwrap_or(levels.len()) - 1);
        for (level, l) in levels.iter().enumerate().take(last + 1).skip(first) {
            let counts = |net: &str| self.known.contains_key(net);
            for (x, other) in beside(around, bar, level, p, n, reach, &counts) {
                section.strips.push(Strip {
                    x,
                    width: other.width,
                    top: l.top,
                    thickness: l.thickness,
                });
                ends.push(self.end(other.net, level, (p.0 + x * n.0, p.1 + x * n.1)));
            }
        }
        (section, ends)
    }
}

/// The capacitance between each two ends, F.
type Pairs<'a> = BTreeMap<(End<'a>, End<'a>), f64>;

/// The sum of the pieces.
fn pairs<'a>(pieces: &[Piece<'a>], values: &[Values]) -> Pairs<'a> {
    // From the pieces of the first to the second.
    let mut seen: Pairs = BTreeMap::new();
    for p in pieces {
        let v = &values[p.section];
        let mut add = |to: Option<End<'a>>, farads: f64| {
            if let Some(to) = to {
                *seen.entry((p.end, to)).or_insert(0.0) += farads * p.length * 1e-3;
            }
        };
        add(p.above, v.above);
        add(p.below, v.below);
        for (to, farads) in p.strips.iter().zip(&v.strips) {
            add(*to, *farads);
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
    let mut out: Pairs = BTreeMap::new();
    for ((a, b), farads) in seen {
        if let (Some(t), Some(u)) = (tree(&a), tree(&b)) {
            let view = |k: (usize, usize)| views.get(&k).copied().unwrap_or(0.0);
            let (own, other) = (view((t, u)), view((u, t)));
            if own < other || (own == other && t > u) {
                continue;
            }
        }
        *out.entry((a.min(b), a.max(b))).or_insert(0.0) += farads;
    }
    out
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
    let mut known: BTreeMap<&str, Known> = BTreeMap::new();
    let mut trees: Vec<&NetTree> = Vec::new();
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
    let copper = Copper::new(board, known, owners)?;
    let cut = copper.cut(kind, trees.len());
    let mut pairs = pairs(&cut.pieces, &solve(&cut.sections));
    let before = pairs.len();
    pairs.retain(|_, farads| *farads >= LEAST);
    let left_out = before - pairs.len();
    // The name of the net and the nodes that share the capacitance.
    let nodes = |e: &End| match e {
        End::Branch(t, k) => {
            let b = &trees[*t].branches[*k];
            (trees[*t].net.clone(), vec![b.a, b.b])
        }
        End::Node(t, k) => (trees[*t].net.clone(), vec![*k]),
        End::Net(n) => ((*n).to_owned(), vec![0]),
    };
    let mut caps: BTreeMap<(Node, Node), f64> = BTreeMap::new();
    let mut sums: BTreeMap<(String, String), f64> = BTreeMap::new();
    for ((a, b), farads) in &pairs {
        let ((a, from), (b, to)) = (nodes(a), nodes(b));
        let part = farads / (from.len() * to.len()) as f64;
        for i in &from {
            for j in &to {
                let key = ((a.clone(), *i), (b.clone(), *j));
                *caps.entry(key).or_insert(0.0) += part;
            }
        }
        *sums.entry((a, b)).or_insert(0.0) += farads;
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
    let bare = trees.iter().zip(&cut.bare);
    let bare = bare.filter(|(_, b)| !b.places.is_empty());
    out.lines
        .extend(bare.map(|(t, b)| b.text(&t.net, &copper.layers)));
    if left_out > 0 {
        out.lines
            .push(format!("{left_out} pairs below 1 fF left out"));
    }
    for n in cut.strange {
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

fn same_place(a: Pt, b: Pt) -> bool {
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
        let ends_the_view = same && b.net == own.net;
        if ends_the_view || (b.net != own.net && counts(b.net)) {
            let (w, d) = (own.way, b.way);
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
