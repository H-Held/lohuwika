// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `create_part` and `get_part_template` (LoHuWiKa#114, eval C1 to C14) with a stand-in for
//! `kicad-cli`. C3 with the real one: `KICAD_CLI=<path> cargo test -p lohuwika-mcp --test
//! create_part -- --ignored`.
#![allow(clippy::unwrap_used)]

mod common;

use common::{error, mcp_command, result, temp_dir, Stdio1};
use lohuwika_layout::Options;
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::library::LibrarySet;
use lohuwika_mcp::create_part::package;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

const SOIC: &str = "SOIC-8_3.9x4.9mm_P1.27mm";
const PART: &str = "parts/generic_test_opamp.toml";
const SYMBOLS: &str = "kicad/lohuwika.kicad_sym";
const REFUSED: i64 = -32040;

/// Stand-in for `kicad-cli`: writes its arguments to `calls`; `fail`: the word in the arguments at
/// which it ends as KiCad does with a broken file.
fn kicad_cli(dir: &Path, fail: &str) -> PathBuf {
    let calls = dir.join("calls");
    #[cfg(unix)]
    {
        let p = dir.join("kicad-cli");
        let body = format!(
            "#!/bin/sh\necho \"$*\" >> '{}'\nif [ \"$1\" = '{fail}' ]; then echo 'Unable to load library' >&2; exit 2; fi\n",
            calls.display()
        );
        common::script::write_script(&p, &body);
        p
    }
    #[cfg(windows)]
    {
        let p = dir.join("kicad-cli.cmd");
        let body = format!(
            "@echo %* >> \"{}\"\r\n@if \"%1\"==\"{fail}\" (\r\n@echo Unable to load library 1>&2\r\n@exit /b 2\r\n)\r\n@exit /b 0\r\n",
            calls.display()
        );
        std::fs::write(&p, body).unwrap();
        p
    }
}

struct Setup {
    dir: PathBuf,
    library: PathBuf,
    cli: OsString,
}

fn setup(name: &str) -> Setup {
    let dir = temp_dir(&format!("part-{name}"));
    let library = dir.join("project");
    std::fs::create_dir(&library).unwrap();
    let cli = kicad_cli(&dir, "nothing").into_os_string();
    Setup { dir, library, cli }
}

impl Setup {
    fn server(&self, allow: &str) -> Stdio1 {
        let mut c = mcp_command(&self.dir);
        c.env("KICAD_CLI", &self.cli);
        let library = self.library.to_str().unwrap();
        Stdio1::start(c, &["--allow", allow, "--library", library])
    }

    fn create(&self, args: &Value) -> Value {
        self.server("read,edit").call("create_part", args.clone())
    }

    /// `args` are refused with `code` and `text`, and the library stays as it is.
    fn refused(&self, args: &Value, code: i64, text: &str) {
        let before = self.files();
        assert_eq!(error(&self.create(args)), (code, text.to_owned()));
        assert_eq!(self.files(), before, "files changed");
    }

    /// Text of every file of the library.
    fn files(&self) -> BTreeMap<String, String> {
        fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, String>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    walk(base, &p, out);
                } else {
                    let name = p.strip_prefix(base).unwrap().to_str().unwrap();
                    let text = std::fs::read_to_string(&p).unwrap();
                    out.insert(name.replace('\\', "/"), text);
                }
            }
        }
        let mut out = BTreeMap::new();
        walk(&self.library, &self.library, &mut out);
        out
    }
}

/// Every empty text of a template gets a value, the pads get their numbers in order.
fn fill(v: &mut Value, next: &mut u32) {
    match v {
        Value::Object(o) => {
            for (k, v) in o {
                match k.as_str() {
                    "number" => {
                        *next += 1;
                        *v = json!(next.to_string());
                    }
                    "default" => *v = json!(1),
                    _ if v == "" => *v = json!("text"),
                    _ => fill(v, next),
                }
            }
        }
        Value::Array(a) => a.iter_mut().for_each(|v| fill(v, next)),
        _ => {}
    }
}

