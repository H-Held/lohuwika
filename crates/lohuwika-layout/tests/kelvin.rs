// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#085: sense connection of current shunts (eval C1 to C25). Boards: `fixtures/README.md`.

mod common;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::{error, fixture, json, line, number, shunt_board, Dir, Segment};
use lohuwika_layout::{run, Options};
use serde_json::{json as value, Value};

const MEAS: &str = "meas = [\"U1.1\", \"U1.2\"]\n";

/// `[[kelvin]]` entry `k1` for R1 with `more` keys.
fn entry(more: &str) -> String {
    format!("[[kelvin]]\nname = \"k1\"\nshunt = \"R1\"\n{more}")
}

/// JSON run on `board` in `dir` with `config`.
fn options(dir: &Dir, board: PathBuf, config: &str) -> Options {
    dir.write("lohuwika-layout.toml", config);
    let mut o = Options::new("kelvin", board);
    o.json = true;
    o
}

/// Answer for the fixture `kelvin_<name>`; the board file stays as it is.
fn answer(name: &str, config: &str) -> Value {
    // Tests run at the same time: every call has its own folder.
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let dir = Dir::new(&format!("kelvin-{name}-{n}"));
    let board = dir.copy(&format!("kelvin_{name}.kicad_pcb"));
    let before = std::fs::read(&board).expect("board");
    let v = json(&options(&dir, board.clone(), config));
    assert_eq!(std::fs::read(&board).expect("board"), before);
    v
}

/// Answer for the text of a changed board.
fn changed(name: &str, text: &str, config: &str) -> Value {
    let dir = Dir::new(&format!("kelvin-{name}"));
    let board = dir.write("b.kicad_pcb", text);
    json(&options(&dir, board, config))
}

fn good() -> String {
    std::fs::read_to_string(fixture("kelvin_good.kicad_pcb")).expect("fixture")
}

/// `text` without the top level items that start with `head`.
fn without(text: &str, head: &str) -> String {
    let mut out = String::new();
    let mut skip = false;
    for l in text.lines() {
        if l.starts_with("  (") {
            skip = l.starts_with(&format!("  ({head}"));
        }
        if !skip || l == ")" {
            out += l;
            out.push('\n');
        }
    }
    out
}

/// `kind`: `message` of every finding.
fn findings(v: &Value) -> Vec<String> {
    let text = |f: &Value, k: &str| f[k].as_str().expect("text").to_owned();
    let list = v["findings"].as_array().expect("findings");
    list.iter()
        .map(|f| format!("{}: {}", text(f, "kind"), text(f, "message")))
        .collect()
}

fn kinds(v: &Value) -> Vec<String> {
    let kind = |f: String| f.split(':').next().expect("kind").to_owned();
    findings(v).into_iter().map(kind).collect()
}

#[test]
fn c1_c4_c6_c9_a_good_connection_has_no_finding() {
    let v = answer("good", &entry(MEAS));
    let r = &v["results"][0];
    assert_eq!(findings(&v), Vec::<String>::new());
    assert_eq!((&r["ok"], &v["warnings"]), (&value!(true), &value!([])));
    for (k, pad, x) in [(0, "1", 27.55), (1, "2", 32.45)] {
        let t = &r["taps"][k];
        assert_eq!(t["pad"], pad);
        assert_eq!((&t["x_mm"], &t["y_mm"]), (&value!(x), &value!(20.0)));
        assert!(number(&t["offset_pct"]) <= 1.0 && number(&t["depth_mm"]) <= 0.5);
    }
    let p = &r["pair"];
    assert!((number(&p["gap_mm"]) - 0.772).abs() <= 0.05, "{p}");
    assert!(number(&p["diff_mm"]) <= 0.1);
    // 6 mm parallel at 0.5 mm.
    assert_eq!(p["area_mm2"], 3.0);
}

#[test]
fn c2_a_tap_on_the_outer_edge_is_found() {
    let v = answer("outer", &entry(""));
    assert_eq!(
        findings(&v),
        [
            "kelvin_tap_position: shunt R1 pad 2: tap 0.0000 % off the inner edge middle, \
          1.3000 mm inside (limit 15.0000 %, 0.5000 mm)"
        ]
    );
    assert!(number(&v["results"][0]["taps"][1]["depth_mm"]) > 1.0);
}

