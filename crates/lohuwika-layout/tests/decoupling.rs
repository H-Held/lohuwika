// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#034: decoupling capacitors, distance and loop to their IC (eval C1 to C13). Board:
//! `fixtures/README.md`.

mod common;

use std::fs;
use std::path::PathBuf;

use common::{error, fixture, json, Dir};
use lohuwika_layout::{baseline_path, run, Options};
use lohuwika_layout::{EXIT_INPUT, EXIT_NO_BASELINE, EXIT_OK, EXIT_USAGE};
use serde_json::{json as value, Value};

const CONFIG: &str = "lohuwika-layout.toml";
/// Pieces of `decap.kicad_pcb`.
const TRACK_C1_VCC: &str = "(segment (start 26 16) (end 27.5 16)";
const PLACE_C2: &str = "(at 38 16)";

fn entry(cap: &str, more: &str) -> String {
    format!("[[decoupling]]\ncap = \"{cap}\"\nic = \"U1\"\n{more}")
}

fn board() -> String {
    fs::read_to_string(fixture("decap.kicad_pcb")).expect("fixture")
}

/// `text` with `from`, which must be there once, replaced.
fn changed(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

fn without_line(text: &str, start: &str) -> String {
    let left = text.lines().filter(|l| !l.trim_start().starts_with(start));
    let out: String = left.map(|l| format!("{l}\n")).collect();
    assert_eq!(out.lines().count() + 1, text.lines().count(), "{start}");
    out
}

fn options(dir: &Dir, board: PathBuf, config: &str) -> Options {
    if !config.is_empty() {
        dir.write(CONFIG, config);
    }
    let mut o = Options::new("decoupling", board);
    o.json = true;
    o
}

/// Answer for the board `text` with one config.
fn answer(dir: &str, text: &str, config: &str) -> Value {
    let dir = Dir::new(&format!("decap-{dir}"));
    let board = dir.write("b.kicad_pcb", text);
    json(&options(&dir, board, config))
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

/// Entry of the capacitor `cap`.
fn of<'a>(v: &'a Value, cap: &str) -> &'a Value {
    let list = v["results"]["caps"].as_array().expect("caps");
    list.iter().find(|c| c["cap"] == cap).expect("entry")
}

fn messages(v: &Value) -> Vec<&str> {
    let list = v["findings"].as_array().expect("findings");
    list.iter()
        .map(|f| f["message"].as_str().expect("text"))
        .collect()
}

/// By hand from `make_decap.py`: 1.5 mm to the pin, loop 1.5 x 2 mm.
#[test]
fn c1_c3_c13_a_close_capacitor_is_good() {
    let v = answer("c1", &board(), &entry("C1", ""));
    let c = of(&v, "C1");
    assert_eq!(number(&c["distance_mm"]), 1.5);
    assert_eq!(
        (&c["power_pin"], &c["gnd_pin"]),
        (&"U1.7".into(), &"U1.8".into())
    );
    let (p, r) = (&c["placement"], &c["routed"]);
    assert_eq!(
        (number(&p["area_mm2"]), number(&p["perimeter_mm"])),
        (3.0, 7.0)
    );
    assert_eq!(
        (number(&r["area_mm2"]), number(&r["length_mm"])),
        (3.0, 7.0)
    );
    assert_eq!((&r["vias"], number(&r["width_mm"])), (&value!(0), 0.5));
    assert!(number(&r["L_nH"]) > 0.0 && r["estimate"] == true, "{r}");
    assert_eq!(
        (&c["rating"], &c["rated_by"]),
        (&"good".into(), &"routed".into())
    );
    assert_eq!(c["open"], Value::Null);
    assert_eq!(v["results"]["rules"], "default");
    assert_eq!((messages(&v).len(), &v["warnings"]), (0, &value!([])));
}

#[test]
fn c2_a_capacitor_far_away_is_bad() {
    let v = answer("c2", &board(), &entry("C2", ""));
    let c = of(&v, "C2");
    // The loop of 12 x 2 mm alone would be `ok`.
    assert_eq!(number(&c["distance_mm"]), 12.0);
    assert_eq!(number(&c["routed"]["area_mm2"]), 24.0);
    assert_eq!(c["rating"], "bad");
}

