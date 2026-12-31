// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! DC motor of the part library (LoHuWiKa#014): `mot014_cNN` is check CNN of the ticket. The
//! reference values come from `data/motors/reference.py`, which does not use the simulator.

use crate::balance;
use crate::part_file;
use crate::support;

use std::fs;
use std::path::{Path, PathBuf};

use balance::{broken, detected, energy, into, kcl, power_in, probes, square, Checked, Flow};
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::part::check_part_file;
use lohuwika_libformat::part::def::PartDef;
use part_file::{Case, FewParts, PartFile};
use serde_json::Value;
use support::{cli, unique_temp_dir, Run, Scratch, Table, NO_OP_WARNING, ROOT};

const PART: &str = "loads/generic_motor_dc.toml";
/// The motor of the checks C5, C11 to C15, the same as in `reference.py`.
const MOTOR: &str = "r_winding=1.2 k_e=0.03 k_t=0.03 friction=1e-5 inertia=1e-4";
const SIGNALS: [&str; 14] = [
    "speed",
    "rpm",
    "angle",
    "i_arm",
    "v_emf",
    "torque_el",
    "torque_load",
    "p_el",
    "p_mech",
    "p_loss_cu",
    "p_loss_fric",
    "p_loss_extra",
    "efficiency",
    "temp_winding",
];
const LOSSES: [&str; 4] = ["p_loss_cu", "p_loss_fric", "p_loss_extra", "p_mech"];

fn library() -> String {
    format!("{ROOT}/library")
}

/// `run` of `body` with `library`; the path is cut from the messages.
fn run_in(library: &str, body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut r = cli(&["run", "--library", library, &path]);
    r.err = r.err.replace(&path, "t.cir");
    r
}

fn table(body: &str) -> Table {
    let r = run_in(&library(), body);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    Table::parse(&r.out)
}

/// The motor with `settings` at a source of `volts`, from rest without an operating point.
fn motor(volts: f64, settings: &str, tran: &str) -> Table {
    table(&format!(
        "V1 a 0 {volts}\nX1 a 0 generic_motor_dc {settings}\n.tran {tran} uic"
    ))
}

fn last(t: &Table, signal: &str) -> f64 {
    *t.col(&format!("s(x1.{signal})")).last().expect("row")
}

/// Every value of the table is finite.
fn finite(t: &Table) {
    for n in &t.names {
        assert!(t.col(n).iter().all(|v| v.is_finite()), "{n}");
    }
}

#[track_caller]
fn close(got: f64, want: f64, rel: f64) {
    assert!((got - want).abs() <= rel * want.abs(), "{got}, not {want}");
}

/// The reference value at a path like `powers_loaded/p_el`.
fn reference(path: &str) -> f64 {
    let v = reference_json();
    let v = v.pointer(&format!("/{path}")).and_then(Value::as_f64);
    v.expect(path)
}

fn reference_json() -> Value {
    serde_json::from_str(include_str!("data/motors/reference.json")).expect("JSON")
}

fn part() -> PartDef {
    let path = format!("{ROOT}/library/parts/{PART}");
    let mut diags = Diagnostics::default();
    let info = check_part_file(&path, PART, &mut diags);
    PartDef::from_info(&info).expect("part")
}

/// Copy of the shipped library with `old` replaced by `new` in the motor, removed at the end.
struct Copy(PathBuf);

impl Copy {
    fn new(old: &str, new: &str) -> Self {
        let copy = Self(unique_temp_dir("lohuwika-mot014"));
        copy_dir(Path::new(&library()), &copy.0);
        let path = copy.0.join("parts").join(PART);
        let text = fs::read_to_string(&path).expect("part");
        assert_eq!(text.matches(old).count(), 1, "{old}");
        fs::write(&path, text.replace(old, new)).expect("write");
        copy
    }

