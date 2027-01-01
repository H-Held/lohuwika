// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Transient solver of [`Circuit::run`](super::Circuit::run): MNA assembly per device, damped
//! Newton iteration per implicit step, adaptive step control (step doubling or predictor),
//! switch and gate-driver events, and the DC operating point (pseudo-transient continuation).
//!
//! The arithmetic follows the C++ `Circuit::run` expression by expression; only the
//! structure (one `Engine` object instead of captured lambdas) is new.

pub(super) mod shooting;

use super::basis::Basis;
use super::delay::Past;
use super::describe::format_g;
use super::device::{
    bjt_terminal, junction_charge, limited_exp, limited_exp_slope, mos_id, pmos_id, BehaviourGrad,
    Device, Junction, Kind, Term, BDF2_MAX_RATIO, EXP_TOP, GMIN, HUGE, NEWTON_STEP_LIMIT,
};
use super::drive::{Driver, Schedule};
use super::leakage::{self, Group};
use super::machine::{self, Chain, Point, Search};
use super::monitor;
use super::pin_current::Solved;
use super::settings::{LteMethod, Method, Settings};
use super::waveform::reached;
use super::{Circuit, Sample, SimResult};
use crate::error::{invalid, Error, Result};
use crate::power_monitor::PowerMonitor;
use crate::sim::linear_solver::{LinearBackend, LinearSolver};
use std::fs::File;
use std::io::Write;

/// Newton iteration limit of the DC operating point (not configurable, as in C++).
pub(super) const OP_NEWTON_MAX: usize = 200;
/// Shortened steps of one operating point, see [`Circuit::retry_operating_point`].
pub(super) const OP_RETRIES: u32 = 200;
/// Smallest step in s that is shortened again.
pub(super) const OP_STEP_MIN: f64 = 1e-13;
/// Simplified-Newton acceptance (`Settings::reuse_jacobian`): a reused-LU iteration is kept
/// only well inside the tolerance.
const REUSED_ACCEPT: f64 = 0.1;
/// Reused LU factors allowed before a refactorization.
const MAX_LU_REUSES: u32 = 4;
/// Smallest fixed step, relative to the maximum step: a source ramp that never meets the
/// interpolation check fails there, and a jump is placed to this (LoHuWiKa#117, LoHuWiKa#119).
pub(super) const FIXED_MIN_STEP: f64 = 1e-9;
/// Solutions at one time point in which only switches or inputs of state machines change.
const MAX_IDLE: u32 = 8;

/// C++ `std::max(a, b)`: returns `b` only if `a < b`.
pub(super) fn smax(a: f64, b: f64) -> f64 {
    if a < b {
        b
    } else {
        a
    }
}

/// C++ `std::min(a, b)`: returns `b` only if `b < a`.
pub(super) fn smin(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// Unknown index of a node (ground has no unknown).
pub(super) fn v_at(x: &[f64], node: usize) -> f64 {
    if node > 0 {
        x[node - 1]
    } else {
        0.0
    }
}

/// Matrix row of a node, -1 for ground.
fn row(node: usize) -> isize {
    if node > 0 {
        node as isize - 1
    } else {
        -1
    }
}

/// Solver state at one time point (the C++ `State`).
#[derive(Clone, Debug)]
struct State {
    t: f64,
    previous_h: f64,
    steps: u32,
    x: Vec<f64>,
    x2: Vec<f64>,
    /// Capacitor current per device (index of the device).
    cap_current: Vec<f64>,
    /// Source discontinuity just passed: the next step uses backward Euler.
    restart: bool,
    /// Switch state per device (switches).
    on: Vec<bool>,
    /// Sensed input level per device (gate drivers).
    sensed: Vec<bool>,
    /// Scheduled output level per device (gate drivers).
    pending_level: Vec<bool>,
    /// Scheduled output change time per device (gate drivers).
    pending: Vec<f64>,
    /// x(t_{n-2}) for the predictor.
    x3: Vec<f64>,
    previous_h2: f64,
    /// Number of smooth points (reset by backward-Euler restarts), at most 3.
    smooth: u32,
    /// Junction charge current per junction.
    junction_current: Vec<f64>,
    /// Junction charge at `x` and at `x2` per junction, see [`State::charge_junctions`].
    charge: Vec<f64>,
    charge2: Vec<f64>,
    /// Pin currents ([`Circuit::probe_terminals`]).
    pins: Vec<f64>,
    /// Slots of the state machines (LoHuWiKa#229); they change between steps only.
    slots: Vec<f64>,
}

impl State {
    /// Currents of the capacitors and of the junction charges.
    fn currents(&self) -> [&[f64]; 2] {
        [&self.cap_current, &self.junction_current]
    }

    /// Compute `charge` and `charge2` after `x` or `x2` was set from outside a step.
    fn charge_junctions(&mut self, junctions: &[Junction]) {
        let at = |x: &[f64]| {
            junctions
                .iter()
                .map(|j| junction_charge(j, v_at(x, j.a) - v_at(x, j.b)).0)
                .collect()
        };
        self.charge = at(&self.x);
        self.charge2 = at(&self.x2);
    }

    /// `*self = src.clone()` without allocation once the vectors have their size.
    fn assign(&mut self, src: &State) {
        self.t = src.t;
        self.previous_h = src.previous_h;
        self.steps = src.steps;
        self.x.clone_from(&src.x);
        self.x2.clone_from(&src.x2);
        self.cap_current.clone_from(&src.cap_current);
        self.restart = src.restart;
        self.on.clone_from(&src.on);
        self.sensed.clone_from(&src.sensed);
        self.pending_level.clone_from(&src.pending_level);
        self.pending.clone_from(&src.pending);
        self.x3.clone_from(&src.x3);
        self.previous_h2 = src.previous_h2;
        self.smooth = src.smooth;
        self.junction_current.clone_from(&src.junction_current);
        self.charge.clone_from(&src.charge);
        self.charge2.clone_from(&src.charge2);
        self.pins.clone_from(&src.pins);
        self.slots.clone_from(&src.slots);
    }

    /// The solution, for the state machines.
    fn point<'a>(&'a self, branch: &'a [usize]) -> Point<'a> {
        Point {
            branch,
            x: &self.x,
            t: self.t,
        }
    }
}

/// Behavioural control values and the matrix column of a control term.
pub(super) struct Controls<'a> {
    pub(super) branch: &'a [usize],
    /// Pin drivers and their schedules (LoHuWiKa#057).
    pub(super) drivers: &'a [Driver],
    pub(super) drives: &'a [Schedule],
    /// Memory of the delayed sources; `None` in the operating point: no delay there.
    pub(super) past: Option<&'a [Past]>,
    /// Slots of the state machines.
    pub(super) slots: &'a [f64],
}

impl Controls<'_> {
    /// Value of a control at state `x` and time `t`.
    pub(super) fn value(&self, x: &[f64], term: Term, t: f64) -> f64 {
        match term {
            Term::Time => t,
            Term::Node(k) => v_at(x, k),
            Term::Current(dev) => x[self.branch[dev]],
            Term::Slot(k) => self.slots[k],
        }
    }

    /// Current of the current source `d` from its first terminal through it at time `t`.
    pub(super) fn source(&self, d: &Device, t: f64) -> f64 {
        match d.drive {
            _ if !d.shaped => d.v,
            Some(k) => self.drivers[k].amps(&self.drives[k], t),
            None => d.wave.at(t),
        }
    }

    /// Conductance across the current source `d` at time `t`: only an analog driver has one
    /// (LoHuWiKa#243).
    fn shunt(&self, d: &Device, t: f64) -> Option<f64> {
        let analog = self.drives[d.drive?].analog.as_ref()?;
        Some(analog.siemens(t))
    }

    /// Matrix column of a control, -1 for ground, time and slots.
    fn column(&self, term: Term) -> isize {
        match term {
            Term::Time | Term::Slot(_) => -1,
            Term::Node(k) => row(k),
            Term::Current(dev) => self.branch[dev] as isize,
        }
    }
}

/// No slot: position of the matrix never stamped.
const NO_SLOT: u32 = u32::MAX;

/// The MNA matrix as a list of its stamped entries.
///
/// Devices stamp in the same order in every iteration: `order` remembers the position and
/// the slot of each stamp, so a repeated stamp needs no search.
#[derive(Debug, Default)]
pub(super) struct Matrix {
    pub(super) n: usize,
    /// Row-major positions ever stamped; ascending after [`sort`](Self::sort).
    at: Vec<usize>,
    /// Value per position.
    pub(super) value: Vec<f64>,
    /// Slot of every position of the `n x n` matrix.
    slot: Vec<u32>,
    sorted: bool,
    order: Vec<(usize, u32)>,
    next: usize,
}

impl Matrix {
    /// Zero matrix with the given ascending stamped positions.
    pub(super) fn new(n: usize, at: Vec<usize>) -> Self {
        let mut m = Self {
            n,
            value: vec![0.0; at.len()],
            at,
            slot: vec![NO_SLOT; n * n],
            ..Self::default()
        };
        m.sort();
        m
    }

    /// Zero all entries for the next iteration.
    fn clear(&mut self) {
        self.value.fill(0.0);
        self.next = 0;
    }

    #[inline]
    pub(super) fn add(&mut self, position: usize, v: f64) {
        let slot = match self.order.get(self.next) {
            Some(&(p, slot)) if p == position => slot,
            _ => self.find(position),
        };
        self.next += 1;
        self.value[slot as usize] += v;
    }

    /// Slot of a stamp that differs from the remembered order; remembers it.
    #[cold]
    fn find(&mut self, position: usize) -> u32 {
        let mut slot = self.slot[position];
        if slot == NO_SLOT {
            // At most n * n entries; a matrix of 2^32 entries would not fit the memory.
            slot = self.at.len() as u32;
            self.slot[position] = slot;
            self.at.push(position);
            self.value.push(0.0);
            self.sorted = false;
        }
        if let Some(entry) = self.order.get_mut(self.next) {
            *entry = (position, slot);
        } else {
            self.order.push((position, slot));
        }
        slot
    }

    /// Rounding of each equation of `A x = rhs`: [`ROUNDING`] times the sum of its terms.
    fn rounding(&self, x: &[f64], rhs: &[f64], out: &mut Vec<f64>) {
        out.clear();
        out.extend(rhs.iter().map(|b| b.abs()));
        for (&at, &a) in self.at.iter().zip(&self.value) {
            out[at / self.n] += (a * x[at % self.n]).abs();
        }
        out.iter_mut().for_each(|v| *v *= ROUNDING);
    }

    /// Sum of the entries between the nodes of `g`; the entries are in ascending order.
    fn sum_inside(&self, g: &Group) -> f64 {
        let mut sum = 0.0;
        for &k in &g.nodes {
            let row = (k - 1) * self.n;
            let from = self.at.partition_point(|&at| at < row);
            let nodes = row + g.inside.len() - 1;
            for (&at, v) in self.at[from..].iter().zip(&self.value[from..]) {
                if at >= nodes {
                    break;
                }
                if g.inside[at - row + 1] {
                    sum += v;
                }
            }
        }
        sum
    }

    /// Bring the entries into ascending order after new positions.
    fn sort(&mut self) {
        if self.sorted {
            return;
        }
        let mut entries: Vec<(usize, f64)> = self
            .at
            .iter()
            .copied()
            .zip(self.value.iter().copied())
            .collect();
        entries.sort_unstable_by_key(|e| e.0);
        for (slot, (entry, (at, value))) in (0_u32..).zip(
            entries
                .iter()
                .zip(self.at.iter_mut().zip(self.value.iter_mut())),
        ) {
            (*at, *value) = *entry;
            self.slot[entry.0] = slot;
        }
        self.order.clear();
        self.sorted = true;
    }
}

/// The MNA matrix and right-hand side of one Newton iteration.
struct Mna<'a> {
    a: &'a mut Matrix,
    rhs: &'a mut [f64],
    /// Other unknowns for the nodes, see [`Basis`].
    basis: Option<&'a Basis>,
}

impl Mna<'_> {
    /// Add a coefficient, ignoring ground rows and columns.
    #[inline]
    fn mat(&mut self, r: isize, c: isize, val: f64) {
        match self.basis {
            None => self.put(r, c, val),
            Some(basis) => basis.mat(self.a, r, c, val),
        }
    }

    /// [`mat`](Self::mat) with the node voltages as unknowns.
    #[inline]
    fn put(&mut self, r: isize, c: isize, val: f64) {
        if r >= 0 && c >= 0 {
            self.a.add(r as usize * self.a.n + c as usize, val);
        }
    }

    /// Conductance `g` between two nodes.
    #[inline]
    fn conduct(&mut self, p: usize, m: usize, g: f64) {
        if let Some(basis) = self.basis {
            return basis.conduct(self.a, p, m, g);
        }
        let (p, m) = (row(p), row(m));
        self.put(p, p, g);
        self.put(m, m, g);
        self.put(p, m, -g);
        self.put(m, p, -g);
    }

    /// Right-hand-side current injection into `p` from `m`.
    #[inline]
    fn inject(&mut self, p: usize, m: usize, current: f64) {
        if let Some(basis) = self.basis {
            return basis.inject(self.rhs, p, m, current);
        }
        let (p, m) = (row(p), row(m));
        if p >= 0 {
            self.rhs[p as usize] += current;
        }
        if m >= 0 {
            self.rhs[m as usize] -= current;
        }
    }

    /// Current `g` times the unknown `col` from node `p` to node `m`.
    #[inline]
    fn transfer(&mut self, p: usize, m: usize, col: isize, g: f64) {
        if let Some(basis) = self.basis {
            return basis.transfer(self.a, p, m, col, g);
        }
        self.put(row(p), col, g);
        self.put(row(m), col, -g);
    }

    /// Stamp the ideal branch rows of a voltage-like device between `a` and `b`.
    fn branch_rows(&mut self, a: usize, b: usize, br: usize) {
        self.mat(row(a), br as isize, 1.0);
        self.mat(row(b), br as isize, -1.0);
        self.mat(br as isize, row(a), 1.0);
        self.mat(br as isize, row(b), -1.0);
    }
}

/// Newton-iteration sensitivity of a behavioural expression: value and per-control gradient.
pub(super) fn eval_with_gradient(
    values: &mut [f64],
    function: &dyn Fn(&[f64]) -> f64,
    gradient: Option<&BehaviourGrad>,
    grad_values: &mut Vec<f64>,
) -> f64 {
    match gradient {
        Some(g) => {
            grad_values.resize(values.len(), 0.0);
            g(values, grad_values)
        }
        None => function(values),
    }
}

/// Partial derivative of `function` by terminal `k` at `scratch.values` (value `f0`): the
/// exact gradient if present, else a forward difference with step `1e-6 * max(1, |v_k|)`.
pub(super) fn partial(
    scratch: &mut Scratch,
    exact: bool,
    k: usize,
    function: &dyn Fn(&[f64]) -> f64,
    f0: f64,
) -> f64 {
    if exact {
        scratch.grad[k]
    } else {
        let eps = 1e-6 * smax(1.0, scratch.values[k].abs());
        let keep = scratch.values[k];
        scratch.values[k] += eps;
        let g = (function(&scratch.values) - f0) / eps;
        scratch.values[k] = keep;
        g
    }
}

/// Function of a behavioural source (`Bi`, `Bv`); 0 if none is set (not reached: the
/// builders always set one).
pub(super) fn behaviour(d: &Device) -> &dyn Fn(&[f64]) -> f64 {
    fn zero(_: &[f64]) -> f64 {
        0.0
    }
    match d.fn_.as_ref() {
        Some(f) => &***f,
        None => &zero,
    }
}

/// Voltages that store the charge of the [`Kind::Charge`] device `d`: across its two control
/// nodes, else from each control node to ground.
pub(super) fn charge_pairs(d: &Device) -> Vec<(usize, usize)> {
    let nodes: Vec<usize> = d
        .terms
        .iter()
        .filter_map(|t| match *t {
            Term::Node(k) => Some(k),
            _ => None,
        })
        .collect();
    match nodes[..] {
        [a, b] => vec![(a, b)],
        _ => nodes.into_iter().map(|k| (k, 0)).collect(),
    }
}

/// Charge of the [`Kind::Charge`] device `d` at the state `x` and time `t`.
fn charge_at(ctl: &Controls<'_>, d: &Device, x: &[f64], t: f64) -> f64 {
    let values: Vec<f64> = d.terms.iter().map(|&term| ctl.value(x, term, t)).collect();
    behaviour(d)(&values)
}

/// Companion form of the current `dq/dt` of the charge `d` (device `pi`) over the step `h`
/// from `input`: the current is `rate * q(end) + known` (LoHuWiKa#216). Trapezoid:
/// `2/h (q - q1) - i1`; backward Euler and BDF2: `alpha q + beta q1 + gamma q2`. The earlier
/// charges are taken from the accepted points, so the steps add up to `q(end) - q(start)`.
#[allow(clippy::too_many_arguments)]
fn charge_history(
    ctl: &Controls<'_>,
    d: &Device,
    pi: usize,
    input: &State,
    scheme: Method,
    alpha: f64,
    beta: f64,
    gamma: f64,
    h: f64,
) -> (f64, f64) {
    let q1 = charge_at(ctl, d, &input.x, input.t);
    if scheme == Method::Trapezoid {
        let rate = 2.0 / h;
        (rate, -rate * q1 - input.cap_current[pi])
    } else if gamma == 0.0 {
        (alpha, beta * q1)
    } else {
        let q2 = charge_at(ctl, d, &input.x2, input.t - input.previous_h);
        (alpha, beta * q1 + gamma * q2)
    }
}

/// Linearise a nonlinear current `function(terms)` from `p` to `m` (C++ `nlcurrent`).
#[allow(clippy::too_many_arguments)]
fn nlcurrent(
    mna: &mut Mna<'_>,
    ctl: &Controls<'_>,
    guess: &[f64],
    ts: f64,
    p: usize,
    m: usize,
    terminals: &[Term],
    function: &dyn Fn(&[f64]) -> f64,
    gradient: Option<&BehaviourGrad>,
    scratch: &mut Scratch,
) {
    scratch.values.clear();
    for &term in terminals {
        scratch.values.push(ctl.value(guess, term, ts));
    }
    let exact = gradient.is_some();
    let i0 = eval_with_gradient(&mut scratch.values, function, gradient, &mut scratch.grad);
    let mut total = 0.0;
    for (k, &term) in terminals.iter().enumerate() {
        let col = ctl.column(term);
        if col < 0 {
            continue; // ground, time or slot: no Jacobian entry
        }
        let g = partial(scratch, exact, k, function, i0);
        let vk = scratch.values[k];
        mna.transfer(p, m, col, g);
        total += g * vk;
    }
    mna.inject(p, m, total - i0);
}

