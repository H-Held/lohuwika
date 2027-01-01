// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Whether a circuit stays in a periodic solution: a transient that starts in it tells. The equations of the harmonics also have
//! solutions that no real circuit shows, for example a Schmitt trigger that never switches.

use lohuwika_math::complex::Complex;

use super::super::device::Kind;
use super::super::transient::shooting::{follow, PeriodStart};
use super::super::{Circuit, Interference, Method, Settings, Waveform};
use super::HbStability;

/// Periods of the transient: a disturbance that doubles in each becomes a million times larger.
const PERIODS: usize = 20;
/// Most steps of it.
const MOST_STEPS: u64 = 50_000;
/// A harmonic that is this part of the largest one away from the transient: the circuit does not
/// stay in the solution.
pub(super) const AWAY: f64 = 0.3;
/// As [`AWAY`] for the largest voltage of a transient that failed.
const AWAY_FAILED: f64 = 100.0;
/// Harmonics to compare.
const COMPARED: usize = 5;

/// A transient of [`PERIODS`] periods from the values `x` of the solution at the time 0 with the
/// switches `on`: distance of its last period from the harmonics `rows` of the nodes.
pub(super) fn stays(
    c: &Circuit,
    settings: &Settings,
    start: (Vec<f64>, Vec<bool>),
    rows: &[Vec<Complex>],
    period: f64,
) -> HbStability {
    // Gear damps a fast growth when its steps are long, so it is only the second choice.
    match transient(c, settings, Method::Trapezoid, start.clone(), rows, period) {
        HbStability::Unknown(_) => transient(c, settings, Method::BDF2, start, rows, period),
        known => known,
    }
}

fn transient(
    c: &Circuit,
    settings: &Settings,
    method: Method,
    (x, on): (Vec<f64>, Vec<bool>),
    rows: &[Vec<Complex>],
    period: f64,
) -> HbStability {
    // After the start of all sources.
    let sources = c
        .devices
        .iter()
        .filter(|d| matches!(d.kind(), Kind::V | Kind::I));
    let start = |w: &Waveform| w.special.as_ref().map_or(w.delay, Interference::start);
    let latest = sources.fold(0.0_f64, |a, d| a.max(start(&d.wave)));
    let first = (latest / period).ceil() + 1.0;
    let settings = Settings {
        stop: (first + PERIODS as f64) * period,
        max_step: period / 100.0,
        max_steps: Some(MOST_STEPS),
        method,
        adaptive: true,
        steplog: String::new(),
        pattern: None,
        period_cache: None,
        shoot: None,
        ..settings.clone()
    };
    let at = PeriodStart {
        t: first * period,
        x,
        sensed: vec![false; on.len()],
        pending: vec![(f64::INFINITY, false); on.len()],
        on,
    };
    let nodes = c.names.len() - 1;
    let begin = settings.stop - period;
    let compared = COMPARED.min(rows.len() - 1);
    let mut sums = vec![vec![Complex::ZERO; nodes]; compared + 1];
    // Integral over straight lines between the steps, by their middle.
    let mut last: Option<Vec<f64>> = None;
    let mut most = vec![0.0_f64; nodes];
    let mut add = |row: &[f64]| {
        for (most, v) in most.iter_mut().zip(&row[1..]) {
            *most = most.max(v.abs());
        }
        let Some(before) = last.replace(row.to_vec()) else {
            return;
        };
        let (a, b) = (before[0], row[0]);
        let from = a.max(begin);
        if b <= from {
            return;
        }
        let middle = 0.5 * (from + b);
        let part = (middle - a) / (b - a);
        for (k, sums) in sums.iter_mut().enumerate() {
            let turns = k as f64 * ((middle - begin) / period);
            let width = (b - from) / period * if k == 0 { 1.0 } else { 2.0 };
            let turn = Complex::polar(width, -360.0 * (turns % 1.0));
            for (node, sum) in sums.iter_mut().enumerate() {
                let (a, b) = (before[node + 1], row[node + 1]);
                *sum += turn * (a + part * (b - a));
            }
        }
    };
    let run = follow(c, &settings, &at, &mut add);
    let size = |node: usize| rows.iter().fold(0.0_f64, |a, row| a.max(row[node].abs()));
    let floor = 1e-6 + 1e-3 * (0..nodes).map(size).fold(0.0, f64::max);
    let mut worst = (0.0, 0);
    if let Err(e) = run {
        // It can also run away until nothing converges.
        for (node, most) in most.iter().enumerate() {
            let part = most / (rows.len() as f64 * size(node).max(floor));
            if part > worst.0 {
                worst = (part, node);
            }
        }
        if worst.0 < AWAY_FAILED {
            // Without the advice about an option that does not count here.
            let why = e.message().split("; raise it").next();
            return HbStability::Unknown(why.unwrap_or_default().to_owned());
        }
    }
    for node in 0..nodes {
        let miss = |(row, sum): (&Vec<Complex>, &Vec<Complex>)| (row[node] - sum[node]).abs();
        let miss = rows.iter().zip(&sums).map(miss).fold(0.0, f64::max);
        let part = miss / size(node).max(floor);
        if part > worst.0 {
            worst = (part, node);
        }
    }
    HbStability::Checked {
        distance: worst.0,
        at: c.names.get(worst.1 + 1).cloned().unwrap_or_default(),
    }
}
