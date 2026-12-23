// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Periodic steady state by shooting (LoHuWiKa#030): Newton on `x - Phi(x) = 0`, where `Phi(x)`
//! is the state one period after a start in the state `x`. `docs/api/shooting.md`.
//!
//! The state: node voltages with a capacitance and inductor currents. Switches and gate drivers
//! have no derivative; they start as they ended the period before and must end as they started.
//! Everything else follows from these. Parts with another memory are refused.
//!
//! The step control answers a tiny change of the start with other time steps, so `Phi` jumps by
//! about the local error. Differences of `Phi` therefore use the same [`Grid`] of time steps.
//!
//! The periods that share a grid run on several threads (LoHuWiKa#200): [`Pool`].

pub(in crate::sim::circuit) mod auto;

use std::cell::RefCell;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use super::{
    branch_unknowns, invalid, record, smax, smin, Circuit, Controls, Counts, Device, Error, Kind,
    Result, Rows, Run, RunState, Settings, SimResult, State, Term, NO_OPERATING_POINT,
};

pub use auto::{FoundPeriod, ShootStart};

/// Shooting of [`Circuit::shoot`] and [`Settings::shoot`].
#[derive(Debug, Clone, PartialEq)]
pub struct ShootSettings {
    /// Period in s. Every source must repeat with it from t = 0.
    pub period: f64,
    /// Most Newton iterations, at least 1.
    pub max_iterations: usize,
    /// Largest `|x - Phi(x)|` relative to `|x|`, above 0. [`Settings::abs_tol`] is added.
    pub rel_tol: f64,
    /// State to look from, of [`Circuit::find_period`] (LoHuWiKa#173); `None`: the start of the
    /// run. The solution must then have the pattern found there.
    pub start: Option<ShootStart>,
}

impl ShootSettings {
    /// Default limits: 20 iterations, tolerance 1e-6.
    #[must_use]
    pub fn new(period: f64) -> Self {
        Self {
            period,
            max_iterations: 20,
            rel_tol: 1e-6,
            start: None,
        }
    }
}

/// Periodic steady state found by [`Circuit::shoot`].
#[derive(Debug, Clone, PartialEq)]
pub struct ShootResult {
    /// Period in s.
    pub period: f64,
    /// Names of the states: `v(<node>)`, `i(<element>)`.
    pub states: Vec<String>,
    /// State at t = 0 and after every period, in V and A.
    pub x0: Vec<f64>,
    /// State-transition matrix over one period at `x0`: `phi[i][j]` is the change of state `i`
    /// at the end per change of state `j` at the start.
    pub phi: Vec<Vec<f64>>,
    /// Largest `|x0 - Phi(x0)| / (abstol + rel_tol * |x0|)`, at most 1.
    pub residual: f64,
    /// Newton iterations.
    pub iterations: usize,
}

/// Builds the circuit of a run again, once for each further thread of a shooting
/// (LoHuWiKa#200, [`Settings::copies`]): a circuit cannot be shared between threads.
///
/// ```
/// use lohuwika_core::sim::circuit::{Circuit, CircuitCopies, Settings, ShootSettings, Waveform};
/// fn low_pass() -> Circuit {
///     let mut c = Circuit::new();
///     let sine = Waveform { sine: true, high: 1.0, freq: 1e4, ..Waveform::default() };
///     c.voltage("in", "0", sine, "").unwrap();
///     c.resistor("in", "out", 1e3).unwrap();
///     c.capacitor("out", "0", 1e-6).unwrap();
///     c
/// }
/// let one = Settings { stop: 1e-3, max_step: 1e-6, threads: 1, ..Settings::default() };
/// let two = Settings {
///     threads: 2,
///     copies: Some(CircuitCopies::new(|| Some(low_pass()))),
///     ..one.clone()
/// };
/// let shoot = ShootSettings::new(1e-4);
/// let found = low_pass().shoot(&two, &shoot).unwrap();
/// assert_eq!(found, low_pass().shoot(&one, &shoot).unwrap());
/// ```
#[derive(Clone)]
pub struct CircuitCopies(Arc<dyn Fn() -> Option<Circuit> + Send + Sync>);

impl CircuitCopies {
    /// `build` must give the circuit of the run, or `None`: then that thread does no work. A
    /// circuit with another [`Circuit::describe_json`] is not used.
    pub fn new(build: impl Fn() -> Option<Circuit> + Send + Sync + 'static) -> Self {
        Self(Arc::new(build))
    }
}

impl fmt::Debug for CircuitCopies {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CircuitCopies")
    }
}

