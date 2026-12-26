// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Nets of a sheet hierarchy and their names, as KiCad 10 makes them.
//!
//! Rules (checked against `kicad-cli` 10.0.9 with the test projects of LoHuWiKa#242):
//! - Wires join at their ends. A pin, sheet pin or no-connect mark joins a wire only at its
//!   end; a label or junction also anywhere on it. Two wires that only cross do not join.
//! - Same text joins: global labels and global power symbols everywhere, local labels and
//!   local power symbols on one sheet instance. A hierarchical label joins the sheet pin of
//!   the same text on its sheet symbol.
//! - Buses carry members (`D[0..7]`, `{A B}`); a member is a local name on its sheet. Through
//!   a sheet pin the k-th member of the child bus joins the k-th member of the parent bus.
//! - Name: strongest driver (global label, global power, local power, local label,
//!   hierarchical label, sheet pin, pin), then the higher sheet, then the smaller name. Local
//!   names start with the sheet path (`/ch1/out`). A net without a label is named after a pin:
//!   `Net-(R1-Pad1)`, `Net-(D1-K)`; for a single pin or a no-connect mark
//!   `unconnected-(R1-Pad2)`, `unconnected-(D1-A-Pad2)`; names with `-Pad` lose against names with the pin name.

use std::collections::{BTreeMap, HashMap};

use super::read::{LabelKind, LibPin, LibSymbol, Power, Sheet, Symbol, P};

/// One sheet of the hierarchy.
#[derive(Debug, Clone)]
pub(crate) struct Instance {
    pub sheet: usize,
    /// `/` or `/ch1/`.
    pub path: String,
    /// `/<root uuid>/<sheet uuid>...`, key of the symbol instances.
    pub uuid_path: String,
    /// Parent instance and index of the sheet symbol in the parent sheet.
    pub parent: Option<(usize, usize)>,
    pub depth: usize,
}

/// A net with its KiCad name and the pins on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Net {
    pub name: String,
    /// (reference, pin number), sorted.
    pub pins: Vec<(String, String)>,
}

/// Placed pins of `sym`.
pub(crate) fn placed_pins<'a>(sym: &Symbol, lib: Option<&'a LibSymbol>) -> Vec<&'a LibPin> {
    lib.map(|l| l.pins_of(sym.unit, sym.style).collect())
        .unwrap_or_default()
}

/// Reference of `sym` on the instance with uuid path `path`.
pub(crate) fn reference(sym: &Symbol, path: &str, root: &Sheet) -> String {
    if let Some((_, r, _)) = sym.instances.iter().find(|(p, _, _)| p == path) {
        return r.clone();
    }
    let without_root = path
        .strip_prefix('/')
        .and_then(|p| p.split_once('/').map(|(_, rest)| format!("/{rest}")))
        .unwrap_or_default();
    if let Some((r, _)) = root
        .old_instances
        .get(&format!("{without_root}/{}", sym.uuid))
    {
        return r.clone();
    }
    sym.prop("Reference").unwrap_or("?").to_owned()
}

