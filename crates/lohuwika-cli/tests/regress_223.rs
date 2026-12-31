// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#223: LED channel with a power MOSFET, freewheel diode, wiring inductances and
//! large capacitors with a small ESR. The time step fell to 1e-16 s, where the voltage at the
//! ESR is only rounding. Reference: ngspice (`repro/ERGEBNIS.md` of the ticket), limits 1 %,
//! only `iled` of K1 has 2 %.
//! `data/regress_223/lib` is a project part library under CC-BY-4.0, see its manifest.

use crate::support;

use support::{cli, meas_value, Scratch};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/regress_223");

/// Values of the `.meas` lines `names` after a run to the end.
fn measured<const N: usize>(net: &str, names: [&str; N]) -> [f64; N] {
    let lib = format!("{DIR}/lib");
    // TC-177-2: `--ratings off`. The pins of these parts have current limits, which are checked
    // since LoHuWiKa#177. This test is about the values.
    let r = cli(&[
        "run",
        net,
        "--library",
        &lib,
        "--record",
        "none",
        "--ratings",
        "off",
    ]);
    assert_eq!(r.code, 0, "{net}: {}", r.err);
    names.map(|n| meas_value(&r.err, n))
}

/// `value` within 1 % of `reference`.
fn near(value: f64, reference: f64) -> bool {
    (value - reference).abs() <= 0.01 * reference
}

/// `iled` of K1 within 2 % of `reference`, as Henry decided on 2026-12-30
/// (`decisions/closed/2026-12-22-223-k1-led-current-limit.md`): ngspice with the same level 1
/// model gives 1.10498 A too, so the 1.3 % come from the model. 1 % again as soon as the
/// netlist uses the model of LoHuWiKa#221.
fn near_k1_current(value: f64, reference: f64) -> bool {
    (value - reference).abs() <= 0.02 * reference
}

/// The netlist `name`, changed by `edit`.
fn variant(s: &mut Scratch, name: &str, edit: impl Fn(&str) -> String) -> String {
    let text = std::fs::read_to_string(format!("{DIR}/cir/{name}")).expect("netlist");
    let new = edit(&text);
    assert_ne!(text, new);
    s.write("variant.cir", &new)
}

/// `text` with every line that starts with `start` replaced by `line`.
fn replaced(text: &str, start: &str, line: &str) -> String {
    text.lines()
        .map(|l| if l.starts_with(start) { line } else { l })
        .fold(String::new(), |all, l| all + l + "\n")
}

#[test]
fn turn_off_at_24_volts() {
    let [current, peak] = measured(&format!("{DIR}/cir/K3_off_24V.cir"), ["iled_pre", "vdspk"]);
    assert!(near(current, 2.377), "iled_pre {current}");
    assert!(near(peak, 24.91), "vdspk {peak}");
    // Negative: 2 % more does not pass.
    assert!(!near(1.02 * current, 2.377));
    assert!(!near(1.02 * peak, 24.91));
}

#[test]
fn turn_off_at_30_volts() {
    let [current, peak] = measured(&format!("{DIR}/cir/K4_off_30V.cir"), ["iled_pre", "vdspk"]);
    assert!(near(current, 4.255), "iled_pre {current}");
    assert!(near(peak, 30.96), "vdspk {peak}");
}

#[test]
fn variants_of_the_diagnosis_run() {
    let mut s = Scratch::new();
    let start = |t: &str| replaced(t, ".ic ", "").replace(" uic", "");
    let net = variant(&mut s, "K3_off_24V.cir", start);
    let [current] = measured(&net, ["iled_pre"]);
    assert!(near(current, 2.377), "operating point: {current}");
    // 0.02 Ohm instead of the MOSFET: no turn-off, the current stays.
    let net = variant(&mut s, "K3_off_24V.cir", |t| {
        replaced(t, "XM ", "Rm dq src 0.02")
    });
    let [current] = measured(&net, ["iled_pre"]);
    assert!(near(current, 2.377), "resistor: {current}");
    // Without the freewheel diode the inductances drive the drain far above the supply.
    let net = variant(&mut s, "K3_off_24V.cir", |t| replaced(t, "XD ", ""));
    let [peak] = measured(&net, ["vdspk"]);
    assert!(peak > 100.0, "no diode: {peak}");
}

/// Release build, one run each (2026-12-22, machine shared with a test run): 17 s and 26 s.
mod speed_medium {
    use super::*;

    #[test]
    fn pwm_80_khz() {
        let net = format!("{DIR}/cir/K1_pwm80k_d50_24V.cir");
        let [current, peak, gate] = measured(&net, ["iled", "vdsmax", "vgmax"]);
        assert!(near_k1_current(current, 1.120), "iled {current}");
        // Negative: 2 % less or 4 % more does not pass.
        assert!(!near_k1_current(0.98 * current, 1.120));
        assert!(!near_k1_current(1.04 * current, 1.120));
        assert!(near(peak, 24.90), "vdsmax {peak}");
        assert!(near(gate, 11.69), "vgmax {gate}");
    }

    #[test]
    fn shortest_pulse_140_ns() {
        let net = format!("{DIR}/cir/K2_min140ns_24V.cir");
        let [peak, gate] = measured(&net, ["vdsmax", "vgmax"]);
        assert!(near(peak, 24.83), "vdsmax {peak}");
        assert!(near(gate, 11.58), "vgmax {gate}");
    }
}
