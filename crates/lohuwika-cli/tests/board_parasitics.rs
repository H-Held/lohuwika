// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Traces of a board in the simulation (LoHuWiKa#360): `.board ... parasitics=off|selected|full`.
//! The copper itself: `lohuwika-layout`, `tests/parasitics.rs`. References are written here.

use std::fs;
use std::path::PathBuf;

use crate::support::{cli, unique_temp_dir, Run, Table, CLI_FIXTURES, ROOT};

const SIGMA: f64 = 5.96e7;
const THICKNESS: f64 = 35e-6;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        let p = unique_temp_dir("parasitics");
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }

    fn write(&self, name: &str, text: &str) -> String {
        let p = self.0.join(name);
        fs::write(&p, text).expect("write file");
        p.to_string_lossy().into_owned()
    }

    /// The board `items` as `b.kicad_pcb` with a grid of 0.05 mm and `config`.
    fn board(&self, items: &str, config: &str) {
        let text = format!(
            "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
             (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n{items}\
             (gr_rect (start 0 0) (end 70 50) (stroke (width 0.05) (type solid)) (fill no) \
             (layer \"Edge.Cuts\")))\n"
        );
        self.write("b.kicad_pcb", &text);
        self.write("b.toml", &format!("[dc]\ngrid_mm = 0.05\n{config}"));
    }

    /// `run` of the netlist `lines` with the board.
    fn run(&self, lines: &str, word: &str) -> Run {
        let board = format!(".board \"b.kicad_pcb\" config=\"b.toml\"{word}\n");
        cli(&[
            "run",
            &self.write("c.cir", &format!("t\n{board}{lines}.end\n")),
        ])
    }

    #[track_caller]
    fn good(&self, lines: &str, word: &str) -> (Table, Run) {
        let r = self.run(lines, word);
        assert_eq!(r.code, 0, "{}", r.err);
        (Table::parse(&r.out), r)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

type Place = (f64, f64);

fn track(net: &str, a: Place, b: Place) -> String {
    format!(
        "(segment (start {} {}) (end {} {}) (width 0.5) (layer \"F.Cu\") (net \"{net}\"))\n",
        a.0, a.1, b.0, b.1
    )
}

/// A part with pads of 0.5 mm: number, net and place of each.
fn part(name: &str, pads: &[(&str, &str, Place)]) -> String {
    let one = |(n, net, p): &(&str, &str, Place)| {
        format!(
            "(pad \"{n}\" smd rect (at {} {}) (size 0.5 0.5) (layers \"F.Cu\") (net \"{net}\"))",
            p.0, p.1
        )
    };
    let pads: Vec<String> = pads.iter().map(one).collect();
    format!(
        "(footprint \"t:p\" (layer \"F.Cu\") (at 0 0) \
         (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\")) {})\n",
        pads.concat()
    )
}

/// Ohm of a trace of 0.5 mm; length in mm.
fn ohms(length: f64) -> f64 {
    length / 0.5 / (SIGMA * THICKNESS)
}

#[track_caller]
fn close(got: f64, want: f64, part: f64) {
    let off = got / want - 1.0;
    assert!(off.abs() <= part, "{got} for {want}: {:.3} %", off * 100.0);
}

/// `J1` feeds the net `OUT` at the left end; loads at `J2` (right) and `J3` (below). From the pads to the
/// junction: 14.75, 24.75 and 24.75 mm. The return paths have no resistance to look at.
fn t_board(dir: &Dir, config: &str) {
    let items = part("J1", &[("1", "OUT", (5.0, 20.0)), ("2", "GND", (5.0, 2.0))])
        + &part(
            "J2",
            &[("1", "OUT", (45.0, 20.0)), ("2", "GND", (45.0, 2.0))],
        )
        + &part(
            "J3",
            &[("1", "OUT", (20.0, 45.0)), ("2", "GND", (24.0, 45.0))],
        )
        + &track("OUT", (5.0, 20.0), (45.0, 20.0))
        + &track("OUT", (20.0, 20.0), (20.0, 45.0));
    dir.board(&(items + PLANE), config);
}

/// Copper for the return path; ideal.
const PLANE: &str = "(zone (net \"GND\") (layer \"F.Cu\") \
    (polygon (pts (xy 0 0) (xy 70 0) (xy 70 3) (xy 0 3))) \
    (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 70 0) (xy 70 3) (xy 0 3))))\n";
const SUPPLY: &str = "XJ1 out 0 supply\n.subckt supply p n\nV1 p n 5\n.ends\n";
const LOADS: &str =
    ".subckt load p n amps=0\nI1 p n PULSE(0 {amps} 10n 1n 1n 1 2)\nR1 p n 1k\n.ends\n";

fn loads(right: f64, below: f64) -> String {
    format!("{SUPPLY}{LOADS}XJ2 out 0 load amps={right}\nXJ3 out 0 load amps={below}\n")
}

/// C5, C6: the drop at every pad after a load step, and the same load at the other pad.
#[test]
fn c5_c6_a_load_step_drops_the_voltage_of_its_pad() {
    let dir = Dir::new();
    t_board(&dir, "");
    let end = |right, below| {
        let (t, r) = dir.good(
            &(loads(right, below) + ".tran 10n 20u\n"),
            " parasitics=full",
        );
        assert!(!r.err.contains("warning"), "{}", r.err);
        let last = |n: &str| *t.col(n).last().expect("rows");
        (
            5.0 - last("v(out)"),
            5.0 - last("v(out#j2)"),
            5.0 - last("v(out#j3)"),
        )
    };
    let (common, arm) = (ohms(14.75), ohms(24.75));
    // 5 mA of each load resistor flow besides.
    let small = 5e-3;
    let near = |amps: f64| (amps + 2.0 * small) * common + (amps + small) * arm;
    let far = |amps: f64| (amps + 2.0 * small) * common + small * arm;
    let (at_1, at_2, at_3) = end(2.0, 0.0);
    assert!(at_1.abs() < 1e-9);
    close(at_2, near(2.0), 0.01);
    close(at_3, far(2.0), 0.01);
    let (_, at_2, at_3) = end(0.0, 2.0);
    close(at_3, near(2.0), 0.01);
    close(at_2, far(2.0), 0.01);
    close(at_3 - at_2, 2.0 * arm, 0.01);
}

/// Mutual partial inductance of two filaments on one line, `d` apart; the mean distance of the
/// conductor to itself (Grover) gives those of its pieces. Lengths in m.
fn filaments(a: (f64, f64), b: (f64, f64), d: f64) -> f64 {
    let part = |u: f64| {
        let r = (u * u + d * d).sqrt();
        u * lohuwika_math::ln((u + r) / d) - r
    };
    1e-7 * (part(a.1 - b.0) + part(a.0 - b.1) - part(a.1 - b.1) - part(a.0 - b.0))
}

/// C7: a chain of 20 tracks is one R and one L; 20 of each with all their `K` give the same current at 1 MHz.
/// C8: a pad in the middle keeps its node.
#[test]
fn c7_c8_a_chain_is_one_inductor() {
    let dir = Dir::new();
    let at = |k: usize| (5.0 + 50.5 * k as f64 / 20.0, 20.0);
    let chain: String = (0..20).map(|k| track("OUT", at(k), at(k + 1))).collect();
    let ends = part("J1", &[("1", "OUT", at(0)), ("2", "GND", (5.0, 2.0))])
        + &part("R1", &[("1", "OUT", at(20)), ("2", "GND", (55.5, 2.0))])
        + PLANE;
    dir.board(&(ends.clone() + &chain), "");
    let source = "XJ1 out 0 s\n.subckt s p n\nV1 p n DC 0 AC 1\n.ends\n";
    let ac = ".ac lin 1 1meg 1meg\n";
    let whole = format!("{source}R1 out 0 0.1\n{ac}");
    let (one, _) = dir.good(&whole, " parasitics=full");
    let inductors = |t: &Table| t.names.iter().filter(|h| h.starts_with("i(lout#")).count();
    let traces = |t: &Table| {
        t.names
            .iter()
            .filter(|h| h.starts_with("mag_db(i(lout#"))
            .count()
    };
    assert_eq!(traces(&one), 1, "{:?}", one.names);

    // 50 mm of copper in 20 equal pieces, each with its resistance.
    let long = 50e-3 / 20.0;
    let d = 0.2235 * (0.5e-3 + THICKNESS);
    let piece = |k: usize| (long * k as f64, long * (k + 1) as f64);
    let own = filaments(piece(0), piece(0), d);
    let mut text = source.to_owned();
    for k in 0..20 {
        let (a, b) = (
            if k == 0 {
                "out".to_owned()
            } else {
                format!("n{k}")
            },
            k + 1,
        );
        text += &format!(
            "RP{k} {a} m{k} {:e}\nLP{k} m{k} n{b} {own:e}\n",
            ohms(50.0) / 20.0
        );
        for j in 0..k {
            let m = filaments(piece(j), piece(k), d);
            text += &format!("K{j}_{k} LP{j} LP{k} {:e}\n", m / own);
        }
    }
    let text = format!("{text}R1 n20 0 0.1\n{ac}");
    let r = cli(&["run", &dir.write("all.cir", &format!("t\n{text}.end\n"))]);
    assert_eq!(r.code, 0, "{}", r.err);
    let many = Table::parse(&r.out);
    let value = |t: &Table, node: &str| {
        let db = t.col(&format!("mag_db({node})"))[0];
        let deg = t.col(&format!("phase_deg({node})"))[0];
        (lohuwika_math::exp(db / 20.0 * std::f64::consts::LN_10), deg)
    };
    let ((v1, p1), (v2, p2)) = (value(&one, "out#r1"), value(&many, "n20"));
    close(v1, v2, 0.01);
    assert!((p1 - p2).abs() < 0.57, "{p1} for {p2} degrees");

    let middle = part("R2", &[("1", "OUT", at(8)), ("2", "GND", (25.0, 2.0))]);
    dir.board(&(ends + &chain + &middle), "");
    let lines = format!("{source}R1 out 0 0.1\nR2 out 0 1\n.tran 1n 10n\n");
    let (t, _) = dir.good(&lines, " parasitics=full");
    assert!(t.names.iter().any(|h| h == "v(out#r2)"), "{:?}", t.names);
    assert_eq!(inductors(&t), 2, "{:?}", t.names);
}

/// C2: another word is refused with the known ones. Both options in any order.
#[test]
fn c2_the_words_of_parasitics() {
    let dir = Dir::new();
    t_board(&dir, "[parasitics]\nnets = [\"OUT\"]\n");
    let lines = loads(1.0, 0.0) + ".tran 10n 100n\n";
    for bad in ["yes", "", "full off"] {
        let r = dir.run(&lines, &format!(" parasitics={bad}"));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{bad}");
        let first = r.err.lines().next().unwrap_or_default();
        let ok = if bad == "full off" {
            first.ends_with(
                ":2: error E1489: .board: expected \"<file.kicad_pcb>\" [config=\"<file>\"] \
                 [parasitics=off|selected|full] [coupling=off|on]",
            )
        } else {
            first.ends_with(&format!(
                ":2: error E1489: .board: parasitics={bad}: expected parasitics=off, \
                 parasitics=selected or parasitics=full"
            ))
        };
        assert!(ok, "{first}");
    }
    let (full, _) = dir.good(&lines, " parasitics=full");
    let (named, _) = dir.good(&lines, " Parasitics = Selected");
    assert_eq!(full.cols, named.cols);
    let text =
        format!("t\n.board \"b.kicad_pcb\" parasitics=full config=\"b.toml\"\n{lines}.end\n");
    let r = cli(&["run", &dir.write("c.cir", &text)]);
    assert_eq!(Table::parse(&r.out).cols, full.cols);
}

/// C3: `off` is the same as no word, for all netlists of the command line tests and the example with
/// a board. C4: `full` is not.
#[test]
fn c3_c4_off_changes_nothing() {
    let dir = Dir::new();
    t_board(&dir, "");
    let board = dir
        .0
        .join("b.kicad_pcb")
        .to_string_lossy()
        .replace('\\', "/");
    let mut count = 0;
    let mut same = |text: &str, line: &str, folder: &std::path::Path, name: &str| {
        let with = |word: &str| {
            let new = format!("{line}{word}\n");
            // Behind the title, so that no `.end` is in front.
            let (title, rest) = text.split_once('\n').unwrap_or((text, ""));
            let file = folder.join(format!("p360_{}_{name}", std::process::id()));
            fs::write(&file, format!("{title}\n{new}{rest}")).expect("write");
            let r = cli(&["run", &file.to_string_lossy()]);
            let _ = fs::remove_file(&file);
            (r.code, r.out, r.err)
        };
        assert_eq!(with(""), with(" parasitics=off"), "{name}");
        count += 1;
    };
    for e in fs::read_dir(CLI_FIXTURES).expect("fixtures").flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.ends_with(".cir") {
            let text = fs::read_to_string(e.path()).expect("netlist");
            same(&text, &format!(".board \"{board}\""), &dir.0, &name);
        }
    }
    assert!(count > 5, "{count}");
    let example = std::path::Path::new(ROOT).join("examples/pcb-coil");
    for f in ["coil.kicad_pcb", "lohuwika-layout.toml"] {
        fs::copy(example.join(f), dir.0.join(f)).expect("copy");
    }
    let text = fs::read_to_string(example.join("circuit.cir")).expect("netlist");
    let line = ".board \"coil.kicad_pcb\"";
    assert_eq!(text.matches(line).count(), 1);
    let run = |word: &str| {
        let file = dir.write("coil.cir", &text.replace(line, &format!("{line}{word}")));
        let r = cli(&["run", &file]);
        (r.code, r.out, r.err)
    };
    assert_eq!(run(""), run(" parasitics=off"));
    let lines = loads(1.0, 0.0) + ".tran 10n 100n\n";
    let (none, _) = dir.good(&lines, "");
    let (full, _) = dir.good(&lines, " parasitics=full");
    assert_ne!(none.names, full.names);
    let drop = |t: &Table, n: &str| 5.0 - t.col(n).last().expect("rows");
    assert_eq!(drop(&none, "v(out)"), 0.0);
    assert!(drop(&full, "v(out#j2)") > 1e-3);
}

/// C9, C10, C12: every net once, with values or a reason; a board that matches has no warning.
#[test]
fn c9_c10_c12_the_table_has_every_net() {
    let dir = Dir::new();
    t_board(&dir, "[parasitics]\nnets = [\"OUT\"]\n");
    let lines = loads(1.0, 0.0) + ".tran 10n 100n\n";
    let (_, r) = dir.good(&lines, " parasitics=full");
    assert!(!r.err.contains("warning"), "{}", r.err);
    let table: Vec<&str> = r.err.lines().filter(|l| l.starts_with("  ")).collect();
    assert_eq!(table.len(), 3, "{}", r.err);
    assert!(
        table[1].starts_with("  out  J1.1, J2.1, J3.1  J1.1 to J2.1 "),
        "{}",
        r.err
    );
    assert!(table[1].contains(" mOhm ") && table[1].contains(" nH; J1.1 to J3.1 "));
    assert_eq!(table[2], "  0    J1.2, J2.2, J3.2  zone, ideal");
    // The example with a coil: its copper is not counted twice.
    let example = fs::read_to_string(format!("{ROOT}/examples/pcb-coil/circuit.cir"));
    let example = example.expect("netlist");
    for f in ["coil.kicad_pcb", "lohuwika-layout.toml"] {
        fs::copy(format!("{ROOT}/examples/pcb-coil/{f}"), dir.0.join(f)).expect("copy");
    }
    let line = "coil.kicad_pcb\"";
    let text = example.replace(line, &format!("{line} parasitics=full"));
    let r = cli(&["run", &dir.write("coil.cir", &text)]);
    assert_eq!(r.code, 0, "{}", r.err);
    for net in ["in", "a", "0"] {
        let rows = r
            .err
            .lines()
            .filter(|l| l.split_whitespace().next() == Some(net));
        assert_eq!(rows.count(), 1, "{net}: {}", r.err);
    }
}

/// C11: a part that the board does not have.
#[test]
fn c11_a_missing_part_leaves_its_net_ideal() {
    let dir = Dir::new();
    t_board(&dir, "");
    let lines = loads(1.0, 0.0) + "C7 out 0 1n\n.tran 10n 100n\n";
    let (t, r) = dir.good(&lines, " parasitics=full");
    let warnings: Vec<&str> = r.err.lines().filter(|l| l.contains("warning: ")).collect();
    assert_eq!(warnings.len(), 1, "{}", r.err);
    let want = ":2: warning: parasitics: net 'out' stays ideal: pad C7.1 is not on the board";
    assert!(warnings[0].ends_with(want), "{}", r.err);
    assert!(!t.names.iter().any(|h| h.contains('#')), "{:?}", t.names);
    // The part is there, but not on this net.
    let lines = SUPPLY.to_owned()
        + LOADS
        + "XJ2 other 0 load\nR9 other out 1\nXJ3 out 0 load\n.tran 10n 100n\n";
    let (_, r) = dir.good(&lines, " parasitics=full");
    assert!(
        r.err
            .contains("net 'out' stays ideal: pad R9.2 is not on the board"),
        "{}",
        r.err
    );
    let lines = SUPPLY.to_owned() + LOADS + "XJ2 0 out load\nXJ3 out 0 load\n.tran 10n 100n\n";
    dir.good(&lines, " parasitics=full");
}

/// C13.
#[test]
fn c13_an_unknown_net_of_the_config() {
    let dir = Dir::new();
    t_board(&dir, "[parasitics]\nnets = [\"NOPE\"]\n");
    let lines = loads(1.0, 0.0) + ".tran 10n 100n\n";
    for word in [" parasitics=selected", " parasitics=full"] {
        let r = dir.run(&lines, word);
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        let want = ":2: error E1550: parasitics: net 'NOPE' is not on the board";
        assert!(r.err.lines().any(|l| l.ends_with(want)), "{}", r.err);
    }
    // Without traces nobody asks for it.
    dir.good(&lines, " parasitics=off");
}

/// `.ic v(net)` is the voltage of the whole net, also at its other pads.
#[test]
fn an_initial_voltage_counts_for_all_pads() {
    let dir = Dir::new();
    t_board(&dir, "");
    let lines = ".subckt cap p n\nC1 p n 1u\n.ends\n.subckt r p n\nR1 p n 1k\n.ends\n\
                 XJ1 out 0 r\nXJ2 out 0 cap\nXJ3 out 0 cap\n.ic v(out)=3\n.tran 10n 100n uic\n";
    let (t, _) = dir.good(lines, " parasitics=full");
    for n in ["v(out#j2)", "v(out#j3)"] {
        close(t.col(n)[0], 3.0, 1e-6);
        close(*t.col(n).last().expect("rows"), 3.0, 1e-3);
    }
}

/// Traces are no parts: no tolerance, no faults.
#[test]
fn traces_have_no_tolerance_and_no_faults() {
    let dir = Dir::new();
    t_board(&dir, "");
    let lines = "XJ1 out 0 supply\n.subckt supply p n\nV1 p n 5\n.ends\n.subckt load p n\nR1 p n 10\n.ends\n\
                 XJ2 out 0 load\nXJ3 out 0 load\n.meas tran v find v(out#j2) at=1u\n.check v min=1\n.tran 10n 2u\n";
    let text =
        format!("t\n.board \"b.kicad_pcb\" config=\"b.toml\" parasitics=full\n{lines}.end\n");
    let file = dir.write("c.cir", &text);
    let r = cli(&["robust", &file]);
    assert!(r.out.contains("R.XJ2.R1"), "{} {}", r.out, r.err);
    assert!(!r.out.to_ascii_lowercase().contains("lout#"), "{}", r.out);
    let r = cli(&["run", &file, "--wc"]);
    assert_eq!(r.code, 0, "{}", r.err);
    // The varied values are the columns in front of `time`.
    let varied = r.out.split(",time,").next().unwrap_or_default();
    assert_eq!(varied, "run,r.xj2.r1,r.xj3.r1");
}

/// LoHuWiKa#408: a part whose pad touches the one of another part shares its node.
#[test]
fn t408_touching_pads_share_a_node() {
    let dir = Dir::new();
    let pads = |name: &str, x: f64| part(name, &[("1", "OUT", (x, 20.0)), ("2", "GND", (x, 2.0))]);
    let copper = track("OUT", (5.0, 20.0), (45.0, 20.0)) + PLANE;
    dir.board(
        &(pads("J1", 5.0) + &pads("R2", 45.0) + &pads("R3", 45.5) + &copper),
        "",
    );
    let lines = format!("{SUPPLY}R2 out 0 1\nR3 out 0 1\n.tran 1u 10u\n");
    let (t, r) = dir.good(&lines, " parasitics=full");
    assert!(r.err.contains("R3.1 touches R2.1"), "{}", r.err);
    let has = |n: &str| t.names.iter().any(|h| h == n);
    assert_eq!(
        (has("v(out#r2)"), has("v(out#r3)")),
        (true, false),
        "{:?}",
        t.names
    );
    // 2 ohm of load in parallel behind 39.5 mm of trace.
    let v = t.col("v(out#r2)");
    close(v[v.len() - 1], 5.0 * 0.5 / (0.5 + ohms(39.5)), 1e-4);
}