#[test]
fn c4_assigned_entries_are_saved_in_the_config() {
    let dir = Dir::new("decap-c4");
    let board = dir.copy("decap.kicad_pcb");
    let mut o = options(&dir, board, "");
    o.assign = Some("C1:U1, C2:U1".to_owned());
    // Without --save-config nothing is written.
    let unsaved = json(&o);
    assert!(!dir.path().join(CONFIG).exists());
    assert_eq!(unsaved["config"], Value::Null);
    o.save_config = true;
    let first = run(&o).expect("run").stdout;
    let saved = entry("C1", "") + "\n" + &entry("C2", "");
    let read = || fs::read_to_string(dir.path().join(CONFIG)).expect("config");
    assert_eq!(read(), saved);
    // Again: the entries are there, the file stays.
    assert_eq!(run(&o).expect("run").stdout, first);
    assert_eq!(read(), saved);
    (o.assign, o.save_config) = (None, false);
    assert_eq!(run(&o).expect("run").stdout, first);
    assert_eq!(json(&o)["results"], unsaved["results"]);
}

#[test]
fn saved_entries_are_added_to_a_config() {
    let dir = Dir::new("decap-append");
    let board = dir.copy("decap.kicad_pcb");
    // Windows line ends, no line end at the end, an entry with a pin.
    let old = "# mine\r\n[[decoupling]]\r\ncap = \"C1\"\r\nic = \"U1\"\r\npower_pin = \"U1.1\"";
    let mut o = options(&dir, board, old);
    (o.assign, o.save_config) = (Some("C1:U1,C2:U1".to_owned()), true);
    let v = json(&o);
    assert_eq!(of(&v, "C1")["power_pin"], "U1.1");
    let read = || fs::read_to_string(dir.path().join(CONFIG)).expect("config");
    let new = format!("{old}\r\n\r\n[[decoupling]]\r\ncap = \"C2\"\r\nic = \"U1\"\r\n");
    assert_eq!(read(), new);
    // A failed run, or a result that is no valid config: the file stays.
    o.assign = Some("U1:C1".to_owned());
    assert_eq!(error(&o).code, "E0720");
    assert_eq!(read(), new);
    let list = "decoupling = [{ cap = \"C1\", ic = \"U1\" }]\n";
    dir.write(CONFIG, list);
    o.assign = Some("C2:U1".to_owned());
    let e = error(&o);
    assert_eq!((e.code, e.exit), ("E0705", EXIT_INPUT));
    assert_eq!(read(), list);
}

#[test]
fn a_config_that_cannot_be_written_is_e0705() {
    let dir = Dir::new("decap-write");
    let mut o = options(&dir, dir.copy("decap.kicad_pcb"), "");
    // A folder with the name of the file.
    fs::create_dir(dir.path().join(CONFIG)).expect("folder");
    (o.assign, o.save_config) = (Some("C1:U1".to_owned()), true);
    let e = error(&o);
    let path = dir.path().join(CONFIG).display().to_string();
    let want = format!("error E0705: cannot write config '{path}': ");
    assert!(e.to_string().starts_with(&want), "{e}");
    assert_eq!(e.exit, EXIT_INPUT);
}

/// LoHuWiKa#284: a call that fails changes no file.
#[test]
fn a_failed_call_does_not_save_the_config() {
    let dir = Dir::new("decap-failed-save");
    let mut o = options(&dir, dir.copy("decap.kicad_pcb"), "");
    let config = dir.path().join(CONFIG);
    let _ = fs::remove_file(&config);
    (o.assign, o.save_config, o.compare) = (Some("C1:U1".to_owned()), true, true);
    let e = error(&o);
    assert_eq!((e.code, e.exit), ("E0704", EXIT_NO_BASELINE));
    let baseline = baseline_path(&o.board, "decoupling", None);
    let want = format!(
        "error E0704: no baseline at '{}'; run with --save-baseline first",
        baseline.display()
    );
    assert_eq!(e.to_string(), want);
    assert!(!config.exists());
    // A baseline that cannot be written: a new config goes, an old one is as before.
    (o.compare, o.save_baseline) = (false, true);
    fs::create_dir_all(&baseline).expect("folder");
    assert_eq!(error(&o).code, "E0708");
    assert!(!config.exists());
    let old = "# mine\r\n[compare]\r\nsame_percent = 1.0";
    fs::write(&config, old).expect("config");
    assert_eq!(error(&o).code, "E0708");
    assert_eq!(fs::read_to_string(&config).expect("config"), old);
    // With a baseline the same call saves the entry.
    fs::remove_dir(&baseline).expect("folder");
    o.save_config = false;
    run(&o).expect("baseline");
    (o.compare, o.save_baseline, o.save_config) = (true, false, true);
    run(&o).expect("compare");
    let saved = fs::read_to_string(&config).expect("config");
    assert!(
        saved.starts_with(old) && saved.contains("cap = \"C1\""),
        "{saved}"
    );
}

