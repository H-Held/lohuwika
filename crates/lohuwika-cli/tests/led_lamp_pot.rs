// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Parts `generic_led`, `generic_led_strip`, `generic_lamp_incandescent` and
//! `generic_potentiometer` (LoHuWiKa#234): `ctl234_cNN` is check CNN of the ticket.
//! Reference values: `data/led_lamp_pot/reference.py`.

use crate::balance;
use crate::part_file;
use crate::support;

use std::fs;

use balance::{
    broken, closes, detected, energy, every_row, inner, into, kcl, probes, square, Checked, Flow,
    OPEN,
};
use part_file::{
    close, finite, last, reference, refused, refuses_a_vendor_id, run, signal, table, value, Case,
    PartFile,
};
use support::{cli, Table, ROOT};

const LED: &str = "generic_led.toml";
const STRIP: &str = "loads/generic_led_strip.toml";
const LAMP: &str = "controls/generic_lamp_incandescent.toml";
const POT: &str = "controls/generic_potentiometer.toml";
const PARTS: [&str; 4] = [LED, STRIP, LAMP, POT];

/// Value of the reference at `at`.
fn want(at: &str) -> f64 {
    value(&reference("led_lamp_pot"), at)
}

/// The LED with a current of `amps`.
fn led(settings: &str, amps: f64, lines: &str) -> String {
    format!("I1 0 a {amps}\nX1 a 0 generic_led {settings}\n{lines}\n.tran 10u 1m")
}

/// The strip at 12 V.
fn strip(settings: &str, lines: &str) -> String {
    format!("V1 a 0 12\nX1 a 0 generic_led_strip {settings}\n{lines}\n.tran 10u 1m")
}

/// The lamp with the voltage `wave`.
fn lamp(settings: &str, wave: &str, tran: &str) -> String {
    format!("V1 a 0 {wave}\nX1 a 0 generic_lamp_incandescent {settings}\n{tran}")
}

/// The potentiometer with `volts` from `a` to `b`.
fn pot(settings: &str, volts: f64, lines: &str) -> String {
    format!("V1 a 0 {volts}\nX1 a w 0 generic_potentiometer {settings}\n{lines}\n.tran 10u 1m")
}

fn id_of(file: &str) -> &str {
    let name = file.rsplit('/').next().expect("name");
    name.strip_suffix(".toml").expect("part file")
}

#[test]
fn ctl234_c01_the_parts_are_in_the_library() {
    for file in PARTS {
        let id = id_of(file);
        let text = fs::read_to_string(format!("{ROOT}/library/parts/{file}")).expect("part");
        assert!(text.contains(&format!("\nid = \"{id}\"\n")), "{id}");
        assert!(text.contains("\nquality = \"draft\"\n"), "{id}");
        assert!(id.starts_with("generic_"));
    }
}

#[test]
fn ctl234_c02_an_id_without_generic_is_refused() {
    refuses_a_vendor_id(POT);
}

/// The old reference tests are still in the files, with their tolerances.
#[test]
fn ctl234_c05_old_reference_tests() {
    let led = "value = \"2.04 V\"\nabs_tol = \"50 mV\"\n";
    let strip = "value = \"1.157 A\"\nrel_tol = 0.005\n";
    for (file, old, names) in [
        (LED, led, vec!["forward_20ma"]),
        (
            STRIP,
            strip,
            vec!["one_metre_at_12v", "half_brightness_short_strip"],
        ),
    ] {
        let text = fs::read_to_string(format!("{ROOT}/library/parts/{file}")).expect("part");
        assert!(text.contains(old), "{file}");
        let id = id_of(file);
        let r = cli(&["library-test", &format!("{ROOT}/library"), "--part", id]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
        for name in names {
            assert!(r.out.contains(&format!("PASS {id} {name}\n")), "{}", r.out);
        }
    }
}

#[test]
fn ctl234_c06_unknown_probe() {
    let r = run(&pot("", 5.0, ".probe s(X1.nothing)"));
    let text = "t.cir:4: error: .probe: expected v(net) or i(name)\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", text));
}

#[test]
fn ctl234_c23_forward_voltage_of_the_data_sheet() {
    let t = table(&led("+datasheet_point v_f=2.2 i_f=10m", 10e-3, ""));
    assert!((last(&t, "s(x1.v_f_now)") - 2.2).abs() <= 5e-3);
    // Another current follows the diode equation: n Vt ln(2) + 10 mA * 2 Ohm more.
    let t = table(&led("+datasheet_point v_f=2.2 i_f=10m", 20e-3, ""));
    let more = 2.0 * 0.02585 * std::f64::consts::LN_2 + 0.02;
    close(last(&t, "s(x1.v_f_now)"), 2.2 + more, 1e-4);
}