    fn dir(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("folder");
    for e in fs::read_dir(from).expect("read folder") {
        let e = e.expect("entry");
        // The fixtures of the validator are not part of the library.
        if e.file_name() == "tests" {
            continue;
        }
        let target = to.join(e.file_name());
        if e.file_type().expect("type").is_dir() {
            copy_dir(&e.path(), &target);
        } else {
            fs::copy(e.path(), target).expect("copy");
        }
    }
}

/// `|p_el - (losses + p_mech)| / |p_el|` at the end of a run.
fn open_balance(t: &Table) -> f64 {
    let p_el = last(t, "p_el");
    assert!(p_el.abs() > 1.0, "{p_el}");
    let sum: f64 = LOSSES.iter().map(|s| last(t, s)).sum();
    (p_el - sum).abs() / p_el.abs()
}

#[test]
fn mot014_c01_part_is_valid_and_names_its_source() {
    let text = fs::read_to_string(format!("{ROOT}/library/parts/{PART}")).expect("part");
    let mut diags = Diagnostics::default();
    check_part_file("x", PART, &mut diags);
    assert!(!diags.items().is_empty(), "a missing file is found");
    let mut diags = Diagnostics::default();
    check_part_file(&format!("{ROOT}/library/parts/{PART}"), PART, &mut diags);
    assert!(diags.items().is_empty(), "{:?}", diags.items());
    for line in [
        "id = \"generic_motor_dc\"",
        "license = \"CC-BY-4.0\"",
        "quality = \"draft\"",
        "kind = \"textbook\"",
    ] {
        assert!(text.lines().any(|l| l == line), "{line}");
    }
    assert!(text.contains("\nNot modelled: "));
}

#[test]
fn mot014_c02_id_without_generic() {
    let lib = Copy::new("id = \"generic_motor_dc\"", "id = \"motor_dc_vendor\"");
    let r = cli(&["library-test", &lib.dir(), "--part", "motor_dc_vendor"]);
    assert_eq!(r.code, 1);
    let want = "loads/generic_motor_dc.toml:5:6: error[E0010]: ";
    assert!(r.out.replace('\\', "/").contains(want), "{}", r.out);
}

#[test]
fn mot014_c04_inertia_of_zero() {
    let r = run_in(
        &library(),
        "V1 a 0 12\nX1 a 0 generic_motor_dc inertia=0\n.op",
    );
    let want = "t.cir:3:1: error[E0202]: parameter 'inertia' = 0 outside [1e-12, 1e+06]\n";
    assert_eq!((r.code, r.err.as_str()), (1, want));
}

#[test]
fn mot014_c05_load_step_from_a_stimulus() {
    let body = format!(
        "V1 a 0 12\nX1 a 0 generic_motor_dc {MOTOR}\n.stim X1 load_torque steps 0:0 0.5:0.02\n\
         .tran 1m 3"
    );
    let t = table(&body);
    close(
        t.at("s(x1.speed)", 0.4999),
        reference("speed_no_load"),
        0.005,
    );
    close(last(&t, "speed"), reference("speed_loaded"), 0.005);
    let edge = |after: bool| {
        let mut rows = t.col("time").iter().zip(t.col("s(x1.torque_load)"));
        let (time, _) = rows
            .find(|(_, v)| if after { **v == 0.02 } else { **v > 0.0 })
            .expect("edge");
        *time
    };
    assert!((edge(false) - 0.5).abs() <= 1e-9 && (edge(true) - 0.5).abs() <= 1e-9);
}

#[test]
fn mot014_c06_load_torque_is_clamped() {
    let r = run_in(
        &library(),
        "V1 a 0 0\nX1 a 0 generic_motor_dc inertia=1\n.stim X1 load_torque constant 500\n\
         .tran 10u 1m",
    );
    let t = Table::parse(&r.out);
    let n = t.col("time").len();
    let want =
        format!("warning: W0260 drive 'load_torque' of 'X1' clamped to [-100, 100] {n} times\n");
    assert_eq!((r.code, r.err), (0, want));
    assert!(t.col("s(x1.torque_load)").iter().all(|v| *v == 100.0));
}

#[test]
fn mot014_c07_every_signal_is_a_column() {
    let t = motor(12.0, "+brush_drop +coulomb_friction +thermal", "1m 2");
    for s in SIGNALS {
        assert!(t.names.contains(&format!("s(x1.{s})")), "{s}");
    }
    finite(&t);
    close(last(&t, "rpm"), last(&t, "speed") * 9.549_296_585_5, 1e-9);
}

#[test]
fn mot014_c08_unknown_signal() {
    let r = run_in(
        &library(),
        "V1 a 0 12\nX1 a 0 generic_motor_dc\n.save s(X1.not_a_signal)\n.tran 1m 10m",
    );
    // `.save` knows no column `s(...)` at all, also not one that exists (LoHuWiKa#011).
    let want = "t.cir:4: error: .save: expected v(net) or i(name)\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", want));
}

