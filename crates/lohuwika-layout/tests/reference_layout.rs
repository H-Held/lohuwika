// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#101: pins of a list, hot loops of a DC-DC converter and the reference layout of a library
//! part (eval C1 to C4, C7 to C15). Boards: `fixtures/README.md`. The reference layouts are invented.

mod common;

use std::fs;

use common::{error, fixture, json, Dir};
use lohuwika_layout::{run, Options, EXIT_INPUT, EXIT_OK, EXIT_USAGE};
use serde_json::{json as value, Value};

const CONFIG: &str = "lohuwika-layout.toml";
/// Input and output loop of `converter.kicad_pcb`.
const HOT: &str = "[[hot_loop]]\nic = \"U1\"\ninput_cap = \"C1\"\nvin_pin = \"U1.1\"\n\
                   gnd_pin = \"U1.3\"\n";
const OUTPUT: &str = "switch_pin = \"U1.2\"\ninductor = \"L1\"\noutput_cap = \"C2\"\n";
const FOUR_PINS: &str = "[[decoupling]]\nic = \"U1\"\n\
                         power_pins = [\"U1.1\", \"U1.7\", \"U1.13\", \"U1.19\"]\n";
const FOUR_CAPS: &str = "caps = [\"C1\", \"C2\", \"C3\", \"C4\"]\n";
const VIN_CAP: &str = "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\npower_pin = \"U1.1\"\n";
const PART: &str = "[[ic]]\nref = \"U1\"\npart = \"parts/buck.toml\"\n";
/// C1 of `converter.kicad_pcb`: from U1 (0, 7) mm on the board, U1 is turned by 90 degrees.
const VIN_ROLE: &str = "[[reference_layout.roles]]\nrole = \"vin\"\npin = \"1\"\n\
                        offset_mm = [-7.0, 0.0]\nrotation_deg = 270\nmax_distance_mm = 1.0\n";
const PLACE_C1: &str = "(at 25 27 0)";

fn text(name: &str) -> String {
    fs::read_to_string(fixture(name)).expect("fixture")
}

/// `text` with `from`, which must be there once, replaced.
fn changed(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// A part file with the roles `roles`; without any: no reference layout.
fn part(roles: &str) -> String {
    let layout = if roles.is_empty() {
        String::new()
    } else {
        format!(
            "[reference_layout.source]\ntitle = \"Test note TN-1\"\nrevision = \"rev. A\"\n\
             section = \"section 8\"\n{roles}"
        )
    };
    format!(
        "format_version = \"0.2\"\n[part]\nid = \"generic_test_buck\"\nname = \"Test\"\n\
         version = \"0.1.0\"\ncategory = \"power/buck\"\ndescription = \"Invented part.\"\n\
         author = \"The LoHuWiKa Authors\"\nlicense = \"CC-BY-4.0\"\nquality = \"draft\"\n\
         [part.source]\nkind = \"estimate\"\ntitle = \"Test\"\n\
         [[pins]]\nname = \"p\"\nrole = \"analog\"\n[[pins]]\nname = \"n\"\nrole = \"analog\"\n\
         {layout}[model]\nkind = \"primitive\"\nelement = \"R\"\nnodes = [\"p\", \"n\"]\n\
         params = {{ r = 1000 }}\n"
    )
}

struct Setup {
    dir: Dir,
    options: Options,
}

/// Board, config and part file with `roles` in a new folder.
fn setup(name: &str, board: &str, config: &str, roles: &str) -> Setup {
    let dir = Dir::new(&format!("reference-{name}"));
    let board = dir.write("b.kicad_pcb", board);
    dir.write(CONFIG, config);
    fs::create_dir(dir.path().join("parts")).expect("folder");
    dir.write("parts/buck.toml", &part(roles));
    let mut options = Options::new("decoupling", board);
    options.json = true;
    Setup { dir, options }
}

fn answer(name: &str, board: &str, config: &str) -> Value {
    json(&setup(name, board, config, "").options)
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

fn list(v: &Value) -> &Vec<Value> {
    v.as_array().expect("list")
}

/// Entry `name` of a list.
fn named<'a>(v: &'a Value, name: &str) -> &'a Value {
    let found = list(v).iter().find(|r| r["name"] == name);
    found.unwrap_or_else(|| panic!("no {name} in {v}"))
}

