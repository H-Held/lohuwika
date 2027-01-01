// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The equations of a circuit for harmonic balance: linear parts as `g + s c` or a delay, and
//! nonlinear [`Element`]s that are evaluated at samples in the time.
//!
//! Sign: a node row is the sum of the currents out of the node, a branch row is `v(a) - v(b)`
//! minus the law of the branch.

use super::super::ac::{bjt_slopes, mosfet_slopes, source_slopes};
use super::super::device::{bjt_terminal, junction_charge, Device, Junction, Kind, Term, GMIN};
use super::super::pin_current::junction_terminals;
use super::super::transient::{behaviour, diode_law, mosfet_law};
use super::super::{Circuit, Core};
use super::HbError;

/// Law of an [`Element`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Law {
    Diode,
    Led,
    Mosfet,
    /// Current into the collector, or with `true` into the base.
    Bjt(bool),
    /// Behavioural source, or a charge that is a formula.
    Source,
    Switch,
    /// Charge of a junction.
    Charge(Junction),
    /// Flux of a saturating inductor.
    Flux,
    /// Common flux of saturating windings, index in the cores of the circuit.
    Common(usize),
}

/// A junction whose voltage may only grow by the logarithm of the wanted step: the exponential
/// of a Newton step is far too large otherwise.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Limiter {
    /// Controls of anode and cathode.
    pub anode: usize,
    pub cathode: usize,
    /// The control that moves; the other one stays.
    pub moves: usize,
    vt: f64,
    /// Voltage above which the exponential is steep.
    critical: f64,
    /// Knee and slope of the breakdown, and its critical voltage.
    breakdown: Option<[f64; 3]>,
}

impl Limiter {
    fn new([anode, cathode, moves]: [usize; 3], is: f64, vt: f64, knee: f64, slope: f64) -> Self {
        let critical = |vt: f64| vt * lohuwika_math::ln(vt / (std::f64::consts::SQRT_2 * is));
        Self {
            anode,
            cathode,
            moves,
            vt,
            critical: critical(vt),
            breakdown: (knee > 0.0).then(|| [knee, slope, critical(slope)]),
        }
    }

    /// The junction voltage to use when `new` is wanted after `old`.
    pub(super) fn limit(&self, new: f64, old: f64) -> f64 {
        if let Some([knee, slope, critical]) = self.breakdown {
            if new < -knee && old < 0.0 {
                return -knee - step(-knee - new, -knee - old, slope, critical);
            }
        }
        step(new, old, self.vt, self.critical)
    }
}

/// The current grows by the factor that a linear step from `old` to `new` would give it.
fn step(new: f64, old: f64, vt: f64, critical: f64) -> f64 {
    if new <= critical || (new - old).abs() <= 2.0 * vt {
        return new;
    }
    if old <= 0.0 {
        return critical.max(0.0).min(new);
    }
    let factor = 1.0 + (new - old) / vt;
    if factor > 0.0 {
        old + vt * lohuwika_math::ln(factor)
    } else {
        critical
    }
}

/// A nonlinear current, charge, voltage or flux.
#[derive(Debug)]
pub(super) struct Element {
    /// Index of its device.
    pub device: usize,
    pub law: Law,
    /// Its derivative by the time counts.
    pub charge: bool,
    /// Rows it is added to, with the sign.
    pub rows: Vec<(usize, f64)>,
    /// Terminals of the device the current flows between.
    pub ends: Option<[usize; 2]>,
    /// Column of each control; `None`: ground or the time.
    pub columns: Vec<Option<usize>>,
    /// Index of its first [`Limiter`] among those of all elements.
    pub first_limiter: usize,
    pub limiters: Vec<Limiter>,
}

/// Linear entry `g + s c`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Entry {
    pub row: usize,
    pub column: usize,
    pub g: f64,
    pub c: f64,
}

/// Linear current `(g + s c) x[column]` from one terminal of a device to another one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Flow {
    pub device: usize,
    pub from: usize,
    pub to: usize,
    pub column: usize,
    pub g: f64,
    pub c: f64,
}

