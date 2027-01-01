// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Coils in the copper of a board as inductors (LoHuWiKa#178):
//! `.board "<file.kicad_pcb>" [config="<file>"] [parasitics=off|selected|full]
//! [coupling=off|on]` and `L<name> <n1> <n2> coil=<name>`. With
//! `parasitics=selected|full` also the resistance and inductance of the traces (LoHuWiKa#360),
//! with `coupling=on` the magnetic coupling of the coils (LoHuWiKa#362).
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
use crate::import::{is_ground, Diagnostic};
use crate::lexer::{path_argument, tokenize_line, Line, SourceLoc};
use crate::netlist::Deck;

/// A `.board` line. The paths are relative to the folder of its file, as in `.include`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardLine {
    pub board: PathBuf,
    /// `config=`; `None`: the config next to the board.
    pub config: Option<PathBuf>,
    pub parasitics: Traces,
    /// `coupling=on`: the coils have a mutual inductance (LoHuWiKa#362).
    pub coupling: bool,
    pub loc: SourceLoc,
}

/// `parasitics=`: the nets whose traces get their resistance and inductance (LoHuWiKa#360).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Traces {
    #[default]
    Off,
    /// The nets that the config of the board names.
    Selected,
    /// All nets that the netlist and the board have.
    Full,
}

/// What a netlist connects to a net, for [`CoilSource::traces`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetPins {
    /// Lower case.
    pub net: String,
    /// In the order of the netlist.
    pub pins: Vec<NetPin>,
}

/// A connection of an element outside of subcircuits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetPin {
    /// Name of the element, lower case.
    pub element: String,
    /// From 1.
    pub number: usize,
    /// Control input of E, G and S: no current.
    pub sense: bool,
}

/// The copper of one net between its parts.
#[derive(Clone, Debug, PartialEq)]
pub struct NetCopper {
    /// As in [`NetPins::net`].
    pub net: String,
    /// The first nodes: each a part with its elements. The first part keeps the node of the net.
    pub parts: Vec<(String, Vec<String>)>,
    /// Numbers from that of the last part on are junctions of the copper.
    pub branches: Vec<CopperBranch>,
}

/// Resistance in series with an inductance between two nodes of a [`NetCopper`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CopperBranch {
    pub a: usize,
    pub b: usize,
    pub ohms: f64,
    pub henries: f64,
}

/// Capacitance between two nodes: the name of the net and the number of the node as in
/// [`CopperBranch`], 0 for a net without an entry in [`Copper::nets`] (LoHuWiKa#361).
#[derive(Clone, Debug, PartialEq)]
pub struct CopperCapacitor {
    pub a: (String, usize),
    pub b: (String, usize),
    pub farads: f64,
}

/// The copper of the nets of a netlist. Nets without an entry in `nets` stay ideal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copper {
    pub nets: Vec<NetCopper>,
    pub capacitors: Vec<CopperCapacitor>,
    /// Every net with its values or the reason why it is ideal, for a person.
    pub table: String,
    pub warnings: Vec<String>,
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

    /// The copper between the parts on `nets`, for `parasitics=selected|full`. `coils`: the coils
    /// that the netlist uses.
    ///
    /// # Errors
    /// [`BoardError::Failed`]. A source without an own function has no values (E1488).
    fn traces(
        &self,
        _line: &BoardLine,
        _nets: &[NetPins],
        _coils: &[String],
    ) -> Result<Copper, BoardError> {
        Err(BoardError::Failed {
            code: "E1488".to_owned(),
            message: ".board: this command does not read traces".to_owned(),
        })
    }

    /// Mutual inductance in H of the coils `a` and `b` (lower case), for `coupling=on`. Its sign is that for
    /// currents from `from` to `to` in both.
    ///
    /// # Errors
    /// [`BoardError::Failed`]. A source without an own function has no values (E1488).
    fn mutual(&self, _line: &BoardLine, _a: &str, _b: &str) -> Result<f64, BoardError> {
        Err(BoardError::Failed {
            code: "E1488".to_owned(),
            message: ".board: this command does not read the coupling of coils".to_owned(),
        })
    }
}

