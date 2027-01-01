// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Netlists with coils (LoHuWiKa#178) and traces (LoHuWiKa#360) of a board. Every command reads netlists through this
//! module, so that none ignores a `.board` line. Format: `docs/api/pcb-coils.md`.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::Path;
use std::sync::{Arc, Mutex};

use lohuwika_layout::coil::{CoilBoard, Field};
use lohuwika_layout::parasitics::{self, Choice, Parasitics, Pin, Row, Terminal, Wanted};
use lohuwika_layout::LayoutError;
use lohuwika_spice::board::{
    resolve, BoardError, BoardLine, Coil, CoilSource, Copper, CopperBranch, CopperCapacitor,
    NetCopper, NetPins, Traces,
};
use lohuwika_spice::import::Diagnostic;
use lohuwika_spice::netlist::{
    flatten, flatten_with_parts, read_spice_file, Deck, FlatNetlist, FlattenOptions, ReadOptions,
};

/// The netlist `path` with the values of its coils.
pub(crate) fn read(path: &str) -> Deck {
    let mut deck = read_spice_file(path, &ReadOptions::default());
    add_coils(&mut deck);
    deck
}

/// As [`read`], flattened without part libraries.
pub(crate) fn load(path: &str) -> FlatNetlist {
    flatten(&read(path), &FlattenOptions::default())
}

/// Give `deck` the values of its coils.
pub(crate) fn add_coils(deck: &mut Deck) {
    resolve(deck, &Boards::default());
}

/// Print the notices about coils, for commands that do not show those of the import.
pub(crate) fn print_notices(notices: &[Diagnostic], err: &mut dyn Write) {
    for n in notices {
        let _ = writeln!(err, "{}", n.format_with("notice"));
    }
}

/// The notices of [`print_notices`] once for all steps of a `.step` run.
pub(crate) fn step_notices(deck: &Deck, err: &mut dyn Write) {
    if !deck.boards.is_empty() {
        print_notices(
            &flatten_with_parts(deck, &FlattenOptions::default())
                .board
                .notices,
            err,
        );
    }
}

/// Values of coils and, for a netlist with `coupling=on`, their currents.
type Solved = BTreeMap<(String, String), (Coil, Option<Arc<Field>>)>;

/// Coils this process has solved: checksum of board and config with the name, then the values.
/// `lohuwika test` reads many netlists with one board.
static SOLVED: Mutex<Solved> = Mutex::new(BTreeMap::new());

/// The same for the traces: checksum with the nets of the netlist, then their copper.
static TRACES: Mutex<BTreeMap<(String, String), Copper>> = Mutex::new(BTreeMap::new());

/// The same for the mutual inductance of two coils: checksum and names.
static MUTUAL: Mutex<BTreeMap<[String; 3], f64>> = Mutex::new(BTreeMap::new());

/// Reads the board of a deck once.
#[derive(Default)]
struct Boards {
    read: Mutex<Option<(BoardLine, CoilBoard)>>,
}

fn failed(e: LayoutError) -> BoardError {
    BoardError::Failed {
        code: e.code.to_owned(),
        message: e.message,
    }
}

impl Boards {
    fn with<T>(
        &self,
        line: &BoardLine,
        work: impl FnOnce(&CoilBoard) -> Result<T, BoardError>,
    ) -> Result<T, BoardError> {
        let mut read = self.read.lock().unwrap_or_else(|e| e.into_inner());
        let board = match read.take() {
            Some((l, b)) if l == *line => b,
            _ => CoilBoard::read(&line.board, line.config.as_deref()).map_err(failed)?,
        };
        let done = work(&board);
        *read = Some((line.clone(), board));
        done
    }
}

impl CoilSource for Boards {
    fn check(&self, line: &BoardLine) -> Result<String, BoardError> {
        self.with(line, |b| Ok(b.sha256.clone()))
    }

    fn coil(&self, line: &BoardLine, name: &str) -> Result<Coil, BoardError> {
        self.with(line, |b| {
            let mut solved = SOLVED.lock().unwrap_or_else(|e| e.into_inner());
            Ok(solve(&mut solved, b, line, name)?.0)
        })
    }

    fn mutual(&self, line: &BoardLine, a: &str, b: &str) -> Result<f64, BoardError> {
        self.with(line, |board| {
            let key = [board.sha256.clone(), a.to_owned(), b.to_owned()];
            let mut mutual = MUTUAL.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(m) = mutual.get(&key) {
                return Ok(*m);
            }
            let mut solved = SOLVED.lock().unwrap_or_else(|e| e.into_inner());
            let fields = (
                solve(&mut solved, board, line, a)?.1,
                solve(&mut solved, board, line, b)?.1,
            );
            match fields {
                (Some(a), Some(b)) => Ok(*mutual.entry(key).or_insert_with(|| a.mutual(&b))),
                _ => Err(BoardError::Failed {
                    code: "E1488".to_owned(),
                    message: ".board: coupling of coils without coupling=on".to_owned(),
                }),
            }
        })
    }

