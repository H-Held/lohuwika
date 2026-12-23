// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#072: `lohuwika import asc`. The schematics in `data/asc` are drawn for this test.

mod support;

use std::path::{Path, PathBuf};

use support::{broken_links, cli, repo_doc, Run, Scratch};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/asc")
        .join(name)
}

fn text(name: &str) -> String {
    std::fs::read_to_string(data(name)).expect("test data")
}

/// Import `file` with `more`.
fn import(file: &str, more: &[&str]) -> Run {
    cli(&[&["import", "asc", file], more].concat())
}

/// Lines of the netlist between title and `.end`.
fn lines(netlist: &str) -> Vec<&str> {
    let all: Vec<&str> = netlist.lines().collect();
    assert_eq!(all.last(), Some(&".end"));
    all[1..all.len() - 1].to_vec()
}

/// A sheet with `body`.
fn sheet(body: &str) -> String {
    format!("Version 4\nSHEET 1 880 680\n{body}")
}

/// Value of measurement `name` in the table on standard error of a run.
fn measured(r: &Run, name: &str) -> f64 {
    let row = r.err.lines().find(|l| l.starts_with(name));
    let cell = row.and_then(|l| l.split('|').nth(1));
    let value = cell.and_then(|c| c.trim().parse().ok());
    value.unwrap_or_else(|| panic!("{name}: {}", r.err))
}

/// Import data file `name`, run the netlist.
fn imported_run(name: &str) -> (String, Run) {
    let mut s = Scratch::new();
    let out = s.write("out.cir", "");
    let r = import(&data(name).to_string_lossy(), &["-o", &out]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
    (std::fs::read_to_string(&out).expect("netlist"), run)
}

#[test]
fn c1_c6_c7_c13_rc_low_pass_runs() {
    let (netlist, run) = imported_run("rc.asc");
    let want = [
        "V1 in 0 PULSE(0 5 1m 1u 1u 1 2)",
        "R1 out in 1k",
        "C1 out 0 1u",
        ".tran 10u 8m",
        ".meas tran tau trig v(in) val=2.5 rise=1 targ v(out) val=3.1606028 rise=1",
        "* not supported by lohuwika: .four 1k V(out)",
    ];
    assert_eq!(lines(&netlist), want);
    let title = "* rc.asc, imported by lohuwika import asc";
    assert_eq!(netlist.lines().next(), Some(title));
    let tau = measured(&run, "tau");
    assert!((tau / 1e-3 - 1.0).abs() < 0.01, "{tau}");
    // Without -o: standard output. The line that does not run is also a warning.
    let r = import(&data("rc.asc").to_string_lossy(), &[]);
    let warning = "warning: not supported by lohuwika: .four 1k V(out)\n";
    assert_eq!((r.code, r.out, r.err.as_str()), (0, netlist, warning));
}

#[test]
fn c2_resistor_in_eight_orientations() {
    // Both pins relative to the origin, from the rotation of (16, 16) and (16, 96).
    let mut s = Scratch::new();
    for (turn, a, b) in [
        ("R0", (16, 16), (16, 96)),
        ("R90", (-16, 16), (-96, 16)),
        ("R180", (-16, -16), (-16, -96)),
        ("R270", (16, -16), (96, -16)),
        ("M0", (-16, 16), (-16, 96)),
        ("M90", (16, 16), (96, 16)),
        ("M180", (16, -16), (16, -96)),
        ("M270", (-16, -16), (-96, -16)),
    ] {
        let at = |(x, y): (i32, i32)| format!("{} {}", 320 + x, 240 + y);
        let body = format!(
            "FLAG {} a\nFLAG {} b\nSYMBOL res 320 240 {turn}\nSYMATTR InstName R1\n\
             SYMATTR Value 1k\n",
            at(a),
            at(b)
        );
        let r = import(&s.write("r.asc", &sheet(&body)), &[]);
        assert_eq!((r.code, lines(&r.out)), (0, vec!["R1 a b 1k"]), "{turn}");
    }
}

#[test]
fn c3_npn_amplifier() {
    let (netlist, run) = imported_run("amplifier.asc");
    let l = lines(&netlist);
    assert!(l.contains(&"Q1 c b e NPN"), "{netlist}");
    assert!(l.contains(&"R3 +12V c 4.7K"), "{netlist}");
    assert!(l.contains(&".model NPN NPN"), "{netlist}");
    // Ideal divider 2.105 V minus about 0.8 V; collector current about the emitter current.
    let (ve, vc) = (measured(&run, "ve"), measured(&run, "vc"));
    assert!((1.1..1.5).contains(&ve), "{ve}");
    let ratio = (12.0 - vc) / 4.7 / ve;
    assert!((ratio - 100.0 / 101.0).abs() < 1e-3, "{ratio}");
}

#[test]
fn c4_symbol_file_next_to_the_schematic() {
    let (netlist, run) = imported_run("custom.asc");
    assert!(
        lines(&netlist).contains(&"XU1 in out 0 divider r=2k"),
        "{netlist}"
    );
    assert!((measured(&run, "u") - 2.0).abs() < 1e-6);
    // In another folder, with other upper and lower case.
    let mut s = Scratch::new();
    let file = s.write("custom.asc", &text("custom.asc"));
    let mut other = Scratch::new();
    let symbol = other.write("DIVIDER.ASY", &text("divider.asy"));
    let dir = Path::new(&symbol).parent().expect("folder");
    let r = import(&file, &["--symbols", &dir.to_string_lossy()]);
    assert_eq!((r.code, r.out), (0, netlist));
}

#[test]
fn c5_symbol_without_pin_data() {
    let mut s = Scratch::new();
    let file = s.write("custom.asc", &text("custom.asc"));
    let out = Path::new(&file).with_file_name("never.cir");
    let r = import(&file, &["-o", &out.to_string_lossy()]);
    let want = "error E1100: symbol 'divider' at (192, 96): no pin data; put divider.asy next to \
                the file or use --symbols\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", want));
    assert!(!out.exists());
}

