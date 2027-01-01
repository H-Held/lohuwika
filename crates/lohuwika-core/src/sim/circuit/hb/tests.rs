// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
use std::f64::consts::{PI, TAU};

use super::super::{
    BjtParams, DiodeParams, GateDriver, LedCurve, LoadSegment, Machine, MachineState, Waveform,
    Winding,
};
use super::*;
use crate::magnetics::InductorCurve;

const HZ: f64 = 1e3;

fn sine(low: f64, high: f64) -> Waveform {
    Waveform {
        sine: true,
        low,
        high,
        freq: HZ,
        ..Waveform::default()
    }
}

fn setup(harmonics: usize) -> HbSetup {
    HbSetup { hz: HZ, harmonics }
}

fn solve(c: &Circuit, harmonics: usize) -> Result<HbResult, HbError> {
    c.harmonic_balance(&Settings::default(), &setup(harmonics))
}

/// Harmonics 0 to `last` of every column in the last of `periods` periods of a transient.
fn transient(c: &Circuit, periods: usize, last: usize) -> Vec<Vec<Complex>> {
    let settings = Settings {
        stop: periods as f64 / HZ,
        max_step: 1.0 / HZ / 500.0,
        rel_tol: 1e-6,
        abs_tol: 1e-10,
        operating_point: true,
        ..Settings::default()
    };
    let run = c.run(&settings).expect("transient");
    let count = 4096;
    let columns = run.nodes.len() - 1 + run.currents.len();
    let mut rows = vec![vec![Complex::ZERO; columns]; last + 1];
    let mut at = 1;
    for i in 0..count {
        let turns = i as f64 / count as f64;
        let t = ((periods - 1) as f64 + turns) / HZ;
        while at + 1 < run.samples.len() && run.samples[at].time < t {
            at += 1;
        }
        let (a, b) = (&run.samples[at - 1], &run.samples[at]);
        let part = (t - a.time) / (b.time - a.time);
        let values = |s: &super::super::Sample| [&s.volts[1..], &s.amps].concat();
        for (column, (a, b)) in values(a).iter().zip(values(b)).enumerate() {
            let v = a + part * (b - a);
            for (k, row) in rows.iter_mut().enumerate() {
                let scale = if k == 0 { 1.0 } else { 2.0 } / count as f64;
                row[column] += Complex::polar(v * scale, -360.0 * ((k as f64 * turns) % 1.0));
            }
        }
    }
    rows
}

/// `got` equals `want` within `limit` of the largest harmonic of each column.
fn same(got: &[Vec<Complex>], want: &[Vec<Complex>], limit: f64, what: &str) {
    for column in 0..want[0].len() {
        let size = want.iter().fold(1e-9_f64, |a, r| a.max(r[column].abs()));
        for (k, (got, want)) in got.iter().zip(want).enumerate() {
            let miss = (got[column] - want[column]).abs() / size;
            assert!(
                miss <= limit,
                "{what}: column {column}, harmonic {k}: {:?} for {:?}, {miss:.2e} of {size:.3e}",
                got[column],
                want[column]
            );
        }
    }
}

