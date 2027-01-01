// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Exact time steps of a linear circuit (LoHuWiKa#081, [`Settings::linexact`],
//! `.options linexact=1`). Report and measurement: `docs/design/081-exact-steps.md`.
//!
//! The circuit is `C x' + G x = B u(t)` with dense matrices. Its state is `q = (C x)_S`, the
//! charges and fluxes of a set `S` of independent rows of `C`; the other unknowns follow from
//! `q` and `u` (`x = X_q q + X_u u`, the circuit has index 1). So `q' = A q + B_q u`, and a step
//! of `h` with `u` linear inside it is exact:
//!
//! `exp([[A h, B_q h, 0], [0, 0, I], [0, 0, 0]]) = [[Phi, G1, G2], [0, I, I], [0, 0, I]]`,
//! `q(t + h) = Phi q + G1 u0 + G2 (u1 - u0)`,
//!
//! with the matrix exponential of [`lohuwika_math::expm`] (Padé (13, 13), scaling and
//! squaring). Steps end at every source corner and breakpoint, else after `max_step`. One map
//! per step size, at most [`CACHE`] of them. A jump of a source moves only the algebraic
//! unknowns: `q` stays.
//!
//! Only whole circuits of resistors, capacitors, inductors (also coupled) and independent
//! sources that are piecewise linear in time are stepped this way. Anything else runs on the
//! normal solvers with the notice `linexact: circuit not eligible: <reason>`.

use std::collections::HashMap;

use super::device::Kind;
use super::transient::{check_settings, Counts, INVALID_SETTINGS};
use super::waveform::{reached_periodic, Waveform};
use super::{Circuit, Settings, SimResult};
use crate::error::{invalid, Error, Result};
use crate::sim::linear_solver::{LinearBackend, LinearSolver};

/// Largest number of step maps kept; one more clears the cache.
pub(crate) const CACHE: usize = 64;
/// Largest number of unknowns: the maps are dense matrices.
pub(crate) const MAX_UNKNOWNS: usize = 400;
/// Relative size below which a pivot of the rank test counts as zero.
const RANK_TOL: f64 = 1e-10;

/// Value of one input column.
enum Input<'a> {
    Wave(&'a Waveform),
    Fixed(f64),
}

impl Input<'_> {
    fn at(&self, t: f64) -> f64 {
        match self {
            Self::Wave(w) => w.at(t),
            Self::Fixed(v) => *v,
        }
    }
}

/// Matrices of an eligible circuit.
pub(super) struct Plan<'a> {
    circuit: &'a Circuit,
    /// Unknowns `n`, states `r`, input columns `p`.
    n: usize,
    r: usize,
    p: usize,
    inputs: Vec<Input<'a>>,
    waves: Vec<&'a Waveform>,
    /// Unknowns of the probed currents, in the order of [`Circuit::current_names`].
    probes: Vec<usize>,
    /// Node unknowns (all nodes but ground).
    nodes: usize,
    /// `G`, `B` for the operating point; `C_S` (`r x n`) for the state of a solution.
    g: Vec<f64>,
    b: Vec<f64>,
    cs: Vec<f64>,
    /// `x = X_q q + X_u u`: `n x r` and `n x p`.
    xq: Vec<f64>,
    xu: Vec<f64>,
    /// `q' = A q + B_q u`: `r x r` and `r x p`.
    a: Vec<f64>,
    bq: Vec<f64>,
}

/// Exact map of one step: `q1 = Phi q0 + G1 u0 + G2 (u1 - u0)`.
struct Map {
    phi: Vec<f64>,
    g1: Vec<f64>,
    g2: Vec<f64>,
}

/// `y = m x` for row-major `m` (`rows x x.len()`), added to `y`.
fn add_product(y: &mut [f64], m: &[f64], x: &[f64]) {
    let cols = x.len();
    for (i, yi) in y.iter_mut().enumerate() {
        let row = &m[i * cols..(i + 1) * cols];
        *yi += row.iter().zip(x).map(|(a, b)| a * b).sum::<f64>();
    }
}

fn kind_name(d: &super::device::Device) -> &'static str {
    match d.kind() {
        Kind::D => "diode",
        Kind::Nmos | Kind::Pmos => "MOSFET",
        Kind::Npn | Kind::Pnp => "bipolar transistor",
        Kind::Sw => "switch",
        Kind::Drv => "gate driver",
        Kind::Led => "LED strand",
        Kind::Bi | Kind::Bv => "behavioural or controlled source",
        Kind::Charge => "nonlinear charge",
        Kind::L => "saturable inductor",
        Kind::R | Kind::C | Kind::V | Kind::I => "device",
    }
}

