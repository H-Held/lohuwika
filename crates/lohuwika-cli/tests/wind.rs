// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Part `generic_wind_turbine` (LoHuWiKa#237): `src237_cNN` is check CNN of the ticket.
//! Reference values: `data/wind/reference.py`.

use crate::balance;
use crate::part_file;
use crate::support;

use std::fs;

use balance::{
    broken, detected, energy, every_row, inner, into, kcl, power_in, probes, square, Checked, Flow,
    OPEN,
};
use part_file::{
    close, finite, integral, reference, refused, run, signal as col, signal_last as last, table,
    value, Case, PartFile,
};
use support::{cli, Table, ROOT};

const TURBINE: &str = "sources/generic_wind_turbine.toml";
/// The columns that R19 names.
const SIGNALS: [&str; 12] = [
    "tsr",
    "cp",
    "p_aero",
    "torque_aero",
    "speed_rotor",
    "rpm",
    "p_gen_elec",
    "v_out",
    "i_out",
    "p_loss_gen",
    "p_friction",
    "e_out_wh",
];
/// The signals that the reference has too.
const COMPARED: [&str; 10] = [
    "speed_rotor",
    "tsr",
    "i_out",
    "v_out",
    "torque_aero",
    "p_aero",
    "p_gen_elec",
    "p_loss_gen",
    "p_friction",
    "e_out_wh",
];

/// Turbine with `settings` at a resistor of `load` Ohm.
fn turbine(settings: &str, load: f64, rest: &str) -> String {
    format!("X1 a 0 generic_wind_turbine {settings}\nR1 a 0 {load}\n{rest}")
}

fn wind(speed: f64, tran: &str) -> String {
    format!(".stim X1 wind_speed constant {speed}\n.tran {tran}")
}

/// The last row against the reference at `name`.
fn like(t: &Table, name: &str, relative: f64) {
    let all = reference("wind");
    for s in COMPARED {
        close(last(t, s), value(&all, &format!("/{name}/{s}")), relative);
    }
}

const PARTS: [&str; 3] = ["p_gen_elec", "p_loss_gen", "p_friction"];

/// `|p_aero - sum of parts| / p_aero` in the last row.
fn open_balance(t: &Table, parts: &[&str]) -> f64 {
    let out: f64 = parts.iter().map(|s| last(t, s)).sum();
    let p = last(t, "p_aero");
    assert!(p > 1.0, "{p}");
    (p - out).abs() / p
}

#[test]
fn src237_c01_the_part_is_in_the_library() {
    let text = fs::read_to_string(format!("{ROOT}/library/parts/{TURBINE}")).expect("part");
    assert!(text.contains("\nid = \"generic_wind_turbine\"\n"));
    assert!(text.contains("\nquality = \"draft\"\n"));
    assert!(text.contains("assumed round values"));
    let library = format!("{ROOT}/library");
    let r = cli(&["library-test", &library, "--part", "generic_wind_turbine"]);
    let want = "PASS generic_wind_turbine steady_state\n\
                PASS generic_wind_turbine steady_state_with_rectifier\n\
                library-test: 2 passed, 0 failed, 0 parts skipped, 0 parts without test\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, want, ""));
}

#[test]
fn src237_c39_c40_start_from_standstill() {
    let t = table(&turbine("", 50.0, &wind(8.0, "0.1 300")));
    finite(&t);
    for s in SIGNALS {
        assert!(t.names.contains(&format!("s(x1.{s})")), "{s}");
    }
    assert_eq!(col(&t, "speed_rotor")[0], 0.0);
    assert!(last(&t, "tsr") > 5.0);
    close(
        t.at("s(x1.speed_rotor)", 290.0),
        last(&t, "speed_rotor"),
        0.005,
    );
    // R18, written once more.
    let area = std::f64::consts::PI * 0.75 * 0.75;
    let (tsr, cp, p) = (col(&t, "tsr"), col(&t, "cp"), col(&t, "p_aero"));
    let mut checked = 0;
    for k in (0..tsr.len()).filter(|&k| tsr[k] >= 0.5) {
        let x = (tsr[k] - 7.0) / 7.0;
        close(cp[k], 0.42 * (1.0 - x * x), 1e-3);
        close(p[k], 0.5 * 1.225 * area * 512.0 * cp[k], 1e-3);
        checked += 1;
    }
    assert!(checked > 100, "{checked}");
    // C40, and the reference at three times.
    assert!(open_balance(&t, &PARTS) <= 0.01);
    like(&t, "from_standstill/300", 2e-3);
    let all = reference("wind");
    for time in [2.0, 5.0] {
        let want = value(&all, &format!("/from_standstill/{time}/speed_rotor"));
        close(t.at("s(x1.speed_rotor)", time), want, 5e-3);
    }
    close(
        last(&t, "rpm"),
        last(&t, "speed_rotor") * 9.549_296_585_5,
        1e-9,
    );
}

