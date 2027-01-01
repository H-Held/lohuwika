// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pages of the PDF report (LoHuWiKa#096 R1): title page, summary table, one page per check.

use super::font;
use super::pdf::{self, Page, Rgb, BLACK, PAGE_H, PAGE_W};
use super::plot::{self, Area, Level, Series};
use super::sources::{Check, Source};

const MARGIN: f64 = 50.0;
const PASS_BG: Rgb = Rgb(0.80, 0.93, 0.80);
const FAIL_BG: Rgb = Rgb(0.98, 0.80, 0.80);
const HEAD_BG: Rgb = Rgb(0.90, 0.90, 0.90);
const RULE: Rgb = Rgb(0.6, 0.6, 0.6);

/// What the title page shows besides the checks.
pub(crate) struct Meta {
    pub project: String,
    pub version: String,
    pub date: String,
    pub commit: Option<String>,
    pub netlist: Option<String>,
}

/// `text` cut to `chars` characters, with `...` at the end when cut.
fn fit(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        return text.to_owned();
    }
    let keep: String = text.chars().take(chars.saturating_sub(3)).collect();
    format!("{keep}...")
}

/// Name cut in the middle to `chars` characters: the end of a name tells checks apart
/// (`layout.in...d_without_net.U1.1` at 30 characters).
fn fit_name(text: &str, chars: usize) -> String {
    let n = text.chars().count();
    if n <= chars || chars < 8 {
        return fit(text, chars);
    }
    let head = (chars - 3) / 3;
    let tail = chars - 3 - head;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(n - tail).collect();
    format!("{start}...{end}")
}

/// Characters of the font that fit into `width` points at `size`.
fn chars_in(width: f64, size: f64) -> usize {
    (width / (font::ADVANCE / 1000.0 * size)).floor() as usize
}

