// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika fit <netlist>` (LoHuWiKa#013): values of part parameters with which the simulation
//! matches a measurement. Docs: `docs/api/fit-parameters.md`.

mod model;
mod report;

use std::io::Write;
use std::path::Path;

use lohuwika_libformat::measurement::{self, Measurement};
use lohuwika_math::levenberg::{self, Fit, Stop, Unknown};
use lohuwika_spice::expr::parse_spice_number;
use lohuwika_spice::netlist::{flatten_with_parts, step_sweep, FlatNetlist, FlattenOptions};
use lohuwika_spice::parts::{PartError, PartLibrary};

use crate::csv::format_g10;
use crate::{boards, outputs, parts_cmd, usage_error, EXIT_INPUT, EXIT_OK};
use model::{Model, Target};

const MAX_ITER: usize = 50;

/// `--param <inst>.<param>[=<min>..<max>]`
struct Wanted {
    instance: String,
    name: String,
    bounds: Option<(f64, f64)>,
}

impl Wanted {
    fn shown(&self) -> String {
        format!("{}.{}", self.instance, self.name)
    }
}

/// `--target <probe>=<column>`
struct Pair {
    probe: String,
    column: String,
}

struct Options {
    netlist: String,
    libraries: Vec<String>,
    measurement: String,
    params: Vec<Wanted>,
    targets: Vec<Pair>,
    weights: Vec<(String, f64)>,
    max_iter: usize,
    output: String,
    write_params: String,
}

/// One parameter of the fit.
struct Parameter {
    /// As in the command line, for messages.
    shown: String,
    /// Index of its card in the netlist.
    card: usize,
    /// Name in the part file.
    name: String,
    range: Unknown,
}

/// `error[<code>]: <text>`
fn coded(code: &str, text: &str) -> String {
    format!("error[{code}]: {text}")
}

/// These arguments mean the fit of a netlist, not a method of `lohuwika fit <method>`.
pub(super) fn meant(args: &[String]) -> bool {
    let own = ["--library", "--measurement", "--param", "--target"];
    args.iter().any(|a| own.contains(&a.as_str()))
        || args.first().is_some_and(|a| Path::new(a).is_file())
}

fn param(text: &str) -> Option<Wanted> {
    let (path, bounds) = match text.split_once('=') {
        Some((p, b)) => (p, Some(b)),
        None => (text, None),
    };
    let (instance, name) = path.trim().rsplit_once('.')?;
    let number = |t: &str| parse_spice_number(&t.trim().to_ascii_lowercase());
    let bounds = match bounds.map(|b| b.split_once("..")) {
        None => None,
        Some(None) => return None,
        Some(Some((a, b))) => Some((number(a)?, number(b)?)),
    };
    (!instance.is_empty() && !name.is_empty()).then(|| Wanted {
        instance: instance.to_owned(),
        name: name.to_owned(),
        bounds,
    })
}

