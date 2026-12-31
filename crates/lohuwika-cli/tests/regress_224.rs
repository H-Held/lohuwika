// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#224: current sink with opamp, 2.5 uH wiring and 50 nF LED strip, `abstol=1e-12`.
//! Reference: operating point of the same circuits, 0.1029 mA and 1.0029 mA, limit 1 %.

use crate::support;

use support::cli;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/regress_224/");

/// `value` within 1 % of `reference`.
fn near(value: f64, reference: f64) -> bool {
    (value - reference).abs() <= 0.01 * reference
}

/// Negative: the step limit still stops the run, and 2 % off is not near.
#[test]
fn the_step_limit_still_stops_the_run() {
    let (net, lib) = (format!("{DATA}FP_tran50n_1mA.cir"), format!("{DATA}lib"));
    let r = cli(&["run", &net, "--library", &lib, "--max-steps", "10"]);
    assert_eq!(r.code, 1);
    let want = "error: simulation failed: maximum step count 10 exceeded at t = ";
    assert!(r.err.contains(want), "{}", r.err);
    for reference in [0.1029e-3, 1.0029e-3] {
        assert!(near(reference, reference));
        assert!(!near(1.02 * reference, reference));
        assert!(!near(0.98 * reference, reference));
    }
}

/// Release build, times in `SUMMARY.md` of the ticket.
mod speed_medium {
    use super::*;
    use support::Table;

    /// The run reaches 80 ms with the LED current `reference`. `m_vled` fails by design: the
    /// sink is off until 2 ms.
    fn check(net: &str, reference: f64) {
        let (net, lib) = (format!("{DATA}{net}"), format!("{DATA}lib"));
        let r = cli(&["run", &net, "--library", &lib, "--save", "i(vmess)"]);
        assert_eq!(r.code, 3, "{}", r.err);
        assert!(
            r.err.contains("error E1001: 1 of 1 checks failed"),
            "{}",
            r.err
        );
        let t = Table::parse(&r.out);
        let end = *t.col("time").last().expect("rows");
        assert!((end - 80e-3).abs() < 1e-9, "ends at {end}");
        let amps = *t.col("i(vmess)").last().expect("rows");
        assert!(near(amps, reference), "i(vmess) {amps}");
    }

    #[test]
    fn the_sink_settles_at_a_tenth_of_a_milliampere() {
        check("FP_tran50n_0.1mA.cir", 0.1029e-3);
    }

    #[test]
    fn the_sink_settles_at_one_milliampere() {
        check("FP_tran50n_1mA.cir", 1.0029e-3);
    }
}