/// Scratch buffers reused across devices and iterations.
#[derive(Default)]
pub(super) struct Scratch {
    pub(super) values: Vec<f64>,
    pub(super) grad: Vec<f64>,
}

/// Newton buffers of [`Engine::step`], reused across steps.
#[derive(Default)]
struct StepBuffers {
    guess: Vec<f64>,
    /// Right-hand side, then the solution of the same iteration.
    solved: Vec<f64>,
}

/// The transient engine: circuit description plus solver state shared by all steps.
struct Engine<'a> {
    circuit: &'a Circuit,
    cfg: &'a Settings,
    n: usize,
    nodes: usize,
    branch: Vec<usize>,
    backend: LinearBackend,
    linear: bool,
    frozen: Option<f64>,
    /// Conductance from every node to ground while `frozen`.
    leak: f64,
    /// Hold the nets of [`Circuit::initial_voltage`] at their value while `frozen`.
    hold: bool,
    /// Point of a `.dc` sweep: every switch settles, not only the marked ones, and a failed
    /// step is repeated shorter as with [`Circuit::op_retry`].
    sweep: bool,
    /// Capacitance in F from every node to ground while `frozen`, charged to the previous step.
    /// It lets nets without storage move in small steps; it does not change the solution.
    inertia: f64,
    cache: LinearSolver,
    reused: u32,
    matrix: Matrix,
    /// Set once a step failed in every other way, or lost the leakage of one of `weak`, then for
    /// the rest of the run.
    basis: Option<Basis>,
    /// Nodes that only leakage can hold (LoHuWiKa#325).
    weak: Vec<Group>,
    steplog: Option<File>,
    scratch: Scratch,
    buffers: StepBuffers,
    /// Newton iteration limit of a transient step (`Settings::newton_max`, at least 2).
    newton_max_default: usize,
    /// The smallest step failed with `newton_max_default` iterations: its last attempt gets
    /// [`OP_NEWTON_MAX`]. Nodes without a capacitance move as far in a short step as in a long
    /// one, so cutting the step never brings them closer (LoHuWiKa#169).
    patient: bool,
    /// The last attempt failed too: this step runs as backward Euler steps from the last point,
    /// see [`forget`](Self::forget).
    fresh: bool,
    /// Backward Euler in every step: adaptive steps past a fixed step that failed (LoHuWiKa#281).
    damped: bool,
    /// Judge the step by `storage`: from a rejected step below [`TINY_ENTER`] until the steps
    /// are above [`TINY_LEAVE`] again.
    tiny: Tiny,
    storage: Storage,
    /// Per node unknown: joined to an inductor by parts that conduct, not through ground.
    inductive: Vec<bool>,
    newton_cut: f64,
    predict_guess: bool,
    /// Largest step ratio of a BDF2 step; larger runs as backward Euler.
    bdf2_ratio: f64,
    /// Counters of the predictor diagnostics (per unknown).
    lte_hits: Vec<u32>,
    /// Largest scaled Newton update and its unknown when the last step failed to
    /// converge (LoHuWiKa#061, E1040); set only on that path.
    newton_failure: Option<(f64, usize)>,
    /// Level schedule per pin driver (LoHuWiKa#057).
    drives: Vec<Schedule>,
    /// Memory of the delayed sources (LoHuWiKa#078).
    past: Vec<Past>,
    /// Registers of the power monitors (LoHuWiKa#098).
    monitors: Vec<PowerMonitor>,
    /// Their bus pins (LoHuWiKa#099).
    interfaces: Vec<monitor::Interface>,
    /// Sources at these pins that can hide a pulse in a step (LoHuWiKa#279).
    bus_sources: Vec<monitor::BusSources>,
}

impl<'a> Engine<'a> {
    /// One implicit integration step from `input` over `h` (C++ `step`), result in `out`.
    /// On error `out` holds no valid state.
    fn step(&mut self, input: &State, h: f64, iterations: &mut u32, out: &mut State) -> Result<()> {
        let mut buffers = std::mem::take(&mut self.buffers);
        let mut result = self.step_with(input, h, iterations, out, &mut buffers);
        if !self.weak.is_empty() && self.lost_leakage(&result) && self.change_basis() {
            self.newton_failure = None;
            result = self.step_with(input, h, iterations, out, &mut buffers);
        }
        if result.is_err() && self.basis.is_some() && self.predict_guess {
            // After a jump the extrapolated start can lie volts deep in forward conduction, still
            // below the limit of `past_diode_law`: 1e22 S beside a leakage of 1e-12 S is a
            // singular matrix. The last point is no such place.
            self.predict_guess = false;
            result = self.step_with(input, h, iterations, out, &mut buffers);
            self.predict_guess = true;
        }
        self.buffers = buffers;
        result
    }

    /// The last matrix lost the conductance that holds some nodes: the step converged to a wrong
    /// solution or did not converge. Not in the operating point, whose helper conductance at every
    /// node decides there.
    #[cold]
    fn lost_leakage(&self, last: &Result<()>) -> bool {
        let solved = last.is_ok() || self.newton_failure.is_some();
        solved
            && self.basis.is_none()
            && self.frozen.is_none()
            && (self.weak.iter()).any(|g| g.is_lost(self.matrix.sum_inside(g)))
    }

    /// [`step`](Self::step) with its Newton buffers.
    fn step_with(
        &mut self,
        input: &State,
        h: f64,
        iterations: &mut u32,
        out: &mut State,
        buffers: &mut StepBuffers,
    ) -> Result<()> {
        let n = self.n;
        let c = self.circuit;
        out.assign(input);
        let ts = self.frozen.unwrap_or(input.t + h);
        let StepBuffers { guess, solved } = buffers;
        guess.clone_from(&input.x);
        let first = input.steps == 0;
        let iterations_at_start = *iterations;
        let mut restart = input.restart;
        // Linear extrapolation of the previous two points as Newton start (MODEINITPRED).
        if self.predict_guess
            && !first
            && !input.restart
            && input.previous_h > 0.0
            && self.frozen.is_none()
        {
            let f = h / input.previous_h;
            for ((g, &x), &x2) in guess.iter_mut().zip(&input.x).zip(&input.x2) {
                *g = x + f * (x - x2);
            }
            // No prediction: start again from the last point, as after an event.
            if past_diode_law(c, |k| v_at(guess, k)) {
                guess.clone_from(&input.x);
                restart = true;
            }
        }
        // BE after a source edge damps the trapezoid ringing of the old cap current.
        let mut scheme = if first || restart || self.damped {
            Method::BackwardEuler
        } else {
            self.cfg.method
        };
        if scheme == Method::BDF2
            && (input.previous_h <= 0.0 || h / input.previous_h > self.bdf2_ratio)
        {
            scheme = Method::BackwardEuler;
        }
        let (mut alpha, mut beta, mut gamma) = (1.0 / h, -1.0 / h, 0.0);
        if scheme == Method::BDF2 {
            let r = h / input.previous_h;
            alpha = (1.0 + 2.0 * r) / ((1.0 + r) * h);
            beta = -(1.0 + r) / h;
            gamma = r * r / ((1.0 + r) * h);
        }
        // Junction charges at the two previous time points.
        let junctions: &[Junction] = &c.junctions;
        let (q_prev, q_prev2) = (&input.charge, &input.charge2);
        let mut refactor = true;
        let mut lu_reuses = 0_u32;
        let mut previous_worst = HUGE;
        let newton_max = if self.frozen.is_some() || self.patient {
            OP_NEWTON_MAX
        } else {
            self.newton_max_default
        };
        let ctl = Controls {
            branch: &self.branch,
            drivers: &c.drivers,
            drives: &self.drives,
            past: self.frozen.is_none().then_some(&self.past[..]),
            slots: &input.slots,
        };
        // Last attempt only: rounding of each equation, and what it does to each unknown.
        let (mut equation, mut noise) = (Vec::new(), vec![0.0; if self.patient { n } else { 0 }]);
        // Iterations since the largest scaled update last fell.
        let (mut best, mut stalled) = (HUGE, 0_u32);
        for it in 0..newton_max {
            *iterations += 1;
            self.matrix.clear();
            solved.clear();
            solved.resize(n, 0.0);
            let mut mna = Mna {
                a: &mut self.matrix,
                rhs: solved,
                basis: self.basis.as_ref(),
            };
            for (pi, d) in c.devices.iter().enumerate() {
                let vp = v_at(&input.x, d.a) - v_at(&input.x, d.b);
                let vpp = v_at(&input.x2, d.a) - v_at(&input.x2, d.b);
                stamp_device(
                    &mut mna,
                    &ctl,
                    d,
                    pi,
                    &self.branch,
                    input,
                    guess,
                    h,
                    ts,
                    scheme,
                    alpha,
                    beta,
                    gamma,
                    vp,
                    vpp,
                    &mut self.scratch,
                )?;
            }
            // Mutual inductance (LoHuWiKa#109): the companion terms of M di_other/dt.
            for cp in &c.couplings {
                for (me, other) in [(cp.l1, cp.l2), (cp.l2, cp.l1)] {
                    let (row, col) = (self.branch[me], self.branch[other]);
                    let (g, known) = if scheme == Method::Trapezoid {
                        let g = 2.0 * cp.m / h;
                        (g, -g * input.x[col])
                    } else {
                        (
                            cp.m * alpha,
                            cp.m * (beta * input.x[col] + gamma * input.x2[col]),
                        )
                    };
                    mna.mat(row as isize, col as isize, -g);
                    mna.rhs[row] += known;
                }
            }
            // Common flux of saturating windings (LoHuWiKa#328), linearised at the guess as the
            // flux of one inductor in `stamp_device`.
            for core in &c.cores {
                let amps = |x: &[f64]| core.amps(|l| x[self.branch[l]]);
                let ig = amps(guess);
                let (phi, lg) = core.curve.flux_and_inductance(ig);
                let lin = phi - lg * ig;
                let phi_p = core.curve.flux(amps(&input.x));
                let (g, known) = if scheme == Method::Trapezoid {
                    let k = 2.0 / h;
                    (k * lg, k * (lin - phi_p))
                } else {
                    let phi_pp = core.curve.flux(amps(&input.x2));
                    (alpha * lg, alpha * lin + beta * phi_p + gamma * phi_pp)
                };
                for (me, turns) in core.windings() {
                    let row = self.branch[me];
                    mna.rhs[row] += turns * known;
                    for (other, t) in core.windings() {
                        mna.mat(row as isize, self.branch[other] as isize, -g * turns * t);
                    }
                }
            }
            // Junction charges: companion model of i = dq/dt linearised at the guess.
            for (ji, j) in junctions.iter().enumerate() {
                let vg = v_at(guess, j.a) - v_at(guess, j.b);
                let (q, cap) = junction_charge(j, vg);
                let (g, i0) = if scheme == Method::Trapezoid {
                    (
                        2.0 * cap / h,
                        2.0 / h * (q - q_prev[ji]) - input.junction_current[ji],
                    )
                } else {
                    (
                        alpha * cap,
                        alpha * q + beta * q_prev[ji] + gamma * q_prev2[ji],
                    )
                };
                mna.conduct(j.a, j.b, g);
                mna.inject(j.a, j.b, g * vg - i0);
            }
            // Operating point: a small conductance to ground keeps capacitor-only nodes solvable.
            if self.frozen.is_some() {
                for k in 1..=self.nodes {
                    if c.meter_nodes.is_empty() || !c.meter_nodes.contains(&k) {
                        mna.conduct(k, 0, self.leak);
                    }
                }
                if self.inertia > 0.0 {
                    let g = self.inertia / h;
                    for k in 1..=self.nodes {
                        mna.conduct(k, 0, g);
                        mna.inject(k, 0, g * input.x[k - 1]);
                    }
                }
                if self.hold {
                    for (&k, &volts) in &c.initial {
                        mna.conduct(k, 0, OP_HOLD);
                        mna.inject(k, 0, OP_HOLD * volts);
                    }
                }
            }
            self.matrix.sort();
            let reuse_lu = self.cfg.reuse_jacobian && !refactor && self.basis.is_none();
            // `solved` holds the right-hand side here; the solve overwrites it.
            let noisy = self.patient && stalled >= STALLED;
            if noisy {
                if let Some(basis) = &self.basis {
                    let mut unknowns = guess.clone();
                    basis.of_nodes(&mut unknowns);
                    self.matrix.rounding(&unknowns, solved, &mut equation);
                } else {
                    self.matrix.rounding(guess, solved, &mut equation);
                }
            }
            if reuse_lu {
                // Residual form with the old factors: x = guess + LU_old^-1 (rhs - A guess).
                for (&at, &a) in self.matrix.at.iter().zip(&self.matrix.value) {
                    solved[at / n] -= a * guess[at % n];
                }
                self.cache.solve_in_place(solved)?;
                for i in 0..n {
                    solved[i] += guess[i];
                }
                lu_reuses += 1;
            } else {
                let Matrix { at, value, .. } = &self.matrix;
                if !self.cfg.reuse_matrix || !self.cache.matches_entries(value, at, n) {
                    self.cache.factor_entries(value, at, n, self.backend)?;
                } else {
                    self.reused += 1;
                }
                self.cache.solve_in_place(solved)?;
                lu_reuses = 0;
            }
            if noisy {
                spread(&mut self.cache, self.basis.as_ref(), &equation, &mut noise)?;
            }
            if let Some(basis) = &self.basis {
                basis.to_nodes(solved);
            }
            let mut damped = false;
            // Damped Newton: scale the whole update so no PN junction moves more than the limit.
            if !self.linear {
                let mut biggest = 0.0_f64;
                // Only in the restart of [`forget`](Self::forget): with the trapezoid rule the
                // step would succeed and keep the ringing of the inductor.
                let wide = self.fresh && self.basis.is_some();
                let limit = |anode: usize, cathode: usize, biggest: &mut f64| {
                    let before = v_at(guess, anode) - v_at(guess, cathode);
                    let after = v_at(solved, anode) - v_at(solved, cathode);
                    // Bound steps both into and out of forward conduction.
                    if smax(before, after) > FORWARD {
                        let mut moved = (after - before).abs();
                        if wide && before < FORWARD {
                            // The way through the blocked range is free in the last attempt, else a
                            // junction 100 V in reverse needs 300 iterations (LoHuWiKa#325).
                            moved *= NEWTON_STEP_LIMIT / (NEWTON_STEP_LIMIT + FORWARD - before);
                        }
                        *biggest = smax(*biggest, moved);
                    }
                };
                for j in &c.devices {
                    match j.kind() {
                        Kind::D => {
                            limit(j.a, j.b, &mut biggest);
                            if j.r > 0.0 {
                                // Breakdown junction: anode and cathode swapped, shifted by bv_eff.
                                let before = v_at(guess, j.b) - v_at(guess, j.a) - j.r;
                                let after = v_at(solved, j.b) - v_at(solved, j.a) - j.r;
                                if smax(before, after) > FORWARD {
                                    biggest = smax(biggest, (after - before).abs());
                                }
                            }
                        }
                        Kind::Npn => {
                            limit(j.c, j.b, &mut biggest);
                            limit(j.c, j.a, &mut biggest);
                        }
                        Kind::Pnp => {
                            limit(j.b, j.c, &mut biggest);
                            limit(j.a, j.c, &mut biggest);
                        }
                        _ => {}
                    }
                }
                if biggest > NEWTON_STEP_LIMIT {
                    damped = true;
                    let lambda = NEWTON_STEP_LIMIT / biggest;
                    for i in 0..n {
                        solved[i] = guess[i] + lambda * (solved[i] - guess[i]);
                    }
                }
            }
            let mut worst = 0.0_f64;
            for i in 0..n {
                let scale =
                    self.cfg.abs_tol + self.cfg.rel_tol * smax(guess[i].abs(), solved[i].abs());
                worst = smax(worst, (solved[i] - guess[i]).abs() / scale);
            }
            if self.patient {
                stalled = if worst < best { 0 } else { stalled + 1 };
                best = smin(best, worst);
                // A stalled update within the rounding of the equations is as good as it gets:
                // at a step of 1e-16 s the last bit of a node voltage is a current in a large
                // capacitance (LoHuWiKa#170). Not while damping holds the update back, and not
                // for nodes that the rounding could move visibly.
                let within = |i: usize| {
                    let scale =
                        self.cfg.abs_tol + self.cfg.rel_tol * smax(guess[i].abs(), solved[i].abs());
                    let floor = if i < self.nodes {
                        smin(noise[i], ROUNDING_VOLTS)
                    } else {
                        noise[i]
                    };
                    (solved[i] - guess[i]).abs() < scale + floor
                };
                if noisy && !damped && (0..n).all(within) {
                    worst = 0.0;
                }
            }
            let contracting = worst <= 0.5 * previous_worst;
            if self.cfg.reuse_jacobian {
                // A reused LU that no longer halves the update is discarded.
                if reuse_lu && !contracting {
                    refactor = true;
                    continue;
                }
                refactor = !contracting || lu_reuses >= MAX_LU_REUSES;
                previous_worst = worst;
                if reuse_lu && (REUSED_ACCEPT..1.0).contains(&worst) {
                    refactor = true;
                    std::mem::swap(guess, solved);
                    continue;
                }
            }
            std::mem::swap(guess, solved);
            // As ngspice NIiter: never accept the first nonlinear iteration.
            if self.linear || (it > 0 && worst < 1.0) {
                out.t = input.t + h;
                out.previous_h = h;
                out.steps += 1;
                out.restart = false;
                out.previous_h2 = input.previous_h;
                std::mem::swap(&mut out.x3, &mut out.x2);
                out.x2.clone_from(&input.x);
                // A BE start or restart step begins a new smooth segment.
                out.smooth = if scheme == Method::Trapezoid && !first && !restart {
                    (input.smooth + 1).min(3)
                } else {
                    2
                };
                std::mem::swap(&mut out.x, guess);
                // Floating-point ill-conditioning must fail loudly.
                for vs in c.devices.iter().filter(|d| d.kind() == Kind::V) {
                    let expected = vs.wave.at(ts);
                    let observed = v_at(&out.x, vs.a) - v_at(&out.x, vs.b);
                    if (observed - expected).abs()
                        > self.cfg.abs_tol + self.cfg.rel_tol * smax(1.0, expected.abs())
                    {
                        return Err(Error::Solver(format!(
                            "MNA voltage-source constraint violated: ill-conditioned matrix or unstable device model (t={}, expected={}, observed={})",
                            fixed6(out.t),
                            fixed6(expected),
                            fixed6(observed)
                        )));
                    }
                }
                for (pi, d) in c.devices.iter().enumerate() {
                    if d.kind() == Kind::Charge {
                        let (rate, known) =
                            charge_history(&ctl, d, pi, input, scheme, alpha, beta, gamma, h);
                        out.cap_current[pi] = rate * charge_at(&ctl, d, &out.x, ts) + known;
                        continue;
                    }
                    if d.kind() != Kind::C {
                        continue;
                    }
                    let vn = v_at(&out.x, d.a) - v_at(&out.x, d.b);
                    let vprev = v_at(&input.x, d.a) - v_at(&input.x, d.b);
                    out.cap_current[pi] = if scheme == Method::Trapezoid {
                        2.0 * d.v / h * (vn - vprev) - input.cap_current[pi]
                    } else {
                        let vpp = v_at(&input.x2, d.a) - v_at(&input.x2, d.b);
                        d.v * (alpha * vn + beta * vprev + gamma * vpp)
                    };
                }
                for (ji, j) in junctions.iter().enumerate() {
                    let q = junction_charge(j, v_at(&out.x, j.a) - v_at(&out.x, j.b)).0;
                    out.junction_current[ji] = if scheme == Method::Trapezoid {
                        2.0 / h * (q - q_prev[ji]) - input.junction_current[ji]
                    } else {
                        alpha * q + beta * q_prev[ji] + gamma * q_prev2[ji]
                    };
                    out.charge[ji] = q;
                }
                out.charge2.clone_from(&input.charge);
                if !c.pins.is_empty() {
                    let trapezoid = scheme == Method::Trapezoid;
                    let charge = |ji: usize, q: f64| {
                        if trapezoid {
                            2.0 / h * (q - q_prev[ji]) - input.junction_current[ji]
                        } else {
                            alpha * q + beta * q_prev[ji] + gamma * q_prev2[ji]
                        }
                    };
                    let solved = Solved {
                        ctl,
                        // The guess of the last iteration.
                        guess: if self.linear { &out.x } else { solved },
                        x: &out.x,
                        t: ts,
                        on: &|k| input.on[k],
                        cap: &|k| out.cap_current[k],
                        charge: &charge,
                        rate: if trapezoid { 2.0 / h } else { alpha },
                        exact: false,
                    };
                    solved.pins(c, &mut self.scratch, &mut out.pins);
                }
                self.log_step(input.t, h, scheme, *iterations - iterations_at_start, true);
                return Ok(());
            }
        }
        self.log_step(input.t, h, scheme, *iterations - iterations_at_start, false);
        // Failure path only: the largest scaled update of the last iteration (`guess` is
        // the last solution, `solved` the one before) for the operating point error.
        let mut largest = (0.0_f64, 0_usize);
        for i in 0..n {
            let scale = self.cfg.abs_tol + self.cfg.rel_tol * smax(guess[i].abs(), solved[i].abs());
            let r = (guess[i] - solved[i]).abs() / scale;
            if r > largest.0 || i == 0 {
                largest = (r, i);
            }
        }
        self.newton_failure = Some(largest);
        Err(Error::Solver(
            "Newton iteration failed; decrease max-step or relax tolerances".into(),
        ))
    }

