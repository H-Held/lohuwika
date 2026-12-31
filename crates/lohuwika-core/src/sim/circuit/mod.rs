// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Port of `sim/circuit.hpp` and `src/sim/circuit.cpp`: netlist construction of a transient
//! circuit and its MNA solver.
//!
//! Layout: [`settings`] (solver settings and model parameters), [`waveform`] (source
//! waveforms), [`device`] (device records and device laws), [`describe`] (netlist export as
//! JSON), [`transient`] (the time-stepping solver and Newton iteration), [`stepwise`] (the
//! transient in pieces with snapshot and restore).
//!
//! The C++ `Circuit` threw `std::invalid_argument` for invalid parameters; here the builders
//! return [`crate::Result`] with the same messages.
//!
//! ```
//! use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
//! // RC low-pass driven by a 5 V step: v(out) = 5 (1 - exp(-t/RC)), RC = 1 ms.
//! let mut c = Circuit::new();
//! c.voltage("in", "0", Waveform { high: 5.0, ..Waveform::default() }, "").unwrap();
//! c.resistor("in", "out", 1000.0).unwrap();
//! c.capacitor("out", "0", 1e-6).unwrap();
//! let settings = Settings { stop: 1e-3, max_step: 1e-5, ..Settings::default() };
//! let r = c.run(&settings).unwrap();
//! let v = r.samples.last().unwrap().volts[2];
//! assert!((v - 5.0 * (1.0 - (-1.0_f64).exp())).abs() < 0.03);
//! ```

pub mod ac;
pub mod analog;
mod basis;
mod compiled;
mod delay;
pub mod describe;
pub mod device;
pub mod drive;
pub mod hb;
pub mod interference;
mod leakage;
mod linexact;
pub mod load;
pub mod loop_gain;
mod machine;
mod monitor;
pub mod noise;
pub mod pack;
mod pin_current;
pub mod pole_zero;
mod pulses;
pub mod ratings;
mod reduce;
pub mod settings;
mod spill;
pub mod stepwise;
pub mod table;
pub mod transient;
mod vdmos;
pub mod waveform;

use crate::dual::{make_variables, Dual, Scalar};
use crate::error::{invalid, Result};
use crate::expr::Tape;
use crate::ext::LongDouble;
use crate::pattern::PatternReport;
use crate::period_cache::PeriodCacheReport;
use device::{is_ground, valid_charge, Device, Junction, Kind, Term};
use std::collections::BTreeMap;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

pub use ac::{AcError, Admittance, Linear};
pub use analog::AnalogSegment;
pub use compiled::reuse::Plans;
pub use device::{Behaviour, BehaviourGrad};
pub use drive::{ps_to_s, DriveSegment, PinDrive};
pub use hb::{HbCheck, HbError, HbResult, HbSetup, HbStability, MAX_HB_HARMONICS};
pub use interference::{Dip, Harmonic, Interference};
pub use load::{LoadPeak, LoadSegment, PeakShape};
pub use loop_gain::{LoopMargins, Margin};
pub use machine::{
    Machine, MachineAction, MachineEvent, MachineFn, MachineInput, MachineSlots, MachineState,
    MachineTransition,
};
pub use monitor::{I2cPins, SpiPins};
pub use noise::{NoisePoint, NoiseSetup, BOLTZMANN, ELECTRON_CHARGE, NOISE_KELVIN};
pub use pin_current::Terminal;
pub use pole_zero::{PoleZeroError, PoleZeroList, PoleZeroRoot, PoleZeroSetup};
pub use ratings::{Limits, Quantity, RatingCheck, Violation};
pub use settings::{
    BjtParams, DiodeParams, Fast, GateDriver, LedCurve, LteMethod, Method, Settings, FAST_LEVELS,
    MIN_DEFAULT_STEPS, NORMAL_REL_TOL,
};
pub use stepwise::{Snapshot, Transient};
pub use table::{RowSink, Step, Streamed, Table};
pub use transient::shooting::{FoundPeriod, ShootResult, ShootSettings, ShootStart};
pub use vdmos::{VdmosChannel, VdmosGateDrain};
pub use waveform::{WavePoint, Waveform};

/// Largest control count that gets an exact dual-number gradient; larger expressions keep
/// the finite differences (as the C++ `max_dual_controls`).
pub const MAX_DUAL_CONTROLS: usize = 8;

/// Name of the simulation time as a behavioural control (ngspice `time`).
pub const TIME_CONTROL: &str = "#T";

/// Port of a model instance: pin name and the net it connects to.
pub type Port = (String, String);

/// Time, node potentials and probed currents of one accepted time point.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Sample {
    /// Time in seconds.
    pub time: f64,
    /// Node potentials, index 0 is ground (always 0).
    pub volts: Vec<f64>,
    /// One entry per [`SimResult::currents`] name, in amperes.
    pub amps: Vec<f64>,
}

/// DC operating point of a circuit (LoHuWiKa#061), from [`Circuit::operating_point`].
#[derive(Debug, Clone, PartialEq)]
pub struct OperatingPoint {
    /// Node potentials `(node name, volts)` without ground, in node order.
    pub voltages: Vec<(String, f64)>,
    /// Currents `(probe name, amperes)` of the probed voltage sources, in device order;
    /// positive from the source's first node through the source to its second node.
    pub currents: Vec<(String, f64)>,
    /// Convergence aid that was needed: `None` when a direct Newton solve converged,
    /// otherwise `pseudo-transient continuation`.
    pub aid: Option<&'static str>,
}

/// Result of [`Circuit::operating_point`].
#[derive(Debug, Clone, PartialEq)]
pub enum OpOutcome {
    /// Converged.
    Converged(OperatingPoint),
    /// Newton did not converge: largest scaled update of the last iteration and the
    /// unknown it belongs to (node name, or the probe name of a branch current).
    NotConverged {
        /// Largest `|update| / (abs_tol + rel_tol * |value|)` of the last iteration.
        residual: f64,
        /// Node name or branch probe name.
        at: String,
    },
}

/// One point of a DC sweep, from [`Circuit::sweep_point`]; the start of the next one.
#[derive(Debug, Clone, PartialEq)]
pub struct SweepPoint {
    /// Node voltages and probed currents, in the order of a [`SimResult`]; time 0.
    pub sample: Sample,
    /// Solver unknowns and switch states.
    unknowns: Vec<f64>,
    on: Vec<bool>,
}

/// Result of [`Circuit::run`]: nodes, probes, samples and numerical statistics.
///
/// Named `SimResult` (not `Result`) so it does not shadow [`crate::Result`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SimResult {
    /// Node names; index 0 is ground.
    pub nodes: Vec<String>,
    /// Names of probed device currents (`I(<name>)`).
    pub currents: Vec<String>,
    /// Samples in time order.
    pub samples: Vec<Sample>,
    /// Accepted state changes of switches and gate drivers.
    pub switch_events: u32,
    /// Accepted steps.
    pub accepted: u32,
    /// Rejected steps.
    pub rejected: u32,
    /// Newton iterations of all steps.
    pub newton_iterations: u32,
    /// Steps whose LU factors were reused (identical matrix).
    pub matrix_reuses: u32,
    /// Right-hand-limit steps skipped because Newton failed at the tiny step.
    pub post_switch_skipped: u32,
    /// Sparse LU analyses (new pattern or bad pivot).
    pub sparse_symbolic_analyses: u32,
    /// Matrices the sparse LU could not factor, factored by dense LU instead.
    pub sparse_fallbacks: u32,
    /// SparsePlan builds (including pivot rebuilds).
    pub plan_builds: u32,
    /// Matrices handed to dense LU instead of the plan.
    pub plan_fallbacks: u32,
    /// Backend that factored the last matrix: `dense-LU`, `sparse-LU` or `plan`.
    pub backend: String,
    /// Warnings of the run, one per line (empty if none).
    pub warning: String,
    /// Notices of the run, at most one per device (LoHuWiKa#109: inductor current above the
    /// last `l_vs_current` point).
    pub notices: Vec<String>,
    /// Recurring pattern, when [`Settings::pattern`] asked for it (LoHuWiKa#018).
    pub pattern: Option<Box<PatternReport>>,
    /// What the period cache did, when [`Settings::period_cache`] asked for it (LoHuWiKa#031).
    pub period_cache: Option<Box<PeriodCacheReport>>,
    /// Periodic solution the run started in, with [`Settings::shoot`] (LoHuWiKa#030).
    pub shoot: Option<Box<ShootResult>>,
    /// True when [`Settings::operating_point`] found a DC solution.
    pub operating_point: bool,
    /// CPU cores the run used (LoHuWiKa#008), at least 1 after a run.
    pub threads: usize,
    /// Communication links outside of their timing tolerance (LoHuWiKa#041), in time order.
    pub link_violations: Vec<crate::comm::LinkViolation>,
    /// Why a formula of a behavioural source ran in the interpreter of the compiled solver,
    /// not in its loops (LoHuWiKa#192), for example `curve in a formula`; `None` when every
    /// formula ran in the loops, or on the general solver.
    pub interpreted: Option<&'static str>,
}

/// Information about one behavioural source (see [`Circuit::behavioural_sources`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BehaviouralInfo {
    /// Number of control values.
    pub controls: usize,
    /// Whether an exact gradient was registered.
    pub has_gradient: bool,
}

/// Read access to one behavioural source: the plain function, the exact gradient and the
/// `long double` reference (see [`Circuit::behavioural_eval`]). Every method returns `None`
/// when the source does not provide that evaluation or the slices are too short.
#[derive(Clone, Copy)]
pub struct BehaviouralEval<'a> {
    device: &'a Device,
}

impl BehaviouralEval<'_> {
    /// Number of control values.
    #[must_use]
    pub fn controls(&self) -> usize {
        self.device.terms.len()
    }

    /// `f(x)` on plain values.
    #[must_use]
    pub fn value(&self, x: &[f64]) -> Option<f64> {
        if x.len() < self.controls() {
            return None;
        }
        self.device.fn_.as_ref().map(|f| f(x))
    }

    /// Exact gradient: writes `df/dx_k` into `grad` and returns `f(x)`.
    #[must_use]
    pub fn gradient(&self, x: &[f64], grad: &mut [f64]) -> Option<f64> {
        if x.len() < self.controls() || grad.len() < self.controls() {
            return None;
        }
        self.device.fg.as_ref().map(|g| g(x, grad))
    }

    /// `f(x)` evaluated in emulated x87 `long double` ([`LongDouble`]).
    #[must_use]
    pub fn reference(&self, x: &[LongDouble]) -> Option<LongDouble> {
        if x.len() < self.controls() {
            return None;
        }
        self.device.fr.as_ref().map(|r| r(x))
    }
}

/// Behavioural expression written once, evaluated on `f64` and on dual numbers.
///
/// The solver evaluates `eval::<f64>` for the residual and `eval::<Dual<K>>` for the exact
/// Jacobian. Math functions must be called through the [`Scalar`] methods.
///
/// ```
/// use lohuwika_core::dual::Scalar;
/// use lohuwika_core::sim::circuit::Expression;
/// struct Square;
/// impl Expression for Square {
///     fn eval<S: Scalar>(&self, v: &[S]) -> S { v[0] * v[0] }
/// }
/// ```
pub trait Expression: 'static {
    /// Evaluate `f(v)` for the control values `v`.
    fn eval<S: Scalar>(&self, v: &[S]) -> S;
}

/// Netlist instance recorded for the export.
#[derive(Debug, Clone)]
pub(crate) struct Instance {
    pub name: String,
    pub model: String,
    pub ports: Vec<Port>,
}

