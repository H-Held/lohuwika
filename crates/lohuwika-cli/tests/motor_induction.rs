// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Induction motors of the part library (LoHuWiKa#231): `mot231_cNN` is check CNN of the ticket.
//! The reference values come from `data/motor_induction/reference.py`, which does not use the
//! simulator.

use crate::balance;
use crate::part_file;
use crate::support;

use balance::{broken, detected, energy, into, kcl, power_in, probes, square, Checked, Flow};
use lohuwika_libformat::diag::Diagnostics;
use lohuwika_libformat::part::check_part_file;
use part_file::{close, finite, reference, refused, signal as col, table, value, Case, PartFile};
use serde_json::Value;
use support::{cli, Table, ROOT};

const THREE: &str = "loads/generic_motor_ac_3ph.toml";
const ONE: &str = "loads/generic_motor_ac_1ph.toml";
/// Signals of R10, then the additions.
const SIGNALS: [&str; 27] = [
    "speed",
    "rpm",
    "slip",
    "angle",
    "torque_el",
    "torque_load",
    "psi_sa",
    "psi_sb",
    "psi_ra",
    "psi_rb",
    "p_el",
    "p_mech",
    "p_loss_cu_s",
    "p_loss_cu_r",
    "p_loss_fric",
    "efficiency",
    "i_sa",
    "i_sb",
    "i_ra",
    "i_rb",
    // Only one of the parts has the rest.
    "i_u",
    "i_v",
    "i_w",
    "i_main",
    "i_aux",
    "p_el_main",
    "p_el_aux",
];

fn number(at: &str) -> f64 {
    value(&reference("motor_induction"), at)
}

fn signal(name: &str) -> String {
    format!("s(x1.{name})")
}

fn last(t: &Table, name: &str) -> f64 {
    *t.col(&signal(name)).last().expect("row")
}

/// Mean, smallest and largest value of a signal over the rows from `from` s on.
fn range(t: &Table, name: &str, from: f64) -> (f64, f64, f64) {
    let (time, y) = (t.col("time"), t.col(&signal(name)));
    let first = time.iter().position(|t| *t >= from).expect("row");
    let (mut area, mut low, mut high) = (0.0, y[first], y[first]);
    for k in first + 1..time.len() {
        area += (time[k] - time[k - 1]) * (y[k] + y[k - 1]) / 2.0;
        low = y[k].min(low);
        high = y[k].max(high);
    }
    (area / (time[time.len() - 1] - time[first]), low, high)
}

/// Three phases of `line` V between them, order u, v, w.
fn mains(line: f64) -> String {
    let peak = line * (2.0f64 / 3.0).sqrt();
    let source = |n: &str, phase: i32| format!("V{n} {n} 0 SIN(0 {peak} 50 0 0 {phase})\n");
    source("u", 0) + &source("v", -120) + &source("w", 120)
}

/// Settings of the part for the motor at `at` of the reference.
fn settings(at: &str) -> String {
    let v = reference("motor_induction");
    let motor = v.pointer(at).and_then(Value::as_object).expect("motor");
    motor.iter().map(|(k, v)| format!("{k}={v} ")).collect()
}

/// The test machine of R11 at `supply`; `more` = further settings and lines.
fn machine(supply: &str, more: &str) -> Table {
    let motor = settings("/motor3");
    table(&format!(
        "{supply}X1 u v w generic_motor_ac_3ph {motor} {more}"
    ))
}

/// The single-phase motor at 230 V; its auxiliary winding is reversed behind the capacitor.
fn with_capacitor(more: &str) -> Table {
    let peak = number("/run1/volts") * 2.0f64.sqrt();
    let farad = number("/run1/capacitor");
    table(&format!(
        "V1 a 0 SIN(0 {peak} 50)\nC1 a c {farad}\nX1 a 0 0 c generic_motor_ac_1ph {more}"
    ))
}

