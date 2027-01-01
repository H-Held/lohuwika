// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! One `.kicad_sch` file: symbols with their library pins, wires, buses, labels, sheets.
//! Coordinates in 0.1 µm (KiCad's schematic unit), Y down.

use std::collections::BTreeMap;
use std::path::Path;

use lohuwika_sexpr::{self as sexpr, Sx};

use super::{KicadError, Result};

/// Newest file version this reader knows: KiCad 10.0.
pub const MAX_VERSION: i64 = 20260306;

pub(crate) type P = (i64, i64);

fn iu(mm: f64) -> i64 {
    (mm * 10_000.0).round() as i64
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Power {
    No,
    Global,
    Local,
}

#[derive(Debug, Clone)]
pub(crate) struct LibPin {
    pub number: String,
    pub name: String,
    pub kind: String,
    pub hidden: bool,
    pub pos: P,
    /// 0: common to all units.
    pub unit: u32,
    /// 0: common to all body styles.
    pub style: u32,
}

#[derive(Debug, Clone)]
pub(crate) struct LibSymbol {
    pub power: Power,
    pub pins: Vec<LibPin>,
    /// Number of units (at least 1).
    pub units: u32,
    pub exclude_from_sim: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LabelKind {
    Local,
    Global,
    Hier,
}

#[derive(Debug, Clone)]
pub(crate) struct Label {
    pub kind: LabelKind,
    pub text: String,
    pub at: P,
}

#[derive(Debug, Clone)]
pub(crate) struct Symbol {
    /// Key into [`Sheet::lib`].
    pub lib: String,
    pub at: P,
    pub angle: i64,
    pub mirror: Option<char>,
    pub unit: u32,
    pub style: u32,
    pub uuid: String,
    pub props: BTreeMap<String, String>,
    pub exclude_from_sim: bool,
    pub on_board: bool,
    /// Instance path (`/<root uuid>/<sheet uuid>`) to reference and unit.
    pub instances: Vec<(String, String, Option<u32>)>,
}

#[derive(Debug, Clone)]
pub(crate) struct SheetSymbol {
    pub name: String,
    pub file: String,
    pub uuid: String,
    pub pins: Vec<(String, P)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Sheet {
    pub uuid: String,
    pub lib: BTreeMap<String, LibSymbol>,
    pub wires: Vec<(P, P)>,
    pub buses: Vec<(P, P)>,
    pub junctions: Vec<P>,
    pub no_connects: Vec<P>,
    pub labels: Vec<Label>,
    pub symbols: Vec<Symbol>,
    pub sheets: Vec<SheetSymbol>,
    /// Text items with simulation directives, in file order.
    pub texts: Vec<String>,
    /// `symbol_instances` of KiCad 6 root sheets: path without the root uuid.
    pub old_instances: BTreeMap<String, (String, Option<u32>)>,
}

impl Symbol {
    /// Schematic position of library pin position `p`: Y flip, rotation (counter-clockwise on
    /// screen), then mirror.
    pub fn place(&self, p: P) -> P {
        let (mut x, mut y) = (p.0, -p.1);
        for _ in 0..(self.angle.rem_euclid(360) / 90) {
            (x, y) = (y, -x);
        }
        match self.mirror {
            Some('x') => y = -y,
            Some('y') => x = -x,
            _ => {}
        }
        (self.at.0 + x, self.at.1 + y)
    }

    pub fn prop(&self, key: &str) -> Option<&str> {
        self.props.get(key).map(String::as_str)
    }
}

impl LibSymbol {
    /// Pins of unit `unit` and body style `style`, with the common ones.
    pub fn pins_of(&self, unit: u32, style: u32) -> impl Iterator<Item = &LibPin> {
        self.pins
            .iter()
            .filter(move |p| (p.unit == 0 || p.unit == unit) && (p.style == 0 || p.style == style))
    }
}

fn yes(item: &Sx, key: &str) -> Option<bool> {
    let c = item.child(key)?;
    Some(c.str_arg(0).map_or(true, |v| v == "yes"))
}

fn at(item: &Sx) -> Option<(P, i64)> {
    let a = item.child("at")?;
    let p = (iu(a.num(0)?), iu(a.num(1)?));
    Some((p, a.num(2).unwrap_or(0.0).round() as i64))
}

fn props(item: &Sx) -> BTreeMap<String, String> {
    item.children("property")
        .filter_map(|p| Some((p.str_arg(0)?.to_owned(), p.str_arg(1)?.to_owned())))
        .collect()
}

fn pts(item: &Sx) -> Vec<P> {
    let Some(list) = item.child("pts") else {
        return Vec::new();
    };
    list.children("xy")
        .filter_map(|xy| Some((iu(xy.num(0)?), iu(xy.num(1)?))))
        .collect()
}

fn lib_pin(pin: &Sx, unit: u32, style: u32) -> Option<LibPin> {
    let (pos, _) = at(pin)?;
    let text = |key: &str| {
        pin.child(key)
            .and_then(|c| c.str_arg(0))
            .unwrap_or("")
            .to_owned()
    };
    Some(LibPin {
        number: text("number"),
        name: text("name"),
        kind: pin.str_arg(0).unwrap_or("").to_owned(),
        hidden: pin.has_atom("hide") || yes(pin, "hide") == Some(true),
        pos,
        unit,
        style,
    })
}

/// `R_2_1` -> (2, 1).
fn unit_and_style(name: &str) -> (u32, u32) {
    let mut parts = name.rsplitn(3, '_');
    let style = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let unit = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    (unit, style)
}

fn lib_symbol(item: &Sx) -> LibSymbol {
    let power = match item.child("power") {
        None => Power::No,
        Some(p) if p.str_arg(0) == Some("local") => Power::Local,
        Some(_) => Power::Global,
    };
    let mut pins = Vec::new();
    let mut units = 1;
    for pin in item.children("pin") {
        pins.extend(lib_pin(pin, 0, 0));
    }
    for sub in item.children("symbol") {
        let (unit, style) = unit_and_style(sub.str_arg(0).unwrap_or(""));
        units = units.max(unit);
        for pin in sub.children("pin") {
            pins.extend(lib_pin(pin, unit, style));
        }
    }
    LibSymbol {
        power,
        pins,
        units,
        exclude_from_sim: yes(item, "exclude_from_sim") == Some(true),
    }
}

fn instances(item: &Sx) -> Vec<(String, String, Option<u32>)> {
    let mut found = Vec::new();
    let Some(list) = item.child("instances") else {
        return found;
    };
    for project in list.children("project") {
        found.extend(project.children("path").filter_map(path_entry));
    }
    found
}

/// `(path "<path>" (reference "<r>") (unit <n>))`: path, reference and unit.
fn path_entry(path: &Sx) -> Option<(String, String, Option<u32>)> {
    let reference = path.child("reference").and_then(|r| r.str_arg(0))?;
    let unit = path.child("unit").and_then(|u| u.num(0)).map(|u| u as u32);
    Some((path.str_arg(0)?.to_owned(), reference.to_owned(), unit))
}

fn symbol(item: &Sx) -> Option<Symbol> {
    let lib = item
        .child("lib_name")
        .or_else(|| item.child("lib_id"))
        .and_then(|l| l.str_arg(0))?;
    let (at, angle) = at(item)?;
    let mirror = item
        .child("mirror")
        .and_then(|m| m.str_arg(0))
        .and_then(|m| m.chars().next());
    let number = |key: &str| item.child(key).and_then(|u| u.num(0)).map(|u| u as u32);
    Some(Symbol {
        lib: lib.to_owned(),
        at,
        angle,
        mirror,
        unit: number("unit").unwrap_or(1),
        style: number("body_style")
            .or_else(|| number("convert"))
            .unwrap_or(1),
        uuid: item
            .child("uuid")
            .and_then(|u| u.str_arg(0))
            .unwrap_or("")
            .to_owned(),
        props: props(item),
        exclude_from_sim: yes(item, "exclude_from_sim") == Some(true),
        on_board: yes(item, "on_board") != Some(false),
        instances: instances(item),
    })
}

fn sheet_symbol(item: &Sx) -> SheetSymbol {
    let p = props(item);
    let get = |a: &str, b: &str| p.get(a).or_else(|| p.get(b)).cloned().unwrap_or_default();
    let pins = item
        .children("pin")
        .filter_map(|pin| Some((pin.str_arg(0)?.to_owned(), at(pin)?.0)))
        .collect();
    SheetSymbol {
        name: get("Sheetname", "Sheet name"),
        file: get("Sheetfile", "Sheet file"),
        uuid: item
            .child("uuid")
            .and_then(|u| u.str_arg(0))
            .unwrap_or("")
            .to_owned(),
        pins,
    }
}

fn label(item: &Sx, kind: LabelKind) -> Option<Label> {
    Some(Label {
        kind,
        text: item.str_arg(0)?.to_owned(),
        at: at(item)?.0,
    })
}

/// Read and parse one schematic file.
pub(crate) fn sheet(file: &Path) -> Result<Sheet> {
    let shown = file.display();
    let bytes = std::fs::read(file)
        .map_err(|e| KicadError::new("E1498", format!("{shown}: cannot read: {e}")))?;
    let not_sch =
        |why: &str| KicadError::new("E1490", format!("{shown}: not a KiCad schematic ({why})"));
    let text = String::from_utf8(bytes).map_err(|_| not_sch("not UTF-8 text"))?;
    let root = sexpr::parse(&text).map_err(|e| not_sch(&e))?;
    if root.head() != Some("kicad_sch") {
        return Err(not_sch("no kicad_sch list"));
    }
    let version = root
        .child("version")
        .and_then(|v| v.str_arg(0))
        .and_then(|v| v.parse::<i64>().ok())
        .ok_or_else(|| not_sch("no file version"))?;
    if version > MAX_VERSION {
        return Err(KicadError::new(
            "E1494",
            format!("{shown}: file version {version} is newer than supported ({MAX_VERSION})"),
        ));
    }
    let mut s = Sheet {
        uuid: root
            .child("uuid")
            .and_then(|u| u.str_arg(0))
            .unwrap_or("")
            .to_owned(),
        ..Sheet::default()
    };
    if let Some(lib) = root.child("lib_symbols") {
        for item in lib.children("symbol") {
            if let Some(name) = item.str_arg(0) {
                s.lib.insert(name.to_owned(), lib_symbol(item));
            }
        }
    }
    for item in root.items().iter().skip(1) {
        match item.head() {
            Some("wire") | Some("bus") => {
                let p = pts(item);
                let list = if item.head() == Some("wire") {
                    &mut s.wires
                } else {
                    &mut s.buses
                };
                list.extend(p.windows(2).map(|w| (w[0], w[1])));
            }
            Some("junction") => s.junctions.extend(at(item).map(|a| a.0)),
            Some("no_connect") => s.no_connects.extend(at(item).map(|a| a.0)),
            Some("label") => s.labels.extend(label(item, LabelKind::Local)),
            Some("global_label") => s.labels.extend(label(item, LabelKind::Global)),
            Some("hierarchical_label") => s.labels.extend(label(item, LabelKind::Hier)),
            Some("symbol") => s.symbols.extend(symbol(item)),
            Some("sheet") => s.sheets.push(sheet_symbol(item)),
            Some("text") | Some("text_box") => {
                if yes(item, "exclude_from_sim") != Some(true) {
                    s.texts.extend(item.str_arg(0).map(str::to_owned));
                }
            }
            Some("symbol_instances") => {
                for (p, r, unit) in item.children("path").filter_map(path_entry) {
                    s.old_instances.insert(p, (r, unit));
                }
            }
            _ => {}
        }
    }
    Ok(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sym(angle: i64, mirror: Option<char>) -> Symbol {
        Symbol {
            lib: String::new(),
            at: (1000, 2000),
            angle,
            mirror,
            unit: 1,
            style: 1,
            uuid: String::new(),
            props: BTreeMap::new(),
            exclude_from_sim: false,
            on_board: true,
            instances: Vec::new(),
        }
    }

    /// Pin 1 of `Device:R` is at (0, 3.81) in the library (Y up). Where KiCad 10.0.9 put it:
    /// N, W, S, E for 0, 90, 180, 270; mirror x after rotation (orientation test project).
    #[test]
    fn rotation_then_mirror() {
        let top = (0, 38_100);
        let cases = [
            (0, None, (1000, 2000 - 38_100)),
            (90, None, (1000 - 38_100, 2000)),
            (180, None, (1000, 2000 + 38_100)),
            (270, None, (1000 + 38_100, 2000)),
            (0, Some('x'), (1000, 2000 + 38_100)),
            (0, Some('y'), (1000, 2000 - 38_100)),
            (90, Some('x'), (1000 - 38_100, 2000)),
            (90, Some('y'), (1000 + 38_100, 2000)),
        ];
        for (angle, mirror, want) in cases {
            assert_eq!(sym(angle, mirror).place(top), want, "{angle} {mirror:?}");
        }
    }

    #[test]
    fn unit_and_style_of_sub_symbol_names() {
        assert_eq!(unit_and_style("R_0_1"), (0, 1));
        assert_eq!(unit_and_style("Dual_Op_2_1"), (2, 1));
        assert_eq!(unit_and_style("bad"), (0, 0));
    }

    fn parse(text: &str) -> Sx {
        sexpr::parse(text).expect("an s-expression")
    }

    #[test]
    fn a_missing_key_is_neither_yes_nor_no() {
        let item = parse("(s (a yes) (b no) (c))");
        assert_eq!(
            ["a", "b", "c", "d"].map(|k| yes(&item, k)),
            [Some(true), Some(false), Some(true), None]
        );
    }

    #[test]
    fn a_position_is_in_tenths_of_a_micrometre_and_needs_two_numbers() {
        assert_eq!(
            at(&parse("(s (at 1.27 -2.54 90))")),
            Some(((12_700, -25_400), 90))
        );
        assert_eq!(at(&parse("(s (at 1 2))")), Some(((10_000, 20_000), 0)));
        assert_eq!(at(&parse("(s (at 1))")), None);
        assert_eq!(at(&parse("(s)")), None);
    }

    #[test]
    fn pins_of_a_unit_include_the_common_ones_only() {
        let lib = lib_symbol(&parse(
            "(symbol X (power local) (pin passive line (at 0 0) (number 1))
              (symbol X_1_1 (pin passive line (at 0 0) (number 2)))
              (symbol X_2_1 (pin passive line (at 0 0) (number 3) hide))
              (symbol X_2_2 (pin passive line (at 0 0) (number 4))))",
        ));
        let numbers = |unit, style| {
            let pins = lib.pins_of(unit, style);
            pins.map(|p| p.number.as_str()).collect::<Vec<_>>()
        };
        assert_eq!(numbers(1, 1), ["1", "2"]);
        assert_eq!(numbers(2, 1), ["1", "3"]);
        assert_eq!(numbers(2, 2), ["1", "4"]);
        assert_eq!((lib.units, lib.power), (2, Power::Local));
        assert!(lib.pins[2].hidden && !lib.pins[0].hidden);
    }

    #[test]
    fn a_symbol_without_keys_is_unit_1_on_the_board_and_in_the_simulation() {
        let s = symbol(&parse("(symbol (lib_id R) (at 0 0))")).expect("a symbol");
        assert_eq!(
            (s.unit, s.style, s.on_board, s.exclude_from_sim),
            (1, 1, true, false)
        );
        assert!(symbol(&parse("(symbol (at 0 0))")).is_none(), "no library");
        assert!(
            symbol(&parse("(symbol (lib_id R))")).is_none(),
            "no position"
        );
    }
}
