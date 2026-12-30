// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pole-zero analysis of `lohuwika run` (`.pz`, LoHuWiKa#067). Format: `docs/api/pole-zero.md`.

use std::io::Write;

use lohuwika_core::sim::circuit::{PoleZeroError, PoleZeroList, PoleZeroRoot};
use lohuwika_spice::import::{PoleZero, Simulation};

use crate::csv::push_g;
use crate::record_cmd::{Choice, Record};
use crate::{ac_cmd, op_cmd, RunOutcome};

/// Code of a circuit without a finite list of poles.
const NO_LIST: &str = "E1182";
/// Code of a circuit without a solution.
const SINGULAR: &str = "E1183";
/// Code of an output that does not depend on the input.
const NO_GAIN: &str = "E1184";
/// Significant digits, as in the table of `.ac`.
const DIGITS: i32 = 12;
/// A root with a larger relative error gets a warning.
const CERTAIN: f64 = 1e-3;
/// Most warnings about single roots.
const MOST: usize = 5;

/// What the analysis needs besides the simulation.
pub(crate) struct Analysis<'a> {
    pub netlist: &'a str,
    pub choice: Choice,
    /// `-o`; empty: standard output.
    pub output: &'a str,
}

fn text_of(v: f64, digits: i32) -> String {
    let mut s = String::new();
    // No negative zero.
    push_g(&mut s, v + 0.0, digits);
    s
}

fn place(r: &PoleZeroRoot) -> String {
    let short = |v| text_of(v, 6);
    if r.hz.im == 0.0 {
        short(r.hz.re)
    } else {
        format!("{} +- {}j", short(r.hz.re), short(r.hz.im.abs()))
    }
}

/// What a reader must know about the list `of` (`pole` or `zero`).
fn doubts(of: &str, list: &PoleZeroList) -> String {
    let mut text = String::new();
    if !list.confirmed {
        text += &format!(
            "warning: .pz: the list of {of}s is not confirmed: a {of} can be missing or wrong\n"
        );
    }
    let sides = [("below", "at 0"), ("above", "missing")];
    for (limit, (side, how)) in list.blind.iter().zip(sides) {
        if let Some(hz) = limit {
            text += &format!(
                "notice: .pz: rounding hides {of}s {side} {} Hz: one there would be {how}\n",
                text_of(*hz, 2)
            );
        }
    }
    let doubtful = |r: &&PoleZeroRoot| {
        // One line for a pair.
        r.hz.im >= 0.0 && (r.error > CERTAIN || r.error.is_nan())
    };
    let all: Vec<&PoleZeroRoot> = list.roots.iter().filter(doubtful).collect();
    for r in all.iter().take(MOST) {
        let how = if r.error < 1.0 {
            format!("by {} %", text_of(r.error * 100.0, 2))
        } else {
            "anywhere".to_owned()
        };
        text += &format!(
            "warning: .pz: the {of} at {} Hz is not certain: rounding can move it {how}\n",
            place(r)
        );
    }
    if all.len() > MOST {
        text += &format!(
            "warning: .pz: {} more {of}s are not certain\n",
            all.len() - MOST
        );
    }
    text
}

/// Poles that are zeros too, each zero used once.
fn hidden<'a>(poles: &'a PoleZeroList, zeros: &PoleZeroList) -> Vec<&'a PoleZeroRoot> {
    let mut left: Vec<&PoleZeroRoot> = zeros.roots.iter().collect();
    let same = |p: &PoleZeroRoot, z: &PoleZeroRoot| {
        let limit = 1e-9 + 10.0 * (p.error + z.error).min(CERTAIN);
        (p.hz - z.hz).abs() <= limit * p.hz.abs()
    };
    let taken = |p: &&PoleZeroRoot| {
        let k = left.iter().position(|z| same(p, z));
        k.map(|k| left.swap_remove(k)).is_some()
    };
    poles.roots.iter().filter(taken).collect()
}

fn rows(of: &str, list: &PoleZeroList) -> String {
    let line = |r: &PoleZeroRoot| {
        let [re, im] = [r.hz.re, r.hz.im].map(|v| text_of(v, DIGITS));
        format!("{of},{re},{im}\n")
    };
    list.roots.iter().map(line).collect()
}

/// Print why there is no (complete) result.
fn failure(
    e: &PoleZeroError,
    what: &Analysis,
    simulation: &Simulation,
    err: &mut dyn Write,
) -> RunOutcome {
    let (code, text) = match e {
        PoleZeroError::NoList { device } => {
            let (element, model) = simulation.element_of(*device).unwrap_or(("?", "?"));
            let text = format!(
                ".pz: element {element} (model {model}) has a delay or an own function of the \
                 frequency: no finite list of poles and zeros"
            );
            (NO_LIST, text)
        }
        PoleZeroError::Singular => (
            SINGULAR,
            ".pz: the circuit has no unique solution at any frequency, for example a loop of \
             voltage sources with the input"
                .to_owned(),
        ),
        PoleZeroError::NoGain => (
            NO_GAIN,
            ".pz: the input has no influence on the output: no transfer function, no zeros"
                .to_owned(),
        ),
        PoleZeroError::Other(e) => return crate::simulation_failed(err, what.netlist, e),
    };
    let _ = writeln!(err, "{}: error {code}: {text}", what.netlist);
    RunOutcome::error(code, text)
}