#[test]
fn c3_c5_a_tap_beside_the_middle_is_found() {
    let v = answer("offset", &entry(""));
    assert_eq!(
        findings(&v),
        [
            "kelvin_tap_position: shunt R1 pad 1: tap 35.2941 % off the inner edge middle, \
             0.1000 mm inside (limit 15.0000 %, 0.5000 mm)",
            "kelvin_asymmetric: shunt R1: taps not symmetric (35.2941 % / 0.0000 %)",
        ]
    );
    assert_eq!(v["results"][0]["ok"], false);
    // A wide limit from the config accepts it.
    let v = answer("offset", &entry("center_tol = 0.4\n"));
    assert_eq!(findings(&v), Vec::<String>::new());
}

/// Both taps 20 % off: on the same side they are symmetric, on two sides not.
#[test]
fn c5_symmetry_looks_at_the_side() {
    // Net tie k at another height; y grows downwards.
    let moved = |tie: &str, dy: f64| {
        good().replace(
            &format!("(at {tie}"),
            &format!("(at {} {:.6}", &tie[..9], 20.0 + dy),
        )
    };
    let two = |a: f64, b: f64| {
        let first = moved("27.550000 20.000000", a);
        first.replace(
            "(at 32.450000 20.000000",
            &format!("(at 32.450000 {:.6}", 20.0 + b),
        )
    };
    let same = changed("same", &two(0.68, 0.68), &entry(""));
    assert_eq!(kinds(&same), ["kelvin_tap_position"; 2]);
    let other = changed("other", &two(0.68, -0.68), &entry(""));
    let text = findings(&other);
    assert_eq!(text.len(), 3);
    assert_eq!(
        text[2],
        "kelvin_asymmetric: shunt R1: taps not symmetric (-20.0000 % / 20.0000 %)"
    );
}

#[test]
fn c7_c22_the_limits_of_the_pair() {
    let v = answer("wide", &entry(MEAS));
    let text = findings(&v);
    assert_eq!(
        kinds(&v),
        ["kelvin_pair_gap", "kelvin_pair_length", "kelvin_pair_area"]
    );
    assert_eq!(
        text[1],
        "kelvin_pair_length: shunt R1: sense pair length difference 5.0000 mm exceeds 2.0000 mm"
    );
    assert!(number(&v["results"][0]["pair"]["gap_mm"]) > 1.0);
    // Limits from the config.
    let v = answer("good", &entry(&format!("{MEAS}max_gap_mm = 0.5\n")));
    assert_eq!(kinds(&v), ["kelvin_pair_gap"]);
    assert!(findings(&v)[0].ends_with(" mm exceeds 0.5000 mm"));
    let wide = "max_gap_mm = 9\nmax_length_diff_mm = 9\nmax_pair_area_mm2 = 99\n";
    let v = answer("wide", &entry(&format!("{MEAS}{wide}")));
    assert_eq!(findings(&v), Vec::<String>::new());
}

#[test]
fn c8_without_meas_pads_the_pair_is_not_checked() {
    let v = answer("good", &entry(""));
    let text = "shunt R1: no meas pads; sense pair not checked";
    assert_eq!(v["warnings"], value!([text]));
    assert_eq!(v["results"][0]["pair"], Value::Null);
    // The same with an open sense track.
    let open = without(&good(), "segment (start 30.250000 20.000000");
    let v = changed("open", &open, &entry(MEAS));
    let text = "shunt R1: no track to meas pad U1.2; sense pair not checked";
    assert_eq!(v["warnings"], value!([text]));
}

#[test]
fn c10_a_sense_pad_on_the_current_track_is_found() {
    let sense = "sense = [\"U1.1\", \"U1.2\"]\n";
    for keys in [MEAS, sense] {
        let v = answer("shared", &entry(keys));
        assert_eq!(
            findings(&v),
            [
                "kelvin_shared_net: shunt R1: sense pad U1.1 is on current net VBUS; tap position \
              unknown, use a net tie or a 4-terminal shunt"
            ]
        );
        // Input 2 has its own track that ends in the shunt pad.
        let taps = &v["results"][0]["taps"];
        assert_eq!(
            (&taps[0]["x_mm"], &taps[1]["x_mm"]),
            (&Value::Null, &value!(32.45))
        );
    }
    // A zone over the own track of input 2 carries current too.
    let text = std::fs::read_to_string(fixture("kelvin_shared.kicad_pcb")).expect("fixture");
    let zone = "  (zone (net \"VOUT\") (layer \"F.Cu\") (polygon (pts (xy 30 22) (xy 31 22) \
                (xy 31 27) (xy 30 27))))\n)\n";
    let end = text.rfind(')').expect("end");
    let v = changed("zone", &format!("{}{zone}", &text[..end]), &entry(MEAS));
    assert_eq!(kinds(&v), ["kelvin_shared_net"; 2]);
}

