// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `info` (R2): counts, board size, layers, nets, footprints, zones, config entries.
//! Findings: pads without a net.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use crate::board::Board;
use crate::config::Entry;
use crate::geom;
use crate::json::J;
use crate::{Direction, ToolOutput};

/// `R2` < `R10`: letters, then number, then the rest.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    fn split(s: &str) -> (&str, u64, &str) {
        let p = s.find(|c: char| c.is_ascii_digit()).unwrap_or(s.len());
        let rest = &s[p..];
        let q = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        (&s[..p], rest[..q].parse().unwrap_or(0), &rest[q..])
    }
    let (x, y) = (split(a), split(b));
    x.0.cmp(y.0)
        .then(x.1.cmp(&y.1))
        .then(x.2.cmp(y.2))
        .then(a.cmp(b))
}

/// `info` has no better or worse direction: every changed value is `changed`.
pub fn direction(_key: &str) -> Direction {
    Direction::None
}

pub fn run(board: &Board, entries: &[&Entry]) -> ToolOutput {
    let pads: usize = board.footprints.iter().map(|f| f.pads.len()).sum();
    let arcs = board.tracks.iter().filter(|t| t.mid.is_some()).count();
    let copper: Vec<_> = board.copper_layers().collect();
    let copper_zones: Vec<_> = board.zones.iter().filter(|z| !z.rule_area).collect();
    let nets = board.nets();
    let pads_by_net = board.pads_by_net();

    let mut findings = Vec::new();
    let mut fps: Vec<_> = board.footprints.iter().collect();
    fps.sort_by(|a, b| natural_cmp(&a.reference, &b.reference));
    for f in &fps {
        let mut ps: Vec<_> = f.pads.iter().collect();
        ps.sort_by(|a, b| natural_cmp(&a.number, &b.number));
        for p in ps {
            if p.net.is_none() && !p.number.is_empty() && p.kind != "np_thru_hole" {
                let item = format!("{}.{}", f.reference, p.number);
                findings.push(J::finding(
                    "pad_without_net",
                    &item,
                    format!("pad {item} has no net"),
                ));
            }
        }
    }

    let net_rows = {
        let mut rows: Vec<(f64, &str, J)> = nets
            .iter()
            .map(|n| {
                let tr: Vec<_> = board
                    .tracks
                    .iter()
                    .filter(|t| t.net.as_deref() == Some(n))
                    .collect();
                let len: f64 = tr.iter().map(|t| t.length()).sum();
                let vias = board
                    .vias
                    .iter()
                    .filter(|v| v.net.as_deref() == Some(n))
                    .count();
                let np = pads_by_net.get(n).map_or(0, Vec::len);
                (
                    len,
                    *n,
                    J::obj([
                        ("name", J::str(n)),
                        ("pads", J::count(np)),
                        ("tracks", J::count(tr.len())),
                        ("vias", J::count(vias)),
                        ("track_length_mm", J::Num(len)),
                    ]),
                )
            })
            .collect();
        // Longest tracks first ("worst" for --detail summary), then by name.
        rows.sort_by(|a, b| b.0.total_cmp(&a.0).then(natural_cmp(a.1, b.1)));
        rows.into_iter().map(|r| r.2).collect::<Vec<_>>()
    };

    let fp_rows = fps
        .iter()
        .map(|f| {
            J::obj([
                ("ref", J::str(&f.reference)),
                ("footprint", J::str(&f.lib_id)),
                ("x_mm", J::Num(f.pos.0)),
                ("y_mm", J::Num(f.pos.1)),
                ("rotation_deg", J::Num(f.rotation)),
                ("side", J::str(f.side.as_str())),
                ("pads", J::count(f.pads.len())),
            ])
        })
        .collect();

    let mut zone_names: BTreeSet<String> = BTreeSet::new();
    let mut zone_rows: Vec<(f64, J)> = copper_zones
        .iter()
        .map(|z| {
            let area = geom::polygon_area(&z.outline);
            // Name for matching in --compare: net@layers, numbered when used twice.
            let base = format!("{}@{}", z.net.as_deref().unwrap_or("-"), z.layers.join("+"));
            let mut name = base.clone();
            let mut k = 1;
            while !zone_names.insert(name.clone()) {
                k += 1;
                name = format!("{base}#{k}");
            }
            (
                area,
                J::obj([
                    ("name", J::Str(name)),
                    ("net", z.net.as_deref().map_or(J::Null, J::str)),
                    (
                        "layers",
                        J::Arr(z.layers.iter().map(|l| J::str(l)).collect()),
                    ),
                    ("outline_area_mm2", J::Num(area)),
                ]),
            )
        })
        .collect();
    zone_rows.sort_by(|a, b| b.0.total_cmp(&a.0));

    let layer_rows = copper
        .iter()
        .map(|l| {
            J::obj([
                ("name", J::str(&l.name)),
                ("type", J::str(&l.kind)),
                ("thickness_mm", J::opt_num(l.thickness_mm)),
            ])
        })
        .collect();

    let entry_rows = entries
        .iter()
        .map(|e| {
            let mut pad_set: BTreeSet<String> = BTreeSet::new();
            for n in &e.nets {
                for (f, p) in pads_by_net.get(n.as_str()).into_iter().flatten() {
                    pad_set.insert(format!("{}.{}", f.reference, p.number));
                }
            }
            pad_set.extend(e.pads.iter().cloned());
            for r in &e.refs {
                if let Some(f) = board.footprint(r) {
                    pad_set.extend(
                        f.pads
                            .iter()
                            .map(|p| format!("{}.{}", f.reference, p.number)),
                    );
                }
            }
            let in_nets = |n: &Option<String>| n.as_ref().is_some_and(|n| e.nets.contains(n));
            let len: f64 = board
                .tracks
                .iter()
                .filter(|t| in_nets(&t.net))
                .map(|t| t.length())
                .sum();
            let vias = board.vias.iter().filter(|v| in_nets(&v.net)).count();
            J::obj([
                ("name", J::str(&e.name)),
                ("pads", J::count(pad_set.len())),
                ("track_length_mm", J::Num(len)),
                ("vias", J::count(vias)),
            ])
        })
        .collect();

    let board_size = match board.outline {
        Some(o) => J::obj([
            ("width_mm", J::Num(o.width())),
            ("height_mm", J::Num(o.height())),
            ("min_x_mm", J::Num(o.min.0)),
            ("min_y_mm", J::Num(o.min.1)),
            ("max_x_mm", J::Num(o.max.0)),
            ("max_y_mm", J::Num(o.max.1)),
            ("thickness_mm", J::opt_num(board.thickness_mm)),
        ]),
        None => J::Null,
    };
    let mut warnings = Vec::new();
    if board.outline.is_none() {
        warnings.push("no board outline (Edge.Cuts): board size unknown".to_owned());
    }

    let results = J::obj([
        (
            "counts",
            J::obj([
                ("footprints", J::count(board.footprints.len())),
                ("pads", J::count(pads)),
                ("nets", J::count(nets.len())),
                ("tracks", J::count(board.tracks.len())),
                ("arcs", J::count(arcs)),
                ("vias", J::count(board.vias.len())),
                ("zones", J::count(copper_zones.len())),
                ("copper_layers", J::count(copper.len())),
                ("findings", J::count(findings.len())),
            ]),
        ),
        ("file_version", J::Int(board.version)),
        ("board", board_size),
        ("layers", J::Arr(layer_rows)),
        ("nets", J::Arr(net_rows)),
        ("footprints", J::Arr(fp_rows)),
        (
            "zones",
            J::Arr(zone_rows.into_iter().map(|z| z.1).collect()),
        ),
        ("entries", J::Arr(entry_rows)),
    ]);
    ToolOutput {
        results,
        findings,
        warnings,
    }
}

#[cfg(test)]
mod tests {
    use super::natural_cmp;
    use std::cmp::Ordering;

    #[test]
    fn natural_order_of_refs_and_pads() {
        assert_eq!(natural_cmp("R2", "R10"), Ordering::Less);
        assert_eq!(natural_cmp("C1", "R1"), Ordering::Less);
        assert_eq!(natural_cmp("A10", "A9"), Ordering::Greater);
        assert_eq!(natural_cmp("1", "EP"), Ordering::Less);
    }

    #[test]
    fn only_the_same_text_is_equal() {
        assert_eq!(natural_cmp("R1", "R1"), Ordering::Equal);
        // The same number written differently still has an order.
        assert_eq!(natural_cmp("R01", "R1"), Ordering::Less);
    }
}
