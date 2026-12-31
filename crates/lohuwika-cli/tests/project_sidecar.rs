// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#335: devices on connector pins, their stimuli, sweep and tolerance in the project
//! file, device probes and `limit_violations` in tests, `lohuwika check-project` (eval C1 to
//! C25). Format: `docs/api/project.md`.

mod support;

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{cli, unique_temp_dir, Run, Scratch, Table, ROOT};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
/// Part `generic_lim_test`: `v_max` 5 V (LoHuWiKa#177).
const LIM: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/limits/lib");
const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/fan-board");

/// 12 V on `v12` through 0.1 Ohm.
const STRIP_NETLIST: &str = "strip\nV1 vin 0 12\nR1 vin v12 0.1\n.tran 1m 10m\n";
/// A device line of the LED strip on `v12`.
const STRIP: &str = "[[devices]]\nname = \"strip\"\npart = \"generic_led_strip\"\n\
                     nodes = { vplus = \"net:v12\", gnd = \"net:0\" }\n";

/// A scratch folder with the files `files`; `run` and `check` call the CLI there.
struct Project {
    s: Scratch,
}

impl Project {
    fn new(files: &[(&str, &str)]) -> Self {
        let mut s = Scratch::new();
        for (name, text) in files {
            s.write(name, text);
        }
        Self { s }
    }

    /// A project with the netlist and KiCad export of the example and `toml` as `p.lohuwika.toml`.
    fn board(toml: &str) -> Self {
        let read = |n: &str| fs::read_to_string(Path::new(EXAMPLE).join(n)).expect(n);
        let head = "netlist = \"board.cir\"\nkicad_netlist = \"fan-board.net\"\n";
        Self::new(&[
            ("board.cir", &read("board.cir")),
            ("fan-board.net", &read("fan-board.net")),
            ("p.lohuwika.toml", &format!("{head}{toml}")),
        ])
    }

    fn path(&self, name: &str) -> String {
        self.s.path(name).to_string_lossy().into_owned()
    }

    /// `lohuwika <command> <file> <args>` with paths of the folder shown without the folder.
    fn cli(&self, command: &str, file: &str, args: &[&str]) -> Run {
        let f = self.path(file);
        let mut all = vec![command, f.as_str()];
        all.extend(args);
        let mut r = cli(&all);
        r.out = without_folder(&r.out, &self.path(""));
        r.err = without_folder(&r.err, &self.path(""));
        r
    }

    fn run(&self, file: &str, args: &[&str]) -> Run {
        let mut all = vec!["--library", LIBRARY];
        all.extend(args);
        self.cli("run", file, &all)
    }

    fn check(&self, args: &[&str]) -> Run {
        let mut all = vec!["--library", LIBRARY];
        all.extend(args);
        self.cli("check-project", "p.lohuwika.toml", &all)
    }

    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = fs::read_dir(self.s.path(""))
            .expect("folder")
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        v.sort();
        v
    }
}

/// `text` without the folder `dir` (ends with the separator) in the forms the CLI prints it.
///
/// TC-337-1: the folder was removed only as given. On Windows it also appears JSON escaped
/// (`--json`, `\` written as `\\`) and with `/` in files joined to the project folder (stimulus
/// files go through `lohuwika_libformat::util::display_path`). On Linux and macOS all three forms
/// are the same text, so nothing changes there. Only the folder prefix goes: a wrong file name,
/// line, code or text still fails.
fn without_folder(text: &str, dir: &str) -> String {
    let escaped = serde_json::to_string(dir).expect("json");
    let escaped = &escaped[1..escaped.len() - 1];
    text.replace(escaped, "")
        .replace(dir, "")
        .replace(&dir.replace('\\', "/"), "")
}

/// `check-project` of `toml` on the example board: its output lines without the summary.
fn problems(toml: &str) -> Vec<String> {
    let p = Project::board(toml);
    let r = p.check(&[]);
    assert_eq!(r.code, 1, "{}", r.out);
    let lines: Vec<String> = r.out.lines().map(str::to_owned).collect();
    let n = lines.len() - 1;
    let summary = if n == 1 {
        "check-project: 1 error".to_owned()
    } else {
        format!("check-project: {n} errors")
    };
    assert_eq!(lines[n], summary);
    lines[..n].to_vec()
}

/// `check-project` gives exactly the one line `line`; `run` stops with exit 1 before the run, names
/// the code and the line of the project file, and writes no output file.
fn one_problem(toml: &str, line: &str) {
    assert_eq!(problems(toml), [line]);
    let p = Project::board(toml);
    let out = p.path("out.csv");
    let r = p.run("p.lohuwika.toml", &["-o", &out]);
    assert_eq!(r.code, 1, "{}", r.err);
    let (place, rest) = line.split_once(": error ").expect("line");
    let code = &rest[..5];
    assert!(r.err.contains(place) && r.err.contains(code), "{}", r.err);
    assert!(!p.s.path("out.csv").exists());
}

/// `value` equals the CSV value `csv` (10 significant digits, `format_g10`).
fn close(value: Option<f64>, csv: f64) -> bool {
    value.is_some_and(|v| (v - csv).abs() <= 1e-9 * csv.abs())
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

// R1 ----------------------------------------------------------------------------------------

#[test]
fn c1_a_device_on_nets_is_the_hand_written_card() {
    let hand = format!("{STRIP_NETLIST}Xstrip v12 0 generic_led_strip length=2\n.end\n");
    let p = Project::new(&[
        ("a.cir", &format!("{STRIP_NETLIST}.end\n")),
        ("b.cir", &hand),
        (
            "p.lohuwika.toml",
            &format!("netlist = \"a.cir\"\n{STRIP}params = {{ length = \"2 m\" }}\n"),
        ),
    ]);
    let a = p.run("p.lohuwika.toml", &[]);
    let b = p.run("b.cir", &[]);
    assert_eq!((a.code, a.err.as_str()), (0, ""));
    assert_eq!(b.code, 0, "{}", b.err);
    assert!(a.out.contains("s(xstrip.i_total)"), "{}", a.out);
    assert_eq!(a.out, b.out);
}

#[test]
fn c1_values_in_other_forms_and_features_are_the_hand_written_card() {
    let hand = "Xb vbat 0 generic_battery_li_lfp capacity_ah=0.5 cells_series=4 soc_init=0.9 \
                -protection\n";
    let net = "b\nRL vbat 0 10\n.tran 10m 50m\n";
    let p = Project::new(&[
        ("a.cir", &format!("{net}.end\n")),
        ("b.cir", &format!("{net}{hand}.end\n")),
        (
            "p.lohuwika.toml",
            "netlist = \"a.cir\"\n[[devices]]\nname = \"b\"\npart = \"generic_battery_li_lfp\"\n\
             nodes = { n = \"net:0\", p = \"net:vbat\" }\n\
             params = { soc_init = 0.9, cells_series = 4, capacity_ah = \"0.5\" }\n\
             features = { protection = false }\n",
        ),
    ]);
    let a = p.run("p.lohuwika.toml", &[]);
    let b = p.run("b.cir", &[]);
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    assert_eq!(a.out, b.out);
}

#[test]
fn c2_unknown_part_and_twice_the_same_name() {
    let battery = "[[devices]]\nname = \"b\"\npart = \"generic_battery_li_lfp\"\n\
                   nodes = { p = \"J1.1\", n = \"J1.2\" }\n";
    one_problem(
        "[[devices]]\nname = \"b\"\npart = \"generic_nosuch\"\nnodes = { p = \"J1.1\", n = \"J1.2\" }\n",
        "p.lohuwika.toml:5: error E0200: devices[0].part: unknown part 'generic_nosuch'",
    );
    one_problem(
        &format!("{battery}{}", battery.replace("\"b\"", "\"B\"")),
        "p.lohuwika.toml:8: error E1505: devices[1].name: device name 'B' given twice, first in line 4",
    );
}

#[test]
fn c2_names_values_and_nets_of_devices() {
    let lines = problems(
        "[[devices]]\nname = \"R1\"\npart = \"generic_led_strip\"\n\
         nodes = { vplus = \"net:nosuch\", gnd = \"nonet\" }\n\
         params = { length = \"2 V\", nosuch = 1 }\nfeatures = { nosuch = true }\nfoo = 1\n\
         [[devices]]\nname = \"1x\"\npart = \"generic_led_strip\"\n\
         nodes = { vplus = \"net:v12\", gnd = \"net:0\" }\n",
    );
    assert_eq!(
        lines,
        [
            "p.lohuwika.toml:9: error E1500: devices[0].foo: unknown key 'foo' in a device",
            "p.lohuwika.toml:4: error E1506: devices[0].name: device name 'R1' clashes with an element of the netlist (XR1 or R1)",
            "p.lohuwika.toml:6: error E1508: devices[0].nodes.vplus: net 'nosuch' is not a node of the netlist",
            "p.lohuwika.toml:6: error E1507: devices[0].nodes.gnd: node 'nonet' must be <ref>.<pin> or net:<name>",
            "p.lohuwika.toml:7: error E0031: devices[0].params.length: `2 V` is in `V`, but parameter 'length' expects `m`",
            "p.lohuwika.toml:7: error E0201: devices[0].params.nosuch: unknown parameter 'nosuch' for part 'generic_led_strip'",
            "p.lohuwika.toml:8: error E0203: devices[0].features.nosuch: unknown feature 'nosuch' for part 'generic_led_strip'",
            "p.lohuwika.toml:11: error E1504: devices[1].name: device name '1x' must be letters, digits and _, starting with a letter",
        ]
    );
}

#[test]
fn c2_devices_need_a_library_and_the_keys() {
    let p = Project::board("[[devices]]\nname = \"b\"\n");
    let r = p.cli("check-project", "p.lohuwika.toml", &[]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:3: error E1516: devices: devices need a part library: give --library <dir>\n\
         p.lohuwika.toml:3: error E1503: devices[0]: device needs part\n\
         p.lohuwika.toml:3: error E1503: devices[0]: device needs nodes\n\
         check-project: 3 errors\n"
    );
    let r = p.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:3: error E1503: devices[0]: device needs part\n\
         p.lohuwika.toml:3: error E1503: devices[0]: device needs nodes\n\
         check-project: 2 errors\n"
    );
}

