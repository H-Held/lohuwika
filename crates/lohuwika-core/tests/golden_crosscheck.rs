// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#214: the 4 golden cases of TC-137-1 against closed solutions.
//!
//! Their reference files come from the Rust engine. `engine-golden/crosscheck/` holds the
//! closed solutions, derivations and the tolerance (README.md there). Checked: the golden
//! files, and new engine runs of the same circuits (as in `golden.rs`).
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;

use lohuwika_core::sim::circuit::{
    Circuit, GateDriver, Method, Settings, SimResult, WavePoint, Waveform,
};
use lohuwika_core::sim::linear_solver::LinearBackend;
use lohuwika_math::{exp, ln_1p};

const GOLDEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../engine-golden");

/// `y(t) = y_inf + k e^(-(t - start) / tau)` from `start` to the next phase.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Phase {
    start: f64,
    y_inf: f64,
    k: f64,
    tau: f64,
}

impl Phase {
    fn at(&self, t: f64) -> f64 {
        if self.tau == 0.0 {
            self.y_inf
        } else {
            self.y_inf + self.k * exp(-(t - self.start) / self.tau)
        }
    }

    /// README.md, "Tolerance": largest step `h`, event time off by `d`.
    fn limit(&self, t: f64, h: f64, d: f64, abs: f64) -> f64 {
        if self.tau == 0.0 {
            return abs;
        }
        let (s, tau) = (t - self.start, self.tau);
        let euler = s * h / (2.0 * tau * tau) * exp(-s / h * ln_1p(h / tau));
        abs + self.k.abs() * (euler + d / tau)
    }
}

/// One case of `crosscheck.txt`.
#[derive(Debug, Clone)]
struct Case {
    name: String,
    step: f64,
    method: Method,
    nodes: BTreeMap<String, Vec<Phase>>,
}

/// `crosscheck.txt`.
struct Oracle {
    limits: BTreeMap<String, f64>,
    cases: Vec<Case>,
}

impl Oracle {
    fn load() -> Self {
        let text = fs::read_to_string(format!("{GOLDEN}/crosscheck/crosscheck.txt")).unwrap();
        let num = |s: &str| s.parse::<f64>().unwrap();
        let mut o = Self {
            limits: BTreeMap::new(),
            cases: Vec::new(),
        };
        for line in text.lines() {
            let t: Vec<&str> = line.split_whitespace().collect();
            match t.as_slice() {
                [] | ["#", ..] => {}
                ["limit", key, v] => {
                    o.limits.insert((*key).to_owned(), num(v));
                }
                ["case", name, step, method] => o.cases.push(Case {
                    name: (*name).to_owned(),
                    step: num(step),
                    method: match *method {
                        "be" => Method::BackwardEuler,
                        "trap" => Method::Trapezoid,
                        m => panic!("method {m}"),
                    },
                    nodes: BTreeMap::new(),
                }),
                ["phase", node, start, y_inf, k, tau] => {
                    let p = Phase {
                        start: num(start),
                        y_inf: num(y_inf),
                        k: num(k),
                        tau: num(tau),
                    };
                    let nodes = &mut o.cases.last_mut().unwrap().nodes;
                    nodes.entry((*node).to_owned()).or_default().push(p);
                }
                _ => panic!("crosscheck.txt: {line}"),
            }
        }
        o
    }

    fn limit(&self, key: &str) -> f64 {
        self.limits[key]
    }

    fn case(&self, name: &str) -> &Case {
        self.cases.iter().find(|c| c.name == name).unwrap()
    }
}

/// Times and the columns `v(<node>)`.
struct Table {
    t: Vec<f64>,
    volts: BTreeMap<String, Vec<f64>>,
}

impl Table {
    /// `engine-golden/cases/<name>.csv`.
    fn golden(name: &str) -> Self {
        let text = fs::read_to_string(format!("{GOLDEN}/cases/{name}.csv")).unwrap();
        let mut lines = text.lines();
        let head: Vec<&str> = lines.next().unwrap().split(',').collect();
        let rows: Vec<Vec<f64>> = lines
            .map(|l| l.split(',').map(|x| x.parse().unwrap()).collect())
            .collect();
        let node = |h: &str| h.strip_prefix("v(")?.strip_suffix(')').map(str::to_owned);
        Self {
            t: rows.iter().map(|r| r[0]).collect(),
            volts: head
                .iter()
                .enumerate()
                .filter_map(|(k, h)| Some((node(h)?, rows.iter().map(|r| r[k]).collect())))
                .collect(),
        }
    }

