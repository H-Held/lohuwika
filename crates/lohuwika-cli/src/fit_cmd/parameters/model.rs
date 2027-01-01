// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The simulation as a function of the fitted parameters (LoHuWiKa#013).

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use lohuwika_core::sim::circuit::{Plans, Sample};
use lohuwika_libformat::measurement::Column;
use lohuwika_math::levenberg::Residuals;
use lohuwika_spice::import::{Diagnostic, ImportOptions, Simulation};
use lohuwika_spice::netlist::FlatNetlist;
use lohuwika_spice::parts::PartLibrary;

use super::{coded, Parameter};
use crate::{add_pin_currents, cores, csv, parts_cmd, RunOutcome};

/// A probe and what was measured there.
pub(super) struct Target {
    pub probe: String,
    pub column: Column,
    pub weight: f64,
}

/// A target ready for the comparison.
pub(super) struct Curve {
    pub target: Target,
    /// Unit of the values.
    pub unit: String,
    /// Measured values in `unit`.
    pub values: Vec<f64>,
    /// Their root mean square, not below 1e-12.
    pub size: f64,
}

/// How well a target fits.
pub(super) struct Quality {
    pub rmse: f64,
    pub nrmse: f64,
    /// `None`: the measured values are all the same.
    pub r2: Option<f64>,
}

pub(super) struct Model<'a> {
    pub flat: &'a FlatNetlist,
    library: &'a PartLibrary,
    params: &'a [Parameter],
    pub time: Vec<f64>,
    pub curves: Vec<Curve>,
    /// Plan of the solver, the same for all runs.
    plans: Arc<Plans>,
    /// What does not follow the temperature (LoHuWiKa#218).
    pub notices: Vec<Diagnostic>,
}

/// The messages of an import or a run that failed, in one line.
fn reason(failed: RunOutcome) -> String {
    let line = |(code, text): (String, String)| format!("{code}: {text}");
    let lines: Vec<String> = failed.errors.into_iter().map(line).collect();
    lines.join("; ")
}

fn at_start(text: &str) -> String {
    coded(
        "E0297",
        &format!("simulation failed at start values: {text}"),
    )
}

/// Unit of the values of `probe`; `None`: an inner net or element of a part can stand for any
/// quantity.
fn unit_of<'s>(probe: &str, simulation: &'s Simulation) -> Option<&'s str> {
    let signal = simulation.parts.as_ref();
    if let Some(unit) = signal.and_then(|p| p.signal_unit(probe)) {
        return Some(unit);
    }
    let inner = probe.contains('.');
    match probe.as_bytes().first() {
        _ if inner => None,
        Some(b'v') => Some("V"),
        _ => Some("A"),
    }
}

/// Columns of the probes in a solver row, `0` is the time.
fn columns(simulation: &Simulation, probes: &[String]) -> Result<Vec<usize>, String> {
    let (names, from) = simulation.shown_columns();
    let head = csv::header(&names.nodes, &names.currents).to_ascii_lowercase();
    let head: Vec<&str> = head.trim_end().split(',').collect();
    let find = |p: &String| {
        let at = head.iter().skip(1).position(|h| h == p);
        at.and_then(|k| from.get(k + 1).copied())
            .ok_or_else(|| p.clone())
    };
    probes.iter().map(find).collect()
}

/// The value of the solver column `column` in `s`.
fn value(s: &Sample, column: usize) -> f64 {
    let nodes = s.volts.len();
    let v = if column < nodes {
        s.volts.get(column)
    } else {
        s.amps.get(column - nodes)
    };
    v.copied().unwrap_or(f64::NAN)
}

