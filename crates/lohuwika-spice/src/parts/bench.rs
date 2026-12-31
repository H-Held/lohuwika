// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Reference tests of parts (library/SPEC.md section 14): every `[[tests]]` entry becomes a
//! small circuit with one instance of the part, built by the same expansion as netlist
//! cards; the probes are compared with the expected values.
//!
//! ```
//! use lohuwika_spice::parts::bench::{run_tests, Outcome};
//! use lohuwika_spice::parts::PartLibrary;
//! let library = PartLibrary::load(&[concat!(env!("CARGO_MANIFEST_DIR"), "/../../library")]).unwrap();
//! let results = run_tests(&library, Some("generic_resistor"));
//! assert!(!results.is_empty() && results.iter().all(|r| r.outcome == Outcome::Pass));
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use lohuwika_core::sim::circuit::{Circuit, OpOutcome, Settings, WavePoint, Waveform};
use lohuwika_libformat::csv::load_csv;
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::measurement::{self, is_measurement, Axis};
use lohuwika_libformat::part::def::{
    AnalysisDef, ElementKind, ExpectDef, ExpectedDef, NodeList, PartDef, RawValue, StimulusWave,
    TestDef,
};
use lohuwika_libformat::util::{fmt_g, read_text};

use super::build::{join, Builder};
use super::expand::{at, currents_used, curves, Call, Expander, Item, ItemKind};
use super::expr::{self, Current, Scope};
use super::instance::{is_part, Given};
use super::library::{PartError, PartFile, PartLibrary, Place};
use super::limits::{LimitCheck, PartLimit};
use super::stimulus::Stimulus;
use crate::expr::{compile, evaluate, CompileOptions, ControlKind, Tape};
use crate::import::{step_control, NetGraph};
use crate::netlist::SourceLoc;

/// Instance name of the part in its bench.
const DUT: &str = "dut";
/// Resistance to ground that gives an open part of the bench a potential.
const OPEN_OHMS: f64 = 1e12;
/// Largest number of steps of a `dc` sweep. The check in lohuwika-libformat (`part/bench.rs`) has the
/// same limit; the test at the end of this file compares both.
const MAX_SWEEP: f64 = 100_000.0;

/// Outcome of one reference test or part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Every expectation holds.
    Pass,
    /// The part is not simulated yet.
    Skip {
        /// What is missing.
        what: &'static str,
        /// Ticket that adds it.
        ticket: &'static str,
    },
    /// The part has no `[[tests]]`.
    NoTests,
    /// What is wrong: expectations not met, or errors of the part.
    Fail(Vec<PartError>),
}

/// Result line of one test; `test` is empty when the part itself is skipped or broken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    /// Part id.
    pub part: String,
    /// Test name.
    pub test: String,
    /// Outcome.
    pub outcome: Outcome,
}

/// Run the reference tests of part `only` or of all parts, sorted by part id. An unknown
/// part gives an empty list.
#[must_use]
pub fn run_tests(library: &PartLibrary, only: Option<&str>) -> Vec<TestResult> {
    library
        .files()
        .iter()
        .filter(|f| only.map_or(true, |id| f.id == id))
        .flat_map(|f| part_tests(library, f))
        .collect()
}

fn part_tests(library: &PartLibrary, file: &PartFile) -> Vec<TestResult> {
    let line = |test: &str, outcome| TestResult {
        part: file.id.clone(),
        test: test.to_owned(),
        outcome,
    };
    let Some(def) = &file.def else {
        return vec![line("", Outcome::Fail(file.errors.clone()))];
    };
    if def.tests.is_empty() {
        return vec![line("", Outcome::NoTests)];
    }
    let run = |t: &TestDef| {
        let errors = Bench::new(library, def, t).run();
        if errors.is_empty() {
            Outcome::Pass
        } else {
            Outcome::Fail(errors)
        }
    };
    def.tests.iter().map(|t| line(&t.name, run(t))).collect()
}

