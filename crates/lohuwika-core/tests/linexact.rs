// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `Settings::linexact` (LoHuWiKa#081): exact steps of linear circuits against closed
//! solutions, and the fallback with its notice for circuits that are not eligible.
//!
//! Limit of the closed-solution checks: `reltol * |x| + abstol` at every sample, the limit of
//! the step control. The exact steps have no error of the step size; only the squarings
//! (chosen from `reltol`) and rounding remain.
#![allow(clippy::disallowed_methods)] // LoHuWiKa#009 R3: std maths only for independent reference values
#![allow(clippy::unwrap_used, clippy::float_cmp)]

use lohuwika_core::magnetics::InductorCurve;
use lohuwika_core::sim::circuit::{
    Circuit, DiodeParams, GateDriver, Interference, LoadSegment, RowSink, Settings, SimResult,
    WavePoint, Waveform, Winding,
};

const REL: f64 = 1e-6;
const ABS: f64 = 1e-9;

fn settings(stop: f64, max_step: f64, op: bool) -> Settings {
    Settings {
        stop,
        max_step,
        rel_tol: REL,
        abs_tol: ABS,
        operating_point: op,
        linexact: true,
        ..Settings::default()
    }
}

fn trace(points: &[(f64, f64)]) -> Waveform {
    Waveform {
        trace: points
            .iter()
            .map(|&(time, volts)| WavePoint { time, volts })
            .collect(),
        ..Waveform::default()
    }
}

fn dc(v: f64) -> Waveform {
    Waveform {
        high: v,
        ..Waveform::default()
    }
}

fn node(r: &SimResult, name: &str) -> usize {
    r.nodes.iter().position(|n| n == name).unwrap()
}

/// Largest `|got - want| - (REL |want| + ABS)` over all samples; must be <= 0.
fn check(r: &SimResult, what: &str, got: impl Fn(usize) -> f64, want: impl Fn(f64) -> f64) {
    assert_eq!(r.backend, "linexact", "{what}: {}", r.warning);
    for (k, s) in r.samples.iter().enumerate() {
        let (g, w) = (got(k), want(s.time));
        let limit = REL * w.abs() + ABS;
        assert!(
            (g - w).abs() <= limit,
            "{what}: t={}: got {g:e}, exact {w:e}, limit {limit:e}",
            s.time
        );
    }
}

/// RC low-pass (`tau`) at a piecewise-linear input with vertices `pts`, from `x0`: on each
/// segment `u = u0 + s (t - t0)` gives `x = u - s tau + (x0 - u0 + s tau) exp(-(t - t0) / tau)`.
fn rc_pwl(pts: &[(f64, f64)], tau: f64, x0: f64, t: f64) -> f64 {
    let mut x = x0;
    for w in pts.windows(2) {
        let ((ta, ua), (tb, ub)) = (w[0], w[1]);
        let s = (ub - ua) / (tb - ta);
        let end = t.min(tb);
        let dt = end - ta;
        let xe = ua + s * dt - s * tau + (x - ua + s * tau) * (-dt / tau).exp();
        if t <= tb {
            return xe;
        }
        x = xe;
    }
    // After the last vertex the input stays constant.
    let (tl, ul) = pts[pts.len() - 1];
    ul + (x - ul) * (-(t - tl) / tau).exp()
}

fn rc(wave: Waveform) -> Circuit {
    let mut c = Circuit::new();
    c.voltage("in", "0", wave, "i(v1)").unwrap();
    c.resistor("in", "out", 1e3).unwrap();
    c.capacitor("out", "0", 1e-6).unwrap();
    c
}