/// Straight lines between the samples at the times `time`, a row per column.
fn interpolate(samples: &[Sample], columns: &[usize], time: &[f64]) -> Vec<Vec<f64>> {
    let mut out = vec![Vec::with_capacity(time.len()); columns.len()];
    let mut k = 0;
    for &t in time {
        while k + 1 < samples.len() && samples[k + 1].time < t {
            k += 1;
        }
        let (a, b) = (&samples[k], samples.get(k + 1).unwrap_or(&samples[k]));
        let part = if b.time > a.time {
            ((t - a.time) / (b.time - a.time)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        for (row, &c) in out.iter_mut().zip(columns) {
            let (x, y) = (value(a, c), value(b, c));
            row.push(x + part * (y - x));
        }
    }
    out
}

impl<'a> Model<'a> {
    /// The model with checked probes, units and times.
    pub(super) fn new(
        flat: &'a FlatNetlist,
        library: &'a PartLibrary,
        params: &'a [Parameter],
        time: Vec<f64>,
        targets: Vec<Target>,
    ) -> Result<Self, String> {
        let mut model = Self {
            flat,
            library,
            params,
            time,
            curves: Vec::new(),
            plans: Arc::default(),
            notices: Vec::new(),
        };
        let start: Vec<f64> = params.iter().map(|p| p.range.start).collect();
        let mut simulation = model.build(&start).map_err(|e| at_start(&e))?;
        model.notices.clone_from(&simulation.temperature_notices);
        if !simulation.transient {
            return Err(at_start("the netlist has no .tran analysis"));
        }
        for t in targets {
            let probe = t.probe.to_ascii_lowercase();
            let known = add_pin_currents(
                &mut simulation,
                std::slice::from_ref(&probe),
                &mut Vec::new(),
            )
            .is_ok()
                && columns(&simulation, std::slice::from_ref(&probe)).is_ok();
            if !known {
                let text = format!("probe '{}' not found", t.probe);
                return Err(coded("E0292", &text));
            }
            let own = t.column.si_unit();
            let unit = unit_of(&probe, &simulation).unwrap_or(own).to_owned();
            let Some(values) = t.column.in_unit(&unit) else {
                let text = format!(
                    "measurement column '{}' in {} does not fit probe '{}' in {unit}",
                    t.column.name, t.column.unit, t.probe
                );
                return Err(coded("E0301", &text));
            };
            let square: f64 = values.iter().map(|v| v * v).sum();
            model.curves.push(Curve {
                size: (square / values.len() as f64).sqrt().max(1e-12),
                target: t,
                unit,
                values,
            });
        }
        let stop = simulation.settings.stop;
        let last = model.time.last().copied().unwrap_or(0.0);
        let outside = model.time.iter().find(|&&t| t < 0.0);
        let outside = outside.or((last > stop * (1.0 + 1e-9)).then_some(&last));
        if let Some(t) = outside {
            let text = format!(
                "measurement at {} s, the simulation runs from 0 to {} s",
                csv::format_g10(*t),
                csv::format_g10(stop)
            );
            return Err(coded("E0300", &text));
        }
        Ok(model)
    }

    /// The simulation with these parameter values.
    fn build(&self, values: &[f64]) -> Result<Simulation, String> {
        let mut flat = self.flat.clone();
        for (p, &v) in self.params.iter().zip(values) {
            self.library
                .set_parameter(&mut flat.parts[p.card], &p.name, v);
        }
        let opt = ImportOptions::default();
        parts_cmd::from_flat(&flat, self.library, &opt, &mut Vec::new()).map_err(reason)
    }

    /// Simulated curves at the times of the measurement; `warnings` gets those of the run.
    fn simulate(
        &self,
        values: &[f64],
        warnings: &mut Vec<String>,
    ) -> Result<Vec<Vec<f64>>, String> {
        let mut simulation = self.build(values)?;
        let probes: Vec<String> = self
            .curves
            .iter()
            .map(|c| c.target.probe.to_ascii_lowercase())
            .collect();
        add_pin_currents(&mut simulation, &probes, &mut Vec::new()).map_err(reason)?;
        let place = |d: &Diagnostic| {
            let text = d.format_with("");
            text.replacen(": : ", ": ", 1)
        };
        warnings.extend(simulation.warnings.iter().map(place));
        // Several runs go at once, one core each.
        simulation.settings.threads = 1;
        simulation.settings.plans = Some(Arc::clone(&self.plans));
        let mut text = String::new();
        let ran = simulation
            .circuit
            .run_with_warning(&simulation.settings, &mut text);
        warnings.extend(text.lines().map(str::to_owned));
        let ran = ran.map_err(|e| e.message().to_owned())?;
        if ran.samples.is_empty() {
            return Err("no rows".to_owned());
        }
        let columns = columns(&simulation, &probes).map_err(|p| format!("no probe '{p}'"))?;
        Ok(interpolate(&ran.samples, &columns, &self.time))
    }

    /// `sqrt(weight) * (simulated - measured) / size`, one curve after the other.
    fn residual(&self, values: &[f64]) -> Residuals {
        let simulated = self.simulate(values, &mut Vec::new())?;
        let curves = self.curves.iter().zip(&simulated);
        Ok(curves
            .flat_map(|(c, s)| {
                let scale = c.target.weight.sqrt() / c.size;
                s.iter().zip(&c.values).map(move |(s, m)| (s - m) * scale)
            })
            .collect())
    }

    /// The residuals of all points, on all allowed cores.
    pub(super) fn residuals(&self, points: &[Vec<f64>]) -> Vec<Residuals> {
        let jobs = cores::allowed_cores().min(points.len());
        if jobs <= 1 {
            return points.iter().map(|p| self.residual(p)).collect();
        }
        let next = AtomicUsize::new(0);
        let done: Vec<Mutex<Residuals>> = points
            .iter()
            .map(|_| Mutex::new(Err("the run ended early".to_owned())))
            .collect();
        std::thread::scope(|scope| {
            for _ in 0..jobs {
                scope.spawn(|| loop {
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    let Some(point) = points.get(k) else { break };
                    let r = self.residual(point);
                    if let Ok(mut place) = done[k].lock() {
                        *place = r;
                    }
                });
            }
        });
        let result = |m: Mutex<Residuals>| {
            m.into_inner()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        done.into_iter().map(result).collect()
    }

    /// Warnings of the run with the fitted values.
    pub(super) fn warnings(&self, values: &[f64]) -> Vec<String> {
        let mut warnings = Vec::new();
        let _ = self.simulate(values, &mut warnings);
        warnings
    }

    pub(super) fn quality(&self, residuals: &[f64]) -> Vec<Quality> {
        let n = self.time.len();
        let curves = self.curves.iter().zip(residuals.chunks(n));
        curves
            .map(|(c, r)| {
                let scale = c.size / c.target.weight.sqrt();
                let sum: f64 = r.iter().map(|r| (r * scale) * (r * scale)).sum();
                let mean = c.values.iter().sum::<f64>() / n as f64;
                let spread: f64 = c.values.iter().map(|v| (v - mean) * (v - mean)).sum();
                let rmse = (sum / n as f64).sqrt();
                Quality {
                    rmse,
                    nrmse: rmse / c.size,
                    r2: (spread > 0.0).then(|| 1.0 - sum / spread),
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_lines_between_samples() {
        let sample = |time: f64, v: f64, i: f64| Sample {
            time,
            volts: vec![0.0, v],
            amps: vec![i],
        };
        // The voltage jumps at 1 s.
        let samples = [
            sample(0.0, 0.0, 1.0),
            sample(1.0, 2.0, 1.0),
            sample(1.0, 4.0, 1.0),
            sample(3.0, 8.0, 5.0),
        ];
        let got = interpolate(&samples, &[1, 2], &[0.0, 0.25, 2.0, 3.0]);
        assert_eq!(got, [[0.0, 0.5, 6.0, 8.0], [1.0, 1.0, 3.0, 5.0]]);
    }

    #[test]
    fn times_outside_the_run_hold_the_end_values() {
        let sample = |time: f64, v: f64| Sample {
            time,
            volts: vec![0.0, v],
            amps: Vec::new(),
        };
        let samples = [sample(1.0, 2.0), sample(2.0, 4.0)];
        assert_eq!(
            interpolate(&samples, &[1], &[0.0, 9.0]),
            [[2.0, 4.0]],
            "no extrapolation"
        );
        assert_eq!(
            interpolate(&samples[..1], &[1], &[0.0, 1.0, 5.0]),
            [[2.0, 2.0, 2.0]],
            "one sample"
        );
    }

    #[test]
    fn a_column_past_the_solver_row_is_no_number() {
        let s = Sample {
            time: 0.0,
            volts: vec![0.0, 1.0],
            amps: vec![3.0],
        };
        assert_eq!(value(&s, 2), 3.0);
        assert!(value(&s, 3).is_nan());
    }
}
