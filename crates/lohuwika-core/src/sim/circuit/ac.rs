// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Small-signal analysis (LoHuWiKa#065): every device linear at the operating point, then one
//! complex system `(G + s C) x = b` per frequency.
//!
//! The unknowns are those of the transient: node voltages without ground, then the branch
//! currents of the inductors and voltage sources in device order. A device describes itself
//! once, as currents between its terminals ([`Flow`]) and entries of its branch row; the matrix
//! and the pin currents both come from this description.
//!
//! Sources, time and the slots of state machines are constant: they have no small-signal part.
//! Only the stimulus drives the circuit. Time is just after 0 ([`RUNNING`]): the circuit runs.

use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::fmt;
use std::sync::Arc;

use lohuwika_math::complex::Complex;

use super::device::{junction_charge, limited_exp_slope, Device, Kind, Term, GMIN};
use super::pin_current::junction_terminals;
use super::settings::Settings;
use super::transient::{behaviour, bias_point, branch_unknowns, diode_law, v_at, Bias, Controls};
use super::{BehaviourGrad, Circuit};
use crate::error::{invalid, Error, Result};
use crate::magnetics::FerriteBead;
use crate::sim::complex_lu::ComplexLu;

/// A pivot below this part of the terms it is the sum of is only their rounding.
pub(super) const CANCELLED: f64 = 1e-15;

/// Time in s for expressions. Not 0: `time > 0 ? <law> : <start value>` must give the law, not
/// the source that holds the start value for the operating point (LoHuWiKa#301).
const RUNNING: f64 = f64::MIN_POSITIVE;

/// Admittance between the first two terminals of a device at a frequency in Hz.
pub type Admittance = Box<dyn Fn(f64) -> Complex>;

/// Where the small-signal form of a device comes from.
#[derive(Default)]
pub(crate) enum SmallSignal {
    /// The derivative of its large-signal law.
    #[default]
    Law,
    /// As `Law`, with this exact gradient. The transient must not see it: it keeps its
    /// differences, and so its bits.
    Gradient(BehaviourGrad),
    /// A function of the frequency instead of the law.
    Admittance(Admittance),
    /// Resistor or inductor of a ferrite bead: its impedance times a factor (LoHuWiKa#316).
    Bead(Arc<Bead>),
    /// The model with this name has none.
    Missing(String),
}

/// Ferrite bead made of an inductor and a parallel resistor.
pub(crate) struct Bead {
    tables: FerriteBead,
    /// Device index of the inductor; its current is the DC current of the bead.
    inductor: usize,
    /// Henries and ohms that the tables belong to.
    nominal: [f64; 2],
}

/// Why there is no small-signal result.
#[derive(Debug, Clone, PartialEq)]
pub enum AcError {
    /// No operating point: largest scaled update of the last Newton iteration, and its node or
    /// branch.
    NotConverged {
        /// As in [`OpOutcome::NotConverged`](super::OpOutcome::NotConverged).
        residual: f64,
        /// Node name or branch probe name.
        at: String,
    },
    /// The device cannot be made linear at the operating point.
    NoModel {
        /// Device index.
        device: usize,
        /// Name of its model.
        model: String,
    },
    /// The system has no unique solution at this frequency.
    Singular {
        /// Frequency in Hz.
        hz: f64,
    },
    /// Any other error, for example invalid settings.
    Other(Error),
}

impl From<Error> for AcError {
    fn from(e: Error) -> Self {
        Self::Other(e)
    }
}

impl fmt::Display for AcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotConverged { residual, at } => write!(
                f,
                "operating point did not converge (largest update {residual} at node {at})"
            ),
            Self::NoModel { device, model } => {
                write!(
                    f,
                    "device {device} (model {model}) has no small-signal model"
                )
            }
            Self::Singular { hz } => write!(f, "singular matrix at {hz} Hz"),
            Self::Other(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for AcError {}

/// Part of a coefficient that depends on the frequency in its own way.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Special {
    /// `gain * exp(-s seconds)`
    Delay { gain: f64, seconds: f64 },
    /// `sign` times the [`Admittance`] of a device.
    Form { device: usize, sign: f64 },
}

/// `g + s c`, or a [`Special`] one.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Coefficient {
    Fixed { g: f64, c: f64 },
    Special(Special),
}

fn g(g: f64) -> Coefficient {
    Coefficient::Fixed { g, c: 0.0 }
}

fn c(c: f64) -> Coefficient {
    Coefficient::Fixed { g: 0.0, c }
}

impl std::ops::Neg for Coefficient {
    type Output = Self;
    fn neg(self) -> Self {
        match self {
            Self::Fixed { g, c } => Self::Fixed { g: -g, c: -c },
            Self::Special(Special::Delay { gain, seconds }) => Self::Special(Special::Delay {
                gain: -gain,
                seconds,
            }),
            Self::Special(Special::Form { device, sign }) => Self::Special(Special::Form {
                device,
                sign: -sign,
            }),
        }
    }
}

/// Current from one terminal of a device through it to another one:
/// `coefficient * x[column]`. Terminals 0 to 3 are `a`, `b`, `c`, `d`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Flow {
    from: usize,
    to: usize,
    column: usize,
    coefficient: Coefficient,
}

/// The parts of one device in the system.
#[derive(Debug, Default)]
struct Parts {
    flows: Vec<Flow>,
    /// Entries of its branch row: column and coefficient.
    row: Vec<(usize, Coefficient)>,
}

impl Parts {
    /// `coefficient` times the voltage of `node` flows from one terminal to another.
    fn by_node(&mut self, [from, to]: [usize; 2], node: usize, coefficient: Coefficient) {
        if node > 0 {
            self.flows.push(Flow {
                from,
                to,
                column: node - 1,
                coefficient,
            });
        }
    }

    /// Admittance between two terminals of the device with `nodes`.
    fn conduct(&mut self, nodes: [usize; 4], ends: [usize; 2], y: Coefficient) {
        self.by_node(ends, nodes[ends[0]], y);
        self.by_node(ends, nodes[ends[1]], -y);
    }

    /// Value of a node in the branch row.
    fn row_node(&mut self, node: usize, coefficient: Coefficient) {
        if node > 0 {
            self.row.push((node - 1, coefficient));
        }
    }
}

/// Derivatives of the drain current by the voltages of drain, gate and source.
pub(super) fn mosfet_slopes(d: &Device, v: [f64; 3]) -> [f64; 3] {
    // Of the N-channel law; the P-channel law is its mirror, with the same slopes.
    let (v, threshold) = if d.kind() == Kind::Nmos {
        (v, d.p)
    } else {
        (v.map(|v| -v), -d.p)
    };
    let slopes = |[vd, vg, vs]: [f64; 3]| {
        let (k, lambda) = (d.v, d.q);
        let (ov, vds) = (vg - vs - threshold, vd - vs);
        if ov <= 0.0 {
            return [0.0; 3];
        }
        let (current, by_ov, by_vds) = if vds < ov {
            (k * (ov * vds - 0.5 * vds * vds), k * vds, k * (ov - vds))
        } else {
            (0.5 * k * ov * ov, k * ov, 0.0)
        };
        let gm = by_ov * (1.0 + lambda * vds);
        let gds = by_vds * (1.0 + lambda * vds) + current * lambda;
        [gds, gm, -gm - gds]
    };
    if v[0] < v[2] {
        // Drain and source change places, the current its sign.
        let [s, g, d] = slopes([v[2], v[1], v[0]]);
        [-d, -g, -s]
    } else {
        slopes(v)
    }
}

