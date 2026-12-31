// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Resistance and inductance of the traces of a net (LoHuWiKa#360). References: closed formulas
//! written here, never the tested code. In netlists: `lohuwika-cli`, `tests/board_parasitics.rs`.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::Dir;
use lohuwika_layout::coil::CoilBoard;
use lohuwika_layout::parasitics::{find, Choice, NetTree, Parasitics, Pin, Row, Wanted};
use lohuwika_layout::LayoutError;
use lohuwika_math as m;

const SIGMA: f64 = 5.96e7;
const THICKNESS: f64 = 35e-6;

fn track(a: (f64, f64), b: (f64, f64), width: f64) -> String {
    track_on("F.Cu", a, b, width)
}

fn track_on(layer: &str, a: (f64, f64), b: (f64, f64), width: f64) -> String {
    format!(
        "(segment (start {} {}) (end {} {}) (width {width}) (layer \"{layer}\") (net \"N\"))\n",
        a.0, a.1, b.0, b.1
    )
}

/// A part with square pads `size` wide on net `N`, numbered from 1.
fn part(name: &str, size: f64, pads: &[(f64, f64)]) -> String {
    let one = |(k, p): (usize, &(f64, f64))| {
        format!(
            "(pad \"{}\" smd rect (at {} {}) (size {size} {size}) (layers \"F.Cu\") (net \"N\"))",
            k + 1,
            p.0,
            p.1
        )
    };
    let pads: Vec<String> = pads.iter().enumerate().map(one).collect();
    format!(
        "(footprint \"t:p\" (layer \"F.Cu\") (at 0 0) \
         (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\")) {})\n",
        pads.concat()
    )
}

/// A folder of its own: the tests run at the same time.
fn scratch() -> Dir {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let k = COUNT.fetch_add(1, Ordering::Relaxed);
    Dir::new(&format!("parasitics-{k}"))
}

fn pin(element: &str) -> Pin {
    Pin {
        element: element.to_owned(),
        number: 1,
        sense: false,
    }
}

