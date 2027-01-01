// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `Settings::reduce` (LoHuWiKa#358): what is merged before a transient (`merges_*`), and one
//! test per case where merging is forbidden (`stays_*`): there every bit is that of the run
//! without the pass.
//!
//! Limit of `merges_*`: `reltol * max|x| + abstol` of the column, the limit of the step control,
//! or a derived bound of the rounding error.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

use lohuwika_core::magnetics::InductorCurve;
use lohuwika_core::pattern::PatternSettings;
use lohuwika_core::period_cache::PeriodCacheSettings;
use lohuwika_core::sim::circuit::{
    Circuit, Limits, LoadSegment, LteMethod, OpOutcome, PinDrive, RowSink, Settings, ShootSettings,
    SimResult, Terminal, Transient, Waveform, Winding,
};

const NONE: &str = "reduce: no element merged";

/// Settings of `lohuwika run`.
fn settings(stop: f64, max_step: f64) -> Settings {
    Settings {
        stop,
        max_step,
        adaptive: true,
        lte_method: LteMethod::Predictor,
        newton_max: 10,
        newton_cut: 8.0,
        predict_guess: true,
        operating_point: true,
        compiled: true,
        ..Settings::default()
    }
}

fn on(s: &Settings) -> Settings {
    Settings {
        reduce: true,
        ..s.clone()
    }
}

fn pulse(high: f64) -> Waveform {
    Waveform {
        pulse: true,
        high,
        delay: 1e-5,
        rise: 1e-6,
        fall: 1e-6,
        on: 2e-4,
        period: 5e-4,
        ..Waveform::default()
    }
}

fn dc(v: f64) -> Waveform {
    Waveform {
        low: v,
        high: v,
        ..Waveform::default()
    }
}

/// `n` resistors in series from `from` to `to` with the nodes `<name>1` to `<name>(n-1)`.
fn chain(c: &mut Circuit, from: &str, to: &str, name: &str, ohms: &[f64]) {
    let mut last = from.to_owned();
    for (k, &r) in ohms.iter().enumerate() {
        let next = if k + 1 == ohms.len() {
            to.to_owned()
        } else {
            format!("{name}{}", k + 1)
        };
        c.resistor(&last, &next, r).unwrap();
        last = next;
    }
}

/// Pulse source, two resistors with the node `m` between them, capacitor.
fn rc() -> Circuit {
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "i(v1)").unwrap();
    c.resistor("in", "m", 300.0).unwrap();
    c.resistor("m", "out", 700.0).unwrap();
    c.capacitor("out", "0", 1e-8).unwrap();
    c
}

fn notice(merged: usize, of: usize, [series, parallel, capacitors]: [usize; 3]) -> String {
    format!(
        "reduce: {merged} of {of} elements merged (series resistors: {series}, parallel \
         resistors: {parallel}, parallel capacitors: {capacitors})"
    )
}

/// All values of a sample: node voltages, then currents.
fn values(r: &SimResult, k: usize) -> impl Iterator<Item = f64> + '_ {
    let s = &r.samples[k];
    s.volts.iter().chain(&s.amps).copied()
}

/// Largest magnitude of every column.
fn peaks(r: &SimResult) -> Vec<f64> {
    let mut peaks = vec![0.0_f64; r.nodes.len() + r.currents.len()];
    for k in 0..r.samples.len() {
        for (p, v) in peaks.iter_mut().zip(values(r, k)) {
            *p = p.max(v.abs());
        }
    }
    peaks
}

