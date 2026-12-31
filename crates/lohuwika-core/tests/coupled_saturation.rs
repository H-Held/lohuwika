// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#328: coupled windings that saturate (`Circuit::couple_saturating`), on the compiled
//! and the general solver. References: the flux of the table by hand, never the engine.
#![allow(clippy::unwrap_used)]

use lohuwika_core::magnetics::InductorCurve;
use lohuwika_core::sim::circuit::{Circuit, LteMethod, Settings, SimResult, Waveform};

/// Table in A and H; flux 20 uVs at 2 A, 35 uVs at 4 A, 5 uH above.
const TABLE: [(f64, f64); 3] = [(0.0, 10e-6), (2.0, 10e-6), (4.0, 5e-6)];

/// Flux of the table by its trapezoids, odd in the current.
fn flux(amps: f64) -> f64 {
    let x = amps.abs();
    let middle = (x - 2.0).clamp(0.0, 2.0);
    let sum = 10e-6 * x.min(2.0) + middle * (10e-6 - 1.25e-6 * middle) + 5e-6 * (x - 4.0).max(0.0);
    sum.copysign(amps)
}

/// Fluxes of both windings: `n` turns of winding 2 per turn of winding 1.
fn fluxes(k: f64, n: f64, i1: f64, i2: f64) -> [f64; 2] {
    let common = k.abs() * flux(i1 + n.copysign(k) * i2);
    let leak = 1.0 - k.abs();
    [
        leak * flux(i1) + common,
        n * leak * flux(n * i2) + n.copysign(k) * common,
    ]
}

fn curve() -> InductorCurve {
    InductorCurve::new("L1", &TABLE).unwrap()
}

fn settings(stop: f64, max_step: f64) -> [Settings; 2] {
    [true, false].map(|compiled| Settings {
        stop,
        max_step,
        adaptive: true,
        rel_tol: 1e-6,
        lte_method: LteMethod::Predictor,
        compiled,
        ..Settings::default()
    })
}

/// Source at winding 1, sinusoidal current of `amps` out of a source into winding 2.
fn driven(k: f64, n: f64, volts: f64, amps: f64, hz: f64) -> Circuit {
    let mut c = Circuit::new();
    let wave = Waveform {
        sine: true,
        high: volts,
        freq: 10e3,
        phase: 90.0,
        ..Waveform::default()
    };
    c.voltage("p", "0", wave, "").unwrap();
    let wave = Waveform {
        sine: true,
        high: amps,
        freq: hz,
        ..Waveform::default()
    };
    c.inductor("p", "0", 10e-6, "i1").unwrap();
    c.inductor("s", "0", 10e-6 * n * n, "i2").unwrap();
    c.couple_saturating(1, 2, k, curve(), "L2").unwrap();
    c.current_wave("0", "s", wave).unwrap();
    c
}

fn columns(c: &Circuit, r: &SimResult) -> Vec<[f64; 5]> {
    let node = |name: &str| c.node_names().iter().position(|n| n == name).unwrap();
    let (p, s) = (node("p"), node("s"));
    let rows = r.samples.iter();
    rows.map(|r| [r.time, r.volts[p], r.volts[s], r.amps[0], r.amps[1]])
        .collect()
}

const COUPLINGS: [f64; 7] = [-1.0, -0.6, -0.1, 0.0, 0.3, 0.6, 1.0];

/// The volt-seconds of each winding are its flux in every row, for every coupling and with
/// different turns.
#[test]
fn both_windings_follow_the_flux_of_the_table() {
    for k in COUPLINGS {
        for n in [1.0, 2.0] {
            let c = driven(k, n, 2.5, 5.0 / n, 20e3);
            for s in settings(200e-6, 50e-9) {
                let rows = columns(&c, &c.run(&s).unwrap());
                let mut second = 0.0_f64;
                let (mut worst, mut linear) = (0.0_f64, 0.0_f64);
                for w in rows.windows(2) {
                    let dt = w[1][0] - w[0][0];
                    // Integral of the cosine at winding 1.
                    let rate = std::f64::consts::TAU * 10e3;
                    let volt_seconds = 2.5 / rate * lohuwika_math::sin(rate * w[1][0]);
                    let [phi, _] = fluxes(k, n, w[1][3], w[1][4]);
                    worst = worst.max((volt_seconds - phi).abs());
                    let m = k * n * 10e-6;
                    linear = linear.max((volt_seconds - 10e-6 * w[1][3] - m * w[1][4]).abs());
                    // The voltage of a current-driven winding is the slope of its flux.
                    let before = fluxes(k, n, w[0][3], w[0][4])[1];
                    let after = fluxes(k, n, w[1][3], w[1][4])[1];
                    let missing = after - before - 0.5 * dt * (w[0][2] + w[1][2]);
                    // The row at 0 s is the circuit before the cosine starts.
                    if w[0][0] > 0.0 {
                        second = second.max(missing.abs());
                    }
                }
                let what = format!("k = {k}, n = {n}, compiled: {}", s.compiled);
                assert!(worst < 0.03e-6, "{what}: {worst} Vs");
                assert!(second < 0.03e-6, "{what}: winding 2: {second} Vs");
                // Constant inductances are far away from that.
                assert!(linear > 2e-6, "{what}: {linear} Vs");
            }
        }
    }
}

