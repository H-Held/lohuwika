// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#135: power-on and fault scenarios of a 3.3 V ESP32 / ESP32-S3 supply (eval C1 to
//! C16). Each scenario runs a SPICE netlist through `lohuwika run`; `.meas tran` measures and
//! `.check` holds the limit. Safe variant: exit 0, all `PASS`. Bad variant: exit 3, the
//! named rows `FAIL`, last line `error E1001`. Where a closed-form answer exists, the
//! measured value is also compared with it (independent reference).
//!
//! The chip is a generic load (resistor 41.25 Ohm = 80 mA at 3.3 V, current pulse for the
//! WiFi TX peak, own 10 uF + 100 nF), pins have generic ESD diodes to VDD and GND
//! (`generic_esd_diode`). Limits are assumptions from the public Espressif datasheets,
//! listed in `docs/esp32-power-faults.md`. No destruction model: the engine compares
//! against limits, the part does not "break".

#![allow(clippy::disallowed_methods)] // std maths only for independent reference values
use crate::support;

use support::{cli, meas_row, Run, Scratch, Table};

/// VDD absolute maximum (V).
const VDD_ABS_MAX: f64 = 3.6;
/// VDD recommended minimum (V).
const VDD_MIN: f64 = 3.0;
/// Brown-out window (V): reset somewhere between these levels.
const BOR_LOW: f64 = 2.43;
const BOR_HIGH: f64 = 2.8;
/// Assumed safe current into one ESD diode (A).
const INJ_MAX: f64 = 2e-3;
/// Thermal voltage of the engine's diode model (V).
const VT: f64 = 0.02585;
/// Saturation current of `generic_esd_diode` (A).
const IS: f64 = 1e-14;

/// Chip on the 3.3 V rail `vdd`: own 10 uF (5 mOhm ESR) + 100 nF, 80 mA active load.
const CHIP: &str = "C2 vdd c2 10u\nR2 c2 0 5m\nC3 vdd 0 100n\nRl vdd 0 41.25\n";
/// Generic LDO: output `min(vin - dropout, 3.3)`, input current = output current (sensed
/// over 10 mOhm). `{d}` = dropout.
const LDO: &str = "Bldo o1 0 v=min(max(v(in)-{d},0),3.3)\nRs o1 vdd 0.01\n\
                   Bin in 0 i=(v(o1)-v(vdd))/0.01\n";
/// Pad `{p}` with ESD diodes; the upper diode current is `i(vsh)`.
const ESD: &str = ".model generic_esd_diode d is=1e-14 n=1 cjo=1p\n\
                   Vsh {p} dpin 0\nDh dpin vdd generic_esd_diode\nDl 0 {p} generic_esd_diode\n";

fn ldo(dropout: &str) -> String {
    LDO.replace("{d}", dropout)
}

fn esd(pad: &str) -> String {
    ESD.replace("{p}", pad)
}

/// Write `body` as a netlist and run it.
fn run(body: &str) -> Run {
    run_csv(body).0
}

/// [`run`], plus the CSV of the run.
fn run_csv(body: &str) -> (Run, Table) {
    let mut s = Scratch::new();
    let path = s.write("esp32.cir", &format!("esp32 power test\n{body}.end\n"));
    let csv = s.path("esp32.csv");
    let r = cli(&["run", &path, "-o", &csv.to_string_lossy()]);
    let text = std::fs::read_to_string(&csv).unwrap_or_else(|_| "time".to_owned());
    let _ = std::fs::remove_file(&csv);
    (r, Table::parse(&text))
}

/// `v(vdd)` at the first time `v(en)` reaches `level`.
fn vdd_when_en_reaches(t: &Table, level: f64) -> f64 {
    let (time, en) = (t.col("time"), t.col("v(en)"));
    let k = (1..en.len())
        .find(|&k| en[k - 1] < level && en[k] >= level)
        .expect("EN reaches the level");
    let tc = time[k - 1] + (level - en[k - 1]) / (en[k] - en[k - 1]) * (time[k] - time[k - 1]);
    t.at("v(vdd)", tc)
}

/// Row `name` of the measurement table: value and result cell.
fn row(r: &Run, name: &str) -> (f64, String) {
    let cells = meas_row(&r.err, name);
    (cells[1].parse().expect("number"), cells[5].clone())
}

/// Safe variant: exit 0, every named row `PASS`; returns the values.
fn pass(r: &Run, names: &[&str]) -> Vec<f64> {
    assert_eq!(r.code, 0, "stderr {}", r.err);
    assert!(!r.err.contains("E1001"), "{}", r.err);
    names
        .iter()
        .map(|n| {
            let (v, res) = row(r, n);
            assert_eq!(res, "PASS", "{n} in {}", r.err);
            v
        })
        .collect()
}

