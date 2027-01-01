// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Compiled transient: the netlist is turned into machine code before the run.
//!
//! 1. [`build`]: every matrix entry is written as a sum of symbols; [`lu`] picks one pivot
//!    order and lists all operations of factorization and solution, each in the earliest
//!    program it can run in (once, per step size, per step, per Newton iteration).
//! 2. [`code`] encodes these programs as x86-64 machine code; other systems run the same list
//!    as a table, with the same bits.
//! 3. [`run`]: step control, Newton iteration and tolerances of [`super::transient`] for the
//!    settings of `lohuwika run`, with exact device derivatives ([`devices`]).
//!
//! A circuit or setting this module does not know, and a run it cannot finish, go to
//! [`super::transient`] ([`Stop::Unsupported`]). Nothing is left out or simplified.
//!
//! Environment, for tests and measurements: `LOHUWIKA_CODE=table` runs the programs as
//! tables, `LOHUWIKA_SIMD=base` the device loops without AVX2,
//! `LOHUWIKA_FORMULAS=interpreter` every formula through the interpreter ([`formula`]),
//! `LOHUWIKA_STEP=loops` the loops around the programs without the machine code of
//! [`code::whole`]. None changes a bit.

mod code;
mod devices;
mod formula;
mod lu;
pub(super) mod reuse;
mod run;
mod split;
mod team;

use super::basis::Basis;
use super::device::{Device, Kind, Term, GMIN};
use super::leakage::{self, Group};
use super::settings::{LedCurve, LteMethod, Method, Settings};
use super::transient::Rows;
use super::{Circuit, SimResult, Waveform};
use crate::error::Error;
use crate::magnetics::InductorCurve;
use code::{Program, Slot};
use devices::Devices;
use lu::{Level, Stamps, Terms, CONST, ITER, PREP, SAMPLES, STEP};
use reuse::{Saved, Shape};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Why a compiled run gave no result.
#[derive(Debug)]
pub(super) enum Stop {
    /// Not possible here: use [`super::transient`].
    Unsupported(&'static str),
    /// An error of the run itself.
    Failed(Error),
}

/// `2/h` or `1/h`.
const CA: Slot = 1;
/// Conductance to ground at every node, operating point only.
const GOP: Slot = 2;

struct Capacitor {
    a: usize,
    b: usize,
    farads: f64,
    /// Conductance of the companion model in the memory.
    g: usize,
    slot: usize,
}

struct Inductor<'a> {
    a: usize,
    b: usize,
    slot: usize,
    /// Own and mutual inductance with the unknown of each current (+ 1).
    flux: Vec<(f64, usize)>,
    /// Saturating: the curve and the unknown of the current; `flux` is empty.
    curve: Option<(&'a InductorCurve, usize)>,
    /// Common flux with another winding: index in [`Compiled::cores`] and turns.
    core: Option<(usize, f64)>,
}

/// Common flux of two saturating windings (LoHuWiKa#328): the curve, and the unknown of each
/// current with its turns.
struct CommonFlux<'a> {
    curve: &'a InductorCurve,
    windings: [(usize, f64); 2],
}

impl CommonFlux<'_> {
    fn amps(&self, x: &[f64]) -> f64 {
        let [(one, _), (two, turns)] = self.windings;
        x[one] + turns * x[two]
    }
}

struct Switch {
    p: usize,
    m: usize,
    /// Conductance when off and on.
    siemens: [f64; 2],
    threshold: f64,
    hysteresis: f64,
    initial: bool,
    /// Takes its state from its control voltage in the operating point
    /// ([`Circuit::settle_switch`]).
    settles: bool,
    /// Half of a gate driver output: its state follows the driver, not a control voltage.
    driven: bool,
}

impl Switch {
    /// State after a control voltage `v` when the switch is `on` now: the threshold moves by
    /// the hysteresis away from the present state.
    fn wants(&self, on: bool, v: f64) -> bool {
        if on {
            v >= self.threshold - self.hysteresis
        } else {
            v > self.threshold + self.hysteresis
        }
    }

    /// Control voltage at which a switch that is `on` now changes.
    fn level(&self, on: bool) -> f64 {
        if on {
            self.threshold - self.hysteresis
        } else {
            self.threshold + self.hysteresis
        }
    }
}

/// Gate driver (LoHuWiKa#163): senses `a - b` with hysteresis and sets its two output
/// switches `sw` (to VDD) and `sw + 1` (to GND) after the delay, as `settle` of the
/// general solver.
struct Driver {
    sw: usize,
    a: usize,
    b: usize,
    threshold: f64,
    hysteresis: f64,
    /// Delay of the change to low and to high (index: the new sensed state).
    delay: [f64; 2],
}

