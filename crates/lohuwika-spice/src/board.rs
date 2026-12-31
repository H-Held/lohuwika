// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Coils in the copper of a board as inductors (LoHuWiKa#178):
//! `.board "<file.kicad_pcb>" [config="<file>"]` and `L<name> <n1> <n2> coil=<name>`.
//!
//! This crate does not read boards. [`resolve`] asks a [`CoilSource`] for the values and keeps
//! them in the [`Deck`]; [`flatten`](crate::netlist::flatten) puts them into the elements. A deck
//! with a `.board` line that nobody resolved is refused, never run without its board.
//!
//! ```
//! use lohuwika_spice::board::{resolve, BoardLine, BoardError, Coil, CoilSource};
//! use lohuwika_spice::import::{build_simulation, ImportOptions};
//! use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
//!
//! struct Fixed;
//! impl CoilSource for Fixed {
//!     fn check(&self, _: &BoardLine) -> Result<String, BoardError> {
//!         Ok("checksum".to_owned())
//!     }
//!     fn coil(&self, _: &BoardLine, _: &str) -> Result<Coil, BoardError> {
//!         Ok(Coil { henries: 1e-6, ohms: 0.5, warnings: Vec::new() })
//!     }
//! }
//! let text = "t\nV1 a 0 1\nL1 a b coil=ant\nR1 b 0 1\n.board \"x.kicad_pcb\"\n.op\n";
//! let mut deck = read_spice_text(text, ".", "x.cir", &ReadOptions::default());
//! resolve(&mut deck, &Fixed);
//! let flat = flatten(&deck, &FlattenOptions::default());
//! assert_eq!(flat.elements[1].series_ohms, Some(0.5));
//! assert!(build_simulation(&flat, &ImportOptions::default()).is_ok());
//! ```

use std::collections::BTreeMap;
use std::path::PathBuf;

use lohuwika_core::sim::circuit::interference::format_g6;

use crate::expr::parse_spice_number;
use crate::import::Diagnostic;
use crate::lexer::{path_argument, tokenize_line, Line, SourceLoc};
use crate::netlist::Deck;

/// A `.board` line. The paths are relative to the folder of its file, as in `.include`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardLine {
    pub board: PathBuf,
    /// `config=`; `None`: the config next to the board.
    pub config: Option<PathBuf>,
    pub loc: SourceLoc,
}

/// Values of one coil.
#[derive(Clone, Debug, PartialEq)]
pub struct Coil {
    pub henries: f64,
    pub ohms: f64,
    pub warnings: Vec<String>,
}

/// Why a [`CoilSource`] has no values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardError {
    /// The config, named here, has no such coil (E1483).
    NoCoil { config: String },
    /// Problem with the board, its config or the copper: code and text.
    Failed { code: String, message: String },
}

/// Where the values of the coils come from.
pub trait CoilSource {
    /// The board and its config can be read: their checksum, for the key of stored results.
    ///
    /// # Errors
    /// [`BoardError::Failed`].
    fn check(&self, line: &BoardLine) -> Result<String, BoardError>;

    /// The values of the coil `name` (lower case).
    ///
    /// # Errors
    /// [`BoardError`] when there are none.
    fn coil(&self, line: &BoardLine, name: &str) -> Result<Coil, BoardError>;
}

/// What a deck knows about the coils of its board.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Coils {
    /// [`resolve`] has run.
    pub(crate) resolved: bool,
    /// Per name (lower case) `(henries, ohms)`, as text that gives back the same bits.
    values: BTreeMap<String, (String, String)>,
    /// Names that the config does not have, and the config.
    missing: BTreeMap<String, String>,
    pub(crate) messages: Messages,
}

/// Messages about the board, for the import.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Messages {
    pub errors: Vec<Diagnostic>,
    pub warnings: Vec<Diagnostic>,
    pub notices: Vec<Diagnostic>,
    /// Checksum of the board and its config, as they were read.
    pub sum: Option<String>,
}

/// Paths of a `.board` line as written: the board and the config.
pub(crate) fn paths(line: &Line) -> Option<(String, Option<String>)> {
    let (board, rest) = path_argument(&line.orig);
    if board.is_empty() {
        return None;
    }
    if rest.is_empty() {
        return Some((board, None));
    }
    let key = rest.get(..6)?;
    let value = rest[6..].trim_start().strip_prefix('=')?;
    let (config, more) = path_argument(&format!("= {}", value.trim_start()));
    let good = key.eq_ignore_ascii_case("config") && !config.is_empty() && more.is_empty();
    good.then_some((board, Some(config)))
}