/// Copies never change a result: settings that differ only here are equal.
impl PartialEq for CircuitCopies {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// Smallest pivot of `1 - Phi`, in units of the largest entry of the row. A state that needs
/// more periods than its inverse to settle counts as one that never settles: the difference
/// quotients are not more exact than that.
const SINGULAR: f64 = 1e-6;
/// Accuracy of a time step with given times, in units of the one of a run: `Phi` has to be
/// smooth far below the tolerance of the shooting.
const EXACT: f64 = 0.01;
/// Newton goes on with the old matrix while an iteration makes the residual this much smaller.
const GOOD: f64 = 0.1;
/// Tries of a Newton step, each half as long as the one before.
const TRIES: i32 = 4;
/// Newton steps up to this size, in units of the accuracy of a run, keep the time steps.
const NEAR: f64 = 100.0;
/// Change of a state for the difference quotient, relative to its size: small against the thermal
/// voltage of a junction, large against the errors of `Phi`.
const CHANGE: f64 = 1e-3;
/// Smallest size of a voltage and of a current for it, in V and A.
const SMALLEST: [f64; 2] = [1.0, 1e-3];
/// First step of a period in units of the largest step: it is of first order.
const FIRST_STEP: f64 = 0.01;
/// Fewest steps per period.
const STEPS: f64 = 50.0;
/// Two times closer than this share of the period are the same time of a source.
const SLACK: f64 = 1e-6;
/// Time points per period at which sources are compared, and the most of one source.
const POINTS: usize = 97;
const MOST_POINTS: usize = 200_000;

fn no_convergence<T>(iterations: usize, residual: f64) -> Result<T> {
    Err(Error::Solver(format!(
        "E0360: shooting: no convergence after {iterations} iterations, residual {residual:.3e}"
    )))
}

fn singular<T>() -> Result<T> {
    Err(Error::Solver(
        "E0363: shooting: circuit has no periodic solution near the start (period map singular)"
            .into(),
    ))
}

/// Error of the engine inside of a period.
fn in_period(e: Error) -> Error {
    match e {
        Error::Solver(m) => Error::Solver(format!("shooting: {m}")),
        Error::InvalidArgument(m) => Error::InvalidArgument(format!("shooting: {m}")),
    }
}

/// `E0365` when `c` has a part whose memory is no state here.
fn check_memory(c: &Circuit) -> Result<()> {
    let delayed = c.devices.iter().find(|d| d.delay.is_some());
    let part = if let Some(m) = c.machines.first() {
        format!("state machine '{}'", m.name())
    } else if let Some(m) = c.monitors.first() {
        format!("power monitor '{}'", m.name)
    } else if let Some(d) = delayed {
        format!("delayed source {}", between(c, d))
    } else {
        return Ok(());
    };
    invalid(format!(
        "E0365: shooting: {part} has a memory that shooting cannot set"
    ))
}

/// Place of a source without a name in the messages.
fn between(c: &Circuit, d: &Device) -> String {
    format!("between '{}' and '{}'", c.names[d.a], c.names[d.b])
}

/// Unknowns that are states: nodes with a capacitance that no voltage source fixes, inductor
/// currents. Ascending.
fn states(c: &Circuit) -> Vec<usize> {
    let mut fixed = vec![false; c.names.len()];
    fixed[0] = true;
    loop {
        let mut more = false;
        for d in c.devices.iter().filter(|d| d.kind() == Kind::V) {
            if fixed[d.a] != fixed[d.b] {
                (fixed[d.a], fixed[d.b], more) = (true, true, true);
            }
        }
        if !more {
            break;
        }
    }
    let branch = branch_unknowns(c);
    let capacitors = c.devices.iter().filter(|d| d.kind() == Kind::C);
    let junctions = c.junctions.iter().filter(|j| j.cj0 > 0.0 || j.tt > 0.0);
    let mut list: Vec<usize> = capacitors
        .map(|d| (d.a, d.b))
        .chain(junctions.map(|j| (j.a, j.b)))
        .flat_map(|(a, b)| [a, b])
        .filter(|&k| !fixed[k])
        .map(|k| k - 1)
        .collect();
    let inductors = c.devices.iter().zip(&branch);
    list.extend(inductors.filter(|(d, _)| d.kind() == Kind::L).map(|p| *p.1));
    list.sort_unstable();
    list.dedup();
    list
}

/// Name of unknown `k`.
fn name(c: &Circuit, branch: &[usize], k: usize) -> String {
    if let Some(node) = c.names.get(k + 1) {
        return format!("v({node})");
    }
    let device = branch.iter().position(|&b| b == k).map(|p| &c.devices[p]);
    match device {
        Some(d) if !d.probe.is_empty() => d.probe.clone(),
        Some(d) => format!("i({}, {})", c.names[d.a], c.names[d.b]),
        None => format!("x{k}"),
    }
}

/// Time points of a period, relative to its start.
type Grid = Vec<f64>;

/// Periods with one grid: number 0 from `start`, then one per state from a start with this state
/// moved, last the second period from `start`.
struct Look {
    start: State,
    grid: Grid,
}

/// One period of a [`Look`].
#[derive(Clone)]
struct Reached {
    end: State,
    /// How far the state was moved.
    change: f64,
    /// Largest size of each state.
    peak: Vec<f64>,
}

/// A period of the open [`Look`].
enum Slot {
    /// Waits for the change of its state.
    Closed,
    Open,
    Taken,
    Done(Box<Result<Reached>>),
}

struct Board {
    look: Option<Arc<Look>>,
    slots: Vec<Slot>,
    /// Change per state: a guess until [`Pool::moves`] sets it.
    units: Vec<f64>,
}

impl Board {
    /// Take an open period, but not number 0.
    fn take(&mut self) -> Option<usize> {
        let slots = self.slots.iter_mut().enumerate().skip(1);
        let (k, slot) = slots.into_iter().find(|(_, s)| matches!(s, Slot::Open))?;
        *slot = Slot::Taken;
        Some(k)
    }

    /// The change of the state that period `k` moves; 0 for a period that moves none.
    fn unit(&self, k: usize) -> f64 {
        let unit = k.checked_sub(1).and_then(|j| self.units.get(j));
        unit.copied().unwrap_or(0.0)
    }
}

/// The periods of a [`Look`], shared by the threads. The main thread asks for them in a fixed
/// order and runs what nobody has taken yet; helpers run periods it may ask for. Each period
/// starts from the same captured run, so its bits do not depend on the thread.
struct Pool {
    board: Mutex<Board>,
    /// A period was opened or finished.
    news: Condvar,
    /// Number of the open look: a helper gives up the period of an older one.
    number: AtomicU64,
}

/// [`Pool::number`] at the end.
const CLOSED: u64 = u64::MAX;

impl Pool {
    fn new() -> Self {
        Self {
            board: Mutex::new(Board {
                look: None,
                slots: Vec::new(),
                units: Vec::new(),
            }),
            news: Condvar::new(),
            number: AtomicU64::new(0),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Board> {
        self.board.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'p>(&self, board: MutexGuard<'p, Board>) -> MutexGuard<'p, Board> {
        let board = self.news.wait(board);
        board.unwrap_or_else(PoisonError::into_inner)
    }

    /// Offer the periods of `look`. `guess`: the change of each state, if it is known already.
    fn open(&self, look: Look, guess: &[Option<f64>]) {
        let mut board = self.lock();
        let moved = guess.iter().map(|g| match g {
            Some(_) => Slot::Open,
            None => Slot::Closed,
        });
        let ends = [Slot::Open, Slot::Open].into_iter();
        let mut slots: Vec<Slot> = ends.chain(moved).collect();
        // The second period from the start is the last one.
        slots[1..].rotate_left(1);
        board.slots = slots;
        board.units = guess.iter().map(|g| g.unwrap_or(0.0)).collect();
        board.look = Some(Arc::new(look));
        self.number.fetch_add(1, Ordering::Relaxed);
        self.news.notify_all();
    }

    /// The change of each state is `units`: open the periods that waited for it, and again those
    /// that had another one.
    fn moves(&self, units: &[f64]) {
        let mut board = self.lock();
        let Board {
            slots, units: old, ..
        } = &mut *board;
        for ((slot, old), &unit) in slots[1..].iter_mut().zip(old).zip(units) {
            if old.to_bits() != unit.to_bits() {
                (*slot, *old) = (Slot::Open, unit);
            }
        }
        self.news.notify_all();
    }

    /// Run period `k`, which the caller has taken, and tell the others.
    fn run(&self, shooter: &mut Shooter<'_>, look: &Look, number: u64, (k, unit): (usize, f64)) {
        let mut claim = Claim {
            pool: self,
            number,
            k,
            unit,
            slot: Slot::Open,
        };
        claim.slot = Slot::Done(Box::new(shooter.look(look, k, unit)));
    }

    /// Period `k` of the open look, once. Runs others while a helper is still at it.
    fn get(&self, shooter: &mut Shooter<'_>, k: usize) -> Result<Reached> {
        let mut board = self.lock();
        loop {
            let slot = std::mem::replace(&mut board.slots[k], Slot::Taken);
            let next = match slot {
                Slot::Done(reached) => return *reached,
                Slot::Open => Some(k),
                Slot::Taken | Slot::Closed => board.take(),
            };
            let look = board.look.clone();
            board = if let (Some(next), Some(look)) = (next, look) {
                let next = (next, board.unit(next));
                drop(board);
                self.run(shooter, &look, self.number.load(Ordering::Relaxed), next);
                self.lock()
            } else {
                self.wait(board)
            };
        }
    }

    /// Run open periods until the pool closes. Period 0 is left to the main thread, which asks
    /// for it first.
    fn help<'a>(&'a self, shooter: &mut Shooter<'a>) {
        let mut board = self.lock();
        loop {
            // Changes under the lock only.
            let number = self.number.load(Ordering::Relaxed);
            if number == CLOSED {
                return;
            }
            let look = board.look.clone();
            board = if let (Some(k), Some(look)) = (board.take(), look) {
                let k = (k, board.unit(k));
                drop(board);
                shooter.current = Some((&self.number, number));
                self.run(shooter, &look, number, k);
                self.lock()
            } else {
                self.wait(board)
            };
        }
    }
}

/// A period that a thread runs. Dropped by a panic it is open again.
struct Claim<'p> {
    pool: &'p Pool,
    number: u64,
    k: usize,
    unit: f64,
    slot: Slot,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        let mut board = self.pool.lock();
        // Else nobody reads it: another look, or the state is moved by another amount.
        let same = board.unit(self.k).to_bits() == self.unit.to_bits();
        if same && self.pool.number.load(Ordering::Relaxed) == self.number {
            board.slots[self.k] = std::mem::replace(&mut self.slot, Slot::Taken);
            self.pool.news.notify_all();
        }
    }
}

