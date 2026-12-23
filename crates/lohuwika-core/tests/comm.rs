// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#041: links checked during a run (`Transient::check_link`).

use lohuwika_core::comm::{Limit, Rule};
use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};

fn uart() -> Limit {
    Limit {
        protocol: "uart".into(),
        mode: "8N1".into(),
        rule: Rule::Mismatch(4.0),
    }
}

fn circuit() -> Circuit {
    let mut c = Circuit::new();
    let wave = Waveform {
        high: 1.0,
        ..Waveform::default()
    };
    c.voltage("a", "0", wave, "").expect("source");
    c.resistor("a", "0", 1e3).expect("resistor");
    c
}

fn settings() -> Settings {
    Settings {
        stop: 1e-3,
        max_step: 1e-4,
        ..Settings::default()
    }
}

#[test]
fn violations_have_time_link_and_value_and_restore_removes_them() {
    let (c, s) = (circuit(), settings());
    let mut t = Transient::new();
    t.start(&c, &s).expect("start");
    t.advance_to(2e-4).expect("run");
    assert_eq!(t.check_link("a", &uart(), 9615.0, 9600.0), Ok(true));
    assert_eq!(t.check_link("a", &uart(), 1e4, 9600.0), Ok(false));
    let saved = t.snapshot().expect("snapshot");
    t.advance_to(4e-4).expect("run");
    assert_eq!(t.check_link("b", &uart(), 9e3, 9600.0), Ok(false));
    assert_eq!(t.result().expect("result").link_violations.len(), 2);
    t.restore(&saved).expect("restore");
    t.advance_to(1e-3).expect("the run goes on");
    let r = t.into_result().expect("result");
    let [v] = &r.link_violations[..] else {
        panic!("{:?}", r.link_violations);
    };
    assert_eq!((v.time, v.link.as_str(), &v.limit), (2e-4, "a", &uart()));
    assert!((v.measured - 100.0 / 24.0).abs() < 1e-12);
    // Links do not change the simulation.
    let plain = c.run(&s).expect("run");
    assert!(plain.link_violations.is_empty());
    assert_eq!(plain.samples.last(), r.samples.last());
}

#[test]
fn wrong_rates_and_calls_are_errors_and_keep_nothing() {
    let (c, s) = (circuit(), settings());
    let mut t = Transient::new();
    let e = t
        .check_link("a", &uart(), 1.0, 1.0)
        .expect_err("not started");
    assert_eq!(e.message(), "E0352: check_link called before start");
    t.start(&c, &s).expect("start");
    for (tx, rx, shown) in [(0.0, 1.0, "0"), (1.0, -1.0, "-1"), (f64::NAN, 1.0, "NaN")] {
        let e = t.check_link("a", &uart(), tx, rx).expect_err("rate");
        let want = format!("E0803: uart 8N1: rate must be a number above 0, got {shown}");
        assert_eq!(e.message(), want);
    }
    assert!(t.result().expect("result").link_violations.is_empty());
}