#[test]
fn ctl234_c24_without_the_feature_the_saturation_current_counts() {
    let t = table(&led("", 20e-3, ""));
    let v = last(&t, "s(x1.v_f_now)");
    assert!((v - 2.04).abs() <= 50e-3, "{v}");
    close(v, want("/led/v_20ma"), 1e-4);
    assert_eq!(last(&t, "s(x1.temp_junction)"), 25.0);
    close(last(&t, "s(x1.light_rel)"), 1.0, 1e-6);
}

#[test]
fn ctl234_c25_self_heating() {
    let t = table(&led("+thermal r_th=200", 20e-3, ""));
    let (v, hot) = (last(&t, "s(x1.v_f_now)"), last(&t, "s(x1.temp_junction)"));
    close(hot, 25.0 + last(&t, "s(x1.p_el)") * 200.0, 0.01);
    let cold = last(&table(&led("", 20e-3, "")), "s(x1.v_f_now)");
    close(cold - v, 2e-3 * (hot - 25.0), 0.1);
    close(v, want("/led/thermal_20ma/v_f_now"), 1e-4);
    close(hot, want("/led/thermal_20ma/temp_junction"), 1e-3);
    // 0.5 % less light per K.
    let light = 1.0 - 0.005 * (hot - 25.0);
    close(last(&t, "s(x1.light_rel)"), light, 1e-6);
}

/// Without the feature the ambient temperature changes neither voltage nor light.
#[test]
fn ambient_temperature_needs_the_feature_thermal() {
    let stim = ".stim X1 ambient_temp constant 85";
    for (set, volts, light) in [("", 0.0, 1.0), ("+thermal r_th=0", 2e-3 * 60.0, 0.7)] {
        let t = table(&led(set, 20e-3, stim));
        let v = want("/led/v_20ma") - volts;
        close(last(&t, "s(x1.v_f_now)"), v, 1e-4);
        close(last(&t, "s(x1.light_rel)"), light, 1e-6);
    }
}

/// A supply without a resistor: the runaway ends, and the current flows forward.
#[test]
fn thermal_runaway_stays_finite() {
    let body = "V1 a 0 3\nX1 a 0 generic_led +thermal r_th=1000 tc_vf=-10m\n.tran 10u 1m";
    let r = run(body);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(r.err.contains("a.abs_max_current"), "{}", r.err);
    let t = Table::parse(&r.out);
    finite(&t);
    assert!(t.col("s(x1.i_f_now)").iter().all(|i| *i > 0.03));
    assert!(t.col("s(x1.temp_junction)").iter().all(|k| *k > 25.0));
}

#[test]
fn ctl234_c26_negative_thermal_resistance() {
    let text = "error[E0202]: parameter 'r_th' = -5 outside [0, 1000]";
    refused(&led("+thermal r_th=-5", 20e-3, ""), 3, text);
}

fn strip_powers(t: &Table, case: &str) {
    for name in ["i_total", "p_total", "p_led", "p_rail", "v_end"] {
        let at = format!("/strip/{case}/{name}");
        close(last(t, &format!("s(x1.{name})")), want(&at), 1e-4);
    }
}

#[test]
fn ctl234_c27_powers_of_the_strip() {
    let t = table(&strip("", ""));
    let [total, led, rail] =
        ["p_total", "p_led", "p_rail"].map(|n| last(&t, &format!("s(x1.{n})")));
    close(total, 12.0 * last(&t, "s(x1.i_total)"), 1e-6);
    close(led + rail, total, 5e-3);
    strip_powers(&t, "full");
    let drop = 12.0 - last(&t, "s(x1.v_end)");
    close(last(&t, "s(x1.v_drop_rail)"), drop, 1e-6);
    strip_powers(&table(&strip("", ".stim X1 dim constant 0.3")), "dim_03");
}

/// The run ends with W0260 for the drive with the limits 0 and 1; returns its table.
fn clamped(body: &str, drive: &str) -> Table {
    let r = run(body);
    let t = Table::parse(&r.out);
    let rows = t.col("time").len();
    let text = format!("warning: W0260 drive '{drive}' of 'X1' clamped to [0, 1] {rows} times\n");
    assert_eq!((r.code, r.err), (0, text));
    let column = format!("s(x1.{drive})");
    assert!(t.col(&column).iter().all(|v| *v == 1.0));
    t
}

