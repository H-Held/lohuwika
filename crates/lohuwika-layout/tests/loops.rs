// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#033: area, length and inductance of current loops (eval C1 to C14). Boards:
//! `fixtures/README.md`.

mod common;

use std::path::PathBuf;

use common::{error, fixture, json, number, Dir};
use lohuwika_layout::{run, Options, EXIT_INPUT, EXIT_USAGE};
use serde_json::{json as value, Value};

const SQUARE: [&str; 4] = ["J1.1", "J2.1", "J3.1", "J4.1"];
const HOT: [&str; 6] = ["C1.1", "Q1.D", "Q1.S", "Q2.D", "Q2.S", "C1.2"];

fn entry(name: &str, pads: &[&str], more: &str) -> String {
    format!("[[loop]]\nname = \"{name}\"\npads = {pads:?}\n{more}")
}

fn options(dir: &Dir, board: PathBuf, config: &str) -> Options {
    dir.write("lohuwika-layout.toml", config);
    let mut o = Options::new("loops", board);
    o.json = true;
    o
}

fn text(name: &str) -> String {
    std::fs::read_to_string(fixture(name)).expect("fixture")
}

/// Answer for the board `text` with one config.
fn answer(dir: &str, text: &str, config: &str) -> Value {
    let dir = Dir::new(&format!("loops-{dir}"));
    let board = dir.write("b.kicad_pcb", text);
    json(&options(&dir, board, config))
}

fn close(v: &Value, want: f64, within: f64) {
    assert!((number(v) - want).abs() <= within, "{v} {want}");
}

fn messages(v: &Value) -> Vec<&str> {
    let list = v["findings"].as_array().expect("findings");
    list.iter()
        .map(|f| f["message"].as_str().expect("text"))
        .collect()
}

#[test]
fn c1_c3_c5_square_with_four_tracks() {
    let config = entry("sq", &SQUARE, "max_area_mm2 = 150\n");
    let v = answer("c1", &text("loop_square.kicad_pcb"), &config);
    let r = &v["results"][0];
    assert_eq!((messages(&v).len(), &v["warnings"]), (0, &value!([])));
    let (p, w) = (&r["placement"], &r["routed"]);
    assert_eq!(
        (number(&p["area_mm2"]), number(&p["perimeter_mm"])),
        (100.0, 40.0)
    );
    assert_eq!(
        (number(&w["area_mm2"]), number(&w["length_mm"])),
        (100.0, 40.0)
    );
    assert_eq!((&w["vias"], number(&w["width_mm"])), (&value!(0), 0.5));
    assert_eq!(
        (&p["estimate"], &w["estimate"]),
        (&value!(true), &value!(true))
    );
    // By hand: R = 5.6419 mm, a = 0.25 mm, 0.4 pi R (ln(8 R / a) - 2). C4: with the full width
    // instead of half of it the value is 4.91 nH lower.
    let by_hand =
        |a: f64| 0.4 * std::f64::consts::PI * 5.6419 * (lohuwika_math::ln(8.0 * 5.6419 / a) - 2.0);
    close(&w["L_nH"], by_hand(0.25), 0.01);
    close(&w["L_nH"], 22.66, 0.01);
    assert!((number(&w["L_nH"]) - by_hand(0.5)).abs() > 4.9);
    // Without tracks the default width counts, or the one of the entry.
    close(&p["L_nH"], by_hand(0.125), 0.01);
    let config = entry("sq", &SQUARE, "default_width_mm = 1.0\n");
    let v = answer("c1-width", &text("loop_square.kicad_pcb"), &config);
    close(&v["results"][0]["placement"]["L_nH"], by_hand(0.5), 0.01);
}

#[test]
fn c2_a_pad_without_tracks_is_found() {
    let board: String = text("loop_square.kicad_pcb")
        .lines()
        .filter(|l| !(l.contains("segment") && l.contains(" 20 10)")))
        .map(|l| format!("{l}\n"))
        .collect();
    let v = answer("c2", &board, &entry("sq", &SQUARE, ""));
    assert_eq!(v["results"][0]["routed"], Value::Null);
    assert_eq!(number(&v["results"][0]["placement"]["area_mm2"]), 100.0);
    assert_eq!(messages(&v), ["pads J1.1 and J2.1 not connected on copper"]);
}

#[test]
fn c6_a_large_loop_is_found() {
    let config = entry("sq", &SQUARE, "max_area_mm2 = 50\n");
    let v = answer("c6", &text("loop_square.kicad_pcb"), &config);
    assert_eq!(messages(&v), ["loop 'sq' area 100.0000 mm² exceeds 50 mm²"]);
}