#[test]
fn c8_open_pin() {
    let mut s = Scratch::new();
    let body = "WIRE 0 0 96 0\nFLAG 0 0 a\nSYMBOL res 80 -16 R0\nSYMATTR InstName R1\n\
                SYMATTR Value 1k\n";
    let r = import(&s.write("r.asc", &sheet(body)), &[]);
    let first = r.err.lines().next();
    assert_eq!(first, Some("warning: pin R1.2 at (96, 80) unconnected"));
    assert_eq!((r.code, lines(&r.out)), (0, vec!["R1 a NC001 1k"]));
}

#[test]
fn c9_c14_c15_text_encodings() {
    let mut s = Scratch::new();
    let utf8 = text("rc.asc").replace("Value 1u", "Value 1\u{b5}");
    let want = import(&data("rc.asc").to_string_lossy(), &[]).out;
    let utf16 = |bom: bool| {
        let units = bom.then_some(0xfeff).into_iter().chain(utf8.encode_utf16());
        units.flat_map(u16::to_le_bytes).collect::<Vec<u8>>()
    };
    let latin: Vec<u8> = utf8.chars().map(|c| c as u8).collect();
    assert!(latin.contains(&0xb5));
    let greek = utf8.replace('\u{b5}', "\u{3bc}");
    let marked = format!("\u{feff}{utf8}");
    let file = s.write("rc.asc", "");
    for bytes in [
        utf8.clone().into_bytes(),
        utf16(true),
        utf16(false),
        latin.clone(),
        greek.into_bytes(),
        marked.into_bytes(),
    ] {
        std::fs::write(&file, &bytes).expect("file");
        let r = import(&file, &[]);
        assert_eq!((r.code, &r.out), (0, &want));
    }
    // The result is the netlist of c1, which runs.
    let out = Path::new(&file).with_file_name("never.cir");
    let undefined = [&latin[..], &[0x81]].concat();
    let odd = [&utf16(true)[..], &[0x20]].concat();
    let half_pair = [&utf16(true)[..], &[0x00, 0xd8]].concat();
    let big_endian: Vec<u8> = utf8.encode_utf16().flat_map(u16::to_be_bytes).collect();
    for bytes in [undefined, odd, half_pair, big_endian] {
        std::fs::write(&file, &bytes).expect("file");
        let r = import(&file, &["-o", &out.to_string_lossy()]);
        let text = format!("error E1101: {file}: unknown text encoding\n");
        assert_eq!((r.code, r.err), (1, text));
        assert!(!out.exists());
    }
}