#[test]
fn ctl234_c28_dimmer_above_one() {
    let t = clamped(&strip("", ".stim X1 dim constant 1.5"), "dim");
    strip_powers(&t, "full");
}

#[test]
fn ctl234_c29_c32_lamp_at_rated_voltage() {
    let t = table(&lamp("", "12", ".tran 10m 1"));
    for (name, value) in [
        ("power", 21.0),
        ("p_rad", 21.0),
        ("resistance", want("/lamp/resistance")),
        ("current", want("/lamp/current")),
        ("temp_filament", want("/lamp/temp_filament")),
    ] {
        for &got in t.col(&format!("s(x1.{name})")) {
            close(got, value, 0.01);
        }
    }
}

#[test]
fn ctl234_c30_cold_start() {
    let t = table(&lamp("", "pulse(0 12 0 1u 1u 5 10)", ".tran 100u 2 0 100u"));
    let amps = t.col("s(x1.current)");
    let peak = amps.iter().copied().fold(0.0, f64::max);
    close(peak, 12.0 * 21.0 / 12.0, 0.03);
    // The heating against an independent integration.
    for (time, at) in [(10e-3, "/lamp/at_10ms"), (100e-3, "/lamp/at_100ms")] {
        for name in ["current", "temp_filament", "resistance"] {
            let got = t.at(&format!("s(x1.{name})"), time);
            close(got, want(&format!("{at}/{name}")), 2e-3);
        }
    }
}

/// The peak follows `cold_ratio`.
#[test]
fn inrush_follows_the_cold_ratio() {
    let wave = "pulse(0 12 0 1u 1u 5 10)";
    let t = table(&lamp("cold_ratio=8", wave, ".tran 1u 1m"));
    let peak = t.col("s(x1.current)").iter().copied().fold(0.0, f64::max);
    close(peak, 8.0 * 21.0 / 12.0, 0.03);
}

#[test]
fn ctl234_c31_cold_ratio_out_of_range() {
    let text = "error[E0202]: parameter 'cold_ratio' = 20 outside [8, 16]";
    refused(&lamp("cold_ratio=20", "12", ".tran 1m 1"), 3, text);
}

#[test]
fn ctl234_c37_linear_track() {
    let t = table(&pot("", 5.0, ".stim X1 position constant 0.3"));
    close(last(&t, "s(x1.v_wiper)"), 5.0 * 0.7, 1e-3);
    for name in ["fraction", "r_aw", "r_wb", "v_wiper"] {
        let at = format!("/pot/linear_03/{name}");
        close(last(&t, &format!("s(x1.{name})")), want(&at), 1e-6);
    }
}

#[test]
fn ctl234_c38_audio_tracks() {
    let loaded = "R1 w 0 10k\n.stim X1 position constant 0.5";
    let low = ".stim X1 position constant 0.2";
    for (taper, lines, case) in [
        (1, loaded, "audio_05_loaded"),
        (1, low, "audio_02"),
        (2, low, "reverse_02"),
    ] {
        let t = table(&pot(&format!("taper={taper}"), 5.0, lines));
        for name in ["fraction", "r_aw", "r_wb", "v_wiper"] {
            let at = format!("/pot/{case}/{name}");
            close(last(&t, &format!("s(x1.{name})")), want(&at), 1e-3);
        }
    }
}

#[test]
fn ctl234_c39_position_above_one() {
    let t = clamped(&pot("", 5.0, ".stim X1 position constant 1.5"), "position");
    close(last(&t, "s(x1.r_wb)"), 5.0, 1e-6);
}

#[test]
fn ctl234_c40_unknown_taper() {
    let start = "error[E0210]: parameter 'taper' of part 'generic_potentiometer': invalid value";
    let text = format!("{start} 'square': unknown name 'square'");
    refused(&pot("taper=square", 5.0, ""), 3, &text);
    let text = "error[E0202]: parameter 'taper' = 3 outside [0, 2]";
    refused(&pot("taper=3", 5.0, ""), 3, text);
}

#[test]
fn ctl234_c41_middle_of_the_track() {
    let t = table(&pot("", 5.0, ""));
    close(last(&t, "s(x1.r_aw)"), last(&t, "s(x1.r_wb)"), 1e-3);
    close(last(&t, "s(x1.p_total)"), 5.0 * 5.0 / 10e3, 0.01);
    assert_eq!(last(&t, "s(x1.i_wiper)"), 0.0);
}