fn parse(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        netlist: String::new(),
        libraries: Vec::new(),
        measurement: String::new(),
        params: Vec::new(),
        targets: Vec::new(),
        weights: Vec::new(),
        max_iter: MAX_ITER,
        output: String::new(),
        write_params: String::new(),
    };
    let once = |field: &mut String, option: &str, v: &str| {
        if !field.is_empty() {
            return Err(format!("option {option} given twice"));
        }
        v.clone_into(field);
        Ok(())
    };
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        let mut value = |what: &str| {
            let v = rest.next().filter(|v| !v.is_empty());
            v.ok_or_else(|| format!("option {a} needs {what}"))
        };
        match a.as_str() {
            "--library" => o.libraries.push(value("a directory")?.clone()),
            "--measurement" => once(&mut o.measurement, a, value("a file name")?)?,
            "-o" | "--output" => once(&mut o.output, a, value("a file name")?)?,
            "--write-params" => once(&mut o.write_params, a, value("a file name")?)?,
            "--param" => {
                let what = "<instance>.<parameter>[=<min>..<max>]";
                let p =
                    param(value(what)?).ok_or_else(|| format!("option --param needs {what}"))?;
                o.params.push(p);
            }
            "--target" => {
                let what = "<probe>=<column>";
                let pair = value(what)?.rsplit_once('=');
                let pair = pair.map(|(p, c)| (p.trim(), c.trim()));
                let (p, c) = pair
                    .filter(|(p, c)| !p.is_empty() && !c.is_empty())
                    .ok_or_else(|| format!("option --target needs {what}"))?;
                o.targets.push(Pair {
                    probe: p.to_owned(),
                    column: c.to_owned(),
                });
            }
            "--weight" => {
                let what = "<column>=<number above 0>";
                let pair = value(what)?.rsplit_once('=');
                let pair = pair.and_then(|(c, w)| {
                    let w = parse_spice_number(&w.trim().to_ascii_lowercase())?;
                    (w > 0.0 && w.is_finite()).then(|| (c.trim().to_owned(), w))
                });
                let pair = pair.ok_or_else(|| format!("option --weight needs {what}"))?;
                o.weights.push(pair);
            }
            "--max-iter" => {
                let what = "a whole number, 1 or more";
                let n = value(what)?.parse::<usize>().ok().filter(|&n| n > 0);
                o.max_iter = n.ok_or_else(|| format!("option --max-iter needs {what}"))?;
            }
            x if x.starts_with('-') => return Err(format!("unknown option '{x}'")),
            _ if !o.netlist.is_empty() => return Err(format!("unexpected argument '{a}'")),
            _ => o.netlist.clone_from(a),
        }
    }
    let needs = [
        (o.netlist.is_empty(), "a netlist"),
        (o.libraries.is_empty(), "--library <dir>"),
        (o.measurement.is_empty(), "--measurement <csv>"),
        (o.params.is_empty(), "--param <instance>.<parameter>"),
        (o.targets.is_empty(), "--target <probe>=<column>"),
    ];
    if let Some((_, what)) = needs.iter().find(|(missing, _)| *missing) {
        return Err(format!("fit needs {what}"));
    }
    for (k, (c, _)) in o.weights.iter().enumerate() {
        if o.weights[..k].iter().any(|w| w.0.eq_ignore_ascii_case(c)) {
            return Err(format!("option --weight: column '{c}' given twice"));
        }
        if !o.targets.iter().any(|t| t.column.eq_ignore_ascii_case(c)) {
            return Err(format!("option --weight: column '{c}' has no --target"));
        }
    }
    Ok(o)
}

/// `lohuwika fit <netlist> ...`
pub(super) fn command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let o = match parse(args) {
        Ok(o) => o,
        Err(what) => return usage_error(err, &what),
    };
    let files = outputs::Files::default()
        .output("-o", &o.output)
        .output("--write-params", &o.write_params)
        .input("the measurement", &o.measurement)
        .netlist(&o.netlist, &o.libraries);
    if let Some(text) = files.clash() {
        return usage_error(err, &text);
    }
    match run(&o, out, err) {
        Ok(code) => code,
        Err(line) => {
            if !line.is_empty() {
                let _ = writeln!(err, "{line}");
            }
            EXIT_INPUT
        }
    }
}