/// Derivatives of the current into the collector, and into the base, by the voltages of
/// collector, base and emitter.
pub(super) fn bjt_slopes(d: &Device, v: [f64; 3]) -> [[f64; 3]; 2] {
    // Both mirror signs of the PNP cancel in the derivative.
    let sign = if d.kind() == Kind::Npn { 1.0 } else { -1.0 };
    let (vbe, vbc) = (sign * (v[1] - v[2]), sign * (v[1] - v[0]));
    let (forward, forward_slope) = limited_exp_slope(vbe / d.s);
    let (reverse, reverse_slope) = limited_exp_slope(vbc / d.s);
    let (gf, gr) = (d.v * forward_slope / d.s, d.v * reverse_slope / d.s);
    let transport = d.v * (forward - reverse);
    let early = 1.0 - vbc * d.r - vbe * d.t;
    let terminals = |by_vbe: f64, by_vbc: f64| [-by_vbc, by_vbe + by_vbc, -by_vbe];
    [
        terminals(
            gf * early - transport * d.t,
            -gr * early - transport * d.r - gr / d.q,
        ),
        terminals(gf / d.p, gr / d.q),
    ]
}

/// Derivatives of the behavioural source `d` by its controls at `values`; 0 for constants.
pub(super) fn source_slopes(d: &Device, values: &mut [f64]) -> Vec<f64> {
    let mut slopes = vec![0.0; values.len()];
    if let Some(gradient) = &d.fg {
        gradient(values, &mut slopes);
    } else if let SmallSignal::Gradient(gradient) = &d.small {
        gradient(values, &mut slopes);
    } else {
        // Only a plain function is known: central differences.
        let function = behaviour(d);
        for (k, term) in d.terms.iter().enumerate() {
            if matches!(term, Term::Time | Term::Slot(_)) {
                continue;
            }
            let at = values[k];
            let step = 1e-6 * at.abs().max(1.0);
            values[k] = at + step;
            let above = function(values);
            values[k] = at - step;
            slopes[k] = (above - function(values)) / (2.0 * step);
            values[k] = at;
        }
    }
    slopes
}

/// Gradient for the small-signal analysis of an expression with more controls than
/// [`MAX_DUAL_CONTROLS`](super::MAX_DUAL_CONTROLS); `None`: the transient has an exact one.
pub(crate) fn wide_gradient<E: super::Expression>(expr: E, controls: usize) -> SmallSignal {
    use super::MAX_DUAL_CONTROLS as K;
    use crate::dual::{Dual, Scalar};
    if controls <= K {
        return SmallSignal::Law;
    }
    SmallSignal::Gradient(Box::new(move |x: &[f64], slopes: &mut [f64]| {
        let mut value = 0.0;
        for first in (0..x.len()).step_by(K) {
            let mut vars: Vec<Dual<K>> = x.iter().map(|&x| Dual::constant(x)).collect();
            for (k, var) in vars[first..].iter_mut().take(K).enumerate() {
                var.d[k] = 1.0;
            }
            let r = expr.eval::<Dual<K>>(&vars);
            for (to, from) in slopes[first..].iter_mut().zip(r.d) {
                *to = from;
            }
            value = r.value();
        }
        value
    }))
}

/// Name of the model of a device that has no other name.
fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::R => "resistor",
        Kind::C => "capacitor",
        Kind::L => "inductor",
        Kind::V => "voltage source",
        Kind::I => "current source",
        Kind::D => "diode",
        Kind::Nmos => "nmos",
        Kind::Pmos => "pmos",
        Kind::Npn => "npn",
        Kind::Pnp => "pnp",
        Kind::Sw => "switch",
        Kind::Drv => "gate driver",
        Kind::Led => "led",
        Kind::Bi | Kind::Bv => "expression",
        Kind::Charge => "charge",
    }
}

/// Column of a result: a sum of unknowns, plus a current of the stimulus.
#[derive(Debug, Default)]
struct Column {
    parts: Vec<(usize, Coefficient)>,
    /// Current sources whose stimulus is a part, with the sign.
    sources: Vec<(usize, f64)>,
}

/// A circuit made linear at its operating point, from [`Circuit::small_signal`].
///
/// The system is `A(s) x = b` with `A(s) = G + s C` plus the parts of delays and of
/// [`Admittance`]s. Unknown `k` is the voltage of the node `k + 1` for `k < nodes`, then a
/// branch current.
pub struct Linear<'a> {
    pub(super) circuit: &'a Circuit,
    /// Operating point: the unknowns.
    pub(super) bias: Bias,
    /// Unknown of the branch current per device.
    pub(super) branch: Vec<usize>,
    /// Entries (row, column), and their `g + s c`.
    at: Vec<(usize, usize)>,
    fixed: Vec<(f64, f64)>,
    /// Sums of the magnitudes of the terms in `fixed`: the scale of its rounding.
    pub(super) sizes: Vec<(f64, f64)>,
    /// Entry and part, added to the entry.
    special: Vec<(usize, Special)>,
    /// Results after the node voltages, as [`Circuit::current_names`].
    columns: Vec<Column>,
}

impl<'a> Linear<'a> {
    fn new(circuit: &'a Circuit, bias: Bias) -> std::result::Result<Self, AcError> {
        let mut linear = Self {
            circuit,
            branch: branch_unknowns(circuit),
            bias,
            at: Vec::new(),
            fixed: Vec::new(),
            sizes: Vec::new(),
            special: Vec::new(),
            columns: Vec::new(),
        };
        let mut index = BTreeMap::new();
        let mut own: Vec<Parts> = Vec::with_capacity(circuit.devices.len());
        let mut junctions = circuit.junctions.iter().peekable();
        for (k, d) in circuit.devices.iter().enumerate() {
            let mut parts = Parts::default();
            let missing = |model: &str| AcError::NoModel {
                device: k,
                model: model.to_owned(),
            };
            if let SmallSignal::Missing(model) = &d.small {
                return Err(missing(model));
            }
            linear.device(k, d, &mut parts);
            while let Some(j) = junctions.next_if(|j| j.part == k) {
                let x = &linear.bias.x;
                let (_, farads) = junction_charge(j, v_at(x, j.a) - v_at(x, j.b));
                let (anode, cathode) = junction_terminals(j, d.kind());
                parts.by_node([anode, cathode], j.a, c(farads));
                parts.by_node([anode, cathode], j.b, c(-farads));
            }
            let coefficients = parts.flows.iter().map(|f| f.coefficient);
            let finite = |y: Coefficient| match y {
                Coefficient::Fixed { g, c } => g.is_finite() && c.is_finite(),
                Coefficient::Special(_) => true,
            };
            if !coefficients
                .chain(parts.row.iter().map(|r| r.1))
                .all(finite)
            {
                // A vertical slope at the operating point, for example sqrt(v) at 0 V.
                return Err(missing(kind_name(d.kind())));
            }
            let nodes = [d.a, d.b, d.c, d.d];
            for f in &parts.flows {
                for (end, y) in [(f.from, f.coefficient), (f.to, -f.coefficient)] {
                    if nodes[end] > 0 {
                        linear.add(&mut index, nodes[end] - 1, f.column, y);
                    }
                }
            }
            for &(column, y) in &parts.row {
                linear.add(&mut index, linear.branch[k], column, y);
            }
            own.push(parts);
        }
        for m in &circuit.couplings {
            let (one, two) = (linear.branch[m.l1], linear.branch[m.l2]);
            linear.add(&mut index, one, two, c(-m.m));
            linear.add(&mut index, two, one, c(-m.m));
        }
        for core in &circuit.cores {
            let henries = core.curve.inductance(linear.common_amps(core));
            for (me, turns) in core.windings() {
                for (other, t) in core.windings() {
                    let (row, column) = (linear.branch[me], linear.branch[other]);
                    linear.add(&mut index, row, column, c(-henries * turns * t));
                }
            }
        }
        // A row or column without an entry stays: the matrix is singular then.
        for (k, d) in circuit.devices.iter().enumerate() {
            if d.is_probed() {
                let mut column = Column::default();
                column.terminal(d, k, &own[k], 0);
                linear.columns.push(column);
            }
        }
        for pin in &circuit.pins {
            let mut column = Column::default();
            for (k, terminal, _) in &pin.terminals {
                column.terminal(&circuit.devices[*k], *k, &own[*k], *terminal as usize);
            }
            linear.columns.push(column);
        }
        Ok(linear)
    }

