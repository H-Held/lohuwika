// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Nets from the geometry: wires, net names and pins.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::read::{Point, Sheet};
use super::symbol::Part;

/// Points joined to nets (union-find).
#[derive(Default)]
struct Joined {
    index: HashMap<Point, usize>,
    parent: Vec<usize>,
}

impl Joined {
    fn point(&mut self, p: Point) -> usize {
        let next = self.parent.len();
        let k = *self.index.entry(p).or_insert(next);
        if k == next {
            self.parent.push(k);
        }
        k
    }

    fn root(&mut self, mut k: usize) -> usize {
        while self.parent[k] != k {
            self.parent[k] = self.parent[self.parent[k]];
            k = self.parent[k];
        }
        k
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        self.parent[a.max(b)] = a.min(b);
    }
}

/// Is `p` on the straight line from `a` to `b`?
fn on_wire(p: Point, (a, b): (Point, Point)) -> bool {
    let inside = |v: i64, s: i64, e: i64| s.min(e) <= v && v <= s.max(e);
    inside(p.0, a.0, b.0)
        && inside(p.1, a.1, b.1)
        && (b.0 - a.0) * (p.1 - a.1) == (b.1 - a.1) * (p.0 - a.0)
}

/// The wires by row, by column and the slanted ones.
struct Wires<'a> {
    all: &'a [(Point, Point)],
    rows: HashMap<i64, Vec<usize>>,
    columns: HashMap<i64, Vec<usize>>,
    slanted: Vec<usize>,
}

impl<'a> Wires<'a> {
    fn new(all: &'a [(Point, Point)]) -> Self {
        let (mut rows, mut columns) = (HashMap::new(), HashMap::new());
        let mut slanted = Vec::new();
        for (k, (a, b)) in all.iter().enumerate() {
            if a.1 == b.1 {
                rows.entry(a.1).or_insert_with(Vec::new).push(k);
            } else if a.0 == b.0 {
                columns.entry(a.0).or_insert_with(Vec::new).push(k);
            } else {
                slanted.push(k);
            }
        }
        Self {
            all,
            rows,
            columns,
            slanted,
        }
    }

    /// Wires through `p`.
    fn at(&self, p: Point) -> impl Iterator<Item = usize> + '_ {
        let row = self.rows.get(&p.1).into_iter().flatten();
        let column = self.columns.get(&p.0).into_iter().flatten();
        row.chain(column)
            .chain(&self.slanted)
            .copied()
            .filter(move |&k| on_wire(p, self.all[k]))
    }
}

/// Net names of the pins of every part. Wires touch where one ends on the other; two that only
/// cross do not.
pub(super) fn connect(
    sheet: &Sheet,
    parts: &[Part],
    warnings: &mut Vec<String>,
) -> Vec<Vec<String>> {
    let mut nets = Joined::default();
    let wires = Wires::new(&sheet.wires);
    let ends = sheet.wires.iter().flat_map(|&(a, b)| [a, b]);
    let flags = sheet.flags.iter().map(|f| f.0);
    let pins = parts.iter().flat_map(|p| p.pins.iter().copied());
    for p in ends.chain(flags).chain(pins.clone()) {
        let k = nets.point(p);
        for w in wires.at(p) {
            let end = nets.point(sheet.wires[w].0);
            nets.join(k, end);
        }
    }
    // The same name at two places is one net; upper and lower case are the same.
    let mut named: BTreeMap<String, (usize, &str)> = BTreeMap::new();
    for (at, name) in &sheet.flags {
        let k = nets.point(*at);
        let key = match name.to_ascii_lowercase() {
            n if n == "gnd" => "0".to_owned(),
            n => n,
        };
        let first = named.entry(key).or_insert((k, name)).0;
        nets.join(first, k);
    }
    // Names of the nets; ground wins, else the first in the file.
    let mut names: HashMap<usize, String> = HashMap::new();
    let mut taken: BTreeSet<String> = BTreeSet::new();
    if let Some((k, _)) = named.get("0") {
        names.insert(nets.root(*k), "0".to_owned());
    }
    taken.insert("0".to_owned());
    for (at, name) in &sheet.flags {
        let k = nets.point(*at);
        let k = nets.root(k);
        match names.get(&k) {
            Some(n) if n == "0" && name.eq_ignore_ascii_case("gnd") => {}
            Some(n) if *n != clean(name) && !n.eq_ignore_ascii_case(name) => {
                let text =
                    format!("net {n} is also named {name}; only {n} is known in the netlist");
                if !warnings.contains(&text) {
                    warnings.push(text);
                }
            }
            Some(_) => {}
            None => {
                let n = free(&clean(name), &mut taken);
                if n != *name {
                    warnings.push(format!("net {name} is named {n} in the netlist"));
                }
                names.insert(k, n);
            }
        }
    }
    let mut on_pin: HashMap<Point, usize> = HashMap::new();
    for p in pins {
        *on_pin.entry(p).or_default() += 1;
    }
    let flagged: BTreeSet<Point> = sheet.flags.iter().map(|f| f.0).collect();
    let mut result = Vec::new();
    let (mut free_net, mut open_pin) = (0, 0);
    for part in parts {
        let mut of_part = Vec::new();
        for (n, &p) in part.pins.iter().enumerate() {
            let k = nets.point(p);
            let k = nets.root(k);
            let alone = on_pin[&p] == 1 && !flagged.contains(&p) && wires.at(p).next().is_none();
            if alone {
                let pin = format!("{}.{}", part.name, n + 1);
                warnings.push(format!("pin {pin} at ({}, {}) unconnected", p.0, p.1));
            }
            let name = names.entry(k).or_insert_with(|| {
                let (count, start) = if alone {
                    (&mut open_pin, "NC")
                } else {
                    (&mut free_net, "N")
                };
                loop {
                    *count += 1;
                    let n = format!("{start}{count:03}");
                    if taken.insert(n.to_ascii_lowercase()) {
                        return n;
                    }
                }
            });
            of_part.push(name.clone());
        }
        result.push(of_part);
    }
    result
}

