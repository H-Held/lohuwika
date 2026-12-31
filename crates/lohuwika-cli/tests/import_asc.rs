// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#072: `lohuwika import asc`. The schematics in `data/asc` are drawn for this test.

use crate::support;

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

/// 1 mA through a diode without a model name, with `directives`.
fn diode(directives: &str) -> String {
    sheet(&format!(
        "FLAG 0 0 a\nFLAG 0 80 0\nFLAG 200 0 a\nFLAG 200 64 0\nSYMBOL current 0 80 R180\n\
         SYMATTR InstName I1\nSYMATTR Value 1m\nSYMBOL diode 184 0 R0\nSYMATTR InstName D1\n\
         TEXT 0 200 Left 2 !{directives}.tran 1m\\n.meas tran v max V(a)\n"
    ))
}

/// Import `text` as `a.asc` in `s` and run the netlist next to it.
fn run_in(s: &mut Scratch, text: &str) -> (String, String, Run) {
    let file = s.write("a.asc", text);
    let out = s.write("a.cir", "");
    let r = import(&file, &["-o", &out]);
    assert_eq!(r.code, 0, "{}", r.err);
    let netlist = std::fs::read_to_string(&out).expect("netlist");
    (netlist, r.err, cli(&["run", &out]))
}

/// LoHuWiKa#266: the model of an included file counts, not a default one.
#[test]
fn asc266_c1_c2_model_of_an_included_file() {
    // 1 mA = Is * exp(V / Vt), Vt at 27 degC.
    let want = 0.025_865 * lohuwika_math::ln(1e3);
    let mut s = Scratch::new();
    std::fs::create_dir(s.path("sub")).expect("folder");
    s.write("my.lib", ".model D D(Is=1e-6 N=1)\n");
    s.write("outer.lib", "* nested\n.inc sub/inner.lib\n");
    s.write("sub/inner.lib", ".inc deep.lib\n");
    s.write("sub/deep.lib", ".MODEL d D(Is=1e-6 N=1)\n");
    s.write(
        "corners.lib",
        ".lib slow\n.model D D(Is=1e-9 N=1)\n.endl\n.lib fast\n.model D D(Is=1e-6 N=1)\n.endl\n",
    );
    for directive in [
        ".inc my.lib\\n",
        ".lib \"my.lib\"\\n",
        ".include outer.lib\\n",
        ".lib corners.lib FAST\\n",
        ".model D D(Is=1e-6 N=1)\\n",
    ] {
        let (netlist, err, run) = run_in(&mut s, &diode(directive));
        assert!(!netlist.contains(".model D D\n"), "{netlist}");
        assert_eq!((err.as_str(), run.code), ("", 0), "{directive} {}", run.err);
        let v = measured(&run, "v");
        assert!((v - want).abs() < 2e-4, "{directive}: {v}");
    }
    // Without a definition outside of a subcircuit and in the wanted section: as before.
    s.write(
        "local.lib",
        ".subckt x a\n.model D D(Is=1e-6 N=1)\n.inc my.lib\n.ends\n",
    );
    s.write(
        "empty.lib",
        ".lib none\n.endl\n.lib fast\n.model D D\n.endl\n",
    );
    for directive in ["", ".inc local.lib\\n", ".lib empty.lib none\\n"] {
        let (netlist, _, run) = run_in(&mut s, &diode(directive));
        assert!(netlist.contains("\n.model D D\n"), "{netlist}");
        let v = measured(&run, "v");
        assert!((v - 0.655).abs() < 1e-3, "{directive}: {v}");
    }
    // LTspice takes `.lib <file>` in a file as an include, `lohuwika run` does not: no silent
    // default model.
    s.write("old.lib", ".lib my.lib\n");
    let (netlist, _, run) = run_in(&mut s, &diode(".inc old.lib\\n"));
    assert!(!netlist.contains(".model D D\n"), "{netlist}");
    assert_eq!(run.code, 1, "{}", run.err);
    std::fs::remove_dir_all(s.path("sub")).expect("folder");
}