/// Every key of the points at `at` but the time, within 0.2 % of its largest value.
fn follows(t: &Table, at: &str, count: usize) {
    let v = reference("motor_induction");
    let points = v.pointer(at).and_then(Value::as_array).expect("points");
    assert_eq!(points.len(), count);
    let keys = points[0].as_object().expect("point").keys();
    for key in keys.filter(|k| *k != "t") {
        let of = |p: &Value| value(p, &format!("/{key}"));
        let largest = points.iter().fold(0.0, |m: f64, p| m.max(of(p).abs()));
        for p in points {
            let (time, want) = (value(p, "/t"), of(p));
            let got = t.at(&signal(key), time);
            let ok = (got - want).abs() <= 2e-3 * largest;
            assert!(ok, "{key} at {time}: {got}, not {want}");
        }
    }
}

#[test]
fn mot231_c01_parts_are_valid_and_name_their_source() {
    for part in [THREE, ONE] {
        let mut diags = Diagnostics::default();
        let path = format!("{ROOT}/library/parts/{part}");
        check_part_file(&path, part, &mut diags);
        assert!(diags.items().is_empty(), "{:?}", diags.items());
        let text = std::fs::read_to_string(&path).expect("part");
        for line in [
            "license = \"CC-BY-4.0\"",
            "quality = \"draft\"",
            "kind = \"textbook\"",
        ] {
            assert!(text.lines().any(|l| l == line), "{line}");
        }
        assert!(text.contains("\nNot modelled: "));
    }
}

#[test]
fn mot231_c07_every_signal_is_a_column() {
    let three = machine(&mains(400.0), "+delta\n.tran 0.1m 0.1 uic");
    let one = with_capacitor("\n.tran 0.1m 0.1 uic");
    for (t, part, own) in [(&three, THREE, 20..23), (&one, ONE, 23..27)] {
        finite(t);
        let columns = PartFile::read(part).columns();
        let signals = SIGNALS[..20].iter().chain(&SIGNALS[own]);
        let mut count = 0;
        for s in signals {
            assert!(t.names.contains(&signal(s)), "{s}");
            assert!(columns.iter().any(|c| c == s), "{s}");
            count += 1;
        }
        assert_eq!(columns.len(), count + 1, "and the drive");
        close(last(t, "rpm"), last(t, "speed") * 9.549_296_585_5, 1e-9);
    }
    let sum = last(&one, "p_el_main") + last(&one, "p_el_aux");
    close(sum, last(&one, "p_el"), 1e-9);
}

#[test]
fn mot231_c20_load_above_the_breakdown_torque() {
    let run = |factor: f64| {
        let load = factor * number("/breakdown/torque");
        let stim = format!(".stim X1 load_torque steps 0:0 0.3:{load}");
        machine(&mains(400.0), &format!("\n{stim}\n.tran 0.1m 0.8 uic"))
    };
    let t = run(1.3);
    finite(&t);
    assert!(t.at(&signal("speed"), 0.3) > 0.99 * number("/sync3"));
    assert!(last(&t, "speed") < 0.1 * number("/sync3"));
    // The load is active, so it turns the stalled motor backwards.
    assert!(last(&t, "slip") > 1.0 && last(&t, "efficiency").is_finite());
    // Just below the breakdown torque the motor goes on.
    assert!(last(&run(0.9), "speed") > 0.8 * number("/sync3"));
}

#[test]
fn mot231_c22_one_phase_open() {
    // Two phases run a motor that turns already.
    let peak = 400.0 * (2.0f64 / 3.0).sqrt();
    let supply = format!(
        "Vu u 0 SIN(0 {peak} 50 0 0 0)\nVv v 0 SIN(0 {peak} 50 0 0 -120)\nRopen w 0 1e15\n"
    );
    let t = machine(
        &supply,
        "t_load=10\n.ic v(x1.omega)=150\n.tran 0.1m 0.6 uic",
    );
    finite(&t);
    let (_, low, high) = range(&t, "i_w", 0.0);
    assert!(low.abs().max(high.abs()) <= 1e-9, "{low} {high}");
    let (mean, low, high) = range(&t, "torque_el", 0.5);
    close(mean, 10.0, 0.05);
    assert!(high - low > 0.2 * mean, "{low} to {high}");
    assert!(last(&t, "speed") > 0.9 * number("/sync3"));
}