    fn result(r: &SimResult) -> Self {
        Self {
            t: r.samples.iter().map(|s| s.time).collect(),
            volts: r
                .nodes
                .iter()
                .enumerate()
                .map(|(k, n)| (n.clone(), r.samples.iter().map(|s| s.volts[k]).collect()))
                .collect(),
        }
    }
}

fn line(case: &str, t: f64, want: f64, got: f64, limit: f64) -> String {
    format!("CROSSCHECK: {case}: t={t:e}, want={want:e}, got={got:e}, limit={limit:e}")
}

/// Distance between the event time of phase `i` and the first row of `y` on the new side of
/// the jump; `None` when the node does not jump there.
fn event_distance(phases: &[Phase], i: usize, t: &[f64], y: &[f64], abs: f64) -> Option<f64> {
    let (old, new) = (phases[i - 1], phases[i]);
    let (from, to) = (old.at(new.start), new.at(new.start));
    if (to - from).abs() <= abs {
        return None;
    }
    let middle = f64::midpoint(old.start, new.start);
    let first = (0..y.len())
        .filter(|&k| t[k] > middle)
        .find(|&k| (y[k] - from).abs() > 0.5 * (to - from).abs());
    Some(first.map_or(f64::INFINITY, |k| (t[k] - new.start).abs()))
}

/// Event times and values of `table` against the closed solution of `case`; returns the
/// number of compared values, or the R6 line of the first violation.
fn check(o: &Oracle, case: &Case, table: &Table) -> Result<usize, String> {
    let (abs, h) = (o.limit("abs_v"), case.step);
    let event_limit = o.limit("event_steps") * h;
    let count = case.nodes.values().map(Vec::len).max().unwrap();
    let mut distance = vec![0.0_f64; count];
    for (node, phases) in &case.nodes {
        assert_eq!(phases.len(), count, "{}: phases of {node}", case.name);
        for i in 1..count {
            let d = event_distance(phases, i, &table.t, &table.volts[node], abs).unwrap_or(0.0);
            if d > event_limit {
                let start = phases[i].start;
                return Err(line(&case.name, start, start, start + d, event_limit));
            }
            distance[i] = distance[i].max(d);
        }
    }
    let mut compared = 0;
    for (node, phases) in &case.nodes {
        for (&t, &got) in table.t.iter().zip(&table.volts[node]) {
            let i = phases.iter().rposition(|p| p.start <= t).unwrap();
            if t < phases[i].start + o.limit("skip_steps") * h {
                continue;
            }
            let want = phases[i].at(t);
            let limit = phases[i].limit(t, h, distance[i], abs);
            if (got - want).abs() > limit || !got.is_finite() {
                return Err(line(&case.name, t, want, got, limit));
            }
            compared += 1;
        }
    }
    Ok(compared)
}

fn dc(v: f64) -> Waveform {
    Waveform {
        high: v,
        ..Waveform::default()
    }
}

fn trace(points: &[(f64, f64)]) -> Waveform {
    Waveform {
        trace: points
            .iter()
            .map(|&(time, volts)| WavePoint { time, volts })
            .collect(),
        ..Waveform::default()
    }
}