/// Bad variant: exit 3, the `fail` rows `FAIL`, the `ok` rows `PASS`, exact E1001 line.
fn detected(r: &Run, fail: &[&str], ok: &[&str]) -> Vec<f64> {
    assert_eq!(r.code, 3, "stderr {}", r.err);
    for n in ok {
        assert_eq!(row(r, n).1, "PASS", "{n} in {}", r.err);
    }
    let want = format!(
        "error E1001: {} of {} checks failed",
        fail.len(),
        fail.len() + ok.len()
    );
    assert_eq!(r.err.lines().last(), Some(want.as_str()), "{}", r.err);
    fail.iter()
        .map(|n| {
            let (v, res) = row(r, n);
            assert_eq!(res, "FAIL", "{n} in {}", r.err);
            v
        })
        .collect()
}

fn near(v: f64, want: f64, rel: f64) {
    assert!(
        (v - want).abs() <= rel * want.abs(),
        "{v} not within {rel} of {want}"
    );
}

/// Peak of a step `v` into series `r`, `l` and `c` with load `rl` across `c` (second order,
/// underdamped): final value times `1 + exp(-pi zeta / sqrt(1 - zeta^2))`.
fn rlc_peak(v: f64, r: f64, l: f64, c: f64, rl: f64) -> f64 {
    let z0 = (l / c).sqrt();
    let zeta = r / (2.0 * z0) + z0 / (2.0 * rl);
    let fin = v * rl / (rl + r);
    fin * (1.0 + (-std::f64::consts::PI * zeta / (1.0 - zeta * zeta).sqrt()).exp())
}

/// Current of source `v` through `r` and one diode `IS`, `VT` (bisection).
fn diode_current(v: f64, r: f64) -> f64 {
    let (mut lo, mut hi) = (0.0, v / r);
    for _ in 0..200 {
        let i = 0.5 * (lo + hi);
        if VT * (i / IS + 1.0).ln() + i * r > v {
            hi = i;
        } else {
            lo = i;
        }
    }
    0.5 * (lo + hi)
}

// ---- 1. Hot plug, ceramic only ------------------------------------------------------------

/// 5 V source with 1 uH / 0.1 Ohm cable plugged at 10 us into the LDO input `in`; `extra`
/// adds parts. LDO input limit 6 V (generic LDO, assumed).
fn hot_plug_ldo(extra: &str) -> Run {
    run(&format!(
        "V1 src 0 pulse(0 5 10u 50n 50n 1 2)\nLc src a 1u\nRc a in 0.1\n\
         C1 in c1 10u\nR1 c1 0 5m\n{}{CHIP}{extra}.tran 10n 200u\n\
         .meas tran vin_max max v(in)\n.meas tran vdd_max max v(vdd)\n\
         .check vin_max max=6\n.check vdd_max max={VDD_ABS_MAX}\n",
        ldo("0.3")
    ))
}

#[test]
fn c1_hot_plug_5v_ceramic_only_overshoots_ldo_input() {
    let v = detected(&hot_plug_ldo(""), &["vin_max"], &["vdd_max"]);
    // 5 V rings to about 1.7x: far above the 6 V input limit.
    assert!(v[0] > 8.0, "{}", v[0]);
}

#[test]
fn c2_hot_plug_5v_with_electrolytic_stays_below_ldo_limit() {
    // 100 uF electrolytic, ESR 0.3 Ohm, damps the 10 uF / 1 uH ringing.
    let v = pass(
        &hot_plug_ldo("Ce in e1 100u\nRe e1 0 0.3\n"),
        &["vin_max", "vdd_max"],
    );
    assert!(v[0] <= 6.0 && v[1] <= VDD_ABS_MAX, "{v:?}");
}

#[test]
fn c3_hot_plug_5v_electrolytic_with_high_esr_still_detected() {
    // Same 100 uF with 1 Ohm ESR: too little damping, still over 6 V.
    let r = hot_plug_ldo("Ce in e1 100u\nRe e1 0 1\n");
    let v = detected(&r, &["vin_max"], &["vdd_max"]);
    assert!(v[0] > 6.0, "{}", v[0]);
}

/// 3.3 V source with 1 uH / 0.1 Ohm cable plugged straight onto the rail.
fn hot_plug_rail(extra: &str) -> Run {
    run(&format!(
        "V1 src 0 pulse(0 3.3 10u 50n 50n 1 2)\nLc src a 1u\nRc a vdd 0.1\n{CHIP}{extra}\
         .tran 10n 200u\n.meas tran vdd_max max v(vdd)\n.check vdd_max max={VDD_ABS_MAX}\n"
    ))
}

