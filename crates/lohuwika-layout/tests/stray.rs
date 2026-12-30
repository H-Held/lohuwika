// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#110: stray field of inductors into tracks (eval C1 to C21). The boards are written here
//! as text; they were not opened in KiCad. The parts are those of `library/parts`.
//!
//! The ratios of the notes hold for C2 and C3. Without the radius of the return wire the dipole model
//! does not reach them for the toroid of the library (C1, C21): those tests check the value of the
//! model against a formula of their own. With the parts and the geometry of the source the ratios
//! hold: `t290_*` (LoHuWiKa#290).

mod common;

use std::fs;

use common::{changed, error, json, number, Dir};
use lohuwika_layout::{run, Options, EXIT_INPUT, EXIT_OK, EXIT_USAGE};
use serde_json::Value;

const CONFIG: &str = "lohuwika-layout.toml";
const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/parts");
const PI: f64 = std::f64::consts::PI;
/// Body of the wound parts: 10 x 10 mm from the pads, 5 mm high. The toroid has a mean diameter of
/// 11.3 mm from its ring area; the body of such a ring is about 14 x 14 x 6 mm.
const TOROID: &str = "body_mm = [14, 14]\nheight_mm = 6\n";

/// L1 at (30, 30) with pads over a box of 10 x 10 mm, and `more`.
fn board(more: &str) -> String {
    format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n{}{more})\n",
        part("L1", "F.Cu", (30.0, 30.0))
    )
}

fn part(name: &str, layer: &str, (x, y): (f64, f64)) -> String {
    let pad = |number: u8, at: f64, net: &str| {
        format!(
            "(pad \"{number}\" smd rect (at {at} 0) (size 2 10) (layers \"{layer}\") (net \"{net}\"))\n"
        )
    };
    format!(
        "(footprint \"own:L\" (layer \"{layer}\") (at {x} {y})\n\
         (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\"))\n{}{})\n",
        pad(1, -4.0, "SW"),
        pad(2, 4.0, "OUT")
    )
}

fn track(net: &str, layer: &str, from: (f64, f64), to: (f64, f64)) -> String {
    format!(
        "(segment (start {} {}) (end {} {}) (width 0.2) (layer \"{layer}\") (net \"{net}\"))\n",
        from.0, from.1, to.0, to.1
    )
}

/// Victim `FB` on the front, 20 mm long, `far` mm from the centre of L1.
fn victim(far: f64) -> String {
    track("FB", "F.Cu", (30.0 + far, 20.0), (30.0 + far, 40.0))
}

fn zone(layer: &str, points: &[(f64, f64)]) -> String {
    let list: Vec<String> = points
        .iter()
        .map(|p| format!("(xy {} {})", p.0, p.1))
        .collect();
    let list = list.join(" ");
    format!(
        "(zone (net \"GND\") (layer \"{layer}\") (polygon (pts {list}))\n\
         (filled_polygon (layer \"{layer}\") (pts {list})))\n"
    )
}

/// Plane from (0, 0) to (80, 60).
fn plane() -> String {
    zone(
        "B.Cu",
        &[(0.0, 0.0), (80.0, 0.0), (80.0, 60.0), (0.0, 60.0)],
    )
}

/// The plane with an opening of `w` x `h` mm around (30, 30), as KiCad writes it: one line.
fn plane_with_opening(w: f64, h: f64) -> String {
    let (l, r, t, b) = (
        30.0 - w / 2.0,
        30.0 + w / 2.0,
        30.0 - h / 2.0,
        30.0 + h / 2.0,
    );
    zone(
        "B.Cu",
        &[
            (0.0, 0.0),
            (80.0, 0.0),
            (80.0, 60.0),
            (0.0, 60.0),
            (0.0, t),
            (l, t),
            (l, b),
            (r, b),
            (r, t),
            (0.0, t),
        ],
    )
}

fn library(name: &str) -> String {
    let file = format!("{LIBRARY}/generic_inductor_{name}.toml");
    fs::read_to_string(file).expect("library part")
}

fn outer_gap() -> String {
    let text = library("gapped_ferrite");
    changed(
        &text,
        "gap_position = \"center_leg\"",
        "gap_position = \"outer_leg\"",
    )
}

fn toroid(way: &str) -> String {
    let text = library("toroid");
    let new = format!("winding_return = \"{way}\"");
    changed(&text, "winding_return = \"outside\"", &new)
}

const SENSITIVE: &str = "[[sensitive]]\nnet = \"FB\"\n";
const RIPPLE: &str = "ripple_a = 1.0\nf_hz = 500e3\n";

/// Entry of L1 with the part file `l1.toml`.
fn entry(more: &str) -> String {
    format!("[[inductor]]\nref = \"L1\"\npart = \"l1.toml\"\n{RIPPLE}{more}")
}

fn options(dir: &Dir, board: &str, part: &str, config: &str) -> Options {
    dir.write("l1.toml", part);
    dir.write(CONFIG, config);
    let mut o = Options::new("stray", dir.write("b.kicad_pcb", board));
    o.json = true;
    o
}

