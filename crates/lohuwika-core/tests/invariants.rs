// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#211 R1 to R6: physics invariants of the transient solver.
//!
//! Circuits, limits and derivations: `tests/oracle/` (README.md there). Every `*_detects_*`
//! test corrupts real engine data in the test, never in the engine, and expects the R9 line.
#![allow(clippy::unwrap_used)]

#[path = "support/invariant.rs"]
mod invariant;

use invariant::{
    assert_r9, energy_decreasing, energy_kept, kcl, max_error, order, scaling, superposition,
    tellegen, Limits, Net, Trace,
};
use lohuwika_core::sim::circuit::Method;
use lohuwika_math::{cos, exp, sin};

fn run(name: &str) -> Trace {
    Net::load(name).build().run()
}

fn check_tellegen(name: &str) -> Trace {
    let l = Limits::load();
    let tr = run(name);
    assert!(tr.result.samples.len() > 1, "{name}: no samples");
    tellegen(&tr, l.get("tellegen_rel"), l.get("tellegen_abs_w")).unwrap();
    tr
}

fn check_kcl(name: &str) -> Trace {
    let l = Limits::load();
    let tr = run(name);
    assert!(tr.result.samples.len() > 1, "{name}: no samples");
    kcl_limits(&tr, &l).unwrap();
    tr
}

/// R2 with the limits of `limits.txt`.
/// Test-Change TC-245-1: with the rounding term `kcl_rounding` (LoHuWiKa#245, decisions/closed/2026-12-22-245-kcl-limit.md).
fn kcl_limits(tr: &Trace, l: &Limits) -> Result<(), String> {
    kcl(
        tr,
        l.get("kcl_rel"),
        l.get("kcl_abs_a"),
        l.get("kcl_rounding"),
    )
}

#[test]
fn tellegen_rlc() {
    check_tellegen("rlc");
}

#[test]
fn tellegen_diode_bridge() {
    check_tellegen("diode_bridge");
}

#[test]
fn tellegen_mos_switch() {
    check_tellegen("mos_switch");
}

#[test]
fn tellegen_ideal_switch() {
    let tr = check_tellegen("ideal_switch");
    // Edge case of rd.md: the event time points are among the checked samples.
    assert!(tr.result.switch_events >= 1, "no switch event");
}

#[test]
fn tellegen_transformer() {
    check_tellegen("transformer");
}

#[test]
fn tellegen_opamp() {
    check_tellegen("opamp");
}

#[test]
fn kcl_rlc() {
    check_kcl("rlc");
}

#[test]
fn kcl_diode_bridge() {
    check_kcl("diode_bridge");
}

#[test]
fn kcl_mos_switch() {
    check_kcl("mos_switch");
}

#[test]
fn kcl_ideal_switch() {
    let tr = check_kcl("ideal_switch");
    assert!(tr.result.switch_events >= 1, "no switch event");
}

#[test]
fn kcl_transformer() {
    check_kcl("transformer");
}

#[test]
fn kcl_opamp() {
    check_kcl("opamp");
}

/// Sample and probe column of the largest `|v i|` of resistor terminal `r2.a` in `rlc`.
fn strongest(tr: &Trace) -> (usize, usize) {
    let (v, i) = (tr.node("r2.a"), tr.probe("m.r2.a"));
    let mut best = (0, 0.0);
    for (k, s) in tr.result.samples.iter().enumerate() {
        let p = (s.volts[v] * s.amps[i]).abs();
        if p > best.1 {
            best = (k, p);
        }
    }
    (best.0, i)
}

/// `rlc` with the current of `r2.a` in one sample replaced by `f(current)`.
fn corrupted(f: impl Fn(f64) -> f64) -> (Trace, String) {
    let mut tr = run("rlc");
    let (k, i) = strongest(&tr);
    let s = &mut tr.result.samples[k];
    s.amps[i] = f(s.amps[i]);
    let t = format!("t={:e},", s.time);
    (tr, t)
}

#[test]
fn tellegen_detects_flipped_current() {
    let l = Limits::load();
    for f in [|i: f64| -i, |_: f64| 0.0] {
        let (tr, t) = corrupted(f);
        let err = tellegen(&tr, l.get("tellegen_rel"), l.get("tellegen_abs_w")).unwrap_err();
        assert_r9(&err, "TELLEGEN");
        assert!(
            err.starts_with(&format!("TELLEGEN: rlc: {t} branch=")),
            "{err}"
        );
    }
}

