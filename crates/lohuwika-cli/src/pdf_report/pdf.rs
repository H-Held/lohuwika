// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Minimal PDF 1.7 writer (LoHuWiKa#096): pages with lines, rectangles and text in the own
//! Type 3 stroke font ([`super::font`]). Uncompressed streams, fixed number format, no ID
//! and no time except the given date, so the same input gives the same bytes.

use std::fmt::Write as _;

use super::font;

/// A4 portrait in points.
pub(crate) const PAGE_W: f64 = 595.28;
pub(crate) const PAGE_H: f64 = 841.89;

/// Number with at most 2 decimals, trailing zeros removed (`-0` written as `0`).
pub(crate) fn n(v: f64) -> String {
    let v = if v.is_finite() { v } else { 0.0 };
    let mut s = format!("{v:.2}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_owned();
    }
    s
}

/// PDF string literal: `(`, `)` and `\` escaped; characters outside 32 to 126 become `?`.
fn literal(text: &str) -> String {
    let mut s = String::with_capacity(text.len() + 2);
    s.push('(');
    for c in text.chars() {
        match c {
            '(' | ')' | '\\' => {
                s.push('\\');
                s.push(c);
            }
            c if (' '..='~').contains(&c) => s.push(c),
            _ => s.push('?'),
        }
    }
    s.push(')');
    s
}

/// RGB colour, components 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rgb(pub f64, pub f64, pub f64);

pub(crate) const BLACK: Rgb = Rgb(0.0, 0.0, 0.0);

/// Drawing commands of one page.
#[derive(Default)]
pub(crate) struct Page {
    ops: String,
}

impl Page {
    fn op(&mut self, text: &str) {
        self.ops.push_str(text);
        self.ops.push('\n');
    }

    /// Black text at baseline `(x, y)`; `bold` selects the heavier font. The glyphs are
    /// strokes, so the stroke colour is set to black for the text only.
    pub(crate) fn text(&mut self, x: f64, y: f64, size: f64, bold: bool, text: &str) {
        let f = if bold { "F2" } else { "F1" };
        let _ = writeln!(
            self.ops,
            "q 0 0 0 RG BT /{f} {} Tf {} {} Td {} Tj ET Q",
            n(size),
            n(x),
            n(y),
            literal(text)
        );
    }

    /// Text with its right end at `x`.
    pub(crate) fn text_right(&mut self, x: f64, y: f64, size: f64, bold: bool, text: &str) {
        self.text(x - font::width(text, size), y, size, bold, text);
    }

    /// Text centred on `x`.
    pub(crate) fn text_center(&mut self, x: f64, y: f64, size: f64, bold: bool, text: &str) {
        self.text(x - font::width(text, size) / 2.0, y, size, bold, text);
    }

    /// Text rotated by 90 degrees (reading upwards), centred on `y`.
    pub(crate) fn text_up(&mut self, x: f64, y: f64, size: f64, text: &str) {
        let y0 = y - font::width(text, size) / 2.0;
        let _ = writeln!(
            self.ops,
            "q 0 0 0 RG BT /F1 {} Tf 0 1 -1 0 {} {} Tm {} Tj ET Q",
            n(size),
            n(x),
            n(y0),
            literal(text)
        );
    }

    pub(crate) fn stroke_color(&mut self, c: Rgb) {
        self.op(&format!("{} {} {} RG", n(c.0), n(c.1), n(c.2)));
    }

    pub(crate) fn fill_color(&mut self, c: Rgb) {
        self.op(&format!("{} {} {} rg", n(c.0), n(c.1), n(c.2)));
    }

    pub(crate) fn line_width(&mut self, w: f64) {
        self.op(&format!("{} w", n(w)));
    }

    /// Dash pattern `on off`; `None` for solid lines.
    pub(crate) fn dash(&mut self, pattern: Option<(f64, f64)>) {
        match pattern {
            Some((a, b)) => self.op(&format!("[{} {}] 0 d", n(a), n(b))),
            None => self.op("[] 0 d"),
        }
    }

