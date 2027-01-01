// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Resistance and inductance of the traces between the pads of a net (LoHuWiKa#360), for
//! `.board "<file>" parasitics=selected|full`. Format: `docs/api/pcb-coils.md`.
//!
//! The solver of the tool `dc` gives the current of 1 A from every pad to the first one. From the
//! voltages follows the resistance between each two pads, and from these the [`tree`] of the net.
//! The current in a branch is the part that all ways over this branch have in common; its
//! magnetic energy is the partial inductance of the branch, with the formulas of
//! [`crate::peec::partial`] as for a `[[coil]]`. Branches do not see each other, except for the
//! [`capacitance`] (LoHuWiKa#361).

pub mod capacitance;
mod section;
mod tree;
mod width;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::board::{Board, Pad};
use crate::coil::energy::{self, Barrel};
use crate::coil::shapes::{self, Shape};
use crate::coil::{self, CoilBoard, Currents, MAX_PIECES};
use crate::config::{Capacitance, Config, DcConfig, DcElement, DcPlace};
use crate::dc::raster::{Grid, Raster, NONE};
use crate::dc::{self, solver, GroupKind, Painted};
use crate::geom::Pt;
use crate::LayoutError;
use tree::Tree;

/// Most currents that are kept for one net, cells times parts (E1484): about 500 MB.
const MAX_CURRENTS: usize = 30_000_000;
/// Current of 1 A in a cell that is only the residual of the solver.
const NOISE: f64 = 1e-7;
/// Deviation of the resistances from those of a tree above which the table says it.
const LOOP: f64 = 0.02;
/// Ohm between the pads of one part on the net: they are one point.
const JOINT: f64 = 1e-9;

/// Which nets get the resistance and the inductance of their copper.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// `[parasitics] nets` of the config.
    Selected,
    /// All nets of the netlist that are on the board.
    Full,
}

/// A connection of a net in the netlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pin {
    /// Name of the element, lower case.
    pub element: String,
    /// Number of the pin, from 1.
    pub number: usize,
    /// It only measures a voltage. Without a part on the board it stays on the net.
    pub sense: bool,
}

/// A net of the netlist, lower case, with its connections in the order of the netlist.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub net: String,
    pub pins: Vec<Pin>,
}

/// The pads of one part on a net.
#[derive(Clone, Debug, PartialEq)]
pub struct Terminal {
    /// Reference of the part on the board.
    pub part: String,
    pub pads: Vec<String>,
    /// The elements of the netlist that are this part.
    pub elements: Vec<String>,
    /// Its node: its own number, or that of an earlier terminal whose pads touch its pads.
    pub node: usize,
}

/// Copper between two nodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch {
    pub a: usize,
    pub b: usize,
    pub ohms: f64,
    pub henries: f64,
}

/// The copper of a net. The first nodes are the terminals, the others are junctions. A terminal that touches
/// an earlier one has no branch.
#[derive(Clone, Debug, PartialEq)]
pub struct NetTree {
    pub net: String,
    pub terminals: Vec<Terminal>,
    pub nodes: usize,
    pub branches: Vec<Branch>,
    /// Largest deviation of a resistance between two terminals from that of the copper, as part
    /// of the largest one. 0 without loops, except for the way the current spreads.
    pub error: f64,
    /// Copper of another net lies over or under this net.
    pub covered: bool,
    pub warnings: Vec<String>,
}

/// One line of the table.
#[derive(Clone, Debug, PartialEq)]
pub enum Row {
    Tree(NetTree),
    Ideal {
        net: String,
        pads: Vec<String>,
        reason: String,
        /// The reason is a problem, not a choice.
        problem: bool,
    },
}

/// All nets of a netlist with their copper.
#[derive(Clone, Debug, PartialEq)]
pub struct Parasitics {
    pub rows: Vec<Row>,
    /// Nets of the board that the netlist does not have.
    pub others: Vec<String>,
    pub capacitance: capacitance::Caps,
    temperature_c: f64,
}

/// Where the charge of a place of the copper goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Branch(usize),
    /// Copper without current hangs on one node: a pad, and a trace that ends nowhere.
    Node(usize),
}

/// The owner of each place of the copper of a tree.
struct Owners {
    grid: Grid,
    /// By cell, ascending; `None`: joined to no pad.
    cells: Vec<(usize, Option<Owner>)>,
}

