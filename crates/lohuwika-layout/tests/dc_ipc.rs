// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#068: `dc --ipc-check`, track widths against IPC-2221 (eval C1 to C5, C7, C8, C10).

#![allow(clippy::disallowed_methods)] // std maths only for independent reference values
mod common;

use common::{error, json, Dir};
use lohuwika_layout::{run, Options, EXIT_FINDINGS, EXIT_OK};
use serde_json::Value;

/// Four copper layers, `copper` in the stack-up (`None`: no stack-up), pads J1 at x = 5 and J2
/// at x = 45 on `layer` (2 mm square, y = 10), and `items` (tracks, vias).
fn board(layer: &str, copper: Option<f64>, items: &str) -> String {
    let stack = copper.map_or(String::new(), |t| {
        let of = |n: &str| format!("(layer \"{n}\" (type \"copper\") (thickness {t}))");
        let all: String = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].map(of).concat();
        format!("(setup (stackup {all}))")
    });
    let pad = |r: &str, x: f64| {
        format!(
            "(footprint \"t:{r}\" (layer \"F.Cu\") (at {x} 10) (property \"Reference\" \"{r}\")\n\
             (pad \"1\" smd rect (at 0 0) (size 2 2) (layers \"{layer}\") (net \"S\")))\n"
        )
    };
    format!(
        "(kicad_pcb (version 20260206) (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal) (2 \"B.Cu\" signal)\n\
         (25 \"Edge.Cuts\" user))\n{stack}\n{}{}{items}\n\
         (gr_rect (start 0 0) (end 50 20) (layer \"Edge.Cuts\")))\n",
        pad("J1", 5.0),
        pad("J2", 45.0)
    )
}

fn track(from: (f64, f64), to: (f64, f64), width: f64, layer: &str) -> String {
    format!(
        "(segment (start {} {}) (end {} {}) (width {width}) (layer \"{layer}\") (net \"S\"))\n",
        from.0, from.1, to.0, to.1
    )
}

fn straight(width: f64, layer: &str) -> String {
    track((5.0, 10.0), (45.0, 10.0), width, layer)
}

/// `dc --ipc-check --json` with 2 A from J1 to J2, grid 0.1 mm.
fn options(dir: &Dir, board: &str) -> Options {
    let b = dir.write("b.kicad_pcb", board);
    dir.write(
        "lohuwika-layout.toml",
        "[dc]\ngrid_mm = 0.1\n\n[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 2.0\n\n\
         [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n",
    );
    let mut o = Options::new("dc", b);
    o.json = true;
    o.ipc_check = Some(10.0);
    o
}

fn checked(v: &Value) -> &Vec<Value> {
    v["results"]["ipc_check"].as_array().expect("ipc_check")
}

fn num(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"))
}

/// Width in mm by the formula of the standard, with std maths.
fn by_hand(k: f64, current: f64, copper_mm: f64) -> f64 {
    let mil2 = (current / (k * 10f64.powf(0.44))).powf(1.0 / 0.725);
    mil2 * 0.0254 * 0.0254 / copper_mm
}

#[test]
fn c1_c2_c10_current_and_width_of_a_straight_track() {
    // Hand values for 2 A, 10 K, 35 um: 0.781 mm outside, 2.032 mm inside.
    assert!((by_hand(0.048, 2.0, 0.035) - 0.781).abs() < 0.001);
    assert!((by_hand(0.024, 2.0, 0.035) - 2.032).abs() < 0.001);
    for (layer, k, width, copper, ok) in [
        ("F.Cu", 0.048, 1.0, 0.035, true),
        ("B.Cu", 0.048, 3.0, 0.035, true),
        ("In1.Cu", 0.024, 1.0, 0.035, false),
        ("In2.Cu", 0.024, 1.0, 0.07, false),
        ("In2.Cu", 0.024, 1.1, 0.07, true),
    ] {
        let dir = Dir::new(&format!("ipc-c1-{layer}-{width}"));
        let o = options(&dir, &board(layer, Some(copper), &straight(width, layer)));
        let v = json(&o);
        let [c] = &checked(&v)[..] else { panic!("{v}") };
        assert!((num(c, "current_a") - 2.0).abs() < 0.002, "{c}");
        assert!(
            (num(c, "required_mm") - by_hand(k, 2.0, copper)).abs() < 0.005,
            "{c}"
        );
        assert_eq!(
            (num(c, "actual_mm"), num(c, "x_mm"), num(c, "y_mm")),
            (width, 25.0, 10.0)
        );
        assert_eq!(
            (&c["net"], &c["layer"], &c["ok"]),
            (&"S".into(), &layer.into(), &ok.into())
        );
        assert_eq!(
            v["findings"].as_array().map(Vec::len),
            Some(usize::from(!ok))
        );
        assert_eq!(v["warnings"], Value::Array(Vec::new()));
    }
}

#[test]
fn c3_c4_c5_narrow_track_is_a_finding_and_strict_exits_3() {
    let dir = Dir::new("ipc-c3");
    let mut o = options(&dir, &board("F.Cu", Some(0.035), &straight(0.2, "F.Cu")));
    let v = json(&o);
    let want = "track S F.Cu at (25.0000, 10.0000): 2.0000 A needs 0.7814 mm (IPC-2221, \
                ΔT 10 K), has 0.2000 mm";
    let f = &v["findings"][0];
    assert_eq!(
        (&f["kind"], &f["message"]),
        (&"ipc2221_width".into(), &want.into())
    );
    assert_eq!(checked(&v)[0]["ok"], Value::Bool(false));
    assert_eq!(run(&o).expect("run").exit, EXIT_OK);
    o.strict = true;
    assert_eq!(run(&o).expect("run").exit, EXIT_FINDINGS);
    // More temperature rise: the same track may carry more, no finding, exit 0.
    let mut wide = options(&dir, &board("F.Cu", Some(0.035), &straight(0.7, "F.Cu")));
    wide.strict = true;
    assert_eq!(run(&wide).expect("run").exit, EXIT_FINDINGS);
    wide.ipc_check = Some(20.0);
    assert_eq!(run(&wide).expect("run").exit, EXIT_OK);
}