/// A file that cannot be read gives a warning; its model wins when it is there later.
#[test]
fn asc266_included_file_that_cannot_be_read() {
    let mut s = Scratch::new();
    let text = diode(".inc sub\\later.lib\\n");
    let (netlist, err, run) = run_in(&mut s, &text);
    let start = "warning: included file sub/later.lib: cannot read: ";
    assert_eq!(err.matches(start).count(), 1, "{err}");
    assert_eq!(run.code, 1);
    let want = [".model D D", ".include \"sub/later.lib\""];
    assert_eq!(lines(&netlist)[2..4], want);
    std::fs::create_dir(s.path("sub")).expect("folder");
    s.write("sub/later.lib", ".model D D(Is=1e-6 N=1)\n.inc gone.lib\n");
    let (_, err, _) = run_in(&mut s, &text);
    let start = "warning: included file gone.lib: cannot read: ";
    assert!(err.starts_with(start), "{err}");
    s.write("sub/later.lib", ".model D D(Is=1e-6 N=1)\n");
    let run = cli(&["run", &s.path("a.cir").to_string_lossy()]);
    assert!((measured(&run, "v") - 0.1786).abs() < 2e-4);
    std::fs::remove_dir_all(s.path("sub")).expect("folder");
    // Files that include each other: the import ends.
    s.write("one.lib", ".inc two.lib\n");
    s.write("two.lib", ".inc one.lib\n.model D D(Is=1e-6 N=1)\n");
    let file = s.write("a.asc", &diode(".inc one.lib\\n"));
    let r = import(&file, &[]);
    assert!(r.code == 0 && !r.out.contains(".model D D"), "{}", r.out);
}

/// Nets `3p3` and `1p8`; `B1` drives `out` with twice `V(1p8)`.
#[test]
fn asc266_c3_names_like_numbers_stay() {
    let mut s = Scratch::new();
    let body = "FLAG 0 16 3p3\nFLAG 0 96 0\nSYMBOL voltage 0 0 R0\nSYMATTR InstName V1\n\
                SYMATTR Value 3.3\nFLAG 100 16 1p8\nFLAG 100 96 0\nSYMBOL voltage 100 0 R0\n\
                SYMATTR InstName V2\nSYMATTR Value 1.8\nFLAG 200 16 out\nFLAG 200 96 0\n\
                SYMBOL bv 200 0 R0\nSYMATTR InstName B1\nSYMATTR Value V=V(1p8)*2\n\
                TEXT 0 200 Left 2 !R1 3p3 0 1k\\nR2 out 0 4K7\\n.tran 1m\\n\
                .meas tran x max V(3p3)\\n.meas tran y max V(out)\\n\
                .meas tran z max V(3p3)*2k2\n";
    let (netlist, err, run) = run_in(&mut s, &sheet(body));
    let want = [
        "V1 3p3 0 3.3",
        "V2 1p8 0 1.8",
        "B1 out 0 V=V(1p8)*2",
        "R1 3p3 0 1k",
        "R2 out 0 4.7K",
        ".tran 1e-06 1m",
        ".meas tran x max V(3p3)",
        ".meas tran y max V(out)",
        ".meas tran z max {V(3p3)*2.2k}",
    ];
    assert_eq!((lines(&netlist), err.as_str()), (want.to_vec(), ""));
    for (name, want) in [("x", 3.3), ("y", 3.6), ("z", 7260.0)] {
        let got = measured(&run, name);
        assert!((got / want - 1.0).abs() < 1e-6, "{name}: {got}");
    }
}

