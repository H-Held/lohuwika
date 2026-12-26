// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#080 eval C5, C6 (R4): the reduced model of `lohuwika layout peec` in `lohuwika run`
//! against the full PEEC network.
//!
//! Reference: the exact response of the unreduced network, by mesh analysis (independent of the
//! nodal form of the reduction): spanning tree, one loop current per other segment,
//! `M ẏ + K y = f(t)` with `M = Nᵀ L N`, `K = Nᵀ R N`, solved mode by mode in closed form for a
//! smooth current step `u = (1 - cos(π t / tr)) / 2` A up to `tr`, 1 A after it.
//!
//! Limit at time `t` (TESTING.md, "Exact solutions", plus the model error of the report):
//! `ε · max|v| + reltol · |v| + abstol + h² / 2 · M2 + t · h² · 2/9 · M3`, `ε = 10^(dB / 20) - 1`
//! from `max_error_db` of the report (rounded up by half its last decimal), `M2`, `M3` the
//! largest second and third derivative of the exact voltage. The run uses `method=gear`: a
//! current source into an inductive port makes the trapezoid ring with a constant amplitude
//! (seen: ±10 mV, 25 % of the first value, until the end of the rise); Gear (BDF2) damps it, so
//! its error constant 2/9 replaces the 1/12 of the trapezoid.

mod support;

use lohuwika_layout::peec::prima::{self, Full};
use lohuwika_layout::{board, config};
use lohuwika_math::krylov::symmetric_eigen;
use lohuwika_math::{cos, exp, powf, powi, sin};
use serde_json::Value;
use support::{cli, Scratch, Table};

const BOARD: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lohuwika-layout/tests/fixtures/prima_two_port.kicad_pcb"
);
const PORTS: &str = "J1.1:J2.1,J3.1:J2.1";
const CONFIG: &str = "[hf]\npeec_grid_mm = 1.0\n";
/// Solver tolerances of the netlist (`.options`).
const RELTOL: f64 = 1e-6;
const ABSTOL: f64 = 1e-9;
/// Local error constant of the second-order Gear (BDF2) method: `2/9 · h³ · y'''`.
const GEAR: f64 = 2.0 / 9.0;
/// Rise time of the step, largest time step and end of the run, s.
const RISE: f64 = 2e-9;
const H: f64 = 5e-11;
const STOP: f64 = 4e-8;

/// Exact port voltages of the full network for the current step into port 1, port 2 open.
struct Exact {
    /// Per mode: rate, input weights of `u` and `u̇`.
    lambda: Vec<f64>,
    g: Vec<f64>,
    h: Vec<f64>,
    /// Per port: weights of `u`, `u̇`, and per mode of `z`, `ż`.
    a: Vec<f64>,
    b: Vec<f64>,
    cr: Vec<Vec<f64>>,
    cl: Vec<Vec<f64>>,
}

/// Lower Cholesky factor (row-major) of an SPD matrix.
fn cholesky(m: &[f64], n: usize) -> Vec<f64> {
    let mut l = vec![0.0; n * n];
    for i in 0..n {
        for j in 0..=i {
            let s: f64 = m[i * n + j] - (0..j).map(|k| l[i * n + k] * l[j * n + k]).sum::<f64>();
            l[i * n + j] = if i == j {
                assert!(s > 0.0, "mesh inductance not positive definite");
                s.sqrt()
            } else {
                s / l[j * n + j]
            };
        }
    }
    l
}

/// `L⁻¹ x` for a lower triangle.
fn forward(l: &[f64], n: usize, x: &[f64]) -> Vec<f64> {
    let mut y = x.to_vec();
    for i in 0..n {
        let s: f64 = (0..i).map(|k| l[i * n + k] * y[k]).sum();
        y[i] = (y[i] - s) / l[i * n + i];
    }
    y
}