/// Answer for one inductor and the victim net FB.
fn answer(name: &str, board: &str, part: &str, more: &str) -> Value {
    let dir = Dir::new(&format!("stray-{name}"));
    json(&options(
        &dir,
        board,
        part,
        &(SENSITIVE.to_owned() + &entry(more)),
    ))
}

fn worst(v: &Value) -> f64 {
    number(&v["results"]["max_induced_uv"])
}

fn findings<'a>(v: &'a Value, kind: &str) -> Vec<&'a str> {
    let list = v["findings"].as_array().expect("findings");
    let list = list.iter().filter(|f| f["kind"] == kind);
    list.map(|f| f["message"].as_str().expect("text")).collect()
}

/// Peak voltage in µV by hand: dipole `m` (m²) with a vertical axis `up` mm above the board, straight
/// track of 20 mm, its middle nearest, `far` mm away. Integral of mu0 / 4pi * m * far / r³.
fn by_hand(m: f64, far: f64, up: f64) -> f64 {
    let (far, up, half) = (far * 1e-3, up * 1e-3, 0.01);
    let square = far * far + up * up;
    let flux = 1e-7 * m * far * 2.0 * half / (square * (square + half * half).sqrt());
    // Sine of 1 A peak-to-peak at 500 kHz.
    PI * 500e3 * flux * 1e6
}

fn close(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a} {b}");
}

/// C13. The model is a dipole too, so it must agree much better than the 20 % of the check.
#[test]
fn c13_voltage_of_a_drum_equals_the_hand_value() {
    let v = answer(
        "c13",
        &board(&victim(10.0)),
        &library("drum_unshielded"),
        "",
    );
    close(worst(&v), by_hand(4e-4, 10.0, 2.5), 1e-6);
    let t = &v["results"]["victims"][0];
    assert_eq!(
        (&t["name"], &t["inductor"], &t["plane"]),
        (
            &"FB F.Cu (40.0000, 30.0000)".into(),
            &"L1".into(),
            &"none".into()
        )
    );
    assert_eq!((number(&t["x_mm"]), number(&t["y_mm"])), (40.0, 30.0));
    close(
        number(&v["results"]["inductors"][0]["di_dt_a_us"]),
        PI / 2.0,
        1e-4,
    );
    assert_eq!(v["findings"], Value::Array(Vec::new()));
}

/// C1. The notes say 80 (40 to 160 allowed). With the parts of the library, which are not those of the
/// notes, the model gives about 28 (return on top) and 5 (outside). With the parts of the notes:
/// [`t290_drum_against_toroid_is_near_80`].
#[test]
fn c1_drum_against_toroid_is_the_value_of_two_dipoles() {
    let drum = answer("c1", &board(&victim(10.0)), &library("drum_unshielded"), "");
    let ring = |way| worst(&answer("c1", &board(&victim(12.0)), &toroid(way), TOROID));
    let one = by_hand(1e-4, 12.0, 3.0);
    let pair = one - by_hand(1e-4, 12.0, 6.0);
    let (top, outside) = (worst(&drum) / ring("top"), worst(&drum) / ring("outside"));
    close(top, by_hand(4e-4, 10.0, 2.5) / pair, 1e-5);
    close(outside, by_hand(4e-4, 10.0, 2.5) / one, 1e-5);
    assert!(top > 25.0 && outside > 4.0, "{top} {outside}");
}

/// C21. The notes say above 10. Without the radius of the return wire the model gives about 5. With it:
/// [`t290_return_outside_against_top_is_above_10`].
#[test]
fn c21_return_on_top_is_the_value_of_two_dipoles() {
    let of = |way| worst(&answer("c21", &board(&victim(12.0)), &toroid(way), TOROID));
    let one = by_hand(1e-4, 12.0, 3.0);
    let ratio = of("outside") / of("top");
    close(ratio, one / (one - by_hand(1e-4, 12.0, 6.0)), 1e-5);
    assert!(ratio > 5.0, "{ratio}");
}

/// Board of the source of the ratios (decision 290): the middle of L1 at (30, 30), its body
/// `half` mm wide to the track, 1 mm of distance, track 10 mm long, plane 0.2 mm below it.
fn near_board(half: f64) -> String {
    let x = 30.0 + half + 1.0;
    let square = [(10.0, 10.0), (50.0, 10.0), (50.0, 50.0), (10.0, 50.0)];
    let more = track("FB", "F.Cu", (x, 25.0), (x, 35.0)) + &zone("B.Cu", &square);
    changed(&board(&more), "(thickness 1.6)", "(thickness 0.2)")
}

/// Drum 4.5 x 4.0 x 3.2 mm (CD43NP-4R7MC) with the dipole of the library drum.
fn small_drum() -> f64 {
    let size = "body_mm = [4.5, 4.0]\nheight_mm = 3.2\n";
    worst(&answer(
        "t290-drum",
        &near_board(2.25),
        &library("drum_unshielded"),
        size,
    ))
}

/// Radius of the turn that the winding makes around the ring in the source, mm.
const ADVANCE: f64 = 1.76;

