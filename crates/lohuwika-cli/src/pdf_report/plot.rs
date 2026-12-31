// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Plots of the PDF report (LoHuWiKa#096): waveform over time, or the value against its limits.
//! Both have axes with units, a grid and a legend.

use super::font;
use super::pdf::{Page, Rgb, BLACK};

const GRID: Rgb = Rgb(0.85, 0.85, 0.85);
const LIMIT: Rgb = Rgb(0.8, 0.1, 0.1);
const VALUE: Rgb = Rgb(0.1, 0.55, 0.1);
const BAND: Rgb = Rgb(0.86, 0.95, 0.86);
/// Colours of the signal curves.
const SERIES: [Rgb; 4] = [
    Rgb(0.1, 0.3, 0.8),
    Rgb(0.9, 0.5, 0.0),
    Rgb(0.5, 0.2, 0.7),
    Rgb(0.0, 0.6, 0.7),
];
const TICK_SIZE: f64 = 7.0;
const LABEL_SIZE: f64 = 8.0;
/// At most this many points per curve (min and max per column keep the envelope).
const MAX_COLUMNS: usize = 1000;

/// `10^e` with the same bits on every system (LoHuWiKa#009).
fn pow10(e: i32) -> f64 {
    lohuwika_math::powi(10.0, e)
}

/// Decimal exponent of `|v|`: the `e` with `10^e <= |v| < 10^(e+1)` (`v` finite, not 0).
fn decade(v: f64) -> i32 {
    let v = v.abs();
    let mut e = 0;
    while e < 330 && pow10(e + 1) <= v {
        e += 1;
    }
    while e > -330 && pow10(e) > v {
        e -= 1;
    }
    e
}

/// Number with SI prefix and at most 4 significant digits: `2m`, `-1.5k`, `0`.
pub(crate) fn si(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return if v.is_finite() {
            "0".to_owned()
        } else {
            "-".to_owned()
        };
    }
    const PREFIX: [(i32, &str); 11] = [
        (-15, "f"),
        (-12, "p"),
        (-9, "n"),
        (-6, "u"),
        (-3, "m"),
        (0, ""),
        (3, "k"),
        (6, "M"),
        (9, "G"),
        (12, "T"),
        (15, "P"),
    ];
    let exp = decade(v);
    let e3 = (exp.div_euclid(3) * 3).clamp(-15, 15);
    let prefix = PREFIX.iter().find(|(e, _)| *e == e3).map_or("", |(_, p)| p);
    let scaled = v / pow10(e3);
    let mut s = format!("{scaled:.3}");
    while s.contains('.') && (s.ends_with('0') || s.ends_with('.')) {
        s.pop();
    }
    if s == "-0" {
        s = "0".to_owned();
    }
    format!("{s}{prefix}")
}