/// Ends the helpers, also when the main thread panics.
struct Close<'p>(&'p Pool);

impl Drop for Close<'_> {
    fn drop(&mut self) {
        let _board = self.0.lock();
        self.0.number.store(CLOSED, Ordering::Relaxed);
        self.0.news.notify_all();
    }
}

/// A run used for single periods.
struct Shooter<'a> {
    run: Run<'a>,
    /// The run right after its start.
    clean: RunState,
    /// Settings that find the time steps, and those that take given ones.
    cfg: [&'a Settings; 2],
    /// Times of the samples.
    times: &'a RefCell<Grid>,
    /// Largest size of each state in the last period.
    peak: Vec<f64>,
    states: Vec<usize>,
    /// Time at which period number 0 starts.
    origin: f64,
    period: f64,
    rel_tol: f64,
    /// Of a helper: number of the open look, and the one it works for.
    current: Option<(&'a AtomicU64, u64)>,
}

impl<'a> Shooter<'a> {
    /// `cfg`: from [`period_settings`], with `stop` at the end of the second period. `sink`
    /// puts the times of the samples into `times`.
    fn new(
        c: &'a Circuit,
        cfg: [&'a Settings; 2],
        shoot: &ShootSettings,
        times: &'a RefCell<Grid>,
        sink: &'a mut dyn FnMut(&[f64], Counts) -> bool,
    ) -> Result<Self> {
        let mut run = Run::start(c, cfg[0])?;
        run.rows = Some(Rows {
            sink,
            row: Vec::new(),
            done: false,
        });
        Ok(Self {
            clean: run.capture(),
            peak: Vec::new(),
            run,
            cfg,
            times,
            states: states(c),
            origin: 0.0,
            period: shoot.period,
            rel_tol: shoot.rel_tol,
            current: None,
        })
    }

    /// The state at the end of period number `number`, from 0 on, that starts in `at`. `grid`:
    /// take its time steps, except where a switch or a failed step needs others.
    fn period(&mut self, at: &State, number: u8, grid: Option<&Grid>) -> Result<State> {
        let start = self.origin + f64::from(number) * self.period;
        let end = start + self.period;
        let run = &mut self.run;
        run.apply(&self.clean);
        // Left over when the period before failed.
        run.engine.fresh = false;
        begin(run, at, start);
        if end < run.settings().stop {
            run.add_stop(end);
        }
        let cfg = self.cfg[usize::from(grid.is_some())];
        // Fixed steps are the same in every period anyway.
        let own = grid.is_none();
        let grid = grid.filter(|_| cfg.adaptive);
        (run.cfg, run.engine.cfg) = (cfg, cfg);
        self.times.borrow_mut().clear();
        let mut peak: Vec<f64> = self.states.iter().map(|&k| at.x[k].abs()).collect();
        let mut note = |s: &State| {
            for (p, &k) in peak.iter_mut().zip(&self.states) {
                *p = smax(*p, s.x[k].abs());
            }
        };
        for t in grid.into_iter().flatten() {
            if let Some((open, own)) = self.current {
                if open.load(Ordering::Relaxed) != own {
                    // Nobody reads this result.
                    return Err(Error::Solver("shooting: not needed any more".into()));
                }
            }
            let step = start + t - run.state.t;
            if step <= 1e-12 * self.period {
                continue;
            }
            // A little longer: a step up to an event has to count as one. The time loop takes a
            // tenth after a restart.
            let short = run.state.restart && run.state.steps > 0;
            run.h = step * (1.0 + 1e-9) * if short { 10.0 } else { 1.0 };
            steps(run, smin(start + t, end), |_| ())?;
            note(&run.state);
        }
        // Given steps: only at their ends, so that an event in between does not count.
        steps(run, end, |s| {
            if own {
                note(s);
            }
        })?;
        note(&run.state);
        self.peak = peak;
        for t in self.times.borrow_mut().iter_mut() {
            *t -= start;
        }
        let mut reached = run.state.clone();
        for t in &mut reached.pending {
            *t -= end;
        }
        Ok(reached)
    }

    /// Period `k` of `look`; `unit`: how far to move its state.
    fn look(&mut self, look: &Look, k: usize, unit: f64) -> Result<Reached> {
        let (end, change) = match k.checked_sub(1) {
            None => (self.period(&look.start, 0, Some(&look.grid))?, 0.0),
            Some(j) if j < self.states.len() => {
                let x = self.values(&look.start);
                let mut to = |change: f64| {
                    let mut moved = x.clone();
                    moved[j] += change;
                    let start = self.state(&look.start, &moved);
                    Ok((self.period(&start, 0, Some(&look.grid))?, change))
                };
                match to(unit) {
                    // The other side, for a state at the edge of what the circuit allows.
                    Err(Error::Solver(_)) => to(-unit),
                    other => other,
                }?
            }
            Some(_) => (self.period(&look.start, 1, Some(&look.grid))?, 0.0),
        };
        Ok(Reached {
            end,
            change,
            peak: self.peak.clone(),
        })
    }

    /// Period 0 from `start` with time steps of its own.
    fn free(&mut self, pool: &Pool, start: State) -> Result<Point> {
        self.period(&start, 0, None)?;
        let grid = self.times.borrow().clone();
        let peak = self.peak.clone();
        self.on(pool, start, grid, &peak)
    }

    /// Period 0 from `start` with the time steps of `grid`; the open look of `pool` is then the
    /// one of this point. `near`: size of each state in a period close to it.
    fn on(&mut self, pool: &Pool, start: State, grid: Grid, near: &[f64]) -> Result<Point> {
        let nodes = self.run.nodes;
        let kinds = self.states.iter().map(|&k| usize::from(k >= nodes));
        let least: Vec<f64> = kinds.map(|kind| SMALLEST[kind]).collect();
        // The change follows from the size in the period with the given steps, to the last bit:
        // `Phi` and with it the solution depend on it. Only the one of a small state is known
        // before.
        let sizes = near.iter().zip(&least);
        let guess = sizes.map(|(&p, &l)| (p <= l).then_some(CHANGE * l));
        let look = Look {
            start: start.clone(),
            grid: grid.clone(),
        };
        pool.open(look, &guess.collect::<Vec<_>>());
        let Reached { end, peak, .. } = pool.get(self, 0)?;
        let sizes = peak.iter().zip(&least);
        let units: Vec<f64> = sizes.map(|(&p, &l)| CHANGE * smax(p, l)).collect();
        pool.moves(&units);
        Ok(Point {
            start,
            end,
            grid,
            units,
            peak,
        })
    }

    /// `at` with the states `x`; the other unknowns are the ones of `last`, the end of a
    /// period close to it.
    fn state(&self, last: &State, x: &[f64]) -> State {
        let mut s = last.clone();
        for (&k, &v) in self.states.iter().zip(x) {
            s.x[k] = v;
        }
        s
    }

    fn values(&self, s: &State) -> Vec<f64> {
        self.states.iter().map(|&k| s.x[k]).collect()
    }

    /// Largest of `change` in units of `abstol + rel_tol * |x|`.
    fn largest(&self, change: &[f64], x: &[f64], rel_tol: f64) -> f64 {
        let nodes = self.run.nodes;
        let cfg = self.cfg[0];
        let unit = |k: usize, x: f64| cfg.abs_of(k < nodes) + rel_tol * x.abs();
        let each = change.iter().zip(x).zip(&self.states);
        each.map(|((d, x), &k)| d.abs() / unit(k, *x))
            .fold(0.0, |a, b| {
                if b.is_nan() {
                    f64::INFINITY
                } else {
                    smax(a, b)
                }
            })
    }

    /// Residual of the period from `at` to `end`: infinite when a switch or gate driver ends in
    /// another state than it started.
    fn residual(&self, at: &State, end: &State, x: &[f64]) -> f64 {
        // Infinite without a scheduled change.
        let near = |(a, b): (&f64, &f64)| a == b || (a - b).abs() <= SLACK * self.period;
        let same = at.on == end.on
            && at.sensed == end.sensed
            && at.pending.iter().zip(&end.pending).all(near);
        if !same {
            return f64::INFINITY;
        }
        self.largest(&difference(&self.values(end), x), x, self.rel_tol)
    }

    /// The state-transition matrix at the start of `p`, the last point, by one period per state.
    fn transition(&mut self, pool: &Pool, p: &Point) -> Result<Matrix> {
        let y = self.values(&p.end);
        let n = y.len();
        let mut phi = vec![vec![0.0; n]; n];
        for j in 0..n {
            let reached = pool.get(self, 1 + j).map_err(in_period)?;
            let ends = self.values(&reached.end);
            for (row, (a, b)) in phi.iter_mut().zip(ends.iter().zip(&y)) {
                row[j] = (a - b) / reached.change;
            }
        }
        Ok(Matrix {
            phi,
            units: p.units.clone(),
        })
    }

    /// Newton from the start of the run to the periodic solution, and its ends.
    fn solve(&mut self, pool: &Pool, start: State, most: usize) -> Result<(ShootResult, Ends)> {
        let mut p = self.free(pool, start).map_err(in_period)?;
        let mut matrix: Option<Matrix> = None;
        let mut residual = f64::INFINITY;
        for iterations in 1..=most {
            let x = self.values(&p.start);
            let before = residual;
            residual = self.residual(&p.start, &p.end, &x);
            // The accepted solution gets its own matrix: it is part of the result.
            if residual <= 1.0 || residual > GOOD * before {
                matrix = None;
            }
            let m = match matrix.take() {
                Some(m) => m,
                None => self.transition(pool, &p)?,
            };
            let miss = difference(&self.values(&p.end), &x);
            let Some(step) = m.newton_step(&miss) else {
                return singular();
            };
            // A slow state moves little per period and still is far from its end: the way left
            // counts too, against the accuracy of the run.
            let way = self.way(&step, &x);
            if residual <= 1.0 && way <= 1.0 {
                let again = pool.get(self, 1 + x.len()).map_err(in_period)?.end;
                let second = self.residual(&p.start, &again, &x);
                // Against the accuracy of the run: an event that only the second period has gives
                // other time steps.
                let off = self.way(&difference(&self.values(&again), &x), &x);
                if off > 1.0 || second.is_infinite() {
                    return no_convergence(iterations, smax(second, off));
                }
                let row = self.state(&p.end, &x);
                let c = self.run.circuit();
                let names = self.states.iter().map(|&k| name(c, &self.run.branch, k));
                let found = ShootResult {
                    period: self.period,
                    states: names.collect(),
                    x0: x,
                    phi: m.phi,
                    residual,
                    iterations,
                };
                let start = p.start;
                return Ok((found, Ends { start, row }));
            }
            if residual <= 1.0 {
                residual = way;
            }
            if iterations < most {
                p = self.next(pool, p, &m, &step, way)?;
            }
            matrix = Some(m);
        }
        no_convergence(most, residual)
    }

    /// Size of a Newton step from `x`; 1: as large as the error a run may have.
    fn way(&self, step: &[f64], x: &[f64]) -> f64 {
        self.largest(step, x, self.cfg[0].rel_tol)
    }

    /// The point after the Newton step `step` of size `way` from `p`: the longest try after
    /// which the next step with the same matrix `m` is shorter. A long step that is no longer
    /// valid makes it longer. If none, the end of the period itself, which is what a long run
    /// would do.
    fn next(&mut self, pool: &Pool, p: Point, m: &Matrix, step: &[f64], way: f64) -> Result<Point> {
        let x = self.values(&p.start);
        let mut part = 1.0;
        for _ in 0..TRIES {
            let moved: Vec<f64> = x.iter().zip(step).map(|(x, d)| x + part * d).collect();
            let start = self.state(&p.end, &moved);
            // Close to the solution the time steps stay, so that the last digits converge.
            let ran = if part * way <= NEAR {
                self.on(pool, start, p.grid.clone(), &p.peak)
            } else {
                self.free(pool, start)
            };
            if let Ok(q) = ran {
                let miss = difference(&self.values(&q.end), &moved);
                let left = m.newton_step(&miss).map(|s| self.way(&s, &x));
                let done = self.residual(&q.start, &q.end, &moved) <= 1.0;
                if done || left.is_some_and(|l| l < (1.0 - 0.5 * part) * way) {
                    return Ok(q);
                }
            }
            part *= 0.5;
        }
        self.free(pool, p.end).map_err(in_period)
    }

    /// Sources that do not repeat with the period in the first two periods, and those that
    /// change later. `at`: a solution, for sources that depend on more than the time.
    fn sources(&self, at: &State, stop: f64) -> [Option<String>; 2] {
        let (c, engine) = (self.run.circuit(), &self.run.engine);
        let ctl = Controls {
            branch: &self.run.branch,
            drivers: &c.drivers,
            drives: &engine.drives,
            past: None,
            slots: &at.slots,
        };
        let mut found = [None, None];
        for d in &c.devices {
            let timed = d.terms.iter().any(|t| matches!(t, Term::Time));
            let value: Box<dyn Fn(f64) -> f64 + '_> = match d.kind() {
                Kind::V => Box::new(|t| d.wave.at(t)),
                Kind::I if d.shaped || d.drive.is_some() => Box::new(|t| ctl.source(d, t)),
                Kind::Bi | Kind::Bv if timed => Box::new(|t| {
                    let v: Vec<f64> = d.terms.iter().map(|&k| ctl.value(&at.x, k, t)).collect();
                    super::behaviour(d)(&v)
                }),
                _ => continue,
            };
            let next = |t: f64| match (d.drive, d.kind()) {
                (Some(k), _) => c.drivers[k].next_break(&engine.drives[k], t),
                (None, Kind::V | Kind::I) => d.wave.next_event(t),
                _ => f64::INFINITY,
            };
            let spans = [(0.0, self.period), (self.period, stop - self.period)];
            for (found, span) in found.iter_mut().zip(spans) {
                if !repeats(&value, &next, self.period, span) {
                    found.get_or_insert_with(|| between(c, d));
                    break;
                }
            }
        }
        found
    }
}

/// Simulate up to `until` and give every point to `note`. The run stops after each one because of
/// [`times_of`]; the steps are the same as in one piece.
fn steps(run: &mut Run<'_>, until: f64, mut note: impl FnMut(&State)) -> Result<()> {
    // The rule of the time loop for the end.
    while run.state.t < until - 1e-14 {
        if let Some(rows) = &mut run.rows {
            rows.done = false;
        }
        run.advance(until)?;
        note(&run.state);
    }
    Ok(())
}

/// Let `run`, which is as after its start, begin at time `t` in the state `at`: as after an
/// operating point, so the first step is of first order and needs no history.
fn begin(run: &mut Run<'_>, at: &State, t: f64) {
    let s = &mut run.state;
    s.t = t;
    s.x.clone_from(&at.x);
    s.x2.clone_from(&at.x);
    s.x3.clone_from(&at.x);
    s.on.clone_from(&at.on);
    s.sensed.clone_from(&at.sensed);
    s.pending_level.clone_from(&at.pending_level);
    s.pending.clone_from(&at.pending);
    for due in &mut s.pending {
        *due += t;
    }
    s.pins.clone_from(&at.pins);
    s.restart = true;
    s.charge_junctions(&run.circuit.junctions);
    if run.cfg.adaptive {
        run.h = FIRST_STEP * run.cfg.max_step;
    }
}

fn difference(a: &[f64], b: &[f64]) -> Vec<f64> {
    a.iter().zip(b).map(|(a, b)| a - b).collect()
}

/// A period: its start, its end and its time steps.
struct Point {
    start: State,
    end: State,
    grid: Grid,
    /// Size of each state, times [`CHANGE`].
    units: Vec<f64>,
    /// Largest size of each state.
    peak: Vec<f64>,
}

/// The periodic solution at t = 0.
struct Ends {
    /// Where the run starts. Unknowns that are no states, for example the current of a voltage
    /// source, are of the iteration before: a run solves them again in its first step.
    start: State,
    /// For the first row (LoHuWiKa#299): the same states, all other unknowns from the end of the
    /// period.
    row: State,
}

/// The state-transition matrix, and the size of each state so that volts and amperes compare.
struct Matrix {
    phi: Vec<Vec<f64>>,
    units: Vec<f64>,
}

impl Matrix {
    /// Solution of `(1 - phi) step = miss`; `None` when the matrix is singular.
    fn newton_step(&self, miss: &[f64]) -> Option<Vec<f64>> {
        let Self { phi, units } = self;
        let n = miss.len();
        // Row i: row i of the matrix, then the right side; the largest entry is 1.
        let mut a: Vec<Vec<f64>> = (0..n)
            .map(|i| {
                let entry = |j: usize| f64::from(u8::from(i == j)) - phi[i][j];
                let mut row: Vec<f64> = (0..n).map(|j| entry(j) * units[j] / units[i]).collect();
                let largest = row.iter().fold(1.0, |m, v| smax(m, v.abs()));
                row.push(miss[i] / units[i]);
                row.iter().map(|v| v / largest).collect()
            })
            .collect();
        for k in 0..n {
            let pivot = (k..n).max_by(|&p, &q| a[p][k].abs().total_cmp(&a[q][k].abs()))?;
            a.swap(k, pivot);
            let size = a[k][k].abs();
            if size.is_nan() || size <= SINGULAR {
                return None;
            }
            let (done, rest) = a.split_at_mut(k + 1);
            for row in rest {
                let f = row[k] / done[k][k];
                for (v, top) in row[k..].iter_mut().zip(&done[k][k..]) {
                    *v -= f * top;
                }
            }
        }
        let mut step = vec![0.0; n];
        for k in (0..n).rev() {
            let known: f64 = (k + 1..n).map(|j| a[k][j] * step[j]).sum();
            step[k] = (a[k][n] - known) / a[k][k];
        }
        Some(step.iter().zip(units).map(|(s, u)| s * u).collect())
    }
}

/// Whether `value` is the same one `period` later at every time from `from` to `to`. `next`:
/// the next corner after a time.
fn repeats(
    value: &dyn Fn(f64) -> f64,
    next: &dyn Fn(f64) -> f64,
    period: f64,
    (from, to): (f64, f64),
) -> bool {
    if to <= from {
        return true;
    }
    let periods = ((to - from) / period).ceil();
    let grid = (periods * POINTS as f64).min(MOST_POINTS as f64) as usize;
    let mut times: Vec<f64> = (0..=grid)
        .map(|k| from + (to - from) * k as f64 / grid as f64)
        .collect();
    let mut t = from;
    for _ in 0..MOST_POINTS {
        t = next(t);
        if t > to + period {
            break;
        }
        times.extend(
            [t, t - period]
                .into_iter()
                .filter(|t| (from..=to).contains(t)),
        );
    }
    times.sort_by(f64::total_cmp);
    let middles: Vec<f64> = times.windows(2).map(|w| 0.5 * (w[0] + w[1])).collect();
    times.extend(middles);
    let slack = SLACK * period;
    // Smallest and largest value around `t`: the period of a source is rarely exact in decimals.
    let around = |t: f64| {
        let v = [smax(t - slack, 0.0), t, t + slack].map(value);
        let (low, high) = (v[0].min(v[1]).min(v[2]), v[0].max(v[1]).max(v[2]));
        (low, high)
    };
    times.iter().all(|&t| {
        let ((a, b), (c, d)) = (around(t), around(t + period));
        let near = SLACK * [a, b, c, d].iter().fold(0.0, |m, v| smax(m, v.abs()));
        a <= d + near && c <= b + near
    })
}

/// The settings of all runs of a shooting: the general solver, steps that see the period.
fn period_settings(cfg: &Settings, shoot: &ShootSettings) -> Result<Settings> {
    let period = shoot.period;
    if !(period > 0.0 && period.is_finite()) {
        return invalid("E0362: shooting: period must be > 0");
    }
    if !(shoot.max_iterations > 0 && shoot.rel_tol > 0.0 && shoot.rel_tol.is_finite()) {
        return invalid("invalid shooting settings");
    }
    if period > cfg.stop * (1.0 + 1e-9) {
        return invalid(format!(
            "E0367: shooting: period {period:e} s is longer than the run of {:e} s",
            cfg.stop
        ));
    }
    // The general solver has no guard against drifting oscillations: normal mode.
    let mut cfg = cfg.fast_level(0);
    cfg.max_step = cfg.max_step.min(period / STEPS);
    Ok(cfg)
}

/// [`Shooter::solve`] with the help of further threads: at most [`Settings::threads`], and one
/// per state and one for the period itself.
fn solve(
    shooter: &mut Shooter<'_>,
    start: State,
    cfg: [&Settings; 2],
    shoot: &ShootSettings,
) -> Result<(ShootResult, Ends)> {
    let pool = Pool::new();
    let useful = shooter.states.len() + 1;
    let threads = match cfg[0].threads {
        0 => std::thread::available_parallelism().map_or(1, std::num::NonZero::get),
        n => n,
    };
    let threads = threads.min(useful);
    let Some(copies) = cfg[0].copies.as_ref().filter(|_| threads > 1) else {
        return shooter.solve(&pool, start, shoot.max_iterations);
    };
    let own = shooter.run.circuit().describe_json();
    let clean = shooter.clean.clone();
    std::thread::scope(|scope| {
        let _close = Close(&pool);
        for _ in 1..threads {
            let work = || help(&pool, copies, &own, &clean, cfg, shoot);
            // Without the thread the others do its work.
            let _ = std::thread::Builder::new().spawn_scoped(scope, work);
        }
        shooter.solve(&pool, start, shoot.max_iterations)
    })
}

/// A helper of [`Pool`] with a circuit of its own. `own`: description of the circuit of the run,
/// `clean`: that run right after its start.
fn help(
    pool: &Pool,
    copies: &CircuitCopies,
    own: &str,
    clean: &RunState,
    cfg: [&Settings; 2],
    shoot: &ShootSettings,
) {
    let Some(c) = (copies.0)().filter(|c| c.describe_json() == own) else {
        return;
    };
    // The start comes from `clean`.
    let start = Settings {
        operating_point: false,
        ..cfg[0].clone()
    };
    let times = RefCell::new(Grid::new());
    let mut sink = times_of(&times);
    if let Ok(mut shooter) = Shooter::new(&c, [&start, cfg[1]], shoot, &times, &mut sink) {
        shooter.clean.clone_from(clean);
        pool.help(&mut shooter);
    }
}

/// A receiver of samples that puts their times into `times` and stops the run after each.
fn times_of(times: &RefCell<Grid>) -> impl FnMut(&[f64], Counts) -> bool + '_ {
    |row, _| {
        times.borrow_mut().push(row[0]);
        true
    }
}

