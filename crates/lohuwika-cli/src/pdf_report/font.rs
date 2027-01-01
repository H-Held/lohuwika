// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Own monospaced stroke font for the PDF report (LoHuWiKa#096): printable ASCII drawn as
//! polylines, embedded as a PDF Type 3 font. Own glyph data, so no font file with a foreign
//! licence is shipped.
//!
//! Glyph grid: x 0 to 8, y -4 to 16 (baseline 0, x-height 10, cap height 16). One glyph
//! cell is 600 font units wide (all glyphs), cap height 600 units.

/// Advance width of every glyph, font units (1000 per em).
pub(crate) const ADVANCE: f64 = 600.0;
/// First and last character code of the font.
pub(crate) const FIRST: u8 = 32;
pub(crate) const LAST: u8 = 126;

/// Polylines per glyph: points `x y` separated by spaces, polylines by `|`.
const GLYPHS: [&str; 95] = [
    "",                                                                      // ' '
    "4 16 4 4|4 1 4 0",                                                      // !
    "2 16 2 12|6 16 6 12",                                                   // "
    "2 0 3 16|5 0 6 16|0 5 8 5|0 11 8 11",                                   // #
    "8 13 6 14 2 14 0 12 0 10 2 8 6 8 8 6 8 3 6 2 2 2 0 3|4 16 4 0",         // $
    "0 0 8 16|0 13 0 16 3 16 3 13 0 13|5 0 5 3 8 3 8 0 5 0",                 // %
    "8 0 1 10 1 14 3 16 5 16 6 14 6 12 0 5 0 2 2 0 5 0 8 4",                 // &
    "4 16 4 12",                                                             // '
    "6 17 3 13 3 3 6 -1",                                                    // (
    "2 17 5 13 5 3 2 -1",                                                    // )
    "4 13 4 5|1 11 7 7|1 7 7 11",                                            // *
    "4 12 4 2|0 7 8 7",                                                      // +
    "4 1 4 0 3 -2",                                                          // ,
    "1 7 7 7",                                                               // -
    "4 1 4 0",                                                               // .
    "0 -1 8 17",                                                             // /
    "2 0 6 0 8 2 8 14 6 16 2 16 0 14 0 2 2 0|1 2 7 14",                      // 0
    "2 13 5 16 5 0|2 0 8 0",                                                 // 1
    "0 14 2 16 6 16 8 14 8 10 0 0 8 0",                                      // 2
    "0 14 2 16 6 16 8 14 8 10 6 8 8 6 8 2 6 0 2 0 0 2|3 8 6 8",              // 3
    "6 0 6 16 0 5 8 5",                                                      // 4
    "8 16 0 16 0 9 6 9 8 7 8 2 6 0 2 0 0 2",                                 // 5
    "7 16 3 16 0 12 0 2 2 0 6 0 8 2 8 7 6 9 2 9 0 7",                        // 6
    "0 16 8 16 3 0",                                                         // 7
    "2 8 0 10 0 14 2 16 6 16 8 14 8 10 6 8 2 8 0 6 0 2 2 0 6 0 8 2 8 6 6 8", // 8
    "8 9 6 7 2 7 0 9 0 14 2 16 6 16 8 14 8 4 5 0 1 0",                       // 9
    "4 10 4 9|4 1 4 0",                                                      // :
    "4 10 4 9|4 1 4 0 3 -2",                                                 // ;
    "7 13 1 7 7 1",                                                          // <
    "1 9 7 9|1 5 7 5",                                                       // =
    "1 13 7 7 1 1",                                                          // >
    "0 14 2 16 6 16 8 14 8 11 4 7 4 4|4 1 4 0",                              // ?
    "6 5 6 10 3 10 2 8 2 6 3 5 6 5 8 7 8 14 6 16 2 16 0 14 0 2 2 0 7 0",     // @
    "0 0 0 12 4 16 8 12 8 0|0 7 8 7",                                        // A
    "0 0 0 16 6 16 8 14 8 10 6 8 0 8|6 8 8 6 8 2 6 0 0 0",                   // B
    "8 14 6 16 2 16 0 14 0 2 2 0 6 0 8 2",                                   // C
    "0 0 0 16 5 16 8 13 8 3 5 0 0 0",                                        // D
    "8 16 0 16 0 0 8 0|0 8 6 8",                                             // E
    "8 16 0 16 0 0|0 8 6 8",                                                 // F
    "8 14 6 16 2 16 0 14 0 2 2 0 6 0 8 2 8 7 4 7",                           // G
    "0 0 0 16|8 0 8 16|0 8 8 8",                                             // H
    "2 16 6 16|4 16 4 0|2 0 6 0",                                            // I
    "4 16 8 16|6 16 6 2 4 0 2 0 0 2 0 4",                                    // J
    "0 0 0 16|8 16 0 6|3 9 8 0",                                             // K
    "0 16 0 0 8 0",                                                          // L
    "0 0 0 16 4 8 8 16 8 0",                                                 // M
    "0 0 0 16 8 0 8 16",                                                     // N
    "2 0 6 0 8 2 8 14 6 16 2 16 0 14 0 2 2 0",                               // O
    "0 0 0 16 6 16 8 14 8 10 6 8 0 8",                                       // P
    "2 0 6 0 8 2 8 14 6 16 2 16 0 14 0 2 2 0|5 4 8 0",                       // Q
    "0 0 0 16 6 16 8 14 8 10 6 8 0 8|4 8 8 0",                               // R
    "8 14 6 16 2 16 0 14 0 10 2 8 6 8 8 6 8 2 6 0 2 0 0 2",                  // S
    "0 16 8 16|4 16 4 0",                                                    // T
    "0 16 0 2 2 0 6 0 8 2 8 16",                                             // U
    "0 16 4 0 8 16",                                                         // V
    "0 16 2 0 4 8 6 0 8 16",                                                 // W
    "0 16 8 0|0 0 8 16",                                                     // X
    "0 16 4 8 8 16|4 8 4 0",                                                 // Y
    "0 16 8 16 0 0 8 0",                                                     // Z
    "6 17 3 17 3 -1 6 -1",                                                   // [
    "0 17 8 -1",                                                             // backslash
    "2 17 5 17 5 -1 2 -1",                                                   // ]
    "1 11 4 16 7 11",                                                        // ^
    "0 -3 8 -3",                                                             // _
    "3 16 5 13",                                                             // `
    "1 10 6 10 8 8 8 0|8 5 2 5 0 3 0 2 2 0 6 0 8 2",                         // a
    "0 16 0 0|0 7 3 10 6 10 8 8 8 2 6 0 3 0 0 3",                            // b
    "8 8 6 10 2 10 0 8 0 2 2 0 6 0 8 2",                                     // c
    "8 16 8 0|8 7 5 10 2 10 0 8 0 2 2 0 5 0 8 3",                            // d
    "0 5 8 5 8 8 6 10 2 10 0 8 0 2 2 0 7 0",                                 // e
    "8 15 7 16 5 16 3 14 3 0|0 10 7 10",                                     // f
    "8 10 8 -2 6 -4 2 -4 0 -2|8 7 5 10 2 10 0 8 0 3 2 1 5 1 8 4",            // g
    "0 16 0 0|0 7 3 10 6 10 8 8 8 0",                                        // h
    "2 10 4 10 4 0|2 0 6 0|4 13 4 14",                                       // i
    "2 10 5 10 5 -2 3 -4 1 -4|5 13 5 14",                                    // j
    "0 16 0 0|7 10 0 4|3 6 8 0",                                             // k
    "2 16 4 16 4 0|2 0 6 0",                                                 // l
    "0 10 0 0|0 8 1 10 3 10 4 8 4 0|4 8 5 10 7 10 8 8 8 0",                  // m
    "0 10 0 0|0 7 3 10 6 10 8 8 8 0",                                        // n
    "2 0 6 0 8 2 8 8 6 10 2 10 0 8 0 2 2 0",                                 // o
    "0 10 0 -4|0 7 3 10 6 10 8 8 8 2 6 0 3 0 0 3",                           // p
    "8 10 8 -4|8 7 5 10 2 10 0 8 0 2 2 0 5 0 8 3",                           // q
    "0 10 0 0|0 6 4 10 8 10",                                                // r
    "8 9 6 10 2 10 0 8 0 7 2 5 6 5 8 3 8 1 6 0 2 0 0 1",                     // s
    "3 15 3 2 5 0 7 0 8 1|0 10 7 10",                                        // t
    "0 10 0 2 2 0 5 0 8 3|8 10 8 0",                                         // u
    "0 10 4 0 8 10",                                                         // v
    "0 10 2 0 4 7 6 0 8 10",                                                 // w
    "0 10 8 0|0 0 8 10",                                                     // x
    "0 10 4 0|8 10 3 -3 1 -4 0 -4",                                          // y
    "0 10 8 10 0 0 8 0",                                                     // z
    "6 17 4 16 4 9 2 8 4 7 4 0 6 -1",                                        // {
    "4 17 4 -1",                                                             // |
    "2 17 4 16 4 9 6 8 4 7 4 0 2 -1",                                        // }
    "0 7 2 9 6 7 8 9",                                                       // ~
];

