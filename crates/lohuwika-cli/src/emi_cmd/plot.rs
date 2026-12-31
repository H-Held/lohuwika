// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Image of a spectrum with its limit lines for `lohuwika emi --png` (LoHuWiKa#105).

use lohuwika_core::emi::{Level, BAND};

use super::limit::Limit;
use super::Detector;
use crate::pdf_report::font;

type Colour = [u8; 3];

const SIZE: (usize, usize) = (1200, 760);
/// Plot area: left, top, right, bottom.
const AREA: (f64, f64, f64, f64) = (80.0, 70.0, 1170.0, 700.0);
const BLACK: Colour = [0, 0, 0];
const GRID: Colour = [222, 222, 222];
/// Height of the level axis, dB.
const SPAN: f64 = 100.0;
/// Frequencies at least this many pixels apart are lines of their own, else a curve.
const APART: f64 = 10.0;

/// Colour of a detector, for its levels and its limit.
fn colour(d: Detector) -> Colour {
    match d {
        Detector::Peak => [90, 90, 90],
        Detector::QuasiPeak => [26, 77, 204],
        Detector::Average => [214, 118, 0],
    }
}

struct Image {
    rgb: Vec<u8>,
}

impl Image {
    /// A dot of `size` x `size` pixels around a point; nothing outside of the image.
    fn dot(&mut self, x: f64, y: f64, size: i64, c: Colour) {
        // Points lie in or near the image.
        #[allow(clippy::cast_possible_truncation)]
        let (x, y) = (x.round() as i64 - size / 2, y.round() as i64 - size / 2);
        for (i, j) in (0..size).flat_map(|i| (0..size).map(move |j| (i, j))) {
            let (Ok(px), Ok(py)) = (usize::try_from(x + i), usize::try_from(y + j)) else {
                continue;
            };
            if px < SIZE.0 && py < SIZE.1 {
                let at = 3 * (py * SIZE.0 + px);
                self.rgb[at..at + 3].copy_from_slice(&c);
            }
        }
    }

