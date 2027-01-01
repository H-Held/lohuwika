// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Tool `coil` (LoHuWiKa#178). Boards: `fixtures/make_coil.py`. References: closed formulas and a
//! Neumann sum of its own, never the tested code.

mod common;

use std::fs;
use std::path::Path;
use std::time::Instant;

use common::{changed, error, fixture, json, number, Dir};
use lohuwika_layout::{run, Options};
use lohuwika_math as m;
use serde_json::Value;

/// Conductivity of copper at 20 °C, S/m, and the thickness of the layers, m.
const SIGMA: f64 = 5.96e7;
const THICKNESS: f64 = 35e-6;

fn options(name: &str) -> Options {
    let mut o = Options::new("coil", fixture(&format!("{name}.kicad_pcb")));
    o.config = Some(fixture(&format!("{name}.toml")));
    o.json = true;
    o
}

/// A board and its config in `dir`, both changed by `edit`.
fn copy(dir: &Dir, name: &str, edit: impl Fn(&str, bool) -> String) -> Options {
    let text = |ending: &str| {
        fs::read_to_string(fixture(&format!("{name}.{ending}"))).expect("read fixture")
    };
    let mut o = options(name);
    o.board = dir.write("b.kicad_pcb", &edit(&text("kicad_pcb"), true));
    o.config = Some(dir.write("c.toml", &edit(&text("toml"), false)));
    o
}

/// Only the config changed: `from` becomes `to`.
fn config(dir: &Dir, name: &str, from: &str, to: &str) -> Options {
    copy(dir, name, |t, board| {
        if board {
            t.to_owned()
        } else {
            changed(t, from, to)
        }
    })
}

fn first(v: &Value) -> &Value {
    &v["results"]["coils"][0]
}

fn value(v: &Value, key: &str) -> f64 {
    number(&first(v)[key])
}

#[track_caller]
fn close(got: f64, want: f64, part: f64) {
    let off = got / want - 1.0;
    assert!(
        off.abs() <= part,
        "{got} instead of {want}: {:.3} %",
        off * 100.0
    );
}

/// Inductance of a straight flat conductor (Ruehli, Grover), H; lengths in m.
fn straight_h(l: f64, w: f64, t: f64) -> f64 {
    let s = w + t;
    2e-7 * l * (m::ln(2.0 * l / s) + 0.5 + 0.2235 * s / l)
}