#[test]
fn c10_c11_files_that_are_no_schematic() {
    let mut s = Scratch::new();
    let not = |f: &str| format!("error E1102: {f}: not an LTspice schematic\n");
    for body in ["", "hello world\n", "WIRE 0 0 1 1\nVersion 4\n"] {
        let file = s.write("a.asc", body);
        let r = import(&file, &[]);
        assert_eq!((r.code, r.err), (1, not(&file)));
    }
    for (body, code, problem) in [
        ("SYMBOL res 0 0 R45\n", "E1103", "unknown orientation 'R45'"),
        ("SYMBOL res 0 0 X0\n", "E1103", "unknown orientation 'X0'"),
        (
            "SYMBOL res 0 0 \u{b5}0\n",
            "E1103",
            "unknown orientation 'u0'",
        ),
        ("WIRE 0 0 1\n", "E1106", "invalid WIRE line"),
        (
            "WIRE 0 0 1 99999999999999999999\n",
            "E1106",
            "invalid WIRE line",
        ),
        ("FLAG 0 0\n", "E1106", "invalid FLAG line"),
        ("SYMBOL res\n", "E1106", "invalid SYMBOL line"),
        ("SYMBOL res x 0 R0\n", "E1106", "invalid SYMBOL line"),
        ("TEXT a b Left 2 !.op\n", "E1106", "invalid TEXT line"),
    ] {
        let file = s.write("a.asc", &sheet(body));
        let r = import(&file, &[]);
        let want = format!("error {code}: {file} line 3: {problem}\n");
        assert_eq!((r.code, r.err), (1, want));
    }
    let r = import("missing.asc", &[]);
    let start = "error E1104: missing.asc: cannot read: ";
    assert!(r.code == 1 && r.err.starts_with(start), "{}", r.err);
}

#[test]
fn wrong_symbol_files() {
    let mut s = Scratch::new();
    let file = s.write("a.asc", &sheet("SYMBOL my 16 32 R0\n"));
    let asy = s.write("my.asy", "PIN 0 0 NONE 0\n");
    let r = import(&file, &[]);
    let want = format!("error E1102: {asy}: not an LTspice symbol\n");
    assert_eq!((r.code, r.err), (1, want));
    s.write("my.asy", "Version 4\nPIN 0 NONE 0\n");
    let r = import(&file, &[]);
    let want = format!("error E1106: {asy} line 2: invalid PIN line\n");
    assert_eq!((r.code, r.err), (1, want));
    s.write("my.asy", "Version 4\nPIN 0 0 NONE 0\n");
    let r = import(&file, &[]);
    let want = format!(
        "error E1105: {file}: symbol 'my' at (16, 32): hierarchical sheets are not supported\n"
    );
    assert_eq!((r.code, r.err), (1, want));
    // Without pins it is a drawing. The path in the name stays inside the folders.
    s.write("my.asy", "Version 4\nLINE Normal 0 0 1 1\n");
    let r = import(&file, &[]);
    assert_eq!((r.code, lines(&r.out).len()), (0, 0));
    let file = s.write("a.asc", &sheet("SYMBOL ..\\..\\your 0 0 R0\n"));
    let r = import(&file, &[]);
    let start = "error E1100: symbol '..\\..\\your' at (0, 0): no pin data; ";
    assert!(r.code == 1 && r.err.starts_with(start), "{}", r.err);
}

#[test]
fn c12_ground_and_net_names() {
    let mut s = Scratch::new();
    let resistor = |x: i32, name: &str| {
        format!("SYMBOL res {x} 0 R0\nSYMATTR InstName {name}\nSYMATTR Value 1k\n")
    };
    // R1 between ground and `in`; the second `IN` is the same net, `GND` is ground.
    let body = "FLAG 16 16 0\nFLAG 16 96 in\nFLAG 116 16 GND\nFLAG 116 96 IN\nFLAG 216 16 a b\n\
                FLAG 216 96 a_b\nFLAG 216 96 0\n"
        .to_owned()
        + &resistor(0, "R1")
        + &resistor(100, "R2")
        + &resistor(200, "R3");
    let r = import(&s.write("a.asc", &sheet(&body)), &[]);
    let want = ["R1 0 in 1k", "R2 0 in 1k", "R3 a_b 0 1k"];
    assert_eq!((r.code, lines(&r.out)), (0, want.to_vec()), "{}", r.err);
    let w: Vec<&str> = r.err.lines().take(2).collect();
    let want = [
        "warning: net a b is named a_b in the netlist",
        "warning: net 0 is also named a_b; only 0 is known in the netlist",
    ];
    assert_eq!(w, want);
}

