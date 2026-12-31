// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#029: stepwise engine (`Transient`: `start`, `advance_to`, `snapshot`, `restore`,
//! `result`). Check numbers `step029_cNN` follow `tickets/.../029-stepwise-engine/eval.md`.
//! C4 (one flipped state bit is detected) needs private state: unit test
//! `step029_c04_*` in `src/sim/circuit/transient.rs`.
#![allow(clippy::unwrap_used)]

use std::fs;
use std::time::Instant;

use lohuwika_core::sim::circuit::{
    Circuit, GateDriver, LteMethod, Method, Sample, Settings, Snapshot, Transient, WavePoint,
    Waveform, TIME_CONTROL,
};
use lohuwika_core::Error;

fn dc(v: f64) -> Waveform {
    Waveform {
        high: v,
        ..Waveform::default()
    }
}

fn pulse(low: f64, high: f64, delay: f64, rise: f64, fall: f64, on: f64, period: f64) -> Waveform {
    Waveform {
        pulse: true,
        low,
        high,
        delay,
        rise,
        fall,
        on,
        period,
        ..Waveform::default()
    }
}

/// RC low-pass, tau = 1 ms, 1 V step.
fn rc() -> Circuit {
    let mut c = Circuit::new();
    c.voltage("in", "0", dc(1.0), "").unwrap();
    c.resistor("in", "out", 1000.0).unwrap();
    c.capacitor("out", "0", 1e-6).unwrap();
    c
}

fn rc_settings() -> Settings {
    Settings {
        stop: 2e-3,
        max_step: 1e-5,
        ..Settings::default()
    }
}

/// `bench_diode_chain_20` of `examples/bench_circuits.rs` with `n` diodes, adaptive.
fn diode_chain(n: usize) -> Circuit {
    let mut c = Circuit::new();
    c.voltage("P", "0", dc(5.0), "").unwrap();
    c.resistor("P", "d0", 1000.0).unwrap();
    for i in 0..n {
        c.diode(&format!("d{i}"), &format!("d{}", i + 1), 1e-14, 0.02585)
            .unwrap();
    }
    c.resistor(&format!("d{n}"), "0", 100.0).unwrap();
    c
}

fn diode_settings() -> Settings {
    Settings {
        stop: 1e-4,
        max_step: 1e-6,
        adaptive: true,
        ..Settings::default()
    }
}

/// `bench_mos_bank_<n>` of `examples/bench_circuits.rs`.
fn mos_bank(n: usize) -> Circuit {
    let mut c = Circuit::new();
    c.voltage("VDD", "0", dc(12.0), "").unwrap();
    c.voltage(
        "G",
        "0",
        pulse(0.0, 5.0, 10e-6, 100e-9, 100e-9, 50e-6, 100e-6),
        "",
    )
    .unwrap();
    for i in 0..n {
        let d = format!("D{i}");
        c.resistor("VDD", &d, 100.0).unwrap();
        c.nmos(&d, "G", "0", 0.5, 2.0, 0.01).unwrap();
    }
    c
}

fn mos_settings() -> Settings {
    Settings {
        stop: 70e-6,
        max_step: 1e-7,
        method: Method::BackwardEuler,
        ..Settings::default()
    }
}

/// RLC with a pulse source, adaptive trapezoid with the predictor error estimate (state:
/// predictor history `x3`, `previous_h2`, `smooth`).
fn rlc_predictor() -> (Circuit, Settings) {
    let mut c = Circuit::new();
    c.voltage(
        "in",
        "0",
        pulse(0.0, 1.0, 1e-6, 1e-7, 1e-7, 4e-6, 10e-6),
        "I(V1)",
    )
    .unwrap();
    c.resistor("in", "a", 10.0).unwrap();
    c.inductor("a", "out", 1e-5, "I(L1)").unwrap();
    c.capacitor("out", "0", 1e-8).unwrap();
    c.resistor("out", "0", 1e3).unwrap();
    let s = Settings {
        stop: 20e-6,
        max_step: 1e-7,
        adaptive: true,
        lte_method: LteMethod::Predictor,
        ..Settings::default()
    };
    (c, s)
}