impl Owners {
    /// `known`: the owner of the cells with current and of the pads. Other copper belongs to
    /// what it hangs on.
    fn new(painted: &Painted, cells: &[usize], known: &BTreeMap<usize, Owner>) -> Self {
        let g = &painted.raster.grid;
        let mut owner: Vec<Option<Owner>> = cells.iter().map(|c| known.get(c).copied()).collect();
        // The lands of a via are one conductor.
        let mut lands: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, kind) in painted.kinds.iter().enumerate() {
            if let GroupKind::Via { via, .. } = kind {
                lands.entry(*via).or_default().push(k);
            }
        }
        // All groups of the conductor with the group `k`.
        let same = |k: usize| match &painted.kinds[k] {
            GroupKind::Via { via, .. } => lands[via].clone(),
            _ => vec![k],
        };
        let mut seen = BTreeSet::new();
        let mut queue: VecDeque<usize> = (0..cells.len()).filter(|k| owner[*k].is_some()).collect();
        while let Some(k) = queue.pop_front() {
            let c = cells[k];
            let (_, ix, iy) = g.split(c);
            let mut next: Vec<usize> = Vec::new();
            next.extend((ix > 0).then(|| c - 1));
            next.extend((ix + 1 < g.nx).then_some(c + 1));
            next.extend((iy > 0).then(|| c - g.nx));
            next.extend((iy + 1 < g.ny).then_some(c + g.nx));
            let group = painted.raster.group[c];
            if group != NONE && !seen.contains(&(group as usize)) {
                for group in same(group as usize) {
                    seen.insert(group);
                    next.extend(&painted.cells[group]);
                }
            }
            for n in next {
                if let Ok(n) = cells.binary_search(&n) {
                    if owner[n].is_none() {
                        owner[n] = owner[k];
                        queue.push_back(n);
                    }
                }
            }
        }
        Self {
            grid: g.clone(),
            cells: cells.iter().copied().zip(owner).collect(),
        }
    }

    /// The owner at `p`. A narrow track may lie beside the cells of the grid: the nearest cell
    /// within three of them counts.
    fn at(&self, layer: &str, p: Pt) -> Option<Owner> {
        let g = &self.grid;
        let l = g.layer(layer)?;
        let place = |v: f64, from: f64| ((v - from) / g.h).floor() as i64;
        let (x, y) = (place(p.0, g.origin.0), place(p.1, g.origin.1));
        let mut best: Option<(f64, Option<Owner>)> = None;
        for ring in 0..=3i64 {
            for iy in y - ring..=y + ring {
                for ix in x - ring..=x + ring {
                    let edge = (ix - x).abs().max((iy - y).abs()) == ring;
                    let inside = ix >= 0 && iy >= 0 && ix < g.nx as i64 && iy < g.ny as i64;
                    if !edge || !inside {
                        continue;
                    }
                    let (ix, iy) = (ix as usize, iy as usize);
                    let c = g.index(l, ix, iy);
                    let Ok(k) = self.cells.binary_search_by_key(&c, |c| c.0) else {
                        continue;
                    };
                    let q = g.centre(ix, iy);
                    let (dx, dy) = (q.0 - p.0, q.1 - p.1);
                    let far = dx * dx + dy * dy;
                    if best.map_or(true, |b| far < b.0) {
                        best = Some((far, self.cells[k].1));
                    }
                }
            }
            // Every cell of the next ring is at least `ring + 1/2` cells away.
            let next = (ring as f64 + 0.5) * g.h;
            if best.is_some_and(|b| b.0 <= next * next) {
                break;
            }
        }
        best?.1
    }
}

/// Name of a net or part as a word of a netlist, as `lohuwika import kicad` writes it, lower
/// case.
pub fn word(net: &str) -> String {
    let bad = |c: char| c.is_whitespace() || ",()={}'\";$".contains(c);
    net.replace(bad, "_").to_ascii_lowercase()
}

fn is_ground(net: &str) -> bool {
    net == "0" || net.eq_ignore_ascii_case("gnd")
}

/// The nets of the board that are the net `net` of a netlist: the same name, or without the `/` in front that
/// KiCad gives to labels. Ground is `0` and `GND`.
fn same_net<'a>(nets: &BTreeSet<&'a str>, net: &str) -> Vec<&'a str> {
    if is_ground(net) {
        return nets.iter().copied().filter(|n| is_ground(n)).collect();
    }
    let exact: Vec<&str> = nets.iter().copied().filter(|n| word(n) == net).collect();
    if !exact.is_empty() {
        return exact;
    }
    let short = |n: &str| n.strip_prefix('/').map(word);
    let near = |n: &&str| short(n).is_some_and(|n| n == net);
    nets.iter().copied().filter(near).collect()
}

