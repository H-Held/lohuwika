// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Checks of a scenario (LoHuWiKa#039 R2 to R5): physics in every state, and `[expect]`.

use super::config::{Blown, Scenario};
use super::Log;
use crate::thermal::time_text;

/// Largest difference between the sum of the fuse currents and the source, relative.
pub const SUM_LIMIT: f64 = 1e-3;
/// Most current of a blown fuse, A.
pub const OPEN_LIMIT_A: f64 = 1e-6;
/// Largest missing part of the energy of a step (LoHuWiKa#037 R6).
pub const ENERGY_LIMIT: f64 = 1e-6;

/// One check.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub name: String,
    /// `None`: passed. Else what is wrong.
    pub failed: Option<String>,
}

fn check(name: &str, failed: Option<String>) -> Check {
    Check {
        name: name.to_owned(),
        failed,
    }
}

/// No check failed.
pub fn passed(checks: &[Check]) -> bool {
    checks.iter().all(|c| c.failed.is_none())
}

/// The physics checks of every state, then those of `[expect]`.
pub fn all(s: &Scenario, log: &Log) -> Vec<Check> {
    let mut out = physics(log);
    let e = &s.expect;
    if let Some(limit) = e.equal_within {
        let name = format!("currents equal within {} %", round(limit * 100.0));
        out.push(check(&name, equal(log, limit)));
    }
    let count = log.blows.len();
    match e.blown {
        Some(Blown::None) => {
            let failed = (count > 0).then(|| format!("{count} blew"));
            out.push(check("no fuse blows", failed));
        }
        Some(Blown::All) => {
            let failed = (count < log.names.len()).then(|| {
                let end = log.rows.last().map_or(0.0, |r| r.t_s);
                format!("{count} of {} until {} s", log.names.len(), time_text(end))
            });
            out.push(check("all fuses blow", failed));
        }
        None => {}
    }
    let order: Vec<usize> = log.blows.iter().map(|b| b.fuse).collect();
    if let Some(first) = &e.first {
        let failed = match order.first() {
            Some(k) if log.names[*k] == *first => None,
            Some(k) => Some(format!("{} blew first", log.names[*k])),
            None => Some("no fuse blew".to_owned()),
        };
        out.push(check(&format!("{first} blows first"), failed));
    }
    if e.order_by_distance {
        out.push(check(
            "blow order follows the distance to the source",
            by_distance(log, &order),
        ));
    }
    if let Some(e) = &log.error {
        out.push(check("run without an error", Some(e.to_string())));
    }
    out
}

/// Sum of the currents, blown fuses without current, balance of the energy.
pub fn physics(log: &Log) -> Vec<Check> {
    let first = |bad: &dyn Fn(&super::Row) -> Option<String>| {
        log.rows
            .iter()
            .find_map(|r| bad(r).map(|what| format!("{what} at t = {} s", time_text(r.t_s))))
    };
    let sum = first(&|r| {
        let sum: f64 = r.current_a.iter().sum();
        let ok = (sum - log.source_a).abs() <= SUM_LIMIT * log.source_a;
        (!ok).then(|| format!("sum {sum:.4} A, source {} A", log.source_a))
    });
    let open = first(&|r| {
        let mut all = r.current_a.iter().zip(&r.blown).enumerate();
        let bad = all.find(|(_, (i, blown))| **blown && (i.is_nan() || i.abs() >= OPEN_LIMIT_A));
        bad.map(|(k, (i, _))| format!("blown fuse {} carries {i:e} A", log.names[k]))
    });
    let energy = first(&|r| {
        let ok = r.energy_error <= ENERGY_LIMIT;
        (!ok).then(|| format!("{:e} of the energy is missing", r.energy_error))
    });
    vec![
        check(
            "sum of the fuse currents = source current within 0.1 %",
            sum,
        ),
        check("current of a blown fuse below 1e-6 A", open),
        check("energy balance within 1e-6 in every step", energy),
    ]
}

/// Largest relative difference of a current from the mean, over all states with all fuses intact.
pub fn spread(log: &Log) -> (f64, usize, f64) {
    let mut worst = (0.0, 0, 0.0);
    for r in log.rows.iter().filter(|r| !r.blown.contains(&true)) {
        let mean = r.current_a.iter().sum::<f64>() / r.current_a.len() as f64;
        for (k, i) in r.current_a.iter().enumerate() {
            let off = (i / mean - 1.0).abs();
            if off > worst.0 {
                worst = (off, k, r.t_s);
            }
        }
    }
    worst
}

fn equal(log: &Log, limit: f64) -> Option<String> {
    let (off, k, t) = spread(log);
    (off > limit).then(|| {
        format!(
            "{} is {} % off the mean at t = {} s",
            log.names[k],
            round(off * 100.0),
            time_text(t)
        )
    })
}

/// The two nearest fuses blow first; later ones may swap with a direct neighbour.
pub fn by_distance(log: &Log, order: &[usize]) -> Option<String> {
    let mut rank: Vec<usize> = (0..log.names.len()).collect();
    rank.sort_by(|a, b| log.distance_mm[*a].total_cmp(&log.distance_mm[*b]));
    let bad = order.iter().enumerate().find(|(at, k)| {
        let wanted = rank.iter().position(|r| r == *k).unwrap_or(usize::MAX);
        let free = if *at < 2 { 0 } else { 1 };
        wanted.abs_diff(*at) > free
    });
    bad.map(|(at, k)| format!("{} blew as number {}", log.names[*k], at + 1))
}

/// `v` with 3 digits after the point, without zeros at the end.
pub(crate) fn round(v: f64) -> f64 {
    (v * 1e3).round() / 1e3
}