/// A probed current: an unknown, or the current of an LED strand from its terminals.
enum Probe<'a> {
    Unknown(usize),
    Led(usize, usize, &'a LedCurve),
}

/// Source waveform and the slot of its value.
struct Source<'a> {
    wave: &'a Waveform,
    slot: usize,
    /// Terminals of a voltage source, for the check of the solution.
    check: Option<(usize, usize)>,
}

/// Nonlinear behavioural source.
struct Formula<'a> {
    device: &'a Device,
    /// Unknown + 1 per control: 0 for ground, `None` for the time.
    controls: Vec<Option<usize>>,
    /// First derivative and companion current in the memory.
    g: usize,
    j: usize,
}

/// One matrix or right-hand side summand for the residual: coefficient, slot, column.
type Summand = (f64, Slot, u32);

/// One row of the equations: ends of its summands in `matrix` and `rhs`.
type RowEnds = (u32, u32);

/// The equations, for the residual.
struct Check {
    matrix: Vec<Summand>,
    rhs: Vec<Summand>,
    rows: Vec<RowEnds>,
    /// Slot of unknown 0.
    x: usize,
}

/// A circuit ready to run.
struct Compiled<'a> {
    circuit: &'a Circuit,
    cfg: &'a Settings,
    n: usize,
    nodes: usize,
    nonlinear: bool,
    programs: Arc<[Program; 4]>,
    memory: Vec<f64>,
    /// First slots: switches, conductances, companion currents, unknown 0.
    at: [usize; 4],
    currents: usize,
    caps: Vec<Capacitor>,
    inductors: Vec<Inductor<'a>>,
    cores: Vec<CommonFlux<'a>>,
    switches: Vec<Switch>,
    drivers: Vec<Driver>,
    sources: Vec<Source<'a>>,
    formulas: Vec<Formula<'a>>,
    /// The formulas in loops, and those left to the interpreter.
    loops: formula::Formulas,
    devices: Devices,
    charges: usize,
    /// 1 for unknowns of the local error estimate, else 0 (without ground).
    lte: Vec<f64>,
    /// Start values, ground first.
    initial: Vec<f64>,
    /// Every probed current.
    probes: Vec<Probe<'a>>,
    check: Arc<Check>,
    team: Option<team::Plan>,
    /// `row * n + column` of the matrix entries, ascending.
    positions: Vec<usize>,
    /// Other unknowns for the nodes: the leakage of a net was lost (LoHuWiKa#325).
    basis: Option<Basis>,
    /// Nodes that only leakage can hold, each with the terms of its conductance.
    weak: Vec<(Group, Terms)>,
    /// Statements of the program per step, for [`code::whole`] only.
    step_code: Option<Arc<[code::Stmt]>>,
}

fn random(state: &mut u64) -> f64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    (*state >> 11) as f64 / (1_u64 << 53) as f64
}

/// Work of one Newton iteration (unit of `split::cost`, about one cycle) below which a run
/// stays on one core and starts no other thread (LoHuWiKa#008 R1, `N_PAR`). Measured
/// 2026-12-18 on the 25 long suite50 circuits (i7-9850H, 6 cores; 1 against 2, 4 and 6
/// cores, best count): of the 7 below 4000, 3 lost with every count (`smps_l1` work 938:
/// 0.58 at best, `diode_l2` 3917: 0.80, `osc_l3` 1259: 0.94), 4 gained little (`filt_l1`
/// 2314: 1.28 on 4, `osc_l1` 2810: 1.13, `filt_l2` 1809: 1.04, `rc_l3` 3669: 1.01). Above it
/// the trial in `run` decides.
pub(crate) const N_PAR: usize = 4000;
/// Work of one junction, MOSFET or charge per Newton iteration, in the unit of `N_PAR`.
const DEVICE_COST: usize = 40;
/// Work from which `auto` takes up to six cores instead of four: `opamp_l3` (55172) 2.0
/// against 1.7 times, `lc_l1` (20067) 1.26 against 1.16; `diode_l3` (73977) 1.38 against 1.46.
const SIX_CORES: usize = 20_000;
/// Most cores of `auto`: the measuring machine has 6; more were not measured.
const MOST_CORES: usize = 6;
/// Fewest time steps (`tstop / largest step`, a lower bound of the accepted steps) for which
/// `auto` plans a team (LoHuWiKa#193 R2). Planning the team and the trial cost about 8 ms;
/// a short run never earns them back. Measured 2026-12-18 (i7-9850H, `opamp_s3` with work
/// 11039 and smaller tmax, median of 15, one core against `auto`): 200 steps 0.89 times,
/// 500 0.96, 1000 1.05, 2000 1.05, 4000 1.20. Long suite50 circuits have at least 1120
/// (`opamp_l2`).
const TEAM_STEPS: f64 = 1000.0;