impl Exact {
    fn new(full: &Full) -> Self {
        let nb = full.segments.len();
        let root = full.nodes; // all references are one node
        let node = |n: usize| if n == usize::MAX { root } else { n };
        let nn = root + 1;
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nn];
        for (k, s) in full.segments.iter().enumerate() {
            adj[node(s.0)].push(k);
            adj[node(s.1)].push(k);
        }
        // Spanning tree by breadth-first search from the reference.
        let mut parent_edge = vec![usize::MAX; nn];
        let mut parent = vec![usize::MAX; nn];
        let mut order = vec![root];
        let mut seen = vec![false; nn];
        seen[root] = true;
        let mut tree = vec![false; nb];
        let mut i = 0;
        while i < order.len() {
            let n = order[i];
            for &k in &adj[n] {
                let (a, b) = (node(full.segments[k].0), node(full.segments[k].1));
                let o = if a == n { b } else { a };
                if !seen[o] {
                    seen[o] = true;
                    parent[o] = n;
                    parent_edge[o] = k;
                    tree[k] = true;
                    order.push(o);
                }
            }
            i += 1;
        }
        assert_eq!(order.len(), nn, "network connected");
        // Tree currents for injections `inj` (sum 0 with the reference): subtree sums.
        let flow = |inj: &[f64]| -> Vec<f64> {
            let mut sub = inj.to_vec();
            let mut f = vec![0.0; nb];
            for &c in order.iter().skip(1).rev() {
                let k = parent_edge[c];
                f[k] = if node(full.segments[k].0) == c {
                    sub[c]
                } else {
                    -sub[c]
                };
                let p = parent[c];
                sub[p] += sub[c];
            }
            f
        };
        let port = |j: usize| {
            let mut inj = vec![0.0; nn];
            let (p, m) = full.port_nodes[j];
            inj[node(p)] += 1.0;
            inj[node(m)] -= 1.0;
            flow(&inj)
        };
        let ports: Vec<Vec<f64>> = (0..full.ports.len()).map(port).collect();
        // Loops: every other segment with the tree path back.
        let mut loops: Vec<Vec<f64>> = Vec::new();
        for (k, s) in full.segments.iter().enumerate().filter(|(k, _)| !tree[*k]) {
            let mut inj = vec![0.0; nn];
            inj[node(s.1)] += 1.0;
            inj[node(s.0)] -= 1.0;
            let mut v = flow(&inj);
            v[k] += 1.0;
            loops.push(v);
        }
        let m = loops.len();
        let l = |i: usize, j: usize| {
            let (a, b) = (i.max(j), i.min(j));
            full.inductance[a * (a + 1) / 2 + b]
        };
        let lx = |x: &[f64]| -> Vec<f64> {
            (0..nb)
                .map(|i| (0..nb).map(|j| l(i, j) * x[j]).sum())
                .collect()
        };
        let rx = |x: &[f64]| -> Vec<f64> {
            x.iter().zip(&full.segments).map(|(v, s)| v * s.2).collect()
        };
        let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f64>();
        let ln: Vec<Vec<f64>> = loops.iter().map(|v| lx(v)).collect();
        let rn: Vec<Vec<f64>> = loops.iter().map(|v| rx(v)).collect();
        let mut mm = vec![0.0; m * m];
        let mut kk = vec![0.0; m * m];
        for i in 0..m {
            for j in 0..m {
                mm[i * m + j] = dot(&loops[i], &ln[j]);
                kk[i * m + j] = dot(&loops[i], &rn[j]);
            }
        }
        // M = U Uᵀ, S = U⁻¹ K U⁻ᵀ = Q Λ Qᵀ, z = Qᵀ Uᵀ y.
        let u = cholesky(&mm, m);
        let mut ukt = vec![0.0; m * m]; // U⁻¹ K, then U⁻¹ (U⁻¹ K)ᵀ
        for j in 0..m {
            let col: Vec<f64> = (0..m).map(|i| kk[i * m + j]).collect();
            let y = forward(&u, m, &col);
            for i in 0..m {
                ukt[i * m + j] = y[i];
            }
        }
        let mut s = vec![0.0; m * m];
        for j in 0..m {
            let row: Vec<f64> = (0..m).map(|i| ukt[j * m + i]).collect();
            let y = forward(&u, m, &row);
            for i in 0..m {
                s[i * m + j] = y[i];
            }
        }
        let (lambda, q) = symmetric_eigen(&s, m).expect("eigen");
        // Mode weights of a loop-space vector w (as in Nᵀ x): Qᵀ U⁻¹ w.
        let modal = |w: &[f64]| -> Vec<f64> {
            let y = forward(&u, m, w);
            (0..m)
                .map(|k| (0..m).map(|i| q[i * m + k] * y[i]).sum())
                .collect()
        };
        let p1 = &ports[0];
        let (rp1, lp1) = (rx(p1), lx(p1));
        let f0: Vec<f64> = loops.iter().map(|v| -dot(v, &rp1)).collect();
        let f1: Vec<f64> = loops.iter().map(|v| -dot(v, &lp1)).collect();
        let (g, h) = (modal(&f0), modal(&f1));
        let mut a = Vec::new();
        let mut b = Vec::new();
        let mut cr = Vec::new();
        let mut cl = Vec::new();
        for pj in &ports {
            a.push(dot(pj, &rp1));
            b.push(dot(pj, &lp1));
            // v_j ⊃ P_jᵀ R N y = (Nᵀ R P_j)ᵀ y and y = U⁻ᵀ Q z: weight Qᵀ U⁻¹ Nᵀ R P_j.
            let (rpj, lpj) = (rx(pj), lx(pj));
            let nr: Vec<f64> = loops.iter().map(|v| dot(v, &rpj)).collect();
            let nl: Vec<f64> = loops.iter().map(|v| dot(v, &lpj)).collect();
            cr.push(modal(&nr));
            cl.push(modal(&nl));
        }
        assert!(lambda.iter().all(|x| *x > 0.0));
        Self {
            lambda,
            g,
            h,
            a,
            b,
            cr,
            cl,
        }
    }

    /// Derivative `k` (0 to 4) of the input at `t`.
    fn input(t: f64, k: usize) -> f64 {
        let w = std::f64::consts::PI / RISE;
        if t >= RISE {
            return if k == 0 { 1.0 } else { 0.0 };
        }
        let (c, s) = (cos(w * t), sin(w * t));
        let wk = powi(w, k as i32);
        0.5 * match k {
            0 => 1.0 - c,
            1 => wk * s,
            2 => wk * c,
            3 => -wk * s,
            _ => -wk * c,
        }
    }

    /// Derivative `k` (0 to 4) of mode `i` at `t`.
    fn mode(&self, i: usize, t: f64, k: usize) -> f64 {
        let (lam, g, h) = (self.lambda[i], self.g[i], self.h[i]);
        let w = std::f64::consts::PI / RISE;
        // ż + λ z = g u + h u̇ = a0 + b cos + c sin up to the rise time.
        let (a0, b, c) = (0.5 * g, -0.5 * g, 0.5 * h * w);
        let den = lam * lam + w * w;
        let (bb, cc) = ((lam * b - w * c) / den, (lam * c + w * b) / den);
        let c0 = -(a0 / lam + bb);
        let sinus = |t: f64, k: usize| {
            // k-th derivative of bb cos(wt) + cc sin(wt).
            let (cs, sn) = (cos(w * t), sin(w * t));
            let wk = powi(w, k as i32);
            wk * match k % 4 {
                0 => bb * cs + cc * sn,
                1 => -bb * sn + cc * cs,
                2 => -bb * cs - cc * sn,
                _ => bb * sn - cc * cs,
            }
        };
        let decay = |coef: f64, tau: f64, k: usize| coef * powi(-lam, k as i32) * exp(-lam * tau);
        if t <= RISE {
            let base = if k == 0 { a0 / lam } else { 0.0 };
            base + sinus(t, k) + decay(c0, t, k)
        } else {
            let end = a0 / lam + sinus(RISE, 0) + decay(c0, RISE, 0);
            let zinf = g / lam;
            let base = if k == 0 { zinf } else { 0.0 };
            base + decay(end - zinf, t - RISE, k)
        }
    }

    /// Derivative `k` (0 to 3) of the voltage of port `j` at `t`.
    fn voltage(&self, j: usize, t: f64, k: usize) -> f64 {
        let mut v = self.a[j] * Self::input(t, k) + self.b[j] * Self::input(t, k + 1);
        for i in 0..self.lambda.len() {
            v += self.cr[j][i] * self.mode(i, t, k) + self.cl[j][i] * self.mode(i, t, k + 1);
        }
        v
    }
}

