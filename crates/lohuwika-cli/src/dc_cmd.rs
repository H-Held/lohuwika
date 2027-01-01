// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! DC sweep of `lohuwika run` (`.dc`, LoHuWiKa#064). Format: `docs/api/dc-sweep.md`.

use std::fs::File;
use std::io::{BufWriter, Write};

use lohuwika_core::sim::circuit::{Sample, SimResult, SweepPoint};
use lohuwika_core::Error;
use lohuwika_spice::import::{DcAxis, DcSweep, DcTarget, ImportOptions, Simulation};
use lohuwika_spice::netlist::{collect_definitions, Deck};
use lohuwika_spice::parts::{DriveClamp, LimitCheck, LimitViolation, PartLibrary, PartLimit};

use crate::csv::{push_g10, write_g10};
use crate::ratings_cmd::{self, Ratings};
use crate::record_cmd::{Choice, Kept};
use crate::{boards, measure_cmd, parts_cmd, report, RunOutcome};

/// Code of a point that did not converge.
const NOT_CONVERGED: &str = "E1041";

/// What a sweep needs besides the simulation.
pub(crate) struct Sweep<'a> {
    pub netlist: &'a str,
    pub libraries: &'a [String],
    pub opt: &'a ImportOptions,
    /// `--save` and `--report-signals`.
    pub save: &'a [String],
    pub shown: &'a [String],
    pub choice: Choice,
    pub ratings: Ratings,
    /// `-o`; empty: standard output.
    pub output: &'a str,
}

/// The netlist of a parameter or temperature sweep, built again for every value.
struct Rebuild<'a> {
    run: &'a Sweep<'a>,
    deck: Deck,
    library: Option<PartLibrary>,
}

impl<'a> Rebuild<'a> {
    fn new(run: &'a Sweep<'a>, dc: &DcSweep, err: &mut dyn Write) -> Result<Self, RunOutcome> {
        let deck = boards::read(run.netlist);
        let defs = collect_definitions(&deck, &mut Vec::new());
        let known = &defs.scopes[0].params;
        let unknown = |a: &&DcAxis| {
            a.target == DcTarget::Param && !known.iter().any(|(name, _)| *name == a.name)
        };
        if let Some(a) = dc.axes.iter().find(unknown) {
            let text = format!(".dc: unknown parameter '{}'", a.name);
            let _ = writeln!(err, "{}:{}: error E1043: {text}", dc.loc.file, dc.loc.line);
            return Err(RunOutcome::error("E1043", text));
        }
        let library = if run.libraries.is_empty() {
            None
        } else {
            Some(parts_cmd::load(run.libraries, err)?)
        };
        Ok(Self { run, deck, library })
    }

    fn build(
        &self,
        dc: &DcSweep,
        point: &[f64],
        err: &mut dyn Write,
    ) -> Result<Simulation, RunOutcome> {
        let values: Vec<(String, f64)> = dc
            .axes
            .iter()
            .zip(point)
            .filter(|(a, _)| a.target == DcTarget::Param)
            .map(|(a, v)| (a.name.clone(), *v))
            .collect();
        let temperature = dc.axes.iter().zip(point);
        let temperature = temperature.filter(|(a, _)| a.target == DcTarget::Temp);
        let mut opt = *self.run.opt;
        opt.temperature = temperature.map(|(_, v)| *v).next().or(opt.temperature);
        let flat = opt.flatten(&self.deck, self.library.is_some(), &values);
        let mut simulation = crate::import(&flat, self.library.as_ref(), &opt, err)?;
        for signals in [self.run.save, self.run.shown] {
            crate::add_pin_currents(&mut simulation, signals, err)?;
        }
        Ok(simulation)
    }
}

/// The value of `point` as text: `0.5`, with two axes `0.5, 1`.
fn text_of(point: &[f64]) -> String {
    let mut text = String::new();
    for v in point {
        if !text.is_empty() {
            text.push_str(", ");
        }
        push_g10(&mut text, *v);
    }
    text
}

/// Why a sweep stopped before its end.
struct Stopped {
    outcome: RunOutcome,
    /// Its lines on standard error. They come after the ones of the points before (LoHuWiKa#285).
    text: Vec<u8>,
}