    fn traces(
        &self,
        line: &BoardLine,
        nets: &[NetPins],
        coils: &[String],
    ) -> Result<Copper, BoardError> {
        let choice = match line.parasitics {
            Traces::Off => return Ok(Copper::default()),
            Traces::Selected => Choice::Selected,
            Traces::Full => Choice::Full,
        };
        self.with(line, |b| {
            let key = (b.sha256.clone(), format!("{choice:?} {nets:?} {coils:?}"));
            let mut solved = TRACES.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(c) = solved.get(&key) {
                return Ok(c.clone());
            }
            let wanted: Vec<Wanted> = nets.iter().map(wanted).collect();
            let c = copper(&parasitics::find(b, choice, &wanted, coils).map_err(failed)?);
            solved.insert(key, c.clone());
            Ok(c)
        })
    }
}

/// The values of a coil out of `solved` or from the board.
fn solve(
    solved: &mut Solved,
    b: &CoilBoard,
    line: &BoardLine,
    name: &str,
) -> Result<(Coil, Option<Arc<Field>>), BoardError> {
    let Some(coil) = b.coil(name) else {
        return Err(BoardError::NoCoil {
            config: shown(&b.config_path(&line.board)),
        });
    };
    let key = (b.sha256.clone(), name.to_owned());
    if let Some(found) = solved.get(&key) {
        if found.1.is_some() || !line.coupling {
            return Ok(found.clone());
        }
    }
    let (v, field) = b.solve_field(coil).map_err(failed)?;
    let c = Coil {
        henries: v.inductance_h,
        ohms: v.resistance_ohm,
        warnings: v.warnings,
    };
    let found = (c, line.coupling.then(|| Arc::new(field)));
    solved.insert(key, found.clone());
    Ok(found)
}

fn wanted(n: &NetPins) -> Wanted {
    let pins = n.pins.iter().map(|p| Pin {
        element: p.element.clone(),
        number: p.number,
        sense: p.sense,
    });
    Wanted {
        net: n.net.clone(),
        pins: pins.collect(),
    }
}

/// The copper of the board in the words of the netlist.
fn copper(found: &Parasitics) -> Copper {
    let mut nets = Vec::new();
    for row in &found.rows {
        let Row::Tree(t) = row else { continue };
        let part = |p: &Terminal| (parasitics::word(&p.part), Vec::new());
        let mut parts: Vec<(String, Vec<String>)> = t.terminals.iter().map(part).collect();
        for p in &t.terminals {
            parts[p.node].1.extend(p.elements.iter().cloned());
        }
        nets.push(NetCopper {
            net: t.net.clone(),
            parts,
            branches: t
                .branches
                .iter()
                .map(|b| CopperBranch {
                    a: b.a,
                    b: b.b,
                    ohms: b.ohms,
                    henries: b.henries,
                })
                .collect(),
        });
    }
    let capacitors = found.capacitance.all.iter().map(|c| CopperCapacitor {
        a: c.a.clone(),
        b: c.b.clone(),
        farads: c.farads,
    });
    Copper {
        nets,
        capacitors: capacitors.collect(),
        table: found.table(),
        warnings: found.warnings(),
    }
}

/// A path in a message, on every system with `/`.
fn shown(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One process that reads a board without and then with the coupling: the stored values of the
    /// first time have no currents (LoHuWiKa#362).
    #[test]
    fn t362_both_words_in_one_process() {
        let dir = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../lohuwika-layout/tests/fixtures/coil_straight_track"
        );
        let mut line = BoardLine {
            board: format!("{dir}.kicad_pcb").into(),
            config: Some(format!("{dir}.toml").into()),
            parasitics: Traces::Off,
            coupling: false,
            loc: Default::default(),
        };
        let source = Boards::default();
        let coil = source.coil(&line, "bar").expect("coil");
        let refused = source.mutual(&line, "bar", "bar");
        assert!(matches!(refused, Err(BoardError::Failed { code, .. }) if code == "E1488"));
        line.coupling = true;
        // The energy of the same current in its own field, without the vias: the inductance.
        let own = source.mutual(&line, "bar", "bar").expect("currents");
        assert!((own / coil.henries - 1.0).abs() < 1e-9, "{own}");
        assert!(source.coil(&line, "bar").expect("coil") == coil);
    }

    /// A command that reads a netlist without this module would refuse `.board` lines.
    #[test]
    fn every_command_reads_netlists_here() {
        fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(dir).expect("source folder").flatten() {
                let p = e.path();
                if p.is_dir() {
                    sources(&p, out);
                } else if p.extension().is_some_and(|e| e == "rs") {
                    out.push(p);
                }
            }
        }
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 20);
        for f in files {
            let name = f.file_name().and_then(|n| n.to_str()).unwrap_or_default();
            // These two read lines and file names, no values.
            if ["boards.rs", "cache.rs", "outputs.rs"].contains(&name) {
                continue;
            }
            let text = std::fs::read_to_string(&f).expect("source file");
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for call in ["read_spice_file(", "load_spice_file("] {
                assert!(!code.contains(call), "{}: {call}", f.display());
            }
            let decks = code.contains("read_spice_text(");
            assert!(!decks || code.contains("add_coils("), "{}", f.display());
        }
    }
}
