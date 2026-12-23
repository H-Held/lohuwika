// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#086: sense errors of `kelvin --dc` (eval C1 to C12). Boards: `fixtures/README.md`.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::{error, fixture, json, line, shunt_board, Dir};
use lohuwika_layout::dc::SIGMA_20;
use lohuwika_layout::{config, run, Options};
use serde_json::{json as value, Value};

/// 10 A from J1 through the shunt R1 (5 mOhm) to J2.
const LOAD: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10.0\n\
    [[dc_sink]]\nname = \"out\"\npad = \"J2.1\"\n";
const SHUNT: &str =
    "[[dc_element]]\nname = \"R1\"\npads = [\"R1.1\", \"R1.2\"]\nresistance = 0.005\n";
const KELVIN: &str = "[[kelvin]]\nname = \"k1\"\nshunt = \"R1\"\nmeas = [\"U1.1\", \"U1.2\"]\n";

/// Resistance of 35 um copper at 20 degrees, 3 mm wide, in ohm (ticket: hand value).
fn track_ohm(length_mm: f64) -> f64 {
    length_mm * 1e-3 / (SIGMA_20 * 3e-3 * 35e-6)
}

fn dir() -> Dir {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    Dir::new(&format!(
        "kelvin-dc-{}",
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}

/// Options for the text of a board and a config in `dir`.
fn options(dir: &Dir, board: &str, config: &str) -> Options {
    dir.write("lohuwika-layout.toml", config);
    let mut o = Options::new("kelvin", dir.write("b.kicad_pcb", board));
    o.json = true;
    o.dc = true;
    o
}

fn board(name: &str) -> String {
    std::fs::read_to_string(fixture(&format!("{name}.kicad_pcb"))).expect("fixture")
}

fn answer(board: &str, config: &str) -> Value {
    json(&options(&dir(), board, config))
}

/// Answer for `kelvin_<name>` with the shunt entry and cells of `grid` mm.
fn shunt(name: &str, grid: f64) -> Value {
    let config = format!("[dc]\ngrid_mm = {grid}\n{LOAD}{SHUNT}{KELVIN}");
    answer(&board(&format!("kelvin_{name}")), &config)
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

fn error_pct(v: &Value) -> f64 {
    number(&v["results"][0]["error_pct"])
}

fn messages(v: &Value, kind: &str) -> Vec<String> {
    let list = v["findings"].as_array().expect("findings").iter();
    list.filter(|f| f["kind"] == kind)
        .map(|f| f["message"].as_str().expect("text").to_owned())
        .collect()
}

fn warned(v: &Value, text: &str) -> bool {
    v["warnings"]
        .as_array()
        .expect("warnings")
        .contains(&value!(text))
}

#[test]
fn c1_a_good_tap_measures_the_shunt() {
    let v = shunt("good", 0.25);
    let r = &v["results"][0];
    assert_eq!((&r["kind"], &r["name"]), (&value!("shunt"), &value!("k1")));
    assert_eq!(r["v_ideal_mv"], 50.0);
    assert!(error_pct(&v).abs() < 1.0, "{r}");
    assert_eq!((&r["ok"], &v["findings"]), (&value!(true), &value!([])));
    // The geometry is still in the answer.
    assert_eq!(r["taps"][0]["x_mm"], 27.55);
}

#[test]
fn c2_a_tap_on_the_current_track_is_found() {
    let v = shunt("track", 0.25);
    let r = &v["results"][0];
    let text = |k: &str| format!("{:.4}", number(&r[k]));
    assert_eq!(
        messages(&v, "kelvin_error"),
        [format!(
            "shunt R1: sense error {} % ({} mV measured, {} mV ideal)",
            text("error_pct"),
            text("v_sense_mv"),
            text("v_ideal_mv")
        )]
    );
    // The finding of the geometry stays.
    assert_eq!(messages(&v, "kelvin_shared_net").len(), 1);
    assert_eq!(r["ok"], false);
    // 2 mm of the track are in series with the shunt.
    let want = track_ohm(2.0) / 0.005 * 100.0;
    assert!((error_pct(&v) / want - 1.0).abs() < 0.05, "{r}, {want}");
    // The limit is in the config; the direction of the element only turns the signs.
    let turned = SHUNT.replace("\"R1.1\", \"R1.2\"", "\"R1.2\", \"R1.1\"");
    let config = format!("{LOAD}{turned}{KELVIN}max_error_pct = 7.0\n");
    let v = answer(&board("kelvin_track"), &config);
    assert_eq!(messages(&v, "kelvin_error"), Vec::<String>::new());
    assert_eq!(v["results"][0]["v_ideal_mv"], -50.0);
    assert!((error_pct(&v) / want - 1.0).abs() < 0.05);
}

/// A sense pad with an own way to the current track has the voltage of its branch.
#[test]
fn a_sense_track_without_a_net_tie_takes_the_voltage_of_its_branch() {
    let v = shunt("shared", 0.25);
    // The branch is 7 mm from the middle of the shunt, 3.25 mm from the pad.
    let want = track_ohm(3.25) / 0.005 * 100.0;
    assert!((error_pct(&v) / want - 1.0).abs() < 0.05, "{v}, {want}");
}

/// The table in `docs/layout/kelvin.md`: `tap`, error with 0.25 mm cells, error with 0.125 mm cells.
fn table(doc: &str) -> Vec<[f64; 2]> {
    let rows = doc
        .lines()
        .filter(|l| l.starts_with("| `kelvin_") && l.contains(".kicad_pcb`"));
    rows.map(|l| {
        let cells: Vec<&str> = l.split('|').map(str::trim).collect();
        [3, 4].map(|k| cells[k].trim_end_matches(" %").parse().expect("number"))
    })
    .collect()
}

const DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/layout/kelvin.md");

#[test]
fn rule_pays_off() {
    let mut rows = Vec::new();
    for name in ["good", "track"] {
        rows.push([0.25, 0.125].map(|grid| error_pct(&shunt(name, grid))));
    }
    for (good, track) in rows[0].iter().zip(&rows[1]) {
        assert!(track.abs() >= 5.0 * good.abs(), "{good} {track}");
        assert!(track.abs() >= 5.0, "{track}");
    }
    let doc = std::fs::read_to_string(DOC).expect("doc");
    assert_eq!(table(&doc), rows);
}

/// Supply and ground track with 10 A in both; the load is an element between them.
const RETURN: &str = "[[dc_source]]\nname = \"in\"\npad = \"J1.1\"\ncurrent = 10.0\n\
    [[dc_sink]]\nname = \"out\"\npad = \"J3.1\"\n\
    [[dc_element]]\nname = \"load\"\npads = [\"J2.1\", \"J4.1\"]\nresistance = 0.1\n";

fn sense(name: &str, tap: &str, reference: &str, more: &str) -> String {
    format!("[[sense]]\nname = \"{name}\"\ntap = \"{tap}\"\nref = \"{reference}\"\n{more}")
}

#[test]
fn c5_a_tap_at_the_reference_has_no_error() {
    let config = format!("{LOAD}{}", sense("fb", "R73.2", "C3.1", ""));
    let v = answer(&board("divider"), &config);
    let r = &v["results"][0];
    assert_eq!((&r["kind"], &r["ok"]), (&value!("sense"), &value!(true)));
    assert!(number(&r["error_mv"]).abs() < 0.1, "{r}");
    assert_eq!(v["findings"], value!([]));
}

#[test]
fn c6_a_tap_in_the_middle_of_the_track_sees_half_of_its_drop() {
    let both = format!(
        "{LOAD}{}{}",
        sense("end", "R73.2", "C3.1", ""),
        sense("fb", "R71.2", "C3.1", "")
    );
    let v = answer(&board("divider"), &both);
    // The worst first.
    let r = &v["results"][0];
    assert_eq!((&r["name"], &r["ok"]), (&value!("fb"), &value!(false)));
    let mv = number(&r["error_mv"]);
    let want = 10.0 * track_ohm(15.0) * 1e3;
    assert!((mv / want - 1.0).abs() < 0.05, "{mv} {want}");
    assert_eq!(
        messages(&v, "sense_error"),
        [format!(
            "sense 'fb': {mv:.4} mV between tap and reference (limit 5.0000 mV)"
        )]
    );
    // Below its limit it is no finding.
    let config = format!(
        "{LOAD}{}",
        sense("fb", "R71.2", "C3.1", "max_error_mv = 30\n")
    );
    let v = answer(&board("divider"), &config);
    assert_eq!(
        (&v["findings"], &v["results"][0]["ok"]),
        (&value!([]), &value!(true))
    );
}

/// R4: the ground of the divider in the return current adds its own error.
#[test]
fn the_ground_of_a_voltage_tap_counts() {
    let gnd = "gnd_tap = \"R72.2\"\ngnd_ref = \"C3.2\"\n";
    let half = 10.0 * track_ohm(15.0) * 1e3;
    for (tap, more, want) in [
        ("R71.2", "", half),
        ("R71.2", gnd, 2.0 * half),
        ("R73.2", gnd, half),
    ] {
        let v = answer(
            &board("divider"),
            &format!("{RETURN}{}", sense("fb", tap, "C3.1", more)),
        );
        let r = &v["results"][0];
        let mv = number(&r["error_mv"]);
        assert!((mv / want - 1.0).abs() < 0.05, "{tap} {mv} {want}");
        let difference = number(&r["v_sense_mv"]) - number(&r["v_ideal_mv"]);
        assert!((difference - mv).abs() < 2e-4, "{r}");
    }
    // A comparator: its ground beside the reference, which lies lower. The sign is negative.
    let config = format!("{RETURN}{}", sense("cmp", "R72.2", "C3.2", ""));
    let v = answer(&board("divider"), &config);
    let mv = number(&v["results"][0]["error_mv"]);
    assert!((mv / -half - 1.0).abs() < 0.05, "{mv} {half}");
    assert_eq!(messages(&v, "sense_error").len(), 1);
}

#[test]
fn a_tap_without_a_voltage_has_no_error_value() {
    // FB has no tracks; GND has no source and no sink here.
    let config = format!(
        "{LOAD}{}",
        sense(
            "fb",
            "R71.1",
            "C3.1",
            "gnd_tap = \"R72.2\"\ngnd_ref = \"C3.2\"\n"
        )
    );
    let v = answer(&board("divider"), &config);
    let r = &v["results"][0];
    assert_eq!((&r["error_mv"], &r["ok"]), (&Value::Null, &Value::Null));
    for pad in ["R71.1", "R72.2", "C3.2"] {
        let text = format!("sense 'fb': pad {pad} has no copper to a dc_sink; error not defined");
        assert!(warned(&v, &text), "{v}");
    }
    assert_eq!(v["findings"], value!([]));
}

/// Fenced `toml` blocks of a document.
fn blocks(doc: &str) -> Vec<&str> {
    let parts = doc.split("```toml\n").skip(1);
    parts.map(|p| p.split("```").next().expect("end")).collect()
}

#[test]
fn c7_the_examples_of_the_doc_are_valid() {
    let doc = std::fs::read_to_string(DOC).expect("doc");
    let dir = dir();
    let load = |text: &str| {
        let file = dir.write("c.toml", text);
        config::load(Some(&file), &dir.path().join("b.kicad_pcb"))
    };
    let mut names = Vec::new();
    for b in blocks(&doc) {
        let c = load(b).expect(b);
        names.extend(c.sense.into_iter().map(|s| (s.name, s.gnd.is_some())));
    }
    let want = [("feedback", true), ("over-current", false)];
    assert_eq!(names, want.map(|(n, g)| (n.to_owned(), g)));
    for need in ["`kelvin_error`", "`sense_error`", "E0742", "E0743"] {
        assert!(doc.contains(need), "{need}");
    }
    // A wrong key in a block is found.
    let block = blocks(&doc)
        .into_iter()
        .find(|b| b.contains("gnd_ref"))
        .expect("feedback");
    let e = load(&block.replace("gnd_ref", "gnd_reff")).expect_err("wrong key");
    assert_eq!(e.code, "E0702");
}

#[test]
fn c8_the_answer_is_stable_and_has_the_documented_keys() {
    let dir = dir();
    let config = format!("{LOAD}{SHUNT}{KELVIN}{}", sense("tap", "NT2.1", "J2.1", ""));
    let o = options(&dir, &board("kelvin_track"), &config);
    let first = run(&o).expect("run");
    assert_eq!(first.stdout, run(&o).expect("run").stdout);
    let v = json(&o);
    let keys =
        |r: &Value| -> Vec<String> { r.as_object().expect("object").keys().cloned().collect() };
    let common = ["name", "ok"];
    let of = |kind: &str| {
        let rows = v["results"].as_array().expect("rows");
        keys(rows.iter().find(|r| r["kind"] == kind).expect("row"))
    };
    assert_eq!(
        of("shunt"),
        [
            "error_pct",
            "kind",
            common[0],
            common[1],
            "pair",
            "shunt",
            "taps",
            "v_ideal_mv",
            "v_sense_mv"
        ]
    );
    assert_eq!(
        of("sense"),
        [
            "error_mv",
            "kind",
            common[0],
            common[1],
            "v_ideal_mv",
            "v_sense_mv"
        ]
    );
}

#[test]
fn c9_compare_looks_at_the_size_of_the_error() {
    let config = format!("{LOAD}{SHUNT}{KELVIN}");
    for (base, now, trend) in [("good", "track", "worse"), ("track", "good", "better")] {
        let dir = dir();
        let mut o = options(&dir, &board(&format!("kelvin_{base}")), &config);
        o.save_baseline = true;
        run(&o).expect("baseline");
        dir.write("b.kicad_pcb", &board(&format!("kelvin_{now}")));
        (o.save_baseline, o.compare) = (false, true);
        assert_eq!(json(&o)["results"][0]["error_pct"]["trend"], trend);
    }
    // From 48 mV to -24 mV is better, back is worse, -24 to 24 mV is the same.
    let both = sense(
        "t",
        "R71.2",
        "C3.1",
        "gnd_tap = \"R72.2\"\ngnd_ref = \"C3.2\"\n",
    );
    let plus = sense("t", "R71.2", "C3.1", "");
    let minus = sense("t", "R72.2", "C3.2", "");
    for (base, now, trend) in [
        (&both, &minus, "better"),
        (&minus, &both, "worse"),
        (&minus, &plus, "same"),
    ] {
        let dir = dir();
        let mut o = options(&dir, &board("divider"), &format!("{RETURN}{base}"));
        o.save_baseline = true;
        run(&o).expect("baseline");
        dir.write("lohuwika-layout.toml", &format!("{RETURN}{now}"));
        (o.save_baseline, o.compare) = (false, true);
        assert_eq!(json(&o)["results"][0]["error_mv"]["trend"], trend);
    }
}

#[test]
fn c10_c11_missing_dc_items() {
    let (source, sink) = LOAD.split_at(LOAD.find("[[dc_sink]]").expect("sink"));
    let e0742 = "error E0742: kelvin --dc needs [[dc_source]] and [[dc_sink]] items in the config";
    let e0743 = "error E0743: kelvin 'k1': no dc_element for shunt R1";
    // An element that touches the shunt with one pad only is not the shunt.
    let other = SHUNT.replace("\"R1.2\"", "\"J2.1\"");
    for (dc, want) in [
        (String::new(), e0742),
        (source.to_owned(), e0742),
        (sink.to_owned(), e0742),
        (LOAD.to_owned(), e0743),
        (format!("{LOAD}{other}"), e0743),
    ] {
        let e = error(&options(
            &dir(),
            &board("kelvin_good"),
            &format!("{dc}{KELVIN}"),
        ));
        assert_eq!((e.to_string().as_str(), e.exit), (want, 1));
    }
    // Errors of the solver stay: no way from the source to the sink.
    let config = format!("{LOAD}{}", sense("t", "J1.1", "J2.1", ""));
    let e = error(&options(&dir(), &board("kelvin_good"), &config));
    assert_eq!(
        e.to_string(),
        "error E0900: no path from source 'in' to any sink"
    );
}

#[test]
fn c12_without_current_the_error_is_not_defined() {
    let config = format!("{LOAD}{SHUNT}{KELVIN}").replace("current = 10.0", "current = 0.0");
    let v = answer(&board("kelvin_track"), &config);
    let r = &v["results"][0];
    assert_eq!(
        (&r["error_pct"], &r["v_ideal_mv"]),
        (&Value::Null, &value!(0.0))
    );
    assert!(warned(&v, "shunt R1: no current; error not defined"), "{v}");
    assert_eq!(messages(&v, "kelvin_error"), Vec::<String>::new());
}

/// The sense pads of a 4-terminal shunt are inside the part, behind the copper of the board.
#[test]
fn a_4_terminal_shunt_measures_its_resistor() {
    let element = SHUNT.replace("R1.2", "R1.4");
    let v = answer(&board("kelvin_4t"), &format!("{LOAD}{element}{KELVIN}"));
    assert_eq!(error_pct(&v), 0.0);
    assert_eq!(
        (&v["findings"], &v["results"][0]["ok"]),
        (&value!([]), &value!(true))
    );
}

/// `kelvin_no_tap`: the entry is left out, its finding stays, the other entries are solved.
#[test]
fn an_entry_without_a_tap_is_skipped() {
    let mut bare = board("kelvin_good");
    while let Some(start) = bare.find("  (footprint \"own:NetTie") {
        let end = bare[start..].find("\n  )\n").expect("end of the part");
        bare.replace_range(start..start + end + 5, "");
    }
    let config = format!("{LOAD}{SHUNT}{KELVIN}{}", sense("t", "J1.1", "J1.1", ""));
    let v = answer(&bare, &config);
    let rows = v["results"].as_array().expect("rows");
    assert_eq!((rows.len(), &rows[0]["name"]), (1, &value!("t")));
    assert_eq!(messages(&v, "kelvin_no_tap").len(), 2, "{v}");
}

#[test]
fn groups_hold_shunts_and_voltage_taps() {
    let group = "[[group]]\nname = \"g\"\nmembers = [\"t\"]\n";
    let config = format!(
        "{LOAD}{SHUNT}{KELVIN}{}{group}",
        sense("t", "J1.1", "J1.1", "")
    );
    let dir = dir();
    let mut o = options(&dir, &board("kelvin_good"), &config);
    o.group = Some("g".to_owned());
    let v = json(&o);
    let rows = v["results"].as_array().expect("rows");
    assert_eq!((rows.len(), &rows[0]["name"]), (1, &value!("t")));
    // Nothing to do.
    let v = answer(&board("kelvin_good"), &format!("{LOAD}{SHUNT}"));
    assert!(warned(&v, "no kelvin entries in config; try --suggest"));
}

#[test]
fn wrong_entries_and_options() {
    let dir = dir();
    let config = dir.path().join("lohuwika-layout.toml");
    let config = config.display();
    for (text, want) in [
        (
            sense("t", "J1.1", "J2.1", "gnd_tap = \"J1.1\"\n"),
            format!(
                "error E0705: invalid config {config}:1: sense 't' needs both 'gnd_tap' and \
                 'gnd_ref' or none"
            ),
        ),
        (
            sense("t", "J1.1", "J2.1", "max_error_mv = 0\n"),
            format!("error E0705: invalid config {config}:1: max_error_mv must be a number > 0"),
        ),
        (
            sense("t", "J1.1", "J2.1", "limit = 1\n"),
            format!("error E0702: unknown key 'limit' in {config}:5"),
        ),
        (
            sense("t", "J1.1", "J9.1", ""),
            "error E0703: unknown pad 'J9.1'".to_owned(),
        ),
        (
            sense("t", "J1.1", "J2.1", "") + &sense("t", "J1.1", "J2.1", ""),
            format!("error E0705: invalid config {config}:5: name 't' used twice"),
        ),
        (
            format!("{KELVIN}max_error_pct = 0\n"),
            format!("error E0705: invalid config {config}:5: max_error_pct must be a number > 0"),
        ),
    ] {
        let e = error(&options(&dir, &board("kelvin_good"), &text));
        assert_eq!((e.to_string(), e.exit), (want, 1));
    }
    let mut o = options(&dir, &board("kelvin_good"), KELVIN);
    o.suggest = true;
    let e = error(&o);
    let want = "error E0706: --suggest does not work with --dc";
    assert_eq!((e.to_string().as_str(), e.exit), (want, 2));
    o.suggest = false;
    o.tool = "dc".to_owned();
    let e = error(&o);
    let want = "error E0706: --dc is an option of the tool kelvin, not 'dc'";
    assert_eq!((e.to_string().as_str(), e.exit), (want, 2));
}

/// LoHuWiKa#284: the sense tracks of a turned measuring part cross between the shunt pads and its
/// pads. The tap belongs to its shunt pad, so the sign is the one of the straight part.
#[test]
fn a_turned_measuring_part_has_the_same_error() {
    // The track of the load, and the sense track from it to a pad of U1.
    let side = |net: &'static str, load: [f64; 2], sense: &[(f64, f64)]| {
        let mut t = line(&load.map(|x| (x, 20.0)), 3.0, net);
        t.extend(line(sense, 0.25, net));
        t
    };
    let board = |x: f64| {
        let (a, b) = (x, 60.0 - x);
        let mut t = side(
            "A",
            [18.0, 26.95],
            &[(23.0, 20.0), (23.0, 29.0), (a, 29.0), (a, 26.0)],
        );
        t.extend(side(
            "B",
            [42.0, 33.05],
            &[(37.0, 20.0), (37.0, 23.0), (b, 23.0), (b, 26.0)],
        ));
        shunt_board(x, 26.0, &t)
    };
    let (straight, turned) = (board(29.0), board(31.0));
    // Both taps are 3.25 mm from the pad.
    let hand = track_ohm(6.5) / 0.005 * 100.0;
    assert!((hand / 20.75 - 1.0).abs() < 0.01, "{hand}");
    let swapped = KELVIN.replace("\"U1.1\", \"U1.2\"", "\"U1.2\", \"U1.1\"");
    let other_way = SHUNT.replace("\"R1.1\", \"R1.2\"", "\"R1.2\", \"R1.1\"");
    // The current from J2 to J1: both voltages change their sign.
    let back = LOAD
        .replace("J1.1", "J")
        .replace("J2.1", "J1.1")
        .replace("\"J\"", "\"J2.1\"");
    for (name, text, sign) in [
        ("plain", format!("{LOAD}{SHUNT}{KELVIN}"), 1.0),
        ("meas", format!("{LOAD}{SHUNT}{swapped}"), 1.0),
        ("element", format!("{LOAD}{other_way}{KELVIN}"), -1.0),
        ("current", format!("{back}{SHUNT}{KELVIN}"), -1.0),
    ] {
        for (part, board) in [("straight", &straight), ("turned", &turned)] {
            let v = answer(board, &text);
            let r = &v["results"][0];
            assert_eq!(format!("{:.2}", error_pct(&v)), "20.75", "{name} {part}");
            assert_eq!(r["v_ideal_mv"], sign * 50.0, "{name} {part}");
            let sense = number(&r["v_sense_mv"]);
            assert_eq!(
                format!("{sense:.2}"),
                format!("{:.2}", sign * 60.38),
                "{name}"
            );
        }
    }
}
