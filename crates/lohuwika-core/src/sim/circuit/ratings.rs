// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Part ratings (LoHuWiKa#070): highest voltage, current and power of a device or part,
//! checked on the rows of a run.
//!
//! The check reads the rows only. The solver, its steps and its results do not change.
//! `docs/api/ratings.md` defines the quantities.

use super::device::{bjt_terminal, limited_exp, mos_id, pmos_id, Device, Kind};
use super::Circuit;
use crate::error::{invalid, Result};

/// A value counts as above a limit from this relative distance on: rounding of the solver at
/// exactly the limit is no violation.
const ROUNDING: f64 = 1e-9;

/// Highest allowed magnitudes; `None`: no limit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Limits {
    /// Voltage in V.
    pub vmax: Option<f64>,
    /// Current in A.
    pub imax: Option<f64>,
    /// Power at any time in W.
    pub pmax: Option<f64>,
    /// Power averaged over the run in W.
    pub pavg: Option<f64>,
}

impl Limits {
    /// Netlist and part file keys, in the order of [`Limits::get`].
    pub const KEYS: [&'static str; 4] = ["vmax", "imax", "pmax", "pavg"];

    /// Limits in the order of [`Limits::KEYS`].
    #[must_use]
    pub fn get(&self) -> [Option<f64>; 4] {
        [self.vmax, self.imax, self.pmax, self.pavg]
    }

    /// Set the limit of `key`; `false` for an unknown key.
    pub fn set(&mut self, key: &str, limit: f64) -> bool {
        let slot = match key {
            "vmax" => &mut self.vmax,
            "imax" => &mut self.imax,
            "pmax" => &mut self.pmax,
            "pavg" => &mut self.pavg,
            _ => return false,
        };
        *slot = Some(limit);
        true
    }

    /// No limit is set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.get().iter().all(Option::is_none)
    }

    /// A limit needs the current.
    #[must_use]
    pub fn needs_current(&self) -> bool {
        self.imax.is_some() || self.pmax.is_some() || self.pavg.is_some()
    }

    fn valid(&self) -> bool {
        self.get()
            .iter()
            .flatten()
            .all(|l| *l > 0.0 && l.is_finite())
    }
}

/// What the limits of a [`Rating`] apply to.
#[derive(Debug, Clone, PartialEq)]
enum Of {
    /// Device index and its outer nodes: two, or collector, emitter, base (drain, source,
    /// gate). They differ from the nodes of the device behind series resistances.
    Device(usize, Vec<usize>),
    /// Pins of a part: node and the device that measures the current into the pin.
    Pins(Vec<(usize, Option<usize>)>),
}

/// Limits of one device or part.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Rating {
    name: String,
    limits: Limits,
    of: Of,
}

impl Rating {
    /// Device whose current the check calculates, and the nodes it reads.
    pub(super) fn reads(&self) -> (Option<usize>, Vec<usize>) {
        match &self.of {
            Of::Device(k, nodes) => (Some(*k), nodes.clone()),
            Of::Pins(pins) => (None, pins.iter().map(|p| p.0).collect()),
        }
    }
}

/// Limited quantity of a [`Violation`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    /// `vmax`.
    Voltage,
    /// `imax`.
    Current,
    /// `pmax`.
    Power,
    /// `pavg`.
    AveragePower,
}

impl Quantity {
    /// Name in the violation table.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Voltage => "voltage",
            Self::Current => "current",
            Self::Power => "power",
            Self::AveragePower => "average power",
        }
    }

    /// Unit of the limit.
    #[must_use]
    pub fn unit(self) -> &'static str {
        match self {
            Self::Voltage => "V",
            Self::Current => "A",
            Self::Power | Self::AveragePower => "W",
        }
    }
}

/// One limit of one element that the run exceeded.
#[derive(Debug, Clone, PartialEq)]
pub struct Violation {
    /// Name of the element or part.
    pub element: String,
    /// What was too high.
    pub quantity: Quantity,
    /// The limit.
    pub limit: f64,
    /// Highest magnitude of the run; for the average power that average.
    pub worst: f64,
    /// First time above the limit in s; `None` for the average power.
    pub at: Option<f64>,
    /// Total time above the limit in s; `None` for the average power.
    pub above: Option<f64>,
}

