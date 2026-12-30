// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#113: checks on a board that changes, and values of the layout for a netlist.

mod common;

use std::cell::Cell;
use std::fs;
use std::path::Path;

use common::{changed, error, fixture, info, json, number, shunt_board, Dir};
use lohuwika_layout::board::{parse, Board};
use lohuwika_layout::config::{load, Config, LiveSource};
use lohuwika_layout::json::J;
use lohuwika_layout::live::{check, configured, value, CHECKS};
use lohuwika_layout::{dc, LayoutError, Options, EXIT_INPUT};
use serde_json::Value;

const CONFIG: &str = "lohuwika-layout.toml";
const C1: &str = "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\n";
const KELVIN: &str = "[[kelvin]]\nname = \"s\"\nshunt = \"R1\"\n";

fn board(text: &str) -> Board {
    parse(text.as_bytes(), Path::new("b.kicad_pcb")).expect("board")
}

fn decap() -> String {
    fs::read_to_string(fixture("decap.kicad_pcb")).expect("fixture")
}

/// The config `text` for a board of its own folder.
fn config(name: &str, text: &str) -> Result<Config, LayoutError> {
    let dir = Dir::new(&format!("live-{name}"));
    dir.write(CONFIG, text);
    load(None, &dir.path().join("b.kicad_pcb"))
}

fn good(name: &str, text: &str) -> Config {
    config(name, text).expect("config")
}

#[test]
fn the_default_checks_are_those_with_entries() {
    assert_eq!(configured(&Config::none()), ["crossings"]);
    let inductor = "[[inductor]]\nref = \"L1\"\npart = \"x.toml\"\n";
    let all = good("all", &format!("{C1}{KELVIN}{inductor}"));
    assert_eq!(configured(&all), CHECKS);
    assert_eq!(configured(&good("one", KELVIN)), ["crossings", "kelvin"]);
}

/// The summary has the numbers of the tool of `lohuwika layout`.
#[test]
fn summaries_agree_with_the_tools() {
    let dir = Dir::new("live-tools");
    let file = dir.write("b.kicad_pcb", &decap());
    dir.write(CONFIG, C1);
    let cfg = load(None, &file).expect("config");
    let tool = |name: &str| {
        let mut o = Options::new(name, &file);
        o.json = true;
        json(&o)
    };
    let own = |name: &str| check(&board(&decap()), &cfg, name).expect(name).summary;
    let (tool_d, own_d) = (tool("decoupling"), own("decoupling").to_value());
    for key in ["good", "ok", "bad"] {
        assert_eq!(own_d[key], tool_d["results"]["summary"][key], "{key}");
    }
    let (tool_c, own_c) = (tool("crossings"), own("crossings").to_value());
    for key in ["crossings", "collisions", "sticks", "total_length_mm"] {
        assert_eq!(own_c[key], tool_c["results"][key], "{key}");
    }
    let own_s = own("stray").to_value();
    assert_eq!(own_s["victim_segments"], 0);
    assert_eq!(own_s["max_induced_uv"], Value::Null);
}

fn row<'a>(rows: &'a [Value], name: &str, key: &str) -> &'a Value {
    let found = rows.iter().find(|r| r["name"] == name && r["key"] == key);
    found.unwrap_or_else(|| panic!("no {name} {key} in {rows:?}"))
}