/// The equations without the sources.
#[derive(Debug, Default)]
pub(super) struct Equations {
    pub linear: Vec<Entry>,
    /// Row, column, gain and seconds of `gain * exp(-s seconds)`.
    pub delays: Vec<(usize, usize, f64, f64)>,
    pub flows: Vec<Flow>,
    pub elements: Vec<Element>,
    pub limiters: usize,
}

/// First device or part that has no periodic form here, with the reason.
fn unsupported(c: &Circuit) -> Option<HbError> {
    let memory = |device: Option<usize>, what: String| Some(HbError::Unsupported { device, what });
    if let Some(m) = c.machines.first() {
        return memory(None, format!("state machine '{}'", m.name()));
    }
    if let Some(m) = c.monitors.first() {
        return memory(None, format!("power monitor '{}'", m.name));
    }
    c.devices.iter().enumerate().find_map(|(k, d)| {
        if d.kind() == Kind::Drv {
            return memory(Some(k), "a gate driver with delays".to_owned());
        }
        if d.drive.is_some() {
            return memory(Some(k), "a driver with a schedule".to_owned());
        }
        match &d.small {
            super::super::ac::SmallSignal::Admittance(_) => {
                memory(Some(k), "an own function of the frequency".to_owned())
            }
            _ => None,
        }
    })
}

impl Equations {
    pub(super) fn new(c: &Circuit, branch: &[usize]) -> Result<Self, HbError> {
        if let Some(e) = unsupported(c) {
            return Err(e);
        }
        let mut all = Self::default();
        let mut junctions = c.junctions.iter().peekable();
        for (k, d) in c.devices.iter().enumerate() {
            all.device(k, d, branch);
            while let Some(j) = junctions.next_if(|j| j.part == k) {
                let (anode, cathode) = junction_terminals(j, d.kind());
                let mut limiters = Vec::new();
                if j.tt > 0.0 {
                    limiters.push(Limiter::new([0, 1, 0], j.is, j.vt, j.knee, j.slope));
                }
                all.nonlinear(
                    k,
                    d,
                    Law::Charge(*j),
                    [anode, cathode],
                    &[j.a, j.b],
                    limiters,
                );
            }
        }
        for m in &c.couplings {
            let (one, two) = (branch[m.l1], branch[m.l2]);
            for (row, column) in [(one, two), (two, one)] {
                all.linear.push(Entry {
                    row,
                    column,
                    g: 0.0,
                    c: -m.m,
                });
            }
        }
        for (k, core) in c.cores.iter().enumerate() {
            let windings = core.windings();
            all.push(Element {
                device: core.l1,
                law: Law::Common(k),
                charge: true,
                rows: windings.map(|(l, turns)| (branch[l], -turns)).to_vec(),
                ends: None,
                columns: windings.map(|(l, _)| Some(branch[l])).to_vec(),
                first_limiter: 0,
                limiters: Vec::new(),
            });
        }
        Ok(all)
    }

    /// Linear current of `device` between the terminals `ends`, driven by the unknown `column`.
    fn flow(&mut self, k: usize, d: &Device, ends: [usize; 2], column: usize, g: f64, c: f64) {
        let nodes = [d.a, d.b, d.c, d.d];
        for (end, sign) in [(ends[0], 1.0), (ends[1], -1.0)] {
            if nodes[end] > 0 {
                self.linear.push(Entry {
                    row: nodes[end] - 1,
                    column,
                    g: sign * g,
                    c: sign * c,
                });
            }
        }
        self.flows.push(Flow {
            device: k,
            from: ends[0],
            to: ends[1],
            column,
            g,
            c,
        });
    }

    fn conduct(&mut self, k: usize, d: &Device, ends: [usize; 2], g: f64, c: f64) {
        let nodes = [d.a, d.b, d.c, d.d];
        for (end, sign) in [(ends[0], 1.0), (ends[1], -1.0)] {
            if nodes[end] > 0 {
                self.flow(k, d, ends, nodes[end] - 1, sign * g, sign * c);
            }
        }
    }