/// Kind and message of the findings.
fn findings(v: &Value) -> Vec<(&str, &str)> {
    let text = |v: &'_ Value| v.as_str().map(str::len);
    assert!(list(&v["findings"])
        .iter()
        .all(|f| text(&f["item"]) > Some(0)));
    let found = list(&v["findings"]).iter();
    found
        .map(|f| {
            let of = |key: &str| f[key].as_str().expect("text");
            (of("kind"), of("message"))
        })
        .collect()
}

/// By hand from `make_reference.py`: distances 2, 3, 1.5 and 4 mm, pads 2 mm apart.
#[test]
fn c1_one_row_per_pin_of_the_list() {
    let v = answer(
        "c1",
        &text("mcu_decap.kicad_pcb"),
        &format!("{FOUR_PINS}{FOUR_CAPS}"),
    );
    assert_eq!(list(&v["results"]["caps"]).len(), 4);
    for (cap, pin, gnd, mm) in [
        ("C1", "U1.1", "U1.2", 2.0),
        ("C2", "U1.7", "U1.8", 3.0),
        ("C3", "U1.13", "U1.14", 1.5),
        ("C4", "U1.19", "U1.20", 4.0),
    ] {
        let row = named(&v["results"]["caps"], &format!("{cap}:{pin}"));
        assert_eq!((&row["cap"], &row["ic"]), (&value!(cap), &value!("U1")));
        assert_eq!(
            (&row["power_pin"], &row["gnd_pin"]),
            (&value!(pin), &value!(gnd))
        );
        assert_eq!(number(&row["distance_mm"]), mm);
        assert_eq!(number(&row["routed"]["area_mm2"]), 2.0 * mm);
    }
    assert_eq!(
        v["results"]["summary"],
        value!({"good": 2, "ok": 2, "bad": 0})
    );
    assert_eq!((findings(&v).len(), &v["warnings"]), (0, &value!([])));
    // No new key without the new options.
    assert_eq!(v["results"].as_object().expect("object").len(), 5);
}

#[test]
fn a_shared_list_gives_the_nearest_capacitor() {
    let board = text("mcu_decap.kicad_pcb");
    let config = format!("{FOUR_PINS}caps = [\"C4\", \"C1\"]\nshared = true\n");
    let v = answer("shared", &board, &config);
    let caps = &v["results"]["caps"];
    // C4 (27, 11) and C1 (18, 18) to the pins (20, 18), (23, 25), (30, 22), (27, 15).
    for (pin, cap, mm) in [
        ("U1.1", "C1", 2.0),
        ("U1.7", "C1", 8.6023),
        ("U1.13", "C4", 11.4018),
        ("U1.19", "C4", 4.0),
    ] {
        let row = named(caps, &format!("C4+C1:{pin}"));
        assert_eq!(
            (&row["cap"], number(&row["distance_mm"])),
            (&value!(cap), mm)
        );
    }
    // One capacitor for all pins.
    let v = answer("one", &board, &format!("{FOUR_PINS}cap = \"C1\"\n"));
    let row = named(&v["results"]["caps"], "C1:U1.7");
    assert_eq!(number(&row["distance_mm"]), 8.6023);
    // None on the net of the pin: the first one with the finding of 034.
    let config = "[[decoupling]]\nic = \"U1\"\npower_pins = [\"U1.3\"]\ncaps = [\"C2\", \"C1\"]\nshared = true\n";
    let v = answer("no-net", &board, config);
    let want = "pin U1.3 is not on the net of C2.1";
    assert_eq!(findings(&v), [("decoupling_net", want)]);
}

#[test]
fn a_pin_of_a_group() {
    let more = "[[group]]\nname = \"g\"\nmembers = [\"C3:U1.13\"]\n";
    let config = format!("{FOUR_PINS}{FOUR_CAPS}{more}");
    let mut s = setup("group", &text("mcu_decap.kicad_pcb"), &config, "");
    s.options.group = Some("g".to_owned());
    let v = json(&s.options);
    assert_eq!(list(&v["results"]["caps"]).len(), 1);
    assert_eq!(v["results"]["caps"][0]["name"], "C3:U1.13");
    // An entry for the same parts wins over --assign.
    s.options.group = None;
    s.options.assign = Some("C3:U1".to_owned());
    assert_eq!(list(&json(&s.options)["results"]["caps"]).len(), 4);
}

