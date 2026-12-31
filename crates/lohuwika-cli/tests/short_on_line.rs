// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#170: a MOSFET stage with an inductive LED line, short circuit and 1 % PWM.
//! Reference: ngspice 44.2, maximum step 2 ns, limits 5 %. The 73.6 V of the ticket belong to
//! `v(ds)`: at `v(drain)` the diode D01 clamps to 24 V + 1.1 V + 0.06 Ohm * 233 A = 39 V.

use crate::support;

use support::cli;

const NETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/regress_170/");

/// `value` within 5 % of `reference`.
fn near(value: f64, reference: f64) -> bool {
    (value - reference).abs() <= 0.05 * reference
}

/// Negative: a run that needs more steps than allowed still stops.
#[test]
fn the_step_limit_still_stops_the_run() {
    let net = format!("{NETS}short_no_trip.cir");
    let r = cli(&["run", &net, "--max-steps", "10"]);
    assert_eq!(r.code, 1);
    let want = "error: simulation failed: maximum step count 10 exceeded at t = ";
    assert!(r.err.contains(want), "{}", r.err);
    assert!(r.err.contains(" s; raise it with --max-steps"), "{}", r.err);
}

/// Release build, median of 3 runs (2026-12-22, machine shared with a test run): 3.4 s, 4.3 s
/// and 1.8 s.
mod speed_medium {
    use super::*;
    use support::{Scratch, Table};

    /// Largest value of each node voltage, largest size of `i(vsh)`; the run must reach 205 us.
    fn peaks<const N: usize>(path: &str, signals: [&str; N]) -> [f64; N] {
        let r = cli(&["run", path, "--save", &signals.join(",")]);
        assert_eq!(r.code, 0, "{}", r.err);
        let t = Table::parse(&r.out);
        let end = *t.col("time").last().expect("rows");
        assert!((end - 205e-6).abs() < 1e-9, "ends at {end}");
        signals.map(|s| {
            let size = |v: &f64| if s == "i(vsh)" { v.abs() } else { *v };
            t.col(s).iter().map(size).fold(f64::MIN, f64::max)
        })
    }

    fn check_short(path: &str) {
        let [ds, drain, shunt] = peaks(path, ["v(ds)", "v(drain)", "i(vsh)"]);
        assert!(near(ds, 73.6), "v(ds) {ds}");
        assert!(near(shunt, 233.0), "i(vsh) {shunt}");
        assert!(near(drain, 39.1), "v(drain) {drain}");
    }

    #[test]
    fn a_short_at_the_end_of_the_line_runs() {
        check_short(&format!("{NETS}short_no_trip.cir"));
    }

    /// LoHuWiKa#389: the run leaves the small steps after the short. It went back to them at once,
    /// again and again: over 800 000 steps, up to 64 s and 1.7 GB. Now it needs about 133 000.
    #[test]
    fn t389_the_run_leaves_the_small_steps_again() {
        let net = format!("{NETS}short_no_trip.cir");
        let r = cli(&["run", &net, "--max-steps", "200000", "--save", "v(ds)"]);
        assert_eq!(r.code, 0, "{}", r.err);
        let t = Table::parse(&r.out);
        assert!((t.col("time").last().expect("rows") - 205e-6).abs() < 1e-9);
    }

    /// With half the maximum step the run cuts a step to 6e-16 s, where the current of `V24`
    /// is only rounding: 200 iterations alone do not help.
    #[test]
    fn a_step_at_the_limit_of_the_rounding_runs() {
        let text = std::fs::read_to_string(format!("{NETS}short_no_trip.cir")).expect("netlist");
        let half = text.replace(".tran 10n 205u 0 2n", ".tran 10n 205u 0 1n");
        assert_ne!(text, half);
        let mut scratch = Scratch::new();
        check_short(&scratch.write("half.cir", &half));
    }

    #[test]
    fn very_short_pulses_into_a_long_line_run() {
        let net = format!("{NETS}long_line_1pct.cir");
        let [drain, shunt] = peaks(&net, ["v(drain)", "i(vsh)"]);
        assert!(near(drain, 26.2), "v(drain) {drain}");
        assert!(near(shunt, 0.39), "i(vsh) {shunt}");
        // Negative: values 10 % higher do not pass.
        assert!(!near(1.1 * drain, 26.2));
        assert!(!near(1.1 * shunt, 0.39));
    }
}