/// Points that converged, and why the sweep stopped before its end.
struct Solved {
    points: Vec<Vec<f64>>,
    samples: Vec<Sample>,
    /// Curves used outside of their data, each side on its own: the value furthest outside, the
    /// first point.
    outside: Vec<(LimitViolation, String)>,
    /// Clamped drives with the number of points (LoHuWiKa#012).
    clamped: Vec<(DriveClamp, usize)>,
    failed: Option<Stopped>,
}

impl Solved {
    /// Count the drives that are clamped at one point; a sweep has the values at 0 s.
    fn clamps(&mut self, all: &[DriveClamp]) {
        for c in all.iter().filter(|c| c.clamps_at(0.0)) {
            let same = |o: &&mut (DriveClamp, usize)| {
                (&o.0.instance, &o.0.drive) == (&c.instance, &c.drive)
            };
            match self.clamped.iter_mut().find(same) {
                Some((_, n)) => *n += 1,
                None => self.clamped.push((c.clone(), 1)),
            }
        }
    }

    fn stopped(mut self, outcome: RunOutcome, text: Vec<u8>) -> Self {
        self.failed = Some(Stopped { outcome, text });
        self
    }

    /// Add the violations `found` at one point.
    fn leaves(&mut self, found: Vec<LimitViolation>, place: impl Fn() -> String) {
        for v in found {
            let same =
                |o: &&mut (LimitViolation, String)| same_limit(&o.0, &v) && o.0.below == v.below;
            match self.outside.iter_mut().find(same) {
                Some((worst, _)) => {
                    if far(&v) > far(worst) {
                        *worst = v;
                    }
                }
                None => self.outside.push((v, place())),
            }
        }
    }
}

fn same_limit(a: &LimitViolation, b: &LimitViolation) -> bool {
    (&a.instance, &a.name) == (&b.instance, &b.name)
}

/// Distance of the worst value from its limit; infinite when one of them is not a number.
fn far(v: &LimitViolation) -> f64 {
    let distance = (v.worst - v.limit).abs();
    if distance.is_nan() {
        f64::INFINITY
    } else {
        distance
    }
}

/// A new value of the axis needs a new circuit.
fn builds(a: &DcAxis) -> bool {
    matches!(a.target, DcTarget::Param | DcTarget::Temp)
}

/// One entry per limit: the side with the value furthest outside and the first point there
/// (LoHuWiKa#277).
fn one_side(outside: Vec<(LimitViolation, String)>) -> Vec<(LimitViolation, String)> {
    let mut out: Vec<(LimitViolation, String)> = Vec::new();
    for o in outside {
        match out.iter_mut().find(|kept| same_limit(&kept.0, &o.0)) {
            Some(kept) => {
                if far(&o.0) > far(&kept.0) {
                    *kept = o;
                }
            }
            None => out.push(o),
        }
    }
    out
}

/// The point as `v1 = 5`, with two axes `v1 = 5, rv = 1000`.
fn place_of(dc: &DcSweep, point: &[f64]) -> String {
    let one = |(name, v): (String, &f64)| format!("{name} = {}", text_of(&[*v]));
    let all: Vec<String> = dc.columns().into_iter().zip(point).map(one).collect();
    all.join(", ")
}

