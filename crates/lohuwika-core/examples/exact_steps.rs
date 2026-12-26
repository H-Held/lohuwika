// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#081: run time and largest error of the engine against a prototype that steps the
//! linear part of a circuit with [`ExactStepper`] (phase 1), and of `linexact` (phase 2). Report:
//! `docs/design/081-exact-steps.md`.
//!
//! Usage: `cargo run --release -p lohuwika-core --example exact_steps -- [circuit|all] [runs=7]`.
//! Circuits: `rc_ladder_100`, `lc7`, `dense30`, `buck`, `mixed30`. Prints Markdown tables. The
//! time of every row is the median of `runs` runs after one warm-up run, in milliseconds.
//!
//! - Engine: [`Circuit::run`] with the settings of `lohuwika run` (adaptive trapezoid, predictor
//!   error estimate, compiled solver, `max_step = min(tstep, tstop / 50)`), one thread,
//!   `reltol` swept.
//! - Exact (linear circuit): one [`ExactStepper`] step of `tstep` per output point, the number
//!   of squarings `m` swept (`m = 0` is a plain trapezoid step of `tstep`).
//! - Exact (circuit with diodes): the linear part (all unknowns not tied to a diode by a
//!   diode, a capacitor or a source) is stepped by [`ExactStepper`] with the potentials of the
//!   port nodes as inputs, linear in time over the step; the rest is a trapezoid step with
//!   Newton's method on the remaining unknowns only. Step `tstep / 2^j`, `j` swept.
//! - Prototype trapezoid (circuit with diodes): the same Newton code on the whole circuit
//!   (dense LU), for a comparison inside the prototype.
//!
//! Error: largest difference of any node potential at any output time of the run against the
//! reference. Reference of a linear circuit: steps of `tstep`, and from the last one a jump to
//! any time (powers of two down to `tstep / 2^40`); every step and jump is two
//! [`ExactStepper`] maps with sub-steps near `1e-3` over the rate, extrapolated. Reference of a
//! circuit with diodes: the engine with `reltol = 1e-9`, `abstol = 1e-12`,
//! `max_step = tstep / 8`, linear interpolation; its spread against `reltol = 1e-8` is
//! printed.
//!
//! Linexact: the engine with `.options linexact=1` (`reltol = 1e-4`); a circuit with diodes
//! is not eligible and runs on the normal solver.
#![allow(
    clippy::needless_range_loop,
    clippy::too_many_lines,
    clippy::unwrap_used
)]

use std::collections::HashMap;
use std::time::Instant;

use lohuwika_core::sim::circuit::{Circuit, LteMethod, Settings, SimResult, Waveform};
use lohuwika_core::sim::linear_exact::{ExactStepper, LinearDae};
use lohuwika_core::sim::linear_solver::{LinearBackend, LinearSolver};

/// SPICE GMIN of the engine across every diode.
const GMIN: f64 = 1e-12;

#[derive(Clone)]
enum El {
    R(String, String, f64),
    C(String, String, f64),
    L(String, String, f64),
    V(String, String, Waveform),
    D(String, String, f64, f64),
}

use El::{C, D, L, R, V};

struct Net {
    name: &'static str,
    els: Vec<El>,
    stop: f64,
    tstep: f64,
}

fn s(x: &str) -> String {
    x.to_owned()
}

#[allow(clippy::too_many_arguments)]
fn pulse(low: f64, high: f64, delay: f64, rise: f64, fall: f64, on: f64, period: f64) -> Waveform {
    Waveform {
        pulse: true,
        low,
        high,
        delay,
        rise,
        fall,
        on,
        period,
        ..Waveform::default()
    }
}

/// RC ladder of 100 sections (10 ohm, 1 nF) from a 1 V pulse.
fn rc_ladder_100() -> Net {
    let mut els = vec![V(
        s("in"),
        s("0"),
        pulse(0.0, 1.0, 10e-6, 2e-6, 2e-6, 198e-6, 400e-6),
    )];
    let mut prev = s("in");
    for i in 1..=100 {
        let node = format!("n{i}");
        els.push(R(prev.clone(), node.clone(), 10.0));
        els.push(C(node.clone(), s("0"), 1e-9));
        prev = node;
    }
    Net {
        name: "rc_ladder_100",
        els,
        stop: 1e-3,
        tstep: 1e-6,
    }
}

/// 7th-order Butterworth LC low-pass, 1 MHz, 50 ohm at both ends.
fn lc7() -> Net {
    let g = [0.4450, 1.2470, 1.8019, 2.0000, 1.8019, 1.2470, 0.4450];
    let w = 2.0 * std::f64::consts::PI * 1e6;
    let r0 = 50.0;
    let mut els = vec![
        V(
            s("in"),
            s("0"),
            pulse(0.0, 1.0, 1e-6, 100e-9, 100e-9, 4.9e-6, 10e-6),
        ),
        R(s("in"), s("n1"), r0),
    ];
    let mut node = 1;
    for (k, gk) in g.iter().enumerate() {
        if k % 2 == 0 {
            els.push(C(format!("n{node}"), s("0"), gk / (w * r0)));
        } else {
            els.push(L(format!("n{node}"), format!("n{}", node + 1), gk * r0 / w));
            node += 1;
        }
    }
    els.push(R(format!("n{node}"), s("0"), r0));
    Net {
        name: "lc7",
        els,
        stop: 20e-6,
        tstep: 20e-9,
    }
}

