// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pads and footprint file of a package (LoHuWiKa#114). The pads of a named package follow
//! IPC-7351 (density level B) from the size of its leads in the JEDEC outlines; nothing is taken
//! from a footprint library.

use std::fmt::Write;

/// Shape of a pad.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Rect,
    RoundRect,
    Circle,
    Oval,
}

impl Shape {
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "rect" => Self::Rect,
            "roundrect" => Self::RoundRect,
            "circle" => Self::Circle,
            "oval" => Self::Oval,
            _ => return None,
        })
    }

    fn name(self) -> &'static str {
        match self {
            Self::Rect => "rect",
            Self::RoundRect => "roundrect",
            Self::Circle => "circle",
            Self::Oval => "oval",
        }
    }
}

/// One pad in mm, seen from above, y down.
#[derive(Debug, Clone, PartialEq)]
pub struct Pad {
    pub number: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub shape: Shape,
    /// Through-hole with this drill.
    pub drill: Option<f64>,
    /// The solder paste is divided into windows: a pad below the body.
    pub windows: bool,
}

/// Pads and body of a package.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    pub pads: Vec<Pad>,
    /// Width and length of the body; `None` for a pad list.
    pub body: Option<(f64, f64)>,
}

/// Smallest and largest size of something in mm.
type Range = (f64, f64);

/// Fabrication and placement tolerance of IPC-7351.
const FABRICATION: f64 = 0.1;
const PLACEMENT: f64 = 0.05;
/// Courtyard around pads and body.
const COURTYARD: f64 = 0.25;
/// Between a lead pad and the pad below the body.
const TO_EXPOSED: f64 = 0.2;
/// Between the last pad of a row and the row around the corner; 0.15 is left after rounding.
const AT_CORNER: f64 = 0.16;

fn round(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn rms(tolerance2: f64) -> f64 {
    (tolerance2 + FABRICATION * FABRICATION + PLACEMENT * PLACEMENT).sqrt()
}

/// Solder joint: how far the pad goes past the toe, the heel and the side of the lead.
struct Joint {
    toe: f64,
    heel: f64,
    side: f64,
}

/// Outer and inner distance of the two pad rows and width of a pad, for leads that span `span`,
/// touch the board over `foot` and are `lead` wide.
fn land(span: Range, foot: Range, lead: Range, j: &Joint) -> (f64, f64, f64) {
    let c = |r: Range| r.1 - r.0;
    let outer = span.0 + 2.0 * j.toe + rms(c(span) * c(span));
    // Inner distance of the feet: its extremes do not occur together.
    let (most, least) = (span.1 - 2.0 * foot.0, span.0 - 2.0 * foot.1);
    let likely = c(span) * c(span) + 2.0 * c(foot) * c(foot);
    let inside = most - (most - least - likely.sqrt()) / 2.0;
    let inner = inside - 2.0 * j.heel - rms(likely);
    let width = lead.0 + 2.0 * j.side + rms(c(lead) * c(lead));
    (outer, inner, width)
}

fn gull_wing(pitch: f64) -> Joint {
    Joint {
        toe: 0.35,
        heel: 0.35,
        side: if pitch > 0.625 { 0.03 } else { -0.02 },
    }
}

const NO_LEAD: Joint = Joint {
    toe: 0.3,
    heel: 0.0,
    side: -0.04,
};

/// `(name, body width, pitch, lead span, lead width, foot)` of the packages with leads on two
/// sides: JEDEC MS-012, MS-013, MO-137, MO-150, MO-153, MO-187.
type Dual = (&'static [&'static str], f64, f64, Range, Range, Range);
const DUAL: [Dual; 7] = [
    (
        &["SOIC", "SO", "SOP"],
        3.9,
        1.27,
        (5.8, 6.2),
        (0.31, 0.51),
        (0.4, 1.27),
    ),
    (
        &["SOIC", "SO", "SOP"],
        7.5,
        1.27,
        (10.0, 10.65),
        (0.31, 0.51),
        (0.4, 1.27),
    ),
    (
        &["SSOP", "QSOP"],
        3.9,
        0.635,
        (5.8, 6.2),
        (0.2, 0.3),
        (0.4, 1.27),
    ),
    (&["SSOP"], 5.3, 0.65, (7.4, 8.2), (0.22, 0.38), (0.55, 0.95)),
    (&["TSSOP"], 4.4, 0.65, (6.2, 6.6), (0.19, 0.3), (0.45, 0.75)),
    (
        &["MSOP", "VSSOP"],
        3.0,
        0.65,
        (4.75, 5.05),
        (0.22, 0.38),
        (0.4, 0.8),
    ),
    (
        &["MSOP", "VSSOP"],
        3.0,
        0.5,
        (4.75, 5.05),
        (0.17, 0.27),
        (0.4, 0.8),
    ),
];