#[test]
fn a_moved_capacitor_shows_its_new_distance() {
    let cfg = good("moved", C1);
    let run = |text: &str| check(&board(text), &cfg, "decoupling").expect("check");
    let before = run(&decap());
    // The same board: nothing.
    assert_eq!(run(&decap()).changed(&before), []);
    // C1 moves 3 mm away from its pin.
    let far = decap().replace("(at 27.5 16)", "(at 30.5 16)");
    let far = far.replace("(at 27.5 14)", "(at 30.5 14)");
    assert_ne!(far, decap());
    let after = run(&far);
    let rows: Vec<Value> = after.changed(&before).iter().map(J::to_value).collect();
    let distance = row(&rows, "C1:U1", "distance_mm");
    assert_eq!(
        (number(&distance["before"]), number(&distance["after"])),
        (1.5, 4.5)
    );
    assert_eq!(distance["trend"], "worse");
    let rating = row(&rows, "C1:U1", "rating");
    assert_eq!(
        (&rating["before"], &rating["after"]),
        (&"good".into(), &"ok".into())
    );
    assert_eq!(rating.get("trend"), None);
    let back: Vec<Value> = before.changed(&after).iter().map(J::to_value).collect();
    assert_eq!(row(&back, "C1:U1", "distance_mm")["trend"], "better");
}

#[test]
fn kelvin_counts_the_good_shunts() {
    let cfg = good("kelvin", KELVIN);
    let c = check(&board(&shunt_board(26.95, 26.0, &[])), &cfg, "kelvin").expect("check");
    let summary = c.summary.to_value();
    assert_eq!(
        (&summary["entries"], &summary["ok"]),
        (&1.into(), &0.into())
    );
    assert_eq!(summary["findings"], c.findings.len());
    assert!(!c.findings.is_empty());
}

/// Two pads 40 mm apart with a track of 1 mm width between them, bent `out` mm to the side.
fn trace(out: f64) -> String {
    let mut text = String::from(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n",
    );
    for (name, x) in [("J1", 10.0), ("J2", 50.0)] {
        text += &format!(
            "(footprint \"own:J\" (layer \"F.Cu\") (at {x} 20)\n\
             (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\"))\n\
             (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (net \"A\")))\n"
        );
    }
    let way = [
        (10.0, 20.0),
        (10.0, 20.0 + out),
        (50.0, 20.0 + out),
        (50.0, 20.0),
    ];
    for w in way.windows(2) {
        text += &format!(
            "(segment (start {} {}) (end {} {}) (width 1) (layer \"F.Cu\") (net \"A\"))\n",
            w[0].0, w[0].1, w[1].0, w[1].1
        );
    }
    text + "(gr_rect (start 0 0) (end 60 60) (stroke (width 0.05) (type solid)) (fill no) \
            (layer \"Edge.Cuts\")))\n"
}

const PARAM: &str = "[[live.param]]\nelement = \"R1\"\nsource = \"dc:J1.1:J2.1\"\n";

fn ohms(text: &str, cfg: &Config) -> Result<f64, LayoutError> {
    value(&board(text), cfg, &cfg.live[0].source, &|| false)
}

/// R = length / (sigma * width * thickness): 39 mm between the pads.
#[test]
fn trace_resistance_from_the_copper() {
    let cfg = good("trace", PARAM);
    let sheet = 1.0 / (dc::SIGMA_20 * 35e-6);
    let short = ohms(&trace(0.0), &cfg).expect("value");
    assert!((short / (39.0 * sheet) - 1.0).abs() < 0.01, "{short}");
    // 2 x 20 mm more; the corners take a part of it.
    let long = ohms(&trace(20.0), &cfg).expect("value");
    let more = (long - short) / sheet;
    assert!((37.0..=40.0).contains(&more), "{more}");
    // The items of the tool `dc` do not matter, its settings do.
    let hot = good("hot", &format!("[dc]\ntemperature_c = 120\n{PARAM}"));
    let hot = ohms(&trace(0.0), &hot).expect("value");
    assert!((hot / short - (1.0 + dc::ALPHA * 100.0)).abs() < 1e-6);
}

#[test]
fn no_track_and_a_stop_give_an_error() {
    let cfg = good("open", PARAM);
    let open = trace(0.0)
        .lines()
        .filter(|l| !l.starts_with("(segment"))
        .collect::<String>();
    let e = ohms(&open, &cfg).expect_err("open");
    let want = "error E0900: no path from source 'J1.1' to any sink";
    assert_eq!(e.to_string(), want);
    // It is asked before every step and ends the solver.
    let asked = Cell::new(0);
    let stop = || {
        asked.set(asked.get() + 1);
        asked.get() > 3
    };
    let e = value(&board(&trace(0.0)), &cfg, &cfg.live[0].source, &stop).expect_err("stopped");
    assert_eq!((e.code, asked.get()), ("E0902", 4));
}