/// Lines of at most `chars` characters, broken at spaces where possible.
fn wrap(text: &str, chars: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let len = cur.chars().count();
        if len > 0 && len + 1 + word.chars().count() > chars {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
        while cur.chars().count() > chars {
            let head: String = cur.chars().take(chars).collect();
            let tail: String = cur.chars().skip(chars).collect();
            lines.push(head);
            cur = tail;
        }
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

fn result_bg(result: &str) -> Option<Rgb> {
    match result {
        "PASS" => Some(PASS_BG),
        "FAIL" => Some(FAIL_BG),
        _ => None,
    }
}

fn title_page(meta: &Meta, sources: &[Source], checks: &[&Check]) -> Page {
    let mut p = Page::default();
    p.fill_color(BLACK);
    let mut y = PAGE_H - 110.0;
    p.text(MARGIN, y, 11.0, false, "LoHuWiKa check report");
    y -= 34.0;
    for line in wrap(&meta.project, chars_in(PAGE_W - 2.0 * MARGIN, 22.0)) {
        p.text(MARGIN, y, 22.0, true, &line);
        y -= 28.0;
    }
    y -= 10.0;
    let fails = checks.iter().filter(|c| c.result == "FAIL").count();
    let passes = checks.iter().filter(|c| c.result == "PASS").count();
    let rows = [
        ("LoHuWiKa version", meta.version.clone()),
        ("Date", meta.date.clone()),
        (
            "Git commit",
            meta.commit
                .clone()
                .unwrap_or_else(|| "none (not a Git checkout)".to_owned()),
        ),
        (
            "Netlist",
            meta.netlist.clone().unwrap_or_else(|| "none".to_owned()),
        ),
        (
            "Checks",
            format!("{} chosen: {passes} PASS, {fails} FAIL", checks.len()),
        ),
    ];
    for (k, v) in rows {
        p.text(MARGIN, y, 10.0, true, k);
        p.text(MARGIN + 110.0, y, 10.0, false, &fit(&v, 64));
        y -= 16.0;
    }
    y -= 20.0;
    p.text(MARGIN, y, 13.0, true, "Sources");
    y -= 18.0;
    let cols = [MARGIN, MARGIN + 70.0, MARGIN + 330.0];
    p.fill_color(HEAD_BG);
    p.rect_fill(MARGIN, y - 4.0, PAGE_W - 2.0 * MARGIN, 14.0);
    p.fill_color(BLACK);
    for (x, h) in cols.iter().zip(["Kind", "File", "Time"]) {
        p.text(*x + 3.0, y, 9.0, true, h);
    }
    y -= 15.0;
    for s in sources {
        if y < 80.0 {
            p.text(MARGIN + 3.0, y, 9.0, false, "...");
            break;
        }
        let time = s.time.map_or_else(|| "unknown".to_owned(), |t| t.text());
        let time = if s.stale {
            format!("{time} (older than netlist)")
        } else {
            time
        };
        p.text(cols[0] + 3.0, y, 9.0, false, &fit(&s.kind_text(), 12));
        p.text(cols[1] + 3.0, y, 9.0, false, &fit(&s.file, 47));
        p.text(cols[2] + 3.0, y, 9.0, false, &fit(&time, 30));
        y -= 13.0;
    }
    p
}

/// Column starts and widths (characters) of the summary table.
const SUMMARY_COLS: [(&str, f64, usize); 6] = [
    ("#", 0.0, 4),
    ("Check", 22.0, 30),
    ("Kind", 180.0, 12),
    ("Value", 246.0, 18),
    ("Limit", 343.0, 22),
    ("Result", 462.0, 6),
];
const SUMMARY_SIZE: f64 = 8.5;

fn summary_pages(checks: &[&Check]) -> Vec<Page> {
    let mut pages = Vec::new();
    let mut k = 0;
    while k < checks.len() || pages.is_empty() {
        let mut p = Page::default();
        let mut y = PAGE_H - MARGIN - 20.0;
        p.fill_color(BLACK);
        p.text(MARGIN, y, 14.0, true, "Summary");
        y -= 24.0;
        p.fill_color(HEAD_BG);
        p.rect_fill(MARGIN, y - 4.0, PAGE_W - 2.0 * MARGIN, 14.0);
        p.fill_color(BLACK);
        for (h, x, _) in SUMMARY_COLS {
            p.text(MARGIN + x + 2.0, y, SUMMARY_SIZE, true, h);
        }
        y -= 15.0;
        while k < checks.len() && y > MARGIN + 30.0 {
            let c = checks[k];
            if let Some(bg) = result_bg(c.result) {
                p.fill_color(bg);
                p.rect_fill(MARGIN + 460.0, y - 3.5, 35.0, 12.5);
            }
            p.fill_color(BLACK);
            let cells = [
                format!("{}", k + 1),
                c.name.clone(),
                c.kind.clone(),
                c.value_text.clone(),
                c.limit_text(),
                c.result.to_owned(),
            ];
            for (col, ((_, x, w), cell)) in SUMMARY_COLS.iter().zip(cells).enumerate() {
                let shown = if col == 1 {
                    fit_name(&cell, *w)
                } else {
                    fit(&cell, *w)
                };
                p.text(MARGIN + x + 2.0, y, SUMMARY_SIZE, false, &shown);
            }
            p.stroke_color(RULE);
            p.line_width(0.3);
            p.line(MARGIN, y - 4.0, PAGE_W - MARGIN, y - 4.0);
            y -= 13.0;
            k += 1;
        }
        pages.push(p);
    }
    pages
}

fn check_page(n: usize, c: &Check, sources: &[Source]) -> Page {
    let mut p = Page::default();
    let width = PAGE_W - 2.0 * MARGIN;
    let mut y = PAGE_H - MARGIN - 20.0;
    p.fill_color(BLACK);
    p.text(
        MARGIN,
        y,
        14.0,
        true,
        &fit(&format!("{n}. {}", c.name), chars_in(width, 14.0)),
    );
    y -= 24.0;
    let source = &sources[c.source];
    let rows = [
        (
            "Source",
            format!("{} ({})", source.file, source.kind_text()),
        ),
        ("Kind", c.kind.clone()),
        ("Value", c.value_text.clone()),
        ("Limit", c.limit_text()),
        ("Result", c.result.to_owned()),
    ];
    for (k, v) in rows {
        if k == "Result" {
            if let Some(bg) = result_bg(c.result) {
                p.fill_color(bg);
                p.rect_fill(MARGIN + 78.0, y - 3.5, 34.0, 13.0);
            }
        }
        p.fill_color(BLACK);
        p.text(MARGIN, y, 10.0, true, k);
        p.text(MARGIN + 80.0, y, 10.0, false, &fit(&v, 68));
        y -= 15.0;
    }
    if let Some(m) = &c.message {
        y -= 4.0;
        for line in wrap(m, chars_in(width, 9.0)).iter().take(6) {
            p.text(MARGIN, y, 9.0, false, line);
            y -= 12.0;
        }
    }
    y -= 14.0;
    let plot_h = 250.0;
    let area = Area {
        x: MARGIN + 45.0,
        y: y - plot_h,
        w: width - 50.0,
        h: plot_h,
    };
    let unit = |u: &str| {
        if u.is_empty() {
            String::new()
        } else {
            format!(" [{u}]")
        }
    };
    if let Some(w) = &c.waveform {
        let series: Vec<Series> = w
            .series
            .iter()
            .map(|(label, points)| Series {
                label: label.clone(),
                points: points.clone(),
            })
            .collect();
        let mut levels = Vec::new();
        if w.levels {
            for (label, v) in [("min", c.min), ("max", c.max)] {
                if let Some(v) = v {
                    levels.push(Level {
                        label: format!("{label} {}", plot::si(v)),
                        value: v,
                        is_limit: true,
                    });
                }
            }
            if let Some(v) = c.value {
                levels.push(Level {
                    label: format!("{} {}", c.name, plot::si(v)),
                    value: v,
                    is_limit: false,
                });
            }
        }
        plot::waveform(
            &mut p,
            area,
            &series,
            &levels,
            "time [s]",
            &format!("signal{}", unit(&w.y_unit)),
        );
        y = area.y - 40.0;
    } else if c.numeric {
        let area = Area {
            h: 90.0,
            y: y - 90.0,
            ..area
        };
        plot::limits(
            &mut p,
            area,
            c.value,
            c.min,
            c.max,
            &format!("{}{}", c.name, unit(&c.unit)),
        );
        y = area.y - 40.0;
    } else {
        p.fill_color(BLACK);
        p.text(
            MARGIN,
            y - 10.0,
            9.0,
            false,
            "No plot: this check has no numeric value.",
        );
        y -= 30.0;
    }
    if let Some((file, lines)) = &c.excerpt {
        p.fill_color(BLACK);
        p.text(
            MARGIN,
            y,
            11.0,
            true,
            &fit(&format!("Netlist excerpt ({file})"), 80),
        );
        y -= 15.0;
        let size = 8.0;
        let room = chars_in(width, size);
        let max_lines = ((y - MARGIN - 20.0) / 10.5).floor().max(0.0) as usize;
        for (k, (no, text)) in lines.iter().enumerate() {
            if k + 1 >= max_lines && lines.len() > max_lines {
                p.text(
                    MARGIN,
                    y,
                    size,
                    false,
                    &format!("... ({} more lines)", lines.len() - k),
                );
                break;
            }
            p.text(
                MARGIN,
                y,
                size,
                false,
                &fit(&format!("{no:>5} | {text}"), room),
            );
            y -= 10.5;
        }
    }
    p
}

/// All pages, each with a footer `<project> - page i of n`.
pub(crate) fn pages(meta: &Meta, sources: &[Source], checks: &[&Check]) -> Vec<Page> {
    let mut pages = vec![title_page(meta, sources, checks)];
    pages.extend(summary_pages(checks));
    for (k, c) in checks.iter().enumerate() {
        pages.push(check_page(k + 1, c, sources));
    }
    let total = pages.len();
    for (k, p) in pages.iter_mut().enumerate() {
        p.fill_color(BLACK);
        p.stroke_color(RULE);
        p.line_width(0.4);
        p.dash(None);
        p.line(MARGIN, 36.0, PAGE_W - MARGIN, 36.0);
        p.text(MARGIN, 24.0, 8.0, false, &fit(&meta.project, 60));
        p.text_right(
            PAGE_W - MARGIN,
            24.0,
            8.0,
            false,
            &format!("page {} of {total}", k + 1),
        );
    }
    pages
}

/// The PDF bytes.
pub(crate) fn render(
    meta: &Meta,
    sources: &[Source],
    checks: &[&Check],
    pdf_date: &str,
) -> Vec<u8> {
    let pages = pages(meta, sources, checks);
    pdf::write(
        &pages,
        &pdf::Info {
            title: format!("LoHuWiKa check report: {}", meta.project),
            producer: format!("LoHuWiKa {}", meta.version),
            date: pdf_date.to_owned(),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_and_wrap() {
        assert_eq!(fit("abcdef", 6), "abcdef");
        assert_eq!(fit("abcdefg", 6), "abc...");
        assert_eq!(wrap("aa bb cc", 5), ["aa bb", "cc"]);
        assert_eq!(wrap("abcdefgh", 3), ["abc", "def", "gh"]);
        assert_eq!(
            fit_name("layout.info.pad_without_net.U1.1", 20),
            "layou...out_net.U1.1"
        );
        assert_eq!(fit_name("short", 20), "short");
    }

    #[test]
    fn very_short_names_are_cut_at_the_end_and_an_empty_text_has_no_line() {
        assert_eq!(fit_name("abcdefgh", 7), "abcd...");
        assert_eq!(fit("abcd", 2), "...");
        assert!(wrap("", 5).is_empty());
        assert_eq!(wrap("abc de", 3), ["abc", "de"]);
        // One character is 0.6 of the size: 6 points at size 10.
        assert_eq!((chars_in(30.0, 10.0), chars_in(29.9, 10.0)), (5, 4));
    }

    fn check(name: &str) -> Check {
        Check {
            name: name.to_owned(),
            kind: "max".to_owned(),
            source: 0,
            value: None,
            value_text: "undefined".to_owned(),
            unit: String::new(),
            min: None,
            max: None,
            result: "-",
            message: None,
            excerpt: None,
            waveform: None,
            numeric: false,
        }
    }

    #[test]
    fn the_summary_takes_a_new_page_after_51_checks() {
        let one = check("c");
        // Rows 13 pt from 842 - 50 - 20 - 24 - 15 = 733 down to above 80: 51.
        for (count, pages) in [(0, 1), (51, 1), (52, 2)] {
            let list: Vec<&Check> = std::iter::repeat(&one).take(count).collect();
            assert_eq!(summary_pages(&list).len(), pages, "{count} checks");
        }
    }
}
