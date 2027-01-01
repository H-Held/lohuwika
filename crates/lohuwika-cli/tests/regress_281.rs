// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#281: the bridge rectifiers of LoHuWiKa#252 with a series resistance in the diodes, and
//! with fixed steps. 100 S next to 1e-12 S of leakage lost the leakage to rounding, and a fixed step
//! had no way past a node voltage `L di/dt` that jumps at any step size.
//! References: the runs without `rs` (LoHuWiKa#252), and volt-seconds by hand. Limits 1 %.

use crate::support;

use support::{cli, Scratch, Table, SOLVERS};

const NETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/regress_252/");
const FIXED: &[&str] = &["--fixed-step"];

/// Netlist `net` of LoHuWiKa#252 with the diode parameters `diode`, the phase of the mains in
/// degrees and the lines `options`.
fn netlist(net: &str, diode: &str, phase: &str, options: &str) -> String {
    let text = std::fs::read_to_string(format!("{NETS}{net}")).expect("netlist");
    let with = text
        .replace(".model D D\n", &format!(".model D D({diode})\n"))
        .replace("SIN(0 325 50)", &format!("SIN(0 325 50 0 0 {phase})"))
        .replace("\n.tran", &format!("\n{options}.tran"));
    assert!(with.contains(diode) && with.contains(phase) && with.contains(options));
    with
}