#[test]
fn loop_inductance_as_in_the_tool() {
    let dir = Dir::new("live-loop");
    let file = dir.copy("loop_square.kicad_pcb");
    let text = fs::read_to_string(&file).expect("board");
    let mut tool = info(&file);
    tool.tool = "loops".to_owned();
    let one = "[[loop]]\nname = \"sq\"\npads = [\"J1.1\", \"J2.1\", \"J3.1\", \"J4.1\"]\n";
    dir.write(CONFIG, one);
    let row = json(&tool)["results"][0].clone();
    let cfg = load(None, &file).expect("config");
    let found = value(
        &board(&text),
        &cfg,
        &LiveSource::Loop("sq".to_owned()),
        &|| false,
    );
    let nh = |way: &str| number(&row[way]["L_nH"]) * 1e-9;
    assert_eq!(found, Ok(nh("routed")));
    // Without tracks the straight lines count; their default width is another one.
    let bare: String = text.lines().filter(|l| !l.contains("(segment")).collect();
    let source = LiveSource::Loop("sq".to_owned());
    let found = value(&board(&bare), &cfg, &source, &|| false);
    assert_eq!(found, Ok(nh("placement")));
    assert_ne!(nh("placement"), nh("routed"));
    // A track as wide as the loop: the formula does not apply.
    let wide = good("wide", &format!("{one}default_width_mm = 1000\n"));
    let e = value(&board(&bare), &wide, &source, &|| false);
    let want = "error E1424: loop 'sq' is smaller than its track";
    assert_eq!(e.expect_err("too small").to_string(), want);
}

#[test]
fn wrong_live_entries() {
    let entry = |source: &str| format!("[[live.param]]\nelement = \"R1\"\nsource = \"{source}\"\n");
    let text = |config: &str| {
        let dir = Dir::new("live-wrong");
        let file = dir.write("b.kicad_pcb", &trace(0.0));
        let path = dir.write(CONFIG, config).display().to_string();
        let e = error(&info(&file));
        assert_eq!(e.exit, EXIT_INPUT);
        e.to_string().replace(&path, "F")
    };
    for bad in [
        "dc:J1.1",
        "dc:J1.1:J1.1",
        "loop:",
        "J1.1",
        "sheet:J1.1:J2.1",
    ] {
        let want = format!(
            "error E0705: invalid config F:1: 'source' must be \"dc:<REF.PAD>:<REF.PAD>\" or \
             \"loop:<name>\", got '{bad}'"
        );
        assert_eq!(text(&entry(bad)), want);
    }
    let want =
        "error E0705: invalid config F:1: live.param 'R1' needs a [[loop]] with the name 'x'";
    assert_eq!(text(&entry("loop:x")), want);
    assert_eq!(
        text(&entry("dc:J1.1:J9.1")),
        "error E0703: unknown pad 'J9.1'"
    );
    let twice = changed(PARAM, "R1", "r1") + PARAM;
    let want = "error E0705: invalid config F:4: live.param 'R1' given twice";
    assert_eq!(text(&twice), want);
    let want = "error E0702: unknown key 'x' in F:2";
    assert_eq!(text("[live]\nx = 1\n"), want);
    assert_eq!(
        text(&format!("{PARAM}x = 1\n")),
        "error E0702: unknown key 'x' in F:4"
    );
    // A right one does not matter for the other tools.
    let dir = Dir::new("live-right");
    let file = dir.write("b.kicad_pcb", &trace(0.0));
    dir.write(CONFIG, PARAM);
    json(&info(&file));
}
