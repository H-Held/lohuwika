// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#225: `method=gear` with step control after the corner of a pulse source.

use crate::support;

use support::{cli, Scratch, Table};

/// Pulse into an RC low pass (47 us), the netlist of the ticket.
const PULSE: &str = "* pulse\nV1 in 0 PULSE(0 5 0.1m 20u 30u 0.4m 1m)\nR1 in out 1k\nC1 out 0 47n\n.options method=trap\n.tran 2u 1m\n.end\n";

fn run(s: &mut Scratch, name: &str, net: &str) -> Table {
    let path = s.write(name, net);
    let r = cli(&["run", "--max-steps", "20000", &path]);
    assert_eq!(r.code, 0, "{name}: {}", r.err);
    Table::parse(&r.out)
}

/// Value of `v(out)` at `at`, linear between the rows.
fn at(t: &Table, at: f64) -> f64 {
    let (x, y) = (t.col("time"), t.col("v(out)"));
    let k = x.iter().position(|&v| v >= at).expect("time in the run");
    if k == 0 {
        return y[0];
    }
    y[k - 1] + (y[k] - y[k - 1]) * (at - x[k - 1]) / (x[k] - x[k - 1])
}

/// Exact answer of the RC low pass to one ramp corner of slope `k` at `t0`.
fn ramp(k: f64, t0: f64, t: f64) -> f64 {
    let tau = 47e-6;
    let d = (t - t0).max(0.0);
    k * (d - tau * (1.0 - lohuwika_math::exp(-d / tau)))
}

fn exact(t: f64) -> f64 {
    let (up, down) = (5.0 / 20e-6, 5.0 / 30e-6);
    ramp(up, 100e-6, t) - ramp(up, 120e-6, t) - ramp(down, 520e-6, t) + ramp(down, 550e-6, t)
}

#[test]
fn gear_runs_a_pulse_like_the_trapezoidal_method() {
    let mut s = Scratch::new();
    let trap = run(&mut s, "trap.cir", PULSE);
    let gear = run(
        &mut s,
        "gear.cir",
        &PULSE.replace("method=trap", "method=gear"),
    );
    for k in 1..200 {
        let t = f64::from(k) * 5e-6;
        let (g, r, e) = (at(&gear, t), at(&trap, t), exact(t));
        assert!((g - e).abs() < 5e-3, "t = {t}: gear {g}, exact {e}");
        assert!((g - r).abs() < 5e-3, "t = {t}: gear {g}, trapezoidal {r}");
    }
}

#[test]
fn gear_runs_a_pulse_with_zero_rise_and_fall() {
    let mut s = Scratch::new();
    let net = PULSE
        .replace("method=trap", "method=gear")
        .replace("20u 30u", "0 0");
    let t = run(&mut s, "step.cir", &net);
    assert!(at(&t, 0.45e-3) > 4.99, "charged before the falling edge");
}

#[test]
fn gear_keeps_the_step_limit_error() {
    let mut s = Scratch::new();
    let path = s.write("limit.cir", &PULSE.replace("method=trap", "method=gear"));
    let r = cli(&["run", "--max-steps", "50", &path]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.contains("maximum step count 50 exceeded"),
        "{}",
        r.err
    );
}
