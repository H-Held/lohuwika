// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Stepper motor of the part library (LoHuWiKa#232): `mot232_cNN` is check CNN of the ticket.
//! The reference values come from `data/motor_stepper/reference.py`, which does not use the
//! simulator.

use crate::balance;
use crate::part_file;
use crate::support;

use std::fmt::Write as _;

use balance::{broken, detected, energy, into, kcl, power_in, probes, square, Checked, Flow, OPEN};
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::part::check_part_file;
use part_file::{
    close, finite, reference, refused, signal, signal_last as last, table, value, Case, PartFile,
};
use support::{cli, Scratch, Table, ROOT};

const PART: &str = "loads/generic_motor_stepper.toml";
/// Friction for ideal currents, which give no damping: the ringing of a step is gone (time
/// constant 2 J / b = 5 ms) before the next one.
const DAMPED: &str = "friction=2e-3";
/// Signals of R14, then the additions.
const SIGNALS: [&str; 14] = [
    "angle",
    "angle_deg",
    "speed",
    "steps",
    "torque_el",
    "torque_load",
    "i_a",
    "i_b",
    "p_el",
    "p_mech",
    "p_loss_cu",
    "p_loss_fric",
    "torque_detent",
    "rpm",
];
/// Time of an edge between two steps in s.
const EDGE: f64 = 1e-4;

/// Points of the full steps +A, +B, -A, -B of one phase, `step` s each; the pattern after
/// `steps` steps stays.
fn full_steps(phase: usize, amplitude: f64, step: f64, steps: usize) -> String {
    let level = |k: usize| amplitude * [1.0, 0.0, -1.0, 0.0][(k + 3 * phase) % 4];
    let mut points = format!("0 0 {EDGE} {}", level(0));
    for k in 1..=steps {
        let t = step * k as f64;
        write!(points, " {t} {} {} {}", level(k - 1), t + EDGE, level(k)).expect("text");
    }
    points
}

/// The motor `id` with 1 A of ideal current in full steps of 20 ms, 50 steps/s.
fn driven_by_currents(id: &str, settings: &str, steps: usize, tran: &str) -> String {
    format!(
        "I1 0 a PWL({})\nI2 0 b PWL({})\nX1 a 0 b 0 {id} {settings}\n.tran {tran} uic",
        full_steps(0, 1.0, 0.02, steps),
        full_steps(1, 1.0, 0.02, steps),
    )
}

/// Mean of a signal over the rows from `from` s on.
fn mean(t: &Table, signal: &str, from: f64) -> f64 {
    let (time, y) = (t.col("time"), t.col(&format!("s(x1.{signal})")));
    let mut area = 0.0;
    let first = time.iter().position(|t| *t >= from).expect("row");
    for k in first + 1..time.len() {
        area += (time[k] - time[k - 1]) * (y[k] + y[k - 1]) / 2.0;
    }
    area / (time[time.len() - 1] - time[first])
}

#[test]
fn mot232_c01_part_is_valid_and_names_its_source() {
    let mut diags = Diagnostics::default();
    let path = format!("{ROOT}/library/parts/{PART}");
    check_part_file(&path, PART, &mut diags);
    assert!(diags.items().is_empty(), "{:?}", diags.items());
    let text = std::fs::read_to_string(&path).expect("part");
    for line in [
        "id = \"generic_motor_stepper\"",
        "license = \"CC-BY-4.0\"",
        "quality = \"draft\"",
        "kind = \"textbook\"",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}");
    }
    assert!(text.contains("\nNot modelled: "));
}

#[test]
fn mot232_c07_every_signal_is_a_column() {
    let t = table(&driven_by_currents(
        "generic_motor_stepper",
        "+detent",
        4,
        "0.1m 0.2",
    ));
    finite(&t);
    let columns = PartFile::read(PART).columns();
    for s in SIGNALS {
        assert!(t.names.contains(&format!("s(x1.{s})")), "{s}");
        assert!(columns.iter().any(|c| c == s), "{s}");
    }
    assert_eq!(columns.len(), SIGNALS.len() + 1, "and the drive");
    close(last(&t, "rpm"), last(&t, "speed") * 9.549_296_585_5, 1e-9);
    close(last(&t, "angle_deg"), 1.8 * last(&t, "steps"), 1e-9);
}