/// Gate driver with a 2 us turn-on delay switching an RC load, plus a voltage switch
/// driven by the output; fixed step (settling after each event, LoHuWiKa#137). State: sensed
/// level, scheduled output change, switch states, settling flag.
fn switching() -> (Circuit, Settings) {
    let mut c = Circuit::new();
    c.voltage("VDD", "0", dc(12.0), "").unwrap();
    c.voltage(
        "IN",
        "0",
        pulse(0.0, 3.3, 1e-6, 1e-8, 1e-8, 5e-6, 12e-6),
        "",
    )
    .unwrap();
    let drv = GateDriver {
        delay_on: 2e-6,
        delay_off: 1e-6,
        ..GateDriver::default()
    };
    c.gate_driver("IN", "OUT", "VDD", "0", &drv).unwrap();
    c.resistor("OUT", "L", 100.0).unwrap();
    c.capacitor("L", "0", 1e-9).unwrap();
    c.voltage_switch("VDD", "S", "L", "0", 1.0, 1e9, 6.0, 0.5, false)
        .unwrap();
    c.resistor("S", "0", 50.0).unwrap();
    c.capacitor("S", "0", 1e-10).unwrap();
    let s = Settings {
        stop: 12e-6,
        max_step: 2e-8,
        method: Method::BackwardEuler,
        ..Settings::default()
    };
    (c, s)
}

/// Bits of every sample value: equal vectors mean bit-identical samples.
fn bits(samples: &[Sample]) -> Vec<u64> {
    samples
        .iter()
        .flat_map(|s| {
            std::iter::once(s.time)
                .chain(s.volts.iter().copied())
                .chain(s.amps.iter().copied())
        })
        .map(f64::to_bits)
        .collect()
}

/// Piece ends: 7 pieces of unequal length, the last one ends at `stop`.
fn piece_ends(stop: f64) -> Vec<f64> {
    [0.05, 0.13, 0.31, 0.38, 0.6, 0.83, 1.0]
        .iter()
        .map(|f| f * stop)
        .collect()
}

fn run_pieces(c: &Circuit, s: &Settings, ends: &[f64]) -> Vec<Sample> {
    let mut t = Transient::new();
    t.start(c, s).unwrap();
    for &e in ends {
        t.advance_to(e).unwrap();
        assert_eq!(t.time(), Some(e));
    }
    t.into_result().unwrap().samples
}

fn message(e: &Error) -> &str {
    e.message()
}

// C1 (R1): start, advance_to, result on RC.
#[test]
fn step029_c01_rc_reaches_one_minus_exp_at_tau() {
    let (c, s) = (rc(), rc_settings());
    let mut t = Transient::new();
    assert!(!t.is_started());
    t.start(&c, &s).unwrap();
    assert!(t.is_started());
    assert_eq!(t.time(), Some(0.0));
    assert_eq!(t.result().unwrap().samples.len(), 1, "start records t = 0");
    t.advance_to(1e-3).unwrap();
    let r = t.result().unwrap();
    let last = r.samples.last().unwrap();
    assert!(
        (last.time - 1e-3).abs() < 1e-15,
        "lands on tau: {}",
        last.time
    );
    let v = last.volts[2];
    let want = 1.0 - lohuwika_math::exp(-1.0);
    assert!((v - want).abs() < 1e-3, "v(out) = {v}, want {want}");
}

// R1, R2: `Circuit::run` is one piece to `stop`.
#[test]
fn step029_run_equals_one_piece() {
    for (c, s) in [
        (rc(), rc_settings()),
        (diode_chain(5), diode_settings()),
        (mos_bank(4), mos_settings()),
        rlc_predictor(),
        switching(),
    ] {
        let whole = c.run(&s).unwrap();
        let mut t = Transient::new();
        t.start(&c, &s).unwrap();
        t.advance_to(s.stop).unwrap();
        let piece = t.into_result().unwrap();
        assert_eq!(bits(&piece.samples), bits(&whole.samples));
        assert_eq!(piece.accepted, whole.accepted);
        assert_eq!(piece.rejected, whole.rejected);
        assert_eq!(piece.newton_iterations, whole.newton_iterations);
        assert_eq!(piece.switch_events, whole.switch_events);
        assert_eq!(piece.warning, whole.warning);
        assert_eq!(piece.backend, whole.backend);
    }
}