#[test]
fn c2_a_listed_pin_that_is_not_on_the_board_is_e1320() {
    let config = "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\npower_pins = [\"U1.99\"]\n";
    let s = setup("c2", &text("mcu_decap.kicad_pcb"), config, "");
    let e = error(&s.options);
    let want = "error E1320: pad 'U1.99' not found on the board";
    assert_eq!((e.to_string().as_str(), e.exit), (want, EXIT_INPUT));
}

/// By hand: 4 x 4 mm and the detour of the ground 0.5 x 4 mm.
#[test]
fn c3_input_loop_of_a_converter() {
    let v = answer("c3", &text("converter.kicad_pcb"), HOT);
    let r = &v["results"];
    assert_eq!(list(&r["hot_loops"]).len(), 1);
    let row = named(&r["hot_loops"], "hot:C1:U1.1:input");
    assert_eq!(row["pads"], value!(["C1.1", "U1.1", "U1.3", "C1.2"]));
    let (p, c) = (&row["placement"], &row["routed"]);
    assert_eq!(
        (number(&p["area_mm2"]), number(&p["perimeter_mm"])),
        (16.0, 16.0)
    );
    assert_eq!(
        (number(&c["area_mm2"]), number(&c["length_mm"])),
        (18.0, 17.0)
    );
    assert_eq!((&c["vias"], number(&c["width_mm"])), (&value!(0), 1.0));
    assert!(number(&c["L_nH"]) > 0.0, "{c}");
    assert_eq!(
        (&row["rating"], &row["rated_by"]),
        (&value!("good"), &value!("routed"))
    );
    assert_eq!(
        (&row["loop"], &row["ic"]),
        (&value!("input"), &value!("U1"))
    );
    assert_eq!(r["hot_loop_rules"], "default");
    assert_eq!(
        r["hot_loop_limits"],
        value!({"good_area_mm2": 20.0, "ok_area_mm2": 50.0})
    );
    assert_eq!((findings(&v).len(), &v["warnings"]), (0, &value!([])));
}

/// By hand: 10 x 11 mm less the triangle of 4 x 6 mm that the way through the IC cuts off.
#[test]
fn c13_output_loop_of_a_converter() {
    let v = answer(
        "c13",
        &text("converter.kicad_pcb"),
        &format!("{HOT}{OUTPUT}"),
    );
    let loops = &v["results"]["hot_loops"];
    // Worst first.
    assert_eq!(loops[0]["name"], "hot:C1:U1.1:output");
    assert_eq!(loops[1]["name"], "hot:C1:U1.1:input");
    let pads = value!(["U1.2", "L1.1", "L1.2", "C2.1", "C2.2", "U1.3"]);
    assert_eq!(loops[0]["pads"], pads);
    assert_eq!(number(&loops[0]["routed"]["area_mm2"]), 98.0);
    // 5 + 10 + 8 + 3 + 6 mm and the way through the IC.
    assert_eq!(number(&loops[0]["routed"]["length_mm"]), 39.2111);
    assert_eq!(loops[0]["rating"], "bad");
    assert_eq!(findings(&v).len(), 0);
}

#[test]
fn hot_loop_rules_and_open_loops() {
    let board = text("converter.kicad_pcb");
    for (rules, rating) in [
        ("good_area_mm2 = 18.0", "good"),
        ("good_area_mm2 = 17.99", "ok"),
        ("good_area_mm2 = 5\nok_area_mm2 = 17.99", "bad"),
    ] {
        let v = answer(
            "rules",
            &board,
            &format!("{HOT}[hot_loop_rules]\n{rules}\n"),
        );
        assert_eq!(v["results"]["hot_loops"][0]["rating"], rating, "{rules}");
        assert_eq!(v["results"]["hot_loop_rules"], "custom");
    }
    // Without the track to VIN the placement counts.
    let start = "  (segment (start 23 27) (end 23 23) (width 1) (layer \"F.Cu\") (net \"VIN\"))\n";
    let v = answer("open", &changed(&board, start, ""), HOT);
    let row = &v["results"]["hot_loops"][0];
    assert_eq!(
        (&row["routed"], &row["rated_by"]),
        (&Value::Null, &value!("placement only"))
    );
    assert_eq!(row["open"], "C1.1 to U1.1");
}

