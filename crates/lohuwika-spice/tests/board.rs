// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `.board` and `coil=` without a board (LoHuWiKa#178): the values come from a [`CoilSource`].

use std::cell::RefCell;

use lohuwika_spice::board::{
    resolve, BoardError, BoardLine, Coil, CoilSource, Copper, CopperBranch, NetCopper, NetPins,
    Traces,
};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

/// Knows the coil `ant`; writes down what it is asked for.
#[derive(Default)]
struct Source(RefCell<Vec<String>>);

impl CoilSource for Source {
    fn check(&self, line: &BoardLine) -> Result<String, BoardError> {
        let shown = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
        let config = line.config.as_deref().map(shown);
        let asked = format!("{} {config:?}", shown(&line.board));
        self.0.borrow_mut().push(asked);
        Ok("sum".to_owned())
    }

    fn coil(&self, _: &BoardLine, name: &str) -> Result<Coil, BoardError> {
        self.0.borrow_mut().push(name.to_owned());
        match name {
            "ant" => Ok(Coil {
                henries: 2e-6,
                ohms: 0.5,
                warnings: vec!["copper below".to_owned()],
            }),
            "bad" => Err(BoardError::Failed {
                code: "E1480".to_owned(),
                message: "coil 'bad': no copper path".to_owned(),
            }),
            _ => Err(BoardError::NoCoil {
                config: "c.toml".to_owned(),
            }),
        }
    }
}

fn import(text: &str, source: Option<&dyn CoilSource>) -> Result<Simulation, String> {
    let mut deck = read_spice_text(text, "pcb", "x.cir", &ReadOptions::default());
    if let Some(s) = source {
        resolve(&mut deck, s);
    }
    let flat = flatten(&deck, &FlattenOptions::default());
    build_simulation(&flat, &ImportOptions::default()).map_err(|e| e.to_string())
}

#[test]
fn a_source_gives_the_values() {
    let source = Source::default();
    let text = "t\nV1 a 0 1\nL1 a b coil=ANT\nL2 b c coil = ant\nR1 c 0 9\n\
                .board \"My Board.kicad_pcb\" config = \"C.toml\"\n.op\n";
    let mut deck = read_spice_text(text, "pcb", "x.cir", &ReadOptions::default());
    resolve(&mut deck, &source);
    let flat = flatten(&deck, &FlattenOptions::default());
    for e in &flat.elements[1..3] {
        assert_eq!((e.args.len(), e.series_ohms), (1, Some(0.5)), "{e:?}");
        assert_eq!(e.args[0].parse::<f64>().expect("number"), 2e-6);
    }
    // Each coil is asked for once.
    let asked = source.0.borrow().clone();
    assert_eq!(
        asked,
        ["pcb/My Board.kicad_pcb Some(\"pcb/C.toml\")", "ant"]
    );
    let sim = build_simulation(&flat, &ImportOptions::default()).expect("import");
    assert_eq!(sim.board_sum.as_deref(), Some("sum"));
    assert_eq!(sim.warnings.len(), 1);
    assert!(sim.warnings[0].message.contains("copper below"));
    assert!(sim.notices.is_empty());
}

#[test]
fn a_deck_without_a_source_is_refused() {
    let text = "t\nV1 a 0 1\nL1 a b 1u\nR1 b 0 9\n.board \"x.kicad_pcb\"\n.op\n";
    let e = import(text, None).err().expect("refused");
    assert_eq!(
        e,
        "x.cir:5: error E1488: .board: this command does not read boards"
    );
    assert!(import(text, Some(&Source::default())).is_ok());
    let e = import(&text.replace(" \"x.kicad_pcb\"", ""), None);
    assert!(e.err().expect("refused").contains("E1488"));
}

/// The error of a coil comes once, at the `.board` line; unused coils are not asked for.
#[test]
fn errors_of_the_source() {
    let source = Source::default();
    let text = "t\nV1 a 0 1\nL1 a b coil=bad\nL2 b c coil=bad\nL3 c 0 coil=none\n\
                .board \"x.kicad_pcb\"\n.op\n";
    let e = import(text, Some(&source)).err().expect("refused");
    let lines: Vec<&str> = e.lines().collect();
    assert_eq!(
        lines,
        [
            "x.cir:6: error E1480: coil 'bad': no copper path",
            "x.cir:5: error E1483: L3: no coil 'none' in c.toml"
        ]
    );
}

/// In a subcircuit with two instances: one notice, one error.
#[test]
fn messages_come_once_per_line() {
    let text = |value: &str, board: &str| {
        format!(
            "t\nV1 a 0 1\nX1 a b s\nX2 b 0 s\n.subckt s p n\nL1 p m {value}\nR1 m n 1\n.ends\n{board}.op\n"
        )
    };
    let board = ".board \"x.kicad_pcb\"\n";
    let sim = import(&text("1u coil=ant", board), Some(&Source::default())).expect("import");
    assert_eq!(sim.notices.len(), 1);
    assert_eq!(
        sim.notices[0].message,
        "L1: typed inductance used instead of coil 'ant' (2000 nH)"
    );
    let e = import(&text("coil=ant", ""), Some(&Source::default())).err();
    let e = e.expect("refused");
    assert_eq!(e, "x.cir:6: error E1482: L1: coil=ant needs a .board line");
}