#[test]
fn mot232_c28_twenty_full_steps() {
    let v = reference("motor_stepper");
    for settings in [DAMPED, &format!("{DAMPED} +detent")] {
        let body = driven_by_currents("generic_motor_stepper", settings, 20, "0.1m 1");
        let t = table(&body);
        let want = 20.0 * value(&v, "/step_deg");
        assert!((last(&t, "angle_deg") - want).abs() <= 0.2);
        assert!((last(&t, "steps") - 20.0).abs() <= 0.1);
        // The rotor follows every single step.
        for k in 1..20 {
            let at = t.at("s(x1.steps)", 0.02 * f64::from(k) + 0.0199);
            assert!((at - f64::from(k)).abs() < 1.0, "step {k}: {at}");
        }
    }
}

#[test]
fn mot232_c29_static_torque() {
    let v = reference("motor_stepper");
    let (i, degrees) = (value(&v, "/static/i"), value(&v, "/static/degrees"));
    let want = value(&v, "/static/torque_el");
    for side in [1.0, -1.0] {
        let angle = -side * degrees * std::f64::consts::PI / 180.0;
        let t = table(&format!(
            "I1 0 a PWL(0 0 1m {i})\nV2 b 0 0\n\
             X1 a 0 b 0 generic_motor_stepper inertia=1e3\n\
             .ic v(x1.theta)={angle:e}\n.tran 10u 10m uic"
        ));
        close(last(&t, "torque_el"), side * want, 0.01);
        close(last(&t, "angle_deg"), -side * degrees, 1e-6);
    }
}