#[test]
fn c11_the_sense_pads_of_a_4_terminal_shunt_are_the_taps() {
    // From the nets of the measuring part, or without it from the pad size.
    for (keys, pair) in [(MEAS, true), ("", false)] {
        let v = answer("4t", &entry(keys));
        let r = &v["results"][0];
        assert_eq!(findings(&v), Vec::<String>::new());
        let pads = [&r["taps"][0]["pad"], &r["taps"][1]["pad"]];
        assert_eq!(pads, ["2", "3"]);
        assert_eq!(r["taps"][0]["offset_pct"], Value::Null);
        assert_eq!(r["pair"].is_object(), pair);
    }
    // Four equal pads and no hint: no guess.
    let text = std::fs::read_to_string(fixture("kelvin_4t.kicad_pcb")).expect("fixture");
    let v = changed(
        "4t-equal",
        &text.replace("(size 0.6 0.6)", "(size 1.4 3.4)"),
        &entry(""),
    );
    assert_eq!(
        findings(&v),
        ["kelvin_no_tap: shunt R1 pad 1, 2, 3, 4: no sense tap found"]
    );
}

#[test]
fn c12_c13_suggestions_for_the_config() {
    let dir = Dir::new("kelvin-suggest");
    let board = dir.copy("kelvin_good.kicad_pcb");
    let mut o = Options::new("kelvin", &board);
    o.suggest = true;
    let text = run(&o).expect("suggest").stdout;
    assert_eq!(
        text,
        "# value 5m, nets VBUS, VOUT\n[[kelvin]]\nname = \"R1\"\nshunt = \"R1\"\n\
         sense = [\"NT1.2\", \"NT2.2\"]\n"
    );
    // It is a valid config.
    let v = json(&options(&dir, board.clone(), &text));
    assert_eq!(v["results"][0]["ok"], true);
    o.json = true;
    let row = &json(&o)["results"][0];
    assert_eq!(
        (&row["shunt"], &row["toml"]),
        (&value!("R1"), &value!(text))
    );
    // 10 ohm is no shunt.
    let ten = good().replace("\"Value\" \"5m\"", "\"Value\" \"10\"");
    o.board = dir.write("ten.kicad_pcb", &ten);
    o.json = false;
    assert_eq!(
        run(&o).expect("suggest").stdout,
        "# no current shunt found\n"
    );
    // Options that do not fit.
    o.compare = true;
    let e = error(&o);
    let text = "error E0706: --suggest does not work with --compare or --save-baseline";
    assert_eq!((e.to_string().as_str(), e.exit), (text, 2));
    o.tool = "info".to_owned();
    let e = error(&o);
    // TC-033-2: the tool `loops` has the option too (LoHuWiKa#033).
    let text = "error E0706: --suggest is an option of the tools kelvin and loops, not 'info'";
    assert_eq!((e.to_string().as_str(), e.exit), (text, 2));
}

#[test]
fn c14_c24_the_answer_is_stable_and_has_the_documented_keys() {
    let dir = Dir::new("kelvin-keys");
    let board = dir.copy("kelvin_good.kicad_pcb");
    let mut o = options(&dir, board, &entry(MEAS));
    let first = run(&o).expect("run");
    assert_eq!((first.exit, &first), (0, &run(&o).expect("run")));
    let v = json(&o);
    let keys =
        |v: &Value| -> Vec<String> { v.as_object().expect("object").keys().cloned().collect() };
    let r = &v["results"][0];
    assert_eq!(keys(r), ["name", "ok", "pair", "shunt", "taps"]);
    assert_eq!(
        keys(&r["taps"][0]),
        ["depth_mm", "offset_pct", "pad", "x_mm", "y_mm"]
    );
    assert_eq!(
        keys(&r["pair"]),
        ["area_mm2", "diff_mm", "gap_mm", "len1_mm", "len2_mm"]
    );
    o.json = false;
    let text = run(&o).expect("run").stdout;
    assert!(text.contains("results:\n  - k1\n    name: k1\n"), "{text}");
}