fn board(dir: &Dir, copper: &str, config: &str) -> CoilBoard {
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n{copper}\
         (gr_rect (start 0 0) (end 70 70) (stroke (width 0.05) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")))\n"
    );
    let path = dir.write("b.kicad_pcb", &text);
    let config = dir.write("c.toml", config);
    CoilBoard::read(&path, Some(&config)).expect("board")
}

/// The net `n` of `copper` with the elements `parts` on it.
fn full(copper: &str, grid: f64, parts: &[&str]) -> Result<Parasitics, LayoutError> {
    let dir = scratch();
    let b = board(&dir, copper, &format!("[dc]\ngrid_mm = {grid}\n"));
    let wanted = Wanted {
        net: "n".to_owned(),
        pins: parts.iter().map(|p| pin(p)).collect(),
    };
    find(&b, Choice::Full, &[wanted], &[])
}

#[track_caller]
fn tree(copper: &str, grid: f64, parts: &[&str]) -> NetTree {
    let found = full(copper, grid, parts).expect("solved");
    match &found.rows[..] {
        [Row::Tree(t)] => t.clone(),
        other => panic!("{other:?}"),
    }
}

#[track_caller]
fn reason(copper: &str, grid: f64, parts: &[&str]) -> String {
    let found = full(copper, grid, parts).expect("solved");
    match &found.rows[..] {
        [Row::Ideal { reason, .. }] => reason.clone(),
        other => panic!("{other:?}"),
    }
}

/// Ohm; lengths in mm.
fn ohms(length: f64, width: f64) -> f64 {
    length / width / (SIGMA * THICKNESS)
}

/// Ruehli's formula for a flat conductor, H; lengths in mm.
fn henries(length: f64, width: f64) -> f64 {
    let (l, s) = (length * 1e-3, width * 1e-3 + THICKNESS);
    2e-7 * l * (m::ln(2.0 * l / s) + 0.5 + 0.2235 * s / l)
}

#[track_caller]
fn close(got: f64, want: f64, part: f64) {
    let off = got / want - 1.0;
    assert!(off.abs() <= part, "{got} for {want}: {:.2} %", off * 100.0);
}

/// Pads 0.5 mm wide, 50 mm from edge to edge.
fn straight(width: f64) -> String {
    part("R1", 0.5, &[(5.0, 5.0)])
        + &part("C1", 0.5, &[(55.5, 5.0)])
        + &track((5.0, 5.0), (55.5, 5.0), width)
}

#[test]
fn c1_a_straight_trace_has_the_values_of_the_formulas() {
    let t = tree(&straight(0.5), 0.05, &["r1", "c1"]);
    assert_eq!((t.nodes, t.branches.len()), (2, 1));
    close(t.branches[0].ohms, ohms(50.0, 0.5), 0.01);
    close(t.branches[0].henries, henries(50.0, 0.5), 0.02);
    assert!(t.error < 1e-9 && !t.covered && t.warnings.is_empty());
}

/// The width in whole cells does not count for the resistance: 0.1 mm is the usual grid.
#[test]
fn the_grid_does_not_change_the_resistance() {
    for width in [0.15, 0.2, 0.25, 0.5] {
        let t = tree(&straight(width), 0.1, &["r1", "c1"]);
        close(t.branches[0].ohms, ohms(50.0, width), 0.01);
        // At 45 and at about 27 degrees; the pads are round enough for 1 mm of doubt.
        for to in [(40.0, 40.0), (45.0, 25.0)] {
            let copper = part("R1", 0.1, &[(5.0, 5.0)])
                + &part("C1", 0.1, &[to])
                + &track((5.0, 5.0), to, width);
            let t = tree(&copper, 0.1, &["r1", "c1"]);
            let (x, y): (f64, f64) = (to.0 - 5.0, to.1 - 5.0);
            let long = (x * x + y * y).sqrt();
            close(t.branches[0].ohms, ohms(long, width), 0.02);
        }
    }
}

/// Three pads and a junction.
fn t_shape() -> String {
    part("R1", 1.0, &[(5.0, 20.0)])
        + &part("C1", 1.0, &[(45.0, 20.0)])
        + &part("R2", 1.0, &[(20.0, 45.0)])
        + &track((5.0, 20.0), (45.0, 20.0), 0.5)
        + &track((20.0, 20.0), (20.0, 45.0), 0.5)
}

#[test]
fn c5_three_pads_have_a_junction() {
    let t = tree(&t_shape(), 0.05, &["r1", "c1", "r2"]);
    assert_eq!((t.nodes, t.branches.len()), (4, 3));
    // From the edge of the pad to the middle of the junction.
    let arms = [14.5, 24.5, 24.5];
    for b in &t.branches {
        let arm = arms[b.a.min(b.b)];
        assert_eq!(b.a.max(b.b), 3);
        close(b.ohms, ohms(arm, 0.5), 0.01);
        close(b.henries, henries(arm, 0.5), 0.03);
    }
    close(t.between(0, 1).0, ohms(39.0, 0.5), 0.01);
    close(t.between(1, 2).0, ohms(49.0, 0.5), 0.01);
}

/// 20 pieces of a straight trace, with `more` on it.
fn chain(more: &str) -> String {
    let at = |k: usize| (5.0 + 50.5 * k as f64 / 20.0, 5.0);
    let pieces: Vec<String> = (0..20).map(|k| track(at(k), at(k + 1), 0.5)).collect();
    part("R1", 0.5, &[(5.0, 5.0)]) + &part("C1", 0.5, &[(55.5, 5.0)]) + &pieces.concat() + more
}

#[test]
fn c7_c8_a_chain_is_one_branch_up_to_a_pad() {
    let t = tree(&chain(""), 0.05, &["r1", "c1"]);
    assert_eq!(t.branches.len(), 1);
    close(t.branches[0].henries, henries(50.0, 0.5), 0.02);
    let copper = chain(&part("U1", 0.5, &[(25.0, 5.0)]));
    let t = tree(&copper, 0.05, &["r1", "c1", "u1"]);
    assert_eq!((t.nodes, t.branches.len()), (3, 2));
    close(t.between(0, 2).0, ohms(19.5, 0.5), 0.01);
    close(t.between(2, 1).0, ohms(30.0, 0.5), 0.01);
    // A pad that the netlist does not name is only copper.
    assert_eq!(tree(&copper, 0.05, &["r1", "c1"]).branches.len(), 1);
}

/// The pads of a part on one net are one point: two traces side by side.
#[test]
fn pads_of_one_part_are_joined() {
    let copper = part("U1", 0.5, &[(5.0, 5.0), (5.0, 25.0)])
        + &part("J1", 0.5, &[(45.5, 5.0), (25.5, 25.0)])
        + &track((5.0, 5.0), (45.5, 5.0), 0.5)
        + &track((5.0, 25.0), (25.5, 25.0), 0.5);
    let t = tree(&copper, 0.05, &["xu1", "xj1"]);
    assert_eq!((t.nodes, t.branches.len()), (2, 1));
    assert_eq!(t.terminals[0].pads, ["U1.1", "U1.2"]);
    let (a, b) = (ohms(40.0, 0.5), ohms(20.0, 0.5));
    close(t.branches[0].ohms, a * b / (a + b), 0.01);
    // The current shares as the resistances say; the traces are far apart, 20 mm.
    let share = b / (a + b);
    let own =
        share * share * henries(40.0, 0.5) + (1.0 - share) * (1.0 - share) * henries(20.0, 0.5);
    let got = t.branches[0].henries;
    assert!(got > own && got < 1.2 * own, "{got} {own}");
}

#[test]
fn a_via_joins_the_layers() {
    let copper = part("R1", 0.5, &[(5.0, 5.0)])
        + &part("C1", 0.5, &[(45.0, 5.0)])
        + &track((5.0, 5.0), (15.0, 5.0), 0.5)
        + &track_on("B.Cu", (15.0, 5.0), (35.0, 5.0), 0.5)
        + &track((35.0, 5.0), (45.0, 5.0), 0.5);
    let via = |x: f64, drill: f64| {
        format!(
            "(via (at {x} 5) (size 0.6) (drill {drill}) (layers \"F.Cu\" \"B.Cu\") (net \"N\"))\n"
        )
    };
    let t = tree(
        &(copper.clone() + &via(15.0, 0.3) + &via(35.0, 0.3)),
        0.05,
        &["r1", "c1"],
    );
    // Two barrels, 1.6 mm long, 25 um of copper; the lands are ideal.
    let area = std::f64::consts::PI * (0.15 * 0.15 - 0.125 * 0.125);
    let barrel = 1.6 / area / (SIGMA * 1e-3);
    let plating = lohuwika_layout::config::DcConfig::default().plating_um;
    assert_eq!(plating, 25.0);
    close(
        t.branches[0].ohms,
        ohms(39.5 - 1.2, 0.5) + 2.0 * barrel,
        0.01,
    );
    let want = "no copper from pad C1.1 to pad R1.1";
    assert_eq!(reason(&copper, 0.05, &["r1", "c1"]), want);
}

/// A ring with four pads has no tree: the table says how far it is off.
#[test]
fn a_loop_is_named() {
    let corner = [(5.0, 5.0), (45.0, 5.0), (45.0, 45.0), (5.0, 45.0)];
    let mut copper = String::new();
    for k in 0..4 {
        copper += &part(&format!("R{k}"), 1.0, &[corner[k]]);
        copper += &track(corner[k], corner[(k + 1) % 4], 0.5);
    }
    let found = full(&copper, 0.1, &["r0", "r1", "r2", "r3"]).expect("solved");
    let text = found.table();
    assert!(
        text.contains("loop in the copper: resistances off by up to "),
        "{text}"
    );
    let two = full(&copper, 0.1, &["r0", "r2"]).expect("solved");
    assert!(!two.table().contains("loop"), "{}", two.table());
    let Row::Tree(t) = &two.rows[0] else {
        panic!("no tree");
    };
    close(t.branches[0].ohms, ohms(78.0, 0.5) / 2.0, 0.01);
}

#[test]
fn copper_without_values_has_a_reason() {
    let zone = |net: &str, layer: &str| {
        format!(
            "(zone (net \"{net}\") (layer \"{layer}\") (polygon (pts (xy 1 1) (xy 60 1) (xy 60 60) (xy 1 60))) \
             (filled_polygon (layer \"{layer}\") (pts (xy 1 1) (xy 60 1) (xy 60 60) (xy 1 60))))\n"
        )
    };
    let copper = straight(0.5);
    let found = full(&(copper.clone() + &zone("N", "F.Cu")), 0.1, &["r1", "c1"]).expect("solved");
    assert!(found.table().ends_with("zone, ideal"), "{}", found.table());
    assert!(found.warnings().is_empty());
    let found = full(&(copper.clone() + &zone("GND", "B.Cu")), 0.1, &["r1", "c1"]).expect("solved");
    let want = "parasitics: a zone of another net lies over or under 'n'; real inductance is lower";
    assert_eq!(found.warnings(), [want]);
    assert_eq!(reason(&copper, 0.1, &["r1"]), "only one part on it");
    assert_eq!(
        reason(&copper, 0.1, &["r1", "c1", "v1"]),
        "pad V1.1 is not on the board"
    );
    // Two tracks 0.05 mm apart: the grid would join them.
    let near = part("R1", 0.5, &[(5.0, 5.0)])
        + &part("C1", 0.5, &[(5.0, 7.0)])
        + &track((5.0, 5.0), (45.0, 5.0), 0.5)
        + &track((45.0, 5.0), (45.0, 5.55), 0.5)
        + &track((45.0, 5.55), (5.0, 5.55), 0.5)
        + &track((5.0, 5.55), (5.0, 7.0), 0.5);
    let text = reason(&near, 0.1, &["r1", "c1"]);
    assert!(text.contains("closes a gap of "), "{text}");
}

#[test]
fn limits_hold_per_net() {
    let e = full(&straight(0.5), 0.002, &["r1", "c1"]).expect_err("too many");
    assert_eq!(
        (e.code, e.message.contains("net 'n'")),
        ("E0901", true),
        "{e}"
    );
    let copper = straight(40.0)
        .replace("5.0", "30.0")
        .replace("(start 5 5)", "(start 5 30)");
    let copper = copper
        .replace("(at 5 5)", "(at 5 30)")
        .replace("(at 55.5 5)", "(at 55.5 30)");
    let copper = copper.replace("(end 55.5 5)", "(end 55.5 30)");
    let e = full(&copper, 0.05, &["r1", "c1"]).expect_err("too many");
    let text = "net 'n' has ";
    assert!(e.code == "E1484" && e.message.starts_with(text), "{e}");
    assert!(
        e.message
            .contains("conductor pieces (limit 150000); raise grid_mm"),
        "{e}"
    );
}

#[test]
fn c13_a_net_of_the_config_must_exist() {
    let dir = scratch();
    let nets = |n: &str| format!("[parasitics]\nnets = [\"{n}\"]\n");
    let b = board(&dir, &straight(0.5), &nets("M"));
    let e = find(&b, Choice::Selected, &[], &[]).expect_err("unknown");
    let want = "parasitics: net 'M' is not on the board";
    assert_eq!((e.code, e.message.as_str()), ("E1550", want));
    let b = board(&dir, &straight(0.5), &nets("N"));
    let found = find(&b, Choice::Selected, &[], &[]).expect("known");
    assert_eq!(found.others, ["N"]);
}

/// R1: `selected` takes the nets of the config, `full` all.
#[test]
fn only_the_selected_nets_have_values() {
    let dir = scratch();
    let second = (part("R2", 0.5, &[(5.0, 15.0)])
        + &part("C2", 0.5, &[(55.5, 15.0)])
        + &track((5.0, 15.0), (55.5, 15.0), 0.5))
        .replace("\"N\"", "\"M\"");
    let copper = straight(0.5) + &second;
    let b = board(&dir, &copper, "[parasitics]\nnets = [\"M\"]\n");
    let wanted = [("n", ["r1", "c1"]), ("m", ["r2", "c2"])].map(|(net, parts)| Wanted {
        net: net.to_owned(),
        pins: parts.iter().map(|p| pin(p)).collect(),
    });
    let trees = |choice| {
        let found = find(&b, choice, &wanted, &[]).expect("solved");
        let is_tree = |r: &Row| match r {
            Row::Tree(_) => "tree".to_owned(),
            Row::Ideal { reason, .. } => reason.clone(),
        };
        found.rows.iter().map(is_tree).collect::<Vec<_>>()
    };
    assert_eq!(trees(Choice::Selected), ["not selected", "tree"]);
    assert_eq!(trees(Choice::Full), ["tree", "tree"]);
}

/// Reasons and warnings without a value of their own (LoHuWiKa#406).
#[test]
fn hidden_pads_two_nets_and_bare_vias_are_named() {
    // The larger pad is painted later and covers the first one.
    let hidden = part("R1", 0.5, &[(5.0, 5.0)])
        + &part("C1", 1.0, &[(5.0, 5.0)])
        + &part("C2", 0.5, &[(30.0, 5.0)])
        + &track((5.0, 5.0), (30.0, 5.0), 0.5);
    assert_eq!(
        reason(&hidden, 0.1, &["r1", "c1", "c2"]),
        "R1.1 lies under another pad"
    );
    // The netlist does not know upper case.
    let small = track((5.0, 20.0), (30.0, 20.0), 0.5).replace("\"N\"", "\"n\"");
    let text = reason(&(straight(0.5) + &small), 0.1, &["r1", "c1"]);
    assert_eq!(text, "the board has the nets 'N' and 'n' for it");
    let via =
        "(via (at 20 5) (size 0.6) (drill 0) (layers \"F.Cu\" \"B.Cu\") (net \"N\"))\n".to_owned();
    let found = full(&(straight(0.5) + &via), 0.1, &["r1", "c1"]).expect("solved");
    let want = "net 'n': 1 vias have no drill size; they do not join layers";
    let all = found.warnings();
    assert!(all.iter().any(|w| w.contains(want)), "{all:?}");
}

/// Many parts on wide copper: the memory for the currents has a limit of its own.
#[test]
fn cells_times_parts_have_a_limit() {
    let mut copper = track((10.0, 30.0), (58.0, 30.0), 28.0);
    let names: Vec<String> = (0..240).map(|k| format!("R{k}")).collect();
    for (k, name) in names.iter().enumerate() {
        let at = (10.0 + 2.0 * (k % 24) as f64, 20.0 + 2.0 * (k / 24) as f64);
        copper += &part(name, 0.5, &[at]);
    }
    let parts: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let e = full(&copper, 0.12, &parts).expect_err("too much");
    let want = "240 parts (limit 30000000 as a product); raise grid_mm";
    assert!(e.code == "E1484" && e.message.contains(want), "{e}");
}

/// Half a turn as one arc: the resistance of its length, on a grid that gives a slanted track steps.
#[test]
fn an_arc_has_the_resistance_of_its_length() {
    // From pad edge to pad edge the way is `pi r` without the pads.
    let radius = 15.0;
    let arc =
        "(arc (start 5 30) (mid 20 15) (end 35 30) (width 0.5) (layer \"F.Cu\") (net \"N\"))\n";
    let copper = part("R1", 0.5, &[(5.0, 30.0)]) + &part("C1", 0.5, &[(35.0, 30.0)]) + arc;
    let t = tree(&copper, 0.1, &["r1", "c1"]);
    let want = ohms(std::f64::consts::PI * radius - 0.5, 0.5);
    close(t.branches[0].ohms, want, 0.02);
}

/// LoHuWiKa#408: pads that touch or overlap are one point.
#[test]
fn t408_two_touching_pads_are_ideal() {
    let two = |apart: f64| part("I1", 0.5, &[(5.0, 5.0)]) + &part("R1", 0.5, &[(5.0 + apart, 5.0)]);
    for grid in [0.05, 0.1] {
        for apart in [0.45, 0.5] {
            let text = reason(&two(apart), grid, &["i1", "r1"]);
            assert_eq!(text, "its pads touch each other", "{grid} {apart}");
        }
    }
    let want = "no copper from pad R1.1 to pad I1.1";
    assert_eq!(reason(&two(0.55), 0.05, &["i1", "r1"]), want);
    // Too coarse a grid joins them: that is no copper.
    let text = reason(&two(0.55), 0.1, &["i1", "r1"]);
    assert!(text.contains("closes a gap of 0.050 mm"), "{text}");
}

/// A third part keeps its trace, in every order of the parts.
#[test]
fn t408_touching_pads_and_a_trace() {
    let copper = part("A", 0.5, &[(5.0, 5.0)])
        + &part("B", 0.5, &[(5.5, 5.0)])
        + &part("C", 0.5, &[(6.0, 5.0)])
        + &part("D", 0.5, &[(30.0, 5.0)])
        + &track((6.0, 5.0), (30.0, 5.0), 0.5);
    for grid in [0.05, 0.1] {
        for k in 0..4 {
            let mut parts = ["a", "b", "c", "d"];
            parts.rotate_left(k);
            let t = tree(&copper, grid, &parts);
            assert_eq!((t.nodes, t.branches.len()), (4, 1), "{parts:?}");
            close(t.branches[0].ohms, ohms(23.5, 0.5), 0.01);
            // The width of the current is that of whole cells.
            let part = if grid < 0.1 { 0.02 } else { 0.05 };
            close(t.branches[0].henries, henries(23.5, 0.5), part);
            let far = parts.iter().position(|p| *p == "d").expect("d");
            for j in 0..4 {
                let (r, l) = t.between(j, far);
                assert_eq!((r > 0.0, l > 0.0), (j != far, j != far), "{parts:?} {j}");
                assert!(t.terminals[j].node <= j);
            }
            let text = full(&copper, grid, &parts).expect("solved").table();
            assert_eq!(text.matches(" touches ").count(), 2, "{text}");
        }
    }
}

/// Lands of vias between two pads are ideal copper too.
#[test]
fn t408_pads_that_meet_at_a_land() {
    let via = "(via (at 5.5 5) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net \"N\"))\n";
    let copper = part("A", 0.5, &[(5.0, 5.0)]) + &part("B", 0.5, &[(6.0, 5.0)]) + via;
    let text = reason(&copper, 0.05, &["a", "b"]);
    assert_eq!(text, "its pads touch each other");
}

/// Two pads close together on a long trace: their short piece keeps its resistance.
#[test]
fn t408_a_short_piece_of_a_long_trace() {
    let copper = part("A", 0.5, &[(5.0, 5.0)])
        + &part("B", 0.5, &[(5.55, 5.0)])
        + &part("C", 0.5, &[(66.0, 5.0)])
        + &track((5.0, 5.0), (66.0, 5.0), 0.5);
    for parts in [["a", "b", "c"], ["b", "c", "a"], ["c", "a", "b"]] {
        let t = tree(&copper, 0.05, &parts);
        let at = |name: &str| parts.iter().position(|p| *p == name).expect("part");
        assert_eq!((t.nodes, t.branches.len()), (3, 2), "{parts:?}");
        let (r, l) = t.between(at("a"), at("b"));
        close(r, ohms(0.05, 0.5), 0.01);
        assert!(l > 0.0, "{parts:?}");
        close(t.between(at("b"), at("c")).0, ohms(59.95, 0.5), 0.01);
    }
}