/// One magnitude over the run against its limit.
#[derive(Debug, Clone, Copy, Default)]
struct Track {
    worst: f64,
    first: Option<f64>,
    above: f64,
    last: Option<(f64, f64)>,
}

impl Track {
    /// Value `x` at `t`; straight line from the row before.
    fn feed(&mut self, limit: f64, t: f64, x: f64) {
        let x = x.abs();
        let high = |x: f64| x > limit * (1.0 + ROUNDING);
        if high(x) {
            self.worst = self.worst.max(x);
        }
        match self.last {
            Some((t0, x0)) if high(x0) || high(x) => {
                let dt = t - t0;
                let (start, share) = match (high(x0), high(x)) {
                    (true, true) => (t0, 1.0),
                    (true, false) => (t0, (x0 - limit) / (x0 - x)),
                    _ => {
                        let share = (x - limit) / (x - x0);
                        (t - share * dt, share)
                    }
                };
                self.above += share * dt;
                self.first.get_or_insert(start);
            }
            None if high(x) => self.first = Some(t),
            _ => {}
        }
        self.last = Some((t, x));
    }
}

/// State of one rating.
#[derive(Debug, Clone, Default)]
struct State {
    tracks: [Track; 3],
    /// Time and voltage of the row before, for the current of a capacitor.
    before: Option<(f64, f64)>,
    /// Time and power of the row before, energy so far.
    power: Option<(f64, f64)>,
    joules: f64,
    begin: Option<f64>,
}

/// Checks the rows of a run against the ratings of its circuit.
///
/// ```
/// use lohuwika_core::sim::circuit::{Circuit, Limits, RatingCheck, Settings, Waveform};
/// let mut c = Circuit::new();
/// c.voltage("a", "0", Waveform { high: 10.0, ..Waveform::default() }, "").unwrap();
/// c.resistor("a", "0", 100.0).unwrap();
/// c.rate_device("r1", &["a", "0"], Limits { pmax: Some(0.25), ..Limits::default() }).unwrap();
/// let settings = Settings { stop: 1e-3, operating_point: true, ..Settings::default() };
/// let mut check = RatingCheck::new(&c);
/// c.run_rows(&settings, &mut |row| check.row(row)).unwrap();
/// let found = check.finish();
/// assert_eq!(found.len(), 1);
/// assert_eq!((found[0].element.as_str(), found[0].limit), ("r1", 0.25));
/// assert!((found[0].worst - 1.0).abs() < 1e-9);
/// assert_eq!(found[0].at, Some(0.0));
/// ```
pub struct RatingCheck<'a> {
    circuit: &'a Circuit,
    /// Column of the current per device index.
    columns: Vec<Option<usize>>,
    states: Vec<State>,
}

impl<'a> RatingCheck<'a> {
    /// Check for rows `time, node voltages without ground, probed currents` of `circuit`.
    #[must_use]
    pub fn new(circuit: &'a Circuit) -> Self {
        let mut next = circuit.names.len();
        let columns = circuit
            .devices
            .iter()
            .map(|d| {
                d.is_probed().then(|| {
                    next += 1;
                    next - 1
                })
            })
            .collect();
        Self {
            circuit,
            columns,
            states: vec![State::default(); circuit.ratings.len()],
        }
    }

    /// Use one row.
    pub fn row(&mut self, row: &[f64]) {
        let Some(&t) = row.first() else { return };
        for (r, s) in self.circuit.ratings.iter().zip(&mut self.states) {
            let (v, i, p) = match &r.of {
                Of::Device(k, nodes) => {
                    let d = &self.circuit.devices[*k];
                    device(d, nodes, self.columns[*k], row, s)
                }
                Of::Pins(pins) => part(pins, &self.columns, row),
            };
            let limits = r.limits.get();
            for ((track, limit), x) in s.tracks.iter_mut().zip(limits).zip([v, i, p]) {
                if let Some(limit) = limit {
                    track.feed(limit, t, x);
                }
            }
            if let Some((t0, p0)) = s.power {
                s.joules += 0.5 * (p0 + p) * (t - t0);
            }
            s.power = Some((t, p));
            s.begin.get_or_insert(t);
        }
    }