/// Pad list 1 to `n`.
fn pads(n: u32) -> Value {
    (1..=n)
        .map(|k| {
            json!({"number": k.to_string(), "x_mm": f64::from(k) * 2.0, "y_mm": 0,
                "width_mm": 1, "height_mm": 1.5})
        })
        .collect()
}

/// An amplifier with the usual pads in an SOIC-8: 1, 5 and 8 have no function.
fn opamp() -> Value {
    let param = |name: &str, unit: &str, default: Value| json!({"name": name, "type": "real", "unit": unit, "default": default});
    let pin = |number: &str, name: &str, kind: &str| json!({"number": number, "name": name, "type": kind});
    let model = json!({"kind": "behavioral",
        "signals": [{"name": "v_target", "expr": "a_ol * V(inp, inn)", "tau": "{a_ol / (2 * pi * gbw)}"}],
        "outputs": [{"name": "out_stage", "source": "voltage", "nodes": ["out", "0"],
            "expr": "limit(v_target, V(vneg), V(vpos))", "r_out": "50 Ohm"}]});
    json!({
        "id": "generic_test_opamp",
        "name": "Test amplifier",
        "category": "analog/opamp",
        "description": "Invented amplifier: one pole, output within the supply.",
        "compatible": ["TEST123"],
        "source": "Datasheet X rev C, section 7.3",
        "package": SOIC,
        "pins": [
            pin("3", "inp", "input"), pin("2", "inn", "input"), pin("6", "out", "output"),
            pin("7", "vpos", "power"), pin("4", "vneg", "power"),
            {"number": ["1", "5", "8"], "type": "no_connect"},
        ],
        "model": model,
        "data": {"parameters": [param("a_ol", "1", json!(1e5)), param("gbw", "Hz", json!("1 MHz"))]},
    })
}

fn with(mut args: Value, key: &str, value: Value) -> Value {
    args[key] = value;
    args
}

fn without(mut args: Value, key: &str) -> Value {
    args.as_object_mut().unwrap().remove(key);
    args
}

fn layout() -> Value {
    json!({
        "source": {"title": "Test note TN-1", "revision": "rev. A", "section": "section 8"},
        "roles": [{"role": "vin", "pin": "1", "offset_mm": [-7.0, 0.0], "rotation_deg": 270,
            "max_distance_mm": 1.0}],
    })
}

fn strings(v: &Value) -> Vec<&str> {
    v.as_array()
        .unwrap()
        .iter()
        .map(|s| s.as_str().unwrap())
        .collect()
}

#[test]
fn c1_c12_three_files_and_no_errors() {
    let s = setup("c1");
    let a = s.create(&opamp());
    let r = result(&a);
    let footprint = format!("kicad/lohuwika.pretty/{SOIC}.kicad_mod");
    assert_eq!(strings(&r["files"]), [PART, SYMBOLS, &footprint]);
    let summary = r["libcheck"].as_str().unwrap();
    assert!(summary.starts_with("checked 1 file: 0 errors"), "{summary}");
    assert_eq!(
        strings(&r["messages"]),
        ["new library: library.toml written"]
    );
    let pins = json!({"part": "generic_test_opamp", "pins": ["3", "2", "6", "7", "4"]});
    assert_eq!(r["kicad_parts"], pins);
    let files = s.files();
    assert_eq!(files.len(), 4);
    assert!(files[PART].contains("title = \"Datasheet X rev C, section 7.3\""));
    assert_eq!(files[SYMBOLS].matches("(pin ").count(), 8);
    assert_eq!(files[&footprint].matches("(pad ").count(), 8);
    // The new library is one that LoHuWiKa takes.
    let mut found = Diagnostics::new();
    let mut set = LibrarySet::new();
    let manifest = s.library.join("library.toml");
    set.load(&mut found, manifest.to_str().unwrap(), "library.toml");
    assert_eq!(found.errors(), 0);
    assert_eq!(set.libs[0].parts[0].id, "generic_test_opamp");
    // Both files were given to KiCad, in the temporary folder.
    let calls = std::fs::read_to_string(s.dir.join("calls")).unwrap();
    let calls: Vec<&str> = calls.lines().collect();
    assert_eq!(calls.len(), 2);
    assert!(calls[0].starts_with("sym export svg --symbol generic_test_opamp"));
    assert!(calls[1].starts_with("fp export svg"));
    assert!(!calls.iter().any(|c| c.contains("project")), "{calls:?}");
}