/// Toroid 7.8 x 5.2 x 1.8 mm (83472C), long side along the track. `way`: place and radius (mm)
/// of the return wire.
fn small_toroid(way: Option<(&str, f64)>) -> f64 {
    let name = format!("t290-{way:?}").replace(|c: char| !c.is_ascii_alphanumeric(), "");
    let area = PI * ADVANCE * ADVANCE * 1e-6;
    let text = changed(
        &library("toroid"),
        "\"1e-4 m^2\"",
        &format!("\"{area:e} m^2\""),
    );
    let back = way.map_or(String::new(), |(place, mm)| {
        format!("winding_return = \"{place}\"\nwinding_return_radius = \"{mm} mm\"")
    });
    let text = changed(&text, "winding_return = \"outside\"", &back);
    let size = "body_mm = [5.2, 7.8]\nheight_mm = 1.8\n";
    worst(&answer(&name, &near_board(2.6), &text, size))
}

/// Peak voltage in µV by hand: round turn (radius in mm) at half the height of the toroid, track of
/// 10 mm 3.6 mm from its middle, and the image in the plane. The track integral of 1/r has a closed
/// form, the turn is a sum over its angle.
fn ring_by_hand(radius: f64) -> f64 {
    let (r, far, half, n) = (radius * 1e-3, 3.6e-3, 5e-3, 20_000);
    let step = 2.0 * PI / f64::from(n);
    let mut sum = 0.0;
    for (up, sign) in [(0.9e-3, 1.0), (1.3e-3, -1.0)] {
        for k in 0..n {
            let (sin, cos) = ((f64::from(k) + 0.5) * step).sin_cos();
            let away = f64::hypot(far - r * cos, up);
            let line = f64::asinh((half - r * sin) / away) + f64::asinh((half + r * sin) / away);
            sum += sign * r * cos * step * line;
        }
    }
    PI * 500e3 * 1e-7 * sum * 1e6
}

/// 80 within a factor of 2.
fn is_near_80(drum: f64, toroid: f64) -> bool {
    (40.0..=160.0).contains(&(drum / toroid))
}

/// 290 C1, C3. The source compares the drum with the toroid without a return wire: 79.5.
#[test]
fn t290_drum_against_toroid_is_near_80() {
    let (drum, toroid) = (small_drum(), small_toroid(None));
    assert!(is_near_80(drum, toroid), "{}", drum / toroid);
    // C3: the two swapped are found.
    assert!(toroid / drum < 1.0 && !is_near_80(toroid, drum));
}

/// 290 C2, C3. Return wire at 1.68 mm on top, at 2.46 mm outside. The source gives 24.
#[test]
fn t290_return_outside_against_top_is_above_10() {
    let (top, outside) = (
        small_toroid(Some(("top", 1.68))),
        small_toroid(Some(("outside", 2.46))),
    );
    let one = ring_by_hand(ADVANCE);
    // The polygon of 72 sides against the round turn.
    close(top, (one - ring_by_hand(1.68)).abs(), 5e-3);
    close(outside, (one - ring_by_hand(2.46)).abs(), 5e-3);
    assert!(outside / top > 10.0, "{}", outside / top);
    // C3: swapped it is far below 1.
    assert!(top / outside < 1.0);
    // The place alone does not count, only the radius: the same radius cancels the field.
    let none = small_toroid(Some(("top", ADVANCE)));
    assert!(none < 1e-6 * outside, "{none}");
}

/// 290 C4: without the radius the voltages are those of 110.
#[test]
fn t290_without_a_radius_nothing_changes() {
    let of = |part: &str| worst(&answer("t290c4", &board(&victim(12.0)), part, TOROID));
    let one = by_hand(1e-4, 12.0, 3.0);
    close(of(&toroid("outside")), one, 1e-6);
    close(of(&toroid("top")), one - by_hand(1e-4, 12.0, 6.0), 1e-6);
    let with = changed(
        &toroid("outside"),
        "winding_return = \"outside\"",
        "winding_return = \"outside\"\nwinding_return_radius = \"9 mm\"",
    );
    let far = of(&with);
    assert!(
        (far - one).abs() > 0.1 * one,
        "the radius counts: {far} {one}"
    );
}

/// Outer against centre leg, within a factor of 2 of the notes.
fn is_near_24(outer: f64, centre: f64) -> bool {
    (12.0..=48.0).contains(&(outer / centre))
}

#[test]
fn c2_c4_gap_in_the_outer_leg_is_much_louder() {
    let of = |part: &str| worst(&answer("c2", &board(&victim(10.0)), part, ""));
    let (outer, centre) = (of(&outer_gap()), of(&library("gapped_ferrite")));
    assert!(is_near_24(outer, centre), "{}", outer / centre);
    // C4: the two swapped are found.
    assert!(centre / outer < 1.0 && !is_near_24(centre, outer));
    // Without the gap only the dipole is left.
    let text = library("gapped_ferrite");
    let none = changed(
        &text,
        "gap_position = \"center_leg\"",
        "gap_position = \"none\"",
    );
    close(of(&none), by_hand(3e-5, 10.0, 2.5), 1e-5);
}

