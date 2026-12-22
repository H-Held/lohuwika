// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#035: straight connections that cross or come too close (eval C1 to C3, C5 to C11).

#![allow(clippy::disallowed_methods)] // std maths only for independent reference values
mod common;

use common::{error, json, Dir};
use lohuwika_layout::{run, Options};
use serde_json::{json as value, Value};

/// Board with one pad per `(ref, x, y, net)` and extra items.
fn board(pads: &[(&str, f64, f64, &str)], items: &str) -> String {
    let pads: String = pads
        .iter()
        .map(|(r, x, y, net)| {
            format!(
                "(footprint \"t:P\" (layer \"F.Cu\") (at {x} {y}) (property \"Reference\" \"{r}\")\n\
                 (pad \"1\" smd rect (at 0 0) (size 0.1 0.1) (layers \"F.Cu\") (net \"{net}\")))\n"
            )
        })
        .collect();
    format!(
        "(kicad_pcb (version 20260206) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal))\n\
         {pads}{items})\n"
    )
}

const CROSS_X: [(&str, f64, f64, &str); 4] = [
    ("J1", 0.0, 0.0, "A"),
    ("J2", 10.0, 10.0, "A"),
    ("J3", 0.0, 10.0, "B"),
    ("J4", 10.0, 0.0, "B"),
];
/// The same parts, placed so that nothing crosses.
const CROSS_NONE: [(&str, f64, f64, &str); 4] = [
    ("J1", 0.0, 0.0, "A"),
    ("J2", 10.0, 0.0, "A"),
    ("J3", 0.0, 10.0, "B"),
    ("J4", 10.0, 10.0, "B"),
];
/// Two parallel sticks 0.3 mm apart.
const NEAR: [(&str, f64, f64, &str); 4] = [
    ("J1", 0.0, 0.0, "A"),
    ("J2", 10.0, 0.0, "A"),
    ("J3", 0.0, 0.3, "B"),
    ("J4", 10.0, 0.3, "B"),
];

fn options(dir: &Dir, board: &str, config: &str) -> Options {
    let b = dir.write("b.kicad_pcb", board);
    dir.write("lohuwika-layout.toml", config);
    let mut o = Options::new("crossings", b);
    o.json = true;
    o
}

/// The whole answer for `board` with `config`.
fn answer(name: &str, board: &str, config: &str) -> Value {
    json(&options(&Dir::new(&format!("cross-{name}")), board, config))
}

fn net<'a>(v: &'a Value, name: &str) -> &'a Value {
    let nets = v["results"]["nets"].as_array().expect("nets");
    nets.iter().find(|n| n["name"] == name).expect("net")
}

#[test]
fn c1_c2_crossing_sticks_are_counted_once() {
    let v = answer("c1", &board(&CROSS_X, ""), "");
    let r = &v["results"];
    assert_eq!(
        (&r["crossings"], &r["collisions"], &r["sticks"]),
        (&value!(1), &value!(0), &value!(2))
    );
    let w = &r["worst"][0];
    assert_eq!(w["name"], "A J1.1-J2.1 / B J3.1-J4.1");
    assert_eq!(
        (&w["kind"], &w["x_mm"], &w["y_mm"]),
        (&value!("crossing"), &value!(5.0), &value!(5.0))
    );
    assert_eq!(net(&v, "A")["crossings"], 1);
    let v = answer("c2", &board(&CROSS_NONE, ""), "");
    let r = &v["results"];
    assert_eq!(
        (&r["crossings"], &r["collisions"]),
        (&value!(0), &value!(0))
    );
    assert_eq!(
        (&r["worst"], &r["total_length_mm"]),
        (&value!([]), &value!(20.0))
    );
}

#[test]
fn c3_sticks_are_the_shortest_tree() {
    // Star: centre and three pads at 3, 4 and 5 mm. Tree by hand: 12 mm, 3 sticks.
    let star = [
        ("U1", 10.0, 10.0, "N"),
        ("R1", 13.0, 10.0, "N"),
        ("R2", 10.0, 14.0, "N"),
        ("R3", 5.0, 10.0, "N"),
        ("R9", 0.0, 0.0, "single"),
    ];
    let v = answer("c3", &board(&star, ""), "");
    let r = &v["results"];
    assert_eq!(
        (&r["sticks"], &r["total_length_mm"]),
        (&value!(3), &value!(12.0))
    );
    // A net with one pad has no stick and is no error.
    let one = net(&v, "single");
    assert_eq!((&one["pads"], &one["sticks"]), (&value!(1), &value!(0)));
    assert_eq!(v["warnings"], value!([]));
}