#[test]
fn rc_pulse_follows_closed_solution() {
    let w = Waveform {
        pulse: true,
        low: 0.0,
        high: 1.0,
        delay: 1e-4,
        rise: 1e-4,
        fall: 2e-4,
        on: 3e-4,
        period: 1e-3,
        ..Waveform::default()
    };
    let r = rc(w).run(&settings(3e-3, 1e-5, true)).unwrap();
    let mut pts = vec![(0.0, 0.0)];
    for k in 0..3 {
        let t0 = 1e-4 + k as f64 * 1e-3;
        pts.extend([
            (t0, 0.0),
            (t0 + 1e-4, 1.0),
            (t0 + 4e-4, 1.0),
            (t0 + 6e-4, 0.0),
        ]);
    }
    pts.push((3e-3, 0.0));
    let out = node(&r, "out");
    check(
        &r,
        "v(out)",
        |k| r.samples[k].volts[out],
        |t| rc_pwl(&pts, 1e-3, 0.0, t),
    );
    // Steps end at every corner: the corner times are sample times.
    for &(t, _) in &pts {
        assert!(
            r.samples.iter().any(|s| (s.time - t).abs() < 1e-15),
            "no sample at {t}"
        );
    }
    assert_eq!(r.accepted as usize + 1, r.samples.len());
    // Source current: (v(in) - v(out)) / R, from `in` through the source to ground.
    let vin = node(&r, "in");
    for s in &r.samples {
        let want = -(s.volts[vin] - s.volts[out]) / 1e3;
        assert!((s.amps[0] - want).abs() <= 1e-12, "i(v1) at {}", s.time);
    }
}

#[test]
fn start_without_operating_point_is_consistent() {
    // uic: the capacitor starts at 0 V, the source node is at 5 V from the first step on. The
    // first row holds the start values (0 V), as on the normal solvers.
    let r = rc(dc(5.0)).run(&settings(5e-3, 1e-5, false)).unwrap();
    let (vin, out) = (node(&r, "in"), node(&r, "out"));
    assert_eq!(r.samples[0].volts[vin], 0.0);
    assert_eq!(r.samples[1].volts[vin], 5.0);
    check(
        &r,
        "v(out)",
        |k| r.samples[k].volts[out],
        |t| 5.0 * (1.0 - (-t / 1e-3).exp()),
    );
}

#[test]
fn initial_voltage_discharges() {
    let mut c = Circuit::new();
    c.capacitor("n", "0", 1e-6).unwrap();
    c.resistor("n", "0", 1e3).unwrap();
    c.initial_voltage("n", 2.0).unwrap();
    let r = c.run(&settings(1e-3, 1e-5, false)).unwrap();
    let n = node(&r, "n");
    check(
        &r,
        "v(n)",
        |k| r.samples[k].volts[n],
        |t| 2.0 * (-t / 1e-3).exp(),
    );
}

#[test]
fn jump_of_a_source_moves_the_algebraic_nodes() {
    // Pulse without rise time: the input node jumps, the capacitor does not.
    let w = Waveform {
        pulse: true,
        high: 1.0,
        delay: 10.5e-6,
        on: 1.0,
        period: 2.0,
        ..Waveform::default()
    };
    let r = rc(w).run(&settings(100e-6, 10e-6, true)).unwrap();
    let (vin, out) = (node(&r, "in"), node(&r, "out"));
    let at = r.samples.iter().position(|s| s.time == 10.5e-6).unwrap();
    assert_eq!(r.samples[at].volts[vin], 1.0);
    assert!(r.samples[at].volts[out].abs() <= ABS);
    let want = |t: f64| {
        if t < 10.5e-6 {
            0.0
        } else {
            1.0 - (-(t - 10.5e-6) / 1e-3).exp()
        }
    };
    check(&r, "v(out)", |k| r.samples[k].volts[out], want);
}