/// Without the feature the motor is the one of version 0.1.0. Every signal is one more unknown
/// of the solver, which changes the rounding: about 1e-9 of the largest value.
#[test]
fn mot232_c30_default_changes_nothing() {
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/motors/lib");
    let of = |library: &str, id: &str, settings: &str| {
        let body = driven_by_currents(id, &format!("{DAMPED} {settings}"), 20, "0.1m 1");
        let mut s = Scratch::new();
        let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
        let r = cli(&["run", "--library", library, &path]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        Table::parse(&r.out)
    };
    let old = of(data, "generic_motor_stepper_before_232", "");
    let library = format!("{ROOT}/library");
    let new = of(&library, "generic_motor_stepper", "");
    let off = of(&library, "generic_motor_stepper", "-detent");
    for name in &new.names {
        assert_eq!(new.col(name), off.col(name), "{name}");
    }
    for name in &old.names {
        let (new, old) = (new.col(name), old.col(name));
        let largest = old.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        assert_eq!(new.len(), old.len());
        for (a, b) in new.iter().zip(old) {
            assert!((a - b).abs() <= 1e-8 * largest, "{name}: {a}, not {b}");
        }
    }
    assert!(new.col("s(x1.torque_detent)").iter().all(|v| *v == 0.0));
    for (k, got) in new.col("s(x1.torque_el)").iter().enumerate() {
        let at = |n: &str| old.col(n)[k];
        let angle = 50.0 * at("v(x1.theta)");
        let (a, b) = (at("i(x1.la)"), at("i(x1.lb)"));
        let (sin, cos) = (lohuwika_math::sin(angle), lohuwika_math::cos(angle));
        let want = 0.2 * (b * cos - a * sin);
        assert!((got - want).abs() <= 1e-8 * 0.2, "{got}, not {want}");
    }
    let with = of(&library, "generic_motor_stepper", "+detent");
    assert!(with.col("s(x1.torque_detent)").iter().any(|v| *v > 0.005));
}

#[test]
fn mot232_c31_steps_per_rev_of_zero() {
    refused(
        "V1 a 0 1\nX1 a 0 0 0 generic_motor_stepper steps_per_rev=0\n.op",
        3,
        "error[E0202]: parameter 'steps_per_rev' = 0 outside [4, 10000]",
    );
}

#[test]
fn mot232_c32_reference_tests_of_the_part() {
    let library = format!("{ROOT}/library");
    let r = cli(&["library-test", &library, "--part", "generic_motor_stepper"]);
    assert_eq!(r.code, 0, "{}", r.out);
    for name in ["holding_current", "detent_brakes_the_first_step"] {
        let line = format!("PASS generic_motor_stepper {name}");
        assert!(r.out.lines().any(|l| l == line), "{}", r.out);
    }
}

#[test]
fn mot232_c36_overload_loses_steps() {
    // Holding torque at 1 A: k_m * 1 A = 0.2 N*m.
    let run = |load: f64| {
        let settings = format!("t_load={load} friction=1e-3");
        let body = driven_by_currents("generic_motor_stepper", &settings, 20, "0.1m 0.45");
        table(&body)
    };
    let t = run(0.6);
    finite(&t);
    assert!(last(&t, "steps") < 19.0, "{}", last(&t, "steps"));
    // Half of the holding torque: every step is made, with a load angle of 30 degrees electrical.
    let t = run(0.1);
    close(last(&t, "steps"), 20.0 - 1.0 / 3.0, 0.005);
}

/// A load pulse from the drive makes the rotor lose steps in groups of four; the current
/// pattern does not show it.
#[test]
fn a_load_pulse_loses_whole_groups_of_steps() {
    let run = |peak: f64| {
        let body = driven_by_currents("generic_motor_stepper", DAMPED, 20, "0.1m 0.8");
        table(&format!(
            "{body}\n.stim X1 load_torque steps 0:0 0.2:{peak} 0.22:0"
        ))
    };
    let lost = 20.0 - last(&run(0.4), "steps");
    assert!(lost > 3.9, "{lost}");
    assert!((lost / 4.0 - (lost / 4.0).round()).abs() < 0.01, "{lost}");
    let lost = 20.0 - last(&run(0.1), "steps");
    assert!(lost.abs() < 0.01, "{lost}");
}

/// Sinusoidal voltages at 200 steps/s: the closed solution, and the power balance of R5.
#[test]
fn power_balance_at_constant_speed() {
    let v = reference("motor_stepper");
    let of = |k: &str| value(&v, &format!("/synchronous/{k}"));
    let hz = of("steps_per_s") / 4.0;
    let t = table(&format!(
        "V1 a 0 SIN(0 {0} {hz} 0 0 90)\nV2 b 0 SIN(0 {0} {hz})\n\
         X1 a 0 b 0 generic_motor_stepper t_load={1}\n.options reltol=1e-5\n.tran 20u 1 uic",
        of("volts"),
        of("load"),
    ));
    for s in [
        "speed",
        "torque_el",
        "p_el",
        "p_loss_cu",
        "p_loss_fric",
        "p_mech",
    ] {
        close(last(&t, s), of(s), 0.002);
    }
    let sum = last(&t, "p_loss_cu") + last(&t, "p_loss_fric") + last(&t, "p_mech");
    close(sum, last(&t, "p_el"), 0.005);
    // The balance detects a copper loss that is 5 % wrong.
    assert!((sum + 0.05 * last(&t, "p_loss_cu") - last(&t, "p_el")).abs() > 0.005 * sum);
}

/// With detent the balance holds for the mean over whole steps.
#[test]
fn mean_power_balance_with_detent() {
    let t = table(
        "V1 a 0 SIN(0 4 50 0 0 90)\nV2 b 0 SIN(0 4 50)\n\
         X1 a 0 b 0 generic_motor_stepper t_load=0.1 +detent\n.options reltol=1e-5\n.tran 20u 1 uic",
    );
    let of = |s| mean(&t, s, 0.9);
    close(
        of("p_loss_cu") + of("p_loss_fric") + of("p_mech"),
        of("p_el"),
        0.005,
    );
    close(of("speed"), 2.0 * std::f64::consts::PI, 1e-3);
}

/// Full steps from voltage sources with load and detent against an own integration.
#[test]
fn transient_against_an_own_integration() {
    let v = reference("motor_stepper");
    let of = |k: &str| value(&v, &format!("/run/{k}"));
    let steps = 8;
    close(of("steps"), steps as f64, 0.0);
    close(of("edge"), EDGE, 0.0);
    let t = table(&format!(
        "V1 a 0 PWL({})\nV2 b 0 PWL({})\n\
         X1 a 0 b 0 generic_motor_stepper t_load=0.03 +detent t_detent={}\n\
         .stim X1 load_torque constant {}\n.options reltol=1e-5\n.tran 10u 0.12 uic",
        full_steps(0, of("volts"), of("step"), steps),
        full_steps(1, of("volts"), of("step"), steps),
        of("t_detent"),
        of("load") - 0.03,
    ));
    let points = v["transient"].as_array().expect("points");
    assert_eq!(points.len(), 9);
    for p in points {
        let time = value(p, "/t");
        // 0.2 % of the largest value of each quantity.
        for (k, scale) in [("i_a", 1.0), ("i_b", 1.0), ("speed", 8.0), ("angle", 0.25)] {
            let (got, want) = (
                t.at(&format!("s(x1.{k})"), time),
                value(p, &format!("/{k}")),
            );
            assert!(
                (got - want).abs() <= 2e-3 * scale,
                "{k} at {time}: {got}, not {want}"
            );
        }
    }
}

/// Without current the detent torque alone holds the rotor, up to `t_detent`.
#[test]
fn detent_holds_without_current() {
    let end = |load: f64, feature: &str| {
        let t = table(&format!(
            "R1 a 0 10k\nR2 b 0 10k\nX1 a 0 b 0 generic_motor_stepper {feature}\n\
             .stim X1 load_torque ramp 0 {load} 0 50m\n.tran 0.1m 0.5 uic"
        ));
        last(&t, "steps")
    };
    // sin(200 * angle) = -0.5: a twelfth of a step.
    close(end(0.005, "+detent"), -1.0 / 12.0, 0.01);
    assert!(end(0.012, "+detent") < -10.0, "above the detent torque");
    assert!(end(0.005, "-detent") < -10.0, "without the feature");
}

/// The rules of the runs at the limits find a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let body = started("+detent t_detent=0.1", "");
    let c = PartFile::read(PART).case(&body);
    rules(&c, &table(&body)).expect("the shipped part");
    for (old, new) in [
        ("0 - t_detent * sin", "0 - 0.9 * t_detent * sin"),
        ("expr = \"-k_m * V(omega)", "expr = \"-1.1 * k_m * V(omega)"),
        (
            "nodes = [\"a1\", \"na1\"]\nparams = { r = \"{r_phase}\"",
            "nodes = [\"a1\", \"na1\"]\nparams = { r = \"{1.02 * r_phase}\"",
        ),
    ] {
        detected(
            rules(&c, &broken(PART, old, new, &body)),
            "energy of the motor",
        );
    }
}