/// A current into the wiper is positive and heats its contact.
#[test]
fn wiper_current() {
    let t = table(&pot("", 0.0, "I1 0 w 1m"));
    close(last(&t, "s(x1.i_wiper)"), 1e-3, 1e-6);
    close(last(&t, "s(x1.v_wiper)"), 1e-3 * (2502.5 + 100.0), 1e-6);
    close(last(&t, "s(x1.p_total)"), 1e-6 * (2502.5 + 100.0), 1e-6);
}

#[test]
fn ctl234_c42_rated_power() {
    for (volts, over) in [(60.0, 1.0), (5.0, 0.0)] {
        let t = table(&pot("", volts, ""));
        assert!(
            t.col("s(x1.overpower)").iter().all(|v| *v == over),
            "{volts} V"
        );
    }
}

#[test]
fn ctl234_c43_signals() {
    let mut led_run = led("", 20e-3, "").replace(".tran 10u 1m", ".tran 1m 1");
    led_run = led_run.replace("generic_led", "generic_led +thermal");
    let long = |body: String| body.replace(".tran 10u 1m", ".tran 1m 1");
    let cases: [(&str, String, &[&str], &str); 4] = [
        (
            LED,
            led_run,
            &["v_f_now", "i_f_now", "p_el", "light_rel", "temp_junction"],
            "p_el",
        ),
        (
            STRIP,
            long(strip("", "")),
            &[
                "i_total",
                "p_total",
                "p_led",
                "p_rail",
                "v_end",
                "v_drop_rail",
            ],
            "p_total",
        ),
        (
            LAMP,
            lamp("", "12", ".tran 1m 1"),
            &["temp_filament", "resistance", "current", "power", "p_rad"],
            "power",
        ),
        (
            POT,
            long(pot("", 5.0, "R1 w 0 10k")),
            &["r_aw", "r_wb", "i_wiper", "v_wiper", "p_total", "overpower"],
            "p_total",
        ),
    ];
    for (file, body, names, power) in cases {
        let t = table(&body);
        finite(&t);
        let columns = PartFile::read(file).columns();
        for name in names {
            assert!(columns.iter().any(|c| c == name), "{file}: {name}");
            assert!(t.names.contains(&format!("s(x1.{name})")), "{name}");
        }
        assert!(t.col(&format!("s(x1.{power})")).iter().all(|p| *p > 0.0));
    }
}

#[test]
fn ctl234_c47_lamp_without_voltage() {
    let t = table(&lamp("", "0", ".tran 1m 1"));
    assert!(t.col("s(x1.power)").iter().all(|p| *p == 0.0));
    let ambient = |k: &f64| (k - 293.15).abs() <= 0.1;
    assert!(t.col("s(x1.temp_filament)").iter().all(ambient));
}

/// The LED at 5 V with 150 Ohm.
fn led_at_5_v(set: &str, stim: &str) -> String {
    let probes = probes(&["a", "k"]);
    format!("V1 b 0 5\nR1 b a 150\nX1 a 0 generic_led {set}\n{stim}\n{probes}\n.tran 10u 1m")
}

/// The LED takes power, gives no negative light, and in the steady state fulfils the diode
/// equation and `temperature = ambient + power * r_th`.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn led_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["a", "k"], 1e-6, OPEN)?;
    let (v, i, light) = (t.col("v(a)"), into(t, "a"), signal(t, "light_rel"));
    every_row(t, "LED takes power", |k| v[k] * i[k] >= -v[k] * OPEN)?;
    every_row(t, "light", |k| light[k] >= 0.0)?;
    let (warm, hot) = (signal(t, "ambient_temp"), signal(t, "temp_junction"));
    let r_th = if c.has("thermal") {
        c.value("r_th")
    } else {
        0.0
    };
    let rise = v[0] * i[0] * r_th;
    let terms = [("junction", hot[0]), ("ambient", -warm[0]), ("rise", -rise)];
    closes("LED heat", &terms, 1e-6, 0.0)?;
    let (n, r_s) = (c.value("n_ideality") * 0.02585, c.value("r_series"));
    let mut junction = v[0] - i[0] * r_s;
    if c.has("datasheet_point") {
        let i_f = c.value("i_f");
        junction -= c.value("v_f") - i_f * r_s - n * (i_f / c.value("i_s")).ln();
    }
    if c.has("thermal") {
        junction -= c.value("tc_vf") * (hot[0].min(300.0) - 25.0);
    }
    let diode = c.value("i_s") * (junction / n).exp_m1();
    closes(
        "diode equation",
        &[("i", i[0]), ("diode", -diode)],
        1e-6,
        OPEN,
    )
}

