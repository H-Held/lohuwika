// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Magnetic coupling of the coils of a board (LoHuWiKa#362): `.board ... coupling=off|on`. The
//! mutual inductance itself: `lohuwika-layout`, `tests/coil_coupling.rs`.

use std::fs;
use std::path::PathBuf;

use crate::support::{cli, unique_temp_dir, Run, Table};

/// Length and width of the straight tracks, mm.
const LENGTH: f64 = 50.0;
const WIDTH: f64 = 0.3;
/// Distance of the two layers, mm.
const HEIGHT: f64 = 1.6;

struct Dir(PathBuf);

impl Dir {
    /// Straight tracks: name of the coil, layer, y in mm, `from` and `to` swapped.
    fn new(tracks: &[(&str, &str, f64, bool)]) -> Self {
        let p = unique_temp_dir("coupling");
        fs::create_dir_all(&p).expect("scratch directory");
        let dir = Self(p);
        let (mut copper, mut config) = (String::new(), "[dc]\ngrid_mm = 0.1\n".to_owned());
        for (name, layer, y, back) in tracks {
            let (a, b) = (5.0, 5.0 + LENGTH);
            copper += &format!(
                "(segment (start {a} {y}) (end {b} {y}) (width {WIDTH}) (layer \"{layer}\") (net \"N{name}\"))\n"
            );
            let end = |x: f64| {
                let r = WIDTH / 2.0 + 0.01;
                format!(
                    "{{ layer = \"{layer}\", from = [{}, {}], to = [{}, {}] }}",
                    x - r,
                    y - r,
                    x + r,
                    y + r
                )
            };
            let (from, to) = if *back {
                (end(b), end(a))
            } else {
                (end(a), end(b))
            };
            config += &format!("[[coil]]\nname = \"{name}\"\nfrom = {from}\nto = {to}\n");
        }
        let board = format!(
            "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness {HEIGHT}))\n\
             (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n{copper}\
             (gr_rect (start 0 0) (end 60 30) (stroke (width 0.05) (type solid)) (fill no) \
             (layer \"Edge.Cuts\")))\n"
        );
        dir.write("b.kicad_pcb", &board);
        dir.write("b.toml", &config);
        dir
    }

    /// Coil `one` on the front, `two` on the back below it.
    fn pair(back: bool) -> Self {
        Self::new(&[("one", "F.Cu", 10.0, false), ("two", "B.Cu", 10.0, back)])
    }

    fn write(&self, name: &str, text: &str) -> String {
        let p = self.0.join(name);
        fs::write(&p, text).expect("write file");
        p.to_string_lossy().into_owned()
    }

    fn run(&self, lines: &str, word: &str) -> Run {
        let text = format!("t\n.board \"b.kicad_pcb\" config=\"b.toml\"{word}\n{lines}.end\n");
        cli(&["run", &self.write("c.cir", &text)])
    }