#[test]
fn c5_bad_assign_values() {
    let dir = Dir::new("decap-c5");
    let mut o = options(&dir, dir.copy("decap.kicad_pcb"), "");
    o.save_config = true;
    for (list, bad) in [
        ("C1-U1", "C1-U1"),
        ("C1:U1,C2", "C2"),
        ("C1:U1,", ""),
        (":U1", ":U1"),
        ("C1:", "C1:"),
        ("C1:U1:7", "C1:U1:7"),
        ("U1:U1", "U1:U1"),
    ] {
        o.assign = Some(list.to_owned());
        let e = error(&o);
        let want = format!("error E0721: bad --assign value '{bad}'; use CAP:IC");
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT));
    }
    o.assign = Some("C1:U9".to_owned());
    assert_eq!(error(&o).to_string(), "error E0703: unknown ref 'U9'");
    assert!(!dir.path().join(CONFIG).exists());
}

#[test]
fn c6_own_rules() {
    let rules = "[decoupling_rules]\ngood_distance_mm = 1.0\n";
    let v = answer("c6", &board(), &(entry("C1", "") + rules));
    assert_eq!(v["results"]["rules"], "custom");
    assert_eq!(number(&v["results"]["limits"]["good_distance_mm"]), 1.0);
    assert_eq!(number(&v["results"]["limits"]["ok_distance_mm"]), 5.0);
    assert_eq!(of(&v, "C1")["rating"], "ok");
    // The area alone decides, and a value at the limit still counts.
    for (area, rating) in [("2.99", "ok"), ("3.0", "good")] {
        let rules = format!("[decoupling_rules]\ngood_area_mm2 = {area}\n");
        let v = answer("c6-area", &board(), &(entry("C1", "") + &rules));
        assert_eq!(of(&v, "C1")["rating"], rating, "{area}");
    }
    let rules = "[decoupling_rules]\ngood_distance_mm = 2\n";
    let v = answer("c6-same", &board(), &(entry("C1", "") + rules));
    assert_eq!(v["results"]["rules"], "default");
}

#[test]
fn c7_a_capacitor_on_other_nets_is_a_finding() {
    let dir = Dir::new("decap-c7");
    let o = options(&dir, dir.copy("decap.kicad_pcb"), &entry("C3", ""));
    assert_eq!(run(&o).expect("run").exit, EXIT_OK);
    let v = json(&o);
    assert_eq!(messages(&v), ["C3 shares no net with U1"]);
    let c = of(&v, "C3");
    assert_eq!(
        (&c["rating"], &c["distance_mm"]),
        (&"bad".into(), &Value::Null)
    );
}

