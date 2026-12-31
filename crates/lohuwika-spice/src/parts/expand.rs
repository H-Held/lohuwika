// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Expansion of part instances to a flat list of circuit items (library/SPEC.md section 16).
//!
//! Net names made here that are no nodes of the part contain `(`, which no net of a netlist
//! can: `s(x1.sig)` holds a signal, `#(x1.name)` is a helper (see [`is_hidden`]).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use lohuwika_core::noise::{Noise, Shape};
use lohuwika_core::power_monitor::i2c::I2cTiming;
use lohuwika_core::sim::circuit::Limits;
use lohuwika_libformat::expr::{parse_expression, UseKind};
use lohuwika_libformat::part::def::{
    BranchDef, BranchMode, BranchQuantity, ElementDef, ElementKind, LimitDef, LimitValue, NodeList,
    NoiseDef, NoiseType, OutputDef, OutputSource, PartDef, RawValue, RegistersDef, I2C_TIMES,
};
use lohuwika_libformat::part::InductorInfo;
use lohuwika_libformat::util::is_choice;

use super::expr::{self, bin, voltage, Current, Scope};
use super::instance::{is_part, settings, Given};
use super::library::{PartError, PartLibrary, Place};
use super::machine::{self, MachinePlan};
use super::power::PowerPlan;
use super::stimulus::{DrivePlan, Stimulus, StimulusFile};
use crate::expr::{node, number, CurveTable, ExprKind, ExprPtr};
use crate::import::Celsius;
use crate::pins::{End, Pins};

/// Voltage below which a power branch is a resistor, when the part does not give it.
const DEFAULT_V_MIN: f64 = 0.5;
/// Deepest nesting of parts in parts.
const MAX_DEPTH: usize = 50;

/// True for nets that are no nodes of the netlist or of a part.
pub(crate) fn is_hidden(net: &str) -> bool {
    net.starts_with("#(") || net.starts_with("s(")
}

/// The part has a drive in degC: it models its own temperature.
fn own_temperature(def: &PartDef) -> bool {
    def.drives.iter().any(|d| d.unit == "degC")
}

/// What an item is.
#[derive(Debug, Clone)]
pub(crate) enum ItemKind {
    /// 0 V source from the first to the second net; the item name is the meter name.
    Meter,
    /// Built-in element of SPEC section 9.2.
    Element {
        letter: String,
        polarity: String,
        params: BTreeMap<String, f64>,
        /// Circuit temperature; `None`: the part has a drive for its own one, its elements keep
        /// their values at 27 degC (LoHuWiKa#218).
        temperature: Option<Celsius>,
    },
    /// Source given by an expression.
    Source {
        voltage: bool,
        expr: ExprPtr,
        r_out: f64,
    },
    /// Charge element: charge `q` from the first to the second net (LoHuWiKa#216).
    Charge { q: ExprPtr },
    /// Noise source; its series is made for the length of the run.
    Noise { voltage: bool, noise: Noise },
    /// Switch that is closed while the expression is not 0.
    Switch { expr: ExprPtr, ron: f64, roff: f64 },
    /// Signal on its own net against ground. `state`: limits of the low-pass state, only with `tau`.
    Signal {
        expr: ExprPtr,
        tau: Option<f64>,
        state: [Option<ExprPtr>; 2],
    },
    /// Driving quantity on its own net against ground (LoHuWiKa#012).
    Drive(DrivePlan),
    /// Source with a waveform (test bench).
    Wave {
        voltage: bool,
        wave: lohuwika_core::sim::circuit::Waveform,
    },
}

/// One thing to add to the circuit.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    /// Flattened name, for example `x1.r2`.
    pub name: String,
    pub nets: Vec<String>,
    /// Per net the pin of the instance around the item that it is (LoHuWiKa#219).
    pub pins: Vec<Option<usize>>,
    pub kind: ItemKind,
    /// Meter in series with the first net, when an expression reads the current.
    pub meter: Option<String>,
    /// Where errors of this item point to.
    pub place: Place,
}

impl Item {
    /// Temperature of a built-in element.
    pub fn temperature(&self) -> Celsius {
        match self.kind {
            ItemKind::Element { temperature, .. } => temperature.unwrap_or_default(),
            _ => Celsius::default(),
        }
    }
}

/// The file that the drive `item` read.
pub(crate) fn file_of(item: &Item) -> Option<StimulusFile> {
    match &item.kind {
        ItemKind::Drive(d) => d.file.clone(),
        _ => None,
    }
}

/// Name of a source whose random values are made for the time of the run.
pub(crate) fn random_source(item: &Item) -> Option<String> {
    match &item.kind {
        ItemKind::Drive(d) if d.is_random() => Some(format!("{}.{}", d.instance, d.drive)),
        ItemKind::Noise { .. } => Some(item.name.clone()),
        _ => None,
    }
}

/// Result column of a signal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SignalColumn {
    /// Net that holds the signal; also the column name.
    pub net: String,
    pub unit: String,
}

/// Limits of one instance (LoHuWiKa#070).
#[derive(Debug, Clone)]
pub(crate) struct RatingPlan {
    /// Flattened instance name.
    pub name: String,
    /// Net per pin and, when a limit needs the current, the name of its meter.
    pub pins: Vec<(String, Option<String>)>,
    pub limits: Limits,
    pub place: Place,
}

/// One of `[[limits]]` or of the limits of a pin (LoHuWiKa#177).
#[derive(Debug, Clone)]
pub(crate) struct LimitPlan {
    /// Flattened instance name.
    pub instance: String,
    /// Part id.
    pub part: String,
    pub def: LimitDef,
    pub value: ExprPtr,
    pub when: Option<ExprPtr>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub min_time: f64,
    pub place: Place,
}

/// `[registers]` of one instance (LoHuWiKa#098).
#[derive(Debug, Clone)]
pub(crate) struct RegisterPlan {
    /// Flattened instance name.
    pub name: String,
    /// Nets of IN+ and IN-, and of VBUS and GND.
    pub shunt: [String; 2],
    pub bus: [String; 2],
    pub ids: [u16; 2],
    pub spi: Option<SpiPlan>,
    pub i2c: Option<I2cPlan>,
    /// Pin of GND, for its current.
    pub ground: Option<usize>,
    /// Net and pin of ALERT, and its resistance.
    pub alert: Option<(End, f64)>,
    pub place: Place,
}

/// `[registers.spi]` of one instance (LoHuWiKa#099).
#[derive(Debug, Clone)]
pub(crate) struct SpiPlan {
    /// CS, SCLK, SDI.
    pub inputs: [String; 3],
    pub sdo: End,
    pub supply: End,
    pub low: f64,
    pub high: f64,
    pub max_clock: f64,
    pub ohms: f64,
}

/// The two windings of an instance with `coupling` (LoHuWiKa#287).
#[derive(Debug, Clone)]
pub(crate) struct CouplingPlan {
    /// Numbers of the inductors in [`Plan::items`].
    pub windings: [usize; 2],
    pub k: f64,
    /// `l_vs_current` of the first winding in amperes and henries (LoHuWiKa#328).
    pub points: Option<Vec<(f64, f64)>>,
}

/// `l_vs_current` for one inductor (LoHuWiKa#316).
#[derive(Debug, Clone)]
pub(crate) struct CurvePlan {
    /// Number of the inductor in [`Plan::items`].
    pub item: usize,
    /// Amperes and henries.
    pub points: Vec<(f64, f64)>,
}