// C2 (R1, negative): every method before start.
#[test]
fn step029_c02_methods_before_start_fail_with_e0352() {
    let mut t = Transient::new();
    let e = t.advance_to(1e-3).unwrap_err();
    assert_eq!(
        e,
        Error::InvalidArgument("E0352: advance_to called before start".into())
    );
    assert_eq!(
        message(&t.snapshot().unwrap_err()),
        "E0352: snapshot called before start"
    );
    assert_eq!(
        message(&t.result().unwrap_err()),
        "E0352: result called before start"
    );
    let (c, s) = (rc(), rc_settings());
    let mut other = Transient::new();
    other.start(&c, &s).unwrap();
    let snap = other.snapshot().unwrap();
    assert_eq!(
        message(&t.restore(&snap).unwrap_err()),
        "E0352: restore called before start"
    );
    assert_eq!(t.time(), None);
    assert_eq!(
        message(&Transient::new().into_result().unwrap_err()),
        "E0352: result called before start"
    );
    // A failed start leaves the transient not started.
    let bad = Settings {
        stop: -1.0,
        ..Settings::default()
    };
    assert_eq!(
        message(&t.start(&c, &bad).unwrap_err()),
        "invalid solver settings"
    );
    assert_eq!(
        message(&t.advance_to(1e-3).unwrap_err()),
        "E0352: advance_to called before start"
    );
}

// C5 (R3): 7 pieces equal one run with breakpoints at the piece ends.
#[test]
fn step029_c05_seven_pieces_equal_one_run_with_breakpoints() {
    let cases: [(fn() -> Circuit, Settings); 3] = [
        (rc, rc_settings()),
        (|| diode_chain(20), diode_settings()),
        (|| mos_bank(4), mos_settings()),
    ];
    for (build, s) in cases {
        let ends = piece_ends(s.stop);
        let pieces = run_pieces(&build(), &s, &ends);
        let mut reference = build();
        for &e in &ends {
            reference.breakpoint(e).unwrap();
        }
        let whole = reference.run(&s).unwrap();
        assert_eq!(pieces.len(), whole.samples.len());
        assert_eq!(bits(&pieces), bits(&whole.samples));
        // Every piece end is a sample time.
        for &e in &ends {
            assert!(
                pieces.iter().any(|p| (p.time - e).abs() <= 1e-12 * e),
                "no sample at {e}"
            );
        }
    }
}

// R3 also for the predictor, the switching circuit and pieces after an event.
#[test]
fn step029_c05_pieces_with_predictor_and_switch_events() {
    for build in [rlc_predictor, switching] {
        let (c, s) = build();
        let ends = piece_ends(s.stop);
        let pieces = run_pieces(&c, &s, &ends);
        let (mut reference, _) = build();
        for &e in &ends {
            reference.breakpoint(e).unwrap();
        }
        let whole = reference.run(&s).unwrap();
        assert_eq!(bits(&pieces), bits(&whole.samples));
    }
}

// C6 (R3, negative): backwards.
#[test]
fn step029_c06_backwards_fails_with_e0350_state_unchanged() {
    let (c, s) = (rc(), rc_settings());
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(2e-4).unwrap();
    let before = bits(&t.result().unwrap().samples);
    let e = t.advance_to(1e-4).unwrap_err();
    assert_eq!(
        e,
        Error::InvalidArgument(
            "E0350: advance_to: time 0.0001 is before current time 0.0002".into()
        )
    );
    assert_eq!(t.time(), Some(2e-4));
    assert_eq!(bits(&t.result().unwrap().samples), before);
    // The run goes on as without the failed call.
    t.advance_to(s.stop).unwrap();
    let ends = [2e-4, s.stop];
    assert_eq!(
        bits(&t.result().unwrap().samples),
        bits(&run_pieces(&c, &s, &ends))
    );
}

