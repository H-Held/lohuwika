// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Table of `.meas` results and `.check` verdicts on standard error (LoHuWiKa#054).

use std::io::Write;

use lohuwika_core::sim::circuit::SimResult;
use lohuwika_spice::measure::{evaluate, Measure, Outcome, Verdict};

use crate::csv::push_g;
use crate::{EXIT_CHECK, EXIT_INPUT, EXIT_OK};

/// Significant digits of the table values.
const DIGITS: i32 = 6;

/// Number with 6 significant digits, `-` when absent (table, report texts).
pub(crate) fn num(v: Option<f64>) -> String {
    let mut s = String::new();
    match v {
        Some(v) => push_g(&mut s, v, DIGITS),
        None => s.push('-'),
    }
    s
}

/// Measured value as text: the number, or `undefined` (table, report texts).
pub(crate) fn value_text(o: &Outcome) -> String {
    o.value
        .map_or_else(|| "undefined".to_owned(), |v| num(Some(v)))
}

/// One table row: name, value, unit, min, max, result.
pub(crate) fn row(o: &Outcome) -> [String; 6] {
    [
        o.name.clone(),
        value_text(o),
        o.unit.clone(),
        num(o.check.and_then(|c| c.min)),
        num(o.check.and_then(|c| c.max)),
        o.verdict.as_str().to_owned(),
    ]
}

/// Reason of an undefined value to warn about: without a `.check`, whose failure says it too, or
/// when the run ended early (LoHuWiKa#273).
fn warned(o: &Outcome) -> Option<&str> {
    let warn = o.verdict == Verdict::Unchecked || o.cut_off();
    o.reason.as_deref().filter(|_| warn && o.value.is_none())
}

/// Evaluate the measurements and write warnings and the table to `err` (nothing without
/// `.meas`). Returns [`EXIT_CHECK`] with a last line `error E1001: ...` when a check failed,
/// and the outcomes for the report files (LoHuWiKa#055).
pub(crate) fn report(
    measures: &[Measure],
    result: &SimResult,
    err: &mut dyn Write,
) -> (i32, Vec<Outcome>) {
    if measures.is_empty() {
        return (EXIT_OK, Vec::new());
    }
    report_outcomes(evaluate(measures, result), err)
}

/// [`report`] of outcomes already evaluated (`--record none`, LoHuWiKa#196); nothing when
/// empty.
pub(crate) fn report_outcomes(outcomes: Vec<Outcome>, err: &mut dyn Write) -> (i32, Vec<Outcome>) {
    if outcomes.is_empty() {
        return (EXIT_OK, outcomes);
    }
    if print_errors("", &outcomes, err) {
        return (EXIT_INPUT, outcomes);
    }
    for o in &outcomes {
        if let Some(reason) = warned(o) {
            let _ = writeln!(err, "warning: .meas {}: {reason}", o.name);
        }
    }
    let head = ["name", "value", "unit", "min", "max", "result"].map(str::to_owned);
    let rows: Vec<[String; 6]> = std::iter::once(head)
        .chain(outcomes.iter().map(row))
        .collect();
    write_table(&rows, err);
    if outcomes.iter().all(|o| o.verdict != Verdict::Fail) {
        return (EXIT_OK, outcomes);
    }
    let _ = writeln!(err, "error E1001: {}", failed_text(&outcomes));
    (EXIT_CHECK, outcomes)
}

/// Print `error <code>: <step>.meas <name>: ...` for measurements that are errors (E0530,
/// LoHuWiKa#220); whether there was one.
fn print_errors(step: &str, outcomes: &[Outcome], err: &mut dyn Write) -> bool {
    let mut any = false;
    for (code, text) in outcomes.iter().filter_map(Outcome::error) {
        let _ = writeln!(err, "error {code}: {step}{text}");
        any = true;
    }
    any
}

/// Codes and texts for the report files after [`report`] or [`report_steps`] gave `code`.
pub(crate) fn errors(code: i32, outcomes: &[Outcome]) -> Vec<(String, String)> {
    match code {
        EXIT_CHECK => vec![("E1001".to_owned(), failed_text(outcomes))],
        EXIT_INPUT => outcomes
            .iter()
            .filter_map(Outcome::error)
            .map(|(code, text)| (code.to_owned(), text))
            .collect(),
        _ => Vec::new(),
    }
}

/// Table of the measurements of a `.step` (LoHuWiKa#062 R3): a first column `step`, one row per
/// measurement and step, in step order; warnings name their step. Returns [`EXIT_CHECK`] with a
/// last line `error E1001: ...` when a check of any step failed (every step check counts).
pub(crate) fn report_steps(steps: &[(usize, Vec<Outcome>)], err: &mut dyn Write) -> i32 {
    if steps.iter().all(|(_, o)| o.is_empty()) {
        return EXIT_OK;
    }
    let mut failed = false;
    for (k, outcomes) in steps {
        failed |= print_errors(&format!("step {k}: "), outcomes, err);
    }
    if failed {
        return EXIT_INPUT;
    }
    for (k, outcomes) in steps {
        for o in outcomes {
            if let Some(reason) = warned(o) {
                let _ = writeln!(err, "warning: step {k}: .meas {}: {reason}", o.name);
            }
        }
    }
    let head = ["step", "name", "value", "unit", "min", "max", "result"].map(str::to_owned);
    let rows: Vec<[String; 7]> = std::iter::once(head)
        .chain(steps.iter().flat_map(|(k, outcomes)| {
            outcomes.iter().map(move |o| {
                let [a, b, c, d, e, f] = row(o);
                [k.to_string(), a, b, c, d, e, f]
            })
        }))
        .collect();
    write_table(&rows, err);
    let all: Vec<Outcome> = steps.iter().flat_map(|(_, o)| o.iter().cloned()).collect();
    if all.iter().all(|o| o.verdict != Verdict::Fail) {
        return EXIT_OK;
    }
    let _ = writeln!(err, "error E1001: {}", failed_text(&all));
    EXIT_CHECK
}

