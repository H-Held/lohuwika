// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#030: periodic steady state by shooting through the Rust interface. The checks of the
//! ticket are in `crates/lohuwika-cli/tests/shooting.rs`.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use lohuwika_core::magnetics::InductorCurve;
use lohuwika_core::sim::circuit::{
    Circuit, CircuitCopies, GateDriver, Sample, Settings, ShootResult, ShootSettings, Waveform,
};
use lohuwika_math::exp;

fn dc(volts: f64) -> Waveform {
    Waveform {
        low: volts,
        high: volts,
        ..Waveform::default()
    }
}

/// Pulse from 0 to 5 V with edges of 10 ns.
fn pulse(on: f64, period: f64) -> Waveform {
    Waveform {
        pulse: true,
        high: 5.0,
        rise: 1e-8,
        fall: 1e-8,
        on,
        period,
        ..Waveform::default()
    }
}

fn settings(stop: f64, max_step: f64) -> Settings {
    Settings {
        stop,
        max_step,
        ..Settings::default()
    }
}

/// Node voltages and currents at the time `t`.
fn at(samples: &[Sample], t: f64) -> Vec<f64> {
    let k = samples.partition_point(|s| s.time < t).max(1);
    let (a, b) = (&samples[k - 1], &samples[k]);
    let part = (t - a.time) / (b.time - a.time);
    let all = |s: &Sample| [s.volts.clone(), s.amps.clone()].concat();
    let pairs = all(a).into_iter().zip(all(b));
    pairs.map(|(a, b)| a + part * (b - a)).collect()
}

/// The first period of a run with shooting equals the last of `periods` periods without it, at 20
/// times.
fn matches_the_settled_run(c: &Circuit, period: f64, periods: u32, s: &Settings) {
    let stop = period * f64::from(periods);
    let long = c.run(&Settings { stop, ..s.clone() }).expect("long run");
    let shoot = Settings {
        stop: period,
        shoot: Some(ShootSettings::new(period)),
        ..s.clone()
    };
    let short = c.run(&shoot).expect("shooting");
    let found = short.shoot.as_deref().expect("report");
    assert!(found.residual <= 1.0, "{}", found.residual);
    for k in 0..20 {
        let phase = (f64::from(k) + 0.37) / 20.0 * period;
        let a = at(&long.samples, stop - period + phase);
        let b = at(&short.samples, phase);
        for (a, b) in a.iter().zip(&b) {
            let limit = 1e-6 + 2e-3 * a.abs().max(1e-2);
            assert!((a - b).abs() <= limit, "{phase}: {a} {b}");
        }
    }
}

/// The input falls 10 ns before the end of the period, the driver follows 200 ns later: the change
/// is still due when the period ends.
#[test]
fn a_gate_driver_keeps_a_change_that_is_due() {
    let period = 1e-5;
    let mut c = Circuit::new();
    c.voltage("vdd", "0", dc(10.0), "").expect("vdd");
    let input = Waveform {
        delay: 5e-6,
        ..pulse(4.97e-6, period)
    };
    c.voltage("in", "0", input, "").expect("input");
    let m = GateDriver {
        delay_on: 1e-7,
        delay_off: 2e-7,
        ..GateDriver::default()
    };
    c.gate_driver("in", "g", "vdd", "0", &m).expect("driver");
    c.resistor("g", "out", 1e3).expect("r");
    c.capacitor("out", "0", 5e-8).expect("c");
    matches_the_settled_run(&c, period, 100, &settings(period, 1e-7));
}

/// An inductor whose inductance falls with the current, with fixed and with adaptive steps.
#[test]
fn a_saturating_inductor_settles() {
    let period = 1e-5;
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5e-6, period), "").expect("v");
    let curve = InductorCurve::new("L1", &[(0.0, 2e-5), (1.0, 1.5e-5), (3.0, 5e-6)]);
    c.saturable_inductor("in", "out", curve.expect("curve"), "i(l1)")
        .expect("l");
    c.capacitor("out", "0", 1e-5).expect("c");
    c.resistor("out", "0", 2.0).expect("r");
    matches_the_settled_run(&c, period, 100, &settings(period, 1e-7));
    // The first step is of first order: a step longer than the edge would show.
    let fixed = Settings {
        adaptive: false,
        ..settings(period, 2e-9)
    };
    matches_the_settled_run(&c, period, 60, &fixed);
}

