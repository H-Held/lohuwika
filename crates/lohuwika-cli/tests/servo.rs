// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Part `generic_servo_hobby` (LoHuWiKa#233): `ctl233_cNN` is check CNN of the ticket.
//! Reference values: `data/servo/reference.py`.

use crate::balance;
use crate::part_file;
use crate::support;

use std::fmt::Write as _;
use std::fs;

use balance::{broken, detected, every_row, into, kcl, power_in, probes, Checked, OPEN};
use part_file::{
    close, finite, reference, refused, refuses_a_vendor_id, run, signal as col, signal_at as at,
    signal_last as last, table, value, Case, PartFile,
};
use support::{cli, Table, ROOT};

const SERVO: &str = "actuators/generic_servo_hobby.toml";
/// The columns that R8 names.
const SIGNALS: [&str; 10] = [
    "pulse_width",
    "pulse_valid",
    "angle_target",
    "angle",
    "speed",
    "error",
    "torque",
    "state",
    "i_supply",
    "p_supply",
];
const HOLDING: f64 = 0.0;
const MOVING: f64 = 1.0;
const STALLED: f64 = 2.0;
const UNPOWERED: f64 = 3.0;

/// Value of the reference at `at`.
fn want(at: &str) -> f64 {
    value(&reference("servo"), at)
}

/// Servo with `settings` at the supply `supply`, `signal` at its input.
fn servo(settings: &str, supply: &str, signal: &str, rest: &str) -> String {
    format!("V1 v 0 {supply}\nV2 s 0 {signal}\nX1 v 0 s generic_servo_hobby {settings}\n{rest}")
}

/// Pulses of `width` ms every 20 ms.
fn every_20_ms(width: f64) -> String {
    format!("pulse(0 3.3 0 1n 1n {width}m 20m)")
}

/// One pulse per entry: start in ms and width in ms. Edges of 1 ns.
fn pulses(list: &[(f64, f64)]) -> String {
    let mut s = "PWL(0 0".to_owned();
    for (start, width) in list {
        let (a, b) = (start * 1e-3, (start + width) * 1e-3);
        write!(s, " {a} 0 {} 3.3 {b} 3.3 {} 0", a + 1e-9, b + 1e-9).expect("text");
    }
    s + ")"
}

#[track_caller]
fn near(got: f64, want: f64, by: f64) {
    assert!((got - want).abs() <= by, "{got}, not {want} +- {by}");
}

/// Time of the first row in which `holds` is true for the signal.
fn first(t: &Table, signal: &str, holds: impl Fn(f64) -> bool) -> f64 {
    let k = col(t, signal).iter().position(|v| holds(*v));
    t.col("time")[k.expect("reached")]
}

/// The states in their order.
fn states(t: &Table) -> Vec<f64> {
    let mut s = col(t, "state").to_vec();
    s.dedup();
    s
}

#[test]
fn ctl233_c01_the_part_is_in_the_library() {
    let text = fs::read_to_string(format!("{ROOT}/library/parts/{SERVO}")).expect("part");
    assert!(text.contains("\nid = \"generic_servo_hobby\"\n"));
    assert!(text.contains("\nquality = \"draft\"\n"));
    assert!(text.contains("assumed round values"));
    let library = format!("{ROOT}/library");
    let r = cli(&["library-test", &library, "--part", "generic_servo_hobby"]);
    let want = "PASS generic_servo_hobby moves_to_the_angle_of_the_pulse\n\
                PASS generic_servo_hobby torque_below_the_supply_limit\n\
                library-test: 2 passed, 0 failed, 0 parts skipped, 0 parts without test\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, want, ""));
}

#[test]
fn ctl233_c02_an_id_without_generic_is_refused() {
    refuses_a_vendor_id(SERVO);
}