#[test]
fn c4_hot_plug_3v3_on_rail_ceramic_only_exceeds_abs_max() {
    let v = detected(&hot_plug_rail(""), &["vdd_max"], &[]);
    // Reference: series RLC, R = 0.1 + 0.005, C = 10.1 uF, load 41.25 Ohm.
    near(v[0], rlc_peak(3.3, 0.105, 1e-6, 10.1e-6, 41.25), 0.01);
}

#[test]
fn c5_hot_plug_3v3_on_rail_with_electrolytic_stays_in_limit() {
    let v = pass(
        &hot_plug_rail("Ce vdd e1 220u\nRe e1 0 0.15\n"),
        &["vdd_max"],
    );
    assert!(v[0] <= VDD_ABS_MAX && v[0] > 3.2, "{}", v[0]);
}

// ---- 2. Back-powering over UART -----------------------------------------------------------

/// USB-serial TX idles high (3.3 V, 50 Ohm driver) into RX while ESP32 VDD has no supply.
/// Unpowered board: 1 kOhm (assumed) plus the chip capacitors. `rser` = series resistor.
fn back_power(rser: &str) -> Run {
    run(&format!(
        "Vtx tx 0 3.3\nRdrv tx txo 50\nRser txo rx {rser}\n{}\
         C2 vdd c2 10u\nR2 c2 0 5m\nC3 vdd 0 100n\nRoff vdd 0 1k\n.tran 10u 100m\n\
         .meas tran i_inj max i(vsh)\n.meas tran vdd_max max v(vdd)\n\
         .check i_inj max={INJ_MAX}\n.check vdd_max max=1\n",
        esd("rx")
    ))
}

#[test]
fn c6_uart_before_power_phantom_powers_the_rail() {
    let v = detected(&back_power("0.001"), &["i_inj", "vdd_max"], &[]);
    // Reference: 3.3 V through 50 + 1000 Ohm and one diode.
    let i = diode_current(3.3, 1050.001);
    near(v[0], i, 0.01);
    near(v[1], i * 1000.0, 0.01);
    // Rail sits inside the brown-out window: chip half powered.
    assert!(v[1] > BOR_LOW && v[1] < BOR_HIGH, "{}", v[1]);
}

#[test]
fn c7_uart_with_10k_series_resistor_stays_small() {
    let v = pass(&back_power("10k"), &["i_inj", "vdd_max"]);
    near(v[0], diode_current(3.3, 11050.0), 0.01);
    assert!(v[0] < 0.3e-3 && v[1] < 0.3, "{v:?}");
}

// ---- 3. ADC overload ----------------------------------------------------------------------

/// 5 V step from a 10 Ohm source on an ADC pin, ESP32 powered (3.3 V, 50 mOhm). `front`:
/// parts between source and pad. Checks: clamp current, pin over VDD (+0.3 V), ADC range
/// 3.1 V.
fn adc(front: &str) -> Run {
    run(&format!(
        "Vdd sup 0 3.3\nRsup sup vdd 0.05\n{CHIP}{}\
         Vsig s 0 pulse(0 5 100u 1u 1u 1 2)\nRsrc s so 10\n{front}.tran 1u 1m\n\
         .meas tran i_clamp max i(vsh)\n.meas tran pin_over max v(pad,vdd)\n\
         .meas tran pin_max max v(pad)\n\
         .check i_clamp max={INJ_MAX}\n.check pin_over max=0.3\n.check pin_max max=3.1\n",
        esd("pad")
    ))
}

#[test]
fn c8_adc_5v_direct_detected() {
    let v = detected(
        &adc("Rser so pad 0.001\n"),
        &["i_clamp", "pin_over", "pin_max"],
        &[],
    );
    assert!(v[0] > 50e-3, "clamp current {}", v[0]);
}

#[test]
fn c9_adc_10k_series_limits_current_but_pin_still_over_vdd() {
    let r = adc("Rser so pad 10k\n");
    let v = detected(&r, &["pin_over", "pin_max"], &["i_clamp"]);
    // Clamp current fine, but the diode still holds the pin about 0.6 V over VDD: abs max
    // broken, ADC reads full scale.
    assert!(v[0] > 0.5, "{}", v[0]);
    assert!(row(&r, "i_clamp").0 < 0.2e-3);
}

#[test]
fn c10_adc_divider_keeps_pin_in_range() {
    let v = pass(
        &adc("Rser so pad 10k\nRdiv pad 0 15k\n"),
        &["i_clamp", "pin_over", "pin_max"],
    );
    // Divider 10k / 15k: 5 V -> 3.0 V.
    near(v[2], 5.0 * 15e3 / (25e3 + 10.001), 0.001);
}

// ---- 4. Supply ramp and EN ----------------------------------------------------------------