#[test]
fn series_rlc_rings_as_closed_solution() {
    // 1 V step from t = 0 (uic), R = 100, L = 10 mH, C = 1 uF: alpha = 5000 /s,
    // w0 = 1e4 rad/s, wd = sqrt(w0^2 - alpha^2). i = 1 / (L wd) exp(-alpha t) sin(wd t).
    let mut c = Circuit::new();
    c.voltage("p", "0", dc(1.0), "").unwrap();
    c.resistor("p", "q", 100.0).unwrap();
    c.inductor("q", "out", 0.01, "i(l1)").unwrap();
    c.capacitor("out", "0", 1e-6).unwrap();
    let r = c.run(&settings(5e-3, 1e-5, false)).unwrap();
    let (a, w0) = (5000.0_f64, 1e4_f64);
    let wd = (w0 * w0 - a * a).sqrt();
    let out = node(&r, "out");
    let v = |t: f64| 1.0 - (-a * t).exp() * ((wd * t).cos() + a / wd * (wd * t).sin());
    let i = |t: f64| 1.0 / (0.01 * wd) * (-a * t).exp() * (wd * t).sin();
    check(&r, "v(out)", |k| r.samples[k].volts[out], v);
    check(&r, "i(l1)", |k| r.samples[k].amps[0], i);
}

#[test]
fn coupled_inductors_follow_closed_solution() {
    // Primary: 1 V step (uic) through R1 = 10 ohm into L1 = 1 mH; secondary L2 = 4 mH into
    // R2 = 1 kohm; k = 0.5, M = 1 mH. Currents i = (i1, i2) from `a` and `s` to ground:
    // L i' = (V - R1 i1, -R2 i2) with L = [[L1, M], [M, L2]], i(0) = 0, so
    // i = i_ss + c1 e^(l1 t) w1 + c2 e^(l2 t) w2 with the eigenpairs of A = -L^-1 diag(R1, R2)
    // and i_ss = (V / R1, 0). v(s) = -R2 i2.
    let (r1, r2, l1, l2, m, v) = (10.0, 1e3, 1e-3, 4e-3, 1e-3, 1.0);
    let mut c = Circuit::new();
    c.voltage("p", "0", dc(v), "").unwrap();
    c.resistor("p", "a", r1).unwrap();
    let w1 = Winding {
        a: "a",
        b: "0",
        henries: l1,
        probe: "i1",
    };
    let w2 = Winding {
        a: "s",
        b: "0",
        henries: l2,
        probe: "i2",
    };
    c.coupled_inductors(w1, w2, 0.5).unwrap();
    c.resistor("s", "0", r2).unwrap();
    let r = c.run(&settings(5e-4, 1e-6, false)).unwrap();
    let det = l1 * l2 - m * m;
    let a = [-l2 * r1 / det, m * r2 / det, m * r1 / det, -l1 * r2 / det];
    let (tr, dt) = (a[0] + a[3], a[0] * a[3] - a[1] * a[2]);
    let root = (tr * tr / 4.0 - dt).sqrt();
    let lam = [tr / 2.0 + root, tr / 2.0 - root];
    let w = lam.map(|l| [a[1], l - a[0]]);
    // c1 w1 + c2 w2 = -i_ss.
    let d = w[0][0] * w[1][1] - w[1][0] * w[0][1];
    let rhs = [-v / r1, 0.0];
    let c1 = (rhs[0] * w[1][1] - w[1][0] * rhs[1]) / d;
    let c2 = (w[0][0] * rhs[1] - rhs[0] * w[0][1]) / d;
    let i = |t: f64, k: usize| {
        let ss = if k == 0 { v / r1 } else { 0.0 };
        ss + c1 * (lam[0] * t).exp() * w[0][k] + c2 * (lam[1] * t).exp() * w[1][k]
    };
    let s = node(&r, "s");
    check(&r, "i1", |k| r.samples[k].amps[0], |t| i(t, 0));
    check(&r, "i2", |k| r.samples[k].amps[1], |t| i(t, 1));
    check(&r, "v(s)", |k| r.samples[k].volts[s], |t| -r2 * i(t, 1));
}

