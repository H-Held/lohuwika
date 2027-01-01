// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Behavioural sources from a tape (LoHuWiKa#192): `Circuit::behavioural_current_tape` and
//! `behavioural_voltage_tape`. On the compiled solver their formulas run in its loops: the
//! same bits as the same formulas built through the closure API (interpreter), and within the
//! limit of 163 R3, `10 * (reltol * max |v| + abstol)`, of the general solver.
#![allow(clippy::unwrap_used)]

use lohuwika_core::expr::{
    gradient, value, ControlKind, ControlRef, Instr, OpCode, Tape, TapeCurve,
};
use lohuwika_core::sim::circuit::{Circuit, LteMethod, Settings, SimResult, Waveform};
use lohuwika_spice::expr::{compile, parse_expression, resolve, CompileOptions, Resolver};
use std::sync::Arc;

/// The settings of `lohuwika run`.
fn settings(compiled: bool) -> Settings {
    Settings {
        stop: 2e-3,
        max_step: 1e-5,
        adaptive: true,
        lte_method: LteMethod::Predictor,
        newton_max: 10,
        newton_cut: 8.0,
        predict_guess: true,
        compiled,
        threads: 1,
        ..Settings::default()
    }
}

fn tape(text: &str) -> Tape {
    let e = resolve(&parse_expression(text).unwrap(), &Resolver::default()).unwrap();
    compile(&e, &CompileOptions::default()).unwrap()
}

/// Sources: `(voltage, output, formula)`.
const SOURCES: &[(bool, &str, &str)] = &[
    // Timer comparator and clipping opamp of suite50, chirp.
    (true, "cmp", "2.5*(1+tanh(15*(v(in)-v(ref))))"),
    (true, "clip", "0.5*tanh(v(f)/0.5)"),
    (
        true,
        "chirp",
        "0.8*sin(6.2831853*(300+9000*time/9.5m)*time)",
    ),
    // R1 functions; `min`, `max`, `abs`, `sqrt`, `exp`, `ln`, `if`, `/`.
    (false, "f", "1m*min(max(v(in)-v(ref), -1), 1)"),
    (
        false,
        "g",
        "1m*(v(in) > 0.2 ? sqrt(abs(v(in))) : exp(v(in)) - ln(1 + v(f)*v(f)))",
    ),
    (true, "h", "v(cmp)/(1 + abs(v(chirp)))"),
];

/// Two sines, the sources of [`SOURCES`] with a load each, built from tapes or closures.
fn circuit(tapes: bool) -> Circuit {
    let mut c = Circuit::new();
    let sine = |high, freq| Waveform {
        sine: true,
        high,
        freq,
        ..Waveform::default()
    };
    c.voltage("in", "0", sine(1.0, 1e3), "").unwrap();
    c.voltage("ref", "0", sine(0.3, 2.7e3), "").unwrap();
    c.resistor("in", "f", 1e3).unwrap();
    c.capacitor("f", "0", 1e-7).unwrap();
    for &(voltage, out, text) in SOURCES {
        let t = tape(text);
        let names = t.control_names();
        let controls: Vec<&str> = names.iter().map(String::as_str).collect();
        for &b in &t.breakpoints {
            if !tapes {
                c.breakpoint(b).unwrap();
            }
        }
        match (voltage, tapes) {
            (true, true) => c.behavioural_voltage_tape(out, "0", &controls, t).unwrap(),
            (false, true) => c
                .behavioural_current_tape(out, "0", &controls, t, "")
                .unwrap(),
            (true, false) => {
                let g = gradient(t.clone(), controls.len());
                c.behavioural_voltage(out, "0", &controls, value(t), g)
                    .unwrap();
            }
            (false, false) => {
                let g = gradient(t.clone(), controls.len());
                c.behavioural_current_grad(out, "0", &controls, value(t), g, "")
                    .unwrap();
            }
        }
        c.resistor(out, "0", 1e3).unwrap();
        c.capacitor(out, "0", 1e-9).unwrap();
    }
    c
}

fn bits(r: &SimResult) -> Vec<u64> {
    r.samples
        .iter()
        .flat_map(|x| std::iter::once(x.time).chain(x.volts.iter().copied()))
        .map(f64::to_bits)
        .collect()
}

/// Largest error of `got` against `want` (interpolated linearly) as a share of the limit
/// of 163 R3.
fn worst(got: &SimResult, want: &SimResult, s: &Settings) -> f64 {
    let n = want.nodes.len();
    let mut top = vec![0.0_f64; n];
    for b in &want.samples {
        for (t, v) in top.iter_mut().zip(&b.volts) {
            *t = t.max(v.abs());
        }
    }
    let mut worst = 0.0_f64;
    for a in &got.samples {
        let i = want.samples.partition_point(|b| b.time < a.time);
        let q = &want.samples[i.min(want.samples.len() - 1)];
        let p = &want.samples[i.saturating_sub(1)];
        let f = if q.time > p.time {
            (a.time - p.time) / (q.time - p.time)
        } else {
            0.0
        };
        for k in 1..n {
            let w = p.volts[k] + f * (q.volts[k] - p.volts[k]);
            let limit = 10.0 * (s.rel_tol * top[k] + s.abs_tol);
            worst = worst.max((a.volts[k] - w).abs() / limit);
        }
    }
    worst
}

/// C1, C4: tape and closure API give the same bits on the compiled solver; the tape
/// formulas run in its loops, the closures in the interpreter.
#[test]
fn tape_and_closure_give_the_same_bits() {
    let s = settings(true);
    let looped = circuit(true).run(&s).unwrap();
    let closures = circuit(false).run(&s).unwrap();
    assert_eq!(looped.backend, closures.backend);
    assert_ne!(looped.backend, "", "compiled");
    assert_eq!(looped.interpreted, None);
    assert_eq!(closures.interpreted, Some("formula from a closure"));
    assert!(looped.samples.len() > 200, "{}", looped.samples.len());
    assert!(bits(&looped) == bits(&closures), "the bits differ");
}