#[test]
fn ctl233_c04_c45_parameters_of_zero() {
    for (name, limits) in [("speed_max", "[1, 10000]"), ("angle_range", "[1, 3600]")] {
        let body = servo(&format!("{name}=0"), "5", "0", ".tran 1m 10m");
        let text = format!("error[E0202]: parameter '{name}' = 0 outside {limits}");
        refused(&body, 4, &text);
    }
}

#[test]
fn ctl233_c06_unknown_probe() {
    let r = run(&servo("", "5", "0", ".probe s(X1.nothing)\n.tran 1m 10m"));
    let text = "t.cir:5: error: .probe: expected v(net) or i(name)\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", text));
}

#[test]
fn ctl233_c07_angle_of_the_pulse() {
    let t = table(&servo("", "5", &every_20_ms(1.5), ".tran 1m 1"));
    near(last(&t, "angle"), 90.0, 0.5);
    near(last(&t, "angle_target"), 90.0, 1e-3);
    near(last(&t, "pulse_width"), 1.5e-3, 1e-6);
    assert_eq!(last(&t, "pulse_valid"), 1.0);
    assert_eq!(states(&t), [HOLDING, MOVING, HOLDING]);
}

#[test]
fn ctl233_c08_short_pulse_is_ignored() {
    let signal = pulses(&[(0.0, 1.5), (20.0, 1.5), (40.0, 0.2)]);
    let t = table(&servo("", "5", &signal, ".tran 1m 0.8"));
    assert_eq!(at(&t, "pulse_valid", 30e-3), 1.0);
    assert_eq!(last(&t, "pulse_valid"), 0.0);
    near(last(&t, "pulse_width"), 0.2e-3, 1e-8);
    assert_eq!(last(&t, "angle_target"), at(&t, "angle_target", 30e-3));
    near(last(&t, "angle"), 90.0, 0.5);
}

#[test]
fn ctl233_c09_supply_too_low() {
    let t = table(&servo(
        "angle_start=30",
        "3",
        &every_20_ms(2.0),
        ".tran 1m 1",
    ));
    assert_eq!(states(&t), [HOLDING, UNPOWERED]);
    assert!(col(&t, "angle").iter().all(|a| *a == 30.0));
    assert_eq!(last(&t, "pulse_valid"), 0.0);
    near(last(&t, "i_supply"), 10e-3 * 3.0 / 4.0, 1e-9);
}

#[test]
fn ctl233_c10_long_pulse_is_ignored() {
    let signal = pulses(&[(0.0, 2.6), (20.0, 2.0)]);
    let t = table(&servo("", "5", &signal, ".tran 1m 1"));
    near(at(&t, "pulse_width", 10e-3), 2.6e-3, 1e-8);
    assert_eq!(at(&t, "pulse_valid", 10e-3), 0.0);
    assert_eq!(at(&t, "angle_target", 10e-3), 0.0);
    assert_eq!(last(&t, "pulse_valid"), 1.0);
    near(last(&t, "angle_target"), 180.0, 1e-3);
}

/// Valid pulses beside of the range give its ends.
#[test]
fn target_is_clamped_to_the_range() {
    let signal = pulses(&[(0.0, 0.6), (20.0, 2.4)]);
    let t = table(&servo("angle_start=10", "5", &signal, ".tran 1m 40m"));
    assert_eq!(at(&t, "angle_target", 10e-3), 0.0);
    assert_eq!(last(&t, "angle_target"), 180.0);
}

#[test]
fn ctl233_c11_travel_time() {
    let signal = pulses(&[(0.0, 1.0), (20.0, 2.0)]);
    let t = table(&servo("", "5", &signal, ".tran 1m 1.2 0 1m"));
    let start = first(&t, "state", |s| s == MOVING);
    near(start, 22e-3, 1e-6);
    let time = first(&t, "angle", |a| a >= 162.0) - start;
    close(time, want("/travel_180_to_90_percent"), 0.05);
    // The whole way with the proportional end.
    let end = t.col("time")[col(&t, "state")
        .iter()
        .rposition(|s| *s == MOVING)
        .expect("moving")];
    close(end - start, want("/travel_180"), 2e-3);
    assert!(col(&t, "speed").iter().all(|v| (0.0..=300.0).contains(v)));
}