/// The parameters of `--param` in the netlist.
fn parameters(
    o: &Options,
    flat: &FlatNetlist,
    library: &PartLibrary,
    err: &mut dyn Write,
) -> Result<Vec<Parameter>, String> {
    let mut list: Vec<Parameter> = Vec::new();
    for w in &o.params {
        let shown = w.shown();
        let mut cards = flat.parts.iter();
        let card = cards.position(|c| c.name.eq_ignore_ascii_case(&w.instance));
        let Some(card) = card else {
            let text = format!("unknown instance '{}'", w.instance);
            return Err(coded("E0290", &text));
        };
        let find = |name: &str| library.parameter(&flat.parts[card], name);
        // As in the netlist, which is lower case.
        let found = find(&w.name).or_else(|| find(&w.name.to_ascii_lowercase()));
        let Some(p) = found else {
            let text = format!(
                "unknown parameter '{}' for instance '{}'",
                w.name, w.instance
            );
            return Err(coded("E0290", &text));
        };
        if list.iter().any(|l| l.card == card && l.name == p.name) {
            return Err(format!("lohuwika: error: parameter '{shown}' given twice"));
        }
        let fixed = format!("parameter '{shown}' is not adjustable");
        if !p.adjustable {
            return Err(coded("E0291", &fixed));
        }
        if p.ty != "real" {
            let text = format!("{fixed}: type {}, a fit needs real", p.ty);
            return Err(coded("E0291", &text));
        }
        let bounds = |what: String| coded("E0294", &format!("bounds of '{shown}': {what}"));
        let part = (
            p.min.unwrap_or(f64::NEG_INFINITY),
            p.max.unwrap_or(f64::INFINITY),
        );
        let (min, max) = match w.bounds {
            None => part,
            Some((a, b)) if a >= b => return Err(bounds("min >= max".to_owned())),
            Some((a, b)) => {
                let inside = (a.max(part.0), b.min(part.1));
                if inside != (a, b) {
                    let _ = writeln!(
                        err,
                        "notice: bounds of '{shown}': the part allows only [{}, {}]",
                        format_g10(part.0),
                        format_g10(part.1)
                    );
                }
                inside
            }
        };
        let start = p.value.ok_or_else(|| bounds("no start value".to_owned()))?;
        if min >= max || !(min..=max).contains(&start) {
            return Err(bounds(format!(
                "start value {} outside [{}, {}]",
                format_g10(start),
                format_g10(min),
                format_g10(max)
            )));
        }
        list.push(Parameter {
            shown,
            card,
            name: p.name,
            range: Unknown { start, min, max },
        });
    }
    Ok(list)
}

/// The columns of `--target` in the measurement.
fn targets(o: &Options, m: &Measurement) -> Result<Vec<Target>, String> {
    let target = |t: &Pair| {
        let column = m.column(&t.column).ok_or_else(|| {
            let text = format!(
                "measurement column '{}' not found in '{}'",
                t.column, m.file
            );
            coded("E0292", &text)
        })?;
        let weight = o.weights.iter();
        let weight = weight
            .filter(|w| w.0.eq_ignore_ascii_case(&t.column))
            .map(|w| w.1)
            .next();
        Ok(Target {
            probe: t.probe.clone(),
            column: column.clone(),
            weight: weight.unwrap_or(1.0),
        })
    };
    o.targets.iter().map(target).collect()
}

fn run(o: &Options, out: &mut dyn Write, err: &mut dyn Write) -> Result<i32, String> {
    if std::fs::File::open(&o.netlist).is_err() {
        return Err(format!("lohuwika: error: cannot read '{}'", o.netlist));
    }
    // Before the long run, not after it.
    if !o.write_params.is_empty() && std::fs::symlink_metadata(&o.write_params).is_ok() {
        return Err(exists(&o.write_params));
    }
    if !o.write_params.is_empty() && !report::creatable(&o.write_params) {
        return Err(cannot_write(&o.write_params));
    }
    if !o.output.is_empty() && !report::possible(&o.output) {
        return Err(report::unwritable(&o.output));
    }
    let deck = boards::read(&o.netlist);
    if !matches!(step_sweep(&deck), Ok(None)) {
        let text = "fit cannot be used with .step";
        return Err(format!("{}: error: {text}", o.netlist));
    }
    // The messages are already written.
    let library = parts_cmd::load(&o.libraries, err).map_err(|_| String::new())?;
    let flat = flatten_with_parts(&deck, &FlattenOptions::default());
    if let Some(c) = flat.parts.iter().find(|c| library.find(&c.part).is_none()) {
        let e = PartError {
            code: "E0200".to_owned(),
            file: c.loc.file.clone(),
            line: c.loc.line,
            col: c.loc.col,
            message: format!("unknown part '{}'", c.part),
        };
        return Err(e.to_string());
    }
    let params = parameters(o, &flat, &library, err)?;
    let measured =
        measurement::read(Path::new(&o.measurement), &o.measurement).map_err(|e| e.to_string())?;
    let targets = targets(o, &measured)?;
    let (n, m) = (measured.time.len(), params.len());
    if n <= m {
        let text = format!(
            "{n} measurement points for {m} parameters (need at least {})",
            m + 1
        );
        return Err(coded("E0293", &text));
    }
    let model = Model::new(&flat, &library, &params, measured.time, targets)?;
    let unknowns: Vec<Unknown> = params.iter().map(|p| p.range).collect();
    let fit = levenberg::fit(&unknowns, o.max_iter, |points| model.residuals(points))
        .map_err(|e| coded("E0297", &format!("simulation failed at start values: {e}")))?;
    finish(o, &params, &model, &fit, out, err)
}

