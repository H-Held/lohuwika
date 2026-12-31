// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Machines as generators (LoHuWiKa#017): `gen017_cNN` is check CNN of the ticket. Parts
//! `generic_motor_dc`, `generic_motor_bldc_3ph` and `generic_motor_hub_bldc`.
//! Reference values: `data/generator/reference.py`, which does not use the simulator.

use crate::balance;
use crate::motors::dc_motor_rules;
use crate::part_file;
use crate::support;

use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};

use balance::{
    broken, detected, energy, inner, into, kcl, power_in, probes, square, Checked, Flow, OPEN,
};
use part_file::{
    close, finite, integral, reference, refused, run, signal as col, signal_last as last, table,
    value, Case, PartFile,
};
use support::{cli, unique_temp_dir, Scratch, Table, ROOT};

const DC: &str = "r_winding=1.2 k_e=0.03 k_t=0.03 friction=1e-5 inertia=1e-4";
const BLDC_FILE: &str = "loads/generic_motor_bldc_3ph.toml";
const HUB_FILE: &str = "loads/generic_motor_hub_bldc.toml";
/// Six diodes from the terminals u, v, w to p and ground, and the load.
const BRIDGE: &str = "Xa u p generic_diode\nXb v p generic_diode\nXc w p generic_diode\n\
     Xd 0 u generic_diode\nXe 0 v generic_diode\nXf 0 w generic_diode\nR1 p 0 10";
/// 10 cells in series, 36 V nominal.
const BATTERY: &str = "Xb b 0 generic_battery_li_nmc cells_series=10 soc_init=0.5";
/// Losses of the hub part.
const HUB_LOSSES: [&str; 6] = [
    "p_quiescent",
    "p_loss_conv",
    "p_loss_cu",
    "p_roll",
    "p_drag",
    "p_brake_mech",
];

fn want(at: &str) -> f64 {
    value(&reference("generator"), at)
}

fn all(t: &Table, signal: &str, ok: impl Fn(f64) -> bool) {
    let bad = col(t, signal).iter().find(|v| !ok(**v));
    assert!(bad.is_none(), "{signal} = {bad:?}");
}

fn least(values: &[f64]) -> f64 {
    values.iter().fold(f64::INFINITY, |a, b| a.min(*b))
}

fn most(values: &[f64]) -> f64 {
    values.iter().fold(f64::NEG_INFINITY, |a, b| a.max(*b))
}

/// First row at the time `t0` or later.
fn row_at(t: &Table, t0: f64) -> usize {
    let found = t.col("time").iter().position(|x| *x >= t0);
    found.expect("time in the table")
}

/// Mean of a signal from the time `t0` on.
fn mean(t: &Table, name: &str, t0: f64) -> f64 {
    let (k, y) = (row_at(t, t0), t.col(name));
    let time = t.col("time");
    integral(t, k, |r| y[r]) / (time[time.len() - 1] - time[k])
}

/// DC motor with `settings` at a resistor of `ohms`.
fn dc(settings: &str, ohms: f64, lines: &str) -> Table {
    table(&format!(
        "X1 a 0 generic_motor_dc {DC} {settings}\nR1 a 0 {ohms}\n{lines}"
    ))
}

/// Three-phase machine at 400 rad/s.
fn bldc(settings: &str, lines: &str) -> Table {
    table(&format!(
        "X1 u v w generic_motor_bldc_3ph +speed_input {settings}\n\
         .stim X1 shaft_speed constant 400\n{lines}"
    ))
}

/// Hub motor at a stiff bus of 36 V.
fn hub(settings: &str, lines: &str) -> Table {
    table(&hub_at("V1 b 0 36", settings, lines))
}

fn hub_at(bus: &str, settings: &str, lines: &str) -> String {
    format!("{bus}\nX1 b 0 generic_motor_hub_bldc {settings}\n{lines}")
}

/// R6: energy that is missing in the closure of the hub part, relative to the largest of kinetic
/// energy, height energy and energy from the bus. `grade` in percent.
fn open_energy(t: &Table, grade: f64) -> f64 {
    let sum = |s: &str| integral(t, 0, |k| col(t, s)[k]);
    let kinetic = last(t, "kinetic_energy_j") - col(t, "kinetic_energy_j")[0];
    let sine = grade / 100.0 / (1.0 + grade * grade / 1e4).sqrt();
    let height = 100.0 * 9.80665 * sine * last(t, "distance_m");
    let bus = sum("p_bus");
    let losses: f64 = HUB_LOSSES.iter().map(|s| sum(s)).sum();
    let largest = kinetic.abs().max(height.abs()).max(bus.abs());
    assert!(largest > 100.0, "{largest} J");
    (kinetic + height - bus + losses).abs() / largest
}

/// Copy of the shipped library with `old` replaced by `new` in the file `part`, removed at the end.
struct Copy(PathBuf);

impl Copy {
    fn new(part: &str, old: &str, new: &str) -> Self {
        let copy = Self(unique_temp_dir("lohuwika-gen017"));
        copy_dir(&Path::new(ROOT).join("library"), &copy.0);
        let path = copy.0.join("parts").join(part);
        let text = fs::read_to_string(&path).expect("part");
        assert_eq!(text.matches(old).count(), 1, "{old}");
        fs::write(&path, text.replace(old, new)).expect("write");
        copy
    }