#[test]
fn c7_c8_compare_of_a_good_and_a_bad_layout() {
    for (first, then, trend) in [("bad", "good", "better"), ("good", "bad", "worse")] {
        let dir = Dir::new(&format!("loops-c7-{then}"));
        let board = dir.write("b.kicad_pcb", &text(&format!("buck_{first}.kicad_pcb")));
        let mut o = options(&dir, board, &entry("hot", &HOT, ""));
        o.save_baseline = true;
        assert!(json(&o)["results"][0]["routed"].is_object());
        dir.write("b.kicad_pcb", &text(&format!("buck_{then}.kicad_pcb")));
        o.save_baseline = false;
        o.compare = true;
        let v = json(&o);
        let r = &v["results"][0]["routed"];
        for key in ["area_mm2", "length_mm", "L_nH", "vias"] {
            assert_eq!(r[key]["trend"], trend, "{key} {r}");
        }
    }
}

#[test]
fn c9_slope_of_the_current_from_a_simulation() {
    let dir = Dir::new("loops-c9");
    let board = dir.copy("buck_good.kicad_pcb");
    let config = entry("hot", &HOT, "current_signal = \"I(Q1)\"\n") + &entry("sig", &HOT, "");
    let mut o = options(&dir, board, &config);
    // 1 A in 10 ns, then slower down; two rows at the same time are one step of the current.
    let csv = "time,v(sw),i(q1)\n0,0,0\n1e-8,1,1\n1e-6,1,1\n1.5e-6,1,0\n";
    o.sim = Some(dir.write("result.csv", csv));
    let v = json(&o);
    let of = |name: &str| {
        let list = v["results"].as_array().expect("list");
        list.iter()
            .find(|r| r["name"] == name)
            .expect("entry")
            .clone()
    };
    let r = of("hot");
    close(&r["max_di_dt"], 0.1, 1e-9);
    for way in ["routed", "placement"] {
        close(&r[way]["score"], number(&r[way]["L_nH"]) * 0.1, 1e-4);
    }
    let other = of("sig");
    assert!(other.get("max_di_dt").is_none() && other["routed"].get("score").is_none());
}

#[test]
fn c10_missing_signal_and_broken_result_file() {
    let dir = Dir::new("loops-c10");
    let board = dir.copy("buck_good.kicad_pcb");
    let mut o = options(
        &dir,
        board,
        &entry("hot", &HOT, "current_signal = \"I(Q1)\"\n"),
    );
    let file = dir.write("result.csv", "time,v(sw)\n0,0\n");
    let shown = file.display().to_string();
    o.sim = Some(file);
    let e = error(&o);
    assert_eq!(e.exit, EXIT_INPUT);
    assert_eq!(
        e.to_string(),
        format!("error E0711: signal 'I(Q1)' not in '{shown}'")
    );
    for (csv, why) in [
        ("t,i(q1)\n0,0\n", "the first column is not 'time'"),
        ("time,i(q1)\n0,0\n1,x\n", "line 3 is no row of numbers"),
        ("time,i(q1)\n0\n", "line 2 is no row of numbers"),
    ] {
        dir.write("result.csv", csv);
        let want = format!("error E0712: cannot read simulation result '{shown}': {why}");
        assert_eq!(error(&o).to_string(), want);
    }
    o.sim = Some(dir.path().join("none.csv"));
    assert_eq!((error(&o).code, error(&o).exit), ("E0712", EXIT_INPUT));
}

