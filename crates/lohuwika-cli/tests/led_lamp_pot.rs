// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Parts `generic_led`, `generic_led_strip`, `generic_lamp_incandescent` and
//! `generic_potentiometer` (LoHuWiKa#234): `ctl234_cNN` is check CNN of the ticket.
//! Reference values: `data/led_lamp_pot/reference.py`.

#[path = "support/part_file.rs"]
mod part_file;
mod support;

use std::fs;

use part_file::{close, finite, reference, refused, run, table, value, PartFile};
use support::{cli, unique_temp_dir, Table, ROOT};

const LED: &str = "generic_led.toml";
const STRIP: &str = "loads/generic_led_strip.toml";
const LAMP: &str = "controls/generic_lamp_incandescent.toml";
const POT: &str = "controls/generic_potentiometer.toml";
const PARTS: [&str; 4] = [LED, STRIP, LAMP, POT];

/// Value of the reference at `at`.
fn want(at: &str) -> f64 {
    value(&reference("led_lamp_pot"), at)
}

/// Last value of a column.
fn last(t: &Table, column: &str) -> f64 {
    *t.col(column).last().expect("row")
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
    let dir = unique_temp_dir("lohuwika-ctl234");
    fs::create_dir_all(&dir).expect("folder");
    let text = fs::read_to_string(format!("{ROOT}/library/parts/{POT}")).expect("part");
    let text = text.replace("\"generic_potentiometer\"", "\"servo_vendor_x\"");
    fs::write(dir.join("part.toml"), text).expect("part");
    let manifest = "format_version = \"0.2\"\n\n[library]\nname = \"copy\"\nversion = \"0.1.0\"\n\
                    description = \"Copy.\"\nlicense = \"CC-BY-4.0\"\nauthors = [\"A\"]\n\
                    parts = [\"part.toml\"]\n";
    fs::write(dir.join("library.toml"), manifest).expect("manifest");
    let r = cli(&["library-test", &dir.to_string_lossy()]);
    let _ = fs::remove_dir_all(&dir);
    assert_eq!((r.code, r.err.as_str()), (1, ""), "{}", r.out);
    let shown = r.out.replace('\\', "/");
    let text = "part.toml:5:6: error[E0010]: invalid part id `servo_vendor_x`\n";
    assert!(shown.contains(text), "{shown}");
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

/// One run per limit: 51 runs.
mod speed_medium {
    use super::*;

    #[test]
    fn ctl234_c03_every_limit_of_every_parameter_and_drive() {
        let supply = |set: &str, stim: &str| {
            format!("V1 b 0 5\nR1 b a 150\nX1 a 0 generic_led {set}\n{stim}\n.tran 10u 1m")
        };
        let runs = PartFile::read(LED).at_every_limit(supply);
        assert_eq!(runs, 5 + 2 * 6 + 2);
        let part = PartFile::read(STRIP);
        // Drive `dim`; i_per_metre, v_nominal, v_knee and r_rail have no `max`.
        assert_eq!(part.at_every_limit(strip), 4 + 4 + 2);
        let wave = "pulse(0 12 0 1u 1u 1 2)";
        let runs = PartFile::read(LAMP)
            .at_every_limit(|set, stim| lamp(set, wave, &format!("{stim}\n.tran 10u 1m")));
        assert_eq!(runs, 2 * (4 + 1));
        let runs = PartFile::read(POT).at_every_limit(|set, stim| pot(set, 5.0, stim));
        assert_eq!(runs, 2 * (5 + 1));
    }
}