/// Tick positions of a linear axis over `[lo, hi]`: steps of 1, 2 or 5 times a power of ten,
/// about 5 to 10 ticks; the range is widened to whole steps.
pub(crate) fn ticks(lo: f64, hi: f64) -> (f64, f64, Vec<f64>) {
    let (lo, hi) = if hi > lo {
        (lo, hi)
    } else {
        let d = if lo == 0.0 { 1.0 } else { lo.abs() * 0.1 };
        (lo - d, lo + d)
    };
    let raw = (hi - lo) / 6.0;
    let mag = pow10(decade(raw));
    let step = [1.0, 2.0, 5.0, 10.0]
        .iter()
        .map(|f| f * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    let first = (lo / step).floor();
    let last = (hi / step).ceil();
    let count = (last - first) as usize;
    let list: Vec<f64> = (0..=count)
        .map(|k| {
            let t = (first + k as f64) * step;
            // Snap tiny rounding residues of zero.
            if t.abs() < step * 1e-9 {
                0.0
            } else {
                t
            }
        })
        .collect();
    (first * step, last * step, list)
}

/// Plot area on the page.
#[derive(Clone, Copy)]
pub(crate) struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// One horizontal level line (limit or value) in a waveform plot.
pub(crate) struct Level {
    pub label: String,
    pub value: f64,
    pub is_limit: bool,
}

/// One curve of a waveform plot.
pub(crate) struct Series {
    pub label: String,
    pub points: Vec<(f64, f64)>,
}

/// Keep at most `MAX_COLUMNS` columns of points: first, min and max per column, in time order.
fn decimate(points: &[(f64, f64)], x0: f64, x1: f64) -> Vec<(f64, f64)> {
    if points.len() <= 2 * MAX_COLUMNS || x1 <= x0 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(3 * MAX_COLUMNS);
    let mut k = 0;
    while k < points.len() {
        let col = (((points[k].0 - x0) / (x1 - x0)) * MAX_COLUMNS as f64).floor();
        let start = k;
        let (mut lo, mut hi) = (k, k);
        while k < points.len()
            && (((points[k].0 - x0) / (x1 - x0)) * MAX_COLUMNS as f64).floor() == col
        {
            if points[k].1 < points[lo].1 {
                lo = k;
            }
            if points[k].1 > points[hi].1 {
                hi = k;
            }
            k += 1;
        }
        let mut idx = vec![start, lo, hi, k - 1];
        idx.sort_unstable();
        idx.dedup();
        out.extend(idx.into_iter().map(|i| points[i]));
    }
    out
}

/// Grid, frame and tick labels of both axes; returns the mapping functions' ranges.
fn axes(page: &mut Page, a: Area, x: (f64, f64, &[f64]), y: (f64, f64, &[f64]), y_on: bool) {
    let (x0, x1, xt) = x;
    let (y0, y1, yt) = y;
    page.line_width(0.4);
    page.stroke_color(GRID);
    page.dash(None);
    for t in xt {
        let px = a.x + (t - x0) / (x1 - x0) * a.w;
        page.line(px, a.y, px, a.y + a.h);
    }
    if y_on {
        for t in yt {
            let py = a.y + (t - y0) / (y1 - y0) * a.h;
            page.line(a.x, py, a.x + a.w, py);
        }
    }
    page.stroke_color(BLACK);
    page.line_width(0.8);
    page.rect_stroke(a.x, a.y, a.w, a.h);
    for t in xt {
        let px = a.x + (t - x0) / (x1 - x0) * a.w;
        page.text_center(px, a.y - 10.0, TICK_SIZE, false, &si(*t));
    }
    if y_on {
        for t in yt {
            let py = a.y + (t - y0) / (y1 - y0) * a.h;
            page.text_right(a.x - 3.0, py - 2.5, TICK_SIZE, false, &si(*t));
        }
    }
}

/// Legend box in the upper right corner: `(label, colour, dashed)` per entry.
fn legend(page: &mut Page, a: Area, entries: &[(String, Rgb, bool)]) {
    if entries.is_empty() {
        return;
    }
    let longest = entries
        .iter()
        .map(|(l, _, _)| font::width(l, LABEL_SIZE))
        .fold(0.0, f64::max);
    let w = longest + 32.0;
    let h = entries.len() as f64 * 11.0 + 6.0;
    let (x, y) = (a.x + a.w - w - 4.0, a.y + a.h - h - 4.0);
    page.fill_color(Rgb(1.0, 1.0, 1.0));
    page.rect_fill(x, y, w, h);
    page.stroke_color(BLACK);
    page.line_width(0.5);
    page.dash(None);
    page.rect_stroke(x, y, w, h);
    for (k, (label, colour, dashed)) in entries.iter().enumerate() {
        let ly = y + h - 10.0 - k as f64 * 11.0;
        page.stroke_color(*colour);
        page.line_width(1.2);
        page.dash(if *dashed { Some((3.0, 2.0)) } else { None });
        page.line(x + 4.0, ly + 2.5, x + 22.0, ly + 2.5);
        page.dash(None);
        page.fill_color(BLACK);
        page.text(x + 26.0, ly, LABEL_SIZE, false, label);
    }
}

/// Waveform plot: curves over time, level lines, axis labels with units.
pub(crate) fn waveform(
    page: &mut Page,
    a: Area,
    series: &[Series],
    levels: &[Level],
    x_label: &str,
    y_label: &str,
) {
    let xs = series.iter().flat_map(|s| s.points.iter().map(|p| p.0));
    let (xmin, xmax) = xs.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });
    let ys = series
        .iter()
        .flat_map(|s| s.points.iter().map(|p| p.1))
        .chain(levels.iter().map(|l| l.value));
    let (ymin, ymax) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
        (lo.min(v), hi.max(v))
    });
    let (x0, x1) = if xmax > xmin {
        (xmin, xmax)
    } else {
        (0.0, 1.0)
    };
    let (_, _, xt) = ticks(x0, x1);
    let xt: Vec<f64> = xt.into_iter().filter(|t| *t >= x0 && *t <= x1).collect();
    let pad = (ymax - ymin).abs() * 0.05;
    let (y0, y1, yt) = ticks(ymin - pad, ymax + pad);
    axes(page, a, (x0, x1, &xt), (y0, y1, &yt), true);
    let map = |(x, y): (f64, f64)| {
        (
            a.x + (x - x0) / (x1 - x0) * a.w,
            a.y + (y - y0) / (y1 - y0) * a.h,
        )
    };
    page.clip(a.x, a.y, a.w, a.h);
    let mut entries = Vec::new();
    for (k, s) in series.iter().enumerate() {
        let colour = SERIES[k % SERIES.len()];
        page.stroke_color(colour);
        page.line_width(1.0);
        page.dash(None);
        let pts: Vec<(f64, f64)> = decimate(&s.points, x0, x1).into_iter().map(map).collect();
        page.polyline(&pts);
        entries.push((s.label.clone(), colour, false));
    }
    for l in levels {
        let colour = if l.is_limit { LIMIT } else { VALUE };
        page.stroke_color(colour);
        page.line_width(1.0);
        page.dash(Some((4.0, 3.0)));
        let (_, py) = map((x0, l.value));
        page.line(a.x, py, a.x + a.w, py);
        entries.push((l.label.clone(), colour, true));
    }
    page.dash(None);
    page.restore();
    legend(page, a, &entries);
    page.fill_color(BLACK);
    page.text_center(a.x + a.w / 2.0, a.y - 24.0, LABEL_SIZE, false, x_label);
    page.text_up(a.x - 34.0, a.y + a.h / 2.0, LABEL_SIZE, y_label);
}