#[test]
fn every_harmonic_of_a_linear_circuit_is_the_formula() {
    // Square wave with edges, RL and RC, a transformer and a delay line.
    let mut c = Circuit::new();
    let pulse = Waveform {
        pulse: true,
        low: -1.0,
        high: 2.0,
        rise: 1e-5,
        on: 3e-4,
        fall: 2e-5,
        period: 1.0 / HZ,
        ..Waveform::default()
    };
    c.voltage("in", "0", pulse.clone(), "i(v1)").expect("v");
    c.resistor("in", "a", 100.0).expect("r");
    c.capacitor("a", "0", 1e-6).expect("c");
    let winding = |a, henries| Winding {
        a,
        b: "0",
        henries,
        probe: "",
    };
    c.resistor("in", "p", 10.0).expect("r");
    c.coupled_inductors(winding("p", 1e-3), winding("s", 4e-3), 0.9)
        .expect("transformer");
    c.resistor("s", "0", 50.0).expect("load");
    c.delayed_voltage(["d", "0"], ["a", "0"], 1.23e-3)
        .expect("delay");
    c.resistor("d", "0", 1.0).expect("load");
    let steady = solve(&c, 40).expect("steady state");
    let (source, _) = sources::spectrum(&pulse, HZ, 40).expect("periodic");
    let names = c.node_names();
    let of = |net: &str| names.iter().position(|n| n == net).expect("net") - 1;
    for (k, row) in steady.rows.iter().enumerate() {
        let w = TAU * HZ * k as f64;
        let input = source[k];
        let low_pass = input / Complex::new(1.0, w * 1e-4);
        assert!((row[of("a")] - low_pass).abs() < 1e-12, "{k}");
        let delay = low_pass * Complex::polar(1.0, -360.0 * ((k as f64 * 1.23) % 1.0));
        assert!((row[of("d")] - delay).abs() < 1e-12, "{k}");
        // Mesh equations of the transformer, M = 0.9 * 2 mH.
        let (z1, z2) = (Complex::new(10.0, w * 1e-3), Complex::new(50.0, w * 4e-3));
        let m = Complex::new(0.0, w * 1.8e-3);
        let secondary = m * input / (z1 * z2 - m * m);
        assert!((row[of("s")] - secondary * 50.0).abs() < 1e-12, "{k}");
    }
    // No element is nonlinear, but the source has more harmonics than 40.
    let HbCheck::Compared {
        change, missing, ..
    } = steady.check
    else {
        panic!("{:?}", steady.check);
    };
    assert!(change < 1e-9 && missing > 1e-3, "{change} {missing}");
    // The delay is a controlled source, whose history a transient cannot start with.
    let HbStability::Unknown(why) = steady.stability else {
        panic!("{:?}", steady.stability);
    };
    assert!(why.contains("delayed source between 'd' and '0'"), "{why}");
}

#[test]
fn a_charge_gives_the_harmonics_of_its_derivative() {
    // LoHuWiKa#216: q = C (v + v^2 / 4 V) at v = 3 V sin(w t); v^2 = 4.5 - 4.5 cos(2 w t).
    let mut c = Circuit::new();
    c.voltage("a", "0", sine(0.0, 3.0), "i(v1)").expect("v");
    c.resistor("a", "0", 1e6).expect("r");
    let q = |v: &[f64]| 1e-6 * (v[0] + v[0] * v[0] / 4.0);
    c.charge("a", "0", &["a"], Box::new(q), None)
        .expect("charge");
    let steady = solve(&c, 6).expect("steady state");
    let w = TAU * HZ;
    // A sine is -j. The current of the source is counted into it.
    let mut want = [Complex::ZERO; 7];
    want[1] = Complex::new(-3e-6 * w, 3e-6);
    want[2] = Complex::new(0.0, 2.0 * w * 1e-6 * 4.5 / 4.0);
    let i = c.node_names().len() - 1;
    for (k, (row, want)) in steady.rows.iter().zip(want).enumerate() {
        assert!(
            (row[i] - want).abs() < 1e-12,
            "{k}: {:?} for {want:?}",
            row[i]
        );
    }
}

/// Modified Bessel function of the first kind by its series.
fn bessel(order: i32, x: f64) -> f64 {
    let mut term = (1..=order).fold(1.0, |a, k| a * x / 2.0 / f64::from(k));
    let mut sum = 0.0;
    for k in 1..200 {
        sum += term;
        term *= x * x / 4.0 / f64::from(k) / f64::from(k + order);
    }
    sum
}

#[test]
fn an_exponential_with_a_sine_gives_bessel_functions() {
    // exp(z sin) = I0(z) + 2 sum of Ik(z) cos(k (wt - 90 degrees)).
    let (is, vt, volts, peak) = (1e-14, 0.025, 0.55, 0.1);
    let mut c = Circuit::new();
    c.voltage("a", "0", sine(volts, peak), "i(v1)").expect("v");
    c.diode("a", "0", is, vt).expect("diode");
    let steady = solve(&c, 20).expect("steady state");
    let scale = is * lohuwika_math::exp(volts / vt);
    for (k, row) in steady.rows.iter().enumerate() {
        let twice = if k == 0 { 1.0 } else { 2.0 };
        let size = twice * scale * bessel(k as i32, peak / vt);
        // The current flows out of the source.
        let want = Complex::polar(-size, -90.0 * k as f64);
        // The conductance across every junction.
        assert!(
            (row[1] - want).abs() < 1e-9 * scale + 2e-12,
            "{k}: {:?} {want:?}",
            row[1]
        );
    }
}