/// Independently testable transient circuit (MNA with Newton iteration).
///
/// Build it with the element methods, then call [`Circuit::run`]. Elements are kept in
/// insertion order; the order matters for the MNA unknowns and the export.
pub struct Circuit {
    pub(crate) names: Vec<String>,
    pub(crate) mapping: BTreeMap<String, usize>,
    pub(crate) devices: Vec<Device>,
    pub(crate) junctions: Vec<Junction>,
    pub(crate) breakpoints: Vec<f64>,
    pub(crate) initial: BTreeMap<usize, f64>,
    pub(crate) instances: Vec<Instance>,
    pub(crate) current_instance: Option<usize>,
    /// Magnetic couplings of linear inductors (LoHuWiKa#109).
    pub(crate) couplings: Vec<Coupling>,
    /// Common fluxes of saturating coupled windings (LoHuWiKa#328).
    pub(crate) cores: Vec<Core>,
    /// Pin, load and analog drivers (LoHuWiKa#057, LoHuWiKa#106, LoHuWiKa#243), index = [`Device::drive`].
    pub(crate) drivers: Vec<drive::Driver>,
    /// Unique per circuit object of the process: a [`Snapshot`] restores only into a run
    /// of the circuit it was taken from (LoHuWiKa#029).
    pub(crate) id: u64,
    /// Nets that are another name of a node (LoHuWiKa#010), alias -> net.
    pub(crate) aliases: BTreeMap<String, String>,
    /// Second nodes of [`Circuit::meter`]: no leakage conductance in the operating point.
    pub(crate) meter_nodes: Vec<usize>,
    /// See [`Circuit::retry_operating_point`].
    pub(crate) op_retry: bool,
    /// Limits of devices and parts (LoHuWiKa#070); the solver does not read them.
    pub(crate) ratings: Vec<ratings::Rating>,
    /// Pin currents, columns after the other currents (LoHuWiKa#219).
    pub(crate) pins: Vec<pin_current::PinProbe>,
    /// Parts with registers (LoHuWiKa#098); the solver only sees the switches of their outputs.
    pub(crate) monitors: Vec<monitor::MonitorAt>,
    /// State machines (LoHuWiKa#229) and the start values of their slots.
    pub(crate) machines: Vec<machine::MachineAt>,
    pub(crate) slots: Vec<f64>,
    /// See [`Circuit::set_temperature`].
    pub(crate) celsius: f64,
    /// See [`Circuit::keep_net`].
    pub(crate) kept: Vec<usize>,
}

/// Source of [`Circuit`] ids.
static NEXT_CIRCUIT_ID: AtomicU64 = AtomicU64::new(1);

/// Mutual inductance `m` between the inductors with device indices `l1` and `l2`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Coupling {
    pub l1: usize,
    pub l2: usize,
    pub m: f64,
}

/// Common flux `phi(i1 + turns i2)` of two saturating windings with the device indices `l1` and
/// `l2` (LoHuWiKa#328). It adds `phi` to the flux of `l1` and `turns phi` to that of `l2`; the
/// curves of the two devices hold only their leakage fluxes. Every part has one flux of one
/// current, so the pair stores energy and makes none.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Core {
    pub l1: usize,
    pub l2: usize,
    /// Turns of winding 2 per turn of winding 1, negative for inverse coupling.
    pub turns: f64,
    pub curve: crate::magnetics::InductorCurve,
}

impl Core {
    /// Magnetising current in amperes of winding 1; `current` gives that of a device.
    pub fn amps(&self, current: impl Fn(usize) -> f64) -> f64 {
        current(self.l1) + self.turns * current(self.l2)
    }

    /// Both windings with their turns.
    pub fn windings(&self) -> [(usize, f64); 2] {
        [(self.l1, 1.0), (self.l2, self.turns)]
    }
}

/// One winding of [`Circuit::coupled_inductors`]: terminals, inductance and current probe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Winding<'a> {
    /// Dotted terminal.
    pub a: &'a str,
    /// Other terminal.
    pub b: &'a str,
    /// Self-inductance in henries.
    pub henries: f64,
    /// Non-empty: report the winding current as `I(<probe>)`.
    pub probe: &'a str,
}

/// `x` is a finite number above zero (device parameter checks, LoHuWiKa#050).
fn positive(x: f64) -> bool {
    x > 0.0 && x.is_finite()
}

/// MOSFET parameters: positive finite `k`, finite `vth`, finite `lambda >= 0`.
fn mos_params_ok(k: f64, vth: f64, lambda: f64) -> bool {
    positive(k) && vth.is_finite() && lambda >= 0.0 && lambda.is_finite()
}

impl Circuit {
    /// Empty circuit with only the ground node.
    #[must_use]
    pub fn new() -> Self {
        Self {
            names: vec!["0".to_string()],
            mapping: BTreeMap::new(),
            devices: Vec::new(),
            junctions: Vec::new(),
            breakpoints: Vec::new(),
            initial: BTreeMap::new(),
            instances: Vec::new(),
            current_instance: None,
            couplings: Vec::new(),
            cores: Vec::new(),
            drivers: Vec::new(),
            id: NEXT_CIRCUIT_ID.fetch_add(1, Ordering::Relaxed),
            aliases: BTreeMap::new(),
            meter_nodes: Vec::new(),
            op_retry: false,
            ratings: Vec::new(),
            monitors: Vec::new(),
            machines: Vec::new(),
            slots: Vec::new(),
            pins: Vec::new(),
            celsius: 27.0,
            kept: Vec::new(),
        }
    }

    /// Temperature in degC that the parts with registers measure as their die temperature
    /// (LoHuWiKa#218); 27 without a call. The parameters of the other devices do not change:
    /// they are values at the temperature of the caller.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let mut c = Circuit::new();
    /// c.set_temperature(85.0);
    /// ```
    pub fn set_temperature(&mut self, celsius: f64) {
        self.celsius = celsius;
    }

    /// Node index of a net, registering it if it is new. `0` and `GND` (any case) are ground.
    pub fn node(&mut self, name: &str) -> usize {
        if is_ground(name) {
            return 0;
        }
        if let Some(&index) = self.mapping.get(name) {
            return index;
        }
        if let Some(target) = self.aliases.get(name).cloned() {
            return self.node(&target);
        }
        let index = self.names.len();
        self.names.push(name.to_string());
        self.mapping.insert(name.to_string(), index);
        index
    }

    /// Make `net` another name of the node `target` (LoHuWiKa#010): a connection without an
    /// element, so both always have exactly the same potential. `net` gets no column of its
    /// own. Must be called before `net` is used.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let mut c = Circuit::new();
    /// c.alias_net("b", "a").unwrap();
    /// c.resistor("b", "0", 1.0).unwrap();
    /// assert_eq!(c.node_names(), ["0", "a"]);
    /// assert!(c.alias_net("a", "x").is_err());
    /// ```
    ///
    /// # Errors
    /// `net` is ground, already used, already an alias, or `target` leads back to `net`.
    pub fn alias_net(&mut self, net: &str, target: &str) -> Result<()> {
        let mut end = target;
        while let Some(next) = self.aliases.get(end) {
            end = next;
        }
        if is_ground(net)
            || end == net
            || self.mapping.contains_key(net)
            || self.aliases.contains_key(net)
        {
            return invalid(format!("net {net} cannot become an alias of {target}"));
        }
        let end = end.to_string();
        self.aliases.insert(net.to_string(), end);
        Ok(())
    }

    /// Net whose node `net` is: the target of an alias ([`alias_net`](Self::alias_net)), else
    /// `net` itself.
    #[must_use]
    pub fn canonical<'a>(&'a self, net: &'a str) -> &'a str {
        self.aliases.get(net).map_or(net, String::as_str)
    }

    /// Names of the alias nets, sorted.
    pub fn alias_nets(&self) -> impl Iterator<Item = &str> {
        self.aliases.keys().map(String::as_str)
    }

    /// Let the voltage-controlled switch added last take its state from its control voltage
    /// in the operating point (LoHuWiKa#010). Without this call a switch keeps its initial
    /// state until the first time step.
    ///
    /// # Errors
    /// The last device is not a switch.
    pub fn settle_switch(&mut self) -> Result<()> {
        match self.devices.last_mut() {
            Some(d) if d.kind() == Kind::Sw => {
                d.settles = true;
                Ok(())
            }
            _ => invalid("settle_switch needs a switch as last device"),
        }
    }

    fn add(&mut self, mut device: Device) {
        device.instance = self.current_instance;
        self.devices.push(device);
    }

    /// Resistor of `ohms` between `a` and `b`.
    ///
    /// # Errors
    /// Non-positive or non-finite resistance.
    pub fn resistor(&mut self, a: &str, b: &str, ohms: f64) -> Result<()> {
        if ohms.is_nan() || ohms <= 0.0 || !ohms.is_finite() {
            return invalid("resistor must be positive finite");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::R, na, nb);
        d.v = ohms;
        self.add(d);
        Ok(())
    }

    /// Capacitor of `farads` between `a` and `b`.
    ///
    /// # Errors
    /// Non-positive or non-finite capacitance.
    pub fn capacitor(&mut self, a: &str, b: &str, farads: f64) -> Result<()> {
        if farads.is_nan() || farads <= 0.0 || !farads.is_finite() {
            return invalid("capacitor must be positive finite");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::C, na, nb);
        d.v = farads;
        self.add(d);
        Ok(())
    }

    /// Inductor of `henries`; a non-empty `probe` reports its current as `I(<probe>)`
    /// (positive from `a` through the inductor to `b`).
    ///
    /// # Errors
    /// Non-positive or non-finite inductance.
    pub fn inductor(&mut self, a: &str, b: &str, henries: f64, probe: &str) -> Result<()> {
        if henries.is_nan() || henries <= 0.0 || !henries.is_finite() {
            return invalid("inductor must be positive finite");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::L, na, nb);
        d.v = henries;
        d.probe = probe.to_string();
        self.add(d);
        Ok(())
    }