#[test]
fn c2_an_existing_part_is_refused() {
    let s = setup("c2");
    result(&s.create(&opamp()));
    let text =
        |file: &str| format!("error E1430: part 'generic_test_opamp' already exists in {file}");
    s.refused(&opamp(), REFUSED, &text(PART));
    // Only the symbol is left.
    std::fs::remove_file(s.library.join(PART)).unwrap();
    s.refused(&opamp(), REFUSED, &text(SYMBOLS));
}

#[test]
fn a_second_part_leaves_the_first_one_alone() {
    let s = setup("second");
    result(&s.create(&opamp()));
    let before = s.files();
    let a = s.create(&with(opamp(), "id", json!("generic_other")));
    let r = result(&a);
    assert_eq!(strings(&r["files"]), ["parts/generic_other.toml", SYMBOLS]);
    let used =
        format!("footprint kicad/lohuwika.pretty/{SOIC}.kicad_mod was there and is used as it is");
    assert_eq!(strings(&r["messages"]), [used]);
    let after = s.files();
    for (name, text) in &before {
        if name != SYMBOLS {
            assert_eq!(&after[name], text, "{name}");
        }
    }
    let old = before[SYMBOLS]
        .trim_end()
        .strip_suffix(')')
        .unwrap()
        .trim_end();
    assert!(after[SYMBOLS].starts_with(old));
    // A pad list cannot take the name of a footprint that is there.
    let own = with(with(opamp(), "id", json!("generic_third")), "pads", pads(8));
    let text = format!(
        "error E1430: footprint '{SOIC}' already exists in kicad/lohuwika.pretty/{SOIC}.kicad_mod"
    );
    s.refused(&own, REFUSED, &text);
}

#[test]
fn c4_pins_and_pads_have_to_match() {
    let s = setup("c4");
    let own = without(opamp(), "package");
    let text = |t: &str| format!("error E1432: pin {t}");
    s.refused(
        &with(own.clone(), "pads", pads(7)),
        REFUSED,
        &text("'8' in symbol but not in footprint"),
    );
    s.refused(
        &with(own.clone(), "pads", pads(9)),
        REFUSED,
        &text("'9' in footprint but not in symbol"),
    );
    let mut far = layout();
    far["roles"][0]["pin"] = json!("77");
    s.refused(
        &with(opamp(), "reference_layout", far),
        REFUSED,
        &text("'77' in reference_layout but not in footprint"),
    );
    // With eight pads the same call works; the footprint has the name of the part.
    let a = s.create(&with(own, "pads", pads(8)));
    let files = strings(&result(&a)["files"]);
    assert_eq!(
        files[2],
        "kicad/lohuwika.pretty/generic_test_opamp.kicad_mod"
    );
}

#[test]
fn c5_other_ids_are_refused() {
    let s = setup("c5");
    let text = "error E1431: part id must start with 'generic_'";
    s.refused(&with(opamp(), "id", json!("opa_test")), REFUSED, text);
    let text = "error E1431: part id must be 'generic_' and 1 to 100 of a-z, 0-9 and _";
    for id in ["generic_", "generic_A", "generic_../../x", "generic_a\"b"] {
        s.refused(&with(opamp(), "id", json!(id)), REFUSED, text);
    }
}

#[test]
fn c6_unknown_packages_are_refused() {
    let s = setup("c6");
    for name in [
        "FOO-99",
        "SOIC-8_4.0x4.9mm_P1.27mm",
        "SOIC-7_3.9x4.9mm_P1.27mm",
    ] {
        let text = format!("error E1433: unknown package '{name}'; give a pad list");
        s.refused(&with(opamp(), "package", json!(name)), REFUSED, &text);
    }
}