/// Number of steps of a `dc` sweep, or why it cannot run.
fn sweep_steps(from: f64, to: f64, step: f64) -> Result<usize, String> {
    let steps = (to - from) / step;
    if !(0.0..=MAX_SWEEP).contains(&steps) {
        return Err(format!(
            "sweep from {} to {} with step {} has no points or more than {MAX_SWEEP}",
            fmt_g(from),
            fmt_g(to),
            fmt_g(step)
        ));
    }
    // The range check above keeps this in range; 1e-9 catches 0.1 + 0.2 steps.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let n = (steps + 1e-9).floor() as usize;
    Ok(n)
}

/// Values over the analysis axis (time, sweep value, or one point).
struct Curve {
    x: Vec<f64>,
    y: Vec<f64>,
}

impl Curve {
    /// Linear interpolation at `x`; `None` outside of the axis.
    fn at(&self, x: f64) -> Option<f64> {
        let (first, last) = (*self.x.first()?, *self.x.last()?);
        // A falling sweep is searched with both signs turned.
        let sign = if last < first { -1.0 } else { 1.0 };
        // Rounding of the last step must not push an end point out of the range.
        let slack = 1e-9 * (last - first).abs();
        if sign * x < sign * first - slack || sign * x > sign * last + slack {
            return None;
        }
        let k = self.x.partition_point(|v| sign * v < sign * x);
        if k == 0 {
            return self.y.first().copied();
        }
        let Some(&right) = self.x.get(k) else {
            return self.y.last().copied();
        };
        let left = self.x[k - 1];
        let f = if right == left {
            1.0
        } else {
            (x - left) / (right - left)
        };
        Some(self.y[k - 1] + f * (self.y[k] - self.y[k - 1]))
    }
}

/// Probe compiled to a tape with the result columns of its controls.
struct Probe {
    tape: Tape,
    columns: Vec<Column>,
}

enum Column {
    Node(String),
    Current(String),
    Time,
}

/// Axis and values of `column` in the reference file `path`: a measurement in the unit of the
/// probe (LoHuWiKa#012) with `axis` first, or a data file.
fn reference(
    path: &Path,
    column: &str,
    unit: Option<&str>,
    axis: Axis<'_>,
) -> Option<(Vec<f64>, Vec<f64>)> {
    let text = read_text(path)?;
    if is_measurement(&text) {
        let m = measurement::parse_axis(&text, "", axis).ok()?;
        let values = m.column(column)?.in_unit(unit?)?;
        return Some((m.time, values));
    }
    let file = path.to_string_lossy();
    let table = load_csv(&file, &file, &mut Diagnostics::new());
    let data = table.columns.get(table.column_index(column)?)?;
    table.ok.then(|| (table.columns[0].clone(), data.clone()))
}

struct Bench<'a> {
    library: &'a PartLibrary,
    def: &'a PartDef,
    test: &'a TestDef,
    scope: Scope,
    place: Place,
}

impl<'a> Bench<'a> {
    fn new(library: &'a PartLibrary, def: &'a PartDef, test: &'a TestDef) -> Self {
        Self {
            library,
            def,
            test,
            scope: scope(def, test),
            place: at(def, test.pos),
        }
    }