/// Font units per grid step: x and y.
const X_UNIT: f64 = 50.0;
const Y_UNIT: f64 = 37.5;
/// Left side bearing in font units (glyph box 400 wide inside the 600 cell).
const LEFT: f64 = 100.0;

/// The polylines of glyph `c` in font units, or `None` outside 32 to 126.
pub(crate) fn polylines(c: u8) -> Option<Vec<Vec<(f64, f64)>>> {
    if !(FIRST..=LAST).contains(&c) {
        return None;
    }
    let spec = GLYPHS[usize::from(c - FIRST)];
    let mut lines = Vec::new();
    for part in spec.split('|').filter(|p| !p.trim().is_empty()) {
        let nums: Vec<f64> = part
            .split_whitespace()
            .filter_map(|n| n.parse::<f64>().ok())
            .collect();
        let pts: Vec<(f64, f64)> = nums
            .chunks_exact(2)
            .map(|p| (LEFT + p[0] * X_UNIT, p[1] * Y_UNIT))
            .collect();
        lines.push(pts);
    }
    Some(lines)
}

/// The glyph procedure of `c` for a Type 3 font: width, line style, the strokes.
/// `weight` is the stroke width in font units.
pub(crate) fn glyph_stream(c: u8, weight: f64) -> String {
    use std::fmt::Write as _;
    let mut s = format!(
        "{} 0 d0\n{} w 1 J 1 j\n",
        super::pdf::n(ADVANCE),
        super::pdf::n(weight)
    );
    for line in polylines(c).unwrap_or_default() {
        for (k, (x, y)) in line.iter().enumerate() {
            let op = if k == 0 { "m" } else { "l" };
            let _ = writeln!(s, "{} {} {op}", super::pdf::n(*x), super::pdf::n(*y));
        }
        if line.len() == 1 {
            let (x, y) = line[0];
            let _ = writeln!(s, "{} {} l", super::pdf::n(x), super::pdf::n(y));
        }
        if !line.is_empty() {
            s.push_str("S\n");
        }
    }
    s
}

