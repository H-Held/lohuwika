// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#117: with `--fixed-step`, a PULSE/PWL ramp into a B source with a threshold
//! runs; the edge lies at the threshold crossing; an unresolvable ramp still fails.

use crate::support;

use support::{cli, fixture, Scratch, Table, CLI_FIXTURES};

/// Crossing of 1.5 V by `pulse(0 3.3 1u 20n ...)`: 1 us + 1.5 / 3.3 * 20 ns.
const CROSSING: f64 = 1e-6 + 1.5 / 3.3 * 20e-9;

/// Time of the first row at or after `from` where `col` is at least `level`.
fn first_at_least(t: &Table, col: &str, level: f64, from: f64) -> f64 {
    let time = t.col("time");
    let y = t.col(col);
    (0..time.len())
        .find(|&k| time[k] >= from && y[k] >= level)
        .map(|k| time[k])
        .expect("edge")
}

/// Number of changes of the 0/1 column `col`.
fn edges(t: &Table, col: &str) -> usize {
    t.col(col).windows(2).filter(|w| w[0] != w[1]).count()
}

fn run(args: &[&str]) -> Table {
    let r = cli(args);
    assert_eq!(r.code, 0, "{args:?}: stderr {}", r.err);
    Table::parse(&r.out)
}

#[test]
fn c1_fixed_step_ramp_into_threshold_runs_and_hits_the_crossing() {
    let netlist = fixture(CLI_FIXTURES, "ramp_threshold.cir");
    let r = cli(&["run", "--fixed-step", netlist.as_str()]);
    assert_eq!(r.code, 0, "stderr {}", r.err);
    assert!(r.err.contains("gmax | 1 "), "{}", r.err);
    let t = Table::parse(&r.out);
    let edge = first_at_least(&t, "v(g)", 1.0, 0.0);
    // R1: within one max step (10 ns) after the crossing; in fact at the crossing to the
    // 10 significant digits of the CSV (1e-15 s here).
    assert!(
        edge >= CROSSING - 1e-15 && edge - CROSSING <= 10e-9,
        "edge at {edge}, crossing {CROSSING}"
    );
    assert!((edge - CROSSING).abs() < 1e-14, "edge at {edge}");
    // 60 us: rising edges at 1, 26, 51 us, falling edges in between: 5 changes.
    assert_eq!(edges(&t, "v(g)"), 5);
}

#[test]
fn c2_fixed_and_adaptive_edges_agree() {
    let netlist = fixture(CLI_FIXTURES, "ramp_threshold.cir");
    let fixed = run(&["run", "--fixed-step", netlist.as_str()]);
    let adaptive = run(&["run", netlist.as_str()]);
    for from in [0.0, 25e-6, 50e-6] {
        let a = first_at_least(&fixed, "v(g)", 1.0, from);
        let b = first_at_least(&adaptive, "v(g)", 1.0, from);
        assert!(
            (a - b).abs() <= 10e-9,
            "from {from}: fixed {a}, adaptive {b}"
        );
    }
}

#[test]
fn two_thresholds_in_one_step_switch_in_time_order() {
    // 1.5 V at 1.00909 us and 1.6 V at 1.00970 us: both inside the step 1.00 to 1.01 us.
    let mut s = Scratch::new();
    let netlist = s.write(
        "two.cir",
        "* two thresholds\nV1 a 0 pulse(0 3.3 1u 20n 20n 2u 5u)\n\
         B1 g 0 V=(v(a)>1.5) ? 1 : 0\nB2 h 0 V=(v(a)>1.6) ? 1 : 0\n\
         R1 g 0 1k\nR2 h 0 1k\n.tran 10n 2u\n.end\n",
    );
    let t = run(&["run", "--fixed-step", netlist.as_str()]);
    let g = first_at_least(&t, "v(g)", 1.0, 0.0);
    let h = first_at_least(&t, "v(h)", 1.0, 0.0);
    let cross_h = 1e-6 + 1.6 / 3.3 * 20e-9;
    assert!((g - CROSSING).abs() < 1e-14, "g at {g}");
    assert!((h - cross_h).abs() < 1e-14, "h at {h}");
    assert!(g < h);
    assert_eq!(edges(&t, "v(g)"), 1);
    assert_eq!(edges(&t, "v(h)"), 1);
}

#[test]
fn threshold_at_a_step_end_gives_one_edge() {
    // 0.1 V/ns from 1 us: 1 V at 1.01 us, a point of the 10 ns grid.
    let mut s = Scratch::new();
    let netlist = s.write(
        "end.cir",
        "* threshold at a step end\nV1 a 0 pwl(0 0 1u 0 1.033u 3.3)\n\
         B1 g 0 V=(v(a)>1) ? 1 : 0\nR1 g 0 1k\n.tran 10n 2u\n.end\n",
    );
    let t = run(&["run", "--fixed-step", netlist.as_str()]);
    assert_eq!(edges(&t, "v(g)"), 1);
    let g = first_at_least(&t, "v(g)", 1.0, 0.0);
    assert!((g - 1.01e-6).abs() < 1e-12, "edge at {g}");
}

#[test]
fn c4_unresolvable_ramp_still_fails() {
    // A node that oscillates inside every step, however short: no jump, no bend that
    // shrinks with the step. Same error as before LoHuWiKa#117.
    let mut s = Scratch::new();
    let netlist = s.write(
        "osc.cir",
        "* oscillation\nV1 a 0 pulse(0 3.3 1u 20n 20n 2u 5u)\n\
         B1 g 0 V=v(a)*sin(1e19*time)\nR1 g 0 1k\n.tran 10n 2u\n.end\n",
    );
    let r = cli(&["run", "--fixed-step", netlist.as_str()]);
    assert_eq!(r.code, 1, "stderr {}", r.err);
    assert_eq!(
        r.err,
        format!(
            "{netlist}: error: simulation failed: source-ramp interpolation tolerance not \
             reached\n"
        )
    );
    assert!(r.out.is_empty());
}

#[test]
fn c5_time_source_workaround_is_unchanged() {
    let mut s = Scratch::new();
    let netlist = s.write(
        "time.cir",
        "* same edge as B source of time\n\
         B0 a 0 V=(time<1u) ? 0 : (time<1.02u ? (time-1u)/20n*3.3 : 3.3)\n\
         B1 g 0 V=(v(a)>1.5) ? 1 : 0\nR1 g 0 1k\n.tran 10n 60u\n\
         .meas tran gmax max v(g)\n.end\n",
    );
    let r = cli(&["run", "--fixed-step", netlist.as_str()]);
    assert_eq!(r.code, 0, "stderr {}", r.err);
    assert!(r.err.contains("gmax | 1 "), "{}", r.err);
}