/// Give `deck` the values of the coils that its inductors name. Problems are errors of the
/// import. Without `.board` nothing changes.
pub fn resolve(deck: &mut Deck, source: &dyn CoilSource) {
    let mut coils = Coils {
        resolved: true,
        ..Coils::default()
    };
    let errors = &mut coils.messages.errors;
    let mut inside = 0_usize;
    for l in &deck.lines {
        match l.text.split_whitespace().next() {
            Some(".subckt") => inside += 1,
            Some(".ends") => inside = inside.saturating_sub(1),
            Some(".board") if inside > 0 => {
                let text = "E1489: .board: not inside a .subckt; one line for the whole netlist";
                errors.push(Diagnostic::new(&l.loc, text));
            }
            Some(".board") if paths(l).is_none() => {
                let text = "E1489: .board: expected \"<file.kicad_pcb>\" [config=\"<file>\"]";
                errors.push(Diagnostic::new(&l.loc, text));
            }
            _ => {}
        }
    }
    if let Some(second) = deck.boards.get(1) {
        let text = "E1489: .board: only one .board line is supported";
        errors.push(Diagnostic::new(&second.loc, text));
    }
    let failed = |line: &BoardLine, code: &str, message: &str| {
        Diagnostic::new(&line.loc, format!("{code}: {message}"))
    };
    if let (Some(board), true) = (deck.boards.first(), errors.is_empty()) {
        match source.check(board) {
            Ok(sum) => coils.messages.sum = Some(sum),
            Err(BoardError::Failed { code, message }) => {
                errors.push(failed(board, &code, &message));
            }
            Err(BoardError::NoCoil { config }) => {
                errors.push(failed(board, "E1483", &format!("no coils in {config}")));
            }
        }
        if coils.messages.errors.is_empty() {
            for name in deck.lines.iter().filter_map(coil_of) {
                if coils.values.contains_key(&name) || coils.missing.contains_key(&name) {
                    continue;
                }
                match source.coil(board, &name) {
                    Ok(c) => {
                        for w in &c.warnings {
                            let w = Diagnostic::new(&board.loc, w);
                            if !coils.messages.warnings.contains(&w) {
                                coils.messages.warnings.push(w);
                            }
                        }
                        let text = |v: f64| format!("{v:e}");
                        coils.values.insert(name, (text(c.henries), text(c.ohms)));
                    }
                    Err(BoardError::NoCoil { config }) => {
                        coils.missing.insert(name, config);
                    }
                    Err(BoardError::Failed { code, message }) => {
                        coils.messages.errors.push(failed(board, &code, &message));
                        coils.missing.insert(name, String::new());
                    }
                }
            }
        }
    }
    deck.coils = coils;
}

/// Name (lower case) behind `coil=` in the line of an inductor.
fn coil_of(l: &Line) -> Option<String> {
    if !l.text.starts_with('l') {
        return None;
    }
    let tokens = tokenize_line(&l.text);
    let at = position(&tokens)?;
    tokens.get(at + 2).cloned()
}

/// Place of `coil =` behind the nets.
fn position<S: AsRef<str>>(tokens: &[S]) -> Option<usize> {
    let is = |k: usize, t: &str| tokens.get(k).is_some_and(|x| x.as_ref() == t);
    (3..tokens.len()).find(|&k| is(k, "coil") && is(k + 1, "="))
}

/// Arguments of an inductor with `coil=` after the flattener.
pub(crate) struct Args {
    /// The arguments without `coil=`, with the inductance as first one.
    pub args: Vec<String>,
    pub ohms: Option<f64>,
}