/// Cores for `plan` and their programs (LoHuWiKa#008), `None` for one core: below `N_PAR`,
/// with fewer than two independent blocks, without machine code, or with lanes that do not
/// split (`Devices::in_order`); with `auto` also below [`TEAM_STEPS`] time steps
/// (LoHuWiKa#193). `base`: first slot behind the unknowns.
#[allow(clippy::too_many_arguments)]
fn cores(
    cfg: &Settings,
    st: &Stamps,
    n: usize,
    base: usize,
    plan: &mut lu::Plan,
    devices: &Devices,
    native: bool,
    nonlinear: bool,
) -> Option<team::Plan> {
    let available = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let limit = match cfg.threads {
        0 => available,
        k => k.min(available),
    };
    if limit < 2 || !native || !devices.in_order() {
        return None;
    }
    // A number given is the user's choice (R1); `auto` skips runs too short to pay.
    if cfg.threads == 0 && cfg.stop / cfg.max_step < TEAM_STEPS {
        return None;
    }
    let (ne, nm, nc) = devices.counts();
    let main = if nonlinear { ITER } else { STEP };
    let work: usize =
        plan.code[main].iter().map(split::cost).sum::<usize>() + DEVICE_COST * (ne + nm + nc);
    if work < N_PAR {
        return None;
    }
    // `auto` takes the measured best; a number given is only reduced to the available cores
    // and to the independent blocks (R1).
    let most = match (cfg.threads, work >= SIX_CORES) {
        (0, true) => MOST_CORES,
        (0, false) => 4,
        _ => usize::MAX,
    };
    // R1b: as many cores as independent blocks, of the matrix or of the devices. Splitting is
    // cheap; machine code for the parts only once, for the final count.
    let mut size = limit.min(most);
    loop {
        let parts = split::blocks(&plan.code[main], size);
        let blocks = parts.max((ne + nm).min(size));
        if blocks < 2 {
            return None;
        }
        if blocks >= size {
            break;
        }
        size = blocks;
    }
    let mut total = 0;
    let ends: Vec<usize> = (0..n)
        .map(|r| {
            let entries = st.a.range((r, 0)..(r + 1, 0));
            total += entries.map(|e| e.1.len()).sum::<usize>();
            total
        })
        .collect();
    let (mut code, mut memory) = (plan.code.clone(), plan.memory.clone());
    let team = team::plan(&mut code, &mut memory, base, devices, &ends, size)?;
    (plan.code, plan.memory) = (code, memory);
    Some(team)
}

/// Settings and circuit features only [`super::transient`] knows.
fn unsupported(c: &Circuit, cfg: &Settings) -> Option<&'static str> {
    // The guard of the fast mode knows only the predictor of the trapezoid rule.
    let guarded = cfg.fast.is_some();
    let valid = cfg.stop > 0.0 && cfg.max_step > 0.0 && cfg.abs_tol > 0.0 && cfg.rel_tol > 0.0;
    let checks = [
        (!valid, "invalid settings"),
        (!cfg.adaptive && guarded, "fixed step"),
        (cfg.method == Method::BDF2 && guarded, "integration method"),
        (cfg.lte_method != LteMethod::Predictor, "step doubling"),
        (!cfg.predict_guess, "no extrapolated start"),
        (cfg.reuse_jacobian || cfg.lte_chgtol > 0.0, "solver option"),
        (!cfg.steplog.is_empty(), "step log"),
        (!c.drivers.is_empty(), "pin drivers"),
        (!c.monitors.is_empty(), "part with registers"),
        (!c.slots.is_empty(), "state machine"),
        (
            c.devices.iter().any(|d| d.kind() == Kind::Charge),
            "charge element",
        ),
    ];
    checks.iter().find(|c| c.0).map(|c| c.1)
}