mod speed_medium {
    use super::*;

    #[test]
    fn every_kind_of_part_equals_a_long_transient() {
        type Build = fn(&mut Circuit);
        let parts: [(&str, usize, Build); 13] = [
            ("diode with charge", 40, |c| {
                let m = DiodeParams {
                    is: 1e-12,
                    cjo: 2e-8,
                    tt: 2e-5,
                    bv: 2.0,
                    ibv: 1e-3,
                    ..DiodeParams::default()
                };
                c.diode_model("a", "0", &m).expect("diode");
            }),
            ("led", 40, |c| {
                let curve = LedCurve {
                    k: 30.0,
                    u0: 1.5,
                    s: 0.1,
                    p: 1.2,
                    ..LedCurve::default()
                };
                c.led_strand("a", "0", &curve, "i(led)").expect("led");
            }),
            ("nmos", 40, |c| {
                c.nmos("s", "a", "0", 5e-3, 1.0, 0.02).expect("nmos");
            }),
            ("pmos", 40, |c| {
                c.pmos("a", "0", "s", 5e-3, -1.0, 0.02).expect("pmos");
            }),
            ("npn", 40, |c| {
                let m = BjtParams {
                    cje: 1e-8,
                    cjc: 1e-8,
                    tf: 1e-6,
                    tr: 1e-6,
                    vaf: 50.0,
                    ..BjtParams::default()
                };
                c.resistor("a", "b", 1e4).expect("r");
                c.npn_model("s", "b", "0", &m).expect("npn");
            }),
            ("pnp", 40, |c| {
                c.resistor("a", "b", 1e4).expect("r");
                c.pnp_model("0", "b", "s", &BjtParams::default())
                    .expect("pnp");
            }),
            ("switch", 60, |c| {
                // Its edges are the only error, so they are few: a small part of the signal.
                c.voltage_switch("s", "0", "in", "0", 1e5, 1e7, 0.5, 1.0, false)
                    .expect("switch");
            }),
            ("current source", 40, |c| {
                let f = |v: &[f64]| {
                    1e-3 * v[0] * v[0].abs() + 0.1 * v[1] * lohuwika_math::sin(TAU * 1e3 * v[2])
                };
                let controls = ["a", "I0", "#T"].map(|c| if c == "I0" { "#I0" } else { c });
                c.behavioural_current("a", "0", &controls, Box::new(f), "i(b1)")
                    .expect("source");
            }),
            ("voltage source", 40, |c| {
                let f = |v: &[f64]| 2.0 * lohuwika_math::tanh(v[0] * v[0]);
                c.behavioural_voltage("e", "0", &["a"], Box::new(f), None)
                    .expect("source");
                c.resistor("e", "s", 100.0).expect("r");
            }),
            ("saturating inductor", 40, |c| {
                let points = [(0.0, 50e-3), (2e-3, 40e-3), (6e-3, 10e-3)];
                let curve = InductorCurve::new("l1", &points).expect("curve");
                c.saturable_inductor("a", "0", curve, "i(l1)")
                    .expect("inductor");
            }),
            ("saturating windings", 40, |c| {
                let points = [(0.0, 50e-3), (2e-3, 40e-3), (6e-3, 10e-3)];
                let curve = InductorCurve::new("l1", &points).expect("curve");
                c.inductor("a", "0", 50e-3, "i(l1)").expect("winding 1");
                let l1 = c.devices() - 1;
                c.inductor("t", "0", 200e-3, "i(l2)").expect("winding 2");
                c.resistor("t", "s", 1e3).expect("r");
                c.couple_saturating(l1, l1 + 1, -0.7, curve, "l2")
                    .expect("core");
            }),
            ("charge", 40, |c| {
                // Half of the capacitance at 1.5 V, and a control that is no end of it.
                let q =
                    |v: &[f64]| 6e-7 * 1.5 * lohuwika_math::atan(v[0] / 1.5) + 1e-8 * v[0] * v[1];
                c.charge("a", "0", &["a", "in"], Box::new(q), None)
                    .expect("charge");
            }),
            ("delayed source", 40, |c| {
                c.diode("a", "0", 1e-12, 0.03).expect("diode");
                c.delayed_voltage(["d", "0"], ["a", "0"], 0.37e-3)
                    .expect("delay");
                c.resistor("d", "s", 1e3).expect("r");
            }),
        ];
        for (what, harmonics, build) in parts {
            let mut c = Circuit::new();
            c.voltage("in", "0", sine(0.3, 4.0), "i(v1)").expect("v");
            c.voltage("s", "x", sine(0.0, 0.0), "i(v2)").expect("v");
            c.resistor("x", "in", 500.0).expect("r");
            c.resistor("in", "a", 500.0).expect("r");
            c.capacitor("s", "0", 1e-7).expect("c");
            build(&mut c);
            let steady = solve(&c, harmonics).unwrap_or_else(|e| panic!("{what}: {e}"));
            same(&steady.rows, &transient(&c, 8, 5), 3e-3, what);
            assert!(steady.steps < 80, "{what}: {} steps", steady.steps);
        }
    }
}

