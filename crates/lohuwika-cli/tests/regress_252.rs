// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#252: bridge rectifier with an inductor on the mains side and diodes without
//! capacitance. When the diodes stop the current, nothing stores the voltage of the nodes between
//! inductor and bridge. The trapezoid rule and BDF2 sent them hundreds of volts away.
//! References: the same circuit with `cjo=100p`, and volt-seconds by hand. Limits 1 %.

use crate::support;

use support::{cli, Scratch, Table, SOLVERS};

const NETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/regress_252/");

/// Text of the netlist `net` with the lines `options`.
fn netlist(net: &str, options: &str) -> String {
    let text = std::fs::read_to_string(format!("{NETS}{net}")).expect("netlist");
    let with = text.replace("\n.tran", &format!("\n{options}.tran"));
    assert!(with.contains(".tran 30u 30m"));
    with
}

/// Rows of a run that must reach 30 ms.
fn rows(net: &str, options: &str, args: &[&str]) -> Table {
    let mut s = Scratch::new();
    let path = s.write(net, &netlist(net, options));
    let r = cli(&[&["run", &path], args].concat());
    assert_eq!(r.code, 0, "{net} {options}{args:?}: {}", r.err);
    let t = Table::parse(&r.out);
    let end = *t.col("time").last().expect("rows");
    assert!((end - 30e-3).abs() < 1e-9, "{net} ends at {end}");
    t
}

/// Mean of the column `name` from `from` to the end (trapezoids).
fn mean(t: &Table, name: &str, from: f64) -> f64 {
    let (time, y) = (t.col("time"), t.col(name));
    let (mut area, mut span) = (0.0, 0.0);
    for i in 1..time.len() {
        if time[i - 1] >= from {
            let dt = time[i] - time[i - 1];
            area += 0.5 * (y[i] + y[i - 1]) * dt;
            span += dt;
        }
    }
    area / span
}

/// Largest, smallest and mean current of the inductor.
fn current(t: &Table) -> [f64; 3] {
    let i = t.col("i(l1)");
    let top = i.iter().copied().fold(f64::MIN, f64::max);
    let low = i.iter().copied().fold(f64::MAX, f64::min);
    [top, low, mean(t, "i(l1)", 0.0)]
}

/// Every value within 1 % of its reference.
fn near(values: &[f64], references: &[f64]) -> bool {
    let close = |(v, r): (&f64, &f64)| (v - r).abs() <= 0.01 * r.abs();
    values.len() == references.len() && values.iter().zip(references).all(close)
}

/// All diodes block from 11.02 ms to 12.09 ms: no current, and the bridge sees the mains.
fn check_pause(t: &Table) {
    let (time, i) = (t.col("time"), t.col("i(l1)"));
    let (s, a) = (t.col("v(s)"), t.col("v(a)"));
    let pause: Vec<usize> = (0..time.len())
        .filter(|&k| (11.1e-3..12.0e-3).contains(&time[k]))
        .collect();
    assert!(pause.len() > 10, "{} rows", pause.len());
    for k in pause {
        assert!(i[k].abs() < 1e-9, "{} A at {}", i[k], time[k]);
        let across = a[k] - s[k];
        assert!(across.abs() < 1.0, "v(a) off {across} V at {}", time[k]);
    }
}

/// Mean of `v(p)` with 10 A of load. Per half period the inductor turns from -10 A to 10 A and
/// takes `L * 20 A` of the volt-seconds; two diodes drop `Vt * ln(10 A / IS)` each.
fn load_reference() -> f64 {
    let sine = 2.0 * 325.0 / std::f64::consts::PI;
    sine - 100e-6 * 20.0 * 100.0 - 2.0 * 0.025852 * lohuwika_math::ln(10.0 / 1e-14)
}

#[test]
fn the_rectifier_runs_to_the_end() {
    let reference = current(&rows("rectifier_cjo.cir", "", &[]));
    // Largest current by hand: volt-seconds of the inductor between the two crossings of
    // 325 V sin(wt) with 200 V and two diodes (201.8 V), divided by 10 mH.
    assert!(near(&reference[..2], &[46.45, -46.45]), "{reference:?}");
    for options in SOLVERS {
        let t = rows("rectifier.cir", options, &[]);
        let got = current(&t);
        assert!(near(&got, &reference), "{options}: {got:?} {reference:?}");
        check_pause(&t);
    }
    let t = rows("rectifier.cir", "", &["--max-step", "1u"]);
    let got = current(&t);
    assert!(near(&got, &reference), "1 us: {got:?} {reference:?}");
    check_pause(&t);
}

#[test]
fn the_loaded_rectifier_runs_with_short_steps_and_with_gear() {
    for (options, args) in [("", &["--max-step", "1u"][..]), (SOLVERS[1], &[])] {
        let t = rows("rectifier_load.cir", options, args);
        let volts = mean(&t, "v(p)", 10e-3);
        assert!(near(&[volts], &[load_reference()]), "{options}: {volts} V");
        let [top, low, _] = current(&t);
        assert!(near(&[top, low], &[10.0, -10.0]), "{top} A, {low} A");
    }
}

/// Negative: a load of 220 V instead of 200 V misses the reference, and so do values 2 % off.
#[test]
fn a_wrong_current_is_noticed() {
    let reference = current(&rows("rectifier.cir", "", &[]));
    assert!(near(&reference, &reference));
    assert!(!near(&reference.map(|i| 1.02 * i), &reference));
    let text = netlist("rectifier.cir", "").replace("V2 p 0 200", "V2 p 0 220");
    let mut s = Scratch::new();
    let r = cli(&["run", &s.write("high.cir", &text)]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(!near(&current(&Table::parse(&r.out)), &reference));
}

/// Negative: a circuit that loses its solution at 5 us still stops there with the same line as
/// before, although the step got the new try.
#[test]
fn a_circuit_that_loses_its_solution_still_stops() {
    for (options, dt) in SOLVERS.into_iter().zip(["2.5e-14", "9.54e-14"]) {
        let mut s = Scratch::new();
        let net = format!(
            "none\nB1 a 0 V=(time>5u)?((v(a)>0.5)?0:1):0.2\nR1 a 0 1k\n{options}.tran 1u 10u\n.end\n"
        );
        let r = cli(&["run", &s.write("none.cir", &net)]);
        assert_eq!(r.code, 1);
        let want = format!(
            "error: simulation failed: Newton iteration failed; decrease max-step or \
             relax tolerances (t=5e-06 s, dt={dt} s)\n"
        );
        assert!(r.err.contains(&want), "{}", r.err);
    }
}

/// Release build, times in `SUMMARY.md` of the ticket.
mod speed_medium {
    use super::*;

    #[test]
    fn the_loaded_rectifier_runs_with_default_settings() {
        let volts = mean(&rows("rectifier_load.cir", "", &[]), "v(p)", 10e-3);
        assert!(near(&[volts], &[load_reference()]), "{volts} V");
    }
}