/// Width of `text` in points at font size `size` (every character one cell).
pub(crate) fn width(text: &str, size: f64) -> f64 {
    text.chars().count() as f64 * ADVANCE / 1000.0 * size
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every glyph except the space has strokes, every polyline has whole point pairs inside
    /// the cell.
    #[test]
    fn every_glyph_parses_inside_its_cell() {
        for c in FIRST..=LAST {
            let spec = GLYPHS[usize::from(c - FIRST)];
            let lines = polylines(c).expect("in range");
            assert_eq!(lines.is_empty(), c == b' ', "glyph {}", c as char);
            for part in spec.split('|').filter(|p| !p.trim().is_empty()) {
                let n = part.split_whitespace().count();
                assert!(n >= 4 && n % 2 == 0, "glyph {}: {part}", c as char);
                assert!(
                    part.split_whitespace().all(|v| v.parse::<f64>().is_ok()),
                    "glyph {}: {part}",
                    c as char
                );
            }
            for (x, y) in lines.iter().flatten() {
                assert!((0.0..=ADVANCE).contains(x), "glyph {} x {x}", c as char);
                assert!((-200.0..=700.0).contains(y), "glyph {} y {y}", c as char);
            }
        }
    }

    #[test]
    fn codes_outside_ascii_have_no_glyph() {
        assert!(polylines(31).is_none());
        assert!(polylines(127).is_none());
        assert_eq!(width("abc", 10.0), 18.0);
    }

    #[test]
    fn a_space_and_an_unknown_code_draw_nothing() {
        for c in [b' ', 31, 127] {
            assert_eq!(glyph_stream(c, 60.0), "600 0 d0\n60 w 1 J 1 j\n", "{c}");
        }
        // '-' is one line from grid x 1 to 7 at y 7: 100 + 50 x, 37.5 y.
        assert_eq!(
            glyph_stream(b'-', 60.0),
            "600 0 d0\n60 w 1 J 1 j\n150 262.5 m\n450 262.5 l\nS\n"
        );
    }
}