/// A switch with hysteresis that is on at the end of the period and at its start.
#[test]
fn a_switch_starts_as_it_ended() {
    let period = 1e-3;
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(5e-4, period), "").expect("v");
    c.resistor("in", "c", 1e3).expect("r");
    c.capacitor("c", "0", 4e-7).expect("c");
    c.voltage("p", "0", dc(10.0), "").expect("p");
    c.voltage_switch("p", "out", "c", "0", 10.0, 1e6, 2.5, 1.0, false)
        .expect("switch");
    c.resistor("out", "0", 1e3).expect("load");
    c.capacitor("out", "0", 2e-6).expect("c2");
    matches_the_settled_run(&c, period, 40, &settings(period, 2e-6));
}

/// Two independent low-passes: the matrix is diagonal with `exp(-T / tau)`.
#[test]
fn the_matrix_of_two_low_passes_is_known() {
    let mut c = Circuit::new();
    c.voltage("in", "0", pulse(4e-5, 1e-4), "").expect("v");
    for (net, farads) in [("a", 1e-7), ("b", 1e-5)] {
        c.resistor("in", net, 1e3).expect("r");
        c.capacitor(net, "0", farads).expect("c");
    }
    let s = settings(1e-3, 1e-6);
    let found = c.shoot(&s, &ShootSettings::new(1e-4)).expect("solution");
    assert_eq!(found.states, ["v(a)", "v(b)"]);
    let want = [[exp(-1.0), 0.0], [0.0, exp(-0.01)]];
    for (row, want) in found.phi.iter().zip(&want) {
        for (a, b) in row.iter().zip(want) {
            assert!((a - b).abs() < 1e-4, "{:?}", found.phi);
        }
    }
}

#[test]
fn wrong_settings_are_refused() {
    let mut c = Circuit::new();
    c.voltage("a", "0", dc(1.0), "").expect("v");
    c.resistor("a", "0", 1.0).expect("r");
    let s = settings(1e-3, 1e-6);
    let usual = ShootSettings::new(1e-4);
    let period = "E0362: shooting: period must be > 0";
    let other = "invalid shooting settings";
    let with = |change: &dyn Fn(&mut ShootSettings)| {
        let mut shoot = usual.clone();
        change(&mut shoot);
        c.shoot(&s, &shoot)
            .expect_err("refused")
            .message()
            .to_owned()
    };
    assert_eq!(with(&|s| s.period = f64::NAN), period);
    assert_eq!(with(&|s| s.period = f64::INFINITY), period);
    assert_eq!(with(&|s| s.max_iterations = 0), other);
    assert_eq!(with(&|s| s.rel_tol = 0.0), other);
    // Without any state there is nothing to look for.
    let found = c.shoot(&s, &usual).expect("no state");
    assert_eq!((found.x0.len(), found.iterations), (0, 1));
}

/// Low-pass filters in a chain, each with a state.
fn chain(states: usize, ohms: f64) -> Circuit {
    let mut c = Circuit::new();
    c.voltage("n0", "0", pulse(4e-5, 1e-4), "").expect("v");
    for k in 1..=states {
        let (from, to) = (format!("n{}", k - 1), format!("n{k}"));
        c.resistor(&from, &to, ohms).expect("r");
        c.capacitor(&to, "0", 2e-8).expect("c");
    }
    c
}

/// LoHuWiKa#200: the solution of a chain with `states` states on up to `threads` threads, and how
/// many circuits were built for them; `build` makes these.
fn on_threads(
    states: usize,
    threads: usize,
    build: fn(usize) -> Option<Circuit>,
) -> (ShootResult, usize) {
    let built = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&built);
    let s = Settings {
        threads,
        copies: Some(CircuitCopies::new(move || {
            count.fetch_add(1, Ordering::Relaxed);
            build(states)
        })),
        ..settings(1e-3, 1e-6)
    };
    let found = chain(states, 1e3).shoot(&s, &ShootSettings::new(1e-4));
    (found.expect("solution"), built.load(Ordering::Relaxed))
}