/// C3, C7, C20: 30 mm spiral, track 5 mm from its edge, plane 1.6 mm below.
#[test]
fn c3_c20_plane_below_a_spiral() {
    let part = library("pcb_spiral");
    let bare = answer("c3", &board(&victim(20.0)), &part, "");
    let above = answer("c3", &board(&(victim(20.0) + &plane())), &part, "");
    let less = 1.0 - worst(&above) / worst(&bare);
    assert!((0.88..=0.98).contains(&less), "{less}");
    assert_eq!(above["results"]["victims"][0]["plane"], "below");
    assert_eq!(findings(&above, "spiral_no_ground"), Vec::<&str>::new());
    let want = ["spiral_no_ground: L1: no plane under the spiral"];
    assert_eq!(findings(&bare, "spiral_no_ground"), want);
}

/// Far away the rings of a spiral are a dipole: turns times mean square of the diameter.
#[test]
fn far_away_a_spiral_is_a_dipole() {
    let far = 300.0;
    let v = answer("far", &board(&victim(far)), &library("pcb_spiral"), "");
    let (d1, d2) = (9.9e-3, 29.6e-3_f64);
    let m: f64 = (0..14)
        .map(|k| d1 + (d2 - d1) * f64::from(k) / 13.0)
        .map(|d| d * d)
        .sum();
    close(worst(&v), by_hand(m, far, 0.0), 0.01);
}

#[test]
fn c7_opening_in_the_plane_under_a_spiral() {
    let of = |w, h| {
        let text = board(&(victim(20.0) + &plane_with_opening(w, h)));
        answer("c7", &text, &library("pcb_spiral"), "")
    };
    let v = of(8.0, 6.0);
    let want =
        "spiral_no_ground: L1: the plane on B.Cu has an opening of 10.0000 mm under the spiral";
    assert_eq!(findings(&v, "spiral_no_ground"), [want]);
    assert_eq!(v["results"]["victims"][0]["plane"], "none");
    // A slot of 0.3 mm cuts the plane too; the hole of a via does not.
    assert_eq!(findings(&of(12.0, 0.3), "spiral_no_ground").len(), 1);
    assert_eq!(findings(&of(1.0, 1.0), "spiral_no_ground").len(), 0);
}