fn solve(run: &Sweep, simulation: &mut Simulation, dc: &DcSweep, err: &mut dyn Write) -> Solved {
    let mut done = Solved {
        points: Vec::new(),
        samples: Vec::new(),
        outside: Vec::new(),
        clamped: Vec::new(),
        failed: None,
    };
    let ranges = |s: &Simulation| -> Vec<PartLimit> {
        let checked = s.limits.iter().filter(|_| run.ratings != Ratings::Off);
        checked.filter(|l| l.is_curve_range()).cloned().collect()
    };
    let mut curves = ranges(simulation);
    let mut text = Vec::new();
    let rebuild = if dc.axes.iter().any(builds) {
        match Rebuild::new(run, dc, &mut text) {
            Ok(r) => Some(r),
            Err(failed) => return done.stopped(failed, text),
        }
    } else {
        None
    };
    let names = |s: &Simulation| (s.circuit.node_names().to_vec(), s.circuit.current_names());
    let columns = rebuild.is_some().then(|| names(simulation));
    let mut before: Option<Vec<f64>> = None;
    let mut last: Option<SweepPoint> = None;
    for point in dc.points() {
        // Only a new parameter value or temperature needs a new circuit.
        let changed = dc
            .axes
            .iter()
            .enumerate()
            .any(|(k, a)| builds(a) && before.as_ref().map_or(true, |b| b[k] != point[k]));
        if let Some(r) = rebuild.as_ref().filter(|_| changed) {
            let built = match r.build(dc, &point, &mut text) {
                Ok(s) => s,
                Err(failed) => return done.stopped(failed, text),
            };
            if columns.as_ref() != Some(&names(&built)) {
                let why = format!(
                    ".dc: the circuit has other nets at {} than in the netlist",
                    text_of(&point)
                );
                let _ = writeln!(text, "{}:{}: error: {why}", dc.loc.file, dc.loc.line);
                return done.stopped(RunOutcome::error(report::INPUT, why), text);
            }
            // Warnings of a circuit that could be built.
            let _ = err.write_all(&text);
            text.clear();
            *simulation = built;
            curves = ranges(simulation);
        }
        let mut solved = Ok(());
        for (a, v) in dc.axes.iter().zip(&point) {
            if let DcTarget::Source(device) = a.target {
                solved = solved.and_then(|()| simulation.circuit.set_source(device, *v));
            }
        }
        let next = solved.and_then(|()| {
            simulation
                .circuit
                .sweep_point(&simulation.settings, last.as_ref())
        });
        match next {
            Ok(p) => {
                if !curves.is_empty() {
                    let mut check = LimitCheck::new(&curves, &simulation.circuit);
                    check.sweep_point(&p.sample);
                    done.leaves(check.finish(), || place_of(dc, &point));
                }
                done.clamps(&simulation.clamps);
                done.samples.push(p.sample.clone());
                done.points.push(point.clone());
                last = Some(p);
            }
            Err(Error::Solver(why)) => {
                let why = format!(".dc point {} did not converge ({why})", text_of(&point));
                let _ = writeln!(text, "{}: error {NOT_CONVERGED}: {why}", run.netlist);
                return done.stopped(RunOutcome::error(NOT_CONVERGED, why), text);
            }
            Err(e) => {
                let failed = crate::simulation_failed(&mut text, run.netlist, &e);
                return done.stopped(failed, text);
            }
        }
        before = Some(point);
    }
    done
}

/// CSV: the swept values, then the chosen columns.
fn write_rows(
    dc: &DcSweep,
    points: &[Vec<f64>],
    result: &SimResult,
    kept: &Kept,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let names = dc.columns();
    let names = names.iter().map(String::as_str);
    let head = kept.head.iter().skip(1).map(String::as_str);
    let head: Vec<&str> = names.chain(head).collect();
    writeln!(out, "{}", head.join(","))?;
    let volts = result.nodes.len();
    let mut row = Vec::new();
    for (point, s) in points.iter().zip(&result.samples) {
        row.clear();
        // Column 0 is the time, then the nets without ground, then the currents.
        let columns = kept.shown.iter().filter(|&&k| k > 0).map(|&k| {
            if k < volts {
                s.volts[k]
            } else {
                s.amps[k - volts]
            }
        });
        for v in point.iter().copied().chain(columns) {
            if !row.is_empty() {
                row.push(b',');
            }
            write_g10(&mut row, v);
        }
        row.push(b'\n');
        out.write_all(&row)?;
    }
    out.flush()
}

