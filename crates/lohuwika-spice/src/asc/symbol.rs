// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pins and attributes of the symbols: own table for the standard symbols, else `.asy` files.

use std::path::{Component, Path, PathBuf};

use super::read::{self, attribute, point, word, Placed, Point, Sheet};
use super::{AscError, Result};

/// A symbol with the pins in SPICE order.
#[derive(Clone, Default)]
struct Symbol {
    pins: Vec<Point>,
    attributes: Vec<(String, String)>,
}

/// A symbol on the sheet with its pins in sheet coordinates.
pub(super) struct Part {
    pub(super) name: String,
    pub(super) pins: Vec<Point>,
    /// Attributes of the schematic before the ones of the symbol.
    attributes: Vec<(String, String)>,
}

impl Part {
    /// Attribute `key` (lower case); empty when not given.
    pub(super) fn get(&self, key: &str) -> &str {
        let found = self.attributes.iter().find(|(k, _)| k == key);
        found.map_or("", |(_, v)| v)
    }
}

/// Standard symbols: name, prefix, default value, pins at `R0` in SPICE order.
const STANDARD: [(&str, &str, &str, &[Point]); 20] = [
    ("res", "R", "R", &[(16, 16), (16, 96)]),
    ("cap", "C", "C", &[(16, 0), (16, 64)]),
    ("ind", "L", "L", &[(16, 16), (16, 96)]),
    ("voltage", "V", "V", &[(0, 16), (0, 96)]),
    ("current", "I", "I", &[(0, 0), (0, 80)]),
    ("diode", "D", "D", &[(16, 0), (16, 64)]),
    ("zener", "D", "D", &[(16, 0), (16, 64)]),
    ("schottky", "D", "D", &[(16, 0), (16, 64)]),
    ("led", "D", "D", &[(16, 0), (16, 64)]),
    ("npn", "QN", "NPN", &[(64, 0), (0, 48), (64, 96)]),
    ("pnp", "QP", "PNP", &[(64, 0), (0, 48), (64, 96)]),
    ("nmos", "MN", "NMOS", &[(48, 0), (0, 80), (48, 96)]),
    ("pmos", "MP", "PMOS", &[(48, 0), (0, 80), (48, 96)]),
    ("bv", "B", "V=F(...)", &[(0, 16), (0, 96)]),
    ("bi", "B", "I=F(...)", &[(0, 0), (0, 80)]),
    ("e", "E", "E", &[(0, 16), (0, 96), (-48, 32), (-48, 80)]),
    ("g", "G", "G", &[(0, 96), (0, 16), (-48, 32), (-48, 80)]),
    ("f", "F", "F", &[(0, 0), (0, 80)]),
    ("h", "H", "H", &[(0, 16), (0, 96)]),
    ("sw", "S", "SW", &[(0, 16), (0, 96), (-48, 80), (-48, 32)]),
];

/// Pin position on the sheet.
fn on_sheet((x, y): Point, p: &Placed) -> Point {
    let (mirrored, turns) = p.orientation;
    let (mut x, mut y) = (x, y);
    if mirrored {
        // M0 (-x, y), M90 (y, x), M180 (x, -y), M270 (-y, -x)
        (x, y) = match turns {
            0 => (-x, y),
            1 => (y, x),
            2 => (x, -y),
            _ => (-y, -x),
        };
    } else {
        for _ in 0..turns {
            (x, y) = (-y, x);
        }
    }
    (p.at.0 + x, p.at.1 + y)
}

/// The symbols of the sheet with pins and names.
pub(super) fn place(sheet: &Sheet, folders: &[PathBuf], file: &str) -> Result<Vec<Part>> {
    let mut known: Vec<(&str, Symbol)> = Vec::new();
    let mut parts = Vec::new();
    for p in &sheet.symbols {
        let k = match known.iter().position(|(name, _)| *name == p.symbol) {
            Some(k) => k,
            None => {
                let symbol = find(&p.symbol, folders)?.ok_or_else(|| missing(p))?;
                known.push((&p.symbol, symbol));
                known.len() - 1
            }
        };
        let symbol = &known[k].1;
        if symbol.pins.is_empty() {
            continue; // a drawing, no component
        }
        let attributes = [&p.attributes[..], &symbol.attributes[..]].concat();
        let mut part = Part {
            name: String::new(),
            pins: symbol.pins.iter().map(|&q| on_sheet(q, p)).collect(),
            attributes,
        };
        let Some(letter) = part
            .get("prefix")
            .chars()
            .next()
            .filter(char::is_ascii_alphabetic)
        else {
            let text = format!(
                "{file}: symbol '{}' at ({}, {}): hierarchical sheets are not supported",
                p.symbol, p.at.0, p.at.1
            );
            return Err(AscError::new("E1105", text));
        };
        let given = part.get("instname").replace(char::is_whitespace, "_");
        part.name = match given.chars().next() {
            Some(c) if c.eq_ignore_ascii_case(&letter) => given,
            Some(_) => format!("{letter}{given}"),
            None => format!("{letter}_{}", parts.len() + 1),
        };
        parts.push(part);
    }
    Ok(parts)
}