#[test]
fn asc266_c4_text_after_a_semicolon() {
    let mut s = Scratch::new();
    let body = "TEXT 0 0 Left 2 !.tran 1m ; short run\\n; a comment\\n.param a=4k7;b=1\\n\
                .model DX D(Is=1n ; first\\n+ N=2) ; second\\n.inc \"a;b.lib\" ; third\n";
    let r = import(&s.write("a.asc", &sheet(body)), &[]);
    let want = [
        ".tran 1e-06 1m",
        ".param a=4.7k",
        ".model DX D(Is=1n N=2)",
        ".include \"a;b.lib\"",
    ];
    assert_eq!((r.code, lines(&r.out)), (0, want.to_vec()));
}

/// `4K7` in an element line, in a parameter of an `X` symbol and in a `.model`.
#[test]
fn asc266_c5_letter_as_decimal_point() {
    let mut s = Scratch::new();
    s.write(
        "load.asy",
        "Version 4\nPIN 0 0 NONE 0\nPIN 0 16 NONE 0\nSYMATTR Prefix X\nSYMATTR Value 1N4148\n\
         SYMATTR SpiceLine r=4K7\n",
    );
    let body = "FLAG 0 16 a\nFLAG 0 96 0\nSYMBOL voltage 0 0 R0\nSYMATTR InstName V1\n\
                SYMATTR Value 4.7\nFLAG 100 0 a\nFLAG 100 16 0\nSYMBOL load 100 0 R0\n\
                SYMATTR InstName X1\nTEXT 0 200 Left 2 !.subckt 1N4148 p n r=1\\n\
                R1 p n {r}\\n.ends\\nR9 a 0 4K7\\nS9 a 0 a 0 SX\\n\
                .model SX SW(Ron=4K7 Roff=1G Vt=1)\\n.tran 1m\\n.meas tran i max -I(V1)\n";
    let (netlist, _, run) = run_in(&mut s, &sheet(body));
    for line in [
        "X1 a 0 1N4148 r=4.7K",
        "R9 a 0 4.7K",
        ".model SX SW(Ron=4.7K Roff=1G Vt=1)",
    ] {
        assert!(lines(&netlist).contains(&line), "{netlist}");
    }
    let i = measured(&run, "i");
    assert!((i - 3e-3).abs() < 1e-7, "{i}");
}

/// LoHuWiKa#280: nets that start with a keyword of `E` and `G`.
#[test]
fn asc280_c1_nets_like_keywords() {
    let mut s = Scratch::new();
    let body = "TEXT 0 200 Left 2 !V1 vol_p 0 3\\nV2 1p8 0 1\\nE2 a 0 vol_p 1p8 1k5\\n\
                V3 poly_in 0 1\\nE1 b 0 poly_in 0 4k7\\nR1 a 0 1k\\nR2 b 0 1k\\n\
                .tran 1m\\n.meas tran x max V(a)\\n.meas tran y max V(b)\n";
    let (netlist, err, run) = run_in(&mut s, &sheet(body));
    assert_eq!(err, "");
    for line in ["E2 a 0 vol_p 1p8 1.5k", "E1 b 0 poly_in 0 4.7k"] {
        assert!(lines(&netlist).contains(&line), "{netlist}");
    }
    for (name, want) in [("x", 3000.0), ("y", 4700.0)] {
        let got = measured(&run, name);
        assert!((got / want - 1.0).abs() < 1e-6, "{name}: {got}");
    }
}

/// Negative: the keyword forms stay keyword forms.
#[test]
fn asc280_c2_keyword_forms() {
    let mut s = Scratch::new();
    let body = "TEXT 0 0 Left 2 !E1 a 0 VOL = 4k7*V(1p8)\\nG1 b 0 cur={V(1p8)/4k7}\\n\
                E2 c 0 POLY(1) 1p8 0 0 4k7\\nE3 d 0 table {V(1p8)} = (0,0) (1,4k7)\\n.tran 1m\n";
    let r = import(&s.write("a.asc", &sheet(body)), &[]);
    let want = [
        "E1 a 0 VOL = 4.7k*V(1p8)",
        "G1 b 0 cur={V(1p8)/4.7k}",
        "E2 c 0 POLY(1) 1p8 0 0 4k7",
        "E3 d 0 table {V(1p8)} = (0,0) (1,4.7k)",
        ".tran 1e-06 1m",
    ];
    assert_eq!((r.code, lines(&r.out)), (0, want.to_vec()), "{}", r.err);
}