/// Why a source is not piecewise linear, if it is not.
/// Jumps are allowed: the algebraic unknowns follow them (see [`Plan::run`]).
fn wave_problem(w: &Waveform) -> Option<&'static str> {
    if w.special.is_some() {
        return Some("interference source is not piecewise linear");
    }
    if w.sine {
        return Some("sine source is not piecewise linear");
    }
    None
}

/// Rank-revealing elimination of the rows of `m` (`rows x n`, row-major), each row scaled to
/// a largest entry of 1. Returns the indices of rows that are linearly independent and a basis
/// of the vectors `y` with `y^T m = 0`.
fn row_basis(m: &[f64], rows: usize, n: usize) -> (Vec<usize>, Vec<Vec<f64>>) {
    // Work on the transpose: columns of `t` are the rows of `m`.
    let mut t = vec![0.0; n * rows];
    for r in 0..rows {
        let scale = (0..n).map(|j| m[r * n + j].abs()).fold(0.0, f64::max);
        let s = if scale > 0.0 { 1.0 / scale } else { 0.0 };
        for j in 0..n {
            t[j * rows + r] = m[r * n + j] * s;
        }
    }
    let mut pivots: Vec<usize> = Vec::new();
    let mut row = 0;
    for col in 0..rows {
        if row == n {
            break;
        }
        let (best, size) = (row..n)
            .map(|i| (i, t[i * rows + col].abs()))
            .fold((row, 0.0), |a, b| if b.1 > a.1 { b } else { a });
        if size <= RANK_TOL {
            continue;
        }
        for j in 0..rows {
            t.swap(row * rows + j, best * rows + j);
        }
        let p = t[row * rows + col];
        for j in 0..rows {
            t[row * rows + j] /= p;
        }
        for i in 0..n {
            if i != row {
                let f = t[i * rows + col];
                if f != 0.0 {
                    for j in 0..rows {
                        t[i * rows + j] -= f * t[row * rows + j];
                    }
                }
            }
        }
        pivots.push(col);
        row += 1;
    }
    // Null space of `t` from its reduced form, scaled back to the rows of `m`.
    let mut null = Vec::new();
    for free in (0..rows).filter(|c| !pivots.contains(c)) {
        let mut y = vec![0.0; rows];
        y[free] = 1.0;
        for (k, &p) in pivots.iter().enumerate() {
            y[p] = -t[k * rows + free];
        }
        for r in 0..rows {
            let scale = (0..n).map(|j| m[r * n + j].abs()).fold(0.0, f64::max);
            if scale > 0.0 {
                y[r] /= scale;
            }
        }
        null.push(y);
    }
    (pivots, null)
}

/// `m` (`n x n`) has full rank by [`row_basis`].
fn regular(m: &[f64], n: usize) -> bool {
    row_basis(m, n, n).0.len() == n
}

fn factor(m: &[f64], n: usize) -> Result<LinearSolver> {
    let mut lu = LinearSolver::new();
    lu.factor(m, n, &vec![true; n * n], LinearBackend::Dense)?;
    Ok(lu)
}