#[test]
fn c15_c16_compare_with_a_baseline() {
    let dir = Dir::new("kelvin-compare");
    for (base, now, trend) in [("outer", "good", "better"), ("good", "outer", "worse")] {
        let text = |n: &str| {
            std::fs::read_to_string(fixture(&format!("kelvin_{n}.kicad_pcb"))).expect("fixture")
        };
        let board = dir.write("b.kicad_pcb", &text(base));
        let mut o = options(&dir, board, &entry(MEAS));
        o.save_baseline = true;
        run(&o).expect("baseline");
        dir.write("b.kicad_pcb", &text(now));
        o.save_baseline = false;
        o.compare = true;
        let v = json(&o);
        let r = &v["results"][0];
        assert_eq!(r["taps"][1]["depth_mm"]["trend"], trend);
        for key in ["gap_mm", "diff_mm", "area_mm2"] {
            assert_eq!(r["pair"][key]["trend"], trend, "{key}");
        }
    }
}

#[test]
fn c17_c18_c23_wrong_entries() {
    let dir = Dir::new("kelvin-wrong");
    let pads: String = (1..=3)
        .map(|n| format!("(pad \"{n}\" smd rect (at {n} 0) (size 0.5 0.5) (layers \"F.Cu\"))"))
        .collect();
    let q1 = format!(
        "(footprint \"own:Q\" (layer \"F.Cu\") (at 15 30) (property \"Reference\" \"Q1\") {pads})\n)\n"
    );
    let text = good();
    let board = dir.write(
        "b.kicad_pcb",
        &format!("{}{q1}", &text[..text.rfind(')').expect("end")]),
    );
    let kelvin = |keys: &str| format!("[[kelvin]]\nname = \"k1\"\n{keys}");
    let config = dir.path().join("lohuwika-layout.toml");
    let config = config.display();
    for (keys, want) in [
        (
            "shunt = \"Q1\"",
            "error E0740: kelvin 'k1': shunt Q1 has 3 pads; need 2 or 4".to_owned(),
        ),
        (
            "shunt = \"R1\"\nsense = [\"NT1.2\"]",
            "error E0741: kelvin 'k1': sense needs exactly 2 pads".to_owned(),
        ),
        (
            "shunt = \"R1\"\nmeas = [\"U1.1\", \"U1.2\", \"U1.3\"]",
            "error E0741: kelvin 'k1': meas needs exactly 2 pads".to_owned(),
        ),
        (
            "shunt = \"R99\"",
            "error E0703: unknown ref 'R99'".to_owned(),
        ),
        (
            "shunt = \"R1\"\nmeas = [\"U1.1\", \"U1.99\"]",
            "error E0703: unknown pad 'U1.99'".to_owned(),
        ),
        (
            "shunt = \"R1\"\ncenter_tol = 0",
            format!("error E0705: invalid config {config}:4: center_tol must be a number > 0"),
        ),
        (
            "shunt = \"R1\"\nmax_gap = 1",
            format!("error E0702: unknown key 'max_gap' in {config}:4"),
        ),
        (
            "",
            format!("error E0705: invalid config {config}:1: 'shunt' missing"),
        ),
    ] {
        let e = error(&options(&dir, board.clone(), &kelvin(keys)));
        assert_eq!((e.to_string(), e.exit), (want, 1));
    }
}

#[test]
fn c19_a_turned_shunt_gives_the_same_answer() {
    let (a, b) = (
        answer("good", &entry(MEAS)),
        answer("rotated", &entry(MEAS)),
    );
    assert_eq!(findings(&b), Vec::<String>::new());
    let (a, b) = (&a["results"][0], &b["results"][0]);
    for k in 0..2 {
        for (key, tol) in [("offset_pct", 0.5), ("depth_mm", 1e-3)] {
            let d = number(&a["taps"][k][key]) - number(&b["taps"][k][key]);
            assert!(d.abs() < tol, "{key} {d}");
        }
    }
    assert!((number(&a["pair"]["gap_mm"]) - number(&b["pair"]["gap_mm"])).abs() < 1e-3);
}