#[test]
fn mot014_c09_power_balance() {
    // Default motor: tau_m = 0.196 s.
    for features in ["", "+brush_drop +coulomb_friction +thermal c_th=0.01"] {
        let t = motor(12.0, &format!("t_load=0.02 {features}"), "1m 2.5");
        assert!(open_balance(&t) <= 0.005, "{}", open_balance(&t));
        assert!(last(&t, "p_mech") > 1.0);
    }
    // The single powers against the formulas.
    let t = motor(12.0, &format!("{MOTOR} t_load=0.02"), "1m 2.5");
    for s in ["p_el", "p_loss_cu", "p_loss_fric", "p_mech", "efficiency"] {
        close(last(&t, s), reference(&format!("powers_loaded/{s}")), 1e-3);
    }
    // k_t below k_e: the difference is a loss.
    let t = motor(12.0, "k_e=0.011 t_load=0.02", "1m 2.5");
    assert!(open_balance(&t) <= 0.005 && last(&t, "p_loss_extra") > 0.1);
}

#[test]
fn mot014_c33_power_balance_detects_a_wrong_loss() {
    let old = "expr = \"(V(a, n1) + V(n3, n4)) * I(Lw)\"\nunit";
    let new = "expr = \"1.05 * (V(a, n1) + V(n3, n4)) * I(Lw)\"\nunit";
    let lib = Copy::new(old, new);
    let r = run_in(
        &lib.dir(),
        "V1 a 0 12\nX1 a 0 generic_motor_dc t_load=0.02\n.tran 1m 2.5 uic",
    );
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let open = open_balance(&Table::parse(&r.out));
    assert!(open > 0.005, "{open}");
}

#[test]
fn mot014_c10_supply_below_the_brush_drop() {
    for volts in [12.0, -12.0] {
        let t = motor(volts, &format!("{MOTOR} +brush_drop v_brush=15"), "1m 1");
        assert!(last(&t, "speed").abs() < 1e-6, "{}", last(&t, "speed"));
        assert!(last(&t, "i_arm").abs() < 1e-6, "{}", last(&t, "i_arm"));
    }
}

#[test]
fn mot014_c11_speed_and_time_constant() {
    let t = motor(12.0, &format!("{MOTOR} t_load=0.02"), "0.2m 2");
    let end = reference("speed_loaded");
    close(last(&t, "speed"), end, 0.005);
    close(last(&t, "i_arm"), reference("current_loaded"), 0.005);
    let part = 1.0 - lohuwika_math::exp(-1.0);
    let mut rows = t.col("time").iter().zip(t.col("s(x1.speed)"));
    let (time, _) = rows.find(|(_, w)| **w >= part * end).expect("reached");
    // The load turns the motor back while the current rises, and L delays: both below 2 %.
    close(*time, reference("tau_m"), 0.02);
}

#[test]
fn reverse_rotation() {
    let t = motor(-12.0, &format!("{MOTOR} t_load=-0.02"), "1m 2");
    close(last(&t, "speed"), reference("speed_reverse"), 0.005);
    close(
        last(&t, "efficiency"),
        reference("powers_loaded/efficiency"),
        0.005,
    );
    assert!(last(&t, "p_mech") > 0.0 && last(&t, "angle") < 0.0);
    finite(&t);
}

#[test]
fn mot014_c12_locked_rotor() {
    let locked = MOTOR.replace("inertia=1e-4", "inertia=1e3");
    let t = motor(12.0, &locked, "10u 8.3333m");
    close(last(&t, "i_arm"), reference("stall_current"), 0.005);
}

