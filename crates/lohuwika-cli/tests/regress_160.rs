// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#160: a MOSFET switches an LED strip at 78 kHz over an inductive line. The strip lies
//! between two inductors: nothing but `L di/dt` sets its voltage to ground.
//! Reference: ngspice 44.2, maximum step 0.2 ns, limits 2 %.

use crate::support;

use lohuwika_spice::import::{build_simulation, ImportOptions};
use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
use support::{cli, meas_value, Scratch};

const NETS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/regress_160/");
const CLAMP: [(&str, f64); 4] = [
    ("vdmax", 25.005),
    ("ilk", 2.1824),
    ("idmax", 2.1454),
    ("idavg", 68.47e-3),
];
const NO_CLAMP: [(&str, f64); 2] = [("vdmax", 175.25), ("ilk", 2.2551)];

/// Results of a run to the end with at most 1 000 000 steps that miss their reference.
fn missed(net: &str, options: &[&str], want: &[(&str, f64)]) -> Vec<String> {
    let fixed = ["run", net, "--record", "none", "--max-steps", "1000000"];
    let r = cli(&[&fixed, options].concat());
    assert_eq!(r.code, 0, "{}", r.err);
    want.iter()
        .map(|&(name, reference)| (name, meas_value(&r.err, name), reference))
        .filter(|(_, value, reference)| (value - reference).abs() > 0.02 * reference)
        .map(|(name, value, _)| format!("{name} = {value}"))
        .collect()
}

#[test]
fn the_clamped_line_runs() {
    let net = format!("{NETS}led_line_clamp.cir");
    assert_eq!(missed(&net, &[], &CLAMP), [""; 0]);
}

/// The clamp diode turns on within one step of 10 ns. Without finer steps there the current of
/// its capacitance changes sign at every step, and `idmax` is 2.52 A.
#[test]
fn the_clamped_line_runs_with_fixed_steps() {
    let net = format!("{NETS}led_line_clamp.cir");
    assert_eq!(missed(&net, &["--fixed-step"], &CLAMP), [""; 0]);
}

#[test]
fn the_open_line_runs() {
    let net = format!("{NETS}led_line_no_clamp.cir");
    assert_eq!(missed(&net, &[], &NO_CLAMP), [""; 0]);
}

/// Negative: without the clamp diode `vdmax` misses its reference.
#[test]
fn a_missing_clamp_diode_is_found() {
    let text = std::fs::read_to_string(format!("{NETS}led_line_clamp.cir")).expect("netlist");
    let open = text.replace("\nD1 da vp dfast", "\nR1 da vp 1meg");
    assert_ne!(text, open);
    let mut s = Scratch::new();
    let missed = missed(&s.write("open.cir", &open), &[], &CLAMP);
    assert!(missed.iter().any(|m| m.starts_with("vdmax")), "{missed:?}");
}

/// Negative: a run that needs more steps than allowed still stops.
#[test]
fn the_step_limit_still_stops_the_run() {
    let net = format!("{NETS}led_line_clamp.cir");
    let r = cli(&["run", &net, "--max-steps", "1000"]);
    assert_eq!(r.code, 1);
    let want = "error: simulation failed: maximum step count 1000 exceeded at t = ";
    assert!(r.err.contains(want), "{}", r.err);
    assert!(r.err.contains(" s; raise it with --max-steps"), "{}", r.err);
}

/// The general solver, which runs what the compiled one does not take.
#[test]
fn the_general_solver_reaches_the_end() {
    for net in ["led_line_clamp.cir", "led_line_no_clamp.cir"] {
        let text = std::fs::read_to_string(format!("{NETS}{net}")).expect("netlist");
        let deck = read_spice_text(&text, NETS, net, &ReadOptions::default());
        let flat = flatten(&deck, &FlattenOptions::default());
        let mut sim = build_simulation(&flat, &ImportOptions::default()).expect("netlist");
        sim.settings.compiled = false;
        sim.settings.max_steps = Some(1_000_000);
        let r = sim.circuit.run(&sim.settings).expect("run");
        let end = r.samples.last().expect("samples").time;
        assert!((end - 384e-6).abs() < 1e-12, "{net} ends at {end}");
    }
}
