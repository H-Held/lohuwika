// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! A circuit the compiled solver does not know runs on the general solver: same bits,
//! reason in `Table::fallback` (LoHuWiKa#162 R6, check C9).
#![allow(clippy::unwrap_used)]

use lohuwika_core::sim::circuit::{BjtParams, Circuit, LteMethod, Method, Settings, Waveform};

/// Common-emitter stage; `vaf` > 0 adds the Early effect.
fn stage(vaf: f64) -> Circuit {
    let mut c = Circuit::new();
    let dc = Waveform {
        high: 5.0,
        ..Waveform::default()
    };
    let input = Waveform {
        low: 0.6,
        high: 0.8,
        rise: 1e-4,
        fall: 1e-4,
        on: 5e-4,
        period: 1e-3,
        ..Waveform::default()
    };
    c.voltage("vcc", "0", dc, "i(v1)").unwrap();
    c.voltage("in", "0", input, "").unwrap();
    c.resistor("in", "b", 1e3).unwrap();
    c.resistor("vcc", "c", 1e3).unwrap();
    let m = BjtParams {
        vaf,
        cje: 1e-12,
        ..BjtParams::default()
    };
    c.npn_model("c", "b", "0", &m).unwrap();
    c
}

/// The settings of `lohuwika run`.
fn settings(compiled: bool) -> Settings {
    Settings {
        stop: 3e-3,
        max_step: 1e-5,
        adaptive: true,
        lte_method: LteMethod::Predictor,
        newton_max: 10,
        newton_cut: 8.0,
        predict_guess: true,
        compiled,
        ..Settings::default()
    }
}

// TC-163-1: this test asserted the fallback `Early effect` (LoHuWiKa#162 R6, C9). LoHuWiKa#163
// R1 compiles the Early effect: the stage now runs compiled and stays within the limit of R3.
// The fallback with the same bits is checked with a setting the compiled solver still
// leaves to the general one (`integration method`), below.
#[test]
fn early_effect_runs_compiled_within_the_limit() {
    let mut c = stage(50.0);
    // A second stage also with the reverse Early voltage (only reachable through this API).
    let m = BjtParams {
        vaf: 80.0,
        var: 20.0,
        cje: 1e-12,
        ..BjtParams::default()
    };
    c.resistor("vcc", "c2", 1e3).unwrap();
    c.npn_model("c2", "b", "0", &m).unwrap();
    let s = settings(true);
    let table = c.run_table(&s).unwrap();
    assert_eq!(table.fallback, None);
    let compiled = table.into_samples();
    let general = c.run(&settings(false)).unwrap();
    // Steps may differ with the last digits of the derivatives: compare with the general
    // solution interpolated linearly between its points.
    let mut worst = 0.0_f64;
    for k in 1..general.nodes.len() {
        let top = general
            .samples
            .iter()
            .map(|x| x.volts[k].abs())
            .fold(0.0, f64::max);
        let limit = 10.0 * (s.rel_tol * top + s.abs_tol);
        for a in &compiled.samples {
            let i = general.samples.partition_point(|b| b.time < a.time);
            let b = &general.samples[i.min(general.samples.len() - 1)];
            let want = if i == 0 || b.time == a.time {
                b.volts[k]
            } else {
                let p = &general.samples[i - 1];
                let f = (a.time - p.time) / (b.time - p.time);
                p.volts[k] + f * (b.volts[k] - p.volts[k])
            };
            worst = worst.max((a.volts[k] - want).abs() / limit);
        }
    }
    println!("worst error {worst} of the limit");
    assert!(worst <= 1.0, "error {worst} of the limit");
}

