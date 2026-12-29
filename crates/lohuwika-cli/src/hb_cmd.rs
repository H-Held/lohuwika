// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Harmonic balance of `lohuwika run` (`.hb`, LoHuWiKa#083). Format: `docs/api/hb.md`.

use std::io::Write;

use lohuwika_core::sim::circuit::{AcError, HbCheck, HbError, HbResult, HbSetup, HbStability};
use lohuwika_math::complex::Complex;
use lohuwika_spice::import::{HarmonicBalance, Simulation};

use crate::csv::push_g;
use crate::record_cmd::{Choice, Kept, Record};
use crate::{ac_cmd, op_cmd, RunOutcome};

/// Code of a steady state that was not found.
const NOT_CONVERGED: &str = "E1150";
/// Code of a source frequency that is not one of the harmonics.
const NOT_HARMONIC: &str = "E1152";
/// Code of a source without a period.
const NOT_PERIODIC: &str = "E1153";
/// Code of a part that has no form for the analysis.
const UNSUPPORTED: &str = "E1154";
/// Code of a harmonic without a unique solution.
const SINGULAR: &str = "E1155";
/// Code of a circuit with too many equations.
const TOO_LARGE: &str = "E1156";
/// Code of a steady state that the circuit does not keep.
const UNSTABLE: &str = "E1157";
/// Significant digits, as in the table of `.ac`.
const DIGITS: i32 = 12;
/// Notice above this change of a harmonic when there are twice as many: R4 wants 0.5 %.
const CHANGE: f64 = 2e-3;
/// Notice above this part of a harmonic that is not in the table.
const MISSING: f64 = 1e-2;

/// What the analysis needs besides the simulation.
pub(crate) struct Analysis<'a> {
    pub netlist: &'a str,
    /// `--save`.
    pub save: &'a [String],
    pub choice: Choice,
    /// `-o`; empty: standard output.
    pub output: &'a str,
    /// `--hb-time`; empty: not given.
    pub time: &'a str,
}

fn short(v: f64) -> String {
    let mut s = String::new();
    push_g(&mut s, v, 6);
    s
}

fn percent(v: f64) -> String {
    let mut s = String::new();
    push_g(&mut s, v * 100.0, if v < 1.0 { 2 } else { 3 });
    s
}

/// Values of column `k` of the solver, where 0 is the time and stands for a net that a part
/// shorts to ground.
fn value(row: &[Complex], k: usize) -> Complex {
    k.checked_sub(1).map_or(Complex::ZERO, |k| row[k])
}

/// One row per harmonic.
fn table(result: &HbResult, kept: &Kept) -> String {
    let mut text = "harmonic,freq_hz".to_owned();
    for name in kept.head.iter().skip(1) {
        // `v(out)` is the net `out`, as in the table of `.ac`.
        let net = name.strip_prefix("v(").and_then(|n| n.strip_suffix(')'));
        let net = net.unwrap_or(name);
        text += &format!(",{net}_mag,{net}_phase");
    }
    text.push('\n');
    for (k, row) in result.rows.iter().enumerate() {
        text += &format!("{k},");
        push_g(&mut text, k as f64 * result.hz, DIGITS);
        for &column in kept.columns.iter().skip(1) {
            let z = value(row, column);
            for v in [z.abs(), z.degrees()] {
                text.push(',');
                // No negative zero.
                push_g(&mut text, v + 0.0, DIGITS);
            }
        }
        text.push('\n');
    }
    text
}

/// One period of all signals, in the form of the table of a transient.
fn period(result: &HbResult, kept: &Kept) -> String {
    let columns = kept.columns.iter().skip(1);
    let waves: Vec<Option<Vec<f64>>> = columns
        .map(|k| k.checked_sub(1).map(|k| result.period(k)))
        .collect();
    let mut text = format!(
        "time{}\n",
        kept.head[1..]
            .iter()
            .fold(String::new(), |s, n| s + "," + n)
    );
    for (i, t) in result.times().iter().enumerate() {
        push_g(&mut text, *t, DIGITS);
        for wave in &waves {
            text.push(',');
            push_g(&mut text, wave.as_ref().map_or(0.0, |w| w[i]) + 0.0, DIGITS);
        }
        text.push('\n');
    }
    text
}

/// What a reader must know about the accuracy.
fn doubts(result: &HbResult) -> String {
    let mut text = String::new();
    if let HbStability::Unknown(why) = &result.stability {
        text += &format!("notice: .hb: not checked whether the steady state is stable: {why}\n");
    }
    match &result.check {
        HbCheck::Exact => {}
        HbCheck::Unknown => {
            text += "warning: .hb: the accuracy is not known: there is no solution with \
                             twice as many harmonics to compare with\n";
        }
        HbCheck::Compared {
            change,
            change_at,
            missing,
            missing_at,
        } => {
            if *change > CHANGE {
                text += &format!(
                    "warning: .hb: too few harmonics: with twice as many, a harmonic of \
                     {change_at} changes by {} % of the largest one\n",
                    percent(*change)
                );
            }
            if *missing > MISSING {
                text += &format!(
                    "notice: .hb: a harmonic of {missing_at} above the last one of the table has \
                     {} % of the largest one\n",
                    percent(*missing)
                );
            }
        }
    }
    text
}