/// `p_aero` is the sum of output, losses and the change of the stored energy, also while the rotor
/// speeds up.
#[test]
fn energy_balance_while_the_speed_rises() {
    let t = table(&turbine("+rectifier", 5.0, &wind(8.0, "10m 5 0 10m")));
    let sum = |s: &str| integral(&t, 0, |k| col(&t, s)[k]);
    let (w, i) = (last(&t, "speed_rotor"), last(&t, "i_out"));
    let stored = 0.5 * 2.0 * w * w + 0.5 * 5e-3 * i * i;
    let parts = sum("p_gen_elec") + sum("p_loss_gen") + sum("p_friction") + stored;
    assert!(stored > 0.2 * parts, "{stored} of {parts}");
    close(sum("p_aero"), parts, 2e-3);
}

/// Each part of the balance is large enough to be missed.
#[test]
fn balance_detects_a_missing_loss() {
    let t = table(&turbine("+rectifier", 5.0, &wind(8.0, "0.1 200")));
    assert!(open_balance(&t, &PARTS) <= 0.01);
    for k in 0..PARTS.len() {
        let mut parts = PARTS.to_vec();
        parts.remove(k);
        assert!(open_balance(&t, &parts) > 0.05, "{parts:?}");
    }
}

#[test]
fn src237_c41_cp_max_above_the_betz_limit() {
    let text = "error[E0202]: parameter 'cp_max' = 0.7 outside [0, 0.593]";
    refused(&turbine("cp_max=0.7", 50.0, ".tran 0.1 1"), 2, text);
    finite(&table(&turbine("cp_max=0.593", 50.0, ".tran 0.1 1")));
}

#[test]
fn src237_c42_c57_no_wind() {
    for set in ["", "+rectifier +power_limit"] {
        let t = table(&turbine(set, 50.0, &wind(0.0, "0.1 60")));
        for s in ["speed_rotor", "p_aero", "e_out_wh", "i_out"] {
            assert!(col(&t, s).iter().all(|v| *v == 0.0), "{set} {s}");
        }
    }
}

#[test]
fn src237_c43_power_limit() {
    let t = table(&turbine(
        "+power_limit p_rated=500",
        1.0,
        &wind(14.0, "0.1 120"),
    ));
    let most = col(&t, "p_aero").iter().fold(0.0, |a: f64, b| a.max(*b));
    assert!(most <= 500.0 * 1.01, "{most}");
    like(&t, "power_limit", 2e-3);
    assert!(open_balance(&t, &PARTS) <= 0.01);
    // `cp` is the one that the rotor uses.
    assert!(last(&t, "cp") < 0.2);
}

#[test]
fn src237_c44_no_power_limit() {
    let t = table(&turbine("", 1.0, &wind(14.0, "0.1 120")));
    assert!(last(&t, "p_aero") > 500.0);
    like(&t, "no_power_limit", 2e-3);
    let r = run(&turbine("p_rated=500", 1.0, &wind(14.0, "0.1 1")));
    let text =
        "t.cir:2: warning: parameter 'p_rated' of part 'generic_wind_turbine' has no effect: \
                feature 'power_limit' is off\n";
    assert_eq!((r.code, r.err.as_str()), (0, text));
}

#[test]
fn src237_c45_energy_while_the_wind_rises() {
    let stim = ".stim X1 wind_speed ramp 8 12 0 10\n.tran 0.1 20";
    let t = table(&turbine("", 5.0, stim));
    let (v, i, e) = (col(&t, "v_out"), col(&t, "i_out"), col(&t, "e_out_wh"));
    close(
        last(&t, "e_out_wh"),
        integral(&t, 0, |k| v[k] * i[k]) / 3600.0,
        0.005,
    );
    assert!(e.windows(2).all(|e| e[1] >= e[0]));
    assert!(last(&t, "e_out_wh") > 0.1);
    like(&t, "ramp", 5e-3);
}

#[test]
fn src237_c46_rectifier_blocks() {
    // tsr stays below 14, so the generator gives less than 14 * 8 / 0.75 * 5 mV = 0.75 V.
    let t = table(&turbine("+rectifier k_e=5m", 50.0, &wind(8.0, "0.1 200")));
    assert!(last(&t, "speed_rotor") * 5e-3 > 0.5);
    assert!(col(&t, "i_out").iter().all(|i| i.abs() < 1e-6));
    assert!(last(&t, "e_out_wh") < 1e-9);
    // The same generator without the rectifier.
    let t = table(&turbine("k_e=5m", 50.0, &wind(8.0, "0.1 200")));
    assert!(last(&t, "i_out") > 0.01);
}

/// A battery of 12 V: with the rectifier it is only charged, without it drives the rotor.
#[test]
fn battery_at_the_output() {
    let body = |set: &str, speed: f64| {
        format!(
            "X1 a 0 generic_wind_turbine {set}\nV1 b 0 12\nR1 b a 0.1\n{}",
            wind(speed, "0.1 60")
        )
    };
    let t = table(&body("+rectifier", 0.0));
    assert!(col(&t, "i_out").iter().all(|i| i.abs() < 1e-6));
    assert!(last(&t, "speed_rotor").abs() < 1e-3);
    let t = table(&body("+rectifier", 8.0));
    assert!(col(&t, "i_out").iter().all(|i| *i > -1e-6));
    assert!(last(&t, "i_out") > 1.0);
    // Motor: k_e * w is close to 12 V, no power from the wind.
    let t = table(&body("inertia=0.2", 0.0));
    assert!(last(&t, "i_out") < 0.0 && last(&t, "p_gen_elec") < 0.0);
    close(
        last(&t, "speed_rotor"),
        40.0 / (1.0 + 0.01 * 1.1 / 0.09),
        2e-3,
    );
    assert!(col(&t, "p_aero").iter().all(|p| *p == 0.0));
}