#[test]
fn c7_delta_t_out_of_range_is_e0960() {
    let dir = Dir::new("ipc-c7");
    let mut o = options(&dir, &board("F.Cu", Some(0.035), &straight(1.0, "F.Cu")));
    for bad in [0.0, -1.0, 100.1, f64::NAN] {
        o.ipc_check = Some(bad);
        let e = error(&o);
        assert_eq!(
            e.to_string(),
            "error E0960: --delta-t must be in (0, 100] K"
        );
        assert_eq!(e.exit, 2);
    }
    o.ipc_check = Some(100.0);
    assert_eq!(checked(&json(&o)).len(), 1);
}

#[test]
fn c8_no_copper_thickness_gives_a_warning() {
    let dir = Dir::new("ipc-c8");
    let mut o = options(&dir, &board("F.Cu", None, &straight(1.0, "F.Cu")));
    let v = json(&o);
    let want = "no copper thickness in stack-up: 35 µm assumed";
    assert_eq!(v["warnings"], Value::Array(vec![want.into()]));
    assert!((num(&checked(&v)[0], "required_mm") - by_hand(0.048, 2.0, 0.035)).abs() < 0.005);
    // Without the check the answer of 036 stays as it was.
    o.ipc_check = None;
    let v = json(&o);
    assert_eq!(v["warnings"], Value::Array(Vec::new()));
    assert!(v["results"].get("ipc_check").is_none());
}

/// The cut loses no current: slanted tracks, an arc, and two branches that share the current.
#[test]
fn current_at_any_angle_and_in_branches() {
    let dir = Dir::new("ipc-angle");
    let f = "F.Cu";
    let up = track((5.0, 10.0), (18.0, 15.7), 1.0, f) + &track((18.0, 15.7), (45.0, 10.0), 1.0, f);
    let v = json(&options(&dir, &board(f, Some(0.035), &up)));
    assert_eq!(checked(&v).len(), 2);
    for c in checked(&v) {
        assert!((num(c, "current_a") - 2.0).abs() < 0.01, "{c}");
    }
    let arc = "(arc (start 5 10) (mid 25 17) (end 45 10) (width 1) (layer \"F.Cu\") (net \"S\"))";
    let v = json(&options(&dir, &board(f, Some(0.035), arc)));
    let c = &checked(&v)[0];
    assert!((num(c, "current_a") - 2.0).abs() < 0.01, "{c}");
    assert!((num(c, "y_mm") - 17.0).abs() < 0.01, "{c}");
    // Same length above and below: half the current each. 2 mm and 1 mm wide: two thirds.
    let branch = |y: f64, w: f64| {
        track((5.0, 10.0), (5.0, y), w, f)
            + &track((5.0, y), (45.0, y), w, f)
            + &track((45.0, y), (45.0, 10.0), w, f)
    };
    let both = |w: f64| {
        let b = board(f, Some(0.035), &(branch(4.0, 1.0) + &branch(16.0, w)));
        let v = json(&options(&dir, &b));
        let of = |y: f64| {
            let hit = checked(&v)
                .iter()
                .find(|c| num(c, "y_mm") == y && num(c, "x_mm") == 25.0);
            num(hit.expect("branch"), "current_a")
        };
        (of(4.0), of(16.0))
    };
    let (a, b) = both(1.0);
    assert!((a - 1.0).abs() < 0.01 && (b - 1.0).abs() < 0.01, "{a} {b}");
    let (a, b) = both(2.0);
    assert!(
        (a + b - 2.0).abs() < 0.01 && b > 1.9 * a && b < 2.1 * a,
        "{a} {b}"
    );
}

/// A via on the centre moves the cut; a track inside a pad has no place for one; copper
/// without a sink carries nothing and is not listed.
#[test]
fn pads_and_vias_on_the_track() {
    let dir = Dir::new("ipc-via");
    let items = straight(0.5, "F.Cu")
        + "(via (at 25 10) (size 1) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (net \"S\"))\n"
        + &track((4.5, 10.0), (5.5, 10.0), 0.5, "F.Cu")
        + &track((10.0, 3.0), (20.0, 3.0), 0.5, "F.Cu").replace("\"S\"", "\"X\"");
    let v = json(&options(&dir, &board("F.Cu", Some(0.035), &items)));
    let [c] = &checked(&v)[..] else { panic!("{v}") };
    assert!((num(c, "current_a") - 2.0).abs() < 0.002, "{c}");
    let off = (num(c, "x_mm") - 25.0).abs();
    assert!(off > 0.45 && off < 0.8, "{c}");
    let want = "1 tracks lie completely in pads, vias or areas; not checked";
    assert_eq!(v["warnings"], Value::Array(vec![want.into()]));
}

#[test]
fn other_tools_refuse_the_check() {
    let dir = Dir::new("ipc-tool");
    let mut o = options(&dir, &board("F.Cu", Some(0.035), &straight(1.0, "F.Cu")));
    for tool in ["info", "field"] {
        o.tool = tool.to_owned();
        let e = error(&o);
        let want = format!("error E0706: --ipc-check is an option of the tool dc, not '{tool}'");
        assert_eq!((e.to_string(), e.exit), (want, 2));
    }
}
