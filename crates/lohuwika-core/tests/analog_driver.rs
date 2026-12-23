// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Analog drivers (LoHuWiKa#243): `Circuit::analog_driver`, `Transient::analog`.
#![allow(clippy::unwrap_used)]

use lohuwika_core::sim::circuit::{
    AnalogSegment, Circuit, DriveSegment, LoadSegment, PinDrive, Sample, Settings, Transient,
};

fn settings() -> Settings {
    Settings {
        stop: 40e-6,
        max_step: 1e-6,
        ..Settings::default()
    }
}

fn bits(samples: &[Sample]) -> Vec<Vec<u64>> {
    samples
        .iter()
        .map(|s| {
            let all = std::iter::once(&s.time).chain(&s.volts);
            all.map(|v| v.to_bits()).collect()
        })
        .collect()
}

/// Voltage of the first net at `t`, linear between the samples.
fn at(samples: &[Sample], t: f64) -> f64 {
    let k = samples.partition_point(|s| s.time < t);
    let (a, b) = (&samples[k - 1], &samples[k]);
    a.volts[1] + (b.volts[1] - a.volts[1]) * (t - a.time) / (b.time - a.time)
}

fn run(c: &Circuit, dac: usize, segments: &[AnalogSegment]) -> Vec<Sample> {
    let cfg = settings();
    let mut t = Transient::new();
    t.start(c, &cfg).expect("valid test data");
    for s in segments {
        t.analog(dac, *s).expect("valid test data");
    }
    t.advance_to(cfg.stop).expect("valid test data");
    t.into_result().expect("valid test data").samples
}

#[test]
fn ramp_between_two_voltages() {
    let mut c = Circuit::new();
    let dac = c.analog_driver("p", 100.0, 4e-6).expect("valid test data");
    c.resistor("p", "0", 300.0).expect("valid test data");
    let s = run(
        &c,
        dac,
        &[
            AnalogSegment::on(10_000_000, 1.0),
            AnalogSegment::on(20_000_000, 3.0),
        ],
    );
    for (us, want) in [
        (9.9, 0.0),
        (14.5, 0.75),
        (20.0, 0.75),
        (21.0, 1.125),
        (22.0, 1.5),
        (24.0, 2.25),
        (39.0, 2.25),
    ] {
        let v = at(&s, us * 1e-6);
        assert!((v - want).abs() < 1e-6, "{us} us: {v}, want {want}");
    }
}

// Off is no source of 0 V: a charged capacitor keeps its voltage.
#[test]
fn off_leaves_the_net_free() {
    let mut c = Circuit::new();
    // RC of one step: no ringing is left at 20 us.
    let dac = c.analog_driver("p", 1e3, 1e-9).expect("valid test data");
    c.capacitor("p", "0", 1e-9).expect("valid test data");
    let on = AnalogSegment::on(1_000_000, 2.0);
    let off = run(&c, dac, &[on, AnalogSegment::off(20_000_000)]);
    assert!((at(&off, 39e-6) - 2.0).abs() < 1e-6, "{}", at(&off, 39e-6));
    // Negative: 0 V with the output on discharges it.
    let zero = run(&c, dac, &[on, AnalogSegment::on(20_000_000, 0.0)]);
    assert!(at(&zero, 39e-6).abs() < 1e-6, "{}", at(&zero, 39e-6));
}

// On and off at nets with high resistance and without storage in a nonlinear circuit.
#[test]
fn on_and_off_at_a_diode() {
    for edge in [0.0, 1e-9] {
        let mut c = Circuit::new();
        let dac = c.analog_driver("p", 100.0, edge).expect("valid test data");
        c.diode("p", "0", 1e-14, 0.05).expect("valid test data");
        let s = run(
            &c,
            dac,
            &[
                AnalogSegment::on(5_000_000, 0.5),
                AnalogSegment::off(20_000_000),
            ],
        );
        assert!(at(&s, 4e-6).abs() < 1e-9);
        assert!((at(&s, 19e-6) - 0.5).abs() < 1e-3, "{}", at(&s, 19e-6));
    }
}