    /// Nonlinear current between the terminals `ends` with the nodes `controls`.
    fn nonlinear(
        &mut self,
        k: usize,
        d: &Device,
        law: Law,
        ends: [usize; 2],
        controls: &[usize],
        limiters: Vec<Limiter>,
    ) {
        let nodes = [d.a, d.b, d.c, d.d];
        let rows = [(ends[0], 1.0), (ends[1], -1.0)]
            .into_iter()
            .filter(|(end, _)| nodes[*end] > 0)
            .map(|(end, sign)| (nodes[end] - 1, sign));
        let element = Element {
            device: k,
            law,
            charge: matches!(law, Law::Charge(_)),
            rows: rows.collect(),
            ends: Some(ends),
            columns: controls.iter().map(|n| n.checked_sub(1)).collect(),
            first_limiter: self.limiters,
            limiters,
        };
        self.push(element);
    }

    fn push(&mut self, element: Element) {
        self.limiters += element.limiters.len();
        self.elements.push(element);
    }

    /// The parts of device `k` without its junction charges. The match has no default: a new kind
    /// of device needs its form here.
    fn device(&mut self, k: usize, d: &Device, branch: &[usize]) {
        const AB: [usize; 2] = [0, 1];
        const CB: [usize; 2] = [2, 1];
        const CA: [usize; 2] = [2, 0];
        let own = branch[k];
        if matches!(d.kind(), Kind::L | Kind::V | Kind::Bv) {
            self.flow(k, d, AB, own, 1.0, 0.0);
            for (node, g) in [(d.a, 1.0), (d.b, -1.0)] {
                if node > 0 {
                    self.linear.push(Entry {
                        row: own,
                        column: node - 1,
                        g,
                        c: 0.0,
                    });
                }
            }
        }
        let column = |term: &Term| match *term {
            Term::Node(n) => n.checked_sub(1),
            Term::Current(device) => Some(branch[device]),
            Term::Time | Term::Slot(_) => None,
        };
        let on_branch = |law, charge, columns| Element {
            device: k,
            law,
            charge,
            rows: vec![(own, -1.0)],
            ends: None,
            columns,
            first_limiter: 0,
            limiters: Vec::new(),
        };
        match d.kind() {
            Kind::R => self.conduct(k, d, AB, 1.0 / d.v, 0.0),
            Kind::C => self.conduct(k, d, AB, 0.0, d.v),
            Kind::L if d.curve.is_some() => {
                self.push(on_branch(Law::Flux, true, vec![Some(own)]));
            }
            Kind::L => self.linear.push(Entry {
                row: own,
                column: own,
                g: 0.0,
                c: -d.v,
            }),
            // The sources are on the right-hand side.
            Kind::V | Kind::I => {}
            Kind::D => {
                let limiter = Limiter::new([0, 1, 0], d.v, d.p, d.r, d.s);
                self.nonlinear(k, d, Law::Diode, AB, &[d.a, d.b], vec![limiter]);
                self.conduct(k, d, AB, GMIN, 0.0);
            }
            Kind::Led => {
                self.nonlinear(k, d, Law::Led, AB, &[d.a, d.b], Vec::new());
                self.conduct(k, d, AB, GMIN, 0.0);
            }
            Kind::Nmos | Kind::Pmos => {
                self.nonlinear(k, d, Law::Mosfet, AB, &[d.a, d.c, d.b], Vec::new());
                self.conduct(k, d, AB, GMIN, 0.0);
            }
            Kind::Npn | Kind::Pnp => {
                // Controls: collector, base, emitter. The base stays.
                let junction = |other: usize| {
                    let [anode, cathode] = if d.kind() == Kind::Npn {
                        [1, other]
                    } else {
                        [other, 1]
                    };
                    Limiter::new([anode, cathode, other], d.v, d.s, 0.0, 0.0)
                };
                for (ends, base) in [(AB, false), (CB, true)] {
                    let limiters = vec![junction(2), junction(0)];
                    self.nonlinear(k, d, Law::Bjt(base), ends, &[d.a, d.c, d.b], limiters);
                }
                for ends in [CB, AB, CA] {
                    self.conduct(k, d, ends, GMIN, 0.0);
                }
            }
            Kind::Sw => self.nonlinear(k, d, Law::Switch, AB, &[d.a, d.b, d.c, d.d], Vec::new()),
            // Refused before.
            Kind::Drv => {}
            // A charge is a source whose derivative by the time counts (LoHuWiKa#216).
            Kind::Bi | Kind::Charge => {
                let charge = d.kind() == Kind::Charge;
                let mut element =
                    on_branch(Law::Source, charge, d.terms.iter().map(column).collect());
                element.ends = Some(AB);
                element.rows = [(d.a, 1.0), (d.b, -1.0)]
                    .into_iter()
                    .filter_map(|(n, sign)| Some((n.checked_sub(1)?, sign)))
                    .collect();
                self.push(element);
                if !charge {
                    self.conduct(k, d, AB, GMIN, 0.0);
                }
            }
            Kind::Bv => match (d.delay, &d.terms[..]) {
                (Some((_, seconds)), [plus, minus]) => {
                    for (term, gain) in [(plus, -1.0), (minus, 1.0)] {
                        if let Some(column) = column(term) {
                            self.delays.push((own, column, gain, seconds));
                        }
                    }
                }
                _ => self.push(on_branch(
                    Law::Source,
                    false,
                    d.terms.iter().map(column).collect(),
                )),
            },
        }
    }
}

