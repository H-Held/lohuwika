// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Time loop of a compiled circuit: the predictor branch of the general transient, the step
//! doubling of its first points and the operating point, with the same rules and constants.

#![allow(unsafe_code)] // memory shared with the other cores, see `team`

mod periods;

use super::code::whole::{Residuals, Vectors, Whole};
use super::lu::{Terms, ITER, PREP, STEP};
use super::team::{Frame, Job, Part, Places, Team};
use super::{build, Check, Compiled, Formula, Probe, Stop, CA, GOP};
use crate::error::Error;
use crate::period_cache::PeriodCacheCounts;
use crate::sim::circuit::basis::Basis;
use crate::sim::circuit::device::{Device, Kind, BDF2_MAX_RATIO, NEWTON_STEP_LIMIT};
use crate::sim::circuit::pin_current::Solved;
use crate::sim::circuit::table::NEWTON_FAILED;
use crate::sim::circuit::transient::{
    behaviour, behaviour_jump, branch_unknowns, charge_rings, diode_turned_on, doubtful,
    eval_with_gradient, inductive_nodes, least_step, partial, past_diode_law, refuted, smax as max,
    smin as min, start_solution, Controls, Counts, JumpBuf, Rows, Scratch, Storage, Tiny,
    COARSE_STEP, FIXED_MIN_STEP, NO_OPERATING_POINT, OP_CHECK_LEAK, OP_CHECK_STEP, OP_LEAK,
    OP_NEWTON_MAX, OP_RETRIES, OP_STEP_MIN,
};
use crate::sim::circuit::waveform::reached;
use crate::sim::circuit::{Circuit, Method, SimResult, Waveform, NORMAL_REL_TOL};
use crate::sim::linear_solver::{LinearBackend, LinearSolver};
use crate::sim::sparse_lu::PIVOT_MIN;
use std::time::Instant;

/// Largest residual of a row, relative to the sum of its summands. Above it the solution is
/// computed again with a pivot search.
pub(super) const RESIDUAL_MAX: f64 = 1e-9;
/// Fast mode: periods an oscillation must last before it limits the step (LoHuWiKa#164).
const RING_PERIODS: f64 = 2.0;

/// Next event of a waveform, kept until the run comes near it.
#[derive(Clone, Copy)]
struct NextEvent(f64);

impl Default for NextEvent {
    fn default() -> Self {
        Self(f64::NEG_INFINITY)
    }
}

impl NextEvent {
    fn after(&mut self, wave: &Waveform, t: f64) -> f64 {
        let near = t + 1e-12 * max(1.0, t) >= self.0;
        if near || wave.special.is_some() {
            self.0 = wave.next_event(t);
        }
        self.0
    }
}

/// One time point; vectors of unknowns have ground at 0.
#[derive(Clone)]
struct State {
    t: f64,
    /// The last two step sizes.
    h: f64,
    h2: f64,
    steps: u64,
    smooth: u32,
    restart: bool,
    x: Vec<f64>,
    x2: Vec<f64>,
    x3: Vec<f64>,
    cap_current: Vec<f64>,
    charge: Vec<f64>,
    /// Charges at the point before.
    charge2: Vec<f64>,
    charge_current: Vec<f64>,
    /// Pin currents ([`crate::sim::circuit::Circuit::probe_terminals`]).
    pins: Vec<f64>,
    on: Vec<bool>,
    /// Per gate driver: sensed input level, time and level of the next output change.
    sensed: Vec<bool>,
    pending: Vec<(f64, bool)>,
}

/// The point an implicit step starts from, as the companion models see it.
///
/// Backward Euler and the trapezoid rule take the last point. BDF2 is `alpha q + beta q1 +
/// gamma q2` with `alpha + beta + gamma = 0`: a backward Euler step of rate `alpha` from
/// `q1 + bend (q1 - q2)`, `bend = gamma / alpha`. So all programs also serve BDF2
/// (LoHuWiKa#364).
#[derive(Clone, Copy)]
struct Origin<'a> {
    x: &'a [f64],
    charge: &'a [f64],
    bend: f64,
}

/// `1/h`, `2/h` or `alpha`, and 1 for the trapezoid rule, else 0.
type Rule = (f64, f64);

impl State {
    /// Currents of the capacitors and of the junction charges.
    fn currents(&self) -> [&[f64]; 2] {
        [&self.cap_current, &self.charge_current]
    }
}

/// What a run with fixed steps carries from one step to the next.
struct Fixed {
    /// Adaptive steps until the local error allows the largest step again.
    settling: bool,
    /// They go on past a step that found no solution, with backward Euler.
    stuck: bool,
    /// Nonlinear circuit: outputs can bend inside a step.
    bends: bool,
    /// Nodes whose voltage can hold a part `L di/dt`.
    inductive: Vec<bool>,
    branch: Vec<usize>,
    buffer: JumpBuf,
}

/// As `Engine::linear` of the general solver, which also counts every behavioural source.
fn bends(c: &Circuit) -> bool {
    let straight = |d: &Device| match d.kind() {
        Kind::R | Kind::C | Kind::L | Kind::V | Kind::I | Kind::Sw | Kind::Drv => d.curve.is_none(),
        _ => false,
    };
    !c.devices.iter().all(straight)
}

impl Fixed {
    fn of(c: &Circuit, bends: bool) -> Self {
        Self {
            settling: false,
            stuck: false,
            bends,
            inductive: inductive_nodes(c),
            branch: branch_unknowns(c),
            buffer: JumpBuf::default(),
        }
    }

    /// A behavioural source jumped between the two points.
    fn jumps(&mut self, c: &Circuit, before: &State, after: &State) -> bool {
        behaviour_jump(
            c,
            &self.branch,
            [&before.x[1..], &after.x[1..]],
            [before.t, after.t],
            &[],
            &mut self.buffer,
        )
    }
}

type Work<'a> = dyn Fn(Job, &mut Part, &Frame) + Sync + 'a;

/// The other cores, seen from the leader.
struct Crew<'a> {
    team: &'a Team,
    own: &'a mut Part,
    work: &'a Work<'a>,
    middle: [Option<super::code::Program>; 4],
    /// Programs large enough to be shared.
    shared: [bool; 4],
}

impl Crew<'_> {
    fn all(&mut self, job: Job, frame: Frame, meanwhile: impl FnOnce()) {
        self.team.all(job, frame, self.own, self.work, meanwhile);
    }
}

/// Job inputs that stay the same for a whole time step.
fn frame(c: &mut Compiled<'_>, x: &[f64], ca: f64, trap: f64) -> Frame {
    Frame {
        memory: c.memory.as_mut_ptr(),
        length: c.memory.len(),
        x: x.as_ptr(),
        x_len: x.len(),
        ca,
        trap,
        ..Frame::EMPTY
    }
}

fn run_program(c: &mut Compiled<'_>, crew: &mut Option<Crew<'_>>, level: usize) {
    match crew {
        Some(crew) if crew.shared[level] => {
            let f = frame(c, &[], 0.0, 0.0);
            crew.all(Job::First(level), f, || {});
            if let Some(p) = &crew.middle[level] {
                p.run(&mut c.memory);
            }
            let f = frame(c, &[], 0.0, 0.0);
            crew.all(Job::Last(level), f, || {});
        }
        _ => c.programs[level].run(&mut c.memory),
    }
}

/// Run `c`, on several cores if it was planned for them.
pub(super) fn run(
    c: Compiled<'_>,
    result: &mut SimResult,
    rows: &mut Rows<'_>,
) -> Result<(), Stop> {
    run_with(c, result, rows, coded_steps())
}

/// [`run`]; `coded`: with the coded loops, where that is possible.
fn run_with(
    mut c: Compiled<'_>,
    result: &mut SimResult,
    rows: &mut Rows<'_>,
    coded: bool,
) -> Result<(), Stop> {
    let Some(plan) = c.team.take() else {
        return Sim::with(c, coded).run(result, rows);
    };
    let mut parts = plan.parts;
    let (ne, nm, _) = c.devices.counts();
    let at = Places {
        g: c.at[1],
        j: c.at[2],
        x: c.at[3],
        n: c.n,
        ne,
        nm,
    };
    let team = Team::new(parts.len());
    let whole = if coded { Sim::coded(&mut c) } else { None };
    let coded: Option<Residuals> =
        (whole.as_ref()).and_then(|w| w.residuals(&c, parts.iter().map(Part::rows)));
    let check = c.check.clone();
    let exact = move |rows: std::ops::Range<usize>, f: &Frame| {
        if let Some(coded) = &coded {
            // SAFETY: the memory has `length` values, and nobody writes them while residuals
            // are computed.
            if let Some(holds) = unsafe { coded.hold(&rows, f.memory, f.length) } {
                return holds;
            }
        }
        // SAFETY: nobody writes the memory while residuals are computed.
        let m = unsafe { std::slice::from_raw_parts(f.memory, f.length) };
        residual_holds(&check, rows, m)
    };
    let work = |job: Job, p: &mut Part, f: &Frame| team.work(job, p, f, &at, &exact);
    let shared = [false, plan.pays[PREP], plan.pays[STEP], true];
    let ran = team.run_guarded(&mut parts, &work, |own| {
        let mut sim = Sim::of(c, whole);
        sim.crew = Some(Crew {
            team: &team,
            own,
            work: &work,
            middle: plan.middle,
            shared,
        });
        // Only `auto` tries: a number given is the user's choice (R1, C15).
        if sim.c.cfg.threads == 0 {
            sim.trial = Some(Trial::default());
        }
        sim.run(result, rows)
    });
    ran.map_err(Stop::Failed)?
}

/// `LOHUWIKA_STEP=loops` turns the coded loops off.
fn coded_steps() -> bool {
    std::env::var("LOHUWIKA_STEP").map_or(true, |v| v != "loops")
}

/// Newton iterations of one block of the trial, and blocks of the trial.
const TRIAL_BLOCK: u32 = 200;
const TRIAL_BLOCKS: u32 = 6;

/// The first time steps alternate in blocks of [`TRIAL_BLOCK`] Newton iterations between the
/// team and one core; the faster one runs the rest (LoHuWiKa#008). Both give the same bits, so
/// the choice changes the speed only. Planning alone does not tell: on suite50 circuits with
/// equal work per iteration one gained 1.25 times on 4 cores and another lost 0.89 times.
#[derive(Default)]
struct Trial {
    /// Start of the current block: time and Newton iterations; `None` before the first step.
    start: Option<(Instant, u32)>,
    blocks: u32,
    /// Seconds and Newton iterations on one core (0) and on the team (1).
    spent: [f64; 2],
    done: [u32; 2],
}