#[test]
fn ctl233_c12_load_above_the_stall_torque() {
    let stim = ".stim X1 load_torque steps 0:0 0.6:0.3\n.tran 1m 1.6 0 1m";
    let t = table(&servo("", "5", &every_20_ms(1.5), stim));
    assert_eq!(states(&t), [HOLDING, MOVING, HOLDING, STALLED]);
    assert!(last(&t, "error").abs() > 5.0);
    // The way of the shaft; the servo held it at 89.5 deg, the reference starts at 90 deg.
    let held = at(&t, "angle", 0.59);
    for (time, name) in [(3e-3, "after_3_ms"), (0.1, "after_100_ms")] {
        let way = 90.0 - want(&format!("/stalled_0_3_nm/{name}"));
        close(held - at(&t, "angle", 0.6 + time), way, 0.01);
    }
    // It ends at 0 deg.
    near(last(&t, "angle"), 0.0, 1e-3);
    assert_eq!(last(&t, "speed"), 0.0);
}

/// A load of `t_stall` is held; the other direction goes to `angle_range`, and without the load the
/// servo comes back.
#[test]
fn load_at_the_limit_and_load_upwards() {
    let hold = ".stim X1 load_torque constant 0.2\n.tran 1m 1";
    let t = table(&servo("", "5", &every_20_ms(1.5), hold));
    near(last(&t, "angle"), 90.0, 0.5);
    assert!(!states(&t).contains(&STALLED));
    let up = ".stim X1 load_torque steps 0:0 0.6:-0.3 1.6:0\n.tran 1m 2.5";
    let t = table(&servo("", "5", &every_20_ms(1.5), up));
    near(at(&t, "angle", 1.5), 180.0, 1e-3);
    assert_eq!(at(&t, "torque", 1.5), -0.2);
    near(last(&t, "angle"), 90.0, 0.5);
    let all = [HOLDING, MOVING, HOLDING, STALLED, MOVING, HOLDING];
    assert_eq!(states(&t), all);
}

#[test]
fn ctl233_c13_supply_current() {
    let t = table(&servo("", "5", &every_20_ms(1.5), ".tran 1m 1"));
    close(last(&t, "i_supply"), 10e-3, 0.01);
    close(at(&t, "speed", 0.1), 300.0, 1e-9);
    close(at(&t, "i_supply", 0.1), 0.51, 0.02);
    // The source sees the same current.
    close(t.at("i(v1)", 0.1), -at(&t, "i_supply", 0.1), 1e-6);
}

#[test]
fn ctl233_c14_stalled_supply_current() {
    let stim = ".stim X1 load_torque constant 0.6\n.tran 1m 1";
    let t = table(&servo("", "5", &every_20_ms(1.5), stim));
    assert_eq!(last(&t, "state"), STALLED);
    close(last(&t, "i_supply"), 1.01, 0.02);
    // Also while the load turns the shaft.
    assert!(col(&t, "i_supply").iter().all(|i| *i <= 1.01 * 1.0001));
}

/// `p_supply` = `p_mech` + `p_loss`, against the numbers of the reference.
#[test]
fn power_balance_of_the_servo() {
    let stim = ".stim X1 load_torque constant 0.1\n.tran 1m 1";
    let t = table(&servo("", "5", &every_20_ms(2.0), stim));
    for s in ["i_supply", "p_supply", "p_mech", "p_loss"] {
        close(at(&t, s, 0.2), want(&format!("/moving_0_1_nm/{s}")), 1e-6);
    }
    // A load that turns the stalled servo gives its power as heat.
    let stim = ".stim X1 load_torque steps 0:0 0.7:0.3\n.tran 1m 0.9";
    let t = table(&servo("", "5", &every_20_ms(1.5), stim));
    assert!(at(&t, "p_mech", 0.8) < -0.1);
    assert!(at(&t, "p_loss", 0.8) > at(&t, "p_supply", 0.8) + 0.1);
}

