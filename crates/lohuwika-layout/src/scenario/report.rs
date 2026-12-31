// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Files of a scenario (LoHuWiKa#039 R6): `report.md`, `log.csv`, plots, and which values of the fuses
//! are proven and which are assumed.

use std::fmt::Write;
use std::path::Path;

use lohuwika_libformat::diag::{Diagnostics, Severity};
use lohuwika_libformat::part::check_part_file;
use lohuwika_libformat::part::fuse::FuseElement;
use lohuwika_libformat::toml::{self, Node, Table};

use super::check::{passed, spread, Check};
use super::config::Scenario;
use super::{Input, Log};
use crate::dc::write_coded;
use crate::thermal::output::{cannot_write, image};
use crate::thermal::time_text;
use crate::LayoutError;

/// Most rows of the table over time.
const TIMES: usize = 12;

/// A value of the fuse and where it comes from.
#[derive(Clone, Debug, PartialEq)]
pub struct Value {
    pub what: String,
    pub value: String,
    pub assumed: bool,
    pub source: String,
}

/// The fuse part of a scenario.
#[derive(Clone, Debug, PartialEq)]
pub struct FusePart {
    pub id: String,
    pub element: FuseElement,
    pub values: Vec<Value>,
}

/// Read the part file. E0903 when it has errors or is no fuse, E0920 and E0922 for the rating.
pub fn part(s: &Scenario) -> Result<FusePart, LayoutError> {
    let path = s.path.parent().unwrap_or(Path::new("")).join(&s.part);
    let bad = |what: String| {
        let what = format!("cannot use fuse part '{}': {what}", s.part);
        LayoutError::input("E0903", what)
    };
    let mut found = Diagnostics::new();
    let info = check_part_file(&path.to_string_lossy(), &s.part, &mut found);
    if let Some(d) = found.items().iter().find(|d| d.severity == Severity::Error) {
        return Err(bad(format!("{}: {}", d.code, d.message)));
    }
    let fuse = info
        .fuse
        .ok_or_else(|| bad("it has no [fuse]".to_owned()))?;
    let element = *fuse
        .element(&info.id, s.rating_a)
        .map_err(|(code, text)| LayoutError::input(code, text))?;
    let text = std::fs::read_to_string(&path).map_err(|e| bad(e.to_string()))?;
    let root = toml::parse(&text).map_err(|e| bad(e.message.clone()))?;
    Ok(FusePart {
        values: values(&root, &element),
        id: info.id,
        element,
    })
}

fn text<'a>(t: &'a Table, key: &str) -> &'a str {
    t.get(key).and_then(Node::as_str).unwrap_or_default()
}

fn number(t: &Table, key: &str) -> Option<f64> {
    t.get(key).and_then(Node::as_f64)
}

/// The values of the element: the time windows with their source, all others from the part file. Values
/// of a part whose `[part.source]` is an estimate are assumed.
fn values(root: &Table, e: &FuseElement) -> Vec<Value> {
    let sub = |t: &Table, key: &str| t.get(key).and_then(Node::as_table).cloned();
    let source = sub(root, "part").and_then(|p| sub(&p, "source"));
    let title = source.as_ref().map_or("", |s| text(s, "title")).to_owned();
    // No `kind` counts as an estimate.
    let kind = source.as_ref().map_or("", |s| text(s, "kind"));
    let estimate = ["", "estimate"].contains(&kind);
    let fuse = sub(root, "fuse");
    let curve = fuse.as_ref().and_then(|f| f.get("curve")?.as_array());
    let rows = curve.into_iter().flatten().filter_map(Node::as_table);
    let rows = rows.filter(|r| {
        number(r, "rating_from").map_or(true, |v| e.rating_a >= v * (1.0 - 1e-9))
            && number(r, "rating_to").map_or(true, |v| e.rating_a <= v * (1.0 + 1e-9))
    });
    let mut out: Vec<Value> = rows
        .map(|r| {
            let k = number(r, "multiple").unwrap_or(0.0);
            let lo = number(r, "t_min").unwrap_or(0.0);
            let hi = number(r, "t_max").map_or("no limit".to_owned(), |t| format!("{t} s"));
            Value {
                what: format!(
                    "time to blow at {k} × rated current ({} A)",
                    super::check::round(k * e.rating_a)
                ),
                value: format!("{lo} s to {hi}"),
                assumed: r.get("assumed").and_then(Node::as_bool) == Some(true),
                source: text(r, "source").to_owned(),
            }
        })
        .collect();
    let list = root.get("parameters").and_then(Node::as_array);
    let list: Vec<&Table> = list
        .into_iter()
        .flatten()
        .filter_map(Node::as_table)
        .collect();
    for (name, value, unit) in [
        ("r_cold", e.r_cold * 1e3, "mOhm"),
        ("r_th", e.r_th, "K/W"),
        ("c_th", e.c_th * 1e3, "mJ/K"),
        ("t_melt", e.t_melt, "°C"),
        ("tempco", e.tempco, "1/K"),
    ] {
        let about = list.iter().find(|p| text(p, "name") == name);
        let about = about.map_or("", |p| text(p, "description"));
        let about = about.split(", from the row").next().unwrap_or_default();
        out.push(Value {
            what: format!("`{name}`: {about}"),
            value: format!("{} {unit}", super::check::round(value * 1e3) / 1e3),
            assumed: estimate,
            source: title.clone(),
        });
    }
    out
}

