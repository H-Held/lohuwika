// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Table of exceeded part ratings on standard error and `run --ratings` (LoHuWiKa#070,
//! `docs/api/ratings.md`).

use std::io::Write;

use lohuwika_core::sim::circuit::{
    OperatingPoint, RatingCheck, RowSink, SimResult, Table, Violation,
};
use lohuwika_spice::import::Simulation;
use lohuwika_spice::parts::{DriveClamp, FuseCheck, LimitCheck, LimitViolation};

use crate::csv::push_g;
use crate::measure_cmd::{num, write_table};
use crate::{EXIT_CHECK, EXIT_INPUT};

/// Error code of `--ratings strict`.
const CODE: &str = "E1090";
/// Code of a violated limit of a library part (LoHuWiKa#177).
const LIMIT: &str = "E1470";

/// Value of `--ratings`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Ratings {
    /// Not given: `warn` for ratings, `strict` for the limits a library part declares
    /// (LoHuWiKa#177).
    Unset,
    /// Report violations, exit code unchanged.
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

    /// Check for the rows of `simulation`; `None`: nothing to look at. Clamped drives
    /// (LoHuWiKa#012) are counted in every mode, also with `off`.
    pub(crate) fn check(self, simulation: &Simulation) -> Option<Check<'_>> {
        let circuit = &simulation.circuit;
        let limits = &simulation.limits;
        let on = self != Self::Off;
        let rated = on && circuit.is_rated();
        let limited = on && !limits.is_empty();
        let clamps = Clamps::new(simulation);
        let fuses = FuseCheck::new(&simulation.fuses, circuit);
        (rated || limited || !clamps.0.is_empty() || !fuses.is_empty()).then(|| Check {
            ratings: rated.then(|| RatingCheck::new(circuit)),
            limits: limited.then(|| LimitCheck::new(limits, circuit)),
            clamps,
            fuses,
        })
    }

    /// Print everything `found`; the exit code after `code` and the errors for the report
    /// files.
    pub(crate) fn conclude(
        self,
        found: &Found,
        code: i32,
        errors: &mut Vec<(String, String)>,
        err: &mut dyn Write,
    ) -> i32 {
        found.event_lines(err);
        let count = report(found.ratings.as_deref(), err);
        let list = found.limits.as_deref().unwrap_or_default();
        self.limit_lines(list, err);
        let code = if self == Self::Warn {
            code
        } else {
            errors.extend(list.iter().map(|v| (LIMIT.to_owned(), limit_text(v))));
            limits_code(list.len(), code)
        };
        self.verdict(count, code, errors, err)
    }

    /// One line per violated limit: `error E1470: ...`, with `warn` `warning W1470: ...`.
    pub(crate) fn limit_lines(self, list: &[LimitViolation], err: &mut dyn Write) {
        for v in list {
            let _ = writeln!(err, "{}: {}", self.limit_head(), limit_text(v));
        }
    }

    fn limit_head(self) -> &'static str {
        if self == Self::Warn {
            "warning W1470"
        } else {
            "error E1470"
        }
    }

    /// Curves used outside of their data in a `.dc` sweep (LoHuWiKa#260), each with the point
    /// where it left the data first. As [`conclude`](Self::conclude).
    pub(crate) fn conclude_sweep(
        self,
        found: &[(LimitViolation, String)],
        code: i32,
        errors: &mut Vec<(String, String)>,
        err: &mut dyn Write,
    ) -> i32 {
        let texts = found.iter().map(|(v, place)| limit_text_at(v, place));
        for text in texts {
            let _ = writeln!(err, "{}: {text}", self.limit_head());
            if self != Self::Warn {
                errors.push((LIMIT.to_owned(), text));
            }
        }
        if self == Self::Warn {
            code
        } else {
            limits_code(found.len(), code)
        }
    }

    /// As [`conclude`](Self::conclude) for `count` violated limits of many runs, whose lines
    /// are printed.
    pub(crate) fn conclude_runs(
        self,
        count: usize,
        code: i32,
        errors: &mut Vec<(String, String)>,
    ) -> i32 {
        if self == Self::Warn || count == 0 {
            return code;
        }
        errors.push((LIMIT.to_owned(), format!("{count} part limits violated")));
        limits_code(count, code)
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

/// Exit code `code` of a run that violated `count` limits; an input error stays.
fn limits_code(count: usize, code: i32) -> i32 {
    if count == 0 || code == EXIT_INPUT {
        code
    } else {
        EXIT_CHECK
    }
}

/// `x1 (generic_x): damage: v_max: 10 V above max 5 V, first at 0.0005 s: <message>`.
pub(crate) fn limit_text(v: &LimitViolation) -> String {
    let mut first = String::new();
    push_g(&mut first, v.first, 6);
    limit_text_at(v, &format!("{first} s"))
}

/// As [`limit_text`] with another `place` of the first violation.
fn limit_text_at(v: &LimitViolation, place: &str) -> String {
    let show = |x: f64, digits| {
        let mut s = String::new();
        push_g(&mut s, x, digits);
        s
    };
    // More digits when 6 would not show the difference.
    let digits = (6..17)
        .find(|&d| show(v.worst, d) != show(v.limit, d))
        .unwrap_or(17);
    let (side, bound) = if v.below {
        ("below", "min")
    } else {
        ("above", "max")
    };
    let (worst, limit) = (show(v.worst, digits), show(v.limit, digits));
    let unit = &v.unit;
    // LoHuWiKa#318.
    let what = match (v.worst.is_nan(), v.limit.is_nan()) {
        (false, false) => format!("{worst} {unit} {side} {bound} {limit} {unit}"),
        (true, false) => format!("value is not a number, {bound} {limit} {unit}"),
        (false, true) => format!("{worst} {unit}, {bound} is not a number"),
        (true, true) => format!("value and {bound} are not a number"),
    };
    let mut text = format!(
        "{} ({}): {}: {}: {what}, first at {place}",
        v.instance, v.part, v.effect, v.name,
    );
    if let Some(m) = &v.message {
        text.push_str(": ");
        text.push_str(m);
    }
    text
}

/// Number of time points at which each drive was clamped (LoHuWiKa#012).
pub(crate) struct Clamps<'a>(Vec<(&'a DriveClamp, usize)>);

