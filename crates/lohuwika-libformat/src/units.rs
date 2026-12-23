// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit vocabulary and quantity strings ("4.7 kOhm"), SPEC section 5.

use crate::util::{is_c_space, suggest};

/// Every unit name accepted in a part file (SPEC section 5.3).
pub const KNOWN_UNITS: &[&str] = &[
    "1",
    "%",
    "V",
    "A",
    "Ohm",
    "S",
    "F",
    "H",
    "W",
    "W/m2",
    "J",
    "C",
    "s",
    "Hz",
    "K",
    "degC",
    "m",
    "kg",
    "N",
    "N*m",
    "rad",
    "m/s",
    "km/h",
    "rad/s",
    "rpm",
    "kg*m^2",
    "m^2",
    "V*s/rad",
    "N*m/A",
    "N*m*s/rad",
    "Ohm/m",
    "A/m",
    "1/m",
    "V/s",
    "V/sqrt(Hz)",
    "A/sqrt(Hz)",
    "K/W",
    "J/K",
    "V/K",
    "1/K",
    "1/K^2",
    "A/V^2",
    "1/V",
    "sqrt(V)",
    "bit/s",
    "dB",
];

/// True if `u` is a unit of the vocabulary.
pub fn is_known_unit(u: &str) -> bool {
    KNOWN_UNITS.contains(&u)
}

/// Known units as owned strings for suggestion helpers.
pub fn known_units() -> Vec<String> {
    KNOWN_UNITS.iter().map(|s| s.to_string()).collect()
}

/// Factor of an SI prefix given as raw bytes ("u" and the two micro signs).
fn prefix_factor(p: &[u8]) -> Option<f64> {
    let micro_sign = "\u{b5}".as_bytes();
    let greek_mu = "\u{3bc}".as_bytes();
    match p {
        b"f" => Some(1e-15),
        b"p" => Some(1e-12),
        b"n" => Some(1e-9),
        b"u" => Some(1e-6),
        _ if p == micro_sign || p == greek_mu => Some(1e-6),
        b"m" => Some(1e-3),
        b"k" => Some(1e3),
        b"M" => Some(1e6),
        b"G" => Some(1e9),
        b"T" => Some(1e12),
        _ => None,
    }
}

/// A parsed quantity: value (prefix applied), unit text and prefix flag.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Quantity {
    pub value: f64,
    pub unit: String,
    pub has_prefix: bool,
}

/// Why a quantity string was rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuantityError {
    None,
    /// Number part missing or invalid.
    Malformed,
    /// Number is fine, the text after it is not a unit, prefix+unit or prefix.
    UnknownUnit,
}

/// Result of [`parse_quantity`].
#[derive(Debug, Clone, Default)]
pub struct QuantityResult {
    pub error: Option<QuantityError>,
    pub q: Quantity,
    pub bad_unit: String,
    /// Byte offset of the problem in the parsed string.
    pub bad_offset: usize,
}

impl QuantityResult {
    /// The error kind, `QuantityError::None` when the quantity is valid.
    pub fn kind(&self) -> QuantityError {
        self.error.unwrap_or(QuantityError::None)
    }
}

fn skip_digits(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && b[i].is_ascii_digit() {
        i += 1;
    }
    i
}

/// Parses "4.7 kOhm", "100 mA", "1e-3", "2" ... (SPEC section 5.1).
pub fn parse_quantity(text: &str) -> QuantityResult {
    let b = text.as_bytes();
    let mut r = QuantityResult::default();
    let mut i = 0usize;
    while i < b.len() && is_c_space(b[i] as char) {
        i += 1;
    }
    let start = i;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    let mut digits = false;
    let j = skip_digits(b, i);
    if j > i {
        digits = true;
    }
    i = j;
    if i < b.len() && b[i] == b'.' {
        i += 1;
        let j = skip_digits(b, i);
        if j > i {
            digits = true;
        }
        i = j;
    }
    if !digits {
        r.error = Some(QuantityError::Malformed);
        r.bad_offset = start;
        return r;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if j < b.len() && b[j].is_ascii_digit() {
            i = skip_digits(b, j);
        }
    }
    let number = &text[start..i];
    r.q.value = number.parse::<f64>().unwrap_or(0.0);
    while i < b.len() && b[i] == b' ' {
        i += 1;
    }
    let mut rest = &text[i..];
    rest = rest.trim_end_matches(is_c_space);
    if rest.is_empty() {
        return r;
    }

    if is_known_unit(rest) {
        r.q.unit = rest.to_string();
        return r;
    }
    // prefix + unit; prefixes are one byte, except the two-byte micro signs
    let rb = rest.as_bytes();
    for plen in [1usize, 2] {
        if rb.len() < plen {
            continue;
        }
        let Some(f) = prefix_factor(&rb[..plen]) else {
            continue;
        };
        let unit = &rest[plen..];
        if unit.is_empty() {
            r.q.value *= f;
            r.q.has_prefix = true;
            return r;
        }
        if is_known_unit(unit) {
            r.q.value *= f;
            r.q.unit = unit.to_string();
            r.q.has_prefix = true;
            return r;
        }
    }
    // Something follows the number that is not a unit. If it starts with a
    // digit or sign, the whole thing is malformed ("1.2.3", "5 6").
    let first = rb[0];
    if first.is_ascii_digit() || first == b'.' || first == b'+' || first == b'-' {
        r.error = Some(QuantityError::Malformed);
        r.bad_offset = i;
        return r;
    }
    r.error = Some(QuantityError::UnknownUnit);
    r.bad_unit = rest.to_string();
    r.bad_offset = i;
    r
}

/// Suggestion for an unknown unit (shared by several messages).
pub fn unit_suggestion(word: &str) -> String {
    suggest(word, &known_units())
}