/// Board and place of C1 as in `lohuwika-layout`, test `reference_layout`.
#[test]
fn c7_the_reference_layout_is_stored_and_read() {
    let s = setup("c7");
    let args = with(
        with(without(opamp(), "package"), "pads", pads(8)),
        "reference_layout",
        layout(),
    );
    let a = s.create(&args);
    let messages = strings(&result(&a)["messages"]);
    let line = "reference layout stored (Test note TN-1, rev. A, section 8)";
    assert!(messages.contains(&line), "{messages:?}");

    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lohuwika-layout/tests/fixtures");
    let board = s.library.join("b.kicad_pcb");
    std::fs::copy(fixtures.join("converter.kicad_pcb"), &board).unwrap();
    let config = format!(
        "[[ic]]\nref = \"U1\"\npart = \"{PART}\"\n\
         [[decoupling]]\ncap = \"C1\"\nic = \"U1\"\npower_pin = \"U1.1\"\nrole = \"vin\"\n"
    );
    std::fs::write(s.library.join("lohuwika-layout.toml"), config).unwrap();
    let mut options = Options::new("decoupling", board);
    options.json = true;
    options.reference = true;
    let out = lohuwika_layout::run(&options).unwrap();
    let v: Value = serde_json::from_str(&out.stdout).unwrap();
    let rows = v["results"]["reference"].as_array().unwrap();
    assert_eq!(rows.len(), 1, "{v}");
    assert_eq!(
        (&rows[0]["name"], &rows[0]["cap"]),
        (&json!("U1:vin"), &json!("C1"))
    );
}

#[test]
fn c8_no_line_without_a_reference_layout() {
    let s = setup("c8");
    let a = s.create(&opamp());
    let messages = strings(&result(&a)["messages"]);
    assert!(!messages.iter().any(|m| m.contains("reference layout")));
    assert!(!s.files()[PART].contains("reference_layout"));
}

const CATEGORIES: [&str; 11] = [
    "resistor",
    "capacitor",
    "inductor",
    "diode",
    "led",
    "bjt",
    "mosfet",
    "opamp",
    "comparator",
    "linear_regulator",
    "switch",
];

/// With a value in every empty text the template is a part without errors.
#[test]
fn c9_every_template_is_complete() {
    let s = setup("c9");
    let mut server = s.server("read,edit");
    for category in CATEGORIES {
        let a = server.call("get_part_template", json!({"category": category}));
        let mut args = result(&a).clone();
        let mut count = 0;
        fill(&mut args, &mut count);
        args["id"] = json!(format!("generic_{category}_x"));
        args["package"] = json!(format!("{category}_x"));
        args["pads"] = pads(count);
        let a = server.call("create_part", args);
        let summary = result(&a)["libcheck"].as_str().unwrap();
        assert!(
            summary.starts_with("checked 1 file: 0 errors"),
            "{category}: {summary}"
        );
    }
}

#[test]
fn c10_unknown_category_lists_the_known_ones() {
    let s = setup("c10");
    let a = s
        .server("read")
        .call("get_part_template", json!({"category": "nope"}));
    let text = format!(
        "unknown category 'nope'; categories: {}",
        CATEGORIES.join(", ")
    );
    assert_eq!(error(&a), (-32602, text));
}

#[test]
fn c11_a_long_source_is_refused() {
    let s = setup("c11");
    let text = "error E1434: source text over 300 characters; cite, do not copy";
    s.refused(
        &with(opamp(), "source", json!("x".repeat(400))),
        REFUSED,
        text,
    );
    let table = |n: usize| json!({"kind": "estimate", "title": "Test", "notes": "ä".repeat(n)});
    s.refused(&with(opamp(), "source", table(301)), REFUSED, text);
    let mut long = layout();
    long["source"]["section"] = json!("x".repeat(301));
    s.refused(&with(opamp(), "reference_layout", long), REFUSED, text);
    // 300 characters, not bytes.
    result(&s.create(&with(opamp(), "source", table(300))));
}