/// Find the periodic solution. `warning` gets what a user has to know also after an error.
fn find(
    c: &Circuit,
    cfg: &Settings,
    shoot: &ShootSettings,
    warning: &mut String,
) -> Result<(ShootResult, Ends, Vec<String>)> {
    check_memory(c)?;
    let stop = cfg.stop;
    let free = Settings {
        stop: 2.0 * shoot.period,
        steplog: String::new(),
        ..cfg.clone()
    };
    // No step is rejected for its local error.
    let given = Settings {
        trtol: 1e9,
        rel_tol: EXACT * cfg.rel_tol,
        ..free.clone()
    };
    let times = RefCell::new(Grid::new());
    let mut sink = times_of(&times);
    let mut shooter = Shooter::new(c, [&free, &given], shoot, &times, &mut sink)?;
    let start = match &shoot.start {
        Some(s) => s.state(&shooter.run.state)?,
        None => shooter.run.state.clone(),
    };
    let [odd, later] = shooter.sources(&start, stop);
    let what = odd.map(|source| {
        format!(
            "source {source} does not repeat with the period {:e} s",
            shoot.period
        )
    });
    match (solve(&mut shooter, start, [&free, &given], shoot), what) {
        (Ok(_), Some(what)) => invalid(format!("E0366: shooting: {what}")),
        (Err(e), Some(what)) => {
            warning.push_str(&format!("shooting: {what}"));
            Err(e)
        }
        (Err(e), None) => {
            let doubt = shoot.start.as_ref().and_then(|s| s.doubt(shoot.period));
            warning.push_str(&doubt.unwrap_or_default());
            Err(e)
        }
        (Ok((found, at)), None) => {
            let multiple = match &shoot.start {
                Some(start) => start.check(c, &free, &at.start, shoot.period)?,
                None => None,
            };
            let notice = later.map(|source| {
                format!(
                    "shooting: source {source} changes after the second period; the run starts \
                     in the steady state before that"
                )
            });
            Ok((found, at, multiple.into_iter().chain(notice).collect()))
        }
    }
}