/// Pitch and lead width of quad flat packages with leads, JEDEC MS-026.
const QFP: [(f64, Range); 4] = [
    (0.8, (0.3, 0.45)),
    (0.65, (0.22, 0.38)),
    (0.5, (0.17, 0.27)),
    (0.4, (0.13, 0.23)),
];

/// Pitch and lead width of packages without leads, JEDEC MO-220 and MO-229.
const QFN: [(f64, Range); 3] = [
    (0.65, (0.25, 0.35)),
    (0.5, (0.18, 0.3)),
    (0.4, (0.15, 0.25)),
];

/// Name, length, width and end caps of chip resistors and capacitors.
const CHIPS: [(&str, Range, Range, Range); 7] = [
    ("0402_1005Metric", (0.9, 1.1), (0.45, 0.55), (0.15, 0.35)),
    ("0603_1608Metric", (1.5, 1.7), (0.7, 0.9), (0.15, 0.45)),
    ("0805_2012Metric", (1.85, 2.15), (1.1, 1.4), (0.3, 0.7)),
    ("1206_3216Metric", (3.0, 3.4), (1.45, 1.75), (0.25, 0.75)),
    ("1210_3225Metric", (3.0, 3.4), (2.3, 2.7), (0.25, 0.75)),
    ("2010_5025Metric", (4.8, 5.2), (2.3, 2.7), (0.35, 0.85)),
    ("2512_6332Metric", (6.1, 6.5), (3.0, 3.4), (0.35, 0.85)),
];

fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Side of the body, pins on it counted against the clock.
#[derive(Clone, Copy)]
enum Side {
    Left,
    Bottom,
    Right,
    Top,
}

/// `count` pads on `side`, numbered from `first`; the rows are `outer` and `inner` mm apart.
fn row(side: Side, count: usize, first: usize, pitch: f64, land: (f64, f64, f64)) -> Vec<Pad> {
    let (outer, inner, width) = land;
    let (length, from_middle) = (round((outer - inner) / 2.0), round((outer + inner) / 4.0));
    (0..count)
        .map(|k| {
            let along = (k as f64 - (count - 1) as f64 / 2.0) * pitch;
            let (x, y) = match side {
                Side::Left => (-from_middle, along),
                Side::Bottom => (along, from_middle),
                Side::Right => (from_middle, -along),
                Side::Top => (-along, -from_middle),
            };
            let (w, h) = match side {
                Side::Left | Side::Right => (length, round(width)),
                Side::Bottom | Side::Top => (round(width), length),
            };
            Pad {
                number: (first + k).to_string(),
                x,
                y,
                w,
                h,
                shape: Shape::RoundRect,
                drill: None,
                windows: false,
            }
        })
        .collect()
}

/// `<a>x<b>`
fn pair(text: &str) -> Option<(f64, f64)> {
    let (a, b) = text.split_once('x')?;
    let size = |t: &str| t.parse().ok().filter(|v| (0.1..=100.0).contains(v));
    Some((size(a)?, size(b)?))
}

