// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Text encoding and lines of `.asc` and `.asy` files.

use std::path::Path;

use super::{AscError, Result};

/// The characters of the bytes 0x80 to 0x9F in Windows-1252; `\0`: undefined.
const WINDOWS_1252: [char; 32] = [
    '€', '\0', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\0', 'Ž', '\0', '\0', '‘',
    '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\0', 'ž', 'Ÿ',
];

/// Text of `file`: UTF-8, UTF-16LE or Windows-1252. The micro sign becomes `u`.
pub(super) fn text(file: &Path) -> Result<String> {
    let bytes = std::fs::read(file)
        .map_err(|e| AscError::new("E1104", format!("{}: cannot read: {e}", file.display())))?;
    let text = decode(&bytes).ok_or_else(|| {
        AscError::new(
            "E1101",
            format!("{}: unknown text encoding", file.display()),
        )
    })?;
    Ok(text
        .trim_start_matches('\u{feff}')
        .replace(['\u{b5}', '\u{3bc}'], "u"))
}

fn decode(b: &[u8]) -> Option<String> {
    // Each file starts with ASCII, so its second byte is 0 in UTF-16LE.
    if b.starts_with(&[0xff, 0xfe]) || (b.len() > 1 && b[0] != 0 && b[1] == 0) {
        let units = b.chunks(2).map(|c| match c {
            [low, high] => Some(u16::from_le_bytes([*low, *high])),
            _ => None,
        });
        return String::from_utf16(&units.collect::<Option<Vec<_>>>()?).ok();
    }
    if b.contains(&0) {
        return None;
    }
    if let Ok(s) = std::str::from_utf8(b) {
        return Some(s.to_owned());
    }
    b.iter()
        .map(|&c| match c {
            0x80..=0x9f => Some(WINDOWS_1252[usize::from(c - 0x80)]).filter(|&c| c != '\0'),
            _ => Some(char::from(c)),
        })
        .collect()
}

pub(super) type Point = (i64, i64);

/// A symbol on the sheet.
pub(super) struct Placed {
    pub(super) symbol: String,
    pub(super) at: Point,
    /// Mirrored, and number of quarter turns.
    pub(super) orientation: (bool, u8),
    /// `SYMATTR` lines: name in lower case, value.
    pub(super) attributes: Vec<(String, String)>,
}

/// What a schematic file says.
#[derive(Default)]
pub(super) struct Sheet {
    pub(super) wires: Vec<(Point, Point)>,
    pub(super) flags: Vec<(Point, String)>,
    pub(super) symbols: Vec<Placed>,
    /// Logical lines of the directives, with the line in the file.
    pub(super) directives: Vec<(String, usize)>,
}

/// `Version` is the first word of both file types.
pub(super) fn has_version(text: &str) -> bool {
    let first = text.lines().find(|l| !l.trim().is_empty());
    first.is_some_and(|l| {
        l.split_whitespace()
            .next()
            .is_some_and(|w| w.eq_ignore_ascii_case("version"))
    })
}

/// The next word of `s` and the text after it.
pub(super) fn word(s: &str) -> (&str, &str) {
    let s = s.trim_start();
    let end = s.find(char::is_whitespace).unwrap_or(s.len());
    (&s[..end], s[end..].trim())
}

/// Sheets are far smaller; the limit keeps every sum and product inside `i64`.
const LARGEST: i64 = 100_000_000;

fn number(s: &str) -> Option<i64> {
    s.parse().ok().filter(|v: &i64| v.abs() <= LARGEST)
}

/// `x y` at the start of `s` and the rest.
pub(super) fn point(s: &str) -> Option<(Point, &str)> {
    let (x, rest) = word(s);
    let (y, rest) = word(rest);
    Some(((number(x)?, number(y)?), rest))
}

pub(super) fn sheet(text: &str, file: &str) -> Result<Sheet> {
    if !has_version(text) {
        return Err(AscError::new(
            "E1102",
            format!("{file}: not an LTspice schematic"),
        ));
    }
    let mut s = Sheet::default();
    for (k, line) in text.lines().enumerate() {
        let (key, rest) = word(line);
        let bad = || {
            let text = format!("{file} line {}: invalid {key} line", k + 1);
            AscError::new("E1106", text)
        };
        match key.to_ascii_uppercase().as_str() {
            "WIRE" => {
                let (a, rest) = point(rest).ok_or_else(bad)?;
                let (b, _) = point(rest).ok_or_else(bad)?;
                s.wires.push((a, b));
            }
            "FLAG" => {
                let (at, name) = point(rest).ok_or_else(bad)?;
                if name.is_empty() {
                    return Err(bad());
                }
                s.flags.push((at, name.to_owned()));
            }
            "SYMBOL" => {
                // The name may have spaces: the last three words are x, y and orientation.
                let (rest, turn) = rest.rsplit_once(char::is_whitespace).ok_or_else(bad)?;
                let (rest, y) = rest
                    .trim_end()
                    .rsplit_once(char::is_whitespace)
                    .ok_or_else(bad)?;
                let (name, x) = rest
                    .trim_end()
                    .rsplit_once(char::is_whitespace)
                    .ok_or_else(bad)?;
                let (Some(x), Some(y)) = (number(x), number(y)) else {
                    return Err(bad());
                };
                let orientation = orientation(turn).ok_or_else(|| {
                    let text = format!("{file} line {}: unknown orientation '{turn}'", k + 1);
                    AscError::new("E1103", text)
                })?;
                s.symbols.push(Placed {
                    symbol: name.trim().to_owned(),
                    at: (x, y),
                    orientation,
                    attributes: Vec::new(),
                });
            }
            "SYMATTR" => {
                let (name, value) = word(rest);
                if let Some(p) = s.symbols.last_mut() {
                    p.attributes.push(attribute(name, value));
                }
            }
            "TEXT" => {
                let (_, rest) = point(rest).ok_or_else(bad)?;
                let (_, rest) = word(rest);
                let (_, text) = word(rest);
                if let Some(d) = text.strip_prefix('!') {
                    s.directive(d, k + 1);
                }
            }
            _ => {}
        }
    }
    Ok(s)
}