/// A point of a run, for [`transition`]. Unknowns without ground; the rest per device.
pub(in crate::sim::circuit) struct PeriodStart {
    pub t: f64,
    pub x: Vec<f64>,
    pub on: Vec<bool>,
    pub sensed: Vec<bool>,
    /// Scheduled output changes of the gate drivers: time after `t`, infinite without one, and
    /// the level.
    pub pending: Vec<(f64, bool)>,
}

/// Number of states of `c`: [`transition`] simulates two periods more than this.
pub(in crate::sim::circuit) fn state_count(c: &Circuit) -> usize {
    states(c).len()
}

/// State-transition matrix over the period that starts in `at` (LoHuWiKa#031), and the unknown of
/// each state.
pub(in crate::sim::circuit) fn transition(
    c: &Circuit,
    cfg: &Settings,
    at: &PeriodStart,
    period: f64,
) -> Result<(Vec<usize>, Vec<Vec<f64>>)> {
    check_memory(c)?;
    let shoot = ShootSettings::new(period);
    let free = Settings {
        stop: at.t + 2.0 * period,
        operating_point: false,
        max_steps: None,
        steplog: String::new(),
        ..period_settings(cfg, &shoot)?
    };
    let given = Settings {
        trtol: 1e9,
        rel_tol: EXACT * cfg.rel_tol,
        ..free.clone()
    };
    let times = RefCell::new(Grid::new());
    let mut sink = times_of(&times);
    let mut shooter = Shooter::new(c, [&free, &given], &shoot, &times, &mut sink)?;
    shooter.origin = at.t;
    let mut start = shooter.run.state.clone();
    if start.x.len() != at.x.len() || start.on.len() != at.on.len() {
        return invalid("shooting: the start is of another circuit");
    }
    start.x.clone_from(&at.x);
    start.on.clone_from(&at.on);
    start.sensed.clone_from(&at.sensed);
    start.pending = at.pending.iter().map(|p| p.0).collect();
    start.pending_level = at.pending.iter().map(|p| p.1).collect();
    let pool = Pool::new();
    let p = shooter.free(&pool, start)?;
    let phi = shooter.transition(&pool, &p)?.phi;
    Ok((shooter.states, phi))
}