// R2 ----------------------------------------------------------------------------------------

#[test]
fn c3_connector_pins_are_the_nets_of_the_kicad_export() {
    let device = |nodes: &str| {
        format!(
            "[[devices]]\nname = \"b\"\npart = \"generic_battery_li_lfp\"\nnodes = {nodes}\n\
             params = {{ cells_series = 4, soc_init = 0.9 }}\n"
        )
    };
    let p = Project::board(&device("{ p = \"J1.1\", n = \"J1.2\" }"));
    fs::write(
        p.s.path("q.lohuwika.toml"),
        format!(
            "netlist = \"board.cir\"\n{}",
            device("{ p = \"net:vbat\", n = \"net:gnd\" }")
        ),
    )
    .expect("write");
    let a = p.run("p.lohuwika.toml", &[]);
    let b = p.run("q.lohuwika.toml", &[]);
    fs::remove_file(p.s.path("q.lohuwika.toml")).expect("remove");
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    assert!(a.out.contains("s(xbattery.soc)") || a.out.contains("s(xb.soc)"));
    assert_eq!(a.out, b.out);
}

#[test]
fn c4_wrong_connector_pins_and_part_pins() {
    let device = |nodes: &str| {
        format!("[[devices]]\nname = \"b\"\npart = \"generic_battery_li_lfp\"\nnodes = {nodes}\n")
    };
    assert_eq!(
        problems(&device("{ p = \"J9.1\", n = \"J1.7\" }")),
        [
            "p.lohuwika.toml:6: error E1511: devices[0].nodes.p: connector 'J9' is not in the KiCad netlist fan-board.net",
            "p.lohuwika.toml:6: error E1512: devices[0].nodes.n: connector 'J1' has no pin '7' (pins: 1, 2)",
        ]
    );
    assert_eq!(
        problems(&device("{ p = \"J1.1\", m = \"J1.2\" }")),
        [
            "p.lohuwika.toml:6: error E1515: devices[0].nodes.m: part 'generic_battery_li_lfp' has no pin 'm' (pins: p, n)",
            "p.lohuwika.toml:6: error E1514: devices[0].nodes: pin 'n' of part 'generic_battery_li_lfp' is not connected; nodes needs every pin (p, n)",
        ]
    );
    // R1 is on /V3V3 and /TACH; the netlist has v3v3, so its pin 1 works; J2.4 is /PWM.
    let p = Project::board(&device("{ p = \"R1.1\", n = \"J2.4\" }"));
    let r = p.check(&[]);
    assert_eq!((r.code, r.out.as_str()), (0, "check-project: ok\n"));
}

#[test]
fn c4_connector_pins_need_a_good_kicad_export() {
    let nodes = "[[devices]]\nname = \"b\"\npart = \"generic_battery_li_lfp\"\n\
                 nodes = { p = \"J1.1\", n = \"net:0\" }\n";
    let p = Project::new(&[
        ("board.cir", "b\nR1 a 0 1\n.op\n.end\n"),
        (
            "p.lohuwika.toml",
            &format!("netlist = \"board.cir\"\n{nodes}"),
        ),
    ]);
    let r = p.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:5: error E1509: devices[0].nodes.p: connector pin 'J1.1' needs the key kicad_netlist\n\
         check-project: 1 error\n"
    );
    let p = Project::new(&[
        ("board.cir", "b\nR1 a 0 1\n.op\n.end\n"),
        (
            "x.net",
            "(export (version \"E\")\n  (nets\n    (net (code \"1\")\n",
        ),
        (
            "p.lohuwika.toml",
            &format!("netlist = \"board.cir\"\nkicad_netlist = \"x.net\"\n{nodes}"),
        ),
    ]);
    let r = p.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:2: error E1510: kicad_netlist: invalid KiCad netlist x.net:3: '(' without ')'\n\
         check-project: 1 error\n"
    );
    fs::write(p.s.path("x.net"), "(export (version \"E\")\n  (nets\n    (net (code \"1\") (name \"/a\")\n      (node (ref \"J1\") (pin \"1\")))\n    (net (code \"2\") (name \"/b\")\n      (node (ref \"J1\") (pin \"2\")))))\n").expect("write");
    let r = p.check(&[]);
    fs::remove_file(p.s.path("x.net")).expect("remove");
    assert_eq!((r.code, r.out.as_str()), (0, "check-project: ok\n"));
    let bad = format!(
        "netlist = \"board.cir\"\nkicad_netlist = \"x.net\"\n{}",
        nodes.replace("net:0", "J1.2")
    );
    fs::write(p.s.path("p.lohuwika.toml"), bad).expect("write");
    fs::write(p.s.path("x.net"), "(export (version \"E\")\n  (nets\n    (net (code \"1\") (name \"/a\")\n      (node (ref \"J1\") (pin \"1\")))\n    (net (code \"2\") (name \"/B\")\n      (node (ref \"J1\") (pin \"2\")))))\n").expect("write");
    let r = p.check(&[]);
    fs::remove_file(p.s.path("x.net")).expect("remove");
    assert_eq!(
        r.out,
        "p.lohuwika.toml:6: error E1513: devices[0].nodes.n: pin J1.2 is on the KiCad net '/B'; 'b' is not a node of the netlist\n\
         check-project: 1 error\n"
    );
    let p = Project::board("");
    fs::write(
        p.s.path("p.lohuwika.toml"),
        format!("netlist = \"board.cir\"\nkicad_netlist = \"none.net\"\n{nodes}"),
    )
    .expect("write");
    let r = p.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:2: error E1510: kicad_netlist: cannot read kicad_netlist 'none.net': not found\n\
         check-project: 1 error\n"
    );
}

// R3 ----------------------------------------------------------------------------------------

/// The fan test of the example with `expect`.
fn fan_test(expect: &str) -> String {
    format!(
        "[[devices]]\nname = \"battery\"\npart = \"generic_battery_li_lfp\"\n\
         nodes = {{ p = \"J1.1\", n = \"J1.2\" }}\nparams = {{ cells_series = 4, soc_init = 0.9 }}\n\
         [[devices]]\nname = \"fan\"\npart = \"generic_fan_4pin\"\n\
         nodes = {{ gnd = \"J2.1\", v12 = \"net:v12\", tach = \"J2.3\", pwm = \"J2.4\" }}\n\
         [[tests]]\nname = \"fan runs\"\nrun = {{ analysis = \"tran\", stop = \"2 s\" }}\n\
         expect = [{expect}]\n\
         [[tests]]\nname = \"other\"\nrun = {{ analysis = \"tran\", stop = \"1 ms\" }}\n\
         expect = [{{ probe = \"v(v12)\", at = \"1 ms\", min = \"1 V\" }}]\n"
    )
}

fn test_json(p: &Project) -> (i32, Value) {
    let r = p.cli("test", "p.lohuwika.toml", &["--library", LIBRARY, "--json"]);
    (r.code, json(&r.out))
}

#[test]
fn c5_device_probe_passes_and_fails_in_its_unit() {
    let p = Project::board(&fan_test(
        "{ probe = \"fan.speed\", at = \"2 s\", min = \"1500 rpm\" }",
    ));
    let (code, v) = test_json(&p);
    assert_eq!(code, 0, "{v}");
    assert_eq!(v["tests"][0]["status"], "pass");
    assert!(v["tests"][0]["failure"].is_null());
    // The value at 2 s from the CSV of `lohuwika run <project>`.
    fs::write(
        p.s.path("p.lohuwika.toml"),
        format!(
            "netlist = \"board.cir\"\nkicad_netlist = \"fan-board.net\"\n{}",
            fan_test("{ probe = \"fan.speed\", at = \"2 s\", min = \"5000 rpm\" }")
        ),
    )
    .expect("write");
    let csv = p.run("p.lohuwika.toml", &[]);
    assert_eq!(csv.code, 0, "{}", csv.err);
    let speed = Table::parse(&csv.out).at("s(xfan.speed)", 2.0);
    let (code, v) = test_json(&p);
    assert_eq!(code, 3, "{v}");
    let f = &v["tests"][0]["failure"];
    assert_eq!(v["tests"][0]["status"], "fail");
    assert_eq!(f["check"], "fan.speed min");
    assert_eq!(f["probe"], "fan.speed");
    assert_eq!(f["unit"], "rpm");
    assert_eq!(f["time"], 2.0);
    assert!(close(f["value"].as_f64(), speed), "{f}");
    assert!(speed > 1500.0 && speed < 5000.0, "{speed}");
    assert_eq!(v["tests"][1]["status"], "pass");
}