#[test]
fn c5_c6_collisions_depend_on_width_and_clearance() {
    let near = board(&NEAR, "");
    let v = answer("c5", &near, "");
    let r = &v["results"];
    assert_eq!(
        (&r["crossings"], &r["collisions"]),
        (&value!(0), &value!(1))
    );
    let w = &r["worst"][0];
    assert_eq!(
        (&w["kind"], &w["distance_mm"], &w["missing_mm"]),
        (&value!("collision"), &value!(0.3), &value!(0.15))
    );
    let thin = "[crossings]\ndefault_width_mm = 0.05\nclearance_mm = 0\n";
    assert_eq!(answer("c6", &near, thin)["results"]["collisions"], 0);
    // Exactly the needed distance is enough: 0.1 + 0.2 = 0.3 mm.
    let exact = "[crossings]\ndefault_width_mm = 0.1\nclearance_mm = 0.2\n";
    assert_eq!(answer("c6b", &near, exact)["results"]["collisions"], 0);
}

#[test]
fn c7_c8_width_from_the_current() {
    let class =
        |keys: &str| format!("[[crossings.class]]\nname = \"power\"\nnets = [\"A\"]\n{keys}\n");
    let width = |config: &str| {
        let v = answer("c7", &board(&CROSS_NONE, ""), config);
        assert_eq!(net(&v, "B")["width_mm"], 0.25);
        net(&v, "A")["width_mm"].as_f64().expect("width")
    };
    // IPC-2221, outer layer: 10 A, 10 K, 35 um.
    let mil2 = (10.0 / (0.048 * 10f64.powf(0.44))).powf(1.0 / 0.725);
    let hand = mil2 * 0.0254 * 0.0254 / 0.035;
    assert!((hand - 7.194).abs() < 0.01, "{hand}");
    assert!((width(&class("current_a = 10")) - hand).abs() < 0.01);
    // Both given: the larger one.
    assert!((width(&class("current_a = 10\nwidth_mm = 2")) - hand).abs() < 0.01);
    assert_eq!(width(&class("current_a = 1\nwidth_mm = 2")), 2.0);
    let thick = format!("[crossings]\ncopper_um = 70\n{}", class("current_a = 10"));
    assert!((width(&thick) - hand / 2.0).abs() < 0.01);
    let dir = Dir::new("cross-c8");
    for bad in ["0", "-1"] {
        let e = error(&options(
            &dir,
            &board(&CROSS_X, ""),
            &class(&format!("current_a = {bad}")),
        ));
        let want = "error E0730: current_a must be > 0 for net 'A'";
        assert_eq!((e.to_string().as_str(), e.exit), (want, 1));
    }
}

#[test]
fn c9_c10_pour_nets_and_listed_nets_are_left_out() {
    let mut pads = CROSS_X.to_vec();
    pads.iter_mut()
        .filter(|p| p.3 == "B")
        .for_each(|p| p.3 = "GND");
    let zone = "(zone (net \"GND\") (layer \"B.Cu\") (polygon (pts (xy 0 0) (xy 9 0) (xy 9 9))))";
    let v = answer("c9", &board(&pads, zone), "");
    let r = &v["results"];
    assert_eq!(
        (&r["excluded_nets"], &r["sticks"], &r["crossings"]),
        (&value!(["GND"]), &value!(1), &value!(0))
    );
    let v = answer("c10", &board(&pads, ""), "[crossings]\nexclude_nets = []\n");
    let r = &v["results"];
    assert_eq!(
        (&r["excluded_nets"], &r["sticks"], &r["crossings"]),
        (&value!([]), &value!(2), &value!(1))
    );
    let v = answer(
        "c10b",
        &board(&pads, ""),
        "[crossings]\nexclude_nets = [\"A\"]\n",
    );
    assert_eq!(v["results"]["excluded_nets"], value!(["A"]));
}