fn full_network(s: &mut Scratch) -> Full {
    let cfg = s.write("lohuwika-layout.toml", CONFIG);
    let (b, _) = board::read(std::path::Path::new(BOARD)).expect("board");
    let cfg = config::load(
        Some(std::path::Path::new(&cfg)),
        std::path::Path::new(BOARD),
    )
    .expect("config");
    prima::full_network(&b, &cfg, PORTS).expect("network")
}

/// Reduce with the CLI; the reported error in dB.
fn reduce(s: &mut Scratch, order: &str) -> f64 {
    let cfg = s.write("lohuwika-layout.toml", CONFIG);
    let model = s.path(&format!("m{order}.cir"));
    let model = model.to_string_lossy();
    let args = [
        "layout", "peec", BOARD, "--config", &cfg, "--reduce", order, "--ports", PORTS, "-o",
        &model, "--json",
    ];
    let r = cli(&args);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let v: Value = serde_json::from_str(&r.out).expect("JSON");
    v["results"]["max_error_db"].as_f64().expect("error")
}

/// Run the step through the model `m<order>.cir`: time, v(port 1), v(port 2).
fn simulate(s: &mut Scratch, order: &str) -> Table {
    let net = format!(
        "step into port 1\n.include m{order}.cir\n\
         B1 0 in i=time < {RISE} ? 0.5*(1-cos(pi*time/{RISE})) : 1\n\
         X1 in 0 tap peec_m{order}\n\
         .options reltol={RELTOL} abstol={ABSTOL} method=gear\n.tran {H} {STOP} 0 {H} uic\n.end\n"
    );
    let path = s.write(&format!("step{order}.cir"), &net);
    let r = cli(&["run", &path]);
    assert_eq!(r.code, 0, "{}", r.err);
    Table::parse(&r.out)
}