#[test]
fn kcl_detects_flipped_current() {
    let l = Limits::load();
    for f in [|i: f64| -i, |_: f64| 0.0] {
        let (tr, t) = corrupted(f);
        let err = kcl_limits(&tr, &l).unwrap_err();
        assert_r9(&err, "KCL");
        assert!(err.starts_with(&format!("KCL: rlc: {t} node=")), "{err}");
    }
    assert_eq!(missed_flips("diode_bridge", &l), []);
    // The switch closes with a step of 1e-14 s: 2 C / h * v * 4 eps = 4.6e-7 A. The 2.4e-9 A
    // of r1 and s1 at this one time point are below it; the 1.3 mA of c1 are found there too.
    let missed = missed_flips("ideal_switch", &l);
    assert!(missed.len() <= 4, "{missed:?}");
    for (probe, h, amps) in &missed {
        assert!(*h < 1e-13 && amps.abs() < 1e-8, "{probe}: h={h:e} {amps:e}");
        assert!(["m.r1.", "m.s1."].iter().any(|p| probe.starts_with(p)));
    }
}

/// Flips the sign of every meter current above 1 nA of circuit `name`, one at a time. Returns
/// probe, step and current of the flips that R2 does not find.
fn missed_flips(name: &str, l: &Limits) -> Vec<(String, f64, f64)> {
    let tr = run(name);
    let mut window = tr.clone();
    let mut missed = Vec::new();
    let mut flips = 0;
    for k in 1..tr.result.samples.len() {
        // Two samples: the limit needs the step.
        window.result.samples = tr.result.samples[k - 1..=k].to_vec();
        for t in tr.terms.iter().filter(|t| t.at != t.node) {
            let c = tr.probe(&t.probe);
            let amps = tr.result.samples[k].amps[c];
            if amps.abs() <= 1e-9 {
                continue;
            }
            flips += 1;
            window.result.samples[1].amps[c] = -amps;
            match kcl_limits(&window, l) {
                Err(e) => assert!(e.starts_with(&format!("KCL: {name}: t=")), "{e}"),
                Ok(()) => {
                    let h = tr.result.samples[k].time - tr.result.samples[k - 1].time;
                    missed.push((t.probe.clone(), h, amps));
                }
            }
            window.result.samples[1].amps[c] = amps;
        }
    }
    assert!(flips > 1000, "{name}: only {flips} currents above 1 nA");
    missed
}

/// Times, energies `C v^2 / 2 + L i^2 / 2` and omega of the `lc` circuit with `method`.
fn lc_energy(method: Method) -> (Vec<f64>, Vec<f64>, f64, f64) {
    let mut net = Net::load("lc");
    net.settings.method = method;
    let (c, l) = (net.value("c1"), net.value("l1"));
    let tr = net.build().run();
    let (v, i) = (tr.volts("a"), tr.amps("l1"));
    let e = v
        .iter()
        .zip(&i)
        .map(|(v, i)| 0.5 * c * v * v + 0.5 * l * i * i)
        .collect();
    (tr.times(), e, 1.0 / (l * c).sqrt(), net.settings.stop)
}

#[test]
fn lc_energy_trapezoid_kept() {
    let lim = Limits::load();
    let rel = lim.get("energy_rel");
    let (t, e, w, stop) = lc_energy(Method::Trapezoid);
    let periods = stop * w / std::f64::consts::TAU;
    assert!(periods >= lim.get("energy_periods"), "{periods} periods");
    // Start step: backward Euler, E1 = E0 / (1 + (omega h)^2) exactly (limits.txt R3).
    let h = t[1] - t[0];
    let be = e[0] / (1.0 + (w * h) * (w * h));
    energy_kept("lc start step", &t[..2], &e[..2], be, 1, rel).unwrap();
    energy_kept("lc", &t, &e, e[1], 1, rel).unwrap();
}

#[test]
fn lc_energy_backward_euler_decreasing() {
    let (t, e, _, _) = lc_energy(Method::BackwardEuler);
    energy_decreasing("lc", &t, &e).unwrap();
}

#[test]
fn lc_energy_detects_gain() {
    let lim = Limits::load();
    let (t, mut e, _, _) = lc_energy(Method::Trapezoid);
    let k = e.len() / 2;
    for x in &mut e[k..] {
        *x *= 1.0 + lim.get("corrupt_energy_gain");
    }
    let err = energy_kept("lc", &t, &e, e[1], 1, lim.get("energy_rel")).unwrap_err();
    assert_r9(&err, "ENERGY");
    assert!(
        err.starts_with(&format!("ENERGY: lc: t={:e}, node=E,", t[k])),
        "{err}"
    );
}

#[test]
fn lc_energy_detects_no_decrease() {
    let (t, mut e, _, _) = lc_energy(Method::BackwardEuler);
    let k = e.len() / 2;
    e[k] = e[k - 1];
    let err = energy_decreasing("lc", &t, &e).unwrap_err();
    assert_r9(&err, "ENERGY");
    assert!(
        err.starts_with(&format!("ENERGY: lc: t={:e}, node=E,", t[k])),
        "{err}"
    );
}