/// Short text about the values, for standard output.
fn origin(p: &FusePart) -> String {
    let count = |assumed: bool| p.values.iter().filter(|v| v.assumed == assumed).count();
    let names = p
        .values
        .iter()
        .filter(|v| v.assumed)
        .filter_map(|v| v.what.split('`').nth(1));
    let names: Vec<&str> = names.collect();
    format!(
        "fuse values: {} from datasheets (time limits), {} assumed ({}); no measured fuse",
        count(false),
        count(true),
        names.join(", ")
    )
}

/// Write the folder and return the text for standard output.
pub fn write(
    s: &Scenario,
    input: &Input,
    log: &Log,
    checks: &[Check],
    folder: &Path,
) -> Result<String, LayoutError> {
    std::fs::create_dir_all(folder).map_err(|e| cannot_write(folder, &e))?;
    let part = part(s)?;
    let file = |name: &str, bytes: &[u8]| write_coded(&folder.join(name), bytes, "E0904");
    // Maps of an earlier run would not fit this report.
    if let Ok(old) = std::fs::read_dir(folder) {
        for f in old.flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if name.starts_with("blow_") && name.ends_with(".png") {
                std::fs::remove_file(f.path()).map_err(|e| cannot_write(&f.path(), &e))?;
            }
        }
    }
    file("log.csv", csv(log).as_bytes())?;
    let end = log.rows.last().map_or(0.0, |r| r.t_s);
    file("currents.svg", plot(log, (0.0, end)).as_bytes())?;
    let from = log.blows.first().map(|b| b.t_s);
    let cascade = from.map(|t| (t - (end - t).max(1e-3) * 0.2).max(0.0));
    if let Some(from) = cascade {
        file("cascade.svg", plot(log, (from, end)).as_bytes())?;
    }
    let scale = (
        input.cfg.thermal.ambient_c,
        log.maps
            .iter()
            .flat_map(|m| &m.1)
            .fold(input.cfg.thermal.ambient_c + 1.0, |a, t| a.max(*t)),
    );
    for (name, t) in &log.maps {
        file(name, &image(&log.grid, t, Some(scale)))?;
    }
    let md = markdown(s, input, log, checks, &part, scale, cascade.is_some());
    file("report.md", md.as_bytes())?;

    let mut out = format!("scenario {}: {}\n", s.name, verdict(checks));
    for b in &log.blows {
        let _ = writeln!(
            out,
            "fuse {} blew at t = {:.4} s, I = {:.2} A, pads {:.1} °C",
            log.names[b.fuse], b.t_s, b.current_a, b.pads_c
        );
    }
    if log.blows.is_empty() {
        let _ = writeln!(out, "no fuse blew in {} s", time_text(end));
    }
    let _ = writeln!(out, "hottest place of the board: {:.1} °C", hottest(log).0);
    for c in checks {
        let _ = match &c.failed {
            None => writeln!(out, "ok    {}", c.name),
            Some(why) => writeln!(out, "FAIL  {}: {why}", c.name),
        };
    }
    let _ = writeln!(out, "{}", origin(&part));
    let _ = writeln!(out, "report: {}", folder.join("report.md").display());
    Ok(out)
}

fn verdict(checks: &[Check]) -> &'static str {
    if passed(checks) {
        "passed"
    } else {
        "failed"
    }
}

/// Highest temperature of the board and its time.
fn hottest(log: &Log) -> (f64, f64) {
    log.rows
        .iter()
        .map(|r| (r.max_c, r.t_s))
        .fold(
            (f64::NEG_INFINITY, 0.0),
            |a, b| if b.0 > a.0 { b } else { a },
        )
}

