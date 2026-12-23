// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#229: state machines next to the analog solution (`Circuit::state_machine`).
#![allow(clippy::unwrap_used)]

use lohuwika_core::sim::circuit::{
    Circuit, LteMethod, Machine, MachineAction, MachineEvent, MachineFn, MachineInput,
    MachineSlots, MachineState, MachineTransition, Method, Settings, SimResult, Transient,
    Waveform,
};

/// R4: time of a state change.
const EXACT: f64 = 1e-9;

fn ramp(high: f64, rise: f64) -> Waveform {
    Waveform {
        pulse: true,
        high,
        rise,
        fall: rise,
        on: 1.0,
        period: 10.0,
        ..Waveform::default()
    }
}

fn dc(high: f64) -> Waveform {
    Waveform {
        high,
        ..Waveform::default()
    }
}

/// Input that reads `net`.
fn input(net: &str, high: f64, low: f64) -> MachineInput {
    MachineInput {
        value: MachineFn::new(&[net], Box::new(|v| v[0])),
        high: MachineFn::constant(high),
        low: MachineFn::constant(low),
    }
}

fn from(state: usize, to: usize) -> MachineTransition {
    MachineTransition {
        from: Some(state),
        to,
        ..MachineTransition::default()
    }
}

fn on(state: usize, event: MachineEvent, to: usize) -> MachineTransition {
    MachineTransition {
        on: Some(event),
        ..from(state, to)
    }
}

fn after(state: usize, seconds: f64, to: usize) -> MachineTransition {
    MachineTransition {
        after: Some(MachineFn::constant(seconds)),
        ..from(state, to)
    }
}

fn set(variable: usize, value: MachineFn) -> MachineAction {
    MachineAction { variable, value }
}

/// Node `name` shows the slot `slot`.
fn show(c: &mut Circuit, name: &str, slot: &str) {
    c.behavioural_voltage(name, "0", &[slot], Box::new(|v| v[0]), None)
        .unwrap();
    c.resistor(name, "0", 1e6).unwrap();
}

/// A machine in state 0; node `state` shows its state.
fn add(
    c: &mut Circuit,
    states: usize,
    variables: &[f64],
    inputs: Vec<MachineInput>,
    transitions: Vec<MachineTransition>,
) -> MachineSlots {
    let slots = c.machine_slots(0, variables, inputs.len());
    show(c, "state", &slots.state);
    let machine = Machine {
        name: "m".into(),
        inputs,
        states: (0..states).map(|_| MachineState::default()).collect(),
        transitions,
    };
    c.state_machine(&slots, machine).unwrap();
    slots
}

/// Times at which `node` changes, with the new value.
fn changes(r: &SimResult, node: &str) -> Vec<(f64, f64)> {
    let k = r.nodes.iter().position(|n| n == node).unwrap();
    let pairs = r.samples.windows(2);
    pairs
        .filter(|w| (w[1].volts[k] - w[0].volts[k]).abs() > 0.5)
        .map(|w| (w[1].time, w[1].volts[k]))
        .collect()
}

fn near(found: &[(f64, f64)], expected: &[(f64, f64)], what: &str) {
    let same =
        |(f, e): (&(f64, f64), &(f64, f64))| (f.0 - e.0).abs() <= EXACT && (f.1 - e.1).abs() < 1e-6;
    assert!(
        found.len() == expected.len() && found.iter().zip(expected).all(same),
        "{what}: {found:?}, expected {expected:?}"
    );
}

/// Every step control and integration method.
fn all_settings(stop: f64, max_step: f64) -> Vec<(String, Settings)> {
    let mut list = Vec::new();
    for method in [Method::Trapezoid, Method::BDF2, Method::BackwardEuler] {
        for (adaptive, lte_method) in [
            (true, LteMethod::StepDoubling),
            (true, LteMethod::Predictor),
            (false, LteMethod::StepDoubling),
        ] {
            let s = Settings {
                stop,
                max_step,
                adaptive,
                lte_method,
                method,
                operating_point: adaptive,
                ..Settings::default()
            };
            list.push((format!("{method:?} {lte_method:?} adaptive={adaptive}"), s));
        }
    }
    list
}

/// Ramp 0 to 5 V in 1 ms: `high` 2.5 V at 0.5 ms, then a timeout of 0.3 ms.
#[test]
fn threshold_and_timeout_are_exact_with_every_method() {
    let mut c = Circuit::new();
    c.voltage("in", "0", ramp(5.0, 1e-3), "").unwrap();
    let steps = vec![on(0, MachineEvent::Rising(0), 1), after(1, 3e-4, 2)];
    add(&mut c, 3, &[], vec![input("in", 2.5, 1.5)], steps);
    for (what, s) in all_settings(3e-3, 1e-3) {
        let r = c.run(&s).unwrap();
        near(&changes(&r, "state"), &[(5e-4, 1.0), (8e-4, 2.0)], &what);
    }
}

