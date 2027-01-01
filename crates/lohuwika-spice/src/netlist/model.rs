// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Data types of the netlist reader and flattener.

use std::collections::BTreeMap;
use std::fmt;

use lohuwika_core::sim::circuit::Limits;

use crate::board::{BoardLine, Coils, Messages};
use crate::expr::ExprPtr;
pub use crate::lexer::{Line, SourceLoc};
use crate::pins::Pins;

/// Kind of a report entry.
///
/// - `Unsupported`: not supported; a strict run must stop.
/// - `Approximation`: mapped with a simplification.
/// - `Ignored`: no effect.
/// - `Note`: information.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReportKind {
    /// Not supported.
    Unsupported,
    /// Mapped with a simplification.
    Approximation,
    /// No effect.
    Ignored,
    /// Information.
    Note,
}

impl ReportKind {
    /// Text used in reports (`unsupported`, `approximation`, `ignored`, `note`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Approximation => "approximation",
            Self::Ignored => "ignored",
            Self::Note => "note",
        }
    }
}

impl fmt::Display for ReportKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One entry of the import report (file and line, element, affected feature, reason).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportItem {
    /// File of the entry.
    pub file: String,
    /// 1-based line (0 when not on a line).
    pub line: usize,
    /// Element or directive name (flattened when known).
    pub element: String,
    /// What is affected, for example `K`, `function foo` or `.func`.
    pub feature: String,
    /// Kind of entry.
    pub kind: ReportKind,
    /// Explanation.
    pub reason: String,
}

/// Options for reading.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadOptions {
    /// Placeholders `@NAME@` in include paths: key without `@` (matched case-insensitively)
    /// and value, for example `("LIB", "/path/to/models")`.
    pub path_vars: BTreeMap<String, String>,
    /// Maximum include nesting.
    pub max_include_depth: usize,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            path_vars: BTreeMap::new(),
            max_include_depth: 20,
        }
    }
}

/// Options for flattening.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlattenOptions {
    /// Maximum subcircuit nesting.
    pub max_depth: usize,
}

impl Default for FlattenOptions {
    fn default() -> Self {
        Self { max_depth: 50 }
    }
}

/// Result of reading: logical lines of the deck, title and problems found while reading.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Deck {
    /// Title (first line of the top file).
    pub title: String,
    /// Logical lines, includes expanded in place; `.end` stops reading.
    pub lines: Vec<Line>,
    /// Lines between `.control` and `.endc` (lower case).
    pub control: Vec<Line>,
    /// All files read, top file first.
    pub files: Vec<String>,
    /// Missing files, unknown `.lib` sections and similar problems.
    pub report: Vec<ReportItem>,
    /// `.board` lines (LoHuWiKa#178).
    pub boards: Vec<BoardLine>,
    /// Values of the coils of the board, see [`resolve`](crate::board::resolve).
    pub coils: Coils,
}

/// Model after evaluating its parameters in the scope of its definition.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatModel {
    /// Flattened key (global: `name`; local: `<path>:<name>`).
    pub name: String,
    /// Model type (`d`, `npn`, `nmos`, ...).
    pub model_type: String,
    /// Parameters, keys lower case; flags have the value 1.
    pub params: Vec<(String, f64)>,
    /// Location of the `.model` line.
    pub loc: SourceLoc,
}