/// Tables of a ferrite bead (LoHuWiKa#316).
#[derive(Debug, Clone)]
pub(crate) struct BeadPlan {
    /// Flattened instance name.
    pub name: String,
    /// Numbers of the inductor and of its parallel resistor in [`Plan::items`].
    pub items: [usize; 2],
    /// Their values with the default parameters of the part.
    pub nominal: [f64; 2],
    pub tables: InductorInfo,
}

/// Analysis that would need a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Needs {
    Transient,
    SmallSignal,
    PoleZero,
    Harmonics,
}

/// `[registers.i2c]` of one instance (LoHuWiKa#238).
#[derive(Debug, Clone)]
pub(crate) struct I2cPlan {
    pub scl: String,
    pub sda: End,
    /// A0 and A1.
    pub address: [String; 2],
    pub low: f64,
    pub high: f64,
    pub timing: I2cTiming,
    pub ohms: f64,
}

/// Everything the instances add to a circuit.
#[derive(Debug, Default)]
pub(crate) struct Plan {
    pub items: Vec<Item>,
    /// Nets that are one node.
    pub shorts: Vec<(End, End)>,
    pub signals: Vec<SignalColumn>,
    /// Supply currents per power state.
    pub power: Vec<PowerPlan>,
    /// Instances with `[ratings]`.
    pub ratings: Vec<RatingPlan>,
    pub limits: Vec<LimitPlan>,
    pub registers: Vec<RegisterPlan>,
    pub machines: Vec<MachinePlan>,
    pub couplings: Vec<CouplingPlan>,
    pub curves: Vec<CurvePlan>,
    pub beads: Vec<BeadPlan>,
    pub warnings: Vec<PartError>,
    /// Parts with `[fuse]` (LoHuWiKa#038).
    pub fuses: Vec<super::fuse::FuseWatch>,
    /// Elements and instances that do not follow the circuit temperature, with their kind
    /// (LoHuWiKa#218).
    pub without_temperature: Vec<String>,
    /// Drives in degC at their default.
    pub own_temperature: Vec<String>,
    /// Tables without effect, each a warning in one kind of analysis.
    pub unused_tables: Vec<(Needs, PartError)>,
}

/// One instance to expand.
pub(crate) struct Call<'a> {
    pub def: &'a PartDef,
    /// Flattened instance name.
    pub path: String,
    /// Net per pin.
    pub nets: Vec<String>,
    /// Per net the pin of the instance around this one that it is.
    pub pins: Vec<Option<usize>>,
    pub given: Vec<Given>,
    pub switches: Vec<(String, bool)>,
    /// Card or element of the instance.
    pub place: Place,
}

/// The part has `l_vs_current`.
fn has_curve(def: &PartDef) -> bool {
    let info = def.inductor.as_ref();
    info.is_some_and(|i| !i.l_vs_current.is_empty())
}

/// Names used in `I()` of `texts`.
pub(crate) fn currents_used<'a>(texts: impl Iterator<Item = &'a str>) -> BTreeSet<String> {
    texts
        .flat_map(|t| parse_expression(t).uses)
        .filter(|u| u.kind == UseKind::Current)
        .map(|u| u.name)
        .collect()
}

/// Expands instances one after the other into [`Expander::plan`].
pub(crate) struct Expander<'a> {
    pub library: &'a PartLibrary,
    pub plan: Plan,
    pub errors: Vec<PartError>,
    /// Stimuli of drives; each is taken out by its drive.
    pub stimuli: Vec<Stimulus>,
    /// Part id per instance so far, by flattened name.
    instances: BTreeMap<String, String>,
    /// Pins of all instances so far.
    pub pins: Pins,
    /// Curves of the instance at hand with `extrapolation = "error"`.
    ranges: Vec<StrictCurve>,
    pub temperature: Celsius,
    /// An expression of the instance at hand has read `temp`, or it has a drive in degC.
    pub reads_temperature: bool,
}

impl<'a> Expander<'a> {
    pub(crate) fn new(library: &'a PartLibrary) -> Self {
        Self {
            library,
            plan: Plan::default(),
            errors: Vec::new(),
            stimuli: Vec::new(),
            instances: BTreeMap::new(),
            pins: Pins::default(),
            ranges: Vec::new(),
            temperature: Celsius::default(),
            reads_temperature: false,
        }
    }

    /// Note what of the instance `path` of part `id` does not follow the temperature; its items
    /// and registers start at `first`.
    pub(crate) fn temperature_of(&mut self, path: &str, id: &str, first: (usize, usize)) {
        let items = &self.plan.items[first.0..];
        let letter = |i: &Item| match &i.kind {
            ItemKind::Element { letter, .. } => letter.clone(),
            _ => String::new(),
        };
        // The registers of a power monitor hold the die temperature.
        let follows = self.reads_temperature
            || self.plan.registers.len() > first.1
            || items.iter().any(|i| match &i.kind {
                ItemKind::Element {
                    letter,
                    params,
                    temperature: Some(_),
                    ..
                } => {
                    let set = |key| params.get(key).is_some_and(|v| *v != 0.0);
                    match letter.as_str() {
                        "D" | "M" => true,
                        "R" => set("tc1") || set("tc2"),
                        _ => false,
                    }
                }
                _ => false,
            });
        // Ideal elements have no temperature that could be missing.
        let ideal = |i: &Item| match &i.kind {
            ItemKind::Element { letter, .. } => {
                matches!(letter.as_str(), "R" | "C" | "L" | "V" | "I" | "E" | "G")
            }
            ItemKind::Meter => true,
            _ => false,
        };
        if follows {
            for i in items {
                let l = letter(i);
                if matches!(l.as_str(), "Q" | "SW") {
                    let text = format!("{} ({})", i.name, l.to_ascii_lowercase());
                    self.plan.without_temperature.push(text);
                }
            }
        } else if !items.iter().all(ideal) {
            let text = format!("{path} ({id})");
            self.plan.without_temperature.push(text);
        }
    }

    pub(super) fn error(&mut self, code: &str, place: &Place, text: impl Into<String>) {
        self.errors.push(PartError::new(code, place, text));
    }