/// `f` with one `[[coil]]` more on `text` of a board that is written here.
fn own_board(dir: &Dir, copper: &str, config: &str) -> Options {
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n{copper}\
         (gr_rect (start 0 0) (end 70 70) (stroke (width 0.05) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")))\n"
    );
    let mut o = Options::new("coil", dir.write("b.kicad_pcb", &text));
    o.config = Some(dir.write("c.toml", config));
    o.json = true;
    o
}

/// Neumann sum over a flat conductor along `line` (m) with the width `w`: `n` filaments of equal
/// current side by side; a filament has the mean distance of its own rectangle to itself.
fn neumann(line: &[(f64, f64)], w: f64, t: f64, n: usize) -> f64 {
    let shift = |k: usize| ((k as f64 + 0.5) / n as f64 - 0.5) * w;
    let normal = |k: usize| {
        let (a, b) = (line[k.max(1) - 1], line[(k + 1).min(line.len() - 1)]);
        let (x, y) = (b.0 - a.0, b.1 - a.1);
        let l = (x * x + y * y).sqrt();
        (-y / l, x / l)
    };
    let filaments: Vec<Vec<(f64, f64)>> = (0..n)
        .map(|f| {
            let place = |k: usize| {
                let v = normal(k);
                (line[k].0 + v.0 * shift(f), line[k].1 + v.1 * shift(f))
            };
            (0..line.len()).map(place).collect()
        })
        .collect();
    let own = 0.2235 * (w / n as f64 + t);
    let mut sum = 0.0;
    for (i, a) in filaments.iter().enumerate() {
        for (j, b) in filaments.iter().enumerate() {
            for p in a.windows(2) {
                for q in b.windows(2) {
                    let (u, v) = (
                        (p[1].0 - p[0].0, p[1].1 - p[0].1),
                        (q[1].0 - q[0].0, q[1].1 - q[0].1),
                    );
                    let x = (q[0].0 + q[1].0 - p[0].0 - p[1].0) / 2.0;
                    let y = (q[0].1 + q[1].1 - p[0].1 - p[1].1) / 2.0;
                    let d = if i == j { own } else { 0.0 };
                    sum += (u.0 * v.0 + u.1 * v.1) / (x * x + y * y + d * d).sqrt();
                }
            }
        }
    }
    1e-7 * sum / (n * n) as f64
}

/// C1: closed formula for the 99 mm between the ends.
#[test]
fn c1_straight_track_has_the_values_of_the_formula() {
    let v = json(&options("coil_straight_track"));
    close(
        value(&v, "inductance_nh"),
        straight_h(0.099, 1e-3, THICKNESS) * 1e9,
        0.02,
    );
    let ohms = 0.099 / (SIGMA * 1e-3 * THICKNESS);
    close(value(&v, "resistance_mohm"), ohms * 1e3, 0.01);
    assert_eq!(first(&v)["name"], "bar");
    assert_eq!(value(&v, "track_length_mm"), 100.0);
    assert_eq!(value(&v, "zone_area_mm2"), 0.0);
    assert_eq!(value(&v, "vias"), 0.0);
    assert_eq!(first(&v)["layers"], serde_json::json!(["F.Cu"]));
    assert_eq!(v["warnings"], serde_json::json!([]));
}

/// C2: the zone has the copper of the track, so it has its values.
#[test]
fn c2_a_zone_like_a_track_has_its_values() {
    let (zone, track) = (
        json(&options("coil_straight_zone")),
        json(&options("coil_straight_track")),
    );
    close(
        value(&zone, "inductance_nh"),
        straight_h(0.099, 1e-3, THICKNESS) * 1e9,
        0.02,
    );
    for key in ["inductance_nh", "resistance_mohm"] {
        close(value(&zone, key), value(&track, key), 1e-3);
    }
    assert_eq!(value(&zone, "track_length_mm"), 0.0);
    close(value(&zone, "zone_area_mm2"), 100.0, 1e-6);
}

/// C3: only tracks count, the copper is a zone.
#[test]
fn c3_use_tracks_ignores_zones() {
    let dir = Dir::new("coil-c3");
    let name = "name = \"bar\"";
    let o = config(
        &dir,
        "coil_straight_zone",
        name,
        "name = \"bar\"\nuse = [\"tracks\"]",
    );
    let e = error(&o);
    assert_eq!((e.code, e.exit), ("E1480", 1));
    let ends = "from area F.Cu (4, 4)-(5.5, 6) to area F.Cu (104.5, 4)-(106, 6)";
    assert_eq!(e.message, format!("coil 'bar': no copper path {ends}"));
    let o = config(
        &dir,
        "coil_straight_zone",
        name,
        "name = \"bar\"\nuse = [\"zones\"]",
    );
    close(value(&json(&o), "resistance_mohm"), 47.459, 0.01);
}

/// C4: modified Wheeler formula for 14 square turns from 9.5 to 30 mm.
#[test]
fn c4_square_spiral_is_near_the_wheeler_formula() {
    let dir = Dir::new("coil-c4");
    let o = config(&dir, "coil_spiral", "grid_mm = 0.1", "grid_mm = 0.2");
    let v = json(&o);
    let (inner, outer) = (9.5e-3, 30e-3);
    let mean = (inner + outer) / 2.0;
    let fill = (outer - inner) / (outer + inner);
    let wheeler = 2.34 * 4e-7 * std::f64::consts::PI * 14.0 * 14.0 * mean / (1.0 + 2.75 * fill);
    close(wheeler, 4.69e-6, 0.01);
    close(value(&v, "inductance_nh"), wheeler * 1e9, 0.1);
    assert_eq!(value(&v, "vias"), 1.0);
    assert_eq!(first(&v)["layers"], serde_json::json!(["F.Cu", "B.Cu"]));
    // C18: no copper of another net.
    assert_eq!(v["warnings"], serde_json::json!([]));
}

/// C5: the way back lowers the inductance: two bars with their mutual inductance (Grover).
#[test]
fn c5_the_direction_of_the_current_counts() {
    let v = json(&options("coil_hairpin"));
    let l: f64 = 0.099;
    let one = straight_h(l, 1e-3, THICKNESS);
    let d: f64 = 2e-3;
    let mutual = 2e-7 * l * (m::ln(2.0 * l / d) - 1.0 + d / l);
    assert!(value(&v, "inductance_nh") < 2.0 * one * 1e9);
    close(value(&v, "inductance_nh"), 2.0 * (one - mutual) * 1e9, 0.05);
}

/// C6: the resistance with the via is the one of `layout dc`.
#[test]
fn c6_two_layers_with_a_via() {
    let v = json(&options("coil_two_layer"));
    assert_eq!(value(&v, "vias"), 1.0);
    assert_eq!(first(&v)["layers"], serde_json::json!(["F.Cu", "B.Cu"]));
    let dir = Dir::new("coil-c6");
    let mut o = options("coil_two_layer");
    o.tool = "dc".to_owned();
    o.config = Some(dir.write(
        "dc.toml",
        "[dc]\ngrid_mm = 0.1\n\
         [[dc_source]]\nname = \"in\"\nlayer = \"F.Cu\"\nfrom = [4, 4]\nto = [5.5, 6]\n\
         current = 1.0\n\
         [[dc_sink]]\nname = \"out\"\nlayer = \"B.Cu\"\nfrom = [4, 4]\nto = [5.5, 6]\n\
         voltage = 0.0\n",
    ));
    let dc = json(&o);
    // 1 A: the voltage in mV is the resistance in mOhm.
    let want = number(&dc["results"]["sources"][0]["voltage_mv"]);
    close(value(&v, "resistance_mohm"), want, 1e-5);
    // More than the copper alone: 39.5 mm on each side.
    assert!(value(&v, "resistance_mohm") > 2.0 * 39.5e-3 / (SIGMA * 1e-3 * THICKNESS) * 1e3);
    // Two bars 1.6 mm apart.
    let l: f64 = 39.75e-3;
    let d: f64 = 1.6e-3;
    let far = 1.0e-3 / d;
    // Mean logarithmic distance of two flat bars one over the other, to second order.
    let gmd = d * m::exp(far * far / 12.0);
    let mutual = 2e-7 * l * (m::ln(2.0 * l / gmd) - 1.0 + gmd / l);
    let want = 2.0 * (straight_h(l, 1e-3, THICKNESS) - mutual);
    close(value(&v, "inductance_nh"), want * 1e9, 0.05);
}

/// LoHuWiKa#372 C1, C2: a board thickness that is not above 0 counts as 1.6 mm in `coil` and `dc`.
#[test]
fn t372_board_without_a_real_thickness() {
    let dir = Dir::new("coil-t372");
    let mut o = options("coil_two_layer");
    let text = fs::read_to_string(&o.board).expect("board");
    let dc = dir.write(
        "dc.toml",
        "[dc]\ngrid_mm = 0.5\n\
         [[dc_source]]\nname = \"in\"\nlayer = \"F.Cu\"\nfrom = [4, 4]\nto = [5.5, 6]\n\
         current = 1.0\n\
         [[dc_sink]]\nname = \"out\"\nlayer = \"B.Cu\"\nfrom = [4, 4]\nto = [5.5, 6]\n\
         voltage = 0.0\n",
    );
    let coil = fs::read_to_string(fixture("coil_two_layer.toml")).expect("config");
    let coil = Some(dir.write(
        "coil.toml",
        &changed(&coil, "grid_mm = 0.1", "grid_mm = 0.5"),
    ));
    let mut results = |thickness: &str| {
        let board = changed(
            &text,
            "(thickness 1.6)",
            &format!("(thickness {thickness})"),
        );
        o.board = dir.write("b.kicad_pcb", &board);
        ["coil", "dc"].map(|tool| {
            o.tool = tool.to_owned();
            o.config = if tool == "dc" {
                Some(dc.clone())
            } else {
                coil.clone()
            };
            json(&o)["results"].clone()
        })
    };
    let normal = results("1.6");
    for odd in ["0", "-1"] {
        assert_eq!(results(odd), normal, "{odd}");
    }
    // Half of the barrel: less resistance.
    let [coil, dc] = results("0.8");
    let ohms = |v: &Value| number(&v["coils"][0]["resistance_mohm"]);
    let volts = |v: &Value| number(&v["sources"][0]["voltage_mv"]);
    assert!(ohms(&coil) < ohms(&normal[0]));
    assert!(volts(&dc) < volts(&normal[1]));
}

const PADS: &str = "[dc]\ngrid_mm = 0.1\n[[coil]]\nname = \"c\"\n";

/// R7: the direction on the board does not matter, within the grid.
#[test]
fn a_track_at_an_angle_has_the_values_of_a_straight_one() {
    for degrees in [30.0, 45.0] {
        let dir = Dir::new(&format!("coil-angle-{degrees}"));
        let (x, y) = (
            50.0 * m::cos(f64::to_radians(degrees)),
            50.0 * m::sin(f64::to_radians(degrees)),
        );
        let (end_x, end_y) = (10.0 + x, 10.0 + y);
        let copper = format!(
            "(segment (start 10 10) (end {end_x:.6} {end_y:.6}) (width 1) (layer \"F.Cu\") (net \"N\"))\n"
        );
        let ends = format!(
            "from = {{ layer = \"F.Cu\", from = [9.95, 9.95], to = [10.05, 10.05] }}\n\
             to = {{ layer = \"F.Cu\", from = [{:.3}, {:.3}], to = [{:.3}, {:.3}] }}\n",
            end_x - 0.05,
            end_y - 0.05,
            end_x + 0.05,
            end_y + 0.05
        );
        let v = json(&own_board(&dir, &copper, &format!("{PADS}{ends}")));
        close(
            value(&v, "inductance_nh"),
            straight_h(0.05, 1e-3, THICKNESS) * 1e9,
            0.02,
        );
        close(value(&v, "track_length_mm"), 50.0, 1e-4);
        assert_eq!(v["warnings"], serde_json::json!([]));
        // Too few cells for the resistance: a warning.
        let rough = PADS.replace("0.1", "0.15");
        let v = json(&own_board(&dir, &copper, &format!("{rough}{ends}")));
        let text =
            "coil 'c': 100 % of the tracks run at an angle with fewer than 10 grid cells in \
                    their width; the resistance is too high; lower grid_mm";
        assert_eq!(v["warnings"], serde_json::json!([text]));
    }
}

/// R7: 300 degrees of a ring as one arc, against a Neumann sum.
#[test]
fn an_arc_has_the_inductance_of_a_neumann_sum() {
    let dir = Dir::new("coil-arc");
    let at = |degrees: f64, r: f64| {
        let a = f64::to_radians(degrees);
        (r * m::cos(a), r * m::sin(a))
    };
    let on = |degrees: f64| {
        let p = at(degrees, 15.0);
        (35.0 + p.0, 35.0 + p.1)
    };
    let (a, b, c) = (on(30.0), on(180.0), on(330.0));
    let copper = format!(
        "(arc (start {:.6} {:.6}) (mid {:.6} {:.6}) (end {:.6} {:.6}) (width 1) (layer \"F.Cu\") (net \"N\"))\n",
        a.0, a.1, b.0, b.1, c.0, c.1
    );
    let end = |p: (f64, f64)| {
        format!(
            "{{ layer = \"F.Cu\", from = [{:.3}, {:.3}], to = [{:.3}, {:.3}] }}",
            p.0 - 0.1,
            p.1 - 0.1,
            p.0 + 0.1,
            p.1 + 0.1
        )
    };
    let v = json(&own_board(
        &dir,
        &copper,
        &format!("{PADS}from = {}\nto = {}\n", end(a), end(c)),
    ));
    let line: Vec<(f64, f64)> = (0..=600)
        .map(|k| at(30.0 + 0.5 * k as f64, 15e-3))
        .collect();
    let want = neumann(&line, 1e-3, THICKNESS, 8);
    close(value(&v, "inductance_nh"), want * 1e9, 0.02);
    let length = 15e-3 * f64::to_radians(300.0);
    close(value(&v, "track_length_mm"), length * 1e3, 1e-3);
    // As in `dc`: the steps of the grid at the edge of the track carry less.
    close(
        value(&v, "resistance_mohm"),
        length / (SIGMA * 1e-3 * THICKNESS) * 1e3,
        0.08,
    );
}

/// The reference itself: a straight line has the closed formula.
#[test]
fn the_neumann_sum_fits_the_formula() {
    let line: Vec<(f64, f64)> = (0..=1000).map(|k| (k as f64 * 5e-5, 0.0)).collect();
    let l = neumann(&line, 1e-3, THICKNESS, 8);
    close(l, straight_h(0.05, 1e-3, THICKNESS), 0.01);
}

/// R7: a finer grid changes little.
#[test]
fn values_converge_with_the_grid() {
    let dir = Dir::new("coil-grid");
    for (name, coarse) in [("coil_straight_track", 0.25), ("coil_two_layer", 0.25)] {
        let fine = json(&options(name));
        let grid = format!("grid_mm = {coarse}");
        let rough = json(&config(&dir, name, "grid_mm = 0.1", &grid));
        for key in ["inductance_nh", "resistance_mohm"] {
            close(value(&rough, key), value(&fine, key), 0.02);
        }
    }
}

/// C14, and one end without copper.
#[test]
fn c14_ends_on_two_nets() {
    let dir = Dir::new("coil-c14");
    let o = copy(&dir, "coil_two_layer", |t, board| {
        if board {
            // The back side gets its own net.
            changed(
                t,
                "(layer \"B.Cu\") (net \"N\")",
                "(layer \"B.Cu\") (net \"M\")",
            )
        } else {
            t.to_owned()
        }
    });
    let e = error(&o);
    assert_eq!((e.code, e.exit), ("E1481", 1));
    assert_eq!(
        e.message,
        "coil 'fold': area F.Cu (4, 4)-(5.5, 6) is on net 'N', area B.Cu (4, 4)-(5.5, 6) on net 'M'"
    );
    let o = config(
        &dir,
        "coil_two_layer",
        "to = { layer = \"B.Cu\", from = [4, 4]",
        "to = { layer = \"B.Cu\", from = [4, 9]",
    );
    let o = Options {
        config: Some(
            dir.write(
                "far.toml",
                &fs::read_to_string(o.config.expect("config"))
                    .expect("read config")
                    .replace(
                        "from = [4, 9], to = [5.5, 6]",
                        "from = [4, 9], to = [5.5, 9.5]",
                    ),
            ),
        ),
        ..o
    };
    assert_eq!(error(&o).code, "E1480");
}

/// E1485: an end over two nets that the other end touches too.
#[test]
fn both_ends_on_the_same_two_nets() {
    let dir = Dir::new("coil-two-nets");
    let segment = |y: f64, net: &str| {
        format!(
            "(segment (start 10 {y}) (end 40 {y}) (width 1) (layer \"F.Cu\") (net \"{net}\"))\n"
        )
    };
    let copper = segment(10.0, "A") + &segment(13.0, "B");
    let ends = |low: f64| {
        format!(
            "{PADS}from = {{ layer = \"F.Cu\", from = [9, 9], to = [11, {low}] }}\n\
             to = {{ layer = \"F.Cu\", from = [39, 9], to = [41, {low}] }}\n"
        )
    };
    let e = error(&own_board(&dir, &copper, &ends(14.0)));
    assert_eq!(e.code, "E1485");
    assert_eq!(
        e.message,
        "coil 'c': both ends touch the nets 'A' and 'B'; make the areas smaller"
    );
    json(&own_board(&dir, &copper, &ends(11.0)));
}

/// E1486: turns closer than a cell would become one piece of copper.
#[test]
fn a_grid_that_closes_a_gap_is_refused() {
    let dir = Dir::new("coil-gap");
    let o = config(&dir, "coil_hairpin", "grid_mm = 0.1", "grid_mm = 1.3");
    // 1 mm of the gap are free: 0.1 is fine, 1.3 joins both tracks.
    let e = error(&o);
    assert_eq!(e.code, "E1486", "{}", e.message);
    let start = "coil 'pair': grid_mm 1.3 closes a gap of 1.";
    assert!(e.message.starts_with(start), "{}", e.message);
    let end = " mm in the copper on F.Cu at (4.55, 5.00); lower grid_mm";
    assert!(e.message.ends_with(end), "{}", e.message);
    json(&options("coil_hairpin"));
    // The ends lie between the centres of the cells.
    let e = error(&config(
        &dir,
        "coil_hairpin",
        "grid_mm = 0.1",
        "grid_mm = 1.25",
    ));
    assert_eq!(e.code, "E1486");
    let text = "coil 'pair': area F.Cu (4, 3)-(5.5, 4.7) holds no copper cell at grid_mm 1.25; \
                lower grid_mm or make the area larger";
    assert_eq!(e.message, text);
}

/// Ends at pads, a sharp corner and a branch without current: no gap (E1486), and the branch does
/// not count.
#[test]
fn pads_as_ends_and_a_sharp_corner() {
    let dir = Dir::new("coil-pads");
    let pad = |n: u8, x: f64, y: f64, net: &str| {
        format!(
            "(footprint \"own:J{n}\" (layer \"F.Cu\") (at {x} {y} 0)\n\
             (property \"Reference\" \"J{n}\" (at 0 0) (layer \"F.SilkS\"))\n\
             (pad \"1\" smd oval (at 0 0 0) (size 2 1) (layers \"F.Cu\") (net \"{net}\")))\n"
        )
    };
    let track = |x: f64, y: f64, u: f64, v: f64| {
        format!(
            "(segment (start {x} {y}) (end {u} {v}) (width 0.5) (layer \"F.Cu\") (net \"N\"))\n"
        )
    };
    let copper = pad(1, 10.0, 10.0, "N")
        + &pad(2, 10.0, 18.0, "N")
        + &pad(3, 30.0, 40.0, "M")
        + &track(10.0, 10.0, 40.0, 10.0)
        + &track(40.0, 10.0, 10.0, 18.0)
        + &track(40.0, 10.0, 60.0, 10.0);
    let config = |to: &str| {
        format!("[dc]\ngrid_mm = 0.125\n[[coil]]\nname = \"c\"\nfrom = \"J1.1\"\nto = \"{to}\"\n")
    };
    let v = json(&own_board(&dir, &copper, &config("J2.1")));
    let back = (30.0_f64 * 30.0 + 8.0 * 8.0).sqrt();
    close(value(&v, "track_length_mm"), 30.0 + back, 1e-4);
    // The way back lowers the inductance clearly, the ends are ideal conductors.
    let alone = straight_h(0.0295, 0.5e-3, THICKNESS) + straight_h(0.03, 0.5e-3, THICKNESS);
    let l = value(&v, "inductance_nh") * 1e-9;
    assert!(l < 0.85 * alone && l > 0.4 * alone, "{l} {alone}");
    let e = error(&own_board(&dir, &copper, &config("J3.1")));
    assert_eq!(e.message, "coil 'c': J1.1 is on net 'N', J3.1 on net 'M'");
}

/// The full equations of the tool `hf` (LoHuWiKa#049): at a low frequency its reactance is that of
/// `L`, at a high one it is a little lower and the resistance higher. `hf` counts the first and
/// the last bar from the centre of a cell inside of the end, `coil` from the edge of the end: a
/// difference of half a cell at each end, which goes away with the grid.
#[test]
fn the_tool_hf_has_the_same_values_at_low_frequency() {
    let dir = Dir::new("coil-hf");
    let track = |x: f64, y: f64, u: f64, v: f64, layer: &str| {
        format!(
            "(segment (start {x} {y}) (end {u} {v}) (width 1) (layer \"{layer}\") (net \"N\"))\n"
        )
    };
    // The land has one cell: `hf` takes a larger one as an ideal conductor without inductance.
    let via = |h: f64| {
        let at = |v: f64| v + h / 2.0;
        format!(
            "(via (at {} {}) (size {}) (drill 0.1) (layers \"F.Cu\" \"B.Cu\") (net \"N\"))\n",
            at(17.0),
            at(9.0),
            0.8 * h
        )
    };
    let flat = track(5.0, 5.0, 17.0, 5.0, "F.Cu") + &track(17.0, 5.0, 17.0, 9.0, "F.Cu");
    // A U on one layer, and one with the way back over a via on the other side.
    let one = flat.clone() + &track(17.0, 9.0, 5.0, 9.0, "F.Cu");
    let two = flat + &track(17.0, 9.0, 5.0, 9.0, "B.Cu");
    for (copper, layer) in [(one, "F.Cu"), (two, "B.Cu")] {
        let values = |h: f64, freq: f64| {
            let a = "layer = \"F.Cu\"\nfrom = [4, 4]\nto = [6, 6]";
            let b = format!("layer = \"{layer}\"\nfrom = [4, 8]\nto = [6, 10]");
            let inline = |p: &str| p.replace('\n', ", ");
            let text = format!(
                "[dc]\ngrid_mm = {h}\n[hf]\npeec_grid_mm = {h}\n\
                 [[dc_source]]\nname = \"in\"\n{a}\ncurrent = 1.0\n\
                 [[dc_sink]]\nname = \"out\"\n{b}\n\
                 [[coil]]\nname = \"u\"\nfrom = {{ {} }}\nto = {{ {} }}\n",
                inline(a),
                inline(&b)
            );
            let hole = if layer == "B.Cu" {
                via(h)
            } else {
                String::new()
            };
            let mut o = own_board(&dir, &(hole + &copper), &text);
            let coil = json(&o);
            o.tool = "hf".to_owned();
            o.freq = Some(freq.to_string());
            let hf = json(&o);
            let port = &hf["results"]["frequencies"][0]["ports"][0];
            let volts = |key: &str| number(&port[key]) * 1e-3;
            let henries = volts("voltage_im_mv") / (2.0 * std::f64::consts::PI * freq);
            (
                value(&coil, "inductance_nh") * 1e-9,
                value(&coil, "resistance_mohm") * 1e-3,
                henries,
                volts("voltage_re_mv"),
            )
        };
        let (l, r, hf_l, hf_r) = values(0.5, 1e3);
        close(r, hf_r, 1e-4);
        let coarse = hf_l / l - 1.0;
        let (l, r, hf_l, hf_r) = values(0.25, 1e3);
        close(r, hf_r, 1e-4);
        let fine = hf_l / l - 1.0;
        assert!(coarse > 0.0 && coarse < 0.03, "{coarse}");
        assert!(fine > 0.0 && fine < 0.6 * coarse, "{coarse} {fine}");
        println!("{l:e} H, {r:e} Ohm; hf {coarse:.5} and {fine:.5} higher");
        // Without the half cells: the straight line through both grids.
        assert!((2.0 * fine - coarse).abs() < 3e-3, "{coarse} {fine}");
        let (_, _, high_l, high_r) = values(0.5, 1e8);
        let (_, _, low_l, low_r) = values(0.5, 1e3);
        assert!(high_l < low_l && high_l > 0.9 * low_l, "{high_l} {low_l}");
        assert!(high_r > low_r, "{high_r} {low_r}");
    }
}

/// C15 (R8).
#[test]
fn c15_the_same_call_gives_the_same_bytes() {
    let o = options("coil_two_layer");
    let once = run(&o).expect("first run").stdout;
    assert_eq!(once, run(&o).expect("second run").stdout);
}

/// C16: refused before the memory is taken, with both limits.
#[test]
fn c16_too_many_pieces() {
    let dir = Dir::new("coil-c16");
    let zone = |size: f64| {
        let pts = format!("(xy 5 5) (xy {size} 5) (xy {size} {size}) (xy 5 {size})");
        format!(
            "(zone (net \"N\") (layer \"F.Cu\") (hatch edge 0.5) (polygon (pts {pts})) \
             (filled_polygon (layer \"F.Cu\") (pts {pts})))\n"
        )
    };
    let config = |grid: f64| {
        format!(
            "[dc]\ngrid_mm = {grid}\n[[coil]]\nname = \"c\"\n\
             from = {{ layer = \"F.Cu\", from = [5, 5], to = [6, 6] }}\n\
             to = {{ layer = \"F.Cu\", from = [20, 20], to = [21, 21] }}\n"
        )
    };
    let begin = Instant::now();
    let e = error(&own_board(&dir, &zone(65.0), &config(0.001)));
    assert_eq!((e.code, e.exit), ("E0901", 1), "{}", e.message);
    assert!(e.message.ends_with("cells; raise grid_mm"), "{}", e.message);
    let e = error(&own_board(&dir, &zone(65.0), &config(0.06)));
    assert_eq!((e.code, e.exit), ("E1484", 1), "{}", e.message);
    let limit = lohuwika_layout::coil::MAX_PIECES;
    assert!(e.message.starts_with("coil 'c' has "), "{}", e.message);
    let end = format!(" conductor pieces (limit {limit}); raise grid_mm");
    assert!(e.message.ends_with(&end), "{}", e.message);
    assert!(begin.elapsed().as_secs() < 10);
    json(&own_board(&dir, &zone(25.0), &config(0.5)));
}

/// C17: ground under the spiral.
#[test]
fn c17_copper_of_another_net_is_a_warning() {
    let dir = Dir::new("coil-c17");
    let o = config(&dir, "coil_spiral_ground", "grid_mm = 0.1", "grid_mm = 0.2");
    let v = json(&o);
    let text = "coil 'ant': copper of net 'GND' overlaps on B.Cu; real inductance is lower";
    assert_eq!(v["warnings"], serde_json::json!([text]));
}

/// C19: baseline and comparison.
#[test]
fn c19_changed_board_against_the_baseline() {
    let dir = Dir::new("coil-c19");
    let mut o = copy(&dir, "coil_straight_track", |t, _| t.to_owned());
    o.save_baseline = true;
    run(&o).expect("save baseline");
    let text = fs::read_to_string(&o.board).expect("read board");
    dir.write("b.kicad_pcb", &changed(&text, "(width 1)", "(width 2)"));
    (o.save_baseline, o.compare) = (false, true);
    let v = json(&o);
    let l = &first(&v)["inductance_nh"];
    assert!(number(&l["now"]) < number(&l["baseline"]), "{l}");
    assert_eq!(l["trend"], "changed");
    let r = &first(&v)["resistance_mohm"];
    close(number(&r["now"]), number(&r["baseline"]) / 2.0, 0.02);
}

/// R6: the file has one subcircuit per coil with the values of the JSON answer.
#[test]
fn netlist_has_one_subcircuit_per_coil() {
    let dir = Dir::new("coil-netlist");
    let mut o = options("coil_straight_track");
    let file = dir.path().join("coil.lib");
    o.netlist = Some(file.clone());
    let v = json(&o);
    let text = fs::read_to_string(&file).expect("netlist");
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('*')).collect();
    assert_eq!(
        (lines[0], lines[3], lines.len()),
        (".subckt bar p n", ".ends bar", 4)
    );
    let number = |l: &str| -> f64 {
        let word = l.split(' ').nth(3).expect("value");
        word.parse().expect("number")
    };
    assert!(lines[1].starts_with("R1 p m ") && lines[2].starts_with("L1 m n "));
    close(number(lines[1]) * 1e3, value(&v, "resistance_mohm"), 1e-5);
    close(number(lines[2]) * 1e9, value(&v, "inductance_nh"), 1e-5);

    // E1487: the folder is missing, or there is nothing to write.
    o.netlist = Some(dir.path().join("none").join("coil.lib"));
    let e = error(&o);
    assert_eq!((e.code, e.exit), ("E1487", 1));
    o.netlist = Some(dir.path().join("new.lib"));
    o.config = Some(dir.write("empty.toml", "[dc]\ngrid_mm = 0.1\n"));
    let e = error(&o);
    assert_eq!(e.code, "E1487");
    assert!(
        e.message.ends_with("no [[coil]] in the config"),
        "{}",
        e.message
    );
    assert!(!dir.path().join("new.lib").exists());
    o.netlist = None;
    let v = json(&o);
    assert_eq!(
        v["warnings"],
        serde_json::json!(["no [[coil]] in the config"])
    );
    o.netlist = Some(file);
    o.tool = "dc".to_owned();
    assert_eq!(
        error(&o).message,
        "--netlist is an option of the tool coil, not 'dc'"
    );
}

