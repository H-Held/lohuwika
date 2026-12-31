// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! First pass over a deck: `.subckt`, `.model`, `.param` and the element lines of every
//! scope. Scopes form an arena (`Definitions::scopes`, top level is index 0) with parent
//! indices instead of the C++ parent pointers.

use std::collections::BTreeMap;

use super::model::{Deck, ReportItem, ReportKind};
use crate::expr::parse_spice_number;
use crate::lexer::{is_c_space, split_assignments, trim, Line, SourceLoc};

/// Whitespace-separated words of `s`.
pub(crate) fn words(s: &str) -> Vec<&str> {
    s.split(is_c_space).filter(|w| !w.is_empty()).collect()
}

/// Byte offset in `s` after skipping `n` whitespace-separated words.
pub(crate) fn skip_words(s: &str, n: usize) -> usize {
    let b = s.as_bytes();
    let mut i = 0;
    for _ in 0..n {
        while i < b.len() && is_c_space(b[i] as char) {
            i += 1;
        }
        while i < b.len() && !is_c_space(b[i] as char) {
            i += 1;
        }
    }
    i
}

/// Byte offset of the first top-level assignment `ident=` or `params:` in `s`.
pub(crate) fn first_assignment(s: &str) -> Option<usize> {
    let b = s.as_bytes();
    let mut best = s.find("params:");
    let mut depth: i32 = 0;
    for i in 0..b.len() {
        let c = b[i];
        if c == b'(' || c == b'{' {
            depth += 1;
        } else if (c == b')' || c == b'}') && depth > 0 {
            depth -= 1;
        }
        if depth != 0 || !(i == 0 || is_c_space(b[i - 1] as char)) {
            continue;
        }
        if !(c.is_ascii_alphabetic() || c == b'_') {
            continue;
        }
        let mut j = i;
        while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') {
            j += 1;
        }
        while j < b.len() && is_c_space(b[j] as char) {
            j += 1;
        }
        if j < b.len() && b[j] == b'=' && (j + 1 >= b.len() || b[j + 1] != b'=') {
            if best.map_or(true, |x| i < x) {
                best = Some(i);
            }
            break;
        }
    }
    best
}

/// Model definition (`.model`) before parameter evaluation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelDef {
    /// Model name (case as written, lower case in the deck text).
    pub name: String,
    /// Model type: `d`, `npn`, `pnp`, `nmos`, `pmos`, `vdmos`, `sw`, ...
    pub model_type: String,
    /// Raw parameter values; flags have the value `1`.
    pub params: Vec<(String, String)>,
    /// Location.
    pub loc: SourceLoc,
}

/// Subcircuit definition.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubcktDef {
    /// Subcircuit name.
    pub name: String,
    /// Port names in order.
    pub ports: Vec<String>,
    /// `params:` defaults in order.
    pub defaults: Vec<(String, String)>,
    /// Location of the `.subckt` line.
    pub loc: SourceLoc,
    /// Index of the body scope in [`Definitions::scopes`].
    pub body: usize,
}

/// One scope: the top level or the body of a subcircuit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    /// Lexically enclosing scope (`None` at top level).
    pub parent: Option<usize>,
    /// Subcircuits defined here, by name (index into [`Definitions::subckts`]).
    pub subckts: BTreeMap<String, usize>,
    /// Models defined here, by name.
    pub models: BTreeMap<String, ModelDef>,
    /// `.param` assignments in order.
    pub params: Vec<(String, String)>,
    /// Location of each `.param` assignment.
    pub param_locs: Vec<SourceLoc>,
    /// Element lines in order.
    pub elements: Vec<Line>,
    /// Other dot lines in order.
    pub directives: Vec<Line>,
}

/// Definitions of a deck: scope arena and subcircuit table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Definitions {
    /// Scopes; index 0 is the top level.
    pub scopes: Vec<Scope>,
    /// Subcircuit definitions (including ones later overridden by name).
    pub subckts: Vec<SubcktDef>,
}

