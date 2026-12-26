// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Connector pins of a KiCad netlist export (`kicad-cli sch export netlist`, s-expression form,
//! LoHuWiKa#335): which net each pin of each part is on. The file is only read.

use std::collections::BTreeMap;

/// One s-expression: a list or an atom (quoted or bare), with its line.
#[derive(Debug, Clone, PartialEq)]
enum Expr {
    List(Vec<Expr>, usize),
    Atom(String),
}

impl Expr {
    fn head(&self) -> Option<&str> {
        match self {
            Expr::List(items, _) => match items.first() {
                Some(Expr::Atom(a)) => Some(a),
                _ => None,
            },
            Expr::Atom(_) => None,
        }
    }

    fn items(&self) -> &[Expr] {
        match self {
            Expr::List(items, _) => items,
            Expr::Atom(_) => &[],
        }
    }

    fn line(&self) -> usize {
        match self {
            Expr::List(_, line) => *line,
            Expr::Atom(_) => 0,
        }
    }

    /// The first child list `(name ...)`.
    fn child(&self, name: &str) -> Option<&Expr> {
        self.items().iter().find(|e| e.head() == Some(name))
    }

    /// The atom after the head of the child `(name <atom>)`.
    fn value(&self, name: &str) -> Option<&str> {
        match self.child(name)?.items().get(1)? {
            Expr::Atom(a) => Some(a),
            Expr::List(..) => None,
        }
    }
}

/// Parse `text`; `Err`: line and problem.
fn parse(text: &str) -> Result<Expr, (usize, String)> {
    let mut stack: Vec<(Vec<Expr>, usize)> = Vec::new();
    let mut top = None;
    let mut line = 1;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\n' => line += 1,
            '(' => stack.push((Vec::new(), line)),
            ')' => {
                let Some((items, start)) = stack.pop() else {
                    return Err((line, "')' without '('".to_owned()));
                };
                let list = Expr::List(items, start);
                match stack.last_mut() {
                    Some((parent, _)) => parent.push(list),
                    None if top.is_none() => top = Some(list),
                    None => return Err((line, "text after the end of the netlist".to_owned())),
                }
            }
            '"' => {
                let mut s = String::new();
                loop {
                    match chars.next() {
                        None => return Err((line, "string without its closing '\"'".to_owned())),
                        Some('"') => break,
                        Some('\\') => {
                            if let Some(n) = chars.next() {
                                s.push(n);
                            }
                        }
                        Some(ch) => {
                            if ch == '\n' {
                                line += 1;
                            }
                            s.push(ch);
                        }
                    }
                }
                push_atom(&mut stack, s, line)?;
            }
            c if c.is_whitespace() => {}
            c => {
                let mut s = String::from(c);
                while let Some(&n) = chars.peek() {
                    if n.is_whitespace() || n == '(' || n == ')' || n == '"' {
                        break;
                    }
                    s.push(n);
                    chars.next();
                }
                push_atom(&mut stack, s, line)?;
            }
        }
    }
    if let Some((_, start)) = stack.last() {
        return Err((*start, "'(' without ')'".to_owned()));
    }
    top.ok_or_else(|| (1, "empty file".to_owned()))
}

fn push_atom(
    stack: &mut [(Vec<Expr>, usize)],
    s: String,
    line: usize,
) -> Result<(), (usize, String)> {
    match stack.last_mut() {
        Some((items, _)) => {
            items.push(Expr::Atom(s));
            Ok(())
        }
        None => Err((line, format!("'{s}' outside of the netlist"))),
    }
}

/// Pins of the parts of a KiCad netlist and their nets.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct KicadNetlist {
    /// Reference (`J1`) -> pin number or name (`1`) -> KiCad net name (`/VBAT`).
    pub parts: BTreeMap<String, BTreeMap<String, String>>,
}

impl KicadNetlist {
    /// Read the text of an export. `Err`: line and problem.
    pub(crate) fn parse(text: &str) -> Result<Self, (usize, String)> {
        let top = parse(text)?;
        if top.head() != Some("export") {
            return Err((
                top.line(),
                "not a KiCad netlist: no (export ...)".to_owned(),
            ));
        }
        let mut n = Self::default();
        if let Some(components) = top.child("components") {
            for comp in components
                .items()
                .iter()
                .filter(|e| e.head() == Some("comp"))
            {
                let Some(r) = comp.value("ref") else {
                    return Err((comp.line(), "(comp ...) without (ref ...)".to_owned()));
                };
                n.parts.entry(r.to_owned()).or_default();
            }
        }
        let Some(nets) = top.child("nets") else {
            return Err((top.line(), "no (nets ...)".to_owned()));
        };
        for net in nets.items().iter().filter(|e| e.head() == Some("net")) {
            let Some(name) = net.value("name") else {
                return Err((net.line(), "(net ...) without (name ...)".to_owned()));
            };
            for node in net.items().iter().filter(|e| e.head() == Some("node")) {
                let (Some(r), Some(pin)) = (node.value("ref"), node.value("pin")) else {
                    return Err((
                        node.line(),
                        "(node ...) needs (ref ...) and (pin ...)".to_owned(),
                    ));
                };
                n.parts
                    .entry(r.to_owned())
                    .or_default()
                    .insert(pin.to_owned(), name.to_owned());
            }
        }
        Ok(n)
    }
}

/// Netlist node of a KiCad net: without a leading `/` (nets of the root sheet), lower case,
/// as every name of a netlist.
pub(crate) fn node_of(net: &str) -> String {
    net.strip_prefix('/').unwrap_or(net).to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NET: &str = r#"(export (version "E")
  (components
    (comp (ref "J1") (value "Conn_01x02"))
    (comp (ref "R1") (value "1k")))
  (nets
    (net (code "1") (name "/VBAT") (class "Default")
      (node (ref "J1") (pin "1") (pinfunction "Pin_1") (pintype "passive"))
      (node (ref "R1") (pin "1")))
    (net (code "2") (name "GND")
      (node (ref "J1") (pin "2")))))
"#;

    #[test]
    fn pins_and_nets_of_an_export() {
        let n = KicadNetlist::parse(NET).expect("netlist");
        assert_eq!(n.parts["J1"]["1"], "/VBAT");
        assert_eq!(n.parts["J1"]["2"], "GND");
        assert_eq!(n.parts["R1"].len(), 1);
        assert_eq!(node_of("/VBAT"), "vbat");
        assert_eq!(node_of("GND"), "gnd");
    }

    #[test]
    fn bare_atoms_of_old_exports() {
        let n = KicadNetlist::parse(
            "(export (version D) (nets (net (code 1) (name VCC) (node (ref J2) (pin 3)))))",
        )
        .expect("netlist");
        assert_eq!(n.parts["J2"]["3"], "VCC");
    }

    #[test]
    fn broken_files_name_the_line() {
        assert_eq!(
            KicadNetlist::parse("(export\n (nets\n"),
            Err((2, "'(' without ')'".to_owned()))
        );
        assert_eq!(
            KicadNetlist::parse("(kicad_sch)"),
            Err((1, "not a KiCad netlist: no (export ...)".to_owned()))
        );
        assert_eq!(
            KicadNetlist::parse("(export (nets (net (code 1) (node (ref J1) (pin 1)))))"),
            Err((1, "(net ...) without (name ...)".to_owned()))
        );
        assert_eq!(KicadNetlist::parse(""), Err((1, "empty file".to_owned())));
    }
}