/// The circuits of `golden.rs`.
fn circuit(name: &str) -> (Circuit, f64) {
    let mut c = Circuit::new();
    match name {
        "models_switch" => {
            c.voltage("VIN", "0", dc(10.0), "").unwrap();
            c.resistor("VIN", "OUT", 1000.0).unwrap();
            let ramp = trace(&[(0.0, 0.0), (100e-6, 5.0), (200e-6, 0.0)]);
            c.voltage("CTRL", "0", ramp, "").unwrap();
            c.voltage_switch("OUT", "0", "CTRL", "0", 1.0, 1e6, 2.5, 0.5, false)
                .unwrap();
            (c, 200e-6)
        }
        "models_switch_timing_fixed" => {
            c.voltage("ctl", "0", trace(&[(0.0, 0.0), (1e-3, 1.0)]), "")
                .unwrap();
            c.voltage("vs", "0", trace(&[(0.0, 1.0), (1e-3, 1.0)]), "")
                .unwrap();
            c.voltage_switch("vs", "o", "ctl", "0", 1e-3, 1e9, 0.5137, 0.0, false)
                .unwrap();
            c.resistor("o", "0", 1e3).unwrap();
            (c, 1e-3)
        }
        _ => {
            c.voltage("VDD", "0", dc(12.0), "").unwrap();
            let input = Waveform {
                pulse: true,
                low: 0.0,
                high: 3.3,
                delay: 1e-6,
                rise: 1e-9,
                fall: 1e-9,
                on: 5e-6,
                period: 10e-6,
                ..Waveform::default()
            };
            c.voltage("IN", "0", input, "").unwrap();
            c.gate_driver("IN", "OUT", "VDD", "0", &GateDriver::default())
                .unwrap();
            if name == "models_gate_driver_load" {
                c.resistor("OUT", "0", 7.0).unwrap();
            } else {
                c.resistor("OUT", "G", 15.0).unwrap();
                c.capacitor("G", "0", 2e-9).unwrap();
            }
            (c, 10e-6)
        }
    }
}

fn engine(case: &Case) -> Table {
    let (c, stop) = circuit(&case.name);
    let r = c
        .run(&Settings {
            stop,
            max_step: case.step,
            method: case.method,
            linear_backend: LinearBackend::Dense,
            ..Settings::default()
        })
        .unwrap();
    Table::result(&r)
}

/// Golden file and engine run of `name`.
fn check_case(name: &str) {
    let o = Oracle::load();
    let case = o.case(name);
    for table in [Table::golden(name), engine(case)] {
        let n = check(&o, case, &table).unwrap_or_else(|e| panic!("{e}"));
        assert!(n > table.t.len() / 2, "{name}: only {n} values compared");
    }
}

#[test]
fn analytic_models_switch() {
    check_case("models_switch");
}

#[test]
fn analytic_models_switch_timing_fixed() {
    check_case("models_switch_timing_fixed");
}

#[test]
fn analytic_models_gate_driver_load() {
    check_case("models_gate_driver_load");
}

#[test]
fn analytic_models_gate_driver_gate() {
    check_case("models_gate_driver_gate");
}

/// Error line of `case` for `table`; it has every field of R6.
fn rejected(o: &Oracle, case: &Case, table: &Table) -> String {
    let err = check(o, case, table).expect_err("wrong data accepted");
    assert!(
        err.starts_with(&format!("CROSSCHECK: {}: t=", case.name)),
        "{err}"
    );
    for f in [", want=", ", got=", ", limit="] {
        assert!(err.contains(f), "no {f} in {err}");
    }
    err
}

#[test]
fn crosscheck_detects_wrong_value() {
    let o = Oracle::load();
    assert_eq!(o.cases.len(), 4, "the 4 cases of TC-137-1");
    for case in &o.cases {
        let mut table = Table::golden(&case.name);
        for y in table.volts.values_mut().flatten() {
            *y *= o.limit("wrong_factor");
        }
        rejected(&o, case, &table);
    }
}

#[test]
fn crosscheck_detects_wrong_event_time() {
    let o = Oracle::load();
    for case in &o.cases {
        let mut table = Table::golden(&case.name);
        for t in &mut table.t {
            *t += o.limit("skip_steps") * case.step;
        }
        let start = case.nodes.values().next().unwrap()[1].start;
        let err = rejected(&o, case, &table);
        assert!(
            err.contains(&format!(": t={start:e}, want={start:e}, ")),
            "{err}"
        );
    }
}

/// README.md names every case of the list with its method, and no other.
#[test]
fn readme_lists_the_cases() {
    let text = fs::read_to_string(format!("{GOLDEN}/crosscheck/README.md")).unwrap();
    let rows: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with("| `models_"))
        .collect();
    let o = Oracle::load();
    assert_eq!(rows.len(), o.cases.len());
    for case in &o.cases {
        let row = format!("| `{}` | analytic | ", case.name);
        assert!(rows.iter().any(|r| r.starts_with(&row)), "{}", case.name);
    }
}