/// Parse a `.model` line. Returns the error text on syntax problems.
fn parse_model(l: &Line) -> Result<ModelDef, String> {
    let i = skip_words(&l.text, 1);
    let rest = trim(&l.text[i..]);
    let k = rest.find(is_c_space).unwrap_or(rest.len());
    let name = rest[..k].to_owned();
    let mut tail = trim(&rest[k..]);
    let t = tail
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(tail.len());
    let model_type = tail[..t].to_owned();
    tail = trim(&tail[t..]);
    if name.is_empty() || model_type.is_empty() {
        return Err("model name or type missing".to_owned());
    }
    let mut body = tail;
    if tail.starts_with('(') {
        if !tail.ends_with(')') {
            return Err("missing ')' in .model".to_owned());
        }
        body = trim(&tail[1..tail.len() - 1]);
    }
    let (pairs, _) = split_assignments(body);
    let mut params: Vec<(String, String)> = Vec::new();
    // Flags (nchan, pchan, ...) before the first assignment or after a value.
    let first = first_assignment(body).unwrap_or(body.len());
    for w in words(&body[..first]) {
        params.push((w.to_owned(), "1".to_owned()));
    }
    for (key, value) in pairs {
        let ws = words(&value);
        if ws.len() > 1 && parse_spice_number(ws[0]).is_some() {
            params.push((key, ws[0].to_owned()));
            for w in &ws[1..] {
                params.push(((*w).to_owned(), "1".to_owned()));
            }
        } else {
            params.push((key, value));
        }
    }
    Ok(ModelDef {
        name,
        model_type,
        params,
        loc: l.loc.clone(),
    })
}