/// A capacitor voltage crosses the threshold inside of a curved step.
#[test]
fn threshold_on_a_curve() {
    let mut c = Circuit::new();
    c.voltage("in", "0", ramp(1.0, 1e-9), "").unwrap();
    c.resistor("in", "out", 1e3).unwrap();
    c.capacitor("out", "0", 1e-6).unwrap();
    let rising = vec![on(0, MachineEvent::Rising(0), 1)];
    add(&mut c, 2, &[], vec![input("out", 0.5, 0.25)], rising);
    // The method error of the voltage is far below 1 ns * dv/dt only with a fine tolerance.
    let s = Settings {
        stop: 3e-3,
        max_step: 1e-3,
        rel_tol: 1e-9,
        abs_tol: 1e-9,
        max_steps: Some(10_000_000),
        ..Settings::default()
    };
    let r = c.run(&s).unwrap();
    let expected = 1e-3 * std::f64::consts::LN_2 + 0.5e-9;
    near(&changes(&r, "state"), &[(expected, 1.0)], "curve");
}

/// Below `high` nothing happens; between `low` and `high` the level stays.
#[test]
fn hysteresis_keeps_the_level() {
    let run = |top: f64| {
        let mut c = Circuit::new();
        let wave = Waveform {
            on: 1e-4,
            ..ramp(top, 1e-3)
        };
        c.voltage("in", "0", wave, "").unwrap();
        let both = vec![
            on(0, MachineEvent::Rising(0), 1),
            on(1, MachineEvent::Falling(0), 0),
        ];
        add(&mut c, 2, &[], vec![input("in", 2.5, 1.5)], both);
        let s = Settings {
            stop: 4e-3,
            max_step: 1e-3,
            ..Settings::default()
        };
        changes(&c.run(&s).unwrap(), "state")
    };
    assert_eq!(run(2.4), []);
    // 5 V/ms up from 0, down from 1.1 ms: 1.5 V at 1.8 ms, not 2.5 V at 1.6 ms.
    near(&run(5.0), &[(5e-4, 1.0), (1.8e-3, 0.0)], "both edges");
}

/// `after` that depends on a voltage: 1 ms/V * (2 V - v), v = 1 V/ms * t: due at 1 ms.
#[test]
fn moving_timeout() {
    let mut c = Circuit::new();
    c.voltage("in", "0", ramp(5.0, 5e-3), "").unwrap();
    let late = MachineTransition {
        after: Some(MachineFn::new(
            &["in"],
            Box::new(|v| 1e-3 * (2.0 - v[0]).max(0.0)),
        )),
        ..from(0, 1)
    };
    let never = MachineTransition {
        after: Some(MachineFn::constant(f64::NAN)),
        ..from(0, 1)
    };
    add(&mut c, 2, &[], vec![], vec![never, late]);
    for (what, s) in all_settings(4e-3, 1e-3) {
        let r = c.run(&s).unwrap();
        near(&changes(&r, "state"), &[(1e-3, 1.0)], &what);
    }
}

/// Order of the actions: `on_exit`, transition, `on_enter`; each sees the one before.
#[test]
fn actions_run_in_order() {
    let mut c = Circuit::new();
    let slots = c.machine_slots(0, &[1.0], 0);
    show(&mut c, "x", &slots.variables[0]);
    let digit = |d: f64| {
        let next = Box::new(move |v: &[f64]| 10.0 * v[0] + d);
        vec![set(0, MachineFn::new(&[&slots.variables[0]], next))]
    };
    let states = vec![
        MachineState {
            on_enter: digit(2.0),
            on_exit: digit(3.0),
        },
        MachineState {
            on_enter: digit(5.0),
            on_exit: vec![],
        },
    ];
    let step = MachineTransition {
        actions: digit(4.0),
        ..after(0, 1e-3, 1)
    };
    let machine = Machine {
        name: "m".into(),
        states,
        transitions: vec![step],
        ..Machine::default()
    };
    c.state_machine(&slots, machine).unwrap();
    let mut s = Settings {
        stop: 2e-3,
        max_step: 1e-3,
        operating_point: true,
        ..Settings::default()
    };
    let r = c.run(&s).unwrap();
    assert_eq!(r.samples[0].volts[1], 12.0, "on_enter before the first row");
    near(&changes(&r, "x"), &[(1e-3, 12345.0)], "after 1 ms");
    // Without operating point `on_enter` runs right after t = 0.
    s.operating_point = false;
    let r = c.run(&s).unwrap();
    let last = [(0.0, 12.0), (1e-3, 12345.0)];
    let found = changes(&r, "x");
    near(&found[found.len() - 2..], &last, "no operating point");
}

/// An input that is high from the start is no edge.
#[test]
fn a_level_at_the_start_is_no_edge() {
    let mut c = Circuit::new();
    c.voltage("in", "0", dc(3.0), "").unwrap();
    let rising = vec![on(0, MachineEvent::Rising(0), 1)];
    add(&mut c, 2, &[], vec![input("in", 2.5, 1.5)], rising);
    for operating_point in [true, false] {
        let s = Settings {
            stop: 1e-3,
            max_step: 1e-4,
            operating_point,
            ..Settings::default()
        };
        assert_eq!(changes(&c.run(&s).unwrap(), "state"), []);
    }
}