// Edge case: `t` equal to the current time is a no-op without a sample.
#[test]
fn step029_same_time_is_a_no_op() {
    let (c, s) = (rc(), rc_settings());
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(0.0).unwrap();
    assert_eq!(t.result().unwrap().samples.len(), 1);
    t.advance_to(5e-4).unwrap();
    let r = t.result().unwrap().clone();
    t.advance_to(5e-4).unwrap();
    assert_eq!(t.result().unwrap(), &r);
    assert_eq!(t.time(), Some(5e-4));
}

// E0354 (negative): beyond stop, NaN; positive: exactly stop.
#[test]
fn step029_e0354_target_after_stop_or_nan() {
    let (c, s) = (rc(), rc_settings());
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    assert_eq!(
        message(&t.advance_to(3e-3).unwrap_err()),
        "E0354: advance_to: time 0.003 is after stop time 0.002"
    );
    assert_eq!(
        message(&t.advance_to(f64::INFINITY).unwrap_err()),
        "E0354: advance_to: time inf is after stop time 0.002"
    );
    assert_eq!(
        message(&t.advance_to(f64::NAN).unwrap_err()),
        "E0354: advance_to: time must be a number, got NaN"
    );
    assert_eq!(t.result().unwrap().samples.len(), 1, "no step taken");
    t.advance_to(2e-3).unwrap();
    assert_eq!(
        bits(&t.result().unwrap().samples),
        bits(&c.run(&s).unwrap().samples)
    );
}

/// Snapshot at 40 %, run to 100 %, restore, run again: both passes bit-identical.
fn restore_reproduces(c: &Circuit, s: &Settings) {
    let mut t = Transient::new();
    t.start(c, s).unwrap();
    t.advance_to(0.4 * s.stop).unwrap();
    let snap = t.snapshot().unwrap();
    let count = t.result().unwrap().samples.len();
    let ends = [0.55 * s.stop, 0.7 * s.stop, s.stop];
    for &e in &ends {
        t.advance_to(e).unwrap();
    }
    let first = t.result().unwrap().clone();
    t.restore(&snap).unwrap();
    assert_eq!(t.time(), Some(0.4 * s.stop));
    assert_eq!(t.result().unwrap().samples.len(), count);
    for &e in &ends {
        t.advance_to(e).unwrap();
    }
    let second = t.result().unwrap();
    assert_eq!(bits(&second.samples), bits(&first.samples));
    assert_eq!(second.accepted, first.accepted);
    assert_eq!(second.rejected, first.rejected);
    assert_eq!(second.newton_iterations, first.newton_iterations);
    assert_eq!(second.switch_events, first.switch_events);
    assert_eq!(second.matrix_reuses, first.matrix_reuses);
}

// C7 (R4): restore reproduces the run, also with matrix and LU reuse and sparse LU.
#[test]
fn step029_c07_restore_reproduces_the_run() {
    restore_reproduces(&rc(), &rc_settings());
    restore_reproduces(&diode_chain(20), &diode_settings());
    restore_reproduces(&mos_bank(4), &mos_settings());
    let (c, s) = rlc_predictor();
    restore_reproduces(&c, &s);
    let reuse = Settings {
        reuse_matrix: true,
        reuse_jacobian: true,
        predict_guess: true,
        ..diode_settings()
    };
    restore_reproduces(&diode_chain(20), &reuse);
    let bdf2 = Settings {
        method: Method::BDF2,
        ..diode_settings()
    };
    restore_reproduces(&diode_chain(20), &bdf2);
}

// C8 (R4, negative): snapshot of another circuit.
#[test]
fn step029_c08_snapshot_of_another_circuit_fails_with_e0351() {
    let s = rc_settings();
    let (a, b) = (rc(), rc());
    let mut ta = Transient::new();
    ta.start(&a, &s).unwrap();
    ta.advance_to(5e-4).unwrap();
    let foreign = ta.snapshot().unwrap();
    let mut tb = Transient::new();
    tb.start(&b, &s).unwrap();
    tb.advance_to(1e-3).unwrap();
    let before = tb.result().unwrap().clone();
    let e = tb.restore(&foreign).unwrap_err();
    assert_eq!(
        e,
        Error::InvalidArgument("E0351: restore: snapshot belongs to another circuit".into())
    );
    assert_eq!(tb.result().unwrap(), &before);
    assert_eq!(tb.time(), Some(1e-3));
    tb.advance_to(s.stop).unwrap();
    assert_eq!(
        bits(&tb.result().unwrap().samples),
        bits(&run_pieces(&b, &s, &[1e-3, s.stop]))
    );
}