/// Collect the definitions of a deck (first pass). Syntax problems are added to `report`.
///
/// ```
/// use lohuwika_spice::netlist::{collect_definitions, read_spice_text, ReadOptions};
/// let deck = read_spice_text("t\n.subckt S a b\nR1 a b 1\n.ends\nX1 p q S\n", ".", "x.cir",
///                            &ReadOptions::default());
/// let mut report = Vec::new();
/// let defs = collect_definitions(&deck, &mut report);
/// assert!(report.is_empty());
/// assert_eq!(defs.subckts[0].ports, vec!["a", "b"]);
/// assert_eq!(defs.scopes[0].elements.len(), 1);
/// ```
pub fn collect_definitions(deck: &Deck, report: &mut Vec<ReportItem>) -> Definitions {
    let mut defs = Definitions {
        scopes: vec![Scope::default()],
        subckts: Vec::new(),
    };
    let mut stack: Vec<usize> = vec![0];
    let mut open: Vec<usize> = Vec::new(); // subcircuits not yet closed (subckt indices)
    let mut note =
        |loc: &SourceLoc, element: &str, feature: String, kind: ReportKind, reason: String| {
            report.push(ReportItem {
                file: loc.file.clone(),
                line: loc.line,
                element: element.to_owned(),
                feature,
                kind,
                reason,
            });
        };
    for l in &deck.lines {
        let w = words(&l.text);
        let Some(&cmd) = w.first() else {
            continue;
        };
        let cur = *stack.last().unwrap_or(&0);
        if !cmd.starts_with('.') {
            defs.scopes[cur].elements.push(l.clone());
            continue;
        }
        match cmd {
            ".subckt" => {
                let body_start = skip_words(&l.text, 1);
                let rest = &l.text[body_start..];
                let a = first_assignment(rest);
                let names = words(&rest[..a.unwrap_or(rest.len())]);
                let Some(&name) = names.first() else {
                    note(
                        &l.loc,
                        "",
                        ".subckt".to_owned(),
                        ReportKind::Unsupported,
                        "subcircuit name missing".to_owned(),
                    );
                    continue;
                };
                let body = defs.scopes.len();
                defs.scopes.push(Scope {
                    parent: Some(cur),
                    ..Scope::default()
                });
                let mut def = SubcktDef {
                    name: name.to_owned(),
                    ports: names[1..].iter().map(|s| (*s).to_owned()).collect(),
                    defaults: Vec::new(),
                    loc: l.loc.clone(),
                    body,
                };
                if let Some(a) = a {
                    let tail = rest[a..].strip_prefix("params:").unwrap_or(&rest[a..]);
                    let (pairs, ok) = split_assignments(tail);
                    def.defaults = pairs;
                    if !ok {
                        note(
                            &l.loc,
                            &def.name,
                            ".subckt params".to_owned(),
                            ReportKind::Unsupported,
                            format!("unreadable parameter list: {tail}"),
                        );
                    }
                }
                if defs.scopes[cur].subckts.contains_key(&def.name) {
                    note(
                        &l.loc,
                        &def.name,
                        format!(".subckt {}", def.name),
                        ReportKind::Note,
                        "subcircuit defined twice, the last definition applies".to_owned(),
                    );
                }
                let id = defs.subckts.len();
                defs.scopes[cur].subckts.insert(def.name.clone(), id);
                defs.subckts.push(def);
                open.push(id);
                stack.push(body);
            }
            ".ends" => {
                let Some(&id) = open.last() else {
                    note(
                        &l.loc,
                        "",
                        ".ends".to_owned(),
                        ReportKind::Unsupported,
                        ".ends without .subckt".to_owned(),
                    );
                    continue;
                };
                let def_name = defs.subckts[id].name.clone();
                if let Some(&given) = w.get(1) {
                    if given != def_name {
                        note(
                            &l.loc,
                            &def_name,
                            format!(".ends {given}"),
                            ReportKind::Note,
                            format!("name does not match .subckt {def_name}"),
                        );
                    }
                }
                open.pop();
                stack.pop();
            }
            ".model" => match parse_model(l) {
                Err(err) => note(
                    &l.loc,
                    "",
                    ".model".to_owned(),
                    ReportKind::Unsupported,
                    err,
                ),
                Ok(m) => {
                    if let Some(old) = defs.scopes[cur].models.get(&m.name) {
                        note(
                            &l.loc,
                            &m.name,
                            format!(".model {}", m.name),
                            ReportKind::Note,
                            format!(
                                "duplicate model name ({}:{}), the last definition applies",
                                old.loc.file, old.loc.line
                            ),
                        );
                    }
                    defs.scopes[cur].models.insert(m.name.clone(), m);
                }
            },
            ".param" => {
                let (ps, ok) = split_assignments(&l.text[skip_words(&l.text, 1)..]);
                if !ok || ps.is_empty() {
                    note(
                        &l.loc,
                        "",
                        ".param".to_owned(),
                        ReportKind::Unsupported,
                        "unreadable parameter line".to_owned(),
                    );
                }
                for p in ps {
                    defs.scopes[cur].params.push(p);
                    defs.scopes[cur].param_locs.push(l.loc.clone());
                }
            }
            ".func" | ".global" | ".csparam" => {
                note(
                    &l.loc,
                    "",
                    cmd.to_owned(),
                    ReportKind::Unsupported,
                    "directive not supported".to_owned(),
                );
            }
            _ => defs.scopes[cur].directives.push(l.clone()),
        }
    }
    for &id in &open {
        let d = &defs.subckts[id];
        note(
            &d.loc,
            &d.name,
            format!(".subckt {}", d.name),
            ReportKind::Unsupported,
            ".ends missing".to_owned(),
        );
    }
    defs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model(text: &str) -> Result<ModelDef, String> {
        parse_model(&Line {
            text: text.to_owned(),
            ..Line::default()
        })
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|&(k, v)| (k.to_owned(), v.to_owned()))
            .collect()
    }

    #[test]
    fn skip_words_stops_behind_the_word_or_at_the_end() {
        assert_eq!(skip_words("  ab  cd ef", 0), 0);
        assert_eq!(skip_words("  ab  cd ef", 2), 8);
        assert_eq!(skip_words("ab", 5), 2);
    }

    #[test]
    fn the_first_assignment_is_at_the_top_level() {
        for (text, at) in [
            ("a b x=1", 4),
            ("a x = 1", 2),
            ("a ( b=1) c=2", 9),
            ("a { b=1} c=2", 9),
            ("a {b=1} params: c=2", 8),
        ] {
            assert_eq!(first_assignment(text), Some(at), "{text}");
        }
    }

    #[test]
    fn a_comparison_or_a_name_inside_parentheses_is_no_assignment() {
        for text in ["a == b", "( x=1)", "{ x=1}", "a 1x=2", "a b"] {
            assert_eq!(first_assignment(text), None, "{text}");
        }
    }

    #[test]
    fn a_model_takes_flags_and_values_with_or_without_parentheses() {
        for text in [
            ".model m1 nmos (nchan vto=2 pchan kp=1)",
            ".model m1 nmos nchan vto=2 pchan kp=1",
            ".model m1 nmos(nchan vto=2 pchan kp=1)",
        ] {
            let m = model(text).expect("parses");
            assert_eq!((m.name.as_str(), m.model_type.as_str()), ("m1", "nmos"));
            // A word after a number is a flag of its own.
            assert_eq!(
                m.params,
                pairs(&[("nchan", "1"), ("vto", "2"), ("pchan", "1"), ("kp", "1")]),
                "{text}"
            );
        }
    }

    #[test]
    fn words_after_an_expression_stay_in_the_value() {
        let m = model(".model d1 d is={a b} n=x y").expect("parses");
        // Only a number lets the following words become flags.
        assert_eq!(m.params, pairs(&[("is", "{a b}"), ("n", "x y")]));
    }

    #[test]
    fn a_model_needs_a_name_a_type_and_a_closed_parenthesis() {
        for (text, want) in [
            (".model", "model name or type missing"),
            (".model m1", "model name or type missing"),
            (".model m1 (is=1)", "model name or type missing"),
            (".model m1 d (is=1", "missing ')' in .model"),
        ] {
            assert_eq!(model(text), Err(want.to_owned()), "{text}");
        }
    }
}