/// Rows `rows` of the equations hold at the solution in the memory `m`, relative to the size
/// of each row, and no coefficient is so large that the general solver calls the matrix
/// singular.
fn residual_holds(c: &Check, rows: std::ops::Range<usize>, m: &[f64]) -> bool {
    let x = &m[c.x..];
    let (mut i, mut k) = match rows.start {
        0 => (0, 0),
        r => (c.rows[r - 1].0 as usize, c.rows[r - 1].1 as usize),
    };
    let mut largest = 0.0_f64;
    let mut missed = false;
    for &(matrix, rhs) in &c.rows[rows] {
        let (matrix, rhs) = (matrix as usize, rhs as usize);
        let (mut sum, mut size) = (0.0, 1e-30);
        for &(v, s, _) in &c.rhs[k..rhs] {
            let v = v * m[s as usize];
            sum += v;
            size += v.abs();
        }
        for &(v, s, col) in &c.matrix[i..matrix] {
            let a = v * m[s as usize];
            largest = max(largest, a.abs());
            let v = a * x[col as usize];
            sum -= v;
            size += v.abs();
        }
        (i, k) = (matrix, rhs);
        // NaN and infinity count as missed: `inf <= inf` must not hold (LoHuWiKa#364).
        let holds = sum.abs() <= (RESIDUAL_MAX * size).min(f64::MAX);
        missed |= !holds;
    }
    !missed && largest < 1.0 / PIVOT_MIN
}

struct Sim<'a> {
    c: Compiled<'a>,
    /// The loops of a step as machine code; the whole linear step on one core only.
    whole: Option<Box<Whole>>,
    /// The other cores, when they take part; `parked` while one core runs alone.
    crew: Option<Crew<'a>>,
    parked: Option<Crew<'a>>,
    trial: Option<Trial>,
    /// Newton start and solution, ground first.
    guess: Vec<f64>,
    solved: Vec<f64>,
    /// `2/h` or `1/h` and operating point, then the switches, the factors belong to.
    prepared: Option<(f64, bool)>,
    prepared_on: Vec<bool>,
    /// The factors have not been checked yet.
    unchecked: bool,
    /// The fixed pivot order does not hold for these factors.
    unstable: bool,
    pivoting: LinearSolver,
    /// Conductance from every node to ground in the operating point.
    leak: f64,
    scratch: Scratch,
    events: Vec<NextEvent>,
    iterations: u32,
    pivoted: u32,
    /// Why the last [`Sim::step`] failed (LoHuWiKa#205).
    failure: Failure,
    /// Shortened steps of the operating point so far.
    op_retries: u32,
    /// Fast mode (LoHuWiKa#164): fewest points per period of a lasting oscillation; 0 in
    /// normal mode, where nothing of the guard runs.
    ring_points: f64,
    /// Begin and last sight of an oscillation, per half octave of its period.
    rings: Vec<(f64, f64)>,
    /// Per inductor: the notice beyond its table is out (saturating inductors).
    noted: Vec<bool>,
    /// As `Engine::tiny` and `Engine::storage` of the general solver.
    tiny: Tiny,
    storage: Storage,
    /// Only with pin currents.
    pins: Option<Slots>,
    /// Vectors of [`Origin`] for BDF2.
    bent: [Vec<f64>; 2],
    /// Largest step ratio of a BDF2 step; larger runs as backward Euler.
    bdf2_ratio: f64,
    /// Backward Euler only: past a step that found no solution (LoHuWiKa#281).
    damped: bool,
    /// Period cache (LoHuWiKa#031). Until it repeats a period it only watches.
    cache: Option<Box<periods::Cache>>,
    /// Its counters.
    cached: Option<PeriodCacheCounts>,
}

/// Where the general description of a device is in the vectors of this solver.
struct Slots {
    /// Unknown of the branch current per device.
    branch: Vec<usize>,
    /// Number of a capacitor or switch among its kind, per device.
    local: Vec<usize>,
}

impl Slots {
    fn of(c: &Circuit) -> Self {
        let (mut caps, mut switches) = (0, 0);
        let mut next = |d: &Device| {
            // A gate driver has two switches.
            let (count, n) = match d.kind() {
                Kind::C => (&mut caps, 1),
                Kind::Sw => (&mut switches, 1),
                Kind::Drv => (&mut switches, 2),
                _ => return 0,
            };
            *count += n;
            *count - n
        };
        Self {
            local: c.devices.iter().map(&mut next).collect(),
            branch: branch_unknowns(c),
        }
    }
}

/// Derivatives and companion current of a behavioural source at `x` (ground first).
pub(super) fn linearise(
    f: &Formula<'_>,
    x: &[f64],
    t: f64,
    mut put: impl FnMut(usize, f64),
    scratch: &mut Scratch,
) {
    scratch.values.clear();
    let value = |c: &Option<usize>| c.map_or(t, |k| x[k]);
    scratch.values.extend(f.controls.iter().map(value));
    let function = behaviour(f.device);
    let gradient = f.device.fg.as_deref();
    let f0 = eval_with_gradient(&mut scratch.values, function, gradient, &mut scratch.grad);
    let mut total = 0.0;
    for (k, control) in f.controls.iter().enumerate() {
        // Ground and time have no column.
        if control.unwrap_or(0) == 0 {
            continue;
        }
        let g = partial(scratch, gradient.is_some(), k, function, f0);
        put(f.g + k, g);
        total += g * scratch.values[k];
    }
    put(f.j, total - f0);
}

/// Why a step failed (LoHuWiKa#205): as `Engine::newton_failure` of the general solver, only
/// a Newton failure lets the operating point try a shorter step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Failure {
    /// No step failed yet.
    None,
    /// The iterations did not converge.
    Newton,
    /// Singular also with pivoting, or a solution that is not finite (the general solver:
    /// `non-finite MNA result`, no retry either).
    Singular,
    /// A voltage source does not hold in the accepted solution.
    Source,
}

impl<'a> Sim<'a> {
    /// `coded`: the loops of a step as machine code too, where that is possible.
    fn with(mut c: Compiled<'a>, coded: bool) -> Self {
        let whole = if coded { Self::coded(&mut c) } else { None };
        Self::of(c, whole)
    }

    fn coded(c: &mut Compiled<'a>) -> Option<Box<Whole>> {
        if !c.programs[ITER].is_native() {
            return None;
        }
        let step = c.step_code.take();
        Whole::new(c, step.as_deref()).map(Box::new)
    }

    fn of(c: Compiled<'a>, whole: Option<Box<Whole>>) -> Self {
        Self {
            whole,
            crew: None,
            parked: None,
            trial: None,
            guess: vec![0.0; c.n + 1],
            solved: vec![0.0; c.n + 1],
            prepared: None,
            prepared_on: vec![false; c.switches.len()],
            unchecked: true,
            unstable: false,
            scratch: Scratch::default(),
            pivoting: LinearSolver::new(),
            leak: OP_LEAK,
            events: vec![NextEvent::default(); c.sources.len()],
            iterations: 0,
            pivoted: 0,
            failure: Failure::None,
            op_retries: 0,
            ring_points: c.cfg.fast.map_or(0.0, |f| f.points()),
            rings: vec![(0.0, f64::NEG_INFINITY); 184],
            noted: vec![false; c.cores.len() + c.inductors.len()],
            tiny: Tiny::Off,
            storage: Storage::of(c.circuit),
            pins: (!c.circuit.pins.is_empty()).then(|| Slots::of(c.circuit)),
            bent: [vec![0.0; c.n + 1], vec![0.0; c.charges]],
            bdf2_ratio: BDF2_MAX_RATIO,
            damped: false,
            cache: periods::Cache::of(&c),
            cached: c
                .cfg
                .period_cache
                .as_ref()
                .map(|_| PeriodCacheCounts::default()),
            c,
        }
    }

    /// One step of the [`Trial`]: between time steps, so that every step runs one way.
    fn choose_cores(&mut self) {
        let iterations = self.iterations;
        let Some(t) = &mut self.trial else {
            return;
        };
        let Some((at, from)) = t.start else {
            t.start = Some((Instant::now(), iterations));
            return;
        };
        let done = iterations - from;
        if done < TRIAL_BLOCK {
            return;
        }
        let on = usize::from(self.crew.is_some());
        t.spent[on] += at.elapsed().as_secs_f64();
        t.done[on] += done;
        t.blocks += 1;
        let rate = |k: usize| t.spent[k] / f64::from(t.done[k].max(1));
        // The team must win clearly: a tie costs the other cores for nothing.
        let decided = (t.blocks >= TRIAL_BLOCKS).then(|| rate(1) < 0.97 * rate(0));
        t.start = Some((Instant::now(), iterations));
        match decided {
            Some(team) => {
                if team != self.crew.is_some() {
                    std::mem::swap(&mut self.crew, &mut self.parked);
                }
                self.trial = None;
            }
            None => std::mem::swap(&mut self.crew, &mut self.parked),
        }
    }

    /// The solution in the memory satisfies every equation.
    fn exact(&mut self) -> bool {
        if let Some(crew) = &mut self.crew {
            let f = frame(&mut self.c, &[], 0.0, 0.0);
            crew.all(Job::Exact, f, || {});
            return crew.team.exact();
        }
        if let Some(whole) = &mut self.whole {
            return whole.holds(&mut self.c.memory);
        }
        residual_holds(&self.c.check, 0..self.c.n, &self.c.memory)
    }

    /// Solve the current system again with a pivot search (the fixed order did not hold).
    fn solve_with_pivoting(&mut self) -> bool {
        self.pivoted += 1;
        let (n, m) = (self.c.n, &mut self.c.memory);
        let mut values = Vec::with_capacity(self.c.positions.len());
        let mut x = vec![0.0; n];
        let (mut i, mut k) = (0, 0);
        for (x, &(matrix, rhs)) in x.iter_mut().zip(&self.c.check.rows) {
            let (matrix, rhs) = (matrix as usize, rhs as usize);
            let mut last = None;
            for &(v, s, col) in &self.c.check.matrix[i..matrix] {
                if last != Some(col) {
                    values.push(0.0);
                    last = Some(col);
                }
                if let Some(sum) = values.last_mut() {
                    *sum += v * m[s as usize];
                }
            }
            *x = self.c.check.rhs[k..rhs]
                .iter()
                .map(|r| r.0 * m[r.1 as usize])
                .sum();
            (i, k) = (matrix, rhs);
        }
        let at = &self.c.positions;
        let factored = self
            .pivoting
            .factor_entries(&values, at, n, LinearBackend::Auto);
        if factored.is_err() || self.pivoting.solve_in_place(&mut x).is_err() {
            return false;
        }
        let at = self.c.at[3];
        m[at..at + n].copy_from_slice(&x);
        x.iter().all(|v| v.is_finite())
    }