#[test]
fn c5_pin_currents_and_inner_nodes_of_devices() {
    let p = Project::board(&fan_test(
        "{ probe = \"i(fan.v12)\", over = \"1 s..2 s\", min = \"0.01 A\" }, \
         { probe = \"v(fan.npu)\", at = \"1 s\", min = \"1 V\" }",
    ));
    let (code, v) = test_json(&p);
    assert_eq!(code, 0, "{v}");
    let p = Project::board(&fan_test(
        "{ probe = \"i(fan.v12)\", at = \"2 s\", max = \"1 mA\" }",
    ));
    let (code, v) = test_json(&p);
    assert_eq!(code, 3, "{v}");
    assert_eq!(v["tests"][0]["failure"]["unit"], "A");
    assert_eq!(v["tests"][0]["failure"]["probe"], "i(fan.v12)");
}

#[test]
fn c6_probe_of_a_device_that_is_not_in_the_file() {
    let toml = fan_test("{ probe = \"nofan.speed\", at = \"2 s\", min = \"1 rpm\" }");
    let p = Project::board(&toml);
    let r = p.cli("test", "p.lohuwika.toml", &["--library", LIBRARY, "--json"]);
    assert_eq!(r.code, 1, "{}", r.out);
    assert_eq!(r.out, "");
    assert_eq!(
        r.err,
        "lohuwika: error E1440 invalid test in p.lohuwika.toml line 15: probe 'nofan.speed' must be v(<node>) or i(<device>)\n"
    );
    assert_eq!(
        problems(&toml),
        ["p.lohuwika.toml:15: error E1440: tests[0].expect[0].probe: invalid test: probe 'nofan.speed' must be v(<node>) or i(<device>)"]
    );
}

#[test]
fn c6_unknown_device_signal_and_wrong_unit() {
    let p = Project::board(&fan_test(
        "{ probe = \"fan.nosuch\", at = \"2 s\", min = \"1 rpm\" }",
    ));
    let (code, v) = test_json(&p);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["tests"][0]["status"], "error");
    assert_eq!(
        v["tests"][0]["message"],
        "E1442 unknown probe 'fan.nosuch' in test 'fan runs'"
    );
    assert_eq!(v["tests"][1]["status"], "pass");
    assert_eq!(
        problems(&fan_test("{ probe = \"fan.nosuch\", at = \"2 s\", min = \"1 rpm\" }")),
        ["p.lohuwika.toml:15: error E1442: tests[0].expect[0].probe: unknown probe 'fan.nosuch' in test 'fan runs'"]
    );
    let toml = fan_test("{ probe = \"fan.speed\", at = \"2 s\", min = \"12 V\" }");
    let p = Project::board(&toml);
    let (code, v) = test_json(&p);
    assert_eq!(code, 1, "{v}");
    assert_eq!(v["tests"][0]["status"], "error");
    assert_eq!(
        v["tests"][0]["message"],
        "E1525 probe 'fan.speed' is in rpm; min is in V, in test 'fan runs'"
    );
    assert_eq!(v["tests"][1]["status"], "pass");
    assert_eq!(
        problems(&toml),
        ["p.lohuwika.toml:15: error E1525: tests[0].expect[0].probe: probe 'fan.speed' is in rpm; min is in V, in test 'fan runs'"]
    );
    assert_eq!(
        problems(&fan_test("{ probe = \"fan.speed\", at = \"2 s\", max = \"3000\" }")),
        ["p.lohuwika.toml:15: error E1525: tests[0].expect[0].probe: probe 'fan.speed' is in rpm; max has no unit, in test 'fan runs'"]
    );
}

// R4 ----------------------------------------------------------------------------------------