#[test]
fn mot014_c13_no_back_emf() {
    let t = motor(12.0, &MOTOR.replace("k_e=0.03", "k_e=0"), "1m 1");
    finite(&t);
    close(last(&t, "i_arm"), reference("stall_current"), 0.005);
    assert!(last(&t, "speed") > 100.0 && last(&t, "v_emf") == 0.0);
}

#[test]
fn mot014_c14_brush_drop() {
    let t = motor(12.0, &format!("{MOTOR} +brush_drop v_brush=1"), "1m 2.5");
    close(last(&t, "speed"), reference("speed_brush"), 0.005);
    close(last(&t, "p_loss_extra"), last(&t, "i_arm"), 1e-3);
}

/// Without features the motor is the one of version 0.1.0: every value of a run with sources
/// only is the same text.
#[test]
fn mot014_c15_default_features_change_nothing() {
    let old = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/motors/lib");
    for tran in ["1m 2", "1m 2 uic"] {
        for off in ["", "-brush_drop -coulomb_friction -thermal"] {
            let of = |library: &str, id: &str, off: &str| {
                let r = run_in(
                    library,
                    &format!(
                        "V1 a 0 PULSE(0 12 1m 1u 1u 1 2)\nX1 a 0 {id} {MOTOR} t_load=0.02 {off}\n\
                         .tran {tran}"
                    ),
                );
                assert_eq!((r.code, r.err.as_str()), (0, ""));
                Table::parse(&r.out)
            };
            let new = of(&library(), "generic_motor_dc", off);
            let old = of(old, "generic_motor_dc_before_014", "");
            for name in &old.names {
                assert_eq!(new.col(name), old.col(name), "{name}");
            }
            assert_eq!(new.col("s(x1.speed)"), old.col("v(x1.omega)"));
        }
    }
}

#[test]
fn mot014_c16_winding_heats_up() {
    // A locked rotor that takes 5 W whatever its resistance.
    let t = table(
        "B1 0 a I={5 / max(v(a), 0.1) * min(time * 1k, 1)}\n\
         X1 a 0 generic_motor_dc r_winding=1.2 inertia=1e6 +thermal r_th=2 c_th=10\n\
         .tran 0.1 100 uic",
    );
    let ohms = |k: usize| t.col("v(a)")[k] / t.col("s(x1.i_arm)")[k];
    let n = t.col("time").len();
    close(last(&t, "p_loss_cu"), 5.0, 1e-3);
    close(last(&t, "temp_winding"), reference("thermal/end"), 0.02);
    close(
        last(&t, "temp_winding"),
        reference("thermal/at_5_tau"),
        1e-3,
    );
    close(ohms(n - 1), reference("thermal/ohms_at_5_tau"), 1e-3);
    let early = t
        .col("time")
        .iter()
        .position(|t| *t > 0.5)
        .expect("early row");
    assert!(ohms(n - 1) > 1.02 * ohms(early));
}

#[test]
fn mot014_c17_heat_capacity_of_zero() {
    let r = run_in(
        &library(),
        "V1 a 0 12\nX1 a 0 generic_motor_dc +thermal c_th=0\n.op",
    );
    let want = "t.cir:3:1: error[E0202]: parameter 'c_th' = 0 outside [1e-06, 1e+06]\n";
    assert_eq!((r.code, r.err.as_str()), (1, want));
}

#[test]
fn mot014_c32_reference_tests_of_the_part() {
    let r = cli(&["library-test", &library(), "--part", "generic_motor_dc"]);
    assert_eq!(r.code, 0, "{}", r.out);
    for name in [
        "no_load_steady_state",
        "stall_current",
        "loaded_by_the_drive",
        "brush_drop",
        "coulomb_friction",
        "warm_winding",
    ] {
        let line = format!("PASS generic_motor_dc {name}");
        assert!(r.out.lines().any(|l| l == line), "{}", r.out);
    }
}

#[test]
fn mot014_c34_motor_without_supply() {
    for settings in ["inertia=1e3", "+brush_drop +coulomb_friction +thermal"] {
        let t = motor(0.0, settings, "10u 10m");
        finite(&t);
        for s in ["speed", "efficiency", "i_arm", "p_el"] {
            assert!(
                t.col(&format!("s(x1.{s})")).iter().all(|v| *v == 0.0),
                "{s}"
            );
        }
    }
}