    /// Forget every row: the run starts again (see [`RowSink::restart`](super::RowSink)).
    pub fn restart(&mut self) {
        self.states.fill(State::default());
    }

    /// Exceeded limits in the order of the circuit; within an element voltage, current, power,
    /// average power.
    #[must_use]
    pub fn finish(self) -> Vec<Violation> {
        let mut found = Vec::new();
        for (r, s) in self.circuit.ratings.iter().zip(self.states) {
            let quantities = [Quantity::Voltage, Quantity::Current, Quantity::Power];
            for ((quantity, track), limit) in
                quantities.into_iter().zip(s.tracks).zip(r.limits.get())
            {
                if let (Some(limit), Some(at)) = (limit, track.first) {
                    found.push(Violation {
                        element: r.name.clone(),
                        quantity,
                        limit,
                        worst: track.worst,
                        at: Some(at),
                        above: Some(track.above),
                    });
                }
            }
            let (Some(limit), Some(begin), Some((end, last))) = (r.limits.pavg, s.begin, s.power)
            else {
                continue;
            };
            let mean = if end > begin {
                s.joules / (end - begin)
            } else {
                last
            };
            if mean.abs() > limit * (1.0 + ROUNDING) {
                found.push(Violation {
                    element: r.name.clone(),
                    quantity: Quantity::AveragePower,
                    limit,
                    worst: mean.abs(),
                    at: None,
                    above: None,
                });
            }
        }
        found
    }
}

/// Potential of node `k` in `row`.
fn node(row: &[f64], k: usize) -> f64 {
    if k == 0 {
        0.0
    } else {
        row.get(k).copied().unwrap_or(0.0)
    }
}

/// Voltage, current and power of a device.
fn device(
    d: &Device,
    nodes: &[usize],
    column: Option<usize>,
    row: &[f64],
    s: &mut State,
) -> (f64, f64, f64) {
    let volts = node(row, nodes[0]) - node(row, nodes[1]);
    // Voltage across the device itself, behind its series resistance.
    let inner = node(row, d.a) - node(row, d.b);
    let mut base = 0.0;
    let amps = match d.kind() {
        Kind::R => inner / d.v,
        Kind::C => {
            let before = s.before.replace((row[0], inner));
            before
                .filter(|(t, _)| row[0] > *t)
                .map_or(0.0, |(t, v)| d.v * (inner - v) / (row[0] - t))
        }
        Kind::I if d.shaped => d.wave.at(row[0]),
        Kind::I => d.v,
        Kind::D if d.r > 0.0 && inner < -d.r => -d.v * limited_exp(-(inner + d.r) / d.s),
        Kind::D => d.v * (limited_exp(inner / d.p) - 1.0),
        Kind::Nmos | Kind::Pmos => {
            let law = if d.kind() == Kind::Nmos {
                mos_id
            } else {
                pmos_id
            };
            law(
                node(row, d.a),
                node(row, d.c),
                node(row, d.b),
                d.v,
                d.p,
                d.q,
            )
        }
        Kind::Npn | Kind::Pnp => {
            let v = [node(row, d.a), node(row, d.c), node(row, d.b)];
            base = bjt_terminal(d, &v, true);
            bjt_terminal(d, &v, false)
        }
        _ => column.and_then(|k| row.get(k).copied()).unwrap_or(0.0),
    };
    let drive = nodes
        .get(2)
        .map_or(0.0, |&b| node(row, b) - node(row, nodes[1]));
    (volts, amps, volts * amps + drive * base)
}

/// Highest voltage between two pins, highest current into a pin, power into a part.
fn part(
    pins: &[(usize, Option<usize>)],
    columns: &[Option<usize>],
    row: &[f64],
) -> (f64, f64, f64) {
    let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
    let (mut amps, mut watts) = (0.0_f64, 0.0);
    for &(k, meter) in pins {
        let v = node(row, k);
        low = low.min(v);
        high = high.max(v);
        let i = meter
            .and_then(|m| columns[m])
            .and_then(|c| row.get(c).copied())
            .unwrap_or(0.0);
        amps = amps.max(i.abs());
        watts += v * i;
    }
    (high - low, amps, watts)
}

