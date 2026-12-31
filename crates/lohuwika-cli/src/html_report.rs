// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika run --report html <file>` (LoHuWiKa#071, `docs/api/report.md`): one page with the
//! settings, checks, violated ratings, messages, curves and the netlist. No scripts, no links,
//! every text escaped.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

use lohuwika_core::sim::circuit::{Method, SimResult, Table};
use lohuwika_spice::import::Simulation;
use lohuwika_spice::measure::{Outcome, Signal};

use crate::measure_cmd::{num, row};
use crate::pdf_report::plot::{si, ticks};
use crate::pdf_report::project::Utc;
use crate::ratings_cmd::{self, Found};
use crate::report::{attr, Report};

/// Code of an unknown signal in `--report-signals`.
pub(crate) const UNKNOWN: &str = "E1015";
/// Most signals without `--report-signals`.
const MOST: usize = 20;
/// Curves in one plot.
const PER_PLOT: usize = 5;
/// Pixel columns of a curve (R1).
const COLUMNS: usize = 2000;

/// Plot area and margins in units of the picture.
const LEFT: f64 = 170.0;
const TOP: f64 = 20.0;
const WIDTH: f64 = COLUMNS as f64;
const HEIGHT: f64 = 620.0;
const PICTURE: (f64, f64) = (LEFT + WIDTH + 40.0, TOP + HEIGHT + 100.0);

/// Colours of the curves of a plot, told apart also by colour-blind readers.
const COLOURS: [&str; PER_PLOT] = ["#0072b2", "#d55e00", "#009e73", "#aa4499", "#7a5c00"];

const STYLE: &str = "body{font:14px/1.4 system-ui,sans-serif;margin:2em auto;padding:0 1em;\
max-width:1200px;color:#222;background:#fff}\
table{border-collapse:collapse;margin:.5em 0 1.5em}\
th,td{border:1px solid #ccc;padding:.25em .6em;text-align:left;overflow-wrap:anywhere}\
th{background:#f3f3f3}td.n{text-align:right;font-variant-numeric:tabular-nums}\
td.pass{background:#d9f2dc;color:#0b5a17;font-weight:600}\
td.fail,tr.over td{background:#fbd5d5;color:#7a0000}td.fail{font-weight:600}\
p.note{color:#555}pre{background:#f7f7f7;border:1px solid #ddd;padding:.8em;overflow:auto}\
figure{margin:1em 0 2em}figcaption span{margin-right:1.5em;white-space:nowrap}\
figcaption i{display:inline-block;width:1.6em;height:.25em;margin-right:.4em;vertical-align:middle}\
svg{display:block;width:100%;height:auto}svg text{font:24px system-ui,sans-serif;fill:#222}\
.g{stroke:#ddd;stroke-width:1.5}.f{fill:none;stroke:#222;stroke-width:2}\
.c{fill:none;stroke-width:2.5;stroke-linejoin:round}";

/// The parts of `--report-signals`: split at the commas outside of parentheses.
pub(crate) fn split(list: &str) -> Vec<String> {
    let mut depth = 0_i32;
    list.split(|c| {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            _ => {}
        }
        c == ',' && depth <= 0
    })
    .map(|s| s.trim().to_owned())
    .filter(|s| !s.is_empty())
    .collect()
}

/// Largest and smallest value per pixel column, with the first and the last one, so that the
/// line to the next column starts at the right point.
struct Curve {
    name: String,
    signal: Signal,
    /// Points in time order: position 0 to [`COLUMNS`], value.
    points: Vec<(f64, f64)>,
    /// Column of the open points.
    column: usize,
    /// First, smallest, largest and last point of the open column, each with its number.
    open: Option<[(usize, f64, f64); 4]>,
    count: usize,
}

impl Curve {
    fn new(name: String, signal: Signal) -> Self {
        Self {
            name,
            signal,
            points: Vec::new(),
            column: 0,
            open: None,
            count: 0,
        }
    }

    /// The next point at position `x`; a value that is not finite is left out.
    fn push(&mut self, x: f64, v: f64) {
        if !v.is_finite() {
            return;
        }
        let column = (x as usize).min(COLUMNS - 1);
        if column != self.column {
            self.close();
            self.column = column;
        }
        let p = (self.count, x, v);
        self.count += 1;
        let [_, low, high, last] = self.open.get_or_insert([p; 4]);
        if v < low.2 {
            *low = p;
        }
        if v > high.2 {
            *high = p;
        }
        *last = p;
    }