/// The wind stops: the rotor runs out through load and friction.
#[test]
fn wind_that_stops() {
    let stim = ".stim X1 wind_speed steps 0:8 200:0 300:8\n.tran 0.1 500";
    let t = table(&turbine("", 5.0, stim));
    finite(&t);
    let speed = |time| t.at("s(x1.speed_rotor)", time);
    // J / (k_e^2 / (r_gen + 5 Ohm) + friction) = 80 s.
    let want = speed(200.0) * lohuwika_math::exp(-90.0 / 80.0);
    close(speed(290.0), want, 5e-3);
    assert_eq!(t.at("s(x1.p_aero)", 250.0), 0.0);
    close(speed(500.0), speed(200.0), 5e-3);
}

/// A gear makes the generator faster: `gear_ratio` 3 with a third of `k_e` is the same turbine.
#[test]
fn gear_and_start_speed() {
    let of = |set: &str| table(&turbine(set, 5.0, &wind(8.0, "0.1 5")));
    let (a, b) = (of(""), of("gear_ratio=3 k_e=0.1"));
    for s in SIGNALS {
        close(last(&b, s), last(&a, s), 1e-6);
    }
    let t = of("speed_start=60");
    assert_eq!(col(&t, "speed_rotor")[0], 60.0);
}

#[test]
fn src237_c56_rotor_diameter_of_zero() {
    let text = "error[E0202]: parameter 'rotor_diameter' = 0 outside [0.1, 20]";
    refused(&turbine("rotor_diameter=0", 50.0, ".tran 0.1 1"), 2, text);
}

fn started(set: &str, load: f64, stim: &str) -> String {
    turbine(
        set,
        load,
        &format!("{stim}\n{}\n.tran 10m 1", probes(&["p", "n"])),
    )
}

/// The rotor takes no more than the Betz limit from the wind. Its energy is the output, the heat
/// of winding, diode and friction, and the energy of rotor and winding.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["p", "n"], 1e-6, OPEN)?;
    let (electric, i) = (power_in(t, &[("p", "a")]), into(t, "p"));
    let (w, torque, wind) = (
        col(t, "speed_rotor"),
        col(t, "torque_aero"),
        col(t, "wind_speed"),
    );
    let area = std::f64::consts::PI * square(c.value("rotor_diameter") / 2.0);
    every_row(t, "Betz limit", |k| {
        let most = 16.0 / 27.0 * 0.5 * c.value("air_density") * area * wind[k].powi(3);
        torque[k] * w[k] <= most * (1.0 + 1e-3)
    })?;
    let after = t.col("v(a)");
    let flow = Flow {
        taken: &|k| torque[k] * w[k],
        given: &|k| {
            let diode = if c.has("rectifier") {
                inner(t, "n3")[k] - after[k]
            } else {
                0.0
            };
            c.value("r_gen") * square(i[k]) - diode * i[k] + c.value("friction") * square(w[k])
                - electric[k]
        },
        stored: &|k| 0.5 * (c.value("inertia") * square(w[k]) + c.value("l_gen") * square(i[k])),
    };
    energy("energy of the rotor", t, &flow, 3e-3, 1e-9)
}

/// The rules of the runs at the limits find a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let body = started("+rectifier speed_start=30 inertia=0.1", 1.0, "");
    let c = PartFile::read(TURBINE).case(&body);
    rules(&c, &table(&body)).expect("the shipped part");
    for (old, new, rule) in [
        (
            "r = \"{r_gen}\"",
            "r = \"{1.05 * r_gen}\"",
            "energy of the rotor",
        ),
        (
            "torque_wind - k_e * gear",
            "torque_wind - 0.98 * k_e * gear",
            "energy of the rotor",
        ),
        (
            "expr = \"0.5 * air_density * pi * (rotor_diameter / 2)^3",
            "expr = \"1.0 * air_density * pi * (rotor_diameter / 2)^3",
            "Betz limit",
        ),
    ] {
        detected(rules(&c, &broken(TURBINE, old, new, &body)), rule);
    }
}

mod speed_medium {
    use super::*;

    /// Every limit with both loads: 64 runs.
    #[test]
    fn src237_c03_every_limit_of_every_parameter_and_drive() {
        for load in [50.0, 1.0] {
            let body = |set: &str, stim: &str| started(set, load, stim);
            let runs = PartFile::read(TURBINE).checked_at_every_limit(body, rules);
            assert_eq!(runs, 2 * (15 + 1));
        }
    }
}