/// Runs of `ladder` with both sources, only `v1`, only `i1`.
fn ladder_runs() -> (Trace, Trace, Trace) {
    let net = Net::load("ladder");
    let both = net.build().run();
    let v_only = net.with_source_scaled("i1", 0.0).build().run();
    let i_only = net.with_source_scaled("v1", 0.0).build().run();
    (both, v_only, i_only)
}

#[test]
fn superposition_ladder() {
    let l = Limits::load();
    let (both, a, b) = ladder_runs();
    superposition(&both, &a, &b, l.get("superposition_rel")).unwrap();
}

#[test]
fn superposition_detects_offset() {
    let l = Limits::load();
    let (mut both, a, b) = ladder_runs();
    let (k, n) = (both.result.samples.len() / 2, both.node("c"));
    both.result.samples[k].volts[n] += l.get("corrupt_offset_v");
    let err = superposition(&both, &a, &b, l.get("superposition_rel")).unwrap_err();
    assert_r9(&err, "SUPERPOSITION");
    let t = both.result.samples[k].time;
    assert!(
        err.starts_with(&format!("SUPERPOSITION: ladder: t={t:e}, node=c,")),
        "{err}"
    );
}

#[test]
fn scaling_ladder() {
    let l = Limits::load();
    let net = Net::load("ladder");
    let base = net.build().run();
    for k in [l.get("scaling_k1"), l.get("scaling_k2")] {
        let scaled = net.impedance_scaled(k).build().run();
        scaling(&base, &scaled, k, l.get("scaling_rel")).unwrap();
    }
}

#[test]
fn scaling_detects_wrong_current() {
    let l = Limits::load();
    let net = Net::load("ladder");
    let base = net.build().run();
    let k = l.get("scaling_k1");
    let mut scaled = net.impedance_scaled(k).build().run();
    // Currents not divided by k.
    for (s, b) in scaled.result.samples.iter_mut().zip(&base.result.samples) {
        s.amps.clone_from(&b.amps);
    }
    let err = scaling(&base, &scaled, k, l.get("scaling_rel")).unwrap_err();
    assert_r9(&err, "SCALING");
    assert!(err.starts_with("SCALING: ladder k=1e1: t="), "{err}");
    assert!(err.contains(", branch="), "{err}");
}

/// Exact step response of `circuit` at its output net.
fn exact(net: &Net) -> (&'static str, Box<dyn Fn(f64) -> f64>) {
    let v1 = net.dc("v1");
    let (r, c) = (net.value("r1"), net.value("c1"));
    if net.name == "rc_step" {
        let tau = r * c;
        return ("out", Box::new(move |t| v1 * (1.0 - exp(-t / tau))));
    }
    let l = net.value("l1");
    let alpha = r / (2.0 * l);
    let wd = (1.0 / (l * c) - alpha * alpha).sqrt();
    (
        "b",
        Box::new(move |t| v1 * (1.0 - exp(-alpha * t) * (cos(wd * t) + alpha / wd * sin(wd * t)))),
    )
}

/// Largest error `(e, t)` at steps h, h/2, h/4, h/8 (h = `max_step` of the netlist).
fn step_errors(name: &str, method: Method) -> (String, Vec<(f64, f64)>) {
    let net = Net::load(name);
    let (node, f) = exact(&net);
    let mut errors = Vec::new();
    let mut h = net.settings.max_step;
    for _ in 0..4 {
        let tr = net.with_step(method, h).build().run();
        errors.push(max_error(&tr.times(), &tr.volts(node), &f));
        h /= 2.0;
    }
    (node.to_owned(), errors)
}

#[test]
fn convergence_order() {
    let l = Limits::load();
    let tol = l.get("order_tol");
    for name in ["rc_step", "rlc_step"] {
        for (method, p, label) in [
            (Method::Trapezoid, l.get("order_trap"), "trap"),
            (Method::BackwardEuler, l.get("order_be"), "be"),
        ] {
            let (node, e) = step_errors(name, method);
            println!("{name} {label} {e:?}");
            order(&format!("{name} {label}"), &node, &e, p, tol).unwrap();
        }
    }
}

#[test]
fn convergence_detects_first_order() {
    let l = Limits::load();
    // Real backward-Euler errors, claimed to come from the trapezoid rule.
    let (node, e) = step_errors("rc_step", Method::BackwardEuler);
    let err = order(
        "rc_step trap",
        &node,
        &e,
        l.get("order_trap"),
        l.get("order_tol"),
    )
    .unwrap_err();
    assert_r9(&err, "ORDER");
    assert!(err.starts_with("ORDER: rc_step trap: t="), "{err}");
    let value: f64 = err
        .split(", value=")
        .nth(1)
        .and_then(|v| v.split(',').next())
        .unwrap()
        .parse()
        .unwrap();
    assert!(
        (value - l.get("order_be")).abs() <= l.get("order_tol"),
        "{err}"
    );
}