    fn close(&mut self) {
        if let Some(mut four) = self.open.take() {
            four.sort_unstable_by_key(|p| p.0);
            let mut before = None;
            for (k, x, v) in four {
                if before != Some(k) {
                    self.points.push((x, v));
                }
                before = Some(k);
            }
        }
    }
}

/// What the page shows besides the [`Report`].
#[derive(Default)]
pub(crate) struct Page {
    /// `--report-signals`, empty: node voltages. `None`: no HTML report.
    pub wanted: Option<Vec<String>>,
    /// [`Page::choose`] found an unknown signal.
    pub refused: bool,
    settings: Vec<(&'static str, String)>,
    curves: Vec<Curve>,
    note: String,
    /// Time range of the plots; `None`: the run gave no waveform.
    span: Option<(f64, f64)>,
    violations: Found,
    messages: Vec<String>,
    /// `--library`.
    pub libraries: Vec<String>,
}

/// Folders of this machine and what the page shows for them (LoHuWiKa#251).
struct Folders(Vec<(String, String)>);

impl Folders {
    /// Nothing for the folder of `netlist`, the last part of a library folder, `~` for the home
    /// folder. Longest first: they can be inside of each other.
    fn new(netlist: &str, libraries: &[String]) -> Self {
        let mut list = Vec::new();
        let mut add = |folder: &Path, shown: &str| {
            let real = std::fs::canonicalize(folder);
            for f in [Some(folder), real.as_deref().ok()].into_iter().flatten() {
                let f = f.to_string_lossy();
                let f = f.trim_end_matches(['/', '\\']);
                if !f.is_empty() && f != "." {
                    list.push((f.to_owned(), shown.to_owned()));
                }
            }
        };
        match Path::new(netlist).parent() {
            Some(p) if !p.as_os_str().is_empty() => add(p, ""),
            _ => add(Path::new("."), ""),
        }
        for l in libraries {
            add(Path::new(l), &file_name(l.trim_end_matches(['/', '\\'])));
        }
        let var = |name| std::env::var(name).ok().filter(|h| !h.is_empty());
        if let Some(home) = var("HOME").or_else(|| var("USERPROFILE")) {
            add(Path::new(&home), "~");
        }
        list.sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
        Self(list)
    }