#[test]
fn half_connected_capacitors_are_findings() {
    let c3 = |a: &str, b: &str| {
        let text = changed(&board(), "(net \"A\")", a);
        changed(&text, "(net \"B\")", b)
    };
    let (vcc, gnd) = ("(net \"VCC\")", "(net \"GND\")");
    for (k, (a, b, more, want)) in [
        (vcc, "(net \"B\")", "", "U1 has no pin on the net of C3.2"),
        ("", gnd, "", "U1 has no pin on the net of C3.1"),
        (vcc, vcc, "", "C3 has both pads on net 'VCC'"),
        ("", "", "", "C3 shares no net with U1"),
        (
            vcc,
            gnd,
            "power_pin = \"U1.2\"\n",
            "pin U1.2 is not on the net of C3.1",
        ),
        (
            vcc,
            gnd,
            "gnd_pin = \"U1.2\"\n",
            "pin U1.2 is not on the net of C3.2",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let v = answer(&format!("half{k}"), &c3(a, b), &entry("C3", more));
        assert_eq!(messages(&v), [want]);
        assert_eq!(of(&v, "C3")["rating"], "bad");
    }
}

#[test]
fn c8_c10_wrong_entries() {
    let dir = Dir::new("decap-c8");
    let board = dir.copy("decap.kicad_pcb");
    let file = dir.path().join(CONFIG).display().to_string();
    let u1 = "[[decoupling]]\ncap = \"U1\"\nic = \"C1\"\n";
    let same = "[[decoupling]]\ncap = \"U1\"\nic = \"U1\"\n";
    let invalid =
        |line: usize, what: &str| format!("error E0705: invalid config {file}:{line}: {what}");
    for (config, want) in [
        (
            u1.to_owned(),
            "error E0720: 'U1' is not a two-pad part".to_owned(),
        ),
        (
            entry("C1", "power_pin = \"U1.99\"\n"),
            "error E0703: unknown pad 'U1.99'".to_owned(),
        ),
        (
            entry("C1", "gnd_pin = \"U1.99\"\n"),
            "error E0703: unknown pad 'U1.99'".to_owned(),
        ),
        (entry("C9", ""), "error E0703: unknown ref 'C9'".to_owned()),
        (
            entry("C1", "pin = \"U1.7\"\n"),
            format!("error E0702: unknown key 'pin' in {file}:4"),
        ),
        (
            same.to_owned(),
            invalid(1, "'cap' and 'ic' must be two parts"),
        ),
        (
            entry("C1", "power_pin = \"C2.1\"\n"),
            invalid(1, "'power_pin' must be a pad of U1, got 'C2.1'"),
        ),
        (
            entry("C1", "") + &entry("C1", ""),
            invalid(4, "name 'C1:U1' used twice"),
        ),
        (
            "[[decoupling]]\ncap = \"C1\"\n".to_owned(),
            invalid(1, "'ic' missing"),
        ),
        (
            "[decoupling_rules]\nok_area_mm2 = 0\n".to_owned(),
            invalid(2, "ok_area_mm2 must be a number > 0"),
        ),
        (
            "[decoupling_rules]\ngood_distance_mm = 6\n".to_owned(),
            invalid(
                1,
                "ok_distance_mm (5) must not be below good_distance_mm (6)",
            ),
        ),
        (
            "[decoupling_rules]\nfine_mm = 6\n".to_owned(),
            format!("error E0702: unknown key 'fine_mm' in {file}:2"),
        ),
    ] {
        let e = error(&options(&dir, board.clone(), &config));
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT));
    }
}

/// Compare `now` with the baseline of `before`.
fn compared(dir: &str, before: &str, now: &str, config: &str) -> Value {
    let dir = Dir::new(&format!("decap-{dir}"));
    let board = dir.write("b.kicad_pcb", before);
    let mut o = options(&dir, board, config);
    o.save_baseline = true;
    json(&o);
    dir.write("b.kicad_pcb", now);
    (o.save_baseline, o.compare) = (false, true);
    json(&o)
}

#[test]
fn c9_a_capacitor_that_moves_closer_is_better() {
    let config = entry("C1", "") + &entry("C2", "");
    let near = changed(&board(), PLACE_C2, "(at 29.5 16)");
    for (before, now, trend) in [(board(), near.clone(), "better"), (near, board(), "worse")] {
        let v = compared(&format!("c9-{trend}"), &before, &now, &config);
        let c = of(&v, "C2");
        for value in [
            &c["distance_mm"],
            &c["placement"]["area_mm2"],
            &c["routed"]["area_mm2"],
            &c["routed"]["length_mm"],
        ] {
            assert_eq!(value["trend"], trend, "{c}");
        }
        assert_eq!(v["results"]["summary"]["bad"]["trend"], trend);
        assert_eq!(of(&v, "C1")["distance_mm"]["trend"], "same");
    }
}