    /// Give the accepted point `s` to the power monitors and the delayed sources; `event`: the
    /// step ended at an event.
    fn remember(&mut self, s: &State, event: bool) {
        for (m, at) in self.monitors.iter_mut().zip(&self.circuit.monitors) {
            m.advance(s.t, monitor::measured(at, &s.x, self.circuit.celsius));
        }
        if self.past.is_empty() {
            return;
        }
        let sources = self.circuit.devices.iter().filter(|d| d.delay.is_some());
        for (past, d) in self.past.iter_mut().zip(sources) {
            let ctl = Controls {
                branch: &self.branch,
                drivers: &[],
                drives: &[],
                past: None,
                slots: &s.slots,
            };
            if let [plus, minus] = d.terms[..] {
                let input = ctl.value(&s.x, plus, s.t) - ctl.value(&s.x, minus, s.t);
                past.push(s.t, input, event);
            }
        }
    }

    /// Bus pins of the power monitors at the accepted point `s` (LoHuWiKa#099). An output that
    /// changes counts as a switch event.
    fn serve(&mut self, s: &mut State, result: &mut SimResult) {
        let point = (s.t, &s.x[..]);
        let (monitors, interfaces) = (&mut self.monitors, &mut self.interfaces);
        let notices = &mut result.notices;
        if monitor::serve(
            self.circuit,
            monitors,
            interfaces,
            point,
            &mut s.on,
            notices,
        ) {
            s.restart = true;
            result.switch_events += 1;
        }
    }

    /// Earliest time in the step from `before` to `after` where a switch or a bus pin of a
    /// power monitor changes, infinity if none. The caller shortens the step to this time.
    fn crossing(&self, before: &State, after: &State) -> f64 {
        let edge = monitor::first_edge(
            self.circuit,
            &self.interfaces,
            (before.t, &before.x),
            (after.t, &after.x),
        );
        smin(switch_crossing(self.circuit, before, after), edge)
    }

    /// Longest step from `s`, at most `window`, that hides no pulse at a bus pin (LoHuWiKa#279).
    fn pulse_step(&mut self, s: &State, window: f64, notices: &mut Vec<String>) -> f64 {
        let ctl = Controls {
            branch: &self.branch,
            drivers: &[],
            drives: &[],
            past: None,
            slots: &s.slots,
        };
        let bus = (&mut self.interfaces[..], &self.bus_sources[..]);
        monitor::pulse_step(self.circuit, bus, &ctl, (s.t, &s.x), window, notices)
    }

    /// After a failure at the smallest step: `true` if the step gets one more attempt with
    /// [`OP_NEWTON_MAX`] iterations and the rule for rounding, `false` if it had it.
    fn last_attempt(&mut self) -> bool {
        let again = !self.patient && self.newton_failure.take().is_some();
        self.patient = again;
        again
    }

    /// After the last attempt failed too: `true` if the step gets one more try as a restart step,
    /// `false` if it had it or `s` is the start.
    ///
    /// When diodes stop the current of an inductor, nothing stores the voltage of the nodes
    /// between them. The trapezoid rule and BDF2 carry the old `L di/dt` on with changed sign, and
    /// the extrapolated start follows it: up to hundreds of volts away, or deep in forward
    /// conduction. Newton moves a junction by [`NEWTON_STEP_LIMIT`] and never arrives, at no step
    /// size. Backward Euler from the last point needs neither (LoHuWiKa#252).
    fn forget(&mut self, s: &mut State) -> bool {
        self.fresh = !self.fresh && s.steps > 0;
        s.restart |= self.fresh;
        self.fresh
    }

    /// After every other try failed, or as soon as a leakage is lost ([`leakage`](super::leakage)):
    /// `true` if the step and the rest of the run go on with the unknowns of [`Basis`], `false` if
    /// they do already or the circuit gains nothing.
    fn change_basis(&mut self) -> bool {
        if self.basis.is_some() {
            return false;
        }
        self.basis = Basis::of(self.circuit);
        if self.basis.is_some() {
            self.matrix = Matrix::new(self.n, Vec::new());
            self.cache = LinearSolver::new();
        }
        self.basis.is_some()
    }

    /// The error `e` of a fixed step back if adaptive steps can help: Newton did not converge and
    /// the circuit has an inductor, whose voltage can jump. Any other error as `Err`.
    fn past_inductor(&mut self, e: Error) -> Result<Error> {
        if self.newton_failure.take().is_some() && self.inductive.contains(&true) {
            Ok(e)
        } else {
            Err(e)
        }
    }

    /// One CSV line of the step log (if enabled).
    fn log_step(&mut self, t: f64, h: f64, scheme: Method, iterations: u32, converged: bool) {
        if let Some(f) = self.steplog.as_mut() {
            let trap = u8::from(scheme == Method::Trapezoid);
            let _ = writeln!(
                f,
                "{},{},{},{},{}",
                format_g(t, 12),
                format_g(h, 6),
                trap,
                iterations,
                u8::from(converged)
            );
        }
    }
}

/// What errors of the size `equation` in the equations do to each unknown: the largest change
/// over [`SPREADS`] fixed patterns of signs, with the factors of the last solve.
fn spread(
    solver: &mut LinearSolver,
    basis: Option<&Basis>,
    equation: &[f64],
    noise: &mut [f64],
) -> Result<()> {
    noise.fill(0.0);
    let mut bits = 0x9e37_79b9_7f4a_7c15_u64;
    for _ in 0..SPREADS {
        let mut change: Vec<f64> = equation
            .iter()
            .map(|&e| {
                // xorshift64: signs that do not follow the order of the equations.
                bits ^= bits << 13;
                bits ^= bits >> 7;
                bits ^= bits << 17;
                if bits >> 63 == 0 {
                    e
                } else {
                    -e
                }
            })
            .collect();
        solver.solve_in_place(&mut change)?;
        if let Some(basis) = basis {
            basis.to_nodes(&mut change);
        }
        for (n, c) in noise.iter_mut().zip(&change) {
            *n = smax(*n, c.abs());
        }
    }
    Ok(())
}

/// Voltage in V above which a junction counts as conducting for the damping of Newton.
const FORWARD: f64 = 0.4;

/// `true` if the node voltages `v` put a diode junction past the range of its exponential law,
/// where [`limited_exp`] goes on as a straight line (LoHuWiKa#330).
///
/// An extrapolated Newton start can do that after a fast node: 4.5 V forward is `is * e^165`.
/// Linearised there, the diode has 1e39 S, which leaves nothing of the other conductances at its
/// nodes, and Newton can wander off by 1e10 V and stop there. Such a step starts again from the
/// last point with backward Euler, as after an event.
pub(super) fn past_diode_law(c: &Circuit, v: impl Fn(usize) -> f64) -> bool {
    let diodes = c.devices.iter().filter(|d| d.kind() == Kind::D);
    diodes
        .into_iter()
        .any(|d| (v(d.a) - v(d.b)) / d.p > EXP_TOP)
}

/// Current and conductance of the diode `d` at the voltage `vd`.
pub(super) fn diode_law(d: &Device, vd: f64) -> (f64, f64) {
    if d.r > 0.0 && vd < -d.r {
        // Reverse breakdown (ngspice dioload): -is*exp(-(v+bv)/(nbv*Vt)).
        let ar = -(vd + d.r) / d.s;
        return (
            -d.v * limited_exp(ar),
            d.v * lohuwika_math::exp(ar.clamp(-50.0, 100.0)) / d.s,
        );
    }
    let (e, slope) = limited_exp_slope(vd / d.p);
    (d.v * (e - 1.0), d.v * slope / d.p)
}

/// Drain current of the MOSFET `d` at the voltages of drain, gate and source.
pub(super) fn mosfet_law(d: &Device, v: &[f64]) -> f64 {
    let law = if d.kind() == Kind::Nmos {
        mos_id
    } else {
        pmos_id
    };
    law(v[0], v[1], v[2], d.v, d.p, d.q)
}

/// Stamp one device into the Newton matrix (the body of the C++ device loop).
#[allow(clippy::too_many_arguments)]
fn stamp_device(
    mna: &mut Mna<'_>,
    ctl: &Controls<'_>,
    d: &Device,
    pi: usize,
    branch: &[usize],
    input: &State,
    guess: &[f64],
    h: f64,
    ts: f64,
    scheme: Method,
    alpha: f64,
    beta: f64,
    gamma: f64,
    vp: f64,
    vpp: f64,
    scratch: &mut Scratch,
) -> Result<()> {
    match d.kind() {
        Kind::R => mna.conduct(d.a, d.b, 1.0 / d.v),
        Kind::I => {
            mna.inject(d.a, d.b, -ctl.source(d, ts));
            if let Some(g) = ctl.shunt(d, ts) {
                mna.conduct(d.a, d.b, g);
            }
        }
        Kind::C => {
            let (g, inj) = if scheme == Method::Trapezoid {
                let g = 2.0 * d.v / h;
                (g, g * vp + input.cap_current[pi])
            } else {
                let g = d.v * alpha;
                (g, -d.v * (beta * vp + gamma * vpp))
            };
            mna.conduct(d.a, d.b, g);
            mna.inject(d.a, d.b, inj);
        }
        Kind::L if d.curve.is_some() => {
            // Saturating inductor (LoHuWiKa#109): flux phi(i), v = d phi / dt, linearised at
            // the Newton guess: phi(i) = phi(ig) + L(ig) (i - ig).
            let Some(curve) = d.curve.as_ref() else {
                return Ok(());
            };
            let br = branch[pi];
            mna.branch_rows(d.a, d.b, br);
            let ig = guess[br];
            let lg = curve.inductance(ig);
            let lin = curve.flux(ig) - lg * ig;
            let phi_p = curve.flux(input.x[br]);
            let (g, known) = if scheme == Method::Trapezoid {
                let k = 2.0 / h;
                (k * lg, k * (lin - phi_p) - vp)
            } else {
                let phi_pp = curve.flux(input.x2[br]);
                (alpha * lg, alpha * lin + beta * phi_p + gamma * phi_pp)
            };
            mna.mat(br as isize, br as isize, -g);
            mna.rhs[br] += known;
        }
        Kind::L => {
            let br = branch[pi];
            mna.branch_rows(d.a, d.b, br);
            let (g, known) = if scheme == Method::Trapezoid {
                let g = 2.0 * d.v / h;
                (g, -g * input.x[br] - vp)
            } else {
                let g = d.v * alpha;
                (g, d.v * (beta * input.x[br] + gamma * input.x2[br]))
            };
            mna.mat(br as isize, br as isize, -g);
            mna.rhs[br] += known;
        }
        Kind::V => {
            let br = branch[pi];
            mna.branch_rows(d.a, d.b, br);
            mna.rhs[br] += d.wave.at(ts);
        }
        Kind::D => {
            let vd = v_at(guess, d.a) - v_at(guess, d.b);
            let (current, gd) = diode_law(d, vd);
            mna.conduct(d.a, d.b, gd + GMIN);
            mna.inject(d.a, d.b, gd * vd - current);
        }
        Kind::Nmos | Kind::Pmos => {
            let terms = [Term::Node(d.a), Term::Node(d.c), Term::Node(d.b)];
            let f = |v: &[f64]| mosfet_law(d, v);
            nlcurrent(mna, ctl, guess, ts, d.a, d.b, &terms, &f, None, scratch);
            mna.conduct(d.a, d.b, GMIN);
        }
        Kind::Npn | Kind::Pnp => {
            let terms = [Term::Node(d.a), Term::Node(d.c), Term::Node(d.b)];
            let f_c = |v: &[f64]| bjt_terminal(d, v, false);
            let f_b = |v: &[f64]| bjt_terminal(d, v, true);
            nlcurrent(mna, ctl, guess, ts, d.a, d.b, &terms, &f_c, None, scratch);
            nlcurrent(mna, ctl, guess, ts, d.c, d.b, &terms, &f_b, None, scratch);
            mna.conduct(d.c, d.b, GMIN);
            mna.conduct(d.a, d.b, GMIN);
            mna.conduct(d.c, d.a, GMIN);
        }
        Kind::Sw => {
            let on = input.on[pi];
            mna.conduct(d.a, d.b, 1.0 / if on { d.v } else { d.p });
        }
        Kind::Drv => {
            // Output stage: closed resistor to VDD (high) or GND (low); the open side and the
            // high-impedance input only see GMIN.
            let on = input.on[pi];
            mna.conduct(d.c, d.d, if on { 1.0 / d.v } else { GMIN });
            mna.conduct(d.c, d.b, if on { GMIN } else { 1.0 / d.p });
            mna.conduct(d.a, d.b, GMIN);
        }
        Kind::Led => {
            let u = v_at(guess, d.a) - v_at(guess, d.b);
            let g = d.led.siemens(u);
            mna.conduct(d.a, d.b, g + GMIN);
            mna.inject(d.a, d.b, g * u - d.led.amps(u));
        }
        Kind::Bi => {
            let function = behaviour(d);
            nlcurrent(
                mna,
                ctl,
                guess,
                ts,
                d.a,
                d.b,
                &d.terms,
                function,
                d.fg.as_deref(),
                scratch,
            );
            mna.conduct(d.a, d.b, GMIN);
        }
        Kind::Charge => {
            // i = dq/dt, the charge at the guess and at the accepted points before it.
            let function = behaviour(d);
            let (rate, known) = charge_history(ctl, d, pi, input, scheme, alpha, beta, gamma, h);
            scratch.values.clear();
            for &term in &d.terms {
                scratch.values.push(ctl.value(guess, term, ts));
            }
            let exact = d.fg.is_some();
            let q = eval_with_gradient(
                &mut scratch.values,
                function,
                d.fg.as_deref(),
                &mut scratch.grad,
            );
            let i0 = rate * q + known;
            let mut total = 0.0;
            for (k, &term) in d.terms.iter().enumerate() {
                let col = ctl.column(term);
                if col < 0 {
                    continue;
                }
                let g = rate * partial(scratch, exact, k, function, q);
                mna.transfer(d.a, d.b, col, g);
                total += g * scratch.values[k];
            }
            mna.inject(d.a, d.b, total - i0);
        }
        Kind::Bv => {
            // Branch row: v(a) - v(b) - f(v) = 0, linearised around the Newton guess.
            let br = branch[pi];
            mna.branch_rows(d.a, d.b, br);
            if let (Some((k, _)), Some(past), [plus, minus]) = (d.delay, ctl.past, &d.terms[..]) {
                let start = ctl.value(&input.x, *plus, ts) - ctl.value(&input.x, *minus, ts);
                let (known, share) = past[k].output((input.t, start), ts);
                for (&term, sign) in [(plus, -share), (minus, share)] {
                    let col = ctl.column(term);
                    if col >= 0 {
                        mna.mat(br as isize, col, sign);
                    }
                }
                mna.rhs[br] += known;
                return Ok(());
            }
            scratch.values.clear();
            for &term in &d.terms {
                scratch.values.push(ctl.value(guess, term, ts));
            }
            let function = behaviour(d);
            let f0 = eval_with_gradient(
                &mut scratch.values,
                function,
                d.fg.as_deref(),
                &mut scratch.grad,
            );
            let exact = d.fg.is_some();
            let mut known = f0;
            for (k, &term) in d.terms.iter().enumerate() {
                let col = ctl.column(term);
                if col < 0 {
                    continue;
                }
                let g = partial(scratch, exact, k, function, f0);
                mna.mat(br as isize, col, -g);
                known -= g * scratch.values[k];
            }
            mna.rhs[br] += known;
        }
    }
    Ok(())
}