    fn shorten(&self, text: &str) -> String {
        self.0.iter().fold(text.to_owned(), |t, (f, shown)| {
            without_folder(&t, f, shown)
        })
    }
}

/// A path in a text ends before `rest`. A dot belongs to it only if the name goes on after it.
fn ends_path(rest: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || "_-~".contains(c);
    !rest.trim_start_matches('.').starts_with(part)
}

/// `text` with `folder` and every path below it starting at `shown` instead; the folder itself is
/// `.` if `shown` is empty. `/` and `\` are the same.
fn without_folder(text: &str, folder: &str, shown: &str) -> String {
    let separator = |c: char| c == '/' || c == '\\';
    let same = |a: u8, b: u8| a == b || (separator(a.into()) && separator(b.into()));
    let mut out = String::with_capacity(text.len());
    let mut last = None;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        // Not in the middle of a longer path.
        let starts = last.map_or(true, |l: char| {
            !(l.is_alphanumeric() || separator(l) || "._-~".contains(l))
        });
        let head = rest.as_bytes().get(..folder.len()).unwrap_or_default();
        let hit = starts
            && head.len() == folder.len()
            && head
                .iter()
                .zip(folder.as_bytes())
                .all(|(&a, &b)| same(a, b));
        if let Some(after) = rest.get(folder.len()..).filter(|_| hit) {
            if after.starts_with(separator) {
                out.push_str(shown);
                rest = if shown.is_empty() { &after[1..] } else { after };
                last = Some('/');
                continue;
            }
            // The folder itself (LoHuWiKa#259). A name without separator may be any word.
            if folder.contains(separator) && ends_path(after) {
                out.push_str(if shown.is_empty() { "." } else { shown });
                rest = after;
                last = Some('.');
                continue;
            }
        }
        out.push(c);
        last = Some(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

impl Page {
    /// Find the signals and note the settings of `simulation`. Error: the unknown signal.
    pub(crate) fn choose(
        &mut self,
        simulation: &Simulation,
        err: &mut dyn Write,
    ) -> Result<(), String> {
        let Some(wanted) = &self.wanted else {
            return Ok(());
        };
        let all: Vec<String> = if wanted.is_empty() {
            let nodes = simulation.shown_columns().0.nodes;
            nodes.iter().skip(1).map(|n| format!("v({n})")).collect()
        } else {
            wanted.clone()
        };
        let most = if wanted.is_empty() { MOST } else { all.len() };
        if all.len() > most {
            self.note = format!(
                "{most} of {} signals shown; use --report-signals",
                all.len()
            );
            let _ = writeln!(err, "notice: --report html: {}", self.note);
        }
        for name in all.into_iter().take(most) {
            let Some(signal) = simulation.signal(&name) else {
                self.refused = true;
                return Err(name);
            };
            self.curves.push(Curve::new(name, signal));
        }
        let s = &simulation.settings;
        let seconds = |t: f64| format!("{} s", num(Some(t)));
        let method = match s.method {
            Method::Trapezoid => "trapezoid",
            Method::BDF2 => "gear",
            Method::BackwardEuler => "backward Euler",
        };
        self.settings = vec![
            ("analysis", "operating point".to_owned()),
            ("reltol", num(Some(s.rel_tol))),
            ("abstol", num(Some(s.abs_tol))),
            ("method", method.to_owned()),
        ];
        if simulation.dc.is_some() {
            self.settings[0].1 = "DC sweep".to_owned();
        }
        if simulation.ac.is_some() {
            self.settings[0].1 = "small-signal analysis".to_owned();
        }
        if simulation.noise.is_some() {
            self.settings[0].1 = "noise analysis".to_owned();
        }
        if simulation.pz.is_some() {
            self.settings[0].1 = "pole-zero analysis".to_owned();
        }
        if simulation.hb.is_some() {
            self.settings[0].1 = "harmonic balance".to_owned();
        }
        if simulation.transient {
            self.settings[0].1 = "transient".to_owned();
            let times = [
                ("start of the output", seconds(simulation.start)),
                ("stop", seconds(s.stop)),
                ("largest step", seconds(s.max_step)),
            ];
            self.settings.splice(1..1, times);
        }
        if let Some(f) = s.fast {
            self.settings
                .push(("fast mode", format!("level {}", f.level)));
        }
        Ok(())
    }

    /// Take the curves over `span` from the rows of `table`, or else of `result`.
    pub(crate) fn fill(
        &mut self,
        span: (f64, f64),
        violations: &Found,
        table: Option<&Table>,
        result: &SimResult,
    ) {
        if self.wanted.is_none() {
            return;
        }
        self.violations = violations.clone();
        self.span = Some(span);
        let (from, to) = span;
        let curves = &mut self.curves;
        ratings_cmd::each_row(table, result, |row| {
            if (from..=to).contains(&row[0]) {
                let x = (row[0] - from) / (to - from) * WIDTH;
                for c in curves.iter_mut() {
                    let v = c.signal.value(row);
                    c.push(x, v);
                }
            }
        });
        self.curves.iter_mut().for_each(Curve::close);
    }

    /// Keep the warnings and notices of the standard error `text`.
    pub(crate) fn messages(&mut self, text: &[u8]) {
        let text = String::from_utf8_lossy(text);
        let kept = text.lines().filter(|l| {
            ["warning: ", "notice: "]
                .iter()
                .any(|w| l.starts_with(w) || l.contains(&format!(": {w}")))
        });
        self.messages = kept.map(str::to_owned).collect();
    }

    /// The page.
    pub(crate) fn html(&self, report: &Report) -> String {
        let name = file_name(&report.netlist);
        // A shared page holds no local folders.
        let folders = Folders::new(&report.netlist, &self.libraries);
        let local = |text: &str| attr(&folders.shorten(&text.replace(&report.netlist, &name)));
        let title = format!("LoHuWiKa: {}", attr(&name));
        let mut t = format!(
            "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
             <meta name=\"viewport\" content=\"width=device-width\">\n\
             <meta http-equiv=\"Content-Security-Policy\" \
             content=\"default-src 'none'; style-src 'unsafe-inline'\">\n\
             <title>{title}</title>\n<style>{STYLE}</style></head>\n<body><h1>{title}</h1>\n"
        );
        let (class, verdict) = match report.status {
            "ok" => ("pass", "OK"),
            "failed" => ("fail", "FAILED"),
            _ => ("fail", "ERROR"),
        };
        let _ = writeln!(
            t,
            "<table><tr><th>result</th><td class=\"{class}\">{verdict}</td></tr>"
        );
        let head = [
            (
                "LoHuWiKa version",
                lohuwika_core::version::version().to_owned(),
            ),
            ("date", Utc::now().text()),
            ("run time", format!("{} ms", report.duration_ms)),
        ];
        for (key, value) in head.iter().chain(&self.settings) {
            let _ = writeln!(t, "<tr><th>{key}</th><td>{}</td></tr>", attr(value));
        }
        t.push_str("</table>\n");
        if !report.errors.is_empty() {
            t.push_str("<h2>Errors</h2>\n<ul>\n");
            for (code, text) in &report.errors {
                let _ = writeln!(t, "<li>{code}: {}</li>", local(text));
            }
            t.push_str("</ul>\n");
        }
        checks(&report.outcomes, &mut t);
        if let Some(list) = &self.violations.ratings {
            t.push_str("<h2>Part ratings</h2>\n");
            if list.is_empty() {
                t.push_str("<p>no violations</p>\n");
            } else {
                rows(&ratings_cmd::rows(list), "over", &mut t);
            }
        }
        if let Some(list) = &self.violations.limits {
            t.push_str("<h2>Part limits</h2>\n");
            if list.is_empty() {
                t.push_str("<p>no violations</p>\n");
            } else {
                t.push_str("<ul>\n");
                for v in list {
                    let text = ratings_cmd::limit_text(v);
                    let _ = writeln!(t, "<li class=\"over\">{}</li>", attr(&text));
                }
                t.push_str("</ul>\n");
            }
        }
        if !self.messages.is_empty() {
            t.push_str("<h2>Warnings and notices</h2>\n<ul>\n");
            for m in &self.messages {
                let _ = writeln!(t, "<li>{}</li>", local(m));
            }
            t.push_str("</ul>\n");
        }
        t.push_str("<h2>Curves</h2>\n");
        self.plots(&mut t);
        t.push_str("<h2>Netlist</h2>\n");
        let _ = match std::fs::read(&report.netlist) {
            Ok(text) => writeln!(t, "<pre>{}</pre>", block(&String::from_utf8_lossy(&text))),
            Err(_) => writeln!(t, "<p class=\"note\">not readable</p>"),
        };
        t.push_str("</body></html>\n");
        t
    }

    fn plots(&self, t: &mut String) {
        let Some(span) = self.span else {
            t.push_str("<p class=\"note\">The run gave no waveform.</p>\n");
            return;
        };
        if !self.note.is_empty() {
            let _ = writeln!(t, "<p class=\"note\">{}</p>", attr(&self.note));
        }
        for unit in ["V", "A"] {
            let same: Vec<&Curve> = self
                .curves
                .iter()
                .filter(|c| c.signal.unit() == unit)
                .collect();
            for group in same.chunks(PER_PLOT) {
                plot(group, unit, span, t);
            }
        }
    }
}

/// File name without its folder.
fn file_name(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map_or_else(|| path.to_owned(), |n| n.to_string_lossy().into_owned())
}

/// `text` as the content of `<pre>`, lines kept.
fn block(text: &str) -> String {
    text.lines().map(|l| attr(l) + "\n").collect()
}

/// Table with a header row; every other row has `class`.
fn rows<const N: usize>(rows: &[[String; N]], class: &str, t: &mut String) {
    t.push_str("<table>\n");
    for (k, row) in rows.iter().enumerate() {
        let (tag, open) = if k == 0 {
            ("th", "<tr>".to_owned())
        } else {
            ("td", format!("<tr class=\"{class}\">"))
        };
        t.push_str(&open);
        for cell in row {
            let _ = write!(t, "<{tag}>{}</{tag}>", attr(cell));
        }
        t.push_str("</tr>\n");
    }
    t.push_str("</table>\n");
}

/// The table of the measurements.
fn checks(outcomes: &[Outcome], t: &mut String) {
    t.push_str("<h2>Checks</h2>\n");
    if outcomes.is_empty() {
        t.push_str("<p class=\"note\">The run gave no measurements.</p>\n");
        return;
    }
    t.push_str("<table>\n<tr>");
    for h in ["name", "value", "unit", "min", "max", "result"] {
        let _ = write!(t, "<th>{h}</th>");
    }
    t.push_str("</tr>\n");
    for o in outcomes {
        let [name, value, unit, min, max, result] = row(o);
        let class = match result.as_str() {
            "PASS" => "pass",
            "FAIL" => "fail",
            _ => "none",
        };
        let _ = writeln!(
            t,
            "<tr><td>{}</td><td class=\"n\">{value}</td><td>{}</td><td class=\"n\">{min}</td>\
             <td class=\"n\">{max}</td><td class=\"{class}\">{result}</td></tr>",
            attr(&name),
            attr(&unit)
        );
    }
    t.push_str("</table>\n");
}

/// Number with one decimal, without `.0`.
fn short(v: f64) -> String {
    let s = format!("{v:.1}");
    match s.strip_suffix(".0") {
        Some("-0") => "0".to_owned(),
        Some(whole) => whole.to_owned(),
        None => s,
    }
}

/// One plot: axes with units, grid, curves; the legend below it.
fn plot(curves: &[&Curve], unit: &str, (from, to): (f64, f64), t: &mut String) {
    let values = || curves.iter().flat_map(|c| c.points.iter().map(|p| p.1));
    let low = values().fold(f64::INFINITY, f64::min);
    let high = values().fold(f64::NEG_INFINITY, f64::max);
    let (low, high, levels) = if low <= high {
        ticks(low, high)
    } else {
        ticks(0.0, 1.0)
    };
    let quantity = if unit == "V" { "voltage" } else { "current" };
    let y = |v: f64| TOP + HEIGHT - (v - low) / (high - low) * HEIGHT;
    let names: Vec<String> = curves.iter().map(|c| attr(&c.name)).collect();
    let _ = writeln!(
        t,
        "<figure><svg role=\"img\" aria-label=\"{quantity} over time: {}\" viewBox=\"0 0 {} {}\">",
        names.join(" "),
        PICTURE.0,
        PICTURE.1
    );
    let bottom = TOP + HEIGHT;
    let (_, _, times) = ticks(from, to);
    let inside = |v: &f64| (from..=to).contains(v);
    for time in times.into_iter().filter(inside) {
        let x = short(LEFT + (time - from) / (to - from) * WIDTH);
        let _ = writeln!(
            t,
            "<path class=\"g\" d=\"M{x} {TOP}V{bottom}\"/>\
             <text x=\"{x}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
            bottom + 32.0,
            si(time)
        );
    }
    for level in levels {
        let at = y(level);
        let _ = writeln!(
            t,
            "<path class=\"g\" d=\"M{LEFT} {0}H{1}\"/>\
             <text x=\"{2}\" y=\"{3}\" text-anchor=\"end\">{4}</text>",
            short(at),
            LEFT + WIDTH,
            LEFT - 12.0,
            short(at + 8.0),
            si(level)
        );
    }
    let _ = writeln!(
        t,
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">time [s]</text>\
         <text x=\"30\" y=\"{2}\" transform=\"rotate(-90 30 {2})\" text-anchor=\"middle\">\
         {quantity} [{unit}]</text>",
        LEFT + WIDTH / 2.0,
        bottom + 80.0,
        TOP + HEIGHT / 2.0
    );
    // The first signal is drawn last: on top of the others.
    for (c, colour) in curves.iter().zip(COLOURS).rev() {
        let mut d = String::new();
        for (k, &(x, v)) in c.points.iter().enumerate() {
            d.push(if k == 0 { 'M' } else { 'L' });
            d.push_str(&short(LEFT + x));
            d.push(' ');
            d.push_str(&short(y(v)));
        }
        let _ = writeln!(t, "<path class=\"c\" stroke=\"{colour}\" d=\"{d}\"/>");
    }
    let _ = writeln!(
        t,
        "<rect class=\"f\" x=\"{LEFT}\" y=\"{TOP}\" width=\"{WIDTH}\" height=\"{HEIGHT}\"/></svg>"
    );
    t.push_str("<figcaption>");
    for (name, colour) in names.iter().zip(COLOURS) {
        let _ = write!(
            t,
            "<span><i style=\"background:{colour}\"></i>{name}</span>"
        );
    }
    t.push_str("</figcaption></figure>\n");
}

/// Standard error that also keeps its text for the page, if `keep`.
pub(crate) struct Tee<'a> {
    err: &'a mut dyn Write,
    keep: bool,
    pub text: Vec<u8>,
}

impl<'a> Tee<'a> {
    pub(crate) fn new(err: &'a mut dyn Write, keep: bool) -> Self {
        Self {
            err,
            keep,
            text: Vec::new(),
        }
    }
}

impl Write for Tee<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.keep {
            self.text.extend_from_slice(buf);
        }
        self.err.write_all(buf)?;
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.err.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_itself_is_shortened() {
        for (text, want) in [
            ("/home/me/lib", "lib"),
            ("/home/me/lib: no library.toml", "lib: no library.toml"),
            (
                "in '/home/me/lib' and \"/home/me/lib\"",
                "in 'lib' and \"lib\"",
            ),
            ("not in /home/me/lib.", "not in lib."),
            ("\\home\\me\\lib (E1)", "lib (E1)"),
            ("/home/me/lib/a.toml", "lib/a.toml"),
        ] {
            assert_eq!(without_folder(text, "/home/me/lib", "lib"), want);
        }
        assert_eq!(without_folder("/a/net: x", "/a/net", ""), ".: x");
    }

    #[test]
    fn other_folders_and_words_stay() {
        for text in [
            "/home/me/lib2: x",
            "/home/me/lib-old",
            "/home/me/lib.old/a",
            "/home/me/lib_x",
            "/mnt/home/me/lib",
        ] {
            assert_eq!(without_folder(text, "/home/me/lib", "lib"), text);
        }
        // A netlist `out/n.cir`: the word is no path.
        assert_eq!(without_folder("net 'out'", "out", ""), "net 'out'");
        assert_eq!(without_folder("out/a.cir", "out", ""), "a.cir");
    }

    #[test]
    fn signals_are_split_at_commas_outside_of_parentheses() {
        assert_eq!(split("v(a,b), i(r1),,out "), ["v(a,b)", "i(r1)", "out"]);
        assert!(split(" , ").is_empty());
    }

    #[test]
    fn a_number_has_at_most_one_decimal_and_no_minus_zero() {
        for (v, want) in [(2.0, "2"), (2.25001, "2.3"), (-0.01, "0"), (-1.0, "-1")] {
            assert_eq!(short(v), want, "{v}");
        }
    }

    #[test]
    fn text_is_escaped_in_blocks_and_table_cells() {
        assert_eq!(block("a<b\r\n&"), "a&lt;b\n&amp;\n");
        let mut t = String::new();
        rows(&[["h<".to_owned()], ["'".to_owned()]], "over", &mut t);
        assert_eq!(
            t,
            "<table>\n<tr><th>h&lt;</th></tr>\n<tr class=\"over\"><td>&apos;</td></tr>\n</table>\n"
        );
        assert_eq!(file_name("a/b.cir"), "b.cir");
        assert_eq!(file_name(".."), "..");
    }

    #[test]
    fn only_warnings_and_notices_are_kept_as_messages() {
        let mut page = Page::default();
        page.messages(b"warning: a\nn.cir:3: notice: b\nerror: c\nwarnings: d\n");
        assert_eq!(page.messages, ["warning: a", "n.cir:3: notice: b"]);
    }

    /// A curve of `v(a)`; the values do not come from the signal here.
    fn curve() -> Curve {
        use lohuwika_spice::import::{build_simulation, ImportOptions};
        use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
        let text = "t\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n";
        let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
        let flat = flatten(&deck, &FlattenOptions::default());
        let s = build_simulation(&flat, &ImportOptions::default()).expect("netlist");
        Curve::new("v(a)".to_owned(), s.signal("v(a)").expect("signal"))
    }

    #[test]
    fn a_pixel_column_keeps_first_low_high_and_last_in_time_order() {
        let mut c = curve();
        for (x, v) in [
            (0.0, 1.0),
            (0.1, 3.0),
            (0.2, 5.0),
            (0.3, -2.0),
            (0.4, 2.0),
            (0.5, 3.0),
        ] {
            c.push(x, v);
        }
        c.close();
        assert_eq!(c.points, [(0.0, 1.0), (0.2, 5.0), (0.3, -2.0), (0.5, 3.0)]);
    }

    #[test]
    fn values_that_are_not_finite_are_left_out_and_the_end_stays_in_the_last_column() {
        let mut c = curve();
        c.push(0.0, f64::NAN);
        c.push(0.5, f64::INFINITY);
        c.close();
        assert!(c.points.is_empty());
        // 2000 is in the column of 1999: of equal values the first and the last stay.
        for x in [1999.2, 1999.5, 2000.0] {
            c.push(x, 1.0);
        }
        c.close();
        assert_eq!(c.points, [(1999.2, 1.0), (2000.0, 1.0)]);
    }
}