    /// Make the solution in the memory hold: with `check` verify it, and solve again with a
    /// pivot search when the fixed order is not good enough. `false`: no solution.
    fn solution_holds(&mut self, check: bool) -> bool {
        if check && !self.unstable {
            self.unstable = !self.exact();
            self.unchecked = false;
        }
        !self.unstable || self.solve_with_pivoting()
    }

    /// Extrapolated or last solution as Newton start; `false` if the extrapolated one is past the
    /// diode law.
    fn start(&mut self, input: &State, h: f64, extrapolate: bool) -> bool {
        if extrapolate {
            let f = h / input.h;
            for ((g, &x), &x2) in self.guess.iter_mut().zip(&input.x).zip(&input.x2) {
                *g = x + f * (x - x2);
            }
            if !past_diode_law(self.c.circuit, |k| self.guess[k]) {
                return true;
            }
            self.guess.copy_from_slice(&input.x);
            return false;
        }
        self.guess.copy_from_slice(&input.x);
        true
    }

    /// Factors for `ca` and the switches of `input`, then everything fixed for this step.
    fn prepare(
        &mut self,
        (input, from): (&State, Origin<'_>),
        h: f64,
        (ca, trap): Rule,
        t: f64,
        out: &mut State,
        frozen: bool,
    ) {
        let c = &mut self.c;
        if self.prepared != Some((ca, frozen)) || self.prepared_on != input.on {
            c.memory[CA as usize] = ca;
            c.memory[GOP as usize] = if frozen { self.leak } else { 0.0 };
            for (k, (s, &on)) in c.switches.iter().zip(&input.on).enumerate() {
                c.memory[c.at[0] + k] = s.siemens[usize::from(on)];
            }
            // Operations in the order of the general solver: the same last digits.
            let factor = if trap > 0.0 { 2.0 } else { 1.0 };
            let bdf2 = trap == 0.0 && ca != 1.0 / h;
            for cap in &c.caps {
                c.memory[cap.g] = if bdf2 {
                    ca * cap.farads
                } else {
                    factor * cap.farads / h
                };
            }
            run_program(c, &mut self.crew, PREP);
            self.prepared = Some((ca, frozen));
            self.prepared_on.copy_from_slice(&input.on);
            self.unchecked = true;
            self.unstable = false;
        }
        for s in &c.sources {
            c.memory[s.slot] = s.wave.at(t);
        }
        if let Some(whole) = &mut self.whole {
            let v = Vectors {
                x: from.x,
                i: &input.cap_current,
                new_x: &mut out.x,
                new_i: &mut out.cap_current,
            };
            whole.companion(&mut c.memory, v, (ca, trap));
            return run_program(c, &mut self.crew, STEP);
        }
        for (cap, &i) in c.caps.iter().zip(&input.cap_current) {
            let v = from.x[cap.a] - from.x[cap.b];
            c.memory[cap.slot] = c.memory[cap.g] * v + trap * i;
        }
        for l in &c.inductors {
            let flux: f64 = match l.curve {
                Some((curve, i)) => {
                    let flux = |x: &[f64]| {
                        let common = l.core.map_or(0.0, |(k, turns)| {
                            let core = &c.cores[k];
                            turns * core.curve.flux(core.amps(x))
                        });
                        curve.flux(x[i]) + common
                    };
                    let last = flux(&input.x);
                    // Not linear in the current: the fluxes are bent, not the currents.
                    if from.bend == 0.0 {
                        last
                    } else {
                        last + from.bend * (last - flux(&input.x2))
                    }
                }
                None => l.flux.iter().map(|&(l, i)| l * from.x[i]).sum(),
            };
            c.memory[l.slot] = -ca * flux - trap * (input.x[l.a] - input.x[l.b]);
        }
        run_program(c, &mut self.crew, STEP);
    }

    /// Whole step of a linear circuit in one program; `false`: nothing done, because there is
    /// none or the factors are new or need a pivot search.
    fn linear_step(
        &mut self,
        (input, from): (&State, Origin<'_>),
        rule: Rule,
        t: f64,
        out: &mut State,
    ) -> bool {
        let ready = self.prepared == Some((rule.0, false)) && self.prepared_on == input.on;
        if !ready || self.unchecked || self.unstable || self.crew.is_some() {
            return false;
        }
        let Some(whole) = self.whole.as_mut().filter(|w| w.steps()) else {
            return false;
        };
        for s in &self.c.sources {
            self.c.memory[s.slot] = s.wave.at(t);
        }
        let v = Vectors {
            x: from.x,
            i: &input.cap_current,
            new_x: &mut out.x,
            new_i: &mut out.cap_current,
        };
        whole.step(&mut self.c.memory, v, rule);
        true
    }

    /// One implicit step from `input` over `h`. `frozen`: operating point at t = 0. `false`:
    /// not converged, `out` holds no valid state.
    fn step(&mut self, input: &State, h: f64, out: &mut State, frozen: bool) -> bool {
        let found = self.step_once(input, h, out, frozen);
        if self.c.weak.is_empty() || frozen || !self.lost_leakage() || !self.change_basis() {
            return found;
        }
        self.step_once(input, h, out, frozen)
    }

    /// The last matrix lost the conductance that holds some nodes, see [`Group`](super::Group).
    #[cold]
    fn lost_leakage(&self) -> bool {
        let sum = |t: &Terms| t.iter().map(|(&s, v)| v * self.c.memory[s as usize]).sum();
        self.c.weak.iter().any(|(g, t)| g.is_lost(sum(t)))
    }

    /// Go on with the unknowns of [`Basis`] on one core; `false` if they do not compile.
    fn change_basis(&mut self) -> bool {
        self.c.weak.clear();
        let basis = Basis::of(self.c.circuit);
        let Ok(changed) = build(self.c.circuit, self.c.cfg, basis) else {
            return false;
        };
        self.c = changed;
        (self.crew, self.parked, self.trial) = (None, None, None);
        self.whole = None;
        self.prepared = None;
        self.pivoting = LinearSolver::new();
        true
    }

    fn step_once(&mut self, input: &State, h: f64, out: &mut State, frozen: bool) -> bool {
        // Backward Euler at the start and after an event, and with `method=euler`
        // (LoHuWiKa#163). The Newton start is extrapolated after the start in both methods.
        let mut restart = input.steps == 0 || input.restart;
        // As the general solver (LoHuWiKa#330): a prediction past the diode law is a restart.
        // A linear circuit needs no start: its solution overwrites the guess, and it has no diode.
        if self.c.nonlinear {
            restart |= !self.start(input, h, !restart && input.h > 0.0 && !frozen);
        }
        let last = Origin {
            x: &input.x,
            charge: &input.charge,
            bend: 0.0,
        };
        let restart = restart || self.damped;
        match self.c.cfg.method {
            Method::Trapezoid if !restart => {
                self.solve_step((input, last), h, (2.0 / h, 1.0), out, frozen)
            }
            Method::BDF2 if !restart && input.h > 0.0 && h / input.h <= self.bdf2_ratio => {
                let r = h / input.h;
                let alpha = (1.0 + 2.0 * r) / ((1.0 + r) * h);
                let bend = r * r / (1.0 + 2.0 * r);
                let mut bent = std::mem::take(&mut self.bent);
                let [x, charge] = &mut bent;
                let ends = [
                    (&mut *x, &input.x, &input.x2),
                    (&mut *charge, &input.charge, &input.charge2),
                ];
                for (to, one, two) in ends {
                    for ((v, &q1), &q2) in to.iter_mut().zip(one).zip(two) {
                        *v = q1 + bend * (q1 - q2);
                    }
                }
                let from = Origin { x, charge, bend };
                let solved = self.solve_step((input, from), h, (alpha, 0.0), out, frozen);
                self.bent = bent;
                solved
            }
            _ => self.solve_step((input, last), h, (1.0 / h, 0.0), out, frozen),
        }
    }

    /// The step from `input` with the Newton start in `guess`.
    fn solve_step(
        &mut self,
        (input, from): (&State, Origin<'_>),
        h: f64,
        (ca, trap): Rule,
        out: &mut State,
        frozen: bool,
    ) -> bool {
        let t = if frozen { 0.0 } else { input.t + h };
        if !self.c.nonlinear && !frozen && self.linear_step((input, from), (ca, trap), t, out) {
            self.iterations += 1;
            return self.accepted((input, from), h, (ca, trap), out, frozen, true);
        }
        self.prepare((input, from), h, (ca, trap), t, out, frozen);
        let n = self.c.n;
        let [_, at_g, at_j, at_x] = self.c.at;
        if !self.c.nonlinear {
            self.iterations += 1;
            if !self.solution_holds(self.unchecked) {
                return self.failed(Failure::Singular);
            }
            self.guess[1..].copy_from_slice(&self.c.memory[at_x..at_x + n]);
            if let Some(basis) = &self.c.basis {
                basis.to_nodes(&mut self.guess[1..]);
            }
            return self.accepted((input, from), h, (ca, trap), out, frozen, false);
        }
        let limit = if frozen {
            OP_NEWTON_MAX
        } else {
            self.c.cfg.newton_max.max(2) as usize
        };
        let tiny = h < self.c.cfg.max_step * 1e-3;
        for it in 0..limit {
            self.iterations += 1;
            let c = &mut self.c;
            let (q, iq) = (from.charge, &input.charge_current);
            if let Some(crew) = &mut self.crew {
                let mut f = frame(c, &self.guess, ca, trap);
                (f.q0, f.iq0) = (q.as_ptr(), iq.as_ptr());
                let (formulas, guess, scratch) = (&c.formulas, &self.guess, &mut self.scratch);
                let loops = &mut c.loops;
                crew.all(Job::Devices, f, || {
                    let mut put = |at: usize, v: f64| {
                        debug_assert!(at < f.length);
                        // SAFETY: the slots of a formula belong to it alone and lie in
                        // the memory (above).
                        unsafe { *f.memory.add(at) = v };
                    };
                    loops.linearise(formulas, guess, t, &mut put);
                    for &s in &loops.interpreted {
                        linearise(&formulas[s], guess, t, &mut put, scratch);
                    }
                });
                if let Some(p) = &crew.middle[ITER] {
                    p.run(&mut c.memory);
                }
                let f = frame(c, &self.guess, ca, trap);
                crew.all(Job::Solved, f, || {});
            } else {
                let (g, j) = c.memory[at_g..at_j + c.currents].split_at_mut(at_j - at_g);
                c.devices.linearise(&self.guess, g, j, ca, trap, q, iq);
                let memory = &mut c.memory;
                let mut put = |at: usize, v: f64| memory[at] = v;
                c.loops.linearise(&c.formulas, &self.guess, t, &mut put);
                for &f in &c.loops.interpreted {
                    linearise(&c.formulas[f], &self.guess, t, &mut put, &mut self.scratch);
                }
                c.programs[ITER].run(&mut c.memory);
            }
            // The operating point sweeps the step size over 15 decades: check every solution.
            // Far below the usual step size the first one, else the accepted one.
            if !self.solution_holds(frozen || (it == 0 && self.unchecked && tiny)) {
                return self.failed(Failure::Singular);
            }
            let mut done = self.update(it);
            // Every accepted solution satisfies its equations.
            if done && !frozen && !self.unstable {
                if !self.solution_holds(true) {
                    return self.failed(Failure::Singular);
                }
                if self.unstable {
                    done = self.update(it);
                }
            }
            std::mem::swap(&mut self.guess, &mut self.solved);
            if done {
                return self.accepted((input, from), h, (ca, trap), out, frozen, false);
            }
        }
        self.failed(Failure::Newton)
    }

    /// `false`, with the reason in `failure`.
    fn failed(&mut self, why: Failure) -> bool {
        self.failure = why;
        false
    }

    /// [`Sim::accept`]; a refused solution is [`Failure::Source`].
    fn accepted(
        &mut self,
        (input, from): (&State, Origin<'_>),
        h: f64,
        (ca, trap): Rule,
        out: &mut State,
        frozen: bool,
        whole: bool,
    ) -> bool {
        if !self.accept((input, from), h, (ca, trap), out, whole) {
            return self.failed(Failure::Source);
        }
        if let Some(places) = &self.pins {
            let solved = Solved {
                ctl: Controls {
                    branch: &places.branch,
                    drivers: &[],
                    drives: &[],
                    past: None,
                    slots: &[],
                },
                // The guess of the last iteration.
                guess: &if self.c.nonlinear {
                    &self.solved
                } else {
                    &out.x
                }[1..],
                x: &out.x[1..],
                t: if frozen { 0.0 } else { out.t },
                on: &|k| input.on[places.local[k]],
                cap: &|k| out.cap_current[places.local[k]],
                charge: &|n, q| ca * (q - from.charge[n]) - trap * input.charge_current[n],
                rate: ca,
                exact: true,
            };
            solved.pins(self.c.circuit, &mut self.scratch, &mut out.pins);
        }
        true
    }

    /// Damped solution of iteration `it` into `solved`; `true` if converged. As ngspice
    /// `NIiter`, the first iteration never counts.
    fn update(&mut self, it: usize) -> bool {
        let at = self.c.at[3];
        self.solved[1..].copy_from_slice(&self.c.memory[at..at + self.c.n]);
        if let Some(basis) = &self.c.basis {
            basis.to_nodes(&mut self.solved[1..]);
        }
        self.damp();
        it > 0 && self.converged()
    }

    /// Scale the whole update so that no PN junction moves more than the limit.
    fn damp(&mut self) {
        let biggest = match &mut self.crew {
            Some(crew) => {
                if self.unstable {
                    let f = frame(&mut self.c, &[], 0.0, 0.0);
                    crew.all(Job::Moved, f, || {});
                }
                crew.team.largest_move()
            }
            None => self.c.devices.largest_move(&self.solved),
        };
        if biggest > NEWTON_STEP_LIMIT {
            let f = NEWTON_STEP_LIMIT / biggest;
            for (s, &g) in self.solved.iter_mut().zip(&self.guess) {
                *s = g + f * (*s - g);
            }
        }
    }

    /// Every unknown moved by less than its tolerance.
    fn converged(&self) -> bool {
        let (abs, rel) = (self.c.cfg.abs_tol, self.c.cfg.rel_tol);
        let mut missed = 0_u64;
        for (&g, &s) in self.guess[1..].iter().zip(&self.solved[1..]) {
            let within = (s - g).abs() < abs + rel * max(g.abs(), s.abs());
            missed |= u64::from(!within);
        }
        missed == 0
    }

    /// Take the solution in `guess` as the point after `input`.
    /// `whole`: `out` has the solution and the capacitor currents already.
    fn accept(
        &mut self,
        (input, from): (&State, Origin<'_>),
        h: f64,
        (ca, trap): Rule,
        out: &mut State,
        whole: bool,
    ) -> bool {
        let c = &mut self.c;
        out.t = input.t + h;
        out.h = h;
        out.h2 = input.h;
        out.steps = input.steps + 1;
        out.restart = false;
        out.smooth = if trap > 0.0 {
            (input.smooth + 1).min(3)
        } else {
            2
        };
        out.x3.copy_from_slice(&input.x2);
        out.x2.copy_from_slice(&input.x);
        out.charge2.copy_from_slice(&input.charge);
        if !whole {
            std::mem::swap(&mut out.x, &mut self.guess);
            out.x[0] = 0.0;
        }
        out.on.copy_from_slice(&input.on);
        out.sensed.copy_from_slice(&input.sensed);
        out.pending.copy_from_slice(&input.pending);
        for s in &c.sources {
            if let Some((a, b)) = s.check {
                let (want, got) = (c.memory[s.slot], out.x[a] - out.x[b]);
                let limit = c.cfg.abs_tol + c.cfg.rel_tol * max(1.0, want.abs());
                if (got - want).abs() > limit || got.is_nan() {
                    return false;
                }
            }
        }
        if whole {
            return true;
        }
        if let Some(whole) = &mut self.whole {
            let v = Vectors {
                x: from.x,
                i: &input.cap_current,
                new_x: &mut out.x,
                new_i: &mut out.cap_current,
            };
            whole.currents(&mut c.memory, v, (ca, trap));
        } else {
            let currents = out.cap_current.iter_mut().zip(&input.cap_current);
            for (cap, (i, &i0)) in c.caps.iter().zip(currents) {
                let v = out.x[cap.a] - out.x[cap.b];
                let v0 = from.x[cap.a] - from.x[cap.b];
                *i = c.memory[cap.g] * (v - v0) - trap * i0;
            }
        }
        if c.charges > 0 {
            if let Some(crew) = &mut self.crew {
                let mut f = frame(c, &out.x, ca, trap);
                (f.q0, f.iq0) = (from.charge.as_ptr(), input.charge_current.as_ptr());
                f.q = out.charge.as_mut_ptr();
                f.iq = out.charge_current.as_mut_ptr();
                crew.all(Job::Charges, f, || {});
                return true;
            }
        }
        Self::new_charges(c, (input, from), (ca, trap), out)
    }

    /// Charges and their currents on one core.
    fn new_charges(
        c: &mut Compiled<'_>,
        (input, from): (&State, Origin<'_>),
        (ca, trap): Rule,
        out: &mut State,
    ) -> bool {
        if c.charges > 0 {
            c.devices.charge(&out.x);
            out.charge.copy_from_slice(&c.devices.charges.q);
            for k in 0..c.charges {
                out.charge_current[k] =
                    ca * (out.charge[k] - from.charge[k]) - trap * input.charge_current[k];
            }
        }
        true
    }

    /// Second solve of a doubtful operating point, see [`refuted`]. The steps after it keep
    /// their bits.
    fn confirmed(&mut self, op: &State, next: &mut State) -> bool {
        let counters = (self.iterations, self.pivoted);
        let mut start = op.clone();
        start.restart = true;
        start.steps = 0;
        self.leak = OP_CHECK_LEAK;
        let solved = self.step(&start, OP_CHECK_STEP, next, true);
        self.leak = OP_LEAK;
        self.prepared = None;
        self.pivoting = LinearSolver::new();
        (self.iterations, self.pivoted) = counters;
        let check = solved.then_some(&next.x[1..]);
        refuted(self.c.circuit, &op.x[1..], &[], check).is_none()
    }

    /// Pseudo-transient continuation at t = 0 from `op` to the solution in `op`. With
    /// [`Circuit::retry_operating_point`] a step that does not converge is repeated 10 times
    /// shorter, as in the general solver (LoHuWiKa#163: every circuit with library parts asks
    /// for it).
    fn continuation(&mut self, op: &mut State, next: &mut State) -> bool {
        let mut hk = 1e-9_f64;
        let mut retries = if self.c.circuit.op_retry {
            OP_RETRIES
        } else {
            0
        };
        while hk <= 1e6 * 1.0001 {
            op.restart = true;
            op.steps = 0;
            if !self.step(op, hk, next, true) {
                // Only after a Newton failure, as the general solver (LoHuWiKa#205).
                if retries > 0 && self.failure == Failure::Newton && hk > OP_STEP_MIN {
                    retries -= 1;
                    self.op_retries += 1;
                    hk /= 10.0;
                    continue;
                }
                return false;
            }
            std::mem::swap(op, next);
            op.t = 0.0;
            hk *= 10f64.sqrt();
        }
        true
    }

    /// Bring the switches marked by [`Circuit::settle_switch`] to the state their control
    /// voltage asks for: change states, solve again, until nothing changes. Same rounds and
    /// limit as `settle_op_switches` of the general solver (LoHuWiKa#163).
    fn settle_switches(&mut self, op: &mut State, next: &mut State) -> bool {
        let settling: Vec<usize> = (0..self.c.switches.len())
            .filter(|&k| self.c.switches[k].settles)
            .collect();
        // Every round changes at least one switch; a longer chain than this has no stable state.
        for _ in 0..2 * settling.len() + 8 {
            let mut changed = false;
            for &k in &settling {
                let sw = &self.c.switches[k];
                let v = op.x[sw.p] - op.x[sw.m];
                let on = sw.wants(op.on[k], v);
                changed |= on != op.on[k];
                op.on[k] = on;
            }
            if !changed {
                return true;
            }
            if !self.continuation(op, next) {
                return false;
            }
        }
        false
    }

    /// Operating point: continuation, then the settling switches, as `find_operating_point`
    /// of the general solver.
    fn operating_point(&mut self, state: &mut State, next: &mut State) -> bool {
        let mut op = state.clone();
        if !self.continuation(&mut op, next) || !self.settle_switches(&mut op, next) {
            return false;
        }
        if doubtful(self.c.circuit, &op.x[1..], &[]) && !self.confirmed(&op, next) {
            return false;
        }
        state.x.copy_from_slice(&op.x);
        state.x2.copy_from_slice(&op.x);
        state.charge.copy_from_slice(&op.charge);
        state.on.copy_from_slice(&op.on);
        state.pins.copy_from_slice(&op.pins);
        state.restart = true;
        true
    }

    /// Switches and gate drivers after the accepted point `s`, `before` the point before it.
    fn settle(&self, before: &State, s: &mut State, result: &mut SimResult) {
        for (sw, on) in self.c.switches.iter().zip(&mut s.on) {
            if sw.driven {
                continue;
            }
            let v = s.x[sw.p] - s.x[sw.m];
            let next = sw.wants(*on, v);
            if next != *on {
                *on = next;
                s.restart = true;
                result.switch_events += 1;
            }
        }
        // Gate drivers: the crossing of the input is interpolated, the output changes after
        // the delay, with the operations of `settle` in the general solver.
        let tiny = 1e-15 + s.t.abs() * 1e-12;
        for (k, d) in self.c.drivers.iter().enumerate() {
            let v0 = before.x[d.a] - before.x[d.b];
            let v1 = s.x[d.a] - s.x[d.b];
            let mut sensed = s.sensed[k];
            let mut level = 0.0;
            if !sensed && v1 > d.threshold + d.hysteresis {
                sensed = true;
                level = d.threshold + d.hysteresis;
            } else if sensed && v1 < d.threshold - d.hysteresis {
                sensed = false;
                level = d.threshold - d.hysteresis;
            }
            if sensed != s.sensed[k] {
                s.sensed[k] = sensed;
                let frac = if v1 != v0 {
                    ((level - v0) / (v1 - v0)).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let crossing = before.t + frac * (s.t - before.t);
                s.pending[k] = (crossing + d.delay[usize::from(sensed)], sensed);
            }
            let (due, high) = s.pending[k];
            if due <= s.t + tiny {
                if s.on[d.sw] != high {
                    s.on[d.sw] = high;
                    s.on[d.sw + 1] = high;
                    s.restart = true;
                    result.switch_events += 1;
                }
                s.pending[k].0 = f64::INFINITY;
            }
        }
    }

    /// Earliest interpolated switching time in the step, infinity if none.
    fn crossing(&self, before: &State, after: &State) -> f64 {
        let mut first = f64::INFINITY;
        for (sw, &on) in self.c.switches.iter().zip(&after.on) {
            if sw.driven {
                continue;
            }
            let v0 = before.x[sw.p] - before.x[sw.m];
            let v1 = after.x[sw.p] - after.x[sw.m];
            let level = sw.level(on);
            let toggles = if on { v1 < level } else { v1 > level };
            if toggles && v1 != v0 {
                let f = ((level - v0) / (v1 - v0)).clamp(0.0, 1.0);
                first = min(first, before.t + f * (after.t - before.t));
            }
        }
        first
    }

    /// Notice of a saturating inductor beyond its table, once per inductor, as the general
    /// solver (`probed_currents`); `noted` marks the inductors already past it, so a long run
    /// above the table builds no text per row.
    fn note_curves(&mut self, s: &State, result: &mut SimResult) {
        let common = self.c.cores.iter().map(|k| Some((k.curve, k.amps(&s.x))));
        let own = self.c.inductors.iter();
        let own = own.map(|l| l.curve.map(|(curve, i)| (curve, s.x[i])));
        for (one, noted) in common.chain(own).zip(&mut self.noted) {
            let Some((curve, current)) = one else {
                continue;
            };
            if !*noted && curve.beyond_table(current) {
                *noted = true;
                let prefix = format!("{}:", curve.name());
                if !result.notices.iter().any(|n| n.starts_with(&prefix)) {
                    result.notices.push(curve.notice(current));
                }
            }
        }
    }

    fn record(&mut self, s: &State, result: &SimResult, rows: &mut Rows<'_>) {
        rows.row.clear();
        rows.row.push(s.t);
        rows.row.extend_from_slice(&s.x[1..=self.c.nodes]);
        rows.row.extend(self.c.probes.iter().map(|p| match *p {
            Probe::Unknown(k) => s.x[k],
            Probe::Led(a, k, curve) => curve.amps(s.x[a] - s.x[k]),
        }));
        rows.row.extend_from_slice(&s.pins);
        let mut counts = Counts::of(result, self.iterations);
        counts.cache = self.cached;
        if let Some(cache) = &mut self.cache {
            cache.row(&rows.row);
        }
        rows.done = (rows.sink)(&rows.row, counts);
    }

    /// Largest scaled difference to the quadratic extrapolation over the last three points.
    fn predictor_ratio(&mut self, s: &State, next: &State, dt: f64) -> f64 {
        let (h1, h2) = (s.h, s.h2);
        let l0 = (dt + h1) * (dt + h1 + h2) / (h1 * (h1 + h2));
        let l1 = -dt * (dt + h1 + h2) / (h1 * h2);
        let l2 = dt * (dt + h1) / (h2 * (h1 + h2));
        let trap = dt * dt * dt / 12.0;
        let scale = trap / (trap + dt * (dt + h1) * (dt + h1 + h2) / 6.0);
        let (cfg, nodes) = (self.c.cfg, self.c.nodes);
        let len = self.c.n + 1;
        let (y, a) = (&next.x[..len], &s.x[..len]);
        let (b, c) = (&s.x2[..len], &s.x3[..len]);
        let whole = self.whole.as_mut();
        let coded = whole.map(|w| w.error(y, [a, b, c], [l0, l1, l2]));
        let worst = coded.unwrap_or_else(|| {
            self.largest(|i| {
                let xp = l0 * a[i] + l1 * b[i] + l2 * c[i];
                (y[i] - xp).abs() / (cfg.abs_of(i <= nodes) + cfg.rel_tol * y[i].abs())
            })
        });
        let ratio = worst * scale / cfg.trtol;
        let xp = |i: usize| l0 * a[i] + l1 * b[i] + l2 * c[i];
        let by = (dt, scale / cfg.trtol);
        self.storage
            .judge(&mut self.tiny, ratio, by, |i| y[i], xp, cfg)
    }

    /// Largest step that still resolves the fastest visible oscillation, infinity without one.
    ///
    /// Over four points the third difference of a sampled sine is `-(w h)^2` times its first
    /// difference in the middle, at every phase. A decay `exp(-t/tau)` gives the same with a
    /// plus sign and does not limit the step. The trapezoid rule makes a period too long by
    /// `(w h)^2 / 12`, so the points per period bound the frequency error.
    fn oscillation_limit(&mut self, s: &State, next: &State, dt: f64) -> f64 {
        let points = self.ring_points;
        let (h1, h2) = (s.h, s.h2);
        let (cfg, nodes) = (self.c.cfg, self.c.nodes);
        let (p0, p1) = (dt + h1, dt + h1 + h2);
        let len = self.c.n + 1;
        let (y, a) = (&next.x[..len], &s.x[..len]);
        let (b, c) = (&s.x2[..len], &s.x3[..len]);
        let square = self.largest(|i| {
            // Divided differences: f[t0,t1], f[t1,t2], f[t2,t3].
            let d01 = (y[i] - a[i]) / dt;
            let d12 = (a[i] - b[i]) / h1;
            let d23 = (b[i] - c[i]) / h2;
            let third = 6.0 * ((d01 - d12) / p0 - (d12 - d23) / (h1 + h2)) / p1;
            let visible = cfg.abs_of(i <= nodes) + cfg.rel_tol * a[i].abs();
            if third * d12 < 0.0 && d12.abs() * h1 > visible {
                -third / d12
            } else {
                0.0
            }
        });
        if square <= 0.0 {
            return f64::INFINITY;
        }
        // Only an oscillation that lasts at least two periods: a single edge has the same
        // local form (first trial: digital circuits became slower).
        let period = std::f64::consts::TAU / square.sqrt();
        let octave = (-period.log2() * 2.0).round().clamp(-60.0, 120.0) as i32 + 62;
        for k in octave - 1..=octave + 1 {
            let (since, last) = &mut self.rings[k as usize];
            if s.t - *last > period {
                *since = s.t;
            }
            *last = s.t;
        }
        let (since, _) = self.rings[octave as usize];
        if s.t - since >= RING_PERIODS * period {
            period / points
        } else {
            f64::INFINITY
        }
    }

    /// Largest `value(i)` over the unknowns of the local error estimate.
    #[inline(always)]
    fn largest(&self, value: impl Fn(usize) -> f64) -> f64 {
        let lte = &self.c.lte;
        // Four independent maxima: the compiler can use SIMD registers.
        let mut top = [0.0_f64; 4];
        let whole = lte.len() / 4 * 4;
        for k in (0..whole).step_by(4) {
            for (j, t) in top.iter_mut().enumerate() {
                *t = max(*t, value(k + j + 1) * lte[k + j]);
            }
        }
        for (k, &weight) in lte.iter().enumerate().skip(whole) {
            top[0] = max(top[0], value(k + 1) * weight);
        }
        top.into_iter().fold(0.0, max)
    }

    pub(super) fn run(mut self, result: &mut SimResult, rows: &mut Rows<'_>) -> Result<(), Stop> {
        let outcome = self.time_loop(result, rows);
        // The trial or other unknowns chose one core: the others only waited (LoHuWiKa#008 R6).
        if (self.parked.is_some() && self.trial.is_none()) || self.c.basis.is_some() {
            result.threads = 1;
        }
        result.newton_iterations = self.iterations;
        result.plan_builds = 1;
        result.plan_fallbacks = self.pivoted;
        result.period_cache = self.cache.take().map(|c| Box::new(c.report()));
        outcome
    }

    /// The state at t = 0 before the operating point: the initial voltages.
    fn first_state(&mut self) -> State {
        self.c.devices.charge(&self.c.initial);
        let x = self.c.initial.clone();
        State {
            t: 0.0,
            h: 0.0,
            h2: 0.0,
            steps: 0,
            smooth: 0,
            restart: false,
            x2: x.clone(),
            x3: x.clone(),
            x,
            cap_current: vec![0.0; self.c.caps.len()],
            charge: self.c.devices.charges.q.clone(),
            charge2: self.c.devices.charges.q.clone(),
            charge_current: vec![0.0; self.c.charges],
            pins: vec![0.0; self.c.circuit.pins.len()],
            on: self.c.switches.iter().map(|s| s.initial).collect(),
            sensed: vec![false; self.c.drivers.len()],
            pending: vec![(f64::INFINITY, false); self.c.drivers.len()],
        }
    }

    /// One fixed step from `s` over at most `dt`, as `Run::advance` of the general solver:
    /// shorter where the output bends inside the step, up to a switching time, or left to the
    /// adaptive steps (`f.settling`). The size of the step, with the new point in `s` and the
    /// old one in `next`; `None`: no solution.
    fn fixed_step(
        &mut self,
        s: &mut State,
        mut dt: f64,
        (next, half, half2): (&mut State, &mut State, &mut State),
        f: &mut Fixed,
        result: &mut SimResult,
    ) -> Option<f64> {
        let cfg = self.c.cfg;
        let nodes = self.c.nodes;
        // Only a Newton failure next to an inductor, whose voltage can jump at any step size
        // (LoHuWiKa#281), is left to the adaptive steps.
        let stuck = |failure: Failure, s: &mut State, f: &mut Fixed| {
            if failure != Failure::Newton || !f.inductive.contains(&true) {
                return None;
            }
            (f.stuck, f.settling) = (true, true);
            s.restart |= s.steps > 0;
            Some(0.0)
        };
        loop {
            if !self.step(s, dt, next, false) {
                return stuck(self.failure, s, f);
            }
            let bends = |src: &super::Source<'_>| {
                src.wave.at(s.t + dt * 0.25) != src.wave.at(s.t + dt * 0.75)
            };
            // Without a waveform the output of a behavioural source bends too, but as before
            // only ramps of sources are looked at. The zero state at the start is no solution.
            let ramp = f.bends && s.steps > 0 && self.c.sources.iter().any(bends);
            let (mut worst, mut only_jumps, mut inductive) = (0.0_f64, true, false);
            if ramp {
                if !self.step(s, dt / 2.0, half, false) {
                    return stuck(self.failure, s, f);
                }
                for i in 1..=nodes {
                    let (a, b, m) = (s.x[i], next.x[i], half.x[i]);
                    let size = a.abs().max(b.abs()).max(m.abs());
                    let scale = cfg.abs_of(true) + cfg.rel_tol * size;
                    let e = (m - (a + b) / 2.0).abs() / scale;
                    if e > 1.0 && (m - a).abs() > scale && (m - b).abs() > scale {
                        only_jumps = false;
                    }
                    worst = max(worst, e);
                    inductive |= e > 1.0 && f.inductive[i - 1];
                }
            }
            // A jump never meets the tolerance: at the smallest step it is placed.
            if worst > 1.0 && only_jumps && dt <= cfg.max_step * FIXED_MIN_STEP {
                worst = 0.0;
            }
            if worst > 1.0 {
                if dt <= cfg.max_step * FIXED_MIN_STEP {
                    let failure = if inductive {
                        Failure::Newton
                    } else {
                        Failure::None
                    };
                    return stuck(failure, s, f);
                }
                dt *= (0.8 / worst.sqrt()).clamp(0.1, 0.5);
                result.rejected += 1;
                continue;
            }
            let tsw = self.crossing(s, next);
            if tsw < next.t && next.t - tsw > 1e-3 * dt && tsw - s.t > cfg.max_step * 1e-9 {
                dt = (tsw - s.t) * (1.0 + 1e-6);
                continue;
            }
            if f.jumps(self.c.circuit, s, next) {
                f.settling = true;
                return Some(0.0);
            }
            if cfg.method == Method::Trapezoid
                && diode_turned_on(self.c.circuit, &s.x[1..], &next.x[1..])
            {
                let halves =
                    self.step(s, dt / 2.0, half, false) && self.step(half, dt / 2.0, half2, false);
                if !halves {
                    return stuck(self.failure, s, f);
                }
                if charge_rings(next.currents(), half2.currents()) {
                    f.settling = true;
                    return Some(0.0);
                }
            }
            std::mem::swap(s, next);
            return Some(dt);
        }
    }

    #[allow(clippy::too_many_lines)] // the same loop as `Run::advance`
    fn time_loop(&mut self, result: &mut SimResult, rows: &mut Rows<'_>) -> Result<(), Stop> {
        let cfg = self.c.cfg;
        let (stop, max_step) = (cfg.stop, cfg.max_step);
        let newton_cut = cfg.newton_cut.max(1.5);
        let failed = || Err(Stop::Unsupported(NEWTON_FAILED));
        let mut s = self.first_state();
        let mut next = s.clone();
        let mut half = s.clone();
        let mut half2 = s.clone();
        if cfg.operating_point {
            // Only the general solver holds nets at their initial voltage.
            let free = self.c.circuit.initial.is_empty();
            let mut found = free && self.operating_point(&mut s, &mut next);
            if !found && self.c.switches.iter().any(|s| s.settles) {
                // The general solver gives the unknowns, not the switch states it settled.
                return Err(Stop::Unsupported("settling switch"));
            }
            if !found {
                // The general solver also searches with other pivots and derivatives.
                let general = start_solution(self.c.circuit, cfg).map_err(Stop::Failed)?;
                if let Some((x, pins)) = &general {
                    s.pins.copy_from_slice(pins);
                    s.x[1..].copy_from_slice(x);
                    s.x2[1..].copy_from_slice(x);
                    self.c.devices.charge(&s.x);
                    s.charge.copy_from_slice(&self.c.devices.charges.q);
                    s.restart = true;
                }
                found = general.is_some();
            }
            result.operating_point = found;
            if !found {
                result.warning = NO_OPERATING_POINT.into();
            }
        }
        if !cfg.adaptive && max_step > stop / 5.0 {
            if !result.warning.is_empty() {
                result.warning.push('\n');
            }
            result.warning.push_str(COARSE_STEP);
        }
        self.record(&s, result, rows);
        self.note_curves(&s, result);
        let mut fixed = (!cfg.adaptive).then(|| Fixed::of(self.c.circuit, bends(self.c.circuit)));
        let mut h = max_step;
        let mut count = 0_u64;
        let max_steps = cfg.step_limit();
        while s.t < stop - 1e-14 && !rows.done {
            self.choose_cores();
            count += 1;
            if count > max_steps {
                return Err(Stop::Failed(Error::Solver(format!(
                    "maximum step count {max_steps} exceeded at t = {:.6e} s; raise it with --max-steps",
                    s.t
                ))));
            }
            let events_before = result.switch_events;
            let mut limit = stop - s.t;
            let mut wave_step = f64::INFINITY;
            for (src, event) in self.c.sources.iter().zip(&mut self.events) {
                limit = min(limit, event.after(src.wave, s.t) - s.t);
                // Fast mode: no period of a sine source is skipped.
                if self.ring_points > 0.0 && src.wave.sine && src.wave.freq > 0.0 {
                    wave_step = min(wave_step, 0.1 / src.wave.freq);
                }
                if src.wave.special.is_some() {
                    wave_step = min(wave_step, src.wave.step_limit(s.t));
                }
            }
            // Output changes of the gate drivers.
            for &(due, _) in &s.pending {
                if due > s.t {
                    limit = min(limit, due - s.t);
                }
            }
            // Breakpoints of the circuit (LoHuWiKa#163), with the tolerance of the general
            // solver: a breakpoint just reached is not hit again.
            let after = reached(s.t);
            if let Some(&bp) = self.c.circuit.breakpoints.iter().find(|&&b| b > after) {
                limit = min(limit, bp - s.t);
            }
            s.restart |= self.storage.clear(&mut self.tiny, h, cfg);
            let mut dt = min(min(h, limit), wave_step);
            if s.restart && s.steps > 0 {
                dt = min(dt, max(0.1 * h, max_step * 1e-6));
            }
            let settling = fixed.as_ref().is_some_and(|f| f.settling);
            if cfg.method == Method::BDF2 && s.h > 0.0 {
                // Step doubling accepts two half steps: the ratio limit holds for those.
                let halves = if cfg.adaptive || settling { 2.0 } else { 1.0 };
                dt = min(dt, halves * BDF2_MAX_RATIO * s.h);
            }
            let hits_event = limit < h && limit < stop - s.t;
            let least = least_step(max_step, limit);
            if dt <= 0.0 {
                return failed();
            }
            // The predictor error estimate needs three smooth trapezoid points; Euler always
            // doubles the step, as the general solver.
            let predict = cfg.method == Method::Trapezoid && cfg.adaptive;
            if let Some(f) = fixed.as_mut().filter(|f| !f.settling) {
                let Some(size) =
                    self.fixed_step(&mut s, dt, (&mut next, &mut half, &mut half2), f, result)
                else {
                    return failed();
                };
                if f.settling {
                    result.rejected += 1;
                    h = max_step;
                    continue;
                }
                s.restart = hits_event && (size - limit).abs() <= size * 1e-9;
                self.settle(&next, &mut s, result);
            } else if predict && !s.restart && s.smooth >= 3 && s.h > 0.0 && s.h2 > 0.0 {
                if !self.step(&s, dt, &mut next, false) {
                    if dt < max_step * 1e-6 {
                        return failed();
                    }
                    h = dt / newton_cut;
                    result.rejected += 1;
                    continue;
                }
                let ratio = self.predictor_ratio(&s, &next, dt);
                if ratio > 1.0 && dt > least {
                    result.rejected += 1;
                    h = dt * (0.9 / lohuwika_math::cbrt(ratio)).clamp(0.2, 0.8);
                    continue;
                }
                let tsw = self.crossing(&s, &next);
                if tsw < next.t && next.t - tsw > 1e-3 * dt && tsw - s.t > max_step * 1e-6 {
                    h = (tsw - s.t) * (1.0 + 1e-6);
                    continue;
                }
                let ring = if self.ring_points > 0.0 {
                    self.oscillation_limit(&s, &next, dt)
                } else {
                    f64::INFINITY
                };
                std::mem::swap(&mut s, &mut next);
                s.restart = hits_event;
                self.settle(&next, &mut s, result);
                h = if ratio > 1.0 {
                    min(max_step, 2.0 * dt)
                } else {
                    let f = 0.9 / lohuwika_math::cbrt(max(ratio, 1e-6));
                    min(max_step, dt * f.clamp(0.2, 2.0))
                };
                if self.ring_points > 0.0 {
                    // Never finer than the error control at the normal tolerance: without
                    // this four circuits were slower than in normal mode.
                    let normal = ratio * cfg.rel_tol / NORMAL_REL_TOL;
                    let f = 0.9 / lohuwika_math::cbrt(max(normal, 1e-6));
                    let usual = dt * f.clamp(0.2, 2.0);
                    h = min(h, max(ring, usual));
                }
            } else {
                self.damped = fixed.as_ref().is_some_and(|f| f.stuck);
                // The full step only estimates the error, it is never accepted: no stability
                // limit, but the same method as the half steps.
                self.bdf2_ratio = 2.0 * BDF2_MAX_RATIO;
                let full = self.step(&s, dt, &mut next, false);
                self.bdf2_ratio = BDF2_MAX_RATIO;
                let solved = full
                    && self.step(&s, dt / 2.0, &mut half, false)
                    && self.step(&half, dt / 2.0, &mut half2, false);
                self.damped = false;
                if !solved {
                    if dt < max_step * 1e-6 {
                        return failed();
                    }
                    h = dt / newton_cut;
                    result.rejected += 1;
                    continue;
                }
                let mut worst = self.largest(|i| {
                    let (a, b) = (next.x[i], half2.x[i]);
                    (a - b).abs()
                        / (cfg.abs_of(i <= self.c.nodes) + cfg.rel_tol * max(a.abs(), b.abs()))
                }) / cfg.trtol;
                let (x, y) = (|i: usize| half2.x[i], |i: usize| next.x[i]);
                let by = (dt, 1.0 / cfg.trtol);
                worst = self.storage.judge(&mut self.tiny, worst, by, x, y, cfg);
                if worst > 1.0 && dt > least {
                    result.rejected += 1;
                    h = dt * (0.85 / worst.sqrt()).clamp(0.2, 0.8);
                    continue;
                }
                let tsw = self.crossing(&s, &half2);
                if tsw < half2.t && half2.t - tsw > 1e-3 * dt && tsw - s.t > max_step * 1e-6 {
                    h = (tsw - s.t) * (1.0 + 1e-6);
                    continue;
                }
                // A jump of a behavioural source is placed as on a fixed step (LoHuWiKa#119).
                if let Some(f) = &mut fixed {
                    if dt > max_step * FIXED_MIN_STEP && f.jumps(self.c.circuit, &s, &half2) {
                        result.rejected += 1;
                        h = dt / 2.0;
                        continue;
                    }
                }
                std::mem::swap(&mut s, &mut half2);
                s.restart = hits_event;
                h = if worst > 1.0 {
                    min(max_step, 2.0 * dt)
                } else {
                    let f = 0.85 / max(worst, 1e-6).sqrt();
                    min(max_step, dt * f.clamp(0.6, 2.0))
                };
                self.settle(&half2, &mut s, result);
                if let Some(f) = &mut fixed {
                    if worst <= 1.0 && dt >= max_step * (1.0 - 1e-9) {
                        f.settling = false;
                        s.restart |= std::mem::take(&mut f.stuck);
                        h = max_step;
                    }
                }
            }
            result.accepted += 1;
            self.record(&s, result, rows);
            self.note_curves(&s, result);
            if result.switch_events != events_before && s.t < stop - 1e-14 {
                // Right-hand limit of the algebraic nodes after a switch event.
                let tiny = max(1e-15, 1e-9 * max_step);
                s.restart = true;
                if self.step(&s, tiny, &mut next, false) {
                    next.restart = true;
                    std::mem::swap(&mut s, &mut next);
                    result.accepted += 1;
                    self.record(&s, result, rows);
                    self.note_curves(&s, result);
                } else {
                    result.post_switch_skipped += 1;
                }
                // Settle after a switch event as after a jump (LoHuWiKa#137).
                if let Some(f) = &mut fixed {
                    f.settling = true;
                }
            }
            if let Some(mut cache) = self.cache.take() {
                cache.after_step(self, &mut s, result, rows);
                self.cached = Some(cache.counts());
                self.cache = Some(cache);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::circuit::{Circuit, DiodeParams, LteMethod, Settings, Waveform};

    /// Operating point of `c` (with retries) on the compiled solver: whether the continuation
    /// found a solution, why the last step failed, the shortened steps and the iterations.
    fn continued(mut c: Circuit) -> (bool, Failure, u32, u32) {
        c.retry_operating_point();
        let cfg = Settings {
            stop: 1e-5,
            max_step: 1e-6,
            adaptive: true,
            lte_method: LteMethod::Predictor,
            newton_max: 10,
            newton_cut: 8.0,
            predict_guess: true,
            compiled: true,
            ..Settings::default()
        };
        let Ok(compiled) = super::super::build(&c, &cfg, None) else {
            panic!("not compiled");
        };
        let mut sim = Sim::with(compiled, coded_steps());
        let mut op = sim.first_state();
        let mut next = op.clone();
        let found = sim.continuation(&mut op, &mut next);
        (found, sim.failure, sim.op_retries, sim.iterations)
    }

    fn dc(v: f64) -> Waveform {
        Waveform {
            high: v,
            ..Waveform::default()
        }
    }

    fn whole_settings() -> Settings {
        Settings {
            stop: 2e-5,
            max_step: 5e-8,
            adaptive: true,
            operating_point: true,
            lte_method: LteMethod::Predictor,
            newton_max: 10,
            newton_cut: 8.0,
            predict_guess: true,
            compiled: true,
            threads: 1,
            ..Settings::default()
        }
    }

    /// Bits of every row and the counters, and whether whole steps were compiled.
    fn rows_of(c: &Circuit, cfg: &Settings, whole: bool) -> (Vec<u64>, [u32; 2], Option<bool>) {
        let Ok(compiled) = build(c, cfg, None) else {
            panic!("not compiled");
        };
        let sim = Sim::with(compiled, whole);
        let steps = sim.whole.as_ref().map(|w| w.steps());
        let mut bits = vec![];
        let mut sink = |row: &[f64], _: Counts| {
            bits.extend(row.iter().map(|v| v.to_bits()));
            false
        };
        let mut rows = Rows {
            sink: &mut sink,
            row: vec![],
            done: false,
        };
        let mut result = SimResult::default();
        assert!(sim.run(&mut result, &mut rows).is_ok());
        let counters = [result.newton_iterations, result.rejected];
        (bits, counters, steps)
    }

    fn pulse() -> Waveform {
        Waveform {
            high: 5.0,
            pulse: true,
            delay: 1e-7,
            rise: 1e-8,
            fall: 2e-8,
            on: 2e-6,
            period: 5e-6,
            ..Waveform::default()
        }
    }

    /// RLC ladder with a coupled pair and floating capacitors; `n` sections.
    fn ladder(n: usize) -> Circuit {
        let mut c = Circuit::new();
        c.voltage("n0", "0", pulse(), "i(v1)").expect("source");
        for k in 0..n {
            let (a, m, b) = (format!("n{k}"), format!("m{k}"), format!("n{}", k + 1));
            c.resistor(&a, &m, 47.0 + k as f64).expect("r");
            c.inductor(&m, &b, 1e-6 * (1.0 + k as f64), "").expect("l");
            c.capacitor(&b, "0", 1e-9 / (1.0 + k as f64)).expect("c");
            c.capacitor("0", &m, 3e-11).expect("c to ground");
            c.capacitor(&a, &b, 1e-11).expect("floating c");
        }
        let last = format!("n{n}");
        c.current("0", &last, 1e-3).expect("i");
        let (w1, w2) = (("0", 2e-6), ("t", 3e-6));
        let winding = |b, a, henries| crate::sim::circuit::Winding {
            a,
            b,
            henries,
            probe: "",
        };
        c.coupled_inductors(winding(w1.0, &last, w1.1), winding("0", w2.0, w2.1), 0.7)
            .expect("pair");
        c.resistor("t", "0", 220.0).expect("load");
        c
    }

    fn native() -> bool {
        cfg!(all(
            target_arch = "x86_64",
            any(windows, target_os = "linux")
        ))
    }

    #[test]
    fn whole_linear_steps_give_the_same_bits() {
        for n in 1..=4 {
            let (c, cfg) = (ladder(n), whole_settings());
            let (usual, coded) = (rows_of(&c, &cfg, false), rows_of(&c, &cfg, true));
            assert_eq!(usual.2, None);
            assert_eq!(coded.2, native().then_some(true));
            assert!(usual.0.len() > 1000, "{}", usual.0.len());
            assert!(usual.0 == coded.0, "{n} sections: other bits");
            assert_eq!(usual.1, coded.1);
        }
    }

    #[test]
    fn coded_loops_around_newton_give_the_same_bits() {
        let mut c = ladder(3);
        let d = DiodeParams {
            cjo: 1e-11,
            ..DiodeParams::default()
        };
        c.diode_model("n2", "k", &d).expect("diode");
        c.resistor("k", "0", 330.0).expect("load");
        c.capacitor("k", "0", 1e-9).expect("smoothing");
        let cfg = whole_settings();
        let (usual, coded) = (rows_of(&c, &cfg, false), rows_of(&c, &cfg, true));
        assert_eq!(coded.2, native().then_some(false));
        assert!(usual.0 == coded.0, "other bits");
        assert_eq!(usual.1, coded.1);
    }

    /// The coded check refuses exactly the solutions the loop refuses.
    #[test]
    fn coded_residual_refuses_a_wrong_solution() {
        let (c, cfg) = (ladder(3), whole_settings());
        let Ok(compiled) = build(&c, &cfg, None) else {
            panic!("not compiled");
        };
        let mut sim = Sim::with(compiled, true);
        let mut s = sim.first_state();
        let mut next = s.clone();
        assert!(sim.step(&s, 1e-8, &mut next, false));
        std::mem::swap(&mut s, &mut next);
        assert!(sim.step(&s, 1e-8, &mut next, false));
        let Some(mut whole) = sim.whole.take() else {
            assert!(!native());
            return;
        };
        let good = sim.c.memory.clone();
        let mut both = |m: &mut Vec<f64>| {
            let holds = residual_holds(&sim.c.check, 0..sim.c.n, m);
            assert_eq!(whole.holds(m), holds);
            holds
        };
        assert!(both(&mut good.clone()));
        let (x, n) = (sim.c.check.x, sim.c.n);
        for k in x..x + n {
            let mut with = |v: f64| {
                let mut m = good.clone();
                m[k] = v;
                both(&mut m)
            };
            assert!(!with(f64::NAN));
            assert!(!with(good[k] + 1.0));
            // Not always refused by the loop: here only the same answer counts.
            for v in [f64::INFINITY, good[k] * (1.0 + 1e-9), good[k] + 1e-9] {
                with(v);
            }
        }
        // A coefficient that makes the matrix count as singular.
        for g in [1e20, f64::NAN, -1e21] {
            let mut m = good.clone();
            m[sim.c.caps[0].g] = g;
            assert!(!both(&mut m));
        }
    }

    /// Solved step of [`ladder`], with the coded loops.
    fn solved<'a>(c: &'a Circuit, cfg: &'a Settings) -> Sim<'a> {
        let Ok(compiled) = build(c, cfg, None) else {
            panic!("not compiled");
        };
        let mut sim = Sim::with(compiled, true);
        let s = sim.first_state();
        let mut next = s.clone();
        assert!(sim.step(&s, 1e-8, &mut next, false));
        sim
    }

    /// LoHuWiKa#364: `inf <= 1e-9 * inf` accepted a solution with an infinite value.
    #[test]
    fn t364_an_infinite_solution_does_not_hold() {
        let (c, cfg) = (ladder(3), whole_settings());
        let mut sim = solved(&c, &cfg);
        assert!(residual_holds(&sim.c.check, 0..sim.c.n, &sim.c.memory));
        let (x, n) = (sim.c.check.x, sim.c.n);
        for k in x..x + n {
            for v in [f64::INFINITY, f64::NEG_INFINITY] {
                let mut m = sim.c.memory.clone();
                m[k] = v;
                assert!(!residual_holds(&sim.c.check, 0..n, &m), "unknown {}", k - x);
                if let Some(whole) = &mut sim.whole {
                    assert!(!whole.holds(&mut m), "coded, unknown {}", k - x);
                }
            }
        }
    }

    /// LoHuWiKa#364 R2: every part of the coded check gives the answer of the loop for its rows.
    #[test]
    fn t364_parts_of_the_check_answer_as_the_loop() {
        let (c, cfg) = (ladder(3), whole_settings());
        let sim = solved(&c, &cfg);
        let Some(whole) = &sim.whole else {
            assert!(!native());
            return;
        };
        let (x, n) = (sim.c.check.x, sim.c.n);
        let parts = [0..2, 2..2, 2..n - 1, n - 1..n];
        let coded = whole
            .residuals(&sim.c, parts.iter().cloned())
            .expect("routines");
        let mut answers = [0; 2];
        for k in x..x + n {
            for v in [
                sim.c.memory[k],
                f64::NAN,
                f64::INFINITY,
                sim.c.memory[k] + 1.0,
            ] {
                let mut m = sim.c.memory.clone();
                m[k] = v;
                for rows in &parts {
                    let holds = residual_holds(&sim.c.check, rows.clone(), &m);
                    // SAFETY: `m` is not written.
                    let got = unsafe { coded.hold(rows, m.as_mut_ptr(), m.len()) };
                    assert_eq!(got, Some(holds), "unknown {}, {v}, {rows:?}", k - x);
                    answers[usize::from(holds)] += 1;
                }
            }
        }
        assert!(answers[0] > n && answers[1] > n, "{answers:?}");
        let mut m = sim.c.memory.clone();
        // SAFETY: as above.
        let other = unsafe { coded.hold(&(0..n), m.as_mut_ptr(), m.len()) };
        assert_eq!(other, None, "no routine for other rows");
    }

    /// LoHuWiKa#364 R2: several cores give the same bits with the coded loops, for a linear
    /// circuit and one with diodes.
    #[test]
    fn t364_coded_loops_on_two_cores_give_the_same_bits() {
        let mut diodes = ladder(60);
        for k in 1..60 {
            let d = DiodeParams {
                cjo: 1e-11,
                ..DiodeParams::default()
            };
            (diodes.diode_model(&format!("n{k}"), &format!("d{k}"), &d)).expect("diode");
            (diodes.resistor(&format!("d{k}"), "0", 1e4)).expect("load");
        }
        for (c, stop) in [(ladder(400), 1e-6), (diodes, 2e-6)] {
            let run = |threads: usize, coded: bool| {
                let cfg = Settings {
                    stop,
                    threads,
                    ..whole_settings()
                };
                let Ok(compiled) = build(&c, &cfg, None) else {
                    panic!("not compiled");
                };
                let team = compiled.team.is_some();
                let mut bits: Vec<u64> = vec![];
                let mut sink = |row: &[f64], _: Counts| {
                    bits.extend(row.iter().map(|v| v.to_bits()));
                    false
                };
                let mut rows = Rows {
                    sink: &mut sink,
                    row: vec![],
                    done: false,
                };
                let mut result = SimResult::default();
                assert!(run_with(compiled, &mut result, &mut rows, coded).is_ok());
                (bits, team)
            };
            let usual = run(1, false);
            assert!(usual.0.len() > 1000 && !usual.1);
            assert!(run(1, true).0 == usual.0, "one core: other bits");
            let several = std::thread::available_parallelism().map_or(1, |k| k.get()) > 1;
            for coded in [false, true] {
                let team = run(2, coded);
                assert_eq!(team.1, several && native());
                assert!(team.0 == usual.0, "two cores, coded {coded}: other bits");
            }
        }
    }

    /// LoHuWiKa#364 R4: Gear and fixed steps through the coded loops, linear and with a diode.
    #[test]
    fn t364_gear_and_fixed_steps_give_the_same_bits_coded() {
        let mut nonlinear = ladder(2);
        let d = DiodeParams {
            cjo: 1e-11,
            ..DiodeParams::default()
        };
        nonlinear.diode_model("n2", "0", &d).expect("diode");
        for c in [ladder(2), nonlinear] {
            for (method, adaptive) in [
                (Method::BDF2, true),
                (Method::BDF2, false),
                (Method::Trapezoid, false),
            ] {
                let cfg = Settings {
                    method,
                    adaptive,
                    ..whole_settings()
                };
                let (usual, coded) = (rows_of(&c, &cfg, false), rows_of(&c, &cfg, true));
                assert_eq!((usual.2, coded.2.is_some()), (None, native()));
                assert!(usual.0.len() > 1000);
                assert!(usual.0 == coded.0, "{method:?} {adaptive}: other bits");
                assert_eq!(usual.1, coded.1);
            }
        }
    }

    /// LoHuWiKa#364 R2: a run with the plan of an earlier one has the program of the whole step.
    #[test]
    fn t364_a_shared_plan_keeps_the_whole_step() {
        let plans = std::sync::Arc::new(crate::sim::circuit::Plans::default());
        let cfg = Settings {
            plans: Some(plans.clone()),
            ..whole_settings()
        };
        let c = ladder(2);
        let (first, second) = (rows_of(&c, &cfg, true), rows_of(&c, &cfg, true));
        assert_eq!(plans.made(), 1);
        assert_eq!((first.2, second.2), (native().then_some(true), first.2));
        assert!(first.0 == second.0);
    }

    #[test]
    fn circuits_the_coded_step_does_not_know_keep_the_loops() {
        let mut c = Circuit::new();
        c.voltage("in", "0", pulse(), "").expect("source");
        c.resistor("in", "a", 10.0).expect("r");
        c.inductor("a", "0", 1e-5, "i(l)").expect("l");
        let points = [(0.0, 1e-5), (0.1, 9e-6), (0.5, 4e-6)];
        let curve = crate::magnetics::InductorCurve::new("L1", &points).expect("curve");
        c.saturate(2, curve).expect("saturating");
        let cfg = whole_settings();
        let (usual, coded) = (rows_of(&c, &cfg, false), rows_of(&c, &cfg, true));
        assert_eq!(coded.2, None);
        assert!(usual.0 == coded.0);
    }

    #[test]
    #[should_panic(expected = "vector of a routine too short")]
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    fn coded_step_refuses_a_short_vector() {
        let (c, cfg) = (ladder(1), whole_settings());
        let Ok(compiled) = build(&c, &cfg, None) else {
            panic!("not compiled");
        };
        let mut sim = Sim::with(compiled, true);
        if let Some(whole) = &mut sim.whole {
            whole.holds(&mut [1.0; 3]);
        }
    }

    /// LoHuWiKa#205 C1: an inverting stage with gain 1e7 and a limit does not converge in the
    /// first operating point step; the step is tried again shorter.
    #[test]
    fn a_newton_failure_retries_with_a_shorter_step() {
        let mut c = Circuit::new();
        c.voltage("in", "0", dc(1.0), "").expect("source");
        c.resistor("in", "m", 1e3).expect("r1");
        c.resistor("m", "out", 1e4).expect("r2");
        c.resistor("out", "0", 1e3).expect("load");
        let limit = |v: &[f64]| 10.0 * lohuwika_math::tanh(-1e6 * v[0]);
        c.behavioural_voltage("out", "0", &["m"], Box::new(limit), None)
            .expect("amplifier");
        c.diode_model("out", "0", &DiodeParams::default())
            .expect("diode");
        let (_, failure, retries, _) = continued(c);
        assert_eq!(failure, Failure::Newton);
        assert!(retries > 0, "{retries}");
    }

    /// LoHuWiKa#205 C2: a step that is singular also with pivoting (`v(a) = v(a)`) is not
    /// tried again: the continuation stops at once, as in the general solver.
    #[test]
    fn a_singular_step_is_not_retried() {
        let mut c = Circuit::new();
        c.voltage("in", "0", dc(1.0), "").expect("source");
        c.resistor("in", "a", 1e3).expect("resistor");
        c.behavioural_voltage("a", "0", &["a"], Box::new(|v: &[f64]| v[0]), None)
            .expect("source of itself");
        c.diode_model("a", "0", &DiodeParams::default())
            .expect("diode");
        let (found, failure, retries, iterations) = continued(c);
        assert!(!found);
        assert_eq!(failure, Failure::Singular);
        assert_eq!((retries, iterations), (0, 1));
    }

    /// Every edge is found from any step sequence that lands on the events, also when the sum
    /// of the steps ends just before a period.
    #[test]
    fn kept_events_equal_the_asked_ones() {
        let wave = Waveform {
            high: 1.0,
            pulse: true,
            delay: 2e-7,
            rise: 1e-9,
            fall: 2e-9,
            on: 3e-7,
            period: 1e-6,
            ..Waveform::default()
        };
        for offset in [0.0, -5e-14, 5e-14, -2e-13] {
            let (mut t, mut event) = (0.0, NextEvent::default());
            let (mut steps, mut edges) = (0, 0);
            while t < 2e-5 {
                let want = wave.next_event(t);
                assert_eq!(event.after(&wave, t), want, "t = {t}");
                if want - t <= 1.7e-8 {
                    t = want + offset;
                    edges += 1;
                    // Continue behind the event, as the steps after a restart.
                    assert_eq!(event.after(&wave, t), wave.next_event(t));
                    t = want + 1e-12;
                } else {
                    t += 1.7e-8;
                }
                steps += 1;
            }
            assert!(steps > 1000 && edges > 75, "{steps} {edges}");
        }
    }
}
