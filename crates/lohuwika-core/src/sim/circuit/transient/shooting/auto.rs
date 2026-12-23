// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Period for a shooting from the pattern of a run (LoHuWiKa#173).
//!
//! The detection gives the period to about its tolerance, shooting needs it exactly. The period of
//! a source is exact, so it replaces the detected one when it fits.

use std::cell::RefCell;
use std::sync::Arc;

use super::super::{
    invalid, Circuit, Error, Kind, Result, Rows, Run, Settings, State, NO_OPERATING_POINT,
};
use super::check_memory;
use crate::pattern::{PatternDetector, PatternReport, PatternSettings, PatternStatus};
use crate::sim::circuit::RowSink;

/// Largest distance of the detected period from a multiple of the one of a source, relative to
/// the detected one.
const NEAR_SOURCE: f64 = 1e-3;
/// Most periods of a source in the detected one: with more, a wrong multiple would be near too.
const MOST_PERIODS: f64 = 100.0;
/// The watched signal of the solution moves at least this share of what it did in the run.
const SAME_SWING: f64 = 0.5;

/// Distance of two states that are the same, in units of the accuracy of a step.
const AGAIN: f64 = 10.0;

/// Period found by [`Circuit::find_period`], and the state to start a shooting in.
#[derive(Debug, Clone, PartialEq)]
pub struct FoundPeriod {
    /// Period for the shooting in s: of a source times a whole number when that is within 1e-3
    /// of the detected one, else the detected one.
    pub period_s: f64,
    /// It comes from a source, so it is exact.
    pub from_source: bool,
    /// The detection, with the detected period.
    pub report: PatternReport,
    /// For [`ShootSettings::start`](super::ShootSettings::start).
    pub start: ShootStart,
}

/// State of a settled run at a whole number of periods, for
/// [`ShootSettings::start`](super::ShootSettings::start).
#[derive(Clone)]
pub struct ShootStart(Arc<Start>);

struct Start {
    state: State,
    /// Column of the watched signal in a row, and its peak-to-peak value over a period.
    column: usize,
    swing: f64,
    probe: String,
    /// The period comes from a source.
    exact: bool,
}

impl std::fmt::Debug for ShootStart {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ShootStart({:?})", self.0.state.x)
    }
}

impl PartialEq for ShootStart {
    fn eq(&self, other: &Self) -> bool {
        self.0.state.x == other.0.state.x && self.0.state.on == other.0.state.on
    }
}

/// Smallest and largest value of a column.
#[derive(Clone, Copy)]
struct Swing {
    column: usize,
    low: f64,
    high: f64,
}

impl Swing {
    fn of(column: usize) -> Self {
        Self {
            column,
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
        }
    }

    fn row(&mut self, row: &[f64]) {
        self.low = self.low.min(row[self.column]);
        self.high = self.high.max(row[self.column]);
    }
}

/// Simulate up to `until`, also when the receiver of the rows wants an end before.
fn go_on(run: &mut Run<'_>, until: f64) -> Result<()> {
    // The rule of the time loop for the end.
    while run.state.t < until - 1e-14 {
        if let Some(rows) = &mut run.rows {
            rows.done = false;
        }
        run.advance(until)?;
    }
    Ok(())
}

/// The period of a source and the whole number that make `detected`: of the longest one, which
/// decides the others.
pub(in crate::sim::circuit) fn from_source(c: &Circuit, detected: f64) -> Option<(f64, f64)> {
    let sources = c.devices.iter();
    let sources = sources.filter(|d| d.kind() == Kind::V || (d.kind() == Kind::I && d.shaped));
    let periods = sources.filter_map(|d| {
        let w = &d.wave;
        let period = if w.special.is_some() || !w.trace.is_empty() {
            return None;
        } else if w.sine {
            1.0 / w.freq
        } else if w.pulse {
            w.period
        } else {
            return None;
        };
        (period > 0.0 && period.is_finite()).then_some(period)
    });
    let fits = periods.filter_map(|period| {
        let count = (detected / period).round();
        let near = (detected - count * period).abs() <= NEAR_SOURCE * detected;
        ((1.0..=MOST_PERIODS).contains(&count) && near).then_some((period, count))
    });
    fits.max_by(|a, b| a.0.total_cmp(&b.0))
}

