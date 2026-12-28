// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#109: inductor types in the engine, driven by the generic library parts.
//! Checks C3 to C9 of `tickets/109-inductor-types/eval.md`.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

use std::path::{Path, PathBuf};

use lohuwika_core::magnetics::{FerriteBead, InductorCurve};
use lohuwika_core::sim::circuit::{Circuit, Settings, SimResult, Waveform, Winding};
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::part::{check_part_file, modified_wheeler, InductorInfo, CONSTRUCTIONS};

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

/// `[inductor]` of a library part; the part must validate without diagnostics.
fn part(id: &str) -> InductorInfo {
    let path = library().join("parts").join(format!("{id}.toml"));
    let mut diags = Diagnostics::new();
    let info = check_part_file(&path.to_string_lossy(), id, &mut diags);
    assert_eq!(diags.errors(), 0, "{id} has errors");
    info.inductor
        .unwrap_or_else(|| panic!("{id} has no [inductor]"))
}

fn fixed(stop: f64, max_step: f64) -> Settings {
    Settings {
        stop,
        max_step,
        adaptive: false,
        ..Settings::default()
    }
}

fn dc(volts: f64) -> Waveform {
    Waveform {
        low: volts,
        high: volts,
        ..Waveform::default()
    }
}

/// 1 V across the inductor from 0 A: the current ramps up to past `peak`. Returns the run.
fn ramp(curve: InductorCurve, peak: f64) -> SimResult {
    // The flux reaches curve.flux(peak) after that many seconds at 1 V.
    let stop = 1.01 * curve.flux(peak);
    let mut c = Circuit::new();
    c.voltage("a", "0", dc(1.0), "").unwrap();
    c.saturable_inductor("a", "0", curve, "L").unwrap();
    c.run(&fixed(stop, stop / 4000.0)).unwrap()
}

/// Effective inductance V dt / di (V = 1 V) at the first sample with i >= amps.
fn l_at(r: &SimResult, amps: f64) -> f64 {
    let k = r
        .samples
        .iter()
        .position(|s| s.amps[0] >= amps)
        .unwrap_or_else(|| panic!("ramp does not reach {amps} A"));
    let (s0, s1) = (&r.samples[k - 1], &r.samples[k]);
    (s1.time - s0.time) / (s1.amps[0] - s0.amps[0])
}

// ---------------------------------------------------------------- C3, C4

#[test]
fn c3_gapped_ferrite_falls_slowly_ungapped_sharply() {
    let gapped = part("generic_inductor_gapped_ferrite");
    let ungapped = part("generic_inductor_drum_shielded");
    assert_eq!(ungapped.gap_position.as_deref(), Some("none"));
    assert_eq!(gapped.gap_position.as_deref(), Some("center_leg"));

    let rated = gapped.rated_current.unwrap();
    let curve = InductorCurve::new("gapped", &gapped.l_vs_current).unwrap();
    let r = ramp(curve, 1.5 * rated);
    let l0 = l_at(&r, 0.01 * rated);
    let lr = l_at(&r, rated);
    assert!((l0 - 10e-6).abs() < 0.01 * 10e-6, "L(0) = {l0}");
    assert!(lr / l0 > 0.9, "gapped: L(rated)/L(0) = {}", lr / l0);

    let rated = ungapped.rated_current.unwrap();
    let curve = InductorCurve::new("ungapped", &ungapped.l_vs_current).unwrap();
    let r = ramp(curve, 1.3 * rated);
    let l0 = l_at(&r, 0.01 * rated);
    let l12 = l_at(&r, 1.2 * rated);
    assert!(l12 / l0 < 0.5, "ungapped: L(1.2 rated)/L(0) = {}", l12 / l0);
    // The ramp ends below the last table point (3 A): no notice.
    assert!(r.notices.is_empty(), "{:?}", r.notices);
}

#[test]
fn c3_saturable_inductor_integrates_the_flux_of_the_table() {
    // 1 V for 25 us across 10 uH (to 1 A) falling to 5 uH at 2 A: the flux of 25 uWb is
    // reached at i with 10 + 7.5 (i = 2 A) ... solved exactly: phi(i) = 10u + (10u + L(i))/2 (i - 1).
    let curve = InductorCurve::new("L1", &[(0.0, 10e-6), (1.0, 10e-6), (2.0, 5e-6)]).unwrap();
    let mut c = Circuit::new();
    c.voltage("a", "0", dc(1.0), "").unwrap();
    c.saturable_inductor("a", "0", curve.clone(), "L1").unwrap();
    let r = c.run(&fixed(15e-6, 5e-9)).unwrap();
    let i = r.samples.last().unwrap().amps[0];
    assert!(
        (curve.flux(i) - 15e-6).abs() < 1e-9,
        "flux {} at {i} A",
        curve.flux(i)
    );
    assert!(i > 1.5 && i < 2.0, "{i}");
}