#[test]
fn pin_currents_hold_all_parts_of_a_transistor() {
    let mut c = Circuit::new();
    c.voltage("in", "0", sine(0.7, 0.05), "").expect("v");
    c.voltage("vcc", "0", sine(5.0, 0.0), "i(vcc)").expect("v");
    let m = BjtParams {
        cje: 1e-8,
        cjc: 1e-8,
        tf: 1e-6,
        ..BjtParams::default()
    };
    c.npn_model("vcc", "in", "e", &m).expect("npn");
    let q = c.devices() - 1;
    c.resistor("e", "0", 100.0).expect("r");
    c.current_wave("e", "0", sine(1e-3, 1e-3)).expect("i");
    let i = c.devices() - 1;
    use super::super::Terminal::{A, B, C};
    c.probe_terminals("i(q.c)", &[(q, A)]).expect("pin");
    c.probe_terminals("i(q.b)", &[(q, C)]).expect("pin");
    c.probe_terminals("i(node e)", &[(q, B), (i, A), (q + 1, A)])
        .expect("pin");
    let steady = solve(&c, 15).expect("steady state");
    assert_eq!(
        c.current_names(),
        ["i(vcc)", "i(q.c)", "i(q.b)", "i(node e)"]
    );
    for row in &steady.rows {
        let currents = &row[c.node_names().len() - 1..];
        // Collector: from the supply. Kirchhoff at the emitter.
        assert!((currents[0] + currents[1]).abs() < 1e-11);
        assert!(currents[3].abs() < 1e-11, "{:?}", currents[3]);
    }
    same(&steady.rows, &transient(&c, 4, 3)[..3], 1e-3, "pins");
}

#[test]
fn parts_without_a_periodic_form_are_refused() {
    type Build = fn(&mut Circuit);
    let parts: [(Option<usize>, &str, Build); 5] = [
        (Some(2), "a gate driver with delays", |c| {
            c.gate_driver("a", "g", "in", "0", &GateDriver::default())
                .expect("driver");
        }),
        (Some(2), "a driver with a schedule", |c| {
            c.load_driver("a", "0", LoadSegment::constant(0, 1e-3), 1e-6)
                .expect("load");
        }),
        (Some(2), "an own function of the frequency", |c| {
            c.resistor("a", "0", 1.0).expect("r");
            c.small_signal_admittance(Box::new(Complex::from))
                .expect("y");
        }),
        (None, "state machine 'm1'", |c| {
            let slots = c.machine_slots(0, &[], 0);
            let machine = Machine {
                name: "m1".into(),
                states: vec![MachineState::default()],
                ..Machine::default()
            };
            c.state_machine(&slots, machine).expect("machine");
        }),
        (None, "power monitor 'u1'", |c| {
            c.power_monitor("u1", ["a", "a"], ["a", "0"], [0x5449, 0x2281])
                .expect("monitor");
        }),
    ];
    for (device, what, build) in parts {
        let mut c = Circuit::new();
        c.voltage("in", "0", sine(0.0, 1.0), "").expect("v");
        c.resistor("in", "a", 1.0).expect("r");
        build(&mut c);
        let what = what.to_owned();
        let want = HbError::Unsupported { device, what };
        assert_eq!(solve(&c, 3), Err(want));
    }
}

