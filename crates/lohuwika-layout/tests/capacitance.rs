// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Capacitance of the traces (LoHuWiKa#361). References: the closed formulas of Hammerstad and
//! Jensen (1980) and Cohn (1954), written here, and `fixtures/coupled_traces.csv` from
//! `make_coupled_traces.py`, a field solution by another method. In netlists: `lohuwika-cli`,
//! `tests/board_capacitance.rs`.

mod common;

use std::f64::consts::{E, PI};
use std::sync::atomic::{AtomicUsize, Ordering};

use common::Dir;
use lohuwika_layout::coil::CoilBoard;
use lohuwika_layout::parasitics::{find, Choice, Parasitics, Pin, Wanted};
use lohuwika_layout::LayoutError;
use lohuwika_math as m;

type Place = (f64, f64);

/// Length of the straight test traces, mm.
const LONG: f64 = 20.0;

fn track(net: &str, layer: &str, a: Place, b: Place, width: f64) -> String {
    format!(
        "(segment (start {} {}) (end {} {}) (width {width}) (layer \"{layer}\") (net \"{net}\"))\n",
        a.0, a.1, b.0, b.1
    )
}

/// A trace of [`LONG`] mm at `y` with a part at each end.
fn trace(net: &str, layer: &str, y: f64, width: f64, parts: [&str; 2]) -> String {
    let (a, b) = ((10.0, y), (10.0 + LONG, y));
    let pad = |name: &str, at: Place| {
        format!(
            "(footprint \"t:p\" (layer \"F.Cu\") (at {} {}) \
             (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\")) \
             (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"{layer}\") (net \"{net}\")))\n",
            at.0, at.1
        )
    };
    pad(parts[0], a) + &pad(parts[1], b) + &track(net, layer, a, b, width)
}

/// A filled zone of the net `GND`.
fn plane(layer: &str, x: (f64, f64)) -> String {
    let (a, b) = x;
    let points = format!("(pts (xy {a} 0) (xy {b} 0) (xy {b} 40) (xy {a} 40))");
    format!(
        "(zone (net \"GND\") (layer \"{layer}\") (polygon {points}) \
         (filled_polygon (layer \"{layer}\") {points}))\n"
    )
}

const ALL: (f64, f64) = (0.0, 40.0);

/// A dielectric layer of the stack-up.
fn dielectric(k: usize, height: f64, epsilon: f64) -> String {
    format!(
        "(layer \"dielectric {k}\" (type \"core\") (thickness {height}) (material \"FR4\") \
         (epsilon_r {epsilon}))"
    )
}

fn copper(layer: &str, thickness: f64) -> String {
    format!("(layer \"{layer}\" (type \"copper\") (thickness {thickness}))")
}

/// Two layers with 35 um copper.
fn two(height: f64, epsilon: f64) -> String {
    copper("F.Cu", 0.035) + &dielectric(1, height, epsilon) + &copper("B.Cu", 0.035)
}