/// Run the analysis `pz`: CSV of the poles, then of the zeros.
pub(crate) fn run(
    what: &Analysis,
    simulation: &Simulation,
    pz: &PoleZero,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let linear = match simulation.circuit.small_signal(&simulation.settings) {
        Ok(l) => l,
        Err(e) => return ac_cmd::failure_of(".pz", e, what.netlist, simulation, err),
    };
    crate::print_notices(err, "", &linear.pole_zero_notices());
    let poles = pz.poles.then(|| linear.poles(&pz.setup)).transpose();
    let mut table = "kind,real_hz,imag_hz\n".to_owned();
    let mut notes = String::new();
    let mut failed = None;
    match &poles {
        Ok(Some(poles)) => {
            table += &rows("pole", poles);
            notes += &doubts("pole", poles);
            let right = |r: &&PoleZeroRoot| r.hz.re > r.error * r.hz.abs();
            let count = poles.roots.iter().filter(right).count();
            if count > 0 {
                notes += &format!(
                    "notice: .pz: poles with a positive real part: {count}. The circuit is not \
                     stable\n"
                );
            }
        }
        Ok(None) => {}
        Err(e) => failed = Some(e.clone()),
    }
    if pz.zeros && failed.is_none() {
        match linear.zeros(&pz.setup) {
            Ok(zeros) => {
                table += &rows("zero", &zeros);
                notes += &doubts("zero", &zeros);
                let both = poles.iter().flatten().flat_map(|p| hidden(p, &zeros));
                let both: Vec<&PoleZeroRoot> = both.collect();
                if let Some(first) = both.first() {
                    notes += &format!(
                        "notice: .pz: poles that are zeros too: {}, first at {} Hz. The output \
                         does not show them\n",
                        both.len(),
                        place(first)
                    );
                }
            }
            Err(e) => failed = Some(e),
        }
    }
    // Without poles nothing is worth a table.
    let shown = failed.is_none() || matches!(poles, Ok(Some(_)));
    if shown && what.choice.record != Record::None {
        if what.output.is_empty() {
            // Like the transient, a failing standard output is not checked.
            let _ = out.write_all(table.as_bytes());
        } else if op_cmd::write_file(what.output, &table).is_err() {
            return crate::cannot_write(err, what.output);
        }
    }
    let _ = err.write_all(notes.as_bytes());
    if let Some(e) = failed {
        return failure(&e, what, simulation, err);
    }
    RunOutcome {
        code: crate::EXIT_OK,
        outcomes: Vec::new(),
        errors: Vec::new(),
        power: Vec::new(),
        limits: None,
    }
}

#[cfg(test)]
mod tests {
    use lohuwika_math::complex::Complex;

    use super::*;

    fn list(roots: &[(f64, f64, f64)]) -> PoleZeroList {
        let root = |&(re, im, error): &(f64, f64, f64)| PoleZeroRoot {
            hz: Complex::new(re, im),
            error,
        };
        PoleZeroList {
            roots: roots.iter().map(root).collect(),
            confirmed: true,
            blind: [None, None],
        }
    }

    /// LoHuWiKa#355: a list without doubt says nothing, up to the limit of 0.1 %.
    #[test]
    fn a_certain_list_has_no_message() {
        let sure = list(&[(-1.0, 0.0, 0.0), (-10.0, 5.0, 1e-3), (-10.0, -5.0, 1e-3)]);
        assert_eq!(doubts("pole", &sure), "");
        assert_eq!(doubts("zero", &list(&[])), "");
    }

    #[test]
    fn a_list_that_is_not_confirmed_says_so() {
        let mut l = list(&[(-1.0, 0.0, 0.0)]);
        l.confirmed = false;
        assert_eq!(
            doubts("pole", &l),
            "warning: .pz: the list of poles is not confirmed: a pole can be missing or wrong\n"
        );
    }

    #[test]
    fn rounding_hides_on_each_side() {
        let below = "notice: .pz: rounding hides zeros below 0.0012 Hz: one there would be at 0\n";
        let above =
            "notice: .pz: rounding hides zeros above 1.5e+12 Hz: one there would be missing\n";
        for (blind, want) in [
            ([Some(1.2e-3), None], below.to_owned()),
            ([None, Some(1.5e12)], above.to_owned()),
            ([Some(1.2e-3), Some(1.5e12)], format!("{below}{above}")),
        ] {
            let mut l = list(&[]);
            l.blind = blind;
            assert_eq!(doubts("zero", &l), want);
        }
    }

    /// A pair has one line; an error of 100 % or without a number has no percentage.
    #[test]
    fn a_root_that_is_not_certain_says_how_far() {
        let line = |at: &str, how: &str| {
            format!(
                "warning: .pz: the pole at {at} Hz is not certain: rounding can move it {how}\n"
            )
        };
        let pair = list(&[(-10.0, 5.0, 0.02), (-10.0, -5.0, 0.02)]);
        assert_eq!(doubts("pole", &pair), line("-10 +- 5j", "by 2 %"));
        for error in [1.0, 7.0, f64::INFINITY, f64::NAN] {
            let l = list(&[(-1.0, 0.0, error)]);
            assert_eq!(doubts("pole", &l), line("-1", "anywhere"), "{error}");
        }
    }

    #[test]
    fn more_than_five_uncertain_roots_are_counted() {
        let roots: Vec<_> = (1..=7).map(|k| (-f64::from(k), 0.0, 0.5)).collect();
        let text = doubts("zero", &list(&roots[..5]));
        assert_eq!(text.lines().count(), 5);
        assert!(!text.contains(" more "));
        let text = doubts("zero", &list(&roots));
        assert_eq!(text.lines().count(), 6);
        assert!(text.ends_with("warning: .pz: 2 more zeros are not certain\n"));
    }
}