#[test]
fn c7_drive_in_the_project_file_is_the_stim_line() {
    let hand = |stim: &str| {
        format!("{STRIP_NETLIST}Xstrip v12 0 generic_led_strip\n.stim Xstrip dim {stim}\n.end\n")
    };
    let p = Project::new(&[
        ("a.cir", &format!("{STRIP_NETLIST}.end\n")),
        ("b.cir", &hand("steps 0:1 5m:0.25")),
        ("c.cir", &hand("ramp 0 1 2m 8m")),
        (
            "p.lohuwika.toml",
            &format!(
                "netlist = \"a.cir\"\n{STRIP}stimulus = {{ dim = \"steps 0:1 5m:0.25\" }}\n\
                 [[tests]]\nname = \"ramp\"\nrun = {{ analysis = \"tran\", stop = \"10 ms\" }}\n\
                 stimulus = {{ \"strip.dim\" = \"ramp 0 1 2m 8m\" }}\n\
                 expect = [{{ probe = \"strip.dim\", at = \"5 ms\", min = \"0.49\", max = \"0.51\" }}]\n\
                 [[tests]]\nname = \"steps\"\nrun = {{ analysis = \"tran\", stop = \"10 ms\" }}\n\
                 expect = [{{ probe = \"strip.dim\", at = \"6 ms\", min = \"0.24\", max = \"0.26\" }}]\n"
            ),
        ),
    ]);
    let a = p.run("p.lohuwika.toml", &[]);
    let b = p.run("b.cir", &[]);
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    assert_eq!(a.out, b.out);
    let r = p.cli(
        "test",
        "p.lohuwika.toml",
        &[
            "--library",
            LIBRARY,
            "--test",
            "ramp",
            "--output",
            &p.path("o.csv"),
        ],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let o = fs::read_to_string(p.s.path("o.csv")).expect("output");
    fs::remove_file(p.s.path("o.csv")).expect("remove");
    let c = p.run("c.cir", &[]);
    assert_eq!(c.code, 0, "{}", c.err);
    let (to, tc) = (Table::parse(&o), Table::parse(&c.out));
    for t in [1e-3, 3e-3, 5e-3, 9e-3] {
        assert_eq!(to.at("s(xstrip.dim)", t), tc.at("s(xstrip.dim)", t), "{t}");
    }
    let r = p.cli("test", "p.lohuwika.toml", &["--library", LIBRARY]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
}

#[test]
fn c8_wrong_drives_and_stimuli() {
    let strip = |stim: &str| format!("{STRIP}stimulus = {stim}\n");
    assert_eq!(
        problems(&strip("{ nosuch = \"constant 1\", dim = \"wobble 1\" }")),
        [
            "p.lohuwika.toml:7: error E0267: devices[0].stimulus.nosuch: unknown drive 'nosuch' for part 'generic_led_strip'",
            "p.lohuwika.toml:7: error E0268: devices[0].stimulus.dim: unknown stimulus mode 'wobble'",
        ]
    );
    one_problem(
        &strip("{ dim = \"constant 1 2\" }"),
        "p.lohuwika.toml:7: error E0270: devices[0].stimulus.dim: constant: 2 values given; expected constant <v>",
    );
    one_problem(
        &strip("{ dim = \"pwl file=nosuch.csv\" }"),
        "p.lohuwika.toml:7: error E0264: devices[0].stimulus.dim: measurement 'nosuch.csv' not found or unreadable",
    );
    one_problem(
        &strip("{ dim = 1 }"),
        "p.lohuwika.toml:7: error E1501: devices[0].stimulus.dim: stimulus must be a string with a .stim mode, like \"steps 0:1 1m:3\", found an integer",
    );
    assert_eq!(
        problems(&format!(
            "{}[[tests]]\nname = \"a\"\nrun = {{ analysis = \"tran\", stop = \"1 ms\" }}\n\
             stimulus = {{ \"x.dim\" = \"constant 1\", \"sdim\" = \"constant 1\", \"strip.dim\" = \"wobble\" }}\n\
             expect = [{{ probe = \"v(v12)\", at = \"1 ms\", min = \"1 V\" }}]\n",
            strip("{ dim = \"constant 1\" }")
        )),
        [
            "p.lohuwika.toml:11: error E1521: tests[0].stimulus.x.dim: stimulus 'x.dim' of test 'a': no device 'x' in [[devices]]",
            "p.lohuwika.toml:11: error E1520: tests[0].stimulus.sdim: stimulus 'sdim' must be <device>.<drive>",
            "p.lohuwika.toml:11: error E0268: tests[0].stimulus.strip.dim: unknown stimulus mode 'wobble'",
        ]
    );
}

#[test]
fn c8_drive_set_twice_and_file_paths_relative_to_the_project() {
    let dir = Scratch::new();
    let root = dir.path("");
    fs::create_dir_all(root.join("sub")).expect("sub");
    fs::write(root.join("sub/a.cir"), format!("{STRIP_NETLIST}.end\n")).expect("netlist");
    fs::write(root.join("dim.csv"), "time[s],dim[1]\n0,1\n0.005,0.25\n").expect("csv");
    fs::write(
        root.join("p.lohuwika.toml"),
        format!("netlist = \"sub/a.cir\"\n{STRIP}stimulus = {{ dim = \"pwl file=dim.csv\" }}\n"),
    )
    .expect("project");
    let f = root.join("p.lohuwika.toml").to_string_lossy().into_owned();
    let r = cli(&["run", &f, "--library", LIBRARY]);
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    assert_eq!(t.at("s(xstrip.dim)", 0.0), 1.0);
    let twice = format!("{STRIP_NETLIST}.stim Xstrip dim constant 0.5\n.end\n");
    fs::write(root.join("sub/a.cir"), twice).expect("netlist");
    let r = cli(&["check-project", &f, "--library", LIBRARY]);
    for name in ["sub/a.cir", "dim.csv", "p.lohuwika.toml"] {
        let _ = fs::remove_file(root.join(name));
    }
    let _ = fs::remove_dir(root.join("sub"));
    let out = r.out.replace(&root.to_string_lossy().into_owned(), "");
    assert_eq!(r.code, 1, "{out}");
    assert!(
        out.contains("error E0272: devices[0].stimulus.dim: "),
        "{out}"
    );
}

// R5 ----------------------------------------------------------------------------------------

/// `n` parts `generic_lim_test` on 10 V (each one violation of `v_max` 5 V) and `expect`.
fn limits(n: usize, expect: &str) -> Project {
    let mut toml = String::from("netlist = \"l.cir\"\n");
    for k in 0..n {
        toml.push_str(&format!(
            "[[devices]]\nname = \"lim{k}\"\npart = \"generic_lim_test\"\n\
             nodes = {{ p = \"net:a\", n = \"net:0\", en = \"net:en\" }}\n"
        ));
    }
    toml.push_str(&format!(
        "[[tests]]\nname = \"limits\"\nrun = {{ analysis = \"tran\", stop = \"2 ms\" }}\nexpect = [{expect}]\n"
    ));
    Project::new(&[
        (
            "l.cir",
            "l\nV1 a 0 PWL(0 0 1m 10)\nVE en 0 0\n.tran 10u 2m\n.end\n",
        ),
        ("p.lohuwika.toml", &toml),
    ])
}

fn limit_test(p: &Project) -> (i32, Value) {
    let r = p.cli("test", "p.lohuwika.toml", &["--library", LIM, "--json"]);
    (r.code, json(&r.out))
}

#[test]
fn c9_limit_violations_within_the_count_pass() {
    let (code, v) = limit_test(&limits(
        0,
        "{ limit_violations = 0 }, { probe = \"v(a)\", at = \"2 ms\", min = \"9 V\" }",
    ));
    assert_eq!(
        (code, &v["tests"][0]["status"]),
        (0, &Value::from("pass")),
        "{v}"
    );
    let (code, v) = limit_test(&limits(1, "{ limit_violations = 1 }"));
    assert_eq!(
        (code, &v["tests"][0]["status"]),
        (0, &Value::from("pass")),
        "{v}"
    );
    // Without limit_violations the first violated limit fails the test, as before.
    let (code, v) = limit_test(&limits(
        1,
        "{ probe = \"v(a)\", at = \"2 ms\", min = \"9 V\" }",
    ));
    assert_eq!(
        (code, &v["tests"][0]["status"]),
        (3, &Value::from("fail")),
        "{v}"
    );
}

#[test]
fn c10_too_many_violations_and_wrong_counts() {
    let (code, v) = limit_test(&limits(2, "{ limit_violations = 0 }"));
    assert_eq!(code, 3, "{v}");
    let t = &v["tests"][0];
    assert_eq!(t["status"], "fail");
    assert_eq!(t["failure"]["check"], "limit_violations max");
    assert_eq!(t["failure"]["probe"], "limit_violations");
    assert_eq!(t["failure"]["value"], 2.0);
    assert_eq!(t["failure"]["unit"], "1");
    let at = t["failure"]["time"].as_f64().expect("time");
    assert!((at - 0.5e-3).abs() <= 10e-6, "{at}");
    for (value, text) in [
        ("-1", "limit_violations must be a whole number >= 0"),
        ("\"x\"", "limit_violations must be a whole number >= 0"),
        ("1.5", "limit_violations must be a whole number >= 0"),
        (
            "1, at = \"1 ms\"",
            "limit_violations stands alone; unknown key 'at' next to it",
        ),
    ] {
        let p = limits(1, &format!("{{ limit_violations = {value} }}"));
        let r = p.cli("test", "p.lohuwika.toml", &["--library", LIM]);
        assert_eq!(r.code, 1, "{}", r.err);
        assert_eq!(r.out, "");
        assert_eq!(
            r.err,
            format!("lohuwika: error E1440 invalid test in p.lohuwika.toml line 9: {text}\n")
        );
    }
}

// R6 ----------------------------------------------------------------------------------------

/// The strip netlist with a hand-written swept card and `step`.
fn stepped(step: &str) -> String {
    format!(
        "{STRIP_NETLIST}.param strip_length=1\nXstrip v12 0 generic_led_strip length={{strip_length}}\n{step}\n.end\n"
    )
}

#[test]
fn c11_sweep_of_a_device_parameter_is_the_step_line() {
    for (sweep, step) in [
        (
            "values = [\"1 m\", 2, 5.0]",
            ".step param strip_length list 1 2 5.0",
        ),
        (
            "start = 1\nstop = \"3 m\"\nstep = \"0.5 m\"",
            ".step param strip_length 1 3 0.5",
        ),
        (
            "start = 1\nstop = 10\nper_decade = 2",
            ".step dec param strip_length 1 10 2",
        ),
        (
            "start = 1\nstop = 8\nper_octave = 1",
            ".step oct param strip_length 1 8 1",
        ),
    ] {
        let p = Project::new(&[
            ("a.cir", &format!("{STRIP_NETLIST}.end\n")),
            ("b.cir", &stepped(step)),
            (
                "p.lohuwika.toml",
                &format!(
                    "netlist = \"a.cir\"\n{STRIP}[[sweep]]\nparam = \"strip.length\"\n{sweep}\n"
                ),
            ),
        ]);
        let a = p.run("p.lohuwika.toml", &[]);
        let b = p.run("b.cir", &[]);
        assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
        assert!(
            a.out.starts_with("step,strip_length,time,"),
            "{}",
            &a.out[..80]
        );
        assert_eq!(a.out, b.out, "{sweep}");
    }
}

#[test]
fn c11_sweep_of_a_global_parameter_and_two_sweeps() {
    let net = "g\n.param rl=10\nV1 a 0 5\nR1 a 0 {rl}\n.tran 1m 2m\n";
    let p = Project::new(&[
        ("a.cir", &format!("{net}.end\n")),
        (
            "b.cir",
            &format!("{net}.step param rl list 10 20\n.step param rx 1 2 1\n.end\n").replace(".tran", ".param rx=1\n.tran"),
        ),
        (
            "p.lohuwika.toml",
            "netlist = \"a.cir\"\n[[sweep]]\nparam = \"rl\"\nvalues = [10, \"20\"]\n[[sweep]]\nparam = \"rx\"\nstart = 1\nstop = 2\nstep = 1\n",
        ),
    ]);
    fs::write(
        p.s.path("a.cir"),
        format!("{net}.end\n").replace(".tran", ".param rx=1\n.tran"),
    )
    .expect("write");
    let a = p.run("p.lohuwika.toml", &[]);
    let b = p.run("b.cir", &[]);
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    assert_eq!(a.out, b.out);
}

#[test]
fn c12_wrong_sweeps() {
    let sweep = |body: &str| format!("{STRIP}{body}");
    assert_eq!(
        problems(&sweep(
            "[[sweep]]\nparam = \"strip.length\"\nvalues = [\"1 m\", \"2 m\"]\n\
             [[sweep]]\nparam = \"strip.nosuch\"\nvalues=[1]\n\
             [[sweep]]\nparam = \"x.length\"\nvalues=[1]\n\
             [[sweep]]\nparam = \"strip.length\"\nvalues = [3]\n"
        )),
        [
            "p.lohuwika.toml:11: error E0201: sweep[1].param: unknown parameter 'nosuch' for part 'generic_led_strip'",
            "p.lohuwika.toml:14: error E1532: sweep[2].param: 'x.length': no device 'x' in [[devices]]",
            "p.lohuwika.toml:16: error E1530: sweep[3]: [[sweep]] has 4 entries; at most 3",
            "p.lohuwika.toml:17: error E1536: sweep[3].param: parameter 'strip.length' swept twice",
        ]
    );
    one_problem(
        &sweep("[[sweep]]\nparam = \"strip.length\"\nstart = 0\nstop = 1\nper_decade = 3\n"),
        "p.lohuwika.toml:11: error E1533: sweep[0].per_decade: per_decade needs 0 < start <= stop",
    );
    one_problem(
        &sweep("[[sweep]]\nparam = \"strip.length\"\nstart = 1\nstop = 2\nstep = 0\n"),
        "p.lohuwika.toml:11: error E1534: sweep[0].step: step does not lead from start to stop",
    );
    one_problem(
        &sweep("[[sweep]]\nparam = \"strip.length\"\nstart = 1\nstop = 2\nstep = -1\n"),
        "p.lohuwika.toml:11: error E1534: sweep[0].step: step does not lead from start to stop",
    );
}

#[test]
fn c12_wrong_sweep_forms_and_values() {
    let sweep = |body: &str| format!("{STRIP}{body}");
    one_problem(
        &sweep("[[sweep]]\nparam = \"rx\"\nvalues = [1]\n"),
        "p.lohuwika.toml:8: error E1051: sweep[0].param: .step: unknown parameter 'rx'",
    );
    one_problem(
        &sweep("[[sweep]]\nparam = \"strip.length\"\nvalues = [1]\nstep = 1\n"),
        "p.lohuwika.toml:7: error E1531: sweep[0]: sweep entry has values and step; give one",
    );
    one_problem(
        &sweep("[[sweep]]\nparam = \"strip.length\"\n"),
        "p.lohuwika.toml:7: error E1531: sweep[0]: sweep entry needs one of values, step, per_decade, per_octave",
    );
    one_problem(
        &sweep("[[sweep]]\nparam = \"strip.length\"\nvalues = [\"1 V\"]\n"),
        "p.lohuwika.toml:9: error E0031: sweep[0].values[0]: `1 V` is in `V`, but parameter 'length' expects `m`",
    );
}

#[test]
fn c12_sweep_on_a_parameter_of_a_step_line_of_the_netlist() {
    let net = "g\n.param rl=10\nV1 a 0 5\nR1 a 0 {rl}\n.op\n.step param rl list 1 2\n.end\n";
    let p = Project::new(&[
        ("a.cir", net),
        (
            "p.lohuwika.toml",
            "netlist = \"a.cir\"\n[[sweep]]\nparam = \"rl\"\nvalues = [10, 20]\n",
        ),
    ]);
    let r = p.check(&[]);
    assert_eq!(r.code, 1, "{}", r.out);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:2: error E1053: sweep[0]: .step: parameter 'rl' stepped twice\n\
         check-project: 1 error\n"
    );
    let r = p.run("p.lohuwika.toml", &["-o", &p.path("x.csv")]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(r.err.contains("error E1053"), "{}", r.err);
    assert!(!p.s.path("x.csv").exists());
    let gp = Project::new(&[
        ("a.cir", "g\n.param strip_length=1\nV1 v12 0 12\n.op\n.end\n"),
        (
            "p.lohuwika.toml",
            &format!("netlist = \"a.cir\"\n{STRIP}[[sweep]]\nparam = \"strip.length\"\nvalues = [1, 2]\n"),
        ),
    ]);
    let r = gp.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:7: error E1537: sweep[0].param: the sweep of strip.length needs the .param 'strip_length', which the netlist has already\n\
         check-project: 1 error\n"
    );
}

// R7 ----------------------------------------------------------------------------------------

const RC: &str =
    "rc\nV1 in 0 PULSE(0 1 0 1u 1u 1 2)\nR1 in out 1k\nR2 out 0 10k\nC1 out 0 1u\n.tran 50u 2m\n";

#[test]
fn c13_tolerance_is_tol_and_mc() {
    let tol = ".tol r 1\n.tol C1 20 dist=gauss\n";
    let p = Project::new(&[
        ("a.cir", &format!("{RC}.end\n")),
        ("b.cir", &format!("{RC}{tol}.end\n")),
        (
            "p.lohuwika.toml",
            "netlist = \"a.cir\"\n[tolerance]\nn = 100\nseed = 1\n\
             items = [{ type = \"r\", percent = 1 }, { element = \"C1\", percent = \"20 %\", dist = \"gauss\" }]\n",
        ),
    ]);
    let a = p.run("p.lohuwika.toml", &["-o", &p.path("a.csv")]);
    let b = p.run(
        "b.cir",
        &["--mc", "100", "--seed", "1", "-o", &p.path("b.csv")],
    );
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    let read = |n: &str| fs::read_to_string(p.s.path(n)).expect(n);
    assert_eq!(read("a.csv"), read("b.csv"));
    assert_eq!(a.out.replace("a.csv", "b.csv"), b.out, "{}", a.err);
    let runs = |text: &str| {
        let mut set = std::collections::BTreeSet::new();
        for l in text.lines().skip(1) {
            set.insert(l.split(',').next().unwrap_or("").to_owned());
        }
        set.len()
    };
    assert_eq!(runs(&read("a.csv")), 100);
    // The command line wins: 10 runs, seed of the file.
    let c = p.run("p.lohuwika.toml", &["--mc", "10", "-o", &p.path("c.csv")]);
    let d = p.run(
        "b.cir",
        &["--mc", "10", "--seed", "1", "-o", &p.path("d.csv")],
    );
    assert_eq!((c.code, d.code), (0, 0), "{}{}", c.err, d.err);
    assert_eq!(runs(&read("c.csv")), 10);
    assert_eq!(read("c.csv"), read("d.csv"));
    let e = p.run("p.lohuwika.toml", &["--wc", "-o", &p.path("e.csv")]);
    let f = p.run("b.cir", &["--wc", "-o", &p.path("f.csv")]);
    assert_eq!((e.code, f.code), (0, 0), "{}{}", e.err, f.err);
    assert_eq!(read("e.csv"), read("f.csv"));
    for n in ["a.csv", "b.csv", "c.csv", "d.csv", "e.csv", "f.csv"] {
        let _ = fs::remove_file(p.s.path(n));
    }
}

#[test]
fn c13_worst_case_in_the_file() {
    let p = Project::new(&[
        ("a.cir", &format!("{RC}.end\n")),
        ("b.cir", &format!("{RC}.tol r 1\n.end\n")),
        (
            "p.lohuwika.toml",
            "netlist = \"a.cir\"\n[tolerance]\nwc = true\nitems = [{ type = \"r\", percent = 1 }]\n",
        ),
    ]);
    let a = p.run("p.lohuwika.toml", &["-o", &p.path("a.csv")]);
    let b = p.run("b.cir", &["--wc", "-o", &p.path("b.csv")]);
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    let read = |n: &str| fs::read_to_string(p.s.path(n)).expect(n);
    assert_eq!(read("a.csv"), read("b.csv"));
    let _ = fs::remove_file(p.s.path("a.csv"));
    let _ = fs::remove_file(p.s.path("b.csv"));
}

// TC-336-1 (docs/TEST_CHANGES.md): `strip.length` has tolerance runs since LoHuWiKa#336 R2, so
// the first file no longer gives E1545 for it; the other four lines are unchanged. E1545 of a
// `.param`: `t336_c4_device_parameters_without_tolerance`.
#[test]
fn c14_wrong_tolerance() {
    assert_eq!(
        problems(&format!(
            "{STRIP}[tolerance]\nn = 0\nwc = true\n\
             items = [{{type = \"r\", percent = -1}}, {{element = \"R1\", percent = 5, dist = \"flat\"}}, \
             {{param = \"strip.length\", percent = 1}}]\n"
        )),
        [
            "p.lohuwika.toml:8: error E1542: tolerance.n: n must be a whole number from 1 to 100000",
            "p.lohuwika.toml:9: error E1543: tolerance.wc: wc = true cannot be used with n or seed",
            "p.lohuwika.toml:10: error E1540: tolerance.items[0].percent: percent -1 must be 0 or more and below 100",
            "p.lohuwika.toml:10: error E1541: tolerance.items[1].dist: dist 'flat' is unknown; uniform or gauss",
        ]
    );
    assert_eq!(
        problems(&format!(
            "{STRIP}[[sweep]]\nparam = \"strip.length\"\nvalues = [1,2]\n[tolerance]\nn = 10\n\
             items = [{{param = \"strip.length\", percent = 1}}]\n"
        )),
        [
            "p.lohuwika.toml:12: error E1535: tolerance.items[0].param: parameter 'strip.length' is in [[sweep]] and [tolerance]",
        ]
    );
    one_problem(
        "[tolerance]\nitems = [{ type = \"r\", percent = 1 }]\n",
        "p.lohuwika.toml:3: error E1544: tolerance: [tolerance] needs n (Monte Carlo runs) or wc = true",
    );
    one_problem(
        "[tolerance]\nseed = 1\n",
        "p.lohuwika.toml:4: error E1543: tolerance.seed: seed needs n",
    );
    one_problem(
        "[tolerance]\nn = 2\nitems = [{ type = \"q\", percent = 1 }]\n",
        "p.lohuwika.toml:5: error E1548: tolerance.items[0].type: type 'q' must be r, c or l",
    );
    one_problem(
        "[tolerance]\nn = 2\nitems = [{ type = \"r\", element = \"R1\", percent = 1 }]\n",
        "p.lohuwika.toml:5: error E1546: tolerance.items[0]: tolerance item needs exactly one of element, type, param",
    );
    one_problem(
        "[tolerance]\nn = 2\nitems = [{ element = \"R9\", percent = 1 }]\n",
        "p.lohuwika.toml:5: error E1062: tolerance.items[0].element: .tol: unknown element 'r9'",
    );
    one_problem(
        "[tolerance]\nn = 2\nitems = [{ element = \"R1\", percent = 1 }, { element = \"r1\", percent = 2 }]\n",
        "p.lohuwika.toml:5: error E1063: tolerance.items[1].element: .tol: 'r1' given twice",
    );
}

#[test]
fn c14_text_that_is_no_word_of_a_netlist_line() {
    one_problem(
        "[tolerance]\nn = 2\nitems = [{ element = \"R1 x\", percent = 1 }]\n",
        "p.lohuwika.toml:5: error E1517: tolerance.items[0].element: element 'R1 x' cannot be one word of a .tol line",
    );
    one_problem(
        &format!("{STRIP}stimulus = {{ dim = \"constant\\n1\" }}\n"),
        "p.lohuwika.toml:7: error E1517: devices[0].stimulus.dim: stimulus must be one line without control characters",
    );
}

// LoHuWiKa#336 C3 (R2): `param = "strip.length"` is the line `.tol Xstrip.length 10`, Monte Carlo
// and worst case equal the netlist written by hand byte for byte.
#[test]
fn t336_c3_device_parameter_tolerance_is_a_tol_line() {
    let strip =
        format!("{STRIP_NETLIST}Xstrip v12 0 generic_led_strip\n.meas tran iv find i(V1) at=5m\n");
    let netlist = format!("{STRIP_NETLIST}.meas tran iv find i(V1) at=5m\n.end\n");
    let p = Project::new(&[
        ("a.cir", &netlist),
        ("b.cir", &format!("{strip}.tol Xstrip.length 10\n.end\n")),
        (
            "p.lohuwika.toml",
            &format!(
                "netlist = \"a.cir\"\n{STRIP}[tolerance]\nn = 20\nseed = 1\n\
                 items = [{{ param = \"strip.length\", percent = 10 }}]\n"
            ),
        ),
        (
            "w.lohuwika.toml",
            &format!(
                "netlist = \"a.cir\"\n{STRIP}[tolerance]\nwc = true\n\
                 items = [{{ param = \"strip.length\", percent = 10 }}]\n"
            ),
        ),
    ]);
    let a = p.run("p.lohuwika.toml", &["-o", &p.path("a.csv")]);
    let b = p.run(
        "b.cir",
        &["--mc", "20", "--seed", "1", "-o", &p.path("b.csv")],
    );
    assert_eq!((a.code, b.code), (0, 0), "{}{}", a.err, b.err);
    let read = |n: &str| fs::read_to_string(p.s.path(n)).expect(n);
    assert!(read("a.csv") == read("b.csv"));
    assert!(read("a.csv").starts_with("run,r1,xstrip.length,time,"));
    assert_eq!(a.err, b.err);
    let c = p.run("w.lohuwika.toml", &["-o", &p.path("c.csv")]);
    let d = p.run("b.cir", &["--wc", "-o", &p.path("d.csv")]);
    assert_eq!((c.code, d.code), (0, 0), "{}{}", c.err, d.err);
    assert!(read("c.csv") == read("d.csv"));
    let check = p.check(&[]);
    assert_eq!((check.code, check.out.as_str()), (0, "check-project: ok\n"));
    for n in ["a.csv", "b.csv", "c.csv", "d.csv"] {
        let _ = fs::remove_file(p.s.path(n));
    }
}

/// LoHuWiKa#336: a push button on `v12`.
const BUTTON: &str = "[[devices]]\nname = \"btn\"\npart = \"generic_button_push\"\n\
                      nodes = { a = \"net:v12\", b = \"net:0\" }\n";

// LoHuWiKa#336 C4 (R4): a boolean, an integer and a fixed parameter give the code of the `.tol`
// line with the key; a `.param` of the netlist is still E1545; `run` stops before the run.
#[test]
fn t336_c4_device_parameters_without_tolerance() {
    let id = "generic_button_push";
    one_problem(
        &format!("{BUTTON}[tolerance]\nn = 5\nitems = [{{ param = \"btn.normally_closed\", percent = 1 }}]\n"),
        &format!("p.lohuwika.toml:9: error E1066: tolerance.items[0].param: .tol xbtn.normally_closed: parameter 'normally_closed' of part '{id}' is boolean; only real parameters have a tolerance"),
    );
    assert_eq!(
        problems(&format!(
            "{BUTTON}[[devices]]\nname = \"fan\"\npart = \"generic_fan_4pin\"\n\
             nodes = {{ v12 = \"net:v12\", gnd = \"net:0\", tach = \"net:tach\", pwm = \"net:pwm\" }}\n\
             [tolerance]\nn = 5\nitems = [{{ param = \"btn.bounce_count\", percent = 1 }}, \
             {{ param = \"fan.v_nominal\", percent = 1 }}]\n"
        )),
        [
            format!("p.lohuwika.toml:13: error E1066: tolerance.items[0].param: .tol xbtn.bounce_count: parameter 'bounce_count' of part '{id}' is integer; only real parameters have a tolerance"),
            "p.lohuwika.toml:13: error E1067: tolerance.items[1].param: .tol xfan.v_nominal: parameter 'v_nominal' of part 'generic_fan_4pin' is not adjustable".to_owned(),
        ]
    );
    // A `.param` of the netlist has no tolerance runs.
    one_problem(
        "[tolerance]\nn = 5\nitems = [{ param = \"vref\", percent = 1 }]\n",
        "p.lohuwika.toml:5: error E1545: tolerance.items[0].param: tolerance of parameter 'vref' is not supported: --mc and --wc vary the R, C and L of the netlist and the parameters of devices",
    );
}

#[test]
fn c14_sweep_and_tolerance_do_not_run_together() {
    let toml = format!(
        "{STRIP}[[sweep]]\nparam = \"strip.length\"\nvalues = [1, 2]\n[tolerance]\nn = 10\n"
    );
    let p = Project::board(&toml);
    let r = p.check(&[]);
    assert_eq!((r.code, r.out.as_str()), (0, "check-project: ok\n"));
    let r = p.run("p.lohuwika.toml", &["-o", &p.path("x.csv")]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "p.lohuwika.toml:10: error E1547: tolerance: [[sweep]] and [tolerance] cannot run together in lohuwika run; remove one\n"
    );
    assert!(!p.s.path("x.csv").exists());
}

// R8 ----------------------------------------------------------------------------------------

const NOTICE: &str = "notice: lohuwika test runs every test once with nominal values and does not use [[sweep]] and [tolerance] of p.lohuwika.toml\n";

#[test]
fn c15_test_runs_once_at_nominal_with_one_notice() {
    let test = |min: &str| {
        format!(
            "netlist = \"a.cir\"\n{STRIP}params = {{ length = 2 }}\n\
             [[sweep]]\nparam = \"strip.length\"\nvalues = [1, 5]\n[tolerance]\nn = 50\n\
             [[tests]]\nname = \"current\"\nrun = {{ analysis = \"tran\", stop = \"2 ms\" }}\n\
             expect = [{{ probe = \"strip.i_total\", at = \"2 ms\", min = \"{min}\" }}]\n"
        )
    };
    let p = Project::new(&[
        ("a.cir", &format!("{STRIP_NETLIST}.end\n")),
        (
            "b.cir",
            &format!("{STRIP_NETLIST}Xstrip v12 0 generic_led_strip length=2\n.end\n"),
        ),
        ("p.lohuwika.toml", &test("1 A")),
    ]);
    let r = p.cli(
        "test",
        "p.lohuwika.toml",
        &[
            "--library",
            LIBRARY,
            "--test",
            "current",
            "--output",
            &p.path("o.csv"),
        ],
    );
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    assert_eq!(r.err, NOTICE);
    assert!(
        r.out.ends_with("1 passed, 0 failed, 0 errors\n"),
        "{}",
        r.out
    );
    let o = fs::read_to_string(p.s.path("o.csv")).expect("output");
    fs::remove_file(p.s.path("o.csv")).expect("remove");
    let b = p.run("b.cir", &[]);
    let nominal = Table::parse(&b.out).at("s(xstrip.i_total)", 2e-3);
    assert_eq!(Table::parse(&o).at("s(xstrip.i_total)", 2e-3), nominal);
    assert!(
        !o.starts_with("step") && !o.starts_with("run"),
        "{}",
        &o[..40]
    );
    // C16: a failing test, JSON.
    fs::write(p.s.path("p.lohuwika.toml"), test("100 A")).expect("write");
    let r = p.cli("test", "p.lohuwika.toml", &["--library", LIBRARY, "--json"]);
    assert_eq!(r.code, 3, "{}", r.out);
    assert_eq!(r.err, NOTICE);
    let v = json(&r.out);
    assert_eq!(v["tests"][0]["status"], "fail");
    assert!(
        close(v["tests"][0]["failure"]["value"].as_f64(), nominal),
        "{v}"
    );
    assert_eq!(v["tests"][0]["failure"]["unit"], "A");
}

#[test]
fn c16_no_notice_without_sweep_and_tolerance() {
    let p = Project::new(&[
        ("a.cir", &format!("{STRIP_NETLIST}.end\n")),
        (
            "p.lohuwika.toml",
            &format!(
                "netlist = \"a.cir\"\n{STRIP}[[tests]]\nname = \"current\"\nrun = {{ analysis = \"tran\", stop = \"2 ms\" }}\n\
                 expect = [{{ probe = \"strip.i_total\", at = \"2 ms\", min = \"100 A\" }}]\n"
            ),
        ),
    ]);
    let r = p.cli("test", "p.lohuwika.toml", &["--library", LIBRARY]);
    assert_eq!(r.code, 3, "{}", r.out);
    assert_eq!(r.err, "");
}

// R9 ----------------------------------------------------------------------------------------

/// Codes `E1500` to `E1599` in a text.
fn project_codes(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    for k in 0..b.len().saturating_sub(4) {
        if b[k] == b'E'
            && b[k + 1] == b'1'
            && b[k + 2] == b'5'
            && b[k + 3..k + 5].iter().all(u8::is_ascii_digit)
        {
            out.push(text[k..k + 5].to_owned());
        }
    }
    out.sort();
    out.dedup();
    out
}

#[test]
fn c17_every_new_code_is_documented_and_tested() {
    let source: String = ["sidecar/mod.rs", "sidecar/check.rs", "test_cmd.rs"]
        .iter()
        .map(|f| {
            fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src").join(f)).expect(f)
        })
        .collect();
    let codes = project_codes(&source);
    assert_eq!(codes.len(), 38, "{codes:?}");
    let doc = fs::read_to_string(Path::new(ROOT).join("docs/api/project.md")).expect("doc");
    let tests = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/project_sidecar.rs"
    ))
    .expect("this file");
    let mut rows = BTreeMap::new();
    for line in doc.lines() {
        if let Some(rest) = line.strip_prefix("| E15") {
            let cells: Vec<&str> = rest.split(" | ").collect();
            rows.insert(format!("E15{}", &rest[..2]), cells.len());
        }
    }
    for c in &codes {
        // Message, cause, fix: 4 cells after the code.
        assert_eq!(rows.get(c), Some(&4), "{c} in docs/api/project.md");
        assert!(
            tests.contains(&format!("error {c}:")) || tests.contains(&format!("\"{c} ")),
            "{c} not tested"
        );
    }
    assert_eq!(rows.len(), codes.len(), "{rows:?}");
}