#[test]
fn many_step_sizes_refill_the_cache() {
    // 150 vertices at uneven times: more than 64 step sizes, the cache is cleared and the maps
    // are computed again, without an error.
    let mut pts = vec![(0.0, 0.0)];
    let mut t = 0.0;
    for k in 1..=150 {
        t += 1e-6 * (1.0 + (k * 37 % 101) as f64 / 7.0);
        pts.push((
            t,
            if k % 2 == 0 {
                0.0
            } else {
                1.0 + k as f64 * 0.01
            },
        ));
    }
    let stop = t + 1e-4;
    let r = rc(trace(&pts)).run(&settings(stop, 1e-4, true)).unwrap();
    let steps: std::collections::BTreeSet<u64> = r
        .samples
        .windows(2)
        .map(|w| (w[1].time - w[0].time).to_bits())
        .collect();
    assert!(steps.len() > 64, "only {} step sizes", steps.len());
    let out = node(&r, "out");
    check(
        &r,
        "v(out)",
        |k| r.samples[k].volts[out],
        |t| rc_pwl(&pts, 1e-3, 0.0, t),
    );
}

#[test]
fn current_source_into_rc() {
    let pts = [(0.0, 0.0), (1e-3, 1e-3), (2e-3, 0.5e-3)];
    let mut c = Circuit::new();
    c.current_wave("0", "n", trace(&pts)).unwrap();
    c.resistor("n", "0", 1e3).unwrap();
    c.capacitor("n", "0", 1e-6).unwrap();
    let r = c.run(&settings(3e-3, 1e-5, true)).unwrap();
    let n = node(&r, "n");
    // Norton: the same as a source of R i(t) through R.
    let volts: Vec<(f64, f64)> = pts.iter().map(|&(t, i)| (t, 1e3 * i)).collect();
    check(
        &r,
        "v(n)",
        |k| r.samples[k].volts[n],
        |t| rc_pwl(&volts, 1e-3, 0.0, t),
    );
}

#[test]
fn key_text_names_linexact_only_when_set() {
    let off = Settings::default().key_text();
    let on = Settings {
        linexact: true,
        ..Settings::default()
    }
    .key_text();
    assert!(!off.contains("linexact"));
    assert!(on.ends_with("linexact = true\n"));
}

// ---- not eligible: notice and the result of the normal run ------------------------------

fn same_as_default(c: &Circuit, s: &Settings, reason: &str) {
    let plain = c.run(&Settings {
        linexact: false,
        ..s.clone()
    });
    let mut warning = String::new();
    let exact = c.run_with_warning(s, &mut warning);
    let notice = format!("linexact: circuit not eligible: {reason}");
    assert_eq!(warning.lines().next(), Some(notice.as_str()));
    match (plain, exact) {
        (Ok(p), Ok(e)) => {
            assert_eq!(e.warning.lines().next(), Some(notice.as_str()));
            assert_ne!(e.backend, "linexact");
            assert_eq!(p.samples, e.samples);
            assert_eq!(p.accepted, e.accepted);
            let rest: Vec<&str> = e.warning.lines().skip(1).collect();
            assert_eq!(rest, p.warning.lines().collect::<Vec<_>>());
        }
        (Err(p), Err(e)) => assert_eq!(p.to_string(), e.to_string()),
        (p, e) => panic!("plain {:?}, linexact {:?}", p.is_ok(), e.is_ok()),
    }
}

#[test]
fn diode_is_not_eligible() {
    let mut c = rc(dc(1.0));
    c.diode("out", "0", 1e-14, 0.02585).unwrap();
    same_as_default(&c, &settings(1e-3, 1e-5, true), "diode is not linear");
}

#[test]
fn charge_element_is_not_eligible() {
    // LoHuWiKa#216: q(v) is a function of the controls, not a capacitance.
    let mut c = rc(dc(1.0));
    c.charge(
        "out",
        "0",
        &["out"],
        Box::new(|v: &[f64]| 1e-9 * v[0]),
        None,
    )
    .unwrap();
    same_as_default(
        &c,
        &settings(1e-3, 1e-5, true),
        "nonlinear charge is not linear",
    );
}