// C8 (negative): same circuit object, changed after the snapshot.
#[test]
fn step029_c08_changed_circuit_fails_with_e0351() {
    let s = rc_settings();
    let mut c = rc();
    let snap = {
        let mut t = Transient::new();
        t.start(&c, &s).unwrap();
        t.advance_to(5e-4).unwrap();
        t.snapshot().unwrap()
    };
    c.resistor("out", "0", 1e4).unwrap();
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    assert_eq!(
        message(&t.restore(&snap).unwrap_err()),
        "E0351: restore: snapshot belongs to another circuit"
    );
    assert_eq!(t.time(), Some(0.0));
}

// C9 (R4): switches and a gate driver with a scheduled output change at snapshot time.
#[test]
fn step029_c09_restore_reproduces_pending_events() {
    let (c, s) = switching();
    // Input crosses 1.6 V at about 1.005 us; the output follows 2 us later.
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(2e-6).unwrap();
    let events_at_snapshot = t.result().unwrap().switch_events;
    assert_eq!(events_at_snapshot, 0, "output change still scheduled");
    let snap = t.snapshot().unwrap();
    t.advance_to(s.stop).unwrap();
    let first = t.result().unwrap().clone();
    assert!(first.switch_events >= 4, "events: {}", first.switch_events);
    let out = c.node_names().iter().position(|n| n == "OUT").unwrap();
    let high = first
        .samples
        .iter()
        .find(|p| p.volts[out] > 6.0)
        .map(|p| p.time)
        .unwrap();
    assert!((3.0e-6..3.1e-6).contains(&high), "output high at {high}");
    t.restore(&snap).unwrap();
    t.advance_to(s.stop).unwrap();
    let second = t.result().unwrap();
    assert_eq!(second.switch_events, first.switch_events);
    assert_eq!(bits(&second.samples), bits(&first.samples));
}

// C10 (R5): a clone outlives the original's progress.
#[test]
fn step029_c10_cloned_snapshot_is_independent() {
    let (c, s) = (mos_bank(4), mos_settings());
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(20e-6).unwrap();
    let at_snapshot = t.result().unwrap().clone();
    let clone: Snapshot = {
        let original = t.snapshot().unwrap();
        let copy = original.clone();
        assert_eq!(copy.size_bytes(), original.size_bytes());
        assert_eq!(copy.time(), original.time());
        copy
    };
    assert_eq!(clone.time(), 20e-6);
    assert!((clone.solver_time() - 20e-6).abs() < 1e-15);
    t.advance_to(50e-6).unwrap();
    assert!(t.result().unwrap().samples.len() > at_snapshot.samples.len());
    t.restore(&clone).unwrap();
    assert_eq!(t.time(), Some(20e-6));
    assert_eq!(t.result().unwrap(), &at_snapshot);
    t.advance_to(s.stop).unwrap();
    assert_eq!(
        bits(&t.result().unwrap().samples),
        // The piece end 50 us came after the snapshot: restore removed it.
        bits(&run_pieces(&c, &s, &[20e-6, s.stop]))
    );
}

// R5: size grows with the circuit.
#[test]
fn step029_size_bytes_grows_with_the_circuit() {
    let s = mos_settings();
    let size = |n: usize| {
        let c = mos_bank(n);
        let mut t = Transient::new();
        t.start(&c, &s).unwrap();
        t.advance_to(1e-6).unwrap();
        t.snapshot().unwrap().size_bytes()
    };
    let (small, large) = (size(4), size(32));
    assert!(small > std::mem::size_of::<Snapshot>());
    assert!(large > 4 * small, "4: {small} B, 32: {large} B");
}

