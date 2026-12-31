// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! What `lohuwika fit <netlist>` tells and writes (LoHuWiKa#013).

use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use lohuwika_math::levenberg::{Doubt, Fit, Stop};
use serde_json::{json, Value};

use super::model::{Model, Quality};
use super::{coded, Parameter};
use crate::csv::format_g10;

const fn stop_reason(stop: Stop) -> &'static str {
    match stop {
        Stop::Converged => "converged",
        Stop::MaxIter => "max_iter",
        Stop::StepTooSmall => "step_too_small",
    }
}

fn identifiable(fit: &Fit) -> bool {
    fit.doubt.iter().all(Option::is_none)
}

fn why(params: &[Parameter], doubt: &Doubt) -> String {
    match doubt {
        Doubt::Bound => "the value is at a bound, the best one can be outside".to_owned(),
        Doubt::NoInfluence => "it does not change the targets".to_owned(),
        Doubt::Uncertain => "its standard error is larger than a factor of e".to_owned(),
        Doubt::Depends(others) => {
            let names: Vec<String> = others
                .iter()
                .map(|&k| format!("'{}'", params[k].shown))
                .collect();
            if names.is_empty() {
                "the derivatives are not accurate enough".to_owned()
            } else {
                format!(
                    "a change of {} can make up for a change of it",
                    names.join(", ")
                )
            }
        }
    }
}

/// W0290 per parameter that the data do not give, each with its reason.
pub(super) fn doubts(params: &[Parameter], fit: &Fit) -> Vec<String> {
    let mut lines = Vec::new();
    for (p, d) in params.iter().zip(&fit.doubt) {
        if let Some(d) = d {
            let name = &p.shown;
            lines.push(format!(
                "warning: W0290 parameter '{name}' not identifiable from the data"
            ));
            lines.push(format!("notice: '{name}': {}", why(params, d)));
        }
    }
    lines
}

/// The result for people.
pub(super) fn text(
    params: &[Parameter],
    model: &Model<'_>,
    fit: &Fit,
    quality: &[Quality],
) -> String {
    let mut text = format!(
        "fit of {} parameters to {} points: {} after {} iterations, cost {}\n",
        params.len(),
        model.time.len(),
        stop_reason(fit.stop),
        fit.iterations,
        format_g10(fit.cost)
    );
    for (k, p) in params.iter().enumerate() {
        let error = fit.std_err[k].map_or_else(|| "unknown".to_owned(), format_g10);
        let mark = if fit.doubt[k].is_some() {
            ", not identifiable"
        } else {
            ""
        };
        text += &format!(
            "{} = {} (standard error {error}, start {}{mark})\n",
            p.shown,
            format_g10(fit.values[k]),
            format_g10(p.range.start)
        );
    }
    for (c, q) in model.curves.iter().zip(quality) {
        text += &format!(
            "{} against {}: rmse {} {}, nrmse {}, r2 {}\n",
            c.target.probe,
            c.target.column.name,
            format_g10(q.rmse),
            c.unit,
            format_g10(q.nrmse),
            q.r2.map_or_else(|| "unknown".to_owned(), format_g10)
        );
    }
    text
}

/// The report file, schema `fit_report` 1.
pub(super) fn json(
    params: &[Parameter],
    model: &Model<'_>,
    fit: &Fit,
    quality: &[Quality],
) -> String {
    // An infinite bound is null.
    let parameter = |(k, p): (usize, &Parameter)| {
        json!({
            "name": p.shown,
            "start": p.range.start,
            "value": fit.values[k],
            "min": p.range.min,
            "max": p.range.max,
            "std_err": fit.std_err[k],
            "at_bound": fit.at_bound[k],
            "identifiable": fit.doubt[k].is_none(),
            "reason": fit.doubt[k].as_ref().map(|d| why(params, d)),
        })
    };
    let target = |(c, q): (&super::model::Curve, &Quality)| {
        json!({
            "probe": c.target.probe,
            "column": c.target.column.name,
            "unit": c.unit,
            "weight": c.target.weight,
            "rmse": q.rmse,
            "nrmse": q.nrmse,
            "r2": q.r2,
        })
    };
    let list = |v: Vec<Value>| Value::Array(v);
    let report = json!({
        "fit_report": 1,
        "points": model.time.len(),
        "parameters": list(params.iter().enumerate().map(parameter).collect()),
        "targets": list(model.curves.iter().zip(quality).map(target).collect()),
        "iterations": fit.iterations,
        "cost": fit.cost,
        "stop_reason": stop_reason(fit.stop),
        "identifiable": identifiable(fit),
    });
    format!("{report:#}\n")
}

