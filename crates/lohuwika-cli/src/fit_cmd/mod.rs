// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika fit rational <data.csv>` (LoHuWiKa#079): a curve over the frequency as a subcircuit.
//! Docs: `docs/api/fit-rational.md`. `lohuwika fit <netlist>` is in [`parameters`].

mod data;
mod netlist;
mod parameters;

use std::f64::consts::{LN_10, PI};
use std::io::Write;
use std::path::Path;

use lohuwika_core::sim::circuit::interference::format_g6;
use lohuwika_math::vector_fit::{self, Model, Pole, Sample};

use crate::csv::format_g10;
use crate::pdf_report::Failure;
use crate::{outputs, usage_error, EXIT_INPUT, EXIT_OK};
use netlist::{Form, Kind};

const ORDER_MAX: usize = 100;

struct Options {
    input: String,
    order: usize,
    output: Option<String>,
    form: Form,
    kind: Kind,
    passive: bool,
}

fn parse(args: &[String]) -> Result<Options, String> {
    let (mut input, mut order, mut output) = (None, None, None);
    let (mut form, mut kind, mut passive) = (Form::Laplace, Kind::Impedance, false);
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        let mut value = |what: &str| {
            let v = rest.next().filter(|v| !v.is_empty());
            v.ok_or_else(|| format!("option {a} needs {what}"))
        };
        match a.as_str() {
            "-o" | "--output" => output = Some(value("a file name")?.clone()),
            "--order" => {
                let what = format!("a whole number from 1 to {ORDER_MAX}");
                let n = value(&what)?.parse::<usize>().ok();
                let n = n.filter(|n| (1..=ORDER_MAX).contains(n));
                order = Some(n.ok_or_else(|| format!("option --order needs {what}"))?);
            }
            "--form" => {
                form = match value("laplace or rlc")?.as_str() {
                    "laplace" => Form::Laplace,
                    "rlc" => Form::Rlc,
                    _ => return Err("option --form needs laplace or rlc".to_owned()),
                }
            }
            "--kind" => {
                kind = match value("impedance or transfer")?.as_str() {
                    "impedance" => Kind::Impedance,
                    "transfer" => Kind::Transfer,
                    _ => return Err("option --kind needs impedance or transfer".to_owned()),
                }
            }
            "--passive" => passive = true,
            o if o.starts_with('-') => return Err(format!("unknown option '{o}'")),
            _ if input.is_some() => return Err(format!("unexpected argument '{a}'")),
            _ => input = Some(a.clone()),
        }
    }
    let input = input.ok_or("fit rational needs a CSV file")?;
    let order = order.ok_or("fit rational needs --order <n>")?;
    if kind == Kind::Transfer {
        let only = "is only for an impedance, not for --kind transfer";
        if passive {
            return Err(format!("option --passive {only}"));
        }
        if form == Form::Rlc {
            return Err(format!("option --form rlc {only}"));
        }
    }
    Ok(Options {
        input,
        order,
        output,
        form,
        kind,
        passive,
    })
}

/// The `fit` command.
pub(crate) fn fit_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    match args.first().map(String::as_str) {
        Some("rational") => {}
        _ if parameters::meant(args) => return parameters::command(args, out, err),
        Some(a) => return usage_error(err, &format!("unknown fit '{a}'")),
        None => return usage_error(err, "fit needs a method: rational"),
    }
    let o = match parse(&args[1..]) {
        Ok(o) => o,
        Err(what) => return usage_error(err, &what),
    };
    match rational(&o, out, err) {
        Ok(()) => EXIT_OK,
        Err(f) => {
            for line in &f.lines {
                let _ = writeln!(err, "{line}");
            }
            EXIT_INPUT
        }
    }
}