fn read(stackup: &str, items: &str, config: &str) -> (Dir, CoilBoard) {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let k = COUNT.fetch_add(1, Ordering::Relaxed);
    let dir = Dir::new(&format!("capacitance-{k}"));
    let inner = if stackup.contains("In1.Cu") {
        "(4 \"In1.Cu\" signal)"
    } else {
        ""
    };
    let setup = if stackup.is_empty() {
        String::new()
    } else {
        format!("(setup (stackup {stackup}))\n")
    };
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) {inner} (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
         {setup}{items}\
         (gr_rect (start 0 0) (end 40 40) (stroke (width 0.05) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")))\n"
    );
    let path = dir.write("b.kicad_pcb", &text);
    let config = format!("[dc]\ngrid_mm = 0.1\n[parasitics]\n{config}\n");
    let config = dir.write("c.toml", &config);
    let board = CoilBoard::read(&path, Some(&config)).expect("board");
    (dir, board)
}

/// The nets `a` (parts J1, J2), `b` (J3, J4) and ground.
fn solve(stackup: &str, items: &str, config: &str) -> Result<Parasitics, LayoutError> {
    let (_dir, board) = read(stackup, items, config);
    let wanted = |net: &str, parts: &[&str]| Wanted {
        net: net.to_owned(),
        pins: parts
            .iter()
            .map(|p| Pin {
                element: (*p).to_owned(),
                number: 1,
                sense: false,
            })
            .collect(),
    };
    let mut nets = vec![wanted("a", &["xj1", "xj2"]), wanted("0", &[])];
    if items.contains("\"J3\"") {
        nets.push(wanted("b", &["xj3", "xj4"]));
    }
    find(&board, Choice::Full, &nets, &[])
}

fn good(stackup: &str, items: &str, word: &str) -> Parasitics {
    let config = format!("capacitance = \"{word}\"");
    solve(stackup, items, &config).expect("parasitics")
}

/// Sum between two nets in pF.
fn between(p: &Parasitics, a: &str, b: &str) -> f64 {
    let is = |x: &str, y: &str| (x, y) == (a, b) || (x, y) == (b, a);
    let all = p.capacitance.all.iter().filter(|c| is(&c.a.0, &c.b.0));
    all.map(|c| c.farads * 1e12).sum()
}

fn agrees(got: f64, want: f64, part: f64) -> bool {
    (got / want - 1.0).abs() <= part
}

#[track_caller]
fn close(got: f64, want: f64, part: f64) {
    assert!(agrees(got, want, part), "{got} for {want}");
}

fn coth(x: f64) -> f64 {
    1.0 / m::tanh(x)
}

/// Hammerstad and Jensen: capacitance of a microstrip in pF per [`LONG`].
fn microstrip(w: f64, h: f64, t: f64, er: f64) -> f64 {
    let (u, t) = (w / h, t / h);
    let air = t / PI * m::ln(1.0 + 4.0 * E / (t * m::powi(coth((6.517 * u).sqrt()), 2)));
    let filled = air * (1.0 + 1.0 / m::cosh((er - 1.0f64).sqrt())) / 2.0;
    let ohms = |u: f64| {
        let f = 6.0 + (2.0 * PI - 6.0) * m::exp(-m::powf(30.666 / u, 0.7528));
        376.730_313 / (2.0 * PI) * m::ln(f / u + (1.0 + 4.0 / (u * u)).sqrt())
    };
    let (ua, ur) = (u + air, u + filled);
    let a = 1.0
        + m::ln((m::powi(ur, 4) + m::powi(ur / 52.0, 2)) / (m::powi(ur, 4) + 0.432)) / 49.0
        + m::ln(1.0 + m::powi(ur / 18.1, 3)) / 18.7;
    let b = 0.564 * m::powf((er - 0.9) / (er + 3.0), 0.053);
    let slab = (er + 1.0) / 2.0 + (er - 1.0) / 2.0 * m::powf(1.0 + 10.0 / ur, -a * b);
    // C = sqrt(eps) / (c Z) with Z = ohms(ur) / sqrt(slab) and eps = slab (ohms(ua) / ohms(ur))^2.
    let per_metre = slab * ohms(ua) / (299_792_458.0 * m::powi(ohms(ur), 2));
    per_metre * 1e12 * LONG * 1e-3
}

/// Cohn: capacitance of a thin strip in the middle of two planes `b` apart, pF per [`LONG`].
fn stripline(w: f64, b: f64, er: f64) -> f64 {
    let k = |k: f64| {
        let (mut a, mut g) = (1.0, (1.0 - k * k).sqrt());
        for _ in 0..40 {
            (a, g) = ((a + g) / 2.0, (a * g).sqrt());
        }
        PI / 2.0 / a
    };
    let x = m::tanh(PI * w / (2.0 * b));
    let per_metre = 4.0 * er * 8.854_187_8 * k(x) / k((1.0 - x * x).sqrt());
    per_metre * LONG * 1e-3
}

/// C5, C6: microstrip of three widths; the check itself refuses a value 10 % off.
#[test]
fn c5_c6_a_microstrip_fits_hammerstad_and_jensen() {
    for (w, h) in [(0.2, 0.2), (0.5, 0.2), (3.0, 1.5)] {
        let items = trace("A", "F.Cu", 20.0, w, ["J1", "J2"]) + &plane("B.Cu", ALL);
        let p = good(&two(h, 4.5), &items, "plane");
        let (got, want) = (between(&p, "a", "0"), microstrip(w, h, 0.035, 4.5));
        close(got, want, 0.05);
        assert!(!agrees(got * 1.1, want, 0.05), "{w}: 10 % not seen");
    }
}

/// C5: stripline of three widths.
#[test]
fn c5_a_stripline_fits_cohn() {
    let stackup = copper("F.Cu", 0.035)
        + &dielectric(1, 0.25, 4.2)
        + &copper("In1.Cu", 0.001)
        + &dielectric(2, 0.25, 4.2)
        + &copper("B.Cu", 0.035);
    for w in [0.15, 0.3, 1.0] {
        let items =
            trace("A", "In1.Cu", 20.0, w, ["J1", "J2"]) + &plane("F.Cu", ALL) + &plane("B.Cu", ALL);
        let p = good(&stackup, &items, "plane");
        close(between(&p, "a", "0"), stripline(w, 0.501, 4.2), 0.05);
    }
}

/// C3: twice the permittivity, also as two sublayers of half the height.
#[test]
fn c3_the_permittivity_counts() {
    let items = trace("A", "F.Cu", 20.0, 0.5, ["J1", "J2"]) + &plane("B.Cu", ALL);
    let c = |stackup: &str| between(&good(stackup, &items, "plane"), "a", "0");
    let (one, double) = (c(&two(0.2, 4.0)), c(&two(0.2, 8.0)));
    let want = microstrip(0.5, 0.2, 0.035, 8.0) / microstrip(0.5, 0.2, 0.035, 4.0);
    assert!(want > 1.7, "{want}");
    close(double / one, want, 0.05);
    let parts = copper("F.Cu", 0.035)
        + "(layer \"dielectric 1\" (type \"prepreg\") (thickness 0.1) (epsilon_r 4) \
           addsublayer (thickness 0.1) (epsilon_r 4))"
        + &copper("B.Cu", 0.035);
    close(c(&parts), one, 1e-3);
}

/// C4: the missing value has a name.
#[test]
fn c4_no_capacitance_without_a_stack_up() {
    let items = trace("A", "F.Cu", 20.0, 0.5, ["J1", "J2"]) + &plane("B.Cu", ALL);
    let head = "capacitance needs the stack-up of the board: ";
    let bare = |inner: &str| copper("F.Cu", 0.035) + inner + &copper("B.Cu", 0.035);
    for (stackup, what) in [
        (String::new(), "(stackup ...) is missing"),
        (
            bare("(layer \"dielectric 1\" (type \"core\") (thickness 1.5))"),
            "epsilon_r of 'dielectric 1' is missing",
        ),
        (
            bare("(layer \"dielectric 1\" (type \"core\") (epsilon_r 4.5))"),
            "thickness of 'dielectric 1' is missing",
        ),
        (copper("F.Cu", 0.035), "layer 'B.Cu' is missing"),
    ] {
        let e = solve(&stackup, &items, "capacitance = \"plane\"").expect_err("no value");
        assert_eq!((e.code, e.message), ("E1551", format!("{head}{what}")));
        // Without the option nobody asks for it.
        let p = solve(&stackup, &items, "").expect("off");
        assert!(p.capacitance.all.is_empty() && !p.table().contains("capacitance"));
    }
}

/// C7: two parallel traces with three gaps against the stored field solution.
#[test]
fn c7_two_parallel_traces_fit_the_field_solution() {
    let mut rows = 0;
    for line in include_str!("fixtures/coupled_traces.csv").lines().skip(2) {
        let v: Vec<f64> = line
            .split(',')
            .map(|c| c.parse().expect("number"))
            .collect();
        let [w, gap, h, _, er, other, ground] = v[..] else {
            panic!("{line}")
        };
        let items = trace("A", "F.Cu", 20.0, w, ["J1", "J2"])
            + &trace("B", "F.Cu", 20.0 + w + gap, w, ["J3", "J4"])
            + &plane("B.Cu", ALL);
        let p = good(&two(h, er), &items, "full");
        close(between(&p, "a", "b"), other * LONG * 1e-3, 0.1);
        close(between(&p, "a", "0"), ground * LONG * 1e-3, 0.1);
        close(between(&p, "b", "0"), ground * LONG * 1e-3, 0.1);
        // `plane` has no pairs of traces.
        assert_eq!(between(&good(&two(h, er), &items, "plane"), "a", "b"), 0.0);
        rows += 1;
    }
    assert_eq!(rows, 3);
}

/// C8: a trace at a right angle, on the same and on the other layer, is no neighbour.
#[test]
fn c8_a_crossing_trace_does_not_couple() {
    let parts = trace("A", "F.Cu", 20.0, 0.3, ["J1", "J2"]);
    let ends = "(footprint \"t:p\" (layer \"F.Cu\") (at 20 21) \
         (property \"Reference\" \"J3\" (at 0 0) (layer \"F.SilkS\")) \
         (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"B\")))\n\
         (footprint \"t:p\" (layer \"F.Cu\") (at 20 35) \
         (property \"Reference\" \"J4\" (at 0 0) (layer \"F.SilkS\")) \
         (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"B\")))\n";
    let items = parts + ends + &track("B", "F.Cu", (20.0, 21.0), (20.0, 35.0), 0.3);
    let p = good(&two(0.2, 4.5), &items, "full");
    assert_eq!(between(&p, "a", "b"), 0.0);
    // The same trace turned by 90 degrees couples.
    let items =
        trace("A", "F.Cu", 20.0, 0.3, ["J1", "J2"]) + &trace("B", "F.Cu", 21.0, 0.3, ["J3", "J4"]);
    assert!(between(&good(&two(0.2, 4.5), &items, "full"), "a", "b") > 0.1);
}

/// Two traces on neighbouring layers: about the capacitor of their overlap, and the same value
/// for both directions.
#[test]
fn traces_on_two_layers_couple() {
    let items =
        trace("A", "F.Cu", 20.0, 3.0, ["J1", "J2"]) + &trace("B", "B.Cu", 20.0, 3.0, ["J3", "J4"]);
    let c = between(&good(&two(0.1, 4.0), &items, "full"), "a", "b");
    let plates = 8.854 * 4.0 * 3.0 / 0.1 * LONG * 1e-3;
    assert!(c > plates && c < plates * 1.1, "{c} for {plates}");
}

/// C9, C10: the plane has a slot of 5 mm under the trace.
#[test]
fn c9_c10_the_part_without_a_plane_is_named() {
    let line = trace("A", "F.Cu", 20.0, 0.5, ["J1", "J2"]);
    let whole = good(
        &two(0.2, 4.5),
        &(line.clone() + &plane("B.Cu", ALL)),
        "plane",
    );
    assert!(!whole.table().contains("no plane"), "{}", whole.table());
    let slot = line.clone() + &plane("B.Cu", (0.0, 15.0)) + &plane("B.Cu", (20.0, 40.0));
    let slot = good(&two(0.2, 4.5), &slot, "plane");
    let text = "a: no plane over or under 5.00 of 20.00 mm: F.Cu (15.00, 20.00) to (20.00, 20.00)";
    assert!(slot.table().contains(text), "{}", slot.table());
    close(
        between(&slot, "a", "0") / between(&whole, "a", "0"),
        0.75,
        0.01,
    );
    let none = good(&two(0.2, 4.5), &line, "plane");
    assert!(none.capacitance.all.is_empty());
    assert!(none
        .table()
        .contains("no plane over or under 20.00 of 20.00 mm"));
}

/// Pairs below 1 fF are left out and counted: `B` runs next to the last 0.1 mm of `A` only.
#[test]
fn weak_pairs_are_counted() {
    let far = |x: f64| {
        trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"])
            + &trace("B", "F.Cu", 35.0, 0.2, ["J3", "J4"])
            + &track("B", "F.Cu", (x, 35.0), (x, 21.0), 0.2)
            + &track("B", "F.Cu", (x, 21.0), (x + 5.0, 21.0), 0.2)
            + &plane("B.Cu", ALL)
    };
    let weak = good(&two(0.2, 4.5), &far(29.9), "full");
    assert_eq!(between(&weak, "a", "b"), 0.0);
    let text = "1 pairs below 1 fF left out";
    assert!(weak.table().contains(text), "{}", weak.table());
    let strong = good(&two(0.2, 4.5), &far(20.0), "full");
    assert!(between(&strong, "a", "b") > 1e-3);
    assert!(!strong.table().contains("left out"));
}

/// A plane that the netlist does not have is named, and its capacitance is no part of the result.
#[test]
fn a_plane_without_a_node_is_named() {
    let zone = plane("B.Cu", ALL).replace("GND", "SHIELD");
    let items = trace("A", "F.Cu", 20.0, 0.5, ["J1", "J2"]) + &zone;
    let p = good(&two(0.2, 4.5), &items, "plane");
    assert!(p.capacitance.all.is_empty());
    let text =
        "parasitics: plane 'SHIELD' is no node of the netlist; the capacitance to it is left out";
    assert!(p.warnings().iter().any(|w| w == text), "{:?}", p.warnings());
}

/// Copper of a stack-up of three layers with the signal layers `F.Cu` and `In1.Cu`.
fn three(height: f64) -> String {
    copper("F.Cu", 0.035)
        + &dielectric(1, height, 4.5)
        + &copper("In1.Cu", 0.035)
        + &dielectric(2, height, 4.5)
        + &copper("B.Cu", 0.035)
}

/// The distance to a neighbour counts from face to face: wide traces see each other too.
#[test]
fn wide_neighbours_couple() {
    let c = |w: f64| {
        let items = trace("A", "F.Cu", 15.0, w, ["J1", "J2"])
            + &trace("B", "F.Cu", 15.1 + w, w, ["J3", "J4"])
            + &plane("B.Cu", ALL);
        between(&good(&two(0.2, 4.5), &items, "full"), "a", "b")
    };
    let (wide, narrow) = (c(3.0), c(1.8));
    assert!(wide > narrow && wide < narrow * 1.1, "{wide} {narrow}");
}

/// Narrow traces under a wide one have the same value, for both drawing directions.
#[test]
fn traces_under_a_wide_one_count_in_full() {
    let pads = |turned: bool| {
        let (a, b) = ((10.0, 20.0), (30.0, 20.0));
        let (a, b) = if turned { (b, a) } else { (a, b) };
        let wide = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"]);
        let one = |y: f64, k: usize| {
            let net = ["B", "C"][k];
            trace(net, "In1.Cu", y, 0.2, [["J3", "J4"], ["J5", "J6"]][k])
        };
        let items = wide + &track("A", "F.Cu", a, b, 3.0) + &one(19.0, 0) + &one(21.0, 1);
        let config = "capacitance = \"full\"";
        let (_dir, board) = read(&three(0.2), &(items + &plane("B.Cu", ALL)), config);
        let nets = [
            ("a", ["j1", "j2"]),
            ("b", ["j3", "j4"]),
            ("c", ["j5", "j6"]),
        ];
        let wanted = nets.map(|(net, parts)| Wanted {
            net: net.to_owned(),
            pins: parts
                .map(|p| Pin {
                    element: p.to_owned(),
                    number: 1,
                    sense: false,
                })
                .to_vec(),
        });
        let p = find(&board, Choice::Full, &wanted, &[]).expect("parasitics");
        (between(&p, "a", "b"), between(&p, "a", "c"))
    };
    let (left, right) = pads(false);
    close(left, right, 1e-6);
    // A plate of the narrow width is the least.
    assert!(left > 8.854 * 4.5 * 0.2 / 0.2 * LONG * 1e-3, "{left}");
    assert_eq!(pads(true), (left, right));
}

/// The same copper drawn twice counts once.
#[test]
fn overlapping_tracks_count_once() {
    let line = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"]) + &plane("B.Cu", ALL);
    let c = |more: &str| {
        let p = good(&two(0.2, 4.5), &(line.clone() + more), "full");
        between(&p, "a", "0")
    };
    let one = c("");
    let again = |a: f64, b: f64| track("A", "F.Cu", (a, 20.0), (b, 20.0), 0.2);
    close(c(&again(10.0, 30.0)), one, 1e-9);
    close(c(&again(15.0, 25.0)), one, 1e-9);
    close(c(&again(28.0, 12.0)), one, 1e-9);
}

/// Copper without thickness is a missing value.
#[test]
fn copper_needs_a_thickness() {
    let stackup = copper("F.Cu", 0.035) + &dielectric(1, 0.2, 4.5) + &copper("B.Cu", 0.0);
    let items =
        trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"]) + &trace("B", "B.Cu", 20.0, 0.2, ["J3", "J4"]);
    // `B` has one part only: nobody computes its resistance.
    let items = items.replace("\"J4\"", "\"J9\"");
    let e = solve(&stackup, &items, "capacitance = \"full\"").expect_err("no value");
    let text = "capacitance needs the stack-up of the board: thickness of 'B.Cu' is missing";
    assert_eq!((e.code, &*e.message), ("E1551", text));
}

/// The gap to a wide neighbour counts, not a rounded distance of the middles. `B` has one part
/// only: nobody computes its resistance.
#[test]
fn a_small_gap_to_a_wide_trace_is_exact() {
    let c = |gap: f64| {
        let items = trace("A", "F.Cu", 10.0, 0.2, ["J1", "J2"])
            + &trace("B", "F.Cu", 20.0 + gap, 19.8, ["J3", "J9"])
            + &plane("B.Cu", ALL);
        between(&good(&two(1.5, 4.5), &items, "full"), "a", "b")
    };
    let all = [0.04, 0.06, 0.1, 0.14, 0.15, 0.16].map(c);
    for w in all.windows(2) {
        assert!(w[1] < w[0] && w[1] > w[0] * 0.8, "{all:?}");
    }
}

/// A slanted neighbour has about the value of a parallel one in the middle of its distances, and
/// needs few cross-sections.
#[test]
fn a_slanted_neighbour_fits_a_parallel_one() {
    let c = |a: f64, b: f64| {
        let ends = trace("B", "F.Cu", 35.0, 0.2, ["J3", "J4"]);
        let items = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"])
            + &ends
            + &track("B", "F.Cu", (10.0, 35.0), (10.0, a), 0.2)
            + &track("B", "F.Cu", (10.0, a), (30.0, b), 0.2)
            + &plane("B.Cu", ALL);
        between(&good(&two(0.2, 4.5), &items, "full"), "a", "b")
    };
    close(c(20.39, 20.41), c(20.4, 20.4), 0.05);
    close(c(20.41, 20.39), c(20.39, 20.41), 1e-3);
}

/// A trace that ends nowhere hangs on the node where it starts, not on the branch beside it.
#[test]
fn a_dead_end_belongs_to_its_pad() {
    let line = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"]) + &plane("B.Cu", ALL);
    let stub = track("A", "F.Cu", (10.0, 20.0), (10.0, 21.0), 0.2)
        + &track("A", "F.Cu", (10.0, 21.0), (29.0, 21.0), 0.2);
    let ends = |items: &str| {
        let p = good(&two(0.2, 4.5), items, "plane");
        let at = |k: usize| {
            let all = p.capacitance.all.iter();
            let on = all.filter(|c| c.a == ("a".to_owned(), k) || c.b == ("a".to_owned(), k));
            on.map(|c| c.farads * 1e12).sum::<f64>()
        };
        (at(0), at(1))
    };
    let (alone, with) = (ends(&line), ends(&(line.clone() + &stub)));
    close(with.1, alone.1, 1e-6);
    close(with.0 - alone.0, (alone.0 + alone.1) * 20.0 / 20.0, 0.03);
}

/// Two zones of one net that meet under the trace are one plane.
#[test]
fn a_plane_may_have_two_zones() {
    let line = trace("A", "F.Cu", 20.0, 0.5, ["J1", "J2"]);
    let half = |a: f64, b: f64| {
        let points = format!("(pts (xy 0 {a}) (xy 40 {a}) (xy 40 {b}) (xy 0 {b}))");
        format!(
            "(zone (net \"GND\") (layer \"B.Cu\") (polygon {points}) \
             (filled_polygon (layer \"B.Cu\") {points}))\n"
        )
    };
    let p = good(
        &two(0.2, 4.5),
        &(line.clone() + &half(0.0, 20.0) + &half(20.0, 40.0)),
        "plane",
    );
    assert!(!p.table().contains("no plane"), "{}", p.table());
    let whole = good(&two(0.2, 4.5), &(line + &plane("B.Cu", ALL)), "plane");
    assert_eq!(between(&p, "a", "0"), between(&whole, "a", "0"));
}

/// A core over and a prepreg under inner copper are the mirror image of a prepreg over and a core
/// under it: the prepreg flows around the copper, the core does not.
#[test]
fn the_prepreg_flows_around_inner_copper() {
    let layer = |k: usize, kind: &str, epsilon: f64| {
        dielectric(k, 0.2, epsilon).replace("\"core\"", &format!("\"{kind}\""))
    };
    let items =
        trace("A", "In1.Cu", 20.0, 0.2, ["J1", "J2"]) + &plane("F.Cu", ALL) + &plane("B.Cu", ALL);
    let c = |over: String, under: String| {
        let outer = copper("F.Cu", 0.035) + &over + &copper("In1.Cu", 0.07) + &under;
        between(
            &good(&(outer + &copper("B.Cu", 0.035)), &items, "plane"),
            "a",
            "0",
        )
    };
    let soft_under = c(layer(1, "core", 3.0), layer(2, "prepreg", 6.0));
    let soft_over = c(layer(1, "prepreg", 6.0), layer(2, "core", 3.0));
    close(soft_under, soft_over, 1e-6);
    // Permittivity 3 beside the copper instead of 6.
    let other = c(layer(1, "prepreg", 3.0), layer(2, "core", 6.0));
    assert!(other < 0.97 * soft_under, "{other} and {soft_under}");
}

/// A half circle has the capacitance per length of a straight track, and without a plane it is one place.
#[test]
fn an_arc_counts_by_its_length() {
    let pads = trace("A", "F.Cu", 20.0, 0.3, ["J1", "J2"]);
    let pads = pads
        .lines()
        .filter(|l| !l.starts_with("(segment"))
        .collect::<String>();
    let arc =
        "(arc (start 10 20) (mid 20 10) (end 30 20) (width 0.3) (layer \"F.Cu\") (net \"A\"))";
    let items = pads + arc;
    let p = good(
        &two(0.2, 4.5),
        &(items.clone() + &plane("B.Cu", ALL)),
        "plane",
    );
    let straight = trace("A", "F.Cu", 20.0, 0.3, ["J1", "J2"]) + &plane("B.Cu", ALL);
    let q = good(&two(0.2, 4.5), &straight, "plane");
    let want = between(&q, "a", "0") * PI / 2.0;
    close(between(&p, "a", "0"), want, 0.005);
    let bare = good(&two(0.2, 4.5), &items, "plane").table();
    let text = "no plane over or under 31.4";
    assert!(
        bare.contains(text) && bare.contains("F.Cu (10.00, 20.00) to (30.00, 20.00)"),
        "{bare}"
    );
}

/// Five holes in the plane: four places and how many more.
#[test]
fn many_places_without_a_plane_are_cut_short() {
    let mut items = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"]);
    for k in 0..6 {
        let x = 10.0 + 4.0 * f64::from(k);
        items += &plane("B.Cu", (x - 1.0, x + 1.0));
    }
    let table = good(&two(0.2, 4.5), &items, "plane").table();
    assert!(table.contains("; 1 more"), "{table}");
    assert_eq!(table.matches("F.Cu (").count(), 4, "{table}");
}

#[test]
fn a_plane_without_a_net_is_named() {
    let items = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"])
        + &plane("B.Cu", ALL).replace("(net \"GND\") ", "");
    let p = good(&two(0.2, 4.5), &items, "plane");
    assert!(p.capacitance.all.is_empty());
    let text = "parasitics: a plane without a net is no node of the netlist; the capacitance to it is left out";
    assert!(p.warnings().iter().any(|w| w == text), "{:?}", p.warnings());
}

/// `parasitics=selected`: a neighbour that is not selected is one node.
#[test]
fn a_neighbour_that_is_not_selected_is_one_node() {
    let items = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"])
        + &trace("B", "F.Cu", 20.4, 0.2, ["J3", "J4"])
        + &plane("B.Cu", ALL);
    let both = between(&good(&two(0.2, 4.5), &items, "full"), "a", "b");
    let config = "nets = [\"A\"]\ncapacitance = \"full\"";
    let (_dir, board) = read(&two(0.2, 4.5), &items, config);
    let pin = |p: &str| Pin {
        element: p.to_owned(),
        number: 1,
        sense: false,
    };
    let net = |net: &str, pins: &[&str]| Wanted {
        net: net.to_owned(),
        pins: pins.iter().map(|p| pin(p)).collect(),
    };
    let nets = [
        net("a", &["xj1", "xj2"]),
        net("0", &[]),
        net("b", &["xj3", "xj4"]),
    ];
    let p = find(&board, Choice::Selected, &nets, &[]).expect("parasitics");
    close(between(&p, "a", "b"), both, 1e-3);
    let of_b = |n: &(String, usize)| n.0 == "b";
    let all = p.capacitance.all.iter();
    assert!(all.filter(|c| of_b(&c.b)).all(|c| c.b.1 == 0));
    assert_eq!(between(&p, "b", "0"), 0.0, "only the selected net");
}

/// LoHuWiKa#411: a track that the netlist does not have is copper at 0 V, not air.
#[test]
fn a_track_without_a_node_shields() {
    let pair = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"])
        + &trace("B", "F.Cu", 20.8, 0.2, ["J3", "J4"])
        + &plane("B.Cu", ALL);
    let solved = |net: &str| {
        let between = track(net, "F.Cu", (10.0, 20.4), (30.0, 20.4), 0.2);
        good(&two(0.2, 4.5), &(pair.clone() + &between), "full")
    };
    let free = good(&two(0.2, 4.5), &pair, "full");
    let (unknown, ground) = (solved("X"), solved("GND"));
    assert!(between(&free, "a", "b") > 0.03);
    assert_eq!(between(&unknown, "a", "b"), 0.0);
    assert_eq!(between(&ground, "a", "b"), 0.0);
    let (to_plane, with_track) = (between(&unknown, "a", "0"), between(&ground, "a", "0"));
    // The grounded track has its own share, the unknown one takes it away.
    assert!(to_plane < 0.99 * between(&free, "a", "0"), "{to_plane}");
    assert!(to_plane < with_track, "{to_plane} and {with_track}");
    assert!(!unknown
        .capacitance
        .all
        .iter()
        .any(|c| c.a.0 == "x" || c.b.0 == "x"));
}

/// LoHuWiKa#411: also between a trace and the plane under it.
#[test]
fn a_track_without_a_node_shields_on_the_next_layer() {
    let items = trace("A", "F.Cu", 20.0, 0.2, ["J1", "J2"]) + &plane("B.Cu", ALL);
    let under = track("X", "In1.Cu", (10.0, 20.0), (30.0, 20.0), 1.0);
    let free = between(&good(&three(0.2), &items, "full"), "a", "0");
    let p = good(&three(0.2), &(items + &under), "full");
    assert!(
        between(&p, "a", "0") < 0.3 * free,
        "{} of {free}",
        between(&p, "a", "0")
    );
}