    pub(crate) fn line(&mut self, x0: f64, y0: f64, x1: f64, y1: f64) {
        self.op(&format!("{} {} m {} {} l S", n(x0), n(y0), n(x1), n(y1)));
    }

    /// Open polyline through `points` (nothing for fewer than 2 points).
    pub(crate) fn polyline(&mut self, points: &[(f64, f64)]) {
        if points.len() < 2 {
            return;
        }
        for (k, (x, y)) in points.iter().enumerate() {
            let op = if k == 0 { "m" } else { "l" };
            let _ = writeln!(self.ops, "{} {} {op}", n(*x), n(*y));
        }
        self.op("S");
    }

    pub(crate) fn rect_fill(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.op(&format!("{} {} {} {} re f", n(x), n(y), n(w), n(h)));
    }

    pub(crate) fn rect_stroke(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.op(&format!("{} {} {} {} re S", n(x), n(y), n(w), n(h)));
    }

    /// Save the graphics state and clip to a rectangle; end with [`Page::restore`].
    pub(crate) fn clip(&mut self, x: f64, y: f64, w: f64, h: f64) {
        self.op(&format!("q {} {} {} {} re W n", n(x), n(y), n(w), n(h)));
    }

    pub(crate) fn restore(&mut self) {
        self.op("Q");
    }
}

/// Document information.
pub(crate) struct Info {
    pub title: String,
    pub producer: String,
    /// `D:YYYYMMDDHHmmSSZ`.
    pub date: String,
}

/// Stroke width of the regular and the bold font, font units.
const WEIGHTS: [f64; 2] = [60.0, 110.0];

/// The whole file: catalog, page tree, info, two Type 3 fonts with their glyphs, pages.
pub(crate) fn write(pages: &[Page], info: &Info) -> Vec<u8> {
    // Object numbers: 1 catalog, 2 page tree, 3 info, 4 and 5 fonts, then the glyphs of
    // both fonts, then per page the page and its content stream.
    let glyphs = usize::from(font::LAST - font::FIRST) + 1;
    let glyph_base = 6;
    let page_base = glyph_base + 2 * glyphs;
    let mut objs: Vec<Vec<u8>> = Vec::new();
    objs.push(b"<< /Type /Catalog /Pages 2 0 R >>".to_vec());
    let kids: Vec<String> = (0..pages.len())
        .map(|k| format!("{} 0 R", page_base + 2 * k))
        .collect();
    objs.push(
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        )
        .into_bytes(),
    );
    objs.push(
        format!(
            "<< /Title {} /Producer {} /Creator {} /CreationDate {} /ModDate {} >>",
            literal(&info.title),
            literal(&info.producer),
            literal(&info.producer),
            literal(&info.date),
            literal(&info.date)
        )
        .into_bytes(),
    );
    for (k, name) in ["LoHuWiKaStroke", "LoHuWiKaStrokeBold"].iter().enumerate() {
        let first_glyph = glyph_base + k * glyphs;
        let mut procs = String::new();
        let mut diffs = String::new();
        for (i, c) in (font::FIRST..=font::LAST).enumerate() {
            let _ = write!(procs, " /g{c} {} 0 R", first_glyph + i);
            let _ = write!(diffs, " /g{c}");
        }
        let widths = vec![n(font::ADVANCE); glyphs].join(" ");
        objs.push(
            format!(
                "<< /Type /Font /Subtype /Type3 /Name /{name} /FontBBox [0 -200 600 700] \
                 /FontMatrix [0.001 0 0 0.001 0 0] /CharProcs <<{procs} >> \
                 /Encoding << /Type /Encoding /Differences [{}{diffs}] >> \
                 /FirstChar {} /LastChar {} /Widths [{widths}] /Resources << >> >>",
                font::FIRST,
                font::FIRST,
                font::LAST
            )
            .into_bytes(),
        );
    }
    for weight in WEIGHTS {
        for c in font::FIRST..=font::LAST {
            objs.push(stream(&font::glyph_stream(c, weight)));
        }
    }
    for (k, page) in pages.iter().enumerate() {
        let content = page_base + 2 * k + 1;
        objs.push(
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] \
                 /Resources << /Font << /F1 4 0 R /F2 5 0 R >> >> /Contents {content} 0 R >>",
                n(PAGE_W),
                n(PAGE_H)
            )
            .into_bytes(),
        );
        objs.push(stream(&page.ops));
    }

    let mut out: Vec<u8> = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut offsets = Vec::with_capacity(objs.len());
    for (k, body) in objs.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n", k + 1).as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    }
    let xref = out.len();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for off in offsets {
        let _ = writeln!(table, "{off:010} 00000 n ");
    }
    let _ = write!(
        table,
        "trailer\n<< /Size {} /Root 1 0 R /Info 3 0 R >>\nstartxref\n{xref}\n%%EOF\n",
        objs.len() + 1
    );
    out.extend_from_slice(table.as_bytes());
    out
}