/// A pad `J<n>.1` of net N at (`x`, 10) with `more` after its kind.
fn pad_at(n: u8, x: f64, kind: &str, more: &str) -> String {
    format!(
        "(footprint \"own:J{n}\" (layer \"F.Cu\") (at {x} 10 0)\n\
         (property \"Reference\" \"J{n}\" (at 0 0) (layer \"F.SilkS\"))\n\
         (pad \"1\" {kind} circle (at 0 0 0) (size 1.6 1.6) {more} (net \"N\")))\n"
    )
}

/// A track of net N from (`from`, 10) to (`to`, 10).
fn track_at(layer: &str, from: f64, to: f64) -> String {
    format!("(segment (start {from} 10) (end {to} 10) (width 1) (layer \"{layer}\") (net \"N\"))\n")
}

const ENDS: &str = "[dc]\ngrid_mm = 0.2\n[[coil]]\nname = \"c\"\nfrom = \"J1.1\"\nto = \"J2.1\"\n";

/// LoHuWiKa#373 R2: a break in the copper of one net.
#[test]
fn t373_a_break_in_the_copper_is_no_path() {
    let dir = Dir::new("coil-t373-break");
    let smd = "(layers \"F.Cu\")";
    let pads = pad_at(1, 10.0, "smd", smd) + &pad_at(2, 50.0, "smd", smd);
    let board = |second: f64| {
        let tracks = track_at("F.Cu", 10.0, 30.0) + &track_at("F.Cu", second, 50.0);
        own_board(&dir, &(pads.clone() + &tracks), ENDS)
    };
    let e = error(&board(32.0));
    assert_eq!((e.code, e.exit), ("E1480", 1));
    assert_eq!(e.message, "coil 'c': no copper path from J1.1 to J2.1");
    close(value(&json(&board(30.0)), "track_length_mm"), 40.0, 1e-9);
}

