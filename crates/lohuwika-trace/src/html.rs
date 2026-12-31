// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika trace stats|compare --html` (LoHuWiKa#075): one page with the numbers of the JSON
//! answer. No scripts, no links, every text escaped.

use std::fmt::Write as _;

use crate::stats::{percent_text, Loaded, Presence, Stats, ToolChange, ERROR_LOOP_MIN, TOP_N};

const STYLE: &str =
    "body{font:14px/1.4 system-ui,sans-serif;margin:2em;color:#222;background:#fff}\
table{border-collapse:collapse;margin:.5em 0 1.5em}\
th,td{border:1px solid #ccc;padding:.25em .6em;text-align:left;overflow-wrap:anywhere}\
th{background:#f3f3f3}td.n{text-align:right;font-variant-numeric:tabular-nums}\
tr.over td{background:#fbd5d5;color:#7a0000}svg{display:block;margin:.5em 0 1.5em}\
svg text{font:12px system-ui,sans-serif;fill:#222}rect{fill:#3b74b9}";

/// Text for element content and attribute values.
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn page(title: &str, body: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" \
         content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
         <title>{title}</title>\n<style>{STYLE}</style></head>\n\
         <body><h1>{title}</h1>\n{body}</body></html>\n"
    )
}

/// A table cell: text or number.
enum Cell {
    Text(String),
    Number(String),
}

fn text(s: impl Into<String>) -> Cell {
    Cell::Text(s.into())
}

fn number(v: impl ToString) -> Cell {
    Cell::Number(v.to_string())
}

/// Table with one class per row (empty: none).
fn table(head: &[&str], rows: &[(&str, Vec<Cell>)]) -> String {
    let mut t = String::from("<table><tr>");
    for h in head {
        let _ = write!(t, "<th>{}</th>", escape(h));
    }
    t.push_str("</tr>\n");
    for (class, cells) in rows {
        if class.is_empty() {
            t.push_str("<tr>");
        } else {
            let _ = write!(t, "<tr class=\"{class}\">");
        }
        for c in cells {
            let _ = match c {
                Cell::Text(s) => write!(t, "<td>{}</td>", escape(s)),
                Cell::Number(s) => write!(t, "<td class=\"n\">{}</td>", escape(s)),
            };
        }
        t.push_str("</tr>\n");
    }
    t.push_str("</table>\n");
    t
}

/// Table without row classes; `none` when it has no rows.
fn plain_table(head: &[&str], rows: impl Iterator<Item = Vec<Cell>>) -> String {
    let rows: Vec<_> = rows.map(|cells| ("", cells)).collect();
    if rows.is_empty() {
        "<p>none</p>\n".to_owned()
    } else {
        table(head, &rows)
    }
}

/// Horizontal bars, the largest value over the whole width.
fn bars(label: &str, unit: &str, values: &[(&str, f64)]) -> String {
    const ROW: usize = 22;
    let max = values.iter().map(|v| v.1).fold(0.0, f64::max);
    let mut t = format!(
        "<h3>{0}</h3>\n<svg role=\"img\" aria-label=\"{0}\" width=\"760\" height=\"{1}\">\n",
        escape(label),
        values.len() * ROW
    );
    for (k, (name, v)) in values.iter().enumerate() {
        let width = if max > 0.0 { v / max * 380.0 } else { 0.0 };
        let short: String = if name.chars().count() > 28 {
            name.chars().take(27).chain(['…']).collect()
        } else {
            (*name).to_owned()
        };
        let y = k * ROW;
        let _ = writeln!(
            t,
            "<text x=\"0\" y=\"{}\">{}</text><rect x=\"200\" y=\"{}\" width=\"{width:.1}\" \
             height=\"16\"/><text x=\"{:.1}\" y=\"{}\">{v} {unit}</text>",
            y + 15,
            escape(&short),
            y + 3,
            206.0 + width,
            y + 15
        );
    }
    t.push_str("</svg>\n");
    t
}

const EMPTY: &str = "<p>no calls in trace</p>\n";