/// VDD ramps 0 -> 3.3 V in `ramp`; EN from 10k to VDD and `cen` to GND. Delay from VDD
/// 3.0 V to EN at VIH (0.75 x 3.3 V = 2.475 V) must be at least 50 us.
fn ramp(ramp: &str, cen: &str, tran: &str) -> (Run, Table) {
    run_csv(&format!(
        "Vdd vdd 0 pwl(0 0 {ramp} 3.3)\nRl vdd 0 41.25\nRen vdd en 10k\nCen en 0 {cen}\n\
         .tran {tran}\n\
         .meas tran en_delay trig v(vdd) val={VDD_MIN} rise=1 targ v(en) val=2.475 rise=1\n\
         .check en_delay min=50u\n"
    ))
}

#[test]
fn c11_en_rc_with_10ms_ramp_starts_after_vdd_good() {
    let (r, t) = ramp("10m", "1u", "10u 100m");
    let v = pass(&r, &["en_delay"]);
    // VDD already at its end value when EN reaches VIH.
    near(vdd_when_en_reaches(&t, 2.475), 3.3, 0.001);
    // Reference: EN = k (t - tau (1 - exp(-t/tau))) on the ramp, then exponential to 3.3 V.
    let (k, tau) = (330.0, 10e-3);
    let en10 = k * (10e-3 - tau * (1.0 - (-1.0f64).exp()));
    let t_en = 10e-3 + tau * ((3.3 - en10) / (3.3 - 2.475)).ln();
    near(v[0], t_en - 3.0 / k, 0.01);
}

#[test]
fn c12_en_cap_missing_releases_reset_below_vdd_min() {
    let (r, t) = ramp("10m", "1p", "10u 100m");
    let v = detected(&r, &["en_delay"], &[]);
    // EN follows VDD: VIH at 7.5 ms, VDD 3.0 V at 9.09 ms.
    near(v[0], 2.475 / 330.0 - 3.0 / 330.0, 0.01);
    // EN goes high while VDD is inside the brown-out window.
    let vdd = vdd_when_en_reaches(&t, 2.475);
    assert!(vdd > BOR_LOW && vdd < BOR_HIGH, "{vdd}");
}

#[test]
fn c13_en_rc_too_short_for_1s_ramp() {
    let (r, t) = ramp("1", "1u", "100u 2");
    let v = detected(&r, &["en_delay"], &[]);
    // EN lags only k tau = 33 mV.
    near(v[0], (2.475 / 3.3 + 10e-3) - 3.0 / 3.3, 0.01);
    let vdd = vdd_when_en_reaches(&t, 2.475);
    assert!(vdd > BOR_LOW && vdd < BOR_HIGH, "{vdd}");
}

// ---- 5. WiFi TX peak ----------------------------------------------------------------------

/// 420 mA extra for 2 ms (500 mA total) from 1 ms on.
const TX: &str = "Itx vdd 0 pulse(0 0.42 1m 10u 10u 2m 10)\n";

#[test]
fn c14_tx_peak_over_thin_wires_drops_rail_into_brown_out() {
    let r = run(&format!(
        "Vs src 0 3.3\nRw src a 1.5\nLw a vdd 1u\n{CHIP}{TX}.tran 1u 5m\n\
         .meas tran vdd_min min v(vdd)\n.check vdd_min min={VDD_MIN}\n"
    ));
    let v = detected(&r, &["vdd_min"], &[]);
    // Reference: Thevenin of 3.3 V, 1.5 Ohm and 41.25 Ohm with 0.42 A drawn.
    let rth = 1.5 * 41.25 / 42.75;
    near(v[0], 3.3 * 41.25 / 42.75 - 0.42 * rth, 0.005);
    assert!(v[0] > BOR_LOW && v[0] < BOR_HIGH, "{}", v[0]);
}

/// 5 V over a thin cable `rw` into a local LDO with `dropout`.
fn tx_ldo(rw: &str, dropout: &str) -> Run {
    run(&format!(
        "Vs src 0 5\nRw src a {rw}\nLw a in 1u\nC1 in c1 10u\nR1 c1 0 5m\n{}{CHIP}{TX}\
         .tran 1u 5m\n.meas tran vdd_min min v(vdd)\n.check vdd_min min={VDD_MIN}\n",
        ldo(dropout)
    ))
}

#[test]
fn c15_tx_peak_with_local_ldo_holds_rail() {
    let v = pass(&tx_ldo("1.5", "0.3"), &["vdd_min"]);
    assert!(v[0] > 3.25, "{}", v[0]);
}

#[test]
fn c16_tx_peak_high_dropout_ldo_on_thin_cable_detected() {
    let v = detected(&tx_ldo("2", "1.1"), &["vdd_min"], &[]);
    // Reference: vdd = 5 - 2 I - 1.1 - 0.01 I, I = 0.42 + vdd / 41.25.
    let want = (5.0 - 1.1 - 2.01 * 0.42) / (1.0 + 2.01 / 41.25);
    near(v[0], want, 0.005);
}