#[test]
fn c25_a_shunt_without_a_tap_does_not_stop_the_others() {
    // R1 without net ties and sense tracks, R2 as before.
    let part = |text: &str, r: &str| text.replace("\"R1\"", &format!("\"{r}\""));
    let bare = without(&good(), "footprint \"own:NetTie");
    let bare = without(&bare, "segment (start 27.950000");
    let bare = without(&bare, "segment (start 32.050000");
    let sense = "sense = [\"U1.1\", \"U1.2\"]\n";
    let v = changed("no-tap", &bare, &entry(sense));
    assert_eq!(
        findings(&v),
        [
            "kelvin_no_tap: shunt R1 pad 1: no sense tap found",
            "kelvin_no_tap: shunt R1 pad 2: no sense tap found",
        ]
    );
    // A second shunt with a tap of its own: the worst first, both in the answer.
    let start = good().find("  (footprint").expect("part");
    let more = good()[start..]
        .replace("(at ", "(at 1")
        .replace("(start ", "(start 1")
        .replace("(end ", "(end 1")
        .replace("\"NT", "\"NX")
        .replace("\"U1", "\"U2")
        .replace("\"SENSE", "\"SENSE2");
    // Pad positions inside the parts are not on the board: undo the shift there.
    let more = more.replace("rect (at 1", "rect (at ");
    let text = format!(
        "{}{}",
        &bare[..bare.rfind(')').expect("end")],
        part(&more, "R2")
    );
    let two = format!(
        "[[kelvin]]\nname = \"k2\"\nshunt = \"R2\"\n{}",
        entry(sense)
    );
    let v = changed("two", &text, &two);
    let names = [&v["results"][0]["name"], &v["results"][1]["name"]];
    assert_eq!(names, ["k1", "k2"]);
    assert_eq!(v["results"][1]["ok"], true, "{v}");
}

#[test]
fn groups_and_boards_without_entries() {
    let none = value!(["no kelvin entries in config; try --suggest"]);
    let v = answer("good", "");
    assert_eq!((&v["warnings"], &v["results"]), (&none, &value!([])));
    let dir = Dir::new("kelvin-group");
    let board = dir.copy("kelvin_good.kicad_pcb");
    let config = format!(
        "{}[[kelvin]]\nname = \"k2\"\nshunt = \"R1\"\n[[group]]\nname = \"g\"\nmembers = [\"k2\"]\n",
        entry("")
    );
    let mut o = options(&dir, board, &config);
    o.group = Some("g".to_owned());
    let v = json(&o);
    assert_eq!(v["results"].as_array().map(Vec::len), Some(1));
    assert_eq!(v["results"][0]["name"], "k2");
    o.group = Some("h".to_owned());
    assert_eq!(error(&o).to_string(), "error E0703: unknown group 'h'");
}

/// The good board without net ties: tracks of the current nets lead from the shunt pads to the
/// measuring part. `item`: a piece from x to x (mm from the middle of the shunt) with a net.
fn own_tracks(item: &dyn Fn(f64, f64, &str) -> String, inside: &[f64], load: bool) -> String {
    let mut text = without(&good(), "footprint \"own:NetTie");
    text = text
        .lines()
        .filter(|l| !(l.starts_with("  (segment") && (!load || l.contains("\"SENSE_"))))
        .map(|l| format!("{l}\n"))
        .collect();
    text = text.replace("\"SENSE_P\"", "\"VBUS\"");
    text = text.replace("\"SENSE_N\"", "\"VOUT\"");
    let mut tracks = String::new();
    for (side, net) in [(-1.0, "VBUS"), (1.0, "VOUT")] {
        // From inside of the pad to the middle, then to the measuring part.
        let mut x = inside.to_vec();
        x.push(0.25);
        for w in x.windows(2) {
            tracks += &item(side * w[0], side * w[1], net);
        }
        let x = 30.0 + side * 0.25;
        tracks += &format!(
            "  (segment (start {x} 20) (end {x} 26) (width 0.25) (layer \"F.Cu\") (net \"{net}\"))\n"
        );
    }
    let end = text.rfind(')').expect("end");
    text.insert_str(end, &tracks);
    text
}

fn segment(a: f64, b: f64, net: &str) -> String {
    let (a, b) = (30.0 + a, 30.0 + b);
    format!(
        "  (segment (start {a} 20) (end {b} 20) (width 0.25) (layer \"F.Cu\") (net \"{net}\"))\n"
    )
}