    /// Add `y` to the entry of `row` and `column`.
    fn add(
        &mut self,
        index: &mut BTreeMap<(usize, usize), usize>,
        row: usize,
        column: usize,
        y: Coefficient,
    ) {
        let entry = *index.entry((row, column)).or_insert_with(|| {
            self.at.push((row, column));
            self.fixed.push((0.0, 0.0));
            self.sizes.push((0.0, 0.0));
            self.at.len() - 1
        });
        match y {
            Coefficient::Fixed { g, c } => {
                self.fixed[entry].0 += g;
                self.fixed[entry].1 += c;
                self.sizes[entry].0 += g.abs();
                self.sizes[entry].1 += c.abs();
            }
            Coefficient::Special(s) => self.special.push((entry, s)),
        }
    }

    /// The parts of device `k` without its junction charges. The match has no default: a new
    /// kind of device needs its small-signal form here.
    fn device(&self, k: usize, d: &Device, parts: &mut Parts) {
        const AB: [usize; 2] = [0, 1];
        const CB: [usize; 2] = [2, 1];
        const CD: [usize; 2] = [2, 3];
        const CA: [usize; 2] = [2, 0];
        let nodes = [d.a, d.b, d.c, d.d];
        let x = &self.bias.x[..];
        if matches!(d.small, SmallSignal::Admittance(_)) {
            let form = Special::Form {
                device: k,
                sign: 1.0,
            };
            parts.conduct(nodes, AB, Coefficient::Special(form));
            return;
        }
        let across = v_at(x, d.a) - v_at(x, d.b);
        let is_branch = matches!(d.kind(), Kind::L | Kind::V | Kind::Bv);
        if is_branch {
            parts.flows.push(Flow {
                from: 0,
                to: 1,
                column: self.branch[k],
                coefficient: g(1.0),
            });
            parts.row_node(d.a, g(1.0));
            parts.row_node(d.b, g(-1.0));
        }
        match d.kind() {
            Kind::R | Kind::L if matches!(d.small, SmallSignal::Bead(_)) => {
                let form = |sign| Coefficient::Special(Special::Form { device: k, sign });
                if d.kind() == Kind::R {
                    parts.conduct(nodes, AB, form(1.0));
                } else {
                    parts.row.push((self.branch[k], form(-1.0)));
                }
            }
            Kind::R => parts.conduct(nodes, AB, g(1.0 / d.v)),
            Kind::C => parts.conduct(nodes, AB, c(d.v)),
            Kind::L => {
                let i = self.branch[k];
                parts.row.push((i, c(-self.henries(k))));
            }
            // Only the stimulus is left of a source.
            Kind::V | Kind::I => {}
            Kind::D => parts.conduct(nodes, AB, g(diode_law(d, across).1 + GMIN)),
            Kind::Led => parts.conduct(nodes, AB, g(d.led.siemens(across) + GMIN)),
            Kind::Nmos | Kind::Pmos => {
                let controls = [d.a, d.c, d.b];
                let slopes = mosfet_slopes(d, controls.map(|n| v_at(x, n)));
                for (node, slope) in controls.into_iter().zip(slopes) {
                    parts.by_node(AB, node, g(slope));
                }
                parts.conduct(nodes, AB, g(GMIN));
            }
            Kind::Npn | Kind::Pnp => {
                let controls = [d.a, d.c, d.b];
                let slopes = bjt_slopes(d, controls.map(|n| v_at(x, n)));
                for (ends, slopes) in [AB, CB].into_iter().zip(slopes) {
                    for (node, slope) in controls.into_iter().zip(slopes) {
                        parts.by_node(ends, node, g(slope));
                    }
                }
                for ends in [CB, AB, CA] {
                    parts.conduct(nodes, ends, g(GMIN));
                }
            }
            Kind::Sw => {
                let ohms = if self.bias.on[k] { d.v } else { d.p };
                parts.conduct(nodes, AB, g(1.0 / ohms));
            }
            Kind::Drv => {
                let on = self.bias.on[k];
                parts.conduct(nodes, CD, g(if on { 1.0 / d.v } else { GMIN }));
                parts.conduct(nodes, CB, g(if on { GMIN } else { 1.0 / d.p }));
                parts.conduct(nodes, AB, g(GMIN));
            }
            Kind::Bi | Kind::Bv | Kind::Charge => {
                let ctl = Controls {
                    branch: &self.branch,
                    drivers: &[],
                    drives: &[],
                    past: None,
                    slots: &self.bias.slots,
                };
                let value = |&term: &Term| ctl.value(x, term, RUNNING);
                let mut values: Vec<f64> = d.terms.iter().map(value).collect();
                let slopes = source_slopes(d, &mut values);
                for (&term, slope) in d.terms.iter().zip(slopes) {
                    let column = match term {
                        Term::Node(0) | Term::Time | Term::Slot(_) => continue,
                        Term::Node(n) => n - 1,
                        Term::Current(device) => self.branch[device],
                    };
                    if d.kind() == Kind::Bv {
                        let y = match d.delay {
                            Some((_, seconds)) => Coefficient::Special(Special::Delay {
                                gain: -slope,
                                seconds,
                            }),
                            None => g(-slope),
                        };
                        parts.row.push((column, y));
                    } else {
                        // Charge: i = jw sum dq/dv_k v_k (LoHuWiKa#216).
                        let charge = d.kind() == Kind::Charge;
                        parts.flows.push(Flow {
                            from: 0,
                            to: 1,
                            column,
                            coefficient: if charge { c(slope) } else { g(slope) },
                        });
                    }
                }
                if d.kind() == Kind::Bi {
                    parts.conduct(nodes, AB, g(GMIN));
                }
            }
        }
    }

