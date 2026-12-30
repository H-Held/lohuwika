// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `.board` and `coil=` without a board (LoHuWiKa#178): the values come from a [`CoilSource`].

use std::cell::RefCell;

use lohuwika_spice::board::{resolve, BoardError, BoardLine, Coil, CoilSource};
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