// C11 (R5, negative): restore does not consume the snapshot.
#[test]
fn step029_c11_restore_twice_gives_identical_runs() {
    let (c, s) = (diode_chain(20), diode_settings());
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(3e-5).unwrap();
    let snap = t.snapshot().unwrap();
    let size = snap.size_bytes();
    let mut runs = Vec::new();
    for _ in 0..2 {
        t.restore(&snap).unwrap();
        t.advance_to(s.stop).unwrap();
        runs.push(bits(&t.result().unwrap().samples));
    }
    assert_eq!(runs[0], runs[1]);
    assert_eq!(snap.size_bytes(), size);
    assert_eq!(runs[0], bits(&run_pieces(&c, &s, &[3e-5, s.stop])));
}

// C13 (R6, negative limit): snapshot of bench_mos_bank_32 under 1 ms, median of 5.
#[test]
fn step029_c13_snapshot_of_mos_bank_32_under_1_ms() {
    let (c, s) = (mos_bank(32), mos_settings());
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(35e-6).unwrap();
    let mut times: Vec<f64> = (0..5)
        .map(|_| {
            let t0 = Instant::now();
            let snap = t.snapshot().unwrap();
            let dt = t0.elapsed().as_secs_f64();
            std::hint::black_box(snap.size_bytes());
            dt
        })
        .collect();
    times.sort_by(f64::total_cmp);
    let median = times[2];
    assert!(median < 1e-3, "snapshot median {:.3} ms", median * 1e3);
}

/// Bi source whose current turns NaN after 0.5 ms: Newton cannot converge there.
fn failing() -> Circuit {
    let mut c = rc();
    c.behavioural_current(
        "out",
        "0",
        &["out", TIME_CONTROL],
        Box::new(|v: &[f64]| if v[1] > 5e-4 { f64::NAN } else { v[0] * 1e-4 }),
        "",
    )
    .unwrap();
    c
}

// C14 (R1, negative): failure mid-run.
#[test]
fn step029_c14_failure_mid_run_gives_e0353_and_restore_works() {
    let c = failing();
    let s = rc_settings();
    let engine = c.run(&s).unwrap_err();
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(2e-4).unwrap();
    let snap = t.snapshot().unwrap();
    t.advance_to(4e-4).unwrap();
    let good = t.result().unwrap().clone();
    let e = t.advance_to(s.stop).unwrap_err();
    let last = t.result().unwrap().samples.last().unwrap().time;
    assert!((4.9e-4..=5e-4).contains(&last), "last accepted {last}");
    assert!(matches!(e, Error::Solver(_)));
    assert_eq!(
        message(&e),
        format!(
            "E0353: advance_to: simulation failed at t={last}: {}",
            message(&engine)
        )
    );
    assert_eq!(t.time(), Some(4e-4), "time stays at the last target");
    t.restore(&snap).unwrap();
    t.advance_to(4e-4).unwrap();
    assert_eq!(t.result().unwrap(), &good);
}

/// Every code `E035n` in `src/sim/circuit/stepwise.rs`, sorted.
fn codes() -> Vec<String> {
    let src = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/src/sim/circuit/stepwise.rs"
    ))
    .unwrap();
    let mut v: Vec<String> = src
        .match_indices("E035")
        .filter_map(|(p, _)| src.get(p..p + 5))
        .filter(|c| c[1..].chars().all(|d| d.is_ascii_digit()))
        .map(str::to_owned)
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Codes without a row `| E035n |` in the doc.
fn undocumented(doc: &str, codes: &[String]) -> Vec<String> {
    codes
        .iter()
        .filter(|c| !doc.contains(&format!("| {c} |")))
        .cloned()
        .collect()
}

// Explain texts: `docs/api/transient.md` has a row for every code.
#[test]
fn step029_every_code_has_an_explain_text() {
    let doc = fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/api/transient.md"
    ))
    .unwrap();
    let c = codes();
    assert_eq!(c, ["E0350", "E0351", "E0352", "E0353", "E0354"]);
    assert_eq!(undocumented(&doc, &c), Vec::<String>::new());
    // Negative: a doc without the E0353 row is caught.
    let cut = doc.replace("| E0353 |", "| E0353x |");
    assert_eq!(undocumented(&cut, &c), ["E0353"]);
}