/// LoHuWiKa#307 C3: no slope is an error, not a score of 0.
#[test]
fn ctl307_c03_result_file_without_a_slope() {
    let dir = Dir::new("loops-307-c3");
    let board = dir.copy("buck_good.kicad_pcb");
    let config = entry("hot", &HOT, "current_signal = \"I(Q1)\"\n");
    let mut o = options(&dir, board, &config);
    let file = dir.write("result.csv", "");
    o.sim = Some(file.clone());
    let none = "column 'i(q1)' has no slope: it needs two rows at least 1 ps apart";
    for (rows, why) in [
        ("", none),
        ("0,0,1\n", none),
        ("0,0,1\n0,0,2\n", none),
        (
            "0,0,0\n1,0,nan\n2,0,nan\n",
            "line 4, column 'i(q1)': NaN is no finite number",
        ),
        (
            "0,0,0\n1,0,1\n2,0,-inf\n",
            "line 5, column 'i(q1)': -inf is no finite number",
        ),
        (
            "0,0,0\n1,0,1e999\n",
            "line 4, column 'i(q1)': inf is no finite number",
        ),
        (
            "0,0,0\nnan,0,1\n",
            "line 4, column 'time': NaN is no finite number",
        ),
        (
            "0,0,0\n1e-12,0,1e300\n",
            "column 'i(q1)': the slope is too large for a number",
        ),
    ] {
        // The comment of `run --shoot` counts as a line.
        dir.write("result.csv", &format!("# c\ntime,v(sw),i(q1)\n{rows}"));
        let want = format!(
            "error E0712: cannot read simulation result '{}': {why}",
            file.display()
        );
        let e = error(&o);
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT), "{rows}");
    }
    // A constant current has the slope 0, and other columns may hold anything.
    dir.write("result.csv", "time,v(sw),i(q1)\n0,nan,1\n1e-6,inf,1\n");
    assert_eq!(number(&json(&o)["results"][0]["max_di_dt"]), 0.0);
    // Without a `current_signal` the file is not used.
    dir.write("result.csv", "time,v(sw),i(q1)\n");
    dir.write("lohuwika-layout.toml", &entry("hot", &HOT, ""));
    assert!(json(&o)["results"][0].get("max_di_dt").is_none());
}

#[test]
fn c11_c14_pads_of_nets_for_the_config() {
    let mut o = Options::new("loops", fixture("buck_good.kicad_pcb"));
    o.suggest = true;
    o.nets = ["VIN", "SW", "GND"].map(str::to_owned).to_vec();
    assert_eq!(
        run(&o).expect("suggest").stdout,
        "C1 (10u): C1.1 VIN C1.2 GND\n\
         L1 (10u): L1.1 SW\n\
         Q1 (FET): Q1.D VIN Q1.S SW\n\
         Q2 (FET): Q2.D SW Q2.S GND\n"
    );
    o.json = true;
    let v = json(&o);
    assert_eq!(v["results"][1]["ref"], "L1");
    let pad = value!({"pad": "L1.1", "net": "SW", "x_mm": 33.0, "y_mm": 22.0});
    assert_eq!(v["results"][1]["pads"], value!([pad]));
    o.nets = vec!["VIN".to_owned(), "NOPE".to_owned()];
    let e = error(&o);
    assert_eq!(
        (e.to_string().as_str(), e.exit),
        ("error E0703: unknown net 'NOPE'", 1)
    );
}

#[test]
fn c12_wrong_entries() {
    let dir = Dir::new("loops-c12");
    let board = dir.copy("loop_square.kicad_pcb");
    let file = dir
        .path()
        .join("lohuwika-layout.toml")
        .display()
        .to_string();
    for (config, want) in [
        (
            entry("x", &SQUARE[..2], ""),
            "error E0710: loop 'x' needs at least 3 pads".to_owned(),
        ),
        (
            entry("x", &["J1.1", "J2.1", "J9.1"], ""),
            "error E0703: unknown pad 'J9.1'".to_owned(),
        ),
        (
            entry("x", &SQUARE, "max_area = 5\n"),
            format!("error E0702: unknown key 'max_area' in {file}:4"),
        ),
        (
            entry("x", &SQUARE, "max_area_mm2 = 0\n"),
            format!("error E0705: invalid config {file}:1: max_area_mm2 must be a number > 0"),
        ),
        (
            entry("x", &SQUARE, "current_signal = 5\n"),
            format!(
                "error E0705: invalid config {file}:4: 'current_signal' must be a non-empty string"
            ),
        ),
        (
            entry("x", &SQUARE, "") + &entry("x", &SQUARE, ""),
            format!("error E0705: invalid config {file}:4: name 'x' used twice"),
        ),
    ] {
        let e = error(&options(&dir, board.clone(), &config));
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT));
    }
}

/// By hand from `make_loops.py`: good 7 x 4 mm plus 2 x 4 mm at the switch node; bad 17 x 4 mm
/// plus the same 8 mm² plus 14 x 6 mm below.
#[test]
fn c13_way_along_the_copper_of_a_converter() {
    let config = entry("hot", &HOT, "");
    for (name, area, length, vias, width) in [
        ("good", 36.0, 26.0, 0, 0.8),
        (
            "bad",
            68.0 + 8.0 + 84.0,
            4.0 + 14.0 + 3.0 + 8.0 + 3.0 + 6.0 + 14.0 + 6.0,
            2,
            0.6,
        ),
    ] {
        let v = answer(name, &text(&format!("buck_{name}.kicad_pcb")), &config);
        assert_eq!(messages(&v), Vec::<&str>::new());
        let r = &v["results"][0]["routed"];
        close(&r["area_mm2"], area, 0.01);
        close(&r["length_mm"], length, 0.01);
        assert_eq!((&r["vias"], number(&r["width_mm"])), (&value!(vias), width));
    }
}