// Snapshot inside a ramp: the schedule comes back with it, bit for bit.
#[test]
fn snapshot_holds_the_schedule() {
    let mut c = Circuit::new();
    let dac = c.analog_driver("p", 100.0, 4e-6).expect("valid test data");
    c.resistor("p", "a", 1e3).expect("valid test data");
    c.capacitor("a", "0", 1e-9).expect("valid test data");
    c.diode("a", "0", 1e-14, 0.05).expect("valid test data");
    let cfg = settings();
    let go = |detour: bool| {
        let mut t = Transient::new();
        t.start(&c, &cfg).expect("valid test data");
        t.analog(dac, AnalogSegment::on(10_000_000, 2.0))
            .expect("valid test data");
        t.advance_to(12e-6).expect("valid test data");
        let saved = t.snapshot().expect("valid test data");
        if detour {
            t.analog(dac, AnalogSegment::off(12_000_000))
                .expect("valid test data");
            t.advance_to(30e-6).expect("valid test data");
            let v = at(&t.result().expect("valid test data").samples, 29e-6);
            assert!(v < 1.0, "{v}");
            t.restore(&saved).expect("valid test data");
        }
        t.advance_to(cfg.stop).expect("valid test data");
        bits(&t.into_result().expect("valid test data").samples)
    };
    assert_eq!(go(true), go(false));
}

#[test]
fn errors_leave_the_schedule_unchanged() {
    let text = |e: lohuwika_core::Error| e.message().to_owned();
    let mut c = Circuit::new();
    for ohms in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e-310] {
        assert_eq!(
            text(c.analog_driver("p", ohms, 0.0).expect_err("must fail")),
            "analog driver needs a positive finite resistance"
        );
    }
    for edge in [-1e-9, f64::NAN, f64::INFINITY] {
        assert_eq!(
            text(c.analog_driver("p", 1.0, edge).expect_err("must fail")),
            "analog driver needs a finite edge length of at least 0"
        );
    }
    assert_eq!(c.pin_drivers(), 0);
    let dac = c.analog_driver("p", 1e-3, 1e-9).expect("valid test data");
    c.resistor("p", "0", 1e3).expect("valid test data");
    let levels = PinDrive {
        low: 0.0,
        high: 1.0,
        ohms: 1.0,
        edge: 0.0,
    };
    let pin = c.pin_driver("q", levels, false).expect("valid test data");
    let cfg = settings();
    let mut t = Transient::new();
    let on = AnalogSegment::on;
    assert_eq!(
        text(t.analog(dac, on(0, 1.0)).expect_err("must fail")),
        "E0352: analog called before start"
    );
    t.start(&c, &cfg).expect("valid test data");
    t.advance_to(1e-6).expect("valid test data");
    for (k, seg, want) in [
        (
            pin,
            on(2_000_000, 1.0),
            "E0355: analog: unknown analog driver 1, the circuit has 2 drivers",
        ),
        (
            7,
            on(2_000_000, 1.0),
            "E0355: analog: unknown analog driver 7, the circuit has 2 drivers",
        ),
        (
            dac,
            on(999_999, 1.0),
            "E0356: analog: start 0.000000999999 is before current time 0.000001",
        ),
        (
            dac,
            on(2_000_000, f64::NAN),
            "E0357: analog: voltage must be finite",
        ),
        (
            dac,
            on(2_000_000, 1e306),
            "E0357: analog: voltage divided by the resistance must be finite",
        ),
    ] {
        assert_eq!(text(t.analog(k, seg).expect_err("must fail")), want);
    }
    // The other methods do not take it.
    let level = DriveSegment::level(2_000_000, true);
    assert_eq!(
        text(t.drive(dac, level).expect_err("must fail")),
        "E0355: drive: unknown pin driver 0, the circuit has 2"
    );
    let load = LoadSegment::constant(2_000_000, 1.0);
    assert_eq!(
        text(t.load(dac, load).expect_err("must fail")),
        "E0355: load: unknown load driver 0, the circuit has 2 drivers"
    );
    t.advance_to(cfg.stop).expect("valid test data");
    let r = t.into_result().expect("valid test data");
    assert!(r.samples.iter().all(|s| s.volts[1].abs() < 1e-9));
}