/// LoHuWiKa#373 R2: the current changes the layer through the hole of a plated pad, as through a
/// via of the same size. A hole without plating does not join the layers.
#[test]
fn t373_a_plated_pad_joins_two_layers() {
    let dir = Dir::new("coil-t373-hole");
    let ends = pad_at(1, 10.0, "smd", "(layers \"F.Cu\")")
        + &pad_at(2, 20.0, "smd", "(layers \"B.Cu\")")
        + &track_at("F.Cu", 10.0, 50.0)
        + &track_at("B.Cu", 50.0, 20.0);
    let hole = "(drill 0.8) (layers \"*.Cu\" \"*.Mask\")";
    let board = |middle: &str| own_board(&dir, &(ends.clone() + middle), ENDS);
    let pad = json(&board(&pad_at(3, 50.0, "thru_hole", hole)));
    assert_eq!(first(&pad)["layers"], serde_json::json!(["F.Cu", "B.Cu"]));
    assert_eq!(value(&pad, "vias"), 0.0);
    let via = "(via (at 50 10) (size 1.6) (drill 0.8) (layers \"F.Cu\" \"B.Cu\") (net \"N\"))\n";
    let via = json(&board(via));
    assert_eq!(value(&via, "vias"), 1.0);
    let of = |key: &str| (value(&pad, key), value(&via, key));
    let (l, by_via) = of("inductance_nh");
    close(l, by_via, 1e-9);
    // A pad is one ideal conductor through all layers; a via has the resistance of its wall.
    let (r, by_via) = of("resistance_mohm");
    let wall = 1.6e-3 / (SIGMA * std::f64::consts::PI * 0.8e-3 * 25e-6) * 1e3;
    close(by_via - r, wall, 0.05);
    let e = error(&board(&pad_at(3, 50.0, "np_thru_hole", hole)));
    assert_eq!(e.message, "coil 'c': no copper path from J1.1 to J2.1");
}

