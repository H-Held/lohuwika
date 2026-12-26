// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! S-expression reader for KiCad files (boards, schematics). Own reader, no KiCad code (licence,
//! build size). Moved here from `lohuwika-layout` for the schematic import (LoHuWiKa#242).
//!
//! ```
//! let sx = lohuwika_sexpr::parse("(at 1.27 -2.54 90)").expect("list");
//! assert_eq!(sx.head(), Some("at"));
//! assert_eq!(sx.num(2), Some(90.0));
//! ```

/// One node: a list, a bare atom (`F.Cu`, `12.5`, `smd`) or a quoted string.
#[derive(Clone, Debug, PartialEq)]
pub enum Sx {
    List(Vec<Sx>),
    Atom(String),
    Str(String),
}

impl Sx {
    /// Elements of a list; empty for atoms and strings.
    pub fn items(&self) -> &[Sx] {
        match self {
            Sx::List(v) => v,
            _ => &[],
        }
    }

    /// Text of an atom or string.
    pub fn text(&self) -> Option<&str> {
        match self {
            Sx::Atom(s) | Sx::Str(s) => Some(s),
            Sx::List(_) => None,
        }
    }

    /// First element of a list if it is an atom: `segment` in `(segment ...)`.
    pub fn head(&self) -> Option<&str> {
        match self.items().first() {
            Some(Sx::Atom(a)) => Some(a),
            _ => None,
        }
    }

    /// Element `i` after the head.
    pub fn arg(&self, i: usize) -> Option<&Sx> {
        self.items().get(i + 1)
    }

    /// Element `i` after the head as number.
    pub fn num(&self, i: usize) -> Option<f64> {
        self.arg(i)?
            .text()?
            .parse()
            .ok()
            .filter(|v: &f64| v.is_finite())
    }

    /// Element `i` after the head as text.
    pub fn str_arg(&self, i: usize) -> Option<&str> {
        self.arg(i)?.text()
    }

    /// Sub-lists with head `name`.
    pub fn children<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Sx> + 'a {
        self.items().iter().filter(move |c| c.head() == Some(name))
    }

    /// First sub-list with head `name`.
    pub fn child(&self, name: &str) -> Option<&Sx> {
        self.items().iter().find(|c| c.head() == Some(name))
    }

    /// Whether the list contains the bare atom `word` (e.g. `locked`, `blind`).
    pub fn has_atom(&self, word: &str) -> bool {
        self.items()
            .iter()
            .skip(1)
            .any(|c| matches!(c, Sx::Atom(a) if a == word))
    }

    /// `(name x y ...)` child as a point.
    pub fn point(&self, name: &str) -> Option<(f64, f64)> {
        let c = self.child(name)?;
        Some((c.num(0)?, c.num(1)?))
    }
}

/// Parse one top-level expression. Error text names the 1-based line.
pub fn parse(text: &str) -> Result<Sx, String> {
    let mut stack: Vec<Vec<Sx>> = Vec::new();
    let mut done: Option<Sx> = None;
    let mut line = 1usize;
    let mut chars = text.char_indices().peekable();
    while let Some((pos, c)) = chars.next() {
        match c {
            '\n' => line += 1,
            c if c.is_whitespace() => {}
            '(' => {
                if done.is_some() {
                    return Err(format!("line {line}: text after the end of the file"));
                }
                stack.push(Vec::new());
            }
            ')' => {
                let list = stack
                    .pop()
                    .ok_or_else(|| format!("line {line}: unexpected ')'"))?;
                match stack.last_mut() {
                    Some(parent) => parent.push(Sx::List(list)),
                    None => done = Some(Sx::List(list)),
                }
            }
            '"' => {
                let mut s = String::new();
                let mut closed = false;
                while let Some((_, d)) = chars.next() {
                    match d {
                        '"' => {
                            closed = true;
                            break;
                        }
                        '\\' => match chars.next() {
                            Some((_, 'n')) => s.push('\n'),
                            Some((_, 't')) => s.push('\t'),
                            Some((_, 'r')) => s.push('\r'),
                            Some((_, e)) => {
                                if e == '\n' {
                                    line += 1;
                                }
                                s.push(e);
                            }
                            None => break,
                        },
                        '\n' => {
                            line += 1;
                            s.push('\n');
                        }
                        d => s.push(d),
                    }
                }
                if !closed {
                    return Err(format!("line {line}: string not closed"));
                }
                push_leaf(&mut stack, Sx::Str(s), line)?;
            }
            _ => {
                let mut end = pos + c.len_utf8();
                while let Some(&(p, d)) = chars.peek() {
                    if d.is_whitespace() || d == '(' || d == ')' || d == '"' {
                        break;
                    }
                    end = p + d.len_utf8();
                    chars.next();
                }
                let atom = text[pos..end].to_owned();
                push_leaf(&mut stack, Sx::Atom(atom), line)?;
            }
        }
    }
    if !stack.is_empty() {
        return Err(format!("line {line}: {} list(s) not closed", stack.len()));
    }
    done.ok_or_else(|| "empty file".to_owned())
}

fn push_leaf(stack: &mut [Vec<Sx>], leaf: Sx, line: usize) -> Result<(), String> {
    match stack.last_mut() {
        Some(list) => {
            list.push(leaf);
            Ok(())
        }
        None => Err(format!("line {line}: text outside of a list")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_atoms_strings_and_escapes() {
        let sx = parse("(pad \"1\" smd (at -0.825 0 90) (net \"A \\\"B\\\"\\n\"))")
            .unwrap_or(Sx::Atom(String::new()));
        assert_eq!(sx.head(), Some("pad"));
        assert_eq!(sx.str_arg(0), Some("1"));
        assert!(sx.has_atom("smd"));
        assert_eq!(sx.point("at"), Some((-0.825, 0.0)));
        assert_eq!(sx.child("at").and_then(|a| a.num(2)), Some(90.0));
        assert_eq!(
            sx.child("net").and_then(|n| n.str_arg(0)),
            Some("A \"B\"\n")
        );
        assert_eq!(sx.child("missing"), None);
    }

    #[test]
    fn broken_input_names_the_line() {
        assert_eq!(
            parse("(a\n(b)"),
            Err("line 2: 1 list(s) not closed".to_owned())
        );
        assert_eq!(parse("(a))"), Err("line 1: unexpected ')'".to_owned()));
        assert_eq!(
            parse("(a \"x)"),
            Err("line 1: string not closed".to_owned())
        );
        assert_eq!(parse("x"), Err("line 1: text outside of a list".to_owned()));
        assert_eq!(
            parse("(a)\n(b)"),
            Err("line 2: text after the end of the file".to_owned())
        );
        assert_eq!(parse("  \n"), Err("empty file".to_owned()));
    }

    #[test]
    fn numbers_must_be_finite() {
        let sx = parse("(at 1e400 nan 2)").unwrap_or(Sx::Atom(String::new()));
        assert_eq!((sx.num(0), sx.num(1), sx.num(2)), (None, None, Some(2.0)));
    }
}