#[test]
fn mot231_c26_main_winding_alone_does_not_start() {
    let peak = number("/run1/volts") * 2.0f64.sqrt();
    let run = |open: &str| {
        table(&format!(
            "V1 a 0 SIN(0 {peak} 50)\n{open}\nX1 a 0 0 c generic_motor_ac_1ph inertia=1e3\n\
             .tran 0.1m 1 uic"
        ))
    };
    let (mean, ..) = range(&run("R1 c 0 1e12"), "torque_el", 0.0);
    assert!(mean.abs() < 0.01 * number("/run1/load"), "{mean}");
    // The same motor with its capacitor has a starting torque.
    let (mean, ..) = range(&run("C1 a c 20u"), "torque_el", 0.0);
    assert!(mean > number("/run1/load"), "{mean}");
}

#[test]
fn mot231_c27_turns_ratio_of_zero() {
    refused(
        "V1 a 0 1\nX1 a 0 0 0 generic_motor_ac_1ph turns_ratio=0\n.op",
        3,
        "error[E0202]: parameter 'turns_ratio' = 0 outside [0.1, 5]",
    );
}

#[test]
fn mot231_c32_reference_tests_of_the_parts() {
    let library = format!("{ROOT}/library");
    for (part, names) in [
        (
            "generic_motor_ac_3ph",
            &[
                "direct_voltage_in_star",
                "direct_voltage_in_delta",
                "start_in_star",
            ][..],
        ),
        (
            "generic_motor_ac_1ph",
            &["direct_voltage", "start_with_two_phases"][..],
        ),
    ] {
        let r = cli(&["library-test", &library, "--part", part]);
        assert_eq!(r.code, 0, "{}", r.out);
        for name in names {
            let line = format!("PASS {part} {name}");
            assert!(r.out.lines().any(|l| l == line), "{}", r.out);
        }
    }
}

#[test]
fn mot231_c35_locked_rotor() {
    let motor = settings("/motor3").replace("inertia=0.02", "inertia=1e6");
    let supply = mains(400.0);
    let t = table(&format!(
        "{supply}X1 u v w generic_motor_ac_3ph {motor}\n.tran 20u 20m uic"
    ));
    finite(&t);
    // The first row of a run with `uic` is the start from 0 V, where every signal is 0.
    let slip = t.col("s(x1.slip)");
    assert_eq!((t.col("time")[0], slip[0]), (0.0, 0.0));
    // With 1e3 kg*m^2 the starting torque of 64 N*m gives a slip of 1 - 8e-6 after 20 ms, by the
    // equation of motion alone.
    assert!(slip[1..].iter().all(|s| (s - 1.0).abs() <= 1e-6));
    assert!(t.col("s(x1.torque_el)").iter().any(|v| *v > 50.0));
    assert!(t.col("s(x1.efficiency)").iter().all(|e| *e == 0.0));
}

#[test]
fn reverse_rotation() {
    // Two phases changed over, the load turned with the motor.
    let supply = mains(400.0).replace("-120)", "1)").replace("120)", "-120)");
    let supply = supply.replace(" 1)", " 120)");
    let t = machine(&supply, "t_load=-40\n.tran 0.1m 0.6 uic");
    finite(&t);
    let sync = number("/sync3");
    assert!(last(&t, "speed") < -0.95 * sync && last(&t, "angle") < 0.0);
    assert!(last(&t, "p_mech") > 0.0 && last(&t, "p_el") > last(&t, "p_mech"));
    close(last(&t, "slip"), 2.0, 0.03);
}

#[test]
fn three_phase_transient_against_an_own_integration() {
    let stim = format!(
        ".stim X1 load_torque ramp 0 {} {} {}",
        number("/run3/load"),
        number("/run3/load_from"),
        number("/run3/load_to")
    );
    let t = machine(&mains(400.0), &format!("\n{stim}\n.tran 0.1m 0.6 uic"));
    follows(&t, "/transient3", 9);
}

#[test]
fn single_phase_transient_against_an_own_integration() {
    let t = with_capacitor("t_load=0.5\n.tran 0.1m 0.6 uic");
    follows(&t, "/transient1", 7);
}