/// Both runs with the limit of the step control; the notice of the smaller one is `want`.
fn agree(c: &Circuit, s: &Settings, want: &str) -> (SimResult, SimResult) {
    let full = c.run(s).unwrap();
    let small = c.run(&on(s)).unwrap();
    assert_eq!(small.notices, [want]);
    assert!(full.notices.is_empty());
    assert_eq!(
        (&small.nodes, &small.currents),
        (&full.nodes, &full.currents)
    );
    assert_eq!(small.backend, full.backend);
    assert_eq!(small.samples.len(), full.samples.len());
    let peaks = peaks(&full);
    for (k, (a, b)) in full.samples.iter().zip(&small.samples).enumerate() {
        assert!((a.time - b.time).abs() <= s.rel_tol * a.time, "{k}");
        for (col, (x, y)) in values(&full, k).zip(values(&small, k)).enumerate() {
            let limit = s.rel_tol * peaks[col] + s.abs_tol;
            assert!(
                (x - y).abs() <= limit,
                "t={} column {col}: {x} {y}, limit {limit:e}",
                a.time
            );
        }
    }
    (full, small)
}

/// The run with the pass has the bits of the run without it, and the notice `want`.
fn stays(c: &Circuit, s: &Settings, want: &str) {
    let full = c.run(s).unwrap();
    let mut other = c.run(&on(s)).unwrap();
    assert_eq!(other.notices.remove(0), want);
    assert_eq!(other, full);
}

#[test]
fn merges_resistors_in_series() {
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "i(v1)").unwrap();
    chain(&mut c, "in", "out", "n", &[100.0; 10]);
    c.capacitor("out", "0", 1e-8).unwrap();
    let (_, r) = agree(&c, &settings(1e-3, 1e-5), &notice(9, 12, [9, 0, 0]));
    // Equal resistors: every node is a tenth of the way.
    for s in &r.samples {
        let (a, b) = (s.volts[1], s.volts[11]);
        for k in 1..10 {
            let want = a + (b - a) * k as f64 / 10.0;
            let v = s.volts[1 + k];
            assert!((v - want).abs() <= 20.0 * f64::EPSILON * 5.0, "{v} {want}");
        }
    }
}

/// R9 of the ticket. One step solves `A x = b` with `n` unknowns. Gauss elimination of a
/// diagonally dominant matrix gives the solution of `A + E`, `|E| <= 3 n u (2 n - 1) |A|` (Higham,
/// chapter 9), so a relative error of `3 n u (2 n - 1) cond(A)`. For a chain of `n` resistors `R`,
/// `|A| <= 4 / R` and `|A^-1| <= n (n R)`: every transfer resistance is at most the resistance of
/// the chain. A passive circuit does not let an error grow, so the errors of all steps add up at
/// most. Twice, because both runs have an error.
#[test]
fn merges_with_fixed_steps_within_the_rounding_bound() {
    let n = 10.0;
    let steps = 1000.0;
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "").unwrap();
    chain(&mut c, "in", "out", "n", &[100.0; 10]);
    c.capacitor("out", "0", 1e-8).unwrap();
    c.capacitor("0", "out", 3e-8).unwrap();
    let s = Settings {
        stop: 1e-3,
        max_step: 1e-3 / steps,
        ..Settings::default()
    };
    let full = c.run(&s).unwrap();
    let small = c.run(&on(&s)).unwrap();
    assert_eq!(small.notices, [notice(10, 13, [9, 0, 1])]);
    assert_eq!(full.samples.len(), small.samples.len());
    let unknowns = n + 2.0;
    let u = f64::EPSILON / 2.0;
    let one = 3.0 * unknowns * u * (2.0 * unknowns - 1.0) * 4.0 * n * n * 5.0;
    let limit = 2.0 * steps * one;
    assert!(limit < 1e-6, "the bound says something: {limit:e}");
    for (a, b) in full.samples.iter().zip(&small.samples) {
        assert_eq!(a.time, b.time);
        for (x, y) in a.volts.iter().zip(&b.volts) {
            assert!((x - y).abs() <= limit, "t={}: {x} {y}", a.time);
        }
    }
}