fn rational(o: &Options, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Failure> {
    // Before anything is written.
    if let Some(output) = &o.output {
        let input = Path::new(&o.input);
        if input.is_file() && outputs::same_file(Path::new(output), input) {
            return Err(Failure::code(
                "E1133",
                format!("fit: output '{output}' is the input file"),
            ));
        }
    }
    let text = std::fs::read_to_string(&o.input).map_err(|e| Failure {
        lines: vec![format!("lohuwika: error: cannot read '{}': {e}", o.input)],
    })?;
    let samples = data::parse(&o.input, &text)?;
    let need = 3 * o.order;
    if samples.len() < need {
        let (n, k) = (samples.len(), o.order);
        return Err(Failure::code(
            "E1130",
            format!("fit: {n} points too few for order {k} (need {need})"),
        ));
    }
    let impedance = o.kind == Kind::Impedance;
    let fit = vector_fit::fit(
        &samples,
        &vector_fit::Options {
            order: o.order,
            slope: impedance,
            iterations: vector_fit::ITERATIONS,
            start: None,
        },
    );
    let model = if o.passive {
        vector_fit::passive(&fit.model, &samples)
    } else {
        fit.model.clone()
    };
    let deviation = Deviation::of(&model, &samples);
    if !fit.converged {
        let _ = writeln!(
            err,
            "warning: fit did not converge; rms error {} dB",
            format_g6(deviation.rms)
        );
    }
    let mut report = format!(
        "rational fit of order {}: {} points from {} to {} Hz, {} iterations\n\
         rms error {} dB, max error {} dB at {} Hz\n\
         largest phase error {} deg at {} Hz\n",
        o.order,
        samples.len(),
        hz(samples[0].omega),
        hz(samples[samples.len() - 1].omega),
        fit.iterations,
        format_g6(deviation.rms),
        format_g6(deviation.level.0),
        hz(deviation.level.1),
        format_g6(deviation.phase.0),
        hz(deviation.phase.1),
    );
    report += &poles(&model, fit.unused);
    if impedance {
        let p = vector_fit::passivity(&model, &samples);
        let yes = if p.passive { "yes" } else { "no" };
        report += &format!(
            "passive: {yes}\nreal part at {} frequencies from {} to {} Hz: lowest {} Ohm at {} Hz\n",
            p.points,
            hz(p.low),
            hz(p.high),
            format_g6(p.lowest.0),
            hz(p.lowest.1)
        );
        if !p.passive {
            let hint = if o.passive { "" } else { "; use --passive" };
            let _ = writeln!(
                err,
                "warning: the model is not passive, a run with it can grow without end{hint}"
            );
        }
    }
    if let Some(output) = &o.output {
        let name = name(output);
        let sizes = samples.iter().map(|s| s.value.abs());
        let smallest = sizes.fold(f64::INFINITY, f64::min);
        let n = netlist::subcircuit(&model, &name, o.kind, o.form, smallest);
        if o.form == Form::Rlc {
            report += &format!(
                "rlc: {} of {} parts need controlled sources\n",
                n.controlled,
                model.terms.len()
            );
        }
        let mut text = "* Rational model by 'lohuwika fit rational'\n".to_owned();
        for line in report.lines() {
            text += &format!("* {line}\n");
        }
        text += match o.kind {
            Kind::Impedance => "* impedance between p and n\n",
            Kind::Transfer => "* v(outp,outn) = H * v(inp,inn)\n",
        };
        text += &n.text;
        std::fs::write(output, text).map_err(|e| Failure {
            lines: vec![format!("lohuwika: error: cannot write '{output}': {e}")],
        })?;
        report += &format!("subcircuit '{name}' written to '{output}'\n");
    }
    let _ = out.write_all(report.as_bytes());
    Ok(())
}

fn hz(omega: f64) -> String {
    format_g6(omega / (2.0 * PI))
}

/// Poles, constant and `s` term, one per line.
fn poles(model: &Model, unused: usize) -> String {
    let mut text = "poles (rad/s):\n".to_owned();
    for t in &model.terms {
        text += &match t.pole {
            Pole::Real(re) => format!("  {}\n", format_g10(re)),
            Pole::Pair { re, im } => format!("  {} +- {}j\n", format_g10(re), format_g10(im)),
        };
    }
    if unused > 0 {
        text += &format!("  {unused} without effect left out\n");
    }
    text += &format!("constant: {}\n", format_g10(model.direct));
    if model.slope != 0.0 {
        text += &format!("factor of s: {}\n", format_g10(model.slope));
    }
    text
}

/// Distance of the model to the samples: value and frequency in rad/s.
struct Deviation {
    rms: f64,
    level: (f64, f64),
    phase: (f64, f64),
}

impl Deviation {
    fn of(model: &Model, samples: &[Sample]) -> Self {
        let (mut sum, mut level, mut phase) = (0.0, (0.0, 0.0), (0.0, 0.0));
        for s in samples {
            let ratio = model.at(s.omega) / s.value;
            let size = ratio.abs();
            let db = 20.0 * lohuwika_math::ln(size.max(1e-30)) / LN_10;
            // Half angle: no quadrants.
            let side = size + ratio.re;
            let degrees = if side > 0.0 {
                2.0 * lohuwika_math::atan(ratio.im / side) * 180.0 / PI
            } else {
                180.0
            };
            sum += db * db;
            if db.abs() > level.0 || level.1 == 0.0 {
                level = (db.abs(), s.omega);
            }
            if degrees.abs() > phase.0 || phase.1 == 0.0 {
                phase = (degrees.abs(), s.omega);
            }
        }
        Self {
            rms: (sum / samples.len() as f64).sqrt(),
            level,
            phase,
        }
    }
}

/// Name of the subcircuit: the file name without its ending, only letters, digits and `_`.
fn name(output: &str) -> String {
    let stem = Path::new(output).file_stem().unwrap_or_default();
    let letter = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
    let name: String = stem.to_string_lossy().chars().map(letter).collect();
    let name = name.to_ascii_lowercase();
    if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
        name
    } else {
        format!("fit_{name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_subcircuits() {
        for (file, want) in [
            ("out/Model.cir", "model"),
            ("10u-x7r.v2.cir", "fit_10u_x7r_v2"),
            ("_a b.cir", "fit__a_b"),
        ] {
            assert_eq!(name(file), want);
        }
    }

    #[test]
    fn a_name_that_does_not_start_with_a_letter_gets_a_prefix() {
        for (file, want) in [("", "fit_"), ("\u{e4}.cir", "fit__"), ("9.cir", "fit_9")] {
            assert_eq!(name(file), want, "{file}");
        }
    }

    #[test]
    fn a_slope_and_unused_poles_are_listed_only_when_there() {
        let mut model = Model {
            direct: 2.0,
            ..Model::default()
        };
        assert_eq!(poles(&model, 0), "poles (rad/s):\nconstant: 2\n");
        model.slope = 0.5;
        assert_eq!(
            poles(&model, 1),
            "poles (rad/s):\n  1 without effect left out\nconstant: 2\nfactor of s: 0.5\n"
        );
    }

    #[test]
    fn the_deviation_is_in_db_and_degrees() {
        let model = Model {
            direct: 2.0,
            ..Model::default()
        };
        let of = |value: f64| {
            let sample = Sample {
                omega: 10.0,
                value: lohuwika_math::linalg::Complex::new(value, 0.0),
            };
            let d = Deviation::of(&model, &[sample]);
            (d.rms, d.level.0, d.phase.0)
        };
        assert_eq!(of(2.0), (0.0, 0.0, 0.0));
        // Twice the value: 20 log10(2) = 6.020599913279624 dB.
        let (rms, level, phase) = of(1.0);
        assert!((level - 6.020_599_913_279_624).abs() < 1e-12, "{level}");
        assert!((rms - level).abs() < 1e-12);
        assert_eq!(phase, 0.0);
        // Half the model: -6 dB, the size counts.
        let level = of(4.0).1;
        assert!((level - 6.020_599_913_279_624).abs() < 1e-12, "{level}");
        // The opposite sign is half a turn.
        assert_eq!(of(-2.0).2, 180.0);
    }
}