/// Dense RC network of 30 nodes (R and C between every pair), the shape of a reduced model
/// (LoHuWiKa#080 is not on `dev`): driven through 50 ohm at node 1.
fn dense30() -> Net {
    let n = 30;
    let mut els = vec![
        V(
            s("in"),
            s("0"),
            pulse(0.0, 1.0, 1e-9, 0.5e-9, 0.5e-9, 49e-9, 100e-9),
        ),
        R(s("in"), s("m1"), 50.0),
    ];
    for i in 1..=n {
        els.push(R(format!("m{i}"), s("0"), 10e3));
        els.push(C(format!("m{i}"), s("0"), 5e-12));
        for j in i + 1..=n {
            let r = 200.0 * (1 + (7 * i + 13 * j) % 10) as f64;
            let c = 0.5e-12 * (1 + (3 * i + 5 * j) % 7) as f64;
            els.push(R(format!("m{i}"), format!("m{j}"), r));
            els.push(C(format!("m{i}"), format!("m{j}"), c));
        }
    }
    Net {
        name: "dense30",
        els,
        stop: 100e-9,
        tstep: 0.1e-9,
    }
}

/// Buck converter: 12 V pulse source switched by a diode, freewheel diode, RC snubber resistor, LC
/// output filter (10 uH, 10 uF), 2 ohm load. 100 kHz, 50 %.
fn buck() -> Net {
    let els = vec![
        V(
            s("pwm"),
            s("0"),
            pulse(0.0, 12.0, 0.0, 0.2e-6, 0.2e-6, 4.8e-6, 10e-6),
        ),
        D(s("pwm"), s("sw"), 1e-8, 0.03),
        D(s("0"), s("sw"), 1e-8, 0.03),
        R(s("sw"), s("0"), 1e3),
        L(s("sw"), s("out"), 10e-6),
        C(s("out"), s("0"), 10e-6),
        R(s("out"), s("0"), 2.0),
    ];
    Net {
        name: "buck",
        els,
        stop: 400e-6,
        tstep: 0.2e-6,
    }
}

/// Mixed circuit, 30 % of the nodes linear: Cockcroft-Walton multiplier of 10 stages (20
/// diodes, 21 nodes with the source) followed by an RC ladder of 9 sections.
fn mixed30() -> Net {
    let (is, vt, cp) = (1e-12, 0.026, 100e-9);
    let mut els = vec![V(
        s("src"),
        s("0"),
        pulse(0.0, 20.0, 0.0, 0.5e-6, 0.5e-6, 4.5e-6, 10e-6),
    )];
    let mut a_prev = s("src");
    let mut b_prev = s("0");
    for k in 1..=10 {
        let (a, b) = (format!("a{k}"), format!("b{k}"));
        els.push(C(a_prev.clone(), a.clone(), cp));
        els.push(C(b_prev.clone(), b.clone(), cp));
        els.push(D(b_prev.clone(), a.clone(), is, vt));
        els.push(D(a.clone(), b.clone(), is, vt));
        a_prev = a;
        b_prev = b;
    }
    let mut prev = b_prev;
    for i in 1..=9 {
        let node = format!("r{i}");
        els.push(R(prev.clone(), node.clone(), 1e3));
        els.push(C(node.clone(), s("0"), 10e-9));
        prev = node;
    }
    els.push(R(prev, s("0"), 100e3));
    Net {
        name: "mixed30",
        els,
        stop: 500e-6,
        tstep: 0.5e-6,
    }
}

// ---------------------------------------------------------------- engine

fn engine_circuit(net: &Net) -> Circuit {
    let mut c = Circuit::new();
    for e in &net.els {
        match e {
            R(a, b, v) => c.resistor(a, b, *v).unwrap(),
            C(a, b, v) => c.capacitor(a, b, *v).unwrap(),
            L(a, b, v) => c.inductor(a, b, *v, "").unwrap(),
            V(a, b, w) => c.voltage(a, b, w.clone(), "").unwrap(),
            D(a, b, is, vt) => c.diode(a, b, *is, *vt).unwrap(),
        }
    }
    c
}