    /// Inductance of the inductor `device` at the operating point, without bead tables.
    fn henries(&self, device: usize) -> f64 {
        let d = &self.circuit.devices[device];
        let amps = self.bias.x[self.branch[device]];
        (d.curve.as_ref()).map_or(d.v, |curve| curve.inductance(amps))
    }

    /// DC magnetising current of two saturating windings.
    fn common_amps(&self, core: &super::Core) -> f64 {
        core.amps(|l| self.bias.x[self.branch[l]])
    }

    /// DC current of a bead.
    fn bead_amps(&self, bead: &Bead) -> f64 {
        self.bias.x[self.branch[bead.inductor]]
    }

    /// Admittance of the resistor, or impedance of the inductor, of a bead at `hz`.
    pub(super) fn bead_value(&self, device: usize, bead: &Bead, hz: f64) -> Complex {
        let d = &self.circuit.devices[device];
        let factor = bead.tables.factor(hz, self.bead_amps(bead), bead.nominal);
        if d.kind() == Kind::L {
            Complex::new(0.0, 2.0 * PI * hz * d.v * factor)
        } else {
            Complex::from(1.0 / (d.v * factor))
        }
    }

    /// One text per saturating inductor and ferrite bead whose DC current lies above the last
    /// point of its table (LoHuWiKa#316), as [`SimResult::notices`](super::SimResult::notices)
    /// of a transient.
    #[must_use]
    pub fn notices(&self) -> Vec<String> {
        self.notes(true)
    }

    /// [`notices`](Self::notices) for [`poles`](Self::poles) and [`zeros`](Self::zeros), which
    /// do not use the tables of ferrite beads: only the saturating inductors.
    #[must_use]
    pub fn pole_zero_notices(&self) -> Vec<String> {
        self.notes(false)
    }

    fn notes(&self, beads: bool) -> Vec<String> {
        let mut out = Vec::new();
        for core in &self.circuit.cores {
            let amps = self.common_amps(core);
            let beyond = core.curve.beyond_table(amps);
            out.extend(beyond.then(|| core.curve.notice(amps)));
        }
        for (k, d) in self.circuit.devices.iter().enumerate() {
            match (&d.small, &d.curve) {
                (SmallSignal::Bead(b), _) if beads && b.inductor == k => {
                    out.extend(b.tables.notice(self.bead_amps(b)));
                }
                (SmallSignal::Bead(_), _) if beads => {}
                (_, None) => {}
                (_, Some(curve)) => {
                    let amps = self.bias.x[self.branch[k]];
                    out.extend(curve.beyond_table(amps).then(|| curve.notice(amps)));
                }
            }
        }
        out
    }

    fn special_value(&self, part: Special, s: Complex) -> Complex {
        match part {
            Special::Delay { gain, seconds } => {
                let turns = s.im * seconds / (2.0 * PI);
                let size = gain * lohuwika_math::exp(-s.re * seconds);
                Complex::polar(size, (turns % 1.0) * -360.0)
            }
            Special::Form { device, sign } => match &self.circuit.devices[device].small {
                SmallSignal::Admittance(form) => form(s.im / (2.0 * PI)) * sign,
                SmallSignal::Bead(bead) => self.bead_value(device, bead, s.im / (2.0 * PI)) * sign,
                _ => Complex::ZERO,
            },
        }
    }

    fn value(&self, y: Coefficient, s: Complex) -> Complex {
        match y {
            Coefficient::Fixed { g, c } => Complex::from(g) + s * c,
            Coefficient::Special(part) => self.special_value(part, s),
        }
    }

    /// Unknowns of a voltage source between two nets: its nodes and its current.
    pub(super) fn floating_source(&self, device: usize) -> Option<[usize; 3]> {
        let d = self.circuit.devices.get(device)?;
        let floats = d.kind() == Kind::V && d.a > 0 && d.b > 0;
        floats.then(|| [d.a - 1, d.b - 1, self.branch[device]])
    }

    /// Number of unknowns.
    #[must_use]
    pub fn unknowns(&self) -> usize {
        self.bias.x.len()
    }

    /// The unknowns of the operating point.
    #[must_use]
    pub fn operating_point(&self) -> &[f64] {
        &self.bias.x
    }

    /// Row and column of every entry of the matrix; each pair once, in a fixed order.
    #[must_use]
    pub fn entries(&self) -> &[(usize, usize)] {
        &self.at
    }

    /// `g` and `c` of every entry `g + s c`; `None` with a delay, an [`Admittance`] or a ferrite
    /// bead with tables in the circuit, whose matrix is no polynomial of `s`.
    #[must_use]
    pub fn pencil(&self) -> Option<&[(f64, f64)]> {
        self.special.is_empty().then_some(&self.fixed[..])
    }

    /// `g + s c` of every entry, each with the scale of its rounding, as [`pencil`](Self::pencil)
    /// but with the plain elements of ferrite beads instead of their tables. `None` with a delay
    /// or an [`Admittance`].
    pub(super) fn plain_pencil(&self) -> Option<Vec<[(f64, f64); 2]>> {
        let fixed = self.fixed.iter().zip(&self.sizes);
        let mut values: Vec<_> = fixed.map(|(&value, &size)| [value, size]).collect();
        for &(entry, part) in &self.special {
            let Special::Form { device, sign } = part else {
                return None;
            };
            let d = &self.circuit.devices[device];
            if !matches!(d.small, SmallSignal::Bead(_)) {
                return None;
            }
            let [value, size] = &mut values[entry];
            if d.kind() == Kind::L {
                let henries = self.henries(device);
                value.1 += sign * henries;
                size.1 += henries.abs();
            } else {
                value.0 += sign / d.v;
                size.0 += (1.0 / d.v).abs();
            }
        }
        Some(values)
    }

    /// Values of the [`entries`](Self::entries) at the complex frequency `s` in rad/s.
    pub fn matrix(&self, s: Complex, values: &mut Vec<Complex>) {
        values.clear();
        let fixed = self.fixed.iter();
        values.extend(fixed.map(|&(g, c)| Complex::from(g) + s * c));
        for &(entry, part) in &self.special {
            values[entry] += self.special_value(part, s);
        }
    }

    /// Right-hand side of a voltage or current source `device` with the small signal `value`.
    ///
    /// # Errors
    /// `ac: device <k> is no voltage or current source`
    pub fn drive(&self, device: usize, value: Complex, rhs: &mut [Complex]) -> Result<()> {
        match self.circuit.devices.get(device) {
            Some(d) if d.kind() == Kind::V => rhs[self.branch[device]] += value,
            Some(d) if d.kind() == Kind::I => {
                if d.a > 0 {
                    rhs[d.a - 1] -= value;
                }
                if d.b > 0 {
                    rhs[d.b - 1] += value;
                }
            }
            _ => {
                return invalid(format!(
                    "ac: device {device} is no voltage or current source"
                ))
            }
        }
        Ok(())
    }