fn csv(log: &Log) -> String {
    let mut out = "t_s,max_c,energy_error".to_owned();
    for what in ["I", "T_element", "T_pads"] {
        for n in &log.names {
            let _ = write!(out, ",{what}({n})");
        }
    }
    out.push('\n');
    for r in &log.rows {
        let _ = write!(
            out,
            "{},{:.4},{:.3e}",
            time_text(r.t_s),
            r.max_c,
            r.energy_error
        );
        r.current_a
            .iter()
            .for_each(|i| out.push_str(&format!(",{i:.6e}")));
        for (t, blown) in r.element_c.iter().zip(&r.blown) {
            // The element is gone.
            out.push_str(&if *blown {
                ",".to_owned()
            } else {
                format!(",{t:.3}")
            });
        }
        r.pads_c
            .iter()
            .for_each(|t| out.push_str(&format!(",{t:.3}")));
        out.push('\n');
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn markdown(
    s: &Scenario,
    input: &Input,
    log: &Log,
    checks: &[Check],
    part: &FusePart,
    scale: (f64, f64),
    cascade: bool,
) -> String {
    let mut o = format!("# {}\n\nResult: **{}**.\n", s.title, verdict(checks));
    if let Some(e) = &log.error {
        let _ = writeln!(
            o,
            "\nThe run stopped with `{e}`. The values below end there."
        );
    }
    let file = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    let t = &input.cfg.thermal;
    let _ = write!(
        o,
        "\n| Input | Value |\n|---|---|\n\
         | Board | `{}`, grid {} mm |\n\
         | Current | {} A into `{}`, contact {} µOhm |\n\
         | Fuses | {} × `{}`, {} A |\n\
         | Longest time | {} s |\n\
         | Air | {} °C, h = {} W/(m²·K), emissivity {} |\n\
         | Ambient of the fuse elements | {} |\n",
        file(&s.board),
        log.grid.h,
        s.current_a,
        s.pad,
        super::check::round(s.contact_ohm * 1e6),
        s.refs.len(),
        part.id,
        s.rating_a,
        time_text(s.t_end),
        t.ambient_c,
        t.h,
        t.emissivity,
        if s.ambient_from_board {
            "temperature of the pads"
        } else {
            "the air, not the board"
        },
    );
    o.push_str("\n## Checks\n\n| Check | Result |\n|---|---|\n");
    for c in checks {
        let result = c
            .failed
            .as_ref()
            .map_or("ok".to_owned(), |w| format!("**FAIL**: {w}"));
        let _ = writeln!(o, "| {} | {result} |", c.name);
    }
    o.push_str("\n## Blown fuses\n\n");
    if log.blows.is_empty() {
        o.push_str("None.\n");
    } else {
        o.push_str(
            "| No. | Fuse | Distance to the source | Time | Current | Pads | Hottest place of the board | Map |\n\
             |---|---|---|---|---|---|---|---|\n",
        );
        for (k, b) in log.blows.iter().enumerate() {
            let _ = writeln!(
                o,
                "| {} | {} | {:.1} mm | {:.4} s | {:.2} A | {:.1} °C | {:.1} °C | [map]({}) |",
                k + 1,
                log.names[b.fuse],
                log.distance_mm[b.fuse],
                b.t_s,
                b.current_a,
                b.pads_c,
                b.board_max_c,
                log.maps[k].0
            );
        }
    }
    let (max, at) = hottest(log);
    let (off, k, when) = spread(log);
    let _ = write!(
        o,
        "\n## Over time\n\nHottest place of the board: {max:.1} °C at {at:.3} s. While all fuses are intact, {} is \
         furthest from the mean current: {:.2} % at {when:.3} s.\n\n\
         | Time | Hottest place | Rise | Smallest and largest fuse current | Hottest pads of a fuse |\n\
         |---|---|---|---|---|\n",
        log.names[k],
        off * 100.0,
    );
    for r in sample(log) {
        let intact = || r.current_a.iter().zip(&r.blown).filter(|c| !c.1);
        let lo = intact().fold(f64::INFINITY, |a, c| a.min(*c.0));
        let hi = intact().fold(0.0, |a: f64, c| a.max(*c.0));
        let pads = r.pads_c.iter().fold(f64::NEG_INFINITY, |a, t| a.max(*t));
        let _ = writeln!(
            o,
            "| {:.3} s | {:.1} °C | {:.1} K | {lo:.2} A, {hi:.2} A | {pads:.1} °C |",
            r.t_s,
            r.max_c,
            r.max_c - t.ambient_c
        );
    }
    o.push_str("\n![Currents of the fuses](currents.svg)\n");
    if cascade {
        o.push_str("\n![The same from the first blow on](cascade.svg)\n");
    }
    let _ = write!(
        o,
        "\nMap at the end: [end.png](end.png). In all maps blue is {:.0} °C and red {:.0} °C; front \
         copper above, back copper below. All steps: [log.csv](log.csv).\n",
        scale.0, scale.1
    );
    o.push_str(
        "\n## Which fuse values are proven\n\n\
         No fuse was measured. \"Datasheet\" means: a limit typed in by hand from public datasheets, which quote \
         the standard; the standard itself was not read. A limit is a window, so the real time lies anywhere in it.\n\n\
         | Value | Used | Status | Source |\n|---|---|---|---|\n",
    );
    for v in &part.values {
        let status = if v.assumed {
            "**assumed**"
        } else {
            "datasheet"
        };
        let _ = writeln!(o, "| {} | {} | {status} | {} |", v.what, v.value, v.source);
    }
    o.push_str(
        "\n`t_melt` and `tempco` are material values of zinc; that the element is zinc is assumed. `r_cold`, `r_th` and \
         `c_th` were chosen so that the time to blow lies inside the windows.\n\
         \nSo the time and current of a blow here are an estimate for a typical fuse, not the values of a product. \
         Assumed too: the footprints, the contact resistance of the screw, the air, the material of the board, and that \
         all heat of a fuse goes into its two pads.\n",
    );
    for w in &log.warnings {
        let _ = writeln!(o, "\nWarning: {w}");
    }
    o
}

/// Some states, evenly spread over the time, and the last one.
fn sample(log: &Log) -> Vec<&super::Row> {
    let end = log.rows.last().map_or(0.0, |r| r.t_s);
    let mut out: Vec<&super::Row> = Vec::new();
    for r in &log.rows {
        let due = end * out.len() as f64 / TIMES as f64;
        if out.len() < TIMES && r.t_s >= due {
            out.push(r);
        }
    }
    out.extend(log.rows.iter().rev().find(|r| r.blown.contains(&false)));
    out.dedup_by(|a, b| a.t_s == b.t_s);
    out
}

/// A round step so that `span` has 4 to 10 of them.
fn tick(span: f64) -> f64 {
    let mut step = 1e-6;
    loop {
        for f in [1.0, 2.0, 5.0] {
            if span / (step * f) <= 10.0 {
                return step * f;
            }
        }
        step *= 10.0;
    }
}

/// SVG with the current of every fuse between two times.
fn plot(log: &Log, (from, to): (f64, f64)) -> String {
    const W: f64 = 900.0;
    const H: f64 = 420.0;
    const LEFT: f64 = 60.0;
    const RIGHT: f64 = 80.0;
    const TOP: f64 = 20.0;
    const BOTTOM: f64 = 50.0;
    let to = to.max(from + 1e-6);
    let rows = || log.rows.iter().filter(|r| r.t_s >= from && r.t_s <= to);
    let max = rows()
        .flat_map(|r| &r.current_a)
        .fold(1.0, |a: f64, i| a.max(*i))
        * 1.05;
    let x = |t: f64| LEFT + (t - from) / (to - from) * (W - LEFT - RIGHT);
    let y = |i: f64| H - BOTTOM - i / max * (H - TOP - BOTTOM);
    let mut o = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {W} {H}\" font-family=\"sans-serif\" font-size=\"12\">\n\
         <rect width=\"{W}\" height=\"{H}\" fill=\"white\"/>\n"
    );
    let step = tick(to - from);
    let mut v = (from / step).ceil() * step;
    while v <= to * (1.0 + 1e-12) {
        let _ = writeln!(
            o,
            "<path d=\"M{0:.1} {TOP}V{1}\" stroke=\"#ddd\"/><text x=\"{0:.1}\" y=\"{2}\" text-anchor=\"middle\">{3}</text>",
            x(v),
            H - BOTTOM,
            H - BOTTOM + 16.0,
            time_text(v)
        );
        v += step;
    }
    let step = tick(max);
    let mut v = 0.0;
    while v <= max {
        let _ = writeln!(
            o,
            "<path d=\"M{LEFT} {0:.1}H{1}\" stroke=\"#ddd\"/><text x=\"{2}\" y=\"{3:.1}\" text-anchor=\"end\">{4}</text>",
            y(v),
            W - RIGHT,
            LEFT - 6.0,
            y(v) + 4.0,
            time_text(v)
        );
        v += step;
    }
    let _ = writeln!(
        o,
        "<text x=\"{}\" y=\"{}\" text-anchor=\"middle\">time in s</text>\n\
         <text x=\"14\" y=\"{}\" text-anchor=\"middle\" transform=\"rotate(-90 14 {2})\">current in A</text>",
        (LEFT + W - RIGHT) / 2.0,
        H - 12.0,
        (TOP + H - BOTTOM) / 2.0
    );
    for (k, name) in log.names.iter().enumerate() {
        let hue = k * 300 / log.names.len().max(1);
        let mut d = String::new();
        let mut last = (f64::NAN, f64::NAN);
        for r in rows() {
            let p = (x(r.t_s), y(r.current_a[k]));
            // Points closer than a third of a pixel do not show.
            if (p.0 - last.0).abs() < 0.3 && (p.1 - last.1).abs() < 0.3 {
                continue;
            }
            let _ = write!(
                d,
                "{}{:.1} {:.1}",
                if d.is_empty() { 'M' } else { 'L' },
                p.0,
                p.1
            );
            last = p;
        }
        let _ = writeln!(
            o,
            "<path d=\"{d}\" fill=\"none\" stroke=\"hsl({hue},80%,40%)\" stroke-width=\"1.5\"/>\
             <text x=\"{}\" y=\"{}\" fill=\"hsl({hue},80%,40%)\">{name}</text>",
            W - RIGHT + 12.0,
            TOP + 14.0 + 16.0 * k as f64
        );
    }
    o.push_str("</svg>\n");
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scenario::Row;

    #[test]
    fn a_part_without_a_fuse_element_is_refused() {
        // A correct library part that is a diode, next to the scenario file.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library/parts");
        let s = Scenario {
            path: dir.join("case.toml"),
            name: String::new(),
            title: String::new(),
            board: "b".into(),
            config: "c".into(),
            t_end: 1.0,
            pad: "J1.1".to_owned(),
            current_a: 1.0,
            contact_ohm: 0.0,
            part: "generic_diode.toml".to_owned(),
            rating_a: 1.0,
            refs: vec!["F1".to_owned()],
            ambient_from_board: true,
            expect: Default::default(),
        };
        let e = part(&s).expect_err("no fuse");
        let want = "cannot use fuse part 'generic_diode.toml': it has no [fuse]";
        assert_eq!((e.code, e.message.as_str()), ("E0903", want));
    }

    #[test]
    fn a_time_axis_has_at_most_ten_steps_of_1_2_or_5() {
        for (span, step) in [(10.0, 1.0), (10.1, 2.0), (25.0, 5.0), (60.0, 10.0)] {
            // 1e-9: the step grows from 1e-6 by factors of 10.
            assert!((tick(span) - step).abs() < 1e-9, "{span}: {}", tick(span));
        }
    }

    #[test]
    fn a_blown_element_leaves_its_temperature_field_empty() {
        let log = Log {
            names: vec!["F1".to_owned()],
            distance_mm: vec![0.0],
            source_a: 1.0,
            element: FuseElement {
                rating_a: 1.0,
                r_cold: 1.0,
                c_th: 1.0,
                r_th: 1.0,
                t_melt: 400.0,
                tempco: 0.004,
            },
            rows: [false, true]
                .map(|blown| Row {
                    t_s: 1.0,
                    current_a: vec![2.0],
                    element_c: vec![30.0],
                    pads_c: vec![26.0],
                    blown: vec![blown],
                    max_c: 31.0,
                    energy_error: 0.0,
                })
                .to_vec(),
            blows: Vec::new(),
            maps: Vec::new(),
            grid: crate::dc::raster::Grid {
                origin: (0.0, 0.0),
                h: 1.0,
                nx: 1,
                ny: 1,
                layers: Vec::new(),
                thickness_mm: Vec::new(),
            },
            warnings: Vec::new(),
            error: None,
        };
        let want = "t_s,max_c,energy_error,I(F1),T_element(F1),T_pads(F1)\n\
                    1,31.0000,0.000e0,2.000000e0,30.000,26.000\n\
                    1,31.0000,0.000e0,2.000000e0,,26.000\n";
        assert_eq!(csv(&log), want);
    }
}