/// `""` is the empty value.
pub(super) fn attribute(name: &str, value: &str) -> (String, String) {
    let value = if value == "\"\"" { "" } else { value };
    (name.to_ascii_lowercase(), value.to_owned())
}

fn orientation(s: &str) -> Option<(bool, u8)> {
    let turns = match s.get(1..)? {
        "0" => 0,
        "90" => 1,
        "180" => 2,
        "270" => 3,
        _ => return None,
    };
    match &s[..1] {
        "R" | "r" => Some((false, turns)),
        "M" | "m" => Some((true, turns)),
        _ => None,
    }
}

/// The text before a `;` that is not in a quoted file name.
fn without_comment(text: &str) -> &str {
    let mut quoted = false;
    let end = text.find(|c| {
        quoted ^= c == '"';
        c == ';' && !quoted
    });
    &text[..end.unwrap_or(text.len())]
}

impl Sheet {
    /// One text can hold several lines, separated by `\n` as two characters.
    fn directive(&mut self, text: &str, line: usize) {
        for part in text.split("\\n") {
            let part = without_comment(part).trim();
            if let (Some(more), Some((last, _))) =
                (part.strip_prefix('+'), self.directives.last_mut())
            {
                last.push(' ');
                last.push_str(more.trim());
            } else if !part.is_empty() && !part.starts_with('*') {
                self.directives.push((part.to_owned(), line));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str, mark: bool) -> Vec<u8> {
        let mark = mark.then_some(0xfeff);
        let units = mark.into_iter().chain(text.encode_utf16());
        units.flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn utf16_utf8_and_windows_1252_are_read() {
        assert_eq!(decode(&utf16("Ab", true)).as_deref(), Some("\u{feff}Ab"));
        assert_eq!(decode(&utf16("Ab", false)).as_deref(), Some("Ab"));
        assert_eq!(decode("µ".as_bytes()).as_deref(), Some("µ"));
        // Windows-1252: 0x80 is the euro sign, 0xB5 the micro sign.
        assert_eq!(decode(&[b'a', 0x80, 0xb5]).as_deref(), Some("a€µ"));
    }

    #[test]
    fn half_a_utf16_unit_a_nul_or_an_unused_byte_is_no_text() {
        assert_eq!(decode(&[0xff, 0xfe, b'a']), None);
        assert_eq!(decode(b"abc\0"), None);
        // 0x81 has no character in Windows-1252.
        assert_eq!(decode(&[b'a', 0x81]), None);
    }

    #[test]
    fn coordinates_beyond_the_limit_are_no_point() {
        assert_eq!(
            point("-100000000 100000000 x"),
            Some(((-LARGEST, LARGEST), "x"))
        );
        for text in ["100000001 0", "0 -100000001", "1", "1.5 0", ""] {
            assert_eq!(point(text), None, "'{text}'");
        }
    }

    #[test]
    fn orientations_are_r_or_m_with_a_right_angle() {
        assert_eq!(orientation("R0"), Some((false, 0)));
        assert_eq!(orientation("m270"), Some((true, 3)));
        for text in ["R45", "X90", "R", ""] {
            assert_eq!(orientation(text), None, "'{text}'");
        }
    }

    #[test]
    fn a_semicolon_in_a_quoted_name_is_no_comment() {
        assert_eq!(without_comment(".op ; x"), ".op ");
        assert_eq!(without_comment(".inc \"a;b\" ;c"), ".inc \"a;b\" ");
    }

    #[test]
    fn one_text_holds_several_directives_and_continuations() {
        let mut s = Sheet::default();
        s.directive(".tran 1m\\n+ uic\\n* note\\n\\n.op ; c", 7);
        let want = [(".tran 1m uic".to_owned(), 7), (".op".to_owned(), 7)];
        assert_eq!(s.directives, want);
        // Nothing to continue: the line stays as written.
        let mut s = Sheet::default();
        s.directive("+ uic", 1);
        assert_eq!(s.directives, [("+ uic".to_owned(), 1)]);
    }

    #[test]
    fn a_broken_line_names_its_number() {
        let message = |line: &str| {
            let text = format!("Version 4\n{line}\n");
            sheet(&text, "a.asc").map(|_| ()).expect_err(line)
        };
        for (line, key) in [
            ("WIRE 0 0 1", "WIRE"),
            ("FLAG 0 0", "FLAG"),
            ("SYMBOL res 0 R0", "SYMBOL"),
            ("TEXT 0", "TEXT"),
        ] {
            let e = message(line);
            let want = format!("a.asc line 2: invalid {key} line");
            assert_eq!((e.code, e.message), ("E1106", want), "{line}");
        }
        let e = message("SYMBOL res 0 0 R45");
        let want = "a.asc line 2: unknown orientation 'R45'".to_owned();
        assert_eq!((e.code, e.message), ("E1103", want));
    }
}