/// Number of the footprint that the element `name` is: its reference, or that behind the letter
/// that netlists put in front (`xu1` is `U1`).
fn part_of(board: &Board, name: &str) -> Option<usize> {
    let find = |n: &str| {
        let mut all = board.footprints.iter();
        all.position(|f| !n.is_empty() && f.reference.eq_ignore_ascii_case(n))
    };
    let mut rest = name.chars();
    rest.next();
    find(name).or_else(|| find(rest.as_str()))
}

/// Places of pads: footprint and pad.
type Pads = Vec<(usize, usize)>;

/// The terminals of the pins of a net with the places of their pads. `Err`: the board does not
/// match, with the reason.
fn terminals(board: &Board, net: &str, pins: &[Pin]) -> Result<Vec<(Terminal, Pads)>, String> {
    let mut found: Vec<(usize, Terminal, Pads)> = Vec::new();
    for pin in pins {
        let name = pin.element.to_ascii_uppercase();
        let Some(f) = part_of(board, &pin.element) else {
            if pin.sense {
                continue;
            }
            return Err(format!("pad {name}.{} is not on the board", pin.number));
        };
        if let Some(t) = found.iter_mut().find(|t| t.0 == f) {
            if !t.1.elements.contains(&pin.element) {
                t.1.elements.push(pin.element.clone());
            }
            continue;
        }
        let part = &board.footprints[f];
        let on = |p: &Pad| p.is_copper() && p.net.as_deref() == Some(net);
        let pads: Pads = (0..part.pads.len())
            .filter(|k| on(&part.pads[*k]))
            .map(|k| (f, k))
            .collect();
        if pads.is_empty() {
            if pin.sense {
                continue;
            }
            return Err(format!(
                "pad {}.{} is not on this net of the board",
                part.reference, pin.number
            ));
        }
        let mut numbers: Vec<String> = Vec::new();
        for (_, k) in &pads {
            let number = format!("{}.{}", part.reference, part.pads[*k].number);
            if !numbers.contains(&number) {
                numbers.push(number);
            }
        }
        let new = Terminal {
            part: part.reference.clone(),
            pads: numbers,
            elements: vec![pin.element.clone()],
            node: found.len(),
        };
        found.push((f, new, pads));
    }
    Ok(found.into_iter().map(|t| (t.1, t.2)).collect())
}

/// The copper of the nets `wanted` of a netlist on `board`. `coils`: names of the coils that the
/// netlist uses; their copper is not counted twice.
///
/// # Errors
/// E1550 for a net of the config that is not on the board, and E1484, E0901 and those of `dc` for
/// the copper of a net.
pub fn find(
    from: &CoilBoard,
    choice: Choice,
    wanted: &[Wanted],
    coils: &[String],
) -> Result<Parasitics, LayoutError> {
    let (board, config) = (&from.board, &from.config);
    let nets = board.nets();
    for n in &config.parasitic_nets {
        if !nets.contains(n.as_str()) {
            let what = format!("parasitics: net '{n}' is not on the board");
            return Err(LayoutError::input("E1550", what));
        }
    }
    let mut wound: BTreeMap<String, &str> = BTreeMap::new();
    for name in coils {
        if let Some(c) = from.coil(name) {
            wound.insert(coil::net_name(board, c)?, &c.name);
        }
    }
    let mut rows = Vec::new();
    let mut known: BTreeSet<&str> = BTreeSet::new();
    let mut owners = Vec::new();
    let mut on_board: Vec<Vec<&str>> = Vec::new();
    for w in wanted {
        let row = |pads: Vec<String>, reason: String, problem: bool| Row::Ideal {
            net: w.net.clone(),
            pads,
            reason,
            problem,
        };
        let names = same_net(&nets, &w.net);
        known.extend(&names);
        // The copper of a coil has no single node.
        let single = names.iter().copied().filter(|n| !wound.contains_key(*n));
        on_board.push(single.collect());
        let name = match names[..] {
            [name] => name,
            [] => {
                rows.push(row(Vec::new(), "not on the board".to_owned(), false));
                continue;
            }
            [a, b, ..] => {
                let reason = format!("the board has the nets '{a}' and '{b}' for it");
                rows.push(row(Vec::new(), reason, true));
                continue;
            }
        };
        let chosen = choice == Choice::Full || config.parasitic_nets.iter().any(|n| n == name);
        let zone = |z: &crate::board::Zone| !z.rule_area && z.net.as_deref() == Some(name);
        let reason = if !chosen {
            Some("not selected".to_owned())
        } else if let Some(c) = wound.get(name) {
            Some(format!("copper of the coil '{c}'"))
        } else if board.zones.iter().any(zone) {
            Some("zone, ideal".to_owned())
        } else {
            None
        };
        let found = terminals(board, name, &w.pins);
        let pads = |t: &[(Terminal, Pads)]| t.iter().flat_map(|t| t.0.pads.clone()).collect();
        let all = found.as_ref().map(|t| pads(t)).unwrap_or_default();
        rows.push(match (reason, found) {
            (Some(reason), _) => row(all, reason, false),
            (None, Err(reason)) => row(Vec::new(), reason, true),
            (None, Ok(t)) if t.len() < 2 => row(all, "only one part on it".to_owned(), false),
            (None, Ok(t)) => match solve(board, &w.net, name, t, config)? {
                Ok((tree, own)) => {
                    owners.extend(own);
                    Row::Tree(tree)
                }
                Err(reason) => row(all, reason, true),
            },
        });
    }
    let others = nets.iter().filter(|n| !n.is_empty() && !known.contains(*n));
    let capacitance = capacitance::find(board, config.capacitance, &rows, &on_board, &owners)?;
    Ok(Parasitics {
        rows,
        capacitance,
        others: others.map(|n| (*n).to_owned()).collect(),
        temperature_c: config.dc.temperature_c,
    })
}