/// Edge of the body at x = 35; track 0.2 mm wide; gap 0.3 mm.
#[test]
fn c5_c6_copper_close_to_the_gap() {
    let near = |gaps: f64| {
        let x = 35.0 + 0.1 + gaps * 0.3;
        let text = board(&(track("X", "F.Cu", (x, 20.0), (x, 40.0)) + &victim(25.0)));
        let v = answer("c5", &text, &outer_gap(), "");
        findings(&v, "gap_too_close")
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let want = "gap_too_close: L1: track 'X' on F.Cu at (35.4000, 30.0000) is 0.3000 mm from the \
                air gap, limit 0.9000 mm (3 x 0.3 mm)";
    assert_eq!(near(1.0), [want]);
    assert_eq!(near(2.9).len(), 1);
    assert_eq!(near(4.0), Vec::<String>::new());
}

#[test]
fn copper_that_counts_for_the_gap() {
    let of = |more: &str, part: &str, config: &str| {
        let v = answer("copper", &board(&(victim(25.0) + more)), part, config);
        findings(&v, "gap_too_close").len()
    };
    let under = track("X", "F.Cu", (30.0, 28.0), (30.0, 32.0));
    let centre = library("gapped_ferrite");
    // Under the centre leg, but not under the edge.
    assert_eq!(
        (of(&under, &centre, ""), of(&under, &outer_gap(), "")),
        (1, 0)
    );
    assert_eq!(of(&under, &centre, "gap_height_mm = 1\n"), 0);
    // On the back, 1.6 mm below; the net of the inductor itself.
    let back = track("X", "B.Cu", (30.0, 28.0), (30.0, 32.0));
    let own = track("OUT", "F.Cu", (30.0, 28.0), (30.0, 32.0));
    assert_eq!((of(&back, &centre, ""), of(&own, &centre, "")), (0, 0));
    let front = zone(
        "F.Cu",
        &[(20.0, 20.0), (40.0, 20.0), (40.0, 40.0), (20.0, 40.0)],
    );
    let via = "(via (at 35.4 30) (size 0.6) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net \"X\"))\n";
    assert_eq!((of(&front, &centre, ""), of(via, &outer_gap(), "")), (1, 1));
}

/// The victim is as far from the edge of the body as the ticket says.
#[test]
fn c16_c17_victim_near_an_outer_gap() {
    let of = |mm: f64, part: &str| {
        let v = answer("c16", &board(&victim(5.0 + 0.1 + mm)), part, "");
        findings(&v, "outer_gap")
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let want = "outer_gap: L1: air gap in the outer leg, track 'FB' on F.Cu at (43.1000, 30.0000) \
                is 8.0000 mm away, limit 10.0000 mm";
    assert_eq!(of(8.0, &outer_gap()), [want]);
    assert_eq!(of(15.0, &outer_gap()), Vec::<String>::new());
    assert_eq!(of(8.0, &library("gapped_ferrite")), Vec::<String>::new());
}

#[test]
fn c18_c19_return_wire_of_a_toroid() {
    let of = |way| {
        let v = answer("c18", &board(&victim(12.0)), &toroid(way), TOROID);
        findings(&v, "toroid_return_outside").len()
    };
    assert_eq!((of("outside"), of("top")), (1, 0));
}

#[test]
fn c8_unknown_victim_net() {
    let dir = Dir::new("stray-c8");
    let text = board(&victim(10.0));
    let mut o = options(&dir, &text, &library("toroid"), &entry(""));
    o.victims = vec!["NOPE".to_owned()];
    let e = error(&o);
    assert_eq!(
        (e.to_string().as_str(), e.exit),
        ("error E1380: net 'NOPE' not on the board", EXIT_INPUT)
    );
    dir.write(CONFIG, &changed(SENSITIVE, "FB", "FBX"));
    o.victims.clear();
    assert_eq!(
        error(&o).to_string(),
        "error E1380: net 'FBX' not on the board"
    );
    // The option wins over the config.
    o.victims = vec!["FB".to_owned()];
    assert_eq!(
        json(&o)["results"]["victim_nets"],
        serde_json::json!(["FB"])
    );
}

#[test]
fn c9_no_victims() {
    let dir = Dir::new("stray-c9");
    let mut o = options(&dir, &board(&victim(10.0)), &toroid("outside"), &entry(""));
    let v = json(&o);
    assert_eq!(v["warnings"][0], "stray: no victim nets configured");
    assert_eq!(v["results"]["max_induced_uv"], Value::Null);
    // The rules that need no victim still run.
    assert_eq!(findings(&v, "toroid_return_outside").len(), 1);
    o.json = false;
    let out = run(&o).expect("run");
    assert_eq!(out.exit, EXIT_OK);
    let line = |l: &str| l == "stray: no victim nets configured";
    assert!(out.stdout.lines().any(line), "{}", out.stdout);
}

#[test]
fn sense_nets_of_kelvin_are_victims() {
    let dir = Dir::new("stray-kelvin");
    let shunt = part("R1", "F.Cu", (60.0, 30.0));
    let shunt = shunt
        .replace("\"SW\"", "\"S1\"")
        .replace("\"OUT\"", "\"S2\"");
    let text = board(&(shunt + &victim(10.0)));
    let kelvin = "[[kelvin]]\nname = \"k\"\nshunt = \"R1\"\nmeas = [\"R1.1\", \"R1.2\"]\n";
    let o = options(&dir, &text, &toroid("top"), &(entry("") + kelvin));
    assert_eq!(
        json(&o)["results"]["victim_nets"],
        serde_json::json!(["S1", "S2"])
    );
}

#[test]
fn c10_inductor_without_construction() {
    let dir = Dir::new("stray-c10");
    let text = board(&victim(10.0));
    let plain = fs::read_to_string(format!("{LIBRARY}/generic_inductor.toml")).expect("part");
    // No entry at all, and a part without `[inductor]`.
    for config in [SENSITIVE.to_owned(), SENSITIVE.to_owned() + &entry("")] {
        let v = json(&options(&dir, &text, &plain, &config));
        assert_eq!(
            findings(&v, "no_construction_data"),
            ["no_construction_data: L1"]
        );
        assert_eq!(v["results"]["inductors"], serde_json::json!([]));
        assert_eq!(v["results"]["max_induced_uv"], Value::Null);
    }
}

/// `n` tracks, the nearest one last on the board.
fn many(n: u32) -> String {
    let tracks: String = (0..n).rev().map(|k| victim(10.0 + f64::from(k))).collect();
    board(&tracks)
}

#[test]
fn c11_c14_the_ten_worst_tracks() {
    for (n, listed) in [(12, 10), (3, 3)] {
        let v = answer("c11", &many(n), &library("drum_unshielded"), "");
        let list = v["results"]["victims"].as_array().expect("victims");
        assert_eq!(list.len(), listed);
        assert_eq!(v["results"]["victim_segments"], n);
        for (k, t) in list.iter().enumerate() {
            assert_eq!(number(&t["x_mm"]), 40.0 + k as f64);
        }
        assert_eq!(number(&list[0]["induced_uv"]), worst(&v));
    }
}

#[test]
fn c12_c15_compare() {
    let dir = Dir::new("stray-c12");
    let config = SENSITIVE.to_owned() + &entry(TOROID);
    let text = board(&victim(12.0));
    let mut o = options(&dir, &text, &library("drum_unshielded"), &config);
    o.save_baseline = true;
    json(&o);
    (o.save_baseline, o.compare) = (false, true);
    let trend = |o: &Options| {
        let v = json(o);
        let t = v["results"]["victims"][0]["induced_uv"]["trend"].clone();
        (v["results"]["max_induced_uv"]["trend"].clone(), t)
    };
    assert_eq!(trend(&o), ("same".into(), "same".into()));
    dir.write("l1.toml", &toroid("top"));
    assert_eq!(trend(&o), ("better".into(), "better".into()));
    (o.save_baseline, o.compare) = (true, false);
    json(&o);
    (o.save_baseline, o.compare) = (false, true);
    dir.write("l1.toml", &library("drum_unshielded"));
    assert_eq!(trend(&o), ("worse".into(), "worse".into()));
}

/// A plane between inductor and track, one that does not reach the track, and the other side.
#[test]
fn planes_and_sides() {
    let drum = library("drum_unshielded");
    let of = |text: &str| {
        let v = answer("planes", text, &drum, "");
        (v["results"]["victims"][0]["plane"].clone(), worst(&v))
    };
    let back = track("FB", "B.Cu", (40.0, 20.0), (40.0, 40.0));
    let bare = by_hand(4e-4, 10.0, 2.5);
    close(of(&board(&back)).1, by_hand(4e-4, 10.0, 4.1), 1e-5);
    // By hand: the image has the opposite moment, 2.5 + 2 x 1.6 mm below the track.
    let (kind, v) = of(&board(&(victim(10.0) + &plane())));
    assert_eq!(kind, "below");
    close(v, bare - by_hand(4e-4, 10.0, 5.7), 1e-5);
    let small = zone(
        "B.Cu",
        &[(20.0, 20.0), (38.0, 20.0), (38.0, 40.0), (20.0, 40.0)],
    );
    let (kind, v) = of(&board(&(victim(10.0) + &small)));
    assert_eq!(kind, "none");
    close(v, bare, 1e-6);
    // All on the other side: the same voltage.
    let turned = board("").replace("(layer \"F.Cu\") (at", "(layer \"B.Cu\") (at");
    let turned = turned.replace("(layers \"F.Cu\")", "(layers \"B.Cu\")");
    close(
        of(&changed(
            &turned,
            "))\n)\n)\n",
            &format!("))\n)\n{back})\n"),
        ))
        .1,
        bare,
        1e-6,
    );
    // Four layers: the plane lies between the part and the track.
    let four = board(&(back + &plane().replace("B.Cu", "In1.Cu")));
    let four = changed(
        &four,
        "(2 \"B.Cu\" signal)",
        "(4 \"In1.Cu\" signal) (2 \"B.Cu\" signal)",
    );
    assert_eq!(of(&four), ("between".into(), 0.0));
}

#[test]
fn a_part_with_a_horizontal_axis_and_a_turned_part() {
    let side = |axis: &str, turn: &str| {
        let part = changed(
            &library("drum_unshielded"),
            "stray_axis = \"z\"",
            &format!("stray_axis = \"{axis}\""),
        );
        let text = board(&victim(10.0)).replace("(at 30 30)", &format!("(at 30 30 {turn})"));
        worst(&answer("axis", &text, &part, ""))
    };
    // Axis across the track: the part of A along it is m x r with r = 2.5 mm up.
    close(side("x", "0"), by_hand(4e-4, 10.0, 2.5) / 4.0, 1e-5);
    close(side("y", "90"), side("x", "0"), 1e-5);
    // Axis along the track: no part of A along it.
    assert!(side("y", "0") < 1e-3 && side("x", "90") < 1e-3);
}

#[test]
fn current_from_a_simulation() {
    let dir = Dir::new("stray-sim");
    let drum = library("drum_unshielded");
    let signal = "current_signal = \"i(l1)\"\n";
    let text = board(&victim(10.0));
    let mut o = options(&dir, &text, &drum, &(SENSITIVE.to_owned() + &entry(signal)));
    o.sim = Some(dir.write("r.csv", "time,I(L1)\n0,0\n1e-6,2\n3e-6,0\n"));
    let v = json(&o);
    // 2 A/µs instead of pi / 2 A/µs.
    assert_eq!(number(&v["results"]["inductors"][0]["di_dt_a_us"]), 2.0);
    close(worst(&v), by_hand(4e-4, 10.0, 2.5) * 4.0 / PI, 1e-5);
    let none = (SENSITIVE.to_owned() + &entry(signal)).replace(RIPPLE, "");
    dir.write(CONFIG, &none);
    o.sim = None;
    let v = json(&o);
    let want = "L1: no ripple_a and f_hz, and no current_signal with --sim; no induced voltage";
    assert_eq!(v["warnings"], serde_json::json!([want]));
    assert_eq!(v["results"]["max_induced_uv"], Value::Null);
    o.sim = Some(dir.write("r.csv", "time,I(L2)\n0,0\n1e-6,2\n"));
    assert_eq!(error(&o).code, "E0711");
}

#[test]
fn wrong_entries_and_options() {
    let dir = Dir::new("stray-wrong");
    let text = board(&victim(10.0));
    let drum = library("drum_unshielded");
    let file = dir.path().join(CONFIG).display().to_string();
    let invalid = |what: &str| format!("error E0705: invalid config {file}:1: {what}");
    let bare = "[[inductor]]\nref = \"L1\"\npart = \"l1.toml\"\n";
    let both = "inductor needs both 'ripple_a' and 'f_hz' or none";
    for (config, want) in [
        (
            entry("q = 1\n"),
            format!("error E0702: unknown key 'q' in {file}:6"),
        ),
        (format!("{bare}f_hz = 1\n"), invalid(both)),
        (
            format!("{bare}ripple_a = 0\nf_hz = 1\n"),
            invalid("ripple_a must be a number > 0"),
        ),
        (
            format!("{bare}body_mm = [1, 0]\n"),
            invalid("body_mm must be two numbers > 0"),
        ),
        (
            format!("{bare}gap_height_mm = -1\n"),
            invalid("gap_height_mm must be a number >= 0"),
        ),
        (
            "[[inductor]]\nref = \"L1\"\n".to_owned(),
            invalid("'part' missing"),
        ),
        (
            bare.replace("L1", "L9"),
            "error E0703: unknown ref 'L9'".to_owned(),
        ),
        (
            "[stray]\nx = 1\n".to_owned(),
            format!("error E0702: unknown key 'x' in {file}:2"),
        ),
        (
            "[[sensitive]]\nnets = 1\n".to_owned(),
            format!("error E0702: unknown key 'nets' in {file}:2"),
        ),
        (
            "[stray]\ngap_factor = 0\n".to_owned(),
            format!("error E0705: invalid config {file}:2: gap_factor must be a number > 0"),
        ),
    ] {
        let e = error(&options(&dir, &text, &drum, &config));
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT));
    }
    let mut o = Options::new("info", dir.write("b.kicad_pcb", &text));
    o.victims = vec!["FB".to_owned()];
    dir.write(CONFIG, "");
    let e = error(&o);
    let want = "error E0706: --victims is an option of the tool stray, not 'info'";
    assert_eq!((e.to_string().as_str(), e.exit), (want, EXIT_USAGE));
}