#[test]
fn c4_c15_pins_on_a_wrong_net_are_findings() {
    let board = text("converter.kicad_pcb");
    let all = format!("{HOT}{OUTPUT}");
    for (name, from, to, want) in [
        (
            "c4",
            "switch_pin = \"U1.2\"",
            "switch_pin = \"U1.4\"",
            "switch_pin U1.4 is not on a net of L1",
        ),
        (
            "c15",
            "vin_pin = \"U1.1\"",
            "vin_pin = \"U1.4\"",
            "vin_pin U1.4 is not on a net of C1",
        ),
    ] {
        let s = setup(name, &board, &changed(&all, from, to), "");
        assert_eq!(run(&s.options).expect("run").exit, EXIT_OK);
        let v = json(&s.options);
        assert_eq!(findings(&v), [("hot_loop_net_mismatch", want)]);
        // Still measured, through the pad centres.
        let loops = list(&v["results"]["hot_loops"]);
        assert_eq!(loops.len(), 2);
        for l in loops {
            assert!(number(&l["placement"]["area_mm2"]) > 0.0, "{l}");
        }
        let open = loops.iter().filter(|l| l["rated_by"] == "placement only");
        assert_eq!(open.count(), 1);
    }
    // The ground pin on another net, for both capacitors; then an output capacitor elsewhere.
    let v = answer(
        "gnd",
        &board,
        &changed(&all, "gnd_pin = \"U1.3\"", "gnd_pin = \"U1.4\""),
    );
    let want = [
        "gnd_pin U1.4 is not on a net of C1",
        "gnd_pin U1.4 is not on a net of C2",
    ];
    assert_eq!(findings(&v).iter().map(|f| f.1).collect::<Vec<_>>(), want);
    let other = board.replace(
        "(net \"VOUT\"))\n    (pad \"2\" smd rect (at 1.5",
        "(net \"X\"))\n    (pad \"2\" smd rect (at 1.5",
    );
    assert_ne!(other, board);
    let v = answer("output", &other, &all);
    let want = "C2 is not on the output net of L1";
    assert_eq!(findings(&v), [("hot_loop_net_mismatch", want)]);
}

#[test]
fn a_part_of_the_output_loop_is_a_warning() {
    let board = text("converter.kicad_pcb");
    let config = format!("{HOT}switch_pin = \"U1.4\"\ninductor = \"L1\"\n");
    let v = answer("part", &board, &config);
    let want = "'hot:C1:U1.1' has no output loop; it needs switch_pin, inductor and output_cap";
    assert_eq!(v["warnings"], value!([want]));
    assert_eq!(findings(&v)[0].1, "switch_pin U1.4 is not on a net of L1");
    assert_eq!(list(&v["results"]["hot_loops"]).len(), 1);
}