/// The package `name`; `None`: unknown. Names as in KiCad: `SOIC-8_3.9x4.9mm_P1.27mm`.
///
/// ```
/// use lohuwika_mcp::create_part::package::named;
/// let p = named("SOIC-8_3.9x4.9mm_P1.27mm").unwrap();
/// assert_eq!(p.pads.len(), 8);
/// assert!(named("FOO-99").is_none());
/// ```
#[must_use]
pub fn named(name: &str) -> Option<Package> {
    sot23(name)
        .or_else(|| chip(name))
        .or_else(|| with_rows(name))
}

/// JEDEC TO-236 and MO-178.
fn sot23(name: &str) -> Option<Package> {
    let (left, right, span) = match name {
        "SOT-23" | "SOT-23-3" => (2, 1, (2.1, 2.64)),
        "SOT-23-5" => (3, 2, (2.6, 3.0)),
        "SOT-23-6" => (3, 3, (2.6, 3.0)),
        _ => return None,
    };
    let pitch = |n| if n == 2 { 1.9 } else { 0.95 };
    let body = if left == 2 { (1.3, 2.9) } else { (1.6, 2.9) };
    let land = land(span, (0.3, 0.6), (0.3, 0.5), &gull_wing(0.95));
    let mut pads = row(Side::Left, left, 1, pitch(left), land);
    pads.extend(row(Side::Right, right, left + 1, pitch(right), land));
    Some(Package {
        pads,
        body: Some(body),
    })
}

fn chip(name: &str) -> Option<Package> {
    let size = match name.split_once('_') {
        Some(("R" | "C" | "L" | "D" | "LED" | "Fuse", rest)) => rest,
        _ => name,
    };
    let (_, length, width, cap) = CHIPS.iter().find(|c| c.0 == size)?;
    let joint = Joint {
        toe: if length.0 < 1.5 { 0.2 } else { 0.35 },
        heel: -0.05,
        side: 0.0,
    };
    let land = land(*length, *cap, *width, &joint);
    let mut pads = row(Side::Left, 1, 1, 0.0, land);
    pads.extend(row(Side::Right, 1, 2, 0.0, land));
    let middle = |r: &Range| (r.0 + r.1) / 2.0;
    Some(Package {
        pads,
        body: Some((middle(length), middle(width))),
    })
}