/// Net name without the characters that end a word in a netlist.
fn clean(name: &str) -> String {
    let bad = |c: char| c.is_whitespace() || ",()={}'\";$".contains(c);
    name.replace(bad, "_")
}

/// `name`, or with a number when another net has it.
fn free(name: &str, taken: &mut BTreeSet<String>) -> String {
    let mut n = name.to_owned();
    let mut k = 1;
    while !taken.insert(n.to_ascii_lowercase()) {
        k += 1;
        n = format!("{name}_{k}");
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_a_wire_includes_both_ends_and_slanted_wires() {
        let wire = ((0, 0), (4, 2));
        for p in [(0, 0), (2, 1), (4, 2)] {
            assert!(on_wire(p, wire), "{p:?}");
        }
        // Beside the line, or on it behind an end.
        for p in [(2, 2), (6, 3), (-2, -1)] {
            assert!(!on_wire(p, wire), "{p:?}");
        }
    }

    fn part(name: &str, pins: &[Point]) -> Vec<Part> {
        let sheet = Sheet {
            symbols: vec![super::super::read::Placed {
                symbol: "res".to_owned(),
                at: (0, 0),
                orientation: (false, 0),
                attributes: vec![("instname".to_owned(), name.to_owned())],
            }],
            ..Sheet::default()
        };
        let mut parts = super::super::symbol::place(&sheet, &[], "a").expect("a resistor");
        parts[0].pins = pins.to_vec();
        parts
    }

    fn nets(
        wires: &[(Point, Point)],
        flags: &[(Point, &str)],
        pins: &[Point],
    ) -> (Vec<String>, Vec<String>) {
        let sheet = Sheet {
            wires: wires.to_vec(),
            flags: flags.iter().map(|&(p, n)| (p, n.to_owned())).collect(),
            ..Sheet::default()
        };
        let mut warnings = Vec::new();
        let nets = connect(&sheet, &part("R1", pins), &mut warnings);
        (nets.into_iter().flatten().collect(), warnings)
    }

    #[test]
    fn crossing_wires_do_not_touch_but_a_wire_ending_on_one_does() {
        let cross = [((0, 1), (2, 1)), ((1, 0), (1, 2))];
        let (names, _) = nets(&cross, &[], &[(0, 1), (1, 0)]);
        assert_eq!(names, ["N001", "N002"]);
        let tee = [((0, 1), (2, 1)), ((1, 1), (1, 2))];
        let (names, warnings) = nets(&tee, &[], &[(0, 1), (1, 2)]);
        assert_eq!(names, ["N001", "N001"]);
        assert!(warnings.is_empty());
    }

    #[test]
    fn an_unconnected_pin_gets_its_own_net_and_a_warning() {
        let (names, warnings) = nets(&[], &[], &[(0, 0), (5, 5)]);
        assert_eq!(names, ["NC001", "NC002"]);
        assert_eq!(warnings[1], "pin R1.2 at (5, 5) unconnected");
    }

    #[test]
    fn one_name_is_one_net_and_a_second_name_is_reported() {
        let flags = [((0, 0), "Out"), ((5, 5), "OUT")];
        let (names, warnings) = nets(&[], &flags, &[(0, 0), (5, 5)]);
        assert_eq!(names, ["Out", "Out"]);
        assert!(warnings.is_empty(), "{warnings:?}");
        let flags = [((0, 0), "a"), ((0, 0), "b"), ((5, 5), "GND")];
        let (names, warnings) = nets(&[], &flags, &[(0, 0), (5, 5)]);
        assert_eq!(names, ["a", "0"]);
        assert_eq!(
            warnings,
            ["net a is also named b; only a is known in the netlist"]
        );
    }

    #[test]
    fn a_taken_name_gets_a_number() {
        assert_eq!(clean("a b(c)=$;"), "a_b_c____");
        let mut taken = BTreeSet::from(["x".to_owned()]);
        assert_eq!(free("X", &mut taken), "X_2");
        assert_eq!(free("x", &mut taken), "x_3");
        assert_eq!(free("y", &mut taken), "y");
    }
}