#[test]
fn free_voltages_and_currents_are_named() {
    // A lossless resonance exactly at the second harmonic: L C = 1 / (2 w)^2.
    let mut c = Circuit::new();
    let slow = Waveform {
        freq: 1.0 / TAU,
        ..sine(0.0, 1e-3)
    };
    c.current_wave("0", "a", slow).expect("i");
    c.inductor("a", "0", 1.0, "i(l1)").expect("l");
    c.capacitor("a", "0", 0.25).expect("c");
    let setup = HbSetup {
        hz: 1.0 / TAU,
        harmonics: 3,
    };
    let at = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let failed = c.harmonic_balance(&Settings::default(), &setup);
    let want = HbError::Singular {
        harmonic: 2,
        at: at(&["a", "i(l1)"]),
    };
    assert_eq!(failed, Err(want));
    // With a loss there is a solution: only the first harmonic.
    c.resistor("a", "0", 1e3).expect("r");
    let steady = c
        .harmonic_balance(&Settings::default(), &setup)
        .expect("steady state");
    // Y = 1/R + j (w C - 1 / (w L)) = 1e-3 - 0.75j
    let want = Complex::polar(1e-3, -90.0) / Complex::new(1e-3, -0.75);
    assert!((steady.rows[1][0] - want).abs() < 1e-15);

    // An ideal source over an inductor: its direct current is anything.
    let mut c = Circuit::new();
    c.voltage("a", "0", sine(0.0, 1.0), "i(v1)").expect("v");
    c.inductor("a", "0", 1e-3, "i(l1)").expect("l");
    let want = HbError::Singular {
        harmonic: 0,
        at: at(&["i(v1)", "i(l1)"]),
    };
    assert_eq!(solve(&c, 3), Err(want));
}

#[test]
fn an_unstable_solution_is_no_result() {
    // Schmitt trigger with an input below its thresholds: it keeps its state. The operating point
    // is 0 V, and near to it is a solution that follows the input. The circuit leaves it.
    let mut c = Circuit::new();
    c.voltage("in", "0", sine(0.0, 0.3), "").expect("v");
    c.resistor("in", "p", 1e4).expect("r");
    c.resistor("p", "x", 2e4).expect("r");
    let f = |v: &[f64]| 5.0 * lohuwika_math::tanh(2.0 * v[0]);
    c.behavioural_voltage("o", "0", &["p"], Box::new(f), None)
        .expect("source");
    c.resistor("o", "x", 100.0).expect("r");
    c.capacitor("x", "0", 1e-8).expect("c");
    let steady = solve(&c, 15).expect("steady state");
    let output = c.node_names().iter().position(|n| n == "o").expect("net") - 1;
    assert!(steady.rows[0][output].abs() > 4.9);
    assert!(steady.rows[1][output].abs() < 0.1);

    // Feedback without a limit: only the unstable solution is there.
    let amplifier = |gain: f64, farads: f64| {
        let mut c = Circuit::new();
        c.voltage("in", "0", sine(0.0, 1.0), "").expect("v");
        c.resistor("in", "p", 1e4).expect("r");
        c.capacitor("p", "0", farads).expect("c");
        c.resistor("p", "o", 1e4).expect("r");
        let f = move |v: &[f64]| gain * v[0];
        c.behavioural_voltage("o", "0", &["p"], Box::new(f), None)
            .expect("source");
        solve(&c, 5)
    };
    // A disturbance grows by e per period, or beyond all numbers.
    for farads in [1e-7, 1e-10] {
        let failed = amplifier(3.0, farads);
        assert!(
            matches!(failed, Err(HbError::Unstable { distance, .. }) if distance > 1.0),
            "{failed:?}"
        );
    }
    // Two resistors to the input, half of one back: v = in / (1 + 1 - 1.5 + j w R C).
    let steady = amplifier(1.5, 1e-7).expect("steady state");
    let want = Complex::polar(1.0, -90.0) / Complex::new(0.5, TAU);
    assert!((steady.rows[1][1] - want).abs() < 1e-9);
    assert!(matches!(steady.stability, HbStability::Checked { distance, .. } if distance < 1e-2));
}