#[test]
fn c4_rising_table_is_e1370() {
    let err = InductorCurve::new("L1", &[(0.0, 10e-6), (1.0, 9e-6), (2.0, 9.5e-6)]).unwrap_err();
    assert_eq!(
        err.message(),
        "error E1370: L1: l_vs_current must not rise with current"
    );
}

#[test]
fn current_above_the_table_uses_the_last_point_and_notes_once() {
    let curve = InductorCurve::new("L1", &[(0.0, 10e-6), (1.0, 5e-6)]).unwrap();
    let r = ramp(curve, 3.0);
    assert_eq!(r.notices.len(), 1, "{:?}", r.notices);
    assert!(
        r.notices[0].starts_with("L1: current 1.")
            && r.notices[0].ends_with(
                " A above the last l_vs_current point (1 A); inductance of the last point used"
            ),
        "{:?}",
        r.notices
    );
    let l = l_at(&r, 2.5);
    assert!((l - 5e-6).abs() < 1e-3 * 5e-6, "{l}");
}

// ---------------------------------------------------------------- C5, C6

/// Peak-to-peak current of winding 1 in the last period of an ideal two-phase buck.
fn two_phase_ripple(l: f64, dcr: f64, k: Option<f64>) -> f64 {
    let (vin, period, duty) = (12.0, 2e-6, 0.5);
    let edge = 1e-9;
    let mut c = Circuit::new();
    for (node, delay) in [("sw1", 0.0), ("sw2", period / 2.0)] {
        let w = Waveform {
            pulse: true,
            low: 0.0,
            high: vin,
            delay,
            rise: edge,
            fall: edge,
            on: duty * period - edge,
            period,
            ..Waveform::default()
        };
        c.voltage(node, "0", w, "").unwrap();
    }
    c.voltage("out", "0", dc(duty * vin), "").unwrap();
    let w1 = Winding {
        a: "sw1",
        b: "m1",
        henries: l,
        probe: "L1",
    };
    let w2 = Winding {
        a: "sw2",
        b: "m2",
        henries: l,
        probe: "L2",
    };
    match k {
        Some(k) => c.coupled_inductors(w1, w2, k).unwrap(),
        None => {
            c.inductor(w1.a, w1.b, l, w1.probe).unwrap();
            c.inductor(w2.a, w2.b, l, w2.probe).unwrap();
        }
    }
    c.resistor("m1", "out", dcr).unwrap();
    c.resistor("m2", "out", dcr).unwrap();
    let periods = 30.0;
    let r = c.run(&fixed(periods * period, period / 400.0)).unwrap();
    let last: Vec<f64> = r
        .samples
        .iter()
        .filter(|s| s.time >= (periods - 1.0) * period)
        .map(|s| s.amps[0])
        .collect();
    let max = last.iter().copied().fold(f64::MIN, f64::max);
    let min = last.iter().copied().fold(f64::MAX, f64::min);
    max - min
}

#[test]
fn c5_inverse_coupling_lowers_the_phase_ripple() {
    let cp = part("generic_inductor_coupled");
    let k = cp.coupling.unwrap();
    assert_eq!(k, -0.6);
    let (l, dcr) = (3e-6, 5e-3);
    let single = two_phase_ripple(l, dcr, None);
    let coupled = two_phase_ripple(l, dcr, Some(k));
    // Henry's note: about 2 A with single inductors.
    assert!((single - 2.0).abs() < 0.1, "single {single}");
    let ratio = coupled / single;
    // Ideal ratio at D = 0.5: (1 - D + k D) / ((1 - k^2)(1 - D)) = 0.625 (see
    // docs/parts/inductors.md); the DCR lowers it slightly.
    assert!((ratio - 0.625).abs() < 0.02 * 0.625, "ratio {ratio}");
    // eval.md C5 (LoHuWiKa#136, decisions/closed/2026-12-11-109-coupled-ripple-ratio.md):
    // 0.625 +-10 %.
    assert!(coupled < single);
    assert!((0.5625..=0.6875).contains(&ratio), "ratio {ratio}");
}