/// Limit chart: horizontal value axis with the pass band, the limits and the value.
pub(crate) fn limits(
    page: &mut Page,
    a: Area,
    value: Option<f64>,
    min: Option<f64>,
    max: Option<f64>,
    x_label: &str,
) {
    let known: Vec<f64> = [value, min, max].into_iter().flatten().collect();
    let lo = known.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = known.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let (lo, hi) = if known.is_empty() {
        (0.0, 1.0)
    } else {
        (lo, hi)
    };
    let pad = if hi > lo {
        (hi - lo) * 0.25
    } else {
        lo.abs().max(1.0) * 0.1
    };
    let (x0, x1, xt) = ticks(lo - pad, hi + pad);
    axes(page, a, (x0, x1, &xt), (0.0, 1.0, &[]), false);
    let px = |v: f64| a.x + (v - x0) / (x1 - x0) * a.w;
    let mut entries = Vec::new();
    if min.is_some() || max.is_some() {
        let left = min.map_or(a.x, px);
        let right = max.map_or(a.x + a.w, px);
        page.fill_color(BAND);
        page.rect_fill(left, a.y + 0.5, (right - left).max(0.0), a.h - 1.0);
        entries.push(("pass band".to_owned(), BAND, false));
        page.stroke_color(LIMIT);
        page.line_width(1.2);
        page.dash(Some((4.0, 3.0)));
        for v in [min, max].into_iter().flatten() {
            page.line(px(v), a.y, px(v), a.y + a.h);
        }
        page.dash(None);
        entries.push(("limit".to_owned(), LIMIT, true));
    }
    page.fill_color(BLACK);
    match value {
        Some(v) => {
            page.stroke_color(VALUE);
            page.line_width(2.0);
            page.line(px(v), a.y, px(v), a.y + a.h);
            page.fill_color(VALUE);
            page.rect_fill(px(v) - 3.0, a.y + a.h / 2.0 - 3.0, 6.0, 6.0);
            entries.push(("value".to_owned(), VALUE, false));
        }
        None => {
            page.text_center(
                a.x + a.w / 2.0,
                a.y + a.h / 2.0,
                LABEL_SIZE,
                false,
                "value undefined",
            );
        }
    }
    page.stroke_color(BLACK);
    page.line_width(0.8);
    page.rect_stroke(a.x, a.y, a.w, a.h);
    legend(page, a, &entries);
    page.fill_color(BLACK);
    page.text_center(a.x + a.w / 2.0, a.y - 24.0, LABEL_SIZE, false, x_label);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn si_prefixes() {
        assert_eq!(si(0.002), "2m");
        assert_eq!(si(-1500.0), "-1.5k");
        assert_eq!(si(0.0), "0");
        assert_eq!(si(3.13), "3.13");
        assert_eq!(si(2.2e-6), "2.2u");
        assert_eq!(si(f64::NAN), "-");
    }

    #[test]
    fn ticks_cover_the_range_in_nice_steps() {
        let (lo, hi, t) = ticks(0.0, 0.01);
        assert_eq!((lo, hi), (0.0, 0.01));
        assert_eq!(t.len(), 6);
        assert!((t[1] - 0.002).abs() < 1e-15);
        // Empty range: widened, never a division by zero.
        let (lo, hi, t) = ticks(5.0, 5.0);
        assert!(lo < 5.0 && hi > 5.0 && t.len() >= 2);
    }

    #[test]
    fn decimation_keeps_the_envelope() {
        let pts: Vec<(f64, f64)> = (0..100_000)
            .map(|k| (k as f64, if k == 50_001 { 10.0 } else { 0.0 }))
            .collect();
        let d = decimate(&pts, 0.0, 99_999.0);
        assert!(d.len() <= 4 * MAX_COLUMNS);
        assert!(d.iter().any(|p| p.1 == 10.0), "peak lost");
        assert!(d.windows(2).all(|w| w[0].0 <= w[1].0), "time order");
    }

    #[test]
    fn few_points_or_an_empty_range_are_not_reduced() {
        let pts: Vec<(f64, f64)> = (0..=2 * MAX_COLUMNS).map(|k| (k as f64, 0.0)).collect();
        // All in one column of this wide range: a reduction would drop most.
        let few = &pts[..2 * MAX_COLUMNS];
        assert_eq!(decimate(few, 0.0, 1e9), few);
        assert_eq!(decimate(&pts, 5.0, 5.0), pts);
    }
}