/// Statistics of tolerance runs (LoHuWiKa#063 R4): per measurement min, max, mean and σ over
/// the runs where it is defined, per check its yield `<passed>/<n>`; then `yield <p>/<n>`,
/// the runs that passed every check. `n` counts every run, failed runs included. Returns
/// [`EXIT_CHECK`] and the text `yield <p>/<n>` when a check exists and not every run passed.
pub(crate) fn report_tolerance(
    runs: &[(usize, Vec<Outcome>)],
    n: usize,
    err: &mut dyn Write,
) -> (i32, String) {
    let Some((_, first)) = runs.iter().find(|(_, o)| !o.is_empty()) else {
        return (EXIT_OK, String::new());
    };
    let mut table =
        vec![["name", "unit", "min", "max", "mean", "sigma", "yield"].map(str::to_owned)];
    for (m, o) in first.iter().enumerate() {
        let values: Vec<f64> = runs
            .iter()
            .filter_map(|(_, r)| r.get(m).and_then(|o| o.value))
            .collect();
        let missing = runs.len() - values.len();
        if missing > 0 {
            let _ = writeln!(
                err,
                "warning: .meas {}: undefined in {missing} of {n} runs",
                o.name
            );
        }
        let stats = lohuwika_math::random::mean_sigma(&values);
        let low = values.iter().copied().reduce(f64::min);
        let high = values.iter().copied().reduce(f64::max);
        let checked = o.check.map(|_| {
            let passed = runs
                .iter()
                .filter(|(_, r)| r.get(m).is_some_and(|o| o.verdict == Verdict::Pass))
                .count();
            format!("{passed}/{n}")
        });
        table.push([
            o.name.clone(),
            o.unit.clone(),
            num(low),
            num(high),
            num(stats.map(|s| s.0)),
            num(stats.map(|s| s.1)),
            checked.unwrap_or_else(|| "-".to_owned()),
        ]);
    }
    write_table(&table, err);
    if first.iter().all(|o| o.check.is_none()) {
        return (EXIT_OK, String::new());
    }
    let passed = runs
        .iter()
        .filter(|(_, r)| crate::step_cmd::passed(r))
        .count();
    let text = format!("yield {passed}/{n}");
    if passed == n {
        let _ = writeln!(err, "{text}");
        return (EXIT_OK, text);
    }
    let _ = writeln!(err, "error E1001: {text}");
    (EXIT_CHECK, text)
}

/// Rows as a table: each column as wide as its widest cell, cells joined by ` | `, no
/// spaces at the end of a line.
pub(crate) fn write_table<const N: usize>(rows: &[[String; N]], err: &mut dyn Write) {
    let mut width = [0usize; N];
    for r in rows {
        for (w, cell) in width.iter_mut().zip(r) {
            *w = (*w).max(cell.chars().count());
        }
    }
    for r in rows {
        let cells: Vec<String> = r
            .iter()
            .zip(width)
            .map(|(c, w)| format!("{c:<w$}"))
            .collect();
        let _ = writeln!(err, "{}", cells.join(" | ").trim_end());
    }
}

/// `<n> of <m> checks failed` (E1001).
pub(crate) fn failed_text(outcomes: &[Outcome]) -> String {
    let checks = outcomes
        .iter()
        .filter(|o| o.verdict != Verdict::Unchecked)
        .count();
    let failed = outcomes
        .iter()
        .filter(|o| o.verdict == Verdict::Fail)
        .count();
    format!("{failed} of {checks} checks failed")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(value: Option<f64>, verdict: Verdict) -> Outcome {
        Outcome {
            name: "m".to_owned(),
            value,
            time: None,
            unit: "V".to_owned(),
            check: None,
            verdict,
            reason: None,
        }
    }

    #[test]
    fn numbers_have_six_digits_and_a_missing_one_is_marked() {
        assert_eq!(num(Some(1.234_567_89)), "1.23457");
        assert_eq!(num(None), "-");
        assert_eq!(value_text(&outcome(None, Verdict::Fail)), "undefined");
    }

    #[test]
    fn measurements_without_a_check_do_not_count_as_checks() {
        let list = [
            outcome(Some(1.0), Verdict::Pass),
            outcome(Some(1.0), Verdict::Fail),
            outcome(Some(1.0), Verdict::Unchecked),
        ];
        assert_eq!(failed_text(&list), "1 of 2 checks failed");
        assert_eq!(
            errors(EXIT_CHECK, &list),
            [("E1001".to_owned(), "1 of 2 checks failed".to_owned())]
        );
        assert!(errors(EXIT_OK, &list).is_empty());
    }

    #[test]
    fn an_error_of_a_measurement_stops_the_table() {
        let mut bad = outcome(None, Verdict::Fail);
        bad.reason = Some("E0530: division by zero".to_owned());
        let mut err = Vec::new();
        let (code, list) = report_outcomes(vec![bad], &mut err);
        assert_eq!(code, EXIT_INPUT);
        assert_eq!(err, b"error E0530: .meas m: division by zero\n");
        assert_eq!(
            errors(code, &list),
            [("E0530".to_owned(), ".meas m: division by zero".to_owned())]
        );
    }
}
