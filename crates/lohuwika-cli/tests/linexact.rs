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