#[test]
fn c12_an_unchanged_board_is_the_same() {
    fn trends(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(m) => {
                out.extend(m.get("trend").and_then(Value::as_str).map(str::to_owned));
                m.values().for_each(|x| trends(x, out));
            }
            Value::Array(a) => a.iter().for_each(|x| trends(x, out)),
            _ => {}
        }
    }
    let config = entry("C1", "") + &entry("C2", "") + &entry("C3", "");
    let v = compared("c12", &board(), &board(), &config);
    let mut all = Vec::new();
    trends(&v["results"], &mut all);
    assert!(all.len() > 20 && all.iter().all(|t| t == "same"), "{all:?}");
}

#[test]
fn c11_without_a_track_the_placement_is_rated() {
    let text = without_line(&board(), TRACK_C1_VCC);
    let v = answer("c11", &text, &entry("C1", ""));
    let c = of(&v, "C1");
    assert_eq!(c["routed"], Value::Null);
    assert_eq!(
        (&c["rating"], &c["rated_by"]),
        (&"good".into(), &"placement only".into())
    );
    assert_eq!(c["open"], "C1.1 to U1.7");
}

/// A detour of the ground: 1.5 x 2 mm at the capacitor plus 1.5 x 20 mm.
#[test]
fn the_routed_loop_decides() {
    let detour = "(segment (start 26 14) (end 26 1) (width 0.5) (layer \"F.Cu\") (net \"GND\"))\n  \
                  (segment (start 26 1) (end 27.5 1) (width 0.5) (layer \"F.Cu\") (net \"GND\"))\n  \
                  (segment (start 27.5 1) (end 27.5 14)";
    let text = changed(&board(), "(segment (start 26 14) (end 27.5 14)", detour);
    let v = answer("detour", &text, &entry("C1", ""));
    let c = of(&v, "C1");
    assert_eq!(number(&c["placement"]["area_mm2"]), 3.0);
    assert_eq!(number(&c["routed"]["area_mm2"]), 22.5);
    assert_eq!(c["rating"], "ok");
}

#[test]
fn pins_of_the_entry_and_the_supply_pad() {
    // Pins of the entry win over the nearest ones.
    let pins = "power_pin = \"U1.1\"\ngnd_pin = \"U1.4\"\n";
    let v = answer("pins", &board(), &entry("C1", pins));
    let c = of(&v, "C1");
    assert_eq!(
        (&c["power_pin"], &c["gnd_pin"]),
        (&"U1.1".into(), &"U1.4".into())
    );
    assert_eq!(number(&c["distance_mm"]), 7.7621);
    // The ground pad first in the footprint: the net names decide.
    let swap = board()
        .replace("\"VCC\"", "\"x\"")
        .replace("\"GND\"", "\"VCC\"")
        .replace("\"x\"", "\"GND\"");
    let v = answer("swap", &swap, &entry("C1", ""));
    assert_eq!(of(&v, "C1")["power_pin"], "U1.8");
    // No net is a ground by its name: the one with more pads. Here both have 4, then the
    // second pad is the ground; with a pin of the entry that pin decides.
    let names = board().replace("\"GND\"", "\"VN\"");
    let v = answer("names", &names, &entry("C1", ""));
    assert_eq!(of(&v, "C1")["power_pin"], "U1.7");
    let more = names.replace("\"SIG\"", "\"VCC\"");
    let v = answer("more", &more, &entry("C1", ""));
    assert_eq!(of(&v, "C1")["power_pin"], "U1.8");
    let v = answer("gnd-pin", &more, &entry("C1", "gnd_pin = \"U1.8\"\n"));
    assert_eq!(of(&v, "C1")["power_pin"], "U1.7");
}

/// Two pads of the IC with the same number: the nearer one counts, also for the way.
#[test]
fn pads_with_the_same_number() {
    let text = changed(&board(), "(pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (net \"VCC\"))\n    (pad \"2\" smd rect (at 0 2)", "(pad \"7\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\" \"F.Mask\" \"F.Paste\") (net \"VCC\"))\n    (pad \"2\" smd rect (at 0 2)");
    for pin in ["", "power_pin = \"U1.7\"\n"] {
        let v = answer("number", &text, &entry("C1", pin));
        let c = of(&v, "C1");
        assert_eq!(number(&c["distance_mm"]), 1.5);
        assert_eq!(number(&c["routed"]["area_mm2"]), 3.0);
    }
}