/// Members of a bus name, `None` for a plain net name.
pub(crate) fn bus_members(text: &str) -> Option<Vec<String>> {
    const MOST: i64 = 4096;
    if let Some(open) = text.find('{') {
        let close = text.rfind('}')?;
        if close < open {
            return None;
        }
        let prefix = &text[..open];
        let mut out = Vec::new();
        for word in text[open + 1..close].split_whitespace() {
            let names = bus_members(word).unwrap_or_else(|| vec![word.to_owned()]);
            for n in names {
                out.push(if prefix.is_empty() {
                    n
                } else {
                    format!("{prefix}.{n}")
                });
            }
        }
        return Some(out);
    }
    let open = text.find('[')?;
    let inner = text[open + 1..].strip_suffix(']')?;
    let (a, b) = inner.split_once("..")?;
    let (a, b): (i64, i64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    if (a - b).abs() >= MOST {
        return None;
    }
    let prefix = &text[..open];
    let range: Vec<i64> = if a <= b {
        (a..=b).collect()
    } else {
        (b..=a).rev().collect()
    };
    Some(range.iter().map(|k| format!("{prefix}{k}")).collect())
}

struct Uf(Vec<usize>);

impl Uf {
    fn add(&mut self) -> usize {
        self.0.push(self.0.len());
        self.0.len() - 1
    }
    fn find(&mut self, mut a: usize) -> usize {
        while self.0[a] != a {
            self.0[a] = self.0[self.0[a]];
            a = self.0[a];
        }
        a
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }
}

/// True when `q` lies on segment `s`, ends excluded.
fn inside(s: (P, P), q: P) -> bool {
    let ((x1, y1), (x2, y2)) = s;
    let cross = (x2 - x1) as i128 * (q.1 - y1) as i128 - (y2 - y1) as i128 * (q.0 - x1) as i128;
    cross == 0
        && q != s.0
        && q != s.1
        && q.0 >= x1.min(x2)
        && q.0 <= x1.max(x2)
        && q.1 >= y1.min(y2)
        && q.1 <= y1.max(y2)
}

/// Groups of one sheet: segments joined at their ends, the query points at their place.
/// `queries`: (point, joins a segment anywhere). Returns the group of every query, numbered
/// from 0, and the number of groups.
fn groups(segments: &[(P, P)], queries: &[(P, bool)]) -> (Vec<usize>, usize) {
    let mut uf = Uf(Vec::new());
    let mut points: HashMap<P, usize> = HashMap::new();
    let mut point = |p: P, uf: &mut Uf| *points.entry(p).or_insert_with(|| uf.add());
    for s in segments {
        let (a, b) = (point(s.0, &mut uf), point(s.1, &mut uf));
        uf.join(a, b);
    }
    let ids: Vec<usize> = queries.iter().map(|q| point(q.0, &mut uf)).collect();
    for (q, &id) in queries.iter().zip(&ids) {
        if q.1 {
            for s in segments.iter().filter(|s| inside(**s, q.0)) {
                let end = point(s.0, &mut uf);
                uf.join(id, end);
            }
        }
    }
    let mut number: HashMap<usize, usize> = HashMap::new();
    let out = ids
        .iter()
        .map(|&id| {
            let root = uf.find(id);
            let n = number.len();
            *number.entry(root).or_insert(n)
        })
        .collect();
    (out, number.len())
}

/// Groups of one sheet file, the same for every instance.
struct Geometry {
    /// Per symbol, per placed pin.
    pins: Vec<Vec<usize>>,
    /// Per label: group in the wire graph, or in the bus graph for bus names.
    labels: Vec<usize>,
    /// Per sheet symbol, per pin.
    sheet_pins: Vec<Vec<usize>>,
    no_connects: Vec<usize>,
    wire_groups: usize,
}

fn geometry(sheet: &Sheet) -> Geometry {
    let is_bus = |t: &str| bus_members(t).is_some();
    let (mut wq, mut bq) = (Vec::new(), Vec::new());
    for sym in &sheet.symbols {
        for p in placed_pins(sym, sheet.lib.get(&sym.lib)) {
            wq.push((sym.place(p.pos), false));
        }
    }
    for l in &sheet.labels {
        let q = if is_bus(&l.text) { &mut bq } else { &mut wq };
        q.push((l.at, true));
    }
    for s in &sheet.sheets {
        for (text, at) in &s.pins {
            let q = if is_bus(text) { &mut bq } else { &mut wq };
            q.push((*at, false));
        }
    }
    let nc_start = wq.len();
    wq.extend(sheet.no_connects.iter().map(|p| (*p, false)));
    wq.extend(sheet.junctions.iter().map(|p| (*p, true)));
    bq.extend(sheet.junctions.iter().map(|p| (*p, true)));
    let (w, wire_groups) = groups(&sheet.wires, &wq);
    let (b, _) = groups(&sheet.buses, &bq);
    let (mut wi, mut bi) = (w.into_iter(), b.into_iter());
    let mut next = |bus: bool| -> usize {
        if bus {
            bi.next().unwrap_or(0)
        } else {
            wi.next().unwrap_or(0)
        }
    };
    let pins = sheet
        .symbols
        .iter()
        .map(|sym| {
            let n = placed_pins(sym, sheet.lib.get(&sym.lib)).len();
            (0..n).map(|_| next(false)).collect()
        })
        .collect();
    let labels = sheet.labels.iter().map(|l| next(is_bus(&l.text))).collect();
    let sheet_pins = sheet
        .sheets
        .iter()
        .map(|s| s.pins.iter().map(|(t, _)| next(is_bus(t))).collect())
        .collect();
    let no_connects = (nc_start..nc_start + sheet.no_connects.len())
        .map(|_| next(false))
        .collect();
    Geometry {
        pins,
        labels,
        sheet_pins,
        no_connects,
        wire_groups,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Priority {
    SheetPin = 2,
    Hier = 3,
    Local = 4,
    LocalPower = 5,
    GlobalPower = 6,
    Global = 7,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Global(String),
    Local(usize, String),
}

/// A pin on a net.
pub(crate) struct PinOn {
    pub instance: usize,
    pub symbol: usize,
    pub number: String,
    pub net: usize,
}

pub(crate) struct Connected {
    pub nets: Vec<Net>,
    pub pins: Vec<PinOn>,
}

struct Builder<'a> {
    sheets: &'a [Sheet],
    instances: &'a [Instance],
    uf: Uf,
    keys: HashMap<Key, usize>,
    drivers: Vec<(usize, Priority, usize, String)>,
}

impl Builder<'_> {
    fn key(&mut self, k: Key) -> usize {
        if let Some(&n) = self.keys.get(&k) {
            return n;
        }
        let n = self.uf.add();
        self.keys.insert(k, n);
        n
    }

    fn drive(&mut self, node: usize, p: Priority, inst: usize, name: String) {
        let depth = self.instances[inst].depth;
        self.drivers.push((node, p, depth, name));
    }

    /// Member nodes of a bus label of kind `kind` with members `m` on instance `i`.
    fn members(&mut self, i: usize, kind: LabelKind, m: &[String], drive: bool) -> Vec<usize> {
        let path = self.instances[i].path.clone();
        m.iter()
            .map(|name| {
                let (key, p, shown) = match kind {
                    LabelKind::Global => {
                        (Key::Global(name.clone()), Priority::Global, name.clone())
                    }
                    LabelKind::Local => (
                        Key::Local(i, name.clone()),
                        Priority::Local,
                        format!("{path}{name}"),
                    ),
                    LabelKind::Hier => (
                        Key::Local(i, name.clone()),
                        Priority::Hier,
                        format!("{path}{name}"),
                    ),
                };
                let n = self.key(key);
                if drive {
                    self.drive(n, p, i, shown);
                }
                n
            })
            .collect()
    }
}

/// Nets of all instances. `refs[i][s]`: reference of symbol `s` on instance `i`.
pub(crate) fn connect(sheets: &[Sheet], instances: &[Instance], refs: &[Vec<String>]) -> Connected {
    let geo: Vec<Geometry> = sheets.iter().map(geometry).collect();
    let mut b = Builder {
        sheets,
        instances,
        uf: Uf(Vec::new()),
        keys: HashMap::new(),
        drivers: Vec::new(),
    };
    // Node of wire group g on instance i.
    let mut wire_base = Vec::new();
    for inst in instances {
        let g = &geo[inst.sheet];
        wire_base.push(b.uf.0.len());
        for _ in 0..g.wire_groups {
            b.uf.add();
        }
    }
    let mut no_connect = vec![false; b.uf.0.len()];
    let mut pins = Vec::new();
    for (i, inst) in instances.iter().enumerate() {
        let sheet = &b.sheets[inst.sheet];
        let g = &geo[inst.sheet];
        let path = inst.path.clone();
        for &n in &g.no_connects {
            no_connect[wire_base[i] + n] = true;
        }
        // Labels; buses keep their member lists for the links below.
        let mut bus_first: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (l, &grp) in sheet.labels.iter().zip(&g.labels) {
            if let Some(m) = bus_members(&l.text) {
                let nodes = b.members(i, l.kind, &m, true);
                match bus_first.get(&grp) {
                    Some(first) => {
                        for (x, y) in first.clone().iter().zip(&nodes) {
                            b.uf.join(*x, *y);
                        }
                    }
                    None => {
                        bus_first.insert(grp, nodes);
                    }
                }
                continue;
            }
            let node = wire_base[i] + grp;
            let (key, p, shown) = match l.kind {
                LabelKind::Global => (
                    Key::Global(l.text.clone()),
                    Priority::Global,
                    l.text.clone(),
                ),
                LabelKind::Local => (
                    Key::Local(i, l.text.clone()),
                    Priority::Local,
                    format!("{path}{}", l.text),
                ),
                LabelKind::Hier => (
                    Key::Local(i, format!("\u{0}hier {}", l.text)),
                    Priority::Hier,
                    format!("{path}{}", l.text),
                ),
            };
            let k = b.key(key);
            b.uf.join(node, k);
            b.drive(node, p, i, shown);
        }
        // Power pins and all pins.
        for (s, sym) in sheet.symbols.iter().enumerate() {
            let lib = sheet.lib.get(&sym.lib);
            let power = lib.map_or(Power::No, |l| l.power);
            for (p, &grp) in placed_pins(sym, lib).iter().zip(&g.pins[s]) {
                let node = wire_base[i] + grp;
                if p.kind == "power_in" && (power != Power::No || p.hidden) {
                    let name = if power == Power::No {
                        p.name.clone()
                    } else {
                        sym.prop("Value").unwrap_or("").to_owned()
                    };
                    if power == Power::Local {
                        let k = b.key(Key::Local(i, name.clone()));
                        b.uf.join(node, k);
                        b.drive(node, Priority::LocalPower, i, format!("{path}{name}"));
                    } else {
                        let k = b.key(Key::Global(name.clone()));
                        b.uf.join(node, k);
                        b.drive(node, Priority::GlobalPower, i, name);
                    }
                }
                pins.push((i, s, p.number.clone(), node));
            }
        }
        // Sheet pins drive in the parent.
        for (s, sh) in sheet.sheets.iter().enumerate() {
            for ((text, _), &grp) in sh.pins.iter().zip(&g.sheet_pins[s]) {
                if bus_members(text).is_none() {
                    b.drive(
                        wire_base[i] + grp,
                        Priority::SheetPin,
                        i,
                        format!("{path}{text}"),
                    );
                }
            }
        }
        // Links to the parent.
        let Some((parent, s)) = inst.parent else {
            continue;
        };
        let psheet = &b.sheets[instances[parent].sheet];
        let sym = &psheet.sheets[s];
        let pgeo = &geo[instances[parent].sheet];
        for (l, &grp) in sheet.labels.iter().zip(&g.labels) {
            if l.kind != LabelKind::Hier {
                continue;
            }
            let Some(k) = sym.pins.iter().position(|(t, _)| *t == l.text) else {
                continue;
            };
            let pgrp = pgeo.sheet_pins[s][k];
            match bus_members(&l.text) {
                None => b.uf.join(wire_base[i] + grp, wire_base[parent] + pgrp),
                Some(m) => {
                    let child = b.members(i, LabelKind::Hier, &m, false);
                    // Members of the parent bus: its first label, else the sheet pin.
                    let plabel = psheet
                        .labels
                        .iter()
                        .zip(&pgeo.labels)
                        .find(|(pl, &pg)| pg == pgrp && bus_members(&pl.text).is_some());
                    let up = match plabel {
                        Some((pl, _)) => {
                            let pm = bus_members(&pl.text).unwrap_or_default();
                            b.members(parent, pl.kind, &pm, false)
                        }
                        None => b.members(parent, LabelKind::Local, &m, false),
                    };
                    for (x, y) in child.iter().zip(&up) {
                        b.uf.join(*x, *y);
                    }
                }
            }
        }
    }
    finish(b, refs, pins, &no_connect)
}

fn finish(
    mut b: Builder<'_>,
    refs: &[Vec<String>],
    raw: Vec<(usize, usize, String, usize)>,
    no_connect: &[bool],
) -> Connected {
    // Best driver per net.
    let mut best: HashMap<usize, (Priority, usize, String)> = HashMap::new();
    for (node, p, depth, name) in std::mem::take(&mut b.drivers) {
        let root = b.uf.find(node);
        let better = |old: &(Priority, usize, String)| {
            (std::cmp::Reverse(p), depth, &name) < (std::cmp::Reverse(old.0), old.1, &old.2)
        };
        if best.get(&root).map_or(true, better) {
            best.insert(root, (p, depth, name));
        }
    }
    let mut nc_root: HashMap<usize, bool> = HashMap::new();
    for (n, &nc) in no_connect.iter().enumerate() {
        if nc {
            nc_root.insert(b.uf.find(n), true);
        }
    }
    // Pins per net, without power symbols and other `#` references.
    let mut by_root: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    let mut roots = Vec::with_capacity(raw.len());
    for (k, (i, s, _, node)) in raw.iter().enumerate() {
        let root = b.uf.find(*node);
        roots.push(root);
        if !refs[*i][*s].starts_with('#') {
            by_root.entry(root).or_default().push(k);
        }
    }
    let mut index: HashMap<usize, usize> = HashMap::new();
    let mut nets: Vec<Net> = Vec::new();
    for (root, ks) in &by_root {
        let name = match best.get(root) {
            Some((_, _, name)) => name.clone(),
            None => {
                let open = ks.len() == 1 || nc_root.contains_key(root);
                let mut names: Vec<(bool, String)> = ks
                    .iter()
                    .filter(|&&k| on_board(&b, &raw[k]))
                    .map(|&k| pin_net_name(&b, refs, &raw[k], open))
                    .collect();
                if names.is_empty() {
                    names = ks
                        .iter()
                        .map(|&k| pin_net_name(&b, refs, &raw[k], open))
                        .collect();
                }
                names.sort();
                names.swap_remove(0).1
            }
        };
        let mut list: Vec<(String, String)> = ks
            .iter()
            .map(|&k| (refs[raw[k].0][raw[k].1].clone(), raw[k].2.clone()))
            .collect();
        list.sort();
        list.dedup();
        index.insert(*root, nets.len());
        nets.push(Net { name, pins: list });
    }
    let pins = raw
        .into_iter()
        .zip(roots)
        .filter_map(|((instance, symbol, number, _), root)| {
            Some(PinOn {
                instance,
                symbol,
                number,
                net: *index.get(&root)?,
            })
        })
        .collect();
    Connected { nets, pins }
}

fn symbol_of<'a>(b: &'a Builder<'_>, raw: &(usize, usize, String, usize)) -> &'a Symbol {
    &b.sheets[b.instances[raw.0].sheet].symbols[raw.1]
}

fn on_board(b: &Builder<'_>, raw: &(usize, usize, String, usize)) -> bool {
    symbol_of(b, raw).on_board
}

/// (low quality, name) of the net named after pin `raw`.
fn pin_net_name(
    b: &Builder<'_>,
    refs: &[Vec<String>],
    raw: &(usize, usize, String, usize),
    open: bool,
) -> (bool, String) {
    let sheet = &b.sheets[b.instances[raw.0].sheet];
    let sym = symbol_of(b, raw);
    let lib = sheet.lib.get(&sym.lib);
    let pins = placed_pins(sym, lib);
    let pin = pins.iter().find(|p| p.number == raw.2);
    let mut reference = refs[raw.0][raw.1].clone();
    if lib.is_some_and(|l| l.units > 1) {
        reference.push_str(&unit_letters(sym.unit));
    }
    let name = pin.map_or("", |p| p.name.as_str());
    let twin = pins
        .iter()
        .any(|p| p.name == name && p.number != raw.2 && p.kind != "no_connect");
    let open = open || pin.is_some_and(|p| p.kind == "no_connect");
    let part = if name.is_empty() || name == "~" || twin {
        format!("Pad{}", raw.2)
    } else if open {
        format!("{name}-Pad{}", raw.2)
    } else {
        name.to_owned()
    };
    let head = if open { "unconnected" } else { "Net" };
    let low = part.starts_with("Pad");
    (low, format!("{head}-({reference}-{part})"))
}

/// 1 -> A, 26 -> Z, 27 -> AA.
fn unit_letters(unit: u32) -> String {
    let mut n = unit.max(1);
    let mut s = Vec::new();
    while n > 0 {
        n -= 1;
        s.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    s.reverse();
    String::from_utf8(s).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bus_names() {
        let v = |t: &str| bus_members(t);
        assert_eq!(
            v("D[0..2]"),
            Some(vec!["D0".into(), "D1".into(), "D2".into()])
        );
        assert_eq!(v("D[1..0]"), Some(vec!["D1".into(), "D0".into()]));
        assert_eq!(
            v("I2C{SDA SCL}"),
            Some(vec!["I2C.SDA".into(), "I2C.SCL".into()])
        );
        assert_eq!(
            v("{A[0..1] CLK}"),
            Some(vec!["A0".into(), "A1".into(), "CLK".into()])
        );
        assert_eq!(v("out"), None);
        assert_eq!(v("x[1]"), None);
        assert_eq!(v("x[0..99999]"), None);
    }

    #[test]
    fn points_on_segments() {
        let s = ((0, 0), (10, 0));
        assert!(inside(s, (5, 0)));
        assert!(!inside(s, (0, 0)));
        assert!(!inside(s, (5, 1)));
        assert!(!inside(s, (11, 0)));
        assert!(inside(((0, 0), (10, 10)), (3, 3)));
    }

    #[test]
    fn crossing_wires_do_not_join_a_junction_does() {
        let wires = [((0, 0), (10, 0)), ((5, -5), (5, 5))];
        let q = [((0, 0), false), ((5, -5), false), ((5, 0), true)];
        let (g, n) = groups(&wires, &q[..2]);
        assert_eq!((g[0] != g[1], n), (true, 2));
        let (g, _) = groups(&wires, &q);
        assert_eq!(g[0], g[1]);
    }

    #[test]
    fn unit_letter_sequence() {
        assert_eq!(unit_letters(1), "A");
        assert_eq!(unit_letters(26), "Z");
        assert_eq!(unit_letters(27), "AA");
    }
}