#[test]
fn wrong_command_lines() {
    for (args, want) in [
        // TC-242-1: `kicad` is a format since LoHuWiKa#242 (R1); `eagle` is still unknown.
        (vec![], "import needs a format: asc or kicad"),
        (vec!["eagle"], "unknown import format 'eagle'"),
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

/// RC low pass with its corner at 1 kHz and the directive lines `text`.
fn ac_sheet(text: &[&str]) -> String {
    let mut body = "SYMBOL voltage 0 80 R0\nSYMATTR InstName V1\nSYMATTR Value AC 1\n\
                    FLAG 0 96 in\nFLAG 0 176 0\nSYMBOL res 200 80 R0\nSYMATTR InstName R1\n\
                    SYMATTR Value 1k\nFLAG 216 96 in\nFLAG 216 176 out\n\
                    SYMBOL cap 400 80 R0\nSYMATTR InstName C1\nSYMATTR Value 159.15n\n\
                    FLAG 416 80 out\nFLAG 416 144 0\n"
        .to_owned();
    for (k, line) in text.iter().enumerate() {
        body += &format!("TEXT 0 {} Left 2 !{line}\n", 300 + 40 * k);
    }
    sheet(&body)
}

/// LoHuWiKa#303 C1: `.ac` and `.meas ac` stay, without a warning, and run.
#[test]
fn t303_c1_ac_runs() {
    let mut s = Scratch::new();
    let file = s.write(
        "rc.asc",
        &ac_sheet(&[
            ".ac dec 10 1 1Meg",
            ".meas AC f3 WHEN mag_db(V(out))=-3 FALL=1",
        ]),
    );
    let out = s.write("rc.cir", "");
    let r = import(&file, &["-o", &out]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    let netlist = std::fs::read_to_string(&out).expect("netlist");
    let want = [
        "V1 in 0 0 AC 1",
        "R1 in out 1k",
        "C1 out 0 159.15n",
        ".ac dec 10 1 1Meg",
        ".meas AC f3 WHEN mag_db(V(out)) val=-3 FALL=1",
    ];
    assert_eq!(lines(&netlist), want);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
    // Header and 6 decades with 10 points.
    assert_eq!(run.out.lines().count(), 62);
    assert!((measured(&run, "f3") / 1e3 - 1.0).abs() < 0.01);
}

/// LoHuWiKa#303 C2: lines that `run` does not read stay comments with the exact warning.
#[test]
fn t303_c2_unsupported_lines_next_to_ac() {
    let mut s = Scratch::new();
    let other = [
        ".four 1k V(out)",
        ".tf V(out) V1",
        ".meas ac g max mag(V(out))",
    ];
    let mut text = vec![".ac dec 10 1 1Meg"];
    text.extend(other);
    let r = import(&s.write("rc.asc", &ac_sheet(&text)), &[]);
    let lost = other.map(|l| format!("not supported by lohuwika: {l}"));
    let warnings: String = lost.iter().map(|l| format!("warning: {l}\n")).collect();
    assert_eq!((r.code, r.err), (0, warnings));
    let mut want = vec![".ac dec 10 1 1Meg".to_owned()];
    want.extend(lost.iter().map(|l| format!("* {l}")));
    assert_eq!(lines(&r.out)[3..], want);
}

/// LoHuWiKa#326 C1: `.noise` stays, without a warning, and runs.
#[test]
fn t326_c1_noise_runs() {
    let mut s = Scratch::new();
    let line = ".noise V(out) V1 dec 5 1 1k";
    let file = s.write("rc.asc", &ac_sheet(&[line]));
    let out = s.write("rc.cir", "");
    let r = import(&file, &["-o", &out]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    let netlist = std::fs::read_to_string(&out).expect("netlist");
    assert_eq!(lines(&netlist)[3..], [line]);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
    let rows: Vec<&str> = run.out.lines().collect();
    assert_eq!(rows[0], "freq_hz,onoise_v_per_rthz,inoise_v_per_rthz");
    // 3 decades with 5 points.
    assert_eq!(rows.len(), 1 + 16);
    // sqrt(4 k T R) of 1 kOhm, far below the corner.
    let first: Vec<f64> = rows[1].split(',').flat_map(str::parse).collect();
    assert!((first[1] / 4.0714e-9 - 1.0).abs() < 1e-4, "{first:?}");
}

/// LoHuWiKa#326 C2: what `run` does not take next to `.noise` is a comment with the exact
/// warning, and the netlist still runs. With a second analysis measurements stay, as in 303.
#[test]
fn t326_c2_unsupported_lines_next_to_noise() {
    let mut s = Scratch::new();
    let noise = ".noise V(out) V1 dec 5 1 1k";
    let other = [
        ".noise V(out) V1 list 1 10",
        ".tf V(out) V1",
        // TC-357-1: a list; one temperature stays now.
        ".temp 0 50",
        ".meas noise n integ V(onoise)",
        ".meas tran m max V(out)",
    ];
    let mut text = vec![noise];
    text.extend(other);
    let out = s.write("rc.cir", "");
    let r = import(&s.write("rc.asc", &ac_sheet(&text)), &["-o", &out]);
    let lost = other.map(|l| format!("not supported by lohuwika: {l}"));
    let warnings: String = lost.iter().map(|l| format!("warning: {l}\n")).collect();
    assert_eq!((r.code, r.err), (0, warnings));
    let mut want = vec![noise.to_owned()];
    want.extend(lost.iter().map(|l| format!("* {l}")));
    let netlist = std::fs::read_to_string(&out).expect("netlist");
    assert_eq!(lines(&netlist)[3..], want);
    assert_eq!(cli(&["run", &out]).code, 0);

    let two = [noise, ".tran 1u 1m", ".meas tran m max V(out)"];
    let r = import(&s.write("two.asc", &ac_sheet(&two)), &[]);
    let not_yet = "warning: lohuwika run does not take the netlist yet: netlist:5: error: .noise: \
                   not together with .tran in one netlist\n";
    assert_eq!((r.code, r.err.as_str()), (0, not_yet));
    assert_eq!(lines(&r.out)[3..], two);
}

/// LoHuWiKa#326: `.pz` stays and runs, without a `.meas` line. A wrong one is a comment.
#[test]
fn t326_pole_zero_runs() {
    let mut s = Scratch::new();
    let line = ".pz in 0 out 0 vol pz";
    let lost = "not supported by lohuwika: .meas ac m max mag_db(V(out))";
    let file = s.write(
        "rc.asc",
        &ac_sheet(&[line, ".meas ac m max mag_db(V(out))"]),
    );
    let out = s.write("rc.cir", "");
    let r = import(&file, &["-o", &out]);
    assert_eq!((r.code, r.err), (0, format!("warning: {lost}\n")));
    let netlist = std::fs::read_to_string(&out).expect("netlist");
    assert_eq!(lines(&netlist)[3..], [line, &format!("* {lost}")]);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
    // One pole at the corner of 1 kHz.
    let rows: Vec<&str> = run.out.lines().collect();
    assert_eq!((rows.len(), rows[0]), (2, "kind,real_hz,imag_hz"));
    let pole: Vec<&str> = rows[1].split(',').collect();
    let hz: f64 = pole[1].parse().expect("number");
    assert_eq!((pole[0], pole[2]), ("pole", "0"));
    assert!((hz / -1e3 - 1.0).abs() < 1e-3, "{hz}");

    let line = ".pz in 0 out 0 vol all";
    let r = import(&s.write("wrong.asc", &ac_sheet(&[line, ".op"])), &[]);
    let lost = format!("not supported by lohuwika: {line}");
    assert_eq!((r.code, r.err), (0, format!("warning: {lost}\n")));
    assert_eq!(lines(&r.out)[3..], [&format!("* {lost}"), ".op"]);
}

/// LoHuWiKa#357: `.temp` with one temperature stays and counts in the run. What `run` does not take
/// is a comment, and the netlist runs at 27 degC.
#[test]
fn t357_temperature() {
    let mut s = Scratch::new();
    let mut netlist = |lines: &[&str]| {
        let body = "SYMBOL current 0 80 R0\nSYMATTR InstName I1\nSYMATTR Value 1m\n\
                    FLAG 0 80 0\nFLAG 0 160 a\nSYMBOL res 200 80 R0\nSYMATTR InstName R1\n\
                    SYMATTR Value 1k tc1=4m\nFLAG 216 96 a\nFLAG 216 176 0\n";
        let text = |(k, l): (usize, &&str)| format!("TEXT 0 {} Left 2 !{l}\n", 300 + 40 * k);
        let body: String =
            body.to_owned() + &lines.iter().enumerate().map(text).collect::<String>();
        let out = s.write("t.cir", "");
        let r = import(&s.write("t.asc", &sheet(&body)), &["-o", &out]);
        assert_eq!((r.code, r.out.as_str()), (0, ""));
        (r.err, std::fs::read_to_string(&out).expect("netlist"), out)
    };
    let (err, plain, file) = netlist(&[".op"]);
    assert_eq!(err, "");
    let at_27 = cli(&["run", &file]);
    let at_85 = cli(&["run", "--temp", "85", &file]);
    assert_eq!(
        (at_27.code, at_85.code),
        (0, 0),
        "{}{}",
        at_27.err,
        at_85.err
    );
    assert_ne!(at_27.out, at_85.out);

    for lines in [
        &[".op", ".temp 85"][..],
        &[".op", ".temp {T}", ".param T=85"],
    ] {
        let (err, text, file) = netlist(lines);
        assert_eq!(err, "");
        assert!(text.contains(&format!("\n{}\n", lines[1])), "{text}");
        let r = cli(&["run", &file]);
        assert_eq!(
            (r.code, r.out.as_str()),
            (0, at_85.out.as_str()),
            "{}",
            r.err
        );
    }
    for line in [".temp", ".temp 0 25 85", ".temp hot"] {
        let (err, text, file) = netlist(&[".op", line]);
        assert_eq!(err, format!("warning: not supported by lohuwika: {line}\n"));
        let want = plain.replace(
            ".op\n",
            &format!(".op\n* not supported by lohuwika: {line}\n"),
        );
        assert_eq!(text, want);
        let r = cli(&["run", &file]);
        assert_eq!(
            (r.code, r.out.as_str()),
            (0, at_27.out.as_str()),
            "{}",
            r.err
        );
    }
    // Two lines stay, as in a netlist by hand.
    let (err, _, file) = netlist(&[".op", ".temp 85", ".temp 27"]);
    assert!(err.contains("E0511: .temp given twice"), "{err}");
    let r = cli(&["run", &file]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.contains("error E0511: .temp given twice (line "),
        "{}",
        r.err
    );
}

/// Import `ac_sheet` with `text`: lines behind the elements, standard error and the netlist file.
fn sheet_with(s: &mut Scratch, text: &[&str]) -> (Vec<String>, String, String) {
    let out = s.write("n.cir", "");
    let r = import(&s.write("n.asc", &ac_sheet(text)), &["-o", &out]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let netlist = std::fs::read_to_string(&out).expect("netlist");
    let all = lines(&netlist);
    let rest = all[3..].iter().map(|l| (*l).to_owned()).collect();
    (rest, r.err, out)
}

/// The value in `column` of the last row of a CSV.
fn last(csv: &str, column: &str) -> f64 {
    let head = csv.lines().next().expect("header");
    let k = head.split(',').position(|c| c == column).expect(column);
    let row = csv.lines().last().expect("row");
    row.split(',')
        .nth(k)
        .expect("cell")
        .parse()
        .expect("number")
}

/// LoHuWiKa#369 C1: `.hb` stays, without a warning, and runs.
#[test]
fn t369_c1_harmonic_balance_runs() {
    let mut s = Scratch::new();
    let text = ["V2 b 0 SIN(0 1 1k)", "R2 b 0 1k", ".hb 1k 9"];
    let (rest, err, out) = sheet_with(&mut s, &text);
    assert_eq!(err, "");
    assert_eq!(rest, text);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
    // Header, mean value and 9 harmonics.
    assert_eq!(run.out.lines().count(), 11);
    assert!(run.out.starts_with("harmonic,freq_hz,"), "{}", run.out);
}

/// LoHuWiKa#369 C2: `.meas` next to `.hb` is a comment with the exact warning, and the netlist runs.
#[test]
fn t369_c2_measurement_next_to_harmonic_balance() {
    let mut s = Scratch::new();
    let meas = ".meas tran m max V(out)";
    let (rest, err, out) = sheet_with(&mut s, &[".hb 1k 9", meas]);
    let lost = format!("not supported by lohuwika: {meas}");
    assert_eq!(err, format!("warning: {lost}\n"));
    assert_eq!(rest, [".hb 1k 9".to_owned(), format!("* {lost}")]);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
}

/// LoHuWiKa#369 C3: `K` and `F` lines stay and count in the run.
#[test]
fn t369_c3_coupling_and_current_source() {
    let mut s = Scratch::new();
    let text = [
        "V2 a 0 PULSE(0 1 0 1n 1n 1 2)",
        "L1 a 0 10m",
        "L2 b 0 10m",
        "R2 b 0 1Meg",
        "K1 L1 L2 0.99",
        "V3 c 0 1",
        "R3 c 0 1k",
        "F1 0 d V3 -2",
        "R4 d 0 4k7",
        ".tran 1n 1u",
    ];
    let (rest, err, out) = sheet_with(&mut s, &text);
    assert_eq!(err, "");
    let mut want = text.map(str::to_owned);
    want[8] = "R4 d 0 4.7k".to_owned();
    assert_eq!(rest, want);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
    // The secondary has k times the voltage of the primary.
    let b = last(&run.out, "v(b)");
    assert!((b / 0.99 - 1.0).abs() < 1e-3, "{b}");
    // 1 mA flows through V3 from its second to its first node: twice of it through 4.7 kOhm.
    let d = last(&run.out, "v(d)");
    assert!((d / 9.4 - 1.0).abs() < 1e-6, "{d}");
}

/// LoHuWiKa#369 C4, C5: a coupling of 1 and a `.dc` list are comments with the exact warning.
#[test]
fn t369_c4_c5_what_run_refuses() {
    let mut s = Scratch::new();
    let text = [
        "L1 in 0 10m",
        "L2 b 0 10m",
        "R2 b 0 1k",
        "K1 L1 L2 1",
        ".dc V1 list 1 2 3",
        ".op",
    ];
    let (rest, err, out) = sheet_with(&mut s, &text);
    let lost = [text[3], text[4]].map(|l| format!("not supported by lohuwika: {l}"));
    let warnings: String = lost.iter().map(|l| format!("warning: {l}\n")).collect();
    assert_eq!(err, warnings);
    let mut want = text.map(str::to_owned);
    want[3] = format!("* {}", lost[0]);
    want[4] = format!("* {}", lost[1]);
    assert_eq!(rest, want);
    let run = cli(&["run", &out]);
    assert_eq!(run.code, 0, "{}", run.err);
}