/// Nearly straight.
fn arc(a: f64, b: f64, net: &str) -> String {
    let (a, b) = (30.0 + a, 30.0 + b);
    let mid = (a + b) / 2.0;
    format!(
        "  (arc (start {a} 20) (mid {mid} 20.02) (end {b} 20) (width 0.25) (layer \"F.Cu\") \
         (net \"{net}\"))\n"
    )
}

fn depths(v: &Value) -> [f64; 2] {
    [0, 1].map(|k| number(&v["results"][0]["taps"][k]["depth_mm"]))
}

/// LoHuWiKa#258 C1: the end of the track counts, not its first corner on the pad. The inner edge
/// of the pads is 2.35 mm from the middle.
#[test]
fn a_track_that_ends_too_deep_is_found_with_corners_and_arcs() {
    type Item = fn(f64, f64, &str) -> String;
    let cases: [(&str, Item, &[f64]); 3] = [
        ("one", segment, &[2.95]),
        ("two", segment, &[2.95, 2.45]),
        ("arc", arc, &[2.95]),
    ];
    for load in [true, false] {
        for (name, item, inside) in cases {
            let text = own_tracks(&item, inside, load);
            let v = changed(&format!("deep-{name}-{load}"), &text, &entry(MEAS));
            for d in depths(&v) {
                assert!((d - 0.6).abs() < 1e-3, "{name} {load}: {d}");
            }
            let found = kinds(&v);
            let taps = found.iter().filter(|k| *k == "kelvin_tap_position");
            assert_eq!(taps.count(), 2, "{name} {load}: {found:?}");
        }
        // The same corner in a track that ends 0.4 mm inside is fine.
        let text = own_tracks(&segment, &[2.75, 2.45], load);
        let v = changed(&format!("deep-ok-{load}"), &text, &entry(MEAS));
        assert!(!kinds(&v).contains(&"kelvin_tap_position".to_owned()));
        assert!(depths(&v).iter().all(|d| (d - 0.4).abs() < 1e-3), "{v}");
    }
}