/// LoHuWiKa#385 C1: a strip that is dark at its nominal voltage stops before the run.
#[test]
fn ctl385_c01_nominal_voltage_not_above_the_knee() {
    for set in [
        "v_nominal=1",
        "v_nominal=9",
        "v_knee=12",
        "v_knee=30",
        "v_nominal=24 v_knee=24",
    ] {
        let r = run(&strip(set, ""));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{set}: {}", r.err);
        assert!(r.err.contains(&format!("library/parts/{STRIP}:")), "{set}");
        let text = "error[E1472]: generic_led_strip: limit 'v_knee_below_v_nominal': \
                    min must not be above max\n";
        assert!(r.err.ends_with(text), "{set}: {}", r.err);
        assert_eq!(r.err.lines().count(), 1, "{set}: {}", r.err);
    }
}

/// LoHuWiKa#385 C2: a knee just below the nominal voltage is valid, and so is a supply below
/// the knee.
#[test]
fn ctl385_c02_nominal_voltage_above_the_knee() {
    let t = table(&strip("r_rail=0 v_knee=11.99", ""));
    close(-last(&t, "i(v1)"), 1.2, 1e-3);
    let t = table(&strip("v_nominal=24 v_knee=18", ""));
    assert!(last(&t, "i(v1)").abs() <= 1e-9);
}

/// The strip gives its power to the rails and to the LEDs, which take no more than their
/// current at the full voltage.
fn strip_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["vplus", "gnd"], 1e-6, 10.0 * OPEN)?;
    let (v, i) = (t.col("v(a)"), into(t, "vplus"));
    let r = (c.value("r_rail") * c.value("length") / 4.0).max(1e-6);
    let share = c.value("i_per_metre") * c.value("length") / 4.0 * c.value("brightness");
    let (knee, nominal) = (c.value("v_knee"), c.value("v_nominal"));
    let node = |name: &str, k: usize| match name {
        "vplus" => v[k],
        "gnd" => 0.0,
        name => inner(t, name)[k],
    };
    let (plus, minus) = (
        ["vplus", "p1", "p2", "p3", "p4"],
        ["gnd", "g1", "g2", "g3", "g4"],
    );
    for k in [0, i.len() - 1] {
        let (mut rail, mut lamps) = (0.0, 0.0);
        for s in 1..5 {
            for side in [plus, minus] {
                rail += square(node(side[s], k) - node(side[s - 1], k)) / r;
            }
            let u = node(plus[s], k) - node(minus[s], k);
            lamps += u * share * signal(t, "dim")[k] * (u - knee).max(0.0) / (nominal - knee);
        }
        let terms = [("in", v[k] * i[k]), ("rails", -rail), ("LEDs", -lamps)];
        closes("strip power", &terms, 1e-6, v[k] * 10.0 * OPEN)?;
        let most = 4.0 * share * (v[k] - knee).max(0.0) / (nominal - knee);
        let ok = |_| (0.0..=most * (1.0 + 1e-9) + 1e-9).contains(&i[k]);
        every_row(t, "strip current", ok)?;
    }
    Ok(())
}

fn switched_lamp(set: &str, stim: &str) -> String {
    let lines = format!("{stim}\n{}\n.tran 10u 1m", probes(&["a", "b"]));
    lamp(set, "pulse(0 12 0 1u 1u 1 2)", &lines)
}

/// The electric energy heats the filament or is radiated (Stefan-Boltzmann, the rated power at
/// the hot resistance), and the filament is never colder than its surroundings.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn lamp_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["a", "b"], 1e-6, OPEN)?;
    let (v, i) = (t.col("v(a)"), into(t, "a"));
    let (hot, ambient) = (signal(t, "temp_filament"), signal(t, "ambient_temp"));
    let rise = signal(t, "temp_rise");
    let around = |k: usize| ambient[k] + 273.15;
    every_row(t, "lamp takes power", |k| v[k] * i[k] >= 0.0)?;
    every_row(t, "filament temperature", |k| {
        hot[k] >= around(k) * (1.0 - 1e-9)
    })?;
    let rated = 293.0 * c.value("cold_ratio").powf(1.0 / 1.2);
    let radiated = |k: usize| {
        let cold = around(k).powi(4);
        c.value("p_rated") * (hot[k].powi(4) - cold) / (rated.powi(4) - cold)
    };
    let flow = Flow {
        taken: &|k| v[k] * i[k],
        given: &radiated,
        stored: &|k| c.value("c_th") * rise[k],
    };
    energy("lamp energy", t, &flow, 1e-4, 1e-8)
}