#[test]
fn c18_no_new_code_reuses_an_old_one() {
    // The codes E1500 to E1548 were free in docs/api before LoHuWiKa#335. Only test.md may name
    // the codes a test reports (device probe, test stimulus); no other page uses one. Codes from
    // E1549 on belong to other tickets, for example E1550 to LoHuWiKa#360.
    for e in fs::read_dir(Path::new(ROOT).join("docs/api"))
        .expect("docs")
        .flatten()
    {
        let name = e.file_name().to_string_lossy().into_owned();
        let text = fs::read_to_string(e.path()).unwrap_or_default();
        let mut used = project_codes(&text);
        if name != "project.md" {
            used.retain(|c| c.as_str() <= "E1548");
        }
        match name.as_str() {
            "project.md" => assert_eq!(used.len(), 38, "{used:?}"),
            "test.md" => assert_eq!(used, ["E1520", "E1521", "E1525"], "{name}"),
            _ => assert_eq!(used, Vec::<String>::new(), "{name}"),
        }
    }
    // E1440 to E1443 keep their texts (docs/api/test.md).
    let r = cli(&[
        "test",
        "tests/fixtures/test_cmd/negative/E1440_unknown_key.lohuwika.toml",
    ]);
    assert_eq!(
        r.err,
        "lohuwika: error E1440 invalid test in tests/fixtures/test_cmd/negative/E1440_unknown_key.lohuwika.toml line 9: unknown key 'foo'\n"
    );
}