#[test]
fn c14_wrong_config_entries() {
    let s = setup("c14", &text("converter.kicad_pcb"), "", "");
    let file = s.dir.path().join(CONFIG).display().to_string();
    let invalid =
        |line: usize, what: &str| format!("error E0705: invalid config {file}:{line}: {what}");
    let key = |line: usize, key: &str| format!("error E0702: unknown key '{key}' in {file}:{line}");
    let hot = |from: &str, to: &str| changed(&format!("{HOT}{OUTPUT}"), from, to);
    let pins = |more: &str| format!("[[decoupling]]\nic = \"U1\"\npower_pins = [\"U1.1\"]\n{more}");
    let role = "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\nrole = \"vin\"\n";
    for (config, want) in [
        (
            hot("vin_pin = \"U1.1\"\n", ""),
            invalid(1, "'vin_pin' missing"),
        ),
        (
            hot("gnd_pin = \"U1.3\"\n", ""),
            invalid(1, "'gnd_pin' missing"),
        ),
        (
            hot("vin_pin = \"U1.1\"", "vin_pin = \"C1.1\""),
            invalid(1, "'vin_pin' must be a pad of U1, got 'C1.1'"),
        ),
        (
            hot("\"C2\"", "\"C1\""),
            invalid(
                1,
                "'ic', 'input_cap', 'inductor' and 'output_cap' must be different parts",
            ),
        ),
        (hot("inductor", "coil"), key(7, "coil")),
        (
            hot("\"U1.2\"", "\"U1.9\""),
            "error E0703: unknown pad 'U1.9'".to_owned(),
        ),
        (
            hot("\"L1\"", "\"L9\""),
            "error E0703: unknown ref 'L9'".to_owned(),
        ),
        (
            hot("\"L1\"", "\"U2\""),
            "error E0703: unknown ref 'U2'".to_owned(),
        ),
        (
            "[hot_loop_rules]\ngood_area_mm2 = 60\n".to_owned(),
            invalid(1, "ok_area_mm2 (50) must not be below good_area_mm2 (60)"),
        ),
        (
            "[hot_loop_rules]\nok_area_mm2 = 0\n".to_owned(),
            invalid(2, "ok_area_mm2 must be a number > 0"),
        ),
        ("[hot_loop_rules]\nok_mm = 1\n".to_owned(), key(2, "ok_mm")),
        (pins(""), invalid(1, "'cap' missing")),
        (
            pins("cap = \"C1\"\ncaps = [\"C2\"]\n"),
            invalid(1, "'cap' and 'caps' do not go together"),
        ),
        (pins("caps = []\n"), invalid(1, "'caps' is empty")),
        (
            pins("caps = [\"C1\", \"U1\"]\n"),
            invalid(1, "'caps' must not contain 'ic'"),
        ),
        (
            pins("caps = [\"C1\", \"C2\"]\n"),
            invalid(
                1,
                "2 'caps' for 1 'power_pins'; give one per pin, or shared = true",
            ),
        ),
        (
            pins("cap = \"C1\"\nshared = 1\n"),
            invalid(1, "'shared' must be true or false"),
        ),
        (
            pins("cap = \"C1\"\nrole = \"vin\"\n"),
            invalid(1, "'role' and 'power_pins' do not go together"),
        ),
        (
            pins("cap = \"C1\"\npower_pin = \"U1.1\"\n"),
            invalid(1, "'power_pin' and 'power_pins' do not go together"),
        ),
        (
            "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\npower_pins = []\n".to_owned(),
            invalid(1, "'power_pins' is empty"),
        ),
        (
            "[[decoupling]]\ncap = \"C1\"\nic = \"U1\"\npower_pins = [\"L1.1\"]\n".to_owned(),
            invalid(1, "'power_pins' must be a pad of U1, got 'L1.1'"),
        ),
        (
            "[[decoupling]]\ncaps = [\"C1\"]\nic = \"U1\"\n".to_owned(),
            invalid(1, "'caps' and 'shared' need 'power_pins'"),
        ),
        (
            format!("{role}{}", role.replace("C1", "C2")),
            invalid(5, "role 'vin' of U1 used twice"),
        ),
        (PART.repeat(2), invalid(4, "ic 'U1' used twice")),
        (changed(PART, "part =", "file ="), key(3, "file")),
        (
            changed(PART, "U1", "U7"),
            "error E0703: unknown ref 'U7'".to_owned(),
        ),
        // A part with 4 pads is no capacitor.
        (
            pins("caps = [\"C1\", \"U1\"]\nshared = true\n")
                .replace("\"U1\"\npower", "\"L1\"\npower")
                .replace("U1.1", "L1.1"),
            "error E0720: 'U1' is not a two-pad part".to_owned(),
        ),
    ] {
        s.dir.write(CONFIG, &config);
        let e = error(&s.options);
        assert_eq!((e.to_string(), e.exit), (want, EXIT_INPUT), "{config}");
    }
}