/// A zone of the net is a straight way: with its outline, with its fill, not on another net or
/// layer, and not over the gap between two filled areas.
#[test]
fn zones_join_pads_by_a_straight_way() {
    let bare: String = text("loop_square.kicad_pcb")
        .lines()
        .filter(|l| !l.contains("segment"))
        .map(|l| format!("{l}\n"))
        .collect();
    let with = |net: &str, layer: &str, fills: &[&str]| {
        let mut zone = format!(
            "  (zone (net \"{net}\") (layer \"{layer}\") (hatch edge 0.5)\n    \
             (polygon (pts (xy 5 5) (xy 25 5) (xy 25 25) (xy 5 25)))\n"
        );
        for f in fills {
            zone += &format!("    (filled_polygon (layer \"{layer}\") (pts {f}))\n");
        }
        bare.replace("  (gr_rect", &(zone + "  )\n  (gr_rect"))
    };
    let all = "(xy 5 5) (xy 25 5) (xy 25 25) (xy 5 25)";
    // A spoke ends on J1, whose centre is in a hole of the fill at the corner.
    let spoke = "(xy 9 9.8) (xy 9.8 9.8) (xy 9.8 10.2) (xy 12 9) (xy 25 5) (xy 25 25) (xy 5 25)";
    for (k, fills) in [&[][..], &[all], &[spoke]].into_iter().enumerate() {
        let v = answer(
            &format!("zone{k}"),
            &with("N", "F.Cu", fills),
            &entry("sq", &SQUARE, ""),
        );
        let r = &v["results"][0]["routed"];
        assert_eq!(
            (number(&r["area_mm2"]), number(&r["length_mm"])),
            (100.0, 40.0),
            "{k}"
        );
        // No track: the default width.
        assert_eq!(number(&r["width_mm"]), 0.25);
    }
    let halves = [
        "(xy 5 5) (xy 14 5) (xy 14 25) (xy 5 25)",
        "(xy 16 5) (xy 25 5) (xy 25 25) (xy 16 25)",
    ];
    for (k, board) in [
        with("N", "B.Cu", &[all]),
        with("OTHER", "F.Cu", &[all]),
        with("N", "F.Cu", &halves),
    ]
    .iter()
    .enumerate()
    {
        let v = answer(&format!("open{k}"), board, &entry("sq", &SQUARE, ""));
        assert_eq!(
            messages(&v),
            ["pads J1.1 and J2.1 not connected on copper"],
            "{k}"
        );
    }
}

#[test]
fn warnings_about_the_order_and_the_sides() {
    let square = text("loop_square.kicad_pcb");
    // Figure eight: two triangles of 25 mm².
    let swapped = ["J1.1", "J2.1", "J4.1", "J3.1"];
    let v = answer("eight", &square, &entry("x", &swapped, ""));
    assert_eq!(number(&v["results"][0]["placement"]["area_mm2"]), 50.0);
    assert_eq!(
        v["warnings"],
        value!(["loop 'x' crosses itself; check pad order"])
    );
    // J3 on the back.
    let (head, tail) = square.split_once("\"Reference\" \"J3\"").expect("J3");
    let tail = tail.replacen(
        "\"F.Cu\" \"F.Mask\" \"F.Paste\"",
        "\"B.Cu\" \"B.Mask\" \"B.Paste\"",
        1,
    );
    let back = format!("{head}\"Reference\" \"J3\"{tail}");
    let v = answer("back", &back, &entry("x", &SQUARE, ""));
    let want = "loop 'x' uses both sides; area is the projection";
    assert_eq!(v["warnings"], value!([want]));
    let v = answer("none", &square, "");
    let want = "no loop entries in config; --suggest --nets lists the pads";
    assert_eq!(v["warnings"], value!([want]));
}