fn bits(r: &ShootResult) -> Vec<u64> {
    let all = r.x0.iter().chain(r.phi.iter().flatten());
    all.chain([&r.residual]).map(|v| v.to_bits()).collect()
}

/// A chain with small voltages at its end, a circuit whose switch closes and opens within the
/// period, and a rectifier. Each with its period and its largest step.
fn mixed(which: usize) -> (Circuit, f64, f64) {
    if which == 0 {
        let mut c = chain(8, 1e3);
        c.resistor("n4", "0", 200.0).expect("load");
        return (c, 1e-4, 1e-6);
    }
    let mut c = Circuit::new();
    let part = if which == 1 {
        c.voltage("in", "0", pulse(5e-4, 1e-3), "").expect("v");
        c.resistor("in", "c", 1e3).expect("r");
        c.capacitor("c", "0", 4e-7).expect("c");
        c.voltage("p", "0", dc(10.0), "").expect("p");
        c.voltage_switch("p", "out", "c", "0", 10.0, 1e6, 2.5, 1.0, false)
    } else {
        let sine = Waveform {
            sine: true,
            high: 10.0,
            freq: 1e3,
            ..Waveform::default()
        };
        c.voltage("in", "0", sine, "").expect("v");
        c.diode("in", "out", 1e-9, 0.03)
    };
    part.expect("part");
    c.resistor("out", "0", 1e3).expect("load");
    c.capacitor("out", "0", 2e-6).expect("c2");
    (c, 1e-3, 2e-6)
}
/// FNV-1a over the bits of the solution: start, matrix and residual.
fn sum(r: &ShootResult) -> u64 {
    let bytes = bits(r).into_iter().flat_map(u64::to_le_bytes);
    bytes.fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The stored values are those of the code before LoHuWiKa#200, which simulated one period after
/// the other.
#[test]
fn threads_give_the_bits_of_one_period_after_the_other() {
    for (which, stored) in [
        0xe13e_4388_0680_763e_u64,
        0xfac6_3763_004e_399c,
        0xc938_1dac_cd43_3a76,
    ]
    .into_iter()
    .enumerate()
    {
        for threads in [1, 2, 3, 8] {
            let (c, period, max_step) = mixed(which);
            let s = Settings {
                threads,
                copies: Some(CircuitCopies::new(move || Some(mixed(which).0))),
                ..settings(period, max_step)
            };
            let found = c.shoot(&s, &ShootSettings::new(period)).expect("solution");
            assert_eq!(sum(&found), stored, "circuit {which}, {threads} threads");
        }
    }
}

/// One thread for the period itself and one per state are enough.
#[test]
fn threads_give_the_same_bits_and_are_not_more_than_needed() {
    for states in [1, 3, 9] {
        let same = |n: usize| Some(chain(n, 1e3));
        let (one, none) = on_threads(states, 1, same);
        assert_eq!(none, 0);
        for threads in [2, 5, 64] {
            let (many, built) = on_threads(states, threads, same);
            assert_eq!(built, threads.min(states + 1) - 1);
            assert_eq!(bits(&many), bits(&one), "{states} {threads}");
        }
    }
}

/// Negative: a thread that got no circuit or a wrong one must not take part.
#[test]
fn a_wrong_copy_of_the_circuit_is_not_used() {
    let (one, _) = on_threads(4, 1, |_| None);
    for wrong in [
        |_| None,
        |n| Some(chain(n, 1.1e3)),
        |n| Some(chain(n + 1, 1e3)),
    ] as [fn(usize) -> Option<Circuit>; 3]
    {
        let (many, built) = on_threads(4, 4, wrong);
        assert_eq!((built, bits(&many)), (3, bits(&one)));
    }
}