/// Steady state of the test machine against the equivalent circuit at `at`.
fn steady(t: &Table, at: &str, from: f64) {
    let of = |key: &str| number(&format!("{at}/{key}"));
    close(range(t, "torque_el", from).0, of("torque_el"), 0.005);
    close(range(t, "speed", from).0, of("speed"), 0.001);
    for p in ["p_el", "p_mech", "p_loss_cu_s", "p_loss_cu_r"] {
        close(range(t, p, from).0, of(p), 0.01);
    }
}

fn balance(t: &Table, from: f64) -> f64 {
    let of = |s: &str| range(t, s, from).0;
    let sum = of("p_loss_cu_s") + of("p_loss_cu_r") + of("p_loss_fric") + of("p_mech");
    (of("p_el") - sum).abs() / of("p_el")
}

#[test]
fn mot231_c18_c23_steady_state_and_power_balance() {
    let load = number("/t004/load");
    let t = machine(&mains(400.0), &format!("t_load={load}\n.tran 0.1m 3 uic"));
    let (slip, ..) = range(&t, "slip", 2.98);
    assert!((0.038..=0.042).contains(&slip), "{slip}");
    steady(&t, "/t004", 2.98);
    let (_, low, high) = range(&t, "i_u", 2.98);
    close((high - low) / 2.0, number("/t004/i_peak"), 0.01);
    assert!(balance(&t, 2.98) <= 0.01, "{}", balance(&t, 2.98));
    // A balance without the loss of the rotor would not close.
    let (rotor, ..) = range(&t, "p_loss_cu_r", 2.98);
    assert!(rotor > 0.03 * range(&t, "p_el", 2.98).0);
}

#[test]
fn mot231_c21_delta_at_a_lower_voltage() {
    // The same slip in both runs: the load follows the torque of the lower voltage.
    let run = |line: f64, load: f64, feature: &str| {
        machine(
            &mains(line),
            &format!("t_load={load} {feature}\n.tran 0.1m 1.5 uic"),
        )
    };
    let load = number("/t004/load");
    let star = run(400.0, load, "");
    let delta = run(230.0, load, "+delta");
    let torque = |t: &Table| range(t, "torque_el", 1.48).0;
    close(torque(&delta), torque(&star), 0.01);
    let peak = |t: &Table| {
        let (_, low, high) = range(t, "i_u", 1.48);
        (high - low) / 2.0
    };
    close(peak(&delta), 3.0f64.sqrt() * peak(&star), 0.01);
    assert!(balance(&delta, 1.48) <= 0.01);
}

/// 230 V in star give a third of the breakdown torque, 39 N*m: the motor stalls.
#[test]
fn without_delta_the_lower_voltage_is_too_low() {
    let load = number("/t004/load");
    assert!(load > number("/breakdown/torque") * (230.0 * 230.0) / (400.0 * 400.0));
    let t = machine(&mains(230.0), &format!("t_load={load}\n.tran 0.1m 0.5 uic"));
    assert!(last(&t, "speed") < 0.0);
}

#[test]
fn mot231_c24_symmetrical_two_phase_motor() {
    let peak = 400.0 * (2.0f64 / 3.0).sqrt();
    let motor = settings("/motor3");
    let (r, l) = (number("/motor3/r_s"), number("/motor3/l_ls"));
    let load = number("/two_phase/load");
    let t = table(&format!(
        "V1 a 0 SIN(0 {peak} 50)\nV2 b 0 SIN(0 {peak} 50 0 0 -90)\n\
         X1 a 0 b 0 generic_motor_ac_1ph {motor} r_aux={r} l_aux={l} turns_ratio=1 \
         t_load={load}\n.options reltol=1e-4\n.tran 0.1m 2 uic"
    ));
    steady(&t, "/two_phase", 1.98);
    let (mean, low, high) = range(&t, "torque_el", 1.98);
    assert!(high - low < 0.01 * mean, "{low} to {high}");
    assert!(balance(&t, 1.98) <= 0.01);
}