/// A branch or a capacitor as an element of the flat netlist, its values as text that gives back
/// the same bits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Trace {
    /// `l` or `c`.
    pub kind: char,
    pub name: String,
    pub nodes: [String; 2],
    /// Henry or farad.
    pub value: String,
    /// Resistance in series with an inductance.
    pub ohms: Option<String>,
    pub loc: SourceLoc,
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
    /// Element outside of subcircuits and net: the node of its pad (LoHuWiKa#360).
    pads: BTreeMap<(String, String), String>,
    /// The other nodes of a net.
    others: BTreeMap<String, Vec<String>>,
    pub(crate) traces: Vec<Trace>,
    /// Place of the `.board` line with `coupling=on`.
    coupling: Option<SourceLoc>,
    /// Mutual inductance of two coils in H as text, the names in the order of `values`.
    mutual: BTreeMap<(String, String), String>,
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

/// A `.board` line as written: the paths, `parasitics=` and `coupling=`.
pub(crate) struct Written {
    pub board: String,
    pub config: Option<String>,
    pub parasitics: Traces,
    pub coupling: bool,
}

/// Text of E1489 for a line that is none of the known forms.
const FORM: &str = "E1489: .board: expected \"<file.kicad_pcb>\" [config=\"<file>\"] \
                    [parasitics=off|selected|full] [coupling=off|on]";

/// The parts of a `.board` line; `Err`: what is wrong with it.
pub(crate) fn written(line: &Line) -> Result<Written, String> {
    let form = || FORM.to_owned();
    let (board, mut rest) = path_argument(&line.orig);
    if board.is_empty() {
        return Err(form());
    }
    let (mut config, mut parasitics, mut coupling) = (None, None, None);
    while !rest.is_empty() {
        let (key, value) = rest.split_once('=').ok_or_else(form)?;
        let (value, more) = path_argument(&format!("= {}", value.trim_start()));
        match key.trim().to_ascii_lowercase().as_str() {
            "config" if config.is_none() && !value.is_empty() => config = Some(value),
            "parasitics" if parasitics.is_none() => {
                parasitics = Some(match value.to_ascii_lowercase().as_str() {
                    "off" => Traces::Off,
                    "selected" => Traces::Selected,
                    "full" => Traces::Full,
                    _ => {
                        return Err(format!(
                            "E1489: .board: parasitics={value}: expected parasitics=off, \
                             parasitics=selected or parasitics=full"
                        ))
                    }
                });
            }
            "coupling" if coupling.is_none() => {
                coupling = Some(match value.to_ascii_lowercase().as_str() {
                    "off" => false,
                    "on" => true,
                    _ => {
                        return Err(format!(
                            "E1489: .board: coupling={value}: expected coupling=off or coupling=on"
                        ))
                    }
                });
            }
            _ => return Err(form()),
        }
        rest = more;
    }
    Ok(Written {
        board,
        config,
        parasitics: parasitics.unwrap_or_default(),
        coupling: coupling.unwrap_or(false),
    })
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
            Some(".board") => {
                if let Err(text) = written(l) {
                    errors.push(Diagnostic::new(&l.loc, text));
                }
            }
            _ => {}
        }
    }
    if let Some(second) = deck.boards.get(1) {
        let text = "E1489: .board: only one .board line is supported";
        errors.push(Diagnostic::new(&second.loc, text));
    }
    if let (Some(board), true) = (deck.boards.first(), errors.is_empty()) {
        match source.check(board) {
            Ok(sum) => coils.messages.sum = Some(sum),
            Err(e) => errors.push(refused(board, e)),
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
                    Err(e) => {
                        coils.messages.errors.push(refused(board, e));
                        coils.missing.insert(name, String::new());
                    }
                }
            }
        }
    }
    let board = deck.boards.first().filter(|b| b.coupling);
    if let (Some(board), true) = (board, coils.messages.errors.is_empty()) {
        coils.coupling = Some(board.loc.clone());
        let names: Vec<String> = coils.values.keys().cloned().collect();
        for (k, a) in names.iter().enumerate() {
            for b in &names[k + 1..] {
                match source.mutual(board, a, b) {
                    Ok(m) => {
                        let key = (a.clone(), b.clone());
                        coils.mutual.insert(key, format!("{m:e}"));
                    }
                    Err(e) => coils.messages.errors.push(refused(board, e)),
                }
            }
        }
    }
    deck.coils = coils;
    let ready = deck.coils.messages.errors.is_empty();
    let board = deck.boards.first().filter(|b| b.parasitics != Traces::Off);
    if let (Some(board), true) = (board.cloned(), ready) {
        let used: Vec<String> = deck.coils.values.keys().cloned().collect();
        match source.traces(&board, &connections(deck), &used) {
            Ok(copper) => deck.coils.add_traces(&board, &copper),
            Err(e) => {
                let errors = &mut deck.coils.messages.errors;
                errors.push(refused(&board, e));
            }
        }
    }
}