// R10 ---------------------------------------------------------------------------------------

#[test]
fn c19_check_of_the_clean_example_writes_nothing() {
    let p = Project::board(
        &fs::read_to_string(Path::new(EXAMPLE).join("fan-board.lohuwika.toml"))
            .expect("example")
            .replace(
                "netlist = \"board.cir\"\nkicad_netlist = \"fan-board.net\"\n",
                "",
            ),
    );
    let before = p.names();
    let start = Instant::now();
    let r = p.check(&[]);
    let text_time = start.elapsed();
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "check-project: ok\n", "")
    );
    let r = p.check(&["--json"]);
    assert_eq!(r.code, 0, "{}", r.out);
    let v = json(&r.out);
    assert_eq!(v["project_check_version"], "1.0");
    assert_eq!(v["project_format"], "1.0");
    assert_eq!(v["project"], "p.lohuwika.toml");
    assert_eq!(v["errors"], Value::Array(Vec::new()));
    assert_eq!(p.names(), before);
    if !cfg!(debug_assertions) {
        assert!(text_time < Duration::from_secs(1), "{text_time:?}");
    }
}

#[test]
fn c20_check_reports_every_problem_with_its_place() {
    let toml = "[[devices]]\nname = \"fan\"\npart = \"generic_fan_4pin\"\n\
                nodes = { gnd = \"J2.1\", v12 = \"J2.9\", tach = \"J2.3\", pwm = \"J2.4\" }\n\
                [[devices]]\nname = \"strip\"\npart = \"generic_led_strip\"\n\
                nodes = { vplus = \"J3.1\", gnd = \"J3.2\" }\nstimulus = { dim = \"wobble 1\" }\n\
                [[tests]]\nname = \"t\"\nrun = { analysis = \"tran\", stop = \"1 s\" }\n\
                expect = [{ probe = \"fan.nosuch\", at = \"1 s\", min = \"1 rpm\" }]\n";
    let p = Project::board(toml);
    let before = p.names();
    let start = Instant::now();
    let r = p.check(&["--json"]);
    let time = start.elapsed();
    assert_eq!(r.code, 1, "{}", r.out);
    let v = json(&r.out);
    let errors: Vec<(String, String, u64, String)> = v["errors"]
        .as_array()
        .expect("errors")
        .iter()
        .map(|e| {
            (
                e["code"].as_str().unwrap_or("").to_owned(),
                e["file"].as_str().unwrap_or("").to_owned(),
                e["line"].as_u64().unwrap_or(0),
                e["key"].as_str().unwrap_or("").to_owned(),
            )
        })
        .collect();
    let f = "p.lohuwika.toml".to_owned();
    assert_eq!(
        errors,
        [
            (
                "E1512".to_owned(),
                f.clone(),
                6,
                "devices[0].nodes.v12".to_owned()
            ),
            (
                "E0268".to_owned(),
                f.clone(),
                11,
                "devices[1].stimulus.dim".to_owned()
            ),
        ]
    );
    // The probe is checked once the devices are good.
    fs::write(
        p.s.path("p.lohuwika.toml"),
        format!(
            "netlist = \"board.cir\"\nkicad_netlist = \"fan-board.net\"\n{}",
            toml.replace("J2.9", "J2.2")
        ),
    )
    .expect("write");
    let r = p.check(&["--json"]);
    let v = json(&r.out);
    assert_eq!(v["errors"].as_array().map(Vec::len), Some(1), "{v}");
    assert_eq!(v["errors"][0]["code"], "E0268");
    assert_eq!(p.names(), before);
    if !cfg!(debug_assertions) {
        assert!(time < Duration::from_secs(1), "{time:?}");
    }
}

