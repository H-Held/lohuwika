// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Items of a [`Plan`] as devices of a [`Circuit`].

use std::collections::BTreeMap;

use lohuwika_core::magnetics::{FerriteBead, InductorCurve};
use lohuwika_core::sim::circuit::{
    BjtParams, Circuit, DiodeParams, I2cPins, MachineSlots, SpiPins, Terminal, Waveform,
};

use super::expand::{Item, ItemKind, LimitPlan, Plan, RatingPlan, RegisterPlan};
use super::expr::{bin, voltage};
use super::library::{PartError, Place};
use super::limits::PartLimit;
use super::power::PowerPart;
use super::stimulus::DriveClamp;
use crate::expr::{
    compile, node, number, CompileOptions, ControlKind, ControlRef, ExprKind, ExprPtr, Tape, DDT,
};
use crate::import::{is_ground, Celsius, NetGraph, EG, PHI, THERMAL_VOLTAGE, XTI};
use crate::pins::Pins;

/// Control voltage above which an output switch is closed (the control net is 0 or 1).
const SWITCH_LEVEL: f64 = 0.5;

type Built<T> = Result<T, PartError>;

/// Constant source value.
fn dc(value: f64) -> Waveform {
    Waveform {
        low: value,
        high: value,
        ..Waveform::default()
    }
}

/// Ground first, then outer nets before inner ones, helper nets last.
fn rank(net: &str) -> (u8, usize) {
    let class = if is_ground(net) {
        0
    } else {
        1 + u8::from(super::expand::is_hidden(net))
    };
    (class, net.matches('.').count())
}

/// Join the shorted nets of `plan`. Must run before any device is added.
pub(crate) fn join(plan: &Plan, circuit: &mut Circuit, nets: &mut NetGraph) -> Built<()> {
    let mut groups: Vec<Vec<&str>> = Vec::new();
    for ((a, _), (b, _)) in &plan.shorts {
        let mut group = vec![a.as_str()];
        if a != b {
            group.push(b);
        }
        let (hit, rest): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|g| g.iter().any(|n| group.contains(n)));
        groups = rest;
        for n in hit.into_iter().flatten() {
            if !group.contains(&n) {
                group.push(n);
            }
        }
        groups.push(group);
    }
    for group in groups {
        let Some(best) = group.iter().min_by_key(|n| rank(n)) else {
            continue;
        };
        for n in group.iter().filter(|n| *n != best && !is_ground(n)) {
            circuit
                .alias_net(n, best)
                .map_err(|e| PartError::new("E0211", &Place::default(), e.message()))?;
        }
    }
    for ((a, _), (b, _)) in &plan.shorts {
        nets.join(a, b);
    }
    Ok(())
}

/// Adds the items of a plan to a circuit.
pub(crate) struct Builder<'a> {
    pub circuit: &'a mut Circuit,
    pub nets: &'a mut NetGraph,
    /// Pins of the instances, [`Pins::join`] done.
    pub pins: &'a mut Pins,
    /// The transient starts from initial conditions: `ic` of C and L counts.
    pub uic: bool,
    /// Length of the transient in s, 0 without one.
    pub stop: f64,
    /// Control name (`#I<n>`) per meter.
    pub meters: BTreeMap<String, String>,
    /// Control name (`#S<n>`) per memory name of a state machine.
    pub memory: BTreeMap<String, String>,
    /// Slots of the state machines, in the order of the plan.
    pub machines: Vec<MachineSlots>,
    /// Instances with `[power]`.
    pub power: Vec<PowerPart>,
    /// Limits of the instances.
    pub limits: Vec<PartLimit>,
    /// Drives whose stimulus leaves their limits (LoHuWiKa#012).
    pub clamps: Vec<DriveClamp>,
    /// First device, name and kind of every item.
    pub owners: &'a mut Vec<crate::import::Owner>,
}

