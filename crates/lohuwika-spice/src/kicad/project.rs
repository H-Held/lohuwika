// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[kicad.parts]` of the project file `<project>.lohuwika.toml`.
//!
//! ```toml
//! [kicad.parts]
//! R1 = "generic_resistor"
//! U1 = { part = "generic_opamp", pins = ["3", "2", "7", "4", "6"], gbw = "1Meg" }
//! ```

use std::collections::BTreeMap;
use std::path::Path;

use lohuwika_libformat::toml::{self, Data, Node};

use super::{KicadError, Result};

/// Library part of one reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PartEntry {
    pub part: String,
    /// `name=value` in file order.
    pub params: Vec<(String, String)>,
    /// Symbol pin numbers in the order of the part pins.
    pub pins: Option<Vec<String>>,
}

fn text(n: &Node) -> Option<String> {
    match &n.data {
        Data::Str(s) => Some(s.clone()),
        Data::Int(i) => Some(i.to_string()),
        Data::Float(f) => Some(format!("{f:?}")),
        Data::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

/// Entries of `[kicad.parts]`; empty when the file or the table is missing. A file that is there
/// but cannot be read is an error.
pub(crate) fn parts(file: &Path) -> Result<BTreeMap<String, PartEntry>> {
    let mut out = BTreeMap::new();
    let shown = file.display();
    let bytes = match std::fs::read(file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(out),
        Err(e) => {
            return Err(KicadError::new(
                "E1498",
                format!("{shown}: cannot read: {e}"),
            ))
        }
    };
    let bad = |line: usize, why: String| KicadError::new("E1496", format!("{shown}:{line}: {why}"));
    let doc =
        toml::parse(&String::from_utf8_lossy(&bytes)).map_err(|e| bad(e.pos.line, e.message))?;
    let Some(kicad) = doc.entry("kicad") else {
        return Ok(out);
    };
    let Data::Table(kicad) = &kicad.value.data else {
        return Err(bad(
            kicad.key_span.start.line,
            "kicad must be a table".to_owned(),
        ));
    };
    let Some(parts) = kicad.entry("parts") else {
        return Ok(out);
    };
    let Data::Table(parts) = &parts.value.data else {
        return Err(bad(
            parts.key_span.start.line,
            "kicad.parts must be a table".to_owned(),
        ));
    };
    for e in &parts.entries {
        let line = e.key_span.start.line;
        let entry = match &e.value.data {
            Data::Str(part) => PartEntry {
                part: part.clone(),
                params: Vec::new(),
                pins: None,
            },
            Data::Table(t) => {
                let mut part = None;
                let mut params = Vec::new();
                let mut pins = None;
                for p in &t.entries {
                    let pline = p.key_span.start.line;
                    match p.key.as_str() {
                        "part" => part = p.value.as_str().map(str::to_owned),
                        "pins" => {
                            let list = p.value.as_array().and_then(|a| {
                                a.iter().map(|n| n.as_str().map(str::to_owned)).collect()
                            });
                            match list {
                                Some(l) => pins = Some(l),
                                None => {
                                    return Err(bad(
                                        pline,
                                        format!("{}: pins must be a list of pin numbers", e.key),
                                    ))
                                }
                            }
                        }
                        key => match text(&p.value) {
                            Some(v) => params.push((key.to_owned(), v)),
                            None => {
                                return Err(bad(
                                    pline,
                                    format!("{}: {key} must be a string, number or boolean", e.key),
                                ))
                            }
                        },
                    }
                }
                let Some(part) = part else {
                    return Err(bad(line, format!("{}: part missing", e.key)));
                };
                PartEntry { part, params, pins }
            }
            _ => {
                return Err(bad(
                    line,
                    format!("{}: expected a part name or a table with part", e.key),
                ))
            }
        };
        if entry.part.is_empty() {
            return Err(bad(line, format!("{}: part is empty", e.key)));
        }
        out.insert(e.key.clone(), entry);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// [`parts`] of a project file with `text`, and the path as the error shows it.
    fn read(name: &str, text: &str) -> (Result<BTreeMap<String, PartEntry>>, String) {
        let file = std::env::temp_dir().join(format!("lohuwika-{name}-{}", std::process::id()));
        std::fs::write(&file, text).expect("write");
        let found = parts(&file);
        std::fs::remove_file(&file).expect("remove");
        (found, file.display().to_string())
    }

    fn refused(name: &str, text: &str, line: usize, why: &str) {
        let (found, path) = read(name, text);
        let error = found.expect_err(why);
        assert_eq!(
            (error.code, error.message),
            ("E1496", format!("{path}:{line}: {why}"))
        );
    }

    #[test]
    fn a_kicad_key_that_is_no_table_is_refused() {
        refused("kicad-value", "\nkicad = 1\n", 2, "kicad must be a table");
        let (empty, _) = read("kicad-table", "[kicad]\n");
        assert!(empty.expect("a table").is_empty());
    }

    #[test]
    fn a_parts_key_that_is_no_table_is_refused() {
        let text = "[kicad]\nparts = \"x\"\n";
        refused("parts-value", text, 2, "kicad.parts must be a table");
        let (empty, _) = read("parts-table", "[kicad.parts]\n");
        assert!(empty.expect("a table").is_empty());
    }
}
