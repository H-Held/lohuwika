// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Port of tests/trace_test.cpp (ctest `analog_pin_trace_breakpoints`): physical slew, exact
//! breakpoints, and finite-impedance analog stimulation through a trace driver.
#![allow(clippy::unwrap_used, clippy::float_cmp)]

use lohuwika_core::sim::circuit::{Circuit, Interference, Settings, WavePoint, Waveform};
use lohuwika_core::Error;

fn wp(points: &[(f64, f64)]) -> Vec<WavePoint> {
    points
        .iter()
        .map(|&(time, volts)| WavePoint { time, volts })
        .collect()
}

#[test]
fn trace_slew_breakpoints_and_driver() {
    let points = wp(&[
        (0.0, 0.0),
        (0.0002, 0.0),
        (0.0002001, 3.3),
        (0.0006, 3.3),
        (0.0006001, 0.0),
    ]);
    let trace = Waveform {
        trace: points.clone(),
        ..Waveform::default()
    };
    assert!(
        (trace.at(0.00020005) - 1.65).abs() <= 0.001,
        "slew midpoint"
    );
    assert!(
        (trace.next_event(0.0002) - 0.0002001).abs() <= 1e-12,
        "next vertex"
    );

    let mut c = Circuit::new();
    c.trace_driver("OUT", "DRIVE", &points, 40.0).unwrap();
    c.resistor("OUT", "0", 1000.0).unwrap();
    c.capacitor("OUT", "0", 1e-8).unwrap();
    let r = c
        .run(&Settings {
            stop: 0.001,
            max_step: 1e-5,
            adaptive: false,
            ..Settings::default()
        })
        .unwrap();
    assert!(
        r.samples.last().unwrap().volts[1] <= 0.1,
        "output returns to 0 V"
    );
    assert!(
        r.samples.iter().any(|s| (s.time - 0.0002).abs() < 1e-12),
        "sample on the breakpoint"
    );

    let err = c
        .trace_driver("OUT", "BAD", &wp(&[(0.0, 1.0), (-1.0, 0.0)]), 40.0)
        .unwrap_err();
    assert!(
        matches!(err, Error::InvalidArgument(_)),
        "negative trace time rejected"
    );
}

/// Pulses of 1 us every 10 us without fall time.
fn pulse(delay: f64, rise: f64, on: f64) -> Waveform {
    Waveform {
        pulse: true,
        high: 1.0,
        period: 1e-5,
        delay,
        rise,
        on,
        ..Waveform::default()
    }
}

/// LoHuWiKa#409: at the end of a pulse without fall time the value is the one after the jump.
#[test]
fn t409_a_falling_jump_has_the_value_after_it() {
    for delay in [0.0, 1e-3] {
        for (rise, on) in [(0.0, 1e-6), (1e-7, 1e-6), (1e-6, 0.0), (0.0, 1e-5)] {
            let w = pulse(delay, rise, on);
            // As long as the period: no jump.
            let after = if on == w.period { 1.0 } else { 0.0 };
            let mut named = 0;
            for k in 0..500 {
                let end = delay + f64::from(k) * w.period + rise + on;
                assert_eq!(w.at(end), after, "{delay} {rise} {on} {k}");
                let before = w.at(end - 1e-12);
                assert!(before > 0.999, "{delay} {rise} {on} {k}: {before}");
                // The time that the solver steps to.
                let event = w.next_event(end - 5e-8);
                if (event - end).abs() < 1e-12 {
                    named += 1;
                    assert_eq!(w.at(event), after, "{delay} {rise} {on} {k}");
                }
            }
            assert_eq!(named, 500);
        }
    }
    // The end of the last pulse, and a fall time: nothing jumps.
    let mut w = pulse(0.0, 0.0, 1e-6);
    w.cycles = 3;
    assert_eq!([w.at(2.1e-5), w.at(3e-5)], [0.0; 2]);
    w.fall = 1e-7;
    assert_eq!(w.at(1e-6), 1.0);
    assert!((w.at(1.05e-6) - 0.5).abs() < 1e-6);
}

/// The same for the bursts of an interference source.
#[test]
fn t409_the_end_of_a_burst_without_rise_time() {
    for delay in [0.0, 1e-3] {
        let w = Interference::Wifi {
            amp: 2.0,
            burst: 1e-6,
            duty: 0.1,
            rise: 0.0,
            delay,
        };
        for k in 0..500 {
            let end = delay + f64::from(k) * 1e-5 + 1e-6;
            assert_eq!(w.at(end), 0.0, "{delay} {k}");
            assert_eq!(w.at(end - 1e-12), 2.0, "{delay} {k}");
        }
    }
}