#[test]
fn ctl233_c43_signals() {
    let stim = ".stim X1 load_torque constant 0.1\n.tran 1m 1";
    let t = table(&servo("", "5", &every_20_ms(1.5), stim));
    finite(&t);
    for name in SIGNALS {
        assert!(t.names.contains(&format!("s(x1.{name})")), "{name}");
    }
    assert!(col(&t, "p_supply").iter().all(|p| *p > 0.0));
    assert!(col(&t, "p_loss").iter().all(|p| *p > 0.0));
}

#[test]
fn ctl233_c44_other_pulses_and_range() {
    let set = "pulse_min=0.6m pulse_max=2.4m angle_range=270";
    let t = table(&servo(set, "5", &every_20_ms(1.5), ".tran 1m 1"));
    near(last(&t, "angle_target"), 135.0, 0.1);
    near(last(&t, "angle"), 135.0, 0.6);
}

#[test]
fn ctl233_c46_random_pulses() {
    // Lehmer generator: one pulse of 0.1 to 3 ms every 10 ms.
    let mut x = 233_u64;
    let list: Vec<(f64, f64)> = (0..500)
        .map(|k| {
            x = 16807 * x % 2_147_483_647;
            (f64::from(k) * 10.0, 0.1 + 2.9 * x as f64 / 2_147_483_647.0)
        })
        .collect();
    let stim = ".stim X1 load_torque sine 0 0.25 0.7\n.tran 1m 5";
    let t = table(&servo("", "5", &pulses(&list), stim));
    finite(&t);
    let states = col(&t, "state");
    assert!(states.iter().all(|s| [0.0, 1.0, 2.0, 3.0].contains(s)));
    assert!([MOVING, STALLED].iter().all(|s| states.contains(s)));
    let valid = col(&t, "pulse_valid");
    assert!(valid.iter().all(|v| [0.0, 1.0].contains(v)));
    assert!(valid.contains(&0.0) && valid.contains(&1.0));
    let angles = col(&t, "angle").iter();
    assert!(angles.clone().all(|a| (-0.01..=180.01).contains(a)));
    assert!(col(&t, "p_loss").iter().all(|p| *p > 0.0));
}

/// The supply fails during a pulse and during the motion.
#[test]
fn supply_fails_and_comes_back() {
    let signal = pulses(&[(0.0, 2.0), (99.0, 1.5), (300.0, 1.2)]);
    let supply = "PWL(0 5 0.1 5 0.10001 2 0.2 2 0.20001 5)";
    let t = table(&servo("", supply, &signal, ".tran 1m 1 0 1m"));
    let all = [HOLDING, MOVING, UNPOWERED, HOLDING, MOVING, HOLDING];
    assert_eq!(states(&t), all);
    // The cut pulse does not count, the target stays.
    assert_eq!(at(&t, "angle_target", 0.29), at(&t, "angle_target", 0.05));
    assert_eq!(at(&t, "angle", 0.11), at(&t, "angle", 0.19));
    near(last(&t, "angle_target"), 36.0, 1e-3);
    near(last(&t, "angle"), 36.0, 0.5);
}

/// A weak supply: the moving servo pulls it below `v_min_operate`, stops, and tries again
/// after `t_restart`.
#[test]
fn weak_supply_makes_the_servo_restart() {
    let body = format!(
        "V1 b 0 5\nR1 b v 4\nV2 s 0 {}\nX1 v 0 s generic_servo_hobby\n.tran 1m 0.2",
        every_20_ms(2.0)
    );
    let t = table(&body);
    let off = states(&t).iter().filter(|s| **s == UNPOWERED).count();
    assert!((5..=20).contains(&off), "{off}");
    assert!(last(&t, "angle") < 1.0);
}