#[test]
fn c13_c14_reading_is_not_enough_to_create() {
    let s = setup("c13");
    let mut server = s.server("read");
    let a = server.call("create_part", opamp());
    let text = "permission denied: tool create_part needs level edit, session has read";
    assert_eq!(error(&a), (-32001, text.to_owned()));
    assert!(s.files().is_empty());
    let a = server.call("get_part_template", json!({"category": "opamp"}));
    let t = result(&a);
    assert_eq!(t["category"], "analog/opamp");
    assert_eq!(t["pins"].as_array().unwrap().len(), 5);
}

/// R3: errors of the part file, of KiCad and of the library leave everything as it was.
#[test]
fn a_failed_check_writes_nothing() {
    let mut s = setup("failed");
    let mut bad = opamp();
    bad["model"]["outputs"][0]["nodes"][0] = json!("nowhere");
    let (code, text) = error(&s.create(&bad));
    assert_eq!(code, REFUSED);
    let start = "the part file has errors, nothing was written\n";
    assert!(text.starts_with(start) && text.contains("E0040"), "{text}");
    assert!(s.files().is_empty());

    for kind in ["sym", "fp"] {
        s.cli = kicad_cli(&s.dir, kind).into_os_string();
        let text = "kicad-cli failed with exit code 2: Unable to load library";
        s.refused(&opamp(), -32009, text);
    }
    s.cli = s.dir.join("none").into_os_string();
    let text = format!(
        "kicad-cli not found at {} (KICAD_CLI)",
        s.dir.join("none").display()
    );
    s.refused(&opamp(), -32002, &text);
}

#[test]
fn a_library_that_does_not_take_the_part_is_named() {
    let s = setup("manifest");
    let manifest = |parts: &str| {
        let text = format!(
            "format_version = \"0.2\"\n[library]\nname = \"x\"\nversion = \"0.1.0\"\n\
             description = \"x\"\nlicense = \"CC-BY-4.0\"\nparts = [{parts}]\n"
        );
        std::fs::write(s.library.join("library.toml"), text).unwrap();
    };
    manifest("\"others/*.toml\"");
    let text = format!("library.toml does not list {PART}; add \"parts/*.toml\" to 'parts'");
    s.refused(&opamp(), -32009, &text);
    manifest("\"parts/*.toml\"");
    std::fs::create_dir(s.library.join("kicad")).unwrap();
    std::fs::write(s.library.join(SYMBOLS), "(footprint \"x\")").unwrap();
    let text = format!("cannot use {SYMBOLS}: no kicad_symbol_lib");
    s.refused(&opamp(), -32009, &text);
}

#[test]
fn without_a_library_the_option_is_named() {
    let dir = temp_dir("part-none");
    let mut server = Stdio1::start(mcp_command(&dir), &["--allow", "edit"]);
    let a = server.call("create_part", opamp());
    let text = "no library of the project; start with --library <dir>";
    assert_eq!(error(&a), (-32009, text.to_owned()));
}

#[test]
fn wrong_input_is_named() {
    let s = setup("input");
    let bad = |args: Value, text: &str| s.refused(&args, -32602, text);
    bad(
        with(opamp(), "source", json!(1)),
        "argument 'source' must be a string or an object",
    );
    bad(
        with(opamp(), "pins", json!([1])),
        "argument 'pins' must be a list of objects",
    );
    bad(
        without(opamp(), "package"),
        "missing argument 'package' or 'pads'",
    );
    let mut twice = opamp();
    twice["pins"][0]["number"] = json!(2);
    bad(twice, "pin number '2' is given twice");
    let mut kind = opamp();
    kind["pins"][0]["type"] = json!("inout");
    bad(
        kind,
        "pin 1 of 'pins' needs type: one of power, ground, input, output, bidirectional, analog, \
         no_connect",
    );
    let mut curve = opamp();
    curve["data"]["tests"] = json!([{"expect": [{"file": "/etc/hostname"}]}]);
    bad(
        curve,
        "a data file ('file') cannot be stored with create_part",
    );
    let mut other = opamp();
    other["data"]["part"] = json!({});
    bad(
        other,
        "unknown table 'part' in 'data'; tables: ratings, limits, parameters, drives, features, \
         power, peaks, inductor, fuse, registers, tests",
    );
    let mut hole = pads(8);
    hole[0]["drill_mm"] = json!(3);
    bad(
        with(opamp(), "pads", hole),
        "pad 1 of 'pads': the drill is larger than the pad",
    );
    let name = with(with(opamp(), "pads", pads(8)), "package", json!("../x"));
    bad(
        name,
        "the name of a footprint has 1 to 100 of A-Z, a-z, 0-9, _, - and .",
    );
}