impl Builder<'_> {
    /// Add all items: meters first, every expression can name them.
    pub(crate) fn add(&mut self, plan: &Plan) -> Result<(), Vec<PartError>> {
        self.circuit.retry_operating_point();
        let mut errors = Vec::new();
        for item in &plan.items {
            if let Some((name, a, b)) = meter_of(item) {
                self.own(item);
                match self.circuit.meter(a, b) {
                    Ok(control) => {
                        // Item::meter lies before the first net, a meter item between two.
                        self.tap_last(item, 0, Terminal::A);
                        if matches!(item.kind, ItemKind::Meter) {
                            self.tap_last(item, 1, Terminal::B);
                        }
                        self.meters.insert(name.to_owned(), control);
                    }
                    Err(e) => errors.push(reject(item, e.message())),
                }
            }
        }
        for m in &plan.machines {
            self.machine_slots(m);
        }
        // Last device per item; an inductor is one device.
        let mut last = Vec::with_capacity(plan.items.len());
        for item in &plan.items {
            self.connect(item);
            self.own(item);
            if let Err(e) = self.item(item) {
                errors.push(e);
            }
            last.push(self.circuit.devices().saturating_sub(1));
        }
        // After an error an item may have no device.
        if errors.is_empty() {
            for c in &plan.couplings {
                let [a, b] = c.windings;
                let (one, two) = (&plan.items[a].name, &plan.items[b].name);
                let circuit = &mut self.circuit;
                let coupled = match &c.points {
                    None => circuit.couple(last[a], last[b], c.k),
                    Some(points) => InductorCurve::new(one, points).and_then(|curve| {
                        circuit.couple_saturating(last[a], last[b], c.k, curve, two)
                    }),
                };
                if let Err(e) = coupled {
                    errors.push(reject(&plan.items[a], e.message()));
                }
            }
            for c in &plan.curves {
                let item = &plan.items[c.item];
                let r = InductorCurve::new(&item.name, &c.points)
                    .and_then(|curve| self.circuit.saturate(last[c.item], curve));
                errors.extend(r.err().map(|e| reject(item, e.message())));
            }
            for b in &plan.beads {
                let [l, r] = b.items;
                let t = &b.tables;
                // The frequency of `z_vs_current` has no effect on the values.
                let hz = t.z_reference_frequency.unwrap_or(1.0);
                let r = FerriteBead::new(&b.name, &t.z_vs_frequency, &t.z_vs_current, hz)
                    .and_then(|t| self.circuit.ferrite_bead(last[l], last[r], t, b.nominal));
                errors.extend(r.err().map(|e| reject(&plan.items[l], e.message())));
            }
        }
        for (k, m) in plan.machines.iter().enumerate() {
            if let Err(e) = self.machine(k, m) {
                errors.push(e);
            }
        }
        for r in &plan.ratings {
            if let Err(e) = self.rate(r) {
                errors.push(e);
            }
        }
        for l in &plan.limits {
            match self.limit(l) {
                Ok(l) => self.limits.push(l),
                Err(e) => errors.push(e),
            }
        }
        for r in &plan.registers {
            if let Err(e) = self.registers(r) {
                let text = format!("{}: {}", r.name, e.message());
                errors.push(PartError::new("E0211", &r.place, text));
            }
        }
        for p in &plan.power {
            match PowerPart::build(p, self.circuit, self.pins) {
                Ok(part) => self.power.push(part),
                Err(e) => {
                    let text = format!("{}: {}", p.name, e.message());
                    errors.push(PartError::new("E0211", &Place::default(), text));
                }
            }
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The devices from here on are those of `item`.
    fn own(&mut self, item: &Item) {
        let kind = match &item.kind {
            ItemKind::Meter => "meter",
            ItemKind::Element { letter, .. } => letter,
            ItemKind::Source { .. } => "source",
            ItemKind::Charge { .. } => "charge",
            ItemKind::Noise { .. } => "noise_source",
            ItemKind::Switch { .. } => "switch",
            ItemKind::Signal { .. } => "signal",
            ItemKind::Drive(_) => "drive",
            ItemKind::Wave { .. } => "waveform",
        };
        let first = self.circuit.devices();
        self.owners
            .push((first, item.name.clone(), kind.to_ascii_lowercase()));
    }

    /// Power monitor of an instance with its pins.
    fn registers(&mut self, r: &RegisterPlan) -> lohuwika_core::Result<()> {
        let shunt = r.shunt.each_ref().map(String::as_str);
        let bus = r.bus.each_ref().map(String::as_str);
        self.circuit.power_monitor(&r.name, shunt, bus, r.ids)?;
        let loc = r.place.loc();
        if let Some(s) = &r.spi {
            let [cs, sclk, sdi] = s.inputs.each_ref().map(String::as_str);
            let pins = SpiPins {
                cs,
                sclk,
                sdi,
                sdo: &s.sdo.0,
                supply: &s.supply.0,
                low: s.low,
                high: s.high,
                max_clock: s.max_clock,
                ohms: s.ohms,
            };
            self.circuit.power_monitor_spi(&r.name, &pins)?;
            for net in [cs, sclk, sdi, &s.sdo.0] {
                self.nets.touch(net, &loc);
            }
            self.nets.join(&s.sdo.0, bus[1]);
            // The switches to the supply, then to GND.
            let last = self.circuit.devices() - 1;
            self.pins.tap(s.sdo.1, last - 1, Terminal::A);
            self.pins.tap(s.supply.1, last - 1, Terminal::B);
            self.pins.tap(s.sdo.1, last, Terminal::A);
            self.pins.tap(r.ground, last, Terminal::B);
        }
        if let Some(i) = &r.i2c {
            let (scl, sda) = (i.scl.as_str(), i.sda.0.as_str());
            let address = i.address.each_ref().map(String::as_str);
            let pins = I2cPins {
                scl,
                sda,
                address,
                low: i.low,
                high: i.high,
                timing: i.timing,
                ohms: i.ohms,
            };
            self.circuit.power_monitor_i2c(&r.name, &pins)?;
            for net in [scl, sda, address[0], address[1]] {
                self.nets.touch(net, &loc);
            }
            self.nets.join(sda, bus[1]);
            let last = self.circuit.devices() - 1;
            self.pins.tap(i.sda.1, last, Terminal::A);
            self.pins.tap(r.ground, last, Terminal::B);
        }
        if let Some(((net, pin), ohms)) = &r.alert {
            self.circuit.power_monitor_alert(&r.name, net, *ohms)?;
            self.nets.touch(net, &loc);
            self.nets.join(net, bus[1]);
            let last = self.circuit.devices() - 1;
            self.pins.tap(*pin, last, Terminal::A);
            self.pins.tap(r.ground, last, Terminal::B);
        }
        Ok(())
    }

    /// Limits of an instance; the currents of its meters become (hidden) result columns.
    fn rate(&mut self, r: &RatingPlan) -> Built<()> {
        let bad = |e: lohuwika_core::Error| {
            PartError::new("E0211", &r.place, format!("{}: {}", r.name, e.message()))
        };
        let mut pins = Vec::with_capacity(r.pins.len());
        for (net, meter) in &r.pins {
            let control = meter.as_ref().and_then(|m| self.meters.get(m));
            if let (Some(control), Some(m)) = (control, meter) {
                self.circuit.probe_current(control, m).map_err(bad)?;
            }
            pins.push((net.as_str(), control.map(String::as_str)));
        }
        self.circuit
            .rate_part(&r.name, &pins, r.limits)
            .map_err(bad)
    }

    /// Limit with its expressions compiled; the currents they read become (hidden) result
    /// columns.
    fn limit(&mut self, l: &LimitPlan) -> Built<PartLimit> {
        let bad = |text: &str| {
            let text = format!("{}: limit '{}': {text}", l.instance, l.def.name);
            PartError::new("E0211", &l.place, text)
        };
        let mut tape = |e: &ExprPtr| {
            let tape = compile(e, &CompileOptions::default()).map_err(|e| bad(e.message()))?;
            for c in &tape.controls {
                if let Some(slot) = self.memory.get(&c.name) {
                    // The check reads result columns: a hidden net holds the slot.
                    if !self.circuit.node_names().contains(&c.name) {
                        let value = Box::new(|v: &[f64]| v[0]);
                        self.circuit
                            .behavioural_voltage(&c.name, "0", &[slot], value, None)
                            .map_err(|e| bad(e.message()))?;
                    }
                }
                if c.kind == ControlKind::Current {
                    let control = self.meters.get(&c.name);
                    let control =
                        control.ok_or_else(|| bad(&format!("no current '{}'", c.name)))?;
                    self.circuit
                        .probe_current(control, &c.name)
                        .map_err(|e| bad(e.message()))?;
                }
            }
            Ok(tape)
        };
        Ok(PartLimit {
            instance: l.instance.clone(),
            part: l.part.clone(),
            effect: l.def.effect.clone(),
            name: l.def.name.clone(),
            unit: l.def.unit.clone(),
            min: l.min,
            max: l.max,
            min_time: l.min_time,
            message: l.def.message.clone(),
            value: tape(&l.value)?,
            when: l.when.as_ref().map(tape).transpose()?,
        })
    }

    /// DC paths of the item on the nets outside of its meter.
    fn connect(&mut self, item: &Item) {
        let loc = item.place.loc();
        let n = &item.nets;
        for net in n {
            self.nets.touch(net, &loc);
        }
        let letter = match &item.kind {
            ItemKind::Element { letter, .. } => letter.as_str(),
            ItemKind::Signal { .. } | ItemKind::Drive(_) => return self.nets.join(&n[0], "0"),
            ItemKind::Wave { voltage: false, .. } | ItemKind::Noise { voltage: false, .. } => "I",
            _ => "",
        };
        match (letter, n.as_slice()) {
            ("I", _) => {}
            ("M", [d, _, s, ..]) => self.nets.join(d, s),
            ("Q", [c, b, e]) => {
                self.nets.join(c, b);
                self.nets.join(b, e);
            }
            (_, [a, b, ..]) => self.nets.join(a, b),
            _ => {}
        }
    }

    fn same(&self, a: &str, b: &str) -> bool {
        let (a, b) = (self.circuit.canonical(a), self.circuit.canonical(b));
        a == b || (is_ground(a) && is_ground(b))
    }

    fn wave(
        &mut self,
        a: &str,
        b: &str,
        voltage: bool,
        wave: Waveform,
        probe: &str,
    ) -> lohuwika_core::Result<()> {
        if voltage {
            self.circuit.voltage(a, b, wave, probe)
        } else {
            self.circuit.current_wave(a, b, wave)
        }
    }

    fn item(&mut self, item: &Item) -> Built<()> {
        let first = item
            .meter
            .as_deref()
            .or(item.nets.first().map(String::as_str));
        let (Some(a), b) = (first, item.nets.get(1).map_or("0", String::as_str)) else {
            return Ok(());
        };
        let probe = format!("i({})", item.name);
        // Resistance in series with the first net, already added.
        let r: lohuwika_core::Result<f64> = match &item.kind {
            ItemKind::Meter => return Ok(()),
            ItemKind::Element {
                letter,
                polarity,
                params,
                ..
            } => return self.element(item, a, b, letter, polarity, params),
            ItemKind::Wave { voltage, wave } => self
                .wave(a, b, *voltage, wave.clone(), &probe)
                .map(|()| 0.0),
            ItemKind::Drive(d) => {
                let (wave, clamp) = d
                    .waveform(self.stop)
                    .map_err(|e| reject(item, e.message()))?;
                self.clamps.extend(clamp);
                let r = self.circuit.voltage(a, "0", wave, "");
                return r.map_err(|e| reject(item, e.message()));
            }
            ItemKind::Noise { voltage, noise } => noise
                .waveform(self.stop)
                .and_then(|wave| self.wave(a, b, *voltage, wave, &probe))
                .map(|()| 0.0),
            ItemKind::Source {
                voltage: false,
                expr,
                ..
            } => {
                self.source(item, a, b, expr, false, "")?;
                Ok(0.0)
            }
            ItemKind::Source { expr, r_out, .. } => {
                let a = self.series(item, 0, a, *r_out, "r_out")?;
                self.source(item, &a, b, expr, true, &probe)?;
                Ok(*r_out)
            }
            ItemKind::Charge { q } => {
                if self.charge(item, a, b, q)? {
                    self.tap(item, 0, Terminal::A);
                    self.tap(item, 1, Terminal::B);
                }
                return Ok(());
            }
            ItemKind::Switch { expr, ron, roff } => {
                let control = helper(item, "closed");
                // 0 or 1, whatever the condition gives.
                let zero = number(0.0);
                let flag = node(ExprKind::Binary("!="), vec![expr.clone(), zero]);
                self.source(item, &control, "0", &flag, true, "")?;
                self.circuit
                    .voltage_switch(a, b, &control, "0", *ron, *roff, SWITCH_LEVEL, 0.0, false)
                    .and_then(|()| self.circuit.settle_switch())
                    .map(|()| 0.0)
            }
            ItemKind::Signal {
                expr, tau: None, ..
            } => return self.source(item, a, "0", expr, true, ""),
            ItemKind::Signal {
                expr,
                tau: Some(tau),
                state,
            } => {
                // tau dv/dt = f - v: current f into 1 Ohm parallel to tau farad.
                let limited = state.iter().any(Option::is_some);
                let (signal, own) = (a, helper(item, "state"));
                let a = if limited { own.as_str() } else { a };
                let mut drive = expr.clone();
                if limited {
                    // The state may pass its limit by drive / STATE_STOP; the signal does not.
                    let v = voltage(a, None);
                    let inside = clamp(&v, state);
                    let beyond = bin("-", inside.clone(), v);
                    let back = bin("*", number(STATE_STOP), beyond);
                    drive = bin("+", drive, back);
                    self.source(item, signal, "0", &inside, true, "")?;
                }
                self.source(item, "0", a, &drive, false, "")?;
                return self
                    .circuit
                    .resistor(a, "0", 1.0)
                    .and_then(|()| self.circuit.capacitor(a, "0", *tau))
                    .map_err(|e| reject(item, e.message()));
            }
        };
        let ohms = r.map_err(|e| reject(item, e.message()))?;
        self.tap_behind(item, 0, ohms, Terminal::A);
        self.tap(item, 1, Terminal::B);
        Ok(())
    }

    /// `terminal` of the device added last is net `k` of the item (LoHuWiKa#219).
    fn tap_last(&mut self, item: &Item, k: usize, terminal: Terminal) {
        let inner = || self.pins.of_inner(item.nets.get(k)?);
        let pin = item.pins.get(k).copied().flatten().or_else(inner);
        self.pins.tap(pin, self.circuit.devices() - 1, terminal);
    }

    /// [`Self::tap_last`]; a meter of the item takes the current of its first net.
    fn tap(&mut self, item: &Item, k: usize, terminal: Terminal) {
        if k > 0 || item.meter.is_none() {
            self.tap_last(item, k, terminal);
        }
    }

    /// [`Self::tap`] for a net that has the resistance `ohms` in series ([`Self::series`]).
    fn tap_behind(&mut self, item: &Item, k: usize, ohms: f64, terminal: Terminal) {
        if ohms == 0.0 {
            self.tap(item, k, terminal);
        }
    }

    /// Net behind a series resistance from `net`, which is net `k` of the item; `net` itself
    /// for 0 Ohm.
    fn series(&mut self, item: &Item, k: usize, net: &str, ohms: f64, what: &str) -> Built<String> {
        if ohms == 0.0 {
            return Ok(net.to_owned());
        }
        let inner = helper(item, what);
        self.circuit
            .resistor(net, &inner, ohms)
            .map_err(|_| reject(item, format!("{what} must be finite and not negative")))?;
        self.tap(item, k, Terminal::A);
        Ok(inner)
    }

    /// Names of the controls of `tape` for the circuit.
    pub(super) fn controls(&self, tape: &Tape) -> Result<Vec<String>, String> {
        let name = |c: &ControlRef| match c.kind {
            ControlKind::Time => Ok("#T".to_owned()),
            ControlKind::Node => Ok(self.memory.get(&c.name).unwrap_or(&c.name).clone()),
            ControlKind::Current => {
                let control = self.meters.get(&c.name).cloned();
                control.ok_or_else(|| format!("no current '{}'", c.name))
            }
        };
        tape.controls.iter().map(name).collect()
    }

    /// Charge `q` from `a` to `b` (LoHuWiKa#216); `false` when `q` is a constant, which
    /// carries no current and adds no device.
    fn charge(&mut self, item: &Item, a: &str, b: &str, q: &ExprPtr) -> Built<bool> {
        let q = self.derivatives(item, q)?;
        let tape =
            compile(&q, &CompileOptions::default()).map_err(|e| reject(item, e.message()))?;
        let controls = self.controls(&tape).map_err(|e| reject(item, e))?;
        if controls.is_empty() {
            return Ok(false);
        }
        let names: Vec<&str> = controls.iter().map(String::as_str).collect();
        let grad = lohuwika_core::expr::gradient(tape.clone(), names.len());
        let times = tape.breakpoints.clone();
        let wide = lohuwika_core::expr::wide_gradient(&tape);
        let f = lohuwika_core::expr::value(tape);
        let circuit = &mut *self.circuit;
        times
            .iter()
            .try_for_each(|&t| circuit.breakpoint(t))
            .and_then(|()| circuit.charge(a, b, &names, f, grad))
            .and_then(|()| match wide {
                Some(g) => circuit.small_signal_gradient(g),
                None => Ok(()),
            })
            .map_err(|e| reject(item, e.message()))?;
        Ok(true)
    }

    /// `e` with every `ddt(x)` replaced by the voltage of a helper net (LoHuWiKa#216): a
    /// charge `x` from ground into the net and 1 Ohm back, so the net is at `dx/dt` volts.
    /// The integrator then works on `x` as on a charge. The device count makes the net unique.
    fn derivatives(&mut self, item: &Item, e: &ExprPtr) -> Built<ExprPtr> {
        if !has_ddt(e) {
            return Ok(e.clone());
        }
        let mut args = Vec::with_capacity(e.args.len());
        for a in &e.args {
            args.push(self.derivatives(item, a)?);
        }
        if !matches!(&e.kind, ExprKind::Call(n) if n == DDT) {
            return Ok(node(e.kind.clone(), args));
        }
        let net = helper(item, &format!("ddt{}", self.circuit.devices()));
        let x = &args[0];
        if !self.charge(item, "0", &net, x)? {
            return Ok(number(0.0));
        }
        self.circuit
            .resistor(&net, "0", 1.0)
            .map_err(|e| reject(item, e.message()))?;
        Ok(voltage(&net, None))
    }

    /// Source from `a` to `b` with the value of `expr`.
    fn source(
        &mut self,
        item: &Item,
        a: &str,
        b: &str,
        expr: &ExprPtr,
        voltage: bool,
        probe: &str,
    ) -> Built<()> {
        if voltage && self.same(a, b) {
            return Err(reject(item, "both ends of a voltage source are one net"));
        }
        let expr = &self.derivatives(item, expr)?;
        let tape =
            compile(expr, &CompileOptions::default()).map_err(|e| reject(item, e.message()))?;
        let controls = self.controls(&tape).map_err(|e| reject(item, e))?;
        let circuit = &mut *self.circuit;
        let r = if controls.is_empty() {
            let value = crate::expr::evaluate::<f64>(&tape, &[]);
            if voltage {
                circuit.voltage(a, b, dc(value), probe)
            } else {
                circuit.current(a, b, value)
            }
        } else {
            let names: Vec<&str> = controls.iter().map(String::as_str).collect();
            if voltage {
                circuit
                    .behavioural_voltage_tape(a, b, &names, tape)
                    .and_then(|()| {
                        if probe.is_empty() {
                            Ok(())
                        } else {
                            circuit.probe_last_current(probe)
                        }
                    })
            } else {
                circuit.behavioural_current_tape(a, b, &names, tape, "")
            }
        };
        r.map_err(|e| reject(item, e.message()))
    }

    /// Built-in element of SPEC section 9.2 between `a`, `b` and the further nets.
    fn element(
        &mut self,
        item: &Item,
        a: &str,
        b: &str,
        letter: &str,
        polarity: &str,
        params: &BTreeMap<String, f64>,
    ) -> Built<()> {
        self.add_element(item, a, b, letter, polarity, params)?;
        let ohms = |key: &str| params.get(key).copied().unwrap_or(0.0);
        match letter {
            "M" => {}
            "Q" => {
                self.tap_behind(item, 0, ohms("rc"), Terminal::A);
                self.tap_behind(item, 1, ohms("rb"), Terminal::C);
                self.tap_behind(item, 2, ohms("re"), Terminal::B);
            }
            _ => {
                let series = if letter == "D" { ohms("rs") } else { 0.0 };
                self.tap_behind(item, 0, series, Terminal::A);
                self.tap(item, 1, Terminal::B);
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_lines)]
    fn add_element(
        &mut self,
        item: &Item,
        a: &str,
        b: &str,
        letter: &str,
        polarity: &str,
        params: &BTreeMap<String, f64>,
    ) -> Built<()> {
        let get = |key: &str, default: f64| params.get(key).copied().unwrap_or(default);
        let unsupported = |text: String| {
            let text = format!("{}: {text}", item.name);
            Err(PartError::new("E0209", &item.place, text))
        };
        let net = |k: usize| item.nets.get(k).map_or("0", String::as_str);
        let probe = format!("i({})", item.name);
        let t = item.temperature();
        let r = match letter {
            "R" => {
                let factor = t.resistance(get("tc1", 0.0), get("tc2", 0.0), Celsius::default());
                let (ohms, warm) = (get("r", 0.0), get("r", 0.0) * factor);
                if ohms > 0.0 && (warm.is_nan() || warm <= 0.0) {
                    let text = format!("resistance {warm} at {} degC", t.0);
                    return Err(reject(item, text));
                }
                self.circuit.resistor(a, b, warm)
            }
            "C" => {
                let ic = get("ic", 0.0);
                if self.uic && ic != 0.0 {
                    let start = if self.same(b, "0") {
                        self.circuit.initial_voltage(a, ic)
                    } else if self.same(a, "0") {
                        self.circuit.initial_voltage(b, -ic)
                    } else {
                        return unsupported(
                            "ic of a capacitor that is not connected to ground is not supported \
                             with uic"
                                .to_owned(),
                        );
                    };
                    start.map_err(|e| reject(item, e.message()))?;
                }
                self.circuit.capacitor(a, b, get("c", 0.0))
            }
            "L" => {
                if self.uic && get("ic", 0.0) != 0.0 {
                    return unsupported("ic of an inductor is not supported with uic".to_owned());
                }
                self.circuit.inductor(a, b, get("l", 0.0), &probe)
            }
            "V" if self.same(a, b) => {
                return Err(reject(item, "both ends of a voltage source are one net"))
            }
            "V" => self.circuit.voltage(a, b, dc(get("dc", 0.0)), &probe),
            "I" => self.circuit.current(a, b, get("dc", 0.0)),
            "E" | "G" => {
                // gain * (v(cp) - v(cn))
                let gain = number(get(if letter == "E" { "gain" } else { "gm" }, 0.0));
                let expr = bin("*", gain, voltage(net(2), Some(net(3))));
                let probe = if letter == "E" { probe.as_str() } else { "" };
                return self.source(item, a, b, &expr, letter == "E", probe);
            }
            "SW" => self
                .circuit
                .voltage_switch(
                    a,
                    b,
                    net(2),
                    net(3),
                    get("ron", 1.0),
                    get("roff", 1e12),
                    get("vt", 0.0),
                    get("vh", 0.0).abs(),
                    false,
                )
                .and_then(|()| self.circuit.settle_switch()),
            "D" => {
                // ngspice: the breakdown emission coefficient defaults to `n` (LoHuWiKa#222).
                let n = get("n", 1.0);
                let nbv = get("nbv", n);
                if nbv.is_nan() || nbv <= 0.0 {
                    let text = format!("diode {}: nbv must be > 0", item.name);
                    return Err(PartError::new("E0545", &item.place, text));
                }
                let anode = self.series(item, 0, a, get("rs", 0.0), "rs")?;
                let (eg, xti) = (get("eg", EG), get("xti", XTI));
                let d = DiodeParams {
                    is: get("is", 1e-14) * t.diode_current(n, eg, xti, Celsius::default()),
                    vt: n * t.thermal_voltage(),
                    bv: get("bv", 0.0),
                    ibv: get("ibv", 1e-3),
                    nbv,
                    cjo: get("cjo", 0.0),
                    vj: get("vj", 1.0),
                    m: get("m", 0.5),
                    tt: get("tt", 0.0),
                    ..DiodeParams::default()
                };
                self.circuit.diode_model(&anode, b, &d)
            }
            "Q" => {
                let nf = get("nf", 1.0);
                let neutral = [("nr", nf), ("ikf", 0.0), ("ikr", 0.0), ("ise", 0.0)];
                if let Some((key, _)) = neutral.iter().find(|(k, v)| get(k, *v) != *v) {
                    return unsupported(format!(
                        "parameter '{key}' of element 'Q' is not supported by the engine"
                    ));
                }
                let m = BjtParams {
                    is: get("is", 1e-16),
                    bf: get("bf", 100.0),
                    br: get("br", 1.0),
                    vt: nf * THERMAL_VOLTAGE,
                    cje: get("cje", 0.0),
                    vje: get("vje", 0.75),
                    mje: get("mje", 0.33),
                    cjc: get("cjc", 0.0),
                    vjc: get("vjc", 0.75),
                    mjc: get("mjc", 0.33),
                    tf: get("tf", 0.0),
                    tr: get("tr", 0.0),
                    vaf: get("vaf", 0.0),
                    var: get("var", 0.0),
                    ..BjtParams::default()
                };
                let c = self.series(item, 0, a, get("rc", 0.0), "rc")?;
                let base = self.series(item, 1, b, get("rb", 0.0), "rb")?;
                let e = self.series(item, 2, net(2), get("re", 0.0), "re")?;
                if polarity == "pnp" {
                    self.circuit.pnp_model(&c, &base, &e, &m)
                } else {
                    self.circuit.npn_model(&c, &base, &e, &m)
                }
            }
            "M" => return self.mosfet(item, a, polarity == "pmos", params),
            other => return unsupported(format!("unknown model element type '{other}'")),
        };
        r.map_err(|e| reject(item, e.message()))
    }

    /// MOSFET level 1. Body effect is not modelled, so the body must be the source net and
    /// `gamma` and `cbs` have no effect, `phi` only over the temperature. The body diode is
    /// added when the part gives `is` or `cbd`.
    fn mosfet(
        &mut self,
        item: &Item,
        d: &str,
        pmos: bool,
        params: &BTreeMap<String, f64>,
    ) -> Built<()> {
        let get = |key: &str, default: f64| params.get(key).copied().unwrap_or(default);
        let (g, s) = (item.nets[1].as_str(), item.nets[2].as_str());
        if item.nets.get(3).is_some_and(|body| !self.same(body, s)) {
            let text = format!(
                "{}: the body must be connected to the source (body effect is not modelled)",
                item.name
            );
            return Err(PartError::new("E0209", &item.place, text));
        }
        let (w, l) = (get("w", 1e-4), get("l", 1e-4));
        if !(w > 0.0 && l > 0.0 && w.is_finite() && l.is_finite()) {
            return Err(reject(item, "w and l must be positive"));
        }
        let (t, tnom) = (item.temperature(), Celsius::default());
        let k = get("kp", 2e-5) * t.transconductance(tnom) * w / l;
        let vto = get("vto", 0.0) + t.threshold_shift(get("phi", PHI), pmos, tnom);
        let lambda = get("lambda", 0.0);
        let (rd, rs) = (get("rd", 0.0), get("rs", 0.0));
        let di = self.series(item, 0, d, rd, "rd")?;
        let si = self.series(item, 2, s, rs, "rs")?;
        let failed = |e: lohuwika_core::Error| reject(item, e.message());
        if pmos {
            self.circuit.pmos(&di, g, &si, k, vto, lambda)
        } else {
            self.circuit.nmos(&di, g, &si, k, vto, lambda)
        }
        .map_err(failed)?;
        self.tap_behind(item, 0, rd, Terminal::A);
        self.tap(item, 1, Terminal::C);
        self.tap_behind(item, 2, rs, Terminal::B);
        for (key, net, at, ohms) in [("cgso", &si, 2, rs), ("cgdo", &di, 0, rd)] {
            let farad = get(key, 0.0) * w;
            if farad != 0.0 && net != g {
                self.circuit.capacitor(g, net, farad).map_err(failed)?;
                self.tap(item, 1, Terminal::A);
                self.tap_behind(item, at, ohms, Terminal::B);
            }
        }
        if params.contains_key("is") || params.contains_key("cbd") {
            let m = DiodeParams {
                is: get("is", 1e-14) * t.body_current(),
                vt: t.thermal_voltage(),
                cjo: get("cbd", 0.0),
                vj: 0.8,
                ..DiodeParams::default()
            };
            let (anode, cathode) = if pmos {
                (di.as_str(), s)
            } else {
                (s, di.as_str())
            };
            self.circuit
                .diode_model(anode, cathode, &m)
                .map_err(failed)?;
            let (drain, source) = if pmos {
                (Terminal::A, Terminal::B)
            } else {
                (Terminal::B, Terminal::A)
            };
            self.tap_behind(item, 0, rd, drain);
            self.tap(item, 2, source);
        }
        Ok(())
    }
}

/// Meter devices of an item: name, from, to.
fn meter_of(item: &Item) -> Option<(&str, &str, &str)> {
    match (&item.kind, &item.meter, item.nets.as_slice()) {
        (ItemKind::Meter, _, [a, b]) => Some((&item.name, a, b)),
        (_, Some(m), [a, ..]) => Some((m, a, m)),
        _ => None,
    }
}

/// `e` contains `ddt()`.
fn has_ddt(e: &ExprPtr) -> bool {
    matches!(&e.kind, ExprKind::Call(n) if n == DDT) || e.args.iter().any(has_ddt)
}

/// Helper net of an item.
fn helper(item: &Item, what: &str) -> String {
    format!("#({} {what})", item.name)
}

/// Conductance that holds the low-pass state of a signal at its limits, next to 1 S of the
/// low-pass itself.
const STATE_STOP: f64 = 1e6;

/// `v` between the limits `[min, max]`. Limits that cross (supply of a part still at 0 V) both
/// become their middle.
fn clamp(v: &ExprPtr, limits: &[Option<ExprPtr>; 2]) -> ExprPtr {
    let call = |name: &str, args| node(ExprKind::Call(name.to_owned()), args);
    match limits {
        [Some(lo), Some(hi)] => {
            let middle = bin("*", number(0.5), bin("+", lo.clone(), hi.clone()));
            let lo = call("min", vec![lo.clone(), middle.clone()]);
            let hi = call("max", vec![hi.clone(), middle]);
            call("limit", vec![v.clone(), lo, hi])
        }
        [Some(lo), None] => call("max", vec![v.clone(), lo.clone()]),
        [None, Some(hi)] => call("min", vec![v.clone(), hi.clone()]),
        [None, None] => v.clone(),
    }
}

/// Value the engine does not accept.
fn reject(item: &Item, text: impl std::fmt::Display) -> PartError {
    PartError::new("E0211", &item.place, format!("{}: {text}", item.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::expr::{evaluate_constant, to_string};
    use lohuwika_core::sim::circuit::Settings;

    fn clamped(v: f64, lo: Option<f64>, hi: Option<f64>) -> f64 {
        let e = clamp(&number(v), &[lo.map(number), hi.map(number)]);
        evaluate_constant(&e).expect("constant")
    }

    #[test]
    fn a_value_is_held_between_the_limits_that_exist() {
        assert_eq!(clamped(9.0, Some(1.0), Some(5.0)), 5.0);
        assert_eq!(clamped(0.0, Some(1.0), Some(5.0)), 1.0);
        assert_eq!(clamped(3.0, Some(1.0), Some(5.0)), 3.0);
        assert_eq!(clamped(0.0, Some(1.0), None), 1.0);
        assert_eq!(clamped(9.0, None, Some(5.0)), 5.0);
        let v = clamp(&number(9.0), &[None, None]);
        assert_eq!(to_string(&v), "9");
    }

    #[test]
    fn crossed_limits_give_their_middle() {
        // [4, 2] has the middle 3.
        for v in [0.0, 3.0, 9.0] {
            assert_eq!(clamped(v, Some(4.0), Some(2.0)), 3.0, "{v}");
        }
    }

    #[test]
    fn ground_wins_then_outer_nets_then_helper_nets() {
        let mut nets = ["#(x1 a)", "x1.x2.n", "s(y)", "x1.n", "0", "out"];
        nets.sort_by_key(|n| rank(n));
        assert_eq!(nets, ["0", "out", "x1.n", "x1.x2.n", "#(x1 a)", "s(y)"]);
    }

    /// Adds one built-in element between `nets`; the error as `(code, text)`.
    fn element(
        letter: &str,
        nets: &[&str],
        params: &[(&str, f64)],
        uic: bool,
    ) -> Result<(), (String, String)> {
        element_in(&mut Circuit::new(), letter, nets, params, uic)
    }

    fn element_in(
        circuit: &mut Circuit,
        letter: &str,
        nets: &[&str],
        params: &[(&str, f64)],
        uic: bool,
    ) -> Result<(), (String, String)> {
        let params = params.iter().map(|&(k, v)| (k.to_owned(), v)).collect();
        let item = Item {
            name: "x1.e1".to_owned(),
            nets: nets.iter().map(|n| (*n).to_owned()).collect(),
            pins: vec![None; nets.len()],
            kind: ItemKind::Element {
                letter: letter.to_owned(),
                polarity: String::new(),
                params,
                temperature: None,
            },
            meter: None,
            place: Place::default(),
        };
        let mut builder = Builder {
            circuit,
            nets: &mut NetGraph::default(),
            pins: &mut Pins::default(),
            uic,
            stop: 0.0,
            meters: BTreeMap::new(),
            memory: BTreeMap::new(),
            machines: Vec::new(),
            power: Vec::new(),
            limits: Vec::new(),
            clamps: Vec::new(),
            owners: &mut Vec::new(),
        };
        builder.item(&item).map_err(|e| (e.code, e.message))
    }

    fn refused(text: &str) -> Result<(), (String, String)> {
        Err(("E0209".to_owned(), format!("x1.e1: {text}")))
    }

    #[test]
    fn with_uic_a_capacitor_with_ic_needs_one_end_on_ground() {
        let c = |nets: &[&str], uic| element("C", nets, &[("c", 1e-9), ("ic", 1.0)], uic);
        let want = "ic of a capacitor that is not connected to ground is not supported with uic";
        assert_eq!(c(&["a", "b"], true), refused(want));
        assert_eq!(c(&["a", "0"], true), Ok(()));
        assert_eq!(c(&["0", "b"], true), Ok(()));
        // Without uic `ic` has no effect.
        assert_eq!(c(&["a", "b"], false), Ok(()));
        // 1 V from the first to the second net, so the net that is not ground starts at +1 V or -1 V.
        for (nets, volts) in [(["n", "0"], 1.0), (["0", "n"], -1.0)] {
            let mut circuit = Circuit::new();
            let params = [("c", 1e-9), ("ic", 1.0)];
            element_in(&mut circuit, "C", &nets, &params, true).expect("element");
            circuit.resistor("n", "0", 1e3).expect("resistor");
            let settings = Settings {
                stop: 1e-9,
                max_step: 1e-9,
                operating_point: false,
                ..Settings::default()
            };
            let run = circuit.run(&settings).expect("run");
            let n = run.nodes.iter().position(|name| name == "n").expect("net");
            assert_eq!(run.samples[0].volts[n], volts, "{nets:?}");
        }
    }

    #[test]
    fn with_uic_an_inductor_takes_no_ic() {
        let l = |ic, uic| element("L", &["a", "0"], &[("l", 1e-6), ("ic", ic)], uic);
        let want = "ic of an inductor is not supported with uic";
        assert_eq!(l(0.1, true), refused(want));
        assert_eq!(l(0.0, true), Ok(()));
        assert_eq!(l(0.1, false), Ok(()));
    }

    #[test]
    fn the_body_of_a_mosfet_is_on_its_source() {
        let m = |body| element("M", &["d", "g", "s", body], &[], false);
        let want = "the body must be connected to the source (body effect is not modelled)";
        assert_eq!(m("0"), refused(want));
        assert_eq!(m("s"), Ok(()));
    }
}