impl<'a> Plan<'a> {
    /// The matrices of `circuit`, or why it is not eligible.
    pub(super) fn new(circuit: &'a Circuit, cfg: &Settings) -> std::result::Result<Self, String> {
        let c = circuit;
        if !c.drivers.is_empty() || !c.pins.is_empty() {
            return Err("pin or load drivers".into());
        }
        if !c.monitors.is_empty() || !c.machines.is_empty() || !c.slots.is_empty() {
            return Err("monitors or state machines".into());
        }
        if !c.junctions.is_empty() {
            return Err("junction charges".into());
        }
        if cfg.operating_point && !c.initial.is_empty() {
            return Err("initial voltages with an operating point".into());
        }
        let nodes = c.names.len().saturating_sub(1);
        let mut branch = vec![usize::MAX; c.devices.len()];
        let mut n = nodes;
        let mut inputs = Vec::new();
        let mut waves = Vec::new();
        for (i, d) in c.devices.iter().enumerate() {
            match d.kind() {
                Kind::R | Kind::C => {}
                Kind::L if d.curve.is_none() => {
                    branch[i] = n;
                    n += 1;
                }
                Kind::V => {
                    if let Some(why) = wave_problem(&d.wave) {
                        return Err(why.into());
                    }
                    branch[i] = n;
                    n += 1;
                    inputs.push(Input::Wave(&d.wave));
                    waves.push(&d.wave);
                }
                Kind::I if d.drive.is_none() => {
                    if d.shaped {
                        if let Some(why) = wave_problem(&d.wave) {
                            return Err(why.into());
                        }
                        inputs.push(Input::Wave(&d.wave));
                        waves.push(&d.wave);
                    } else {
                        inputs.push(Input::Fixed(d.v));
                    }
                }
                Kind::I => return Err("pin or load drivers".into()),
                _ => return Err(format!("{} is not linear", kind_name(d))),
            }
        }
        if n == 0 {
            return Err("empty circuit".into());
        }
        if n > MAX_UNKNOWNS {
            return Err(format!("more than {MAX_UNKNOWNS} unknowns"));
        }
        let p = inputs.len();
        let (mut g, mut cm, mut b) = (vec![0.0; n * n], vec![0.0; n * n], vec![0.0; n * p]);
        let row = |k: usize| k.checked_sub(1);
        let pair = |m: &mut Vec<f64>, a: usize, b: usize, v: f64| {
            if let Some(a) = row(a) {
                m[a * n + a] += v;
            }
            if let Some(b) = row(b) {
                m[b * n + b] += v;
            }
            if let (Some(a), Some(b)) = (row(a), row(b)) {
                m[a * n + b] -= v;
                m[b * n + a] -= v;
            }
        };
        let mut col = 0;
        for (i, d) in c.devices.iter().enumerate() {
            match d.kind() {
                Kind::R => pair(&mut g, d.a, d.b, 1.0 / d.v),
                Kind::C => pair(&mut cm, d.a, d.b, d.v),
                Kind::L | Kind::V => {
                    let k = branch[i];
                    if let Some(a) = row(d.a) {
                        g[a * n + k] += 1.0;
                        g[k * n + a] += 1.0;
                    }
                    if let Some(bn) = row(d.b) {
                        g[bn * n + k] -= 1.0;
                        g[k * n + bn] -= 1.0;
                    }
                    if d.kind() == Kind::L {
                        // v_a - v_b - L i' = 0, as the stamp of the transient solver.
                        cm[k * n + k] = -d.v;
                    } else {
                        b[k * p + col] = 1.0;
                        col += 1;
                    }
                }
                Kind::I => {
                    // The source current flows from `a` through the source to `b`.
                    if let Some(a) = row(d.a) {
                        b[a * p + col] -= 1.0;
                    }
                    if let Some(bn) = row(d.b) {
                        b[bn * p + col] += 1.0;
                    }
                    col += 1;
                }
                _ => {}
            }
        }
        for cp in &c.couplings {
            let (k1, k2) = (branch[cp.l1], branch[cp.l2]);
            cm[k1 * n + k2] -= cp.m;
            cm[k2 * n + k1] -= cp.m;
        }
        let probes = c
            .devices
            .iter()
            .enumerate()
            .filter(|(_, d)| d.is_probed())
            .map(|(i, _)| branch[i])
            .collect();
        // K = [C_S; N^T G]: x from the state q and the algebraic rows N^T (G x - B u) = 0.
        let (rows, null) = row_basis(&cm, n, n);
        let r = rows.len();
        let mut k = vec![0.0; n * n];
        let mut cs = vec![0.0; r * n];
        for (i, &s) in rows.iter().enumerate() {
            k[i * n..(i + 1) * n].copy_from_slice(&cm[s * n..(s + 1) * n]);
            cs[i * n..(i + 1) * n].copy_from_slice(&cm[s * n..(s + 1) * n]);
        }
        let mut nb = vec![0.0; null.len() * p];
        for (i, y) in null.iter().enumerate() {
            let at = (r + i) * n;
            for j in 0..n {
                k[at + j] = (0..n).map(|l| y[l] * g[l * n + j]).sum();
            }
            for j in 0..p {
                nb[i * p + j] = (0..n).map(|l| y[l] * b[l * p + j]).sum();
            }
        }
        if !regular(&k, n) {
            return Err(
                "singular matrix (capacitor loop with a voltage source, or inductor cut set \
                 with a current source)"
                    .into(),
            );
        }
        if cfg.operating_point && !regular(&g, n) {
            return Err("singular DC matrix (node without DC path to ground)".into());
        }
        let text = |e: Error| e.to_string();
        let mut lu = factor(&k, n).map_err(text)?;
        let (mut xq, mut xu) = (vec![0.0; n * r], vec![0.0; n * p]);
        for j in 0..n {
            let mut e = vec![0.0; n];
            e[j] = 1.0;
            let col = lu.solve(e).map_err(text)?;
            for i in 0..n {
                if j < r {
                    xq[i * r + j] = col[i];
                } else {
                    for l in 0..p {
                        xu[i * p + l] += col[i] * nb[(j - r) * p + l];
                    }
                }
            }
        }
        // q' = (B u - G x)_S with x = X_q q + X_u u.
        let (mut a, mut bq) = (vec![0.0; r * r], vec![0.0; r * p]);
        for (i, &s) in rows.iter().enumerate() {
            for j in 0..r {
                a[i * r + j] = -(0..n).map(|l| g[s * n + l] * xq[l * r + j]).sum::<f64>();
            }
            for j in 0..p {
                bq[i * p + j] =
                    b[s * p + j] - (0..n).map(|l| g[s * n + l] * xu[l * p + j]).sum::<f64>();
            }
        }
        Ok(Self {
            circuit,
            n,
            r,
            p,
            inputs,
            waves,
            probes,
            nodes,
            g,
            b,
            cs,
            xq,
            xu,
            a,
            bq,
        })
    }