fn pot_at_5_v(set: &str, stim: &str) -> String {
    pot(
        set,
        5.0,
        &format!("{stim}\n{}", probes(&["a", "wiper", "b"])),
    )
}

/// The track is two resistors in series, the open wiper has the voltage of the divider.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn pot_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["a", "wiper", "b"], 1e-6, OPEN)?;
    let (i, end, total) = (into(t, "a")[0], c.value("r_end"), c.value("r_total"));
    let x = signal(t, "position")[0];
    let rise = |x: f64| (100f64.powf(x) - 1.0) / 99.0;
    let share = match c.value("taper") as i32 {
        0 => x,
        1 => rise(x),
        _ => 1.0 - rise(1.0 - x),
    };
    let ohms = total + 2.0 * end;
    let current = [("i", i), ("V / R", -5.0 / ohms)];
    closes("current of the track", &current, 1e-6, OPEN)?;
    let wiper = 5.0 * (total * (1.0 - share) + end) / ohms;
    closes(
        "divider",
        &[("wiper", t.col("v(w)")[0]), ("R ratio", -wiper)],
        1e-6,
        total * OPEN,
    )
}

/// Each rule of the runs at the limits finds a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let run =
        |file: &str, old: &str, new: &str, body: &str, rules: fn(&Case, &Table) -> Checked| {
            let c = PartFile::read(file).case(body);
            rules(&c, &table(body)).expect("the shipped part");
            rules(&c, &broken(file, old, new, body))
        };
    let body = led_at_5_v("+thermal", "");
    let old = "I(Vrth) * max(p_el, 0)";
    detected(
        run(LED, old, "I(Vrth) * max(0.99 * p_el, 0)", &body, led_rules),
        "LED heat",
    );
    let old = "n = \"{n_ideality}\"";
    detected(
        run(LED, old, "n = \"{1.01 * n_ideality}\"", &body, led_rules),
        "diode equation",
    );
    let body = strip("", &probes(&["vplus", "gnd"]));
    let old = "max(V(p4, g4) - v_knee, 0)";
    let new = "max(1.01 * V(p4, g4) - v_knee, 0)";
    detected(run(STRIP, old, new, &body, strip_rules), "strip power");
    let body = switched_lamp("c_th=1e-5", "");
    let old = "(power - p_rad)";
    detected(
        run(LAMP, old, "(0.98 * power - p_rad)", &body, lamp_rules),
        "lamp energy",
    );
    detected(
        run(LAMP, old, "(power - 0.98 * p_rad)", &body, lamp_rules),
        "lamp energy",
    );
    let body = pot_at_5_v("taper=1", "");
    let old = "expr = \"V(tap, b) / max(r_wb, r_end)\"";
    let new = "expr = \"V(tap, b) / max(1.01 * r_wb, r_end)\"";
    detected(run(POT, old, new, &body, pot_rules), "current of the track");
}

/// One run per limit: 51 runs.
mod speed_medium {
    use super::*;

    #[test]
    fn ctl234_c03_every_limit_of_every_parameter_and_drive() {
        let runs = PartFile::read(LED).checked_at_every_limit(led_at_5_v, led_rules);
        assert_eq!(runs, 5 + 2 * 6 + 2);
        let part = PartFile::read(STRIP);
        // Drive `dim`; i_per_metre, v_nominal, v_knee and r_rail have no `max`.
        // TC-385-1: `v_nominal` not above `v_knee` is E1472 since LoHuWiKa#385.
        let at_12_v = |set: &str, stim: &str| {
            let knee = if set.starts_with("v_nominal=1e0") {
                " v_knee=0.5"
            } else {
                ""
            };
            let lines = format!("{stim}\n{}", probes(&["vplus", "gnd"]));
            strip(&format!("{set}{knee}"), &lines)
        };
        assert_eq!(part.checked_at_every_limit(at_12_v, strip_rules), 4 + 4 + 2);
        let runs = PartFile::read(LAMP).checked_at_every_limit(switched_lamp, lamp_rules);
        assert_eq!(runs, 2 * (4 + 1));
        let runs = PartFile::read(POT).checked_at_every_limit(pot_at_5_v, pot_rules);
        assert_eq!(runs, 2 * (5 + 1));
    }
}