/// Chopper with a diode, an inductor and a capacitor; `supply` and the load resistor are the first
/// two devices.
fn chopper(supply: Waveform, load: f64) -> Circuit {
    let mut c = Circuit::new();
    c.voltage("in", "0", supply, "").unwrap();
    c.resistor("out", "0", load).unwrap();
    c.voltage("g", "0", pulse(0.0, 5.0, 1e-6, 1e-7, 1e-7, 4e-6, 1e-5), "")
        .unwrap();
    c.voltage_switch("in", "sw", "g", "0", 0.05, 1e6, 2.5, 0.1, false)
        .unwrap();
    c.diode("0", "sw", 1e-12, 0.02585).unwrap();
    c.inductor("sw", "out", 47e-6, "i(l)").unwrap();
    c.capacitor("out", "0", 10e-6).unwrap();
    c
}

fn output(t: &Transient<'_>) -> (f64, f64) {
    let r = t.result().unwrap();
    let out = r.nodes.iter().position(|n| n == "out").unwrap();
    let last = r.samples.last().unwrap();
    (last.volts[out], last.amps[0])
}

/// LoHuWiKa#074: a new supply voltage at 205 us gives the same as one run whose source jumps there,
/// with every method; a new load resistor changes the output, not the state at the change.
#[test]
fn step074_new_values_in_a_switching_circuit() {
    let jump = |v: &[(f64, f64)]| Waveform {
        trace: v
            .iter()
            .map(|&(time, volts)| WavePoint { time, volts })
            .collect(),
        ..Waveform::default()
    };
    let at = 205e-6;
    for method in [Method::BackwardEuler, Method::Trapezoid, Method::BDF2] {
        for (adaptive, lte_method) in [
            (false, LteMethod::default()),
            (true, LteMethod::StepDoubling),
            (true, LteMethod::Predictor),
        ] {
            let settings = Settings {
                stop: 500e-6,
                max_step: 2e-8,
                method,
                adaptive,
                lte_method,
                ..Settings::default()
            };
            let what = format!("{method:?} {adaptive} {lte_method:?}");
            let supply = jump(&[(0.0, 12.0), (at, 12.0), (at + 1e-12, 18.0), (1.0, 18.0)]);
            let whole = chopper(supply, 5.0);
            let mut t = Transient::new();
            t.start(&whole, &settings).unwrap();
            t.advance_to(settings.stop).unwrap();
            let expected = output(&t);

            let mut c = chopper(dc(12.0), 5.0);
            let mut t = Transient::new();
            t.start(&c, &settings).unwrap();
            t.advance_to(at).unwrap();
            let before = output(&t);
            let (saved, result) = (t.snapshot().unwrap(), t.into_result().unwrap());
            let kept = bits(&result.samples);
            c.set_source(0, 18.0).unwrap();
            let mut t = Transient::resume(&c, &settings, &saved, result.clone()).unwrap();
            assert_eq!(output(&t), before, "{what}");
            t.advance_to(settings.stop).unwrap();
            assert!(bits(&t.result().unwrap().samples).starts_with(&kept));
            let found = output(&t);
            let near = |a: f64, b: f64| (a - b).abs() < 5e-3 * b.abs();
            assert!(
                near(found.0, expected.0) && near(found.1, expected.1),
                "{what}: {found:?} {expected:?}"
            );
            // The change matters.
            assert!(found.0 > 1.2 * before.0, "{what}: {found:?} {before:?}");

            c.set_source(0, 12.0).unwrap();
            c.set_value(1, 10.0).unwrap();
            let n = result.samples.len();
            let mut t = Transient::resume(&c, &settings, &saved, result).unwrap();
            t.advance_to(at + 1e-6).unwrap();
            let r = t.result().unwrap();
            let (a, b) = (&r.samples[n - 1], &r.samples[n]);
            let out = r.nodes.iter().position(|n| n == "out").unwrap();
            assert!((a.volts[out] - b.volts[out]).abs() < 1e-3, "{what}");
            assert!((a.amps[0] - b.amps[0]).abs() < 1e-2, "{what}");
        }
    }
}