/// LoHuWiKa#269: into how many pieces a track is cut does not change the tap. The sense track comes
/// from the middle, the load track goes to the terminal 12 mm away. Pads: 2.35 to 3.75 mm.
#[test]
fn a_track_in_several_pieces_has_the_same_tap() {
    // Pieces of the load: from, to (mm from the middle of the shunt, mm down), width.
    type Load<'a> = &'a [((f64, f64), (f64, f64), f64)];
    let (tap, deep, end) = ((2.45, 0.0), (2.95, 0.0), (12.0, 0.0));
    let (mid, down, up) = ((3.2, 0.0), (3.2, 9.0), (3.2, -9.0));
    let cases: [(&str, &[f64], Load<'_>, f64); 15] = [
        ("one", &[2.45], &[(tap, end, 1.5)], 0.1),
        ("two", &[2.45], &[(tap, mid, 1.5), (mid, end, 1.5)], 0.1),
        ("back", &[2.45], &[(mid, tap, 1.5), (end, mid, 1.5)], 0.1),
        ("widths", &[2.45], &[(tap, mid, 1.0), (mid, end, 1.5)], 0.1),
        ("bent", &[2.45], &[(tap, mid, 1.5), (mid, down, 1.5)], 0.1),
        (
            "fork",
            &[2.45],
            &[(tap, mid, 1.5), (mid, down, 1.5), (mid, up, 1.5)],
            0.1,
        ),
        // The sense track goes on below the load track.
        ("over", &[2.95], &[(tap, end, 1.5)], 0.6),
        ("over-cut", &[2.95, 2.45], &[(tap, end, 1.5)], 0.6),
        (
            "over-two",
            &[2.95, 2.45],
            &[(tap, mid, 1.5), (mid, end, 1.5)],
            0.6,
        ),
        // Too deep stays a finding.
        ("deep", &[2.95], &[(deep, end, 1.5)], 0.6),
        (
            "deep-two",
            &[2.95],
            &[(deep, mid, 1.5), (mid, end, 1.5)],
            0.6,
        ),
        // One width: a track through the pad, its place next to the centre counts.
        ("through", &[12.0], &[], 0.7),
        ("through-two", &[2.45], &[(tap, end, 0.25)], 0.7),
        (
            "through-three",
            &[2.45],
            &[(tap, mid, 0.25), (mid, end, 0.25)],
            0.7,
        ),
        // Nothing leaves the pad: all of it is the sense track.
        ("wide-end", &[2.45], &[(tap, mid, 1.5)], 0.85),
    ];
    for (name, sense, load, want) in cases {
        let mut text = own_tracks(&segment, sense, false);
        let mut tracks = String::new();
        for (side, net) in [(-1.0, "VBUS"), (1.0, "VOUT")] {
            for ((x, y), (u, v), width) in load {
                let (x, u) = (30.0 + side * x, 30.0 + side * u);
                let (y, v) = (20.0 + y, 20.0 + v);
                tracks += &format!(
                    "  (segment (start {x} {y}) (end {u} {v}) (width {width}) (layer \"F.Cu\") \
                     (net \"{net}\"))\n"
                );
            }
        }
        text.insert_str(text.rfind(')').expect("end"), &tracks);
        let v = changed(&format!("cut-{name}"), &text, &entry(MEAS));
        for d in depths(&v) {
            assert!((d - want).abs() < 1e-3, "{name}: {d}");
        }
        let found = kinds(&v);
        let taps = found.iter().filter(|k| *k == "kelvin_tap_position");
        assert_eq!(taps.count(), if want > 0.5 { 2 } else { 0 }, "{name}");
    }
}

/// LoHuWiKa#258 C2: a shunt with plated holes, sense tracks on the front or the back.
#[test]
fn the_layer_of_the_track_does_not_change_the_tap_of_a_hole() {
    let front = own_tracks(&segment, &[2.45], true)
        .replace(" smd rect", " thru_hole rect")
        .replace(
            "(layers \"F.Cu\" \"F.Mask\" \"F.Paste\")",
            "(drill 0.3) (layers \"*.Cu\" \"*.Mask\")",
        );
    let thin = "(width 0.25) (layer \"F.Cu\")";
    assert!(front.contains(thin));
    let back = front.replace(thin, "(width 0.25) (layer \"B.Cu\")");
    for (name, text) in [("front", front), ("back", back)] {
        let v = changed(&format!("hole-{name}"), &text, &entry(MEAS));
        assert_eq!(findings(&v), Vec::<String>::new(), "{name}");
        assert!(depths(&v).iter().all(|d| (d - 0.1).abs() < 1e-3), "{v}");
    }
}

/// LoHuWiKa#258 C3: two net ties on one pad and none on the other measure nothing.
#[test]
fn no_suggestion_with_both_net_ties_on_one_pad() {
    let dir = Dir::new("kelvin-suggest-one-pad");
    // NT2 beside NT1 on pad 1, on its net.
    let text = good();
    let start = text
        .find("\"own:NetTie-2_0.2mm\" (layer \"F.Cu\") (at 32.45")
        .expect("NT2");
    let end = start + text[start..].find("\n  )\n").expect("end of NT2");
    let moved = text[start..end]
        .replace("(at 32.450000 20.000000 180)", "(at 27.550000 21.000000 0)")
        .replace(" 180)", " 0)")
        .replace("\"VOUT\"", "\"VBUS\"");
    let text = format!("{}{moved}{}", &text[..start], &text[end..]);
    let mut o = Options::new("kelvin", dir.write("b.kicad_pcb", &text));
    o.suggest = true;
    assert_eq!(
        run(&o).expect("suggest").stdout,
        "# value 5m, nets VBUS, VOUT\n[[kelvin]]\nname = \"R1\"\nshunt = \"R1\"\n\
         # sense needs a net tie on each shunt pad, one pad has \"NT1.2\", \"NT2.2\"\n"
    );
}

/// Repeatable random numbers.
struct Random(u64);

impl Random {
    /// From `from` to `to`.
    fn next(&mut self, from: f64, to: f64) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1);
        from + (to - from) * ((self.0 >> 33) as f64 / (1_u64 << 31) as f64)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next(0.0, n as f64) as usize).min(n - 1)
    }
}