/// R2: both windings driven over a closed cycle take no energy.
#[test]
fn a_closed_cycle_has_no_net_energy() {
    for k in COUPLINGS {
        let c = driven(k, 1.0, 2.5, 5.0, 20e3);
        for s in settings(100e-6, 20e-9) {
            let rows = columns(&c, &c.run(&s).unwrap());
            let (mut energy, mut top) = (0.0, 0.0_f64);
            for w in rows.windows(2) {
                let half = 0.5 * (w[1][0] - w[0][0]);
                for (v, i) in [(1, 3), (2, 4)] {
                    energy += half * 0.5 * (w[0][v] + w[1][v]) * (w[0][i] + w[1][i]);
                }
                top = top.max(energy);
            }
            let what = format!("k = {k}, compiled: {}", s.compiled);
            let end = rows.last().unwrap();
            assert!(
                end[3].abs() < 0.02 && end[4].abs() < 1e-3,
                "{what}: {end:?}"
            );
            assert!(top > 20e-6, "{what}: {top} J");
            assert!(energy.abs() < 1e-3 * top, "{what}: {energy} J of {top} J");
        }
    }
}

/// One notice per winding and one for the sum of the currents.
#[test]
fn a_current_beyond_the_table_is_noted_once_per_flux() {
    let c = driven(0.5, 1.0, 5.0, 6.0, 10e3);
    let texts = settings(100e-6, 100e-9).map(|s| {
        let mut names: Vec<String> = c.run(&s).unwrap().notices;
        for n in &mut names {
            assert!(
                n.contains(" A above the last l_vs_current point (4 A);"),
                "{n}"
            );
            n.truncate(n.find(':').unwrap());
        }
        names.sort();
        names
    });
    for t in texts {
        assert_eq!(t, ["L1", "L1 with L2", "L2"]);
    }
}

/// A flat table gives the rows of constant coupled inductors.
#[test]
fn a_flat_table_is_a_constant_inductance() {
    let circuit = |flat: bool| {
        let mut c = Circuit::new();
        let wave = Waveform {
            sine: true,
            high: 1.0,
            freq: 100e3,
            ..Waveform::default()
        };
        c.voltage("p", "0", wave, "").unwrap();
        c.inductor("p", "0", 10e-6, "i1").unwrap();
        c.inductor("s", "0", 40e-6, "i2").unwrap();
        if flat {
            let table = InductorCurve::new("L1", &[(0.0, 10e-6), (9.0, 10e-6)]).unwrap();
            c.couple_saturating(1, 2, -0.6, table, "L2").unwrap();
        } else {
            c.couple(1, 2, -0.6).unwrap();
        }
        c.resistor("s", "0", 10.0).unwrap();
        c
    };
    for s in settings(20e-6, 20e-9) {
        let [flat, plain] = [true, false].map(|f| {
            let c = circuit(f);
            columns(&c, &c.run(&s).unwrap())
        });
        assert_eq!(flat.len(), plain.len());
        for (a, b) in flat.iter().zip(&plain) {
            for (a, b) in a.iter().zip(b) {
                assert!((a - b).abs() < 1e-7, "{a} {b}");
            }
        }
    }
}

#[test]
fn wrong_couplings_change_nothing() {
    let mut c = Circuit::new();
    for (node, henries) in [("a", 10e-6), ("b", 10e-6), ("c", 10e-6)] {
        c.inductor(node, "0", henries, "").unwrap();
    }
    c.resistor("a", "0", 1.0).unwrap();
    c.couple(1, 2, 0.5).unwrap();
    let before = c.describe_json();
    for k in [1.001, -1.5, f64::NAN] {
        let e = c.couple_saturating(0, 1, k, curve(), "L2").unwrap_err();
        let want = "couple_saturating: coupling k must satisfy |k| <= 1";
        assert!(e.to_string().contains(want), "{e}");
    }
    for (l1, l2) in [(0, 0), (0, 1), (0, 3), (0, 9)] {
        let e = c.couple_saturating(l1, l2, 0.5, curve(), "L2").unwrap_err();
        let want = "couple_saturating needs two linear inductors without coupling";
        assert!(e.to_string().contains(want), "{l1} {l2}: {e}");
    }
    assert_eq!(c.describe_json(), before);
    assert_eq!(c.value(0), Some(10e-6));
}