/// `<family>-<pins>[-1EP]_<width>x<length>mm_P<pitch>mm[_EP<width>x<length>mm]`
fn with_rows(name: &str) -> Option<Package> {
    let mut parts = name.split('_');
    let mut head = parts.next()?.split('-');
    let (family, pins) = (head.next()?, head.next()?.parse::<usize>().ok()?);
    let exposed = match (head.next(), head.next()) {
        (None, _) => false,
        (Some("1EP"), None) => true,
        _ => return None,
    };
    let body = pair(parts.next()?.strip_suffix("mm")?)?;
    let pitch: f64 = parts
        .next()?
        .strip_prefix('P')?
        .strip_suffix("mm")?
        .parse()
        .ok()?;
    let middle = match (exposed, parts.next()) {
        (true, Some(p)) => Some(pair(p.strip_prefix("EP")?.strip_suffix("mm")?)?),
        (false, None) => None,
        _ => return None,
    };
    if parts.next().is_some() || !(4..=400).contains(&pins) {
        return None;
    }
    let by_pitch = |table: &[(f64, Range)]| table.iter().find(|t| same(t.0, pitch)).map(|t| t.1);
    let around = |v: f64| (v - 0.1, v + 0.1);
    // Lands of the left and right row, and of the bottom and top row of a quad package.
    let (sides, upright) = match family {
        "LQFP" | "TQFP" => {
            let lead = by_pitch(&QFP)?;
            let of = |b: f64| land(around(b + 2.0), (0.45, 0.75), lead, &gull_wing(pitch));
            (of(body.0), Some(of(body.1)))
        }
        "QFN" | "VQFN" | "WQFN" | "UQFN" | "DFN" | "VDFN" | "WDFN" | "UDFN" => {
            let lead = by_pitch(&QFN)?;
            let of = |b: f64| land(around(b), (0.3, 0.5), lead, &NO_LEAD);
            (of(body.0), (!family.contains("DFN")).then(|| of(body.1)))
        }
        _ => {
            let d = DUAL
                .iter()
                .find(|d| d.0.contains(&family) && same(d.1, body.0) && same(d.2, pitch))?;
            (land(d.3, d.5, d.4, &gull_wing(pitch)), None)
        }
    };
    let rows = if upright.is_some() { 4 } else { 2 };
    let count = pins / rows;
    // How many pins are on which side of one that is not square is not in its name (LoHuWiKa#380).
    if rows == 4 && !same(body.0, body.1) {
        return None;
    }
    // The pins have to fit along the body.
    let length = |side: f64| (count as f64 - 1.0) * pitch < side;
    if pins % rows != 0 || !length(body.1) || !(rows == 2 || length(body.0)) {
        return None;
    }
    // The rows keep their distance from the pad in the middle and from the rows around the corner.
    let corner = upright.map_or(0.0, |u| {
        (count as f64 - 1.0) * pitch + u.2 + 2.0 * AT_CORNER
    });
    let clear = |l: (f64, f64, f64), pad: Option<f64>| {
        let least = pad.map_or(0.0, |p| p + 2.0 * TO_EXPOSED).max(corner);
        (l.1.max(least) + 0.2 < l.0).then_some((l.0, l.1.max(least), l.2))
    };
    let sides = clear(sides, middle.map(|m| m.0))?;
    let mut pads = row(Side::Left, count, 1, pitch, sides);
    if let Some(upright) = upright {
        let upright = clear(upright, middle.map(|m| m.1))?;
        pads.extend(row(Side::Bottom, count, count + 1, pitch, upright));
        pads.extend(row(Side::Right, count, 2 * count + 1, pitch, sides));
        pads.extend(row(Side::Top, count, 3 * count + 1, pitch, upright));
    } else {
        pads.extend(row(Side::Right, count, count + 1, pitch, sides));
    }
    if let Some((w, h)) = middle {
        pads.push(Pad {
            number: (pins + 1).to_string(),
            x: 0.0,
            y: 0.0,
            w,
            h,
            shape: Shape::Rect,
            drill: None,
            windows: true,
        });
    }
    Some(Package {
        pads,
        body: Some(body),
    })
}

/// Number for a KiCad file: at most 4 decimals, no `-0`.
pub fn mm(v: f64) -> String {
    let v = (v * 1e4).round() / 1e4;
    format!("{}", if v == 0.0 { 0.0 } else { v })
}

/// Text in quotes for a KiCad file.
pub fn quoted(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' | '\\' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn line(out: &mut String, a: (f64, f64), b: (f64, f64), width: f64, layer: &str) {
    let _ = writeln!(
        out,
        "\t(fp_line (start {} {}) (end {} {}) (stroke (width {width}) (type solid)) (layer \"{layer}\"))",
        mm(a.0),
        mm(a.1),
        mm(b.0),
        mm(b.1)
    );
}