/// The same tracks in more pieces, in another order and direction. A cut is rounded to 1 nm as KiCad
/// does; every second one is close to an end.
fn cut(tracks: &[Segment], cuts: usize, random: &mut Random) -> Vec<Segment> {
    let nm = |v: f64| (v * 1e6).round() / 1e6;
    let mut out = tracks.to_vec();
    for k in 0..cuts {
        let i = random.below(out.len());
        let (a, b, width, net) = out[i];
        let length = ((b.0 - a.0) * (b.0 - a.0) + (b.1 - a.1) * (b.1 - a.1)).sqrt();
        let near = if k % 2 == 0 { 0.02 / length } else { 0.95 };
        let t = random.next(0.05, 0.95).min(1.0) * near.min(1.0);
        let at = (nm(a.0 + t * (b.0 - a.0)), nm(a.1 + t * (b.1 - a.1)));
        out[i] = (a, at, width, net);
        out.push((at, b, width, net));
    }
    for k in (1..out.len()).rev() {
        out.swap(k, random.below(k + 1));
    }
    for t in &mut out {
        if random.below(2) == 1 {
            (t.0, t.1) = (t.1, t.0);
        }
    }
    out
}

/// Track of the load of both sides, 3 mm wide.
fn loads() -> Vec<Segment> {
    let mut t = line(&[(18.0, 20.0), (26.95, 20.0)], 3.0, "A");
    t.extend(line(&[(42.0, 20.0), (33.05, 20.0)], 3.0, "B"));
    t
}

/// LoHuWiKa#284: a sense track that turns back on the shunt pad, with a cut 5 um behind the corner. The
/// cut lies on both arms of the corner.
#[test]
fn a_cut_next_to_a_sharp_corner_does_not_move_the_tap() {
    let mut tracks = loads();
    let a = [(29.65, 28.0), (29.65, 23.95), (28.2, 23.95), (27.15, 19.4)];
    let b = [(30.35, 28.0), (30.35, 22.9), (32.1, 22.9), (33.55, 19.35)];
    tracks.extend(line(&a, 0.5, "A"));
    tracks.extend(line(&b, 0.5, "B"));
    let mut whole = tracks.clone();
    whole.extend(line(&[b[3], (33.5, 19.45)], 0.5, "B"));
    let near = (33.547713, 19.354573);
    tracks.extend(line(&[b[3], near], 0.5, "B"));
    tracks.extend(line(&[(33.5, 19.45), near], 0.5, "B"));
    for (name, tracks) in [("whole", whole), ("cut", tracks)] {
        let text = shunt_board(29.65, 28.0, &tracks);
        let v = changed(&format!("sharp-{name}"), &text, &entry(MEAS));
        let tap = &v["results"][0]["taps"][1];
        assert_eq!(
            (&tap["x_mm"], &tap["y_mm"]),
            (&value!(33.5), &value!(19.45))
        );
        assert_eq!(tap["offset_pct"], 16.1765, "{name}");
    }
}

mod speed_medium {
    use super::*;

    /// LoHuWiKa#284: random sense tracks with one to four places on the shunt pad, each in one piece and
    /// with three cuts: the whole answer is the same.
    #[test]
    fn random_cuts_do_not_change_the_answer() {
        let mut random = Random(284);
        let mut taps = 0;
        for n in 0..400 {
            let mut tracks = loads();
            for (side, net) in [(-1.0, "A"), (1.0, "B")] {
                let step = |v: f64| (v * 20.0).round() / 20.0;
                let (x, y) = (step(random.next(1.8, 4.0)), step(random.next(22.5, 25.0)));
                let mut places = vec![(0.35, 28.0), (0.35, y), (x, y)];
                for _ in 0..=random.below(4) {
                    let at = (random.next(2.4, 3.7), random.next(18.35, 21.65));
                    places.push((step(at.0), step(at.1)));
                }
                places.dedup();
                let places: Vec<_> = places.iter().map(|p| (30.0 + side * p.0, p.1)).collect();
                tracks.extend(line(&places, 0.5, net));
            }
            let answer = |name: &str, tracks: &[Segment]| {
                let text = shunt_board(29.65, 28.0, tracks);
                let v = changed(&format!("random-{n}-{name}"), &text, &entry(MEAS));
                [
                    v["results"].clone(),
                    v["findings"].clone(),
                    v["warnings"].clone(),
                ]
            };
            let whole = answer("whole", &tracks);
            taps += usize::from(whole[0][0]["pair"].is_object());
            let pieces = cut(&tracks, 3, &mut random);
            assert_eq!(answer("cut", &pieces), whole, "{n}: {pieces:?}");
        }
        // Nearly all have a tap on both sides.
        assert!(taps > 350, "{taps}");
    }
}