#[test]
fn c11_fewer_crossings_are_better() {
    let dir = Dir::new("cross-c11");
    let mut o = options(&dir, &board(&CROSS_X, ""), "");
    o.save_baseline = true;
    run(&o).expect("baseline");
    dir.write("b.kicad_pcb", &board(&CROSS_NONE, ""));
    o.save_baseline = false;
    o.compare = true;
    let r = json(&o)["results"].clone();
    for key in ["crossings", "total_length_mm"] {
        assert_eq!(r[key]["trend"], "better", "{key}: {}", r[key]);
    }
    assert_eq!(
        (&r["crossings"]["baseline"], &r["crossings"]["now"]),
        (&value!(1), &value!(0))
    );
    assert_eq!(r["collisions"]["trend"], "same");
}

/// Edge cases of the ticket: pads on one place, sticks on one line, 25 pairs in the list of 20.
#[test]
fn zero_length_overlap_and_the_list_of_the_worst() {
    let same = [
        ("J1", 0.0, 0.0, "A"),
        ("J2", 0.0, 0.0, "A"),
        ("J3", 5.0, 0.0, "A"),
    ];
    let v = answer("zero", &board(&same, ""), "");
    assert_eq!(v["results"]["sticks"], 1);
    assert_eq!(v["warnings"], value!(["zero-length stick in net 'A'"]));
    let line = [
        ("J1", 0.0, 0.0, "A"),
        ("J2", 10.0, 0.0, "A"),
        ("J3", 5.0, 0.0, "B"),
        ("J4", 15.0, 0.0, "B"),
    ];
    let v = answer("line", &board(&line, ""), "");
    assert_eq!(
        (&v["results"]["crossings"], &v["results"]["collisions"]),
        (&value!(1), &value!(0))
    );
    // 5 x 5 grid of nets: 25 crossings.
    let names: Vec<(String, String)> = (0..5).map(|k| (format!("H{k}"), format!("V{k}"))).collect();
    let refs: Vec<String> = (0..20).map(|k| format!("J{k}")).collect();
    let mut grid = Vec::new();
    for (k, (h, v)) in names.iter().enumerate() {
        let y = 2.0 * (k as f64 + 1.0);
        for (n, (a, b, net)) in [(0.0, y, h), (12.0, y, h), (y, 0.0, v), (y, 12.0, v)]
            .into_iter()
            .enumerate()
        {
            grid.push((refs[4 * k + n].as_str(), a, b, net.as_str()));
        }
    }
    let v = answer("grid", &board(&grid, ""), "");
    assert_eq!(v["results"]["crossings"], 25);
    assert_eq!(v["results"]["worst"].as_array().map(Vec::len), Some(20));
    assert_eq!(net(&v, "H0")["crossings"], 5);
}

#[test]
fn config_errors_name_file_and_line() {
    let dir = Dir::new("cross-config");
    let class = "[[crossings.class]]\nname = \"p\"\n";
    for (text, code, end) in [
        (
            "[crossings]\nwidth = 1\n".to_owned(),
            "E0702",
            ":2".to_owned(),
        ),
        (
            "[crossings]\nclearance_mm = -1\n".to_owned(),
            "E0705",
            ":2: clearance_mm must be a number >= 0".to_owned(),
        ),
        (
            "[crossings]\ndefault_width_mm = 0\n".to_owned(),
            "E0705",
            ":2: default_width_mm must be a number > 0".to_owned(),
        ),
        (
            format!("{class}width_mm = 1\n"),
            "E0705",
            ":1: crossings.class 'p' needs 'nets'".to_owned(),
        ),
        (
            format!("{class}nets = [\"A\"]\n"),
            "E0705",
            ":1: crossings.class 'p' needs 'width_mm' > 0 or 'current_a' > 0".to_owned(),
        ),
        (
            "[crossings]\nexclude_nets = [\"X\"]\n".to_owned(),
            "E0703",
            "unknown net 'X'".to_owned(),
        ),
        (
            format!("{class}nets = [\"Y\"]\nwidth_mm = 1\n"),
            "E0703",
            "unknown net 'Y'".to_owned(),
        ),
    ] {
        let e = error(&options(&dir, &board(&CROSS_X, ""), &text));
        assert_eq!((e.code, e.exit), (code, 1), "{e}");
        assert!(e.message.ends_with(&end), "{e}");
    }
}