    fn inputs_at(&self, t: f64) -> Vec<f64> {
        self.inputs.iter().map(|i| i.at(t)).collect()
    }

    /// Exact map of a step of `h`.
    fn map(&self, h: f64) -> Result<Map> {
        let (r, p) = (self.r, self.p);
        let w = r + 2 * p;
        let mut m = vec![0.0; w * w];
        for i in 0..r {
            for j in 0..r {
                m[i * w + j] = self.a[i * r + j] * h;
            }
            for j in 0..p {
                m[i * w + r + j] = self.bq[i * p + j] * h;
            }
        }
        for j in 0..p {
            m[(r + j) * w + r + p + j] = 1.0;
        }
        let e = lohuwika_math::expm::expm(&m, w).ok_or_else(|| {
            Error::Solver(format!(
                "linexact: no matrix exponential for the step {h:e} s"
            ))
        })?;
        let block = |c0: usize, cols: usize| {
            let mut out = vec![0.0; r * cols];
            for i in 0..r {
                out[i * cols..(i + 1) * cols].copy_from_slice(&e[i * w + c0..i * w + c0 + cols]);
            }
            out
        };
        Ok(Map {
            phi: block(0, r),
            g1: block(r, p),
            g2: block(r + p, p),
        })
    }

    /// Unknowns of the state `q` at the inputs `u`.
    fn unknowns(&self, q: &[f64], u: &[f64]) -> Vec<f64> {
        let mut x = vec![0.0; self.n];
        add_product(&mut x, &self.xq, q);
        add_product(&mut x, &self.xu, u);
        x
    }

    /// Next corner of a source or breakpoint after `t`.
    fn next_event(&self, t: f64) -> f64 {
        let after = reached_periodic(t);
        let bp = self
            .circuit
            .breakpoints
            .iter()
            .copied()
            .find(|&b| b > after)
            .unwrap_or(f64::INFINITY);
        self.waves
            .iter()
            .map(|w| w.next_event(t))
            .fold(bp, f64::min)
    }