    /// Small signal of every node without ground, then of every current of
    /// [`Circuit::current_names`], for each of `frequencies` in Hz. `row` takes the frequency
    /// and the values; they are gone after the call.
    ///
    /// # Errors
    /// [`AcError::Singular`] at the first frequency without a solution; the rows before it are
    /// given out. [`AcError::Other`]: `stimulus` names a device that is no source.
    pub fn sweep(
        &self,
        stimulus: &[(usize, Complex)],
        frequencies: &[f64],
        row: &mut dyn FnMut(f64, &[Complex]),
    ) -> std::result::Result<(), AcError> {
        let n = self.unknowns();
        let mut rhs = vec![Complex::ZERO; n];
        for &(device, value) in stimulus {
            self.drive(device, value, &mut rhs)?;
        }
        let mut system = System::new(self)?;
        let nodes = self.circuit.names.len() - 1;
        let (mut x, mut out) = (Vec::new(), Vec::new());
        for &hz in frequencies {
            let s = system.factor(hz)?;
            x.clone_from(&rhs);
            system.solve(&mut x)?;
            out.clear();
            out.extend_from_slice(&x[..nodes]);
            for column in &self.columns {
                let mut sum = Complex::ZERO;
                for &(unknown, y) in &column.parts {
                    sum += self.value(y, s) * x[unknown];
                }
                for &(source, sign) in &column.sources {
                    let own = stimulus.iter().filter(|(device, _)| *device == source);
                    own.for_each(|(_, value)| sum += *value * sign);
                }
                out.push(sum);
            }
            row(hz, &out);
        }
        Ok(())
    }
}

/// The matrix of a [`Linear`] with its factors at one frequency.
pub(super) struct System<'a> {
    linear: &'a Linear<'a>,
    lu: ComplexLu,
    values: Vec<Complex>,
    hz: f64,
}

impl<'a> System<'a> {
    pub(super) fn new(linear: &'a Linear<'a>) -> Result<Self> {
        Ok(Self {
            linear,
            lu: ComplexLu::new(linear.unknowns(), &linear.at)?,
            values: Vec::new(),
            hz: 0.0,
        })
    }

    /// Factor the matrix at the frequency `hz`; returns `s`.
    pub(super) fn factor(&mut self, hz: f64) -> std::result::Result<Complex, AcError> {
        self.hz = hz;
        let s = Complex::new(0.0, 2.0 * PI * hz);
        self.linear.matrix(s, &mut self.values);
        match self.lu.factor(&self.values) {
            Ok(least) if least > CANCELLED => Ok(s),
            _ => Err(AcError::Singular { hz }),
        }
    }

    /// Solve in place at the frequency of the last [`factor`](Self::factor).
    pub(super) fn solve(&mut self, x: &mut [Complex]) -> std::result::Result<(), AcError> {
        self.lu.solve(x);
        if x.iter().all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(AcError::Singular { hz: self.hz })
        }
    }
}

impl System<'_> {
    /// One step of iterative refinement: solve again for what is left of `b - A x`. An `x` that
    /// is only rounding of the factors gets smaller by many decades, a real one stays.
    pub(super) fn refine(
        &mut self,
        b: &[Complex],
        x: &mut [Complex],
    ) -> std::result::Result<(), AcError> {
        let mut rest = b.to_vec();
        for (&(row, column), &a) in self.linear.at.iter().zip(&self.values) {
            rest[row] -= a * x[column];
        }
        self.solve(&mut rest)?;
        for (x, part) in x.iter_mut().zip(rest) {
            *x += part;
        }
        Ok(())
    }

    /// Bound for the terms that a result is the sum of: `|way| |A| |x|`, with the solution `x`
    /// and the solution `way` of the transposed system for this result. A result far below it
    /// is only their rounding.
    pub(super) fn terms(&self, way: &[Complex], x: &[Complex]) -> f64 {
        let entries = self.linear.at.iter().zip(&self.values);
        entries
            .map(|(&(row, column), a)| way[row].abs() * a.abs() * x[column].abs())
            .sum()
    }

    /// Solve with the transposed matrix, as [`solve`](Self::solve).
    pub(super) fn solve_transposed(
        &mut self,
        x: &mut [Complex],
    ) -> std::result::Result<(), AcError> {
        self.lu.solve_transposed(x);
        if x.iter().all(|x| x.is_finite()) {
            Ok(())
        } else {
            Err(AcError::Singular { hz: self.hz })
        }
    }
}

impl Column {
    /// Add the current into `terminal` of the device `k`.
    fn terminal(&mut self, d: &Device, k: usize, parts: &Parts, terminal: usize) {
        for f in &parts.flows {
            if f.from == terminal {
                self.parts.push((f.column, f.coefficient));
            } else if f.to == terminal {
                self.parts.push((f.column, -f.coefficient));
            }
        }
        if d.kind() == Kind::I && terminal < 2 {
            self.sources
                .push((k, if terminal == 0 { 1.0 } else { -1.0 }));
        }
    }
}