#[test]
fn c7_c8_hint_that_there_is_a_reference_layout() {
    let board = text("converter.kicad_pcb");
    let config = format!("{VIN_CAP}{PART}");
    let v = json(&setup("c7", &board, &config, VIN_ROLE).options);
    let want = "U1: manufacturer reference layout available (Test note TN-1, rev. A, section 8); \
                compare with --reference";
    assert_eq!(findings(&v), [("hint_reference_layout", want)]);
    assert!(v["results"].get("reference").is_none());
    // A part without one, and no part.
    for (name, config) in [("c8", config.as_str()), ("no-part", VIN_CAP)] {
        assert_eq!(
            findings(&json(&setup(name, &board, config, "").options)).len(),
            0
        );
    }
}

/// Answer of `--reference` for the board `text`.
fn compared(name: &str, board: &str, config: &str, roles: &str) -> Value {
    let mut s = setup(name, board, config, roles);
    s.options.reference = true;
    json(&s.options)
}

#[test]
fn c9_c10_a_capacitor_away_from_its_reference_position() {
    let board = text("converter.kicad_pcb");
    let config = format!("{VIN_CAP}{PART}");
    let v = compared("c9", &board, &config, VIN_ROLE);
    assert_eq!((findings(&v).len(), &v["warnings"]), (0, &value!([])));
    let want = value!([{
        "name": "U1:vin", "ic": "U1", "role": "vin", "pin": "U1.1", "cap": "C1",
        "x_mm": 25.0, "y_mm": 27.0, "rotation_deg": 0.0, "deviation_mm": 0.0,
        "deviation_deg": 0.0, "max_distance_mm": 1.0, "same_side": true
    }]);
    assert_eq!(v["results"]["reference"], want);
    // 4 mm away and turned by 90 degrees.
    let v = compared(
        "c10",
        &changed(&board, PLACE_C1, "(at 25 31 90)"),
        &config,
        VIN_ROLE,
    );
    let row = named(&v["results"]["reference"], "U1:vin");
    assert_eq!(
        (number(&row["deviation_mm"]), number(&row["deviation_deg"])),
        (4.0, 90.0)
    );
    let want = "U1: C1 (role 'vin') is 4.0000 mm from its reference position, limit 1.0000 mm";
    assert_eq!(findings(&v), [("reference_deviation", want)]);
    // Exactly the limit is allowed; an angle alone is no finding.
    let v = compared(
        "limit",
        &changed(&board, PLACE_C1, "(at 26 27 180)"),
        &config,
        VIN_ROLE,
    );
    assert_eq!(findings(&v).len(), 0);
    assert_eq!(
        number(&v["results"]["reference"][0]["deviation_deg"]),
        180.0
    );
    // A role without an angle.
    let free = changed(VIN_ROLE, "rotation_deg = 270\n", "");
    let v = compared("no-angle", &board, &config, &free);
    assert_eq!(v["results"]["reference"][0]["deviation_deg"], Value::Null);
}

/// The IC on the back, as KiCad flips it: y in the footprint mirrored, angles negated. On the front
/// C1 would be at (26, 27) with 30 degrees; mirrored at y = 20 that is (26, 13) with -30 degrees.
#[test]
fn reference_position_on_the_back() {
    let back = |t: &str| {
        let t = changed(
            t,
            "(footprint \"own:U1\" (layer \"F.Cu\") (at 25 20 90)",
            "(footprint \"own:U1\" (layer \"B.Cu\") (at 25 20 270)",
        );
        let c1 = "(footprint \"own:C1\" (layer \"F.Cu\") (at 25 27 0)";
        changed(
            &t,
            c1,
            "(footprint \"own:C1\" (layer \"B.Cu\") (at 26 13 330)",
        )
    };
    let board = back(&text("converter.kicad_pcb"));
    let roles = changed(VIN_ROLE, "[-7.0, 0.0]", "[-7.0, 1.0]");
    let roles = changed(&roles, "270", "-60");
    let config = format!("{VIN_CAP}{PART}");
    let v = compared("back", &board, &config, &roles);
    let row = &v["results"]["reference"][0];
    assert_eq!((number(&row["x_mm"]), number(&row["y_mm"])), (26.0, 13.0));
    assert_eq!(
        (number(&row["deviation_mm"]), number(&row["deviation_deg"])),
        (0.0, 0.0)
    );
    assert_eq!(findings(&v).len(), 0);
    // The capacitor alone on the other side.
    let other = changed(
        &board,
        "own:C1\" (layer \"B.Cu\")",
        "own:C1\" (layer \"F.Cu\")",
    );
    let v = compared("side", &other, &config, &roles);
    let want = "U1: C1 (role 'vin') is on the other side of the board than the IC";
    assert_eq!(findings(&v), [("reference_deviation", want)]);
    let row = &v["results"]["reference"][0];
    assert_eq!(
        (&row["same_side"], &row["deviation_deg"]),
        (&value!(false), &Value::Null)
    );
}