impl Element {
    /// Value at the controls `x` and its derivatives by them.
    pub(super) fn evaluate(&self, c: &Circuit, x: &mut [f64], slopes: &mut [f64]) -> f64 {
        let d = &c.devices[self.device];
        let two = |slopes: &mut [f64], (value, slope): (f64, f64)| {
            slopes[0] = slope;
            slopes[1] = -slope;
            value
        };
        match self.law {
            Law::Diode => two(slopes, diode_law(d, x[0] - x[1])),
            Law::Led => {
                let v = x[0] - x[1];
                two(slopes, (d.led.amps(v), d.led.siemens(v)))
            }
            Law::Charge(j) => two(slopes, junction_charge(&j, x[0] - x[1])),
            Law::Mosfet => {
                slopes.copy_from_slice(&mosfet_slopes(d, [x[0], x[1], x[2]]));
                mosfet_law(d, x)
            }
            Law::Bjt(base) => {
                slopes.copy_from_slice(&bjt_slopes(d, [x[0], x[1], x[2]])[usize::from(base)]);
                bjt_terminal(d, x, base)
            }
            Law::Flux => match &d.curve {
                Some(curve) => {
                    slopes[0] = curve.inductance(x[0]);
                    curve.flux(x[0])
                }
                None => 0.0,
            },
            Law::Common(k) => {
                let Core { turns, curve, .. } = &c.cores[k];
                let (phi, henries) = curve.flux_and_inductance(x[0] + turns * x[1]);
                slopes.copy_from_slice(&[henries, turns * henries]);
                phi
            }
            Law::Source => match &d.fg {
                Some(gradient) => gradient(x, slopes),
                None => {
                    slopes.copy_from_slice(&source_slopes(d, x));
                    behaviour(d)(x)
                }
            },
            // Its conductance comes from the whole period, see `conductances`.
            Law::Switch => 0.0,
        }
    }
}