/// `std::to_string(double)` (C `%f`).
fn fixed6(v: f64) -> String {
    format!("{v:.6}")
}

/// Everything a run starts from (built by [`setup`]).
struct Setup<'a> {
    engine: Engine<'a>,
    state: State,
    /// Branch unknown per device (`usize::MAX` for none).
    branch: Vec<usize>,
    result: SimResult,
    /// Unknowns: node voltages, then branch currents.
    n: usize,
    /// Node unknowns (without ground).
    nodes: usize,
    /// Unknowns of the local-error estimate.
    lte_unknown: Vec<bool>,
    /// Lower bound of the local-error norm per unknown.
    lte_floor: Vec<f64>,
}

/// Conductance from every node to ground in the operating point: keeps capacitor-only nodes
/// solvable.
pub(super) const OP_LEAK: f64 = 1e-12;
/// Helper capacitance of a sweep point that did not converge without it.
const OP_INERTIA: f64 = 1e-12;
/// Whether [`Storage`] judges the steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Tiny {
    Off,
    On,
    /// On, and the Euler step before the larger steps is done.
    Cleared,
}

/// Steps up to this size are taken whatever their error is, else a jump would never end. `limit`: time to the next
/// event. Between corners closer than 1e-4 of the maximum step it is 1 % of that time, so that
/// the error counts inside of a short pulse too (LoHuWiKa#403).
pub(super) fn least_step(max_step: f64, limit: f64) -> f64 {
    smin(max_step * 1e-6, 1e-2 * limit)
}

/// Part of the maximum step below which a rejected step is judged by [`Storage`].
const TINY_ENTER: f64 = 1e-5;
/// Part of the maximum step from which the node voltages count again.
const TINY_LEAVE: f64 = 1e-2;
/// Rounding of one equation relative to the sum of its terms.
const ROUNDING: f64 = f64::EPSILON;
/// Largest node voltage update taken as rounding, in V.
const ROUNDING_VOLTS: f64 = 1e-4;
/// Iterations without a smaller update before the last attempt looks at the rounding.
const STALLED: u32 = 10;
/// Sign patterns of [`spread`]. Errors of two nodes that a large capacitor joins only show with
/// equal signs: with 4 patterns the two signs differed in all of them (LoHuWiKa#224).
const SPREADS: usize = 16;
/// Conductance that holds a net at its initial voltage in the operating point.
const OP_HOLD: f64 = 1e9;
/// Node voltage up to which an operating point is taken without a further check, in V.
const OP_SMALL: f64 = 1e-3;
/// Voltage across an inductor up to which its current counts as settled, in V.
const OP_INDUCTOR: f64 = 1e-6;
/// Helper conductance of the second solve of a doubtful operating point: [`OP_LEAK`] times ten.
pub(super) const OP_CHECK_LEAK: f64 = 10.0 * OP_LEAK;
/// Step of the second solve, in s: so long that no capacitor holds its voltage.
pub(super) const OP_CHECK_STEP: f64 = 1e12;
/// Largest miss of a held initial voltage, relative and at least in V.
const OP_HOLD_MISS: f64 = 1e-3;

/// Nodes of the operating point `x` (unknowns without ground) where the current sources and
/// behavioural current sources alone could explain the voltage across [`OP_LEAK`]. A node fed
/// by the leakage of blocking junctions is none of them.
fn fed_nodes<'a>(c: &'a Circuit, x: &'a [f64], slots: &[f64]) -> impl Iterator<Item = usize> + 'a {
    let mut into = vec![0.0; c.names.len()];
    let mut values = Vec::new();
    let branch = branch_unknowns(c);
    for d in &c.devices {
        let amps = match d.kind() {
            Kind::I if d.drive.is_some() => continue,
            Kind::I if d.shaped => d.wave.at(0.0),
            Kind::I => d.v,
            Kind::Bi => {
                values.clear();
                values.extend(d.terms.iter().map(|t| match *t {
                    Term::Node(k) => v_at(x, k),
                    Term::Current(k) => x[branch[k]],
                    Term::Time => 0.0,
                    Term::Slot(k) => slots[k],
                }));
                behaviour(d)(&values)
            }
            _ => continue,
        };
        into[d.a] -= amps;
        into[d.b] += amps;
    }
    (1..into.len()).filter(move |&k| {
        let v = v_at(x, k);
        v.abs() > OP_SMALL && into[k] * v.signum() > 0.5 * OP_LEAK * v.abs()
    })
}

/// Unknown of the branch current of every device (L, V, Bv: after the nodes, in device
/// order), `usize::MAX` for the others. Unknowns without ground.
pub(super) fn branch_unknowns(c: &Circuit) -> Vec<usize> {
    let mut next = c.names.len() - 1;
    let number = |d: &Device| {
        if matches!(d.kind(), Kind::L | Kind::V | Kind::Bv) {
            next += 1;
            next - 1
        } else {
            usize::MAX
        }
    };
    c.devices.iter().map(number).collect()
}

/// Voltages across the inductors whose current still grows in the operating point `x`, with
/// the terminals.
fn rising_inductors<'a>(
    c: &'a Circuit,
    x: &'a [f64],
) -> impl Iterator<Item = (f64, &'a Device)> + 'a {
    let inductors = c.devices.iter().filter(|d| d.kind() == Kind::L);
    inductors
        .map(|d| (v_at(x, d.a) - v_at(x, d.b), d))
        .filter(|(v, _)| v.abs() > OP_INDUCTOR)
}

/// The operating point `x` needs the second solve and [`refuted`].
pub(super) fn doubtful(c: &Circuit, x: &[f64], slots: &[f64]) -> bool {
    fed_nodes(c, x, slots).next().is_some() || rising_inductors(c, x).next().is_some()
}

/// Why the doubtful operating point `x` is none, from the second solve `check` (`None`: it
/// failed). A node held only by [`OP_LEAK`] moves with it (1 uA into a capacitor gives
/// 1e6 V), one with a DC path does not. An inductor with a DC voltage and no resistance
/// keeps the voltage however long the step is.
pub(super) fn refuted(
    c: &Circuit,
    x: &[f64],
    slots: &[f64],
    check: Option<&[f64]>,
) -> Option<&'static str> {
    let moved = |k: usize| {
        let a = v_at(x, k);
        check.is_some_and(|y| (a - v_at(y, k)).abs() > 0.1 * a.abs())
    };
    if fed_nodes(c, x, slots).any(moved) {
        return Some("operating point: a current flows into a node without a DC path");
    }
    let keeps = |(v, d): (f64, &Device)| {
        check.map_or(true, |y| {
            (v_at(y, d.a) - v_at(y, d.b)).abs() > 0.5 * v.abs()
        })
    };
    rising_inductors(c, x)
        .any(keeps)
        .then_some("operating point: a DC voltage across an inductor without resistance")
}

/// Warning of a transient that starts without its operating point.
pub(super) const NO_OPERATING_POINT: &str = "Operating point not found; transient starts from 0 V.";

/// The quantities a circuit stores: voltages across capacitances and junctions, inductor
/// currents. At a tiny step a node voltage is mostly rounding: between 10 uF and its 5 mOhm it
/// is `C / h * 30 V * 1e-16 * 5 mOhm`, 1e-6 V at 1e-16 s. The voltage across the capacitance is
/// exact at every step, and SPICE judges the step by it too (LoHuWiKa#223).
pub(super) struct Storage {
    /// Nodes of the capacitances, 0 is ground.
    pairs: Vec<(usize, usize)>,
    /// Branch unknowns of the inductors, counted from 1 as the nodes.
    branches: Vec<usize>,
    /// Nodes with a capacitance that something other than inductors joins to ground.
    held: Vec<usize>,
    /// There are nodes with a capacitance that only inductors join to ground. Nothing stores
    /// their voltage to ground: it is `L di/dt`, at small steps mostly rounding.
    ///
    /// The trapezoid rule keeps an error of `L di/dt` and only changes its sign, so a run leaves
    /// the small steps with one step of backward Euler, which forgets it (LoHuWiKa#160).
    loose: bool,
}

impl Storage {
    pub(super) fn of(c: &Circuit) -> Self {
        let branch = branch_unknowns(c);
        let of = |kind: Kind| {
            c.devices
                .iter()
                .enumerate()
                .filter(move |d| d.1.kind() == kind)
        };
        let pairs: Vec<(usize, usize)> = of(Kind::C)
            .map(|(_, d)| (d.a, d.b))
            .chain(c.junctions.iter().map(|j| (j.a, j.b)))
            .chain(of(Kind::Charge).flat_map(|(_, d)| charge_pairs(d)))
            .collect();
        // Smallest node of each group joined by anything but inductors and current sources.
        let mut group: Vec<usize> = (0..c.names.len()).collect();
        loop {
            let mut changed = false;
            for d in &c.devices {
                if matches!(d.kind(), Kind::L | Kind::I) {
                    continue;
                }
                let least = group[d.a].min(group[d.b]);
                changed |= group[d.a] != group[d.b];
                (group[d.a], group[d.b]) = (least, least);
            }
            if !changed {
                break;
            }
        }
        let mut nodes: Vec<usize> = pairs.iter().flat_map(|&(a, b)| [a, b]).collect();
        nodes.sort_unstable();
        nodes.dedup();
        let (held, loose): (Vec<usize>, Vec<usize>) =
            nodes.into_iter().partition(|&k| group[k] == 0);
        Self {
            pairs,
            branches: of(Kind::L).map(|(p, _)| branch[p] + 1).collect(),
            held,
            loose: !loose.is_empty(),
        }
    }

    /// Whether the next step of about `h` has to be an Euler step because the steps are about to
    /// leave the small ones: it clears the ringing of nodes that only inductors hold. The stored
    /// quantities go on judging until a step is really above [`TINY_LEAVE`]: the short Euler step
    /// is a small one, the node voltages would send the run back at once (LoHuWiKa#389).
    pub(super) fn clear(&self, tiny: &mut Tiny, h: f64, cfg: &Settings) -> bool {
        let now = *tiny == Tiny::On && self.loose && h >= TINY_LEAVE * cfg.max_step;
        if now {
            *tiny = Tiny::Cleared;
        }
        now
    }

    /// Error of the step `dt` from the solution `x` and its estimate `y`; both give the value of
    /// an unknown, 0 is ground. `ratio` is the error at the nodes, `factor` scales a difference
    /// to an error. `tiny`: the stored quantities judged the step before, and judge this one.
    pub(super) fn judge(
        &self,
        tiny: &mut Tiny,
        ratio: f64,
        (dt, factor): (f64, f64),
        x: impl Fn(usize) -> f64,
        y: impl Fn(usize) -> f64,
        cfg: &Settings,
    ) -> f64 {
        let scaled =
            |x: f64, y: f64| (x - y).abs() / (cfg.abs_tol + cfg.rel_tol * x.abs()) * factor;
        let at = |list: &[usize]| list.iter().map(|&i| scaled(x(i), y(i))).fold(0.0, smax);
        if dt >= TINY_LEAVE * cfg.max_step {
            *tiny = Tiny::Off;
            return ratio;
        }
        if *tiny == Tiny::Off {
            if ratio <= 1.0 {
                return ratio;
            }
            let only_loose = self.loose && at(&self.held) <= 1.0;
            if dt >= TINY_ENTER * cfg.max_step && !only_loose {
                return ratio;
            }
            *tiny = Tiny::On;
        }
        let across = |&(a, b): &(usize, usize)| scaled(x(a) - x(b), y(a) - y(b));
        smax(
            self.pairs.iter().map(across).fold(0.0, smax),
            at(&self.branches),
        )
    }
}