/// Run the sweep `dc`: CSV of all points that converged, then the measurements.
pub(crate) fn run(
    run: &Sweep,
    simulation: &mut Simulation,
    dc: &DcSweep,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> RunOutcome {
    let kept = match run.choice.kept(simulation, run.save, None) {
        Ok(k) => k,
        Err((code, text)) => {
            let _ = writeln!(err, "{text}");
            return RunOutcome::error(&code, text);
        }
    };
    // The bounds of `.check` as in the netlist: the sweep of a parameter builds the simulation
    // again (LoHuWiKa#262).
    let measures = simulation.measures.clone();
    let done = solve(run, simulation, dc, err);
    let clamped = done.clamped.iter().map(|(c, n)| c.text(*n));
    ratings_cmd::clamp_lines(&clamped.collect::<Vec<_>>(), err);
    let outside = one_side(done.outside);
    let failed = done.failed.map(|Stopped { mut outcome, text }| {
        let mut errors = Vec::new();
        let ratings = run.ratings;
        outcome.code = ratings.conclude_sweep(&outside, outcome.code, &mut errors, err);
        let _ = err.write_all(&text);
        errors.append(&mut outcome.errors);
        outcome.errors = errors;
        outcome
    });
    if done.points.is_empty() {
        if let Some(failed) = failed {
            return failed;
        }
    }
    let mut result = SimResult {
        nodes: simulation.circuit.node_names().to_vec(),
        currents: simulation.circuit.current_names(),
        samples: done.samples,
        ..SimResult::default()
    };
    if run.choice.record != crate::record_cmd::Record::None {
        let shown = simulation.shown(&result);
        let written = if run.output.is_empty() {
            // Like the transient, a failing standard output is not checked.
            let _ = write_rows(dc, &done.points, &shown, &kept, out);
            Ok(())
        } else {
            File::create(run.output)
                .and_then(|f| write_rows(dc, &done.points, &shown, &kept, &mut BufWriter::new(f)))
        };
        if written.is_err() {
            return crate::cannot_write(err, run.output);
        }
    }
    if let Some(failed) = failed {
        return failed;
    }
    // The measurements read the curve along the rising axis.
    for (s, p) in result.samples.iter_mut().zip(&done.points) {
        s.time = p[0];
    }
    if done.points.first() > done.points.last() {
        result.samples.reverse();
    }
    let (code, mut outcomes) = measure_cmd::report(&measures, &result, err);
    for o in &mut outcomes {
        // The place is no time.
        o.time = None;
    }
    let mut errors = measure_cmd::errors(code, &outcomes);
    let code = run.ratings.conclude_sweep(&outside, code, &mut errors, err);
    RunOutcome {
        code,
        errors,
        outcomes,
        power: Vec::new(),
        limits: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn violation(worst: f64, limit: f64, below: bool) -> LimitViolation {
        LimitViolation {
            instance: "x1".into(),
            part: "p".into(),
            effect: "damage".into(),
            name: "curve 'c'".into(),
            unit: "V".into(),
            worst,
            worst_at: 0.0,
            limit,
            below,
            first: 0.0,
            outside: 0.0,
            message: None,
        }
    }

    /// The line of the sweep over `found`, one violation per point: its value and point.
    fn told(found: &[LimitViolation]) -> (f64, String) {
        let mut all = Solved {
            points: Vec::new(),
            samples: Vec::new(),
            outside: Vec::new(),
            clamped: Vec::new(),
            failed: None,
        };
        for (k, v) in found.iter().enumerate() {
            all.leaves(vec![v.clone()], || format!("point {k}"));
        }
        let mut one = one_side(all.outside);
        assert_eq!(one.len(), 1);
        let (v, place) = one.swap_remove(0);
        (v.worst, place)
    }

    /// LoHuWiKa#355: a value that is not a number counts more than any number, wherever it is in
    /// the sweep. No run gets there: the solver refuses such a point first.
    #[test]
    fn a_value_without_a_number_is_the_worst_of_a_sweep() {
        let above = |v: f64| violation(v, 4.0, false);
        let below = |v: f64| violation(v, 0.0, true);
        let none = f64::NAN;
        // On one side the first point there keeps its place.
        let (v, place) = told(&[above(5.0), above(none), above(9.0)]);
        assert!(v.is_nan() && place == "point 0", "{v} {place}");
        let (v, place) = told(&[above(none), above(9.0)]);
        assert!(v.is_nan() && place == "point 0", "{v} {place}");
        // On the other side it decides the side.
        let (v, place) = told(&[below(-90.0), above(none)]);
        assert!(v.is_nan() && place == "point 1", "{v} {place}");
        let (v, place) = told(&[above(none), below(-90.0)]);
        assert!(v.is_nan() && place == "point 0", "{v} {place}");
        // Numbers only: the one furthest outside.
        assert_eq!(told(&[above(5.0), above(9.0)]), (9.0, "point 0".to_owned()));
        assert_eq!(
            told(&[above(5.0), below(-3.0)]),
            (-3.0, "point 1".to_owned())
        );
    }

    #[test]
    fn a_point_lists_the_values_of_both_axes() {
        assert_eq!(text_of(&[0.5]), "0.5");
        assert_eq!(text_of(&[0.5, -1e-6]), "0.5, -1e-06");
        assert_eq!(text_of(&[]), "");
    }
}