/// The error of the import at the `.board` line `line`.
fn refused(line: &BoardLine, e: BoardError) -> Diagnostic {
    let text = match e {
        BoardError::Failed { code, message } => format!("{code}: {message}"),
        BoardError::NoCoil { config } => format!("E1483: no coils in {config}"),
    };
    Diagnostic::new(&line.loc, text)
}

/// The nets outside of subcircuits with what is connected to them, in the order of the netlist.
fn connections(deck: &Deck) -> Vec<NetPins> {
    let mut nets: Vec<NetPins> = Vec::new();
    let mut number: BTreeMap<String, usize> = BTreeMap::new();
    for (net, pin) in crate::netlist::connections(deck) {
        // Both are node 0.
        let net = if is_ground(&net) { "0".to_owned() } else { net };
        let k = *number.entry(net.clone()).or_insert_with(|| {
            nets.push(NetPins {
                net,
                pins: Vec::new(),
            });
            nets.len() - 1
        });
        nets[k].pins.push(pin);
    }
    nets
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
    /// Name (lower case) of the coil that has values.
    pub coil: Option<String>,
}

/// Smallest eigenvalue of the coupling factors, relative to 1, that is not rounding.
const DEFINITE: f64 = 1e-9;
/// Coupling factor below which a pair can be left out.
const WEAK: f64 = 1e-4;

/// The coupling factors of coils with the inductances `l` and the mutual inductances
/// `m[i * n + j]`: `(i, j, k)` with `i < j`. Pairs below 1e-4 are left out if the rest stays physical.
///
/// # Errors
/// The smallest eigenvalue in H of a matrix that is not positive definite.
fn factors(l: &[f64], m: &[f64]) -> Result<Vec<(usize, usize, f64)>, f64> {
    let n = l.len();
    let k = |i: usize, j: usize| m[i * n + j] / (l[i] * l[j]).sqrt();
    let lowest = |all: &[(usize, usize, f64)]| {
        let mut unit = vec![0.0; n * n];
        for i in 0..n {
            unit[i * n + i] = 1.0;
        }
        for &(i, j, k) in all {
            unit[i * n + j] = k;
            unit[j * n + i] = k;
        }
        smallest_eigenvalue(unit, n)
    };
    let pairs = (0..n).flat_map(|i| (i + 1..n).map(move |j| (i, j)));
    let all: Vec<_> = pairs.map(|(i, j)| (i, j, k(i, j))).collect();
    if lowest(&all) <= DEFINITE {
        let mut henries = m.to_vec();
        for i in 0..n {
            henries[i * n + i] = l[i];
        }
        return Err(smallest_eigenvalue(henries, n));
    }
    let strong: Vec<_> = all.iter().copied().filter(|p| p.2.abs() >= WEAK).collect();
    if lowest(&strong) > DEFINITE {
        return Ok(strong);
    }
    Ok(all)
}

/// Smallest eigenvalue of the symmetric matrix `a` with `n` rows, by the rotations of Jacobi.
fn smallest_eigenvalue(mut a: Vec<f64>, n: usize) -> f64 {
    for _ in 0..60 {
        let mut turned = false;
        for p in 0..n {
            for q in p + 1..n {
                let (off, x, y) = (a[p * n + q], a[p * n + p], a[q * n + q]);
                // As much as the rounding of the diagonal does not count.
                if off.abs() <= f64::EPSILON * (x.abs() * y.abs()).sqrt() * 0.5 {
                    continue;
                }
                turned = true;
                let theta = (y - x) / (2.0 * off);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for r in 0..n {
                    let (u, v) = (a[r * n + p], a[r * n + q]);
                    a[r * n + p] = c * u - s * v;
                    a[r * n + q] = s * u + c * v;
                }
                for r in 0..n {
                    let (u, v) = (a[p * n + r], a[q * n + r]);
                    a[p * n + r] = c * u - s * v;
                    a[q * n + r] = s * u + c * v;
                }
            }
        }
        if !turned {
            break;
        }
    }
    (0..n).map(|i| a[i * n + i]).fold(f64::INFINITY, f64::min)
}

/// An inductor of the netlist that is a coil of the board.
#[derive(Clone, Debug)]
pub(crate) struct Used {
    pub element: String,
    pub coil: String,
}

/// Coupling of two inductors of the netlist.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Coupled {
    pub inductors: [String; 2],
    /// As text that gives back the same bits.
    pub factor: String,
    pub loc: SourceLoc,
}