    /// First column of a measurement for this test; the check of the part has the message.
    fn axis(&self) -> Axis<'static> {
        let AnalysisDef::Dc { stimulus, .. } = &self.test.analysis else {
            return Axis::Time;
        };
        let mut stimuli = self.test.stimuli.iter();
        let current = stimuli.any(|s| s.name == *stimulus && !s.voltage);
        Axis::Sweep(if current { "A" } else { "V" })
    }

    /// Errors of the test, empty when it passes.
    fn run(&self) -> Vec<PartError> {
        let mut errors = Vec::new();
        let mut probes = Vec::new();
        for e in &self.test.expects {
            match self.probe(e) {
                Ok(p) => probes.push((e, p)),
                Err(err) => errors.push(err),
            }
        }
        if !errors.is_empty() {
            return errors;
        }
        match self.simulate(&probes) {
            Err(e) => e,
            Ok(curves) => probes
                .iter()
                .zip(&curves)
                .filter_map(|((e, _), c)| self.compare(e, c).err())
                .collect(),
        }
    }

    /// Error of the whole test.
    fn broken(&self, why: &str) -> Vec<PartError> {
        let text = format!("part {} test {}: {why}", self.def.id, self.test.name);
        vec![PartError::new("E0206", &self.place, text)]
    }

    fn probe(&self, e: &ExpectDef) -> Result<Probe, PartError> {
        let fail = |why: &str| {
            let text = format!(
                "part {} test {} probe {}: {why}",
                self.def.id, self.test.name, e.probe
            );
            PartError::new("E0205", &at(self.def, e.pos), text)
        };
        let tree = expr::parse(&e.probe, &self.scope).map_err(|why| fail(&why))?;
        let tape = compile(&tree, &CompileOptions::default()).map_err(|why| fail(why.message()))?;
        let columns = tape
            .controls
            .iter()
            .map(|c| match c.kind {
                ControlKind::Node => Column::Node(c.name.clone()),
                ControlKind::Current => Column::Current(c.name.clone()),
                ControlKind::Time => Column::Time,
            })
            .collect();
        Ok(Probe { tape, columns })
    }

    /// One curve per probe.
    fn simulate(&self, probes: &[(&ExpectDef, Probe)]) -> Result<Vec<Curve>, Vec<PartError>> {
        let mut x = Vec::new();
        let mut y = vec![Vec::new(); probes.len()];
        match &self.test.analysis {
            AnalysisDef::Op => {
                x.push(0.0);
                self.point(None, probes, &mut y)?;
            }
            AnalysisDef::Dc {
                stimulus,
                from,
                to,
                step,
            } => {
                let n = sweep_steps(*from, *to, *step).map_err(|why| self.broken(&why))?;
                for k in 0..=n {
                    let v = from + k as f64 * step;
                    x.push(v);
                    self.point(Some((stimulus, v)), probes, &mut y)?;
                }
            }
            AnalysisDef::Tran { stop, step } => {
                let (circuit, ranges) = self.circuit(None, probes)?;
                let mut check = LimitCheck::new(&ranges, &circuit);
                let mut s = Settings {
                    stop: *stop,
                    max_step: step.unwrap_or(stop / 50.0),
                    operating_point: true,
                    ..Settings::default()
                };
                step_control(&mut s, true);
                let r = circuit
                    .run(&s)
                    .map_err(|e| self.broken(&format!("simulation failed: {}", e.message())))?;
                if !r.warning.is_empty() {
                    return Err(self.broken(&format!("simulation failed: {}", r.warning)));
                }
                let volts = names(&r.nodes);
                let amps = names(&r.currents);
                for sample in &r.samples {
                    x.push(sample.time);
                    if !ranges.is_empty() {
                        let mut row = vec![sample.time];
                        row.extend(sample.volts.iter().skip(1).chain(&sample.amps));
                        check.row(&row);
                    }
                    let node = |n: &str| volts.get(circuit.canonical(n)).map(|&k| sample.volts[k]);
                    let amp = |n: &str| amps.get(n).map(|&k| sample.amps[k]);
                    for ((_, p), y) in probes.iter().zip(&mut y) {
                        y.push(value(p, node, amp, sample.time));
                    }
                }
                self.in_range(check)?;
            }
        }
        Ok(y.into_iter().map(|y| Curve { x: x.clone(), y }).collect())
    }

    /// Operating point with the stimulus `sweep` set to a value; one more value per probe.
    fn point(
        &self,
        sweep: Option<(&str, f64)>,
        probes: &[(&ExpectDef, Probe)],
        y: &mut [Vec<f64>],
    ) -> Result<(), Vec<PartError>> {
        let (circuit, ranges) = self.circuit(sweep, probes)?;
        let mut s = Settings::default();
        step_control(&mut s, true);
        let op = match circuit.operating_point(&s) {
            Ok(OpOutcome::Converged(op)) => op,
            Ok(OpOutcome::NotConverged { at, .. }) => {
                return Err(self.broken(&format!("operating point did not converge at {at}")))
            }
            Err(e) => return Err(self.broken(&format!("simulation failed: {}", e.message()))),
        };
        let mut check = LimitCheck::new(&ranges, &circuit);
        check.operating_point(&op);
        self.in_range(check)?;
        let volts: BTreeMap<&str, f64> =
            op.voltages.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let amps: BTreeMap<&str, f64> = op.currents.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        for ((_, p), y) in probes.iter().zip(y) {
            let node = |n: &str| volts.get(circuit.canonical(n)).copied();
            y.push(value(p, node, |n| amps.get(n).copied(), 0.0));
        }
        Ok(())
    }

    /// Error when a curve with `extrapolation = "error"` was used outside of its points.
    fn in_range(&self, check: LimitCheck<'_>) -> Result<(), Vec<PartError>> {
        match check.finish().first() {
            None => Ok(()),
            Some(v) => Err(self.broken(&format!(
                "{} used at {} {}, outside of its data",
                v.name,
                fmt_g(v.worst),
                v.unit
            ))),
        }
    }

    /// Circuit of the bench, with the currents of the probes as `I()` columns, and the ranges
    /// of the curves.
    fn circuit(
        &self,
        sweep: Option<(&str, f64)>,
        probes: &[(&ExpectDef, Probe)],
    ) -> Result<(Circuit, Vec<PartLimit>), Vec<PartError>> {
        let (def, test) = (self.def, self.test);
        let mut x = Expander::new(self.library);
        // The bench around the part: elements, stimuli and meters have no path.
        let bench = Call {
            def,
            path: String::new(),
            nets: Vec::new(),
            pins: Vec::new(),
            given: Vec::new(),
            switches: Vec::new(),
            place: self.place.clone(),
        };
        for e in &test.elements {
            x.element(&bench, e, true, &self.scope, 0);
        }
        for s in &test.stimuli {
            let nets = s.nodes.iter().map(|n| self.scope.nodes[n].clone());
            let meter = self.scope.own_meter(def, &s.name);
            let swept = sweep.filter(|(n, _)| *n == s.name).map(|(_, v)| v);
            x.plan.items.push(Item {
                name: s.name.clone(),
                nets: nets.collect(),
                pins: vec![None; s.nodes.len()],
                kind: ItemKind::Wave {
                    voltage: s.voltage,
                    wave: waveform(&s.wave, swept),
                },
                meter,
                place: at(def, s.pos),
            });
        }
        // `I(pin)` is the current into the part: a meter between the bench net and the pin.
        let mut nets = Vec::new();
        for pin in &def.pins {
            let mut net = self.scope.nodes[pin].clone();
            if let Some(Current::Meter(m)) = self.scope.currents.get(pin) {
                x.plan.items.push(Item {
                    name: m.clone(),
                    nets: vec![net, m.clone()],
                    pins: vec![None; 2],
                    kind: ItemKind::Meter,
                    meter: None,
                    place: self.place.clone(),
                });
                net = m.clone();
            }
            nets.push(net);
        }
        let given = |(k, raw): &(String, RawValue)| Given::from_raw(k, raw);
        let call = Call {
            def,
            path: DUT.to_owned(),
            pins: vec![None; nets.len()],
            nets,
            given: test.params.iter().map(given).collect(),
            switches: test.features.clone(),
            place: self.place.clone(),
        };
        for t in &test.drives {
            match Stimulus::of_test(t, DUT, at(def, t.pos)) {
                Ok(s) => x.stimuli.push(s),
                Err(e) => x.errors.push(e),
            }
        }
        x.expand(&call, 0);
        x.unused_stimuli();
        if !x.errors.is_empty() {
            return Err(x.errors);
        }

        let mut circuit = Circuit::new();
        let mut graph = NetGraph::default();
        join(&x.plan, &mut circuit, &mut graph).map_err(|e| vec![e])?;
        let mut builder = Builder {
            circuit: &mut circuit,
            nets: &mut graph,
            pins: &mut x.pins,
            uic: false,
            stop: match test.analysis {
                AnalysisDef::Tran { stop, .. } => stop,
                _ => 0.0,
            },
            meters: BTreeMap::new(),
            memory: BTreeMap::new(),
            machines: Vec::new(),
            power: Vec::new(),
            limits: Vec::new(),
            clamps: Vec::new(),
            owners: &mut Vec::new(),
        };
        builder.add(&x.plan)?;
        let meters = builder.meters;
        let mut ranges = builder.limits;
        ranges.retain(PartLimit::is_curve_range);
        // An open pin or an isolated part of the bench has no defined potential otherwise.
        for pin in &def.pins {
            graph.touch(&self.scope.nodes[pin], &SourceLoc::default());
        }
        for group in graph.floating() {
            circuit
                .resistor(&group[0], "0", OPEN_OHMS)
                .map_err(|e| self.broken(e.message()))?;
        }
        for (_, p) in probes {
            for c in &p.columns {
                if let Column::Current(name) = c {
                    let control = meters.get(name).map_or("", String::as_str);
                    circuit
                        .probe_current(control, name)
                        .map_err(|e| self.broken(e.message()))?;
                }
            }
        }
        Ok((circuit, ranges))
    }

    /// Compare one probe with its expectation.
    fn compare(&self, e: &ExpectDef, c: &Curve) -> Result<(), PartError> {
        let place = at(self.def, e.pos);
        let fail = |text: String| {
            let text = format!(
                "part {} test {} probe {}: {text}",
                self.def.id, self.test.name, e.probe
            );
            Err(PartError::new("E0206", &place, text))
        };
        let tolerance = |want: f64| {
            let rel = e.rel_tol.unwrap_or(0.0) * want.abs();
            e.abs_tol.unwrap_or(0.0).max(rel)
        };
        // A value that is not a number never passes.
        let within = |got: f64, want: f64| (got - want).abs() <= tolerance(want);
        let text = |got: f64, want: f64| {
            format!(
                "got {}, expected {} +- {} (deviation {})",
                fmt_g(got),
                fmt_g(want),
                fmt_g(tolerance(want)),
                fmt_g(got - want)
            )
        };
        match &e.expected {
            ExpectedDef::Value { value, at } => {
                let got = match at {
                    Some(x) => c.at(*x),
                    None => c.y.last().copied(),
                };
                match got {
                    None => fail("no value at the given point".to_owned()),
                    Some(got) if within(got, *value) => Ok(()),
                    Some(got) => fail(text(got, *value)),
                }
            }
            ExpectedDef::Range { min, max } => {
                let (lo, hi) = (
                    min.unwrap_or(f64::NEG_INFINITY),
                    max.unwrap_or(f64::INFINITY),
                );
                let off = |v: f64| (lo - v).max(v - hi);
                // A value that is not a number is the worst.
                let worst = c.y.iter().copied().max_by(|a, b| {
                    let key = |v: f64| if v.is_nan() { f64::INFINITY } else { off(v) };
                    key(*a).total_cmp(&key(*b))
                });
                match worst {
                    Some(v) if off(v) <= 0.0 => Ok(()),
                    Some(v) => fail(format!(
                        "got {}, expected within [{}, {}] (deviation {})",
                        fmt_g(v),
                        fmt_g(lo),
                        fmt_g(hi),
                        fmt_g(if v > hi { v - hi } else { v - lo })
                    )),
                    None => fail("no value".to_owned()),
                }
            }
            ExpectedDef::File { path, column, unit } => {
                let file = path.to_string_lossy();
                let Some((x, y)) = reference(path, column, unit.as_deref(), self.axis()) else {
                    return fail(format!("cannot read column {column} of {file}"));
                };
                let mut worst: Option<(f64, f64, f64)> = None;
                for (&x, &want) in x.iter().zip(&y) {
                    let Some(got) = c.at(x) else {
                        return fail(format!("{file}: {} is outside of the analysis", fmt_g(x)));
                    };
                    // A value that is not a number is the worst.
                    let off = |g: f64, w: f64| {
                        let d = (g - w).abs() - tolerance(w);
                        if d.is_nan() {
                            f64::INFINITY
                        } else {
                            d
                        }
                    };
                    if !within(got, want)
                        && worst.map_or(true, |(_, g, w)| off(got, want) > off(g, w))
                    {
                        worst = Some((x, got, want));
                    }
                }
                match worst {
                    None => Ok(()),
                    Some((x, got, want)) => fail(format!("{} at {}", text(got, want), fmt_g(x))),
                }
            }
        }
    }
}