/// Conductance of the switch `d` around every sample of its control voltage `v` over one period:
/// the mean from half a step before to half a step after it, so that an edge between two samples
/// counts where the line between them crosses the threshold. `on`: state when `v` never decides.
/// Also returns the state at the first sample.
pub(super) fn conductances(d: &Device, v: &[f64], on: bool) -> (Vec<f64>, bool) {
    let n = v.len();
    let (high, low) = (d.q + d.r, d.q - d.r);
    let (mut on, mut first_state) = (on, on);
    let mut share = vec![0.0; n];
    // The first round only finds the state at the start.
    for round in 0..2 {
        if v[0] > high {
            on = true;
        } else if v[0] < low {
            on = false;
        }
        first_state = on;
        for i in 0..n {
            let (a, b) = (v[i], v[(i + 1) % n]);
            let level = if on { low } else { high };
            let crosses = if on { b < level } else { b > level };
            // Part of the step before the change.
            let place = if crosses && a != b {
                ((level - a) / (b - a)).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if round == 1 {
                let before = f64::from(u8::from(on));
                let after = if crosses { 1.0 - before } else { before };
                let first = place.min(0.5);
                let second = (place - 0.5).max(0.0);
                share[i] += before * first + after * (0.5 - first);
                share[(i + 1) % n] += before * second + after * (0.5 - second);
            }
            on ^= crosses;
        }
    }
    let [closed, open] = [1.0 / d.v, 1.0 / d.p];
    let g = share.iter().map(|s| s * closed + (1.0 - s) * open);
    (g.collect(), first_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_junction_step_below_the_steep_part_or_small_is_taken_as_it_is() {
        // critical = 1, vt = 0.1.
        assert_eq!(step(1.0, -5.0, 0.1, 1.0), 1.0);
        // Far down, but still below the steep part.
        assert_eq!(step(0.5, 2.0, 0.1, 1.0), 0.5);
        assert_eq!(step(3.1875, 3.0, 0.1, 1.0), 3.1875);
    }

    #[test]
    fn a_large_junction_step_grows_by_the_logarithm_only() {
        // old + vt ln(1 + (new - old) / vt) = 2 + 0.1 ln 21.
        let want = 2.0 + 0.1 * lohuwika_math::ln(21.0);
        assert!((step(4.0, 2.0, 0.1, 1.0) - want).abs() < 1e-15);
        // From a reverse voltage: to the critical voltage, not beyond the wanted one.
        assert_eq!(step(4.0, -1.0, 0.1, 1.0), 1.0);
        // A negative critical voltage gives 0 here, which is beyond the wanted -0.1.
        assert_eq!(step(-0.1, -2.0, 0.1, -1.0), -0.1);
        // A large step down with no logarithm left: the critical voltage.
        assert_eq!(step(2.0, 5.0, 0.1, 1.0), 1.0);
    }

    #[test]
    fn the_breakdown_side_is_limited_as_the_forward_side() {
        let with = Limiter::new([0, 1, 0], 1e-14, 0.025, 5.0, 0.025);
        let without = Limiter::new([0, 1, 0], 1e-14, 0.025, 0.0, 0.025);
        assert_eq!(without.limit(-50.0, -6.0), -50.0);
        // Mirrored at the knee: -5 - step(45, 1).
        let critical = 0.025 * lohuwika_math::ln(0.025 / (std::f64::consts::SQRT_2 * 1e-14));
        let want = -5.0 - step(45.0, 1.0, 0.025, critical);
        assert_eq!(with.limit(-50.0, -6.0), want);
        assert!(want > -7.0);
        // Above the knee nothing is mirrored.
        assert_eq!(with.limit(-4.0, -6.0), -4.0);
    }

    #[test]
    fn a_switch_keeps_its_state_while_the_control_stays_in_the_hysteresis() {
        // Threshold 2, hysteresis 1, 1 Ohm closed, 4 Ohm open.
        let d = Device {
            v: 1.0,
            p: 4.0,
            q: 2.0,
            r: 1.0,
            ..Device::new(Kind::Sw, 1, 0)
        };
        for (on, g) in [(true, 1.0), (false, 0.25)] {
            let (got, first) = conductances(&d, &[2.0, 3.0, 1.0, 2.0], on);
            assert_eq!((got, first), (vec![g; 4], on));
        }
    }
}