/// The fitted values as `[[instances]]` entries (library/SPEC.md section 17).
pub(super) fn overrides(params: &[Parameter], model: &Model<'_>, fit: &Fit) -> String {
    let mut text = "# Fitted values by 'lohuwika fit'\n".to_owned();
    for (p, d) in params.iter().zip(&fit.doubt) {
        if let Some(d) = d {
            text += &format!(
                "# {} is not identifiable from the data: {}\n",
                p.shown,
                why(params, d)
            );
        }
    }
    let mut done: Vec<usize> = Vec::new();
    for p in params {
        if done.contains(&p.card) {
            continue;
        }
        done.push(p.card);
        let same = params
            .iter()
            .zip(&fit.values)
            .filter(|(q, _)| q.card == p.card);
        // `{:?}` reads back to the same bits, and always has a point or an exponent.
        let values: Vec<String> = same.map(|(q, v)| format!("{} = {v:?}", q.name)).collect();
        let instance = p.shown.rsplit_once('.').map_or("", |(i, _)| i);
        text += &format!(
            "\n[[instances]]\nname = \"{instance}\"\npart = \"{}\"\nparams = {{ {} }}\n",
            model.flat.parts[p.card].part,
            values.join(", ")
        );
    }
    text
}

pub(super) fn unwritable(file: &str) -> String {
    coded("E0298", &format!("cannot write report '{file}'"))
}

/// The folder of `file` is there and `file` is no folder.
pub(super) fn possible(file: &str) -> bool {
    let path = Path::new(file);
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    !path.is_dir() && path.file_name().is_some() && folder.map_or(true, Path::is_dir)
}

/// Name of a second file next to `path`.
fn part(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.part", std::process::id()));
    path.with_file_name(name)
}

/// The folder of `file` takes a new file: tried with an empty one of another name.
pub(super) fn creatable(file: &str) -> bool {
    let part = part(Path::new(file));
    possible(file)
        && write_new(&part, "")
            .and_then(|()| fs::remove_file(&part))
            .is_ok()
}

/// Write `file` whole or not at all: through a second file next to it.
pub(super) fn write(file: &str, text: &str) -> io::Result<()> {
    let path = Path::new(file);
    // For example a pipe or a link: the target must stay what it is.
    if fs::symlink_metadata(path).is_ok_and(|m| !m.is_file()) {
        return fs::write(path, text);
    }
    let part = part(path);
    write_new(&part, text)?;
    fs::rename(&part, path).inspect_err(|_| {
        let _ = fs::remove_file(&part);
    })
}

/// Write `file`, which must not exist.
pub(super) fn write_new(file: impl AsRef<Path>, text: &str) -> io::Result<()> {
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)?;
    let done = f.write_all(text.as_bytes());
    if done.is_err() {
        drop(f);
        let _ = fs::remove_file(&file);
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use lohuwika_math::levenberg::Unknown;

    fn params() -> Vec<Parameter> {
        ["x1.a", "x1.b", "x2.c"]
            .map(|shown| Parameter {
                shown: shown.to_owned(),
                card: 0,
                name: String::new(),
                range: Unknown {
                    start: 1.0,
                    min: 0.0,
                    max: 2.0,
                },
            })
            .into()
    }

    #[test]
    fn every_doubt_has_its_reason() {
        for (doubt, want) in [
            (Doubt::NoInfluence, "it does not change the targets"),
            (
                Doubt::Uncertain,
                "its standard error is larger than a factor of e",
            ),
            (
                Doubt::Depends(vec![1, 2]),
                "a change of 'x1.b', 'x2.c' can make up for a change of it",
            ),
            (
                Doubt::Depends(Vec::new()),
                "the derivatives are not accurate enough",
            ),
        ] {
            assert_eq!(why(&params(), &doubt), want);
        }
    }

    #[test]
    fn only_parameters_in_doubt_get_w0290() {
        let mut fit = Fit {
            values: vec![1.0; 3],
            residuals: Vec::new(),
            cost: 0.0,
            iterations: 1,
            stop: Stop::Converged,
            std_err: vec![None; 3],
            at_bound: vec![false; 3],
            doubt: vec![None; 3],
        };
        assert!(identifiable(&fit));
        assert!(doubts(&params(), &fit).is_empty());
        fit.doubt[1] = Some(Doubt::NoInfluence);
        assert!(!identifiable(&fit));
        assert_eq!(
            doubts(&params(), &fit),
            [
                "warning: W0290 parameter 'x1.b' not identifiable from the data",
                "notice: 'x1.b': it does not change the targets"
            ]
        );
    }

    #[test]
    fn a_report_needs_a_file_name_in_a_folder_that_is_there() {
        assert!(possible("report.json"));
        for file in ["no-such-folder/report.json", "src", "..", ""] {
            assert!(!possible(file), "{file}");
        }
    }
}