impl Coils {
    fn add_traces(&mut self, board: &BoardLine, copper: &Copper) {
        let text = |v: f64| format!("{v:e}");
        let name = |n: &NetCopper, k: usize| match n.parts.get(k) {
            _ if k == 0 => n.net.clone(),
            Some((part, _)) => format!("{}#{part}", n.net),
            None => format!("{}#{}", n.net, k + 1 - n.parts.len()),
        };
        for n in &copper.nets {
            let node = |k: usize| name(n, k);
            for (k, (_, elements)) in n.parts.iter().enumerate() {
                for e in elements {
                    self.pads.insert((e.clone(), n.net.clone()), node(k));
                }
            }
            let ends = n.branches.iter().flat_map(|b| [b.a, b.b]);
            let mut others: Vec<usize> = ends.filter(|k| *k > 0).collect();
            others.sort_unstable();
            others.dedup();
            let others = others.into_iter().map(node).collect();
            self.others.insert(n.net.clone(), others);
            for (k, b) in n.branches.iter().enumerate() {
                self.traces.push(Trace {
                    kind: 'l',
                    name: format!("l{}#{}", n.net, k + 1),
                    nodes: [node(b.a), node(b.b)],
                    value: text(b.henries),
                    ohms: Some(text(b.ohms)),
                    loc: board.loc.clone(),
                });
            }
        }
        let trees: BTreeMap<&str, _> = copper.nets.iter().map(|n| (n.net.as_str(), n)).collect();
        for (k, c) in copper.capacitors.iter().enumerate() {
            let node = |(net, k): &(String, usize)| {
                let tree = trees.get(net.as_str());
                tree.map_or_else(|| net.clone(), |n| name(n, *k))
            };
            self.traces.push(Trace {
                kind: 'c',
                // No name of a netlist.
                name: format!("c#{}", k + 1),
                nodes: [node(&c.a), node(&c.b)],
                value: text(c.farads),
                ohms: None,
                loc: board.loc.clone(),
            });
        }
        for w in &copper.warnings {
            self.messages.warnings.push(Diagnostic::new(&board.loc, w));
        }
        if !copper.table.is_empty() {
            let table = Diagnostic::new(&board.loc, &copper.table);
            self.messages.notices.push(table);
        }
    }

    /// The couplings of the inductors `used` with `coupling=on`. Problems go to `out`.
    pub(crate) fn couplings(&self, used: &[Used], out: &mut Messages) -> Vec<Coupled> {
        let Some(loc) = &self.coupling else {
            return Vec::new();
        };
        let number = |t: &String| parse_spice_number(t).unwrap_or(f64::NAN);
        let own = |c: &String| self.values.get(c).map_or(f64::NAN, |v| number(&v.0));
        let l: Vec<f64> = used.iter().map(|u| own(&u.coil)).collect();
        let mutual = |a: &String, b: &String| {
            if a == b {
                // The same copper twice.
                return own(a);
            }
            let key = (a.min(b).clone(), a.max(b).clone());
            self.mutual.get(&key).map_or(f64::NAN, number)
        };
        let pairs = used
            .iter()
            .flat_map(|a| used.iter().map(move |b| mutual(&a.coil, &b.coil)));
        let m: Vec<f64> = pairs.collect();
        // The reason is an error of the board already.
        if l.iter().chain(&m).any(|v| v.is_nan()) {
            return Vec::new();
        }
        match factors(&l, &m) {
            Ok(all) => {
                let of = |(i, j, k): (usize, usize, f64)| Coupled {
                    inductors: [used[i].element.clone(), used[j].element.clone()],
                    factor: format!("{k:e}"),
                    loc: loc.clone(),
                };
                all.into_iter().map(of).collect()
            }
            Err(x) => {
                let text = format!(
                    "E1552: coupling of the coils is not physical (smallest eigenvalue {} H)",
                    format_g6(x)
                );
                out.errors.push(Diagnostic::new(loc, text));
                Vec::new()
            }
        }
    }

    /// Node of the pad of `element` on `net`, both outside of subcircuits.
    pub(crate) fn pad(&self, element: &str, net: String) -> String {
        if self.pads.is_empty() {
            return net;
        }
        let key = if is_ground(&net) { "0" } else { &net };
        let node = self.pads.get(&(element.to_owned(), key.to_owned()));
        node.cloned().unwrap_or(net)
    }