/// Nodes (without ground) whose voltage can hold a part `L di/dt`: the ends of the inductors, and
/// what resistors, switches and semiconductors join to them.
pub(super) fn inductive_nodes(c: &Circuit) -> Vec<bool> {
    let mut found = vec![false; c.names.len()];
    for d in c.devices.iter().filter(|d| d.kind() == Kind::L) {
        (found[d.a], found[d.b]) = (true, true);
    }
    loop {
        let mut changed = false;
        for d in &c.devices {
            let joins = matches!(
                d.kind(),
                Kind::R
                    | Kind::Sw
                    | Kind::D
                    | Kind::Led
                    | Kind::Nmos
                    | Kind::Pmos
                    | Kind::Npn
                    | Kind::Pnp
            );
            if joins && d.a > 0 && d.b > 0 && found[d.a] != found[d.b] {
                (found[d.a], found[d.b]) = (true, true);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    found.split_off(1)
}

/// Warning for a fixed step above a fifth of the run.
pub(super) const COARSE_STEP: &str =
    "Coarse fixed step: fast dynamics may be lost; use adaptive mode or smaller step.";

/// Text for settings that no solver takes.
pub(super) const INVALID_SETTINGS: &str = "invalid solver settings";

/// Refuse settings that no solver takes.
pub(super) fn check_settings(cfg: &Settings) -> Result<()> {
    if cfg.stop > 0.0 && cfg.max_step > 0.0 && cfg.abs_tol > 0.0 && cfg.rel_tol > 0.0 {
        Ok(())
    } else {
        invalid(INVALID_SETTINGS)
    }
}

/// Validate the settings and build the engine and the start state of a run.
fn setup<'a>(circuit: &'a Circuit, cfg: &'a Settings) -> Result<Setup<'a>> {
    check_settings(cfg)?;
    let c = circuit;
    let nodes = c.names.len() - 1;
    let branch = branch_unknowns(c);
    let n = nodes + branch.iter().filter(|&&b| b != usize::MAX).count();
    if n == 0 {
        return Err(Error::Solver("empty circuit".into()));
    }
    // Unknowns entering the adaptive local-error estimate: charge-storage states only.
    let mut lte_unknown = vec![false; n];
    for (p, d) in c.devices.iter().enumerate() {
        match d.kind() {
            Kind::C => {
                if d.a > 0 {
                    lte_unknown[d.a - 1] = true;
                }
                if d.b > 0 {
                    lte_unknown[d.b - 1] = true;
                }
            }
            Kind::L => lte_unknown[branch[p]] = true,
            // The charge is stored in its control voltages (LoHuWiKa#216).
            Kind::Charge => {
                for term in &d.terms {
                    if let Term::Node(k @ 1..) = *term {
                        lte_unknown[k - 1] = true;
                    }
                }
            }
            _ => {}
        }
    }
    for j in &c.junctions {
        if j.a > 0 {
            lte_unknown[j.a - 1] = true;
        }
        if j.b > 0 {
            lte_unknown[j.b - 1] = true;
        }
    }
    // Settings::lte_chgtol: the LTE norm of a node is at least chgtol / (total capacitance).
    let mut lte_floor = vec![0.0_f64; n];
    if cfg.lte_chgtol > 0.0 {
        let mut csum = vec![0.0_f64; n];
        for d in c.devices.iter().filter(|d| d.kind() == Kind::C) {
            if d.a > 0 {
                csum[d.a - 1] += d.v;
            }
            if d.b > 0 {
                csum[d.b - 1] += d.v;
            }
        }
        for j in &c.junctions {
            if j.a > 0 {
                csum[j.a - 1] += j.cj0;
            }
            if j.b > 0 {
                csum[j.b - 1] += j.cj0;
            }
        }
        for i in 0..n {
            if csum[i] > 0.0 && csum[i] <= cfg.lte_chgtol_cmax {
                lte_floor[i] = cfg.lte_chgtol / csum[i];
            }
        }
    }
    let np = c.devices.len();
    let mut state = State {
        t: 0.0,
        previous_h: 0.0,
        steps: 0,
        x: vec![0.0; n],
        x2: vec![0.0; n],
        cap_current: vec![0.0; np],
        restart: false,
        on: vec![false; np],
        sensed: vec![false; np],
        pending_level: vec![false; np],
        pending: vec![HUGE; np],
        x3: vec![0.0; n],
        previous_h2: 0.0,
        smooth: 0,
        junction_current: vec![0.0; c.junctions.len()],
        charge: Vec::new(),
        charge2: Vec::new(),
        pins: vec![0.0; c.pins.len()],
        slots: c.slots.clone(),
    };
    for (p, d) in c.devices.iter().enumerate() {
        if d.kind() == Kind::Sw {
            state.on[p] = d.initial;
        }
    }
    // Initial potentials: start values, or the first guess of the operating point.
    for (&node_id, &volts) in &c.initial {
        state.x[node_id - 1] = volts;
        state.x2[node_id - 1] = volts;
        state.x3[node_id - 1] = volts;
    }
    state.charge_junctions(&c.junctions);
    let linear = is_linear(c);
    let backend = match cfg.linear_backend {
        LinearBackend::Auto if !cfg.prefer_sparse => LinearBackend::Dense,
        other => other,
    };
    let steplog = if cfg.steplog.is_empty() {
        None
    } else {
        File::create(&cfg.steplog).ok()
    };
    let engine = Engine {
        circuit: c,
        cfg,
        n,
        nodes,
        branch: branch.clone(),
        backend,
        linear,
        frozen: None,
        leak: OP_LEAK,
        hold: false,
        sweep: false,
        inertia: 0.0,
        cache: LinearSolver::new(),
        reused: 0,
        matrix: Matrix::new(n, Vec::new()),
        basis: None,
        weak: leakage::groups(c, cfg),
        steplog,
        scratch: Scratch::default(),
        buffers: StepBuffers::default(),
        newton_max_default: cfg.newton_max.max(2) as usize,
        patient: false,
        fresh: false,
        damped: false,
        tiny: Tiny::Off,
        storage: Storage::of(circuit),
        inductive: inductive_nodes(circuit),
        newton_cut: cfg.newton_cut.max(1.5),
        bdf2_ratio: BDF2_MAX_RATIO,
        predict_guess: cfg.predict_guess,
        lte_hits: vec![0; n],
        newton_failure: None,
        drives: c.drivers.iter().map(Schedule::of).collect(),
        past: c
            .devices
            .iter()
            .filter_map(|d| d.delay)
            .map(|(_, seconds)| Past::new(seconds))
            .collect(),
        monitors: c
            .monitors
            .iter()
            .map(|m| PowerMonitor::new(m.ids[0], m.ids[1]))
            .collect(),
        interfaces: c.monitors.iter().map(monitor::Interface::new).collect(),
        bus_sources: monitor::bus_sources(c),
    };
    let result = SimResult {
        nodes: c.names.clone(),
        currents: c.current_names(),
        backend: "dense-LU".into(),
        threads: 1,
        ..SimResult::default()
    };
    Ok(Setup {
        engine,
        state,
        branch,
        result,
        n,
        nodes,
        lte_unknown,
        lte_floor,
    })
}

/// DC operating point by pseudo-transient continuation at frozen t = 0: backward-Euler
/// steps with growing h (the start of every transient with `operating_point`). On success
/// `state` holds the operating point and `result.operating_point` is set. A solver error
/// that stops the continuation is returned as `Ok(Err(..))`; other errors as `Err`.
fn find_operating_point(
    engine: &mut Engine<'_>,
    state: &mut State,
    result: &mut SimResult,
) -> Result<std::result::Result<(), Error>> {
    let mut op = state.clone();
    let mut next = state.clone();
    if let Some(e) = continuation(engine, &mut op, &mut next, result)? {
        return Ok(Err(e));
    }
    if let Some(e) = settle_op_switches(engine, &mut op, &mut next, result)? {
        return Ok(Err(e));
    }
    if !engine.circuit.machines.is_empty() {
        // The operating point belongs to the initial state after its `on_enter` (LoHuWiKa#229).
        let mut slots = std::mem::take(&mut op.slots);
        let changed = machine::start(engine.circuit, &op.point(&engine.branch), &mut slots);
        op.slots = slots;
        if changed {
            if let Some(e) = continuation(engine, &mut op, &mut next, result)? {
                return Ok(Err(e));
            }
            if let Some(e) = settle_op_switches(engine, &mut op, &mut next, result)? {
                return Ok(Err(e));
            }
        }
    }
    if let Some(why) = check_operating_point(engine, &op, &mut next) {
        return Ok(Err(Error::Solver(why.into())));
    }
    let initial = &engine.circuit.initial;
    let missed =
        |(&k, &v): (&usize, &f64)| (v_at(&op.x, k) - v).abs() > OP_HOLD_MISS * smax(1.0, v.abs());
    if engine.hold && initial.iter().any(missed) {
        return Ok(Err(Error::Solver(
            "operating point: the circuit does not allow an initial voltage".into(),
        )));
    }
    state.on.clone_from(&op.on);
    state.pins.clone_from(&op.pins);
    state.slots.clone_from(&op.slots);
    state.x.clone_from(&op.x);
    state.x2.clone_from(&op.x);
    state.charge_junctions(&engine.circuit.junctions);
    state.cap_current.iter_mut().for_each(|v| *v = 0.0);
    state.junction_current.iter_mut().for_each(|v| *v = 0.0);
    state.restart = true;
    result.operating_point = true;
    Ok(Ok(()))
}

/// Second look at a doubtful solution: why `op` is no operating point. The engine stays as it
/// was, so the run after it keeps its bits.
fn check_operating_point(
    engine: &mut Engine<'_>,
    op: &State,
    next: &mut State,
) -> Option<&'static str> {
    if !doubtful(engine.circuit, &op.x, &op.slots) {
        return None;
    }
    let (cache, reused) = (engine.cache.clone(), engine.reused);
    let mut start = op.clone();
    start.restart = true;
    start.steps = 0;
    engine.frozen = Some(0.0);
    engine.leak = OP_CHECK_LEAK;
    let solved = engine.step(&start, OP_CHECK_STEP, &mut 0, next).is_ok();
    engine.leak = OP_LEAK;
    engine.frozen = None;
    engine.newton_failure = None;
    (engine.cache, engine.reused) = (cache, reused);
    refuted(
        engine.circuit,
        &op.x,
        &op.slots,
        solved.then_some(&next.x[..]),
    )
}

/// Unknowns and pin currents of the DC operating point every transient starts from, `None` if
/// not found.
pub(super) fn start_solution(
    circuit: &Circuit,
    cfg: &Settings,
) -> Result<Option<(Vec<f64>, Vec<f64>)>> {
    let Setup {
        mut engine,
        mut state,
        mut result,
        ..
    } = setup(circuit, cfg)?;
    engine.hold = true;
    let found = find_operating_point(&mut engine, &mut state, &mut result)?;
    Ok(found.is_ok().then_some((state.x, state.pins)))
}

/// The pseudo-transient steps of [`find_operating_point`] from `op` to the solution in `op`.
/// Returns the solver error that stopped them.
fn continuation(
    engine: &mut Engine<'_>,
    op: &mut State,
    next: &mut State,
    result: &mut SimResult,
) -> Result<Option<Error>> {
    engine.frozen = Some(0.0);
    let mut stopped = None;
    let mut retries = if engine.circuit.op_retry || engine.sweep {
        OP_RETRIES
    } else {
        0
    };
    let mut hk = 1e-9_f64;
    while hk <= 1e6 * 1.0001 {
        op.restart = true;
        op.steps = 0;
        engine.newton_failure = None;
        match engine.step(op, hk, &mut result.newton_iterations, next) {
            Ok(()) => std::mem::swap(op, next),
            // A shorter step follows the change instead of jumping across it.
            Err(Error::Solver(_))
                if retries > 0 && engine.newton_failure.is_some() && hk > OP_STEP_MIN =>
            {
                retries -= 1;
                hk /= 10.0;
                continue;
            }
            Err(e @ Error::Solver(_)) => {
                stopped = Some(e);
                break;
            }
            Err(e) => return Err(e),
        }
        op.t = 0.0;
        hk *= 10f64.sqrt();
    }
    engine.frozen = None;
    Ok(stopped)
}

/// Bring the switches marked by [`Circuit::settle_switch`] to the state their control voltage
/// asks for (LoHuWiKa#010): change states, solve again, until nothing changes. No such switch:
/// no work. Returns the solver error that stopped it.
fn settle_op_switches(
    engine: &mut Engine<'_>,
    op: &mut State,
    next: &mut State,
    result: &mut SimResult,
) -> Result<Option<Error>> {
    let c = engine.circuit;
    let switches: Vec<usize> = (0..c.devices.len())
        .filter(|&i| {
            let d = &c.devices[i];
            d.settles || (engine.sweep && d.kind() == Kind::Sw)
        })
        .collect();
    // Every round changes at least one switch; a longer chain than this has no stable state.
    for _ in 0..2 * switches.len() + 8 {
        let mut changed = false;
        for &i in &switches {
            let d = &c.devices[i];
            let vc = v_at(&op.x, d.c) - v_at(&op.x, d.d);
            let on = if op.on[i] {
                vc >= d.q - d.r
            } else {
                vc > d.q + d.r
            };
            changed |= on != op.on[i];
            op.on[i] = on;
        }
        if !changed {
            return Ok(None);
        }
        if let Some(e) = continuation(engine, op, next, result)? {
            return Ok(Some(e));
        }
    }
    Ok(Some(Error::Solver(
        "operating point: a switch does not settle".into(),
    )))
}

/// Result of [`operating_point`].
pub(crate) enum OpRun {
    /// Converged: `samples[0]` of the result holds the operating point; `direct` tells
    /// whether a plain Newton solve converged too (no aid needed).
    Converged {
        result: Box<SimResult>,
        direct: bool,
    },
    /// Newton did not converge: largest scaled update and its unknown (node index from 0
    /// without ground, then branch currents).
    NotConverged { residual: f64, unknown: usize },
}

/// DC operating point with the code of the transient start (LoHuWiKa#061): the same values
/// as `samples[0]` of [`run`] with `operating_point`.
pub(crate) fn operating_point(circuit: &Circuit, cfg: &Settings) -> Result<OpRun> {
    // Direct Newton solve on its own engine: the continuation below stays bit-identical
    // to the transient start.
    let direct = {
        let Setup {
            mut engine,
            state,
            mut result,
            ..
        } = setup(circuit, cfg)?;
        engine.frozen = Some(0.0);
        let mut next = state.clone();
        let mut probe = state;
        probe.restart = true;
        engine
            .step(&probe, 1e6, &mut result.newton_iterations, &mut next)
            .is_ok()
    };
    let Setup {
        mut engine,
        mut state,
        branch,
        mut result,
        ..
    } = setup(circuit, cfg)?;
    match find_operating_point(&mut engine, &mut state, &mut result)? {
        Ok(()) => {
            record(circuit, &branch, &state, &mut result, None);
            Ok(OpRun::Converged {
                result: Box::new(result),
                direct,
            })
        }
        Err(e) => match engine.newton_failure {
            Some((residual, unknown)) => Ok(OpRun::NotConverged { residual, unknown }),
            None => Err(e),
        },
    }
}

/// One point of a DC sweep (LoHuWiKa#064): the operating point reached from the solution and the
/// switch states of `from`, by the same steps as [`operating_point`].
pub(crate) fn sweep_point(
    circuit: &Circuit,
    cfg: &Settings,
    from: Option<(&[f64], &[bool])>,
) -> Result<(SimResult, Vec<f64>, Vec<bool>)> {
    let Setup {
        mut engine,
        mut state,
        branch,
        mut result,
        ..
    } = setup(circuit, cfg)?;
    engine.sweep = true;
    if let Some((x, on)) = from {
        if x.len() != state.x.len() || on.len() != state.on.len() {
            return invalid("sweep: the circuit is not the one of the previous point");
        }
        state.x.copy_from_slice(x);
        state.x2.copy_from_slice(x);
        state.x3.copy_from_slice(x);
        state.on.copy_from_slice(on);
        state.charge_junctions(&circuit.junctions);
    }
    if find_operating_point(&mut engine, &mut state, &mut result)?.is_err() {
        // At a threshold the nearby solution is gone, and nets without storage would have to
        // jump to the other one.
        engine.inertia = OP_INERTIA;
        find_operating_point(&mut engine, &mut state, &mut result)??;
    }
    record(circuit, &branch, &state, &mut result, None);
    Ok((result, state.x, state.on))
}

/// Operating point of the small-signal analysis (LoHuWiKa#065).
pub(super) struct Bias {
    pub(super) x: Vec<f64>,
    /// Switch or driver output closed to its first side, per device.
    pub(super) on: Vec<bool>,
    pub(super) slots: Vec<f64>,
}

/// The operating point with all switches settled, as the first of a sweep. `Err` inside: no
/// convergence, with the largest scaled update and its unknown.
pub(super) fn bias_point(
    circuit: &Circuit,
    cfg: &Settings,
) -> Result<std::result::Result<Bias, (f64, usize)>> {
    let Setup {
        mut engine,
        mut state,
        mut result,
        ..
    } = setup(circuit, cfg)?;
    engine.sweep = true;
    match find_operating_point(&mut engine, &mut state, &mut result)? {
        Ok(()) => Ok(Ok(Bias {
            x: state.x,
            on: state.on,
            slots: state.slots,
        })),
        Err(e) => engine.newton_failure.map(Err).ok_or(e),
    }
}

/// Solver failure at the smallest step: `message` with the time and the step size.
fn step_error(message: &str, t: f64, dt: f64) -> Error {
    Error::Solver(format!(
        "{message} (t={} s, dt={} s)",
        format_g(t, 9),
        format_g(dt, 3)
    ))
}

/// Control values of one B source at the step start, end and middle; reused over the run.
#[derive(Default)]
pub(super) struct JumpBuf {
    v0: Vec<f64>,
    v1: Vec<f64>,
    mid: Vec<f64>,
}

/// No device has a current that bends with the voltage.
pub(super) fn is_linear(c: &Circuit) -> bool {
    !c.devices.iter().any(|d| {
        d.curve.is_some()
            || matches!(
                d.kind(),
                Kind::D
                    | Kind::Nmos
                    | Kind::Npn
                    | Kind::Pnp
                    | Kind::Pmos
                    | Kind::Led
                    | Kind::Bi
                    | Kind::Bv
                    | Kind::Charge
            )
    })
}

/// Adds the warning about fixed steps that are long for the run.
pub(super) fn warn_coarse(cfg: &Settings, result: &mut SimResult) {
    if cfg.adaptive || cfg.max_step <= cfg.stop / 5.0 {
        return;
    }
    if !result.warning.is_empty() {
        result.warning.push('\n');
    }
    result.warning.push_str(COARSE_STEP);
}

/// A behavioural source jumped inside the step from `before` to `after` (LoHuWiKa#119):
/// its value at the middle of the step (controls interpolated) equals the value at one
/// end, the two ends differ.
///
/// `x`, `t`: unknowns without ground and time of the two points; `slots` are constant between.
pub(super) fn behaviour_jump(
    c: &Circuit,
    branch: &[usize],
    x: [&[f64]; 2],
    t: [f64; 2],
    slots: &[f64],
    buf: &mut JumpBuf,
) -> bool {
    let ctl = Controls {
        branch,
        drivers: &[],
        drives: &[],
        past: None,
        slots,
    };
    let tm = 0.5 * (t[0] + t[1]);
    let JumpBuf { v0, v1, mid } = buf;
    for d in &c.devices {
        if !matches!(d.kind(), Kind::Bv | Kind::Bi) || d.delay.is_some() {
            continue;
        }
        let Some(f) = d.fn_.as_ref() else { continue };
        v0.clear();
        v1.clear();
        mid.clear();
        for &term in &d.terms {
            let a = ctl.value(x[0], term, t[0]);
            let b = ctl.value(x[1], term, t[1]);
            v0.push(a);
            v1.push(b);
            mid.push(if matches!(term, Term::Time) {
                tm
            } else {
                0.5 * (a + b)
            });
        }
        let (f0, f1, fm) = (f(v0), f(v1), f(mid));
        let span = (f1 - f0).abs();
        if span > 1e-6 + 1e-3 * smax(f0.abs(), f1.abs())
            && ((fm - f0).abs() <= 0.01 * span || (fm - f1).abs() <= 0.01 * span)
        {
            return true;
        }
    }
    false
}

/// A diode that blocks at the start of the step conducts at its end (LoHuWiKa#160).
/// The unknowns have no ground.
pub(super) fn diode_turned_on(c: &Circuit, before: &[f64], after: &[f64]) -> bool {
    let volts = |x: &[f64], d: &Device| v_at(x, d.a) - v_at(x, d.b);
    c.devices
        .iter()
        .any(|d| d.kind() == Kind::D && volts(before, d) < 0.0 && volts(after, d) > 0.4)
}

/// The currents of the capacitors after one step (`full`) and after two half steps (`halves`)
/// differ by more than a tenth of the largest one: the trapezoid rule would ring from here on.
/// The currents come as capacitors and junction charges.
pub(super) fn charge_rings(full: [&[f64]; 2], halves: [&[f64]; 2]) -> bool {
    let size = |v: [&[f64]; 2]| v.into_iter().flatten().fold(0.0, |m, i| smax(m, i.abs()));
    let limit = 0.1 * smax(size(full), size(halves));
    let pairs = full.into_iter().flatten().zip(halves.into_iter().flatten());
    pairs.into_iter().any(|(a, b)| (a - b).abs() > limit)
}

/// A transient run in progress: everything the time loop carries from one step to the next
/// (LoHuWiKa#029). [`run`] drives it to `Settings::stop` in one piece, the public
/// [`Transient`](super::stepwise::Transient) in pieces.
pub(super) struct Run<'a> {
    circuit: &'a Circuit,
    cfg: &'a Settings,
    engine: Engine<'a>,
    /// Last accepted point.
    state: State,
    /// Branch unknown per device (`usize::MAX` for none).
    branch: Vec<usize>,
    result: SimResult,
    n: usize,
    nodes: usize,
    lte_unknown: Vec<bool>,
    lte_floor: Vec<f64>,
    // Step results; a state is swapped in on acceptance, never cloned. Their contents do
    // not carry from one loop pass to the next.
    next: State,
    half: State,
    half2: State,
    middle: State,
    /// Proposed size of the next step.
    h: f64,
    /// Step attempts so far, against `max_steps`.
    count: u64,
    max_steps: u64,
    /// Fixed step: adaptive steps from a behavioural-source jump (LoHuWiKa#119) or a switch
    /// event (LoHuWiKa#137) until the local error allows the maximum step again.
    settling: bool,
    /// Error that stopped a fixed step, while the adaptive steps of `settling` try to get past it.
    stuck: Option<Error>,
    /// Search for an input threshold of a state machine (LoHuWiKa#229).
    search: Search,
    jump_buf: JumpBuf,
    /// Piece ends before `stop` (LoHuWiKa#029), sorted: breakpoints on top of the circuit's.
    stops: Vec<f64>,
    /// Receiver of the samples; `None`: they are kept in `result.samples`.
    rows: Option<Rows<'a>>,
}

/// Counters of the run up to a row (LoHuWiKa#019).
#[derive(Clone, Copy)]
pub(crate) struct Counts {
    pub(super) accepted: u32,
    pub(super) rejected: u32,
    pub(super) newton_iterations: u32,
    /// With a period cache (LoHuWiKa#031).
    pub(super) cache: Option<crate::period_cache::PeriodCacheCounts>,
}

impl Counts {
    pub(super) fn of(result: &SimResult, newton_iterations: u32) -> Self {
        Self {
            accepted: result.accepted,
            rejected: result.rejected,
            newton_iterations,
            cache: None,
        }
    }
}

/// Samples handed out row by row instead of being kept (see [`Circuit::run_rows`]).
pub(super) struct Rows<'a> {
    /// Returns whether the run can end after the row.
    pub(super) sink: &'a mut dyn FnMut(&[f64], Counts) -> bool,
    pub(super) row: Vec<f64>,
    /// The answer of `sink` to the last row.
    pub(super) done: bool,
}