/// `when` that reads the voltage the state itself sets: solved again before the next check.
#[test]
fn a_transition_sees_the_circuit_of_the_new_state() {
    let mut c = Circuit::new();
    let above = |limit: f64| {
        let f = Box::new(move |v: &[f64]| f64::from(u8::from(v[0] > limit)));
        vec![MachineFn::new(&["state"], f)]
    };
    let step = |state: usize, limit: f64| MachineTransition {
        when: above(limit),
        ..from(state, state + 1)
    };
    // 0 to 1 at 1 ms, then 1 to 2 at once; 2 to 3 needs 2.5 V and never comes.
    let list = vec![after(0, 1e-3, 1), step(1, 0.5), step(2, 2.5)];
    add(&mut c, 4, &[], vec![], list);
    let s = Settings {
        stop: 2e-3,
        max_step: 1e-3,
        ..Settings::default()
    };
    let r = c.run(&s).unwrap();
    near(&changes(&r, "state"), &[(1e-3, 1.0), (1e-3, 2.0)], "chain");
}

#[test]
fn a_loop_without_time_advance_stops_with_e0234() {
    let mut c = Circuit::new();
    add(
        &mut c,
        2,
        &[],
        vec![],
        vec![after(0, 1e-3, 1), from(1, 0), from(0, 1)],
    );
    let loops = |c: &Circuit, s: &Settings| c.run(s).unwrap_err().message().to_owned();
    let mut c2 = Circuit::new();
    add(
        &mut c2,
        2,
        &[],
        vec![],
        vec![after(0, 1e-3, 1), after(1, 0.0, 1)],
    );
    for (what, s) in all_settings(2e-3, 1e-3) {
        assert_eq!(
            loops(&c, &s),
            "E0234: state machine 'm': transition loop without time advance \
             (>1000 transitions at t=0)",
            "{what}"
        );
        assert_eq!(
            loops(&c2, &s),
            "E0234: state machine 'm': transition loop without time advance \
             (>1000 transitions at t=0.001)",
            "{what}"
        );
    }
}

/// Blinker (0.13 ms, 0.17 ms) next to an RC, with a counter; edges of a triangle on top.
fn blinker() -> Circuit {
    let mut c = Circuit::new();
    c.voltage(
        "in",
        "0",
        Waveform {
            on: 0.0,
            period: 6e-4,
            ..ramp(5.0, 3e-4)
        },
        "",
    )
    .unwrap();
    let slots = c.machine_slots(0, &[0.0], 1);
    show(&mut c, "state", &slots.state);
    show(&mut c, "count", &slots.variables[0]);
    c.resistor("state", "out", 1e3).unwrap();
    c.capacitor("out", "0", 1e-7).unwrap();
    let count = || {
        let next = Box::new(|v: &[f64]| v[0] + 1.0);
        vec![set(0, MachineFn::new(&[&slots.variables[0]], next))]
    };
    let edge = MachineTransition {
        actions: count(),
        priority: 1,
        ..on(1, MachineEvent::Rising(0), 0)
    };
    let machine = Machine {
        name: "m".into(),
        inputs: vec![input("in", 2.5, 1.5)],
        states: vec![MachineState::default(), MachineState::default()],
        transitions: vec![after(0, 1.3e-4, 1), after(1, 1.7e-4, 0), edge],
    };
    c.state_machine(&slots, machine).unwrap();
    c
}

/// A snapshot anywhere, also in the search for a threshold, gives the same bits again.
#[test]
fn snapshot_and_restore() {
    let c = blinker();
    for (what, s) in all_settings(2e-3, 5e-5) {
        let whole = c.run(&s).unwrap();
        let count = whole.nodes.iter().position(|n| n == "count").unwrap();
        assert!(whole.samples.last().unwrap().volts[count] >= 2.0, "{what}");
        for part in [0.1, 0.33, 0.5, 0.75] {
            let mut t = Transient::new();
            t.start(&c, &s).unwrap();
            t.advance_to(part * s.stop).unwrap();
            let snapshot = t.snapshot().unwrap();
            t.advance_to(s.stop).unwrap();
            let first = t.result().unwrap().clone();
            t.restore(&snapshot).unwrap();
            t.advance_to(s.stop).unwrap();
            let second = t.result().unwrap();
            assert_eq!(first.samples, second.samples, "{what} {part}");
            assert_eq!(first.accepted, second.accepted, "{what} {part}");
            near(
                &changes(&first, "state"),
                &changes(&whole, "state"),
                &format!("{what} {part}"),
            );
        }
    }
}

/// The compiled solver knows no machines: the general one runs, with the same bits.
#[test]
fn the_compiled_solver_falls_back() {
    let c = blinker();
    let mut s = Settings {
        stop: 1e-3,
        max_step: 5e-5,
        adaptive: true,
        operating_point: true,
        predict_guess: true,
        lte_method: LteMethod::Predictor,
        ..Settings::default()
    };
    let general = c.run(&s).unwrap();
    s.compiled = true;
    let table = c.run_table(&s).unwrap();
    assert_eq!(table.fallback, Some("state machine"));
    assert_eq!(table.into_samples().samples, general.samples);
}