/// Settings of `lohuwika run` for `.tran tstep tstop` and `.options reltol=<rel_tol>`.
fn engine_settings(net: &Net, rel_tol: f64, stop: f64) -> Settings {
    Settings {
        stop,
        max_step: net.tstep.min(net.stop / 50.0),
        rel_tol,
        adaptive: true,
        lte_method: LteMethod::Predictor,
        newton_max: 10,
        newton_cut: 8.0,
        predict_guess: true,
        compiled: true,
        operating_point: true,
        threads: 1,
        ..Settings::default()
    }
}

/// Node potentials of a run in the node order of `names`.
struct Trace {
    times: Vec<f64>,
    volts: Vec<Vec<f64>>,
}

fn engine_trace(r: &SimResult, names: &[String]) -> Trace {
    let index: Vec<usize> = names
        .iter()
        .map(|n| r.nodes.iter().position(|m| m == n).unwrap())
        .collect();
    Trace {
        times: r.samples.iter().map(|x| x.time).collect(),
        volts: r
            .samples
            .iter()
            .map(|x| index.iter().map(|&i| x.volts[i]).collect())
            .collect(),
    }
}

// ---------------------------------------------------------------- MNA of the prototype

struct Diode {
    a: Option<usize>,
    b: Option<usize>,
    is: f64,
    vt: f64,
}

fn diode_current(d: &Diode, v: f64) -> (f64, f64) {
    let e = lohuwika_math::exp(v / d.vt);
    (d.is * (e - 1.0) + GMIN * v, d.is / d.vt * e + GMIN)
}

/// `C x' + G x + f(x) = B u(t)`, dense, row-major. Unknowns: node potentials, then the branch
/// currents of sources and inductors in element order.
struct Mna {
    n: usize,
    nodes: Vec<String>,
    g: Vec<f64>,
    c: Vec<f64>,
    b: Vec<f64>,
    p: usize,
    waves: Vec<Waveform>,
    diodes: Vec<Diode>,
    /// Unknowns that a diode, a capacitor to such an unknown or a source ties to a diode.
    nonlinear: Vec<bool>,
}

