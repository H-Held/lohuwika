// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! KiCad symbol of a part and the symbol library it goes into (LoHuWiKa#114).

use super::package::{mm, quoted};
use lohuwika_sexpr as sexpr;
use std::fmt::Write;

/// Type of a pin: a role of the library format, or a pin without function.
pub const PIN_TYPES: [&str; 7] = [
    "power",
    "ground",
    "input",
    "output",
    "bidirectional",
    "analog",
    "no_connect",
];

/// One pin of the part with all its pads.
#[derive(Debug, Clone)]
pub struct Pin {
    pub name: String,
    pub numbers: Vec<String>,
    /// One of [`PIN_TYPES`].
    pub kind: &'static str,
    /// `driver` of the library format.
    pub driver: Option<String>,
}

impl Pin {
    fn electrical(&self) -> &'static str {
        match (self.kind, self.driver.as_deref()) {
            ("power" | "ground", _) => "power_in",
            ("input", _) => "input",
            ("output" | "bidirectional", Some("open_drain")) => "open_collector",
            ("output" | "bidirectional", Some("tristate")) => "tri_state",
            ("output", _) => "output",
            ("bidirectional", _) => "bidirectional",
            ("no_connect", _) => "no_connect",
            _ => "passive",
        }
    }
}

const PITCH: f64 = 2.54;
const EFFECTS: &str = "(effects (font (size 1.27 1.27)))";

/// Half of a side of the body, on the grid.
fn half(least: f64) -> f64 {
    ((least / PITCH).ceil() * PITCH).max(2.0 * PITCH)
}

/// The `(symbol ...)` entry of a library.
pub fn symbol(id: &str, description: &str, footprint: &str, pins: &[Pin]) -> String {
    let mut sides: [Vec<(&Pin, &str)>; 4] = Default::default();
    for p in pins {
        let side = match p.kind {
            "power" => 0,
            "ground" => 1,
            "output" => 3,
            _ => 2,
        };
        sides[side].extend(p.numbers.iter().map(|n| (p, n.as_str())));
    }
    let count = |k: usize| sides[k].len() as f64;
    let text = |k: usize| {
        let longest = sides[k].iter().map(|(p, _)| p.name.chars().count()).max();
        longest.map_or(0.0, |n| n as f64 * 1.27 + 1.27)
    };
    let half_w = half(
        ((text(2) + text(3)) / 2.0)
            .max(text(2))
            .max(text(3))
            .max(count(0).max(count(1)) * PITCH / 2.0),
    );
    let half_h = half(count(2).max(count(3)) * PITCH / 2.0 + text(0).max(text(1)));
    let mut out = format!(
        "\t(symbol {}\n\t\t(exclude_from_sim no)\n\t\t(in_bom yes)\n\t\t(on_board yes)\n",
        quoted(id)
    );
    for (key, value, y, hide) in [
        ("Reference", "U", half_h + 5.08, ""),
        ("Value", id, -half_h - 5.08, ""),
        ("Footprint", footprint, 0.0, " (hide yes)"),
        ("Datasheet", "", 0.0, " (hide yes)"),
        ("Description", description, 0.0, " (hide yes)"),
    ] {
        let _ = writeln!(
            out,
            "\t\t(property \"{key}\" {} (at 0 {} 0){hide} {EFFECTS})",
            quoted(value),
            mm(y)
        );
    }
    let _ = writeln!(
        out,
        "\t\t(symbol {}\n\t\t\t(rectangle (start {} {}) (end {} {}) (stroke (width 0.254) (type default)) (fill (type background)))\n\t\t)",
        quoted(&format!("{id}_0_1")),
        mm(-half_w),
        mm(half_h),
        mm(half_w),
        mm(-half_h)
    );
    let _ = writeln!(out, "\t\t(symbol {}", quoted(&format!("{id}_1_1")));
    for (side, list) in sides.iter().enumerate() {
        for (k, (pin, number)) in list.iter().enumerate() {
            let along = (k as f64 - (list.len() as f64 - 1.0) / 2.0) * PITCH;
            let (x, y, turn) = match side {
                0 => (along, half_h + PITCH, 270),
                1 => (along, -half_h - PITCH, 90),
                2 => (-half_w - PITCH, -along, 0),
                _ => (half_w + PITCH, -along, 180),
            };
            let _ = writeln!(
                out,
                "\t\t\t(pin {} line (at {} {} {turn}) (length {PITCH}) (name {} {EFFECTS}) (number {} {EFFECTS}))",
                pin.electrical(),
                mm(x),
                mm(y),
                quoted(&pin.name),
                quoted(number)
            );
        }
    }
    out.push_str("\t\t)\n\t)\n");
    out
}

/// Names of the symbols in the library `text`.
///
/// # Errors
/// Why it is not a symbol library.
pub fn names(text: &str) -> Result<Vec<String>, String> {
    let lib = sexpr::parse(text)?;
    if lib.head() != Some("kicad_symbol_lib") {
        return Err("no kicad_symbol_lib".to_owned());
    }
    let names = lib.children("symbol").filter_map(|s| s.str_arg(0));
    Ok(names.map(str::to_owned).collect())
}

/// The library `old` with `symbol` as its last entry; without `old` a new one. The old entries
/// stay byte for byte.
///
/// # Errors
/// Why `old` is not a symbol library.
pub fn library(old: Option<&str>, symbol: &str) -> Result<String, String> {
    let Some(old) = old else {
        return Ok(format!(
            "(kicad_symbol_lib\n\t(version 20241209)\n\t(generator \"lohuwika-mcp\")\n{symbol})\n"
        ));
    };
    let before = names(old)?.len();
    let body = old
        .trim_end()
        .strip_suffix(')')
        .ok_or("no closing parenthesis")?;
    let new = format!("{}\n{symbol})\n", body.trim_end());
    if names(&new)?.len() != before + 1 {
        return Err("cannot add a symbol".to_owned());
    }
    Ok(new)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn pin(name: &str, kind: &'static str, driver: Option<&str>) -> Pin {
        Pin {
            name: name.into(),
            numbers: vec!["1".into()],
            kind,
            driver: driver.map(str::to_owned),
        }
    }

    #[test]
    fn a_symbol_is_added_and_the_old_text_stays() {
        let one = library(None, &symbol("generic_a", "say \"a\"", "", &[])).unwrap();
        let two = library(Some(&one), &symbol("generic_b", "", "", &[])).unwrap();
        assert!(two.starts_with(one.trim_end().strip_suffix(')').unwrap().trim_end()));
        assert_eq!(names(&two).unwrap(), ["generic_a", "generic_b"]);
    }

    #[test]
    fn another_file_is_not_a_library() {
        assert_eq!(
            names("(footprint \"x\")").unwrap_err(),
            "no kicad_symbol_lib"
        );
        assert!(library(Some("(kicad_symbol_lib"), "").is_err());
    }

    #[test]
    fn pins_get_the_electrical_type_of_kicad() {
        assert_eq!(pin("g", "ground", None).electrical(), "power_in");
        assert_eq!(
            pin("o", "output", Some("open_drain")).electrical(),
            "open_collector"
        );
        assert_eq!(pin("o", "output", Some("push_pull")).electrical(), "output");
        assert_eq!(pin("n", "no_connect", None).electrical(), "no_connect");
    }
}