/// Stream object with its exact length.
fn stream(data: &str) -> Vec<u8> {
    let mut v = format!("<< /Length {} >>\nstream\n", data.len()).into_bytes();
    v.extend_from_slice(data.as_bytes());
    v.extend_from_slice(b"\nendstream");
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_literals() {
        assert_eq!(n(1.0), "1");
        assert_eq!(n(-0.001), "0");
        assert_eq!(n(2.345), "2.35");
        assert_eq!(n(f64::NAN), "0");
        assert_eq!(literal("a(b)\\c\u{e4}"), "(a\\(b\\)\\\\c?)");
    }

    /// Every xref offset points at its `n 0 obj` line; `startxref` points at `xref`.
    #[test]
    fn cross_reference_offsets_are_exact() {
        let mut p = Page::default();
        p.text(10.0, 10.0, 12.0, false, "Hello");
        let bytes = write(
            &[p],
            &Info {
                title: "t".into(),
                producer: "LoHuWiKa".into(),
                date: "D:20260101000000Z".into(),
            },
        );
        let tail = |at: usize| String::from_utf8_lossy(&bytes[at..]).into_owned();
        let pos = bytes
            .windows(10)
            .rposition(|w| w == b"startxref\n")
            .expect("startxref");
        let start: usize = tail(pos + 10)
            .lines()
            .next()
            .and_then(|t| t.parse().ok())
            .expect("offset");
        assert!(bytes[start..].starts_with(b"xref\n"));
        let mut objects = 0;
        for (k, line) in tail(start).lines().skip(3).enumerate() {
            if line.starts_with("trailer") {
                break;
            }
            let off: usize = line[..10].parse().expect("offset");
            assert!(
                bytes[off..].starts_with(format!("{} 0 obj\n", k + 1).as_bytes()),
                "object {}",
                k + 1
            );
            objects += 1;
        }
        // Catalog, pages, info, 2 fonts, 2 x 95 glyphs, page and content.
        assert_eq!(objects, 5 + 190 + 2);
    }

    #[test]
    fn whole_numbers_keep_their_zeros() {
        assert_eq!(n(100.0), "100");
        assert_eq!(n(-10.5), "-10.5");
        assert_eq!(n(f64::INFINITY), "0");
    }

    #[test]
    fn a_polyline_needs_two_points() {
        let mut p = Page::default();
        p.polyline(&[]);
        p.polyline(&[(1.0, 2.0)]);
        assert_eq!(p.ops, "");
        p.polyline(&[(1.0, 2.0), (3.0, 4.0)]);
        assert_eq!(p.ops, "1 2 m\n3 4 l\nS\n");
    }

    #[test]
    fn control_characters_cannot_end_a_string() {
        assert_eq!(literal("a\nb\u{7f}"), "(a?b?)");
    }
}