    /// Part `id` for use at `place`; reports unknown and broken parts.
    pub(crate) fn part(&mut self, id: &str, place: &Place) -> Option<&'a PartDef> {
        let Some(file) = self.library.find(id) else {
            self.error("E0200", place, format!("unknown part '{id}'"));
            return None;
        };
        if file.def.is_none() {
            let text = format!("part '{id}' fails validation, see {}", file.display);
            self.error("E0207", place, text);
        }
        file.def.as_ref()
    }

    /// Errors of the stimuli that no drive took. A broken part has hidden its instances: then its
    /// own errors are enough.
    pub(crate) fn unused_stimuli(&mut self) {
        if !self.errors.is_empty() {
            return;
        }
        for s in std::mem::take(&mut self.stimuli) {
            let e = match self.instances.get(&s.instance) {
                Some(id) => {
                    let text = format!("unknown drive '{}' for part '{id}'", s.drive);
                    PartError::new("E0267", &s.place, text)
                }
                None => super::no_instance(&s),
            };
            self.errors.push(e);
        }
    }

    /// The drives of an instance: a source on the net of each (LoHuWiKa#012).
    fn drives(&mut self, call: &Call<'_>, scope: &Scope) {
        for d in &call.def.drives {
            let mine = |s: &Stimulus| s.instance == call.path && s.drive == d.name;
            let given = self.stimuli.iter().position(mine);
            let own = d.unit == "degC";
            self.reads_temperature |= own;
            let plan = match given.map(|k| self.stimuli.remove(k)) {
                None => {
                    if own {
                        let name = format!("{}.{}", call.path, d.name);
                        self.plan.own_temperature.push(name);
                    }
                    Ok((DrivePlan::default_of(d, &call.path), at(call.def, d.pos)))
                }
                Some(s) => s.plan(d, self.library).map(|p| (p, s.place)),
            };
            let (plan, place) = match plan {
                Ok(p) => p,
                Err(e) => {
                    self.errors.push(e);
                    continue;
                }
            };
            let net = scope.signals[&d.name].clone();
            self.plan.signals.push(SignalColumn {
                net: net.clone(),
                unit: d.unit.clone(),
            });
            self.plan.items.push(Item {
                name: format!("{}.{}", call.path, d.name),
                nets: vec![net],
                pins: vec![None],
                kind: ItemKind::Drive(plan),
                meter: None,
                place,
            });
        }
    }

    /// Expand one instance; `depth` counts the parts around it.
    pub(crate) fn expand(&mut self, call: &Call<'_>, depth: usize) {
        let def = call.def;
        let id = &def.id;
        if call.nets.len() != def.pins.len() {
            let (n, m) = (def.pins.len(), call.nets.len());
            let text = format!("part '{id}' has {n} pins, instance gives {m} nodes");
            return self.error("E0204", &call.place, text);
        }
        if depth > MAX_DEPTH {
            let text = format!("part '{id}': parts nested deeper than {MAX_DEPTH}");
            return self.error("E0209", &call.place, text);
        }
        let set = match settings(def, &call.given, &call.switches, &call.place) {
            Ok(s) => s,
            Err(e) => return self.errors.extend(e),
        };
        self.plan.warnings.extend(set.warnings);
        self.check_case(call);
        let on = |f: &Option<String>| f.as_ref().map_or(true, |f| set.features.contains(f));

        let path = &call.path;
        let mut scope = Scope {
            params: set.params,
            disabled: set.disabled,
            curves: curves(def),
            machine: def
                .model
                .state_machine
                .as_ref()
                .map(|m| machine::Names::new(path, m)),
            temperature: self.temperature,
            ..Scope::default()
        };
        scope.nodes.insert("0".to_owned(), "0".to_owned());
        for n in &def.model.internal_nodes {
            let net = format!("{path}.{}", n.to_ascii_lowercase());
            scope.nodes.insert(n.clone(), net);
        }
        let names = def.model.signals.iter().map(|s| &s.name);
        for name in names.chain(def.drives.iter().map(|d| &d.name)) {
            scope
                .signals
                .insert(name.clone(), format!("s({path}.{name})"));
        }
        self.instances.insert(path.clone(), id.clone());
        self.plan
            .fuses
            .extend(super::fuse::FuseWatch::new(def, path));
        let model = &def.model;
        let texts =
            model
                .elements
                .iter()
                .filter(|e| on(&e.feature))
                .filter_map(|e| match &e.kind {
                    ElementKind::Source { expr, .. } | ElementKind::Charge { q: expr } => {
                        Some(expr.as_str())
                    }
                    _ => None,
                })
                .chain(model.signals.iter().flat_map(|s| {
                    let state = [&s.min, &s.max].into_iter().filter_map(|raw| match raw {
                        Some(RawValue::Expr(e)) => Some(e.as_str()),
                        _ => None,
                    });
                    state.chain([s.expr.as_str()])
                }))
                .chain(
                    model
                        .outputs
                        .iter()
                        .filter(|o| on(&o.feature))
                        .map(|o| o.expr.as_str()),
                )
                .chain(model.branches.iter().filter(|b| on(&b.feature)).filter_map(
                    |b| match &b.mode {
                        BranchMode::Curve { input: e, .. } | BranchMode::Formula(e) => {
                            Some(e.as_str())
                        }
                        BranchMode::StateMachine(value) => {
                            value.as_ref().and_then(machine::raw_text)
                        }
                        BranchMode::Fixed(_) => None,
                    },
                ))
                .chain(model.state_machine.iter().flat_map(machine::texts));
        let limits = def.limits.iter().flat_map(|l| {
            let value = match &l.value {
                LimitValue::Expr(e) => Some(e.as_str()),
                _ => None,
            };
            value.into_iter().chain(l.when.as_deref())
        });
        let mut used = currents_used(texts.chain(limits));
        used.extend(def.limits.iter().filter_map(|l| match &l.value {
            LimitValue::Current(pin) => Some(pin.clone()),
            _ => None,
        }));
        self.pins.add_instance(path);
        let mut numbers = Vec::new();
        for ((pin, net), outer) in def.pins.iter().zip(&call.nets).zip(&call.pins) {
            numbers.push(self.pins.add(path, pin, net, *outer));
        }
        let outer = self.ratings(call, &numbers);
        for ((pin, net), number) in def.pins.iter().zip(&outer).zip(numbers) {
            let mut net = net.clone();
            // Behind the meters of the ratings the net is no longer the pin.
            let mut number = call.nets.contains(&net).then_some(number);
            if used.contains(pin) {
                let inner = format!("#({path}.{pin})");
                self.meter(&inner, (&net, number.take()), (&inner, None), &call.place);
                scope
                    .currents
                    .insert(pin.clone(), Current::Meter(inner.clone()));
                net = inner;
            }
            scope.nodes.insert(pin.clone(), net);
            scope.pins.extend(number.map(|k| (pin.clone(), k)));
        }
        let parts = model.elements.iter().filter(|e| !is_part(&e.kind));
        let components = parts
            .map(|e| (&e.name, on(&e.feature) || e.short))
            .chain(model.outputs.iter().map(|o| (&o.name, on(&o.feature))))
            .chain(model.branches.iter().map(|b| (&b.name, on(&b.feature))));
        for (name, live) in components {
            if used.contains(name) && !scope.currents.contains_key(name) {
                let c = if live {
                    Current::Meter(format!("#({path}.{name}:)"))
                } else {
                    Current::Off
                };
                scope.currents.insert(name.clone(), c);
            }
        }

        let around = std::mem::take(&mut self.ranges);
        self.plan.power.push(PowerPlan {
            name: path.clone(),
            supply: def.power.as_ref().map(|power| {
                let end = |pin: String| (scope.nodes[&pin].clone(), scope.pins.get(&pin).copied());
                (power.nodes.clone().map(end), power.clone())
            }),
        });
        self.drives(call, &scope);
        let mut windings = Vec::new();
        for e in &model.elements {
            let before = self.plan.items.len();
            self.element(call, e, on(&e.feature), &scope, depth);
            if matches!(&e.kind, ElementKind::Primitive { letter, .. } if letter == "L") {
                // An inductor that is on is one item.
                let added = on(&e.feature) && self.plan.items.len() > before;
                windings.push((e, added.then_some(before)));
            }
        }
        if let Some(k) = def.coupling {
            self.couple(call, k, &windings);
        }
        if let Some(info) = &def.inductor {
            self.saturation(call, info, &windings);
            self.bead(call, info, &windings, &scope);
        }
        for s in &model.signals {
            let place = at(def, s.pos);
            let what = format!("signal '{}'", s.name);
            let Some(expr) = self.expression(&s.expr, &scope, &what, &place) else {
                continue;
            };
            let tau = match &s.tau {
                None => None,
                Some(raw) => match self.number(raw, &scope, &format!("tau of {what}"), &place) {
                    Some(t) if t > 0.0 && t.is_finite() => Some(t),
                    Some(_) => {
                        self.error("E0211", &place, format!("tau of {what} must be positive"));
                        continue;
                    }
                    None => continue,
                },
            };
            let mut state = [None, None];
            for ((raw, key), to) in [(&s.min, "min"), (&s.max, "max")].iter().zip(&mut state) {
                let what = format!("{key} of {what}");
                *to = match raw {
                    None => None,
                    Some(RawValue::Expr(text)) => self.expression(text, &scope, &what, &place),
                    Some(raw) => self.number(raw, &scope, &what, &place).map(number),
                };
            }
            let constant = |e: &Option<ExprPtr>| match e.as_ref()?.kind {
                ExprKind::Number(v) => Some(v),
                _ => None,
            };
            if let (Some(min), Some(max)) = (constant(&state[0]), constant(&state[1])) {
                if min > max {
                    let text = format!("min of {what} must not be above max");
                    self.error("E0211", &place, text);
                    continue;
                }
            }
            let net = scope.signals[&s.name].clone();
            self.plan.signals.push(SignalColumn {
                net: net.clone(),
                unit: s.unit.clone(),
            });
            self.plan.items.push(Item {
                name: format!("{path}.{}", s.name),
                nets: vec![net],
                pins: vec![None],
                kind: ItemKind::Signal { expr, tau, state },
                meter: None,
                place,
            });
        }
        if let Some(sm) = &model.state_machine {
            self.machine(call, sm, &scope);
        }
        for o in model.outputs.iter().filter(|o| on(&o.feature)) {
            self.output(call, o, &scope);
        }
        for b in model.branches.iter().filter(|b| on(&b.feature)) {
            self.branch(call, b, &scope);
        }
        if let Some(n) = &model.noise {
            self.noise(call, n, &scope);
        }
        if let Some(r) = &def.registers {
            self.registers(call, r, &scope);
        }
        for l in &def.limits {
            self.limit(call, l, &scope);
        }
        for strict in std::mem::replace(&mut self.ranges, around) {
            self.range(call, strict);
        }
    }

    /// Coupling of the windings: each `L` element with the number of its item, `None` when its
    /// feature is off.
    fn couple(&mut self, call: &Call<'_>, k: f64, windings: &[(&ElementDef, Option<usize>)]) {
        if let [(_, Some(a)), (_, Some(b))] = *windings {
            if k == 0.0 && has_curve(call.def) {
                // No coupling: each winding follows its table.
                return;
            }
            let info = call.def.inductor.as_ref();
            let points = info.and_then(|i| self.scaled_curve(i, a));
            let windings = [a, b];
            let plan = CouplingPlan {
                windings,
                k,
                points,
            };
            return self.plan.couplings.push(plan);
        }
        let off = windings.iter().find(|(_, item)| item.is_none());
        if let Some(feature) = off.and_then(|(e, _)| e.feature.as_ref()) {
            let id = &call.def.id;
            let text = format!("coupling of part '{id}' has no effect: feature '{feature}' is off");
            let warning = PartError::new("", &call.place, text);
            self.plan.warnings.push(warning);
        }
    }

    /// Warn that `tables` of the instance have no effect in the analysis `needs`.
    fn unused_table(&mut self, call: &Call<'_>, needs: Needs, tables: &str, why: &str) {
        let (path, id) = (&call.path, &call.def.id);
        let has = if tables.contains(" and ") {
            "have"
        } else {
            "has"
        };
        let text = format!("{path}: {tables} of part '{id}' {has} no effect: {why}");
        let warning = PartError::new("", &call.place, text);
        self.plan.unused_tables.push((needs, warning));
    }

    /// `l_vs_current` for the inductors of the instance, `windings` as in [`Self::couple`]. The
    /// value of the element counts at 0 A, the table gives the shape.
    fn saturation(
        &mut self,
        call: &Call<'_>,
        info: &InductorInfo,
        windings: &[(&ElementDef, Option<usize>)],
    ) {
        if info.l_vs_current.is_empty() {
            return;
        }
        let on: Vec<usize> = windings.iter().filter_map(|(_, item)| *item).collect();
        let why = match (on.len(), call.def.coupling) {
            // The curve is in the coupling (LoHuWiKa#328).
            (2, Some(k)) if k != 0.0 => return,
            (1, _) | (_, Some(_)) => String::new(),
            // The only inductor is switched off.
            (0, _) if !windings.is_empty() => return,
            (n, _) => format!("the model needs one element of type L, it has {n}"),
        };
        if !why.is_empty() {
            use Needs::{Harmonics, PoleZero, SmallSignal, Transient};
            for needs in [Transient, SmallSignal, PoleZero, Harmonics] {
                self.unused_table(call, needs, "l_vs_current", &why);
            }
            return;
        }
        for item in on {
            if let Some(points) = self.scaled_curve(info, item) {
                self.plan.curves.push(CurvePlan { item, points });
            }
        }
    }

    /// `l_vs_current` with the inductance of the element `item` at 0 A.
    fn scaled_curve(&self, info: &InductorInfo, item: usize) -> Option<Vec<(f64, f64)>> {
        let &(_, first) = info.l_vs_current.first()?;
        let henries = self.param_of(item, "l")?;
        let points = info.l_vs_current.iter();
        Some(points.map(|&(i, l)| (i, henries * (l / first))).collect())
    }

    /// Parameter `key` of an element that is an item already.
    fn param_of(&self, item: usize, key: &str) -> Option<f64> {
        match &self.plan.items.get(item)?.kind {
            ItemKind::Element { params, .. } => params.get(key).copied(),
            _ => None,
        }
    }

    /// Tables of a ferrite bead: for the small-signal analysis with an inductor and one resistor
    /// parallel to it.
    fn bead(
        &mut self,
        call: &Call<'_>,
        info: &InductorInfo,
        windings: &[(&ElementDef, Option<usize>)],
        scope: &Scope,
    ) {
        if info.z_vs_frequency.is_empty() {
            return;
        }
        let tables = if info.z_vs_current.is_empty() {
            "z_vs_frequency"
        } else {
            "z_vs_frequency and z_vs_current"
        };
        let why = "a transient has no impedance over frequency, L and R of the model count";
        self.unused_table(call, Needs::Transient, tables, why);
        let why = "poles and zeros need constant elements, L and R of the model count";
        self.unused_table(call, Needs::PoleZero, tables, why);
        let why = "harmonic balance uses L and R of the model";
        self.unused_table(call, Needs::Harmonics, tables, why);
        let plan = self.bead_plan(call, info, windings, scope);
        match plan {
            Some(plan) => {
                if self.plan.curves.iter().any(|c| c.item == plan.items[0]) {
                    let why = "the bead tables of the part count";
                    self.unused_table(call, Needs::SmallSignal, "l_vs_current", why);
                }
                self.plan.beads.push(plan);
            }
            None => {
                let why = "the model needs one L and one R parallel to it";
                self.unused_table(call, Needs::SmallSignal, tables, why);
            }
        }
    }

    fn bead_plan(
        &self,
        call: &Call<'_>,
        info: &InductorInfo,
        windings: &[(&ElementDef, Option<usize>)],
        scope: &Scope,
    ) -> Option<BeadPlan> {
        let mut on = windings.iter().filter_map(|&(e, item)| Some((e, item?)));
        let (Some((l, inductor)), None) = (on.next(), on.next()) else {
            return None;
        };
        let ends = |item: usize| {
            let mut nets = self.plan.items[item].nets.clone();
            nets.sort();
            nets
        };
        let resistor = |e: &ElementDef| {
            let name = format!("{}.{}", call.path, e.name.to_ascii_lowercase());
            let r = matches!(&e.kind, ElementKind::Primitive { letter, .. } if letter == "R");
            let item = self.plan.items.iter().rposition(|i| r && i.name == name)?;
            (ends(item) == ends(inductor)).then_some(item)
        };
        let elements = call.def.model.elements.iter();
        let mut parallel = elements.filter_map(|e| Some((e, resistor(e)?)));
        let (Some((r, resistor)), None) = (parallel.next(), parallel.next()) else {
            return None;
        };
        let default = settings(call.def, &[], &[], &call.place).ok()?;
        let scope = Scope {
            params: default.params,
            ..scope.clone()
        };
        let nominal = |e: &ElementDef, key: &str| {
            let (_, raw) = e.params.iter().find(|(k, _)| k == key)?;
            match raw {
                RawValue::Expr(e) => expr::constant(e, &scope).ok(),
                raw => Given::from_raw("", raw).value.ok(),
            }
        };
        Some(BeadPlan {
            name: call.path.clone(),
            items: [inductor, resistor],
            nominal: [nominal(l, "l")?, nominal(r, "r")?],
            tables: info.clone(),
        })
    }

    /// `[registers]` of the part.
    fn registers(&mut self, call: &Call<'_>, r: &RegistersDef, scope: &Scope) {
        let place = &call.place;
        let net = |n: &String| scope.nodes.get(n).cloned().unwrap_or_else(|| n.clone());
        let end = |n: &String| (net(n), scope.pins.get(n).copied());
        let mut number = |raw: &RawValue, key: &str| {
            self.number(raw, scope, &format!("[registers] {key}"), place)
        };
        let spi = r.spi.as_ref().map(|s| {
            let [cs, sclk, sdi, sdo] = &s.nodes;
            Some(SpiPlan {
                inputs: [cs, sclk, sdi].map(net),
                sdo: end(sdo),
                supply: end(&s.supply),
                low: number(&s.v_low, "v_low")?,
                high: number(&s.v_high, "v_high")?,
                max_clock: number(&s.f_max, "f_max")?,
                ohms: number(&s.r_out, "r_out")?,
            })
        });
        let i2c = r.i2c.as_ref().map(|i| {
            let [scl, sda, a0, a1] = &i.nodes;
            let mut time = |k: usize| number(&i.times[k], I2C_TIMES[k]);
            // In the order of `I2C_TIMES`.
            let timing = I2cTiming {
                low: time(0)?,
                high: time(1)?,
                start_hold: time(2)?,
                start_setup: time(3)?,
                stop_setup: time(4)?,
                bus_free: time(5)?,
                data_hold: time(6)?,
                data_setup: time(7)?,
                output_delay: time(8)?,
                max_clock: number(&i.f_max, "f_max")?,
            };
            Some(I2cPlan {
                scl: net(scl),
                sda: end(sda),
                address: [net(a0), net(a1)],
                low: number(&i.v_low, "v_low")?,
                high: number(&i.v_high, "v_high")?,
                timing,
                ohms: number(&i.r_on, "r_on")?,
            })
        });
        let alert = r
            .alert
            .as_ref()
            .map(|(n, r_on)| Some((end(n), number(r_on, "r_on")?)));
        // `None` inside: the value has an error, already reported.
        let (Some(spi), Some(i2c), Some(alert)) = (
            spi.map_or(Some(None), |s| s.map(Some)),
            i2c.map_or(Some(None), |i| i.map(Some)),
            alert.map_or(Some(None), |a| a.map(Some)),
        ) else {
            return;
        };
        self.plan.registers.push(RegisterPlan {
            name: call.path.clone(),
            shunt: r.shunt.each_ref().map(net),
            bus: r.bus.each_ref().map(net),
            ids: r.ids,
            ground: scope.pins.get(&r.bus[1]).copied(),
            spi,
            i2c,
            alert,
            place: place.clone(),
        });
    }

    /// Current source of one load branch, and its result column.
    fn branch(&mut self, call: &Call<'_>, b: &BranchDef, scope: &Scope) {
        let place = at(call.def, b.pos);
        let what = format!("branch '{}'", b.name);
        if scope.signals.contains_key(&b.name) {
            let text = format!("{what}: a signal has the same name, both are one result column");
            return self.error("E0209", &place, text);
        }
        let nets = self.nets(&b.nodes, scope, &what, &place);
        let expr = match &b.mode {
            BranchMode::Fixed(raw) => self.number(raw, scope, &what, &place).map(number),
            BranchMode::Formula(e) => self.expression(e, scope, &what, &place),
            BranchMode::Curve { curve, input } => {
                self.expression(&format!("{curve}({input})"), scope, &what, &place)
            }
            BranchMode::StateMachine(raw) => {
                self.state_values(call, b, raw.as_ref(), scope, &place)
            }
        };
        let Some(expr) = expr else { return };
        let v_min = match &b.quantity {
            BranchQuantity::Power { v_min: Some(raw) } => {
                self.number(raw, scope, &format!("v_min of {what}"), &place)
            }
            _ => Some(DEFAULT_V_MIN),
        };
        let Some(v_min) = v_min else { return };
        let positive = |v: f64| v > 0.0 && v.is_finite();
        if !positive(v_min) {
            return self.error("E0211", &place, format!("v_min of {what} must be positive"));
        }
        let [from, to] = nets.as_slice() else { return };
        let volts = voltage(from, Some(to));
        let amps = match &b.quantity {
            BranchQuantity::Current => expr,
            BranchQuantity::Resistance => {
                if matches!(expr.kind, ExprKind::Number(r) if !positive(r)) {
                    let text = format!("resistance of {what} must be positive");
                    return self.error("E0211", &place, text);
                }
                bin("/", volts, expr)
            }
            BranchQuantity::Power { .. } => {
                let above = bin(">", volts.clone(), number(v_min));
                let full = bin("/", expr.clone(), volts.clone());
                let resistor = bin("/", bin("*", expr, volts), number(v_min * v_min));
                node(ExprKind::Ternary, vec![above, full, resistor])
            }
        };
        let column = format!("s({}.{})", call.path, b.name);
        self.plan.signals.push(SignalColumn {
            net: column.clone(),
            unit: "A".to_owned(),
        });
        let name = format!("{}.{}", call.path, b.name);
        self.plan.items.push(Item {
            name: name.clone(),
            nets: vec![column],
            pins: vec![None],
            kind: ItemKind::Signal {
                expr: amps.clone(),
                tau: None,
                state: [None, None],
            },
            meter: None,
            place: place.clone(),
        });
        let meter = scope.own_meter(call.def, &b.name);
        self.plan.items.push(Item {
            name,
            nets,
            pins: scope.pins_of(&b.nodes),
            kind: ItemKind::Source {
                voltage: false,
                expr: amps,
                r_out: 0.0,
            },
            meter,
            place,
        });
    }

    /// Limit for the argument of a curve with `extrapolation = "error"`.
    fn range(&mut self, call: &Call<'_>, strict: StrictCurve) {
        let StrictCurve { curve, input, when } = strict;
        let Some((min, max)) = curve.required_range() else {
            return;
        };
        let name = format!("{CURVE_RANGE}'{}'", curve.name());
        let known = |l: &LimitPlan| {
            l.instance == call.path && l.def.name == name && l.value.as_ref() == input.as_ref()
        };
        if let Some(l) = self.plan.limits.iter_mut().find(|l| known(l)) {
            l.when = either(l.when.take(), when);
            return;
        }
        self.plan.limits.push(LimitPlan {
            instance: call.path.clone(),
            part: call.def.id.clone(),
            def: LimitDef {
                name,
                effect: "malfunction".to_owned(),
                value: LimitValue::Expr(String::new()),
                unit: curve.x_unit().to_owned(),
                min: None,
                max: None,
                when: None,
                min_time: None,
                message: Some("the data of the curve ends there".to_owned()),
                pos: call.def.pos,
            },
            value: input,
            when,
            min: Some(min),
            max: Some(max),
            min_time: 0.0,
            place: call.place.clone(),
        });
    }

    /// One limit of the part. A bound that names a parameter of a disabled feature does not
    /// apply, as for the parameters of an element.
    fn limit(&mut self, call: &Call<'_>, l: &LimitDef, scope: &Scope) {
        let place = at(call.def, l.pos);
        let what = format!("limit '{}'", l.name);
        let net = |pin: &str| scope.nodes.get(pin).cloned().unwrap_or_default();
        let value = match &l.value {
            LimitValue::Expr(text) => self.expression(text, scope, &what, &place),
            LimitValue::Voltage(pin, reference) => {
                Some(voltage(&net(pin), reference.as_deref().map(net).as_deref()))
            }
            LimitValue::Current(pin) => scope.currents.get(pin).and_then(|c| match c {
                Current::Meter(m) => {
                    let amps = node(ExprKind::Current(m.clone()), Vec::new());
                    Some(node(ExprKind::Call("abs".to_owned()), vec![amps]))
                }
                Current::Off => None,
            }),
        };
        let when = match &l.when {
            None => None,
            Some(text) => {
                let what = format!("when of {what}");
                match self.expression(text, scope, &what, &place) {
                    None => return,
                    when => when,
                }
            }
        };
        let mut bound = |key: &str, raw: &Option<RawValue>| match raw {
            Some(raw) if !removed(raw, scope) => {
                self.number(raw, scope, &format!("{key} of {what}"), &place)
            }
            _ => None,
        };
        let (min, max) = (bound("min", &l.min), bound("max", &l.max));
        let min_time = bound("min_time", &l.min_time).unwrap_or(0.0);
        let Some(value) = value else { return };
        if min.zip(max).is_some_and(|(min, max)| min > max) {
            let text = format!(
                "{}: limit '{}': min must not be above max",
                call.def.id, l.name
            );
            return self.error("E1472", &place, text);
        }
        if min.is_none() && max.is_none() {
            return;
        }
        self.plan.limits.push(LimitPlan {
            instance: call.path.clone(),
            part: call.def.id.clone(),
            def: l.clone(),
            value,
            when,
            min,
            max,
            min_time,
            place,
        });
    }

    /// Limits of `call` and the nets of its pins behind the meters of the limits: for `imax`,
    /// `pmax` and `pavg` every pin gets one.
    fn ratings(&mut self, call: &Call<'_>, numbers: &[usize]) -> Vec<String> {
        let Some(r) = &call.def.ratings else {
            return call.nets.clone();
        };
        let limits = Limits {
            vmax: r.vmax,
            imax: r.imax,
            pmax: r.pmax,
            pavg: r.pavg,
        };
        let mut pins = Vec::new();
        let mut inside = Vec::new();
        for ((pin, net), number) in call.def.pins.iter().zip(&call.nets).zip(numbers) {
            let meter = limits
                .needs_current()
                .then(|| format!("#({}.{pin} rating)", call.path));
            if let Some(m) = &meter {
                self.meter(m, (net, Some(*number)), (m, None), &call.place);
            }
            inside.push(meter.clone().unwrap_or_else(|| net.clone()));
            pins.push((net.clone(), meter));
        }
        self.plan.ratings.push(RatingPlan {
            name: call.path.clone(),
            pins,
            limits,
            place: call.place.clone(),
        });
        inside
    }

    /// Netlist names have no case: names of a part that differ only in case would be one.
    fn check_case(&mut self, call: &Call<'_>) {
        let m = &call.def.model;
        let elements = m.elements.iter().map(|e| &e.name);
        let outputs = m.outputs.iter().map(|o| &o.name);
        let branches = m.branches.iter().map(|b| &b.name);
        let components: Vec<&String> = elements.chain(outputs).chain(branches).collect();
        for names in [m.internal_nodes.iter().collect(), components] {
            let mut seen = BTreeSet::new();
            for n in names {
                if !seen.insert(n.to_ascii_lowercase()) {
                    let text = format!(
                        "part '{}': name '{n}' differs from another one only in case",
                        call.def.id
                    );
                    self.error("E0209", &call.place, text);
                }
            }
        }
    }

    fn meter(
        &mut self,
        name: &str,
        from: (&str, Option<usize>),
        to: (&str, Option<usize>),
        place: &Place,
    ) {
        self.plan.items.push(Item {
            name: name.to_owned(),
            nets: vec![from.0.to_owned(), to.0.to_owned()],
            pins: vec![from.1, to.1],
            kind: ItemKind::Meter,
            meter: None,
            place: place.clone(),
        });
    }

    pub(super) fn expression(
        &mut self,
        text: &str,
        scope: &Scope,
        what: &str,
        place: &Place,
    ) -> Option<ExprPtr> {
        let parsed = expr::parse(text, scope);
        self.reads_temperature |= scope.temp_read.get();
        match parsed {
            Ok(e) => {
                self.ranges.extend(strict_curves(&e));
                Some(e)
            }
            Err(e) => {
                self.error("E0209", place, format!("{what}: {e}"));
                None
            }
        }
    }

    /// Number of a value in a part file.
    pub(super) fn number(
        &mut self,
        raw: &RawValue,
        scope: &Scope,
        what: &str,
        place: &Place,
    ) -> Option<f64> {
        let r = match raw {
            RawValue::Expr(e) => expr::constant(e, scope),
            raw => Given::from_raw("", raw).value,
        };
        match r {
            Ok(v) => {
                self.reads_temperature |= scope.temp_read.get();
                Some(v)
            }
            Err(e) => {
                self.error("E0209", place, format!("{what}: {e}"));
                None
            }
        }
    }

    /// Nets of the ordered node names `nodes`.
    fn nets(&mut self, nodes: &[String], scope: &Scope, what: &str, place: &Place) -> Vec<String> {
        let mut out = Vec::new();
        for n in nodes {
            match scope.nodes.get(n) {
                Some(net) => out.push(net.clone()),
                None => self.error("E0205", place, format!("{what}: unknown node '{n}'")),
            }
        }
        out
    }

    /// One element of the model of `call` or of a test bench.
    pub(crate) fn element(
        &mut self,
        call: &Call<'_>,
        e: &ElementDef,
        on: bool,
        scope: &Scope,
        depth: usize,
    ) {
        let path = &call.path;
        let place = at(call.def, e.pos);
        let name = match (path.is_empty(), e.name.is_empty()) {
            (_, true) => path.clone(),
            (true, _) => e.name.to_ascii_lowercase(),
            _ => format!("{path}.{}", e.name.to_ascii_lowercase()),
        };
        let what = if e.name.is_empty() {
            format!("part '{}'", call.def.id)
        } else {
            format!("element '{}'", e.name)
        };
        if let ElementKind::Part { id, features } = &e.kind {
            if on {
                self.nested(call, e, id, features, &name, scope, depth);
                return;
            }
        }
        let nodes = &match &e.nodes {
            NodeList::Ordered(nodes) => nodes.clone(),
            // Only a part that is off comes here: a short needs no pin order.
            NodeList::ByPin(map) => map.iter().map(|(_, node)| node.clone()).collect(),
        };
        let nets = self.nets(nodes, scope, &what, &place);
        if nets.len() != nodes.len() {
            return;
        }
        let pins = scope.pins_of(nodes);
        let meter = scope.own_meter(call.def, &e.name);
        if !on {
            if let (true, [a, b]) = (e.short, nets.as_slice()) {
                match meter {
                    Some(m) => self.meter(&m, (a, pins[0]), (b, pins[1]), &place),
                    None => {
                        let short = ((a.clone(), pins[0]), (b.clone(), pins[1]));
                        self.plan.shorts.push(short);
                    }
                }
            }
            return;
        }
        let kind = match &e.kind {
            ElementKind::Primitive { letter, polarity } => {
                let mut params = BTreeMap::new();
                for (k, raw) in &e.params {
                    if removed(raw, scope) {
                        continue;
                    }
                    let what = format!("parameter '{k}' of {what}");
                    let Some(v) = self.number(raw, scope, &what, &place) else {
                        return;
                    };
                    params.insert(k.clone(), v);
                }
                ItemKind::Element {
                    letter: letter.clone(),
                    polarity: polarity.clone(),
                    params,
                    temperature: (!own_temperature(call.def)).then_some(self.temperature),
                }
            }
            ElementKind::Source { voltage, expr } => {
                let Some(expr) = self.expression(expr, scope, &what, &place) else {
                    return;
                };
                ItemKind::Source {
                    voltage: *voltage,
                    expr,
                    r_out: 0.0,
                }
            }
            ElementKind::Charge { q } => {
                let Some(q) = self.expression(q, scope, &what, &place) else {
                    return;
                };
                ItemKind::Charge { q }
            }
            ElementKind::Part { .. } => return,
        };
        self.plan.items.push(Item {
            name,
            nets,
            pins,
            kind,
            meter,
            place,
        });
    }

    /// Instance of another part inside a part.
    #[allow(clippy::too_many_arguments)]
    fn nested(
        &mut self,
        call: &Call<'_>,
        e: &ElementDef,
        id: &str,
        features: &[(String, bool)],
        name: &str,
        scope: &Scope,
        depth: usize,
    ) {
        let place = at(call.def, e.pos);
        let Some(def) = self.part(id, &place) else {
            return;
        };
        let nodes: Vec<String> = match &e.nodes {
            NodeList::Ordered(n) => n.clone(),
            NodeList::ByPin(map) => def
                .pins
                .iter()
                .filter_map(|p| map.iter().find(|(k, _)| k == p).map(|(_, n)| n.clone()))
                .collect(),
        };
        let what = format!("element '{}'", e.name);
        let nets = self.nets(&nodes, scope, &what, &place);
        if nets.len() != nodes.len() {
            return;
        }
        let mut given = Vec::new();
        for (k, raw) in &e.params {
            if removed(raw, scope) {
                continue;
            }
            let mut g = Given::from_raw(k, raw);
            if matches!(raw, RawValue::Expr(_)) {
                let what = format!("parameter '{k}' of {what}");
                let Some(v) = self.number(raw, scope, &what, &place) else {
                    return;
                };
                g.value = Ok(v);
            }
            // The word of an `enum` counts as written, also when it is a quantity (`10k`).
            let written = e.texts.iter().find(|(name, _)| name == k);
            if let (Some((_, text)), Some(p)) = (written, def.param(k)) {
                if is_choice(&p.choices, text) {
                    g.text.clone_from(text);
                }
            }
            given.push(g);
        }
        let inner = Call {
            def,
            path: name.to_owned(),
            nets,
            pins: scope.pins_of(&nodes),
            given,
            switches: features.to_vec(),
            place,
        };
        self.expand(&inner, depth + 1);
    }

    /// Source of a noise part (LoHuWiKa#230).
    fn noise(&mut self, call: &Call<'_>, n: &NoiseDef, scope: &Scope) {
        let place = at(call.def, n.pos);
        let seed = match (n.ty, n.seed) {
            (NoiseType::Ripple | NoiseType::Esd, _) => 0,
            (_, Some(seed)) => seed as u64,
            (_, None) => {
                let text = format!("noise source '{}': seed required", call.path);
                return self.error("E0232", &place, text);
            }
        };
        let nets = self.nets(&n.nodes, scope, "[model.noise]", &place);
        let mut values = BTreeMap::new();
        for (key, raw) in &n.values {
            let what = format!("{key} in [model.noise]");
            let Some(v) = self.number(raw, scope, &what, &place) else {
                return;
            };
            values.insert(key.as_str(), v);
        }
        let or = |key: &str, default: f64| values.get(key).copied().unwrap_or(default);
        // The format check makes sure that the required keys are there.
        let value = |key: &str| or(key, 0.0);
        let noise = match n.ty {
            NoiseType::White => Noise::White {
                density: value("density"),
                bandwidth: value("bandwidth"),
                seed,
            },
            NoiseType::Pink => Noise::Pink {
                density: value("density"),
                f_min: value("f_min"),
                f_max: value("f_max"),
                seed,
            },
            NoiseType::Burst => {
                let (rate, duration) = (value("rate"), value("duration"));
                // An edge must also fit into the mean gap (LoHuWiKa#274).
                let gap = (1.0 / rate - duration).max(0.0);
                let rise = (0.01 * duration).min(1e-6).min(0.5 * gap);
                Noise::Burst {
                    amplitude: value("amplitude"),
                    rate,
                    duration,
                    rise: or("rise_time", rise),
                    seed,
                }
            }
            NoiseType::Ripple => Noise::Ripple {
                amplitude: value("amplitude"),
                frequency: value("frequency"),
                offset: value("offset"),
                phase: value("phase"),
                shape: match n.shape.as_deref() {
                    Some("triangle") => Shape::Triangle,
                    Some("sawtooth") => Shape::Sawtooth,
                    Some("full_wave") => Shape::FullWave,
                    Some("half_wave") => Shape::HalfWave,
                    _ => Shape::Sine,
                },
            },
            NoiseType::Esd => {
                let (decay, count) = (value("decay_time"), or("count", 1.0));
                if count > 1.0 && !values.contains_key("interval") {
                    let text = format!("{}: count above 1 needs interval", call.path);
                    return self.error("E0211", &place, text);
                }
                Noise::Esd {
                    peak: value("peak"),
                    rise: value("rise_time"),
                    decay,
                    delay: value("delay"),
                    // Without a second pulse the interval has no effect.
                    interval: or("interval", decay),
                    count,
                }
            }
        };
        if nets.len() != 2 {
            return;
        }
        self.plan.items.push(Item {
            name: format!("{}.noise", call.path),
            nets,
            pins: scope.pins_of(&n.nodes),
            kind: ItemKind::Noise {
                voltage: n.voltage,
                noise,
            },
            meter: None,
            place,
        });
    }

    fn output(&mut self, call: &Call<'_>, o: &OutputDef, scope: &Scope) {
        let place = at(call.def, o.pos);
        let what = format!("output '{}'", o.name);
        let nets = self.nets(&o.nodes, scope, &what, &place);
        let Some(expr) = self.expression(&o.expr, scope, &what, &place) else {
            return;
        };
        let mut ohms = |raw: &Option<RawValue>, key: &str, default: f64| match raw {
            Some(r) => self.number(r, scope, &format!("{key} of {what}"), &place),
            None => Some(default),
        };
        let r_out = ohms(&o.r_out, "r_out", 0.0);
        let ron = ohms(&o.ron, "ron", 1.0);
        let roff = ohms(&o.roff, "roff", 1e9);
        let (Some(r_out), Some(ron), Some(roff)) = (r_out, ron, roff) else {
            return;
        };
        let kind = match o.source {
            OutputSource::Voltage => ItemKind::Source {
                voltage: true,
                expr,
                r_out,
            },
            OutputSource::Current => ItemKind::Source {
                voltage: false,
                expr,
                r_out: 0.0,
            },
            OutputSource::Switch => ItemKind::Switch { expr, ron, roff },
        };
        if nets.len() != 2 {
            return;
        }
        let meter = scope.own_meter(call.def, &o.name);
        self.plan.items.push(Item {
            name: format!("{}.{}", call.path, o.name.to_ascii_lowercase()),
            nets,
            pins: scope.pins_of(&o.nodes),
            kind,
            meter,
            place,
        });
    }
}