/// The compiled solver with formulas in its loops stays within 163 R3 of the general solver.
#[test]
fn tape_formulas_are_within_the_limit_of_the_general_solver() {
    let s = settings(true);
    let compiled = circuit(true).run(&s).unwrap();
    let general = circuit(true).run(&settings(false)).unwrap();
    assert_eq!(compiled.nodes, general.nodes);
    let share = worst(&compiled, &general, &s);
    assert!(share <= 1.0, "error {share} of the limit");
}

#[derive(Debug)]
struct Square;

impl TapeCurve for Square {
    fn at(&self, x: f64) -> (f64, f64) {
        (x * x, 2.0 * x)
    }
}

/// C5: a curve keeps the formula in the interpreter, with its reason; the bits are those of
/// the closure, within the limit of the general solver.
#[test]
fn a_curve_stays_in_the_interpreter_with_its_reason() {
    let mut t = tape("v(in)*0.5");
    t.code.push(Instr {
        op: OpCode::Curve,
        arg: 0,
    });
    t.curves.push(Arc::new(Square));
    let build = |tapes: bool| {
        let mut c = circuit(true);
        if tapes {
            c.behavioural_voltage_tape("sq", "0", &["in"], t.clone())
                .unwrap();
        } else {
            let g = gradient(t.clone(), 1);
            c.behavioural_voltage("sq", "0", &["in"], value(t.clone()), g)
                .unwrap();
        }
        c.resistor("sq", "0", 1e3).unwrap();
        c
    };
    let s = settings(true);
    let looped = build(true).run(&s).unwrap();
    assert_eq!(looped.interpreted, Some("curve in a formula"));
    let closures = build(false).run(&s).unwrap();
    assert!(bits(&looped) == bits(&closures), "the bits differ");
    let general = build(true).run(&settings(false)).unwrap();
    assert_eq!(general.interpreted, None, "the general solver has no loops");
    assert!(worst(&looped, &general, &s) <= 1.0);
}

/// Wrong tapes and control lists are refused with their text; the circuit stays unchanged.
#[test]
fn a_wrong_tape_is_refused_and_adds_nothing() {
    let mut c = Circuit::new();
    c.resistor("a", "0", 1.0).unwrap();
    let good = tape("v(a)*2");
    let mut broken = good.clone();
    broken.code.push(Instr {
        op: OpCode::Add,
        arg: 0,
    });
    let mut far = good.clone();
    far.code[0].arg = 7;
    let mut late = good.clone();
    late.breakpoints.push(f64::INFINITY);
    let err = |r: lohuwika_core::Result<()>| r.unwrap_err().to_string();
    assert_eq!(
        err(c.behavioural_current_tape("b", "0", &["a"], broken, "")),
        "behavioural tape: instruction 3 (Add) needs 2 values, has 1"
    );
    assert_eq!(
        err(c.behavioural_voltage_tape("b", "0", &["a"], far)),
        "behavioural tape: instruction 0 (Control) reads control 7, the tape has 1"
    );
    assert_eq!(
        err(c.behavioural_current_tape("b", "0", &["a", "b"], good.clone(), "")),
        "behavioural tape reads 1 control(s), 2 given"
    );
    assert_eq!(
        err(c.behavioural_voltage_tape("b", "0", &["a"], late)),
        "breakpoint time must be finite"
    );
    assert_eq!(
        err(c.behavioural_voltage_tape("a", "a", &["a"], good.clone())),
        "behavioural voltage needs two different nets"
    );
    assert_eq!(
        err(c.behavioural_current_tape("b", "0", &[], Tape::default(), "")),
        "behavioural tape: the tape leaves 0 values, not 1"
    );
    assert!(c.behavioural_sources().is_empty());
    // A stack above the limit.
    let deep = Tape {
        code: vec![
            Instr {
                op: OpCode::Control,
                arg: 0
            };
            65
        ],
        controls: vec![ControlRef {
            kind: ControlKind::Node,
            name: "a".into(),
        }],
        ..Tape::default()
    };
    assert_eq!(
        err(c.behavioural_current_tape("b", "0", &["a"], deep, "")),
        "behavioural tape: instruction 64 (Control): stack above 64"
    );
    assert!(c.behavioural_sources().is_empty());
    c.behavioural_current_tape("b", "0", &["a"], good, "")
        .unwrap();
    assert_eq!(c.behavioural_sources().len(), 1);
}

/// The merge of elements (LoHuWiKa#358) copies the devices: the formulas stay in the loops.
#[test]
fn formulas_stay_in_the_loops_after_a_merge_of_elements() {
    let two_in_series = || {
        let mut c = circuit(true);
        c.resistor("f", "m", 1e3).unwrap();
        c.resistor("m", "0", 2e3).unwrap();
        c
    };
    let plain = settings(true);
    let reduce = Settings {
        reduce: true,
        ..plain.clone()
    };
    let merged = two_in_series().run(&reduce).unwrap();
    assert_eq!(merged.interpreted, None);
    let notice = "series resistors: 1";
    let told = merged.notices.iter().any(|w| w.contains(notice));
    assert!(told, "{:?}", merged.notices);
    let full = two_in_series().run(&plain).unwrap();
    assert_eq!(full.interpreted, None);
    let off = worst(&merged, &full, &plain);
    assert!(off < 1.0, "{off} of the limit");
}