    fn table(&self, body: &str) -> Table {
        let mut s = Scratch::new();
        let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
        let r = cli(&["run", "--library", &self.0.to_string_lossy(), &path]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        Table::parse(&r.out)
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

// DC machine

#[test]
fn gen017_c01_open_dc_generator() {
    let t = table(&format!(
        "X1 a 0 generic_motor_dc {DC} +speed_input\n.stim X1 shaft_speed constant 300\n.tran 1m 0.1"
    ));
    close(
        *t.col("v(a)").last().expect("row"),
        want("/dc/open_voltage"),
        0.005,
    );
    // Nothing flows: only the friction takes power, and `mode` is not generator.
    close(last(&t, "p_shaft"), last(&t, "p_loss_fric"), 1e-6);
    all(&t, "mode", |m| m == 0.0);
}

#[test]
fn gen017_c02_c03_loaded_dc_generator() {
    let t = dc(
        "+speed_input",
        4.0,
        ".stim X1 shaft_speed constant 300\n.tran 1m 0.1",
    );
    let at = |k: &str| want(&format!("/dc/driven/{k}"));
    // Out of the terminal a.
    close(-last(&t, "i_arm"), at("current"), 0.005);
    all(&t, "mode", |m| m == 1.0);
    all(&t, "p_el", |p| p < 0.0);
    close(-last(&t, "p_el"), at("p_el_load"), 0.005);
    close(
        -last(&t, "p_el") / last(&t, "p_shaft"),
        at("efficiency"),
        0.01,
    );
    let out = last(&t, "p_loss_cu") + last(&t, "p_loss_fric") - last(&t, "p_el");
    close(last(&t, "p_shaft"), out, 0.005);
    close(last(&t, "p_shaft"), at("p_shaft"), 0.005);
}

#[test]
fn gen017_c04_shaft_speed_needs_its_feature() {
    let t = dc("", 4.0, ".stim X1 shaft_speed constant 300\n.tran 1m 1");
    all(&t, "speed", |w| w.abs() <= 1e-9);
    all(&t, "mode", |m| m == 2.0);
}

#[test]
fn gen017_c05_dc_generator_driven_by_a_torque() {
    let t = dc(
        "",
        4.0,
        ".stim X1 shaft_torque constant 0.05\n.tran 1m 5 uic",
    );
    let at = |k: &str| want(&format!("/dc/free/{k}"));
    close(last(&t, "speed"), at("speed"), 0.01);
    close(-last(&t, "p_el"), at("p_el_load"), 0.01);
    assert_eq!(last(&t, "mode"), 1.0);
    let losses = last(&t, "p_loss_cu") + last(&t, "p_loss_fric") + last(&t, "p_mech");
    let open = last(&t, "p_el") + last(&t, "p_shaft") - losses;
    assert!(open.abs() <= 0.005 * last(&t, "p_el").abs(), "{open}");
}

#[test]
fn gen017_c06_shaft_torque_is_clamped() {
    let r = run(
        "V1 a 0 0\nX1 a 0 generic_motor_dc inertia=1\n.stim X1 shaft_torque constant 500\n\
         .tran 10u 1m",
    );
    let t = Table::parse(&r.out);
    let n = t.col("time").len();
    let text =
        format!("warning: W0260 drive 'shaft_torque' of 'X1' clamped to [-100, 100] {n} times\n");
    assert_eq!((r.code, r.err), (0, text));
    all(&t, "torque_shaft", |v| v == 100.0);
}

/// The load of another motor on the same shaft, with both directions of rotation.
#[test]
fn dc_generator_backwards_and_as_a_motor() {
    let t = dc(
        "+speed_input",
        4.0,
        ".stim X1 shaft_speed constant -300\n.tran 1m 0.1",
    );
    close(last(&t, "i_arm"), want("/dc/driven/current"), 0.005);
    close(last(&t, "p_shaft"), want("/dc/driven/p_shaft"), 0.005);
    assert!(last(&t, "torque_shaft") < 0.0 && last(&t, "mode") == 1.0);
    // At 12 V the back-EMF of 300 rad/s is too small: the machine drives the shaft.
    let t = table(&format!(
        "V1 a 0 12\nX1 a 0 generic_motor_dc {DC} +speed_input\n.stim X1 shaft_speed constant 300\n\
         .tran 1m 0.1"
    ));
    close(last(&t, "i_arm"), 2.5, 1e-3);
    close(last(&t, "torque_shaft"), 0.003 - 0.075, 1e-3);
    all(&t, "mode", |m| m == 0.0);
}

/// Rows with more than `limit` N m at the shaft.
fn torque_peaks(t: &Table, limit: f64) -> usize {
    let torque = col(t, "torque_shaft");
    torque.iter().filter(|x| x.abs() > limit).count()
}

/// LoHuWiKa#386 C1: a speed that is there at time 0 with `uic` needs a large torque in one step
/// only. After it the torque is the friction less the torque of the winding.
#[test]
fn t386_c1_given_speed_at_the_start() {
    for method in ["", ".options method=gear\n"] {
        let t = table(&format!(
            "V1 a 0 12\nX1 a 0 generic_motor_dc +speed_input\n\
             .stim X1 shaft_speed constant 100\n{method}.tran 1m 20m uic"
        ));
        assert_eq!(torque_peaks(&t, 0.06), 1, "{method}");
        assert!(col(&t, "torque_shaft")[1].abs() > 1e3, "{method}");
        let (torque, winding) = (col(&t, "torque_shaft"), col(&t, "torque_el"));
        for k in 2..torque.len() {
            let want = 1e-6 * 100.0 - winding[k];
            assert!((torque[k] - want).abs() <= 1e-6, "{} {want}", torque[k]);
        }
        close(last(&t, "torque_shaft"), -0.0549, 0.01);
        close(last(&t, "p_shaft"), -5.49, 0.01);
    }
}

/// LoHuWiKa#386 C3: the torque of a speed ramp has the share J * d(speed)/dt.
#[test]
fn t386_c3_ramp_of_the_given_speed() {
    let ramp = |inertia: &str| {
        table(&format!(
            "R1 a 0 1meg\nX1 a 0 generic_motor_dc +speed_input inertia={inertia}\n\
             .stim X1 shaft_speed ramp 0 100 0 20m\n.tran 1m 20m uic"
        ))
    };
    let t = ramp("1e-3");
    let (time, torque) = (t.col("time"), col(&t, "torque_shaft"));
    let friction = 1e-6;
    for k in 1..time.len() {
        // 5000 rad/s^2; the winding has no current worth mentioning.
        let want = 1e-3 * 5000.0 + friction * col(&t, "speed")[k];
        close(torque[k], want, 1e-3);
    }
}

/// A jump during the run: one step with the large torque, no ringing after it.
#[test]
fn t386_jump_of_the_given_speed_during_the_run() {
    for start in ["", "uic"] {
        let t = table(&format!(
            "V1 a 0 12\nX1 a 0 generic_motor_dc +speed_input\n\
             .stim X1 shaft_speed steps 0:0 5m:100 10m:-50\n.tran 1m 20m {start}"
        ));
        assert_eq!(torque_peaks(&t, 0.1), 2, "{start}");
    }
}

// Three-phase machine

/// LoHuWiKa#386: the same source of the speed as in the DC motor. 5 N m are far above the
/// torque of the loaded machine.
#[test]
fn t386_three_phase_machine_at_a_given_speed_from_the_start() {
    let t = table(
        "Ru u 0 5\nRv v 0 5\nRw w 0 5\nX1 u v w generic_motor_bldc_3ph +speed_input\n\
         .stim X1 shaft_speed constant 100\n.tran 10u 2m uic",
    );
    assert_eq!(torque_peaks(&t, 5.0), 1);
}

#[test]
fn gen017_c08_sine_back_emf() {
    let t = bldc("", ".tran 10u 8m 0 10u");
    close(most(col(&t, "e_u")), want("/bldc/phase_peak"), 0.005);
    close(most(col(&t, "v_ll_uv")), want("/bldc/line_peak"), 0.005);
    // V and W follow by 120 and 240 electrical degrees.
    let period = 2.0 * PI / 1600.0;
    for (signal, delay) in [("e_v", 1.0), ("e_w", 2.0)] {
        let at = |s: &str, time| t.at(&format!("s(x1.{s})"), time);
        let u = at("e_u", 1e-3);
        assert!((at(signal, 1e-3 + delay * period / 3.0) - u).abs() < 0.02);
    }
}

#[test]
fn gen017_c09_trapezoidal_back_emf() {
    let t = bldc("emf_shape=trapezoid", ".tran 5u 4m 0 5u");
    let (time, e) = (t.col("time"), col(&t, "e_u"));
    let top = most(e);
    close(top, want("/bldc/phase_peak"), 0.005);
    // The first half period, 0 to 180 electrical degrees.
    let flat: Vec<f64> = (0..e.len())
        .filter(|&k| time[k] < PI / 1600.0 && e[k] >= 0.9999 * top)
        .map(|k| time[k] * 1600.0 * 180.0 / PI)
        .collect();
    let width = most(&flat) - least(&flat);
    assert!((width - 120.0).abs() <= 2.0, "{width}");
    // 60 degrees from -30 to 30: half of the top at 15 degrees.
    let half = t.at("s(x1.e_u)", 15.0 / 180.0 * PI / 1600.0);
    close(half, 10.0, 0.01);
}

#[test]
fn gen017_c10_bridge_with_a_resistor() {
    let t = bldc("", &format!("{BRIDGE}\n.tran 10u 11.780972m 0 10u"));
    let from = 2.0 * PI / 1600.0;
    let at = |k: &str| want(&format!("/bldc/bridge/{k}"));
    let of = |s: &str| mean(&t, &format!("s(x1.{s})"), from);
    close(mean(&t, "v(p)", from), at("v_dc"), 0.03);
    let v = t.col("v(p)");
    let time = t.col("time");
    let span = time[time.len() - 1] - time[row_at(&t, from)];
    let load = integral(&t, row_at(&t, from), |k| v[k] * v[k] / 10.0) / span;
    close(load, at("p_load"), 0.03);
    // What the machine gives and the load does not get is the loss of the diodes.
    let diodes = -of("p_el") - load;
    close(diodes, at("p_diode"), 0.03);
    close(of("p_loss_cu"), at("p_loss_cu"), 0.03);
    let out = load + of("p_loss_cu") + diodes + of("p_loss_fric") + of("p_loss_extra");
    close(of("p_shaft"), out, 0.01);
    close(of("p_shaft"), at("p_shaft"), 0.01);
    assert!(of("p_loss_extra") < 1e-3 * load);
}

#[test]
fn gen017_c11_one_open_phase() {
    let two = "Xa u p generic_diode\nXb v p generic_diode\nXd 0 u generic_diode\n\
               Xe 0 v generic_diode\nR1 p 0 10\n.tran 10u 8m 0 20u";
    let t = bldc("", two);
    finite(&t);
    all(&t, "i_w", |i| i.abs() <= 1e-9);
    let from = row_at(&t, 2.0 * PI / 1600.0);
    let torque = &col(&t, "torque_el")[from..];
    let mean = mean(&t, "s(x1.torque_el)", 2.0 * PI / 1600.0);
    assert!(mean < -0.01, "{mean}");
    assert!(most(torque) - least(torque) > 0.2 * mean.abs());
}

#[test]
fn gen017_c12_unknown_shape() {
    let body = "X1 u v w generic_motor_bldc_3ph emf_shape=square\n.tran 10u 1m";
    let text = "error[E0210]: parameter 'emf_shape' of part 'generic_motor_bldc_3ph': invalid \
                value 'square': expected one of sine, trapezoid";
    refused(body, 2, text);
}

#[test]
fn gen017_c33_all_phases_open() {
    let t = bldc("", ".tran 10u 8m 0 20u");
    all(&t, "p_el", |p| p.abs() <= 1e-9);
    close(last(&t, "p_shaft"), last(&t, "p_loss_fric"), 0.005);
    for s in ["i_u", "i_v", "i_w"] {
        all(&t, s, |i| i.abs() <= 1e-9);
    }
}

// Vehicle with hub motor

#[test]
fn gen017_c13_steady_speed_at_half_throttle() {
    let t = hub(
        "v_init_kmh=12",
        ".stim X1 throttle constant 0.5\n.tran 0.1 120",
    );
    close(
        last(&t, "speed_kmh"),
        want("/hub/throttle_half/speed_kmh"),
        0.01,
    );
    close(
        last(&t, "i_motor"),
        want("/hub/throttle_half/i_motor"),
        0.01,
    );
}

/// Speed of the coasting vehicle at the points of the reference.
fn coasts(t: &Table, tolerance: f64) {
    let v = reference("generator");
    let points = v.pointer("/hub/coast_20/points").expect("points");
    let points = points.as_array().expect("array");
    assert_eq!(points.len(), 5);
    for p in points {
        let (time, speed) = (value(p, "/t"), value(p, "/speed_kmh"));
        close(t.at("s(x1.speed_kmh)", time), speed, tolerance);
    }
    // It stops on the way and stays there.
    let stop = value(&v, "/hub/coast_20/stop");
    let from = row_at(t, stop * (1.0 + tolerance));
    assert!(t.col("time")[from] < 60.0);
    assert!(col(t, "speed_kmh")[from..].iter().all(|s| s.abs() <= 1e-6));
}

#[test]
fn gen017_c14_coast_down() {
    let t = hub("v_init_kmh=20", ".tran 0.1 60");
    coasts(&t, 0.01);
    all(&t, "i_motor", |i| i.abs() <= 1e-9);
    assert!(open_energy(&t, 0.0) <= 0.001);
}

#[test]
fn gen017_c15_regenerative_braking_charges_the_battery() {
    let t = table(&hub_at(
        &format!("{BATTERY} capacity_ah=4"),
        "v_init_kmh=20",
        ".stim X1 brake constant 1\n.tran 10m 1",
    ));
    finite(&t);
    let from = row_at(&t, 0.01);
    for (signal, ok) in [
        ("regen_active", (|v| v == 1.0) as fn(f64) -> bool),
        ("i_bus", |v| (-8.001..-0.1).contains(&v)),
        ("p_regen", |v| v > 0.0),
    ] {
        assert!(col(&t, signal)[from..].iter().all(|v| ok(*v)), "{signal}");
    }
    let soc = t.col("s(xb.soc)");
    assert!(soc[soc.len() - 1] > soc[0]);
    // The energy of the terminal is the energy that the part counts.
    let fed = integral(&t, 0, |k| col(&t, "p_regen")[k]) / 3600.0;
    close(last(&t, "e_regen_wh"), fed, 1e-3);
}

/// Time at which the speed falls below 5 km/h, between two rows.
fn five_km_h(t: &Table) -> f64 {
    let (time, v) = (t.col("time"), col(t, "speed_kmh"));
    let k = v.iter().position(|v| *v < 5.0).expect("5 km/h");
    time[k - 1] + (time[k] - time[k - 1]) * (v[k - 1] - 5.0) / (v[k - 1] - v[k])
}

#[test]
fn gen017_c16_energy_of_a_braking() {
    let body = |tran: &str| {
        hub_at(
            &format!("{BATTERY} capacity_ah=4"),
            "v_init_kmh=20",
            &format!(".stim X1 brake constant 1\n.tran 5m {tran}"),
        )
    };
    let end = five_km_h(&table(&body("2")));
    let t = table(&body(&end.to_string()));
    close(last(&t, "speed_kmh"), 5.0, 1e-3);
    assert!(open_energy(&t, 0.0) <= 0.02);
}

/// The whole braking at a stiff bus against the reference.
#[test]
fn braking_follows_the_reference() {
    let run = |end: f64| {
        let lines = format!(".stim X1 brake constant 1\n.tran 5m {end}");
        hub("v_init_kmh=20", &lines)
    };
    let at = |k: &str| want(&format!("/hub/brake_20/{k}"));
    let end = five_km_h(&run(2.0));
    close(end, at("time"), 0.002);
    let t = run(end);
    let sum = |s: &str| integral(&t, 0, |k| col(&t, s)[k]);
    close(col(&t, "i_motor")[0], at("i_motor_start"), 0.002);
    close(-sum("p_bus"), at("e_regen_j"), 0.01);
    close(sum("p_loss_cu"), at("e_cu_j"), 0.01);
    close(sum("p_loss_conv"), at("e_conv_j"), 0.01);
    close(sum("p_brake_mech"), at("e_brake_mech_j"), 0.01);
}

#[test]
fn gen017_c17_full_battery_takes_nothing() {
    let t = table(&hub_at(
        "Xb b 0 generic_battery_li_nmc cells_series=10 capacity_ah=4 soc_init=0.9",
        "v_init_kmh=20 v_bus_regen_max=38",
        ".stim X1 brake constant 1\n.tran 10m 1",
    ));
    assert!(least(t.col("v(b)")) > 38.0);
    all(&t, "p_regen", |p| p.abs() <= 1e-9);
    let from = row_at(&t, 0.01);
    assert!(col(&t, "regen_limited")[from..].iter().all(|v| *v == 1.0));
    // The mechanical brake gives the whole force: a_brake_max * vehicle_mass.
    close(last(&t, "f_brake_mech"), 250.0, 1e-6);
    all(&t, "torque_motor", |m| m.abs() <= 1e-9);
}

#[test]
fn gen017_c18_without_regeneration() {
    let t = hub(
        "v_init_kmh=20 -regeneration",
        ".stim X1 throttle steps 0:0 1:0.2 2:0\n.stim X1 brake steps 0:0 2:1\n.tran 10m 3",
    );
    all(&t, "p_regen", |p| p == 0.0);
    all(&t, "i_bus", |i| i >= 0.0);
    all(&t, "regen_active", |v| v == 0.0);
    close(col(&t, "f_brake_mech")[row_at(&t, 2.1)], 250.0, 1e-6);
}

#[test]
fn gen017_c19_brake_wins_against_the_throttle() {
    let t = hub(
        "v_init_kmh=20",
        ".stim X1 throttle constant 0.5\n.stim X1 brake constant 1\n.tran 10m 1",
    );
    let from = row_at(&t, 0.01);
    assert!(col(&t, "regen_active")[from..].iter().all(|v| *v == 1.0));
    all(&t, "torque_motor", |m| m <= 0.0);
    let v = col(&t, "speed_kmh");
    assert!(v.windows(2).all(|w| w[1] <= w[0]) && last(&t, "speed_kmh") < 12.0);
}

#[test]
fn gen017_c20_c21_c22_charging_limits() {
    let braking = |capacity: f64, settings: &str| {
        table(&hub_at(
            &format!("{BATTERY} capacity_ah={capacity}"),
            &format!("v_init_kmh=25 {settings}"),
            ".stim X1 brake constant 1\n.tran 10m 2",
        ))
    };
    let t = braking(4.0, "");
    let lowest = least(col(&t, "i_bus"));
    // The voltage of the battery rises into the range of v_regen_taper.
    assert!((-8.001..-1.0).contains(&lowest), "{lowest}");
    assert!(col(&t, "p_brake_mech")[row_at(&t, 0.01)] > 0.0);
    // A stiff bus takes the whole 8 A.
    let stiff = hub("v_init_kmh=25", ".stim X1 brake constant 1\n.tran 10m 1");
    let lowest = least(col(&stiff, "i_bus"));
    assert!((-8.001..-7.99).contains(&lowest), "{lowest}");
    // 0.5 Ah: the battery allows 1 C = 0.5 A and gets 8 A.
    let t = braking(0.5, "i_bus_charge_max=8");
    assert_eq!(most(t.col("s(xb.charge_violation)")), 1.0);
    let t = braking(0.5, "i_bus_charge_max=0.4");
    assert_eq!(most(t.col("s(xb.charge_violation)")), 0.0);
    assert!(least(col(&t, "i_bus")) < -0.39);
}

const CRUISE: &str = ".stim X1 speed_ref_kmh profile urban_scooter_drive\n.tran 0.1 600";
/// Columns of requirement R5.
const HUB_SIGNALS: [&str; 22] = [
    "speed_kmh",
    "speed_ms",
    "rpm",
    "distance_m",
    "torque_motor",
    "i_motor",
    "v_motor",
    "v_emf",
    "i_bus",
    "p_bus",
    "p_mech_wheel",
    "p_loss_cu",
    "p_loss_conv",
    "p_regen",
    "p_brake_mech",
    "p_roll",
    "p_drag",
    "e_regen_wh",
    "e_used_wh",
    "kinetic_energy_j",
    "regen_active",
    "regen_limited",
];

mod speed_slow {
    use super::*;

    #[test]
    fn gen017_c23_c25_drive_cycle() {
        let t = table(&hub_at(
            &format!("{BATTERY} capacity_ah=4"),
            "+cruise",
            CRUISE,
        ));
        finite(&t);
        for s in HUB_SIGNALS {
            assert_eq!(col(&t, s).len(), t.col("time").len(), "{s}");
        }
        let (v, r) = (col(&t, "speed_kmh"), col(&t, "speed_ref_kmh"));
        let rms = (integral(&t, 0, |k| (v[k] - r[k]) * (v[k] - r[k])) / 600.0).sqrt();
        assert!(rms <= 1.5, "{rms} km/h");
        assert!(most(r) > 15.0 && last(&t, "e_regen_wh") > 0.1);
        assert!(open_energy(&t, 0.0) <= 0.02);
    }
}

#[test]
fn gen017_c24_cruise_at_its_limits() {
    let t = hub(
        "+cruise i_motor_max=20",
        ".stim X1 speed_ref_kmh constant 60\n.tran 0.1 60",
    );
    all(&t, "speed_kmh", |v| v < 60.0);
    all(&t, "i_motor", |i| i <= 20.001);
    // Without the feature the reference speed has no effect.
    let t = hub("", ".stim X1 speed_ref_kmh constant 60\n.tran 0.1 5");
    all(&t, "speed_kmh", |v| v == 0.0);
}

#[test]
fn gen017_c26_unknown_signal() {
    let body = "X1 b 0 generic_motor_hub_bldc\nV1 b 0 36\n.tran 0.1 1\n.save s(X1.nothing)";
    let r = run(body);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err.contains("t.cir:5:") && r.err.contains(".save: expected v(net) or i(name)"),
        "{}",
        r.err
    );
}

#[test]
fn gen017_c27_c28_impossible_vehicle() {
    for (name, unit) in [("wheel_diameter", "m"), ("vehicle_mass", "kg")] {
        let body = format!("X1 b 0 generic_motor_hub_bldc {name}=0\n.tran 0.1 1");
        let r = run(&body);
        assert_eq!(r.code, 1, "{unit}: {}", r.err);
        assert!(
            r.err.contains("t.cir:2:") && r.err.contains("error[E0202]") && r.err.contains(name),
            "{}",
            r.err
        );
    }
}

#[test]
fn gen017_c29_bus_open_or_too_low() {
    for bus in ["", "V1 b 0 0.9"] {
        let lines = ".stim X1 throttle constant 0.5\n.tran 0.1 60";
        let t = table(&hub_at(bus, "v_init_kmh=20", lines));
        finite(&t);
        all(&t, "i_bus", |i| i.abs() <= 1e-6);
        coasts(&t, 0.02);
    }
}

#[test]
fn gen017_c30_c31_slope_and_wheels() {
    let speed = |settings: &str, lines: &str| {
        let lines = format!("{lines}\n.tran 0.1 120");
        last(&hub(settings, &lines), "speed_kmh")
    };
    let v = speed(
        "",
        ".stim X1 throttle constant 0.3\n.stim X1 grade constant 5",
    );
    close(v, want("/hub/grade_5/speed_kmh"), 0.01);
    let half = ".stim X1 throttle constant 0.5";
    let (large, small) = (
        speed("wheel_diameter=0.4", half),
        speed("wheel_diameter=0.25", half),
    );
    close(large, want("/hub/wheel_040/speed_kmh"), 0.01);
    close(small, want("/hub/throttle_half/speed_kmh"), 0.01);
    close(large / small, 1.53, 0.02);
}

/// The energy closure must see a part that counts its copper loss twice.
#[test]
fn gen017_c32_closure_detects_a_wrong_loss() {
    let copy = Copy::new(
        HUB_FILE,
        "expr = \"r_motor * i_motor^2\"",
        "expr = \"2 * r_motor * i_motor^2\"",
    );
    let body = hub_at(
        &format!("{BATTERY} capacity_ah=4"),
        "v_init_kmh=20",
        ".stim X1 brake constant 1\n.tran 5m 1.57",
    );
    assert!(open_energy(&table(&body), 0.0) <= 0.02);
    let wrong = open_energy(&copy.table(&body), 0.0);
    assert!(wrong > 0.02, "{wrong}");
}

#[test]
fn gen017_c34_standstill() {
    let t = hub("", ".tran 0.1 60");
    all(&t, "speed_ms", |v| v.abs() <= 1e-9);
    let t = hub("", ".stim X1 grade constant 10\n.tran 0.1 10");
    assert!(last(&t, "speed_ms") < -0.1);
    // The brake holds the vehicle on the same slope.
    let t = hub(
        "",
        ".stim X1 grade constant 10\n.stim X1 brake constant 1\n.tran 0.1 10",
    );
    all(&t, "speed_ms", |v| v.abs() <= 1e-9);
}

/// Throttle through 0 into the other direction, with a slope and a real battery.
#[test]
fn driving_backwards() {
    let t = table(&hub_at(
        &format!("{BATTERY} capacity_ah=4"),
        "",
        ".stim X1 throttle ramp 0.8 -0.3 5 25\n.tran 0.1 40",
    ));
    finite(&t);
    assert!(most(col(&t, "speed_kmh")) > 15.0 && last(&t, "speed_kmh") < -5.0);
    all(&t, "i_motor", |i| i.abs() <= 20.01);
    assert!(open_energy(&t, 0.0) <= 0.001);
}

/// Dead zone of the levers.
#[test]
fn released_levers() {
    let speed = |throttle: f64| {
        let lines = format!(".stim X1 throttle constant {throttle}\n.tran 0.1 5");
        last(&hub("c_rr=0 v_init_kmh=0", &lines), "i_ref")
    };
    assert_eq!(speed(0.0004), 0.0);
    assert!(speed(0.002) > 0.0);
}

/// Expressions read an enum as the place of its word (library/SPEC.md, section 7).
#[test]
fn enum_in_an_expression() {
    let shape = |s: &str| most(col(&bldc(s, ".tran 10u 4m 0 10u"), "e_u"));
    close(shape(""), shape("emf_shape=sine"), 1e-12);
    let half = |s: &str| {
        let t = bldc(s, ".tran 5u 1m 0 5u");
        t.at("s(x1.e_u)", 60.0 / 180.0 * PI / 1600.0)
    };
    close(half("emf_shape=sine"), 20.0 * 0.75_f64.sqrt(), 0.01);
    close(half("emf_shape=trapezoid"), 20.0, 0.005);
}

/// The rules of the runs at the limits find a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let body = loaded_bldc("inertia=1e-5", ".stim X1 shaft_torque constant 0.1");
    let c = PartFile::read(BLDC_FILE).case(&body);
    bldc_rules(&c, &table(&body)).expect("the shipped part");
    let old = "expr = \"k_e * (shape_u * i_u";
    let t = broken(
        BLDC_FILE,
        old,
        "expr = \"0.98 * k_e * (shape_u * i_u",
        &body,
    );
    detected(bldc_rules(&c, &t), "energy of the machine");
    let lines = format!(
        ".stim X1 throttle constant 0.6\n{}\n.tran 0.1 2",
        probes(&["bus_p", "bus_n"])
    );
    let body = hub_at("V1 b 0 36", "v_init_kmh=5", &lines);
    let c = PartFile::read(HUB_FILE).case(&body);
    hub_rules(&c, &table(&body)).expect("the shipped part");
    let old = "expr = \"p_motor > 0 ? p_motor / eta_conv";
    let t = broken(
        HUB_FILE,
        old,
        "expr = \"p_motor > 0 ? p_motor / (1.01 * eta_conv)",
        &body,
    );
    detected(hub_rules(&c, &t), "energy of the vehicle");
}

fn loaded_bldc(set: &str, stim: &str) -> String {
    let probes = probes(&["u", "v", "w"]);
    format!(
        "Ru u 0 5\nRv v 0 5\nRw w 0 5\nX1 u v w generic_motor_bldc_3ph {set}\n{stim}\n{probes}\n\
         .tran 10u 2m"
    )
}

/// The energy into the terminals and the shaft is the heat of windings, cores and friction, the
/// work on the load, and the energy of the windings and of the rotor. The star point is tied to
/// ground with 10 GOhm.
fn bldc_rules(c: &Case, t: &Table) -> Checked {
    let star = inner(t, "star").iter().fold(0.0f64, |a, v| a.max(v.abs()));
    kcl(t, &["u", "v", "w"], 1e-6, OPEN + star / 9e9)?;
    let electric = power_in(t, &[("u", "u"), ("v", "v"), ("w", "w")]);
    let (w, load, shaft) = (
        col(t, "speed"),
        col(t, "load_torque"),
        col(t, "torque_shaft"),
    );
    let sum = |k: usize, f: &dyn Fn(&str, usize) -> f64| {
        ["u", "v", "w"].iter().map(|p| f(p, k)).sum::<f64>()
    };
    let coil = |p: &str, k: usize| square(t.col(&format!("i(x1.l{p})"))[k]);
    let heat = |p: &str, k: usize| {
        let core = inner(t, &format!("{p}1"))[k] - inner(t, &format!("{p}2"))[k];
        c.value("r_phase") * square(into(t, p)[k]) + square(core) / c.value("r_core")
    };
    let flow = Flow {
        taken: &|k| electric[k] + shaft[k] * w[k],
        given: &|k| {
            sum(k, &heat) + (c.value("friction") * w[k] + c.value("t_load") + load[k]) * w[k]
        },
        stored: &|k| 0.5 * (c.value("l_phase") * sum(k, &coil) + c.value("inertia") * square(w[k])),
    };
    energy("energy of the machine", t, &flow, 1e-3, 1e-12)
}

/// The energy from the bus is the heat of converter, winding and capacitor, the work against
/// rolling, air, brake and slope, and the energy of capacitor, winding and vehicle.
#[allow(clippy::disallowed_methods)] // std maths only for independent reference values
fn hub_rules(c: &Case, t: &Table) -> Checked {
    // The solver leaves up to 30 uA open at the bus of 36 V.
    kcl(t, &["bus_p", "bus_n"], 1e-4, 5e-5)?;
    let (electric, bus) = (power_in(t, &[("bus_p", "b")]), t.col("v(b)"));
    let (i, wanted, speed) = (col(t, "i_motor"), col(t, "i_ref"), col(t, "speed_ms"));
    let (brake, grade, cap) = (col(t, "p_brake_mech"), col(t, "grade"), inner(t, "cap"));
    let on = col(t, "bus_on");
    let weight = c.value("vehicle_mass") * 9.80665;
    let emf = |k: usize| c.value("k_e") * 2.0 * speed[k] / c.value("wheel_diameter");
    let converter = |k: usize| {
        let motor = (emf(k) + c.value("r_motor") * wanted[k]) * i[k];
        let eta = c.value("eta_conv");
        let rest = if on[k] > 0.5 {
            motor
                * if motor > 0.0 {
                    1.0 / eta - 1.0
                } else {
                    eta - 1.0
                }
        } else {
            -motor
        };
        rest + on[k] * c.value("i_quiescent") * bus[k]
    };
    let flow = Flow {
        taken: &|k| electric[k],
        given: &|k| {
            let slope = grade[k] / 100.0;
            let long = (1.0 + square(slope)).sqrt();
            let air = 0.5 * c.value("air_density") * c.value("cd_a") * speed[k].abs().powi(3);
            converter(k)
                + square(bus[k] - cap[k]) / c.value("r_bus_esr")
                + square(bus[k]) * 1e-9
                + c.value("r_motor") * square(i[k])
                + weight * (c.value("c_rr") * speed[k].abs() + slope * speed[k]) / long
                + air
                + brake[k]
        },
        stored: &|k| {
            0.5 * (c.value("c_bus") * square(cap[k])
                + c.value("l_motor") * square(i[k])
                + c.value("vehicle_mass") * square(speed[k]))
        },
    };
    energy("energy of the vehicle", t, &flow, 1e-3, 1e-6)
}

mod speed_medium {
    use super::*;