#[test]
fn mot231_c25_capacitor_motor() {
    let load = number("/run1/load");
    let t = with_capacitor(&format!("t_load={load}\n.tran 0.1m 1.52 uic"));
    let (mean, low, high) = range(&t, "torque_el", 1.5);
    assert!(mean > 0.0 && high - low > 0.05 * mean, "{low} to {high}");
    assert!(last(&t, "speed") > 0.9 * number("/sync1"));
    let of = |key: &str| number(&format!("/steady1/{key}"));
    close(mean, of("torque_mean"), 0.02);
    close(low, of("torque_min"), 0.01);
    close(high, of("torque_max"), 0.01);
    close(range(&t, "speed", 1.5).0, of("speed"), 0.001);
    // The ripple has twice the frequency of the supply: both halves of the period agree.
    for k in 0..10 {
        let time = 1.5 + 0.001 * f64::from(k);
        let of = |t0: f64| t.at("s(x1.torque_el)", t0);
        assert!((of(time) - of(time + 0.01)).abs() < 0.02 * (high - low));
    }
    assert!(balance(&t, 1.5) <= 0.01, "{}", balance(&t, 1.5));
}

/// Energy of the rotor side, the same for both machines: the friction and the work on the load,
/// the energy of the rotor and its heat and field per squared current and flux.
struct Rotor<'a> {
    speed: &'a [f64],
    load: &'a [f64],
    current: [&'a [f64]; 2],
    flux: [&'a [f64]; 2],
}

impl<'a> Rotor<'a> {
    fn new(t: &'a Table) -> Self {
        Self {
            speed: col(t, "speed"),
            load: col(t, "load_torque"),
            current: [col(t, "i_ra"), col(t, "i_rb")],
            flux: [col(t, "psi_ra"), col(t, "psi_rb")],
        }
    }

    fn given(&self, c: &Case, phases: f64, k: usize) -> f64 {
        let torque = c.value("friction") * self.speed[k] + c.value("t_load") + self.load[k];
        let currents = square(self.current[0][k]) + square(self.current[1][k]);
        torque * self.speed[k] + phases * c.value("r_r") * currents
    }

    fn stored(&self, c: &Case, phases: f64, k: usize) -> f64 {
        let fluxes = square(self.flux[0][k]) + square(self.flux[1][k]);
        let field = phases * fluxes / (c.value("l_m") + c.value("l_lr"));
        0.5 * (c.value("inertia") * square(self.speed[k]) + field)
    }
}

/// `l_m` parallel to `l_lr`.
fn seen_from_the_stator(c: &Case) -> f64 {
    c.value("l_m") * c.value("l_lr") / (c.value("l_m") + c.value("l_lr"))
}

/// The energy into the terminals is the heat of stator, rotor and friction, the work on the
/// load, and the energy of the field and of the rotor.
fn three_phase_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["u", "v", "w"], 1e-6, 1e-9)?;
    let electric = power_in(t, &[("u", "u"), ("v", "v"), ("w", "w")]);
    let coils = ["u", "v", "w"].map(|p| t.col(&format!("i(x1.l{p})")));
    let squares = |k: usize| coils.iter().map(|i| square(i[k])).sum::<f64>();
    let (rotor, l) = (Rotor::new(t), c.value("l_ls") + seen_from_the_stator(c));
    let flow = Flow {
        taken: &|k| electric[k],
        given: &|k| c.value("r_s") * squares(k) + rotor.given(c, 1.5, k),
        stored: &|k| 0.5 * l * squares(k) + rotor.stored(c, 1.5, k),
    };
    energy("energy of the motor", t, &flow, 1e-3, 1e-9)
}

fn one_phase_rules(c: &Case, t: &Table) -> Checked {
    kcl(t, &["m1", "m2"], 1e-6, 1e-9)?;
    kcl(t, &["a1", "a2"], 1e-6, 1e-9)?;
    let electric = power_in(t, &[("m1", "a"), ("a1", "b")]);
    let (main, aux) = (into(t, "m1"), into(t, "a1"));
    let (rotor, field) = (Rotor::new(t), seen_from_the_stator(c));
    let l_main = c.value("l_ls") + field;
    let l_aux = c.value("l_aux") + square(c.value("turns_ratio")) * field;
    let flow = Flow {
        taken: &|k| electric[k],
        given: &|k| {
            let heat = c.value("r_s") * square(main[k]) + c.value("r_aux") * square(aux[k]);
            heat + rotor.given(c, 1.0, k)
        },
        stored: &|k| {
            0.5 * (l_main * square(main[k]) + l_aux * square(aux[k])) + rotor.stored(c, 1.0, k)
        },
    };
    energy("energy of the motor", t, &flow, 1e-3, 1e-9)
}