#[test]
fn c20_three_kinds_of_problem_at_once() {
    // Connector, stimulus of a test, probe of a test.
    let toml = "[[devices]]\nname = \"fan\"\npart = \"generic_fan_4pin\"\n\
                nodes = { gnd = \"J2.1\", v12 = \"J2.2\", tach = \"J2.3\", pwm = \"J2.4\" }\n\
                [[devices]]\nname = \"b\"\npart = \"generic_battery_li_lfp\"\n\
                nodes = { p = \"J7.1\", n = \"net:0\" }\n\
                [[tests]]\nname = \"t\"\nrun = { analysis = \"tran\", stop = \"1 s\" }\n\
                stimulus = { \"nofan.x\" = \"constant 1\" }\n\
                expect = [{ probe = \"fan.speed\", at = \"1 s\", min = \"1 V\" }]\n";
    let p = Project::board(toml);
    let r = p.check(&["--json"]);
    assert_eq!(r.code, 1, "{}", r.out);
    let v = json(&r.out);
    let errors: Vec<String> = v["errors"]
        .as_array()
        .expect("errors")
        .iter()
        .map(|e| {
            format!(
                "{} {}:{} {} {}",
                e["code"].as_str().unwrap_or(""),
                e["file"].as_str().unwrap_or(""),
                e["line"],
                e["key"].as_str().unwrap_or(""),
                e["message"].as_str().unwrap_or("")
            )
        })
        .collect();
    assert_eq!(
        errors,
        [
            "E1511 p.lohuwika.toml:10 devices[1].nodes.p connector 'J7' is not in the KiCad netlist fan-board.net",
            "E1521 p.lohuwika.toml:14 tests[0].stimulus.nofan.x stimulus 'nofan.x' of test 't': no device 'nofan' in [[devices]]",
        ]
    );
    // With good devices the probe follows.
    let good = toml.replace("J7.1", "J1.1");
    let p = Project::board(&good);
    let r = p.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:14: error E1521: tests[0].stimulus.nofan.x: stimulus 'nofan.x' of test 't': no device 'nofan' in [[devices]]\n\
         check-project: 1 error\n"
    );
    let p = Project::board(&good.replace("stimulus = { \"nofan.x\" = \"constant 1\" }\n", ""));
    let r = p.check(&[]);
    assert_eq!(
        r.out,
        "p.lohuwika.toml:14: error E1525: tests[0].expect[0].probe: probe 'fan.speed' is in rpm; min is in V, in test 't'\n\
         check-project: 1 error\n"
    );
}