    /// Saturating inductor with the incremental inductance `curve` (LoHuWiKa#109); a non-empty
    /// `probe` reports its current as `I(<probe>)`. A current above the last table point uses
    /// the last inductance and adds one entry to [`SimResult::notices`].
    ///
    /// ```
    /// use lohuwika_core::magnetics::InductorCurve;
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// // 1 V across 10 uH falling to 5 uH at 2 A: the current rises faster after 1 A.
    /// let curve = InductorCurve::new("L1", &[(0.0, 10e-6), (1.0, 10e-6), (2.0, 5e-6)]).unwrap();
    /// let mut c = Circuit::new();
    /// c.voltage("a", "0", Waveform { low: 1.0, high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.saturable_inductor("a", "0", curve, "L1").unwrap();
    /// let s = Settings { stop: 10e-6, max_step: 10e-9, adaptive: false, ..Settings::default() };
    /// let r = c.run(&s).unwrap();
    /// // Flux 1 V * 10 us = 10 uWb is reached at exactly 1 A.
    /// let i = r.samples.last().unwrap().amps[0];
    /// assert!((i - 1.0).abs() < 1e-3, "{i}");
    /// ```
    ///
    /// # Errors
    /// None today; the curve was checked by [`InductorCurve::new`](crate::magnetics::InductorCurve::new).
    pub fn saturable_inductor(
        &mut self,
        a: &str,
        b: &str,
        curve: crate::magnetics::InductorCurve,
        probe: &str,
    ) -> Result<()> {
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::L, na, nb);
        d.v = curve.inductance(0.0);
        d.curve = Some(curve);
        d.probe = probe.to_string();
        self.add(d);
        Ok(())
    }

    /// Give a linear inductor that is in the circuit already the saturation `curve`, as
    /// [`saturable_inductor`](Self::saturable_inductor) (LoHuWiKa#316). `device` is its index:
    /// [`devices`](Self::devices)` - 1` right after the inductor was added.
    ///
    /// ```
    /// use lohuwika_core::magnetics::InductorCurve;
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let curve = InductorCurve::new("L1", &[(0.0, 10e-6), (2.0, 5e-6)]).unwrap();
    /// let mut c = Circuit::new();
    /// c.inductor("a", "0", 10e-6, "L1").unwrap();
    /// c.resistor("a", "0", 1e3).unwrap();
    /// c.saturate(0, curve.clone()).unwrap();
    /// assert!(c.saturate(1, curve).is_err(), "a resistor");
    /// ```
    ///
    /// # Errors
    /// Another kind of device, or an inductor that is coupled or has a curve; nothing changed.
    pub fn saturate(
        &mut self,
        device: usize,
        curve: crate::magnetics::InductorCurve,
    ) -> Result<()> {
        let coupled = |c: &Coupling| c.l1 == device || c.l2 == device;
        let free = !self.couplings.iter().any(coupled);
        match self.devices.get_mut(device) {
            Some(d) if free && d.kind() == Kind::L && d.curve.is_none() => {
                d.v = curve.inductance(0.0);
                d.curve = Some(curve);
                Ok(())
            }
            _ => invalid("saturate needs a linear inductor without coupling"),
        }
    }

    /// Two magnetically coupled linear windings (LoHuWiKa#109): `v1 = L1 di1/dt + M di2/dt`,
    /// `v2 = M di1/dt + L2 di2/dt` with `M = k sqrt(L1 L2)`. Currents flow from `a` to `b`
    /// of each winding; `a` is the dotted end, so negative `k` is inverse coupling.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform, Winding};
    /// // 1 V on winding 1, winding 2 open through 1 MOhm: v2 = k sqrt(L2/L1) * 1 V.
    /// let mut c = Circuit::new();
    /// c.voltage("p", "0", Waveform { low: 1.0, high: 1.0, ..Waveform::default() }, "").unwrap();
    /// let w1 = Winding { a: "p", b: "0", henries: 10e-6, probe: "" };
    /// let w2 = Winding { a: "s", b: "0", henries: 40e-6, probe: "" };
    /// c.coupled_inductors(w1, w2, 0.5).unwrap();
    /// c.resistor("s", "0", 1e6).unwrap();
    /// let s = Settings { stop: 1e-6, max_step: 1e-8, adaptive: false, ..Settings::default() };
    /// let r = c.run(&s).unwrap();
    /// let v2 = r.samples.last().unwrap().volts[2];
    /// assert!((v2 - 1.0).abs() < 1e-3, "{v2}");
    /// ```
    ///
    /// # Errors
    /// Non-positive or non-finite inductance; `|k| >= 1`
    /// (`error E1371: <probe1>: coupling k must satisfy |k| < 1`).
    pub fn coupled_inductors(&mut self, w1: Winding<'_>, w2: Winding<'_>, k: f64) -> Result<()> {
        if k.is_nan() || k.abs() >= 1.0 {
            let name = if w1.probe.is_empty() {
                "coupled"
            } else {
                w1.probe
            };
            return invalid(format!(
                "error E1371: {name}: coupling k must satisfy |k| < 1"
            ));
        }
        if !(positive(w1.henries) && positive(w2.henries)) {
            return invalid("inductor must be positive finite");
        }
        let l1 = self.devices.len();
        self.inductor(w1.a, w1.b, w1.henries, w1.probe)?;
        let l2 = self.devices.len();
        self.inductor(w2.a, w2.b, w2.henries, w2.probe)?;
        self.couple(l1, l2, k)
    }

    /// Couple two linear inductors that are in the circuit already, as
    /// [`coupled_inductors`](Self::coupled_inductors) (LoHuWiKa#287). `l1` and `l2` are their
    /// device indices: [`devices`](Self::devices)` - 1` right after the inductor was added. The
    /// first terminal of each inductor is the dotted end.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let mut c = Circuit::new();
    /// c.inductor("p", "0", 10e-6, "").unwrap();
    /// c.resistor("s", "0", 1e3).unwrap();
    /// c.inductor("s", "0", 40e-6, "").unwrap();
    /// c.couple(0, 2, -0.5).unwrap();
    /// assert!(c.couple(0, 2, -0.5).is_err(), "coupled already");
    /// assert!(c.couple(0, 1, 0.5).is_err(), "a resistor");
    /// ```
    ///
    /// # Errors
    /// `|k| >= 1`, a device that is no linear inductor, or two inductors that are the same or
    /// coupled already; nothing changed.
    pub fn couple(&mut self, l1: usize, l2: usize, k: f64) -> Result<()> {
        if k.is_nan() || k.abs() >= 1.0 {
            return invalid("error E1371: coupled: coupling k must satisfy |k| < 1");
        }
        let henries = |l: usize| match self.devices.get(l) {
            Some(d) if d.kind() == Kind::L && d.curve.is_none() => Some(d.v),
            _ => None,
        };
        let (Some(h1), Some(h2)) = (henries(l1), henries(l2)) else {
            return invalid("couple needs two linear inductors");
        };
        let pair = |c: &Coupling| (c.l1, c.l2) == (l1, l2) || (c.l1, c.l2) == (l2, l1);
        if l1 == l2 || self.couplings.iter().any(pair) {
            return invalid("couple needs two inductors that are not coupled with each other yet");
        }
        let m = k * (h1 * h2).sqrt();
        self.couplings.push(Coupling { l1, l2, m });
        Ok(())
    }

    /// Couple two linear inductors that are in the circuit already, with saturation
    /// (LoHuWiKa#328). `curve` is the inductance of winding `l1` over its own current with
    /// winding `l2` open; its value at 0 A becomes the inductance of `l1`. Winding `l2` keeps its
    /// inductance at 0 A and has `n = sqrt(L2 / L1)` turns per turn of `l1`: the core saturates at
    /// the same ampere-turns. With the flux `phi(i)` of the curve and `s` the sign of `k`:
    ///
    /// - `phi1 = (1 - |k|) phi(i1) + |k| phi(i1 + s n i2)`
    /// - `phi2 = n (1 - |k|) phi(n i2) + s n |k| phi(i1 + s n i2)`
    ///
    /// At small currents that is `M = k sqrt(L1 L2)`, as [`couple`](Self::couple). `|k| = 1` is
    /// allowed: both windings then have the common flux only. A current beyond the table adds one
    /// entry to [`SimResult::notices`] per winding (`name2` names `l2`) and one for the sum.
    ///
    /// ```
    /// use lohuwika_core::magnetics::InductorCurve;
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let curve = InductorCurve::new("L1", &[(0.0, 10e-6), (2.0, 5e-6)]).unwrap();
    /// let mut c = Circuit::new();
    /// c.inductor("p", "0", 10e-6, "").unwrap();
    /// c.inductor("s", "0", 40e-6, "").unwrap();
    /// c.couple_saturating(0, 1, -0.5, curve.clone(), "L2").unwrap();
    /// assert!(c.couple_saturating(0, 1, -0.5, curve, "L2").is_err(), "coupled already");
    /// ```
    ///
    /// # Errors
    /// `|k| > 1`, a device that is no linear inductor, or inductors that are the same or coupled
    /// already; nothing changed.
    pub fn couple_saturating(
        &mut self,
        l1: usize,
        l2: usize,
        k: f64,
        curve: crate::magnetics::InductorCurve,
        name2: &str,
    ) -> Result<()> {
        if k.is_nan() || k.abs() > 1.0 {
            return invalid("couple_saturating: coupling k must satisfy |k| <= 1");
        }
        let coupled = |l: usize| self.couplings.iter().any(|c| c.l1 == l || c.l2 == l);
        let linear = |l: usize| {
            let d = self.devices.get(l)?;
            (d.kind() == Kind::L && d.curve.is_none() && !coupled(l)).then_some(d.v)
        };
        let (Some(_), Some(h2), true) = (linear(l1), linear(l2), l1 != l2) else {
            return invalid("couple_saturating needs two linear inductors without coupling");
        };
        let h1 = curve.inductance(0.0);
        let n = (h2 / h1).sqrt();
        let leakage = 1.0 - k.abs();
        let name = curve.name().to_owned();
        let own = [
            (l1, h1, curve.scaled(&name, 1.0, leakage)),
            (l2, h2, curve.scaled(name2, 1.0 / n, n * n * leakage)),
        ];
        for (l, henries, leak) in own {
            self.devices[l].v = henries;
            self.devices[l].curve = Some(leak);
        }
        self.cores.push(Core {
            l1,
            l2,
            turns: n.copysign(k),
            curve: curve.scaled(&format!("{name} with {name2}"), 1.0, k.abs()),
        });
        Ok(())
    }

    /// Voltage source with waveform `wave`; a non-empty `probe` reports its branch current
    /// as `I(<probe>)` (positive from `a` through the source to `b`).
    ///
    /// # Errors
    /// Invalid waveform (see [`Waveform::validate`]).
    pub fn voltage(&mut self, a: &str, b: &str, wave: Waveform, probe: &str) -> Result<()> {
        wave.validate()?;
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::V, na, nb);
        d.wave = wave;
        d.probe = probe.to_string();
        self.add(d);
        Ok(())
    }

    /// Report the branch current of an existing voltage source, behavioural voltage source or
    /// inductor (control name `#I<n>`, as returned by [`ammeter`](Self::ammeter)) as
    /// `I(<probe>)`.
    ///
    /// # Errors
    /// Empty probe, malformed control, or a device that is not a voltage-like branch.
    pub fn probe_current(&mut self, control: &str, probe: &str) -> Result<()> {
        if probe.is_empty() || !control.starts_with("#I") {
            return invalid("probe_current needs a name and an \"#I<n>\" control");
        }
        let k = parse_index(&control[2..])?;
        match self.devices.get(k) {
            Some(d) if matches!(d.kind(), Kind::V | Kind::Bv | Kind::L) => {}
            _ => {
                return invalid(format!(
                    "probe_current must name a voltage source: {control}"
                ));
            }
        }
        self.devices[k].probe = probe.to_string();
        Ok(())
    }

    /// [`probe_current`](Self::probe_current) for the device added last (LoHuWiKa#010).
    ///
    /// # Errors
    /// Empty probe, or the last device is not a voltage-like branch.
    pub fn probe_last_current(&mut self, probe: &str) -> Result<()> {
        let k = self.devices.len().saturating_sub(1);
        self.probe_current(&format!("#I{k}"), probe)
    }

    /// Initial potential of a net (SPICE `.ic`). Without [`Settings::operating_point`] (`uic`)
    /// the transient starts from these values, other nets from 0 V. With it the net is held
    /// at the value while the operating point of the transient is computed, and released
    /// from the first time step on (LoHuWiKa#182). [`Circuit::operating_point`] does not
    /// hold it.
    ///
    /// # Errors
    /// Ground or non-finite value.
    pub fn initial_voltage(&mut self, net: &str, volts: f64) -> Result<()> {
        if is_ground(net) || !volts.is_finite() {
            return invalid("initial voltage needs a non-ground net and a finite value");
        }
        let n = self.node(net);
        self.initial.insert(n, volts);
        Ok(())
    }

    /// Voltage sources alone fix the net to ground at t = 0, and not at `volts`: an
    /// [`initial_voltage`](Self::initial_voltage) there has no effect. The value of a
    /// behavioural source is not known here and counts as different.
    #[must_use]
    pub fn fixed_by_source(&self, net: &str, volts: f64) -> bool {
        let mut net = net;
        while let Some(target) = self.aliases.get(net) {
            net = target;
        }
        let Some(&goal) = self.mapping.get(net) else {
            return false;
        };
        // Potentials reached from ground through voltage sources only; NaN: not known.
        let mut known = BTreeMap::from([(0, 0.0)]);
        loop {
            let before = known.len();
            for d in &self.devices {
                let rise = match d.kind() {
                    Kind::V => d.wave.at(0.0),
                    Kind::Bv => f64::NAN,
                    _ => continue,
                };
                match (known.get(&d.a).copied(), known.get(&d.b).copied()) {
                    (Some(a), None) => drop(known.insert(d.b, a - rise)),
                    (None, Some(b)) => drop(known.insert(d.a, b + rise)),
                    _ => {}
                }
            }
            if known.len() == before {
                break;
            }
        }
        let same = |v: f64| (v - volts).abs() <= 1e-9 * volts.abs().max(1.0);
        known.get(&goal).is_some_and(|&v| !same(v))
    }

    /// Finite-impedance event-trace driver on an analog net: a voltage source to a driver node
    /// behind `output_ohms`.
    ///
    /// # Errors
    /// Empty trace, invalid resistance, driver equal to the net, or a ground driver node.
    pub fn trace_driver(
        &mut self,
        net: &str,
        driver_node: &str,
        trace: &[WavePoint],
        output_ohms: f64,
    ) -> Result<()> {
        if trace.is_empty()
            || output_ohms.is_nan()
            || output_ohms <= 0.0
            || !output_ohms.is_finite()
            || driver_node == net
            || is_ground(driver_node)
        {
            return invalid("invalid trace driver");
        }
        let source = Waveform {
            trace: trace.to_vec(),
            ..Waveform::default()
        };
        self.voltage(driver_node, "0", source, "")?;
        self.resistor(driver_node, net, output_ohms)
    }

    /// Ideal constant current source of `amps` from `a` to `b`.
    ///
    /// # Errors
    /// Non-finite current.
    pub fn current(&mut self, a: &str, b: &str, amps: f64) -> Result<()> {
        if !amps.is_finite() {
            return invalid("current must be finite");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::I, na, nb);
        d.v = amps;
        self.add(d);
        Ok(())
    }

    /// Current source from `a` to `b` with a waveform (values in amperes).
    ///
    /// # Errors
    /// Invalid waveform.
    pub fn current_wave(&mut self, a: &str, b: &str, wave: Waveform) -> Result<()> {
        wave.validate()?;
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::I, na, nb);
        d.wave = wave;
        d.shaped = true;
        self.add(d);
        Ok(())
    }

    /// Pin driver on `net` (LoHuWiKa#057): logic output with levels `drive.low` and
    /// `drive.high` behind `drive.ohms`, at `high_at_start` from t = 0 on. Built as a
    /// resistor `ohms` from `net` to ground and a current source `level / ohms` into `net`
    /// (Norton form: same net voltage, no extra node). The level follows the schedule set
    /// with [`Transient::drive`]; returns the driver index for it.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, PinDrive, Settings};
    /// let mut c = Circuit::new();
    /// let pin = c.pin_driver("led", PinDrive { low: 0.0, high: 3.3, ohms: 25.0, edge: 0.0 }, true).unwrap();
    /// assert_eq!(pin, 0);
    /// c.resistor("led", "0", 25.0).unwrap();
    /// let r = c.run(&Settings { stop: 1e-6, max_step: 1e-7, ..Settings::default() }).unwrap();
    /// assert!((r.samples.last().unwrap().volts[1] - 1.65).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// Levels not finite, or `ohms` not positive and finite.
    pub fn pin_driver(&mut self, net: &str, drive: PinDrive, high_at_start: bool) -> Result<usize> {
        if !(drive.low.is_finite() && drive.high.is_finite() && positive(drive.ohms)) {
            return invalid("pin driver needs finite levels and a positive finite resistance");
        }
        if !(drive.edge.is_finite() && drive.edge >= 0.0) {
            return invalid("pin driver needs a finite edge length of at least 0");
        }
        self.resistor(net, "0", drive.ohms)?;
        let index = self.drivers.len();
        let nb = self.node(net);
        let mut d = Device::new(Kind::I, 0, nb);
        d.shaped = true;
        d.drive = Some(index);
        self.add(d);
        self.drivers.push(drive::Driver {
            amps_low: drive.low / drive.ohms,
            amps_high: drive.high / drive.ohms,
            high_at_start,
            edge: drive.edge,
            load: None,
            analog: None,
        });
        Ok(index)
    }

    /// Load driver (LoHuWiKa#106): current source from net `a` through the source to net
    /// `b` with the current `first` from t = 0 on. The current follows the schedule set with
    /// [`Transient::load`] and changes over `edge` seconds. Returns the driver index for it;
    /// pin and load drivers share the count.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, LoadSegment, Settings, Transient, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { low: 3.3, high: 3.3, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "vdd", 1.0).unwrap();
    /// let mcu = c.load_driver("vdd", "0", LoadSegment::constant(0, 0.1), 10e-9).unwrap();
    /// let settings = Settings { stop: 1e-3, max_step: 1e-5, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// t.load(mcu, LoadSegment::constant(500_000_000, 0.02)).unwrap(); // after 500 us
    /// t.advance_to(1e-3).unwrap();
    /// let r = t.result().unwrap();
    /// let vdd = r.nodes.iter().position(|n| n == "vdd").unwrap();
    /// assert!((r.samples[1].volts[vdd] - 3.2).abs() < 1e-9);
    /// assert!((r.samples.last().unwrap().volts[vdd] - 3.28).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// `first` with a [`LoadSegment::problem`] or a start other than 0, or `edge` not
    /// positive and finite.
    pub fn load_driver(
        &mut self,
        a: &str,
        b: &str,
        first: LoadSegment,
        edge: f64,
    ) -> Result<usize> {
        if let Some(problem) = first.problem() {
            return invalid(format!("load driver: {problem}"));
        }
        if first.start_ps != 0 || !positive(edge) {
            return invalid("load driver needs a start at 0 and a positive finite edge length");
        }
        let index = self.drivers.len();
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::I, na, nb);
        d.shaped = true;
        d.drive = Some(index);
        self.add(d);
        self.drivers.push(drive::Driver {
            amps_low: 0.0,
            amps_high: 0.0,
            high_at_start: false,
            edge,
            load: Some(first),
            analog: None,
        });
        Ok(index)
    }

    /// Analog driver on `net` (LoHuWiKa#243): a source with a free voltage behind `ohms`, off at
    /// t = 0. Off means no current: only 1e-12 S to ground stay, as for an open switch of a
    /// gate driver. The output follows the schedule set with [`Transient::analog`]; a change
    /// takes `edge` seconds (0: step), see [`analog`]. Returns the driver index for it; all drivers share
    /// the count. No extra node.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{AnalogSegment, Circuit, Settings, Transient};
    /// let mut c = Circuit::new();
    /// let dac = c.analog_driver("dac", 100.0, 1e-9).unwrap();
    /// c.resistor("dac", "0", 100.0).unwrap();
    /// let settings = Settings { stop: 3e-6, max_step: 1e-7, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// t.analog(dac, AnalogSegment::on(1_000_000, 1.65)).unwrap(); // after 1 us
    /// t.analog(dac, AnalogSegment::off(2_000_000)).unwrap();
    /// t.advance_to(3e-6).unwrap();
    /// let at = |us: f64| t.result().unwrap().samples.iter().find(|s| s.time >= us * 1e-6).unwrap().volts[1];
    /// assert!(at(0.5).abs() < 1e-9);
    /// assert!((at(1.5) - 0.825).abs() < 1e-6);
    /// assert!(at(2.5).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// `ohms` or its reciprocal not positive and finite, or `edge` negative or not finite.
    pub fn analog_driver(&mut self, net: &str, ohms: f64, edge: f64) -> Result<usize> {
        if !(positive(ohms) && positive(1.0 / ohms)) {
            return invalid("analog driver needs a positive finite resistance");
        }
        if !(edge.is_finite() && edge >= 0.0) {
            return invalid("analog driver needs a finite edge length of at least 0");
        }
        let index = self.drivers.len();
        let nb = self.node(net);
        let mut d = Device::new(Kind::I, 0, nb);
        d.shaped = true;
        d.drive = Some(index);
        self.add(d);
        self.drivers.push(drive::Driver {
            amps_low: 0.0,
            amps_high: 0.0,
            high_at_start: false,
            edge,
            load: None,
            analog: Some(ohms),
        });
        Ok(index)
    }

    /// Number of drivers ([`pin_driver`](Self::pin_driver), [`load_driver`](Self::load_driver)
    /// and [`analog_driver`](Self::analog_driver)).
    #[must_use]
    pub fn pin_drivers(&self) -> usize {
        self.drivers.len()
    }

    /// Simple exponential diode `is*(exp(v/vt)-1)` from anode `a` to cathode `b`.
    ///
    /// # Errors
    /// Non-positive or non-finite parameters.
    pub fn diode(&mut self, a: &str, b: &str, is: f64, vt: f64) -> Result<()> {
        if !(positive(is) && positive(vt)) {
            return invalid("invalid diode parameters");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::D, na, nb);
        d.v = is;
        d.p = vt;
        self.add(d);
        Ok(())
    }

    /// Diode with reverse breakdown and junction charges ([`DiodeParams`]).
    ///
    /// The breakdown knee is chosen like ngspice `dioTemp` so that the current at `-bv` equals
    /// `ibv`. With `cjo > 0` or `tt > 0` the junction also stores a charge that is integrated
    /// with the circuit's method.
    ///
    /// # Errors
    /// Invalid diode, breakdown or charge parameters.
    pub fn diode_model(&mut self, a: &str, b: &str, m: &DiodeParams) -> Result<()> {
        if !(m.is > 0.0 && m.vt > 0.0 && m.is.is_finite() && m.vt.is_finite()) {
            return invalid("invalid diode parameters");
        }
        if !(m.bv >= 0.0
            && m.bv.is_finite()
            && m.ibv > 0.0
            && m.ibv.is_finite()
            && m.nbv > 0.0
            && m.nbv.is_finite())
        {
            return invalid("invalid diode breakdown parameters");
        }
        if !valid_charge(m.cjo, m.vj, m.m, m.fc, m.tt) {
            return invalid("invalid diode charge parameters (cjo, vj, m, fc, tt)");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::D, na, nb);
        d.v = m.is;
        d.p = m.vt;
        if m.bv > 0.0 {
            // ngspice dioTemp: knee voltage so that the breakdown current at -bv equals ibv.
            const VTH: f64 = 0.02585;
            const RELTOL: f64 = 1e-3;
            let mut knee = m.bv;
            if m.ibv.partial_cmp(&(m.is * m.bv / VTH)) != Some(std::cmp::Ordering::Less) {
                let tol = RELTOL * m.ibv;
                let mut xbv = m.bv - m.nbv * VTH * lohuwika_math::ln(1.0 + m.ibv / m.is);
                for _ in 0..25 {
                    xbv = m.bv - m.nbv * VTH * lohuwika_math::ln(m.ibv / m.is + 1.0 - xbv / VTH);
                    let xcbv =
                        m.is * (lohuwika_math::exp((m.bv - xbv) / (m.nbv * VTH)) - 1.0 + xbv / VTH);
                    if (xcbv - m.ibv).abs() <= tol {
                        break;
                    }
                }
                knee = xbv;
            }
            if !(knee > 0.0 && knee.is_finite()) {
                return invalid("diode breakdown knee voltage not positive");
            }
            d.r = knee; // effective breakdown voltage
            d.s = m.nbv * VTH; // breakdown slope voltage
            d.t = m.bv; // as given, for the export
            d.u = m.ibv; // as given, for the export
            d.q = m.nbv;
        }
        let owner = self.devices.len();
        self.add(d);
        if m.cjo > 0.0 || m.tt > 0.0 {
            self.junctions.push(Junction {
                a: na,
                b: nb,
                cj0: m.cjo,
                vj: m.vj,
                m: m.m,
                fc: m.fc,
                tt: m.tt,
                is: m.is,
                vt: m.vt,
                knee: self.devices[owner].r,
                slope: self.devices[owner].s,
                part: owner,
                role: "",
            });
        }
        Ok(())
    }

    /// Approximate Shichman-Hodges enhancement N-channel MOSFET.
    ///
    /// # Errors
    /// Non-positive `k`, negative `lambda` or a non-finite parameter.
    #[allow(clippy::too_many_arguments)]
    pub fn nmos(
        &mut self,
        drain: &str,
        gate: &str,
        source: &str,
        k: f64,
        vth: f64,
        lambda: f64,
    ) -> Result<()> {
        if !mos_params_ok(k, vth, lambda) {
            return invalid("invalid NMOS parameters");
        }
        self.mos(Kind::Nmos, drain, gate, source, k, vth, lambda)
    }

    /// Approximate Shichman-Hodges enhancement P-channel MOSFET (threshold of SPICE VTO sign).
    ///
    /// # Errors
    /// Non-positive `k`, negative `lambda`, or non-finite parameters.
    #[allow(clippy::too_many_arguments)]
    pub fn pmos(
        &mut self,
        drain: &str,
        gate: &str,
        source: &str,
        k: f64,
        vth: f64,
        lambda: f64,
    ) -> Result<()> {
        if !mos_params_ok(k, vth, lambda) {
            return invalid("invalid PMOS parameters");
        }
        self.mos(Kind::Pmos, drain, gate, source, k, vth, lambda)
    }

    #[allow(clippy::too_many_arguments)]
    fn mos(
        &mut self,
        kind: Kind,
        drain: &str,
        gate: &str,
        source: &str,
        k: f64,
        vth: f64,
        lambda: f64,
    ) -> Result<()> {
        let (nd, ns, ng) = (self.node(drain), self.node(source), self.node(gate));
        let mut d = Device::new(kind, nd, ns);
        d.c = ng;
        d.v = k;
        d.p = vth;
        d.q = lambda;
        self.add(d);
        Ok(())
    }

    /// NPN transistor, Ebers-Moll transport model with all four regions.
    ///
    /// `icc = is*(exp(vbe/vt)-1)`, `iec = is*(exp(vbc/vt)-1)`, `ic = icc - iec*(1+1/beta_r)`,
    /// `ib = icc/beta + iec/beta_r`.
    ///
    /// # Errors
    /// Non-positive or non-finite parameters.
    #[allow(clippy::too_many_arguments)]
    pub fn npn(
        &mut self,
        collector: &str,
        base: &str,
        emitter: &str,
        is: f64,
        beta: f64,
        beta_r: f64,
        vt: f64,
    ) -> Result<()> {
        self.bjt(Kind::Npn, collector, base, emitter, is, beta, beta_r, vt)
    }

    /// PNP transistor, the voltage and current mirror of [`npn`](Self::npn).
    ///
    /// # Errors
    /// As [`npn`](Self::npn).
    #[allow(clippy::too_many_arguments)]
    pub fn pnp(
        &mut self,
        collector: &str,
        base: &str,
        emitter: &str,
        is: f64,
        beta: f64,
        beta_r: f64,
        vt: f64,
    ) -> Result<()> {
        self.bjt(Kind::Pnp, collector, base, emitter, is, beta, beta_r, vt)
    }

    #[allow(clippy::too_many_arguments)]
    fn bjt(
        &mut self,
        kind: Kind,
        c: &str,
        b: &str,
        e: &str,
        is: f64,
        beta: f64,
        beta_r: f64,
        vt: f64,
    ) -> Result<()> {
        if !(is > 0.0
            && beta > 0.0
            && beta_r > 0.0
            && is.is_finite()
            && beta.is_finite()
            && beta_r.is_finite()
            && vt > 0.0
            && vt.is_finite())
        {
            return invalid(if kind == Kind::Npn {
                "invalid NPN parameters"
            } else {
                "invalid PNP parameters"
            });
        }
        let (nc, ne, nb) = (self.node(c), self.node(e), self.node(b));
        let mut d = Device::new(kind, nc, ne);
        d.c = nb;
        d.v = is;
        d.p = beta;
        d.q = beta_r;
        d.s = vt;
        self.add(d);
        Ok(())
    }

    /// NPN transistor with junction and diffusion charges ([`BjtParams`]).
    ///
    /// # Errors
    /// Invalid parameters, including charge parameters.
    pub fn npn_model(&mut self, c: &str, b: &str, e: &str, m: &BjtParams) -> Result<()> {
        self.bjt_model(Kind::Npn, c, b, e, m)
    }

    /// PNP transistor with junction and diffusion charges ([`BjtParams`]).
    ///
    /// # Errors
    /// Invalid parameters, including charge parameters.
    pub fn pnp_model(&mut self, c: &str, b: &str, e: &str, m: &BjtParams) -> Result<()> {
        self.bjt_model(Kind::Pnp, c, b, e, m)
    }

    fn bjt_model(&mut self, kind: Kind, c: &str, b: &str, e: &str, m: &BjtParams) -> Result<()> {
        let npn_type = kind == Kind::Npn;
        if !valid_charge(m.cje, m.vje, m.mje, m.fc, m.tf)
            || !valid_charge(m.cjc, m.vjc, m.mjc, m.fc, m.tr)
        {
            return invalid(if npn_type {
                "invalid NPN charge parameters"
            } else {
                "invalid PNP charge parameters"
            });
        }
        if !(m.vaf >= 0.0 && m.vaf.is_finite() && m.var >= 0.0 && m.var.is_finite()) {
            return invalid("Early voltages vaf and var must be finite and not negative");
        }
        self.bjt(kind, c, b, e, m.is, m.bf, m.br, m.vt)?;
        let owner = self.devices.len() - 1;
        if m.vaf > 0.0 {
            self.devices[owner].r = 1.0 / m.vaf;
        }
        if m.var > 0.0 {
            self.devices[owner].t = 1.0 / m.var;
        }
        let nb = self.node(b);
        let ne = self.node(e);
        let nc = self.node(c);
        // NPN: junctions b->e and b->c; PNP: e->b and c->b (ngspice multiplies by the type).
        let add_junction = |circuit: &mut Circuit,
                            other: usize,
                            cj0: f64,
                            vj: f64,
                            mj: f64,
                            tt: f64,
                            role: &'static str| {
            if !(cj0 > 0.0 || tt > 0.0) {
                return;
            }
            let (a, bb) = if npn_type { (nb, other) } else { (other, nb) };
            circuit.junctions.push(Junction {
                a,
                b: bb,
                cj0,
                vj,
                m: mj,
                fc: m.fc,
                tt,
                is: m.is,
                vt: m.vt,
                knee: 0.0,
                slope: 0.0,
                part: owner,
                role,
            });
        };
        add_junction(self, ne, m.cje, m.vje, m.mje, m.tf, "be");
        add_junction(self, nc, m.cjc, m.vjc, m.mjc, m.tr, "bc");
        Ok(())
    }

    /// Voltage-controlled switch between `a` and `b`: closed (`ron`) while
    /// `v(ctrl_p) - v(ctrl_n)` is above `threshold + hysteresis`, open (`roff`) below
    /// `threshold - hysteresis`, otherwise the previous state is kept.
    ///
    /// # Errors
    /// Non-positive or non-finite resistances or negative hysteresis.
    #[allow(clippy::too_many_arguments)]
    pub fn voltage_switch(
        &mut self,
        a: &str,
        b: &str,
        ctrl_p: &str,
        ctrl_n: &str,
        ron: f64,
        roff: f64,
        threshold: f64,
        hysteresis: f64,
        initially_on: bool,
    ) -> Result<()> {
        if !(ron > 0.0
            && roff > 0.0
            && ron.is_finite()
            && roff.is_finite()
            && threshold.is_finite()
            && hysteresis >= 0.0
            && hysteresis.is_finite())
        {
            return invalid("invalid switch parameters");
        }
        let (na, nb, np, nn) = (
            self.node(a),
            self.node(b),
            self.node(ctrl_p),
            self.node(ctrl_n),
        );
        let mut d = Device::new(Kind::Sw, na, nb);
        d.c = np;
        d.d = nn;
        d.v = ron;
        d.p = roff;
        d.q = threshold;
        d.r = hysteresis;
        d.initial = initially_on;
        self.add(d);
        Ok(())
    }

    /// Behavioural low-side gate-driver channel (input, output, VDD and GND pins).
    ///
    /// # Errors
    /// Invalid parameters, or an output net equal to a supply or the input.
    pub fn gate_driver(
        &mut self,
        input: &str,
        output: &str,
        vdd: &str,
        gnd: &str,
        m: &GateDriver,
    ) -> Result<()> {
        if !(m.r_high > 0.0
            && m.r_low > 0.0
            && m.r_high.is_finite()
            && m.r_low.is_finite()
            && m.threshold.is_finite()
            && m.hysteresis >= 0.0
            && m.hysteresis.is_finite()
            && m.delay_on >= 0.0
            && m.delay_off >= 0.0
            && m.delay_on.is_finite()
            && m.delay_off.is_finite())
        {
            return invalid("invalid gate driver parameters");
        }
        if output == vdd || output == gnd || input == output {
            return invalid("gate driver output must be a separate net");
        }
        let (ni, ng, no, nd) = (
            self.node(input),
            self.node(gnd),
            self.node(output),
            self.node(vdd),
        );
        let mut d = Device::new(Kind::Drv, ni, ng);
        d.c = no;
        d.d = nd;
        d.v = m.r_high;
        d.p = m.r_low;
        d.q = m.threshold;
        d.r = m.hysteresis;
        d.s = m.delay_on;
        d.t = m.delay_off;
        self.add(d);
        Ok(())
    }

    /// Fitted LED strand from anode to cathode; `probe` reports its current as `I(<probe>)`.
    ///
    /// # Errors
    /// Non-positive or non-finite curve parameters or non-finite temperature data.
    pub fn led_strand(
        &mut self,
        anode: &str,
        cathode: &str,
        curve: &LedCurve,
        probe: &str,
    ) -> Result<()> {
        if !(positive(curve.k)
            && positive(curve.s)
            && positive(curve.p)
            && curve.u0.is_finite()
            && curve.temp_c.is_finite()
            && curve.tc_v_per_k.is_finite())
        {
            return invalid("invalid LED curve parameters");
        }
        let (na, nc) = (self.node(anode), self.node(cathode));
        let mut d = Device::new(Kind::Led, na, nc);
        d.led = curve.clone();
        d.probe = probe.to_string();
        self.add(d);
        Ok(())
    }

    /// Insert a 0 V ammeter from `a` to `b` and return the control name of its current
    /// (flowing `a` to `b`) for behavioural sources.
    ///
    /// # Errors
    /// Never fails for valid nets; returns the voltage-source error otherwise.
    pub fn ammeter(&mut self, a: &str, b: &str) -> Result<String> {
        self.voltage(a, b, Waveform::default(), "")?;
        Ok(format!("#I{}", self.devices.len() - 1))
    }

    /// [`ammeter`](Self::ammeter) from `a` to the new net `inner` (LoHuWiKa#010) that reads
    /// exactly the current of the devices on `inner`: the leakage conductance every other
    /// node gets in the operating point (1 pS) is left out there.
    ///
    /// # Errors
    /// `inner` is ground or already used.
    pub fn meter(&mut self, a: &str, inner: &str) -> Result<String> {
        if is_ground(inner) || self.mapping.contains_key(self.canonical(inner)) {
            return invalid(format!("meter needs a new net, got {inner}"));
        }
        let control = self.ammeter(a, inner)?;
        let node = self.node(inner);
        self.meter_nodes.push(node);
        Ok(control)
    }

    /// Let the operating point retry a failed step of its continuation with a smaller step
    /// (LoHuWiKa#010). Needed for sources with high gain and a limit, for example the model
    /// of an amplifier with feedback. Off by default.
    pub fn retry_operating_point(&mut self) {
        self.op_retry = true;
    }

    fn control_term(&mut self, control: &str) -> Result<Term> {
        if control == TIME_CONTROL {
            return Ok(Term::Time);
        }
        if let Some(k) = machine::slot_index(control) {
            return match k? {
                k if k < self.slots.len() => Ok(Term::Slot(k)),
                _ => invalid(format!("no slot {control}")),
            };
        }
        if let Some(rest) = control.strip_prefix("#I") {
            let k = parse_index(rest)?;
            return match self.devices.get(k) {
                Some(d) if matches!(d.kind(), Kind::V | Kind::Bv) => Ok(Term::Current(k)),
                _ => invalid(format!(
                    "current control must name a voltage source: {control}"
                )),
            };
        }
        Ok(Term::Node(self.node(control)))
    }

    /// Behavioural current source from `a` to `b` (ngspice `B a b I=f(...)`).
    ///
    /// The current `f(v)` flows from `a` through the source to `b`; `v` holds the control
    /// values (net potentials, `#I<n>` currents, or [`TIME_CONTROL`]). The Jacobian is taken
    /// numerically.
    ///
    /// # Errors
    /// Empty control list or an invalid control name.
    pub fn behavioural_current(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        f: Behaviour,
        probe: &str,
    ) -> Result<()> {
        self.behavioural_current_grad(a, b, controls, f, None, probe)
    }

    /// Behavioural current source with an exact gradient (see
    /// [`behavioural_current`](Self::behavioural_current)). `gradient` must return `f(v)` and
    /// write `df/dv_k`.
    ///
    /// # Errors
    /// As [`behavioural_current`](Self::behavioural_current).
    pub fn behavioural_current_grad(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        f: Behaviour,
        gradient: Option<BehaviourGrad>,
        probe: &str,
    ) -> Result<()> {
        if controls.is_empty() {
            return invalid("behavioural current needs a function and control nets");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::Bi, na, nb);
        for c in controls {
            d.terms.push(self.control_term(c)?);
        }
        d.fn_ = Some(Rc::new(f));
        d.fg = gradient.map(Rc::new);
        d.probe = probe.to_string();
        self.add(d);
        Ok(())
    }

    /// Behavioural current source from a generic [`Expression`] with an exact Jacobian for up
    /// to [`MAX_DUAL_CONTROLS`] controls (finite differences above that).
    ///
    /// # Errors
    /// As [`behavioural_current`](Self::behavioural_current).
    pub fn behavioural_current_expr<E: Expression + Clone>(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        expr: E,
        probe: &str,
    ) -> Result<()> {
        let value = expr.clone();
        let reference = expr.clone();
        let f: Behaviour = Box::new(move |v: &[f64]| value.eval::<f64>(v));
        let gradient = gradient_of(expr, controls.len());
        self.behavioural_current_grad(a, b, controls, f, gradient, probe)?;
        self.attach_reference(reference);
        Ok(())
    }

    /// Nonlinear charge between `a` and `b` (LoHuWiKa#216): `q(v)` coulombs, with the controls
    /// of [`behavioural_current`](Self::behavioural_current). The current `dq/dt` flows from
    /// `a` through the element to `b`. The integrator works on the charge, not on
    /// `C(v) dv/dt`, so the charge it moves is exactly `q(end) - q(start)`. `gradient` as in
    /// [`behavioural_current_grad`](Self::behavioural_current_grad); without one the Jacobian
    /// is taken numerically. In the operating point the element carries no current.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// // q = 1 uF * v(out): the RC step of the type-level example.
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 5.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "out", 1000.0).unwrap();
    /// c.charge("out", "0", &["out"], Box::new(|v: &[f64]| 1e-6 * v[0]), None).unwrap();
    /// let settings = Settings { stop: 1e-3, max_step: 1e-5, ..Settings::default() };
    /// let r = c.run(&settings).unwrap();
    /// let v = r.samples.last().unwrap().volts[2];
    /// assert!((v - 5.0 * (1.0 - (-1.0_f64).exp())).abs() < 0.03);
    /// ```
    ///
    /// # Errors
    /// Empty control list or an invalid control name.
    pub fn charge(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        q: Behaviour,
        gradient: Option<BehaviourGrad>,
    ) -> Result<()> {
        if controls.is_empty() {
            return invalid("charge needs a function and control nets");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::Charge, na, nb);
        for c in controls {
            d.terms.push(self.control_term(c)?);
        }
        d.fn_ = Some(Rc::new(q));
        d.fg = gradient.map(Rc::new);
        self.add(d);
        Ok(())
    }

    /// Behavioural voltage source (ngspice `B a b V=f(...)`): `v(a) - v(b) = f(v)`. Adds one
    /// branch unknown like an independent voltage source.
    ///
    /// # Errors
    /// Empty control list, equal nets, or invalid control names.
    pub fn behavioural_voltage(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        f: Behaviour,
        gradient: Option<BehaviourGrad>,
    ) -> Result<()> {
        if controls.is_empty() {
            return invalid("behavioural voltage needs a function and control nets");
        }
        if a == b || (is_ground(a) && is_ground(b)) {
            return invalid("behavioural voltage needs two different nets");
        }
        let (na, nb) = (self.node(a), self.node(b));
        let mut d = Device::new(Kind::Bv, na, nb);
        for c in controls {
            d.terms.push(self.control_term(c)?);
        }
        d.fn_ = Some(Rc::new(f));
        d.fg = gradient.map(Rc::new);
        self.add(d);
        Ok(())
    }

    /// Behavioural voltage source from a generic [`Expression`] (exact Jacobian for up to
    /// [`MAX_DUAL_CONTROLS`] controls).
    ///
    /// # Errors
    /// As [`behavioural_voltage`](Self::behavioural_voltage).
    pub fn behavioural_voltage_expr<E: Expression + Clone>(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        expr: E,
    ) -> Result<()> {
        let value = expr.clone();
        let reference = expr.clone();
        let f: Behaviour = Box::new(move |v: &[f64]| value.eval::<f64>(v));
        let gradient = gradient_of(expr, controls.len());
        self.behavioural_voltage(a, b, controls, f, gradient)?;
        self.attach_reference(reference);
        Ok(())
    }

    /// Behavioural current source from `a` to `b` whose current is the formula `tape`
    /// (LoHuWiKa#192). `controls[k]` names the value of `tape.controls[k]`, as in
    /// [`behavioural_current`](Self::behavioural_current). Value and exact gradient come from
    /// [`evaluate`](crate::expr::evaluate) (dual numbers up to [`MAX_DUAL_CONTROLS`]
    /// controls, differences above), the small-signal analysis gets the exact gradient also
    /// above. The breakpoints of the tape become breakpoints of the circuit. The compiled
    /// solver runs the formula in its own loops, with the same bits.
    ///
    /// ```
    /// use lohuwika_core::expr::{ControlKind, ControlRef, Instr, OpCode, Tape};
    /// use lohuwika_core::sim::circuit::{Circuit, OpOutcome, Settings, Waveform};
    /// // i = 1 mA/V * v(a)
    /// let i = |op, arg| Instr { op, arg };
    /// let tape = Tape {
    ///     code: vec![i(OpCode::Const, 0), i(OpCode::Control, 0), i(OpCode::Mul, 0)],
    ///     constants: vec![1e-3],
    ///     controls: vec![ControlRef { kind: ControlKind::Node, name: "a".into() }],
    ///     max_stack: 2,
    ///     ..Tape::default()
    /// };
    /// let mut c = Circuit::new();
    /// c.voltage("a", "0", Waveform { high: 2.0, ..Waveform::default() }, "").unwrap();
    /// c.behavioural_current_tape("b", "0", &["a"], tape, "").unwrap();
    /// c.resistor("b", "0", 1e3).unwrap();
    /// let OpOutcome::Converged(op) = c.operating_point(&Settings::default()).unwrap() else {
    ///     panic!("converges");
    /// };
    /// // 2 mA from b through the source to ground: b at -2 V.
    /// let b = op.voltages.iter().find(|v| v.0 == "b").unwrap().1;
    /// assert!((b + 2.0).abs() < 1e-6, "{b}");
    /// ```
    ///
    /// # Errors
    /// As [`behavioural_current`](Self::behavioural_current); a tape that
    /// [`Tape::check`](crate::expr::Tape::check) refuses, another number of controls than
    /// the tape reads, or a breakpoint that is not finite.
    pub fn behavioural_current_tape(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        tape: Tape,
        probe: &str,
    ) -> Result<()> {
        let (f, gradient, wide) = self.tape_functions(controls, &tape)?;
        self.behavioural_current_grad(a, b, controls, f, gradient, probe)?;
        self.attach_tape(tape, wide)
    }

    /// Behavioural voltage source `v(a) - v(b) = tape` (LoHuWiKa#192), otherwise as
    /// [`behavioural_current_tape`](Self::behavioural_current_tape).
    ///
    /// ```
    /// use lohuwika_core::expr::{ControlKind, ControlRef, Instr, OpCode, Tape};
    /// use lohuwika_core::sim::circuit::{Circuit, OpOutcome, Settings, Waveform};
    /// // v(b) = v(a)^2
    /// let i = |op, arg| Instr { op, arg };
    /// let tape = Tape {
    ///     code: vec![i(OpCode::Control, 0), i(OpCode::Sqr, 0)],
    ///     controls: vec![ControlRef { kind: ControlKind::Node, name: "a".into() }],
    ///     max_stack: 1,
    ///     ..Tape::default()
    /// };
    /// let mut c = Circuit::new();
    /// c.voltage("a", "0", Waveform { high: 1.5, ..Waveform::default() }, "").unwrap();
    /// c.behavioural_voltage_tape("b", "0", &["a"], tape).unwrap();
    /// c.resistor("b", "0", 1e3).unwrap();
    /// let OpOutcome::Converged(op) = c.operating_point(&Settings::default()).unwrap() else {
    ///     panic!("converges");
    /// };
    /// let b = op.voltages.iter().find(|v| v.0 == "b").unwrap().1;
    /// assert!((b - 2.25).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// As [`behavioural_voltage`](Self::behavioural_voltage) and
    /// [`behavioural_current_tape`](Self::behavioural_current_tape).
    pub fn behavioural_voltage_tape(
        &mut self,
        a: &str,
        b: &str,
        controls: &[&str],
        tape: Tape,
    ) -> Result<()> {
        let (f, gradient, wide) = self.tape_functions(controls, &tape)?;
        self.behavioural_voltage(a, b, controls, f, gradient)?;
        self.attach_tape(tape, wide)
    }

    /// Value, gradient and small-signal gradient of a checked `tape` with `controls`.
    fn tape_functions(
        &self,
        controls: &[&str],
        tape: &Tape,
    ) -> Result<(Behaviour, Option<BehaviourGrad>, Option<BehaviourGrad>)> {
        if let Err(e) = tape.check() {
            return invalid(format!("behavioural tape: {e}"));
        }
        if controls.len() != tape.controls.len() {
            return invalid(format!(
                "behavioural tape reads {} control(s), {} given",
                tape.controls.len(),
                controls.len()
            ));
        }
        if tape.breakpoints.iter().any(|t| !t.is_finite()) {
            return invalid("breakpoint time must be finite");
        }
        Ok((
            crate::expr::value(tape.clone()),
            crate::expr::gradient(tape.clone(), controls.len()),
            crate::expr::wide_gradient(tape),
        ))
    }

    /// Keep `tape` and the small-signal gradient on the device added last, and add the
    /// breakpoints of the tape (all finite: [`Self::tape_functions`]).
    fn attach_tape(&mut self, tape: Tape, wide: Option<BehaviourGrad>) -> Result<()> {
        for &t in &tape.breakpoints {
            self.breakpoint(t)?;
        }
        if let Some(g) = wide {
            self.small_signal_gradient(g)?;
        }
        if let Some(d) = self.devices.last_mut() {
            d.tape = Some(tape);
        }
        Ok(())
    }

    /// Linear controlled source (SPICE E, G) from `a` to `b`: a voltage or a current of
    /// `gain * (v(plus) - v(minus))`.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, OpOutcome, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 0.5, ..Waveform::default() }, "").unwrap();
    /// c.controlled_source(true, ["out", "0"], ["in", "0"], 3.0).unwrap();
    /// c.resistor("out", "0", 1e3).unwrap();
    /// let OpOutcome::Converged(op) = c.operating_point(&Settings::default()).unwrap() else {
    ///     panic!("linear circuit");
    /// };
    /// assert!((op.voltages[1].1 - 1.5).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// Equal nets of a voltage source, or invalid control names.
    pub fn controlled_source(
        &mut self,
        voltage: bool,
        [a, b]: [&str; 2],
        controls: [&str; 2],
        gain: f64,
    ) -> Result<()> {
        let f: Behaviour = Box::new(move |v: &[f64]| gain * (v[0] - v[1]));
        let gradient: BehaviourGrad = Box::new(move |v: &[f64], g: &mut [f64]| {
            g[0] = gain;
            g[1] = -gain;
            gain * (v[0] - v[1])
        });
        if voltage {
            self.behavioural_voltage(a, b, &controls, f, Some(gradient))?;
        } else {
            self.behavioural_current_grad(a, b, &controls, f, Some(gradient), "")?;
        }
        if let Some(d) = self.devices.last_mut() {
            d.gain = Some(gain);
        }
        Ok(())
    }

    /// Voltage source `v(a) - v(b)` that repeats `v(plus) - v(minus)` after `seconds`
    /// (LoHuWiKa#078). In the operating point both are equal; before t = 0 the input is taken as
    /// constant.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// let ramp = Waveform { pulse: true, high: 1.0, rise: 1e-3, on: 1.0, period: 2.0, ..Waveform::default() };
    /// c.voltage("in", "0", ramp, "").unwrap();
    /// c.delayed_voltage(["out", "0"], ["in", "0"], 0.5e-3).unwrap();
    /// let r = c.run(&Settings { stop: 1e-3, max_step: 1e-4, ..Settings::default() }).unwrap();
    /// assert!((r.samples.last().unwrap().volts[2] - 0.5).abs() < 1e-9);
    /// ```
    ///
    /// # Errors
    /// Equal nets, invalid control names, or `seconds` is not above 0 and finite.
    pub fn delayed_voltage(
        &mut self,
        [a, b]: [&str; 2],
        controls: [&str; 2],
        seconds: f64,
    ) -> Result<()> {
        if !(seconds > 0.0 && seconds.is_finite()) {
            return invalid("delay must be above 0 and finite");
        }
        self.controlled_source(true, [a, b], controls, 1.0)?;
        let number = self.devices.iter().filter(|d| d.delay.is_some()).count();
        if let Some(d) = self.devices.last_mut() {
            d.gain = None;
            d.delay = Some((number, seconds));
        }
        Ok(())
    }

    /// Store the `long double` reference evaluation of `expr`, and its gradient for the
    /// small-signal analysis, on the device added last.
    fn attach_reference<E: Expression + Clone>(&mut self, expr: E) {
        if let Some(d) = self.devices.last_mut() {
            d.small = ac::wide_gradient(expr.clone(), d.terms.len());
            d.fr = Some(Box::new(move |v: &[LongDouble]| expr.eval::<LongDouble>(v)));
        }
    }

    /// Behavioural sources in insertion order (current and voltage kinds).
    #[must_use]
    pub fn behavioural_sources(&self) -> Vec<BehaviouralInfo> {
        self.devices
            .iter()
            .filter(|d| matches!(d.kind(), Kind::Bi | Kind::Bv))
            .map(|d| BehaviouralInfo {
                controls: d.terms.len(),
                has_gradient: d.fg.is_some(),
            })
            .collect()
    }

    /// Evaluator of behavioural source `index` (position in [`behavioural_sources`](Self::behavioural_sources)),
    /// or `None` when there is no such source.
    #[must_use]
    pub fn behavioural_eval(&self, index: usize) -> Option<BehaviouralEval<'_>> {
        self.devices
            .iter()
            .filter(|d| matches!(d.kind(), Kind::Bi | Kind::Bv))
            .nth(index)
            .map(|device| BehaviouralEval { device })
    }

    /// Register a time breakpoint: the transient lands exactly on `t` and restarts with a
    /// short first-order step afterwards. Times `<= 0` are ignored.
    ///
    /// # Errors
    /// Non-finite time.
    pub fn breakpoint(&mut self, t: f64) -> Result<()> {
        if !t.is_finite() {
            return invalid("breakpoint time must be finite");
        }
        if t <= 0.0 {
            return Ok(());
        }
        match self.breakpoints.binary_search_by(|x| x.total_cmp(&t)) {
            Ok(_) => {}
            Err(pos) => self.breakpoints.insert(pos, t),
        }
        Ok(())
    }

    /// Open an instance scope for the netlist export (no effect on the simulation). Devices
    /// added through the returned guard are tagged with the instance; it derefs to the circuit.
    pub fn instance(&mut self, name: &str, model: &str, ports: Vec<Port>) -> InstanceScope<'_> {
        self.instances.push(Instance {
            name: name.to_string(),
            model: model.to_string(),
            ports,
        });
        let index = self.instances.len() - 1;
        let previous = self.current_instance.replace(index);
        InstanceScope {
            circuit: self,
            previous,
        }
    }

    /// Solve the transient described by `settings`. Same as one [`Transient`] driven to
    /// `settings.stop` in one piece; [`Transient`] runs it in pieces.
    ///
    /// # Errors
    /// Invalid settings, an empty circuit, singular matrices, Newton failure at the minimum
    /// step, or a violated voltage-source constraint (ill-conditioned matrix).
    pub fn run(&self, settings: &Settings) -> Result<SimResult> {
        self.run_with_warning(settings, &mut String::new())
    }

    /// As [`Circuit::run`]; `warning` gets [`SimResult::warning`] also when the run fails
    /// after its start.
    ///
    /// # Errors
    /// As [`Circuit::run`].
    pub fn run_with_warning(&self, settings: &Settings, warning: &mut String) -> Result<SimResult> {
        if settings.compiled
            || settings.linexact
            || settings.reduce
            || settings.pattern.is_some()
            || settings.shoot.is_some()
        {
            return Ok(table::run(self, settings, warning, None, None)?.into_samples());
        }
        transient::run(self, settings, warning)
    }

    /// Node names (index 0 is ground) and names of the probed currents, as `nodes` and
    /// `currents` of a [`SimResult`].
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let mut c = Circuit::new();
    /// c.resistor("a", "0", 1.0).unwrap();
    /// assert_eq!(c.columns().0.len(), 2);
    /// ```
    #[must_use]
    pub fn columns(&self) -> (Vec<String>, Vec<String>) {
        (self.names.clone(), self.current_names())
    }

    /// [`run`](Self::run) without keeping the samples: each one goes to `sink` as a row
    /// `time, node voltages without ground, probed currents` and `samples` of the result
    /// stays empty. The memory does not grow with the simulated time.
    ///
    /// On an error the rows handed out before it are valid samples of an incomplete run.
    ///
    /// # Errors
    /// As [`run`](Self::run).
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "i(v1)").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let s = Settings { stop: 1e-3, ..Settings::default() };
    /// let mut rows = Vec::new();
    /// let r = c.run_rows(&s, &mut |row| rows.push(row.to_vec())).unwrap();
    /// let kept = c.run(&s).unwrap();
    /// assert!(r.samples.is_empty());
    /// assert_eq!(rows.len(), kept.samples.len());
    /// let last = kept.samples.last().unwrap();
    /// assert_eq!(rows.last().unwrap()[..], [last.time, last.volts[1], last.volts[2], last.amps[0]]);
    /// ```
    pub fn run_rows(&self, settings: &Settings, sink: &mut dyn FnMut(&[f64])) -> Result<SimResult> {
        self.run_rows_with_warning(settings, &mut String::new(), sink)
    }

    /// As [`Circuit::run_rows`]; `warning` gets [`SimResult::warning`] also when the run
    /// fails after its start (as [`Circuit::run_with_warning`]).
    ///
    /// # Errors
    /// As [`Circuit::run`].
    pub fn run_rows_with_warning(
        &self,
        settings: &Settings,
        warning: &mut String,
        sink: &mut dyn FnMut(&[f64]),
    ) -> Result<SimResult> {
        if settings.compiled || settings.linexact || settings.reduce || settings.shoot.is_some() {
            let table = table::run(self, settings, warning, None, None)?;
            table.rows().for_each(|r| sink(&r));
            return Ok(table.result);
        }
        transient::run_rows(self, settings, warning, &mut |row, _| {
            sink(row);
            false
        })
    }

    /// [`run`](Self::run) with the samples in one flat [`Table`] in memory: the fast way to
    /// get them, and the only one that uses [`Settings::compiled`] directly.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, LteMethod, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let s = Settings {
    ///     stop: 1e-3,
    ///     adaptive: true,
    ///     lte_method: LteMethod::Predictor,
    ///     predict_guess: true,
    ///     compiled: true,
    ///     ..Settings::default()
    /// };
    /// let table = c.run_table(&s).unwrap();
    /// assert_eq!(table.fallback, None);
    /// let last = table.rows().last().unwrap();
    /// assert!((last[2] - (1.0 - (-1.0_f64).exp())).abs() < 1e-3);
    /// ```
    ///
    /// # Errors
    /// As [`run`](Self::run).
    pub fn run_table(&self, settings: &Settings) -> Result<Table> {
        table::run(self, settings, &mut String::new(), None, None)
    }

    /// As [`Circuit::run_table`]; `warning` gets [`SimResult::warning`] also when the run
    /// fails after its start (as [`Circuit::run_with_warning`]).
    ///
    /// # Errors
    /// As [`Circuit::run`].
    pub fn run_table_with_warning(
        &self,
        settings: &Settings,
        warning: &mut String,
    ) -> Result<Table> {
        table::run(self, settings, warning, None, None)
    }

    /// [`run_table`](Self::run_table) without a table (LoHuWiKa#196): the same rows, solver
    /// choice and fast-level steps, but each row goes to `sink` and is not kept; the memory
    /// does not grow with the simulated time. [`RowSink::restart`] voids the rows before it.
    /// `warning` as in [`Circuit::run_with_warning`].
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, RowSink, Settings, Waveform};
    /// struct Last(Vec<f64>, usize);
    /// impl RowSink for Last {
    ///     fn row(&mut self, row: &[f64]) {
    ///         self.0 = row.to_vec();
    ///         self.1 += 1;
    ///     }
    ///     fn restart(&mut self) {
    ///         self.1 = 0;
    ///     }
    /// }
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let s = Settings { stop: 1e-3, compiled: true, ..Settings::default() };
    /// let mut last = Last(Vec::new(), 0);
    /// let ran = c.run_stream(&s, &mut String::new(), &mut last).unwrap();
    /// let table = c.run_table(&s).unwrap();
    /// assert!(ran.result.samples.is_empty());
    /// assert_eq!(last.1, table.len());
    /// assert_eq!(last.0[..], table.rows().last().unwrap()[..]);
    /// ```
    ///
    /// # Errors
    /// As [`Circuit::run`].
    pub fn run_stream(
        &self,
        settings: &Settings,
        warning: &mut String,
        sink: &mut dyn RowSink,
    ) -> Result<Streamed> {
        table::drive(self, settings, warning, sink)
    }

    /// As [`Circuit::run_table_with_warning`], but the table keeps only the columns `keep`
    /// (indices of a full row, time is `0`, ascending) (LoHuWiKa#165, `.save`).
    ///
    /// # Errors
    /// As [`Circuit::run`].
    pub fn run_table_keeping(
        &self,
        settings: &Settings,
        warning: &mut String,
        keep: Vec<usize>,
    ) -> Result<Table> {
        table::run(self, settings, warning, Some(keep), None)
    }

    /// As [`Circuit::run_table_with_warning`] or, with `keep`, [`Circuit::run_table_keeping`];
    /// `watcher` gets every row, restart and step too (LoHuWiKa#019). The table is the same.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, RowSink, Settings, Step, Waveform};
    /// #[derive(Default)]
    /// struct Last(f64, u32);
    /// impl RowSink for Last {
    ///     fn row(&mut self, _: &[f64]) {}
    ///     fn restart(&mut self) {}
    ///     fn step(&mut self, step: &Step<'_>) {
    ///         (self.0, self.1) = (step.time, step.accepted);
    ///     }
    /// }
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform { high: 1.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("in", "0", 1e3).unwrap();
    /// let s = Settings { stop: 1e-3, ..Settings::default() };
    /// let mut last = Last::default();
    /// let table = c.run_table_watched(&s, &mut String::new(), None, &mut last).unwrap();
    /// assert!((last.0 - 1e-3).abs() < 1e-12);
    /// assert_eq!(last.1, table.result.accepted);
    /// ```
    ///
    /// # Errors
    /// As [`Circuit::run`].
    pub fn run_table_watched(
        &self,
        settings: &Settings,
        warning: &mut String,
        keep: Option<Vec<usize>>,
        watcher: &mut dyn RowSink,
    ) -> Result<Table> {
        table::run(self, settings, warning, keep, Some(watcher))
    }

    /// Periodic steady state by shooting (LoHuWiKa#030): the state that repeats after
    /// `shoot.period`, without a simulation of the start-up. Newton starts from the start of
    /// the run of `settings`. To simulate from there use [`Settings::shoot`].
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, ShootSettings, Waveform};
    /// // RC low-pass, tau = 1 ms, at a square wave of 100 us: the start-up takes 100 periods.
    /// let mut c = Circuit::new();
    /// let square = Waveform {
    ///     pulse: true, high: 1.0, rise: 1e-7, fall: 1e-7, on: 49.9e-6, period: 1e-4,
    ///     ..Waveform::default()
    /// };
    /// c.voltage("in", "0", square, "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let s = Settings { stop: 1e-3, max_step: 1e-6, ..Settings::default() };
    /// let found = c.shoot(&s, &ShootSettings::new(1e-4)).unwrap();
    /// assert_eq!(found.states, ["v(out)"]);
    /// assert!((found.x0[0] - 0.4875).abs() < 1e-3);
    /// // The transition of one period is exp(-T / tau).
    /// assert!((found.phi[0][0] - (-0.1_f64).exp()).abs() < 1e-4);
    /// ```
    ///
    /// # Errors
    /// `E0360` no convergence, `E0362` period not above 0, `E0363` no or no single periodic
    /// solution, `E0365` a part with a memory that is no state, `E0366` a source does not
    /// repeat, `E0367` period after `stop`, `E0368` another pattern than at the start (`docs/api/shooting.md`); else as [`Circuit::run`].
    pub fn shoot(&self, settings: &Settings, shoot: &ShootSettings) -> Result<ShootResult> {
        transient::shooting::shoot(self, settings, shoot)
    }

    /// Period for [`Circuit::shoot`] when nobody knows it (LoHuWiKa#173): run `settings` until
    /// the pattern of [`Settings::pattern`] is settled, and on to the next whole number of
    /// periods. The run is on the general solver in normal mode. `warning` as in
    /// [`Circuit::run_with_warning`].
    ///
    /// ```
    /// use lohuwika_core::pattern::PatternSettings;
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, ShootSettings, Waveform};
    /// let mut c = Circuit::new();
    /// let square = Waveform {
    ///     pulse: true, high: 1.0, rise: 1e-7, fall: 1e-7, on: 49.9e-6, period: 1e-4,
    ///     ..Waveform::default()
    /// };
    /// c.voltage("in", "0", square, "").unwrap();
    /// c.resistor("in", "out", 1e3).unwrap();
    /// c.capacitor("out", "0", 1e-6).unwrap();
    /// let pattern = PatternSettings { probe: Some("v(in)".into()), ..PatternSettings::default() };
    /// let s = Settings { stop: 0.01, max_step: 1e-6, pattern: Some(pattern), ..Settings::default() };
    /// let found = c.find_period(&s, &mut String::new()).unwrap();
    /// assert_eq!((found.period_s, found.from_source), (1e-4, true));
    /// let shoot = ShootSettings { start: Some(found.start), ..ShootSettings::new(found.period_s) };
    /// assert!((c.shoot(&s, &shoot).unwrap().x0[0] - 0.4875).abs() < 1e-3);
    /// ```
    ///
    /// # Errors
    /// `E0320` no such signal, `E0364` no settled pattern before `settings.stop`, `E0365` a part
    /// with a memory that shooting cannot set; else as [`Circuit::run`].
    pub fn find_period(&self, settings: &Settings, warning: &mut String) -> Result<FoundPeriod> {
        transient::shooting::auto::find_period(self, settings, warning)
    }

    /// DC operating point with the same code and values as the start of [`Circuit::run`]
    /// with [`Settings::operating_point`] (LoHuWiKa#061). Only the tolerances of `settings`
    /// matter; `stop` and `max_step` must be valid as for a run.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, OpOutcome, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// let dc = Waveform { high: 10.0, ..Waveform::default() };
    /// c.voltage("in", "0", dc, "i(v1)").unwrap();
    /// c.resistor("in", "mid", 1e3).unwrap();
    /// c.resistor("mid", "0", 1e3).unwrap();
    /// let OpOutcome::Converged(op) = c.operating_point(&Settings::default()).unwrap() else {
    ///     panic!("divider converges");
    /// };
    /// assert!((op.voltages[1].1 - 5.0).abs() < 1e-6);
    /// assert!((op.currents[0].1 + 5e-3).abs() < 1e-9);
    /// assert_eq!(op.aid, None);
    /// ```
    ///
    /// # Errors
    /// As [`Circuit::run`] (invalid settings, empty circuit, singular matrix); a Newton
    /// solve that does not converge is [`OpOutcome::NotConverged`], not an error.
    pub fn operating_point(&self, settings: &Settings) -> Result<OpOutcome> {
        match transient::operating_point(self, settings)? {
            transient::OpRun::Converged { result, direct } => {
                let sample = &result.samples[0];
                let voltages = self.names[1..]
                    .iter()
                    .cloned()
                    .zip(sample.volts[1..].iter().copied())
                    .collect();
                let pins = sample.amps[sample.amps.len() - self.pins.len()..].iter();
                let pins = pins.copied();
                let currents = self
                    .devices
                    .iter()
                    .filter(|d| d.is_probed())
                    .zip(sample.amps.iter().copied())
                    .filter(|(d, _)| d.kind() == Kind::V)
                    .map(|(d, a)| (d.probe.clone(), a))
                    .chain(self.pins.iter().map(|p| p.name.clone()).zip(pins))
                    .collect();
                Ok(OpOutcome::Converged(OperatingPoint {
                    voltages,
                    currents,
                    aid: (!direct).then_some("pseudo-transient continuation"),
                }))
            }
            transient::OpRun::NotConverged { residual, unknown } => {
                let at = self.unknown_name(unknown);
                Ok(OpOutcome::NotConverged { residual, at })
            }
        }
    }

    /// Node name of an unknown, or the probe name of a branch current.
    fn unknown_name(&self, unknown: usize) -> String {
        let nodes = self.names.len() - 1;
        if unknown < nodes {
            return self.names[unknown + 1].clone();
        }
        // Branch unknowns follow the nodes in device order (L, V, Bv).
        self.devices
            .iter()
            .filter(|d| matches!(d.kind(), Kind::L | Kind::V | Kind::Bv))
            .nth(unknown - nodes)
            .map(|d| d.probe.clone())
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| format!("branch {}", unknown - nodes))
    }

    /// Give the voltage or current source with index `device` the constant `value`, instead of
    /// its value or waveform (LoHuWiKa#064). The index is [`devices`](Self::devices)` - 1` right
    /// after the source was added.
    ///
    /// # Errors
    /// No such source, or `value` is not finite.
    pub fn set_source(&mut self, device: usize, value: f64) -> Result<()> {
        if !value.is_finite() {
            return invalid("source value must be finite");
        }
        match self.devices.get_mut(device) {
            Some(d) if d.kind() == Kind::V => {
                d.wave = Waveform {
                    high: value,
                    ..Waveform::default()
                };
            }
            Some(d) if d.kind() == Kind::I => {
                d.v = value;
                d.shaped = false;
                d.wave = Waveform::default();
            }
            _ => return invalid("set_source needs a voltage or current source"),
        }
        Ok(())
    }

    /// New value of the resistor, capacitor or linear inductor with index `device`, in ohms,
    /// farads or henries (LoHuWiKa#198). Couplings to other inductors keep their value.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::Circuit;
    /// let mut c = Circuit::new();
    /// c.resistor("a", "0", 1e3).unwrap();
    /// c.set_value(0, 2e3).unwrap();
    /// assert!(c.set_value(0, 0.0).is_err());
    /// ```
    ///
    /// # Errors
    /// Another kind of device, or a value that is not positive and finite; nothing changed.
    pub fn set_value(&mut self, device: usize, value: f64) -> Result<()> {
        if !positive(value) {
            return invalid("element value must be positive finite");
        }
        match self.devices.get_mut(device) {
            Some(d) if matches!(d.kind(), Kind::R | Kind::C | Kind::L) && d.curve.is_none() => {
                d.v = value;
                Ok(())
            }
            _ => invalid("set_value needs a resistor, capacitor or linear inductor"),
        }
    }

    /// Value that [`set_value`](Self::set_value) or [`set_source`](Self::set_source) would change
    /// (LoHuWiKa#074). `None`: another kind of device, or a source with a waveform.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Waveform};
    /// let mut c = Circuit::new();
    /// c.resistor("a", "0", 1e3).unwrap();
    /// c.voltage("a", "0", Waveform { high: 5.0, ..Waveform::default() }, "").unwrap();
    /// c.diode("a", "0", 1e-14, 0.02585).unwrap();
    /// assert_eq!([0, 1, 2].map(|d| c.value(d)), [Some(1e3), Some(5.0), None]);
    /// ```
    #[must_use]
    pub fn value(&self, device: usize) -> Option<f64> {
        let d = self.devices.get(device)?;
        let constant = Waveform {
            high: d.wave.high,
            ..Waveform::default()
        };
        match d.kind() {
            Kind::R | Kind::C | Kind::L if d.curve.is_none() => Some(d.v),
            Kind::V if d.drive.is_none() && d.wave == constant => Some(d.wave.high),
            Kind::I if d.drive.is_none() && !d.shaped => Some(d.v),
            _ => None,
        }
    }

    /// One point of a DC sweep (LoHuWiKa#064): the operating point reached from the `previous`
    /// point, so circuits with hysteresis stay in their state until their threshold. Every
    /// switch follows its control voltage.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("in", "0", Waveform::default(), "i(v1)").unwrap();
    /// let v1 = c.devices() - 1;
    /// c.resistor("in", "mid", 1e3).unwrap();
    /// c.resistor("mid", "0", 1e3).unwrap();
    /// let mut last = None;
    /// for volts in [0.0, 5.0, 10.0] {
    ///     c.set_source(v1, volts).unwrap();
    ///     let point = c.sweep_point(&Settings::default(), last.as_ref()).unwrap();
    ///     assert!((point.sample.volts[2] - volts / 2.0).abs() < 1e-8);
    ///     last = Some(point);
    /// }
    /// ```
    ///
    /// # Errors
    /// As [`Circuit::run`]; [`Error::Solver`](crate::Error::Solver) when the point does not
    /// converge. Invalid: `previous` belongs to a circuit with other nodes or devices.
    pub fn sweep_point(
        &self,
        settings: &Settings,
        previous: Option<&SweepPoint>,
    ) -> Result<SweepPoint> {
        let from = previous.map(|p| (&p.unknowns[..], &p.on[..]));
        let (mut result, unknowns, on) = transient::sweep_point(self, settings, from)?;
        Ok(SweepPoint {
            sample: result.samples.swap_remove(0),
            unknowns,
            on,
        })
    }

    /// Node names (index 0 is ground), as [`SimResult::nodes`] of a run will hold them.
    #[must_use]
    pub fn node_names(&self) -> &[String] {
        &self.names
    }

    /// Probed current names, as [`SimResult::currents`] of a run will hold them.
    #[must_use]
    pub fn current_names(&self) -> Vec<String> {
        self.devices
            .iter()
            .filter(|d| d.is_probed())
            .map(|d| d.probe.clone())
            .chain(self.pins.iter().map(|p| p.name.clone()))
            .collect()
    }

    /// Number of devices, with those inside of subcircuits and library parts.
    #[must_use]
    pub fn device_count(&self) -> usize {
        self.devices.len()
    }

    /// Netlist as JSON (see [`describe`]).
    #[must_use]
    pub fn describe_json(&self) -> String {
        describe::describe_json(self)
    }
}