#[test]
fn merges_capacitors_in_parallel_in_both_directions() {
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "i(v1)").unwrap();
    c.resistor("in", "a", 1e3).unwrap();
    c.capacitor("a", "b", 1e-9).unwrap();
    c.capacitor("b", "a", 2e-9).unwrap();
    c.capacitor("a", "b", 3e-9).unwrap();
    // Alone between its nodes.
    c.capacitor("a", "0", 4e-9).unwrap();
    c.resistor("b", "0", 1e3).unwrap();
    agree(&c, &settings(1e-3, 1e-5), &notice(2, 7, [0, 0, 2]));
}

#[test]
fn merges_parallel_resistors_so_that_a_node_has_two() {
    let mut c = rc();
    c.resistor("m", "in", 600.0).unwrap();
    let (_, r) = agree(&c, &settings(1e-3, 1e-5), &notice(2, 5, [1, 1, 0]));
    // 300 Ohm and 600 Ohm in parallel are 200 Ohm, before 700 Ohm.
    let v = &r.samples[r.samples.len() / 3].volts;
    let want = v[1] + (v[3] - v[1]) * 200.0 / 900.0;
    assert!((v[2] - want).abs() < 1e-12, "{v:?}");
}

/// Merged resistors that are in parallel then: a ladder of resistors becomes one.
#[test]
fn merges_a_network_of_resistors_step_by_step() {
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "i(v1)").unwrap();
    chain(&mut c, "in", "out", "a", &[100.0, 200.0, 300.0]);
    chain(&mut c, "out", "in", "b", &[400.0, 500.0]);
    chain(&mut c, "a1", "a2", "c", &[50.0, 60.0]);
    c.capacitor("out", "0", 1e-8).unwrap();
    // Left out: a1, a2, b1, c1. In parallel: c with 200 Ohm, then chain a with chain b.
    agree(&c, &settings(1e-3, 1e-5), &notice(6, 9, [4, 2, 0]));
}

/// Every kind of index in the circuit moves: controls, coupled inductors, junctions, pins.
#[test]
fn merges_beside_other_parts() {
    let mut c = Circuit::new();
    chain(&mut c, "in", "x", "p", &[10.0, 20.0, 30.0]);
    c.voltage("in", "0", pulse(5.0), "i(v1)").unwrap();
    let w = |a, probe| Winding {
        a,
        b: "0",
        henries: 1e-3,
        probe,
    };
    c.coupled_inductors(w("x", "i(l1)"), w("y", "i(l2)"), 0.9)
        .unwrap();
    chain(&mut c, "y", "z", "q", &[40.0, 50.0]);
    c.diode("z", "dc", 1e-12, 0.02585).unwrap();
    let diode = c.devices() - 1;
    c.capacitor("dc", "0", 1e-7).unwrap();
    c.capacitor("dc", "0", 1e-7).unwrap();
    chain(&mut c, "dc", "0", "s", &[1e3, 2e3]);
    let amps = c.ammeter("dc", "load").unwrap();
    c.resistor("load", "0", 500.0).unwrap();
    c.behavioural_voltage(
        "e",
        "0",
        &[&amps, "x"],
        Box::new(|v| 100.0 * v[0] + v[1]),
        None,
    )
    .unwrap();
    chain(&mut c, "e", "0", "t", &[1e3, 1e3]);
    c.probe_terminals("i(pin)", &[(diode, Terminal::A)])
        .unwrap();
    let series = 2 + 1 + 1 + 1;
    agree(
        &c,
        &settings(1e-3, 1e-5),
        &notice(series + 1, 18, [series, 0, 1]),
    );
}

/// The common flux of saturating windings keeps its windings too (LoHuWiKa#328).
#[test]
fn merges_beside_saturating_windings() {
    let mut c = Circuit::new();
    chain(&mut c, "in", "x", "p", &[1.0, 2.0, 3.0]);
    c.voltage("in", "0", pulse(5.0), "i(v1)").unwrap();
    c.inductor("x", "0", 1e-3, "i(l1)").unwrap();
    let l1 = c.devices() - 1;
    c.inductor("y", "0", 2e-3, "i(l2)").unwrap();
    let curve = InductorCurve::new("L1", &[(0.0, 1e-3), (0.2, 0.9e-3), (0.9, 0.2e-3)]).unwrap();
    c.couple_saturating(l1, l1 + 1, -0.6, curve, "L2").unwrap();
    chain(&mut c, "y", "0", "q", &[4.0, 5.0]);
    agree(&c, &settings(1e-3, 1e-5), &notice(3, 8, [3, 0, 0]));
}