#[test]
fn power_states_are_stored() {
    let s = setup("power");
    let mut args = opamp();
    args["data"]["power"] = json!({"nodes": ["vpos", "vneg"]});
    args["power_states"] = json!([{"domain": "chip", "state": "on", "current_a": "1 mA"}]);
    result(&s.create(&args));
    assert!(s.files()[PART].contains("[[power_states]]\ndomain = \"chip\"\nstate = \"on\"\n"));
}

/// IPC-7351B by hand for the SOIC-8 (span 5.8 to 6.2, foot 0.4 to 1.27, lead 0.31 to 0.51):
/// outer = 5.8 + 0.7 + sqrt(0.4^2 + 0.1^2 + 0.05^2) = 6.9153
/// inner: most 5.4, least 3.26, likely spread sqrt(0.4^2 + 2 * 0.87^2) = 1.2936,
///   5.4 - (2.14 - 1.2936) / 2 = 4.9768, - 0.7 - sqrt(1.2936^2 + 0.0125) = 2.9784
/// pad: length (6.9153 - 2.9784) / 2 = 1.97, middle (6.9153 + 2.9784) / 4 = 2.47
/// width 0.31 + 0.06 + sqrt(0.2^2 + 0.0125) = 0.60
#[test]
fn the_pads_of_a_soic_follow_ipc_7351() {
    let p = package::named(SOIC).unwrap();
    let first = &p.pads[0];
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.006, "{a} {b}");
    near(first.x, -2.47);
    near(first.y, -1.905);
    near(first.w, 1.97);
    near(first.h, 0.6);
    // Against the clock: 4 at the bottom left, 5 opposite, 8 opposite of 1.
    let at = |n: usize| {
        (
            p.pads[n - 1].number.as_str(),
            p.pads[n - 1].x > 0.0,
            p.pads[n - 1].y > 0.0,
        )
    };
    assert_eq!(at(4), ("4", false, true));
    assert_eq!(at(5), ("5", true, true));
    assert_eq!(at(8), ("8", true, false));
}

const PACKAGES: [&str; 14] = [
    SOIC,
    "SOIC-16_7.5x10.3mm_P1.27mm",
    "SSOP-16_3.9x4.9mm_P0.635mm",
    "SSOP-20_5.3x7.2mm_P0.65mm",
    "TSSOP-16-1EP_4.4x5mm_P0.65mm_EP3x3mm",
    "MSOP-8_3x3mm_P0.65mm",
    "MSOP-10_3x3mm_P0.5mm",
    "LQFP-48_7x7mm_P0.5mm",
    "TQFP-32_7x7mm_P0.8mm",
    "QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
    "DFN-8-1EP_3x3mm_P0.65mm_EP1.6x2.4mm",
    "SOT-23",
    "SOT-23-5",
    "R_0603_1608Metric",
];