fn started(setting: &str, stim: &str) -> String {
    let probes = probes(&["a1", "a2", "b1", "b2"]);
    format!(
        "V1 a 0 PULSE(0 4 0 10u 10u 1 2)\nV2 b 0 2\nX1 a 0 b 0 generic_motor_stepper {setting}\n\
         {stim}\n{probes}\n.tran 10u 1m uic"
    )
}

/// The energy into the phases is their heat, the friction, the work on the load, and the energy
/// of the windings, of the rotor and of the detent torque.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["a1", "a2"], 1e-6, OPEN)?;
    kcl(t, &["b1", "b2"], 1e-6, OPEN)?;
    let electric = power_in(t, &[("a1", "a"), ("b1", "b")]);
    let (a, b) = (into(t, "a1"), into(t, "b1"));
    let (w, angle, load) = (
        signal(t, "speed"),
        signal(t, "angle"),
        signal(t, "load_torque"),
    );
    let both = |k: usize| square(a[k]) + square(b[k]);
    let steps = c.value("steps_per_rev");
    let detent = if c.has("detent") {
        c.value("t_detent") / steps
    } else {
        0.0
    };
    let flow = Flow {
        taken: &|k| electric[k],
        given: &|k| {
            let torque = c.value("friction") * w[k] + c.value("t_load") + load[k];
            c.value("r_phase") * both(k) + torque * w[k]
        },
        stored: &|k| {
            let moving = c.value("l_phase") * both(k) + c.value("inertia") * square(w[k]);
            0.5 * moving - detent * (steps * angle[k]).cos()
        },
    };
    energy("energy of the motor", t, &flow, 1e-3, 1e-12)
}

mod speed_medium {
    use super::*;

    /// 18 runs, 3.5 s on the machine of the ticket.
    #[test]
    fn mot232_c03_parameters_and_drives_at_their_limits() {
        let part = PartFile::read(PART);
        let (parameters, drives) = (part.parameters(), part.drives());
        for q in parameters.iter().chain(&drives) {
            assert!(q.min.is_some() && q.max.is_some(), "{}", q.name);
        }
        let runs = part.checked_at_every_limit(started, rules);
        assert_eq!(runs, 2 * (8 + 1));
    }
}