/// Current of 1 A between two places on the net: per cell of the net as in [`Currents`].
#[derive(Clone, Debug, Default)]
struct Flow {
    x: Vec<f64>,
    y: Vec<f64>,
    /// By place and depth: not every solution has the same ones.
    barrels: BTreeMap<[u64; 5], Barrel>,
}

impl Flow {
    fn new(cells: &[usize], c: &Currents) -> Self {
        let of = |all: &[f64]| cells.iter().map(|k| all[*k]).collect();
        let key = |b: &Barrel| [b.at.0, b.at.1, b.z.0, b.z.1, b.radius].map(f64::to_bits);
        let mut barrels: BTreeMap<[u64; 5], Barrel> = BTreeMap::new();
        for b in &c.barrels {
            let at = barrels.entry(key(b)).or_insert(Barrel { amps: 0.0, ..*b });
            at.amps += b.amps;
        }
        Self {
            x: of(&c.x),
            y: of(&c.y),
            barrels,
        }
    }

    /// What the currents from every terminal of one side to every one of the other have in
    /// common. `flows`: from each terminal to the first one; `side`: the terminals on this side.
    fn common(flows: &[Flow], side: &[bool]) -> Self {
        let part = |at: &dyn Fn(&Flow) -> f64| {
            let all = |lo: f64, hi: f64, v: f64| (lo.min(v), hi.max(v));
            let none = (f64::INFINITY, f64::NEG_INFINITY);
            let (mut near, mut far) = (none, none);
            for (f, s) in flows.iter().zip(side) {
                let of = if *s { &mut near } else { &mut far };
                *of = all(of.0, of.1, at(f));
            }
            let amps = if near.0 > far.1 {
                near.0 - far.1
            } else if near.1 < far.0 {
                near.1 - far.0
            } else {
                0.0
            };
            if amps.abs() < NOISE {
                0.0
            } else {
                amps
            }
        };
        let cells = flows.iter().map(|f| f.x.len()).max().unwrap_or(0);
        let get = |v: &[f64], k: usize| v.get(k).copied().unwrap_or(0.0);
        let mut barrels: BTreeMap<[u64; 5], Barrel> = BTreeMap::new();
        for (k, b) in flows.iter().flat_map(|f| &f.barrels) {
            let amps = part(&|f| f.barrels.get(k).map_or(0.0, |b| b.amps));
            barrels.insert(*k, Barrel { amps, ..*b });
        }
        barrels.retain(|_, b| b.amps != 0.0);
        Self {
            x: (0..cells).map(|k| part(&|f| get(&f.x, k))).collect(),
            y: (0..cells).map(|k| part(&|f| get(&f.y, k))).collect(),
            barrels,
        }
    }
}

/// Terminals on one piece of ideal copper.
struct Point {
    /// Ascending.
    terminals: Vec<usize>,
    pads: Vec<String>,
    /// Numbers out of [`touching`].
    groups: BTreeSet<usize>,
}