/// Rows of a run that must reach 30 ms.
fn rows(text: &str, args: &[&str]) -> Table {
    let mut s = Scratch::new();
    let path = s.write("net.cir", text);
    let r = cli(&[&["run", &path], args].concat());
    assert_eq!(r.code, 0, "{text}{args:?}: {}", r.err);
    let t = Table::parse(&r.out);
    let end = *t.col("time").last().expect("rows");
    assert!((end - 30e-3).abs() < 1e-9, "{text} ends at {end}");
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

/// Largest, smallest and mean current of the inductor, and the mean of `v(p)` from 10 ms.
fn values(t: &Table) -> [f64; 4] {
    let i = t.col("i(l1)");
    let top = i.iter().copied().fold(f64::MIN, f64::max);
    let low = i.iter().copied().fold(f64::MAX, f64::min);
    [top, low, mean(t, "i(l1)", 0.0), mean(t, "v(p)", 10e-3)]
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

/// Mean of `v(p)` of `rectifier_load.cir`, see `regress_252.rs`; `ohms` in series with each diode.
fn load_reference(ohms: f64) -> f64 {
    let sine = 2.0 * 325.0 / std::f64::consts::PI;
    let drop = 0.025852 * lohuwika_math::ln(10.0 / 1e-14) + 10.0 * ohms;
    sine - 100e-6 * 20.0 * 100.0 - 2.0 * drop
}

/// C1, C2: series resistance, fixed steps, and both, with both integration methods.
#[test]
fn the_rectifier_runs_with_series_resistance_and_fixed_steps() {
    let reference = values(&rows(&netlist("rectifier.cir", "", "0", ""), &[]));
    // By hand, see `regress_252.rs`.
    assert!(near(&reference[..2], &[46.45, -46.45]), "{reference:?}");
    for options in SOLVERS {
        for (diode, args) in [("rs=10m", &[][..]), ("", FIXED), ("rs=10m", FIXED)] {
            let t = rows(&netlist("rectifier.cir", diode, "0", options), args);
            let got = values(&t);
            assert!(
                near(&got, &reference),
                "{diode} {options}{args:?}: {got:?} {reference:?}"
            );
            check_pause(&t);
        }
    }
}

/// C1, C2 for the load current. `v(p)` holds `L di/dt`: ringing would show in its mean and peak.
#[test]
fn the_loaded_rectifier_runs_with_series_resistance_and_fixed_steps() {
    for options in SOLVERS {
        for (diode, ohms, args) in [
            ("rs=10m", 0.01, &[][..]),
            ("", 0.0, FIXED),
            ("rs=10m", 0.01, FIXED),
        ] {
            let t = rows(&netlist("rectifier_load.cir", diode, "0", options), args);
            let [top, low, _, volts] = values(&t);
            let want = [10.0, -10.0, load_reference(ohms)];
            assert!(
                near(&[top, low, volts], &want),
                "{diode} {options}{args:?}: {top} A, {low} A, {volts} V, {want:?}"
            );
            let peak = t.col("v(p)").iter().copied().fold(f64::MIN, f64::max);
            // 325 V less two diodes of 0.9 V.
            assert!(
                near(&[peak], &[323.2]),
                "{diode} {options}{args:?}: {peak} V"
            );
        }
    }
}

/// Other resistances, phases of the mains and step sizes: the fix does not hang on one point.
#[test]
fn other_resistances_phases_and_steps_run_too() {
    // Half a turn of the mains turns the current around.
    for (phase, sign) in [("0", 1.0), ("180", -1.0)] {
        for diode in ["rs=100u", "rs=1m", "rs=7m", "rs=11m"] {
            let t = rows(&netlist("rectifier.cir", diode, phase, ""), &[]);
            let got = values(&t);
            let want = [46.45, -46.45, sign * 7.2656, 200.0];
            assert!(near(&got, &want), "{diode} {phase}: {got:?}");
        }
        let got = values(&rows(&netlist("rectifier.cir", "", phase, ""), FIXED));
        assert!(
            near(&got, &[46.45, -46.45, sign * 7.2656, 200.0]),
            "{got:?}"
        );
    }
    for step in ["2.7u", "10u", "100u"] {
        let net = netlist("rectifier.cir", "", "0", "");
        let got = values(&rows(&net, &["--fixed-step", "--max-step", step]));
        assert!(
            near(&got, &[46.45, -46.45, 7.2656, 200.0]),
            "{step}: {got:?}"
        );
    }
}

/// Negative: 1 Ohm in series is not taken for 10 mOhm, by the same limits.
#[test]
fn a_large_series_resistance_is_noticed() {
    let got = values(&rows(&netlist("rectifier.cir", "rs=1", "0", ""), &[]));
    assert!(!near(&got[..1], &[46.45]), "{got:?}");
    // 325 V - 201.7 V would give 61 A through 2 Ohm; the inductor leaves about half.
    assert!((25.0..35.0).contains(&got[0]), "{got:?}");
}

/// Negative: a circuit that loses its solution at 5 us still stops with the same line, with a small
/// resistor in it and with fixed steps too.
#[test]
fn a_circuit_that_loses_its_solution_still_stops() {
    let message = "error: simulation failed: Newton iteration failed; decrease max-step or \
                   relax tolerances";
    for (options, dt) in SOLVERS.into_iter().zip(["2.5e-14", "9.54e-14"]) {
        for (args, end) in [
            (&[][..], format!(" (t=5e-06 s, dt={dt} s)\n")),
            (FIXED, "\n".into()),
        ] {
            let mut s = Scratch::new();
            let net = format!(
                "none\nB1 a 0 V=(time>5u)?((v(a)>0.5)?0:1):0.2\nR1 a m 10m\nR2 m 0 1k\n\
                 L1 m 0 1\n{options}.tran 1u 10u\n.end\n"
            );
            let r = cli(&[&["run", &s.write("none.cir", &net)], args].concat());
            assert_eq!(r.code, 1);
            let want = format!("{message}{end}");
            assert!(r.err.ends_with(&want), "{options}{args:?}: {}", r.err);
            assert!(r.out.is_empty());
        }
    }
}

/// Negative: without an inductor a fixed step that fails still stops the run, as before.
#[test]
fn a_fixed_step_without_an_inductor_still_stops() {
    let mut s = Scratch::new();
    let net = "none\nB1 a 0 V=(time>5u)?((v(a)>0.5)?0:1):0.2\nR1 a 0 1k\n.tran 1u 10u\n.end\n";
    let r = cli(&["run", "--fixed-step", &s.write("none.cir", net)]);
    assert_eq!(r.code, 1);
    let want = "error: simulation failed: Newton iteration failed; decrease max-step or \
                relax tolerances\n";
    assert!(r.err.ends_with(want), "{}", r.err);
    assert!(r.out.is_empty());
}

/// Negative: a source that no step resolves still stops a fixed step, also next to an inductor. Only
/// a node at the inductor gets the adaptive steps.
#[test]
fn an_unresolvable_ramp_next_to_an_inductor_still_stops() {
    let mut s = Scratch::new();
    let net = s.write(
        "osc.cir",
        "* oscillation\nV1 a 0 pulse(0 3.3 1u 20n 20n 2u 5u)\n\
         B1 g 0 V=v(a)*sin(1e19*time)\nR1 g 0 1k\nR2 a l 1k\nL1 l 0 1m\nD1 0 l D\n\
         .model D D\n.tran 10n 2u\n.end\n",
    );
    let r = cli(&["run", "--fixed-step", &net]);
    assert_eq!(r.code, 1);
    let want = "error: simulation failed: source-ramp interpolation tolerance not reached\n";
    assert!(r.err.ends_with(want), "{}", r.err);
    assert!(r.out.is_empty());
}
