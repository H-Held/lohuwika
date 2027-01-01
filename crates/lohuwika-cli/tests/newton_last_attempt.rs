// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#169: nodes without a capacitance (inside a diode string) are as far from their
//! solution in a short step as in a long one. The smallest step gets one more attempt with
//! more Newton iterations before the run stops.

use crate::support;

use support::{cli, Scratch, Table, SOLVERS};

/// `leak_diode_string.cir` of the ticket: a current source pulls `amps` through six blocked
/// diodes with 100 kOhm across them.
fn string(amps: &str, options: &str) -> String {
    format!(
        "* diode string, current source sinks leakage\n\
         .model dled d(is=1e-19 n=3 rs=1)\n\
         V1 v 0 24\nR6 v d 100k\n\
         D1 v l1 dled\nD2 l1 l2 dled\nD3 l2 l3 dled\n\
         D4 l3 l4 dled\nD5 l4 l5 dled\nD6 l5 d dled\n\
         C1 v d 10n\nI1 d 0 {amps}\nC2 d 0 300p\n\
         .options reltol=1e-3 abstol=1e-6\n{options}\
         .tran 10n 100u 0 20n\n.end\n"
    )
}

/// Run to 100 us; every `v(d)`.
fn drain(amps: &str, options: &str) -> Vec<f64> {
    let mut s = Scratch::new();
    let net = s.write("string.cir", &string(amps, options));
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{amps} {options}: {}", r.err);
    let t = Table::parse(&r.out);
    let end = *t.col("time").last().expect("rows");
    assert!((end - 100e-6).abs() < 1e-9, "{amps}: ends at {end}");
    t.col("v(d)").to_vec()
}

/// Every value within 10 mV of `volts`.
fn holds(values: &[f64], volts: f64) -> bool {
    !values.is_empty() && values.iter().all(|v| (v - volts).abs() <= 0.01)
}

#[test]
fn leakage_through_a_diode_string_runs() {
    // The blocked diodes carry < 1e-12 A: R6 drops amps * 100 kOhm.
    for options in SOLVERS {
        for (amps, volts) in [("1u", 23.9), ("10u", 23.0)] {
            let v = drain(amps, options);
            assert!(holds(&v, volts), "{amps} {options}: {:?}", &v[..2]);
        }
    }
}

/// Negative: without the current source `v(d)` is 24 V, and the check above sees it.
#[test]
fn a_lost_current_source_is_noticed() {
    let v = drain("0", "");
    assert!(holds(&v, 24.0));
    assert!(!holds(&v, 23.0));
}

/// Negative: a circuit without a solution still stops, with the same step in the message.
#[test]
fn a_circuit_without_a_solution_still_fails() {
    let mut s = Scratch::new();
    let net = s.write(
        "none.cir",
        "none\nB1 a 0 V=(v(a)>0.5)?0:1\nR1 a 0 1k\n.tran 1u 10u\n.end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1);
    let want = "error: simulation failed: Newton iteration failed; decrease max-step or \
                relax tolerances (t=0 s, dt=9.54e-14 s)";
    assert!(r.err.contains(want), "{}", r.err);
}