impl<'a> Clamps<'a> {
    pub(crate) fn new(simulation: &'a Simulation) -> Self {
        Self(simulation.clamps.iter().map(|c| (c, 0)).collect())
    }

    /// Count the point at the time `t`.
    fn point(&mut self, t: f64) {
        for (c, n) in &mut self.0 {
            *n += usize::from(c.clamps_at(t));
        }
    }

    /// Text per drive that was clamped.
    fn finish(self) -> Vec<String> {
        let hit = self.0.into_iter().filter(|(_, n)| *n > 0);
        hit.map(|(c, n)| c.text(n)).collect()
    }
}

fn clamp_line(text: &str) -> String {
    format!("warning: {text}")
}

/// One line `warning: W0260 ...` per clamped drive.
pub(crate) fn clamp_lines(clamps: &[String], err: &mut dyn Write) {
    for text in clamps {
        let _ = writeln!(err, "{}", clamp_line(text));
    }
}

/// Check of the ratings and of the limits of library parts on the rows of a run.
pub(crate) struct Check<'a> {
    ratings: Option<RatingCheck<'a>>,
    limits: Option<LimitCheck<'a>>,
    clamps: Clamps<'a>,
    fuses: FuseCheck<'a>,
}

/// What a run exceeded; `None`: not checked.
#[derive(Debug, Clone, Default)]
pub(crate) struct Found {
    pub ratings: Option<Vec<Violation>>,
    pub limits: Option<Vec<LimitViolation>>,
    /// One line per clamped drive and per blown fuse (LoHuWiKa#038).
    pub events: Vec<String>,
}

impl Found {
    /// Print the events, in every mode of `--ratings`.
    pub(crate) fn event_lines(&self, err: &mut dyn Write) {
        for text in &self.events {
            let _ = writeln!(err, "{text}");
        }
    }
}

impl RowSink for Check<'_> {
    fn row(&mut self, row: &[f64]) {
        if let Some(r) = &mut self.ratings {
            r.row(row);
        }
        if let Some(l) = &mut self.limits {
            l.row(row);
        }
        self.clamps.point(row[0]);
        self.fuses.row(row);
    }

    fn restart(&mut self) {
        if let Some(r) = &mut self.ratings {
            r.restart();
        }
        if let Some(l) = &mut self.limits {
            l.restart();
        }
        self.clamps.0.iter_mut().for_each(|(_, n)| *n = 0);
        self.fuses.restart();
    }
}

impl Check<'_> {
    /// Check the limits of library parts at an operating point.
    pub(crate) fn operating_point(&mut self, op: &OperatingPoint) {
        if let Some(l) = &mut self.limits {
            l.operating_point(op);
        }
        self.clamps.point(0.0);
    }

    pub(crate) fn finish(self) -> Found {
        let clamps = self.clamps.finish().into_iter();
        let mut events: Vec<String> = clamps.map(|text| clamp_line(&text)).collect();
        events.extend(self.fuses.finish());
        Found {
            ratings: self.ratings.map(RatingCheck::finish),
            limits: self.limits.map(LimitCheck::finish),
            events,
        }
    }
}

/// The limits that `simulation` violated until it stopped with an error, on `err`. The run
/// that failed kept no rows: it runs again up to the same error.
pub(crate) fn before_failure(mode: Ratings, simulation: &Simulation, err: &mut dyn Write) {
    if simulation.limits.is_empty() {
        return;
    }
    let Some(mut check) = mode.check(simulation) else {
        return;
    };
    let mut warning = String::new();
    let _ = simulation
        .circuit
        .run_stream(&simulation.settings, &mut warning, &mut check);
    mode.limit_lines(&check.finish().limits.unwrap_or_default(), err);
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
pub(crate) fn found(check: Option<Check<'_>>, table: Option<&Table>, result: &SimResult) -> Found {
    let Some(mut check) = check else {
        return Found::default();
    };
    each_row(table, result, |row| check.row(row));
    check.finish()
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
