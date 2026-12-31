// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#081: `.options linexact=1` on the command line program.

use crate::support;

use support::{cli, Scratch, Table};

/// Pulse into an RC low pass: linear, so eligible.
const RC: &str = "* rc\nV1 in 0 PULSE(0 1 10u 1u 1u 100u 400u)\nR1 in out 1k\nC1 out 0 10n\n.tran 1u 400u\n.end\n";

/// Two capacitors in a loop without any DC path (C6): not eligible.
const LOOP: &str = "* loop\nV1 in 0 PULSE(0 1 10u 1u 1u 100u 400u)\nR1 in a 1k\nC1 a b 10n\nC2 b 0 10n\nC3 a 0 10n\nC4 b c 1n\nC5 c 0 1n\n.tran 1u 400u\n.end\n";

fn run_ok(args: &[&str]) -> support::Run {
    let r = cli(args);
    assert_eq!(r.code, 0, "{args:?}: stderr {}", r.err);
    r
}

#[test]
fn c5_linear_circuit_runs_exactly_and_close_to_the_default() {
    let mut s = Scratch::new();
    let exact = s.write(
        "exact.cir",
        &RC.replace(".end", ".options linexact=1\n.end"),
    );
    let normal = s.write("rc.cir", RC);
    let a = run_ok(&["run", &exact]);
    let b = run_ok(&["run", &normal]);
    assert_eq!(a.err, "", "no notice for an eligible circuit");
    let (ta, tb) = (Table::parse(&a.out), Table::parse(&b.out));
    // v(out) = 1 - exp(-(t - t0)/tau) on the rising part is the exact solution; the exact run
    // follows it at the print times within reltol.
    let (t, v) = (ta.col("time"), ta.col("v(out)"));
    let tau = 1e-5;
    for (k, &tk) in t.iter().enumerate() {
        if tk > 11e-6 && tk < 110e-6 {
            // Ramp from 10 us to 11 us, then 1 V: closed solution of the ramp response.
            let ramp = |x: f64| {
                if x <= 0.0 {
                    0.0
                } else {
                    x - tau * (1.0 - lohuwika_math::exp(-x / tau))
                }
            };
            let want = (ramp(tk - 10e-6) - ramp(tk - 11e-6)) / 1e-6;
            assert!((v[k] - want).abs() <= 1e-6, "t={tk}: {} vs {want}", v[k]);
        }
    }
    // One row per print step and per corner of the source, unlike the step pattern of the
    // adaptive default run.
    assert_eq!(t.len(), 401);
    assert!(!tb.col("time").is_empty());
}

#[test]
fn c6_floating_capacitor_loop_gives_the_notice_and_the_default_result() {
    let mut s = Scratch::new();
    let exact = s.write(
        "exact.cir",
        &LOOP.replace(".end", ".options linexact=1\n.end"),
    );
    let normal = s.write("loop.cir", LOOP);
    let a = run_ok(&["run", &exact]);
    let b = run_ok(&["run", &normal]);
    assert_eq!(
        a.err,
        "warning: linexact: circuit not eligible: singular DC matrix (node without DC path to ground)\n"
    );
    assert_eq!(b.err, "");
    assert_eq!(a.out, b.out, "default result");
}

fn value_at(t: &Table, name: &str, time: f64) -> f64 {
    let near = |x: &f64| (x - time).abs() < 1e-6 * time;
    let k = t
        .col("time")
        .iter()
        .position(near)
        .expect("time in the run");
    t.col(name)[k]
}

/// LoHuWiKa#400 C2: an edge of 1 ns after an hour. Before, the input ran on to 2 V in one step.
#[test]
fn t400_c2_a_short_edge_late_in_the_run_is_exact() {
    let mut s = Scratch::new();
    let net = "* late\nV1 a 0 PWL(0 0 3600 0 3600.000000001 1)\nR1 a b 1k\nC1 b 0 10m\n\
               .options linexact=1\n.tran 10 3640\n.end\n";
    let r = run_ok(&["run", &s.write("late.cir", net)]);
    let t = Table::parse(&r.out);
    for (time, taus) in [(3610.0, 1.0), (3640.0, 4.0)] {
        let want = 1.0 - lohuwika_math::exp(-taus);
        let got = value_at(&t, "v(b)", time);
        assert!((got - want).abs() < 1e-6, "{time}: {got}, not {want}");
    }
}

/// LoHuWiKa#400 C3: 1000 periods of 20 s with 1 ns edges, both solvers.
#[test]
fn t400_c3_late_periods_agree_with_the_normal_solver() {
    let mut s = Scratch::new();
    let net = "* late\nV1 a 0 PULSE(0 1 0 1n 1n 5 20)\nR1 a b 1k\nC1 b 0 10m\n\
               .options linexact=1 reltol=1e-5\n.tran 1 20060\n.end\n";
    let exact = Table::parse(&run_ok(&["run", &s.write("e.cir", net)]).out);
    let net = net.replace("linexact=1", "linexact=0");
    let normal = Table::parse(&run_ok(&["run", &s.write("n.cir", &net)]).out);
    // Settled: 5 s up to `high`, 15 s down to `low`, time constant 10 s.
    let e = |x: f64| lohuwika_math::exp(-x);
    let high = (1.0 - e(0.5)) / (1.0 - e(2.0));
    for (time, want) in [(20005.0, high), (20020.0, high * e(1.5)), (20025.0, high)] {
        let (a, b) = (
            value_at(&exact, "v(b)", time),
            value_at(&normal, "v(b)", time),
        );
        assert!(
            (a - want).abs() < 1e-6,
            "linexact at {time}: {a}, not {want}"
        );
        assert!((b - want).abs() < 1e-3, "normal at {time}: {b}, not {want}");
    }
}

/// LoHuWiKa#400 C1: a pulse of 3 ns after an hour is not lost, on both solvers.
#[test]
fn t400_c1_a_short_pulse_late_in_the_run_is_there() {
    let mut s = Scratch::new();
    // Method trap can lose some of the charge, also early in a run (LoHuWiKa#403).
    for (method, tol) in [("trap", 0.15), ("gear", 2e-3)] {
        // 1 kA for 2 ns (without the edges) into 1 uF: the charge shows the area of the pulse.
        let at = "(0 0 3600 0 3600.000000001 1 3600.000000002 1 3600.000000003 0)";
        let kilo = at.replace(" 1 ", " 1k ");
        let net = format!(
            "* late\nV1 a 0 PWL{at}\nR1 a 0 1k\nI1 0 q PWL{kilo}\nC1 q 0 1u\nR2 q 0 1e15\n\
             .options method={method}\n.tran 1 3700\n.end\n"
        );
        let t = Table::parse(&run_ok(&["run", &s.write("late.cir", &net)]).out);
        let most = t.col("v(a)").iter().fold(0.0_f64, |a, b| a.max(*b));
        assert!((most - 1.0).abs() < 1e-6, "{method}: {most}");
        let volts = value_at(&t, "v(q)", 3700.0);
        assert!((volts - 2.0).abs() < tol, "{method}: {volts}");
    }
}