fn missing(p: &Placed) -> AscError {
    let (name, (x, y)) = (&p.symbol, p.at);
    let text = format!(
        "symbol '{name}' at ({x}, {y}): no pin data; put {name}.asy next to the file or use --symbols"
    );
    AscError::new("E1100", text)
}

/// A file wins over the table, as in LTspice.
fn find(name: &str, folders: &[PathBuf]) -> Result<Option<Symbol>> {
    let path = PathBuf::from(format!("{}.asy", name.replace('\\', "/")));
    let inside = path.components().all(|c| matches!(c, Component::Normal(_)));
    let base = path.file_name().map(PathBuf::from).unwrap_or_default();
    for folder in folders {
        for wanted in [&path, &base] {
            let found = if inside || wanted == &base {
                look_up(folder, wanted)
            } else {
                None
            };
            if let Some(file) = found {
                return read_file(&file).map(Some);
            }
        }
    }
    let row = STANDARD.iter().find(|s| s.0.eq_ignore_ascii_case(name));
    Ok(row.map(|&(_, prefix, value, pins)| Symbol {
        pins: pins.to_vec(),
        attributes: vec![attribute("prefix", prefix), attribute("value", value)],
    }))
}

/// `folder/wanted`, upper and lower case as on Windows.
fn look_up(folder: &Path, wanted: &Path) -> Option<PathBuf> {
    let exact = folder.join(wanted);
    if exact.is_file() {
        return Some(exact);
    }
    let folder = exact.parent()?;
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let name = wanted.file_name()?;
    let mut found: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(name)) && p.is_file())
        .collect();
    found.sort();
    found.into_iter().next()
}

fn read_file(file: &Path) -> Result<Symbol> {
    let shown = file.display();
    let text = read::text(file)?;
    if !read::has_version(&text) {
        let text = format!("{shown}: not an LTspice symbol");
        return Err(AscError::new("E1102", text));
    }
    let mut s = Symbol::default();
    let mut pins: Vec<(Option<i64>, Point)> = Vec::new();
    for (k, line) in text.lines().enumerate() {
        let (key, rest) = word(line);
        match key.to_ascii_uppercase().as_str() {
            "PIN" => {
                let Some((at, _)) = point(rest) else {
                    let text = format!("{shown} line {}: invalid PIN line", k + 1);
                    return Err(AscError::new("E1106", text));
                };
                pins.push((None, at));
            }
            "PINATTR" => {
                let (name, value) = word(rest);
                if let (true, Some(pin)) =
                    (name.eq_ignore_ascii_case("SpiceOrder"), pins.last_mut())
                {
                    pin.0 = value.parse().ok();
                }
            }
            "SYMATTR" => {
                let (name, value) = word(rest);
                s.attributes.push(attribute(name, value));
            }
            _ => {}
        }
    }
    // Stable: pins without an order stay as in the file, after the others.
    pins.sort_by_key(|p| p.0.unwrap_or(i64::MAX));
    s.pins = pins.into_iter().map(|p| p.1).collect();
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_orientations_of_a_pin() {
        let at = |mirrored, turns| {
            let p = Placed {
                symbol: String::new(),
                at: (100, 200),
                orientation: (mirrored, turns),
                attributes: Vec::new(),
            };
            on_sheet((16, 96), &p)
        };
        let turned = [0, 1, 2, 3].map(|t| at(false, t));
        assert_eq!(turned, [(116, 296), (4, 216), (84, 104), (196, 184)]);
        let mirrored = [0, 1, 2, 3].map(|t| at(true, t));
        assert_eq!(mirrored, [(84, 296), (196, 216), (116, 104), (4, 184)]);
    }

    fn placed(symbol: &str, name: Option<&str>) -> Placed {
        let name = name.map(|n| attribute("InstName", n));
        Placed {
            symbol: symbol.to_owned(),
            at: (0, 0),
            orientation: (false, 0),
            attributes: name.into_iter().collect(),
        }
    }

    fn parts(symbols: Vec<Placed>) -> Result<Vec<Part>> {
        let sheet = Sheet {
            symbols,
            ..Sheet::default()
        };
        place(&sheet, &[], "a.asc")
    }

    #[test]
    fn a_name_gets_the_letter_of_its_element() {
        let found = parts(vec![
            placed("res", Some("R1")),
            placed("RES", Some("load 2")),
            placed("cap", None),
            placed("res", Some("r9")),
        ])
        .expect("standard symbols");
        let names: Vec<&str> = found.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["R1", "Rload_2", "C_3", "r9"]);
    }

    #[test]
    fn a_symbol_without_pin_data_is_refused() {
        let e = parts(vec![placed("opamp", None)])
            .map(|_| ())
            .expect_err("opamp");
        assert_eq!(e.code, "E1100");
        assert_eq!(
            e.message,
            "symbol 'opamp' at (0, 0): no pin data; put opamp.asy next to the file or use --symbols"
        );
    }
}