/// Curve with `extrapolation = "error"` in an expression.
struct StrictCurve {
    curve: Arc<CurveTable>,
    input: ExprPtr,
    /// The curve is read only while this is not 0; `None`: always (LoHuWiKa#260).
    when: Option<ExprPtr>,
}

/// One of two conditions holds; `None`: always.
fn either(a: Option<ExprPtr>, b: Option<ExprPtr>) -> Option<ExprPtr> {
    let (a, b) = (a?, b?);
    Some(if a == b { a } else { bin("||", a, b) })
}

/// The curves of `e` that must stay inside of their points. A branch of `c ? a : b` that is
/// not used does not count.
fn strict_curves(e: &ExprPtr) -> Vec<StrictCurve> {
    // Every node once, parents before their arguments: a node may have several parents.
    let mut order = Vec::new();
    let mut seen = BTreeSet::new();
    let mut todo = vec![(e, false)];
    while let Some((e, done)) = todo.pop() {
        if done {
            order.push(e);
        } else if seen.insert(Arc::as_ptr(e)) {
            todo.push((e, true));
            todo.extend(e.args.iter().map(|a| (a, false)));
        }
    }
    let mut found = Vec::new();
    let mut used: BTreeMap<_, Option<ExprPtr>> = BTreeMap::from([(Arc::as_ptr(e), None)]);
    for e in order.into_iter().rev() {
        let when = used.remove(&Arc::as_ptr(e)).flatten();
        if let ExprKind::Curve(curve) = &e.kind {
            if curve.required_range().is_some() {
                found.push(StrictCurve {
                    curve: Arc::clone(curve),
                    input: e.args[0].clone(),
                    when: when.clone(),
                });
            }
        }
        for (k, a) in e.args.iter().enumerate() {
            let branch = match (&e.kind, k) {
                (ExprKind::Ternary, 1) => Some(e.args[0].clone()),
                (ExprKind::Ternary, 2) => Some(bin("==", e.args[0].clone(), number(0.0))),
                _ => None,
            };
            let own = match (when.clone(), branch) {
                (Some(w), Some(b)) => Some(bin("&&", w, b)),
                (w, b) => w.or(b),
            };
            let own = match used.remove(&Arc::as_ptr(a)) {
                Some(before) => either(before, own),
                None => own,
            };
            used.insert(Arc::as_ptr(a), own);
        }
    }
    found
}