/// Index per name.
fn names(list: &[String]) -> BTreeMap<&str, usize> {
    list.iter()
        .enumerate()
        .map(|(k, n)| (n.as_str(), k))
        .collect()
}

/// Value of a probe from the node and current values of one point.
fn value(
    p: &Probe,
    node: impl Fn(&str) -> Option<f64>,
    amp: impl Fn(&str) -> Option<f64>,
    time: f64,
) -> f64 {
    let controls: Vec<f64> = p
        .columns
        .iter()
        .map(|c| match c {
            // Ground has no column; every other net of the bench has one.
            Column::Node(n) if n == "0" => 0.0,
            Column::Node(n) => node(n).unwrap_or(f64::NAN),
            Column::Current(n) => amp(n).unwrap_or(f64::NAN),
            Column::Time => time,
        })
        .collect();
    evaluate::<f64>(&p.tape, &controls)
}

/// Names of the bench: nodes, pins, test elements, stimuli, parameters of the test.
///
/// Bench nets are written `n(<node>)`: a pin called `gnd` is not the ground of the circuit.
fn scope(def: &PartDef, test: &TestDef) -> Scope {
    let mut s = Scope {
        curves: curves(def),
        ..Scope::default()
    };
    let mut nodes: BTreeSet<&String> = def.pins.iter().collect();
    nodes.extend(test.stimuli.iter().flat_map(|t| &t.nodes));
    for e in &test.elements {
        match &e.nodes {
            NodeList::Ordered(n) => nodes.extend(n),
            NodeList::ByPin(m) => nodes.extend(m.iter().map(|(_, n)| n)),
        }
    }
    for n in nodes {
        s.nodes.insert(n.clone(), format!("n({n})"));
    }
    s.nodes.insert("0".to_owned(), "0".to_owned());
    let sources = test.elements.iter().filter_map(|e| match &e.kind {
        ElementKind::Source { expr, .. } | ElementKind::Charge { q: expr } => Some(expr.as_str()),
        _ => None,
    });
    let used = currents_used(sources.chain(test.expects.iter().map(|e| e.probe.as_str())));
    let elements = test.elements.iter().filter(|e| !is_part(&e.kind));
    let others = elements.map(|e| &e.name);
    // A pin wins over a stimulus of the same name.
    let others = others.chain(test.stimuli.iter().map(|t| &t.name));
    for name in def.pins.iter().chain(others) {
        if used.contains(name) {
            let meter = format!("#(.{name})");
            s.currents.insert(name.clone(), Current::Meter(meter));
        }
    }
    for p in &def.params {
        let given = test.params.iter().find(|(k, _)| *k == p.name);
        let raw = given.map_or(&p.default, |(_, v)| v);
        if let Some(v) = Given::from_raw(&p.name, raw).number(p) {
            s.params.insert(p.name.clone(), v);
        }
    }
    s
}