/// [`Circuit::shoot`].
pub(in crate::sim::circuit) fn shoot(
    c: &Circuit,
    cfg: &Settings,
    shoot: &ShootSettings,
) -> Result<ShootResult> {
    let cfg = period_settings(cfg, shoot)?;
    Ok(find(c, &cfg, shoot, &mut String::new())?.0)
}

/// A run with [`Settings::shoot`]: find the periodic solution, then start in it at t = 0.
pub(in crate::sim::circuit) fn run_rows(
    c: &Circuit,
    cfg: &Settings,
    shoot: &ShootSettings,
    warning: &mut String,
    sink: &mut dyn FnMut(&[f64], Counts) -> bool,
) -> Result<SimResult> {
    let cfg = period_settings(cfg, shoot)?;
    let (found, at, notices) = find(c, &cfg, shoot, warning)?;
    let mut run = Run::start(c, &cfg)?;
    run.result.samples.clear();
    // It only was the first guess.
    let lines = run.result.warning.lines();
    let kept: Vec<&str> = lines.filter(|l| *l != NO_OPERATING_POINT).collect();
    run.result.warning = kept.join("\n");
    run.result.notices.extend(notices);
    warning.clone_from(&run.result.warning);
    begin(&mut run, &at.start, 0.0);
    // The run keeps its own first guess: every later row keeps its bits.
    let first = State { t: 0.0, ..at.row };
    run.rows = Some(Rows {
        sink,
        row: Vec::new(),
        done: false,
    });
    let Run {
        branch,
        result,
        rows,
        ..
    } = &mut run;
    record(c, branch, &first, result, rows.as_mut());
    run.advance(cfg.stop)?;
    run.finish();
    run.print_lte_limits();
    let mut result = run.into_result();
    result.shoot = Some(Box::new(found));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::super::super::Waveform;
    use super::*;
    use std::panic::{catch_unwind, AssertUnwindSafe};

    /// Two states with a diode between them.
    fn circuit() -> Circuit {
        let mut c = Circuit::new();
        let sine = Waveform {
            sine: true,
            high: 2.0,
            freq: 1e4,
            ..Waveform::default()
        };
        c.voltage("in", "0", sine, "").expect("v");
        c.resistor("in", "a", 1e3).expect("r");
        c.capacitor("a", "0", 1e-8).expect("c");
        c.behavioural_current(
            "a",
            "b",
            &["a", "b"],
            Box::new(|v| 1e-3 * (v[0] - v[1]).max(0.0)),
            "",
        )
        .expect("b");
        c.capacitor("b", "0", 1e-7).expect("c");
        c.resistor("b", "0", 1e4).expect("r");
        c
    }

    fn bits(r: &Reached) -> Vec<u64> {
        let all = r.end.x.iter().chain(&r.peak).chain([&r.change]);
        all.map(|v| v.to_bits()).collect()
    }

    /// Give `test` a pool with an open look, and a shooter.
    fn with_look(
        test: impl for<'p> FnOnce(&'p Pool, &mut Shooter<'p>, [&Settings; 2], &ShootSettings),
    ) {
        let pool = Pool::new();
        let c = circuit();
        let shoot = ShootSettings::new(1e-4);
        let cfg = Settings {
            stop: 2e-4,
            max_step: 1e-6,
            adaptive: true,
            ..Settings::default()
        };
        let times = RefCell::new(Grid::new());
        let mut sink = times_of(&times);
        let mut shooter =
            Shooter::new(&c, [&cfg, &cfg], &shoot, &times, &mut sink).expect("shooter");
        let start = shooter.run.state.clone();
        shooter.free(&pool, start).expect("period");
        test(&pool, &mut shooter, [&cfg, &cfg], &shoot);
    }

    /// A helper alone runs every period but the first; they equal those of the main thread.
    #[test]
    fn periods_of_a_helper_have_the_same_bits() {
        with_look(|pool, shooter, cfg, shoot| {
            let own = shooter.run.circuit().describe_json();
            let clean = shooter.clean.clone();
            let copies = CircuitCopies::new(|| Some(circuit()));
            let helped = std::thread::scope(|scope| {
                let _close = Close(pool);
                scope.spawn(|| help(pool, &copies, &own, &clean, cfg, shoot));
                let mut board = pool.lock();
                while !board.slots[1..].iter().all(|s| matches!(s, Slot::Done(_))) {
                    board = pool.wait(board);
                }
                drop(board);
                [1, 2, 3].map(|k| bits(&pool.get(shooter, k).expect("period")))
            });
            let look = pool.lock().look.clone().expect("look");
            for (k, helped) in (1..).zip(&helped) {
                let unit = pool.lock().unit(k);
                assert_eq!(
                    &bits(&shooter.look(&look, k, unit).expect("period")),
                    helped
                );
            }
            assert!(helped[0] != helped[1]);
        });
    }

    /// LoHuWiKa#299: only the first row differs from a run that starts in the state found; its
    /// states are the same.
    #[test]
    fn the_first_row_changes_nothing_else() {
        // The source of `circuit` is no state, and its node has no capacitance.
        let mut c = circuit();
        c.voltage("s", "0", Waveform::default(), "").expect("v");
        c.resistor("s", "m", 1e3).expect("r");
        c.resistor("m", "a", 1e3).expect("r");
        let shoot = ShootSettings::new(1e-4);
        let cfg = Settings {
            stop: 3e-4,
            max_step: 1e-6,
            adaptive: true,
            ..Settings::default()
        };
        let cfg = period_settings(&cfg, &shoot).expect("settings");
        let mut rows: Vec<Vec<f64>> = Vec::new();
        let mut sink = |row: &[f64], _: Counts| {
            rows.push(row.to_vec());
            false
        };
        run_rows(&c, &cfg, &shoot, &mut String::new(), &mut sink).expect("run");
        let (_, at, _) = find(&c, &cfg, &shoot, &mut String::new()).expect("solution");
        let mut plain: Vec<Vec<f64>> = Vec::new();
        let mut sink = |row: &[f64], _: Counts| {
            plain.push(row.to_vec());
            false
        };
        let mut run = Run::start(&c, &cfg).expect("start");
        begin(&mut run, &at.start, 0.0);
        run.rows = Some(Rows {
            sink: &mut sink,
            row: Vec::new(),
            done: false,
        });
        run.advance(cfg.stop).expect("run");
        assert!(rows.len() > 300);
        assert_eq!(rows[1..], plain[..]);
        assert_eq!(rows[0][0], 0.0);
        for k in states(&c) {
            assert_eq!(rows[0][1 + k], at.start.x[k]);
        }
        // Negative: the old first row was another one.
        assert!(rows[0][1..] != at.start.x[..c.names.len() - 1]);
    }

    /// Negative: a period of an older look is given up, and its result goes nowhere.
    #[test]
    fn an_old_period_is_not_taken_for_a_new_one() {
        with_look(|pool, shooter, _, _| {
            let look = pool.lock().look.clone().expect("look");
            let old = pool.number.load(Ordering::Relaxed);
            pool.open(again(&look), &[Some(1e-3); 2]);
            assert_eq!(pool.lock().take(), Some(1));
            shooter.current = Some((&pool.number, old));
            let e = shooter.look(&look, 1, 1e-3).map(|_| ()).expect_err("old");
            assert_eq!(e.message(), "shooting: not needed any more");
            pool.run(shooter, &look, old, (1, 1e-3));
            assert!(matches!(pool.lock().slots[1], Slot::Taken));
            shooter.current = None;
        });
    }

    fn again(look: &Look) -> Look {
        Look {
            start: look.start.clone(),
            grid: look.grid.clone(),
        }
    }

    /// A state waits until its change is known. Negative: the period with a wrong guess is
    /// simulated again, also when its result comes late.
    #[test]
    fn a_wrong_guess_of_the_change_is_not_used() {
        with_look(|pool, shooter, _, _| {
            let look = pool.lock().look.clone().expect("look");
            pool.open(again(&look), &[Some(1e-3), None]);
            let number = pool.number.load(Ordering::Relaxed);
            // The first state and the check period; the second state waits.
            assert_eq!(pool.lock().take(), Some(1));
            assert_eq!(pool.lock().take(), Some(3));
            assert_eq!(pool.lock().take(), None);
            pool.moves(&[2e-3, 1e-3]);
            // Too late.
            pool.run(shooter, &look, number, (1, 1e-3));
            assert!(matches!(pool.lock().slots[1], Slot::Open));
            assert_eq!(pool.get(shooter, 1).expect("period").change, 2e-3);
            assert_eq!(pool.get(shooter, 2).expect("period").change, 1e-3);

            // A right guess keeps its period.
            pool.open(again(&look), &[Some(1e-3), None]);
            assert_eq!(pool.lock().take(), Some(1));
            pool.moves(&[1e-3, 1e-3]);
            assert!(matches!(pool.lock().slots[1], Slot::Taken));
        });
    }

    /// Negative: after a panic of one thread another one can take the period.
    #[test]
    fn a_panic_gives_the_period_back() {
        let pool = Pool::new();
        pool.lock().slots = vec![Slot::Open, Slot::Open];
        assert_eq!(pool.lock().take(), Some(1));
        let panics = || {
            let _claim = Claim {
                pool: &pool,
                number: 0,
                k: 1,
                unit: 0.0,
                slot: Slot::Open,
            };
            std::panic::resume_unwind(Box::new(()));
        };
        assert!(catch_unwind(AssertUnwindSafe(panics)).is_err());
        assert_eq!(pool.lock().take(), Some(1));
        assert_eq!(pool.lock().take(), None);
    }
}