/// All features and a load step against an own integration of the equations.
#[test]
fn transient_with_all_features() {
    let t = table(&format!(
        "V1 a 0 12\nX1 a 0 generic_motor_dc {MOTOR} l_winding=1m +brush_drop v_brush=0.8 \
         +coulomb_friction t_coulomb=0.002 +thermal r_th=2 c_th=0.5\n\
         .stim X1 load_torque steps 0:0 0.5:0.02\n.stim X1 ambient_temp constant 35\n\
         .options reltol=1e-5\n.tran 0.2m 2 uic"
    ));
    let points = reference_json();
    let points = points["transient"].as_array().expect("points");
    assert_eq!(points.len(), 7);
    for p in points {
        let of = |k: &str| p[k].as_f64().expect("number");
        for k in ["i_arm", "speed", "angle", "temp_winding"] {
            let got = t.at(&format!("s(x1.{k})"), of("t"));
            let ok = (got - of(k)).abs() <= 2e-3 * of(k).abs();
            assert!(ok, "{k} at {}: {got}, not {}", of("t"), of(k));
        }
    }
}

/// LoHuWiKa#387: what enters at `a` leaves at `b`, also when the winding with a large inductance
/// makes the solver inexact.
#[test]
fn t387_c1_both_pin_currents_are_equal() {
    let all = "+coulomb_friction +thermal";
    for (volts, set, current) in [
        ("12", "", true),
        ("12", all, true),
        ("sin(0 12 50)", all, true),
        // Below `v_brush` no current flows.
        ("0.5", all, false),
        ("0", "", false),
    ] {
        let t = table(&format!(
            "V1 a 0 {volts}\nX1 a 0 generic_motor_dc l_winding=100 +brush_drop {set}\n{}\n.tran 10u 1m",
            probes(&["a", "b"])
        ));
        let (a, b) = (into(&t, "a"), into(&t, "b"));
        for (a, b) in a.iter().zip(b) {
            assert!(
                (a + b).abs() <= (1e-6 * a.abs()).max(1e-9),
                "{volts} {set}: {a:e} {b:e}"
            );
        }
        let largest = a.iter().fold(0.0f64, |m, x| m.max(x.abs()));
        assert_eq!(largest > 1e-9, current, "{volts} {set}: {largest:e}");
    }
}

/// The energy into the terminals is the heat of winding and brushes, the energy of the winding
/// and the work on the back-EMF. The work of the torque `k_t * i` is the friction, the work on
/// load and shaft and the energy of the rotor. TC-386-1: also at a given speed, from the row after
/// the jump at time 0 on, whose torque depends on the size of the step.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
pub fn dc_motor_rules(c: &Case, t: &Table) -> Checked {
    let of = |s: &str| t.col(&format!("s(x1.{s})"));
    // TC-387-1: 1e-6 of the current or 1 nA, also with the brushes. The operating point has a
    // conductance of 1 pS at each node: 0.1 mA at the 1e8 V of a motor that runs away.
    let emf = of("v_emf").iter().fold(0.0f64, |m, v| m.max(v.abs()));
    kcl(t, &["a", "b"], 1e-6, 1e-9 + 1.01e-12 * emf)?;
    let (electric, i) = (power_in(t, &[("a", "a")]), into(t, "a"));
    let (w, load, shaft, warm) = (
        of("speed"),
        of("load_torque"),
        of("torque_shaft"),
        of("temp_winding"),
    );
    let ohms = |k: usize| {
        let rise = if c.has("thermal") {
            c.value("tc_cu") * (warm[k] - 20.0)
        } else {
            0.0
        };
        c.value("r_winding") * (1.0 + rise)
    };
    let brushes = |k: usize| {
        let volts = t.col("v(x1.n2)")[k] - t.col("v(x1.n3)")[k];
        if c.has("brush_drop") {
            volts
        } else {
            0.0
        }
    };
    let flow = Flow {
        taken: &|k| electric[k],
        given: &|k| (ohms(k) * i[k] + brushes(k) + c.value("k_e") * w[k]) * i[k],
        stored: &|k| 0.5 * c.value("l_winding") * square(i[k]),
    };
    // The table has 10 digits: a motor that runs away moves 0.4 GW between two terms of the sum.
    let largest = i.iter().fold(0.0f64, |m, i| m.max(i.abs()));
    let digits = 1e-9 * emf * largest * t.col("time")[i.len() - 1];
    energy("electric energy", t, &flow, 1e-3, 1e-12 + digits)?;
    let still = if c.has("coulomb_friction") {
        c.value("t_coulomb")
    } else {
        0.0
    };
    let against = |k: usize| {
        let friction = c.value("friction") * w[k] + still * (w[k] / 0.5).tanh();
        friction + c.value("t_load") + load[k] - shaft[k]
    };
    let from = if c.has("speed_input") { 2 } else { 0 };
    let row = |k: usize| k.max(from);
    let flow = Flow {
        taken: &|k| c.value("k_t") * i[row(k)] * w[row(k)],
        given: &|k| against(row(k)) * w[row(k)],
        stored: &|k| 0.5 * c.value("inertia") * square(w[row(k)]),
    };
    energy("mechanical energy", t, &flow, 1e-3, 1e-12)
}

