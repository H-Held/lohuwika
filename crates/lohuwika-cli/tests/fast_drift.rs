// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#202: the fast mode keeps amplitude and frequency of oscillators and resonators
//! within 1 % of the normal mode. All results: `docs/api/fast-mode.md`.

use crate::support;

use support::{cli, Scratch, Table, ROOT};

/// Largest difference of amplitude and period (R1).
const LIMIT: f64 = 0.01;

/// Lossless tank of 1 MHz, started by a current pulse of half a period: 1000 periods.
const TANK: &str = "* tank\nI1 0 a PULSE(0 10m 0 1n 1n 0.5u 1)\nL1 a 0 25.33029591u\n\
     C1 a 0 1n\n.tran 10n 1m\n.end\n";

/// Peak-to-peak value and period of a signal in the second half of its run. Period: mean over
/// the rising crossings of the middle, `None` for fewer than 3.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wave {
    size: f64,
    period: Option<f64>,
}

fn wave(t: &[f64], y: &[f64]) -> Wave {
    let from = t.partition_point(|&x| x < t[t.len() - 1] / 2.0);
    let (t, y) = (&t[from..], &y[from..]);
    let high = y.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let low = y.iter().copied().fold(f64::INFINITY, f64::min);
    let middle = 0.5 * (high + low);
    let crossings: Vec<f64> = (1..y.len())
        .filter(|&k| y[k - 1] < middle && middle <= y[k])
        .map(|k| t[k - 1] + (middle - y[k - 1]) / (y[k] - y[k - 1]) * (t[k] - t[k - 1]))
        .collect();
    let n = crossings.len();
    Wave {
        size: high - low,
        period: (n > 2).then(|| (crossings[n - 1] - crossings[0]) / (n - 1) as f64),
    }
}

fn waves(netlist: &str, signals: &[&str], args: &[&str]) -> Vec<Wave> {
    let save = signals.join(",");
    let all = [&["run", netlist, "--save", &save], args].concat();
    let r = cli(&all);
    assert_eq!(r.code, 0, "{args:?}: {}", r.err);
    let table = Table::parse(&r.out);
    let t = table.col("time");
    signals.iter().map(|s| wave(t, table.col(s))).collect()
}

/// What of `b` is more than [`LIMIT`] away from `a`.
fn drift(a: Wave, b: Wave) -> Vec<&'static str> {
    let far = |x: f64, y: f64| (y / x - 1.0).abs() > LIMIT;
    let mut found = Vec::new();
    if far(a.size, b.size) {
        found.push("amplitude");
    }
    if let Some(p) = a.period {
        if b.period.map_or(true, |q| far(p, q)) {
            found.push("period");
        }
    }
    found
}

fn check(netlist: &str, signals: &[&str]) {
    let normal = waves(netlist, signals, &[]);
    for level in ["--fast=1", "--fast=2", "--fast=3"] {
        let fast = waves(netlist, signals, &[level]);
        for ((name, a), b) in signals.iter().zip(&normal).zip(fast) {
            let none: Vec<&str> = Vec::new();
            assert_eq!(drift(*a, b), none, "{level} {name}: {a:?}, {b:?}");
        }
    }
}

fn suite(name: &str, signals: &[&str]) {
    check(
        &format!("{ROOT}/scripts/bench/suite50/netlists/{name}.cir"),
        signals,
    );
}

/// C1: a lossless tank after 1000 periods, without and with tmax.
#[test]
fn c1_a_lossless_tank_keeps_amplitude_and_frequency() {
    let mut s = Scratch::new();
    check(&s.write("tank.cir", TANK), &["v(a)"]);
    let tmax = TANK.replace(".tran 10n 1m", ".tran 10n 1m 0 10n");
    check(&s.write("tmax.cir", &tmax), &["v(a)"]);
}

/// C1: the short netlists of suite50.
#[test]
fn c1_short_oscillators_and_resonators() {
    suite("osc_s1_colpitts", &["v(o)", "v(c)", "v(e)"]);
    suite("osc_s2_driven_coupled_rlc", &["v(a)", "v(b)"]);
    suite("osc_s3_astable", &["v(q1#base)", "v(q3#collector)"]);
    suite("lc_s1_delay_line10", &["v(n2)", "v(n10)"]);
    suite("lc_s2_cheby_lowpass7", &["v(in)", "v(b)"]);
    suite("lc_s3_pdn_small", &["v(m2)", "v(m2x)"]);
}

/// C2: the comparison finds a run that drifts: 10 fixed points per period of the tank make the
/// period `(w h)^2 / 12` = 3.3 % too long; a smaller tank voltage changes only the amplitude.
#[test]
fn c2_a_drifting_run_is_found() {
    let mut s = Scratch::new();
    let net = s.write("tank.cir", TANK);
    let good = waves(&net, &["v(a)"], &[])[0];
    let coarse = waves(&net, &["v(a)"], &["--fixed-step", "--max-step", "0.1u"])[0];
    assert!(drift(good, coarse).contains(&"period"), "{coarse:?}");
    let small = s.write("small.cir", &TANK.replace("10m", "9.8m"));
    let small = waves(&small, &["v(a)"], &[])[0];
    assert_eq!(drift(good, small), ["amplitude"], "{small:?}");
}

/// C1: the long netlists of suite50.
mod speed_medium {
    use super::suite;

    #[test]
    fn c1_osc_l1() {
        suite("osc_l1_ring_lc", &["v(n122)", "v(n90)"]);
    }

    #[test]
    fn c1_osc_l2() {
        suite("osc_l2_colpitts_ring", &["v(e19)", "v(o6)"]);
    }

    #[test]
    fn c1_osc_l3() {
        suite("osc_l3_phase_shift_line", &["v(n17)", "v(n21)"]);
    }

    #[test]
    fn c1_lc_l1() {
        suite("lc_l1_lc_grid2d", &["v(g_0_1)", "v(g_0_0)"]);
    }

    #[test]
    fn c1_lc_l2() {
        suite("lc_l2_lossy_tline", &["v(m1)", "v(n67)"]);
    }

    #[test]
    fn c1_lc_l3() {
        suite("lc_l3_pdn_grid", &["v(v_4_4)", "v(p_1_0)", "v(h_2_7)"]);
    }
}