/// The `.kicad_mod` file.
#[must_use]
pub fn footprint(name: &str, description: &str, p: &Package) -> String {
    let half = |v: Option<(f64, f64)>| v.map_or((0.0, 0.0), |b| (b.0 / 2.0, b.1 / 2.0));
    let body = half(p.body);
    // Left, top, right, bottom of everything.
    let edge = p
        .pads
        .iter()
        .fold((-body.0, -body.1, body.0, body.1), |e, pad| {
            let (w, h) = (pad.w / 2.0, pad.h / 2.0);
            (
                e.0.min(pad.x - w),
                e.1.min(pad.y - h),
                e.2.max(pad.x + w),
                e.3.max(pad.y + h),
            )
        });
    let through = p.pads.iter().any(|p| p.drill.is_some());
    let mut out = format!(
        "(footprint {}\n\t(version 20241229)\n\t(generator \"lohuwika-mcp\")\n\t(layer \"F.Cu\")\n\t(descr {})\n\t(attr {})\n",
        quoted(name),
        quoted(description),
        if through { "through_hole" } else { "smd" }
    );
    for (key, value, y, layer) in [
        ("Reference", "REF**", edge.1 - 1.2, "F.SilkS"),
        ("Value", name, edge.3 + 1.2, "F.Fab"),
    ] {
        let _ = writeln!(
            out,
            "\t(property \"{key}\" {} (at 0 {} 0) (layer \"{layer}\") (effects (font (size 1 1) (thickness 0.15))))",
            quoted(value),
            mm(y)
        );
    }
    if p.body.is_some() {
        // Corner cut at pin 1.
        let (x, y) = body;
        let cut = (x.min(y) / 2.0).min(1.0);
        let corners = [(-x + cut, -y), (x, -y), (x, y), (-x, y), (-x, -y + cut)];
        for k in 0..corners.len() {
            line(
                &mut out,
                corners[k],
                corners[(k + 1) % corners.len()],
                0.1,
                "F.Fab",
            );
        }
        // Along the two ends without pads.
        let y = y + 0.11;
        let free = |y: f64| {
            let near =
                |p: &Pad| (p.y - y).abs() < p.h / 2.0 + 0.2 && p.x.abs() - p.w / 2.0 < x + 0.2;
            !p.pads.iter().any(near)
        };
        for y in [-y, y] {
            if free(y) {
                line(&mut out, (-x, y), (x, y), 0.12, "F.SilkS");
            }
        }
    }
    if let Some(first) = p.pads.first().filter(|_| p.pads.len() > 2) {
        let x = first.x - first.w / 2.0 - 0.4;
        let _ = writeln!(
            out,
            "\t(fp_circle (center {} {y}) (end {} {y}) (stroke (width 0.12) (type solid)) (fill solid) (layer \"F.SilkS\"))",
            mm(x),
            mm(x + 0.1),
            y = mm(first.y)
        );
    }
    let (a, b) = (
        (round(edge.0 - COURTYARD), round(edge.1 - COURTYARD)),
        (round(edge.2 + COURTYARD), round(edge.3 + COURTYARD)),
    );
    let _ = writeln!(
        out,
        "\t(fp_rect (start {} {}) (end {} {}) (stroke (width 0.05) (type solid)) (fill none) (layer \"F.CrtYd\"))",
        mm(a.0),
        mm(a.1),
        mm(b.0),
        mm(b.1)
    );
    for pad in &p.pads {
        pad_text(&mut out, pad);
    }
    out.push_str(")\n");
    out
}

fn pad_text(out: &mut String, pad: &Pad) {
    let (kind, layers) = match (pad.drill, pad.windows) {
        (Some(_), _) => ("thru_hole", "\"*.Cu\" \"*.Mask\""),
        (None, true) => ("smd", "\"F.Cu\" \"F.Mask\""),
        (None, false) => ("smd", "\"F.Cu\" \"F.Mask\" \"F.Paste\""),
    };
    let drill = pad
        .drill
        .map_or(String::new(), |d| format!(" (drill {})", mm(d)));
    let ratio = if pad.shape == Shape::RoundRect {
        " (roundrect_rratio 0.25)"
    } else {
        ""
    };
    let _ = writeln!(
        out,
        "\t(pad {} {kind} {} (at {} {}) (size {} {}){drill} (layers {layers}){ratio})",
        quoted(&pad.number),
        pad.shape.name(),
        mm(pad.x),
        mm(pad.y),
        mm(pad.w),
        mm(pad.h)
    );
    if !pad.windows {
        return;
    }
    // Paste on 65 % of the area, in windows of at most about 1.5 mm.
    let count = |size: f64| (size / 1.5).ceil().max(1.0);
    let (nx, ny) = (count(pad.w), count(pad.h));
    let (dx, dy) = (pad.w / nx, pad.h / ny);
    for k in 0..(nx * ny) as usize {
        let (i, j) = ((k % nx as usize) as f64, (k / nx as usize) as f64);
        let _ = writeln!(
            out,
            "\t(pad \"\" smd roundrect (at {} {}) (size {} {}) (layers \"F.Paste\") (roundrect_rratio 0.25))",
            mm(pad.x + (i - (nx - 1.0) / 2.0) * dx),
            mm(pad.y + (j - (ny - 1.0) / 2.0) * dy),
            mm(0.806 * dx),
            mm(0.806 * dy)
        );
    }
}