#[test]
fn merges_on_the_general_solver_too() {
    let s = Settings {
        compiled: false,
        lte_method: LteMethod::StepDoubling,
        ..settings(1e-3, 1e-5)
    };
    agree(&rc(), &s, &notice(1, 4, [1, 0, 0]));
}

/// Without operating point the first row has the initial voltages: 0 V at the node between.
#[test]
fn merges_from_initial_voltages() {
    let mut c = rc();
    c.initial_voltage("out", 2.0).unwrap();
    let s = Settings {
        operating_point: false,
        ..settings(1e-3, 1e-5)
    };
    let (_, r) = agree(&c, &s, &notice(1, 4, [1, 0, 0]));
    assert_eq!(r.samples[0].volts, [0.0, 0.0, 0.0, 2.0]);
}

/// Every way to run gives the same rows.
#[test]
fn merges_in_tables_and_streams() {
    #[derive(Default)]
    struct All(Vec<Vec<f64>>);
    impl RowSink for All {
        fn row(&mut self, row: &[f64]) {
            self.0.push(row.to_vec());
        }
        fn restart(&mut self) {
            self.0.clear();
        }
    }
    let c = rc();
    let s = on(&settings(1e-3, 1e-5));
    let table = c.run_table(&s).unwrap();
    let rows: Vec<Vec<f64>> = table.rows().map(|r| r.to_vec()).collect();
    let mut stream = All::default();
    let ran = c.run_stream(&s, &mut String::new(), &mut stream).unwrap();
    assert_eq!(stream.0, rows);
    assert_eq!(ran.result.notices, table.result.notices);
    let mut handed = Vec::new();
    c.run_rows(&s, &mut |r| handed.push(r.to_vec())).unwrap();
    assert_eq!(handed, rows);
    // Column 2 is the node that was left out.
    let kept = c.run_table_keeping(&s, &mut String::new(), vec![0, 2]);
    let kept: Vec<Vec<f64>> = kept.unwrap().rows().map(|r| r.to_vec()).collect();
    let want: Vec<Vec<f64>> = rows.iter().map(|r| vec![r[0], r[2]]).collect();
    assert_eq!(kept, want);
}

/// The detector of a pattern sees full rows: it can watch the node that is left out.
#[test]
fn merges_below_a_pattern() {
    let pattern = PatternSettings {
        probe: Some("v(m)".into()),
        ..PatternSettings::default()
    };
    let s = Settings {
        pattern: Some(pattern),
        ..settings(1e-2, 1e-5)
    };
    let r = rc().run(&on(&s)).unwrap();
    assert_eq!(r.notices, [notice(1, 4, [1, 0, 0])]);
    let period = r.pattern.unwrap().period_s.unwrap();
    assert!((period - 5e-4).abs() < 1e-7, "{period}");
}

#[test]
fn stays_without_elements_to_merge() {
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "").unwrap();
    c.resistor("in", "out", 1e3).unwrap();
    c.capacitor("out", "0", 1e-8).unwrap();
    stays(&c, &settings(1e-3, 1e-5), NONE);
}