/// Element after flattening.
#[derive(Clone, Debug, PartialEq)]
pub struct FlatElement {
    /// Lower-case element letter (`r`, `v`, `b`, ...).
    pub kind: char,
    /// ngspice name: `r1` at top level, `r.xk6.r01` inside instances.
    pub name: String,
    /// Instance path (`xk6`, `xu3a.x1`); empty at top level.
    pub path: String,
    /// Name inside its subcircuit (`r01`).
    pub local_name: String,
    /// Flattened node names.
    pub nodes: Vec<String>,
    /// Per node the pin of the instance around the element that it is written as, a number in
    /// [`FlatNetlist::pins`] (LoHuWiKa#219).
    pub pins: Vec<Option<usize>>,
    /// Key into [`FlatNetlist::models`] (D, Q, M, S, W, J); empty when none.
    pub model: String,
    /// Flattened device names (F, H controlling sources; K inductors; W controlling source).
    pub refs: Vec<String>,
    /// Remaining tokens after nodes, model and refs; `{...}` and `'...'` replaced by numbers.
    pub args: Vec<String>,
    /// Form of a B/E/G/F/H value: `v`, `i`, `cur`, `value`, `vol`; empty otherwise.
    pub expr_key: String,
    /// Original expression text (lower case).
    pub expr_text: String,
    /// Resolved and folded expression with flattened names, `None` when it has an error.
    pub expr: Option<ExprPtr>,
    /// Resistance in series with an inductor, from `coil=` (LoHuWiKa#178).
    pub series_ohms: Option<f64>,
    /// A trace of the board, from `parasitics=` (LoHuWiKa#360): no part, so without tolerance
    /// and without faults.
    pub trace: bool,
    /// Location of the element line.
    pub loc: SourceLoc,
}

/// Parameter given on the card of a part instance.
#[derive(Clone, Debug, PartialEq)]
pub struct CardParam {
    /// Lower-case name.
    pub name: String,
    /// Text of the value.
    pub text: String,
    /// Value as a number (SPICE number or `{expression}`), else why it is none.
    pub value: Result<f64, String>,
}

/// `X` card of a library part (LoHuWiKa#010), see [`flatten_with_parts`](super::flatten_with_parts).
#[derive(Clone, Debug, PartialEq)]
pub struct PartCard {
    /// Flattened instance name (`x1`, `xk6.x1`).
    pub name: String,
    /// Part id (lower case).
    pub part: String,
    /// Flattened node names in card order.
    pub nodes: Vec<String>,
    /// As [`FlatElement::pins`].
    pub pins: Vec<Option<usize>>,
    /// Parameters in card order.
    pub params: Vec<CardParam>,
    /// `+feature` (true) and `-feature` (false) in card order.
    pub features: Vec<(String, bool)>,
    /// Location of the card.
    pub loc: SourceLoc,
}

/// Top-level directive (`.tran`, `.options`, `.ic`, `.save`, ...).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Directive {
    /// Directive name, for example `.tran`.
    pub name: String,
    /// Tokens of the line (braced expressions replaced by values).
    pub tokens: Vec<String>,
    /// Lower-case text of the line.
    pub text: String,
    /// Location.
    pub loc: SourceLoc,
}

/// Flattened netlist: the intermediate form between the reader and a circuit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FlatNetlist {
    /// Title of the deck.
    pub title: String,
    /// Elements in expansion order.
    pub elements: Vec<FlatElement>,
    /// Models by flattened key.
    pub models: BTreeMap<String, FlatModel>,
    /// Top-level directives in file order.
    pub directives: Vec<Directive>,
    /// Lines of the control block.
    pub control: Vec<Line>,
    /// Values of the global `.param` definitions.
    pub global_params: BTreeMap<String, f64>,
    /// Files read.
    pub files: Vec<String>,
    /// Report entries.
    pub report: Vec<ReportItem>,
    /// Library parts; only filled by [`flatten_with_parts`](super::flatten_with_parts).
    pub parts: Vec<PartCard>,
    /// Pins of the subcircuit instances (LoHuWiKa#219).
    pub pins: Pins,
    /// Messages about `.board` and `coil=` (LoHuWiKa#178).
    pub board: Messages,
    /// Circuit temperature in degC, from [`flatten_at`](crate::netlist::flatten_at) or
    /// `.temp` (LoHuWiKa#218); `None`: 27.
    pub temperature: Option<f64>,
}