#[test]
fn capacitor_loop_with_a_source_is_not_eligible() {
    let mut c = rc(dc(1.0));
    c.capacitor("in", "0", 1e-9).unwrap();
    same_as_default(
        &c,
        &settings(1e-3, 1e-5, true),
        "singular matrix (capacitor loop with a voltage source, or inductor cut set with a \
         current source)",
    );
}

#[test]
fn floating_capacitor_loop_is_not_eligible() {
    // `f1`, `f2` hang on capacitors only: no DC path, the operating point is singular.
    let mut c = rc(dc(1.0));
    c.capacitor("out", "f1", 1e-9).unwrap();
    c.capacitor("f1", "f2", 1e-9).unwrap();
    c.capacitor("f2", "out", 1e-9).unwrap();
    same_as_default(
        &c,
        &settings(1e-3, 1e-5, true),
        "singular DC matrix (node without DC path to ground)",
    );
}

#[test]
fn sine_source_is_not_eligible() {
    let w = Waveform {
        sine: true,
        high: 1.0,
        freq: 1e3,
        ..Waveform::default()
    };
    same_as_default(
        &rc(w),
        &settings(1e-3, 1e-5, true),
        "sine source is not piecewise linear",
    );
}

/// Every other reason (LoHuWiKa#355): one element more than [`rc`], which itself has exact steps.
#[test]
fn every_kind_of_element_names_its_reason() {
    type Add = fn(&mut Circuit) -> lohuwika_core::Result<()>;
    let cases: [(&str, Add); 9] = [
        ("pin or load drivers", |c| {
            let first = LoadSegment::constant(0, 1e-3);
            c.load_driver("out", "0", first, 1e-9).map(|_| ())
        }),
        ("monitors or state machines", |c| {
            c.machine_slots(0, &[], 0);
            Ok(())
        }),
        ("junction charges", |c| {
            let d = DiodeParams {
                cjo: 1e-12,
                ..DiodeParams::default()
            };
            c.diode_model("out", "0", &d)
        }),
        ("initial voltages with an operating point", |c| {
            c.initial_voltage("out", 0.5)
        }),
        ("switch is not linear", |c| {
            c.voltage_switch("out", "0", "in", "0", 1.0, 1e6, 0.5, 0.1, false)
        }),
        ("gate driver is not linear", |c| {
            c.gate_driver("in", "g", "in", "0", &GateDriver::default())?;
            c.resistor("g", "0", 1e3)
        }),
        ("saturable inductor is not linear", |c| {
            let curve = InductorCurve::new("L1", &[(0.0, 1e-3), (1.0, 5e-4)])?;
            c.saturable_inductor("out", "0", curve, "")
        }),
        ("behavioural or controlled source is not linear", |c| {
            let f = Box::new(|v: &[f64]| 1e-6 * v[0]);
            c.behavioural_current("out", "0", &["in"], f, "")
        }),
        ("interference source is not piecewise linear", |c| {
            let mains = Waveform {
                special: Some(Interference::mains(1.0, 50.0)),
                ..Waveform::default()
            };
            c.current_wave("out", "0", mains)
        }),
    ];
    let s = settings(1e-4, 1e-6, true);
    for (reason, add) in cases {
        let mut c = rc(dc(1.0));
        assert_eq!(c.run(&s).unwrap().backend, "linexact");
        add(&mut c).unwrap();
        same_as_default(&c, &s, reason);
    }
    // The initial voltage alone does no harm without an operating point.
    let mut c = rc(dc(1.0));
    c.initial_voltage("out", 0.5).unwrap();
    let r = c.run(&settings(1e-4, 1e-6, false)).unwrap();
    assert_eq!((r.backend.as_str(), r.warning.as_str()), ("linexact", ""));
}