/// Per pad the number of the ideal copper it belongs to: pads and lands that touch on the grid have one number.
/// And the cells where they touch.
fn touching(painted: &Painted) -> (BTreeMap<String, usize>, BTreeSet<usize>) {
    let r = &painted.raster;
    let g = &r.grid;
    let mut group: Vec<usize> = (0..painted.kinds.len()).collect();
    let mut contacts = BTreeSet::new();
    for c in (0..r.group.len()).filter(|c| r.group[*c] != NONE) {
        let (_, ix, iy) = g.split(c);
        let right = (ix + 1 < g.nx).then_some(c + 1);
        let down = (iy + 1 < g.ny).then_some(c + g.nx);
        for d in [right, down].into_iter().flatten() {
            if r.group[d] == NONE || r.group[d] == r.group[c] {
                continue;
            }
            let (a, b) = (r.group[c] as usize, r.group[d] as usize);
            let (a, b) = (dc::root(&mut group, a), dc::root(&mut group, b));
            group[a.max(b)] = a.min(b);
            contacts.extend([c, d]);
        }
    }
    let mut out = BTreeMap::new();
    for (k, kind) in painted.kinds.iter().enumerate() {
        if let GroupKind::Pad(id) = kind {
            out.insert(id.clone(), dc::root(&mut group, k));
        }
    }
    (out, contacts)
}

/// Pads that touch are one point, and the pads of a part are joined inside of it. `touching`: of the function
/// [`touching`]. `Err`: why a part has none.
fn joined(
    terminals: &[(Terminal, Pads)],
    painted: &Painted,
    touching: &BTreeMap<String, usize>,
) -> Result<Vec<Point>, String> {
    let hidden = |id: &str| {
        let mut all = painted.kinds.iter().zip(&painted.cells);
        !all.any(|(k, c)| *k == GroupKind::Pad(id.to_owned()) && !c.is_empty())
    };
    let mut points: Vec<Point> = Vec::new();
    for (k, (terminal, places)) in terminals.iter().enumerate() {
        let ids = places.iter().map(|(f, k)| format!("F{f}.{k}"));
        // A pad under another one has no copper of its own.
        let ids: Vec<String> = ids.filter(|id| !hidden(id)).collect();
        if ids.is_empty() {
            return Err(format!("{} lies under another pad", terminal.pads[0]));
        }
        let groups = ids.iter().filter_map(|id| touching.get(id).copied());
        let mut new = Point {
            terminals: vec![k],
            groups: groups.collect(),
            pads: ids,
        };
        // It may join points that were apart until now.
        let (same, apart): (Vec<Point>, Vec<Point>) = points
            .into_iter()
            .partition(|p| !p.groups.is_disjoint(&new.groups));
        for p in same {
            new.terminals.extend(p.terminals);
            new.groups.extend(p.groups);
            new.pads.splice(0..0, p.pads);
        }
        new.terminals.sort_unstable();
        points = apart;
        points.push(new);
    }
    points.sort_by_key(|p| p.terminals[0]);
    Ok(points)
}