/// Print why there is no result.
fn failure(
    e: HbError,
    what: &Analysis,
    simulation: &Simulation,
    setup: &HbSetup,
    err: &mut dyn Write,
) -> RunOutcome {
    let name = |device: usize| simulation.element_of(device).map_or("?", |e| e.0);
    let base = short(setup.hz);
    let mut hint = String::new();
    let (code, text) = match e {
        HbError::NoOperatingPoint { residual, at } => {
            let e = AcError::NotConverged { residual, at };
            return ac_cmd::failure_of(".hb", e, what.netlist, simulation, err);
        }
        HbError::NotConverged { residual, at } => {
            hint = format!(
                "hint: try more harmonics or shooting (030)\nnotice: .hb: largest change of the \
                 last step at {at}\n"
            );
            let text = format!(".hb did not converge (residual {})", short(residual));
            (NOT_CONVERGED, text)
        }
        HbError::Unstable { distance, at } => {
            hint = "hint: use a transient (.tran) or shooting (030)\n".to_owned();
            let text = format!(
                ".hb: the circuit does not stay in the steady state found: after 20 periods of a \
                 transient {at} differs by {} %",
                percent(distance)
            );
            (UNSTABLE, text)
        }
        HbError::NotHarmonic { device, hz } => (
            NOT_HARMONIC,
            format!(
                "source {} frequency {} is not a harmonic of {base}",
                name(device),
                short(hz)
            ),
        ),
        HbError::AboveLast { device, hz, order } => (
            NOT_HARMONIC,
            format!(
                "source {} frequency {} is harmonic {order} of {base}, above the {} harmonics of \
                 .hb",
                name(device),
                short(hz),
                setup.harmonics
            ),
        ),
        HbError::NotPeriodic { device, reason } => (
            NOT_PERIODIC,
            format!(
                "source {} does not repeat with {base} Hz: {reason}",
                name(device)
            ),
        ),
        HbError::Unsupported { device, what } => {
            let part = device.map_or(String::new(), |d| format!("element {}: ", name(d)));
            (UNSUPPORTED, format!(".hb: {part}{what} is not supported"))
        }
        HbError::Singular { harmonic: 0, at } => (
            SINGULAR,
            format!(
                ".hb: the direct voltages or currents are not unique: {}. A node needs a path for \
                 direct current to ground, a loop of voltage sources and inductors needs a \
                 resistance",
                at.join(", ")
            ),
        ),
        HbError::Singular { harmonic, at } => (
            SINGULAR,
            format!(
                ".hb: no unique solution at harmonic {harmonic} ({} Hz){}{}. A resonance there \
                 has no losses",
                short(harmonic as f64 * setup.hz),
                if at.is_empty() { "" } else { ": " },
                at.join(", ")
            ),
        ),
        HbError::TooLarge { bytes, limit } => {
            let mib = |v: f64| short((v / (1024.0 * 1024.0)).ceil());
            let text = format!(
                ".hb: {} harmonics of this circuit need {} MiB, limit {} MiB",
                setup.harmonics,
                mib(bytes),
                mib(limit)
            );
            (TOO_LARGE, text)
        }
        HbError::Other(e) => return crate::simulation_failed(err, what.netlist, &e),
    };
    let _ = writeln!(err, "{}: error {code}: {text}", what.netlist);
    let _ = err.write_all(hint.as_bytes());
    RunOutcome::error(code, text)
}

/// Run the analysis `hb`: CSV of the harmonics, and of one period for `--hb-time`.
pub(crate) fn run(
    what: &Analysis,
    simulation: &Simulation,
    hb: &HarmonicBalance,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let kept = match what.choice.kept(simulation, what.save, None) {
        Ok(k) => k,
        Err((code, text)) => {
            let _ = writeln!(err, "{text}");
            return RunOutcome::error(&code, text);
        }
    };
    let solved = simulation
        .circuit
        .harmonic_balance(&simulation.settings, &hb.setup);
    let result = match solved {
        Ok(r) => r,
        Err(e) => return failure(e, what, simulation, &hb.setup, err),
    };
    if what.choice.record != Record::None {
        let text = table(&result, &kept);
        if what.output.is_empty() {
            // Like the transient, a failing standard output is not checked.
            let _ = out.write_all(text.as_bytes());
        } else if op_cmd::write_file(what.output, &text).is_err() {
            return crate::cannot_write(err, what.output);
        }
    }
    if !what.time.is_empty() && op_cmd::write_file(what.time, &period(&result, &kept)).is_err() {
        return crate::cannot_write(err, what.time);
    }
    for n in &result.notices {
        let _ = writeln!(err, "notice: {n}");
    }
    let _ = err.write_all(doubts(&result).as_bytes());
    RunOutcome {
        code: crate::EXIT_OK,
        outcomes: Vec::new(),
        errors: Vec::new(),
        power: Vec::new(),
        limits: None,
    }
}