/// Wires join where one ends on the other or on a pin, not where they only cross.
#[test]
fn junctions_and_crossings() {
    let mut s = Scratch::new();
    let row = "FLAG 0 0 row\nWIRE 0 0 200 0\nFLAG 100 -50 column\n";
    let resistor = "SYMBOL res 84 34 R0\nSYMATTR InstName R1\nSYMATTR Value 1k\nFLAG 100 130 0\n";
    for (column, net) in [
        ("WIRE 100 -50 100 50\n", "column"),
        ("WIRE 100 -50 100 0\nWIRE 100 0 100 50\n", "row"),
        ("WIRE 100 -50 100 100\n", "column"),
        ("WIRE 0 -50 100 50\nFLAG 50 0 x\n", "row"),
    ] {
        let r = import(
            &s.write("a.asc", &sheet(&(row.to_owned() + column + resistor))),
            &[],
        );
        let want = format!("R1 {net} 0 1k");
        assert_eq!(
            (r.code, lines(&r.out)),
            (0, vec![want.as_str()]),
            "{column}"
        );
    }
}

/// Every standard symbol with its nodes in the order of the netlist.
#[test]
fn standard_symbols() {
    let two = |a, b| vec![a, b];
    let mut s = Scratch::new();
    for (symbol, name, pins, want) in [
        ("res", "R1", two((16, 16), (16, 96)), "R1 p0 p1 5"),
        ("cap", "C1", two((16, 0), (16, 64)), "C1 p0 p1 5"),
        ("ind", "L1", two((16, 16), (16, 96)), "L1 p0 p1 5"),
        ("voltage", "V1", two((0, 16), (0, 96)), "V1 p0 p1 5"),
        ("current", "I1", two((0, 0), (0, 80)), "I1 p0 p1 5"),
        ("diode", "D1", two((16, 0), (16, 64)), "D1 p0 p1 5"),
        ("zener", "D1", two((16, 0), (16, 64)), "D1 p0 p1 5"),
        ("schottky", "D1", two((16, 0), (16, 64)), "D1 p0 p1 5"),
        ("LED", "D1", two((16, 0), (16, 64)), "D1 p0 p1 5"),
        (
            "npn",
            "Q1",
            vec![(64, 0), (0, 48), (64, 96)],
            "Q1 p0 p1 p2 5",
        ),
        (
            "pnp",
            "Q1",
            vec![(64, 0), (0, 48), (64, 96)],
            "Q1 p0 p1 p2 5",
        ),
        (
            "nmos",
            "M1",
            vec![(48, 0), (0, 80), (48, 96)],
            "M1 p0 p1 p2 p2 5",
        ),
        (
            "pmos",
            "M1",
            vec![(48, 0), (0, 80), (48, 96)],
            "M1 p0 p1 p2 p2 5",
        ),
        ("bv", "B1", two((0, 16), (0, 96)), "B1 p0 p1 5"),
        ("bi", "B1", two((0, 0), (0, 80)), "B1 p0 p1 5"),
        (
            "e",
            "E1",
            vec![(0, 16), (0, 96), (-48, 32), (-48, 80)],
            "E1 p0 p1 p2 p3 5",
        ),
        (
            "g",
            "G1",
            vec![(0, 96), (0, 16), (-48, 32), (-48, 80)],
            "G1 p0 p1 p2 p3 5",
        ),
        ("f", "F1", two((0, 0), (0, 80)), "F1 p0 p1 5"),
        ("h", "H1", two((0, 16), (0, 96)), "H1 p0 p1 5"),
        (
            "sw",
            "S1",
            vec![(0, 16), (0, 96), (-48, 80), (-48, 32)],
            "S1 p0 p1 p2 p3 5",
        ),
    ] {
        let flags: String = pins
            .iter()
            .enumerate()
            .map(|(k, (x, y))| format!("FLAG {x} {y} p{k}\n"))
            .collect();
        let part = format!("SYMBOL {symbol} 0 0 R0\nSYMATTR InstName {name}\nSYMATTR Value 5\n");
        let r = import(&s.write("a.asc", &sheet(&(flags + &part))), &[]);
        assert_eq!((r.code, lines(&r.out)), (0, vec![want]), "{symbol}");
    }
}