/// The tree of the net `name` of the board; `Err` inside: why its copper has none.
fn solve(
    board: &Board,
    net: &str,
    name: &str,
    mut terminals: Vec<(Terminal, Pads)>,
    config: &Config,
) -> Result<Result<(NetTree, Option<Owners>), String>, LayoutError> {
    let dc = &config.dc;
    let named = |e: LayoutError| LayoutError::input(e.code, format!("net '{net}': {}", e.message));
    // Every pad gets a name of its own: a part may have several with one number.
    let mut own = board.clone();
    for (f, part) in own.footprints.iter_mut().enumerate() {
        part.reference = format!("F{f}");
        for (k, p) in part.pads.iter_mut().enumerate() {
            p.number = k.to_string();
        }
    }
    let mut own = coil::only_net(&own, name);
    let layers = coil::layer_names(board);
    let copper = shapes::shapes(&own, &layers);
    let shapes: Vec<&Shape> = copper.iter().map(|(_, s)| s).collect();
    coil::crop(&mut own, &shapes, board, dc.grid_mm).map_err(named)?;
    let plain = DcConfig {
        sources: Vec::new(),
        sinks: Vec::new(),
        elements: Vec::new(),
        ..dc.clone()
    };
    let painted = dc::paint(&own, &plain, dc::grid(&own, &plain).map_err(named)?);
    let r = &painted.raster;
    let cells: Vec<usize> = (0..r.net.len()).filter(|c| r.net[*c] != NONE).collect();
    let (touching, contacts) = touching(&painted);
    let points = match joined(&terminals, &painted, &touching) {
        Ok(points) => points,
        Err(reason) => return Ok(Err(reason)),
    };
    if points.iter().any(|p| p.terminals.len() > 1) {
        let shapes = shapes::closed_gap(r, &shapes, &|c| contacts.contains(&c));
        if let Some(gap) = shapes {
            return Ok(Err(shapes::closes(&r.grid, &gap)));
        }
    }
    if points.len() < 2 {
        return Ok(Err("its pads touch each other".to_owned()));
    }
    for p in &points {
        for k in &p.terminals {
            terminals[*k].0.node = p.terminals[0];
        }
    }
    let mut pads: Vec<(String, String)> = Vec::new();
    let mut joints: Vec<DcElement> = Vec::new();
    for p in &points {
        let first = &p.pads[0];
        pads.push((first.clone(), terminals[p.terminals[0]].0.pads[0].clone()));
        joints.extend(p.pads[1..].iter().map(|id| DcElement {
            name: id.clone(),
            pads: [first.clone(), id.clone()],
            resistance: JOINT,
            line: 0,
        }));
    }
    let dc = &DcConfig {
        elements: joints,
        ..plain
    };
    let limit = |what: String| {
        let what = format!("net '{net}' has {what}; raise grid_mm");
        LayoutError::input("E1484", what)
    };
    if cells.len() > MAX_PIECES {
        let n = cells.len();
        return Err(limit(format!("{n} conductor pieces (limit {MAX_PIECES})")));
    }
    if cells.len() * pads.len() > MAX_CURRENTS {
        let (n, p) = (cells.len(), pads.len());
        return Err(limit(format!(
            "{n} conductor pieces and {p} parts (limit {MAX_CURRENTS} as a product)"
        )));
    }
    let warm = width::temperatures(&own, dc, r);
    let results = solve_pads(&own, dc, &pads, &cells, &painted, &warm, &shapes);
    let count = pads.len();
    // From each terminal to the first one.
    let mut volts = vec![vec![0.0; count]];
    let mut flows = vec![Flow::default()];
    for result in results {
        match result.map_err(named)? {
            Ok((v, f)) => {
                volts.push(v);
                flows.push(f);
            }
            Err(reason) => return Ok(Err(reason)),
        }
    }
    let mut far = vec![0.0; count * count];
    for a in 0..count {
        for b in 0..a {
            // Both halves of the matrix, so that the order of the parts does not count.
            let ohms = volts[a][a] + volts[b][b] - volts[a][b] - volts[b][a];
            far[a * count + b] = ohms.max(0.0);
            far[b * count + a] = far[a * count + b];
        }
    }
    let tree = Tree::new(count, &far);
    // The junctions come after all terminals.
    let node = |k: usize| match points.get(k) {
        Some(p) => p.terminals[0],
        None => k - count + terminals.len(),
    };
    let depths: Vec<f64> = (0..r.grid.layers.len())
        .map(|l| coil::depth(&own, &r.grid, l))
        .collect();
    // Per cell of the net the branch with the most current, and its square.
    let mut most = vec![(0.0, NONE); cells.len()];
    let branches = (0..tree.edges.len()).map(|k| {
        let common = Flow::common(&flows, &tree.side(k));
        for ((m, x), y) in most.iter_mut().zip(&common.x).zip(&common.y) {
            let square = x * x + y * y;
            if square > m.0 {
                *m = (square, k as u32);
            }
        }
        let whole = |part: &[f64]| {
            let mut all = vec![0.0; r.net.len()];
            for (c, v) in cells.iter().zip(part) {
                all[*c] = *v;
            }
            all
        };
        let barrels: Vec<Barrel> = common.barrels.values().copied().collect();
        let (x, y) = (whole(&common.x), whole(&common.y));
        Branch {
            a: node(tree.edges[k].a),
            b: node(tree.edges[k].b),
            ohms: tree.edges[k].ohms,
            henries: energy::inductance(&r.grid, &depths, &x, &y, &barrels),
        }
    });
    let branches: Vec<Branch> = branches.collect();
    if branches.iter().any(|b| b.ohms <= 0.0 || b.henries <= 0.0) {
        return Ok(Err("its pads touch each other".to_owned()));
    }
    let bare = own.vias.iter().filter(|v| v.drill <= 0.0).count();
    let warnings = (bare > 0)
        .then(|| format!("net '{net}': {bare} vias have no drill size; they do not join layers"));
    let owners = (config.capacitance != Capacitance::Off).then(|| {
        let mut known: BTreeMap<usize, Owner> = BTreeMap::new();
        for (c, (_, k)) in cells.iter().zip(&most).filter(|(_, m)| m.1 != NONE) {
            known.insert(*c, Owner::Branch(*k as usize));
        }
        for (kind, on) in painted.kinds.iter().zip(&painted.cells) {
            let GroupKind::Pad(id) = kind else { continue };
            if let Some(p) = points.iter().find(|p| p.pads.contains(id)) {
                let owner = Owner::Node(p.terminals[0]);
                known.extend(on.iter().map(|c| (*c, owner)));
            }
        }
        Owners::new(&painted, &cells, &known)
    });
    let tree = NetTree {
        net: net.to_owned(),
        nodes: tree.nodes - count + terminals.len(),
        terminals: terminals.into_iter().map(|t| t.0).collect(),
        branches,
        error: tree.error(&far),
        covered: covered(board, name, &layers, r, &cells),
        warnings: warnings.into_iter().collect(),
    };
    Ok(Ok((tree, owners)))
}