/// Roles of `mcu_decap.kicad_pcb`: pin, offset.
fn mcu_roles(list: &[(&str, &str, &str)]) -> String {
    let one = |(role, pin, offset): &(&str, &str, &str)| {
        let r = changed(VIN_ROLE, "\"vin\"", &format!("\"{role}\""));
        let r = changed(&r, "pin = \"1\"", &format!("pin = \"{pin}\""));
        changed(&r, "[-7.0, 0.0]", offset)
    };
    list.iter().map(one).collect()
}

#[test]
fn roles_and_their_capacitors() {
    let board = text("mcu_decap.kicad_pcb");
    let roles = mcu_roles(&[
        ("vdd_1", "1", "[-7, -1]"),
        ("vdd_7", "7", "[-1, 8]"),
        ("vdd_13", "13", "[6.5, 1]"),
        ("vdd_19", "19", "[1, -9]"),
    ]);
    // The pins of the entries name the roles.
    let v = compared(
        "pins",
        &board,
        &format!("{FOUR_PINS}{FOUR_CAPS}{PART}"),
        &roles,
    );
    let rows = list(&v["results"]["reference"]);
    assert!(
        rows.len() == 4 && rows.iter().all(|r| number(&r["deviation_mm"]) == 0.0),
        "{v}"
    );
    assert_eq!(findings(&v).len(), 0);
    // All pins are on one net: without a pin only one capacitor and one role are clear.
    let entry =
        |cap: &str, more: &str| format!("[[decoupling]]\ncap = \"{cap}\"\nic = \"U1\"\n{more}");
    let two = mcu_roles(&[("vdd_1", "1", "[-7, -1]"), ("vdd_7", "7", "[-1, 8]")]);
    let v = compared("net", &board, &format!("{}{PART}", entry("C1", "")), &two);
    let clear = |role: &str, pin: &str| {
        format!("U1: role '{role}' at pin {pin} fits several entries; set role or power_pin in [[decoupling]]")
    };
    let want = [clear("vdd_1", "1"), clear("vdd_7", "7")];
    let want: Vec<_> = want
        .iter()
        .map(|w| ("reference_role", w.as_str()))
        .collect();
    assert_eq!(findings(&v), want);
    // With a role the other one is clear too.
    let config = format!(
        "{}{}{PART}",
        entry("C1", "role = \"vdd_1\"\n"),
        entry("C2", "")
    );
    let v = compared("role", &board, &config, &two);
    assert_eq!(
        (list(&v["results"]["reference"]).len(), findings(&v).len()),
        (2, 0)
    );
    // A role that the config does not have, and one that the part does not have.
    let config = format!(
        "{}{}{PART}",
        entry("C1", "power_pin = \"U1.1\"\n"),
        entry("C2", "role = \"vdd_8\"\n")
    );
    let v = compared("missing", &board, &config, &two);
    let want = [
        (
            "reference_role",
            "U1: role 'vdd_8' of C2 is not in the reference layout",
        ),
        (
            "reference_role",
            "U1: role 'vdd_7' at pin 7 has no capacitor in the config",
        ),
    ];
    assert_eq!(findings(&v), want);
    assert_eq!(list(&v["results"]["reference"]).len(), 1);
    // Only the capacitors of a group, without findings about the others.
    let group = "[[group]]\nname = \"g\"\nmembers = [\"C2:U1.7\"]\n[[group]]\nname = \"none\"\nmembers = []\n";
    let mut s = setup(
        "group-roles",
        &board,
        &format!("{FOUR_PINS}{FOUR_CAPS}{PART}{group}"),
        &two,
    );
    (s.options.reference, s.options.group) = (true, Some("g".to_owned()));
    let v = json(&s.options);
    let names: Vec<_> = list(&v["results"]["reference"])
        .iter()
        .map(|r| &r["name"])
        .collect();
    assert_eq!((names, findings(&v).len()), (vec![&value!("U1:vdd_7")], 0));
    s.options.group = Some("none".to_owned());
    assert_eq!(json(&s.options)["results"]["reference"], value!([]));
}