#[test]
fn parasitics_and_descriptions_of_a_component() {
    let mut s = Scratch::new();
    let body = "FLAG 16 0 a\nFLAG 16 64 0\nSYMBOL cap 0 0 R0\nSYMATTR InstName C1\n\
                SYMATTR Value 10\u{b5}\n\
                SYMATTR SpiceLine V=25 Irms=2 Rser=5m Lser=1n Rpar=1Meg Cpar=0 mfg=\"A B\"\n";
    let r = import(&s.write("a.asc", &sheet(body)), &[]);
    let want = [
        "Rser_C1 a C1_rser 5m",
        "Lser_C1 C1_rser C1_lser 1n",
        "Rpar_C1 a 0 1Meg",
        "C1 C1_lser 0 10u",
    ];
    assert_eq!((r.code, lines(&r.out)), (0, want.to_vec()));
    // No value: the netlist does not run, and the import says so.
    let body = "FLAG 16 16 a\nFLAG 16 96 0\nSYMBOL res 0 0 R0\nSYMATTR InstName R1\n";
    let r = import(&s.write("a.asc", &sheet(body)), &[]);
    let w: Vec<&str> = r.err.lines().collect();
    assert_eq!(w[0], "warning: R1 has no value");
    assert!(w[1].starts_with("warning: lohuwika run does not take the netlist yet: "));
    assert_eq!((r.code, lines(&r.out)), (0, vec!["R1 a 0 R"]));
}

#[test]
fn model_files_of_a_symbol() {
    let mut s = Scratch::new();
    s.write(
        "amp.asy",
        "Version 4\nPIN 0 0 NONE 0\nPIN 0 16 NONE 0\nSYMATTR Prefix X\n\
         SYMATTR SpiceModel lib\\amp.lib\nSYMATTR Value2 amp\n",
    );
    let body = "FLAG 0 0 a\nFLAG 0 16 0\nFLAG 100 0 b\nFLAG 100 16 0\n\
                SYMBOL amp 0 0 R0\nSYMATTR InstName U1\n\
                SYMBOL amp 100 0 R0\nSYMATTR InstName X2\nSYMATTR Value2 fast\n";
    let r = import(&s.write("a.asc", &sheet(body)), &[]);
    let want = ["XU1 a 0 amp", "X2 b 0 fast", ".include \"lib/amp.lib\""];
    assert_eq!((r.code, lines(&r.out)), (0, want.to_vec()));
}

#[test]
fn wrong_command_lines() {
    for (args, want) in [
        (vec![], "import needs a format: asc"),
        (vec!["kicad"], "unknown import format 'kicad'"),
        (vec!["asc"], "import asc needs a schematic"),
        (
            vec!["asc", "a.asc", "b.asc"],
            "more than one schematic given",
        ),
        (vec!["asc", "a.asc", "-o"], "option -o needs a file name"),
        (
            vec!["asc", "a.asc", "--symbols"],
            "option --symbols needs a directory",
        ),
        (vec!["asc", "a.asc", "--sym", "x"], "unknown option '--sym'"),
        (
            vec!["asc", "a.asc", "-o", "a.ASC"],
            "the output is a netlist, not an .asc file",
        ),
    ] {
        let r = cli(&[&["import"], &args[..]].concat());
        let first = r.err.lines().next();
        let want = format!("lohuwika: error: {want}");
        assert_eq!(
            (r.code, r.out.as_str(), first),
            (2, "", Some(want.as_str()))
        );
    }
    let out = Path::new("no-such-folder").join("a.cir");
    let r = import(
        &data("rc.asc").to_string_lossy(),
        &["-o", &out.to_string_lossy()],
    );
    let start = format!("error E1104: {}: cannot write: ", out.display());
    let last = r.err.lines().last().expect("message");
    assert!(r.code == 1 && last.starts_with(&start), "{}", r.err);
}

#[test]
fn page_has_valid_links() {
    let (doc, base) = repo_doc("docs/api/import-asc.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("(measurements.md", "(no-measurements.md", 1);
    assert_eq!(broken_links(&bad, &base).len(), 1);
}