/// A third connection at the node, whatever it is.
#[test]
fn stays_with_a_third_connection() {
    type Add = fn(&mut Circuit);
    let third: [(&str, Add); 13] = [
        ("resistor", |c| c.resistor("m", "0", 1e3).unwrap()),
        ("capacitor", |c| c.capacitor("m", "0", 1e-9).unwrap()),
        ("inductor", |c| c.inductor("m", "0", 1.0, "").unwrap()),
        ("current", |c| c.current("m", "0", 1e-3).unwrap()),
        ("diode", |c| c.diode("m", "0", 1e-12, 0.02585).unwrap()),
        ("meter", |c| {
            c.meter("m", "inner").unwrap();
            c.resistor("inner", "0", 1e3).unwrap();
        }),
        ("gate", |c| c.nmos("out", "m", "0", 1e-3, 1.0, 0.0).unwrap()),
        ("switch", |c| {
            c.voltage_switch("out", "0", "m", "0", 1e3, 1e9, 9.0, 0.0, false)
                .unwrap();
        }),
        ("formula of a voltage", |c| {
            c.behavioural_voltage("e", "0", &["m"], Box::new(|v| v[0]), None)
                .unwrap();
        }),
        ("formula of a current", |c| {
            c.behavioural_current("e", "0", &["m"], Box::new(|v| -v[0]), "")
                .unwrap();
            c.resistor("e", "0", 1.0).unwrap();
        }),
        ("controlled source", |c| {
            c.controlled_source(true, ["e", "0"], ["m", "0"], 2.0)
                .unwrap();
        }),
        ("resistor to itself", |c| c.resistor("m", "m", 1e3).unwrap()),
        ("saturating inductor", |c| {
            let curve = InductorCurve::new("L1", &[(0.0, 1.0), (1.0, 0.5)]).unwrap();
            c.saturable_inductor("m", "0", curve, "").unwrap();
        }),
    ];
    for (what, add) in third {
        let mut c = rc();
        add(&mut c);
        println!("{what}");
        stays(&c, &settings(1e-3, 1e-5), NONE);
    }
}

#[test]
fn stays_when_the_net_is_wanted() {
    let mut c = rc();
    c.alias_net("other", "m").unwrap();
    assert!(!c.keep_net("nope"));
    agree(&c, &settings(1e-3, 1e-5), &notice(1, 4, [1, 0, 0]));
    assert!(c.keep_net("other"));
    stays(&c, &settings(1e-3, 1e-5), NONE);
}

#[test]
fn stays_with_an_initial_voltage() {
    let mut c = rc();
    c.initial_voltage("m", 1.0).unwrap();
    stays(&c, &settings(1e-3, 1e-5), NONE);
    let uic = Settings {
        operating_point: false,
        ..settings(1e-3, 1e-5)
    };
    stays(&c, &uic, NONE);
}

#[test]
fn stays_when_a_current_is_probed() {
    let mut c = rc();
    c.probe_terminals("i(r1)", &[(1, Terminal::A)]).unwrap();
    stays(&c, &settings(1e-3, 1e-5), NONE);
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "").unwrap();
    c.resistor("in", "a", 1e3).unwrap();
    c.resistor("in", "a", 1e3).unwrap();
    c.capacitor("a", "0", 1e-9).unwrap();
    c.capacitor("a", "0", 1e-9).unwrap();
    c.probe_terminals("i(both)", &[(2, Terminal::A), (4, Terminal::A)])
        .unwrap();
    stays(&c, &settings(1e-3, 1e-5), NONE);
}

#[test]
fn stays_when_an_element_is_rated() {
    let power = Limits {
        pmax: Some(1.0),
        ..Limits::default()
    };
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5.0), "").unwrap();
    c.resistor("in", "m", 1e3).unwrap();
    c.rate_device("r1", &["in", "m"], power).unwrap();
    c.resistor("m", "a", 1e3).unwrap();
    c.capacitor("a", "0", 1e-9).unwrap();
    c.rate_device("c1", &["a", "0"], power).unwrap();
    c.capacitor("a", "0", 1e-9).unwrap();
    stays(&c, &settings(1e-3, 1e-5), NONE);
}