#[test]
fn c21_check_with_a_wrong_command_line_or_a_missing_file() {
    let r = cli(&["check-project", "x.lohuwika.toml", "--nosuch"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error: unknown option '--nosuch'\nRun 'lohuwika --help' for usage.\n"
    );
    let r = cli(&["check-project"]);
    assert_eq!(r.code, 2);
    let r = cli(&["check-project", "a.lohuwika.toml", "b.lohuwika.toml"]);
    assert_eq!(r.code, 2);
    let r = cli(&["check-project", "a.lohuwika.toml", "--library"]);
    assert_eq!(r.code, 2);
    let p = Project::new(&[]);
    let r = p.cli("check-project", "none.lohuwika.toml", &[]);
    assert_eq!(r.code, 1);
    assert!(r.out.starts_with("error E1303: "), "{}", r.out);
    assert!(r.out.contains("none.lohuwika.toml"), "{}", r.out);
    let r = p.cli("check-project", "none.lohuwika.toml", &["--json"]);
    let v = json(&r.out);
    assert_eq!(v["errors"][0]["code"], "E1303");
    let p = Project::new(&[("p.lohuwika.toml", "netlist = \n")]);
    let r = p.check(&[]);
    assert_eq!(r.code, 1);
    assert!(
        r.out.starts_with("error E1304: invalid project file "),
        "{}",
        r.out
    );
}

#[test]
fn c21_format_version() {
    let p = Project::board("");
    for (v, line) in [
        ("\"1.0\"", None),
        ("\"2.0\"", Some("p.lohuwika.toml:1: error E1502: format_version: format_version '2.0' is not supported; this LoHuWiKa reads 1.0")),
        ("\"1\"", Some("p.lohuwika.toml:1: error E1502: format_version: format_version '1' must be \"<MAJOR>.<MINOR>\", like \"1.0\"")),
        ("1.0", Some("p.lohuwika.toml:1: error E1501: format_version: format_version must be a string, found a float")),
    ] {
        fs::write(p.s.path("p.lohuwika.toml"), format!("format_version = {v}\nnetlist = \"board.cir\"\n")).expect("write");
        let r = p.check(&[]);
        match line {
            None => assert_eq!(r.out, "check-project: ok\n"),
            Some(l) => assert_eq!(r.out, format!("{l}\ncheck-project: 1 error\n")),
        }
    }
}

// R11 ---------------------------------------------------------------------------------------

#[test]
fn c23_unknown_keys_and_the_old_table_name() {
    assert_eq!(
        problems(&format!(
            "{STRIP}colour = 1\n[[sweep]]\nparam = \"strip.length\"\nvalues = [1]\nsize = 2\n\
             [tolerance]\nn = 1\nruns = 3\nitems = [{{ type = \"r\", percent = 1, x = 0 }}]\n\
             [[instances]]\nname = \"a\"\n[misc]\n"
        )),
        [
            "p.lohuwika.toml:16: error E1500: instances: unknown key 'instances'; devices are [[devices]] tables (docs/api/project.md)",
            "p.lohuwika.toml:18: error E1500: misc: unknown key 'misc'",
            "p.lohuwika.toml:11: error E1500: sweep[0].size: unknown key 'size' in a sweep entry",
            "p.lohuwika.toml:14: error E1500: tolerance.runs: unknown key 'runs' in [tolerance]",
            "p.lohuwika.toml:15: error E1500: tolerance.items[0].x: unknown key 'x' in a tolerance item",
            "p.lohuwika.toml:7: error E1500: devices[0].colour: unknown key 'colour' in a device",
        ]
    );
    // Stimulus keys: drives of the part (E0267), and <device>.<drive> in a test (E1520).
    assert_eq!(
        problems(&format!("{STRIP}stimulus = {{ dimm = \"constant 1\" }}\n")),
        ["p.lohuwika.toml:7: error E0267: devices[0].stimulus.dimm: unknown drive 'dimm' for part 'generic_led_strip'"]
    );
    let p = Project::board("[[tests]]\nname = \"a\"\nrun = { analysis = \"tran\", stop = \"1 ms\" }\ncolour = 1\nexpect = [{ probe = \"v(v12)\", at = \"1 ms\", min = \"1 V\" }]\n");
    let r = p.cli("test", "p.lohuwika.toml", &[]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1440 invalid test in p.lohuwika.toml line 6: unknown key 'colour'\n"
    );
}

#[test]
fn c22_existing_project_files_give_the_old_results() {
    // Projects of LoHuWiKa#141: text and JSON output as documented there (`tests/test_cmd.rs`
    // compares the values); here: `check-project` accepts them and finds the same E144x.
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/test_cmd");
    for (file, code) in [
        ("rc/rc.lohuwika.toml", None),
        ("cases/checks.lohuwika.toml", None),
        ("two/a.lohuwika.toml", None),
        ("negative/E1440_unknown_key.lohuwika.toml", Some("E1440")),
        ("negative/E1442_unknown_probe.lohuwika.toml", Some("E1442")),
    ] {
        let f = dir.join(file).to_string_lossy().into_owned();
        let r = cli(&["check-project", &f]);
        match code {
            None => assert_eq!(
                (r.code, r.out.as_str()),
                (0, "check-project: ok\n"),
                "{file}"
            ),
            Some(c) => {
                assert_eq!(r.code, 1, "{file}: {}", r.out);
                assert!(r.out.contains(&format!("error {c}: ")), "{file}: {}", r.out);
            }
        }
    }
}

// R12 ---------------------------------------------------------------------------------------

/// Name, size and bytes of the KiCad files of the example (stronger than their SHA-256).
fn kicad_hashes() -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = fs::read_dir(EXAMPLE)
        .expect("example")
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().contains(".kicad_"))
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                fs::read(e.path()).expect("file"),
            )
        })
        .collect();
    v.sort();
    v
}

#[test]
fn c24_the_example_checks_runs_and_passes_without_touching_kicad() {
    let before = kicad_hashes();
    assert_eq!(before.len(), 2);
    let project = format!("{EXAMPLE}/fan-board.lohuwika.toml");
    let r = cli(&["check-project", &project, "--library", LIBRARY]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "check-project: ok\n"),
        "{}",
        r.err
    );
    let out = Scratch::new();
    let csv = out.path("fan.csv").to_string_lossy().into_owned();
    let r = cli(&["run", &project, "--library", LIBRARY, "-o", &csv]);
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&fs::read_to_string(&csv).expect("csv"));
    let _ = fs::remove_file(&csv);
    let speed = t.at("s(xfan.speed)", 2.0);
    assert!(speed > 1500.0, "{speed}");
    let r = cli(&["test", &project, "--library", LIBRARY, "--json"]);
    assert_eq!(r.code, 0, "{}{}", r.out, r.err);
    let v = json(&r.out);
    for t in v["tests"].as_array().expect("tests") {
        assert_eq!(t["status"], "pass", "{t}");
    }
    assert_eq!(kicad_hashes(), before);
}

#[test]
fn c25_open_battery_pin_in_the_example() {
    let before = kicad_hashes();
    let text =
        fs::read_to_string(Path::new(EXAMPLE).join("fan-board.lohuwika.toml")).expect("example");
    let open = text.replace(
        "nodes = { p = \"J1.1\", n = \"J1.2\" }",
        "nodes = { p = \"J1.1\" }",
    );
    assert_ne!(open, text);
    let lines = problems(&open.replace(
        "format_version = \"1.0\"\nnetlist = \"board.cir\"\nkicad_netlist = \"fan-board.net\"\n",
        "",
    ));
    assert_eq!(
        lines,
        ["p.lohuwika.toml:7: error E1514: devices[0].nodes: pin 'n' of part 'generic_battery_li_lfp' is not connected; nodes needs every pin (p, n)"]
    );
    assert_eq!(kicad_hashes(), before);
}

// LoHuWiKa#025: report 1.2 gives the allowed count as `limit` of `limit_violations`.
#[test]
fn t025_limit_violations_failure_has_the_allowed_count() {
    let (code, v) = limit_test(&limits(2, "{ limit_violations = 1 }"));
    assert_eq!(code, 3, "{v}");
    let f = &v["tests"][0]["failure"];
    assert_eq!(
        (&f["check"], &f["value"], &f["limit"]),
        (&"limit_violations max".into(), &2.0.into(), &1.0.into())
    );
    let (code, v) = limit_test(&limits(1, "{ limit_violations = 1 }"));
    assert_eq!((code, &v["tests"][0]["failure"]), (0, &Value::Null), "{v}");
}

/// LoHuWiKa#337: a project folder with a space, outside the current folder. Messages name the
/// project file as given on the command line and a stimulus file joined to its folder with `/`,
/// on every system ([docs/api/project.md](../../../docs/api/project.md#lohuwika-check-project)).
#[test]
fn paths_with_a_space_in_the_messages() {
    let read = |n: &str| fs::read_to_string(Path::new(EXAMPLE).join(n)).expect(n);
    let mut s = Scratch::new();
    fs::create_dir_all(s.path("a b")).expect("folder");
    s.write("a b/board.cir", &read("board.cir"));
    s.write("a b/fan-board.net", &read("fan-board.net"));
    let head = "netlist = \"board.cir\"\nkicad_netlist = \"fan-board.net\"\n";
    let project = s.path("a b").join("p.lohuwika.toml");
    let shown = project.to_string_lossy().into_owned();
    let check = |stim: &str, json: bool| {
        fs::write(
            &project,
            format!("{head}{STRIP}stimulus = {{ dim = \"{stim}\" }}\n"),
        )
        .expect("write");
        let mut args = vec!["check-project", shown.as_str(), "--library", LIBRARY];
        if json {
            args.push("--json");
        }
        cli(&args)
    };
    // Positive: the clean project.
    let r = check("constant 1", false);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "check-project: ok\n", "")
    );
    // Negative: a missing stimulus file.
    let folder = s.path("a b").to_string_lossy().replace('\\', "/");
    let message = format!("measurement '{folder}/nosuch.csv' not found or unreadable");
    let r = check("pwl file=nosuch.csv", false);
    assert_eq!(
        (r.code, r.out.as_str()),
        (
            1,
            format!(
                "{shown}:7: error E0264: devices[0].stimulus.dim: {message}\ncheck-project: 1 error\n"
            )
            .as_str()
        )
    );
    let r = check("pwl file=nosuch.csv", true);
    assert_eq!(r.code, 1, "{}", r.out);
    let v = json(&r.out);
    assert_eq!(v["project"], shown.as_str());
    assert_eq!(v["errors"][0]["code"], "E0264");
    assert_eq!(v["errors"][0]["file"], shown.as_str());
    assert_eq!(v["errors"][0]["line"], 7);
    assert_eq!(v["errors"][0]["message"], message.as_str());
    let _ = fs::remove_dir_all(s.path("a b"));
}

/// LoHuWiKa#353: `run` of a folder with the name of a project file, without one inside.
#[test]
fn run_of_a_folder_without_a_project_file() {
    let dir = unique_temp_dir("lohuwika-353");
    let folder = dir.join("x.lohuwika.toml");
    std::fs::create_dir_all(&folder).expect("folder");
    let arg = folder.to_string_lossy().into_owned();
    let want =
        format!("error E1303: cannot read project '{arg}': no project file (*.lohuwika.toml)\n");
    let r = cli(&["run", &arg]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (1, "", want.as_str())
    );
    let check = cli(&["check-project", &arg]);
    assert_eq!(check.code, 1);
    assert!(
        format!("{}{}", check.out, check.err).contains(&want),
        "{}{}",
        check.out,
        check.err
    );
    // With a project file inside it runs.
    std::fs::write(folder.join("r.cir"), "t\nV1 a 0 1\nR1 a 0 1k\n.op\n.end\n").expect("netlist");
    std::fs::write(folder.join("p.lohuwika.toml"), "netlist = \"r.cir\"\n").expect("project");
    let r = cli(&["run", &arg]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let _ = std::fs::remove_dir_all(&dir);
}