/// Two pads of different pins are never closer than 0.15 mm; all pins are there once.
#[test]
fn the_pads_of_every_package_keep_their_distance() {
    for name in PACKAGES {
        let p = package::named(name).unwrap_or_else(|| panic!("{name}"));
        for (k, a) in p.pads.iter().enumerate() {
            assert_eq!(a.number, (k + 1).to_string(), "{name}");
            assert!(a.w > 0.1 && a.h > 0.1, "{name} {a:?}");
            for b in &p.pads[k + 1..] {
                let gap = ((a.x - b.x).abs() - (a.w + b.w) / 2.0)
                    .max((a.y - b.y).abs() - (a.h + b.h) / 2.0);
                assert!(gap > 0.149, "{name}: {a:?} {b:?} {gap}");
            }
        }
    }
    for name in [
        "",
        "SOIC",
        "QFN-16_3x3mm_P0.5mm_EP1.7x1.7mm",
        "LQFP-48_7x7mm_P0.4mmx",
        "SOIC-400_3.9x4.9mm_P1.27mm",
    ] {
        assert!(package::named(name).is_none(), "{name}");
    }
}

/// LoHuWiKa#380: many pins on a small body. The heel at the corners is shorter, the toe is not.
#[test]
fn t380_rows_keep_their_distance_at_the_corners() {
    for (name, outer) in [
        ("QFN-12_2x2mm_P0.5mm", 2.0),
        ("QFN-20_3x3mm_P0.4mm", 3.0),
        ("QFN-24_3x3mm_P0.4mm", 3.0),
        ("QFN-24-1EP_3x3mm_P0.4mm_EP1.7x1.7mm", 3.0),
        ("QFN-32_4x4mm_P0.4mm", 4.0),
        ("QFN-32-1EP_4x4mm_P0.4mm_EP2.65x2.65mm", 4.0),
        ("QFN-40_5x5mm_P0.4mm", 5.0),
        ("LQFP-64_7x7mm_P0.4mm", 9.0),
    ] {
        let p = package::named(name).unwrap_or_else(|| panic!("{name}"));
        for (k, a) in p.pads.iter().enumerate() {
            assert!(a.w > 0.12 && a.h > 0.12, "{name} {a:?}");
            for b in &p.pads[k + 1..] {
                let gap = ((a.x - b.x).abs() - (a.w + b.w) / 2.0)
                    .max((a.y - b.y).abs() - (a.h + b.h) / 2.0);
                assert!(gap > 0.149, "{name}: {a:?} {b:?} {gap}");
            }
        }
        // The pads go past the lead ends, and stay longer than wide.
        let first = &p.pads[0];
        assert!(first.x - first.w / 2.0 < -outer / 2.0 - 0.2, "{name}");
        assert!(first.w > first.h, "{name} {first:?}");
    }
    let s = setup("t380-quad");
    for name in [
        "QFN-28-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
        "LQFP-100_14x20mm_P0.65mm",
    ] {
        let text = format!("error E1433: unknown package '{name}'; give a pad list");
        s.refused(&with(opamp(), "package", json!(name)), REFUSED, &text);
    }
}

#[test]
fn t380_a_hole_is_smaller_than_its_pad() {
    let s = setup("t380-hole");
    let pad = |w: f64, h: f64, shape: &str, drill: f64| {
        let mut list = pads(8);
        list[0] = json!({"number": "1", "x_mm": -5, "y_mm": 0, "width_mm": w, "height_mm": h,
            "shape": shape, "drill_mm": drill});
        with(with(opamp(), "pads", list), "package", json!("own_8"))
    };
    let large = "pad 1 of 'pads': the drill is larger than the pad";
    s.refused(&pad(1.0, 3.0, "oval", 2.0), -32602, large);
    s.refused(&pad(3.0, 1.0, "rect", 1.0), -32602, large);
    let round = "pad 1 of 'pads': a circle needs width_mm equal to height_mm";
    s.refused(&pad(2.0, 3.0, "circle", 1.0), -32602, round);
    result(&s.create(&pad(1.0, 3.0, "oval", 0.9)));
    // Nobody calculated these pads.
    let file = &s.files()["kicad/lohuwika.pretty/own_8.kicad_mod"];
    assert!(
        file.contains("(descr \"own_8, pads as given to create_part\")"),
        "{file}"
    );
    let s = setup("t380-known");
    result(&s.create(&opamp()));
    let file = &s.files()[&format!("kicad/lohuwika.pretty/{SOIC}.kicad_mod")];
    assert!(
        file.contains(&format!("(descr \"{SOIC}, IPC-7351 level B\")")),
        "{file}"
    );
}