#[test]
fn reference_without_a_usable_part() {
    let board = text("converter.kicad_pcb");
    let v = compared("no-ic", &board, VIN_CAP, "");
    let want = "--reference needs [[ic]] entries with ref and part in the config";
    assert_eq!(
        (&v["warnings"], &v["results"]["reference"]),
        (&value!([want]), &value!([]))
    );
    let v = compared("no-layout", &board, &format!("{VIN_CAP}{PART}"), "");
    let want = "U1: 'parts/buck.toml' has no [reference_layout]";
    assert_eq!(v["warnings"], value!([want]));
    // A part file with an error, also without --reference; a file that is not there.
    let bad = changed(VIN_ROLE, "[-7.0, 0.0]", "[1]");
    let config = format!("{VIN_CAP}{PART}");
    let s = setup("bad-part", &board, &config, &bad);
    let e = error(&s.options);
    let want = "error E1321: cannot use part file 'parts/buck.toml' of U1: E0006: `offset_mm` in \
                role `vin` must be [x, y], two numbers in mm";
    assert_eq!((e.to_string().as_str(), e.exit), (want, EXIT_INPUT));
    s.dir
        .write(CONFIG, &changed(&config, "buck.toml", "none.toml"));
    let want = "error E1321: cannot use part file 'parts/none.toml' of U1: E0002: cannot read file";
    assert_eq!(error(&s.options).to_string(), want);
    let mut o = Options::new("loops", fixture("converter.kicad_pcb"));
    o.reference = true;
    let e = error(&o);
    let want = "error E0706: --reference is an option of the tool decoupling, not 'loops'";
    assert_eq!((e.to_string().as_str(), e.exit), (want, EXIT_USAGE));
}

/// Every `trend` in `v`.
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

#[test]
fn c11_c12_compare_with_a_moved_capacitor() {
    let good = text("converter.kicad_pcb");
    // 4 mm further away with its track; the ground track goes along.
    let moved = changed(&good, PLACE_C1, "(at 25 31 0)");
    let moved = changed(
        &moved,
        "(start 23 27) (end 23 23)",
        "(start 23 31) (end 23 23)",
    );
    let moved = changed(&moved, "(end 27.5 27)", "(end 27.5 31)");
    let moved = changed(
        &moved,
        "(start 27.5 27) (end 27 27)",
        "(start 27.5 31) (end 27 31)",
    );
    let config = format!("{VIN_CAP}{HOT}{PART}");
    let against = |name: &str, before: &str, now: &str| {
        let mut s = setup(name, before, &config, VIN_ROLE);
        (s.options.reference, s.options.save_baseline) = (true, true);
        json(&s.options);
        s.dir.write("b.kicad_pcb", now);
        (s.options.save_baseline, s.options.compare) = (false, true);
        json(&s.options)
    };
    for (name, before, now, trend) in [
        ("worse", &good, &moved, "worse"),
        ("better", &moved, &good, "better"),
    ] {
        let v = against(name, before, now);
        let r = &v["results"];
        let hot = named(&r["hot_loops"], "hot:C1:U1.1:input");
        for x in [
            &named(&r["reference"], "U1:vin")["deviation_mm"],
            &hot["placement"]["area_mm2"],
            &hot["routed"]["area_mm2"],
            &hot["routed"]["length_mm"],
        ] {
            assert_eq!(x["trend"], trend, "{r}");
        }
    }
    let mut all = Vec::new();
    trends(&against("same", &good, &good)["results"], &mut all);
    assert!(all.len() > 20 && all.iter().all(|t| t == "same"), "{all:?}");
}