/// Copy of everything a [`Run`] needs to continue from one point (LoHuWiKa#029). Scratch
/// buffers whose contents never carry over (step results, Newton buffers) are left out.
#[derive(Clone, Debug)]
pub(super) struct RunState {
    state: State,
    h: f64,
    count: u64,
    settling: bool,
    stuck: Option<Error>,
    search: Search,
    stops: Vec<f64>,
    /// Samples recorded up to this point.
    samples: usize,
    /// Link violations up to this point.
    link_violations: usize,
    switch_events: u32,
    accepted: u32,
    rejected: u32,
    newton_iterations: u32,
    post_switch_skipped: u32,
    warning: String,
    notices: Vec<String>,
    operating_point: bool,
    /// Linear solver with its factors and pivot order: a reused or rebuilt factorization
    /// must give the same bits as in the original run.
    cache: LinearSolver,
    reused: u32,
    /// Stamped positions of the matrix, ascending.
    stamped: Vec<usize>,
    basis: Option<Basis>,
    lte_hits: Vec<u32>,
    newton_failure: Option<(f64, usize)>,
    tiny: Tiny,
    drives: Vec<Schedule>,
    past: Vec<Past>,
    monitors: Vec<PowerMonitor>,
    interfaces: Vec<monitor::Interface>,
}

impl RunState {
    /// Time of the last accepted point.
    pub(super) fn time(&self) -> f64 {
        self.state.t
    }

    /// Bytes held on the heap (vector lengths, not capacities).
    pub(super) fn heap_bytes(&self) -> usize {
        fn bytes<T>(v: &[T]) -> usize {
            std::mem::size_of_val(v)
        }
        let s = &self.state;
        bytes(&s.x)
            + bytes(&s.x2)
            + bytes(&s.x3)
            + bytes(&s.cap_current)
            + bytes(&s.on)
            + bytes(&s.sensed)
            + bytes(&s.pending_level)
            + bytes(&s.pending)
            + bytes(&s.junction_current)
            + bytes(&s.charge)
            + bytes(&s.charge2)
            + bytes(&s.pins)
            + bytes(&s.slots)
            + bytes(&self.stops)
            + self.warning.len()
            + self
                .notices
                .iter()
                .map(|n| std::mem::size_of::<String>() + n.len())
                .sum::<usize>()
            + self.cache.heap_bytes()
            + bytes(&self.stamped)
            + self.basis.as_ref().map_or(0, Basis::heap_bytes)
            + bytes(&self.lte_hits)
            + bytes(&self.drives)
            + self.drives.iter().map(Schedule::heap_bytes).sum::<usize>()
            + self.past.iter().map(Past::heap_bytes).sum::<usize>()
            + bytes(&self.monitors)
            + bytes(&self.interfaces)
    }
}

impl<'a> Run<'a> {
    /// Validate the settings, find the operating point if asked, record the first sample.
    pub(super) fn start(circuit: &'a Circuit, cfg: &'a Settings) -> Result<Self> {
        Self::start_with(circuit, cfg, None)
    }

    /// [`start`](Self::start) with a receiver of the samples.
    fn start_with(circuit: &'a Circuit, cfg: &'a Settings, rows: Option<Rows<'a>>) -> Result<Self> {
        Self::begin(circuit, cfg, rows, cfg.operating_point)
    }

    /// The run of `circuit` from the captured point `s` of a run with other element values
    /// (LoHuWiKa#074): node voltages and inductor currents stay, and with them the state of the
    /// capacitors and inductors. As after a breakpoint, the next step is short and of first order.
    /// `result` holds the samples of the earlier run.
    pub(super) fn resume(
        circuit: &'a Circuit,
        cfg: &'a Settings,
        s: &RunState,
        result: SimResult,
    ) -> Result<Self> {
        let mut run = Self::begin(circuit, cfg, None, false)?;
        run.result = result;
        // Factors and unknowns of the matrix belong to the old values.
        let unused = run.engine.cache.clone();
        run.apply(s);
        run.engine.cache = unused;
        run.engine.basis = None;
        run.state.restart = true;
        run.finish();
        Ok(run)
    }

    /// Validate the settings, find the operating point if `solve`, record the first sample.
    fn begin(
        circuit: &'a Circuit,
        cfg: &'a Settings,
        mut rows: Option<Rows<'a>>,
        solve: bool,
    ) -> Result<Self> {
        let Setup {
            mut engine,
            mut state,
            branch,
            mut result,
            n,
            nodes,
            lte_unknown,
            lte_floor,
        } = setup(circuit, cfg)?;
        engine.hold = true;
        if solve && find_operating_point(&mut engine, &mut state, &mut result)?.is_err() {
            result.warning = NO_OPERATING_POINT.into();
        }
        warn_coarse(cfg, &mut result);
        engine.remember(&state, true);
        engine.serve(&mut state, &mut result);
        record(circuit, &branch, &state, &mut result, rows.as_mut());
        Ok(Self {
            circuit,
            cfg,
            engine,
            next: state.clone(),
            half: state.clone(),
            half2: state.clone(),
            middle: state.clone(),
            state,
            branch,
            result,
            n,
            nodes,
            lte_unknown,
            lte_floor,
            h: cfg.max_step,
            count: 0,
            max_steps: cfg.step_limit(),
            settling: false,
            stuck: None,
            search: Search::OFF,
            jump_buf: JumpBuf::default(),
            stops: Vec::new(),
            rows,
        })
    }