/// Start of the name of a limit that a curve with `extrapolation = "error"` sets.
pub(crate) const CURVE_RANGE: &str = "curve ";

/// Curves of a part by name.
pub(crate) fn curves(def: &PartDef) -> BTreeMap<String, Arc<CurveTable>> {
    let table = |c: &_| Arc::new(CurveTable::new(Clone::clone(c)));
    def.curves
        .iter()
        .map(|c| (c.name.clone(), table(c)))
        .collect()
}

/// True when a value uses a parameter of a disabled feature: the parameter is removed with
/// its feature, so the value is left out and the default of the element or part counts.
fn removed(raw: &RawValue, scope: &Scope) -> bool {
    match raw {
        RawValue::Expr(e) => parse_expression(e)
            .uses
            .iter()
            .any(|u| u.kind == UseKind::Name && scope.disabled.contains_key(&u.name)),
        _ => false,
    }
}

/// Place of `pos` in the file of `def`.
pub(crate) fn at(def: &PartDef, pos: lohuwika_libformat::toml::Pos) -> Place {
    Place {
        file: def.display.clone(),
        line: pos.line,
        col: pos.col,
    }
}

#[cfg(test)]
mod tests {
    use lohuwika_libformat::part::def::{CurveDef, Extrapolation, Interpolation};