#[test]
fn c6_coupling_of_one_is_e1371() {
    let mut c = Circuit::new();
    let w = |a: &'static str, p: &'static str| Winding {
        a,
        b: "0",
        henries: 1e-6,
        probe: p,
    };
    let err = c
        .coupled_inductors(w("a", "L1"), w("b", "L2"), 1.0)
        .unwrap_err();
    assert_eq!(
        err.message(),
        "error E1371: L1: coupling k must satisfy |k| < 1"
    );
    let err = c
        .coupled_inductors(w("a", "L1"), w("b", "L2"), -1.0)
        .unwrap_err();
    assert_eq!(
        err.message(),
        "error E1371: L1: coupling k must satisfy |k| < 1"
    );
    // Nothing was added.
    assert!(c.current_names().is_empty());
}

// ---------------------------------------------------------------- C7, C8

fn bead() -> FerriteBead {
    let b = part("generic_ferrite_bead");
    FerriteBead::new(
        "FB1",
        &b.z_vs_frequency,
        &b.z_vs_current,
        b.z_reference_frequency.unwrap(),
    )
    .unwrap()
}

#[test]
fn c7_bead_derating_at_100_mhz() {
    let b = part("generic_ferrite_bead");
    let rated = b.rated_current.unwrap();
    let mut fb = bead();
    for (amps, ohms) in [(0.0, 105.0), (1.0, 15.0), (rated, 4.0)] {
        let z = fb.impedance(100e6, amps);
        assert!((z - ohms).abs() <= 0.1 * ohms, "{amps} A: {z} Ohm");
    }
    assert!(fb.notices().is_empty());
}

#[test]
fn c7_bead_uses_the_dc_operating_current() {
    use lohuwika_core::sim::circuit::OpOutcome;
    // 5 V into 5 Ohm through the bead DCR (50 mOhm): about 0.99 A.
    let mut c = Circuit::new();
    c.voltage("in", "0", dc(5.0), "V1").unwrap();
    c.resistor("in", "mid", 0.05).unwrap();
    c.resistor("mid", "0", 5.0).unwrap();
    let OpOutcome::Converged(op) = c.operating_point(&Settings::default()).unwrap() else {
        panic!("operating point");
    };
    let amps = op.currents[0].1.abs();
    assert!((amps - 0.990).abs() < 0.001, "{amps}");
    let z = bead().impedance(100e6, amps);
    assert!((z - 15.0).abs() <= 1.5, "{z}");
}

#[test]
fn c8_bead_above_the_table_uses_the_last_point_and_notes_once() {
    let mut fb = bead();
    let z1 = fb.impedance(100e6, 4.0);
    let z2 = fb.impedance(100e6, 5.0);
    assert!(
        (z1 - 4.0).abs() < 1e-12 && (z2 - 4.0).abs() < 1e-12,
        "{z1} {z2}"
    );
    assert_eq!(
        fb.notices(),
        ["FB1: current 4 A above the last z_vs_current point (3 A); impedance of the last point used"]
    );
}

#[test]
fn bead_with_bad_table_is_rejected() {
    let err = FerriteBead::new("FB1", &[], &[], 100e6).unwrap_err();
    assert_eq!(
        err.message(),
        "FB1: bead tables need positive values and strictly increasing x"
    );
}

/// LoHuWiKa#131 R2: every library part with `z_vs_frequency` that passes the validator
/// builds a `FerriteBead`.
#[test]
fn every_valid_library_bead_builds() {
    let mut beads = 0;
    for entry in std::fs::read_dir(library().join("parts")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("toml") {
            continue;
        }
        let id = path.file_stem().unwrap().to_string_lossy().into_owned();
        let mut diags = Diagnostics::new();
        let info = check_part_file(&path.to_string_lossy(), &id, &mut diags);
        let Some(ind) = info.inductor.filter(|i| !i.z_vs_frequency.is_empty()) else {
            continue;
        };
        assert_eq!(diags.errors(), 0, "{id} has errors");
        FerriteBead::new(
            &id,
            &ind.z_vs_frequency,
            &ind.z_vs_current,
            ind.z_reference_frequency.unwrap_or(100e6),
        )
        .unwrap_or_else(|e| panic!("{id}: {}", e.message()));
        beads += 1;
    }
    assert!(beads >= 1, "no bead in the library");
}