    /// The circuit of the run.
    pub(super) fn circuit(&self) -> &'a Circuit {
        self.circuit
    }

    /// The settings of the run.
    pub(super) fn settings(&self) -> &'a Settings {
        self.cfg
    }

    /// Time of the last accepted point.
    pub(super) fn time(&self) -> f64 {
        self.state.t
    }

    /// Unknowns of the MNA system.
    pub(super) fn unknowns(&self) -> usize {
        self.n
    }

    /// Samples, counters and warnings so far (counters of the linear solver as of the
    /// last [`finish`](Self::finish)).
    pub(super) fn result(&self) -> &SimResult {
        &self.result
    }

    /// Keep a violation of a communication link.
    pub(super) fn add_link_violation(&mut self, v: crate::comm::LinkViolation) {
        self.result.link_violations.push(v);
    }

    /// The power monitor `name`.
    pub(super) fn power_monitor(&mut self, name: &str) -> Option<&mut PowerMonitor> {
        let engine = &mut self.engine;
        let k = engine.circuit.monitors.iter().position(|m| m.name == name);
        k.and_then(|k| engine.monitors.get_mut(k))
    }

    /// Take the result out of the run.
    pub(super) fn into_result(self) -> SimResult {
        self.result
    }

    /// Whether driver `k` is a load driver (LoHuWiKa#106).
    pub(super) fn is_load(&self, k: usize) -> bool {
        self.engine.drives[k].load.is_some()
    }

    /// Add `seg` to the schedule of load driver `k`; the caller checked both.
    pub(super) fn load(&mut self, k: usize, seg: super::load::LoadSegment, now: f64) {
        if let Some(load) = self.engine.drives[k].load.as_mut() {
            load.push(seg, now);
        }
    }

    /// Schedule of analog driver `k` (LoHuWiKa#243), `None` for another driver.
    pub(super) fn analog(&mut self, k: usize) -> Option<&mut super::analog::AnalogSchedule> {
        self.engine.drives.get_mut(k)?.analog.as_mut()
    }

    /// Add `seg` to the schedule of pin driver `k` (LoHuWiKa#057); the caller checked both.
    pub(super) fn drive(&mut self, k: usize, seg: super::drive::DriveSegment, now: f64) {
        self.engine.drives[k].push(seg, now);
    }

    /// Add a piece end before `stop` as breakpoint (LoHuWiKa#029): the run lands on it as on
    /// a breakpoint of the circuit.
    /// Piece ends already passed have no effect any more and are dropped: a co-simulation
    /// adds one per output event, and every snapshot copies the list.
    pub(super) fn add_stop(&mut self, t: f64) {
        let passed = self.stops.partition_point(|&b| b <= self.state.t);
        self.stops.drain(..passed);
        if let Err(pos) = self.stops.binary_search_by(|x| x.total_cmp(&t)) {
            self.stops.insert(pos, t);
        }
    }

    /// Take back [`add_stop`](Self::add_stop).
    pub(super) fn remove_stop(&mut self, t: f64) {
        self.stops.retain(|&b| b != t);
    }

    /// Copy of the state needed to continue from the last accepted point.
    pub(super) fn capture(&self) -> RunState {
        let e = &self.engine;
        let r = &self.result;
        RunState {
            state: self.state.clone(),
            h: self.h,
            count: self.count,
            settling: self.settling,
            stuck: self.stuck.clone(),
            search: self.search,
            stops: self.stops.clone(),
            samples: r.samples.len(),
            link_violations: r.link_violations.len(),
            switch_events: r.switch_events,
            accepted: r.accepted,
            rejected: r.rejected,
            newton_iterations: r.newton_iterations,
            post_switch_skipped: r.post_switch_skipped,
            warning: r.warning.clone(),
            notices: r.notices.clone(),
            operating_point: r.operating_point,
            cache: e.cache.clone(),
            reused: e.reused,
            stamped: e.matrix.at.clone(),
            basis: e.basis.clone(),
            lte_hits: e.lte_hits.clone(),
            newton_failure: e.newton_failure,
            tiny: e.tiny,
            drives: e.drives.clone(),
            past: e.past.clone(),
            monitors: e.monitors.clone(),
            interfaces: e.interfaces.clone(),
        }
    }

    /// Go back to a captured point of a run of the same circuit. Samples recorded after it
    /// are removed.
    pub(super) fn apply(&mut self, s: &RunState) {
        self.state.assign(&s.state);
        self.h = s.h;
        self.count = s.count;
        self.settling = s.settling;
        self.stuck.clone_from(&s.stuck);
        self.search = s.search;
        self.stops.clone_from(&s.stops);
        let r = &mut self.result;
        r.samples.truncate(s.samples);
        r.link_violations.truncate(s.link_violations);
        r.switch_events = s.switch_events;
        r.accepted = s.accepted;
        r.rejected = s.rejected;
        r.newton_iterations = s.newton_iterations;
        r.post_switch_skipped = s.post_switch_skipped;
        r.warning.clone_from(&s.warning);
        r.notices.clone_from(&s.notices);
        r.operating_point = s.operating_point;
        let e = &mut self.engine;
        e.cache.clone_from(&s.cache);
        e.reused = s.reused;
        e.matrix = Matrix::new(self.n, s.stamped.clone());
        e.basis.clone_from(&s.basis);
        e.lte_hits.clone_from(&s.lte_hits);
        e.newton_failure = s.newton_failure;
        e.patient = false;
        e.tiny = s.tiny;
        e.drives.clone_from(&s.drives);
        e.past.clone_from(&s.past);
        e.monitors.clone_from(&s.monitors);
        e.interfaces.clone_from(&s.interfaces);
        self.finish();
    }

    /// Step until the time reaches `until` (at most `Settings::stop`). The time loop of the
    /// C++ `Circuit::run`; on error the state stays at the last accepted point.
    pub(super) fn advance(&mut self, until: f64) -> Result<()> {
        self.advance_while(until, &mut |_| true)
    }

    /// [`advance`](Self::advance) that asks `go_on` after every accepted step, with its time.
    pub(super) fn advance_while(
        &mut self,
        until: f64,
        go_on: &mut dyn FnMut(f64) -> bool,
    ) -> Result<()> {
        let Run {
            circuit: c,
            cfg,
            engine,
            state,
            branch,
            result,
            n,
            nodes,
            lte_unknown,
            lte_floor,
            next,
            half,
            half2,
            middle,
            h,
            count,
            max_steps,
            settling,
            stuck,
            search,
            jump_buf,
            stops,
            rows,
        } = self;
        let (c, cfg, n, nodes, max_steps) = (*c, *cfg, *n, *nodes, *max_steps);
        let machines = !c.machines.is_empty();
        while state.t < until - 1e-14 && !rows.as_ref().is_some_and(|r| r.done) {
            *count += 1;
            if *count > max_steps {
                return Err(Error::Solver(format!(
                    "maximum step count {max_steps} exceeded at t = {:.6e} s; raise it with --max-steps",
                    state.t
                )));
            }
            if machines && *count == 1 {
                // A machine can leave its initial state at once.
                let run = (&mut *engine, &mut *state, &mut *next);
                settle_events(run, branch, result, rows, settling, false)?;
                if rows.as_ref().is_some_and(|r| r.done) {
                    break;
                }
            }
            let events_before = result.switch_events;
            let mut limit = cfg.stop - state.t;
            // Interference sources (LoHuWiKa#104) need fine steps on their pulse fronts.
            let mut wave_step = f64::INFINITY;
            let mut past_step = f64::INFINITY;
            // Same tolerance as Waveform::next_event: a boundary just reached is not hit again.
            let after = reached(state.t);
            for d in &c.devices {
                if let Some(k) = d.drive {
                    limit = smin(
                        limit,
                        c.drivers[k].next_break(&engine.drives[k], after) - state.t,
                    );
                } else if d.kind() == Kind::V || (d.kind() == Kind::I && d.shaped) {
                    limit = smin(limit, d.wave.next_event(state.t) - state.t);
                    wave_step = smin(wave_step, d.wave.step_limit(state.t));
                }
            }
            for past in &engine.past {
                let (kink, third) = past.limits(after);
                limit = smin(limit, kink - state.t);
                past_step = smin(past_step, third - state.t);
            }
            let output = monitor::next_output(c, (&engine.monitors, &engine.interfaces), state.t);
            past_step = smin(past_step, output - state.t);
            for &due in &state.pending {
                if due > state.t {
                    limit = smin(limit, due - state.t);
                }
            }
            // Longest step up to an event of a state machine.
            let mut machine_step = f64::INFINITY;
            if machines {
                let due = machine::next_timeout(c, &state.point(branch), &state.slots);
                machine_step = smin(due - state.t, search.step);
                limit = smin(limit, due - state.t);
            }
            {
                let own = c.breakpoints.iter().find(|&&b| b > after);
                // Piece ends count as breakpoints of the circuit (LoHuWiKa#029).
                let piece = stops.iter().find(|&&b| b > after);
                let first = match (own, piece) {
                    (Some(&a), Some(&b)) => Some(smin(a, b)),
                    (a, b) => a.or(b).copied(),
                };
                if let Some(bp) = first {
                    limit = smin(limit, bp - state.t);
                }
            }
            state.restart |= engine.storage.clear(&mut engine.tiny, *h, cfg);
            let window = smin(smin(smin(*h, limit), wave_step), past_step);
            past_step = smin(
                past_step,
                engine.pulse_step(state, window, &mut result.notices),
            );
            let mut dt = smin(window, past_step);
            // As ngspice after a breakpoint: the first-order restart step is kept short.
            if state.restart && state.steps > 0 {
                dt = smin(dt, smax(0.1 * *h, cfg.max_step * 1e-6));
            }
            if cfg.method == Method::BDF2 && state.previous_h > 0.0 {
                // Step doubling accepts two half steps: the ratio limit holds for those. A limit
                // on the full step would never let the step grow (LoHuWiKa#225).
                let halves = if cfg.adaptive || *settling { 2.0 } else { 1.0 };
                dt = smin(dt, halves * BDF2_MAX_RATIO * state.previous_h);
            }
            // `hits_event` misses a largest step that ends exactly at the event.
            let event = (state.t + limit, 1e-9 * limit + 4.0 * f64::EPSILON * state.t);
            let hits_event = limit < *h && limit < cfg.stop - state.t && limit <= past_step;
            let least = least_step(cfg.max_step, limit);
            dt = smin(dt, search.step);
            // The step up to an event says nothing about the size of the next one.
            let usual = if machine_step <= dt { *h } else { 0.0 };
            if dt <= 0.0 {
                return Err(Error::Solver("non-positive simulation timestep".into()));
            }
            // Predictor error estimate needs three smooth trapezoid points.
            let predict = cfg.adaptive
                && cfg.lte_method == LteMethod::Predictor
                && cfg.method == Method::Trapezoid
                && !state.restart
                && state.smooth >= 3
                && state.previous_h > 0.0
                && state.previous_h2 > 0.0;
            if predict {
                // `next` is the corrected solution; `state` stays the previous point until accepted.
                match engine.step(state, dt, &mut result.newton_iterations, next) {
                    Ok(()) => (engine.patient, engine.fresh) = (false, false),
                    Err(Error::Solver(message)) => {
                        let smallest = dt < cfg.max_step * 1e-6;
                        if (engine.tiny != Tiny::Off || smallest) && engine.last_attempt() {
                            *h = dt;
                            continue;
                        }
                        if smallest {
                            if engine.forget(state) || engine.change_basis() {
                                *h = dt;
                                continue;
                            }
                            return Err(step_error(&message, state.t, dt));
                        }
                        *h = dt / engine.newton_cut;
                        result.rejected += 1;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
                // Quadratic Lagrange extrapolation through t_n, t_{n-1}, t_{n-2} to t_n + dt; the
                // predictor error scales to the corrector LTE (Milne's device, as ngspice CKTterr).
                let h1 = state.previous_h;
                let h2 = state.previous_h2;
                let l0 = (dt + h1) * (dt + h1 + h2) / (h1 * (h1 + h2));
                let l1 = -dt * (dt + h1 + h2) / (h1 * h2);
                let l2 = dt * (dt + h1) / (h2 * (h1 + h2));
                let trap = dt * dt * dt / 12.0;
                let scale = trap / (trap + dt * (dt + h1) * (dt + h1 + h2) / 6.0);
                let mut ratio = 0.0_f64;
                let mut worst_i: Option<usize> = None;
                for i in 0..n {
                    if !lte_unknown[i] {
                        continue;
                    }
                    let xp = l0 * state.x[i] + l1 * state.x2[i] + l2 * state.x3[i];
                    let norm = smax(
                        cfg.abs_of(i < nodes) + cfg.rel_tol * next.x[i].abs(),
                        lte_floor[i],
                    );
                    let r = (next.x[i] - xp).abs() * scale / norm;
                    if r > ratio {
                        ratio = r;
                        worst_i = Some(i);
                    }
                }
                ratio /= cfg.trtol;
                if engine.steplog.is_some() && ratio > 0.5 {
                    if let Some(i) = worst_i {
                        engine.lte_hits[i] += 1;
                    }
                }
                let xp = |k: usize| {
                    l0 * v_at(&state.x, k) + l1 * v_at(&state.x2, k) + l2 * v_at(&state.x3, k)
                };
                let (x, by) = (|k: usize| v_at(&next.x, k), (dt, scale / cfg.trtol));
                ratio = engine
                    .storage
                    .judge(&mut engine.tiny, ratio, by, x, xp, cfg);
                if ratio > 1.0 && dt > least {
                    result.rejected += 1;
                    *h = dt * (0.9 / lohuwika_math::cbrt(ratio)).clamp(0.2, 0.8);
                    continue;
                }
                let tsw = engine.crossing(state, next);
                if tsw < next.t && next.t - tsw > 1e-3 * dt && tsw - state.t > cfg.max_step * 1e-6 {
                    *h = (tsw - state.t) * (1.0 + 1e-6);
                    continue;
                }
                if machines {
                    let (a, b) = (state.point(branch), next.point(branch));
                    if search.cut(c, &a, &b, dt, &state.slots, cfg.max_step) {
                        result.rejected += 1;
                        continue;
                    }
                }
                // `next` now holds the previous point.
                std::mem::swap(state, next);
                state.restart = hits_event;
                *h = if ratio > 1.0 {
                    smin(cfg.max_step, 2.0 * dt)
                } else {
                    smin(
                        cfg.max_step,
                        dt * (0.9 / lohuwika_math::cbrt(smax(ratio, 1e-6))).clamp(0.2, 2.0),
                    )
                };
                settle(c, next, state, result);
            } else if cfg.adaptive || *settling {
                engine.damped = stuck.is_some();
                // `next` = one full step, `half2` = two half steps; `state` stays the previous point.
                // The full step only estimates the error, it is never accepted: no stability
                // limit, but the same method as the half steps.
                engine.bdf2_ratio = 2.0 * BDF2_MAX_RATIO;
                let full = engine.step(state, dt, &mut result.newton_iterations, next);
                engine.bdf2_ratio = BDF2_MAX_RATIO;
                let attempt = full
                    .and_then(|()| {
                        engine.step(state, dt / 2.0, &mut result.newton_iterations, half)
                    })
                    .and_then(|()| {
                        half.restart |= engine.fresh;
                        engine.step(half, dt / 2.0, &mut result.newton_iterations, half2)
                    });
                match attempt {
                    Ok(()) => (engine.patient, engine.fresh) = (false, false),
                    Err(Error::Solver(message)) => {
                        let smallest = dt < cfg.max_step * 1e-6;
                        if (engine.tiny != Tiny::Off || smallest) && engine.last_attempt() {
                            *h = dt;
                            continue;
                        }
                        if smallest {
                            if engine.forget(state) || engine.change_basis() {
                                *h = dt;
                                continue;
                            }
                            return Err(stuck
                                .take()
                                .unwrap_or_else(|| step_error(&message, state.t, dt)));
                        }
                        *h = dt / engine.newton_cut;
                        result.rejected += 1;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
                // Local error only on node potentials and inductor currents.
                let mut worst = 0.0_f64;
                for i in (0..n).filter(|&i| lte_unknown[i]) {
                    let norm = cfg.abs_of(i < nodes)
                        + cfg.rel_tol * smax(next.x[i].abs(), half2.x[i].abs());
                    worst = smax(worst, (next.x[i] - half2.x[i]).abs() / norm);
                }
                worst /= cfg.trtol;
                let (x, y) = (|k| v_at(&half2.x, k), |k| v_at(&next.x, k));
                let by = (dt, 1.0 / cfg.trtol);
                worst = engine.storage.judge(&mut engine.tiny, worst, by, x, y, cfg);
                if worst > 1.0 && dt > least {
                    result.rejected += 1;
                    *h = dt * (0.85 / worst.sqrt()).clamp(0.2, 0.8);
                    continue;
                }
                let tsw = engine.crossing(state, half2);
                if tsw < half2.t && half2.t - tsw > 1e-3 * dt && tsw - state.t > cfg.max_step * 1e-6
                {
                    *h = (tsw - state.t) * (1.0 + 1e-6);
                    continue;
                }
                // Settling (LoHuWiKa#119): a B-source jump is placed to `1e-9` of the maximum step
                // as on a fixed-step source ramp (LoHuWiKa#117); the local error does not see it
                // when the jumping node stores no charge.
                if *settling
                    && dt > cfg.max_step * FIXED_MIN_STEP
                    && behaviour_jump(
                        c,
                        branch,
                        [&state.x, &half2.x],
                        [state.t, half2.t],
                        &state.slots,
                        jump_buf,
                    )
                {
                    result.rejected += 1;
                    *h = dt / 2.0;
                    continue;
                }
                if machines {
                    let (a, b) = (state.point(branch), half2.point(branch));
                    if search.cut(c, &a, &b, dt, &state.slots, cfg.max_step) {
                        result.rejected += 1;
                        continue;
                    }
                }
                // `half2` now holds the previous point.
                std::mem::swap(state, half2);
                state.restart = hits_event;
                *h = if worst > 1.0 {
                    smin(cfg.max_step, 2.0 * dt)
                } else {
                    smin(
                        cfg.max_step,
                        dt * (0.85 / smax(worst, 1e-6).sqrt()).clamp(0.6, 2.0),
                    )
                };
                settle(c, half2, state, result);
                if *settling && worst <= 1.0 && dt >= cfg.max_step * (1.0 - 1e-9) {
                    *settling = false;
                    state.restart |= stuck.take().is_some();
                    *h = cfg.max_step;
                }
            } else {
                // Nonlinear algebraic outputs can bend sharply even under a linear input ramp.
                // `state` stays the point before the step until the candidate `next` is accepted.
                engine.newton_failure = None;
                engine.damped = false;
                loop {
                    if let Err(e) = engine.step(state, dt, &mut result.newton_iterations, next) {
                        *stuck = Some(engine.past_inductor(e)?);
                        break;
                    }
                    // The initial zero state is not a solved algebraic operating point.
                    let mut ramp = false;
                    if !engine.linear && state.steps > 0 {
                        for part in c.devices.iter() {
                            if let Some(k) = part.drive {
                                let (dr, s) = (&c.drivers[k], &engine.drives[k]);
                                let at = |t: f64| {
                                    let analog = s.analog.as_ref();
                                    (dr.amps(s, t), analog.map(|a| a.siemens(t)))
                                };
                                if at(state.t + dt * 0.25) != at(state.t + dt * 0.75) {
                                    ramp = true;
                                }
                            } else if (part.kind() == Kind::V
                                || (part.kind() == Kind::I && part.shaped))
                                && part.wave.at(state.t + dt * 0.25)
                                    != part.wave.at(state.t + dt * 0.75)
                            {
                                ramp = true;
                            }
                        }
                    }
                    let mut worst = 0.0_f64;
                    // Every node off the interpolation sits at one end of the step: a jump
                    // (threshold of a B source, LoHuWiKa#117), not a smooth bend.
                    let mut only_jumps = true;
                    let mut inductive = false;
                    if ramp {
                        let its = &mut result.newton_iterations;
                        if let Err(e) = engine.step(state, dt / 2.0, its, middle) {
                            *stuck = Some(engine.past_inductor(e)?);
                            break;
                        }
                        for i in 0..nodes {
                            let interpolated = (state.x[i] + next.x[i]) / 2.0;
                            let scale = cfg.abs_of(true)
                                + cfg.rel_tol
                                    * state.x[i].abs().max(next.x[i].abs()).max(middle.x[i].abs());
                            let e = (middle.x[i] - interpolated).abs() / scale;
                            if e > 1.0
                                && (middle.x[i] - state.x[i]).abs() > scale
                                && (middle.x[i] - next.x[i]).abs() > scale
                            {
                                only_jumps = false;
                            }
                            worst = smax(worst, e);
                            inductive |= e > 1.0 && engine.inductive[i];
                        }
                    }
                    // A jump never meets the interpolation tolerance. At the smallest step it is
                    // placed to within `1e-9` of the maximum step: accept it instead of failing
                    // (LoHuWiKa#117). Steps before that point are as before, so results that ran
                    // before stay bit-identical.
                    if worst > 1.0 && only_jumps && dt <= cfg.max_step * FIXED_MIN_STEP {
                        worst = 0.0;
                    }
                    if worst <= 1.0 {
                        let tsw = engine.crossing(state, next);
                        if tsw < next.t
                            && next.t - tsw > 1e-3 * dt
                            && tsw - state.t > cfg.max_step * FIXED_MIN_STEP
                        {
                            dt = (tsw - state.t) * (1.0 + 1e-6);
                            continue;
                        }
                        if machines {
                            let (a, b) = (state.point(branch), next.point(branch));
                            if search.cut(c, &a, &b, dt, &state.slots, cfg.max_step) {
                                dt = search.step;
                                result.rejected += 1;
                                continue;
                            }
                        }
                        if behaviour_jump(
                            c,
                            branch,
                            [&state.x, &next.x],
                            [state.t, next.t],
                            &state.slots,
                            jump_buf,
                        ) {
                            // Redo this step with adaptive steps (LoHuWiKa#119).
                            *settling = true;
                            break;
                        }
                        if cfg.method == Method::Trapezoid && diode_turned_on(c, &state.x, &next.x)
                        {
                            let its = &mut result.newton_iterations;
                            let halves = engine
                                .step(state, dt / 2.0, its, half)
                                .and_then(|()| engine.step(half, dt / 2.0, its, half2));
                            if let Err(e) = halves {
                                *stuck = Some(engine.past_inductor(e)?);
                                break;
                            }
                            if charge_rings(next.currents(), half2.currents()) {
                                *settling = true;
                                break;
                            }
                        }
                        // `next` now holds the point before the step.
                        std::mem::swap(state, next);
                        break;
                    }
                    if dt <= cfg.max_step * FIXED_MIN_STEP {
                        let error =
                            Error::Solver("source-ramp interpolation tolerance not reached".into());
                        if inductive {
                            *stuck = Some(error);
                            break;
                        }
                        return Err(error);
                    }
                    dt *= (0.8 / worst.sqrt()).clamp(0.1, 0.5);
                    result.rejected += 1;
                }
                // A voltage `L di/dt` can jump at any step size, and the iterations have no shorter
                // step here: go on with adaptive steps (LoHuWiKa#281).
                if stuck.is_some() {
                    *settling = true;
                    state.restart |= state.steps > 0;
                }
                if *settling {
                    result.rejected += 1;
                    *h = cfg.max_step;
                    continue;
                }
                state.restart = hits_event && (dt - limit).abs() <= dt * 1e-9;
                settle(c, next, state, result);
            }
            result.accepted += 1;
            engine.remember(
                state,
                state.restart || event.0.is_finite() && (state.t - event.0).abs() <= event.1,
            );
            engine.serve(state, result);
            record(c, branch, state, result, rows.as_mut());
            if machines {
                *h = smax(*h, usual);
                search.accepted(dt);
            }
            let changed = result.switch_events != events_before;
            if machines || changed {
                let run = (&mut *engine, &mut *state, &mut *next);
                settle_events(run, branch, result, rows, settling, changed)?;
            }
            if !go_on(state.t) {
                break;
            }
        }
        Ok(())
    }

    /// Counters of the linear solver.
    pub(super) fn finish(&mut self) {
        let (engine, result) = (&self.engine, &mut self.result);
        result.matrix_reuses = engine.reused;
        result.sparse_symbolic_analyses = engine.cache.symbolic_analyses();
        result.sparse_fallbacks = engine.cache.sparse_fallbacks();
        result.plan_builds = engine.cache.plan_builds();
        result.plan_fallbacks = engine.cache.plan_fallbacks();
        result.backend = if engine.cache.using_plan() {
            "plan".into()
        } else if engine.cache.using_sparse() {
            "sparse-LU".into()
        } else {
            "dense-LU".into()
        };
    }

    /// Diagnostics with a step log: unknowns that most often limited the predictor LTE
    /// (ratio > 0.5), on standard error.
    fn print_lte_limits(&self) {
        let (engine, n, nodes) = (&self.engine, self.n, self.nodes);
        if engine.steplog.is_none() {
            return;
        }
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by(|&x, &y| engine.lte_hits[y].cmp(&engine.lte_hits[x]));
        for &i in order.iter().take(15.min(n)) {
            if engine.lte_hits[i] == 0 {
                break;
            }
            let name = if i < nodes {
                self.circuit.names[i + 1].as_str()
            } else {
                "(Zweigstrom)"
            };
            eprintln!("LTE-limit {:6}  {}", engine.lte_hits[i], name);
        }
    }
}

/// Validate and run the transient; `warning` gets the warnings also when the run fails.
/// Public entry points are `Circuit::run` and `Circuit::run_with_warning`.
pub(crate) fn run(circuit: &Circuit, cfg: &Settings, warning: &mut String) -> Result<SimResult> {
    let mut run = Run::start(circuit, cfg)?;
    warning.clone_from(&run.result().warning);
    run.advance(cfg.stop)?;
    run.finish();
    run.print_lte_limits();
    Ok(run.into_result())
}

/// [`run`] with the samples handed to `sink`; entry points are `Circuit::run_rows` and
/// `Circuit::run_rows_with_warning`.
pub(crate) fn run_rows(
    circuit: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    sink: &mut dyn FnMut(&[f64], Counts) -> bool,
) -> Result<SimResult> {
    let rows = Rows {
        sink,
        row: Vec::new(),
        done: false,
    };
    let mut run = Run::start_with(circuit, cfg, Some(rows))?;
    warning.clone_from(&run.result().warning);
    run.advance(cfg.stop)?;
    run.finish();
    run.print_lte_limits();
    Ok(run.into_result())
}

/// Record the state as a sample (node potentials and probed currents): to `rows` if given,
/// else into `result.samples`.
fn record(
    c: &Circuit,
    branch: &[usize],
    s: &State,
    result: &mut SimResult,
    rows: Option<&mut Rows<'_>>,
) {
    let volts = &s.x[..c.names.len() - 1];
    if let Some(Rows { sink, row, done }) = rows {
        row.clear();
        row.push(s.t);
        row.extend_from_slice(volts);
        probed_currents(c, branch, s, &mut result.notices, row);
        *done = sink(row, Counts::of(result, result.newton_iterations));
        return;
    }
    let mut sample = Sample {
        time: s.t,
        volts: Vec::with_capacity(volts.len() + 1),
        amps: Vec::new(),
    };
    sample.volts.push(0.0);
    sample.volts.extend_from_slice(volts);
    probed_currents(c, branch, s, &mut result.notices, &mut sample.amps);
    result.samples.push(sample);
}

/// Append the probed currents of state `s` to `amps`; a saturating inductor beyond its table
/// adds a notice.
fn probed_currents(
    c: &Circuit,
    branch: &[usize],
    s: &State,
    notices: &mut Vec<String>,
    amps: &mut Vec<f64>,
) {
    let ctl = Controls {
        branch,
        drivers: &[],
        drives: &[],
        past: None,
        slots: &s.slots,
    };
    let mut note = |curve: &crate::magnetics::InductorCurve, current: f64| {
        if curve.beyond_table(current) {
            let prefix = format!("{}:", curve.name());
            if !notices.iter().any(|n| n.starts_with(&prefix)) {
                notices.push(curve.notice(current));
            }
        }
    };
    for core in &c.cores {
        note(&core.curve, core.amps(|l| s.x[branch[l]]));
    }
    for (pi, p) in c.devices.iter().enumerate() {
        if let Some(curve) = &p.curve {
            note(curve, s.x[branch[pi]]);
        }
        if p.probe.is_empty() {
            continue;
        }
        match p.kind() {
            Kind::V | Kind::Bv | Kind::L => amps.push(s.x[branch[pi]]),
            Kind::Led => amps.push(p.led.amps(v_at(&s.x, p.a) - v_at(&s.x, p.b))),
            Kind::Bi => {
                let vv: Vec<f64> = p.terms.iter().map(|&t| ctl.value(&s.x, t, s.t)).collect();
                // Without a function the stamp uses zero: report 0 A so every listed
                // current keeps its column (LoHuWiKa#051).
                amps.push(p.fn_.as_ref().map_or(0.0, |f| f(&vv)));
            }
            _ => {}
        }
    }
    amps.extend_from_slice(&s.pins);
}

/// What follows from the accepted point `state` at the same time. `changed`: a switch or gate
/// driver changed there. Then the algebraic nodes are solved again after a vanishing BE step, so
/// the right-hand limit appears at the switch. State machines (LoHuWiKa#229) take the point, and
/// again every such solution, until nothing changes any more. `next` is overwritten.
fn settle_events(
    (engine, state, next): (&mut Engine<'_>, &mut State, &mut State),
    branch: &[usize],
    result: &mut SimResult,
    rows: &mut Option<Rows<'_>>,
    settling: &mut bool,
    mut changed: bool,
) -> Result<()> {
    let (c, cfg) = (engine.circuit, engine.cfg);
    let machines = !c.machines.is_empty();
    // Without operating point the machines start with the first solution.
    let mut start = machines && state.steps == 0 && !result.operating_point;
    let mut chain = Chain::new(c, state.t);
    let mut take = |state: &mut State| {
        let mut slots = std::mem::take(&mut state.slots);
        let done = chain.update(c, &state.point(branch), &mut slots);
        state.slots = slots;
        done
    };
    if start {
        changed = true;
    } else if machines {
        changed |= take(state)?.0;
    }
    // Solutions without a transition: a switch that drives itself never settles.
    let mut idle = 0;
    while changed && state.t < cfg.stop - 1e-14 {
        let mut tiny = smax(1e-15, 1e-9 * cfg.max_step);
        if machines {
            // A chain of transitions must not take noticeable time.
            tiny = smin(tiny, smax(1e-13, 4.0 * f64::EPSILON * state.t));
        }
        state.restart = true;
        let solved = match engine.step(state, tiny, &mut result.newton_iterations, next) {
            Ok(()) => {
                next.restart = true;
                std::mem::swap(state, next);
                result.accepted += 1;
                engine.remember(state, true);
                record(c, branch, state, result, rows.as_mut());
                true
            }
            Err(Error::Solver(_)) => {
                state.restart = true;
                result.post_switch_skipped += 1;
                false
            }
            Err(e) => return Err(e),
        };
        // Fixed step: settle after a switch event as after a B-source jump (LoHuWiKa#137).
        if !cfg.adaptive {
            *settling = true;
        }
        if !machines || !(solved || start) {
            break;
        }
        changed = false;
        if start {
            start = false;
            let mut slots = std::mem::take(&mut state.slots);
            changed = machine::start(c, &state.point(branch), &mut slots);
            state.slots = slots;
        }
        let events = result.switch_events;
        if solved {
            settle(c, next, state, result);
            // A machine can drive the bus pins of a power monitor.
            engine.serve(state, result);
        }
        let (slots, fired) = take(state)?;
        changed |= slots || result.switch_events != events;
        idle = if fired { 0 } else { idle + 1 };
        if idle > MAX_IDLE {
            break;
        }
    }
    Ok(())
}

/// Update switch and gate-driver states after an accepted step (C++ `settle`).
///
/// Switches change at the end of the step that crosses their threshold; gate drivers sense
/// their input with hysteresis, interpolate the crossing time and schedule the output change
/// after the configured delay. Any change forces a backward-Euler restart.
fn settle(c: &Circuit, before: &State, after: &mut State, result: &mut SimResult) {
    let tiny = 1e-15 + after.t.abs() * 1e-12;
    for (pi, d) in c.devices.iter().enumerate() {
        match d.kind() {
            Kind::Sw => {
                let vc = v_at(&after.x, d.c) - v_at(&after.x, d.d);
                let mut next = after.on[pi];
                if !next && vc > d.q + d.r {
                    next = true;
                } else if next && vc < d.q - d.r {
                    next = false;
                }
                if next != after.on[pi] {
                    after.on[pi] = next;
                    after.restart = true;
                    result.switch_events += 1;
                }
            }
            Kind::Drv => {
                let v0 = v_at(&before.x, d.a) - v_at(&before.x, d.b);
                let v1 = v_at(&after.x, d.a) - v_at(&after.x, d.b);
                let mut sensed = after.sensed[pi];
                let mut level = 0.0;
                if !sensed && v1 > d.q + d.r {
                    sensed = true;
                    level = d.q + d.r;
                } else if sensed && v1 < d.q - d.r {
                    sensed = false;
                    level = d.q - d.r;
                }
                if sensed != after.sensed[pi] {
                    after.sensed[pi] = sensed;
                    let frac = if v1 != v0 {
                        ((level - v0) / (v1 - v0)).clamp(0.0, 1.0)
                    } else {
                        1.0
                    };
                    let crossing = before.t + frac * (after.t - before.t);
                    after.pending[pi] = crossing + if sensed { d.s } else { d.t };
                    after.pending_level[pi] = sensed;
                }
                if after.pending[pi] <= after.t + tiny {
                    if after.on[pi] != after.pending_level[pi] {
                        after.on[pi] = after.pending_level[pi];
                        after.restart = true;
                        result.switch_events += 1;
                    }
                    after.pending[pi] = HUGE;
                }
            }
            _ => {}
        }
    }
}

/// Earliest interpolated switching time of a voltage switch inside `(before.t, after.t]`,
/// infinity if none. The caller shortens the step to this time.
fn switch_crossing(c: &Circuit, before: &State, after: &State) -> f64 {
    let mut first = HUGE;
    for (pi, d) in c.devices.iter().enumerate() {
        if d.kind() != Kind::Sw {
            continue;
        }
        let vc0 = v_at(&before.x, d.c) - v_at(&before.x, d.d);
        let vc1 = v_at(&after.x, d.c) - v_at(&after.x, d.d);
        let on = after.on[pi];
        let level = if on { d.q - d.r } else { d.q + d.r };
        let toggles = if on { vc1 < level } else { vc1 > level };
        if toggles && vc1 != vc0 {
            let frac = ((level - vc0) / (vc1 - vc0)).clamp(0.0, 1.0);
            first = smin(first, before.t + frac * (after.t - before.t));
        }
    }
    first
}

#[cfg(test)]
mod tests {
    use super::super::settings::LteMethod;
    use super::super::{Circuit, Method, Settings, Waveform};
    use super::{past_diode_law, spread, Matrix, Run, Storage, Tiny};
    use crate::sim::linear_solver::{LinearBackend, LinearSolver};

    /// Entries of `m` as `(row, column, value)`, in its order.
    fn entries(m: &Matrix) -> Vec<(usize, usize, f64)> {
        let at = m.at.iter().zip(&m.value);
        at.map(|(&p, &v)| (p / m.n, p % m.n, v)).collect()
    }

    /// LoHuWiKa#389: the stored quantities judge until a step is above the limit; only circuits
    /// with nodes that nothing but inductors holds need the Euler step.
    #[test]
    fn t389_small_steps_end_with_a_step_above_the_limit() {
        let cfg = Settings {
            max_step: 1e-6,
            ..Settings::default()
        };
        let mut storage = Storage {
            pairs: vec![],
            branches: vec![],
            held: vec![],
            loose: true,
        };
        // The nodes are ten times beyond their tolerance, the stored quantities exact.
        let judge = |s: &Storage, tiny: &mut Tiny, dt| {
            s.judge(tiny, 10.0, (dt, 1.0), |_| 0.0, |_| 0.0, &cfg)
        };
        let mut tiny = Tiny::Off;
        assert!(!storage.clear(&mut tiny, 2e-8, &cfg));
        assert_eq!(judge(&storage, &mut tiny, 5e-9), 0.0);
        assert_eq!(tiny, Tiny::On);
        assert!(!storage.clear(&mut tiny, 9e-9, &cfg));
        // The Euler step comes once, and it is a small step.
        assert!(storage.clear(&mut tiny, 2e-8, &cfg));
        assert_eq!(judge(&storage, &mut tiny, 2e-9), 0.0);
        assert!(!storage.clear(&mut tiny, 2e-8, &cfg));
        assert_eq!(tiny, Tiny::Cleared);
        // Above the limit the nodes count again.
        assert_eq!(judge(&storage, &mut tiny, 2e-8), 10.0);
        assert_eq!(tiny, Tiny::Off);
        storage.loose = false;
        tiny = Tiny::On;
        assert!(!storage.clear(&mut tiny, 2e-8, &cfg));
        assert_eq!(judge(&storage, &mut tiny, 2e-8), 10.0);
        assert_eq!(tiny, Tiny::Off);
    }

    /// Cleanup 183 (K10 of 174): stamps in another order and a new position in the middle
    /// give the same matrix as a fresh one; the entries stay ascending after `sort`.
    #[test]
    fn matrix_takes_a_changed_stamp_order_and_a_new_position() {
        let mut m = Matrix::new(3, Vec::new());
        for (p, v) in [(0, 1.0), (4, 2.0), (8, 3.0), (0, 0.5)] {
            m.add(p, v);
        }
        m.sort();
        assert_eq!(entries(&m), [(0, 0, 1.5), (1, 1, 2.0), (2, 2, 3.0)]);
        // Second iteration: other order, position (0, 2) new in the middle.
        m.clear();
        for (p, v) in [(8, 4.0), (2, -1.0), (0, 5.0), (4, 6.0)] {
            m.add(p, v);
        }
        m.sort();
        let want = [(0, 0, 5.0), (0, 2, -1.0), (1, 1, 6.0), (2, 2, 4.0)];
        assert_eq!(entries(&m), want);
        // Third iteration in the remembered order: same values, no new slot.
        m.clear();
        for (p, v) in [(8, 4.0), (2, -1.0), (0, 5.0), (4, 6.0)] {
            m.add(p, v);
        }
        m.sort();
        assert_eq!(entries(&m), want);
        // Negative: a position missing in an iteration keeps its slot with value 0.
        m.clear();
        m.add(4, 1.0);
        m.sort();
        assert_eq!(
            entries(&m),
            [(0, 0, 0.0), (0, 2, 0.0), (1, 1, 1.0), (2, 2, 0.0)]
        );
    }

    /// LoHuWiKa#330: 4.47 V forward on a diode with `n * Vt` = 27 mV is past its law, so is
    /// 2.8 V on the second diode. Negative: 2.69 V (exponent 99.6) and reverse voltages are not.
    #[test]
    fn a_start_past_the_diode_law_is_found() {
        let mut c = Circuit::new();
        c.diode("a", "k", 2e-6, 0.027).expect("diode");
        c.diode("0", "k", 1e-14, 0.026).expect("diode");
        let (a, k) = (c.node("a"), c.node("k"));
        let at = |va: f64, vk: f64| {
            move |n: usize| match n {
                _ if n == a => va,
                _ if n == k => vk,
                _ => 0.0,
            }
        };
        assert!(past_diode_law(&c, at(9.27, 4.8)));
        assert!(past_diode_law(&c, at(-2.0, -2.8)));
        assert!(!past_diode_law(&c, at(4.8 + 2.69, 4.8)));
        assert!(!past_diode_law(&c, at(0.0, 4.8)));
        assert!(!past_diode_law(&c, at(4.7, 4.8)));
    }

    /// LoHuWiKa#224: the rounding of two joined nodes moves both by `e / g`, wherever they
    /// are in the matrix. Negative: an exact equation moves nothing.
    #[test]
    fn spread_finds_the_common_error_of_two_joined_nodes() {
        const N: usize = 32;
        let (leak, joint, e) = (1.0, 1e6, 1e-9);
        for k in 0..N - 1 {
            let mut a = vec![0.0; N * N];
            (0..N).for_each(|i| a[i * N + i] = leak);
            for i in [k, k + 1] {
                a[i * N + i] += joint;
                a[i * N + (2 * k + 1 - i)] = -joint;
            }
            let at: Vec<usize> = (0..N * N).collect();
            let mut solver = LinearSolver::new();
            solver
                .factor_entries(&a, &at, N, LinearBackend::Dense)
                .expect("factor");
            let mut equation = [0.0; N];
            (equation[k], equation[k + 1]) = (e, e);
            let mut noise = [0.0; N];
            spread(&mut solver, None, &equation, &mut noise).expect("spread");
            for (i, &v) in noise.iter().enumerate() {
                let want = if i == k || i == k + 1 { e / leak } else { 0.0 };
                assert!((v - want).abs() <= 1e-6 * e, "pair {k}, node {i}: {v}");
            }
        }
    }

    /// Bits of every sample value after `from`.
    fn tail_bits(run: &Run<'_>, from: usize) -> Vec<u64> {
        run.result.samples[from..]
            .iter()
            .flat_map(|s| std::iter::once(s.time).chain(s.volts.iter().copied()))
            .map(f64::to_bits)
            .collect()
    }

    /// A mains rectifier with an inductor and 10 mOhm in series with each diode.
    fn rectifier() -> Circuit {
        let mut c = Circuit::new();
        let mains = Waveform {
            high: 325.0,
            sine: true,
            freq: 50.0,
            ..Waveform::default()
        };
        c.voltage("s", "b", mains, "").expect("mains");
        c.inductor("s", "a", 10e-3, "l").expect("inductor");
        for (k, (p, m)) in [("a", "p"), ("0", "b"), ("b", "p"), ("0", "a")]
            .into_iter()
            .enumerate()
        {
            let inner = format!("i{k}");
            c.resistor(p, &inner, 0.01).expect("resistor");
            c.diode(&inner, m, 1e-14, 0.025852).expect("diode");
        }
        let load = Waveform {
            high: 200.0,
            ..Waveform::default()
        };
        c.voltage("p", "0", load, "").expect("load");
        c
    }

    fn rectifier_settings(adaptive: bool) -> Settings {
        Settings {
            stop: 8e-3,
            max_step: 30e-6,
            adaptive,
            lte_method: LteMethod::Predictor,
            newton_max: if adaptive { 10 } else { 200 },
            newton_cut: 8.0,
            predict_guess: adaptive,
            operating_point: true,
            ..Settings::default()
        }
    }

    /// LoHuWiKa#281: a mains rectifier with an inductor and 10 mOhm in series with each diode. The
    /// unknowns that changed and the adaptive steps past a failed fixed step are part of a snapshot.
    #[test]
    fn a_snapshot_keeps_the_changed_unknowns() {
        let c = rectifier();
        for adaptive in [true, false] {
            let s = rectifier_settings(adaptive);
            let mut run = Run::start(&c, &s).expect("start");
            // TC-325-1: without the search of LoHuWiKa#325, which changes the unknowns before Newton
            // fails, and again in the negative part.
            run.engine.weak.clear();
            // Without the change this fails at 2.1 ms.
            while run.time() < s.stop && run.engine.basis.is_none() {
                run.advance(run.time() + 1e-9).expect("advance");
            }
            assert!(run.engine.basis.is_some(), "adaptive {adaptive}");
            assert_eq!(run.stuck.is_some(), !adaptive);
            let saved = run.capture();
            let from = run.result.samples.len();
            run.advance(s.stop).expect("advance");
            let first = tail_bits(&run, from);
            run.apply(&saved);
            run.advance(s.stop).expect("advance");
            assert_eq!(tail_bits(&run, from), first, "adaptive {adaptive}");
            // Negative: with the old unknowns the same point does not go on in the same way.
            run.apply(&saved);
            run.engine.basis = None;
            let again = run.advance(s.stop);
            assert!(again.is_err() || tail_bits(&run, from) != first);
        }
    }

    /// LoHuWiKa#325: the same when the unknowns change because a leakage is lost. Fixed steps do not
    /// fail then.
    #[test]
    fn a_snapshot_keeps_the_unknowns_of_a_lost_leakage() {
        let c = rectifier();
        for adaptive in [true, false] {
            let s = rectifier_settings(adaptive);
            let mut run = Run::start(&c, &s).expect("start");
            assert!(!run.engine.weak.is_empty());
            while run.time() < s.stop && run.engine.basis.is_none() {
                run.advance(run.time() + 1e-9).expect("advance");
            }
            assert!(run.engine.basis.is_some(), "adaptive {adaptive}");
            assert!(run.stuck.is_none(), "adaptive {adaptive}");
            let saved = run.capture();
            let from = run.result.samples.len();
            run.advance(s.stop).expect("advance");
            let first = tail_bits(&run, from);
            run.engine.basis = None;
            run.apply(&saved);
            assert!(run.engine.basis.is_some(), "adaptive {adaptive}");
            run.advance(s.stop).expect("advance");
            assert_eq!(tail_bits(&run, from), first, "adaptive {adaptive}");
            // Negative: with the old unknowns, and nothing that finds the loss again.
            run.apply(&saved);
            run.engine.basis = None;
            run.engine.weak.clear();
            let again = run.advance(s.stop);
            assert!(again.is_err() || tail_bits(&run, from) != first);
        }
    }

    /// LoHuWiKa#029 C4: the restore tests detect a wrong state. One flipped bit of one node
    /// voltage after `apply`, or a step size not restored, changes the samples.
    #[test]
    fn step029_c04_flipped_state_bit_changes_samples() {
        let mut c = Circuit::new();
        let pulse = Waveform {
            pulse: true,
            high: 5.0,
            delay: 10e-6,
            rise: 100e-9,
            fall: 100e-9,
            on: 50e-6,
            period: 100e-6,
            ..Waveform::default()
        };
        c.voltage(
            "VDD",
            "0",
            Waveform {
                high: 12.0,
                ..Waveform::default()
            },
            "",
        )
        .expect("vdd");
        c.voltage("G", "0", pulse, "").expect("gate");
        for i in 0..4 {
            let d = format!("D{i}");
            c.resistor("VDD", &d, 100.0).expect("r");
            c.nmos(&d, "G", "0", 0.5, 2.0, 0.01).expect("m");
            c.capacitor(&d, "0", 1e-9).expect("c");
        }
        let s = Settings {
            stop: 70e-6,
            max_step: 1e-7,
            method: Method::BackwardEuler,
            adaptive: true,
            ..Settings::default()
        };
        let mut run = Run::start(&c, &s).expect("start");
        // Inside the gate edge (10 us to 10.1 us): reduced steps, moving voltages.
        run.advance(10.05e-6).expect("advance");
        let saved = run.capture();
        let from = run.result.samples.len();
        run.advance(s.stop).expect("advance");
        let reference = tail_bits(&run, from);
        // Unchanged state: the same samples (positive control).
        run.apply(&saved);
        run.advance(s.stop).expect("advance");
        assert_eq!(tail_bits(&run, from), reference);
        // One bit of one node voltage (bit 32 of the mantissa, relative change 1e-7; the
        // lowest bit is lost in the Newton tolerance on a settled node).
        run.apply(&saved);
        run.state.x[2] = f64::from_bits(run.state.x[2].to_bits() ^ (1 << 32));
        run.advance(s.stop).expect("advance");
        assert_ne!(tail_bits(&run, from), reference);
        // Step size left at its later value.
        run.apply(&saved);
        run.h = s.max_step;
        assert_ne!(saved.h, run.h, "test needs a reduced step at the snapshot");
        run.advance(s.stop).expect("advance");
        assert_ne!(tail_bits(&run, from), reference);
    }

    /// LoHuWiKa#051 C2: a probed `Bi` without function keeps the current columns aligned and
    /// reports 0 A (its stamp uses a zero function too).
    #[test]
    fn probed_bi_without_function_reports_zero_amps() {
        let mut c = Circuit::new();
        let dc = Waveform {
            high: 1.0,
            ..Waveform::default()
        };
        c.voltage("a", "0", dc, "VA").expect("source");
        c.resistor("a", "b", 1e3).expect("resistor");
        c.behavioural_current("b", "0", &["b"], Box::new(|v: &[f64]| v[0] * 1e-3), "BI")
            .expect("bi");
        c.inductor("b", "0", 1e-3, "L1").expect("inductor");
        let bi = c.devices.len() - 2;
        c.devices[bi].fn_ = None;
        let r = c
            .run(&Settings {
                stop: 1e-5,
                max_step: 1e-6,
                ..Settings::default()
            })
            .expect("run");
        assert_eq!(r.currents, ["VA", "BI", "L1"]);
        for s in &r.samples {
            assert_eq!(s.amps.len(), r.currents.len(), "t = {}", s.time);
            assert_eq!(s.amps[1], 0.0);
        }
    }
}