/// Cleanup 203 (T1): a PNP stage with forward and reverse Early voltage runs compiled and stays
/// within the limit of LoHuWiKa#163 R3 against the general solver (the NPN test above does not
/// reach the signs of the PNP stamps).
#[test]
fn pnp_early_effect_runs_compiled_within_the_limit() {
    let mut c = Circuit::new();
    let dc = Waveform {
        high: 5.0,
        ..Waveform::default()
    };
    // Base 0.6 V to 0.8 V below the emitter at 5 V.
    let input = Waveform {
        low: 4.4,
        high: 4.2,
        rise: 1e-4,
        fall: 1e-4,
        on: 5e-4,
        period: 1e-3,
        ..Waveform::default()
    };
    c.voltage("vcc", "0", dc, "i(v1)").unwrap();
    c.voltage("in", "0", input, "").unwrap();
    c.resistor("in", "b", 1e3).unwrap();
    c.resistor("c", "0", 1e3).unwrap();
    let m = BjtParams {
        vaf: 30.0,
        var: 10.0,
        cje: 1e-12,
        ..BjtParams::default()
    };
    c.pnp_model("c", "b", "vcc", &m).unwrap();
    let s = settings(true);
    let table = c.run_table(&s).unwrap();
    assert_eq!(table.fallback, None);
    let compiled = table.into_samples();
    let general = c.run(&settings(false)).unwrap();
    let mut worst = 0.0_f64;
    for k in 1..general.nodes.len() {
        let top = general
            .samples
            .iter()
            .map(|x| x.volts[k].abs())
            .fold(0.0, f64::max);
        let limit = 10.0 * (s.rel_tol * top + s.abs_tol);
        for a in &compiled.samples {
            let i = general.samples.partition_point(|b| b.time < a.time);
            let b = &general.samples[i.min(general.samples.len() - 1)];
            let want = if i == 0 || b.time == a.time {
                b.volts[k]
            } else {
                let p = &general.samples[i - 1];
                let f = (a.time - p.time) / (b.time - p.time);
                p.volts[k] + f * (b.volts[k] - p.volts[k])
            };
            worst = worst.max((a.volts[k] - want).abs() / limit);
        }
    }
    // The stage switches: the collector swings by volts, not only by noise.
    let vc = general.nodes.iter().position(|n| n == "c").unwrap();
    let swing = general
        .samples
        .iter()
        .map(|x| x.volts[vc])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(swing > 1.0, "collector at most {swing} V");
    assert!(worst <= 1.0, "error {worst} of the limit");
}

#[test]
// TC-364-1: Gear alone runs compiled now (LoHuWiKa#364 R4, `compiled_parts.rs`). With the fast
// mode, which only the Rust API still combines with it, it stays on the general solver.
fn gear_in_fast_mode_runs_on_the_general_solver_with_the_same_bits() {
    // RC low pass (the transistor stage needs more than the step limit with Gear, also on
    // the general solver).
    let mut c = Circuit::new();
    let input = Waveform {
        high: 1.0,
        rise: 1e-4,
        fall: 1e-4,
        on: 5e-4,
        period: 1e-3,
        ..Waveform::default()
    };
    c.voltage("in", "0", input, "").unwrap();
    c.resistor("in", "out", 1e3).unwrap();
    c.capacitor("out", "0", 1e-7).unwrap();
    let gear = |compiled| Settings {
        method: Method::BDF2,
        ..settings(compiled)
    };
    let mut fast = gear(true);
    fast.set_fast(
        2,
        2e-5,
        Some(fast.rel_tol),
        Some(fast.abs_tol),
        fast.max_step,
    );
    let table = c.run_table(&fast).unwrap();
    assert_eq!(
        (table.fallback, table.fast),
        (Some("integration method"), None)
    );
    let got = table.into_samples();
    let want = c.run(&gear(false)).unwrap();
    assert!(want.samples.len() > 100);
    assert_eq!(got.samples, want.samples);
    assert_eq!(c.run_table(&gear(true)).unwrap().fallback, None);
}

#[test]
fn the_same_stage_without_early_effect_is_compiled() {
    let c = stage(0.0);
    let table = c.run_table(&settings(true)).unwrap();
    assert_eq!(table.fallback, None);
}