/// Guard of [`Circuit::instance`]: devices added through it are tagged with the instance;
/// dropping it restores the enclosing instance.
pub struct InstanceScope<'a> {
    circuit: &'a mut Circuit,
    previous: Option<usize>,
}

impl Deref for InstanceScope<'_> {
    type Target = Circuit;
    fn deref(&self) -> &Circuit {
        self.circuit
    }
}

impl DerefMut for InstanceScope<'_> {
    fn deref_mut(&mut self) -> &mut Circuit {
        self.circuit
    }
}

impl Drop for InstanceScope<'_> {
    fn drop(&mut self) {
        self.circuit.current_instance = self.previous;
    }
}

/// Parse the index of an `#I<n>` control (C++ `std::stoi` failure becomes "stoi").
fn parse_index(text: &str) -> Result<usize> {
    text.parse::<usize>()
        .map_err(|_| crate::Error::InvalidArgument("stoi".into()))
}

/// Exact gradient of an expression with `n` controls via dual numbers, `None` when `n` is 0
/// or above [`MAX_DUAL_CONTROLS`].
fn gradient_of<E: Expression + Clone>(expr: E, n: usize) -> Option<BehaviourGrad> {
    fn grad<const K: usize, E: Expression>(e: &E, x: &[f64], g: &mut [f64]) -> f64 {
        let vars: [Dual<K>; K] = make_variables::<K>(x);
        let r = e.eval::<Dual<K>>(&vars);
        g[..K].copy_from_slice(&r.d);
        r.v
    }
    macro_rules! dispatch {
        ($($k:literal)*) => {
            match n {
                $($k => {
                    let e = expr;
                    Some(Box::new(move |x: &[f64], g: &mut [f64]| grad::<$k, E>(&e, x, g)) as BehaviourGrad)
                })*
                _ => None,
            }
        };
    }
    dispatch!(1 2 3 4 5 6 7 8)
}

impl Default for Circuit {
    fn default() -> Self {
        Self::new()
    }
}