/// Compile `c` for `cfg`, with the unknowns of `basis` for the nodes.
#[allow(clippy::too_many_lines)] // one match over all device kinds
fn build<'a>(
    c: &'a Circuit,
    cfg: &'a Settings,
    basis: Option<Basis>,
) -> Result<Compiled<'a>, Stop> {
    let no = |why| Err(Stop::Unsupported(why));
    if let Some(why) = unsupported(c, cfg) {
        return no(why);
    }
    let env = |name: &str, value: &str| std::env::var(name).is_ok_and(|v| v == value);
    let nodes = c.names.len() - 1;
    let mut br = vec![0_usize; c.devices.len()]; // unknown + 1
    let mut n = nodes;
    let (mut ne, mut nm, mut nsw, mut nc, mut na, mut nl) = (0, 0, 0, 0, 0, 0);
    let mut ns = c.cores.len();
    for (p, d) in c.devices.iter().enumerate() {
        match d.kind() {
            Kind::L | Kind::V | Kind::Bv => {
                n += 1;
                br[p] = n;
                ns += usize::from(d.curve.is_some());
            }
            Kind::D => ne += 1,
            Kind::Npn | Kind::Pnp => {
                ne += 2;
                na += usize::from(d.r != 0.0 || d.t != 0.0);
            }
            Kind::Nmos | Kind::Pmos => nm += 1,
            Kind::Sw => nsw += 1,
            Kind::Drv => nsw += 2,
            Kind::C => nc += 1,
            Kind::Led => nl += 1,
            _ => {}
        }
    }
    if n == 0 {
        return no("empty circuit");
    }
    let nq = c.junctions.len();
    let is_formula = |d: &Device| matches!(d.kind(), Kind::Bi | Kind::Bv);
    let formula = |k: &usize| is_formula(&c.devices[*k]) && c.devices[*k].gain.is_none();
    let nonlinear_sources: Vec<usize> = (0..c.devices.len()).filter(formula).collect();
    let nb = nonlinear_sources.len();
    let controls = nonlinear_sources.iter().map(|&k| c.devices[k].terms.len());
    // Conductances: junctions, MOSFET gds and gm, charges, Early effect (two each), LED
    // strands, saturating inductors, formulas.
    let ng = ne + 2 * nm + nq + 2 * na + nl + ns + controls.sum::<usize>();
    let nj = ne + nm + nq + na + nl + ns + nb;
    // Symbols: 1, ca, gop, switches, capacitor conductances, one step value per device, conductances, companion
    // currents, ground, unknowns.
    let at_sw = 3;
    let at_c = at_sw + nsw;
    let at_s = at_c + nc;
    let at_g = at_s + c.devices.len();
    let at_j = at_g + ng;
    let at_x = at_j + nj + 1;
    let g_of = |k: usize| (at_g + k) as Slot;
    let j_of = |k: usize| (at_j + k) as Slot;

    let mut st = Stamps {
        basis,
        nodes,
        ..Stamps::default()
    };
    let mut devices = Devices::new(!env("LOHUWIKA_SIMD", "base"));
    let (mut caps, mut inductors, mut switches) = (vec![], vec![], vec![]);
    let mut drivers = vec![];
    let mut sources: Vec<Source> = vec![];
    let mut constants: Vec<(usize, f64)> = vec![];
    let mut junction_of: BTreeMap<(usize, &str), usize> = BTreeMap::new();
    let mut lte = vec![0.0; n + 1];
    let mut formulas: Vec<Formula> = vec![];
    let mut next_g = ne + 2 * nm + nq + 2 * na + nl + ns;
    for (pi, d) in c.devices.iter().enumerate() {
        let slot = at_s + pi;
        let s = slot as Slot;
        if d.drive.is_some() {
            return no("driven source");
        }
        if d.delay.is_some() {
            return no("delayed source");
        }
        match d.kind() {
            Kind::R => st.conduct(d.a, d.b, 0, 1.0 / d.v),
            Kind::C => {
                let g = at_c + caps.len();
                st.conduct(d.a, d.b, g as Slot, 1.0);
                st.inject(d.a, d.b, s, 1.0);
                lte[d.a] = 1.0;
                lte[d.b] = 1.0;
                caps.push(Capacitor {
                    a: d.a,
                    b: d.b,
                    farads: d.v,
                    g,
                    slot,
                });
            }
            Kind::L => {
                st.branch(d.a, d.b, br[pi]);
                st.rhs(br[pi], s, 1.0);
                lte[br[pi]] = 1.0;
                let coupled = c.couplings.iter().any(|cp| cp.l1 == pi || cp.l2 == pi);
                if d.curve.is_some() && coupled {
                    return no("coupled saturating inductor");
                }
                if let Some(curve) = &d.curve {
                    // v = d phi / dt linearised at the guess: `ca L(ig)` and `ca (phi(ig) -
                    // L(ig) ig)` per Newton step, `ca phi` of the last point per step.
                    let k = devices.saturating.push(br[pi], curve);
                    st.mat(
                        br[pi],
                        br[pi],
                        g_of(ne + 2 * nm + nq + 2 * na + nl + k),
                        -1.0,
                    );
                    st.rhs(br[pi], j_of(ne + nm + nq + na + nl + k), 1.0);
                    inductors.push(Inductor {
                        a: d.a,
                        b: d.b,
                        slot,
                        flux: vec![],
                        curve: Some((curve, br[pi])),
                        core: (c.cores.iter().enumerate()).find_map(|(k, core)| {
                            let mut windings = core.windings().into_iter();
                            windings.find(|w| w.0 == pi).map(|w| (k, w.1))
                        }),
                    });
                    continue;
                }
                st.mat(br[pi], br[pi], CA, -d.v);
                let mut flux = vec![(d.v, br[pi])];
                for cp in &c.couplings {
                    for (me, other) in [(cp.l1, cp.l2), (cp.l2, cp.l1)] {
                        if me == pi {
                            st.mat(br[pi], br[other], CA, -cp.m);
                            flux.push((cp.m, br[other]));
                        }
                    }
                }
                inductors.push(Inductor {
                    a: d.a,
                    b: d.b,
                    slot,
                    flux,
                    curve: None,
                    core: None,
                });
            }
            Kind::V => {
                st.branch(d.a, d.b, br[pi]);
                st.rhs(br[pi], s, 1.0);
                sources.push(Source {
                    wave: &d.wave,
                    slot,
                    check: Some((d.a, d.b)),
                });
            }
            Kind::I => {
                st.inject(d.a, d.b, s, -1.0);
                if d.shaped {
                    sources.push(Source {
                        wave: &d.wave,
                        slot,
                        check: None,
                    });
                } else {
                    constants.push((slot, d.v));
                }
            }
            Kind::D => {
                let k = devices.junctions.push(d.a, d.b, [d.v, d.p, d.r, d.s]);
                junction_of.insert((pi, ""), k);
                st.conduct(d.a, d.b, g_of(k), 1.0);
                st.conduct(d.a, d.b, 0, GMIN);
                st.inject(d.a, d.b, j_of(k), 1.0);
            }
            Kind::Nmos | Kind::Pmos => {
                let sign = if d.kind() == Kind::Nmos { 1.0 } else { -1.0 };
                let k = devices
                    .mosfets
                    .push([d.a, d.c, d.b], [d.v, sign * d.p, d.q, sign]);
                let (gds, gm) = (g_of(ne + k), g_of(ne + nm + k));
                st.conduct(d.a, d.b, gds, 1.0);
                st.conduct(d.a, d.b, 0, GMIN);
                for (r, s) in [(d.a, 1.0), (d.b, -1.0)] {
                    st.mat(r, d.c, gm, s);
                    st.mat(r, d.b, gm, -s);
                }
                st.inject(d.a, d.b, j_of(ne + k), 1.0);
            }
            Kind::Npn | Kind::Pnp => {
                let npn = d.kind() == Kind::Npn;
                let sign = if npn { 1.0 } else { -1.0 };
                let mut k = [0; 2];
                for (k, (role, other)) in k.iter_mut().zip([("be", d.b), ("bc", d.a)]) {
                    let (p, m) = if npn { (d.c, other) } else { (other, d.c) };
                    *k = devices.junctions.push(p, m, [d.v, d.s, 0.0, 1.0]);
                    junction_of.insert((pi, role), *k);
                }
                // ic = icc - iec (1 + 1/BR), ib = icc/BF + iec/BR, both to the emitter. With the
                // Early effect the collector current has its own lane.
                let early = d.r != 0.0 || d.t != 0.0;
                let base = (d.c, 1.0 / d.p, 1.0 / d.q);
                let collector = (d.a, 1.0, -(1.0 + 1.0 / d.q));
                let shares = if early {
                    vec![base]
                } else {
                    vec![collector, base]
                };
                if early {
                    let a = devices.early.push(k[0], k[1], [d.r, d.t, d.q]);
                    let at = ne + 2 * nm + nq + 2 * a;
                    let (g_be, g_bc) = (g_of(at), g_of(at + 1));
                    for (row, s) in [(d.a, 1.0), (d.b, -1.0)] {
                        st.mat(row, d.c, g_be, s);
                        st.mat(row, d.b, g_be, -s);
                        st.mat(row, d.c, g_bc, s);
                        st.mat(row, d.a, g_bc, -s);
                    }
                    st.inject(d.a, d.b, j_of(ne + nm + nq + a), sign);
                }
                for (from, f, r) in shares {
                    for (row, s) in [(from, 1.0), (d.b, -1.0)] {
                        st.mat(row, d.c, g_of(k[0]), s * f);
                        st.mat(row, d.b, g_of(k[0]), -s * f);
                        st.mat(row, d.c, g_of(k[1]), s * r);
                        st.mat(row, d.a, g_of(k[1]), -s * r);
                    }
                    st.inject(from, d.b, j_of(k[0]), sign * f);
                    st.inject(from, d.b, j_of(k[1]), sign * r);
                }
                for (p, m) in [(d.c, d.b), (d.a, d.b), (d.c, d.a)] {
                    st.conduct(p, m, 0, GMIN);
                }
            }
            Kind::Sw => {
                st.conduct(d.a, d.b, (at_sw + switches.len()) as Slot, 1.0);
                switches.push(Switch {
                    p: d.c,
                    m: d.d,
                    siemens: [1.0 / d.p, 1.0 / d.v],
                    threshold: d.q,
                    hysteresis: d.r,
                    initial: d.initial,
                    settles: d.settles,
                    driven: false,
                });
            }
            // Refused by `unsupported`.
            Kind::Charge => return no("charge element"),
            Kind::Bi | Kind::Bv => {
                let column = |t: &Term| match *t {
                    Term::Node(k) => Some(k),
                    Term::Current(dev) => Some(br[dev]),
                    // No slots: see `unsupported`.
                    Term::Time | Term::Slot(_) => None,
                };
                let controls: Vec<_> = d.terms.iter().map(column).collect();
                let voltage = d.kind() == Kind::Bv;
                // Derivative by each control: a number, or a symbol of the Newton iteration.
                let slopes: Vec<(Slot, f64)> = if let Some(gain) = d.gain {
                    vec![(0, gain), (0, -gain)]
                } else {
                    let (g, j) = (next_g, ne + nm + nq + na + nl + ns + formulas.len());
                    next_g += controls.len();
                    if voltage {
                        st.rhs(br[pi], j_of(j), -1.0);
                    } else {
                        st.inject(d.a, d.b, j_of(j), 1.0);
                    }
                    formulas.push(Formula {
                        device: d,
                        controls: controls.clone(),
                        g: at_g + g,
                        j: at_j + j,
                    });
                    (0..controls.len()).map(|k| (g_of(g + k), 1.0)).collect()
                };
                if voltage {
                    st.branch(d.a, d.b, br[pi]);
                } else {
                    st.conduct(d.a, d.b, 0, GMIN);
                }
                for (col, (s, g)) in controls.into_iter().zip(slopes) {
                    let col = col.unwrap_or(0);
                    if voltage {
                        st.mat(br[pi], col, s, -g);
                    } else {
                        st.mat(d.a, col, s, g);
                        st.mat(d.b, col, s, -g);
                    }
                }
            }
            Kind::Led => {
                let k = devices.leds.push(d.a, d.b, &d.led);
                st.conduct(d.a, d.b, g_of(ne + 2 * nm + nq + 2 * na + k), 1.0);
                st.conduct(d.a, d.b, 0, GMIN);
                st.inject(d.a, d.b, j_of(ne + nm + nq + na + k), 1.0);
            }
            Kind::Drv => {
                // Output stage as the general solver: the closed side to VDD (high) or GND
                // (low), the open side and the input with GMIN.
                drivers.push(Driver {
                    sw: switches.len(),
                    a: d.a,
                    b: d.b,
                    threshold: d.q,
                    hysteresis: d.r,
                    delay: [d.t, d.s],
                });
                for (m, siemens) in [(d.d, [GMIN, 1.0 / d.v]), (d.b, [1.0 / d.p, GMIN])] {
                    st.conduct(d.c, m, (at_sw + switches.len()) as Slot, 1.0);
                    switches.push(Switch {
                        p: 0,
                        m: 0,
                        siemens,
                        threshold: 0.0,
                        hysteresis: 0.0,
                        initial: false,
                        settles: false,
                        driven: true,
                    });
                }
                st.conduct(d.a, d.b, 0, GMIN);
            }
        }
    }
    let mut common = Vec::with_capacity(c.cores.len());
    for core in &c.cores {
        let windings = core.windings().map(|(l, turns)| (br[l], turns));
        let k = devices.saturating.push_common(windings, &core.curve);
        let (g, j) = (
            g_of(ne + 2 * nm + nq + 2 * na + nl + k),
            j_of(ne + nm + nq + na + nl + k),
        );
        for (row, turns) in windings {
            st.rhs(row, j, turns);
            for (column, t) in windings {
                st.mat(row, column, g, -turns * t);
            }
        }
        common.push(CommonFlux {
            curve: &core.curve,
            windings,
        });
    }
    for k in (1..=nodes).filter(|k| !c.meter_nodes.contains(k)) {
        st.mat(k, k, GOP, 1.0);
    }
    for (k, j) in c.junctions.iter().enumerate() {
        let Some(&owner) = junction_of.get(&(j.part, j.role)) else {
            return no("charge without junction");
        };
        devices.charges.push(j, owner);
        st.conduct(j.a, j.b, g_of(ne + 2 * nm + k), 1.0);
        st.inject(j.a, j.b, j_of(ne + nm + k), 1.0);
        lte[j.a] = 1.0;
        lte[j.b] = 1.0;
    }
    if st.basis.is_some() {
        st.a.values_mut().for_each(|t| t.retain(|_, v| *v != 0.0));
        st.a.retain(|_, t| !t.is_empty());
    }
    let weak = if st.basis.is_some() {
        Vec::new()
    } else {
        (leakage::groups(c, cfg).into_iter())
            .map(|g| {
                let terms = st.sum_inside(&g);
                (g, terms)
            })
            .collect()
    };
    let mut probes = vec![];
    for (p, d) in c.devices.iter().enumerate() {
        if !d.probe.is_empty() {
            if d.kind() == Kind::Led {
                probes.push(Probe::Led(d.a, d.b, &d.led));
            } else if br[p] == 0 {
                return no("current probe without branch");
            } else {
                probes.push(Probe::Unknown(br[p]));
            }
        }
    }

    let nonlinear = ne + nm + nl + ns + nb > 0;
    let level = |s: Slot| -> Level {
        match s as usize {
            0 => CONST,
            s if s < at_s => PREP,
            s if s < at_g => STEP,
            _ => ITER,
        }
    };
    // Values a pivot must hold for: step sizes from the operating point to the step after a
    // switch event, conductances over the whole range.
    let s0 = 2.0 / cfg.max_step;
    let ca = [1e-6, 1e2, s0, s0, 1e4 * s0, 1e9 * s0];
    let sample = |s: Slot| -> [f64; SAMPLES] {
        let mut rng = 0x9e37_79b9_7f4a_7c15_u64.wrapping_mul(u64::from(s) + 1);
        std::array::from_fn(|k| match s as usize {
            0 => 1.0,
            1 => ca[k],
            2 => 1e-12,
            i if i < at_c => switches[i - at_sw].siemens[k % 2],
            i if i < at_s => ca[k] * caps[i - at_c].farads,
            _ => lohuwika_math::exp(-9.0 * std::f64::consts::LN_10 * random(&mut rng)),
        })
    };
    let mut memory = vec![0.0; at_x + n];
    memory[0] = 1.0;
    for (slot, v) in constants {
        memory[slot] = v;
    }
    let newton = |s: Slot| level(s) == ITER;
    let weights: &[usize] = if nonlinear { &[0, 1 << 20] } else { &[0] };
    let orders: Vec<lu::Order> = weights
        .iter()
        .filter_map(|&w| lu::order(&st, n, &sample, &newton, w))
        .collect();
    // The plan with other unknowns is for this run only: the next one starts with the usual ones.
    let plans = cfg.plans.as_deref().filter(|_| st.basis.is_none());
    let mut shared = plans.map(|plans| {
        let places = [at_sw, at_c, at_s, at_g, at_j, at_x, n, cfg.threads];
        let mut sizes: Vec<u64> = places.iter().map(|&k| k as u64).collect();
        // `cores` decides from the length of the run.
        if cfg.threads != 1 {
            sizes.extend([cfg.stop.to_bits(), cfg.max_step.to_bits()]);
        }
        (plans, Shape::of(&st, sizes))
    });
    let saved = shared
        .as_ref()
        .and_then(|(plans, shape)| plans.fitting(shape, &orders));
    let mut step_code: Option<Arc<[code::Stmt]>> = None;
    let (programs, mut memory, team) = if let Some(saved) = saved {
        let memory = saved.memory(&memory, &st);
        step_code.clone_from(&saved.step);
        (Arc::clone(&saved.programs), memory, None)
    } else {
        let share = shared.is_none();
        let plan = orders
            .iter()
            .map(|o| {
                lu::plan(
                    &st,
                    o,
                    memory.clone(),
                    &level,
                    at_x as Slot,
                    nonlinear,
                    share,
                )
            })
            .min_by_key(|p| 4 * p.ops(ITER) + 2 * p.ops(STEP) + p.ops(PREP));
        let Some(mut plan) = plan else {
            return no("structurally singular matrix");
        };
        let native = !env("LOHUWIKA_CODE", "table");
        // The unknowns of a basis are no node voltages: the team does not know them.
        let team = if st.basis.is_some() {
            None
        } else {
            cores(
                cfg,
                &st,
                n,
                at_x + n,
                &mut plan,
                &devices,
                native,
                nonlinear,
            )
        };
        if native && !nonlinear {
            step_code = Some(plan.code[STEP].as_slice().into());
        }
        let size = plan.memory.len();
        let program = |k: usize| {
            Program::new(&plan.code[k], size, native).ok_or(Stop::Unsupported("program too large"))
        };
        let programs = Arc::new([
            program(CONST)?,
            program(PREP)?,
            program(STEP)?,
            program(ITER)?,
        ]);
        if let Some((plans, shape)) = shared.take() {
            plans.made_one();
            // The plan of several cores is made for its values.
            if team.is_none() {
                plans.keep(Arc::new(Saved {
                    shape,
                    orders,
                    programs: Arc::clone(&programs),
                    memory: plan.memory.clone(),
                    step: step_code.clone(),
                }));
            }
        }
        (programs, plan.memory, team)
    };

    let (mut matrix, mut rhs) = (vec![], vec![]);
    let mut rows = Vec::with_capacity(n);
    for r in 0..n {
        for (&(_, col), terms) in st.a.range((r, 0)..(r + 1, 0)) {
            matrix.extend(terms.iter().map(|(&s, &v)| (v, s, col as u32)));
        }
        if let Some(terms) = st.b.get(&r) {
            rhs.extend(terms.iter().map(|(&s, &v)| (v, s, 0)));
        }
        rows.push((matrix.len() as u32, rhs.len() as u32));
    }
    let mut initial = vec![0.0; n + 1];
    for (&k, &v) in &c.initial {
        initial[k] = v;
    }
    lte.remove(0);
    let positions = st.a.keys().map(|&(r, c)| r * n + c).collect();
    programs[CONST].run(&mut memory);
    Ok(Compiled {
        circuit: c,
        cfg,
        n,
        nodes,
        nonlinear,
        programs,
        memory,
        at: [at_sw, at_g, at_j, at_x],
        currents: nj,
        caps,
        inductors,
        cores: common,
        switches,
        drivers,
        sources,
        loops: formula::Formulas::new(&formulas, env("LOHUWIKA_FORMULAS", "interpreter")),
        formulas,
        devices,
        charges: nq,
        lte,
        initial,
        probes,
        check: Arc::new(Check {
            matrix,
            rhs,
            rows,
            x: at_x,
        }),
        team,
        positions,
        basis: st.basis,
        weak,
        step_code,
    })
}