/// The net `out` with a resistor `R1` at the first part, `C1` and `XQ1` at others and a junction.
struct Copper360(RefCell<Vec<NetPins>>);

impl CoilSource for Copper360 {
    fn check(&self, _: &BoardLine) -> Result<String, BoardError> {
        Ok("sum".to_owned())
    }

    fn coil(&self, _: &BoardLine, _: &str) -> Result<Coil, BoardError> {
        Err(BoardError::NoCoil {
            config: String::new(),
        })
    }

    fn traces(
        &self,
        line: &BoardLine,
        nets: &[NetPins],
        coils: &[String],
    ) -> Result<Copper, BoardError> {
        assert_eq!((line.parasitics, coils.len()), (Traces::Full, 0));
        *self.0.borrow_mut() = nets.to_vec();
        let part = |n: &str| (n.to_owned(), vec![n.to_owned()]);
        let branch = |a: usize, b: usize, ohms: f64| CopperBranch {
            a,
            b,
            ohms,
            henries: 1e-9,
        };
        Ok(Copper {
            capacitors: Vec::new(),
            nets: vec![NetCopper {
                net: "out".to_owned(),
                parts: vec![part("r1"), part("c1"), part("xq1")],
                branches: vec![branch(0, 3, 0.1), branch(3, 1, 0.2), branch(3, 2, 0.3)],
            }],
            table: "the table".to_owned(),
            warnings: vec!["a zone below".to_owned()],
        })
    }
}

/// LoHuWiKa#360 R3: each part is on the node of its pad, the inner nodes of a subcircuit are not nets.
#[test]
fn traces_connect_each_part_to_its_pad() {
    let source = Copper360(RefCell::default());
    let text = "t\nV1 in GND 1\nR1 in out 1\nC1 OUT 0 1u\nE1 e 0 out 0 1\nR3 e 0 1k\nXQ1 out 0 s\n\
                .subckt s out n\nRX out m 1\nRY m n 1\n.ends\n.ic v(out)=2\n\
                .board \"x.kicad_pcb\" parasitics=full\n.tran 1u 10u uic\n";
    let mut deck = read_spice_text(text, "pcb", "x.cir", &ReadOptions::default());
    resolve(&mut deck, &source);
    let nets = source.0.borrow().clone();
    let names: Vec<&str> = nets.iter().map(|n| n.net.as_str()).collect();
    assert_eq!(names, ["in", "0", "out", "e"]);
    let on_out: Vec<(&str, usize, bool)> = nets[2]
        .pins
        .iter()
        .map(|p| (p.element.as_str(), p.number, p.sense))
        .collect();
    let want = [
        ("r1", 2, false),
        ("c1", 1, false),
        ("e1", 3, true),
        ("xq1", 1, false),
    ];
    assert_eq!(on_out, want);
    let flat = flatten(&deck, &FlattenOptions::default());
    let nodes = |name: &str| {
        let e = flat.elements.iter().find(|e| e.name == name);
        let e = e.unwrap_or_else(|| panic!("no {name}"));
        (e.nodes.join(" "), e.series_ohms, e.trace)
    };
    let part = |n: &str| (n.to_owned(), None, false);
    assert_eq!(nodes("r1"), part("in out"));
    assert_eq!(nodes("c1"), part("out#c1 0"));
    assert_eq!(nodes("e1"), part("e 0 out 0"));
    assert_eq!(nodes("r.xq1.rx"), part("out#xq1 xq1.m"));
    let trace = |n: &str, r: f64| (n.to_owned(), Some(r), true);
    assert_eq!(nodes("lout#1"), trace("out out#1", 0.1));
    assert_eq!(nodes("lout#2"), trace("out#1 out#c1", 0.2));
    assert_eq!(nodes("lout#3"), trace("out#1 out#xq1", 0.3));
    let sim = build_simulation(&flat, &ImportOptions::default()).expect("import");
    assert!(sim
        .warnings
        .iter()
        .any(|w| w.message.contains("a zone below")));
    assert!(sim.notices.iter().any(|n| n.message.contains("the table")));
}

/// Without the word nothing is asked and nothing changes; a source without traces refuses the word.
#[test]
fn traces_are_asked_for_only_with_the_word() {
    let text = |word: &str| {
        format!("t\nV1 a 0 1\nR1 a 0 9\n.board \"x.kicad_pcb\"{word} config=\"c.toml\"\n.op\n")
    };
    let sums = ["", " parasitics=off", " PARASITICS = Off"].map(|w| {
        let mut deck = read_spice_text(&text(w), "", "x.cir", &ReadOptions::default());
        resolve(&mut deck, &Source::default());
        format!("{:?}", flatten(&deck, &FlattenOptions::default()).elements)
    });
    assert_eq!(sums[0], sums[1]);
    assert_eq!(sums[0], sums[2]);
    let e = import(&text(" parasitics=full"), Some(&Source::default())).err();
    let want = "x.cir:4: error E1488: .board: this command does not read traces";
    assert_eq!(e.expect("refused"), want);
    for bad in [
        " parasitics=off parasitics=off",
        " parasitics",
        " trace=off",
    ] {
        let e = import(&text(bad), Some(&Source::default())).err();
        assert!(
            e.expect("refused").contains("E1489: .board: expected"),
            "{bad}"
        );
    }
}