#[test]
fn part_file_that_cannot_be_used_is_e1381() {
    let dir = Dir::new("stray-e1381");
    let bad = changed(&library("toroid"), "\"1e-4 m^2\"", "\"-1 m^2\"");
    let o = options(&dir, &board(""), &bad, &entry(""));
    let e = error(&o);
    let want = "error E1381: cannot use part file 'l1.toml' of L1: E0033: `stray_dipole` (-1) in \
                [inductor] must not be negative";
    assert_eq!((e.to_string().as_str(), e.exit), (want, EXIT_INPUT));
    dir.write(CONFIG, &entry("").replace("l1.toml", "no.toml"));
    let start = "error E1381: cannot use part file 'no.toml' of L1: E0002: ";
    assert!(error(&o).to_string().starts_with(start), "{}", error(&o));
}

#[test]
fn part_without_a_stray_dipole_is_a_finding() {
    let part = library("drum_unshielded");
    let part = changed(&part, "stray_dipole = \"4e-4 m^2\"\n", "");
    let v = answer("nodata", &board(&victim(10.0)), &part, "");
    let want = "no_stray_data: L1: the part has no stray_dipole; no induced voltage";
    assert_eq!(findings(&v, "no_stray_data"), [want]);
    assert_eq!(v["results"]["max_induced_uv"], Value::Null);
}

