// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#225: `method=gear` with step control after the corner of a pulse source.
//! LoHuWiKa#393: every pulse of a long run is complete. LoHuWiKa#403: also its charge.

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

/// Number of the pulses with a wrong area, and the mean of v(a) from 1 ms to 6 ms.
fn pulses(t: &Table) -> (usize, f64) {
    let (x, y) = (t.col("time"), t.col("v(a)"));
    let mut areas = vec![0.0; 500];
    for k in 1..x.len() {
        // A pulse and its corners are in the first 2 us of the period.
        let period = ((x[k] - 1e-3) / 10e-6 + 1e-6).floor();
        if (0.0..500.0).contains(&period) {
            areas[period as usize] += (x[k] - x[k - 1]) * (y[k] + y[k - 1]) / 2.0;
        }
    }
    let wrong = areas.iter().filter(|a| (*a / 1e-6 - 1.0).abs() > 1e-6);
    (wrong.count(), areas.iter().sum::<f64>() / 5e-3)
}

/// LoHuWiKa#393 C2: a largest step far above the pulse width, on both solvers (`gear`: the
/// general one). Before, 190 of the 500 pulses were too small.
#[test]
fn t393_c2_every_pulse_is_complete_with_large_steps() {
    let mut s = Scratch::new();
    for tran in ["20u 6m", "1u 6m 0 5u"] {
        for method in ["trap", "gear"] {
            let net = format!(
                "* pulses\nV1 a 0 PULSE(0 1 1m 0.1u 0.1u 0.9u 10u)\nR1 a 0 1k\n\
                 .options method={method}\n.tran {tran}\n.end\n"
            );
            let (wrong, mean) = pulses(&run(&mut s, "pulses.cir", &net));
            assert_eq!(wrong, 0, "{tran} {method}: mean {mean}");
            assert!((mean - 0.1).abs() < 1e-7, "{tran} {method}: {mean}");
        }
    }
}

/// Negative: the check finds a pulse that is too small.
#[test]
fn t393_the_check_finds_a_missing_corner() {
    let mut s = Scratch::new();
    let net = "* pulses\nV1 a 0 PULSE(0 1 1m 0.1u 0.1u 0.9u 10u)\nR1 a 0 1k\n.tran 20u 6m\n.end\n";
    let mut t = run(&mut s, "pulses.cir", net);
    let corner = t.col("time");
    let near = |at: &f64| (at - 3.0001e-3).abs() < 1e-9;
    let k = corner.iter().position(near).expect("a corner");
    for column in t.cols.values_mut() {
        column.remove(k);
    }
    assert_eq!(pulses(&t).0, 1);
}

/// LoHuWiKa#403 C1, C2: 2 uC in 3 ns into 1 uF, for largest steps from 1 s to 1 us. Before, the error of steps below a
/// millionth of the largest step did not count: 1.875 V with `trap` and 1 s.
#[test]
fn t403_the_charge_of_a_short_pulse() {
    let mut s = Scratch::new();
    for start in [0_u32, 1] {
        for (step, stop) in [("1", 40.0), ("1m", 0.05), ("1u", 1e-4)] {
            if start == 1 && step == "1u" {
                continue; // a million steps up to the pulse
            }
            for method in ["trap", "gear"] {
                let lead = if start == 0 { "" } else { "0 0 " };
                let stop = f64::from(start) + stop;
                let net = format!(
                    "* charge\nI1 0 q PWL({lead}{start} 0 {start}.000000001 1k {start}.000000002 1k {start}.000000003 0)\n\
                     C1 q 0 1u\nR1 q 0 1e15\n.options method={method}\n.tran {step} {stop} 0 {step}\n.end\n"
                );
                let t = run(&mut s, "charge.cir", &net);
                let volts = *t.col("v(q)").last().expect("rows");
                let off = (volts / 2.0 - 1.0).abs();
                assert!(off < 1e-3, "{start} s, {step} s, {method}: {volts} V");
            }
        }
    }
}