impl Circuit {
    /// The circuit made linear at its DC operating point (LoHuWiKa#065).
    ///
    /// The operating point is that of [`operating_point`](Self::operating_point), with every
    /// switch in the state its control voltage asks for. State machines keep the state they
    /// have there.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// use lohuwika_math::complex::Complex;
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform::default(), "").unwrap();
    /// let source = c.devices() - 1;
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6 / (2.0 * std::f64::consts::PI)).unwrap();
    /// let linear = c.small_signal(&Settings::default()).unwrap();
    /// let mut out = Vec::new();
    /// let drive = [(source, Complex::ONE)];
    /// linear.sweep(&drive, &[1e3], &mut |_, row| out.push(row[1])).unwrap();
    /// // The corner of the low-pass: 1 / (1 + j).
    /// assert!((out[0] - Complex::new(0.5, -0.5)).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// [`AcError::NotConverged`], [`AcError::NoModel`], or an error of [`run`](Self::run) as
    /// [`AcError::Other`].
    pub fn small_signal(&self, settings: &Settings) -> std::result::Result<Linear<'_>, AcError> {
        match bias_point(self, settings)? {
            Ok(bias) => Linear::new(self, bias),
            Err((residual, unknown)) => Err(AcError::NotConverged {
                residual,
                at: self.unknown_name(unknown),
            }),
        }
    }

    /// Give the device added last the `admittance` between its first two terminals in the
    /// small-signal analysis, instead of the derivative of its law. For models that depend on
    /// the frequency in a way no `g + s c` describes.
    ///
    /// # Errors
    /// No device, or one with a branch current (inductor, voltage source).
    pub fn small_signal_admittance(&mut self, admittance: Admittance) -> Result<()> {
        match self.devices.last_mut() {
            Some(d) if !matches!(d.kind(), Kind::L | Kind::V | Kind::Bv) => {
                d.small = SmallSignal::Admittance(admittance);
                Ok(())
            }
            _ => invalid("small-signal admittance needs a last device without branch current"),
        }
    }

    /// Use the tables of a ferrite bead in the small-signal analysis (LoHuWiKa#316). The bead is
    /// the inductor `inductor` parallel to the resistor `resistor` (device indices). The
    /// impedance of both is multiplied by one factor, so that `nominal` henries parallel to
    /// `nominal` ohms have the magnitude of `tables` at the DC current of the inductor; the phase
    /// stays that of the two elements. Below the first and above the last frequency of the table
    /// the factor there holds. Every other analysis keeps the plain elements.
    ///
    /// ```
    /// use lohuwika_core::magnetics::FerriteBead;
    /// use lohuwika_core::sim::circuit::{Circuit, Settings};
    /// use lohuwika_math::complex::Complex;
    /// let mut c = Circuit::new();
    /// c.current("0", "a", 1.0).unwrap();
    /// c.inductor("a", "0", 0.5e-6, "").unwrap();
    /// c.resistor("a", "0", 120.0).unwrap();
    /// let table = [(1e6, 5.0), (100e6, 105.0)];
    /// let bead = FerriteBead::new("fb", &table, &[(0.0, 105.0), (1.0, 15.0)], 100e6).unwrap();
    /// c.ferrite_bead(1, 2, bead, [0.5e-6, 120.0]).unwrap();
    /// let linear = c.small_signal(&Settings::default()).unwrap();
    /// let mut ohms = 0.0;
    /// let one_amp = [(0, Complex::ONE)];
    /// linear.sweep(&one_amp, &[100e6], &mut |_, row| ohms = row[0].abs()).unwrap();
    /// assert!((ohms - 15.0).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// Other kinds of devices, or nominal values that are not positive and finite; nothing
    /// changed.
    pub fn ferrite_bead(
        &mut self,
        inductor: usize,
        resistor: usize,
        tables: FerriteBead,
        nominal: [f64; 2],
    ) -> Result<()> {
        let is = |k: usize, kind| self.devices.get(k).is_some_and(|d| d.kind() == kind);
        if !(is(inductor, Kind::L) && is(resistor, Kind::R)) {
            return invalid("ferrite_bead needs an inductor and a resistor");
        }
        if !nominal.iter().all(|&v| super::positive(v)) {
            return invalid("ferrite_bead needs positive finite nominal values");
        }
        let bead = Arc::new(Bead {
            tables,
            inductor,
            nominal,
        });
        for k in [inductor, resistor] {
            self.devices[k].small = SmallSignal::Bead(Arc::clone(&bead));
        }
        Ok(())
    }

    /// Declare that the device added last has no small-signal form;
    /// [`small_signal`](Self::small_signal) then fails and names `model`.
    ///
    /// # Errors
    /// No device.
    pub fn no_small_signal(&mut self, model: &str) -> Result<()> {
        match self.devices.last_mut() {
            Some(d) => {
                d.small = SmallSignal::Missing(model.to_owned());
                Ok(())
            }
            None => invalid("no_small_signal needs a device"),
        }
    }

    /// Name given to a device by [`no_small_signal`](Self::no_small_signal).
    #[must_use]
    pub fn small_signal_name(&self, device: usize) -> Option<&str> {
        match &self.devices.get(device)?.small {
            SmallSignal::Missing(model) => Some(model),
            _ => None,
        }
    }

    /// Exact gradient of the behavioural source added last, only for the small-signal analysis:
    /// the transient keeps its differences. A source that has a gradient keeps that one.
    ///
    /// # Errors
    /// The last device is no behavioural source.
    pub fn small_signal_gradient(&mut self, gradient: BehaviourGrad) -> Result<()> {
        match self.devices.last_mut() {
            Some(d) if matches!(d.kind(), Kind::Bi | Kind::Bv) => {
                d.small = SmallSignal::Gradient(gradient);
                Ok(())
            }
            _ => invalid("small-signal gradient needs a behavioural source as last device"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::pin_current::Solved;
    use super::super::transient::Scratch;
    use super::super::{BjtParams, DiodeParams, GateDriver, LedCurve, Waveform, Winding};
    use super::*;
    use crate::dual::Scalar;
    use crate::magnetics::InductorCurve;

    /// The matrix of `c` at `s = 0` and its capacitances against central differences of the
    /// currents and charges the transient uses, at the unknowns `x`.
    fn check(c: &Circuit, x: &[f64], on: bool, what: &str) {
        let n = x.len();
        let bias = Bias {
            x: x.to_vec(),
            on: vec![on; c.devices.len()],
            slots: c.slots.clone(),
        };
        let linear = Linear::new(c, bias).expect("linear");
        let branch = branch_unknowns(c);
        // Currents out of every node and the branch equations, without and with storage.
        let equations = |x: &[f64]| {
            let ctl = || Controls {
                branch: &branch,
                drivers: &[],
                drives: &[],
                past: None,
                slots: &c.slots,
            };
            let solved = Solved {
                ctl: ctl(),
                guess: x,
                x,
                t: 0.0,
                on: &|_| on,
                cap: &|_| 0.0,
                charge: &|_, _| 0.0,
                rate: 0.0,
                exact: true,
            };
            let (mut amps, mut charge) = (vec![0.0; n + 1], vec![0.0; n + 1]);
            for (k, d) in c.devices.iter().enumerate() {
                let into = solved.device(k, d, &mut Scratch::default());
                for (node, i) in [d.a, d.b, d.c, d.d].into_iter().zip(into) {
                    amps[node] += i;
                }
                let v = v_at(x, d.a) - v_at(x, d.b);
                if branch[k] == usize::MAX {
                    if d.kind() == Kind::C {
                        charge[d.a] += d.v * v;
                        charge[d.b] -= d.v * v;
                    }
                    continue;
                }
                let row = branch[k] + 1;
                amps[row] = v;
                if d.kind() == Kind::Bv {
                    let values: Vec<f64> =
                        d.terms.iter().map(|&t| ctl().value(x, t, 0.0)).collect();
                    amps[row] -= behaviour(d)(&values);
                }
                if d.kind() == Kind::L {
                    let i = x[branch[k]];
                    charge[row] -= d.curve.as_ref().map_or(d.v * i, |curve| curve.flux(i));
                }
            }
            for m in &c.couplings {
                charge[branch[m.l1] + 1] -= m.m * x[branch[m.l2]];
                charge[branch[m.l2] + 1] -= m.m * x[branch[m.l1]];
            }
            for core in &c.cores {
                let phi = core.curve.flux(core.amps(|l| x[branch[l]]));
                for (l, turns) in core.windings() {
                    charge[branch[l] + 1] -= turns * phi;
                }
            }
            for j in &c.junctions {
                let (q, _) = junction_charge(j, v_at(x, j.a) - v_at(x, j.b));
                charge[j.a] += q;
                charge[j.b] -= q;
            }
            (amps, charge)
        };
        let step = 1e-5;
        for column in 0..n {
            let mut moved = x.to_vec();
            moved[column] = x[column] + step;
            let above = equations(&moved);
            moved[column] = x[column] - step;
            let below = equations(&moved);
            for row in 0..n {
                let entry = linear.at.iter().position(|&e| e == (row, column));
                let (g, c) = entry.map_or((0.0, 0.0), |e| linear.fixed[e]);
                let slope = |a: &[f64], b: &[f64]| (a[row + 1] - b[row + 1]) / (2.0 * step);
                // Rounding of the difference: relative to the largest value in it.
                let floor = |a: &[f64]| 1e-14 * a[row + 1].abs() / step;
                for (name, got, a, b) in
                    [("g", g, &above.0, &below.0), ("c", c, &above.1, &below.1)]
                {
                    let want = slope(a, b);
                    assert!(
                        (got - want).abs() <= 1e-6 * want.abs() + floor(a) + 1e-22,
                        "{what} {name}({row}, {column}): {got} for {want} at {x:?}"
                    );
                }
            }
        }
    }

    /// One circuit with nodes a, b, c in this order.
    fn on_nodes(build: impl FnOnce(&mut Circuit)) -> Circuit {
        let mut c = Circuit::new();
        for node in ["a", "b", "c"] {
            c.node(node);
        }
        build(&mut c);
        c
    }

    fn diode() -> DiodeParams {
        DiodeParams {
            cjo: 20e-12,
            tt: 5e-9,
            bv: 6.0,
            ibv: 1e-3,
            ..DiodeParams::default()
        }
    }

    fn bjt() -> BjtParams {
        BjtParams {
            cje: 5e-12,
            cjc: 3e-12,
            tf: 1e-10,
            tr: 1e-8,
            vaf: 50.0,
            var: 10.0,
            ..BjtParams::default()
        }
    }

    #[test]
    fn slopes_of_the_transistors_in_every_region() {
        type Build = fn(&mut Circuit);
        let models: [(&str, f64, Build); 4] = [
            ("nmos", 1.0, |c| {
                c.nmos("a", "c", "b", 0.2, 1.5, 0.02).expect("nmos")
            }),
            ("pmos", -1.0, |c| {
                c.pmos("a", "c", "b", 0.2, -1.5, 0.02).expect("pmos")
            }),
            ("npn", 0.15, |c| {
                c.npn_model("a", "c", "b", &bjt()).expect("npn")
            }),
            ("pnp", -0.15, |c| {
                c.pnp_model("a", "c", "b", &bjt()).expect("pnp")
            }),
        ];
        // Drain, source, gate: off, linear, saturated, exchanged.
        let points = [
            [5.0, 0.2, 1.0],
            [0.7, 0.2, 5.0],
            [5.0, 0.1, 4.0],
            [0.3, 5.0, 4.6],
            [-3.0, 1.0, 1.2],
        ];
        for (what, scale, build) in models {
            for x in points {
                check(&on_nodes(build), &x.map(|v| v * scale), false, what);
            }
        }
    }

    #[test]
    fn slopes_of_the_two_terminal_devices() {
        for v in [-7.0, -6.0, -2.0, 0.0, 0.3, 0.6, 0.75] {
            let c = on_nodes(|c| c.diode_model("a", "b", &diode()).expect("diode"));
            check(&c, &[v + 0.5, 0.5, 0.0], false, "diode");
        }
        let curve = LedCurve {
            k: 30.0,
            u0: 2.5,
            s: 0.1,
            p: 1.2,
            ..LedCurve::default()
        };
        for v in [0.0, 2.5, 3.2] {
            let c = on_nodes(|c| c.led_strand("a", "b", &curve, "led").expect("led"));
            check(&c, &[v, 0.0, 0.0], false, "led");
        }
        for on in [false, true] {
            let c = on_nodes(|c| {
                c.resistor("a", "b", 47.0).expect("resistor");
                c.capacitor("b", "c", 1e-9).expect("capacitor");
                c.voltage_switch("a", "c", "b", "0", 0.1, 1e6, 1.0, 0.1, false)
                    .expect("switch");
                let driver = GateDriver {
                    r_high: 2.0,
                    r_low: 1.0,
                    ..GateDriver::default()
                };
                c.gate_driver("a", "b", "c", "0", &driver).expect("driver");
            });
            check(&c, &[1.0, 2.0, 5.0], on, "resistors");
        }
    }

    #[test]
    fn slopes_of_the_inductors() {
        let c = on_nodes(|c| {
            let winding = |a, b, henries| Winding {
                a,
                b,
                henries,
                probe: "",
            };
            c.coupled_inductors(winding("a", "0", 1e-3), winding("b", "c", 4e-3), 0.95)
                .expect("coupled");
            let curve = InductorCurve::new("l1", &[(0.0, 1e-3), (1.0, 0.8e-3), (2.0, 0.3e-3)]);
            c.saturable_inductor("a", "b", curve.expect("curve"), "")
                .expect("saturable");
        });
        for i in [0.1, 1.4, -1.7] {
            check(&c, &[1.0, 2.0, 3.0, 0.5, -0.2, i], false, "inductors");
        }
    }

    /// Ten controls, a branch current and the time among them.
    #[derive(Clone)]
    struct Wide;
    impl super::super::Expression for Wide {
        fn eval<S: Scalar>(&self, v: &[S]) -> S {
            let sum = v[1..].iter().fold(v[0], |a, &b| a * S::from(0.9) + b * b);
            sum.tanh() * v[9]
        }
    }

    #[test]
    fn slopes_of_behavioural_sources() {
        let controls = ["a", "b", "c", "0", "a", "b", "I0", "c", "a", "b"];
        let controls = controls.map(|c| if c == "I0" { "#I0" } else { c });
        for voltage in [false, true] {
            let c = on_nodes(|c| {
                c.voltage("a", "0", Waveform::default(), "")
                    .expect("source");
                if voltage {
                    c.behavioural_voltage_expr("b", "c", &controls, Wide)
                } else {
                    c.behavioural_current_expr("b", "c", &controls, Wide, "")
                }
                .expect("expression");
                // Without a gradient, and with the time as constant.
                let f = |v: &[f64]| v[0] * v[0] * v[1] + v[2];
                c.behavioural_current("c", "a", &["b", "a", "#T"], Box::new(f), "")
                    .expect("function");
            });
            assert!(
                c.devices[1].fg.is_none(),
                "the transient keeps its differences"
            );
            let x = [0.3, 0.2, -0.4, 0.1, 0.05];
            check(&c, &x[..if voltage { 5 } else { 4 }], false, "expression");
        }
    }

    #[test]
    fn transformer_with_a_load() {
        let mut c = Circuit::new();
        c.voltage("in", "0", Waveform::default(), "")
            .expect("source");
        c.resistor("in", "p", 10.0).expect("resistor");
        let winding = |a, henries, probe| Winding {
            a,
            b: "0",
            henries,
            probe,
        };
        c.coupled_inductors(winding("p", 1e-3, "i1"), winding("s", 4e-3, "i2"), 0.9)
            .expect("transformer");
        c.resistor("s", "0", 50.0).expect("load");
        let linear = c.small_signal(&Settings::default()).expect("linear");
        let mut rows = Vec::new();
        linear
            .sweep(&[(0, Complex::ONE)], &[100.0, 5e3, 1e6], &mut |f, x| {
                rows.push((f, x.to_vec()))
            })
            .expect("sweep");
        for (f, x) in rows {
            // V = (R1 + s L1) I1 + s M I2,  0 = s M I1 + (R2 + s L2) I2
            let s = |henries: f64| Complex::new(0.0, 2.0 * PI * f * henries);
            let (z1, z2, zm) = (s(1e-3) + 10.0.into(), s(4e-3) + 50.0.into(), s(0.9 * 2e-3));
            let i1 = z2 / (z1 * z2 - zm * zm);
            let i2 = -zm * i1 / z2;
            // Nodes in, p, s, then the currents.
            for (got, want) in [(x[2], i2 * -50.0), (x[3], i1), (x[4], i2)] {
                assert!(
                    (got - want).abs() < 1e-9 * want.abs(),
                    "{f}: {got:?} {want:?}"
                );
            }
        }
    }

    #[test]
    fn delay_turns_the_phase() {
        let mut c = Circuit::new();
        c.voltage("in", "0", Waveform::default(), "")
            .expect("source");
        c.delayed_voltage(["out", "0"], ["in", "0"], 1e-3)
            .expect("delay");
        c.resistor("out", "0", 1e3).expect("load");
        let linear = c.small_signal(&Settings::default()).expect("linear");
        assert_eq!(linear.pencil(), None);
        let mut out = Vec::new();
        let drive = [(0, Complex::ONE)];
        linear
            .sweep(&drive, &[125.0, 250.0, 500.0, 4000.0], &mut |_, x| {
                out.push(x[1])
            })
            .expect("sweep");
        for (got, angle) in out.into_iter().zip([-45.0, -90.0, 180.0, 0.0]) {
            assert!((got - Complex::polar(1.0, angle)).abs() < 1e-12, "{angle}");
        }
    }

    #[test]
    fn currents_of_sources_and_pins() {
        use super::super::Terminal;
        let mut c = Circuit::new();
        c.current("0", "a", 0.0).expect("source");
        c.resistor("a", "0", 100.0).expect("resistor");
        c.capacitor("a", "0", 1e-6).expect("capacitor");
        c.voltage("a", "b", Waveform::default(), "i(v1)")
            .expect("meter");
        c.resistor("b", "0", 100.0).expect("resistor");
        for (name, device) in [("i(i1)", 0), ("i(r1)", 1), ("i(c1)", 2)] {
            c.probe_terminals(name, &[(device, Terminal::A)])
                .expect(name);
        }
        let linear = c.small_signal(&Settings::default()).expect("linear");
        assert!(linear.pencil().is_some());
        let hz = 1e4 / PI;
        let mut rows = Vec::new();
        linear
            .sweep(&[(0, Complex::ONE)], &[hz], &mut |f, x| {
                rows.push((f, x.to_vec()))
            })
            .expect("sweep");
        let (f, x) = &rows[0];
        assert_eq!((*f, x.len()), (hz, 6));
        // 0.02 S parallel to 0.02j S.
        let v = Complex::ONE / Complex::new(0.02, 0.02);
        let want = [
            v,
            v,
            v * 0.01,
            Complex::ONE,
            v * 0.01,
            v * Complex::new(0.0, 0.02),
        ];
        for (got, want) in x.iter().zip(want) {
            assert!((*got - want).abs() < 1e-9, "{got:?} for {want:?}");
        }
    }

    #[test]
    fn switches_settle_to_their_control() {
        let mut c = Circuit::new();
        let dc = |high| Waveform {
            high,
            low: high,
            ..Waveform::default()
        };
        c.voltage("in", "0", dc(0.0), "").expect("source");
        c.voltage("on", "0", dc(5.0), "").expect("control");
        c.voltage_switch("in", "out", "on", "0", 1.0, 1e9, 2.0, 0.1, false)
            .expect("switch");
        c.resistor("out", "0", 1.0).expect("load");
        let mut gain = 0.0;
        c.small_signal(&Settings::default())
            .expect("linear")
            .sweep(&[(0, Complex::ONE)], &[1.0], &mut |_, x| gain = x[2].abs())
            .expect("sweep");
        assert!((gain - 0.5).abs() < 1e-9, "{gain}");
    }

    fn ladder() -> Circuit {
        let mut c = Circuit::new();
        c.voltage("in", "0", Waveform::default(), "")
            .expect("source");
        c.resistor("in", "out", 1e3).expect("resistor");
        c
    }

    #[test]
    fn devices_without_a_form_are_refused() {
        let mut c = ladder();
        c.resistor("out", "0", 1e3).expect("resistor");
        c.no_small_signal("strange").expect("last device");
        let e = c.small_signal(&Settings::default()).err().expect("refused");
        assert_eq!(
            e.to_string(),
            "device 2 (model strange) has no small-signal model"
        );
        // A vertical slope at the operating point.
        let mut c = ladder();
        c.resistor("out", "0", 1e3).expect("resistor");
        #[derive(Clone)]
        struct Root;
        impl super::super::Expression for Root {
            fn eval<S: Scalar>(&self, v: &[S]) -> S {
                v[0].abs().sqrt()
            }
        }
        c.behavioural_current_expr("0", "0", &["0"], Root, "")
            .expect("root of ground");
        c.small_signal(&Settings::default())
            .expect("ground is constant");
    }

    #[test]
    fn singular_at_one_frequency() {
        let mut c = ladder();
        let mut c2 = Circuit::new();
        c2.voltage("in", "0", Waveform::default(), "")
            .expect("source");
        assert!(c2
            .small_signal_admittance(Box::new(|_| Complex::ONE))
            .is_err());
        assert!(c2.small_signal_gradient(Box::new(|_, _| 0.0)).is_err());
        // Cancels the resistor at 100 Hz.
        c.resistor("out", "0", 1e3).expect("resistor");
        let y = |f: f64| {
            Complex::from(if (f - 100.0).abs() < 1e-6 {
                -1e-3
            } else {
                1e-3
            })
        };
        c.small_signal_admittance(Box::new(y)).expect("last device");
        let linear = c.small_signal(&Settings::default()).expect("linear");
        let mut seen = Vec::new();
        let drive = [(0, Complex::ONE)];
        let e = linear.sweep(&drive, &[50.0, 100.0, 150.0], &mut |f, _| seen.push(f));
        assert_eq!(e, Err(AcError::Singular { hz: 100.0 }));
        assert_eq!(seen, [50.0]);
        let e = linear.sweep(&[(1, Complex::ONE)], &[1.0], &mut |_, _| {});
        let text = "ac: device 1 is no voltage or current source";
        assert_eq!(e.expect_err("resistor").to_string(), text);
    }

    /// Lossless resonance: the pivot is a rounding rest or 0, never a result of 1e16.
    #[test]
    fn a_lossless_resonance_is_singular() {
        let mut c = Circuit::new();
        c.current("0", "a", 0.0).expect("source");
        c.inductor("a", "0", 1e-3, "").expect("inductor");
        c.capacitor("a", "0", 1e-9).expect("capacitor");
        let linear = c.small_signal(&Settings::default()).expect("linear");
        let hz = 1.0 / (2.0 * PI * (1e-3_f64 * 1e-9).sqrt());
        let e = linear.sweep(&[(0, Complex::ONE)], &[hz], &mut |_, _| {});
        assert_eq!(e, Err(AcError::Singular { hz }));
        linear
            .sweep(&[(0, Complex::ONE)], &[hz * 1.001], &mut |_, _| {})
            .expect("beside it");
    }
}