/// LoHuWiKa#265 C1 to C3. Five pads, the second one in the middle of the others.
#[test]
fn a_way_that_crosses_itself_in_a_corner() {
    const AT: [(f64, f64); 5] = [
        (10.0, 10.0),
        (15.0, 15.0),
        (20.0, 20.0),
        (20.0, 10.0),
        (10.0, 20.0),
    ];
    let board = |tracks: &[(usize, usize)]| {
        let square = text("loop_square.kicad_pcb");
        let mut items = String::new();
        for (k, (x, y)) in AT.iter().enumerate() {
            let k = k + 1;
            items += &format!(
                "  (footprint \"own:P\" (layer \"F.Cu\") (at {x} {y})\n    \
                 (property \"Reference\" \"P{k}\" (at 0 0) (layer \"F.SilkS\"))\n    \
                 (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"N\")))\n"
            );
        }
        for (a, b) in tracks {
            let ((a, b), (c, d)) = (AT[a - 1], AT[b - 1]);
            items += &format!(
                "  (segment (start {a} {b}) (end {c} {d}) (width 0.5) (layer \"F.Cu\") (net \"N\"))\n"
            );
        }
        // Only the head and the outline of the fixture.
        let head = square.find("  (footprint").expect("part");
        let tail = square.find("  (gr_rect").expect("outline");
        format!("{}{items}{}", &square[..head], &square[tail..])
    };
    let eight = board(&[(1, 2), (2, 3), (3, 4), (4, 5), (5, 1)]);
    let limit = "max_area_mm2 = 20\n";
    let warning = value!(["loop 'x' crosses itself; check pad order"]);
    let too_large = ["loop 'x' area 50.0000 mm² exceeds 20 mm²"];
    for (name, pads) in [
        ("cross-pad", &["P1.1", "P2.1", "P3.1", "P4.1", "P5.1"][..]),
        ("cross-corner", &["P1.1", "P3.1", "P4.1", "P5.1"]),
    ] {
        let v = answer(name, &eight, &entry("x", pads, limit));
        let r = &v["results"][0];
        for way in ["placement", "routed"] {
            close(&r[way]["area_mm2"], 50.0, 1e-9);
            assert!(number(&r[way]["L_nH"]) > 0.0, "{name} {way}");
        }
        assert_eq!(v["warnings"], warning, "{name}");
        assert_eq!(messages(&v), too_large, "{name}");
    }
    // Only touches itself in the middle: two triangles.
    let touch = board(&[(1, 2), (2, 4), (4, 3), (3, 2), (2, 5), (5, 1)]);
    let pads = ["P1.1", "P2.1", "P4.1", "P3.1", "P2.1", "P5.1"];
    // To the middle and back the same way: half of the square.
    let back = board(&[(1, 2), (1, 4), (4, 3), (3, 1)]);
    let there_and_back = ["P1.1", "P2.1", "P1.1", "P4.1", "P3.1"];
    for (name, board, pads) in [
        ("cross-touch", touch, &pads[..]),
        ("cross-back", back, &there_and_back[..]),
    ] {
        let v = answer(name, &board, &entry("x", pads, ""));
        for way in ["placement", "routed"] {
            close(&v["results"][0][way]["area_mm2"], 50.0, 1e-9);
        }
        assert_eq!(v["warnings"], value!([]), "{name}");
    }
}

#[test]
fn groups_and_order_of_the_answer() {
    // Out to L1 and back over one track: no area.
    let config = entry("small", &["Q2.D", "L1.1", "Q1.S"], "")
        + &entry("large", &HOT, "")
        + &entry("limit", &HOT, "max_area_mm2 = 10\n")
        + "[[group]]\nname = \"g\"\nmembers = [\"small\"]\n";
    let names = |v: &Value| -> Vec<String> {
        let list = v["results"].as_array().expect("list");
        list.iter()
            .map(|r| r["name"].as_str().expect("name").to_owned())
            .collect()
    };
    let dir = Dir::new("loops-group");
    let mut o = options(&dir, dir.copy("buck_good.kicad_pcb"), &config);
    // Worst first: a finding, then the area.
    assert_eq!(names(&json(&o)), ["limit", "large", "small"]);
    o.group = Some("g".to_owned());
    assert_eq!(names(&json(&o)), ["small"]);
}

#[test]
fn options_belong_to_their_tool() {
    let check = |tool: &str, set: fn(&mut Options), want: &str| {
        let mut o = Options::new(tool, fixture("buck_good.kicad_pcb"));
        set(&mut o);
        let e = error(&o);
        assert_eq!(
            (e.to_string(), e.exit),
            (format!("error E0706: {want}"), EXIT_USAGE)
        );
    };
    let foreign = "--sim and --nets are options of the tool loops, not 'info'";
    check("info", |o| o.sim = Some("x.csv".into()), foreign);
    check("info", |o| o.nets = vec!["VIN".to_owned()], foreign);
    let set = |o: &mut Options| o.suggest = true;
    check("loops", set, "--suggest needs --nets <n1,n2,...>");
    let set = |o: &mut Options| o.nets = vec!["VIN".to_owned()];
    check("loops", set, "--nets needs --suggest");
}
