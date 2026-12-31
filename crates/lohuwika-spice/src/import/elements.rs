// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Element mapping: one flattened element onto the circuit.

use lohuwika_core::sim::circuit::{
    BjtParams, DiodeParams, Limits, Terminal, VdmosChannel, VdmosGateDrain,
};
use lohuwika_core::Error as CoreError;

use super::diagnostic::{fail, Diagnostic, ImportError, Result};
use super::laplace::Transfer;
use super::values::{
    current_name, get, is_positive, keyed_args, letter, model, no_extra, nodes, number, params,
    value,
};
use super::{has_resistor_keys, Celsius, Importer, EG, PHI, RESISTOR_KEYS, XTI};
use crate::expr::{compile, CompileOptions, ControlKind};
use crate::netlist::{split_ratings, FlatElement, FlatModel, FlatNetlist};
use std::collections::BTreeMap;

/// Thermal voltage at 27 degC used by the diode and BJT stamps.
pub(crate) const THERMAL_VOLTAGE: f64 = 0.02585;

/// Parameters of a VDMOS model, names of ngspice.
const VDMOS_KEYS: [&str; 28] = [
    "nchan",
    "pchan",
    "vto",
    "kp",
    "lambda",
    "theta",
    "ksubthres",
    "subshift",
    "mtriode",
    "rd",
    "rs",
    "rg",
    "rb",
    "rds",
    "cgdmin",
    "cgdmax",
    "a",
    "cgs",
    "is",
    "n",
    "bv",
    "ibv",
    "nbv",
    "cjo",
    "vj",
    "m",
    "fc",
    "tt",
];

/// The model of `e` is a VDMOS.
pub(super) fn is_vdmos(net: &FlatNetlist, e: &FlatElement) -> bool {
    e.kind == 'm' && (net.models.get(&e.model)).is_some_and(|m| m.model_type == "vdmos")
}

/// Circuit call result as an import error for element `e` (`"<name>: <message>"`).
fn core<T>(e: &FlatElement, r: lohuwika_core::Result<T>) -> Result<T> {
    r.map_err(|err: CoreError| {
        ImportError::new(vec![Diagnostic::new(
            &e.loc,
            format!("{}: {}", e.name, err.message()),
        )])
    })
}