/// Compile and run; also gives the time of the compilation. The rows go to `rows` as from [`super::transient::run_rows`]; after
/// [`Stop::Unsupported`] they are part of an unfinished run and must be dropped. `warning`
/// gets [`SimResult::warning`] also after [`Stop::Failed`] (as `transient::run_rows`).
pub(super) fn run(
    c: &Circuit,
    cfg: &Settings,
    warning: &mut String,
    rows: &mut Rows<'_>,
) -> Result<(SimResult, Duration), Stop> {
    let begin = Instant::now();
    let compiled = build(c, cfg, None)?;
    let native = compiled.programs[ITER].is_native();
    let mut result = SimResult {
        nodes: c.names.clone(),
        currents: c.current_names(),
        backend: if native { "machine code" } else { "table" }.into(),
        threads: compiled.team.as_ref().map_or(1, |t| t.parts.len()),
        interpreted: compiled.loops.reason,
        ..SimResult::default()
    };
    let plan = begin.elapsed();
    let ran = run::run(compiled, &mut result, rows);
    if !matches!(ran, Err(Stop::Unsupported(_))) {
        warning.clone_from(&result.warning);
    }
    ran?;
    Ok((result, plan))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_changes_only_beyond_its_hysteresis() {
        let s = Switch {
            p: 1,
            m: 0,
            siemens: [0.0, 1.0],
            threshold: 2.0,
            hysteresis: 0.5,
            initial: false,
            settles: false,
            driven: false,
        };
        // On stays down to 1.5, off stays up to 2.5.
        assert!(s.wants(true, 1.5) && !s.wants(true, 1.499));
        assert!(!s.wants(false, 2.5) && s.wants(false, 2.501));
        assert_eq!((s.level(true), s.level(false)), (1.5, 2.5));
    }

    #[test]
    fn the_random_numbers_repeat_from_a_seed_and_stay_in_the_unit_range() {
        // By hand from state 1: 1 ^ (1 << 13) = 8193, 8193 ^ (8193 >> 7 = 64) = 8257,
        // 8257 ^ (8257 << 17) = 1082269761. The value is its upper 53 bits:
        // (1082269761 >> 11 = 528452) / 2^53.
        let mut state = 1;
        let first = random(&mut state);
        assert_eq!(
            (first, state),
            (528_452.0 / 9_007_199_254_740_992.0, 1_082_269_761)
        );
        for _ in 0..1000 {
            let x = random(&mut state);
            assert!((0.0..1.0).contains(&x), "{x}");
        }
        // xorshift never leaves 0.
        let mut zero = 0;
        assert_eq!((random(&mut zero), zero), (0.0, 0));
    }
}