/// The first time point outside the limit, or `None`.
fn compare(exact: &Exact, table: &Table, db: f64) -> Option<String> {
    let eps = powf(10.0, (db + 0.00005) / 20.0) - 1.0;
    let time = table.col("time");
    assert!(time.len() >= 400, "{} points", time.len());
    for (j, col) in ["v(in)", "v(tap)"].into_iter().enumerate() {
        // Largest |v|, |v''|, |v'''| on a fine grid and on both sides of the kinks.
        let mut grid: Vec<f64> = (0..=4000).map(|k| STOP * k as f64 / 4000.0).collect();
        grid.extend([0.0, RISE * (1.0 - 1e-12), RISE * (1.0 + 1e-12)]);
        let top = |k: usize| {
            grid.iter()
                .map(|t| exact.voltage(j, *t, k).abs())
                .fold(0.0, f64::max)
        };
        let (vmax, m2, m3) = (top(0), top(2), top(3));
        for (&t, &got) in time.iter().zip(table.col(col)) {
            let want = exact.voltage(j, t, 0);
            let limit = eps * vmax
                + RELTOL * want.abs()
                + ABSTOL
                + H * H / 2.0 * m2
                + t * H * H * GEAR * m3;
            let diff = (got - want).abs();
            if diff.is_nan() || diff > limit {
                return Some(format!(
                    "PRIMA: {col}: t={t}, expected={want}, got={got}, limit={limit}"
                ));
            }
        }
    }
    None
}

/// C5 (R4): step into port 1, 20 states: the port voltages of `lohuwika run` equal the exact
/// response of the full network within the reported error.
#[test]
fn c5_step_response_of_the_reduced_model_matches_the_network() {
    let mut s = Scratch::new();
    let exact = Exact::new(&full_network(&mut s));
    let db = reduce(&mut s, "20");
    let table = simulate(&mut s, "20");
    if let Some(e) = compare(&exact, &table, db) {
        panic!("{e}");
    }
    // The step is seen: about 2.6 V during the rise, R·1 A = 8 mV at the end.
    let v = table.col("v(in)");
    let peak = v.iter().fold(0.0f64, |m, x| m.max(*x));
    assert!(peak > 1.0 && *v.last().expect("rows") < 0.01, "{peak}");
}

/// C6 (R3, R4): 2 states are too small: more than 3 dB reported, and the C5 comparison (with
/// the limit of the 20-state model) fails.
#[test]
fn c6_too_small_model_fails_the_step_comparison() {
    let mut s = Scratch::new();
    let exact = Exact::new(&full_network(&mut s));
    let good = reduce(&mut s, "20");
    let db = reduce(&mut s, "2");
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lohuwika-layout/tests/data/prima_limits.txt"
    );
    let text = std::fs::read_to_string(path).expect("limits");
    let c6: f64 = text
        .lines()
        .find_map(|l| l.strip_prefix("c6_error_db = "))
        .and_then(|v| v.trim().parse().ok())
        .expect("c6_error_db");
    assert!(db > c6, "{db} dB");
    let table = simulate(&mut s, "2");
    let e = compare(&exact, &table, good).expect("the 2-state model must fail");
    assert!(e.starts_with("PRIMA: v(in): t="), "{e}");
}