/// The rules of the runs at the limits find a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let probes = probes(&["a", "b"]);
    let set = "+brush_drop +coulomb_friction +thermal c_th=0.01";
    let body = format!("V1 a 0 12\nX1 a 0 generic_motor_dc {set}\n{probes}\n.tran 10u 20m uic");
    let c = PartFile::read(PART).case(&body);
    dc_motor_rules(&c, &table(&body)).expect("the shipped part");
    for (old, new, rule) in [
        (
            "r = \"{r_winding}\"",
            "r = \"{1.02 * r_winding}\"",
            "electric energy",
        ),
        (
            "l = \"{l_winding}\"",
            "l = \"{1.1 * l_winding}\"",
            "electric energy",
        ),
        (
            "c = \"{inertia}\"",
            "c = \"{1.1 * inertia}\"",
            "mechanical energy",
        ),
        (
            "r = \"{1 / friction}\"",
            "r = \"{0.1 / friction}\"",
            "mechanical energy",
        ),
        (
            "expr = \"t_coulomb * tanh",
            "expr = \"0.8 * t_coulomb * tanh",
            "mechanical energy",
        ),
        (
            "nodes = [\"n3\", \"n4\"]\nexpr = \"r_winding",
            "nodes = [\"n3\", \"n4\"]\nexpr = \"1.2 * r_winding",
            "electric energy",
        ),
    ] {
        detected(dc_motor_rules(&c, &broken(PART, old, new, &body)), rule);
    }
}

mod speed_medium {
    use super::*;

    /// 38 runs, 3 s on the machine of the ticket.
    #[test]
    fn mot014_c03_parameters_at_their_limits() {
        let def = part();
        let all = "+brush_drop +coulomb_friction +thermal";
        let (file, probes) = (PartFile::read(PART), probes(&["a", "b"]));
        let library = FewParts::new(&[PART]);
        let mut count = 0;
        for p in &def.params {
            assert!(p.adjustable, "{}", p.name);
            let limits = [("min", p.min), ("max", p.max)];
            for (which, value) in limits.map(|(w, v)| (w, v.expect("limit"))) {
                for features in ["", all] {
                    if features.is_empty() && p.feature.is_some() {
                        continue;
                    }
                    let body = format!(
                        "V1 a 0 12\nX1 a 0 generic_motor_dc {}={value:e} {features}\n{probes}\n.tran 10u 1m",
                        p.name
                    );
                    let r = library.run(&body);
                    // The engine finds no operating point with a time constant of days.
                    let ok = r.err.is_empty() || r.err == NO_OP_WARNING;
                    assert!(r.code == 0 && ok, "{} {which}: {}", p.name, r.err);
                    let t = Table::parse(&r.out);
                    finite(&t);
                    let kept = dc_motor_rules(&file.case(&body), &t);
                    assert_eq!(kept, Ok(()), "{body}");
                    count += 1;
                }
            }
        }
        assert_eq!(count, 2 * (2 * 7 + 5));
    }
}