    use super::*;
    use crate::expr::to_string;

    fn curve(extrapolation: Extrapolation, input: ExprPtr) -> ExprPtr {
        let table = CurveTable::new(CurveDef {
            name: "c".into(),
            x: vec![0.0, 1.0],
            y: vec![0.0, 1.0],
            x_unit: "V".into(),
            interpolation: Interpolation::Linear,
            extrapolation,
        });
        node(ExprKind::Curve(Arc::new(table)), vec![input])
    }

    fn name(n: &str) -> ExprPtr {
        node(ExprKind::Name(n.to_owned()), Vec::new())
    }

    fn ternary(c: ExprPtr, a: ExprPtr, b: ExprPtr) -> ExprPtr {
        node(ExprKind::Ternary, vec![c, a, b])
    }

    /// Conditions of the strict curves of `e`; "" is always.
    fn conditions(e: &ExprPtr) -> Vec<String> {
        let found = strict_curves(e);
        let when = |s: &StrictCurve| s.when.as_ref().map_or_else(String::new, to_string);
        found.iter().map(when).collect()
    }

    #[test]
    fn a_curve_in_a_branch_counts_only_while_the_branch_is_taken() {
        let c = || curve(Extrapolation::Error, name("x"));
        assert_eq!(conditions(&ternary(name("k"), c(), number(0.0))), ["k"]);
        assert_eq!(
            conditions(&ternary(name("k"), number(0.0), c())),
            ["(k == 0)"]
        );
        let inner = ternary(name("j"), c(), number(0.0));
        assert_eq!(
            conditions(&ternary(name("k"), inner, number(0.0))),
            ["(k && j)"]
        );
    }