/// [`Circuit::find_period`].
pub(in crate::sim::circuit) fn find_period(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
) -> Result<FoundPeriod> {
    let Some(pattern) = &cfg.pattern else {
        return invalid("shooting: no pattern to look for");
    };
    check_memory(c)?;
    let asked = pattern.probe.as_deref().unwrap_or("auto");
    // The search ends with the pattern, `stop_after` only makes it longer.
    let pattern = PatternSettings {
        stop_after: Some(pattern.stop_after.unwrap_or(0)),
        stop_from: 0.0,
        ..pattern.clone()
    };
    let Some(detector) = PatternDetector::new(c, &pattern) else {
        return invalid(format!("E0320: steady: probe '{asked}' not found"));
    };
    let stop = cfg.stop;
    // The state is wanted a little after the pattern, which has more than 4 periods: the end of
    // the run may come before.
    let cfg = Settings {
        stop: 2.0 * stop,
        max_steps: Some(cfg.step_limit()),
        pattern: None,
        shoot: None,
        steplog: String::new(),
        // As the shooting: the compiled solver has no state to go on from.
        ..cfg.fast_level(0)
    };
    let detector = RefCell::new(detector);
    let swing = RefCell::new(None::<Swing>);
    let mut sink = |row: &[f64], _: super::super::Counts| {
        if let Some(s) = swing.borrow_mut().as_mut() {
            s.row(row);
        }
        let mut d = detector.borrow_mut();
        d.row(row);
        d.done()
    };
    let rows = Rows {
        sink: &mut sink,
        row: Vec::new(),
        done: false,
    };
    let mut run = Run::start_with(c, &cfg, Some(rows))?;
    let lines = run.result.warning.lines();
    let kept: Vec<&str> = lines.filter(|l| *l != NO_OPERATING_POINT).collect();
    *warning = kept.join("\n");
    run.add_stop(stop);
    run.advance(stop)?;
    let report = detector.borrow().report();
    let column = detector.borrow().column();
    let (Some(detected), Some(column), PatternStatus::Settled) =
        (report.period_s, column, report.status)
    else {
        return Err(Error::Solver(format!(
            "E0364: shooting: no period detected on '{asked}' before t={stop:e} s"
        )));
    };
    let exact = from_source(c, detected).map(|(period, count)| period * count);
    let period = exact.unwrap_or(detected);
    // The next whole number of periods: the sources are there as at t = 0.
    let at = (run.state.t / period * (1.0 - 1e-9)).ceil() * period;
    run.add_stop(at);
    go_on(&mut run, at)?;
    let mut state = run.state.clone();
    for due in &mut state.pending {
        *due -= at;
    }
    *swing.borrow_mut() = Some(Swing::of(1 + column));
    go_on(&mut run, at + period)?;
    let Swing { low, high, .. } = swing.borrow().unwrap_or(Swing::of(0));
    Ok(FoundPeriod {
        period_s: period,
        from_source: exact.is_some(),
        start: ShootStart(Arc::new(Start {
            state,
            column: 1 + column,
            swing: high - low,
            probe: report.probe.clone(),
            exact: exact.is_some(),
        })),
        report,
    })
}

impl ShootStart {
    /// The state for a run of `c` that begins at t = 0.
    pub(super) fn state(&self, usual: &State) -> Result<State> {
        let s = &self.0.state;
        if s.x.len() != usual.x.len() || s.on.len() != usual.on.len() {
            return invalid("shooting: the start is of another circuit");
        }
        Ok(s.clone())
    }

    /// Why a shooting with this start may fail: the period is not exact.
    pub(super) fn doubt(&self, period: f64) -> Option<String> {
        let text = format!(
            "shooting: no source has the detected period {period:e} s, it is only as exact as the \
             detection"
        );
        (!self.0.exact).then_some(text)
    }

    /// Refuse a solution from `at` on in which the watched signal stands still: every constant
    /// solution repeats with every period, also with a wrong one. Returns a notice when `period`
    /// is a multiple of a shorter one that would do.
    pub(super) fn check(
        &self,
        c: &Circuit,
        cfg: &Settings,
        at: &State,
        period: f64,
    ) -> Result<Option<String>> {
        let swing = RefCell::new(Swing::of(self.0.column));
        let mut sink = |row: &[f64], _: super::super::Counts| {
            swing.borrow_mut().row(row);
            false
        };
        let mut run = Run::start(c, cfg)?;
        run.rows = Some(Rows {
            sink: &mut sink,
            row: Vec::new(),
            done: false,
        });
        super::begin(&mut run, at, 0.0);
        let states = super::states(c);
        let repeats = |now: &State| {
            states.iter().all(|&k| {
                let limit = cfg.abs_of(k < c.names.len() - 1) + cfg.rel_tol * at.x[k].abs();
                (now.x[k] - at.x[k]).abs() <= AGAIN * limit
            })
        };
        let (source, count) = from_source(c, period).unwrap_or((period, 1.0));
        let mut shorter = None;
        let mut part = 1.0;
        while part < count {
            let end = part * source;
            run.add_stop(end);
            run.advance(end)?;
            if shorter.is_none() && count % part == 0.0 && repeats(&run.state) {
                shorter = Some(end);
            }
            part += 1.0;
        }
        run.advance(period)?;
        let Swing { low, high, .. } = *swing.borrow();
        if high - low >= SAME_SWING * self.0.swing {
            return Ok(shorter.map(|t| {
                format!(
                    "shooting: the solution already repeats after {t:e} s, a part of {period:e} s"
                )
            }));
        }
        Err(Error::Solver(format!(
            "E0368: shooting: '{}' does not repeat its pattern in the solution, peak-to-peak {:.3e} \
             instead of {:.3e}",
            self.0.probe,
            high - low,
            self.0.swing
        )))
    }
}