/// R1: what the config refuses, with its line. TC-373-3: the whole text of every message.
#[test]
fn config_errors() {
    let dir = Dir::new("coil-config");
    let name = "name = \"bar\"";
    let to = "to = { layer = \"F.Cu\", from = [104.5, 4], to = [106, 6] }";
    const USE: &str =
        "invalid config C:4: coil 'bar': 'use' must list \"tracks\", \"zones\" or both";
    let no_end = |line: u8| {
        format!(
            "invalid config C:{line}: coil 'bar' needs 'to': a pad \"REF.PAD\", or an area \
             {{ layer = \"F.Cu\", from = [x, y], to = [x, y] }}"
        )
    };
    for (from, new, code, want) in [
        (
            name,
            "name = \"a b\"",
            "E0705",
            "invalid config C:4: coil name \"a b\" cannot be a name in a netlist (allowed: \
             letters, digits, _ and -, first a letter or a digit)",
        ),
        (name, "name = \"bar\"\nuse = []", "E0705", USE),
        (name, "name = \"bar\"\nuse = [\"pads\"]", "E0705", USE),
        (
            name,
            "name = \"bar\"\nturns = 3",
            "E0702",
            "unknown key 'turns' in C:6",
        ),
        (to, "", "E0705", &no_end(4)),
        (to, "to = 3", "E0705", &no_end(7)),
        (
            to,
            "to = { layer = \"F.Cu\", from = [5, 5], to = [6, 6] }",
            "E0705",
            "invalid config C:4: coil 'bar': 'from' and 'to' are the same copper",
        ),
        (to, "to = \"L9.1\"", "E0703", "unknown pad 'L9.1'"),
        (
            to,
            "to = { layer = \"X.Cu\", from = [104.5, 4], to = [106, 6] }",
            "E0703",
            "unknown layer 'X.Cu'",
        ),
    ] {
        let o = config(&dir, "coil_straight_track", from, new);
        let file = o.config.as_ref().expect("config").display().to_string();
        let e = error(&o);
        assert_eq!((e.code, e.exit), (code, 1), "{}", e.message);
        assert_eq!(e.message.replace(&file, "C"), want);
    }
    let o = options("coil_straight_track");
    let text = fs::read_to_string(o.config.as_deref().unwrap_or(Path::new(""))).expect("config");
    let entry = text.split("[[coil]]").nth(1).expect("entry");
    let twice = format!("{text}\n[[coil]]{}", entry.replace("bar", "BAR"));
    let mut o = o;
    o.config = Some(dir.write("twice.toml", &twice));
    let e = error(&o);
    let file = o.config.expect("config").display().to_string();
    assert_eq!(e.message.replace(&file, "C"), "invalid config C:9: coil names 'bar' and 'BAR' differ only in case; netlists take them as \
         the same");
}