    #[test]
    fn a_curve_read_on_two_ways_counts_for_either() {
        let c = curve(Extrapolation::Error, name("x"));
        // In both branches: k or not k.
        let both = ternary(name("k"), c.clone(), c.clone());
        assert_eq!(strict_curves(&both).len(), 1);
        let got = conditions(&both)[0].clone();
        assert!(got.contains("||") && got.contains("(k == 0)"), "{got}");
        // Once without a condition: always.
        let sum = bin("+", c.clone(), ternary(name("k"), c, number(0.0)));
        assert_eq!(conditions(&sum), [""]);
    }

    #[test]
    fn a_curve_that_may_be_left_is_not_strict() {
        for e in [
            Extrapolation::Clamp,
            Extrapolation::Zero,
            Extrapolation::Linear,
        ] {
            assert!(conditions(&curve(e, name("x"))).is_empty());
        }
    }

    #[test]
    fn helper_and_signal_nets_are_hidden() {
        assert!(is_hidden("#(x1 state)"));
        assert!(is_hidden("s(x1.a)"));
        for net in ["s", "a#(", "x1.s(a)"] {
            assert!(!is_hidden(net), "{net}");
        }
    }

    #[test]
    fn parts_are_nested_at_most_50_deep() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
        let library = PartLibrary::load(&[dir]).expect("library");
        let file = library.find("generic_led_strip").expect("part");
        let def = file.def.as_ref().expect("readable");
        let errors = |depth: usize| {
            let call = Call {
                def,
                path: "x1".to_owned(),
                nets: vec!["a".to_owned(), "0".to_owned()],
                pins: vec![None; 2],
                given: Vec::new(),
                switches: Vec::new(),
                place: Place::default(),
            };
            let mut x = Expander::new(&library);
            x.expand(&call, depth);
            let errors = x.errors.into_iter();
            errors.map(|e| (e.code, e.message)).collect::<Vec<_>>()
        };
        assert_eq!(errors(50), []);
        let text = "part 'generic_led_strip': parts nested deeper than 50";
        assert_eq!(errors(51), [("E0209".to_owned(), text.to_owned())]);
    }
}