fn exists(file: &str) -> String {
    coded(
        "E0296",
        &format!("'{file}' already exists, not overwritten"),
    )
}

fn cannot_write(file: &str) -> String {
    format!("lohuwika: error: cannot write '{file}'")
}

/// Messages and files of a finished fit; the exit code.
fn finish(
    o: &Options,
    params: &[Parameter],
    model: &Model<'_>,
    fit: &Fit,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<i32, String> {
    let quality = model.quality(&fit.residuals);
    for n in &model.notices {
        let _ = writeln!(err, "{}", n.format_with("notice"));
    }
    for w in model.warnings(&fit.values) {
        let _ = writeln!(err, "warning: {w}");
    }
    for line in report::doubts(params, fit) {
        let _ = writeln!(err, "{line}");
    }
    let _ = out.write_all(report::text(params, model, fit, &quality).as_bytes());
    if !o.output.is_empty() {
        let text = report::json(params, model, fit, &quality);
        report::write(&o.output, &text).map_err(|_| report::unwritable(&o.output))?;
    }
    match fit.stop {
        Stop::MaxIter => {
            let written = if o.output.is_empty() {
                ""
            } else {
                ", best values written to report"
            };
            let text = format!(
                "no convergence after {} iterations, cost {}{written}",
                fit.iterations,
                format_g10(fit.cost)
            );
            return Err(coded("E0295", &text));
        }
        Stop::StepTooSmall => {
            let _ = writeln!(
                err,
                "warning: W0291 the fit stopped before it converged: no smaller step lowers the cost"
            );
        }
        Stop::Converged => {}
    }
    if !o.write_params.is_empty() {
        let text = report::overrides(params, model, fit);
        report::write_new(&o.write_params, &text).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                exists(&o.write_params)
            } else {
                cannot_write(&o.write_params)
            }
        })?;
    }
    Ok(EXIT_OK)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parameters_of_the_command_line() {
        let p = param("X1.xm.r_winding=1m..2.5k").expect("valid");
        assert_eq!(
            (p.instance.as_str(), p.name.as_str()),
            ("X1.xm", "r_winding")
        );
        assert_eq!(p.bounds, Some((1e-3, 2.5e3)));
        assert_eq!(param("X1.k").expect("valid").bounds, None);
        for wrong in [
            "",
            "x1",
            ".k",
            "x1.",
            "x1.k=",
            "x1.k=1",
            "x1.k=1..",
            "x1.k=a..2",
        ] {
            assert!(param(wrong).is_none(), "{wrong}");
        }
    }

    #[test]
    fn a_method_name_is_not_the_fit_of_a_netlist() {
        let meant = |line: &[&str]| {
            meant(&line.iter().map(|a| (*a).to_owned()).collect::<Vec<_>>())
        };
        assert!(meant(&["no-such-file.cir", "--target", "v(a)=c"]));
        assert!(!meant(&["rational", "--order", "3"]));
        assert!(!meant(&[]));
    }
}