/// The `l_vs_current` line of a part.
fn table(text: &str) -> String {
    let line = text.lines().find(|l| l.starts_with("l_vs_current = "));
    format!("{}\n", line.expect("table"))
}

/// LoHuWiKa#307 C1: the value of the review, which gave the part a table of its own.
#[test]
fn ctl307_c01_gap_field_of_the_coupled_inductor() {
    let part = library("coupled");
    let v = answer("307-c1", &board(&victim(10.0)), &part, "");
    close(worst(&v), 22147.4789, 1e-6);
    assert_eq!(v["warnings"], serde_json::json!([]));
    // Only the inductance at 0 A counts, and it is that of the parameter.
    assert!(part.contains("\ndefault = \"3 uH\"\n"));
    let two = "l_vs_current = [[\"0 A\", \"3 uH\"], [\"10 A\", \"2.9 uH\"]]\n";
    let other = changed(&part, &table(&part), two);
    let other = answer("307-c1", &board(&victim(10.0)), &other, "");
    assert_eq!(worst(&other), worst(&v));
}

/// LoHuWiKa#307 C2.
#[test]
fn ctl307_c02_gap_without_the_data_for_its_field() {
    let part = library("coupled");
    let of = |part: &str| answer("307-c2", &board(&victim(10.0)), part, "");
    let warning = |keys: &str| {
        serde_json::json!([format!(
            "L1: the part has an air gap but no {keys}; the field of the gap is left out"
        )])
    };
    let (table, place, width) = (
        table(&part),
        "gap_position = \"outer_leg\"\n",
        "gap_width_mm = 0.2\n",
    );
    let bare = changed(&part, &table, "");
    let v = of(&bare);
    assert_eq!(v["warnings"], warning("l_vs_current"));
    // The dipole alone, as the review found.
    close(worst(&v), 205.8846, 1e-6);
    for (text, keys) in [
        (changed(&part, place, ""), "gap_position"),
        (changed(&part, width, ""), "gap_width_mm"),
        (
            changed(&bare, width, ""),
            "gap_width_mm and no l_vs_current",
        ),
        (
            changed(&bare, place, ""),
            "gap_position and no l_vs_current",
        ),
    ] {
        assert_eq!(of(&text)["warnings"], warning(keys));
    }
    // No gap, no message: a width of 0, the place `none`, no key at all.
    for text in [
        changed(&bare, width, "gap_width_mm = 0\n"),
        changed(&bare, place, "gap_position = \"none\"\n"),
        changed(&changed(&bare, place, ""), width, ""),
    ] {
        assert_eq!(of(&text)["warnings"], serde_json::json!([]));
    }
}

