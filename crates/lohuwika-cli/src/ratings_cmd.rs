// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Table of exceeded part ratings on standard error and `run --ratings` (LoHuWiKa#070,
//! `docs/api/ratings.md`).

use std::io::Write;

use lohuwika_core::sim::circuit::{Circuit, RatingCheck, SimResult, Table, Violation};

use crate::measure_cmd::{num, write_table};
use crate::{EXIT_CHECK, EXIT_INPUT};

/// Error code of `--ratings strict`.
const CODE: &str = "E1090";

/// Value of `--ratings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ratings {
    /// Report violations, exit code unchanged (default).
    #[default]
    Warn,
    /// A violation gives exit code 3.
    Strict,
    /// No check.
    Off,
}

impl Ratings {
    /// `warn`, `strict` or `off`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        match text {
            "warn" => Some(Self::Warn),
            "strict" => Some(Self::Strict),
            "off" => Some(Self::Off),
            _ => None,
        }
    }

    /// Check for the rows of `circuit`; `None`: off, or no limit is given.
    pub(crate) fn check(self, circuit: &Circuit) -> Option<RatingCheck<'_>> {
        (self != Self::Off && circuit.is_rated()).then(|| RatingCheck::new(circuit))
    }

    /// With `strict` and `count` violations: last line `error E1090: ...`, exit code 3 and
    /// the error for the report files. An input error (exit code 1) stays.
    pub(crate) fn verdict(
        self,
        count: usize,
        code: i32,
        errors: &mut Vec<(String, String)>,
        err: &mut dyn Write,
    ) -> i32 {
        if self != Self::Strict || count == 0 || code == EXIT_INPUT {
            return code;
        }
        let text = format!("{count} rating violations");
        let _ = writeln!(err, "error {CODE}: {text}");
        errors.push((CODE.to_owned(), text));
        EXIT_CHECK
    }
}

/// Give every solver row `time, node voltages without ground, currents` of a finished run to
/// `take`: the rows of `table`, or else the samples of `result`.
pub(crate) fn each_row(table: Option<&Table>, result: &SimResult, mut take: impl FnMut(&[f64])) {
    if let Some(table) = table {
        table.rows().for_each(|row| take(&row));
        return;
    }
    let mut row = Vec::new();
    for s in &result.samples {
        row.clear();
        row.push(s.time);
        row.extend_from_slice(&s.volts[1..]);
        row.extend_from_slice(&s.amps);
        take(&row);
    }
}

/// Violations of a finished run: the rows of `table`, or else the samples of `result`.
pub(crate) fn found(
    check: Option<RatingCheck<'_>>,
    table: Option<&Table>,
    result: &SimResult,
) -> Option<Vec<Violation>> {
    let mut check = check?;
    each_row(table, result, |row| check.row(row));
    Some(check.finish())
}

/// Print the table, or `ratings: no violations`; nothing for `None`. Returns the number of
/// violations.
pub(crate) fn report(found: Option<&[Violation]>, err: &mut dyn Write) -> usize {
    match found {
        None => 0,
        Some([]) => {
            no_violations(err);
            0
        }
        Some(list) => {
            table(list, err);
            list.len()
        }
    }
}

/// The line for a run within its limits.
pub(crate) fn no_violations(err: &mut dyn Write) {
    let _ = writeln!(err, "ratings: no violations");
}

/// The table of `list`.
pub(crate) fn table(list: &[Violation], err: &mut dyn Write) {
    write_table(&rows(list), err);
}

/// Header and rows of the table of `list`.
pub(crate) fn rows(list: &[Violation]) -> Vec<[String; 6]> {
    let head = ["element", "quantity", "limit", "worst", "at", "time above"].map(str::to_owned);
    let seconds =
        |t: Option<f64>| t.map_or_else(|| "-".to_owned(), |t| format!("{} s", num(Some(t))));
    std::iter::once(head)
        .chain(list.iter().map(|v| {
            let unit = v.quantity.unit();
            [
                v.element.clone(),
                v.quantity.name().to_owned(),
                format!("{} {unit}", num(Some(v.limit))),
                format!("{} {unit}", worst(v.worst, v.limit)),
                seconds(v.at),
                seconds(v.above),
            ]
        }))
        .collect()
}

/// `value` with 4 significant digits; with 6 when 4 would not show that it is above `limit`.
fn worst(value: f64, limit: f64) -> String {
    let e = format!("{value:.3e}");
    let exponent: i32 = e
        .split_once('e')
        .and_then(|(_, x)| x.parse().ok())
        .unwrap_or(0);
    let text = match usize::try_from(3 - exponent) {
        Ok(decimals) if exponent >= -3 => format!("{value:.decimals$}"),
        _ => e,
    };
    if text.parse::<f64>().is_ok_and(|shown| shown > limit) {
        text
    } else {
        num(Some(value))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ratings_parses_its_three_values_only() {
        assert_eq!(Ratings::parse("strict"), Some(Ratings::Strict));
        assert_eq!(Ratings::parse("warn"), Some(Ratings::default()));
        assert_eq!(Ratings::parse("off"), Some(Ratings::Off));
        assert_eq!(Ratings::parse("Strict"), None);
        assert_eq!(Ratings::parse(""), None);
    }

    #[test]
    fn worst_shows_four_digits_and_more_near_the_limit() {
        assert_eq!(worst(1.0, 0.25), "1.000");
        assert_eq!(worst(12.3456, 1.0), "12.35");
        assert_eq!(worst(12345.6, 1.0), "1.235e4");
        assert_eq!(worst(4.5678e-6, 1e-6), "4.568e-6");
        assert_eq!(worst(1.0002, 1.0), "1.0002");
    }

    #[test]
    fn verdict_changes_the_code_only_when_strict() {
        let run = |mode: Ratings, count, code| {
            let (mut errors, mut err) = (Vec::new(), Vec::new());
            let code = mode.verdict(count, code, &mut errors, &mut err);
            (code, errors.len(), String::from_utf8(err).unwrap())
        };
        let line = "error E1090: 2 rating violations\n".to_owned();
        assert_eq!(run(Ratings::Strict, 2, 0), (EXIT_CHECK, 1, line));
        assert_eq!(run(Ratings::Strict, 0, 0), (0, 0, String::new()));
        assert_eq!(run(Ratings::Warn, 2, 0), (0, 0, String::new()));
        assert_eq!(run(Ratings::Strict, 2, 1), (1, 0, String::new()));
    }
}