#[test]
fn limits_of_the_pulses_in_the_wrong_order() {
    for (set, limit) in [
        ("pulse_min=2m", "pulse_min_below_pulse_max"),
        (
            "pulse_valid_min=3m",
            "pulse_valid_min_below_pulse_valid_max",
        ),
    ] {
        let r = run(&servo(set, "5", "0", ".tran 1m 10m"));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        assert!(r.err.contains(&format!("library/parts/{SERVO}:")));
        let text = format!(
            "error[E1472]: generic_servo_hobby: limit '{limit}': min must not be above max\n"
        );
        assert!(r.err.ends_with(&text), "{}", r.err);
        assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    }
}

/// LoHuWiKa#310 C1.
#[test]
fn ctl310_c01_start_above_the_range() {
    for set in [
        "angle_start=300",
        "angle_start=180.001",
        "angle_range=90 angle_start=91",
    ] {
        let r = run(&servo(
            set,
            "5",
            "pulse(0 3.3 0 1n 1n 1.5m 20m)",
            ".tran 100u 60m",
        ));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        assert!(r.err.contains(&format!("library/parts/{SERVO}:")));
        let text = "error[E1472]: generic_servo_hobby: limit 'angle_start_inside_angle_range': \
                    min must not be above max\n";
        assert!(r.err.ends_with(text), "{}", r.err);
        assert_eq!(r.err.lines().count(), 1, "{}", r.err);
    }
}

/// LoHuWiKa#310 C2: the end of the range is a valid start, and no notice comes.
#[test]
fn ctl310_c02_start_at_the_end_of_the_range() {
    for (set, start) in [
        ("angle_start=180 angle_range=180", 180.0),
        ("angle_start=300 angle_range=300", 300.0),
        ("angle_start=0", 0.0),
    ] {
        let r = run(&servo(set, "5", "0", ".tran 1m 10m"));
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let t = table(&servo(set, "5", "0", ".tran 1m 10m"));
        assert_eq!((at(&t, "angle", 0.0), last(&t, "angle")), (start, start));
    }
}

/// LoHuWiKa#388 C1: more power at the shaft than from the supply stops before the run.
#[test]
fn t388_c1_more_power_at_the_shaft_than_from_the_supply() {
    for set in [
        "speed_max=1e4",
        // 6 V * 0.175 A = 1.05 W are above 0.2 N m * 300 deg/s = 1.047 W, 4 V are not.
        "i_move_max=0 i_stall=0.175",
        "i_move_max=0 i_stall=0",
        "v_min_operate=0.6",
    ] {
        let body = servo(
            set,
            "6",
            &every_20_ms(2.0),
            ".stim X1 load_torque constant 0.1\n.tran 1m 10m",
        );
        let r = run(&body);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{set}: {}", r.err);
        assert!(r.err.contains(&format!("library/parts/{SERVO}:")), "{set}");
        let text = "error[E1472]: generic_servo_hobby: limit \
                    'supply_power_covers_t_stall_times_speed_max': min must not be above max\n";
        assert!(r.err.ends_with(text), "{set}: {}", r.err);
        assert_eq!(r.err.lines().count(), 1, "{set}: {}", r.err);
    }
}

/// Values just inside of the rule run without a message, and the servo gives off heat in the
/// worst case: `speed_max` against `t_stall` at the lowest supply voltage.
#[test]
fn t388_c2_power_just_enough() {
    let t = table(&servo(
        "i_move_max=0.1 i_stall=0.162 i_idle=1u",
        "4.11",
        &every_20_ms(2.0),
        ".stim X1 load_torque constant 0.2\n.tran 1m 0.1",
    ));
    close(at(&t, "speed", 0.05), 300.0, 1e-9);
    close(at(&t, "p_mech", 0.05), 0.2 * 300f64.to_radians(), 1e-6);
    assert!(col(&t, "p_loss").iter().all(|p| *p > 0.0));
}