/// The operating point holds the net between two blocked junctions only by the leakage of its
/// nodes: with one node less it would have another voltage.
#[test]
fn stays_when_only_leakage_holds_the_node() {
    let mut c = Circuit::new();
    c.voltage("in", "0", dc(5.0), "").unwrap();
    c.capacitor("in", "a", 1e-9).unwrap();
    c.resistor("a", "m", 1e3).unwrap();
    c.resistor("m", "b", 1e3).unwrap();
    c.capacitor("b", "0", 1e-9).unwrap();
    stays(&c, &settings(1e-3, 1e-5), NONE);
    // Without operating point there is no leakage.
    let uic = Settings {
        operating_point: false,
        ..settings(1e-3, 1e-5)
    };
    agree(&c, &uic, &notice(1, 5, [1, 0, 0]));
}

/// The leakage of 1 TOhm at 1e-12 S is far above the tolerance; 1 kOhm is far below.
#[test]
fn stays_when_the_leakage_shows() {
    let divider = |ohms: f64| {
        let mut c = Circuit::new();
        c.voltage("in", "0", dc(5.0), "").unwrap();
        c.resistor("in", "m", ohms).unwrap();
        c.resistor("m", "out", ohms).unwrap();
        c.resistor("out", "0", 1.0).unwrap();
        c.keep_net("out");
        c
    };
    let s = settings(1e-3, 1e-5);
    stays(&divider(1e12), &s, NONE);
    agree(&divider(1e3), &s, &notice(1, 4, [1, 0, 0]));
}

#[test]
fn stays_with_runs_the_pass_does_not_know() {
    let unchanged = |why: &str| format!("reduce: circuit unchanged: {why}");
    let s = settings(5e-3, 1e-5);
    let shoot = Settings {
        shoot: Some(ShootSettings::new(5e-4)),
        ..s.clone()
    };
    stays(
        &rc(),
        &shoot,
        &unchanged("periodic steady state (shooting)"),
    );
    let cache = Settings {
        pattern: Some(PatternSettings::default()),
        period_cache: Some(PeriodCacheSettings::default()),
        ..s.clone()
    };
    stays(&rc(), &cache, &unchanged("period cache"));
    let mut c = rc();
    let drive = PinDrive {
        low: 0.0,
        high: 3.3,
        ohms: 25.0,
        edge: 0.0,
    };
    c.pin_driver("led", drive, true).unwrap();
    stays(&c, &s, &unchanged("pin or load drivers"));
    let mut c = rc();
    c.load_driver("out", "0", LoadSegment::constant(0, 1e-4), 1e-8)
        .unwrap();
    stays(&c, &s, &unchanged("pin or load drivers"));
    let mut c = rc();
    c.power_monitor("u1", ["in", "m"], ["in", "0"], [0x5449, 0x2281])
        .unwrap();
    stays(&c, &s, &unchanged("monitors or state machines"));
}

/// R7: the option changes neither operating point, sweep, small signals nor a run in pieces.
#[test]
fn other_analyses_do_not_change() {
    let c = rc();
    let s = settings(1e-3, 1e-5);
    let op = |s: &Settings| match c.operating_point(s).unwrap() {
        OpOutcome::Converged(op) => op,
        OpOutcome::NotConverged { .. } => panic!("converges"),
    };
    assert_eq!(op(&on(&s)), op(&s));
    let point = |s: &Settings| c.sweep_point(s, None).unwrap();
    assert_eq!(point(&on(&s)), point(&s));
    let pieces = |s: &Settings| {
        let mut t = Transient::new();
        t.start(&c, s).unwrap();
        t.advance_to(s.stop).unwrap();
        t.result().unwrap().clone()
    };
    assert_eq!(pieces(&on(&s)), pieces(&s));
}

/// Stored results: a line of the key only with the option, so old keys stay valid.
#[test]
fn the_key_of_a_result_has_the_option() {
    let s = settings(1e-3, 1e-5);
    assert!(!s.key_text().contains("reduce"));
    assert_eq!(on(&s).key_text(), s.key_text() + "reduce = true\n");
}