impl FlatNetlist {
    /// Number of elements per letter after flattening.
    ///
    /// ```
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    /// let deck = read_spice_text("t\nR1 a 0 1\nR2 a 0 2\nC1 a 0 1n\n", ".", "x", &ReadOptions::default());
    /// let n = flatten(&deck, &FlattenOptions::default());
    /// assert_eq!(n.count_by_type()[&'r'], 2);
    /// ```
    pub fn count_by_type(&self) -> BTreeMap<char, usize> {
        let mut r = BTreeMap::new();
        for e in &self.elements {
            *r.entry(e.kind).or_insert(0) += 1;
        }
        r
    }

    /// Report entries of kind [`ReportKind::Unsupported`].
    pub fn missing(&self) -> Vec<&ReportItem> {
        self.report
            .iter()
            .filter(|r| r.kind == ReportKind::Unsupported)
            .collect()
    }

    /// Element by flattened name.
    pub fn find(&self, name: &str) -> Option<&FlatElement> {
        self.elements.iter().find(|e| e.name == name)
    }
}

/// Element letters that take limits.
const RATED: [char; 8] = ['r', 'c', 'l', 'd', 'q', 'm', 'v', 'i'];

/// Arguments without the limits, and the limits as `(key, value)`.
type SplitArgs = (Vec<String>, Vec<(String, String)>);

/// Arguments of `e` without its limits, and the limits as `(key, value)` (LoHuWiKa#070):
/// `vmax`, `imax`, `pmax`, `pavg` as `key = value` after the value of the element. `None`:
/// no limits, or an element type that takes none.
pub(crate) fn split_ratings(e: &FlatElement) -> Option<SplitArgs> {
    if !RATED.contains(&e.kind) {
        return None;
    }
    // R, C, L, V and I start with their value.
    let first = usize::from(!matches!(e.kind, 'd' | 'q' | 'm'));
    let mut rest = Vec::new();
    let mut given = Vec::new();
    let mut k = 0;
    while k < e.args.len() {
        match &e.args[k..] {
            [key, eq, value, ..]
                if k >= first && eq == "=" && Limits::KEYS.contains(&key.as_str()) =>
            {
                given.push((key.clone(), value.clone()));
                k += 3;
            }
            _ => {
                rest.push(e.args[k].clone());
                k += 1;
            }
        }
    }
    (!given.is_empty()).then_some((rest, given))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn element(kind: char, args: &[&str]) -> FlatElement {
        FlatElement {
            kind,
            name: String::new(),
            path: String::new(),
            local_name: String::new(),
            nodes: Vec::new(),
            pins: Vec::new(),
            model: String::new(),
            refs: Vec::new(),
            args: args.iter().map(|a| (*a).to_owned()).collect(),
            expr_key: String::new(),
            expr_text: String::new(),
            expr: None,
            series_ohms: None,
            trace: false,
            loc: SourceLoc::default(),
        }
    }

    fn split(kind: char, args: &[&str]) -> Option<(String, String)> {
        split_ratings(&element(kind, args)).map(|(rest, given)| {
            let given: Vec<String> = given.iter().map(|(k, v)| format!("{k}={v}")).collect();
            (rest.join(" "), given.join(" "))
        })
    }

    #[test]
    fn limits_are_taken_out_of_the_arguments() {
        let got = split('r', &["1k", "vmax", "=", "50", "tc", "pmax", "=", "1"]);
        let want = ("1k tc".to_owned(), "vmax=50 pmax=1".to_owned());
        assert_eq!(got, Some(want));
        // A diode has no value before its limits.
        let got = split('d', &["imax", "=", "2"]);
        assert_eq!(got, Some((String::new(), "imax=2".to_owned())));
    }

    #[test]
    fn a_limit_needs_a_known_key_a_value_and_a_rated_element() {
        for (kind, args) in [
            // The first argument of a resistor is its value.
            ('r', &["vmax", "=", "1"][..]),
            ('r', &["1k", "vmax", "="][..]),
            ('r', &["1k", "tc1", "=", "1"][..]),
            ('r', &["1k"][..]),
            ('b', &["1", "vmax", "=", "1"][..]),
        ] {
            assert_eq!(split(kind, args), None, "{kind} {args:?}");
        }
    }
}