impl Coils {
    /// The arguments of the inductor on `line` whose tokens from the fourth on are `args`;
    /// `None` without `coil=`. Messages go to `out`.
    pub(crate) fn inductor(
        &self,
        line: &Line,
        args: &[String],
        boards: bool,
        out: &mut Messages,
    ) -> Option<Args> {
        let words = tokenize_line(&line.orig);
        let at = position(&tokenize_line(&line.text))? - 3;
        let written = |k: usize| words.get(k).cloned().unwrap_or_default();
        let (element, name) = (written(0), written(at + 5));
        let mut rest: Vec<String> = args.to_vec();
        rest.drain(at..(at + 3).min(rest.len()));
        let mut done = Args {
            args: rest,
            ohms: None,
        };
        let mut error = |text: String| {
            let d = Diagnostic::new(&line.loc, text);
            if !out.errors.contains(&d) {
                out.errors.push(d);
            }
        };
        if name.is_empty() {
            error(format!("E1489: {element}: coil= needs the name of a coil"));
            return Some(done);
        }
        if !boards {
            error(format!("E1482: {element}: coil={name} needs a .board line"));
            return Some(done);
        }
        let key = name.to_ascii_lowercase();
        let Some((henries, ohms)) = self.values.get(&key) else {
            // Empty: the reason is an error of the board.
            if let Some(config) = self.missing.get(&key).filter(|c| !c.is_empty()) {
                error(format!("E1483: {element}: no coil '{name}' in {config}"));
            }
            return Some(done);
        };
        done.ohms = parse_spice_number(ohms);
        let typed = !done.args.is_empty() && done.args.get(1).map(String::as_str) != Some("=");
        if typed {
            let nano = parse_spice_number(henries).unwrap_or(0.0) * 1e9;
            let text = format!(
                "{element}: typed inductance used instead of coil '{name}' ({} nH)",
                format_g6(nano)
            );
            let d = Diagnostic::new(&line.loc, text);
            // Once, also in a subcircuit with many instances.
            if !out.notices.contains(&d) {
                out.notices.push(d);
            }
        } else {
            done.args.insert(0, henries.clone());
        }
        Some(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{read_spice_text, ReadOptions};

    fn line(text: &str) -> Line {
        Line {
            loc: SourceLoc::default(),
            text: text.to_ascii_lowercase(),
            orig: text.to_owned(),
        }
    }

    #[test]
    fn a_board_line_has_a_board_and_maybe_a_config() {
        let some = |b: &str, c: Option<&str>| Some((b.to_owned(), c.map(str::to_owned)));
        assert_eq!(
            paths(&line(".board a.kicad_pcb")),
            some("a.kicad_pcb", None)
        );
        assert_eq!(
            paths(&line(".board \"my b\" CONFIG = 'c d'")),
            some("my b", Some("c d"))
        );
        for bad in [
            ".board",
            ".board a config",
            ".board a config=",
            ".board a conf=c",
            ".board a configx=c",
            ".board a config=c d",
        ] {
            assert_eq!(paths(&line(bad)), None, "{bad}");
        }
    }

    #[test]
    fn a_coil_is_named_behind_the_nets_of_an_inductor() {
        assert_eq!(coil_of(&line("l1 a b coil=tx")).as_deref(), Some("tx"));
        assert_eq!(coil_of(&line("l1 a b 1u coil = tx")).as_deref(), Some("tx"));
        // Not an inductor, no `=`, or `coil` in the place of a net.
        for text in ["r1 a b coil=tx", "l1 a b coil", "l1 coil = tx"] {
            assert_eq!(coil_of(&line(text)), None, "{text}");
        }
    }

    /// Has the coil `tx` of 1 uH and 0.5 ohm; keeps the names it was asked for.
    #[derive(Default)]
    struct OneCoil(std::cell::RefCell<Vec<String>>);

    impl CoilSource for OneCoil {
        fn check(&self, _: &BoardLine) -> Result<String, BoardError> {
            Ok("sum".to_owned())
        }

        fn coil(&self, _: &BoardLine, name: &str) -> Result<Coil, BoardError> {
            self.0.borrow_mut().push(name.to_owned());
            if name != "tx" {
                return Err(BoardError::NoCoil {
                    config: "c".to_owned(),
                });
            }
            Ok(Coil {
                henries: 1e-6,
                ohms: 0.5,
                warnings: vec!["w".to_owned()],
            })
        }
    }

    fn resolved_by(body: &str, source: &OneCoil) -> Coils {
        let text = format!("t\n{body}\n");
        let mut deck = read_spice_text(&text, ".", "x", &ReadOptions::default());
        resolve(&mut deck, source);
        deck.coils
    }

    fn resolved(body: &str) -> Coils {
        resolved_by(body, &OneCoil::default())
    }

    fn errors(c: &Coils) -> Vec<&str> {
        c.messages
            .errors
            .iter()
            .map(|d| d.message.as_str())
            .collect()
    }

    #[test]
    fn each_coil_is_asked_once_and_missing_ones_are_kept() {
        let source = OneCoil::default();
        let body = ".board b\nl1 a 0 coil=tx\nl2 a 0 coil=TX\nl3 a 0 coil=rx\nl4 a 0 coil=rx";
        let c = resolved_by(body, &source);
        // Four lines, two names.
        assert_eq!(*source.0.borrow(), ["tx", "rx"]);
        assert_eq!(c.values["tx"], ("1e-6".to_owned(), "5e-1".to_owned()));
        assert_eq!(c.missing["rx"], "c");
        assert_eq!(c.messages.warnings.len(), 1);
        assert_eq!(c.messages.sum.as_deref(), Some("sum"));
    }

    #[test]
    fn a_board_line_in_a_subcircuit_or_twice_is_refused_before_reading() {
        let c = resolved(".subckt s a\n.board b\n.ends\n.board b");
        assert_eq!(
            errors(&c),
            [
                "E1489: .board: not inside a .subckt; one line for the whole netlist",
                "E1489: .board: only one .board line is supported"
            ]
        );
        assert_eq!(c.messages.sum, None);
    }
}