/// Voltages of the pads and the current for 1 A from a pad to pad 0, or why there is none.
type PadResult = Result<Result<(Vec<f64>, Flow), String>, LayoutError>;

/// [`PadResult`] for each pad but the first one, on several cores.
fn solve_pads(
    own: &Board,
    dc: &DcConfig,
    pads: &[(String, String)],
    cells: &[usize],
    painted: &Painted,
    warm: &[f64],
    shapes: &[&Shape],
) -> Vec<PadResult> {
    let r = &painted.raster;
    let one = |i: usize| -> PadResult {
        let place = |p: usize| DcPlace::Pad(pads[p].0.clone());
        let (from, to) = ((&*pads[i].0, &place(i)), (&*pads[0].0, &place(0)));
        let setup = coil::one_amp(dc, from, to, 0);
        let apart = || format!("no copper from pad {} to pad {}", pads[i].1, pads[0].1);
        let s = match dc::solve_painted_with(own, &setup, painted, Some(warm), solver::solve) {
            Ok(s) => s,
            Err(e) if e.code == "E0900" => return Ok(Err(apart())),
            Err(e) => return Err(e),
        };
        let end = |p: usize| coil::end_group(&s, "", &place(p));
        let (Some(from), Some(to)) = (end(i), end(0)) else {
            return Ok(Err(apart()));
        };
        let c = coil::currents(own, &setup, &s, [from, to], Some(warm))?;
        let counts = |k| coil::significant(&r.grid, &c, k);
        if let Some(gap) = shapes::closed_gap(r, shapes, &counts) {
            return Ok(Err(shapes::closes(&r.grid, &gap)));
        }
        let by_name: BTreeMap<&str, f64> = s.pads.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        // A pad that hangs on nothing has none; its own turn names it.
        let volts = pads.iter().map(|p| by_name.get(p.0.as_str()).copied());
        let volts = volts.map(|v| v.filter(|v| !v.is_nan()).unwrap_or(0.0));
        Ok(Ok((volts.collect(), Flow::new(cells, &c))))
    };
    on_cores(pads.len().saturating_sub(1), |k| one(k + 1))
}

