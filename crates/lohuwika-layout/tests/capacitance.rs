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