    /// The nodes of `net` besides its own.
    pub(crate) fn others(&self, net: &str) -> &[String] {
        self.others.get(net).map_or(&[], Vec::as_slice)
    }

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
            coil: None,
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
        done.coil = Some(key);
        let typed = !done.args.is_empty() && done.args.get(1).map(String::as_str) != Some("=");
        if typed {
            let nano = parse_spice_number(henries).unwrap_or(0.0) * 1e9;
            let kept = if self.coupling.is_some() {
                "; its coupling factors stay those of the coil"
            } else {
                ""
            };
            let text = format!(
                "{element}: typed inductance used instead of coil '{name}' ({} nH){kept}",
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
        let paths = |l: &Line| written(l).map(|w| (w.board, w.config));
        let some = |b: &str, c: Option<&str>| Ok((b.to_owned(), c.map(str::to_owned)));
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
            assert_eq!(paths(&line(bad)), Err(FORM.to_owned()), "{bad}");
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

    /// Matrix with the coupling factor `k` between all coils of 1 uH, 4 uH, 9 uH and so on.
    fn coils(n: usize, k: f64) -> (Vec<f64>, Vec<f64>) {
        let l: Vec<f64> = (1..=n).map(|i| (i * i) as f64 * 1e-6).collect();
        let m = (0..n * n).map(|p| k * (l[p / n] * l[p % n]).sqrt());
        let m = m.collect();
        (l, m)
    }

    #[test]
    fn eigenvalues_of_known_matrices() {
        // 1 - k once and 1 + (n - 1) k for equal factors.
        for (n, k) in [(1, 0.0_f64), (2, 0.5), (2, -0.5), (5, 0.9), (4, -0.2)] {
            let mut a = vec![k; n * n];
            for i in 0..n {
                a[i * n + i] = 1.0;
            }
            let want = if n == 1 {
                1.0
            } else {
                (1.0 - k).min(1.0 + (n - 1) as f64 * k)
            };
            let got = smallest_eigenvalue(a, n);
            assert!((got - want).abs() < 1e-14, "{n} {k}: {got}, not {want}");
        }
        // [[2, 1], [1, 5]] uH.
        let got = smallest_eigenvalue(vec![2e-6, 1e-6, 1e-6, 5e-6], 2);
        assert!((got / ((7.0 - 13.0_f64.sqrt()) / 2.0 * 1e-6) - 1.0).abs() < 1e-14);
    }

    /// LoHuWiKa#362 C8: factors that no real coils have.
    #[test]
    fn t362_c8_a_factor_above_one_is_refused() {
        let (l, m) = coils(2, 1.2);
        let x = factors(&l, &m).expect_err("k = 1.2");
        // [[1, 2.4], [2.4, 4]] uH.
        let want = (5.0 - (9.0_f64 + 4.0 * 2.4 * 2.4).sqrt()) / 2.0 * 1e-6;
        assert!((x / want - 1.0).abs() < 1e-12, "{x}");
        // Every pair alone is possible, all three are not.
        let (l, m) = coils(3, -0.6);
        assert!(factors(&l, &m).is_err());
        let (l, m) = coils(3, -0.4);
        assert_eq!(factors(&l, &m).expect("possible").len(), 3);
        assert!(factors(&coils(2, 1.0).0, &coils(2, 1.0).1).is_err());
    }

    /// LoHuWiKa#362 R4: weak pairs go only if the rest stays physical.
    #[test]
    fn t362_weak_pairs_are_left_out_only_when_possible() {
        let (l, mut m) = coils(3, 0.5);
        let mut set = |i: usize, j: usize, k: f64| {
            let v = k * (l[i] * l[j]).sqrt();
            (m[i * 3 + j], m[j * 3 + i]) = (v, v);
        };
        set(0, 2, 9e-5);
        let kept = factors(&l, &m).expect("possible");
        let names: Vec<_> = kept.iter().map(|p| (p.0, p.1)).collect();
        assert_eq!(names, [(0, 1), (1, 2)]);
        // a = b = sqrt(1/2) alone has the eigenvalue 0; the weak pair makes it positive.
        let mut set = |i: usize, j: usize, k: f64| {
            let v = k * (l[i] * l[j]).sqrt();
            (m[i * 3 + j], m[j * 3 + i]) = (v, v);
        };
        let half = 0.5_f64.sqrt();
        set(0, 1, half);
        set(1, 2, half);
        set(0, 2, 9e-5);
        let kept = factors(&l, &m).expect("possible");
        assert_eq!(kept.len(), 3);
    }
}