    /// Run to `cfg.stop`; every row goes to `push` (time, node voltages, probed currents).
    ///
    /// # Errors
    /// Invalid settings as on the other solvers, no operating point.
    pub(super) fn run(
        self,
        cfg: &Settings,
        push: &mut dyn FnMut(&[f64], Counts) -> bool,
    ) -> Result<SimResult> {
        check_settings(cfg)?;
        // One map per step size: the size counts relative to a finite `max_step`.
        if !(cfg.stop.is_finite() && cfg.max_step.is_finite()) {
            return invalid(INVALID_SETTINGS);
        }
        let (n, r) = (self.n, self.r);
        let mut u = self.inputs_at(0.0);
        let start = if cfg.operating_point {
            let mut bu = vec![0.0; n];
            add_product(&mut bu, &self.b, &u);
            factor(&self.g, n)?.solve(bu)?
        } else {
            let mut x = vec![0.0; n];
            for (&node, &v) in &self.circuit.initial {
                if let Some(k) = node.checked_sub(1) {
                    x[k] = v;
                }
            }
            x
        };
        let mut q = vec![0.0; r];
        add_product(&mut q, &self.cs, &start);
        let mut x = self.unknowns(&q, &u);
        let result = SimResult {
            nodes: self.circuit.names.clone(),
            currents: self.circuit.current_names(),
            backend: "linexact".into(),
            ..SimResult::default()
        };
        let mut row = Vec::with_capacity(1 + self.nodes + self.probes.len());
        let mut emit = |x: &[f64], t: f64, accepted: u32| {
            row.clear();
            row.push(t);
            row.extend_from_slice(&x[..self.nodes]);
            row.extend(self.probes.iter().map(|&k| x[k]));
            push(
                &row,
                Counts {
                    accepted,
                    rejected: 0,
                    newton_iterations: 0,
                    cache: None,
                },
            )
        };
        let mut result = result;
        // Without an operating point the first row holds the start values, as on the normal
        // solvers; the steps start from the consistent unknowns of the same charges and fluxes.
        let first = if cfg.operating_point { &x } else { &start };
        if emit(first, 0.0, 0) {
            return Ok(result);
        }
        let mut maps: HashMap<u64, Map> = HashMap::new();
        let span = cfg.max_step;
        let end = cfg.stop - 1e-14 * cfg.stop.abs().max(1.0);
        let mut t = 0.0;
        let mut steps = 0_u32;
        while t < end {
            let event = self.next_event(t).min(cfg.stop);
            let t1 = if event - t <= span * (1.0 + 1e-9) {
                event
            } else {
                t + span
            };
            let h = t1 - t;
            // Inputs are linear inside the step: the change to its end from the middle, so a
            // jump at the end does not count.
            let mid = self.inputs_at(t + 0.5 * h);
            // Corners too close behind `t` to be events: the line of the inputs starts behind them
            // (LoHuWiKa#400).
            let early = self.inputs_at(t + 0.25 * h);
            for ((u, m), e) in u.iter_mut().zip(&mid).zip(&early) {
                let size = u.abs().max(m.abs()).max(e.abs());
                if (2.0 * e - *u - m).abs() > 1e-6 * size {
                    *u = 2.0 * e - m;
                }
            }
            let du: Vec<f64> = mid.iter().zip(&u).map(|(m, a)| 2.0 * (m - a)).collect();
            // Steps of the same size to 1e-12 share a map.
            let key = (h / span * 1e12).round() as u64;
            if !maps.contains_key(&key) {
                if maps.len() >= CACHE {
                    maps.clear();
                }
                maps.insert(key, self.map(h)?);
            }
            let m = &maps[&key];
            let mut q1 = vec![0.0; r];
            add_product(&mut q1, &m.phi, &q);
            add_product(&mut q1, &m.g1, &u);
            add_product(&mut q1, &m.g2, &du);
            q = q1;
            t = t1;
            steps += 1;
            u = self.inputs_at(t);
            x = self.unknowns(&q, &u);
            if emit(&x, t, steps) {
                break;
            }
        }
        result.accepted = steps;
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dependent_rows_give_a_null_vector() {
        // Row 1 is twice row 0; row 2 is zero.
        let m = [1.0, 2.0, 2.0, 4.0, 0.0, 0.0];
        let (rows, null) = row_basis(&m, 3, 2);
        assert_eq!(rows, [0]);
        assert_eq!(null.len(), 2);
        for y in &null {
            assert!(y.iter().any(|&v| v != 0.0));
            for col in 0..2 {
                let sum: f64 = (0..3).map(|r| y[r] * m[r * 2 + col]).sum();
                assert_eq!(sum, 0.0, "{y:?}");
            }
        }
    }

    #[test]
    fn independent_rows_of_any_size_have_full_rank() {
        // Rows are scaled first: 1e-20 is not small on its own.
        assert!(regular(&[1.0, 0.0, 0.0, 1e-20], 2));
        assert!(regular(&[0.0, 1.0, 1.0, 0.0], 2));
        assert!(!regular(&[1.0, 0.0, 0.0, 0.0], 2));
    }

    #[test]
    fn rows_closer_than_the_rank_tolerance_count_as_dependent() {
        assert!(!regular(&[1.0, 1.0, 1.0, 1.0 + 1e-12], 2));
        assert!(regular(&[1.0, 1.0, 1.0, 1.0 + 1e-8], 2));
    }

    #[test]
    fn a_product_is_added_to_what_is_there() {
        let mut y = [10.0, 20.0];
        add_product(&mut y, &[1.0, 2.0, 3.0, 4.0], &[5.0, 6.0]);
        assert_eq!(y, [27.0, 59.0]);
        add_product(&mut y, &[], &[]);
        assert_eq!(y, [27.0, 59.0]);
    }
}