impl Circuit {
    /// Limits of the device added last, reported as `name`. `nets`: its two outer nets, for
    /// a transistor collector (drain), emitter (source), base (gate).
    ///
    /// Supported: R, C, L, V and I sources, diode, MOSFET and bipolar transistor. L and V need
    /// a current probe for `imax`, `pmax` and `pavg`.
    ///
    /// # Errors
    /// A limit that is not positive and finite, another device, a missing probe, or fewer than
    /// two nets.
    pub fn rate_device(&mut self, name: &str, nets: &[&str], limits: Limits) -> Result<()> {
        let Some(d) = self.devices.last() else {
            return invalid("ratings need a device");
        };
        let ok = match d.kind() {
            Kind::L | Kind::V => d.is_probed() || !limits.needs_current(),
            Kind::R
            | Kind::C
            | Kind::I
            | Kind::D
            | Kind::Nmos
            | Kind::Pmos
            | Kind::Npn
            | Kind::Pnp => true,
            _ => false,
        };
        if !ok || nets.len() < 2 {
            return invalid("ratings are not supported for this device");
        }
        let k = self.devices.len() - 1;
        let nodes = nets.iter().map(|n| self.node(n)).collect();
        self.rate(name, limits, Of::Device(k, nodes))
    }

    /// Limits of a part with the pins `pins`: net and the control of the
    /// [`meter`](Self::meter) that measures the current into the pin. Each meter needs a
    /// probe ([`probe_current`](Self::probe_current)).
    ///
    /// # Errors
    /// A limit that is not positive and finite, or a control that is not a probed branch.
    pub fn rate_part(
        &mut self,
        name: &str,
        pins: &[(&str, Option<&str>)],
        limits: Limits,
    ) -> Result<()> {
        let mut list = Vec::with_capacity(pins.len());
        for (net, control) in pins {
            let meter = match control {
                None => None,
                Some(c) => {
                    let k = c.strip_prefix("#I").and_then(|k| k.parse::<usize>().ok());
                    let probed = |k: &usize| self.devices.get(*k).is_some_and(Device::is_probed);
                    let Some(k) = k.filter(probed) else {
                        return invalid(format!("ratings need a probed current: {c}"));
                    };
                    Some(k)
                }
            };
            list.push((self.node(net), meter));
        }
        self.rate(name, limits, Of::Pins(list))
    }

    fn rate(&mut self, name: &str, limits: Limits, of: Of) -> Result<()> {
        if !limits.valid() {
            return invalid("ratings must be positive and finite");
        }
        if !limits.is_empty() {
            self.ratings.push(Rating {
                name: name.to_owned(),
                limits,
                of,
            });
        }
        Ok(())
    }