/// `one` of every number below `count`, in order, calculated on several cores.
fn on_cores<T: Send>(count: usize, one: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let cores = cores.min(count).max(1);
    if cores == 1 {
        return (0..count).map(one).collect();
    }
    let mut out: Vec<Option<T>> = (0..count).map(|_| None).collect();
    let work = |w: usize| {
        let mine = (w..count).step_by(cores);
        mine.map(|k| (k, one(k))).collect::<Vec<_>>()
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

/// A zone of another net lies on another layer over or under the copper of the net `name`.
fn covered(board: &Board, name: &str, layers: &[String], r: &Raster, cells: &[usize]) -> bool {
    let others = board.zones.iter();
    let others = others.filter(|z| z.net.as_deref().unwrap_or("") != name);
    let shapes: Vec<Shape> = others
        .flat_map(|z| shapes::zone_shapes(z, layers))
        .collect();
    cells.iter().any(|c| {
        let (l, ix, iy) = r.grid.split(*c);
        let p = r.grid.centre(ix, iy);
        shapes
            .iter()
            .any(|s| s.layer != r.grid.layers[l] && s.contains(p))
    })
}

impl NetTree {
    /// Resistance (ohm) and inductance (H) of the copper from node `a` to node `b`: the sum of the branches
    /// between them.
    pub fn between(&self, a: usize, b: usize) -> (f64, f64) {
        let node = |k: usize| self.terminals.get(k).map_or(k, |t| t.node);
        let (a, b) = (node(a), node(b));
        let ends = self.branches.iter().map(|b| (b.a, b.b));
        let way = tree::way(self.nodes, ends, a, b);
        let sum = |of: &dyn Fn(&Branch) -> f64| way.iter().map(|k| of(&self.branches[*k])).sum();
        (sum(&|b| b.ohms), sum(&|b| b.henries))
    }
}

/// Four significant digits.
fn short(v: f64) -> String {
    let text = format!("{v:.3e}");
    let power: i32 = text
        .split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0);
    if !(-3..=5).contains(&power) {
        return text;
    }
    format!("{v:.*}", usize::try_from(3 - power).unwrap_or(0))
}

impl Row {
    pub fn net(&self) -> &str {
        match self {
            Row::Tree(t) => &t.net,
            Row::Ideal { net, .. } => net,
        }
    }

    /// Pads and values, or the reason.
    fn cells(&self) -> (String, String) {
        match self {
            Row::Tree(t) => {
                let pads: Vec<&str> = t
                    .terminals
                    .iter()
                    .flat_map(|t| &t.pads)
                    .map(String::as_str)
                    .collect();
                let one = |k: usize| {
                    if let Some(on) = t
                        .terminals
                        .get(t.terminals[k].node)
                        .filter(|_| t.terminals[k].node != k)
                    {
                        return format!("{} touches {}", t.terminals[k].pads[0], on.pads[0]);
                    }
                    let (ohms, henries) = t.between(0, k);
                    format!(
                        "{} to {} {} mOhm {} nH",
                        t.terminals[0].pads[0],
                        t.terminals[k].pads[0],
                        short(ohms * 1e3),
                        short(henries * 1e9)
                    )
                };
                let mut text: Vec<String> = (1..t.terminals.len()).map(one).collect();
                if t.error > LOOP {
                    text.push(format!(
                        "loop in the copper: resistances off by up to {:.0} %",
                        t.error * 100.0
                    ));
                }
                (pads.join(", "), text.join("; "))
            }
            Row::Ideal { pads, reason, .. } => {
                let reason = match reason.as_str() {
                    r @ "zone, ideal" => r.to_owned(),
                    r => format!("ideal: {r}"),
                };
                let pads = if pads.is_empty() {
                    "-".to_owned()
                } else {
                    pads.join(", ")
                };
                (pads, reason)
            }
        }
    }
}

impl Parasitics {
    /// Every net once: its pads, then the values from the first pad to the others or the reason why it is ideal.
    pub fn table(&self) -> String {
        let mut out = format!(
            "parasitics: resistance and inductance of the copper from pad to pad, direct current, {} degC",
            self.temperature_c
        );
        let mut lines: Vec<(String, String, String)> =
            vec![("net".to_owned(), "pads".to_owned(), "copper".to_owned())];
        for r in &self.rows {
            let (pads, text) = r.cells();
            lines.push((r.net().to_owned(), pads, text));
        }
        for n in &self.others {
            let text = "ideal: not in the netlist".to_owned();
            lines.push((n.clone(), "-".to_owned(), text));
        }
        let wide = |of: &dyn Fn(&(String, String, String)) -> usize| lines.iter().map(of).max();
        let net = wide(&|l| l.0.chars().count()).unwrap_or(0);
        let pads = wide(&|l| l.1.chars().count()).unwrap_or(0).min(40);
        for (a, b, c) in &lines {
            out += &format!("\n  {a:net$}  {b:pads$}  {c}");
        }
        for l in &self.capacitance.lines {
            out += &format!("\n  {l}");
        }
        out
    }

    /// Problems with the board, once per net, and what the model leaves out.
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut over: Vec<&str> = Vec::new();
        for r in &self.rows {
            match r {
                Row::Ideal {
                    net,
                    reason,
                    problem: true,
                    ..
                } => out.push(format!("parasitics: net '{net}' stays ideal: {reason}")),
                Row::Ideal { .. } => {}
                Row::Tree(t) => {
                    out.extend(t.warnings.iter().map(|w| format!("parasitics: {w}")));
                    if t.covered {
                        over.push(&t.net);
                    }
                }
            }
        }
        let caps = self.capacitance.warnings.iter();
        out.extend(caps.map(|w| format!("parasitics: {w}")));
        if !over.is_empty() {
            out.push(format!(
                "parasitics: a zone of another net lies over or under '{}'; real inductance is lower",
                over.join("', '")
            ));
        }
        out
    }
}
