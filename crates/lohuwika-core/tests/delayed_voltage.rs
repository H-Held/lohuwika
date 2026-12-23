// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#078: `Circuit::delayed_voltage`.

use lohuwika_core::sim::circuit::{Circuit, OpOutcome, Settings, SimResult, Transient, Waveform};

/// One pulse of 1 V from 1 ms on, `on` long with edges of 1 us, repeated after `delay` at `out`,
/// and behind an RC low-pass of 100 us at `rc`.
fn circuit(on: f64, delay: f64) -> Circuit {
    let mut c = Circuit::new();
    let pulse = Waveform {
        pulse: true,
        high: 1.0,
        delay: 1e-3,
        rise: 1e-6,
        fall: 1e-6,
        on,
        period: 1.0,
        ..Waveform::default()
    };
    c.voltage("in", "0", pulse, "").expect("source");
    c.delayed_voltage(["out", "0"], ["in", "0"], delay)
        .expect("delay");
    c.resistor("out", "rc", 1e3).expect("resistor");
    c.capacitor("rc", "0", 100e-9).expect("capacitor");
    c
}

fn settings() -> Settings {
    Settings {
        stop: 5e-3,
        max_step: 1e-3,
        operating_point: true,
        ..Settings::default()
    }
}

/// Column `net` at `t`, straight line between the samples.
fn at(r: &SimResult, net: &str, t: f64) -> f64 {
    let k = r.nodes.iter().position(|n| n == net).expect("net");
    let n = r.samples.partition_point(|s| s.time < t).max(1);
    let (a, b) = (&r.samples[n - 1], &r.samples[n]);
    a.volts[k] + (b.volts[k] - a.volts[k]) * (t - a.time) / (b.time - a.time)
}

#[test]
fn a_short_pulse_arrives_after_the_delay() {
    // The largest step is 100 times the pulse: it must not be stepped over.
    for adaptive in [true, false] {
        let s = Settings {
            adaptive,
            ..settings()
        };
        let r = circuit(10e-6, 2e-3).run(&s).expect("run");
        for t in [0.5e-3, 1e-3, 1.0005e-3, 1.005e-3, 1.0115e-3, 1.02e-3] {
            let (a, b) = (at(&r, "in", t), at(&r, "out", t + 2e-3));
            assert!((a - b).abs() < 1e-6, "{adaptive} {t}: {a} {b}");
        }
        assert!(at(&r, "out", 2.9e-3).abs() < 1e-9);
        // 11 us of 1 V through 100 us.
        let peak = at(&r, "rc", 3.012e-3);
        assert!((0.098..0.110).contains(&peak), "{peak}");
    }
}

#[test]
fn a_delay_shorter_than_the_step() {
    let r = circuit(1e-3, 1e-9).run(&settings()).expect("run");
    for s in &r.samples {
        assert!((s.volts[1] - s.volts[2]).abs() < 2e-3, "{s:?}");
    }
    assert!(r.samples.len() < 400, "{}", r.samples.len());
}

#[test]
fn no_delay_in_the_operating_point() {
    let mut c = Circuit::new();
    let dc = Waveform {
        high: 3.0,
        ..Waveform::default()
    };
    c.voltage("in", "0", dc, "").expect("source");
    c.delayed_voltage(["out", "0"], ["in", "0"], 1.0)
        .expect("delay");
    c.resistor("out", "0", 1e3).expect("resistor");
    let OpOutcome::Converged(op) = c.operating_point(&settings()).expect("circuit") else {
        panic!("not converged");
    };
    assert!((op.voltages[1].1 - 3.0).abs() < 1e-9);
    // The run starts there and stays there.
    let r = c.run(&settings()).expect("run");
    assert!(r.samples.iter().all(|s| (s.volts[2] - 3.0).abs() < 1e-9));
}

/// Going back to a snapshot also takes the memory back.
#[test]
fn snapshot_and_restore() {
    let (c, s) = (circuit(100e-6, 1e-3), settings());
    let mut t = Transient::new();
    t.start(&c, &s).expect("start");
    t.advance_to(1.05e-3).expect("run");
    let saved = t.snapshot().expect("snapshot");
    t.advance_to(4e-3).expect("run");
    let first: Vec<_> = t.result().expect("result").samples.clone();
    t.restore(&saved).expect("restore");
    t.advance_to(4e-3).expect("run");
    assert_eq!(t.result().expect("result").samples, first);
}

#[test]
fn wrong_delays_are_refused() {
    let mut c = Circuit::new();
    for seconds in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        let e = c
            .delayed_voltage(["a", "0"], ["b", "0"], seconds)
            .expect_err("delay");
        assert_eq!(e.message(), "delay must be above 0 and finite");
    }
    let e = c
        .delayed_voltage(["a", "a"], ["b", "0"], 1.0)
        .expect_err("nets");
    assert_eq!(e.message(), "behavioural voltage needs two different nets");
    assert_eq!(c.devices(), 0);
}