    fn line(&mut self, a: (f64, f64), b: (f64, f64), size: i64, c: Colour) {
        let steps = (b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil().max(1.0);
        let mut k = 0.0;
        while k <= steps {
            let part = k / steps;
            self.dot(a.0 + (b.0 - a.0) * part, a.1 + (b.1 - a.1) * part, size, c);
            k += 1.0;
        }
    }

    /// Text with its left end at `x`, base line at `y`.
    fn text(&mut self, x: f64, y: f64, height: f64, text: &str, c: Colour) {
        let scale = height / 1000.0;
        for (i, ch) in text.chars().enumerate() {
            let left = x + i as f64 * font::ADVANCE * scale;
            let code = u8::try_from(ch).unwrap_or(b'?');
            for stroke in font::polylines(code).unwrap_or_default() {
                let at = |p: (f64, f64)| (left + p.0 * scale, y - p.1 * scale);
                for w in stroke.windows(2) {
                    self.line(at(w[0]), at(w[1]), 1, c);
                }
            }
        }
    }
}

/// PNG file of the levels of `detectors` and the lines of `limit`.
pub(super) fn png(
    title: &str,
    levels: &[Level],
    detectors: &[Detector],
    limit: Option<&Limit>,
) -> Vec<u8> {
    let mut im = Image {
        rgb: vec![255; SIZE.0 * SIZE.1 * 3],
    };
    let segments = || limit.iter().flat_map(|l| &l.segments);
    let limits = segments().flat_map(|s| s.points.iter().map(|p| p.1));
    let shown = levels
        .iter()
        .flat_map(|l| detectors.iter().filter_map(|d| d.of(l)));
    let top = shown.chain(limits).fold(f64::NEG_INFINITY, f64::max);
    let top = ((top + 5.0) / 10.0).ceil() * 10.0;
    let ln = lohuwika_math::ln;
    let x = |f: f64| AREA.0 + (AREA.2 - AREA.0) * ln(f / BAND.0) / ln(BAND.1 / BAND.0);
    let y = |v: f64| AREA.1 + (AREA.3 - AREA.1) * ((top - v) / SPAN).clamp(0.0, 1.0);

    for mhz in [0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]
        .into_iter()
        .chain((1..=9).map(f64::from))
        .chain([10.0, 20.0])
    {
        im.line((x(mhz * 1e6), AREA.1), (x(mhz * 1e6), AREA.3), 1, GRID);
    }
    for k in 0..=10 {
        let v = top - 10.0 * f64::from(k);
        im.line((AREA.0, y(v)), (AREA.2, y(v)), 1, GRID);
        im.text(AREA.0 - 45.0, y(v) + 5.0, 16.0, &format!("{v:>4}"), BLACK);
    }
    for mhz in [0.15, 0.5, 1.0, 2.0, 5.0, 10.0, 30.0] {
        let label = mhz.to_string();
        let half = font::width(&label, 16.0) / 2.0;
        im.text(x(mhz * 1e6) - half, AREA.3 + 20.0, 16.0, &label, BLACK);
    }
    im.text(AREA.0, 30.0, 20.0, title, BLACK);
    im.text(AREA.0 - 70.0, 60.0, 16.0, "dBuV", BLACK);
    im.text(AREA.2 - 30.0, AREA.3 + 42.0, 16.0, "MHz", BLACK);

    for (i, &d) in detectors.iter().enumerate() {
        let c = colour(d);
        let line: Vec<(f64, f64)> = levels
            .iter()
            .filter_map(|l| Some((x(l.freq_hz), y(d.of(l)?))))
            .collect();
        // Side by side: the detectors often agree.
        let beside = 3.0 * i as f64;
        for (k, p) in line.iter().enumerate() {
            match line.get(k + 1) {
                Some(next) if next.0 - p.0 < APART => im.line(*p, *next, 1, c),
                _ if k > 0 && p.0 - line[k - 1].0 < APART => {}
                _ => im.line((p.0 + beside, AREA.3), (p.0 + beside, p.1), 2, c),
            }
        }
        let left = AREA.0 + 150.0 * i as f64;
        im.line((left, 52.0), (left + 30.0, 52.0), 3, c);
        im.text(left + 38.0, 58.0, 16.0, d.name(), c);
    }
    for s in segments().filter(|s| detectors.contains(&s.detector)) {
        for w in s.points.windows(2) {
            let at = |p: (f64, f64)| (x(p.0.clamp(BAND.0, BAND.1)), y(p.1));
            // With a white border: also seen in front of the levels.
            im.line(at(w[0]), at(w[1]), 7, [255; 3]);
            im.line(at(w[0]), at(w[1]), 3, colour(s.detector));
        }
    }
    if let Some(l) = limit {
        let left = AREA.0 + 150.0 * detectors.len() as f64;
        im.text(left, 58.0, 16.0, &format!("thick: limit {}", l.name), BLACK);
    }
    for (a, b) in [
        ((AREA.0, AREA.1), (AREA.2, AREA.1)),
        ((AREA.0, AREA.3), (AREA.2, AREA.3)),
        ((AREA.0, AREA.1), (AREA.0, AREA.3)),
        ((AREA.2, AREA.1), (AREA.2, AREA.3)),
    ] {
        im.line(a, b, 1, BLACK);
    }
    lohuwika_layout::png::encode_rgb(SIZE.0, SIZE.1, &im.rgb)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Image {
        Image {
            rgb: vec![255; SIZE.0 * SIZE.1 * 3],
        }
    }

    /// Pixels that are not white, as `(x, y)`.
    fn painted(im: &Image) -> Vec<(usize, usize)> {
        im.rgb
            .chunks(3)
            .enumerate()
            .filter(|(_, c)| *c != [255; 3])
            .map(|(k, _)| (k % SIZE.0, k / SIZE.0))
            .collect()
    }

    #[test]
    fn a_line_covers_both_ends() {
        let mut im = blank();
        im.line((10.0, 20.0), (13.0, 20.0), 1, BLACK);
        assert_eq!(painted(&im), [(10, 20), (11, 20), (12, 20), (13, 20)]);
    }

    #[test]
    fn a_dot_at_the_corner_is_cut_at_the_edge() {
        let mut im = blank();
        // 3 x 3 around (0, 0): only the four pixels inside.
        im.dot(0.0, 0.0, 3, BLACK);
        assert_eq!(painted(&im), [(0, 0), (1, 0), (0, 1), (1, 1)]);
    }

    #[test]
    fn a_dot_outside_of_the_image_paints_nothing() {
        let mut im = blank();
        for (x, y) in [(-5.0, 10.0), (10.0, -5.0), (1205.0, 10.0), (10.0, 765.0)] {
            im.dot(x, y, 3, BLACK);
        }
        assert_eq!(painted(&im), []);
    }
}