/// Waveform of a stimulus; `swept` replaces a DC value.
fn waveform(w: &StimulusWave, swept: Option<f64>) -> Waveform {
    if let Some(v) = swept {
        return waveform(&StimulusWave::Dc(v), None);
    }
    match w {
        StimulusWave::Dc(v) => Waveform {
            low: *v,
            high: *v,
            ..Waveform::default()
        },
        StimulusWave::Pulse {
            v1,
            v2,
            delay,
            rise,
            fall,
            width,
            period,
        } => Waveform {
            pulse: true,
            low: *v1,
            high: *v2,
            delay: *delay,
            rise: *rise,
            fall: *fall,
            on: *width,
            period: *period,
            ..Waveform::default()
        },
        StimulusWave::Sin {
            offset,
            amplitude,
            frequency,
            delay,
        } => Waveform {
            sine: true,
            low: *offset,
            high: *amplitude,
            freq: *frequency,
            delay: *delay,
            ..Waveform::default()
        },
        StimulusWave::Pwl(points) => Waveform {
            trace: points
                .iter()
                .map(|&(time, volts)| WavePoint { time, volts })
                .collect(),
            ..Waveform::default()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PART: &str = r#"format_version = "0.1"
[part]
id = "generic_sweep"
name = "Resistor"
version = "0.1.0"
category = "test"
description = "Test."
author = "The LoHuWiKa Authors"
license = "CC-BY-4.0"
quality = "draft"
[part.source]
kind = "estimate"
title = "Made for a test"
[[pins]]
name = "p"
role = "analog"
[[pins]]
name = "n"
role = "analog"
[model]
kind = "primitive"
element = "R"
nodes = ["p", "n"]
params = { r = 1000 }
[[tests]]
name = "t"
analysis = "dc"
sweep = { stimulus = "s1", from = FROM, to = TO, step = STEP }
[[tests.stimulus]]
name = "s1"
nodes = ["p", "n"]
source = "voltage"
waveform = "dc"
value = 0
[[tests.expect]]
probe = "V(p, n)"
min = -1e6
max = 1e6
"#;

    /// LoHuWiKa#319: the check of a part and the engine refuse the same sweeps with the same text.
    #[test]
    fn check_and_engine_refuse_the_same_sweeps() {
        let dir = std::env::temp_dir().join(format!("lohuwika-sweeps-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let manifest =
            "format_version = \"0.1\"\n[library]\nname = \"sweeps\"\nversion = \"0.1.0\"\n\
                        description = \"Test.\"\nauthors = [\"The LoHuWiKa Authors\"]\n\
                        license = \"CC-BY-4.0\"\nparts = [\"*.part.toml\"]\n";
        std::fs::write(dir.join("library.toml"), manifest).expect("manifest");
        let load = |(from, to, step): (f64, f64, f64)| {
            let part = PART
                .replace("FROM", &format!("{from:?}"))
                .replace("TO", &format!("{to:?}"))
                .replace("STEP", &format!("{step:?}"));
            std::fs::write(dir.join("a.part.toml"), part).expect("part");
            PartLibrary::load(&[dir.to_string_lossy()]).expect("library")
        };
        for (sweep, steps) in [
            ((0.0, 1.0, 0.3), 3),
            ((1.0, 1.0, 0.1), 0),
            ((-1.0, 1.0, 3.0), 0),
            ((0.0, 0.3, 0.1), 3),
            ((0.0, 1e5, 1.0), 100_000),
        ] {
            assert_eq!(load(sweep).files()[0].errors, [], "{sweep:?}");
            assert_eq!(sweep_steps(sweep.0, sweep.1, sweep.2), Ok(steps));
        }
        for sweep in [
            (1.0, -1.0, 0.1),
            (1.0, 0.999_999, 1.0),
            (-1.0, 1.0, 1e-5),
            (0.0, 100_001.0, 1.0),
            (0.0, 1e300, 1e-300),
        ] {
            let library = load(sweep);
            let found = &library.files()[0].errors;
            assert_eq!(found.len(), 1, "{sweep:?}: {found:?}");
            let why = sweep_steps(sweep.0, sweep.1, sweep.2).expect_err("no such sweep");
            assert_eq!(
                found[0].message,
                format!("part generic_sweep test t: {why}")
            );
            assert_eq!((found[0].code.as_str(), found[0].line), ("E0206", 28));
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    /// LoHuWiKa#355: the check of a part takes `at` up to the last point that the engine solves,
    /// and no further.
    #[test]
    fn check_and_engine_have_the_same_last_point() {
        let dir = std::env::temp_dir().join(format!("lohuwika-last-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        let manifest =
            "format_version = \"0.1\"\n[library]\nname = \"last\"\nversion = \"0.1.0\"\n\
                        description = \"Test.\"\nauthors = [\"The LoHuWiKa Authors\"]\n\
                        license = \"CC-BY-4.0\"\nparts = [\"*.part.toml\"]\n";
        std::fs::write(dir.join("library.toml"), manifest).expect("manifest");
        for (from, to, step) in [
            (0.0, 1.0, 0.3),
            (0.0, 0.3, 0.1),
            (-1.0, 1.0, 0.75),
            (2.0, 9.0, 2.0),
            (0.0, 1e5, 7.0),
        ] {
            let steps = sweep_steps(from, to, step).expect("sweep");
            // Rounding can put it a hair above `to`; nobody writes that.
            let last = (from + steps as f64 * step).min(to);
            let errors = |at: f64| {
                let part = PART
                    .replace("FROM", &format!("{from:?}"))
                    .replace("TO", &format!("{to:?}"))
                    .replace("STEP", &format!("{step:?}"))
                    .replace(
                        "min = -1e6\nmax = 1e6",
                        &format!("at = {at:?}\nvalue = 0\nabs_tol = 1e9"),
                    );
                std::fs::write(dir.join("a.part.toml"), part).expect("part");
                let library = PartLibrary::load(&[dir.to_string_lossy()]).expect("library");
                let found = library.files()[0].errors.iter();
                found.map(|e| e.code.clone()).collect::<Vec<_>>()
            };
            // The engine reads the value there as well.
            let line = Curve {
                x: vec![from, last],
                y: vec![0.0, 1.0],
            };
            let beyond = last + 1e-3 * step;
            assert_eq!(errors(last), Vec::<String>::new(), "{from} {to} {step}");
            assert!(line.at(last).is_some());
            assert_eq!(errors(beyond), ["E0112"], "{from} {to} {step}");
            assert!(line.at(beyond).is_none());
        }
        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    fn curve(x: &[f64], y: &[f64]) -> Curve {
        Curve {
            x: x.to_vec(),
            y: y.to_vec(),
        }
    }

    #[test]
    fn a_curve_is_read_between_its_points_in_both_directions() {
        let up = curve(&[0.0, 2.0, 4.0], &[0.0, 10.0, 30.0]);
        assert_eq!(
            [0.0, 1.0, 3.0, 4.0].map(|x| up.at(x)),
            [Some(0.0), Some(5.0), Some(20.0), Some(30.0)]
        );
        // A falling sweep.
        let down = curve(&[4.0, 2.0, 0.0], &[30.0, 10.0, 0.0]);
        assert_eq!([3.0, 1.0].map(|x| down.at(x)), [Some(20.0), Some(5.0)]);
    }

    #[test]
    fn a_curve_ends_a_rounding_step_outside_of_its_axis() {
        // Slack is 1e-9 of the length 4.
        let up = curve(&[0.0, 4.0], &[1.0, 2.0]);
        assert_eq!((up.at(-3e-9), up.at(4.0 + 3e-9)), (Some(1.0), Some(2.0)));
        assert_eq!((up.at(-1e-8), up.at(4.0 + 1e-8)), (None, None));
        assert_eq!(curve(&[], &[]).at(0.0), None);
    }

    #[test]
    fn a_swept_value_replaces_the_stimulus() {
        let w = waveform(&StimulusWave::Dc(1.0), Some(7.0));
        assert_eq!((w.low, w.high, w.pulse), (7.0, 7.0, false));
        let w = waveform(&StimulusWave::Dc(1.0), None);
        assert_eq!((w.low, w.high), (1.0, 1.0));
    }
}