    /// Every parameter has both limits, so has every drive, and the part runs at each of them.
    fn at_limits(
        file: &str,
        body: impl Fn(&str, &str) -> String,
        rules: impl Fn(&Case, &Table) -> Checked,
    ) {
        // The hub runs from a battery.
        let part = PartFile::read(file).and("sources/generic_battery_li_nmc.toml");
        for q in part.parameters().iter().chain(&part.drives()) {
            let text = q.name == "emf_shape";
            assert!(text || (q.min.is_some() && q.max.is_some()), "{}", q.name);
        }
        assert!(part.checked_at_every_limit(body, rules) > 10);
    }

    #[test]
    fn dc_at_every_limit() {
        for (circuit, input) in [("R1 a 0 4", ""), ("V1 a 0 12", "+speed_input")] {
            let body = |set: &str, stim: &str| {
                let probes = probes(&["a", "b"]);
                format!(
                    "{circuit}\nX1 a 0 generic_motor_dc {input} {set}\n{stim}\n{probes}\n.tran 1m 20m uic"
                )
            };
            at_limits("loads/generic_motor_dc.toml", body, dc_motor_rules);
        }
    }

    #[test]
    fn bldc_at_every_limit() {
        let body = |set: &str, stim: &str| {
            let stim = if stim.is_empty() {
                ".stim X1 shaft_torque constant 0.1"
            } else {
                stim
            };
            loaded_bldc(set, stim)
        };
        at_limits(BLDC_FILE, body, bldc_rules);
    }

    #[test]
    fn hub_at_every_limit() {
        let body = |set: &str, stim: &str| {
            let levers = if stim.is_empty() {
                ".stim X1 throttle steps 0:0.6 2:0\n.stim X1 brake steps 0:0 3:1"
            } else {
                stim
            };
            let bus = format!("{BATTERY} capacity_ah=4");
            // One setting of v_init_kmh only.
            let start = if set.contains("v_init_kmh") {
                ""
            } else {
                "v_init_kmh=5 "
            };
            hub_at(
                &bus,
                &format!("{start}{set}"),
                &format!("{levers}\n{}\n.tran 0.1 6", probes(&["bus_p", "bus_n"])),
            )
        };
        at_limits(HUB_FILE, body, hub_rules);
    }
}