    /// Whether any device or part has limits.
    #[must_use]
    pub fn is_rated(&self) -> bool {
        !self.ratings.is_empty()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::sim::circuit::{BjtParams, DiodeParams, Settings, Waveform};

    fn dc(high: f64) -> Waveform {
        Waveform {
            high,
            ..Waveform::default()
        }
    }

    fn limits(v: f64, i: f64, p: f64, avg: f64) -> Limits {
        let some = |x: f64| (x > 0.0).then_some(x);
        Limits {
            vmax: some(v),
            imax: some(i),
            pmax: some(p),
            pavg: some(avg),
        }
    }

    fn check(c: &Circuit, stop: f64) -> Vec<Violation> {
        let settings = Settings {
            stop,
            max_step: stop / 1000.0,
            operating_point: true,
            ..Settings::default()
        };
        let mut check = RatingCheck::new(c);
        c.run_rows(&settings, &mut |row| check.row(row)).unwrap();
        check.finish()
    }

    fn near(a: f64, b: f64, rel: f64) {
        assert!((a - b).abs() <= rel * b.abs(), "{a} != {b}");
    }

    #[test]
    fn track_interpolates_first_time_and_time_above() {
        // Triangle 0, 2, 0 V at 0, 2, 4 s: above 1 V from 1 s to 3 s.
        let mut t = Track::default();
        for (time, x) in [(0.0, 0.0), (2.0, -2.0), (4.0, 0.0)] {
            t.feed(1.0, time, x);
        }
        assert_eq!((t.first, t.above, t.worst), (Some(1.0), 2.0, 2.0));
    }

    #[test]
    fn exactly_the_limit_is_no_violation() {
        let mut t = Track::default();
        t.feed(1.0, 0.0, 1.0);
        t.feed(1.0, 1.0, 1.0 + 1e-12);
        assert_eq!((t.first, t.above), (None, 0.0));
        t.feed(1.0, 2.0, 1.0 + 1e-6);
        assert!(t.first.is_some());
    }

    #[test]
    fn resistor_and_sources() {
        let mut c = Circuit::new();
        c.voltage("a", "0", dc(10.0), "i(v1)").unwrap();
        c.rate_device("v1", &["a", "0"], limits(20.0, 0.05, 0.0, 0.0))
            .unwrap();
        c.resistor("a", "0", 100.0).unwrap();
        c.rate_device("r1", &["a", "0"], limits(5.0, 0.2, 0.25, 0.5))
            .unwrap();
        c.current("0", "b", 2.0).unwrap();
        c.rate_device("i1", &["0", "b"], limits(0.0, 1.0, 0.0, 0.0))
            .unwrap();
        c.resistor("b", "0", 1.0).unwrap();
        let got: Vec<_> = check(&c, 1e-3)
            .into_iter()
            .map(|v| (v.element, v.quantity, (v.worst * 1e6).round() / 1e6, v.at))
            .collect();
        let row = |e: &str, q, w, at| (e.to_owned(), q, w, at);
        assert_eq!(
            got,
            [
                row("v1", Quantity::Current, 0.1, Some(0.0)),
                row("r1", Quantity::Voltage, 10.0, Some(0.0)),
                row("r1", Quantity::Power, 1.0, Some(0.0)),
                row("r1", Quantity::AveragePower, 1.0, None),
                row("i1", Quantity::Current, 2.0, Some(0.0)),
            ]
        );
    }

    #[test]
    fn capacitor_current_is_c_dv_dt() {
        // 1 V in 1 ms into 1 uF: 1 mA.
        let ramp = Waveform {
            pulse: true,
            high: 1.0,
            rise: 1e-3,
            fall: 1e-3,
            on: 1.0,
            period: 2.0,
            ..Waveform::default()
        };
        for (limit, count) in [(0.9e-3, 1), (1.1e-3, 0)] {
            let mut c = Circuit::new();
            c.voltage("a", "0", ramp.clone(), "").unwrap();
            c.capacitor("a", "0", 1e-6).unwrap();
            c.rate_device("c1", &["a", "0"], limits(0.0, limit, 0.0, 0.0))
                .unwrap();
            let found = check(&c, 2e-3);
            assert_eq!(found.len(), count, "{found:?}");
            if let Some(v) = found.first() {
                near(v.worst, 1e-3, 1e-6);
                near(v.above.unwrap(), 1e-3, 1e-2);
            }
        }
    }

    /// The current of every nonlinear device equals that of its supply (KCL).
    #[test]
    fn nonlinear_currents_match_the_supply() {
        let tiny = limits(0.0, 1e-9, 1e-9, 0.0);
        let same = |c: &Circuit, volts: f64, extra: f64| {
            let found = check(c, 1e-6);
            assert_eq!(found.len(), 3, "{found:?}");
            let (supply, amps, watts) = (&found[0], &found[1], &found[2]);
            near(amps.worst, supply.worst, 1e-6);
            near(watts.worst, volts * supply.worst + extra, 1e-6);
        };
        let supply = |volts: f64| {
            let mut c = Circuit::new();
            c.voltage("s", "0", dc(volts), "i(vs)").unwrap();
            c.rate_device("vs", &["s", "0"], limits(0.0, 1e-9, 0.0, 0.0))
                .unwrap();
            c
        };
        // Forward, and reverse in breakdown.
        for volts in [0.65, -5.1] {
            let mut c = supply(volts);
            let d = DiodeParams {
                bv: 5.0,
                ..DiodeParams::default()
            };
            c.diode_model("s", "0", &d).unwrap();
            c.rate_device("d1", &["s", "0"], tiny).unwrap();
            same(&c, volts.abs(), 0.0);
        }
        for sign in [1.0, -1.0] {
            let mut c = supply(sign * 5.0);
            c.voltage("g", "0", dc(sign * 3.0), "").unwrap();
            if sign > 0.0 {
                c.nmos("s", "g", "0", 0.1, 1.0, 0.01).unwrap();
            } else {
                c.pmos("s", "g", "0", 0.1, -1.0, 0.01).unwrap();
            }
            c.rate_device("m1", &["s", "0", "g"], tiny).unwrap();
            same(&c, 5.0, 0.0);
        }
        for sign in [1.0, -1.0] {
            let mut c = supply(sign * 5.0);
            c.voltage("b", "0", dc(sign * 0.7), "").unwrap();
            let q = BjtParams {
                vaf: 50.0,
                ..BjtParams::default()
            };
            if sign > 0.0 {
                c.npn_model("s", "b", "0", &q).unwrap();
            } else {
                c.pnp_model("s", "b", "0", &q).unwrap();
            }
            c.rate_device("q1", &["s", "0", "b"], tiny).unwrap();
            // Base: IS exp(0.7 / VT) / BF at 0.7 V.
            let base = q.is * (lohuwika_math::exp(0.7 / q.vt) - 1.0) / q.bf;
            same(&c, 5.0, 0.7 * base);
        }
    }

    #[test]
    fn part_pins_measure_the_power_into_the_part() {
        let mut c = Circuit::new();
        c.voltage("a", "0", dc(10.0), "").unwrap();
        c.voltage("b", "0", dc(4.0), "").unwrap();
        let mut controls = Vec::new();
        for pin in ["a", "b"] {
            let inner = format!("#({pin})");
            let control = c.meter(pin, &inner).unwrap();
            c.probe_current(&control, &inner).unwrap();
            controls.push(control);
        }
        c.resistor("#(a)", "#(b)", 3.0).unwrap();
        let pins = [
            ("a", Some(controls[0].as_str())),
            ("b", Some(controls[1].as_str())),
        ];
        c.rate_part("x1", &pins, limits(5.0, 1.0, 11.0, 0.0))
            .unwrap();
        let worst: Vec<f64> = check(&c, 1e-3)
            .iter()
            .map(|v| (v.worst * 1e6).round() / 1e6)
            .collect();
        assert_eq!(worst, [6.0, 2.0, 12.0]);
    }

    #[test]
    fn a_restart_forgets_the_rows() {
        let mut c = Circuit::new();
        c.resistor("a", "0", 1.0).unwrap();
        c.rate_device("r1", &["a", "0"], limits(1.0, 0.0, 0.0, 1.0))
            .unwrap();
        let mut check = RatingCheck::new(&c);
        check.row(&[0.0, 5.0]);
        check.restart();
        check.row(&[0.0, 0.5]);
        assert_eq!(check.finish(), []);
    }

    #[test]
    fn wrong_limits_and_devices_are_refused() {
        let mut c = Circuit::new();
        let one = limits(1.0, 0.0, 0.0, 0.0);
        let text = |r: Result<()>| r.unwrap_err().message().to_owned();
        assert_eq!(
            text(c.rate_device("r1", &["a", "0"], one)),
            "ratings need a device"
        );
        c.resistor("a", "0", 1.0).unwrap();
        for bad in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let l = Limits {
                pmax: Some(bad),
                ..Limits::default()
            };
            assert_eq!(
                text(c.rate_device("r1", &["a", "0"], l)),
                "ratings must be positive and finite"
            );
        }
        c.voltage("a", "0", dc(1.0), "").unwrap();
        assert_eq!(
            text(c.rate_device("v1", &["a", "0"], limits(0.0, 1.0, 0.0, 0.0))),
            "ratings are not supported for this device"
        );
        assert_eq!(
            text(c.rate_part("x1", &[("a", Some("#I0"))], one)),
            "ratings need a probed current: #I0"
        );
        assert!(!c.is_rated());
        c.rate_device("v1", &["a", "0"], Limits::default()).unwrap();
        assert!(!c.is_rated());
    }
}