#[test]
fn limits_of_the_setup_and_the_memory() {
    let mut c = Circuit::new();
    c.voltage("in", "0", sine(0.0, 1.0), "").expect("v");
    c.resistor("in", "0", 1.0).expect("r");
    let text = |hz, harmonics| {
        let setup = HbSetup { hz, harmonics };
        let failed = c.harmonic_balance(&Settings::default(), &setup);
        failed.expect_err("limits").to_string()
    };
    let limit = "harmonic balance: harmonics must be 1 to 1000";
    assert_eq!(text(1e3, 0), limit);
    assert_eq!(text(1e3, 1001), limit);
    assert_eq!(text(0.0, 3), "harmonic balance: frequency 0 Hz");
    assert_eq!(text(f64::NAN, 3), "harmonic balance: frequency NaN Hz");
    assert!(solve(&c, 1000).is_ok());
    for _ in 0..3000 {
        c.diode("in", "0", 1e-14, 0.025).expect("diode");
    }
    let failed = solve(&c, 1000);
    assert!(
        matches!(failed, Err(HbError::TooLarge { bytes, limit }) if bytes > limit),
        "{failed:?}"
    );
}

#[test]
fn the_edge_of_a_switch_counts_where_the_line_crosses() {
    use super::elements::conductances;
    let mut c = Circuit::new();
    c.voltage_switch("a", "0", "c", "0", 1.0, 1e9, 0.0, 0.2, false)
        .expect("switch");
    // Triangle from -1 to 1 and back: on above 0.2, off below -0.2.
    let count = 64;
    let wave = |i: usize| {
        let x = i as f64 / count as f64;
        1.0 - 4.0 * (x - 0.5).abs()
    };
    let v: Vec<f64> = (0..count).map(wave).collect();
    let (g, first) = conductances(&c.devices[0], &v, true);
    assert!(!first);
    // On from 0.3 to 0.8 of the period.
    let mean = g.iter().sum::<f64>() / count as f64;
    assert!((mean - 0.5).abs() < 1e-8, "{mean}");
    // The control stays between the thresholds: the state is the one of the start.
    for on in [false, true] {
        let (g, first) = conductances(&c.devices[0], &[0.1, -0.1], on);
        assert_eq!(first, on);
        assert!((g[0] - f64::from(u8::from(on))).abs() < 1e-8);
    }
}

#[test]
fn a_formula_of_the_time_has_to_repeat() {
    let with = |f: fn(f64) -> f64| {
        let mut c = Circuit::new();
        c.voltage("in", "0", sine(0.0, 1.0), "").expect("v");
        c.behavioural_voltage("a", "0", &["#T"], Box::new(move |v| f(v[0])), None)
            .expect("source");
        c.resistor("a", "in", 1.0).expect("r");
        solve(&c, 4)
    };
    let steady = with(|t| lohuwika_math::cos(TAU * 2e3 * t)).expect("steady state");
    assert!((steady.rows[2][1] - Complex::ONE).abs() < 1e-9);
    // Digits as people write them.
    assert!(with(|t| lohuwika_math::cos(TAU * (1.0 - 1.1e-9) * 2e3 * t)).is_ok());
    let bad: [fn(f64) -> f64; 3] = [
        |t| lohuwika_math::cos(PI * 1e3 * t),
        |t| 1e3 * t,
        |t| if t > 0.5 { 1.0 } else { 0.0 },
    ];
    for f in bad {
        let failed = with(f);
        assert!(
            matches!(failed, Err(HbError::NotPeriodic { device: 1, .. })),
            "{failed:?}"
        );
    }
}