/// Copper is left all around the hole.
pub fn drill_fits(pad: &Pad, drill: f64) -> bool {
    drill > 0.0 && drill < pad.w.min(pad.h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_at_most_4_decimals_and_no_negative_zero() {
        assert_eq!(mm(1.234_56), "1.2346");
        assert_eq!(mm(-0.5), "-0.5");
        assert_eq!(mm(-0.000_04), "0");
    }

    #[test]
    fn quotes_escape_what_would_end_the_text() {
        assert_eq!(quoted("a\"b\\c\nd\te"), r#""a\"b\\c\nd e""#);
    }

    #[test]
    fn body_sizes_are_from_0_1_to_100_mm() {
        assert_eq!(pair("0.1x100"), Some((0.1, 100.0)));
        for bad in ["0.09x1", "1x100.1", "1", "1x", "axb"] {
            assert_eq!(pair(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_package_name_with_more_or_less_than_its_parts_is_unknown() {
        assert!(named("SOIC-8_3.9x4.9mm_P1.27mm").is_some());
        for bad in [
            "SOIC-8-2EP_3.9x4.9mm_P1.27mm",
            "SOIC-8_3.9x4.9mm_P1.27mm_x",
            "SOIC-8-1EP_3.9x4.9mm_P1.27mm",
            "SOIC-8_3.9x4.9mm_P1.27mm_EP2x2mm",
            "SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2x2mm_x",
            "SOIC-2_3.9x4.9mm_P1.27mm",
            "SOT-23-4",
            "X_0603_1608Metric",
        ] {
            assert_eq!(named(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_chip_prefix_does_not_change_the_pads() {
        let p = named("0603_1608Metric").map(|p| p.pads.len());
        assert_eq!(p, Some(2));
        assert_eq!(named("R_0603_1608Metric"), named("0603_1608Metric"));
    }

    #[test]
    fn a_drill_leaves_copper_around() {
        let pad = Pad {
            number: "1".to_owned(),
            x: 0.0,
            y: 0.0,
            w: 2.0,
            h: 1.0,
            shape: Shape::Oval,
            drill: None,
            windows: false,
        };
        assert!(drill_fits(&pad, 0.99));
        for bad in [1.0, 0.0, -1.0] {
            assert!(!drill_fits(&pad, bad), "{bad}");
        }
    }

    #[test]
    fn the_pad_below_the_body_gets_paste_windows() {
        let pad = |windows, drill| Package {
            pads: vec![Pad {
                number: "1".to_owned(),
                x: 0.0,
                y: 0.0,
                w: 3.0,
                h: 1.6,
                shape: Shape::Rect,
                drill,
                windows,
            }],
            body: None,
        };
        // 3 / 1.5 = 2 and 1.6 / 1.5 rounded up = 2 windows.
        let text = footprint("f", "d", &pad(true, None));
        assert_eq!(text.matches("(layers \"F.Paste\")").count(), 4, "{text}");
        assert!(text.contains("(attr smd)"), "{text}");
        let text = footprint("f", "d", &pad(false, Some(0.5)));
        assert_eq!(text.matches("F.Paste").count(), 0, "{text}");
        assert!(text.contains("(attr through_hole)"), "{text}");
        assert!(text.contains("thru_hole rect"), "{text}");
    }
}