/// The input is `r_sig`, and a servo gives off heat: the mechanical power is at most the power
/// into the pins.
fn rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["vcc", "gnd", "sig"], 1e-6, OPEN)?;
    let (volts, amps) = (t.col("v(s)"), into(t, "sig"));
    every_row(t, "current of the input", |k| {
        (amps[k] - volts[k] / c.value("r_sig")).abs() <= 1e-6 * amps[k].abs() + OPEN
    })?;
    let electric = power_in(t, &[("vcc", "v"), ("sig", "s")]);
    let (torque, speed) = (col(t, "torque"), col(t, "speed"));
    every_row(t, "heat of the servo", |k| {
        electric[k] >= torque[k] * speed[k].to_radians() * (1.0 - 1e-9)
    })
}

/// The rules of the runs at the limits find a wrong part: this servo turns 91 % of its power into
/// motion, so a supply current that is too small gives more than it takes.
#[test]
fn rules_detect_a_wrong_part() {
    let rest =
        ".stim X1 load_torque constant 0.15\n.probe i(X1.vcc) i(X1.gnd) i(X1.sig)\n.tran 1m 0.1";
    // TC-388-1: at 4.85 V the supply power still covers the shaft (LoHuWiKa#388).
    let set = "i_move_max=0 i_stall=0.216 v_min_operate=4.85";
    let body = servo(set, "5", &every_20_ms(2.0), rest);
    let c = PartFile::read(SERVO).case(&body);
    rules(&c, &table(&body)).expect("the shipped part");
    let old = "i_stall * abs(torque) / t_stall";
    let t = broken(SERVO, old, "0.9 * i_stall * abs(torque) / t_stall", &body);
    detected(rules(&c, &t), "heat of the servo");
    let t = broken(SERVO, "r = \"{r_sig}\"", "r = \"{1.01 * r_sig}\"", &body);
    detected(rules(&c, &t), "current of the input");
}

/// One run per limit: 42 runs.
mod speed_medium {
    use super::*;

    /// The pulse limits have to fit each other: a limit of one comes with a fitting other one.
    #[test]
    fn ctl233_c03_every_limit_of_every_parameter_and_drive() {
        let body = |set: &str, stim: &str| {
            let extra = [
                ("pulse_min=1e-2", "pulse_max=12m"),
                ("pulse_max=1.9", "pulse_min=10u"),
                ("pulse_max=2e-5", "pulse_min=10u"),
                ("pulse_valid_min=1e-2", "pulse_valid_max=12m"),
                ("pulse_valid_max=1e-5", "pulse_valid_min=1u"),
                ("pulse_valid_max=9.9", "pulse_valid_min=1u"),
                // TC-310-1: `angle_start` above `angle_range` is E1472 since LoHuWiKa#310.
                ("angle_start=3.6e3", "angle_range=3600"),
                // TC-388-2: more power at the shaft than from the supply is E1472 since
                // LoHuWiKa#388.
                ("speed_max=1e4", "t_stall=0.02"),
                ("t_stall=1e2", "speed_max=1"),
                ("v_min_operate=5e-1", "t_stall=0.1"),
            ];
            let extra = extra.iter().find(|(start, _)| set.starts_with(start));
            let extra = extra.map_or("", |(_, fitting)| fitting);
            let stim = match stim {
                "" => ".stim X1 load_torque steps 0:0 60m:0.3 90m:-0.3 120m:0",
                stim => stim,
            };
            servo(
                &format!("{set} {extra}"),
                "5",
                "pulse(0 3.3 0.1m 1u 1u 1.5m 20m)",
                &format!("{stim}\n{}\n.tran 1m 0.15", probes(&["vcc", "gnd", "sig"])),
            )
        };
        let runs = PartFile::read(SERVO).checked_at_every_limit(body, rules);
        assert_eq!(runs, 2 * (20 + 1));
    }
}