/// The rules of the runs at the limits find a wrong part.
#[test]
fn rules_detect_a_wrong_part() {
    let old = "r = \"{r_s}\" }\n\n[[model.elements]]\nname = \"Lu\"";
    let new = old.replace("r_s", "1.05 * r_s");
    let torque = "1.5 * pole_pairs * (V(f_rb)";
    let lines = format!("{}\n.tran 0.1m 20m uic", probes(&["u", "v", "w"]));
    let body = format!("{}X1 u v w generic_motor_ac_3ph\n{lines}", mains(400.0));
    let c = PartFile::read(THREE).case(&body);
    three_phase_rules(&c, &table(&body)).expect("the shipped part");
    for (old, new) in [(old, new.as_str()), (torque, "1.4 * pole_pairs * (V(f_rb)")] {
        let t = broken(THREE, old, new, &body);
        detected(three_phase_rules(&c, &t), "energy of the motor");
    }
    let lines = format!("{}\n.tran 0.1m 20m uic", probes(&["m1", "m2", "a1", "a2"]));
    let supply = "V1 a 0 SIN(0 325 50 0 0 60)\nV2 b 0 SIN(0 325 50 0 0 -30)";
    let body = format!("{supply}\nX1 a 0 b 0 generic_motor_ac_1ph\n{lines}");
    let c = PartFile::read(ONE).case(&body);
    one_phase_rules(&c, &table(&body)).expect("the shipped part");
    let old = "expr = \"turns_ratio * l_m / (l_m + l_lr)";
    let new = "expr = \"0.9 * turns_ratio * l_m / (l_m + l_lr)";
    let t = broken(ONE, old, new, &body);
    detected(one_phase_rules(&c, &t), "energy of the motor");
}

/// 2 to 11 s each on the machine of the ticket.
mod speed_medium {
    use super::*;

    #[test]
    fn mot231_c03_parameters_and_drives_at_their_limits() {
        for (file, supply, runs) in [
            (
                THREE,
                format!("{}X1 u v w generic_motor_ac_3ph", mains(400.0)),
                22,
            ),
            (
                ONE,
                "V1 a 0 SIN(0 325 50 0 0 60)\nV2 b 0 SIN(0 325 50 0 0 -30)\n\
                 X1 a 0 b 0 generic_motor_ac_1ph"
                    .to_owned(),
                28,
            ),
        ] {
            let part = PartFile::read(file);
            let (parameters, drives) = (part.parameters(), part.drives());
            for q in parameters.iter().chain(&drives) {
                assert!(q.min.is_some() && q.max.is_some(), "{}", q.name);
            }
            let more: &[&str] = if file == THREE {
                &["", "+delta"]
            } else {
                &[""]
            };
            for feature in more {
                let body = |setting: &str, stim: &str| {
                    let probes = probes(if file == THREE {
                        &["u", "v", "w"]
                    } else {
                        &["m1", "m2", "a1", "a2"]
                    });
                    format!("{supply} {setting} {feature}\n{stim}\n{probes}\n.tran 10u 1m uic")
                };
                let rules = if file == THREE {
                    three_phase_rules
                } else {
                    one_phase_rules
                };
                let count = part.checked_at_every_limit(body, rules);
                assert_eq!(count, runs);
            }
        }
    }

    #[test]
    fn mot231_c19_load_after_the_start() {
        let load = number("/t015/load");
        let stim = format!(".stim X1 load_torque steps 0:0 1:{load}");
        let t = machine(&mains(400.0), &format!("\n{stim}\n.tran 0.1m 4 uic"));
        let (slip, ..) = range(&t, "slip", 3.98);
        assert!((slip - 0.15).abs() <= 0.008, "{slip}");
        steady(&t, "/t015", 3.98);
    }
}