#[test]
fn a_capacitor_on_the_back_is_a_warning() {
    let (head, tail) = board()
        .split_once("\"Reference\" \"C1\"")
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .expect("C1");
    let front = "\"F.Cu\" \"F.Mask\" \"F.Paste\"";
    let tail = tail.replacen(front, "\"B.Cu\" \"B.Mask\" \"B.Paste\"", 2);
    let text = format!("{head}\"Reference\" \"C1\"{tail}");
    let v = answer("back", &text, &entry("C1", ""));
    let want = "'C1:U1' uses both sides; distance and area are the projection";
    assert_eq!(v["warnings"], value!([want]));
    assert_eq!(of(&v, "C1")["rated_by"], "placement only");
}

#[test]
fn summary_order_and_groups() {
    let config = entry("C1", "")
        + &entry("C2", "")
        + &entry("C3", "")
        + "[[group]]\nname = \"g\"\nmembers = [\"C1:U1\"]\n";
    let dir = Dir::new("decap-group");
    let mut o = options(&dir, dir.copy("decap.kicad_pcb"), &config);
    let v = json(&o);
    let r = &v["results"];
    assert_eq!(r["summary"], value!({"good": 1, "ok": 0, "bad": 2}));
    let names = |list: &Value| -> Vec<String> {
        let list = list.as_array().expect("list");
        list.iter()
            .map(|c| c["name"].as_str().expect("name").to_owned())
            .collect()
    };
    // Worst first: without a loop, then the largest.
    assert_eq!(names(&r["worst"]), ["C3:U1", "C2:U1", "C1:U1"]);
    assert_eq!(names(&r["caps"]), names(&r["worst"]));
    let c2 = value!({"name": "C2:U1", "rating": "bad", "distance_mm": 12.0, "area_mm2": 24.0});
    assert_eq!(r["worst"][1], c2);
    o.group = Some("g".to_owned());
    assert_eq!(names(&json(&o)["results"]["caps"]), ["C1:U1"]);
    // 7 capacitors: 5 in `worst`.
    let one = board()
        .split_once("  (footprint \"own:C3\"")
        .map(|p| format!("  (footprint \"own:C3\"{}", p.1))
        .expect("C3");
    let one = one.split_once("  (segment").expect("end").0.to_owned();
    let more: String = (4..8)
        .map(|k| one.replace("\"C3\"", &format!("\"C{k}\"")))
        .collect();
    let text = changed(&board(), &one, &(one.clone() + &more));
    let config: String = (1..8).map(|k| entry(&format!("C{k}"), "")).collect();
    let v = answer("seven", &text, &config);
    assert_eq!(
        names(&v["results"]["worst"]),
        ["C3:U1", "C4:U1", "C5:U1", "C6:U1", "C7:U1"]
    );
    assert_eq!(names(&v["results"]["caps"]).len(), 7);
}

#[test]
fn options_belong_to_their_tool() {
    let check = |tool: &str, set: fn(&mut Options), want: &str| {
        let mut o = Options::new(tool, fixture("decap.kicad_pcb"));
        set(&mut o);
        let e = error(&o);
        assert_eq!(
            (e.to_string(), e.exit),
            (format!("error E0706: {want}"), EXIT_USAGE)
        );
    };
    let foreign = "--assign and --save-config are options of the tool decoupling, not 'info'";
    check("info", |o| o.assign = Some("C1:U1".to_owned()), foreign);
    check("info", |o| o.save_config = true, foreign);
    let set = |o: &mut Options| o.save_config = true;
    check(
        "decoupling",
        set,
        "--save-config needs --assign <CAP:IC,...>",
    );
    let set = |o: &mut Options| {
        (o.assign, o.group) = (Some("C1:U1".to_owned()), Some("g".to_owned()));
    };
    check("decoupling", set, "--assign does not work with --group");
    let v = answer("none", &board(), "");
    let want = "no decoupling entries in config; use --assign <CAP:IC,...>";
    assert_eq!(v["warnings"], value!([want]));
}