/// Page of `lohuwika trace stats`: the numbers of [`Stats::to_json`]. Trace files appear with
/// their name only, so that a shared page holds no local folders.
///
/// ```
/// use lohuwika_trace::{html, stats};
/// let empty = stats::Loaded::default();
/// assert!(html::stats_page(&stats::stats(&empty), &empty).contains("no calls in trace"));
/// ```
pub fn stats_page(s: &Stats, loaded: &Loaded) -> String {
    let title = "LoHuWiKa trace statistics";
    let mut b = format!(
        "<p>{} calls, {} tools, {} files. Tokens are an estimate: result_bytes / 4.</p>\n",
        s.calls,
        s.tools.len(),
        s.files
    );
    if !loaded.warnings.is_empty() {
        let _ = writeln!(b, "<p>{} corrupt lines skipped.</p>", loaded.warnings.len());
    }
    if s.calls == 0 {
        b.push_str(EMPTY);
        return page(title, &b);
    }
    b.push_str("<h2>Tools</h2>\n");
    let head = [
        "tool",
        "calls",
        "result_bytes",
        "max_result_bytes",
        "result_tokens_est",
        "median_duration_ms",
        "errors",
    ];
    let rows = s.tools.iter().map(|t| {
        vec![
            text(&t.tool),
            number(t.calls),
            number(t.total_bytes),
            number(t.max_bytes),
            number(t.tokens_est),
            number(t.median_ms),
            number(t.errors),
        ]
    });
    b.push_str(&plain_table(&head, rows));
    let of = |f: fn(&crate::stats::ToolStats) -> f64| -> Vec<(&str, f64)> {
        s.tools.iter().map(|t| (t.tool.as_str(), f(t))).collect()
    };
    b.push_str(&bars(
        "Answer size per tool",
        "bytes",
        &of(|t| t.total_bytes as f64),
    ));
    b.push_str(&bars("Median time per call", "ms", &of(|t| t.median_ms)));

    let _ = writeln!(b, "<h2>Largest answers (top {TOP_N})</h2>");
    let rows = s.largest.iter().map(|e| {
        let file = loaded.files.get(e.file).and_then(|f| f.file_name());
        let file = file.map(|f| f.to_string_lossy().into_owned());
        vec![
            text(&e.tool),
            number(e.seq),
            number(e.result_bytes),
            text(file.unwrap_or_default()),
            number(e.line),
        ]
    });
    let head = ["tool", "seq", "result_bytes", "file", "line"];
    b.push_str(&plain_table(&head, rows));

    b.push_str("<h2>Repeated identical calls (at most 60 s apart)</h2>\n");
    let rows = s.repeats.iter().map(|r| {
        vec![
            text(&r.tool),
            text(&r.args),
            number(r.count),
            number(r.first_seq),
            number(r.span_ms),
        ]
    });
    let head = ["tool", "args", "count", "first_seq", "span_ms"];
    b.push_str(&plain_table(&head, rows));

    let _ = writeln!(
        b,
        "<h2>Error loops (same error {ERROR_LOOP_MIN} or more times in a row)</h2>"
    );
    let rows = s.error_loops.iter().map(|l| {
        vec![
            text(&l.tool),
            text(&l.error_code),
            text(&l.error_text),
            number(l.count),
            number(l.first_seq),
        ]
    });
    let head = ["tool", "error_code", "error_text", "count", "first_seq"];
    b.push_str(&plain_table(&head, rows));
    page(title, &b)
}

/// Page of `lohuwika trace compare`: one row per tool. Rows that `--fail-above <fail_above>`
/// reports are red.
pub fn compare_page(changes: &[ToolChange], fail_above: Option<f64>) -> String {
    let title = "LoHuWiKa trace comparison";
    if changes.is_empty() {
        return page(title, EMPTY);
    }
    let mut b = String::new();
    if let Some(limit) = fail_above {
        let _ = writeln!(b, "<p>Red: grew more than {limit} %.</p>");
    }
    let rows: Vec<_> = changes
        .iter()
        .map(|c| {
            let over = fail_above.is_some_and(|limit| c.grew_above(limit));
            let pct = |p| match c.presence {
                Presence::Both => percent_text(p),
                _ => "-".to_owned(),
            };
            let cells = vec![
                text(&c.tool),
                text(c.presence.as_str()),
                number(c.old_total),
                number(c.new_total),
                number(pct(c.total_pct())),
                number(c.old_median),
                number(c.new_median),
                number(pct(c.median_pct())),
            ];
            (if over { "over" } else { "" }, cells)
        })
        .collect();
    let head = [
        "tool",
        "status",
        "old total bytes",
        "new total bytes",
        "change",
        "old median bytes",
        "new median bytes",
        "change",
    ];
    b.push_str(&table(&head, &rows));
    page(title, &b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markup_characters_are_escaped_and_others_stay() {
        assert_eq!(
            escape("<a href=\"x\">'&'</a>"),
            "&lt;a href=&quot;x&quot;&gt;&#39;&amp;&#39;&lt;/a&gt;"
        );
        assert_eq!(escape("µ 1/2"), "µ 1/2");
    }

    #[test]
    fn the_largest_bar_takes_the_whole_width() {
        let svg = bars("t", "ms", &[("a", 2.0), ("b", 8.0)]);
        // Full width 380: 2/8 of it is 95.
        assert!(svg.contains("width=\"95.0\""), "{svg}");
        assert!(svg.contains("width=\"380.0\""), "{svg}");
        // Two rows of 22 pixels.
        assert!(svg.contains("height=\"44\""), "{svg}");
    }

    #[test]
    fn bars_of_zero_have_no_width() {
        let svg = bars("t", "ms", &[("a", 0.0)]);
        assert!(svg.contains("width=\"0.0\""), "{svg}");
    }

    #[test]
    fn a_long_bar_name_is_cut_after_27_characters() {
        let name = "é".repeat(28);
        assert!(bars("t", "u", &[(name.as_str(), 1.0)]).contains(&format!(">{name}</text>")));
        let long = "é".repeat(29);
        let cut = format!(">{}…</text>", "é".repeat(27));
        assert!(bars("t", "u", &[(long.as_str(), 1.0)]).contains(&cut));
    }

    #[test]
    fn a_table_without_rows_says_none() {
        assert_eq!(plain_table(&["h"], std::iter::empty()), "<p>none</p>\n");
        let one = plain_table(&["<h>"], std::iter::once(vec![text("<c>"), number(3)]));
        assert_eq!(
            one,
            "<table><tr><th>&lt;h&gt;</th></tr>\n\
             <tr><td>&lt;c&gt;</td><td class=\"n\">3</td></tr>\n</table>\n"
        );
    }

    #[test]
    fn a_comparison_without_changes_says_so() {
        let p = compare_page(&[], Some(5.0));
        assert!(p.contains("no calls in trace"), "{p}");
        assert!(!p.contains("Red: grew"), "{p}");
    }
}