impl Importer<'_> {
    /// Map one element with its limits (LoHuWiKa#070) onto the circuit.
    pub(super) fn element(&mut self, e: &FlatElement) -> Result<()> {
        let Some((args, given)) = split_ratings(e) else {
            return self.device(e);
        };
        let mut limits = Limits::default();
        for (key, text) in given {
            let v = number(&e.loc, &format!("{} {key}", e.name), &text)?;
            if !is_positive(v) {
                return fail(&e.loc, format!("E1091: {}: {key} must be > 0", e.name));
            }
            limits.set(&key, v);
        }
        self.device(&FlatElement { args, ..e.clone() })?;
        // Q: collector, emitter, base. M: drain, source, gate.
        let nets: Vec<&str> = match e.kind {
            'q' | 'm' => [0, 2, 1].map(|k| e.nodes[k].as_str()).to_vec(),
            _ => e.nodes.iter().map(String::as_str).collect(),
        };
        core(e, self.sim.circuit.rate_device(&e.name, &nets, limits))
    }

    /// `terminal` of the device added last is node `k` of the element (LoHuWiKa#219).
    fn tap(&mut self, e: &FlatElement, k: usize, terminal: Terminal) {
        let device = self.sim.circuit.devices() - 1;
        self.sim.pins.tap(e.pins[k], device, terminal);
    }

    /// Map one element without limits onto the circuit.
    fn device(&mut self, e: &FlatElement) -> Result<()> {
        self.add(e)?;
        if matches!(e.kind, 'v' | 'i') {
            let unit = if e.kind == 'v' { "V" } else { "A" };
            let device = self.sim.circuit.devices() - 1;
            self.sources.insert(e.name.clone(), (device, unit));
        }
        if !matches!(e.kind, 'd' | 'q' | 'm') {
            self.tap(e, 0, Terminal::A);
            self.tap(e, 1, Terminal::B);
        }
        Ok(())
    }

    fn add(&mut self, e: &FlatElement) -> Result<()> {
        match e.kind {
            'r' => {
                let n = nodes(e, 2)?;
                let v = self.ohms(e)?;
                self.sim
                    .resistors
                    .insert(e.name.clone(), (n[0].clone(), n[1].clone(), v));
                core(e, self.sim.circuit.resistor(&n[0], &n[1], v))
            }
            'c' => {
                let n = nodes(e, 2)?;
                let v = value(e)?;
                core(e, self.sim.circuit.capacitor(&n[0], &n[1], v))
            }
            'l' => {
                let n = nodes(e, 2)?;
                let v = value(e)?;
                let first = self.behind_coil(e)?;
                core(
                    e,
                    self.sim
                        .circuit
                        .inductor(&first, &n[1], v, &current_name(&e.name)),
                )
            }
            'v' => {
                let n = nodes(e, 2)?;
                let w = self.waveform(e)?;
                core(
                    e,
                    self.sim
                        .circuit
                        .voltage(&n[0], &n[1], w, &current_name(&e.name)),
                )
            }
            'i' => {
                let n = nodes(e, 2)?;
                let w = self.waveform(e)?;
                if !w.pulse && !w.sine && w.trace.is_empty() && w.special.is_none() {
                    core(e, self.sim.circuit.current(&n[0], &n[1], w.high))
                } else {
                    core(e, self.sim.circuit.current_wave(&n[0], &n[1], w))
                }
            }
            'd' => self.diode(e),
            'q' => self.bjt(e),
            'm' => self.mosfet(e),
            's' => self.voltage_switch(e),
            'b' => {
                if e.expr_key != "v" && e.expr_key != "i" {
                    return fail(&e.loc, format!("{}: expected v=... or i=...", e.name));
                }
                self.expression_source(e, e.expr_key == "v")
            }
            'e' | 'g' => self.controlled_source(e),
            _ => fail(
                &e.loc,
                format!(
                    "{}: element type {} is not supported by lohuwika run",
                    e.name,
                    letter(e.kind)
                ),
            ),
        }
    }

    /// Value of the resistor `R a b <ohms> [tc1=] [tc2=] [tnom=]` at the circuit temperature.
    fn ohms(&mut self, e: &FlatElement) -> Result<f64> {
        // `value` refuses anything else after the value.
        if !has_resistor_keys(&e.args) {
            return value(e);
        }
        let (args, keys) = e.args.split_at(1);
        let with = |args: &[String]| FlatElement {
            args: args.to_vec(),
            ..e.clone()
        };
        let v = value(&with(args))?;
        let p = keyed_args(&with(keys), &RESISTOR_KEYS)?;
        let tnom = Self::tnom(&e.loc, &e.name, p.get("tnom"))?;
        let t = Celsius(self.sim.temperature);
        self.factor = t.resistance(get(&p, "tc1", 0.0), get(&p, "tc2", 0.0), tnom);
        let warm = v * self.factor;
        if v > 0.0 && (warm.is_nan() || warm <= 0.0) {
            let text = format!("{}: resistance {warm} at {} degC", e.name, t.0);
            return fail(&e.loc, text);
        }
        Ok(warm)
    }

    /// Series resistance `key` of model `m` (ohm, default 0): finite and not negative
    /// (LoHuWiKa#120 R4).
    fn series_ohms(
        e: &FlatElement,
        m: &FlatModel,
        p: &BTreeMap<String, f64>,
        key: &str,
    ) -> Result<f64> {
        let v = get(p, key, 0.0);
        if v >= 0.0 && v.is_finite() {
            Ok(v)
        } else {
            fail(
                &e.loc,
                format!(
                    "{}: model parameter '{key}' of model '{}' must be finite and not negative",
                    e.name, m.name
                ),
            )
        }
    }

    /// Net the device terminal connects to behind a series resistance of `ohms` from node `k`
    /// (LoHuWiKa#120): `net` itself for `0`, otherwise the internal node `<element>#<suffix>`
    /// (ngspice names) with a resistor to the node. A netlist net of that name is an error.
    fn behind_series(
        &mut self,
        e: &FlatElement,
        k: usize,
        ohms: f64,
        suffix: &str,
    ) -> Result<String> {
        let net = &e.nodes[k];
        if ohms == 0.0 {
            return Ok(net.clone());
        }
        let inner = self.inner_node(e, suffix)?;
        core(e, self.sim.circuit.resistor(net, &inner, ohms))?;
        self.tap(e, k, Terminal::A);
        Ok(inner)
    }

    /// Net the inductor of a coil on a board (LoHuWiKa#178) connects to: `<element>#coil` behind
    /// the resistance of the copper. The inductor stays the last device and the one with the pins.
    fn behind_coil(&mut self, e: &FlatElement) -> Result<String> {
        let Some(ohms) = e.series_ohms else {
            return Ok(e.nodes[0].clone());
        };
        let inner = self.inner_node(e, "coil")?;
        core(e, self.sim.circuit.resistor(&e.nodes[0], &inner, ohms))?;
        Ok(inner)
    }

    /// The name `<element>#<suffix>` of a node inside an element.
    fn inner_node(&self, e: &FlatElement, suffix: &str) -> Result<String> {
        let inner = format!("{}#{suffix}", e.name);
        if self.net.elements.iter().any(|x| x.nodes.contains(&inner)) {
            return fail(
                &e.loc,
                format!(
                    "{}: net '{inner}' is reserved for the internal node of the series resistance",
                    e.name
                ),
            );
        }
        Ok(inner)
    }

    fn diode(&mut self, e: &FlatElement) -> Result<()> {
        let n = nodes(e, 2)?;
        let m = model(self.net, e, &["d"])?;
        no_extra(e, 0)?;
        let p = params(
            e,
            m,
            &[
                "is", "n", "bv", "ibv", "nbv", "cjo", "cj0", "m", "vj", "fc", "tt", "rs", "eg",
                "xti", "tnom",
            ],
        )?;
        let rs = Self::series_ohms(e, m, &p, "rs")?;
        let (t, emission) = (Celsius(self.sim.temperature), get(&p, "n", 1.0));
        // ngspice: the breakdown emission coefficient defaults to `n` (LoHuWiKa#222).
        let nbv = get(&p, "nbv", emission);
        if nbv.is_nan() || nbv <= 0.0 {
            return fail(&e.loc, format!("E0545: diode {}: nbv must be > 0", m.name));
        }
        let tnom = Self::tnom(&e.loc, &e.name, p.get("tnom"))?;
        let warm = t.diode_current(emission, get(&p, "eg", EG), get(&p, "xti", XTI), tnom);
        let d = DiodeParams {
            is: get(&p, "is", 1e-14) * warm,
            vt: emission * t.thermal_voltage(),
            bv: get(&p, "bv", 0.0),
            ibv: get(&p, "ibv", 1e-3),
            nbv,
            cjo: get(&p, "cjo", get(&p, "cj0", 0.0)),
            m: get(&p, "m", 0.5),
            vj: get(&p, "vj", 1.0),
            fc: get(&p, "fc", 0.5),
            tt: get(&p, "tt", 0.0),
        };
        if rs > 0.0 {
            // ngspice: `rs` between the anode and the internal node; the junction, its
            // charge and the breakdown current sit behind it. Netlist nets first, so the
            // internal node comes after them in the node order.
            self.sim.circuit.node(&n[0]);
            self.sim.circuit.node(&n[1]);
        }
        let anode = self.behind_series(e, 0, rs, "internal")?;
        core(e, self.sim.circuit.diode_model(&anode, &n[1], &d))?;
        if rs == 0.0 {
            self.tap(e, 0, Terminal::A);
        }
        self.tap(e, 1, Terminal::B);
        Ok(())
    }

    fn bjt(&mut self, e: &FlatElement) -> Result<()> {
        if e.nodes.len() != 3 {
            return fail(
                &e.loc,
                format!("{}: substrate node is not supported", e.name),
            );
        }
        let m = model(self.net, e, &["npn", "pnp"])?;
        no_extra(e, 0)?;
        let p = params(
            e,
            m,
            &[
                "is", "bf", "br", "nf", "cje", "vje", "mje", "cjc", "vjc", "mjc", "fc", "tf", "tr",
                "rb", "re", "rc",
            ],
        )?;
        let rb = Self::series_ohms(e, m, &p, "rb")?;
        let re = Self::series_ohms(e, m, &p, "re")?;
        let rc = Self::series_ohms(e, m, &p, "rc")?;
        let b = BjtParams {
            is: get(&p, "is", 1e-16),
            bf: get(&p, "bf", 100.0),
            br: get(&p, "br", 1.0),
            vt: get(&p, "nf", 1.0) * THERMAL_VOLTAGE,
            cje: get(&p, "cje", 0.0),
            vje: get(&p, "vje", 0.75),
            mje: get(&p, "mje", 0.33),
            cjc: get(&p, "cjc", 0.0),
            vjc: get(&p, "vjc", 0.75),
            mjc: get(&p, "mjc", 0.33),
            fc: get(&p, "fc", 0.5),
            tf: get(&p, "tf", 0.0),
            tr: get(&p, "tr", 0.0),
            ..BjtParams::default()
        };
        let n = &e.nodes;
        if rb > 0.0 || re > 0.0 || rc > 0.0 {
            // Netlist nets first (order of the BJT stamp), internal nodes after them.
            for k in [0, 2, 1] {
                self.sim.circuit.node(&n[k]);
            }
        }
        // ngspice names of the internal nodes; the junctions and charges sit behind them.
        let c = self.behind_series(e, 0, rc, "collector")?;
        let bn = self.behind_series(e, 1, rb, "base")?;
        let en = self.behind_series(e, 2, re, "emitter")?;
        if m.model_type == "npn" {
            core(e, self.sim.circuit.npn_model(&c, &bn, &en, &b))?;
        } else {
            core(e, self.sim.circuit.pnp_model(&c, &bn, &en, &b))?;
        }
        let ends = [(rc, Terminal::A), (rb, Terminal::C), (re, Terminal::B)];
        for (k, (ohms, terminal)) in ends.into_iter().enumerate() {
            if ohms == 0.0 {
                self.tap(e, k, terminal);
            }
        }
        Ok(())
    }

    fn mosfet(&mut self, e: &FlatElement) -> Result<()> {
        if is_vdmos(self.net, e) {
            return self.vdmos(e);
        }
        if e.nodes.len() != 4 {
            return fail(
                &e.loc,
                format!("{}: expected drain, gate, source and bulk nodes", e.name),
            );
        }
        let n = &e.nodes;
        if n[3] != n[2] {
            return fail(
                &e.loc,
                format!(
                    "{}: bulk must be connected to source (body effect is not modelled)",
                    e.name
                ),
            );
        }
        let m = model(self.net, e, &["nmos", "pmos"])?;
        let p = params(
            e,
            m,
            &["level", "kp", "vto", "lambda", "kf", "af", "phi", "tnom"],
        )?;
        if p.get("level").is_some_and(|&l| l != 1.0) {
            return fail(
                &e.loc,
                format!("{}: only level 1 MOSFET models are supported", e.name),
            );
        }
        let inst = keyed_args(e, &["w", "l"])?;
        let w = get(&inst, "w", 1.0);
        let l = get(&inst, "l", 1.0);
        if !is_positive(w) || !is_positive(l) {
            return fail(&e.loc, format!("{}: w and l must be positive", e.name));
        }
        let t = Celsius(self.sim.temperature);
        let tnom = Self::tnom(&e.loc, &e.name, p.get("tnom"))?;
        let kp = get(&p, "kp", 2e-5) * t.transconductance(tnom);
        let pmos = m.model_type == "pmos";
        let vto = get(&p, "vto", 0.0) + t.threshold_shift(get(&p, "phi", PHI), pmos, tnom);
        let lambda = get(&p, "lambda", 0.0);
        if m.model_type == "nmos" {
            core(
                e,
                self.sim
                    .circuit
                    .nmos(&n[0], &n[1], &n[2], kp * w / l, vto, lambda),
            )?;
        } else {
            core(
                e,
                self.sim
                    .circuit
                    .pmos(&n[0], &n[1], &n[2], kp * w / l, vto, lambda),
            )?;
        }
        if p.contains_key("kf") || p.contains_key("af") {
            let (kf, af) = (get(&p, "kf", 0.0), get(&p, "af", 1.0));
            core(e, self.sim.circuit.mosfet_flicker(kf, af))?;
        }
        // No current flows into the bulk node.
        for (k, terminal) in [Terminal::A, Terminal::C, Terminal::B]
            .into_iter()
            .enumerate()
        {
            self.tap(e, k, terminal);
        }
        Ok(())
    }

    /// Power MOSFET (LoHuWiKa#221) from devices of the engine: channel, body diode with `rb`,
    /// `rds`, `cgs`, charge of `cgd`, and `rd`, `rg`, `rs` with internal nodes.
    fn vdmos(&mut self, e: &FlatElement) -> Result<()> {
        let n = &e.nodes;
        if n.len() != 3 && !(n.len() == 4 && n[3] == n[2]) {
            return fail(
                &e.loc,
                format!("{}: expected drain, gate and source nodes", e.name),
            );
        }
        keyed_args(e, &[])?;
        let m = model(self.net, e, &["vdmos"])?;
        let p = params(e, m, &VDMOS_KEYS)?;
        // Defaults of ngspice 46.
        let pmos = p.contains_key("pchan");
        let kp = get(&p, "kp", if pmos { 10.0 } else { 20.0 });
        if !is_positive(kp) {
            return fail(&e.loc, format!("E0541: VDMOS {}: kp must be > 0", m.name));
        }
        let (cgdmin, cgdmax) = (get(&p, "cgdmin", 20e-12), get(&p, "cgdmax", 2e-9));
        if cgdmin > cgdmax {
            return fail(&e.loc, format!("E0540: VDMOS {}: cgdmin > cgdmax", m.name));
        }
        let ohms = |key: &str| Self::series_ohms(e, m, &p, key);
        let (rd, rg, rs, rb) = (ohms("rd")?, ohms("rg")?, ohms("rs")?, ohms("rb")?);
        let channel = VdmosChannel {
            pmos,
            kp,
            vto: get(&p, "vto", if pmos { -3.0 } else { 3.0 }),
            lambda: get(&p, "lambda", 0.0),
            theta: get(&p, "theta", 0.0),
            ksubthres: get(&p, "ksubthres", 0.1),
            subshift: get(&p, "subshift", 0.0),
            mtriode: get(&p, "mtriode", 1.0),
        };
        let miller = VdmosGateDrain {
            pmos,
            cgdmin,
            cgdmax,
            a: get(&p, "a", 1.0),
        };
        let body = DiodeParams {
            is: get(&p, "is", 1e-14),
            vt: get(&p, "n", 1.0) * THERMAL_VOLTAGE,
            bv: get(&p, "bv", 0.0),
            ibv: get(&p, "ibv", 1e-10),
            // Not `n` as in the diode model: ngspice has 1 here.
            nbv: get(&p, "nbv", 1.0),
            cjo: get(&p, "cjo", 0.5e-9),
            m: get(&p, "m", 0.5),
            vj: get(&p, "vj", 0.8),
            fc: get(&p, "fc", 0.5),
            tt: get(&p, "tt", 0.0),
        };
        if self.net.directives.iter().any(|d| d.name == ".noise") {
            self.sim.warnings.push(Diagnostic::new(
                &e.loc,
                format!("{}: the channel of a VDMOS makes no noise", e.name),
            ));
        }
        // Netlist nets first, internal nodes after them.
        for net in &n[..3] {
            self.sim.circuit.node(net);
        }
        let drain = self.behind_series(e, 0, rd, "drain")?;
        let gate = self.behind_series(e, 1, rg, "gate")?;
        let source = self.behind_series(e, 2, rs, "source")?;
        // Body diode and `rds` are at the outer nodes, as in ngspice. The diode of an N-channel
        // conducts from source to drain.
        let inner = self.behind_series(e, 2, rb, "body_diode")?;
        let (anode, cathode) = if pmos {
            (&n[0], &inner)
        } else {
            (&inner, &n[0])
        };
        core(e, self.sim.circuit.diode_model(anode, cathode, &body))?;
        let (at_drain, at_source) = if pmos {
            (Terminal::A, Terminal::B)
        } else {
            (Terminal::B, Terminal::A)
        };
        self.tap(e, 0, at_drain);
        if rb == 0.0 {
            self.tap(e, 2, at_source);
        }
        let shunt = self
            .sim
            .circuit
            .resistor(&n[0], &n[2], get(&p, "rds", 1e15));
        core(e, shunt)?;
        self.tap(e, 0, Terminal::A);
        self.tap(e, 2, Terminal::B);

        let cgs = get(&p, "cgs", 1.4e-9);
        if cgs != 0.0 {
            core(e, self.sim.circuit.capacitor(&gate, &source, cgs))?;
            self.tap_direct(e, &[(1, rg, Terminal::A), (2, rs, Terminal::B)]);
        }
        if cgdmax != 0.0 {
            core(e, self.sim.circuit.vdmos_gate_drain(&gate, &drain, &miller))?;
            self.tap_direct(e, &[(1, rg, Terminal::A), (0, rd, Terminal::B)]);
        }
        let circuit = &mut self.sim.circuit;
        core(e, circuit.vdmos_channel(&drain, &gate, &source, &channel))?;
        self.tap_direct(e, &[(0, rd, Terminal::A), (2, rs, Terminal::B)]);
        Ok(())
    }

    /// [`tap`](Self::tap) of the device added last for each `(node, series resistance,
    /// terminal)` without a resistance in between.
    fn tap_direct(&mut self, e: &FlatElement, ends: &[(usize, f64, Terminal)]) {
        for &(k, ohms, terminal) in ends {
            if ohms == 0.0 {
                self.tap(e, k, terminal);
            }
        }
    }

    /// `S a b ctrl+ ctrl- model [on|off]`
    fn voltage_switch(&mut self, e: &FlatElement) -> Result<()> {
        let n = nodes(e, 4)?;
        let m = model(self.net, e, &["sw"])?;
        let p = params(e, m, &["vt", "vh", "ron", "roff"])?;
        let mut on = false;
        if let Some(first) = e.args.first() {
            match first.as_str() {
                "on" => on = true,
                "off" => {}
                other => return fail(&e.loc, format!("{}: unexpected argument '{other}'", e.name)),
            }
            no_extra(e, 1)?;
        }
        core(
            e,
            self.sim.circuit.voltage_switch(
                &n[0],
                &n[1],
                &n[2],
                &n[3],
                get(&p, "ron", 1.0),
                get(&p, "roff", 1e12),
                get(&p, "vt", 0.0),
                get(&p, "vh", 0.0).abs(),
                on,
            ),
        )
    }

    /// Behavioural expression of B/E/G: a voltage or current source.
    fn expression_source(&mut self, e: &FlatElement, voltage: bool) -> Result<()> {
        let n = nodes(e, 2)?;
        let Some(expr) = &e.expr else {
            return fail(&e.loc, format!("{}: expression missing", e.name));
        };
        let tape = match compile(expr, &CompileOptions::default()) {
            Ok(t) => t,
            Err(err) => return fail(&e.loc, format!("{}: {}", e.name, err.message())),
        };
        for c in &tape.controls {
            if c.kind == ControlKind::Current {
                return fail(
                    &e.loc,
                    format!(
                        "{}: current control i({}) is not supported by lohuwika run",
                        e.name, c.name
                    ),
                );
            }
        }
        let names = tape.control_names();
        let controls: Vec<&str> = names.iter().map(String::as_str).collect();
        let (a, b) = (&n[0], &n[1]);
        let r = if voltage {
            self.sim
                .circuit
                .behavioural_voltage_tape(a, b, &controls, tape)
        } else {
            self.sim
                .circuit
                .behavioural_current_tape(a, b, &controls, tape, "")
        };
        core(e, r)
    }

    /// `E`/`G` with a transfer function (LoHuWiKa#078).
    fn laplace(&mut self, e: &FlatElement, voltage: bool) -> Result<()> {
        let n = nodes(e, 4)?;
        let Some(expr) = &e.expr else {
            return fail(&e.loc, format!("{}: expression missing", e.name));
        };
        let t = match Transfer::new(expr) {
            Ok(t) => t,
            Err(text) => {
                let (code, text) = text.split_once(": ").unwrap_or(("", &text));
                return fail(&e.loc, format!("{code}: {}: {text}", e.name));
            }
        };
        if let Some(pole) = t.unstable_pole() {
            self.sim.warnings.push(Diagnostic::new(
                &e.loc,
                format!("{}: unstable pole at {pole} rad/s", e.name),
            ));
        }
        let circuit = &mut self.sim.circuit;
        let built = t.build(circuit, &e.name, voltage, [&n[0], &n[1]], [&n[2], &n[3]]);
        core(e, built)
    }

    /// E (VCVS) and G (VCCS): a linear gain or a value expression.
    fn controlled_source(&mut self, e: &FlatElement) -> Result<()> {
        let voltage = e.kind == 'e';
        if e.expr_key == "laplace" {
            return self.laplace(e, voltage);
        }
        if !e.expr_key.is_empty() {
            return self.expression_source(e, voltage);
        }
        if e.nodes.len() != 4 {
            return fail(
                &e.loc,
                format!("{}: expected four nodes and a gain", e.name),
            );
        }
        let n = &e.nodes;
        let Some(first) = e.args.first() else {
            return fail(&e.loc, format!("{}: gain missing", e.name));
        };
        let gain = number(&e.loc, &e.name, first)?;
        no_extra(e, 1)?;
        let r = self
            .sim
            .circuit
            .controlled_source(voltage, [&n[0], &n[1]], [&n[2], &n[3]], gain);
        core(e, r)
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{import, problem};

    fn deck(lines: &str) -> String {
        format!("V1 a 0 1\n{lines}\n.tran 1u 1m")
    }

    fn refused(lines: &str) -> String {
        problem(&deck(lines)).1
    }

    #[test]
    fn a_resistance_that_the_temperature_takes_to_zero_is_refused() {
        // 1 - 0.1 * (37 - 27) = 0; one degree less leaves 100 ohm.
        let line = "R1 a 0 1k tc1=-0.1\n.temp";
        assert!(import(&deck(&format!("{line} 36"))).is_ok());
        assert_eq!(
            refused(&format!("{line} 37")),
            "r1: resistance 0 at 37 degC"
        );
    }

    #[test]
    fn a_mosfet_needs_bulk_on_source_and_a_positive_size() {
        let m = |line: &str| format!("R1 a 0 1k\n{line}\n.model mm nmos(kp=1m vto=1)");
        assert!(import(&deck(&m("M1 a a 0 0 mm w=2 l=1"))).is_ok());
        assert_eq!(
            refused(&m("M1 a a 0 a mm")),
            "m1: bulk must be connected to source (body effect is not modelled)"
        );
        for size in ["w=0", "l=-1"] {
            assert_eq!(
                refused(&m(&format!("M1 a a 0 0 mm {size}"))),
                "m1: w and l must be positive",
                "{size}"
            );
        }
    }

    #[test]
    fn a_bjt_has_no_substrate_node_and_no_negative_series_resistance() {
        let q = |line: &str, model: &str| format!("R1 a 0 1k\n{line}\n.model qm npn({model})");
        assert_eq!(
            refused(&q("Q1 a a 0 0 qm", "bf=100")),
            "q1: substrate node is not supported"
        );
        assert_eq!(
            refused(&q("Q1 a a 0 qm", "rb=-1")),
            "q1: model parameter 'rb' of model 'qm' must be finite and not negative"
        );
    }

    #[test]
    fn a_switch_starts_on_or_off_and_nothing_else() {
        let s = |arg: &str| format!("R1 a 0 1k\nS1 a 0 a 0 sm {arg}\n.model sm sw(vt=1)");
        for arg in ["", "on", "off"] {
            assert!(import(&deck(&s(arg))).is_ok(), "{arg}");
        }
        assert_eq!(refused(&s("open")), "s1: unexpected argument 'open'");
        assert_eq!(refused(&s("on 1")), "s1: unexpected argument '1'");
    }

    #[test]
    fn a_b_source_is_v_or_i_and_reads_no_current() {
        assert_eq!(
            refused("B1 b 0 x=1\nR1 b 0 1"),
            "b1: expected v=... or i=..."
        );
        assert_eq!(
            refused("B1 b 0 v=i(v1)\nR1 b 0 1"),
            "b1: current control i(v1) is not supported by lohuwika run"
        );
    }

    #[test]
    fn a_linear_controlled_source_takes_exactly_one_gain() {
        assert!(import(&deck("E1 b 0 a 0 2\nR1 b 0 1")).is_ok());
        assert_eq!(refused("E1 b 0 a 0\nR1 b 0 1"), "e1: gain missing");
        assert_eq!(
            refused("G1 b 0 a 0 2 3\nR1 b 0 1"),
            "g1: unexpected argument '3'"
        );
    }

    #[test]
    fn a_level_1_mosfet_with_three_nodes_is_refused() {
        // Three nodes are read for any `m`; only a VDMOS model may have them.
        assert_eq!(
            refused("R1 a 0 1k\nM1 a a 0 mm\n.model mm nmos(kp=1m vto=1)"),
            "m1: expected drain, gate, source and bulk nodes"
        );
    }
}