fn build_mna(net: &Net) -> Mna {
    let mut nodes: Vec<String> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut branches = 0;
    let mut waves = Vec::new();
    for e in &net.els {
        let (a, b) = match e {
            R(a, b, _) | C(a, b, _) | L(a, b, _) | V(a, b, _) | D(a, b, _, _) => (a, b),
        };
        for x in [a, b] {
            if x != "0" && !index.contains_key(x) {
                index.insert(x.clone(), nodes.len());
                nodes.push(x.clone());
            }
        }
        if let V(_, _, w) = e {
            waves.push(w.clone());
        }
        if matches!(e, V(..) | L(..)) {
            branches += 1;
        }
    }
    let nn = nodes.len();
    let n = nn + branches;
    let p = waves.len();
    let (mut g, mut c, mut bm) = (vec![0.0; n * n], vec![0.0; n * n], vec![0.0; n * p]);
    let at = |x: &str| if x == "0" { None } else { Some(index[x]) };
    let pair = |m: &mut Vec<f64>, a: Option<usize>, b: Option<usize>, v: f64| {
        if let Some(a) = a {
            m[a * n + a] += v;
        }
        if let Some(b) = b {
            m[b * n + b] += v;
        }
        if let (Some(a), Some(b)) = (a, b) {
            m[a * n + b] -= v;
            m[b * n + a] -= v;
        }
    };
    let mut k = nn;
    let mut col = 0;
    let mut diodes = Vec::new();
    let mut nonlinear = vec![false; n];
    let mut caps = Vec::new();
    let mut sources = Vec::new();
    for e in &net.els {
        match e {
            R(a, b, v) => pair(&mut g, at(a), at(b), 1.0 / v),
            C(a, b, v) => {
                pair(&mut c, at(a), at(b), *v);
                caps.push((at(a), at(b)));
            }
            L(a, b, _) | V(a, b, _) => {
                let (na, nb) = (at(a), at(b));
                let src = matches!(e, V(..));
                if let Some(a) = na {
                    g[a * n + k] += 1.0;
                    g[k * n + a] += if src { 1.0 } else { -1.0 };
                }
                if let Some(b) = nb {
                    g[b * n + k] -= 1.0;
                    g[k * n + b] += if src { -1.0 } else { 1.0 };
                }
                if let L(_, _, l) = e {
                    c[k * n + k] = *l;
                } else {
                    bm[k * p + col] = 1.0;
                    col += 1;
                    sources.push((na, nb, k));
                }
                k += 1;
            }
            D(a, b, is, vt) => {
                let (na, nb) = (at(a), at(b));
                for x in [na, nb].into_iter().flatten() {
                    nonlinear[x] = true;
                }
                diodes.push(Diode {
                    a: na,
                    b: nb,
                    is: *is,
                    vt: *vt,
                });
            }
        }
    }
    // Capacitors to a nonlinear node pull the other node in; sources at a nonlinear node too.
    loop {
        let mut changed = false;
        for &(a, b) in &caps {
            if let (Some(a), Some(b)) = (a, b) {
                if nonlinear[a] != nonlinear[b] {
                    nonlinear[a] = true;
                    nonlinear[b] = true;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
    for &(a, b, k) in &sources {
        if a.is_some_and(|a| nonlinear[a]) || b.is_some_and(|b| nonlinear[b]) {
            nonlinear[k] = true;
        }
    }
    Mna {
        n,
        nodes,
        g,
        c,
        b: bm,
        p,
        waves,
        diodes,
        nonlinear,
    }
}

impl Mna {
    fn inputs(&self, t: f64) -> Vec<f64> {
        self.waves.iter().map(|w| w.at(t)).collect()
    }
}

/// Times where a source has a corner, as multiples of `tstep` (checked).
fn corners(net: &Net) -> Vec<usize> {
    let mut out = vec![0];
    for e in &net.els {
        if let V(_, _, w) = e {
            let mut start = w.delay;
            while start <= net.stop {
                for t in [0.0, w.rise, w.rise + w.on, w.rise + w.on + w.fall] {
                    let x = (start + t) / net.tstep;
                    let k = x.round();
                    assert!((x - k).abs() < 1e-6, "{}: corner off the grid", net.name);
                    out.push(k as usize);
                }
                start += w.period;
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

// ---------------------------------------------------------------- prototype runs

fn dae(mna: &Mna) -> LinearDae {
    LinearDae {
        n: mna.n,
        g: mna.g.clone(),
        c: mna.c.clone(),
        b: mna.b.clone(),
    }
}

/// Linear circuit: one exact step of `tstep` per output point, `m` squarings.
fn exact_linear(net: &Net, m: u32) -> Trace {
    let mna = build_mna(net);
    let st = ExactStepper::new(&dae(&mna), net.tstep, m).unwrap();
    let steps = (net.stop / net.tstep).round() as usize;
    let nn = mna.nodes.len();
    let mut x = vec![0.0; mna.n];
    let mut tr = Trace {
        times: vec![0.0],
        volts: vec![x[..nn].to_vec()],
    };
    let mut u0 = mna.inputs(0.0);
    for k in 1..=steps {
        let t = k as f64 * net.tstep;
        let u1 = mna.inputs(t);
        st.step(&mut x, &u0, &u1);
        u0 = u1;
        tr.times.push(t);
        tr.volts.push(x[..nn].to_vec());
    }
    tr
}

/// Newton's method with SPICE junction limiting for `a y - rhs + s f(y) = 0`; `diodes` index
/// into `y`. Returns the iterations.
fn newton(a: &[f64], rhs: &[f64], diodes: &[Diode], scale: f64, y: &mut [f64]) -> usize {
    let n = y.len();
    let volt = |y: &[f64], d: &Diode| d.a.map_or(0.0, |i| y[i]) - d.b.map_or(0.0, |i| y[i]);
    let mut vd: Vec<f64> = diodes.iter().map(|d| volt(y, d)).collect();
    let mut lu = LinearSolver::new();
    for it in 1..=200 {
        let mut j = a.to_vec();
        let mut r = rhs.to_vec();
        for (d, &v) in diodes.iter().zip(&vd) {
            let (i, gd) = diode_current(d, v);
            let (gs, is) = (scale * gd, scale * (i - gd * v));
            if let Some(p) = d.a {
                j[p * n + p] += gs;
                r[p] -= is;
            }
            if let Some(q) = d.b {
                j[q * n + q] += gs;
                r[q] += is;
            }
            if let (Some(p), Some(q)) = (d.a, d.b) {
                j[p * n + q] -= gs;
                j[q * n + p] -= gs;
            }
        }
        lu.factor(&j, n, &vec![true; n * n], LinearBackend::Dense)
            .unwrap();
        let ynew = lu.solve(r).unwrap();
        let mut limited = false;
        for (d, v) in diodes.iter().zip(vd.iter_mut()) {
            let new = volt(&ynew, d);
            let vcrit = d.vt * lohuwika_math::ln(d.vt / (std::f64::consts::SQRT_2 * d.is));
            let mut lim = new;
            if new > vcrit && (new - *v).abs() > 2.0 * d.vt {
                lim = if *v > 0.0 {
                    let arg = 1.0 + (new - *v) / d.vt;
                    if arg > 0.0 {
                        *v + d.vt * lohuwika_math::ln(arg)
                    } else {
                        vcrit
                    }
                } else {
                    d.vt * lohuwika_math::ln(new / d.vt)
                };
                limited = true;
            }
            *v = lim;
        }
        let mut delta = 0.0_f64;
        for i in 0..n {
            delta = delta.max((ynew[i] - y[i]).abs() / (1.0 + ynew[i].abs()));
        }
        y.copy_from_slice(&ynew);
        if !limited && delta < 1e-12 {
            return it;
        }
    }
    panic!("Newton did not converge");
}

fn residual_f(mna: &Mna, x: &[f64], u: &[f64], rows: &[usize], diodes: &[Diode]) -> Vec<f64> {
    let (n, p) = (mna.n, mna.p);
    let mut f: Vec<f64> = rows
        .iter()
        .map(|&i| {
            let mut acc = 0.0;
            for j in 0..n {
                acc += mna.g[i * n + j] * x[j];
            }
            for j in 0..p {
                acc -= mna.b[i * p + j] * u[j];
            }
            acc
        })
        .collect();
    for d in diodes {
        let v = d.a.map_or(0.0, |i| x[rows[i]]) - d.b.map_or(0.0, |i| x[rows[i]]);
        let (i, _) = diode_current(d, v);
        if let Some(a) = d.a {
            f[a] += i;
        }
        if let Some(b) = d.b {
            f[b] -= i;
        }
    }
    f
}

/// Diodes with indices into the unknowns `rows`.
fn local_diodes(mna: &Mna, rows: &[usize]) -> Vec<Diode> {
    let pos = |x: Option<usize>| x.map(|x| rows.iter().position(|&r| r == x).unwrap());
    mna.diodes
        .iter()
        .map(|d| Diode {
            a: pos(d.a),
            b: pos(d.b),
            is: d.is,
            vt: d.vt,
        })
        .collect()
}

/// Whole circuit, trapezoid with Newton, fixed step `h`.
fn trapezoid(net: &Net, h: f64) -> Trace {
    let mna = build_mna(net);
    let n = mna.n;
    let rows: Vec<usize> = (0..n).collect();
    let diodes = local_diodes(&mna, &rows);
    let steps = (net.stop / h).round() as usize;
    let nn = mna.nodes.len();
    let a: Vec<f64> = (0..n * n).map(|i| mna.c[i] / h + 0.5 * mna.g[i]).collect();
    let mut x = vec![0.0; n];
    let mut u0 = mna.inputs(0.0);
    let mut f0 = residual_f(&mna, &x, &u0, &rows, &diodes);
    let mut tr = Trace {
        times: vec![0.0],
        volts: vec![x[..nn].to_vec()],
    };
    for k in 1..=steps {
        let t = k as f64 * h;
        let u1 = mna.inputs(t);
        let mut rhs = vec![0.0; n];
        for i in 0..n {
            let mut acc = -0.5 * f0[i];
            for j in 0..n {
                acc += mna.c[i * n + j] / h * x[j];
            }
            for j in 0..mna.p {
                acc += 0.5 * mna.b[i * mna.p + j] * u1[j];
            }
            rhs[i] = acc;
        }
        let mut y = x.clone();
        newton(&a, &rhs, &diodes, 0.5, &mut y);
        x = y;
        u0 = u1;
        f0 = residual_f(&mna, &x, &u0, &rows, &diodes);
        tr.times.push(t);
        tr.volts.push(x[..nn].to_vec());
    }
    tr
}

/// Linear part exact (`ExactStepper`, port potentials linear over the step), the rest by
/// trapezoid with Newton; fixed step `h`.
fn exact_coupled(net: &Net, h: f64) -> Trace {
    let mna = build_mna(net);
    let (n, p) = (mna.n, mna.p);
    let nl: Vec<usize> = (0..n).filter(|&i| mna.nonlinear[i]).collect();
    let li: Vec<usize> = (0..n).filter(|&i| !mna.nonlinear[i]).collect();
    let (ln, nnl) = (li.len(), nl.len());
    for &i in &li {
        for &j in &nl {
            assert!(
                mna.c[i * n + j] == 0.0 && mna.c[j * n + i] == 0.0,
                "capacitor across the port"
            );
        }
    }
    // Linear block: C_LL x' + G_LL x = [B_L, -G_LN] [u; y].
    let pw = p + nnl;
    let mut d = LinearDae {
        n: ln,
        g: vec![0.0; ln * ln],
        c: vec![0.0; ln * ln],
        b: vec![0.0; ln * pw],
    };
    for (a, &i) in li.iter().enumerate() {
        for (b, &j) in li.iter().enumerate() {
            d.g[a * ln + b] = mna.g[i * n + j];
            d.c[a * ln + b] = mna.c[i * n + j];
        }
        for j in 0..p {
            d.b[a * pw + j] = mna.b[i * p + j];
        }
        for (b, &j) in nl.iter().enumerate() {
            d.b[a * pw + p + b] = -mna.g[i * n + j];
        }
    }
    let st = ExactStepper::new(&d, h, 16).unwrap();
    // Q_N: answer of the linear block to a unit port potential at the end of the step.
    let mut qn = vec![0.0; ln * nnl];
    let zero_w = vec![0.0; pw];
    for b in 0..nnl {
        let mut w1 = vec![0.0; pw];
        w1[p + b] = 1.0;
        let mut x = vec![0.0; ln];
        st.step(&mut x, &zero_w, &w1);
        for a in 0..ln {
            qn[a * nnl + b] = x[a];
        }
    }
    let g_nl = |a: usize, b: usize| mna.g[nl[a] * n + li[b]];
    // K = G_NL Q_N and the constant part of the Newton matrix.
    let mut jac = vec![0.0; nnl * nnl];
    for a in 0..nnl {
        for b in 0..nnl {
            let mut k = 0.0;
            for c in 0..ln {
                k += g_nl(a, c) * qn[c * nnl + b];
            }
            jac[a * nnl + b] = mna.c[nl[a] * n + nl[b]] / h + 0.5 * (mna.g[nl[a] * n + nl[b]] + k);
        }
    }
    let diodes = local_diodes(&mna, &nl);
    let steps = (net.stop / h).round() as usize;
    let nn = mna.nodes.len();
    let mut x = vec![0.0; n];
    let mut u0 = mna.inputs(0.0);
    let mut f0 = residual_f(&mna, &x, &u0, &nl, &diodes);
    let mut tr = Trace {
        times: vec![0.0],
        volts: vec![x[..nn].to_vec()],
    };
    let mut xl: Vec<f64> = li.iter().map(|&i| x[i]).collect();
    let mut y: Vec<f64> = nl.iter().map(|&i| x[i]).collect();
    for k in 1..=steps {
        let t = k as f64 * h;
        let u1 = mna.inputs(t);
        let mut w0 = u0.clone();
        w0.extend_from_slice(&y);
        let mut w1 = u1.clone();
        w1.resize(pw, 0.0);
        let mut am = xl.clone();
        st.step(&mut am, &w0, &w1);
        let mut rhs = vec![0.0; nnl];
        for a in 0..nnl {
            let mut acc = -0.5 * f0[a];
            for b in 0..nnl {
                acc += mna.c[nl[a] * n + nl[b]] / h * y[b];
            }
            for j in 0..p {
                acc += 0.5 * mna.b[nl[a] * p + j] * u1[j];
            }
            for c in 0..ln {
                acc -= 0.5 * g_nl(a, c) * am[c];
            }
            rhs[a] = acc;
        }
        newton(&jac, &rhs, &diodes, 0.5, &mut y);
        for a in 0..ln {
            let mut acc = am[a];
            for b in 0..nnl {
                acc += qn[a * nnl + b] * y[b];
            }
            xl[a] = acc;
        }
        for (a, &i) in li.iter().enumerate() {
            x[i] = xl[a];
        }
        for (a, &i) in nl.iter().enumerate() {
            x[i] = y[a];
        }
        u0 = u1;
        f0 = residual_f(&mna, &x, &u0, &nl, &diodes);
        tr.times.push(t);
        tr.volts.push(x[..nn].to_vec());
    }
    tr
}

// ---------------------------------------------------------------- references

enum Reference {
    /// Exact states every `tstep` and exact jumps of `tstep * 2^(k - 40)`.
    Linear {
        mna: Mna,
        grid: Vec<Vec<f64>>,
        jumps: Vec<Jump>,
        h: f64,
    },
    /// Tight engine run, linear interpolation between its points.
    Engine {
        trace: Trace,
        /// Difference to a run with a 10 times larger `reltol`: the size of its error.
        spread: f64,
    },
}

const LEVELS: i32 = 40;

/// Exact jump of one step size: two [`ExactStepper`] maps with `m` and `m + 1` squarings,
/// extrapolated (`(4 x_(m+1) - x_m) / 3`) to remove the `s^2` error of the trapezoid sub-step.
/// `m` keeps the sub-step `s` near `1e-3 / rho`: smaller sub-steps lose digits in the squaring.
struct Jump {
    coarse: ExactStepper,
    fine: ExactStepper,
}

impl Jump {
    fn new(d: &LinearDae, h: f64, rho: f64) -> Self {
        let mut m = 0_u32;
        while h * rho * lohuwika_math::powi(0.5, m as i32) > 1e-3 && m < 60 {
            m += 1;
        }
        Self {
            coarse: ExactStepper::new(d, h, m).unwrap(),
            fine: ExactStepper::new(d, h, m + 1).unwrap(),
        }
    }

    fn step(&self, x: &mut [f64], u0: &[f64], u1: &[f64]) {
        let mut a = x.to_vec();
        self.coarse.step(&mut a, u0, u1);
        self.fine.step(x, u0, u1);
        for (x, a) in x.iter_mut().zip(&a) {
            *x = (4.0 * *x - a) / 3.0;
        }
    }
}

/// Rough upper bound of the fastest rate of `C x' + G x = 0`: largest row sum of `|G|` over
/// the smallest positive diagonal entry of `C`.
fn rate_bound(d: &LinearDae) -> f64 {
    let n = d.n;
    let gmax = (0..n)
        .map(|i| (0..n).map(|j| d.g[i * n + j].abs()).sum::<f64>())
        .fold(0.0, f64::max);
    let cmin = (0..n)
        .map(|i| d.c[i * n + i])
        .filter(|c| *c > 0.0)
        .fold(f64::INFINITY, f64::min);
    gmax / cmin
}

fn linear_reference(net: &Net) -> Reference {
    let mna = build_mna(net);
    let d = dae(&mna);
    let rho = rate_bound(&d);
    let jumps: Vec<Jump> = (0..=LEVELS)
        .map(|k| Jump::new(&d, net.tstep * lohuwika_math::powi(2.0, k - LEVELS), rho))
        .collect();
    let steps = (net.stop / net.tstep).round() as usize;
    let mut x = vec![0.0; mna.n];
    let mut grid = vec![x.clone()];
    for k in 0..steps {
        let (t0, t1) = (k as f64 * net.tstep, (k + 1) as f64 * net.tstep);
        jumps[LEVELS as usize].step(&mut x, &mna.inputs(t0), &mna.inputs(t1));
        grid.push(x.clone());
    }
    Reference::Linear {
        mna,
        grid,
        jumps,
        h: net.tstep,
    }
}

/// Engine run with `reltol = 1e-9`, `abstol = 1e-12` and `max_step = tstep / 8`; `spread`
/// is its largest difference to the same run with `reltol = 1e-8`.
fn engine_reference(net: &Net) -> Reference {
    let names = build_mna(net).nodes;
    let tight = |rel: f64| {
        let s = Settings {
            abs_tol: 1e-12,
            max_step: net.tstep / 8.0,
            ..engine_settings(net, rel, net.stop)
        };
        engine_trace(&engine_circuit(net).run(&s).unwrap(), &names)
    };
    let best = Reference::Engine {
        trace: tight(1e-9),
        spread: 0.0,
    };
    let spread = max_error(&tight(1e-8), &best);
    let Reference::Engine { trace, .. } = best else {
        unreachable!()
    };
    Reference::Engine { trace, spread }
}

impl Reference {
    fn at(&self, t: f64) -> Vec<f64> {
        match self {
            Self::Linear {
                mna,
                grid,
                jumps,
                h,
            } => {
                let last = grid.len() - 1;
                let k = ((t / h).floor() as usize).min(last);
                let mut x = grid[k].clone();
                let mut t0 = k as f64 * h;
                let units = ((t - t0) / h * lohuwika_math::powi(2.0, LEVELS)).round() as u64;
                for level in (0..=LEVELS).rev() {
                    let size = 1_u64 << level;
                    if units & size != 0 {
                        let t1 = t0 + h * lohuwika_math::powi(2.0, level - LEVELS);
                        jumps[level as usize].step(&mut x, &mna.inputs(t0), &mna.inputs(t1));
                        t0 = t1;
                    }
                }
                x.truncate(mna.nodes.len());
                x
            }
            Self::Engine { trace, .. } => {
                let k = trace
                    .times
                    .partition_point(|x| *x <= t)
                    .clamp(1, trace.times.len() - 1);
                let (t0, t1) = (trace.times[k - 1], trace.times[k]);
                let w = if t1 > t0 {
                    ((t - t0) / (t1 - t0)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                trace.volts[k - 1]
                    .iter()
                    .zip(&trace.volts[k])
                    .map(|(a, b)| a + w * (b - a))
                    .collect()
            }
        }
    }
}

fn max_error(tr: &Trace, reference: &Reference) -> f64 {
    let mut e = 0.0_f64;
    for (t, v) in tr.times.iter().zip(&tr.volts) {
        let r = reference.at(*t);
        for (a, b) in v.iter().zip(&r) {
            e = e.max((a - b).abs());
        }
    }
    e
}

// ---------------------------------------------------------------- timing and report

fn median_ms<T>(runs: usize, mut f: impl FnMut() -> T) -> (f64, T) {
    let warm = f();
    let mut times: Vec<f64> = (0..runs)
        .map(|_| {
            let t0 = Instant::now();
            let r = f();
            let ms = t0.elapsed().as_secs_f64() * 1e3;
            std::hint::black_box(&r);
            ms
        })
        .collect();
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], warm)
}

struct Row {
    method: &'static str,
    setting: String,
    points: usize,
    error: f64,
    ms: f64,
}

fn bench(net: &Net, runs: usize) {
    let mna = build_mna(net);
    // Checks that every source corner lies on the tstep grid of the fixed-step runs.
    let _ = corners(net);
    let linear = mna.diodes.is_empty();
    let reference = if linear {
        linear_reference(net)
    } else {
        engine_reference(net)
    };
    let names = mna.nodes.clone();
    let mut rows = Vec::new();
    let circuit = engine_circuit(net);
    let (overhead, _) = median_ms(runs, || {
        circuit
            .run(&engine_settings(net, 1e-4, 2.0 * net.tstep))
            .unwrap()
    });
    for rel in [1e-3, 1e-4, 1e-5, 1e-6, 1e-7] {
        let (ms, r) = median_ms(runs, || {
            engine_circuit(net)
                .run(&engine_settings(net, rel, net.stop))
                .unwrap()
        });
        let tr = engine_trace(&r, &names);
        rows.push(Row {
            method: "engine",
            setting: format!("reltol={rel:e}"),
            points: tr.times.len(),
            error: max_error(&tr, &reference),
            ms,
        });
    }
    // Phase 2 (`.options linexact=1`): the engine with exact steps of `max_step`; a circuit
    // with diodes falls back to the normal solver.
    {
        let (ms, r) = median_ms(runs, || {
            let s = Settings {
                linexact: true,
                ..engine_settings(net, 1e-4, net.stop)
            };
            engine_circuit(net).run(&s).unwrap()
        });
        let tr = engine_trace(&r, &names);
        rows.push(Row {
            method: "linexact",
            setting: format!("backend={}", r.backend),
            points: tr.times.len(),
            error: max_error(&tr, &reference),
            ms,
        });
    }
    if linear {
        for m in [0, 2, 4, 6, 8, 10, 12, 14, 16, 20] {
            let (ms, tr) = median_ms(runs, || exact_linear(net, m));
            rows.push(Row {
                method: "exact",
                setting: format!("h=tstep, m={m}"),
                points: tr.times.len(),
                error: max_error(&tr, &reference),
                ms,
            });
        }
    } else {
        for j in 0..=4 {
            let h = net.tstep / f64::from(1_u32 << j);
            let (ms, tr) = median_ms(runs, || exact_coupled(net, h));
            rows.push(Row {
                method: "exact",
                setting: format!("h=tstep/{}", 1 << j),
                points: tr.times.len(),
                error: max_error(&tr, &reference),
                ms,
            });
            let (ms, tr) = median_ms(runs, || trapezoid(net, h));
            rows.push(Row {
                method: "proto-trap",
                setting: format!("h=tstep/{}", 1 << j),
                points: tr.times.len(),
                error: max_error(&tr, &reference),
                ms,
            });
        }
    }
    let lin = mna.nonlinear.iter().filter(|x| !**x).count();
    println!(
        "### {} ({} unknowns, {} linear; stop {:e} s, tstep {:e} s)",
        net.name, mna.n, lin, net.stop, net.tstep
    );
    println!();
    if let Reference::Engine { spread, .. } = &reference {
        println!("Reference error estimate (difference to reltol=1e-8): {spread:.2e} V");
        println!();
    }
    println!("Engine fixed cost (run to 2 tstep): {overhead:.3} ms");
    println!();
    println!("| method | setting | points | max error (V) | median ms |");
    println!("|---|---|---|---|---|");
    for r in &rows {
        println!(
            "| {} | {} | {} | {:.2e} | {:.3} |",
            r.method, r.setting, r.points, r.error, r.ms
        );
    }
    println!();
    println!("| target | engine ms | exact ms | exact setting | run time change | linexact ms | linexact change |");
    println!("|---|---|---|---|---|---|---|");
    for (label, rel) in [("engine reltol=1e-4", 1e-4), ("engine reltol=1e-6", 1e-6)] {
        let target = rows
            .iter()
            .find(|r| r.method == "engine" && r.setting == format!("reltol={rel:e}"))
            .map_or(f64::NAN, |r| r.error);
        let best = |m: &str| {
            rows.iter()
                .filter(|r| r.method == m && r.error <= target)
                .min_by(|a, b| a.ms.total_cmp(&b.ms))
        };
        let (eng, ex, lx) = (best("engine"), best("exact"), best("linexact"));
        let lin_text = match (eng, lx) {
            (Some(e), Some(x)) => format!("{:.3} | {:+.0} %", x.ms, (x.ms / e.ms - 1.0) * 100.0),
            _ => "not reached | -".to_string(),
        };
        match (eng, ex) {
            (Some(e), Some(x)) => println!(
                "| {label}: {target:.2e} V | {:.3} | {:.3} | {} | {:+.0} % | {lin_text} |",
                e.ms,
                x.ms,
                x.setting,
                (x.ms / e.ms - 1.0) * 100.0
            ),
            (Some(e), None) => println!(
                "| {label}: {target:.2e} V | {:.3} | not reached | - | - | {lin_text} |",
                e.ms
            ),
            _ => println!("| {label}: {target:.2e} V | - | - | - | - | - | - |"),
        }
    }
    println!();
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let which = args.get(1).map_or("all", String::as_str);
    let runs: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(7);
    let nets: Vec<fn() -> Net> = vec![rc_ladder_100, lc7, dense30, buck, mixed30];
    let mut found = false;
    for make in nets {
        let net = make();
        if which == "all" || which == net.name {
            found = true;
            bench(&net, runs);
        }
    }
    if !found {
        eprintln!("unknown circuit '{which}'");
        std::process::exit(2);
    }
}