/// 400 unknowns are the limit (LoHuWiKa#355): the voltage source has one, each net one.
#[test]
fn the_number_of_unknowns_has_a_limit() {
    let chain = |nets: usize| {
        let mut c = Circuit::new();
        c.voltage("n1", "0", dc(1.0), "").unwrap();
        for k in 1..nets {
            let [a, b] = [k, k + 1].map(|k| format!("n{k}"));
            c.resistor(&a, &b, 1.0).unwrap();
        }
        c.resistor(&format!("n{nets}"), "0", 1.0).unwrap();
        c
    };
    let s = settings(2e-6, 1e-6, true);
    let r = chain(399).run(&s).unwrap();
    assert_eq!((r.backend.as_str(), r.warning.as_str()), ("linexact", ""));
    same_as_default(&chain(400), &s, "more than 400 unknowns");
    // Nothing to solve.
    same_as_default(&Circuit::new(), &s, "empty circuit");
}

/// The rate 1 / (R C) = 1e309 of the circuit is no number, so no step has a finite map
/// (LoHuWiKa#355).
#[test]
fn a_step_without_a_matrix_exponential_is_an_error() {
    let discharge = |ohms: f64, farads: f64| {
        let mut c = Circuit::new();
        c.capacitor("out", "0", farads).unwrap();
        c.resistor("out", "0", ohms).unwrap();
        c.initial_voltage("out", 1.0).unwrap();
        c.run(&settings(1e-3, 1e-3, false))
    };
    let r = discharge(1e3, 1e-6).unwrap();
    assert_eq!((r.backend.as_str(), r.accepted), ("linexact", 1));
    let end = r.samples.last().unwrap().volts[1];
    assert!((end - (-1.0_f64).exp()).abs() <= REL, "{end}");
    let Err(e) = discharge(1e-300, 1e-9) else {
        panic!("no error");
    };
    assert_eq!(
        e.message(),
        "linexact: no matrix exponential for the step 1e-3 s"
    );
}

// ---- settings (LoHuWiKa#347) ------------------------------------------------------------

/// The settings that no solver takes, also for a circuit with exact steps. A thread with a time
/// limit: with `max_step` 0 the old loop never ended.
#[test]
fn invalid_settings_are_refused() {
    let good = settings(1e-3, 1e-5, true);
    let bad = [
        Settings {
            max_step: 0.0,
            ..good.clone()
        },
        Settings {
            max_step: -1e-5,
            ..good.clone()
        },
        Settings {
            max_step: f64::NAN,
            ..good.clone()
        },
        Settings {
            max_step: f64::INFINITY,
            ..good.clone()
        },
        Settings {
            stop: 0.0,
            ..good.clone()
        },
        Settings {
            stop: -1e-3,
            ..good.clone()
        },
        Settings {
            stop: f64::INFINITY,
            ..good.clone()
        },
        Settings {
            abs_tol: 0.0,
            ..good.clone()
        },
        Settings {
            rel_tol: 0.0,
            ..good.clone()
        },
    ];
    for (k, s) in bad.into_iter().enumerate() {
        let (send, receive) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut rows = 0_u32;
            let ran = rc(dc(1.0)).run_stream(&s, &mut String::new(), &mut Limited(&mut rows));
            let _ = send.send((ran.map(|_| ()).map_err(|e| e.message().to_owned()), rows));
        });
        let got = receive.recv_timeout(std::time::Duration::from_secs(20));
        let want = (Err("invalid solver settings".to_owned()), 0);
        assert_eq!(got, Ok(want), "case {k}");
    }
    let r = rc(dc(1.0)).run(&good).unwrap();
    assert_eq!((r.backend.as_str(), r.accepted), ("linexact", 100));
}

/// Counts the rows and ends a run that has far too many.
struct Limited<'a>(&'a mut u32);

impl RowSink for Limited<'_> {
    fn row(&mut self, _row: &[f64]) {
        *self.0 += 1;
    }

    fn restart(&mut self) {}

    fn done(&self) -> bool {
        *self.0 > 100_000
    }
}