#[test]
fn t380_the_source_of_a_fuse_point_is_a_citation() {
    let s = setup("t380-source");
    let curve = |n: usize| {
        let mut args = opamp();
        args["data"]["fuse"] =
            json!({"curve": [{"multiple": 2, "t_max": 1, "source": "x".repeat(n)}]});
        args
    };
    let text = "error E1434: source text over 300 characters; cite, do not copy";
    s.refused(&curve(301), REFUSED, text);
    // With 300 the next check answers: the rest of the table is missing.
    let e = error(&s.create(&curve(300)));
    assert!(e.0 == REFUSED && !e.1.contains("E1434"), "{e:?}");
}

#[test]
fn t380_long_ids_and_many_pins() {
    let s = setup("t380-limits");
    let id = format!("generic_{}", "x".repeat(100));
    let args = with(without(opamp(), "package"), "pads", pads(8));
    result(&s.create(&with(args.clone(), "id", json!(id))));
    assert!(s
        .files()
        .contains_key(&format!("kicad/lohuwika.pretty/{id}.kicad_mod")));
    // Another name of that length is refused as before.
    let name = with(args, "package", json!("y".repeat(101)));
    let text = "the name of a footprint has 1 to 100 of A-Z, a-z, 0-9, _, - and .";
    s.refused(&name, -32602, text);
    // The limit comes before the search for a number that is there twice.
    let numbers: Vec<u32> = (0..2000).chain([0]).collect();
    let many = json!([{"number": numbers, "type": "no_connect"}]);
    s.refused(&with(opamp(), "pins", many), -32602, "more than 2000 pins");
}

/// The symbol library is a link to a file for several projects.
#[cfg(unix)]
#[test]
fn t380_a_linked_symbol_library_stays_a_link() {
    let s = setup("t380-link");
    result(&s.create(&opamp()));
    let (link, shared) = (s.library.join(SYMBOLS), s.dir.join("shared.kicad_sym"));
    std::fs::rename(&link, &shared).unwrap();
    std::os::unix::fs::symlink(&shared, &link).unwrap();
    result(&s.create(&with(opamp(), "id", json!("generic_second"))));
    assert!(link.is_symlink());
    let text = std::fs::read_to_string(&shared).unwrap();
    assert!(text.contains("generic_test_opamp") && text.contains("generic_second"));
}

/// C3: the real `kicad-cli` of KiCad 10 loads the symbol and the footprint of every package.
#[test]
#[ignore = "needs kicad-cli of KiCad 10 in KICAD_CLI"]
fn c3_the_real_kicad_loads_symbol_and_footprint() {
    let mut s = setup("c3");
    s.cli = std::env::var_os("KICAD_CLI").unwrap();
    result(&s.create(&opamp()));
    for (k, name) in PACKAGES.iter().enumerate().skip(1) {
        let count = package::named(name).unwrap().pads.len();
        let numbers: Vec<String> = (3..=count).map(|n| n.to_string()).collect();
        let mut pins = vec![
            json!({"number": 1, "name": "p", "type": "analog"}),
            json!({"number": 2, "name": "n", "type": "analog"}),
        ];
        if count > 2 {
            pins.push(json!({"number": numbers, "type": "no_connect"}));
        }
        let args = json!({"id": format!("generic_r{k}"), "name": "R \"x\" \\ µ", "category": "passive/resistor",
            "description": "Test", "source": "Test", "package": name, "pins": pins,
            "model": {"kind": "primitive", "element": "R", "nodes": ["p", "n"], "params": {"r": 1000}}});
        result(&s.create(&args));
    }
    assert_eq!(
        s.files()[SYMBOLS].matches("(symbol \"generic_r").count(),
        13 * 3
    );
}