#[test]
fn step074_resume_of_another_circuit_fails_with_e0351() {
    let (a, mut b) = (rc(), rc());
    let s = rc_settings();
    let mut t = Transient::new();
    t.start(&a, &s).unwrap();
    t.advance_to(1e-3).unwrap();
    let saved = t.snapshot().unwrap();
    let result = t.into_result().unwrap();
    let text = "E0351: resume: snapshot belongs to another circuit";
    let e = Transient::resume(&b, &s, &saved, result.clone())
        .err()
        .unwrap();
    assert_eq!(message(&e), text);
    // A device more is another circuit too.
    let mut t = Transient::new();
    t.start(&b, &s).unwrap();
    let saved = t.snapshot().unwrap();
    drop(t);
    b.resistor("out", "0", 1.0).unwrap();
    let e = Transient::resume(&b, &s, &saved, result).err().unwrap();
    assert_eq!(message(&e), text);
}

/// A piece that `go_on` ends early stays at its last step and goes on from there.
#[test]
fn step074_advance_while_stops_and_goes_on() {
    let (c, s) = (rc(), rc_settings());
    let mut t = Transient::new();
    let e = t.advance_while(1e-3, &mut |_| true).err().unwrap();
    assert_eq!(message(&e), "E0352: advance_to called before start");
    t.start(&c, &s).unwrap();
    assert_eq!(t.advance_while(1.5e-3, &mut |now| now < 1e-3), Ok(false));
    let now = t.time().unwrap();
    assert!((1e-3..1.02e-3).contains(&now), "{now}");
    assert_eq!(t.result().unwrap().samples.last().unwrap().time, now);
    t.advance_to(s.stop).unwrap();
    let times: Vec<f64> = t.result().unwrap().samples.iter().map(|s| s.time).collect();
    assert!(times.windows(2).all(|w| w[0] < w[1]));
    let v = t.result().unwrap().samples.last().unwrap().volts[2];
    assert!((v - (1.0 - lohuwika_math::exp(-2.0))).abs() < 1e-4, "{v}");
}

/// LoHuWiKa#381: above 128 s two half steps can end one bit before the target. No step after it
/// (128 of 299 targets before).
#[test]
fn t381_late_targets_are_the_last_point() {
    let c = rc();
    let settings = Settings {
        stop: 1e9,
        max_step: 0.5,
        adaptive: true,
        method: Method::BDF2,
        ..Settings::default()
    };
    let mut t = Transient::new();
    t.start(&c, &settings).unwrap();
    t.advance_to(1000.0).unwrap();
    for k in 1..200 {
        let until = 1000.0 + f64::from(k) * 0.737;
        t.advance_to(until).unwrap();
        let last = t.result().unwrap().samples.last().unwrap().time;
        assert!((last - until).abs() < 1e-9, "{until}: {last}");
        assert_eq!(t.time(), Some(until));
    }
}

/// LoHuWiKa#381: after a failed step a target before the last accepted one is refused, also after
/// `resume`, and `restore` ends that.
#[test]
fn t381_a_failed_advance_does_not_go_back() {
    let c = failing();
    let s = rc_settings();
    let mut t = Transient::new();
    t.start(&c, &s).unwrap();
    t.advance_to(2e-4).unwrap();
    let before = t.snapshot().unwrap();
    t.advance_to(s.stop).unwrap_err();
    let last = t.result().unwrap().samples.last().unwrap().time;
    let samples = t.result().unwrap().samples.len();
    let want = |to: f64| format!("E0350: advance_to: time {to} is before current time {last}");
    for to in [2e-4, 3e-4] {
        assert_eq!(message(&t.advance_to(to).unwrap_err()), want(to));
    }
    assert_eq!(t.result().unwrap().samples.len(), samples);
    let after = t.snapshot().unwrap();
    let mut again = Transient::resume(&c, &s, &after, t.result().unwrap().clone()).unwrap();
    assert_eq!(message(&again.advance_to(3e-4).unwrap_err()), want(3e-4));
    t.restore(&before).unwrap();
    t.advance_to(3e-4).unwrap();
    assert_eq!(t.time(), Some(3e-4));
}
