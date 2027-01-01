// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Capacitance of the traces in a simulation (LoHuWiKa#361): `[parasitics] capacitance`. The
//! values themselves: `lohuwika-layout`, `tests/capacitance.rs`.

use std::fs;
use std::path::PathBuf;

use crate::support::{cli, unique_temp_dir, Run, Table};

struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const STACKUP: &str = "(setup (stackup (layer \"F.Cu\" (type \"copper\") (thickness 0.035))\
    (layer \"dielectric 1\" (type \"core\") (thickness 0.2) (material \"FR4\") (epsilon_r 4.5))\
    (layer \"B.Cu\" (type \"copper\") (thickness 0.035))))\n";

/// Two traces of 40 mm, 0.2 mm wide and 0.2 mm apart, over a plane. `J1` drives `A` through 10
/// kohm, `J3` holds `B` with 1 Mohm.
const NETLIST: &str = "XJ1 a 0 drive\nXJ2 a 0 load\nXJ3 b 0 load\nXJ4 b 0 load\n\
    .subckt drive p n\nV1 q n PULSE(0 1 0 1p 1p 1 2)\nR1 q p 10k\n.ends\n\
    .subckt load p n\nR1 p n 1meg\n.ends\n.tran 100p 400n\n";

impl Dir {
    fn new(stackup: &str) -> Self {
        let dir = Self(unique_temp_dir("capacitance"));
        fs::create_dir_all(&dir.0).expect("scratch directory");
        let pads = |name: &str, net: &str, x: f64, y: f64| {
            format!(
                "(footprint \"t:p\" (layer \"F.Cu\") (at {x} {y}) \
                 (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\")) \
                 (pad \"1\" smd rect (at 0 0) (size 0.2 0.2) (layers \"F.Cu\") (net \"{net}\")) \
                 (pad \"2\" smd rect (at 0 3) (size 0.2 0.2) (layers \"B.Cu\") (net \"GND\")))\n"
            )
        };
        let track = |net: &str, y: f64| {
            format!(
                "(segment (start 5 {y}) (end 45 {y}) (width 0.2) (layer \"F.Cu\") \
                 (net \"{net}\"))\n"
            )
        };
        let area = "(pts (xy 0 0) (xy 50 0) (xy 50 30) (xy 0 30))";
        let text = format!(
            "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 0.27))\n\
             (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n{stackup}\
             {}{}{}{}{}{}(zone (net \"GND\") (layer \"B.Cu\") (polygon {area}) \
             (filled_polygon (layer \"B.Cu\") {area}))\n\
             (gr_rect (start 0 0) (end 50 30) (stroke (width 0.05) (type solid)) (fill no) \
             (layer \"Edge.Cuts\")))\n",
            pads("J1", "A", 5.0, 15.0),
            pads("J2", "A", 45.0, 15.0),
            pads("J3", "B", 5.0, 15.4),
            pads("J4", "B", 45.0, 15.4),
            track("A", 15.0),
            track("B", 15.4),
        );
        fs::write(dir.0.join("b.kicad_pcb"), text).expect("board");
        dir
    }

    fn run(&self, config: &str, word: &str) -> Run {
        let config = format!("[dc]\ngrid_mm = 0.1\n{config}");
        fs::write(self.0.join("b.toml"), config).expect("config");
        let text = format!("t\n.board \"b.kicad_pcb\" config=\"b.toml\"{word}\n{NETLIST}.end\n");
        let path = self.0.join("c.cir");
        fs::write(&path, text).expect("netlist");
        cli(&["run", &path.to_string_lossy()])
    }

    /// The results with `capacitance = "<kind>"`.
    fn good(&self, kind: &str) -> (Table, String) {
        let config = format!("[parasitics]\ncapacitance = \"{kind}\"\n");
        let r = self.run(&config, " parasitics=full");
        assert_eq!(r.code, 0, "{}", r.err);
        (Table::parse(&r.out), r.err)
    }
}

/// Time constant of `v(a)` in ns: the area above the curve.
fn delay(t: &Table) -> f64 {
    let (time, v) = (t.col("time"), t.col("v(a)"));
    let last = v[v.len() - 1];
    let steps = time.windows(2).zip(v.windows(2));
    let area = steps.map(|(t, v)| (t[1] - t[0]) * (last - (v[0] + v[1]) / 2.0));
    area.sum::<f64>() / last * 1e9
}

/// C1: 40 mm at 90 pF/m and 10 kohm are 36 ns; the table names the plane.
#[test]
fn c1_the_plane_slows_the_edge() {
    let (t, err) = Dir::new(STACKUP).good("plane");
    let tau = delay(&t);
    assert!((34.0..38.0).contains(&tau), "{tau} ns");
    assert!(err.contains("\n  a to 0: 3.5"), "{err}");
    assert!(!err.contains("no plane"), "{err}");
    assert!(!err.contains(" a to b"), "{err}");
}

/// The neighbour sees the edge with `full` only: C between over C between and to the plane.
#[test]
fn full_has_crosstalk() {
    let dir = Dir::new(STACKUP);
    let peak = |t: &Table| t.col("v(b)").iter().fold(0.0f64, |m, v| m.max(*v));
    let (t, err) = dir.good("full");
    let want = 10.565 / (10.565 + 79.891);
    let got = peak(&t);
    assert!((got / want - 1.0).abs() < 0.12, "{got} for {want}");
    assert!(err.contains("\n  a to b: 0.4"), "{err}");
    assert!(peak(&dir.good("plane").0) < 1e-3);
}

/// C2: `off` is the same as no word at all, and without `parasitics=` nothing changes.
#[test]
fn c2_off_changes_no_byte() {
    let dir = Dir::new("");
    let with = |config: &str, word: &str| {
        let r = dir.run(config, word);
        assert_eq!(r.code, 0, "{}", r.err);
        (r.out, r.err)
    };
    let off = with("[parasitics]\ncapacitance = \"off\"\n", " parasitics=full");
    assert_eq!(off, with("", " parasitics=full"));
    // The board has no stack-up: the option is not used.
    let unused = with("[parasitics]\ncapacitance = \"full\"\n", "");
    assert_eq!(unused, with("", ""));
}

/// C4 and a wrong word.
#[test]
fn c4_errors_end_with_exit_1() {
    let dir = Dir::new("");
    for (word, code, text) in [
        (
            "plane",
            "E1551",
            "capacitance needs the stack-up of the board: (stackup ...) is missing",
        ),
        (
            "all",
            "E0705",
            "'capacitance' must be \"off\", \"plane\" or \"full\"",
        ),
    ] {
        let config = format!("[parasitics]\ncapacitance = \"{word}\"\n");
        let r = dir.run(&config, " parasitics=full");
        assert_eq!(r.code, 1, "{}", r.err);
        assert!(r.err.contains(code) && r.err.contains(text), "{}", r.err);
        assert!(r.out.is_empty());
    }
}