/// LoHuWiKa#131 R1: a table starting at 0 Hz fails the validator (E0033) and the engine.
#[test]
fn bead_at_zero_hertz_fails_validator_and_engine() {
    let path = library().join("tests/invalid/E0033_bead_zero_frequency.toml");
    let mut diags = Diagnostics::new();
    let info = check_part_file(&path.to_string_lossy(), "generic_test_inductor", &mut diags);
    assert_eq!(diags.errors(), 1);
    // The validator drops the table on error.
    assert!(info.inductor.unwrap().z_vs_frequency.is_empty());
    let err = FerriteBead::new("FB1", &[(0.0, 5.0), (10e6, 40.0)], &[], 100e6).unwrap_err();
    assert_eq!(
        err.message(),
        "FB1: bead tables need positive values and strictly increasing x"
    );
}

// ---------------------------------------------------------------- C9, C1

#[test]
fn c9_spiral_inductance_from_geometry() {
    let s = part("generic_inductor_pcb_spiral").spiral.unwrap();
    // Hand calculation: d_avg = 19.75 mm, rho = 20.5 / 39.5 = 0.51899;
    // L = 2.34 * 4e-7 pi * 196 * 0.01975 / (1 + 2.75 * 0.51899) = 4.6897 uH.
    let hand = 2.34 * 4e-7 * std::f64::consts::PI * 196.0 * 0.01975 / (1.0 + 2.75 * 20.5 / 39.5);
    let l = s.inductance().unwrap();
    assert!((l - hand).abs() <= 0.05 * hand, "{l} vs {hand}");
    assert!((l - 4.7e-6).abs() <= 0.05 * 4.7e-6, "{l}");
}

#[test]
fn c14_spiral_with_outer_not_above_inner_has_no_inductance() {
    assert_eq!(modified_wheeler("square", 5.0, 0.010, 0.008), None);
    assert_eq!(modified_wheeler("square", 5.0, 0.010, 0.010), None);
    assert_eq!(modified_wheeler("circle", 5.0, 0.004, 0.010), None);
}

#[test]
fn c1_one_library_part_per_construction() {
    let dir = library().join("parts");
    let mut found: Vec<String> = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(id) = name.strip_suffix(".toml") {
            let path = e.path();
            let mut diags = Diagnostics::new();
            let info = check_part_file(&path.to_string_lossy(), id, &mut diags);
            assert_eq!(diags.errors(), 0, "{id}");
            if let Some(ind) = info.inductor {
                assert!(id.starts_with("generic_"), "{id}");
                found.push(ind.construction);
            }
        }
    }
    found.sort();
    let mut want: Vec<String> = CONSTRUCTIONS.iter().map(|s| s.to_string()).collect();
    want.sort();
    assert_eq!(found, want);
}

// ---------------------------------------------------------------- LoHuWiKa#316

/// Tables for devices that are in the circuit already: wrong devices are refused, nothing changes.
#[test]
fn tables_need_an_inductor_and_a_parallel_resistor() {
    let curve = InductorCurve::new("L1", &[(0.0, 10e-6), (2.0, 5e-6)]).expect("table");
    let mut c = Circuit::new();
    for net in ["a", "b", "c"] {
        c.inductor(net, "0", 10e-6, "").expect("inductor");
    }
    c.resistor("a", "0", 120.0).expect("resistor");
    c.couple(0, 1, 0.5).expect("coupling");
    c.saturate(2, curve.clone()).expect("free inductor");
    let before = c.describe_json();
    // Coupled, with a curve already, a resistor, no device.
    for device in [0, 1, 2, 3, 4] {
        let err = c.saturate(device, curve.clone()).expect_err("refused");
        let want = "saturate needs a linear inductor without coupling";
        assert_eq!(err.message(), want, "{device}");
    }
    for (l, r) in [(3, 3), (0, 1), (0, 4)] {
        let err = c.ferrite_bead(l, r, bead(), [1e-6, 120.0]);
        let want = "ferrite_bead needs an inductor and a resistor";
        assert_eq!(err.expect_err("refused").message(), want, "{l} {r}");
    }
    let err = c.ferrite_bead(0, 3, bead(), [0.0, 120.0]);
    let want = "ferrite_bead needs positive finite nominal values";
    assert_eq!(err.expect_err("refused").message(), want);
    assert_eq!(c.describe_json(), before);
}