/// LoHuWiKa#307: of two inductors only the one without data is named.
#[test]
fn only_the_inductor_without_gap_data_is_named() {
    let dir = Dir::new("stray-307-two");
    let part_1 = library("coupled");
    dir.write("l2.toml", &changed(&part_1, &table(&part_1), ""));
    let second = entry("").replace("L1", "L2").replace("l1.toml", "l2.toml");
    let text = board(&(part("L2", "F.Cu", (60.0, 30.0)) + &victim(10.0)));
    let config = SENSITIVE.to_owned() + &entry("") + &second;
    let v = json(&options(&dir, &text, &part_1, &config));
    let want = "L2: the part has an air gap but no l_vs_current; the field of the gap is left out";
    assert_eq!(v["warnings"], serde_json::json!([want]));
}

/// LoHuWiKa#307 R1: no part of the library lacks a key.
#[test]
fn every_library_part_with_a_gap_has_its_data() {
    let mut gaps = 0;
    for file in fs::read_dir(LIBRARY).expect("library").flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        let Some(name) = name.strip_prefix("generic_inductor_") else {
            continue;
        };
        let part = library(name.trim_end_matches(".toml"));
        gaps += usize::from(part.contains("\ngap_width_mm = "));
        let v = answer("307-library", &board(&victim(10.0)), &part, "");
        assert!(
            !v["warnings"].to_string().contains("air gap"),
            "{name}: {v}"
        );
    }
    assert!(gaps >= 3, "{gaps}");
}

/// LoHuWiKa#307 C3 with `stray`; `loops` has its own test.
#[test]
fn ctl307_c03_result_file_without_a_slope() {
    let dir = Dir::new("stray-307-c3");
    let config = SENSITIVE.to_owned() + &entry("current_signal = \"i(l1)\"\n");
    let drum = library("drum_unshielded");
    let mut o = options(&dir, &board(&victim(10.0)), &drum, &config);
    let file = dir.write("r.csv", "time,i(l1)\n0,0\n1e-6,1\n");
    o.sim = Some(file.clone());
    close(worst(&json(&o)), 5242.8094, 1e-6);
    let none = "column 'i(l1)' has no slope: it needs two rows at least 1 ps apart";
    for (csv, why) in [
        ("time,i(l1)\n", none),
        ("time,i(l1)\n0,1\n", none),
        (
            "time,i(l1)\n0,0\n1e-6,nan\n2e-6,nan\n",
            "line 3, column 'i(l1)': NaN is no finite number",
        ),
    ] {
        dir.write("r.csv", csv);
        let e = error(&o);
        let want = format!(
            "error E0712: cannot read simulation result '{}': {why}",
            file.display()
        );
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT));
    }
}

#[test]
fn a_track_under_the_part_and_an_unfilled_zone_warn() {
    let drum = library("drum_unshielded");
    let v = answer("rough", &board(&victim(0.0)), &drum, "");
    let want = "L1: track 'FB' runs under the part; its voltage is only a rough value";
    assert_eq!(v["warnings"], serde_json::json!([want]));
    let zone = "(zone (net \"GND\") (layer \"B.Cu\") (polygon (pts (xy 0 0) (xy 80 0) (xy 80 60) (xy 0 60))))\n";
    let v = answer("unfilled", &board(&(victim(10.0) + zone)), &drum, "");
    let want = "zone without fill: its outline counts as copper";
    assert_eq!(v["warnings"], serde_json::json!([want]));
    assert_eq!(v["results"]["victims"][0]["plane"], "below");
}

#[test]
fn group_limits_the_inductors() {
    let dir = Dir::new("stray-group");
    let text = board(&(part("L2", "F.Cu", (60.0, 30.0)) + &victim(10.0)));
    let group = "[[group]]\nname = \"g\"\nmembers = [\"L1\"]\n";
    let config = SENSITIVE.to_owned() + &entry("") + group;
    let mut o = options(&dir, &text, &library("drum_unshielded"), &config);
    assert_eq!(
        findings(&json(&o), "no_construction_data"),
        ["no_construction_data: L2"]
    );
    o.group = Some("g".to_owned());
    let v = json(&o);
    assert_eq!(v["findings"], serde_json::json!([]));
    assert!(worst(&v) > 0.0);
}

/// Two parts: the voltages add up as if all peaks came together.
#[test]
fn two_inductors_add_up() {
    let text = board(&(part("L2", "F.Cu", (50.0, 30.0)) + &victim(10.0)));
    let second = entry("").replace("L1", "L2");
    let v = answer("two", &text, &library("drum_unshielded"), &second);
    close(worst(&v), 2.0 * by_hand(4e-4, 10.0, 2.5), 1e-5);
}