    #[track_caller]
    fn good(&self, lines: &str, word: &str) -> (Table, String) {
        let r = self.run(lines, word);
        assert_eq!(r.code, 0, "{}", r.err);
        (Table::parse(&r.out), r.err)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// 1 A/us into the first coil, the second one open.
const OPEN: &str = "I1 0 a PWL(0 0 1u 1)\nL1 a 0 coil=one\nL2 b 0 coil=two\nR2 b 0 1meg\n\
                    .options method=gear\n.tran 10n 1u\n";

/// Voltage of `net` in the middle of the ramp.
fn middle(t: &Table, net: &str) -> f64 {
    let k = t.col("time").iter().position(|t| *t >= 0.5e-6);
    t.col(net)[k.expect("time in the run")]
}

/// Mutual inductance in H of two parallel filaments side by side (Grover), all in mm.
fn filaments(length: f64, distance: f64) -> f64 {
    let (l, d) = (length * 1e-3, distance * 1e-3);
    let r = (l * l + d * d).sqrt();
    2e-7 * (l * lohuwika_math::ln((l + r) / d) - r + d)
}

fn off(got: f64, want: f64) -> f64 {
    (got / want - 1.0).abs()
}

#[test]
fn c1_c2_the_open_coil_has_the_voltage_of_the_mutual_inductance() {
    // The current goes in and out at the inner edge of the area of an end.
    let want = filaments(LENGTH - WIDTH, HEIGHT) * 1e6;
    let mut both = [0.0; 2];
    for (k, back) in [false, true].into_iter().enumerate() {
        let (t, err) = Dir::pair(back).good(OPEN, " coupling=on");
        let got = middle(&t, "v(b)");
        let want = if back { -want } else { want };
        assert!(off(got, want) < 0.02, "{back}: {got} V, not {want} V");
        assert!(off(got * 1.05, want) > 0.02 && off(-got, want) > 1.0);
        assert_eq!(err, "");
        both[k] = got;
    }
    assert!(off(both[0], -both[1]) < 1e-6);
}

#[test]
fn c3_off_is_the_netlist_without_the_word() {
    let dir = Dir::pair(false);
    let (plain, word) = (dir.run(OPEN, ""), dir.run(OPEN, " coupling=off"));
    assert_eq!(plain.code, 0, "{}", plain.err);
    assert_eq!((&plain.out, &plain.err), (&word.out, &word.err));
    assert!(middle(&Table::parse(&plain.out), "v(b)").abs() < 1e-9);
    // The other options stay in front, behind and between.
    let (a, b) = (
        dir.run(OPEN, " coupling=on parasitics=off"),
        dir.run(OPEN, " PARASITICS=off Coupling = ON"),
    );
    assert_eq!((a.code, &a.out), (0, &b.out), "{}", b.err);
    assert_ne!(a.out, plain.out);
}

#[test]
fn c4_other_words_are_errors() {
    let dir = Dir::pair(false);
    for (word, text) in [
        (
            " coupling=maybe",
            "E1489: .board: coupling=maybe: expected coupling=off or coupling=on",
        ),
        (
            " coupling=",
            "E1489: .board: coupling=: expected coupling=off or coupling=on",
        ),
        (
            " coupling=on coupling=on",
            "E1489: .board: expected \"<file.kicad_pcb>\"",
        ),
        (" coupling", "[coupling=off|on]"),
    ] {
        let r = dir.run(OPEN, word);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{word}");
        assert!(r.err.contains(text), "{word}: {}", r.err);
    }
}

/// Ten tracks next to each other: strong coupling, all of them at once.
#[test]
fn c7_ten_coils() {
    let names: Vec<String> = (0..10).map(|k| format!("c{k}")).collect();
    let row = |(k, n)| (n, "F.Cu", 5.0 + 0.5 * k as f64, false);
    let tracks: Vec<_> = names
        .iter()
        .map(String::as_str)
        .enumerate()
        .map(row)
        .collect();
    let dir = Dir::new(&tracks);
    let mut lines = "I1 0 n0 PWL(0 0 1u 1)\n.options method=gear\n.tran 10n 1u\n".to_owned();
    for k in 0..10 {
        lines += &format!("L{k} n{k} 0 coil=c{k}\nR{k} n{k} 0 1meg\n");
    }
    let (t, _) = dir.good(&lines, " coupling=on");
    for k in 1..10 {
        let got = middle(&t, &format!("v(n{k})"));
        let want = filaments(LENGTH - WIDTH, 0.5 * f64::from(k)) * 1e6;
        assert!(off(got, want) < 0.02, "{k}: {got} V, not {want} V");
    }
}

#[test]
fn c8_the_same_copper_twice_is_not_physical() {
    let dir = Dir::pair(false);
    let lines = OPEN.replace("coil=two", "coil=one");
    let r = dir.run(&lines, " coupling=on");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let text = "error E1552: coupling of the coils is not physical (smallest eigenvalue ";
    assert!(
        r.err.replace(": E1552", " E1552").contains(text) || r.err.contains(text),
        "{}",
        r.err
    );
    assert!(r.err.contains("c.cir:2"), "{}", r.err);
    // Without the coupling they are two inductors, as before.
    assert_eq!(dir.run(&lines, "").code, 0);
}

/// A typed inductance keeps the coupling factor, and one notice says it.
#[test]
fn a_typed_inductance_keeps_the_factor() {
    let dir = Dir::pair(false);
    let (t, _) = dir.good(OPEN, " coupling=on");
    let mutual = middle(&t, "v(b)");
    // Its own inductance: the ramp into the second coil.
    let (t, _) = dir.good(&OPEN.replace("I1 0 a", "I1 0 b"), " coupling=on");
    // `L + R t`: twice the voltage at half the time without that at the full time leaves L.
    let at = |time: f64| {
        let k = t.col("time").iter().position(|t| *t >= time * (1.0 - 1e-9));
        t.col("v(b)")[k.expect("time in the run")]
    };
    let own = (2.0 * at(0.4e-6) - at(0.8e-6)) * 1e-6;
    let lines = OPEN.replace("0 coil=two", "0 4u coil=two");
    let (t, err) = dir.good(&lines, " coupling=on");
    let want = mutual * (4e-6 / own).sqrt();
    let got = middle(&t, "v(b)");
    assert!(off(got, want) < 1e-3, "{got} V, not {want} V");
    let text = "its coupling factors stay those of the coil";
    assert_eq!(err.matches(text).count(), 1, "{err}");
    let (_, err) = dir.good(&lines, "");
    assert!(
        err.contains("typed inductance used") && !err.contains(text),
        "{err}"
    );
}

#[test]
fn coils_in_subcircuits_and_own_k_lines() {
    let dir = Dir::pair(false);
    let (t, _) = dir.good(OPEN, " coupling=on");
    let want = middle(&t, "v(b)");
    // The first coil inside of a subcircuit.
    let inside = OPEN.replace("L1 a 0 coil=one", "X1 a wrap")
        + ".subckt wrap p\nLcoil p 0 coil=one\n.ends\n";
    let (t, _) = dir.good(&inside, " coupling=on");
    assert!(off(middle(&t, "v(b)"), want) < 1e-9);
    // A K line for the same pair would count twice.
    let r = dir.run(&format!("{OPEN}K1 L1 L2 0.5\n"), " coupling=on");
    assert_eq!(r.code, 1);
    assert!(r.err.contains("E1454") && r.err.contains("k1"), "{}", r.err);
    assert_eq!(dir.run(&format!("{OPEN}K1 L1 L2 0.5\n"), "").code, 0);
}

/// LoHuWiKa#404 C3: `robust` breaks and shorts coupled coils without losing the coupling.
#[test]
fn t404_c3_faults_of_coupled_coils() {
    let dir = Dir::pair(false);
    let text = format!(
        "t\n.board \"b.kicad_pcb\" config=\"b.toml\" coupling=on\n{OPEN}.meas tran vb max v(b)\n\
         .check vb min=0.02\n.end\n"
    );
    let r = cli(&["robust", &dir.write("r.cir", &text), "--parts", "L1,L2"]);
    assert!(!r.out.contains("E1452"), "{}", r.out);
    assert_eq!(r.out.matches("breaks: vb").count(), 3, "{}", r.out);
    let open = r
        .out
        .lines()
        .find(|l| l.contains("L1") && l.contains("open"));
    // The current source drives its 1 A through the break too.
    assert!(open.is_some_and(|l| l.contains("pass")), "{}", r.out);
}

/// Coupled coils keep their voltage when another net of the board goes through its traces (LoHuWiKa#406).
#[test]
fn coupling_and_parasitics_together() {
    let dir = Dir::pair(false);
    let board = fs::read_to_string(dir.0.join("b.kicad_pcb")).expect("board");
    let part = |name: &str, x: f64| {
        format!(
            "(footprint \"t:p\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"{name}\" (at 0 0) \
             (layer \"F.SilkS\")) (pad \"1\" smd rect (at {x} 25) (size 0.5 0.5) (layers \"F.Cu\") (net \"T\")))\n"
        )
    };
    let track = "(segment (start 5 25) (end 45 25) (width 0.5) (layer \"F.Cu\") (net \"T\"))\n";
    let more = part("I9", 5.0) + &part("R9", 45.0) + track;
    dir.write(
        "b.kicad_pcb",
        &board.replacen("(gr_rect", &(more + "(gr_rect"), 1),
    );
    let lines = format!("{OPEN}I9 0 t 1\nR9 t 0 1k\n");
    let (alone, _) = dir.good(&lines, " coupling=on");
    let (both, _) = dir.good(&lines, " coupling=on parasitics=full");
    let traces = |t: &Table| t.names.iter().filter(|n| n.starts_with("i(lt#")).count();
    assert_eq!((traces(&alone), traces(&both)), (0, 1), "{:?}", both.names);
    let (a, b) = (middle(&alone, "v(b)"), middle(&both, "v(b)"));
    assert!(a.abs() > 1e-3 && off(b, a) < 1e-3, "{b} V, alone {a} V");
}
