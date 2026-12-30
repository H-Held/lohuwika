// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#211: oracle reader, probed circuit builder and invariant checkers.
//!
//! Oracle data (circuits, limits, formula parameters) lives in `tests/oracle/`; format in
//! `tests/oracle/README.md`. Every device terminal gets a 0 V meter, so each branch current
//! comes from the solver. Each checker returns one R9 line on failure:
//! `<INVARIANT>: <circuit>: t=<s>, node|branch=<name>, value=<x>, limit=<y>`.
#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use lohuwika_core::sim::circuit::{Circuit, Method, Settings, SimResult, Waveform, Winding};

/// `crates/lohuwika-core/tests/oracle/`.
#[must_use]
pub fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/oracle")
}

fn read_oracle(file: &str) -> String {
    let path = oracle_dir().join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Text before a `#` comment, trimmed.
fn strip(line: &str) -> &str {
    line.split('#').next().unwrap_or("").trim()
}

fn number(tok: &str, ctx: &str) -> f64 {
    tok.parse::<f64>()
        .unwrap_or_else(|_| panic!("{ctx}: not a number: {tok}"))
}

/// `tests/oracle/limits.txt`: `key = value` lines.
#[derive(Debug, Clone)]
pub struct Limits(BTreeMap<String, f64>);

impl Limits {
    /// Read `limits.txt`.
    #[must_use]
    pub fn load() -> Self {
        let mut map = BTreeMap::new();
        for line in read_oracle("limits.txt").lines() {
            let l = strip(line);
            if l.is_empty() {
                continue;
            }
            let (k, v) = l
                .split_once('=')
                .unwrap_or_else(|| panic!("limits.txt: no '=' in {l}"));
            let key = k.trim().to_owned();
            let old = map.insert(key.clone(), number(v.trim(), &key));
            assert!(old.is_none(), "limits.txt: {key} twice");
        }
        Self(map)
    }

    /// Value of `key`; panics if it is missing.
    #[must_use]
    pub fn get(&self, key: &str) -> f64 {
        *self
            .0
            .get(key)
            .unwrap_or_else(|| panic!("limits.txt: no {key}"))
    }
}

/// Source waveform of a netlist line.
#[derive(Debug, Clone, PartialEq)]
pub enum Wave {
    /// Constant.
    Dc(f64),
    /// `offset + amp * sin(2 pi freq t)`.
    Sin { offset: f64, amp: f64, freq: f64 },
    /// SPICE PULSE.
    Pulse([f64; 7]),
}

impl Wave {
    fn parse(t: &[&str], ctx: &str) -> Self {
        let n = |i: usize| number(t.get(i).copied().unwrap_or(""), ctx);
        match t.first().copied() {
            Some("dc") => Self::Dc(n(1)),
            Some("sin") => Self::Sin {
                offset: n(1),
                amp: n(2),
                freq: n(3),
            },
            Some("pulse") => Self::Pulse([n(1), n(2), n(3), n(4), n(5), n(6), n(7)]),
            _ => panic!("{ctx}: unknown waveform"),
        }
    }

    /// Engine waveform.
    #[must_use]
    pub fn waveform(&self) -> Waveform {
        match *self {
            Self::Dc(v) => Waveform {
                low: v,
                high: v,
                ..Waveform::default()
            },
            Self::Sin { offset, amp, freq } => Waveform {
                low: offset,
                high: amp,
                freq,
                sine: true,
                ..Waveform::default()
            },
            Self::Pulse([low, high, delay, rise, fall, on, period]) => Waveform {
                low,
                high,
                delay,
                rise,
                fall,
                on,
                period,
                pulse: true,
                ..Waveform::default()
            },
        }
    }

    /// Same shape, every level times `k`.
    #[must_use]
    pub fn scaled(&self, k: f64) -> Self {
        match *self {
            Self::Dc(v) => Self::Dc(v * k),
            Self::Sin { offset, amp, freq } => Self::Sin {
                offset: offset * k,
                amp: amp * k,
                freq,
            },
            Self::Pulse(mut p) => {
                p[0] *= k;
                p[1] *= k;
                Self::Pulse(p)
            }
        }
    }
}

/// One element line of an oracle netlist.
#[derive(Debug, Clone, PartialEq)]
pub enum Elem {
    /// `R name a b ohms`
    R(String, [String; 2], f64),
    /// `C name a b farads`
    C(String, [String; 2], f64),
    /// `L name a b henries`
    L(String, [String; 2], f64),
    /// `T name a1 b1 l1 a2 b2 l2 k`: coupled windings.
    T(String, [String; 4], [f64; 3]),
    /// `V name a b <wave>`
    V(String, [String; 2], Wave),
    /// `I name a b <wave>`: current from a through the source to b.
    I(String, [String; 2], Wave),
    /// `D name anode cathode is vt`
    D(String, [String; 2], [f64; 2]),
    /// `M name d g s nmos|pmos k vth lambda`
    M(String, [String; 3], bool, [f64; 3]),
    /// `S name a b cp cn ron roff threshold hysteresis on|off`
    S(String, [String; 4], [f64; 4], bool),
    /// `X name part pin=net ...`: library part (pins in the part's order).
    X(String, String, Vec<(String, String)>),
}

/// Parsed oracle netlist (`tests/oracle/circuits/*.ckt`).
#[derive(Debug, Clone)]
pub struct Net {
    /// Circuit name (file stem).
    pub name: String,
    /// Solver settings from `option` lines.
    pub settings: Settings,
    /// `ic net volts`.
    pub ics: Vec<(String, f64)>,
    /// `param key value`: formula parameters.
    pub params: BTreeMap<String, f64>,
    /// Elements in file order.
    pub elems: Vec<Elem>,
}

fn nets<const N: usize>(t: &[&str], ctx: &str) -> [String; N] {
    std::array::from_fn(|i| {
        (*t.get(2 + i)
            .unwrap_or_else(|| panic!("{ctx}: needs {N} nets")))
        .to_owned()
    })
}

fn vals<const N: usize>(t: &[&str], from: usize, ctx: &str) -> [f64; N] {
    std::array::from_fn(|i| number(t.get(from + i).copied().unwrap_or(""), ctx))
}

impl Net {
    /// Read `tests/oracle/circuits/<name>.ckt`.
    #[must_use]
    pub fn load(name: &str) -> Self {
        Self::parse(name, &read_oracle(&format!("circuits/{name}.ckt")))
    }

    /// Parse netlist text.
    #[must_use]
    pub fn parse(name: &str, text: &str) -> Self {
        let mut net = Self {
            name: name.to_owned(),
            settings: Settings::default(),
            ics: Vec::new(),
            params: BTreeMap::new(),
            elems: Vec::new(),
        };
        for (no, line) in text.lines().enumerate() {
            let l = strip(line);
            if l.is_empty() {
                continue;
            }
            let ctx = format!("{name}.ckt:{}", no + 1);
            let t: Vec<&str> = l.split_whitespace().collect();
            let id = || t.get(1).copied().unwrap_or("").to_owned();
            let e = match t[0] {
                "option" => {
                    net.option(&t, &ctx);
                    continue;
                }
                "ic" => {
                    net.ics.push((t[1].to_owned(), number(t[2], &ctx)));
                    continue;
                }
                "param" => {
                    net.params.insert(t[1].to_owned(), number(t[2], &ctx));
                    continue;
                }
                "R" => Elem::R(id(), nets(&t, &ctx), number(t[4], &ctx)),
                "C" => Elem::C(id(), nets(&t, &ctx), number(t[4], &ctx)),
                "L" => Elem::L(id(), nets(&t, &ctx), number(t[4], &ctx)),
                "T" => Elem::T(
                    id(),
                    [t[2], t[3], t[5], t[6]].map(str::to_owned),
                    [number(t[4], &ctx), number(t[7], &ctx), number(t[8], &ctx)],
                ),
                "V" => Elem::V(id(), nets(&t, &ctx), Wave::parse(&t[4..], &ctx)),
                "I" => Elem::I(id(), nets(&t, &ctx), Wave::parse(&t[4..], &ctx)),
                "D" => Elem::D(id(), nets(&t, &ctx), vals(&t, 4, &ctx)),
                "M" => Elem::M(id(), nets(&t, &ctx), t[5] == "nmos", vals(&t, 6, &ctx)),
                "S" => Elem::S(id(), nets(&t, &ctx), vals(&t, 6, &ctx), t[10] == "on"),
                "X" => Elem::X(
                    id(),
                    t[2].to_owned(),
                    t[3..]
                        .iter()
                        .map(|p| {
                            let (pin, n) = p.split_once('=').expect("pin=net");
                            (pin.to_owned(), n.to_owned())
                        })
                        .collect(),
                ),
                other => panic!("{ctx}: unknown line {other}"),
            };
            net.elems.push(e);
        }
        net
    }

    fn option(&mut self, t: &[&str], ctx: &str) {
        let s = &mut self.settings;
        let v = t.get(2).copied().unwrap_or("");
        match t.get(1).copied().unwrap_or("") {
            "method" => {
                s.method = match v {
                    "trap" => Method::Trapezoid,
                    "be" => Method::BackwardEuler,
                    _ => panic!("{ctx}: method {v}"),
                }
            }
            "stop" => s.stop = number(v, ctx),
            "max_step" => s.max_step = number(v, ctx),
            "reltol" => s.rel_tol = number(v, ctx),
            "abstol" => s.abs_tol = number(v, ctx),
            "adaptive" => s.adaptive = v == "true",
            "operating_point" => s.operating_point = v == "true",
            other => panic!("{ctx}: option {other}"),
        }
    }

    /// Formula parameter `key`.
    #[must_use]
    pub fn param(&self, key: &str) -> f64 {
        *self
            .params
            .get(key)
            .unwrap_or_else(|| panic!("{}: no param {key}", self.name))
    }

    /// Value of the R, C or L element `id`.
    #[must_use]
    pub fn value(&self, id: &str) -> f64 {
        for e in &self.elems {
            match e {
                Elem::R(n, _, v) | Elem::C(n, _, v) | Elem::L(n, _, v) if n == id => return *v,
                _ => {}
            }
        }
        panic!("{}: no element {id}", self.name)
    }

    /// Level of the DC source `id`.
    #[must_use]
    pub fn dc(&self, id: &str) -> f64 {
        for e in &self.elems {
            match e {
                Elem::V(n, _, Wave::Dc(v)) | Elem::I(n, _, Wave::Dc(v)) if n == id => return *v,
                _ => {}
            }
        }
        panic!("{}: no DC source {id}", self.name)
    }

    /// Copy with every level of source `id` times `k`.
    #[must_use]
    pub fn with_source_scaled(&self, id: &str, k: f64) -> Self {
        let mut n = self.clone();
        let mut found = false;
        for e in &mut n.elems {
            match e {
                Elem::V(name, _, w) | Elem::I(name, _, w) if name == id => {
                    *w = w.scaled(k);
                    found = true;
                }
                _ => {}
            }
        }
        assert!(found, "{}: no source {id}", self.name);
        n
    }

    /// Impedance scaling: R and L times `k`, C and current sources divided by `k`.
    #[must_use]
    pub fn impedance_scaled(&self, k: f64) -> Self {
        let mut n = self.clone();
        for e in &mut n.elems {
            match e {
                Elem::R(_, _, v) | Elem::L(_, _, v) => *v *= k,
                Elem::C(_, _, v) => *v /= k,
                Elem::I(_, _, w) => *w = w.scaled(1.0 / k),
                Elem::V(..) => {}
                _ => panic!(
                    "{}: impedance scaling only for linear R, L, C, V, I",
                    self.name
                ),
            }
        }
        n
    }

    /// Copy with another integration method and fixed step `h`.
    #[must_use]
    pub fn with_step(&self, method: Method, h: f64) -> Self {
        let mut n = self.clone();
        n.settings.method = method;
        n.settings.max_step = h;
        n.settings.adaptive = false;
        n
    }

    /// Build the circuit; every terminal of R, C, I, D, M, S and X gets a 0 V meter.
    #[must_use]
    pub fn build(&self) -> Probed {
        let parts: Vec<String> = self
            .elems
            .iter()
            .filter_map(|e| match e {
                Elem::X(id, ..) => Some(id.clone()),
                _ => None,
            })
            .collect();
        let (mut circuit, terms) = if parts.is_empty() {
            self.plain()
        } else {
            self.spice()
        };
        for (net, v) in &self.ics {
            circuit.initial_voltage(net, *v).unwrap();
            // The meter is 0 V: the device side of the net starts at the same value.
            for t in terms.iter().filter(|t| t.node == *net && t.at != *net) {
                circuit.initial_voltage(&t.at, *v).unwrap();
            }
        }
        Probed {
            name: self.name.clone(),
            circuit,
            settings: self.settings.clone(),
            terms,
            hidden_ground: !parts.is_empty(),
            parts,
            linear: self
                .elems
                .iter()
                .filter_map(|e| match e {
                    Elem::R(id, _, v) => Some((id.clone(), Linear::R(*v))),
                    Elem::C(id, _, v) => Some((id.clone(), Linear::C(*v))),
                    _ => None,
                })
                .collect(),
        }
    }

    /// Circuit without library parts, built with the engine API.
    fn plain(&self) -> (Circuit, Vec<Terminal>) {
        let mut terms = Vec::new();
        let mut c = Circuit::new();
        let mut meter = |c: &mut Circuit, dev: &str, pin: &str, outer: &str| -> String {
            let inner = format!("{dev}.{pin}");
            let probe = format!("m.{dev}.{pin}");
            c.meter(outer, &inner).unwrap();
            c.probe_last_current(&probe).unwrap();
            terms.push(Terminal {
                device: dev.to_owned(),
                pin: pin.to_owned(),
                node: outer.to_owned(),
                at: inner.clone(),
                probe,
                sign: 1.0,
            });
            inner
        };
        let mut direct = Vec::new();
        for e in &self.elems {
            match e {
                Elem::R(id, [a, b], v) => {
                    let (a, b) = (meter(&mut c, id, "a", a), meter(&mut c, id, "b", b));
                    c.resistor(&a, &b, *v).unwrap();
                }
                Elem::C(id, [a, b], v) => {
                    let (a, b) = (meter(&mut c, id, "a", a), meter(&mut c, id, "b", b));
                    c.capacitor(&a, &b, *v).unwrap();
                }
                Elem::I(id, [a, b], w) => {
                    let (a, b) = (meter(&mut c, id, "a", a), meter(&mut c, id, "b", b));
                    c.current_wave(&a, &b, w.waveform()).unwrap();
                }
                Elem::D(id, [a, k], [is, vt]) => {
                    let (a, k) = (meter(&mut c, id, "a", a), meter(&mut c, id, "k", k));
                    c.diode(&a, &k, *is, *vt).unwrap();
                }
                Elem::M(id, [d, g, s], n, [k, vth, lambda]) => {
                    let d = meter(&mut c, id, "d", d);
                    let g = meter(&mut c, id, "g", g);
                    let s = meter(&mut c, id, "s", s);
                    if *n {
                        c.nmos(&d, &g, &s, *k, *vth, *lambda).unwrap();
                    } else {
                        c.pmos(&d, &g, &s, *k, *vth, *lambda).unwrap();
                    }
                }
                Elem::S(id, [a, b, cp, cn], [ron, roff, thr, hyst], on) => {
                    let a = meter(&mut c, id, "a", a);
                    let b = meter(&mut c, id, "b", b);
                    let cp = meter(&mut c, id, "cp", cp);
                    let cn = meter(&mut c, id, "cn", cn);
                    c.voltage_switch(&a, &b, &cp, &cn, *ron, *roff, *thr, *hyst, *on)
                        .unwrap();
                }
                Elem::V(id, [a, b], w) => {
                    c.voltage(a, b, w.waveform(), id).unwrap();
                    direct.push((id.clone(), [a.clone(), b.clone()], id.clone()));
                }
                Elem::L(id, [a, b], v) => {
                    c.inductor(a, b, *v, id).unwrap();
                    direct.push((id.clone(), [a.clone(), b.clone()], id.clone()));
                }
                Elem::T(id, [a1, b1, a2, b2], [l1, l2, k]) => {
                    let (p1, p2) = (format!("{id}.1"), format!("{id}.2"));
                    let w1 = Winding {
                        a: a1,
                        b: b1,
                        henries: *l1,
                        probe: &p1,
                    };
                    let w2 = Winding {
                        a: a2,
                        b: b2,
                        henries: *l2,
                        probe: &p2,
                    };
                    c.coupled_inductors(w1, w2, *k).unwrap();
                    // One device per winding: each winding carries its own branch current.
                    direct.push((p1.clone(), [a1.clone(), b1.clone()], p1));
                    direct.push((p2.clone(), [a2.clone(), b2.clone()], p2));
                }
                Elem::X(..) => unreachable!("library parts go through spice()"),
            }
        }
        push_direct(&mut terms, direct);
        (c, terms)
    }

    /// Circuit with library parts (`X` lines): the whole netlist goes through
    /// `lohuwika-spice` (it builds the parts), each terminal of R, C and X behind a 0 V
    /// source `vm_<dev>_<pin>` from the net to the inner net `<dev>_<pin>`. Only R, C, V and
    /// X lines.
    fn spice(&self) -> (Circuit, Vec<Terminal>) {
        use lohuwika_spice::import::ImportOptions;
        use lohuwika_spice::netlist::{
            flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions,
        };
        use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};

        let mut terms = Vec::new();
        let mut deck = format!("{}\n", self.name);
        let mut meter = |deck: &mut String, dev: &str, pin: &str, node: &str| -> String {
            let at = format!("{dev}_{pin}");
            writeln!(deck, "vm_{dev}_{pin} {node} {at} 0").unwrap();
            terms.push(Terminal {
                device: dev.to_owned(),
                pin: pin.to_owned(),
                node: node.to_owned(),
                at: at.clone(),
                probe: format!("i(vm_{dev}_{pin})"),
                sign: 1.0,
            });
            at
        };
        let mut direct = Vec::new();
        for e in &self.elems {
            match e {
                Elem::R(id, [a, b], v) | Elem::C(id, [a, b], v) => {
                    let (a, b) = (meter(&mut deck, id, "a", a), meter(&mut deck, id, "b", b));
                    let kind = if matches!(e, Elem::R(..)) { 'r' } else { 'c' };
                    writeln!(deck, "{kind}{id} {a} {b} {v:e}").unwrap();
                }
                Elem::V(id, [a, b], w) => {
                    let wave = match *w {
                        Wave::Dc(v) => format!("DC {v:e}"),
                        Wave::Sin { offset, amp, freq } => {
                            format!("SIN({offset:e} {amp:e} {freq:e})")
                        }
                        Wave::Pulse(p) => format!(
                            "PULSE({})",
                            p.iter()
                                .map(|x| format!("{x:e}"))
                                .collect::<Vec<_>>()
                                .join(" ")
                        ),
                    };
                    let name = format!("v{id}");
                    writeln!(deck, "{name} {a} {b} {wave}").unwrap();
                    direct.push((id.clone(), [a.clone(), b.clone()], format!("i({name})")));
                }
                Elem::X(id, part, pins) => {
                    let nodes: Vec<String> = pins
                        .iter()
                        .map(|(p, n)| meter(&mut deck, id, p, n))
                        .collect();
                    writeln!(deck, "x{id} {} {part}", nodes.join(" ")).unwrap();
                }
                _ => panic!("{}: only R, C, V and X lines with library parts", self.name),
            }
        }
        // `.tran` only satisfies the importer; the run uses the settings of the oracle netlist.
        deck.push_str(".tran 1u 1m\n.end\n");
        let lib = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
        let library = PartLibrary::load(&[lib.to_owned()]).expect("library");
        let flat = flatten_with_parts(
            &read_spice_text(&deck, ".", "oracle.cir", &ReadOptions::default()),
            &FlattenOptions::default(),
        );
        let sim = build_simulation_with_parts(&flat, &library, &ImportOptions::default())
            .unwrap_or_else(|e| panic!("{}: {e:?}\n{deck}", self.name));
        push_direct(&mut terms, direct);
        (sim.circuit, terms)
    }
}

fn push_direct(terms: &mut Vec<Terminal>, direct: Vec<(String, [String; 2], String)>) {
    for (dev, [a, b], probe) in direct {
        for (pin, node, sign) in [("a", a, 1.0), ("b", b, -1.0)] {
            terms.push(Terminal {
                device: dev.clone(),
                pin: pin.to_owned(),
                node: node.clone(),
                at: node,
                probe: probe.clone(),
                sign,
            });
        }
    }
}

/// One device terminal: current into the device = `sign * I(probe)`, device side potential
/// at net `at`, joined to circuit net `node`.
#[derive(Debug, Clone, PartialEq)]
pub struct Terminal {
    /// Device name.
    pub device: String,
    /// Pin name.
    pub pin: String,
    /// Circuit net.
    pub node: String,
    /// Net of the device pin (inner meter net, or `node`).
    pub at: String,
    /// Probe column.
    pub probe: String,
    /// +1 or -1.
    pub sign: f64,
}

/// Element whose conductance in the matrix is known from the netlist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Linear {
    /// Ohms: conductance `1 / R`.
    R(f64),
    /// Farads: conductance `2 C / h` (trapezoid) or `C / h` (backward Euler).
    C(f64),
}

/// Built circuit with its terminal map.
pub struct Probed {
    /// Circuit name.
    pub name: String,
    /// Engine circuit (add more devices before [`Probed::run`] if a test needs them).
    pub circuit: Circuit,
    /// Settings of the netlist.
    pub settings: Settings,
    /// Every terminal of every device.
    pub terms: Vec<Terminal>,
    /// A library part references global ground inside: its ground current is not
    /// observable, so KCL at ground and per part is not checked.
    pub hidden_ground: bool,
    /// Library parts (`X` lines).
    pub parts: Vec<String>,
    /// R and C elements by device name.
    pub linear: Vec<(String, Linear)>,
}

impl Probed {
    /// Run the transient.
    #[must_use]
    pub fn run(&self) -> Trace {
        let r = self
            .circuit
            .run(&self.settings)
            .unwrap_or_else(|e| panic!("{}: run: {e}", self.name));
        Trace::new(self, r)
    }
}

/// Result of a run, with the terminal map.
#[derive(Debug, Clone)]
pub struct Trace {
    /// Circuit name.
    pub name: String,
    /// Terminals.
    pub terms: Vec<Terminal>,
    /// See [`Probed::hidden_ground`].
    pub hidden_ground: bool,
    /// See [`Probed::parts`].
    pub parts: Vec<String>,
    /// See [`Probed::linear`].
    pub linear: Vec<(String, Linear)>,
    /// Integration method of the run.
    pub method: Method,
    /// Engine result.
    pub result: SimResult,
}

impl Trace {
    fn new(p: &Probed, result: SimResult) -> Self {
        Self {
            name: p.name.clone(),
            terms: p.terms.clone(),
            hidden_ground: p.hidden_ground,
            parts: p.parts.clone(),
            linear: p.linear.clone(),
            method: p.settings.method,
            result,
        }
    }

    /// Column of node `name`.
    #[must_use]
    pub fn node(&self, name: &str) -> usize {
        self.result
            .nodes
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("{}: no node {name} in {:?}", self.name, self.result.nodes))
    }

    /// Column of probe `name`.
    #[must_use]
    pub fn probe(&self, name: &str) -> usize {
        self.result
            .currents
            .iter()
            .position(|n| n == name)
            .unwrap_or_else(|| panic!("{}: no probe {name}", self.name))
    }

    /// Times of the samples.
    #[must_use]
    pub fn times(&self) -> Vec<f64> {
        self.result.samples.iter().map(|s| s.time).collect()
    }

    /// Potential of net `net` in every sample (ground is 0).
    #[must_use]
    pub fn volts(&self, net: &str) -> Vec<f64> {
        if net == "0" {
            return vec![0.0; self.result.samples.len()];
        }
        let k = self.node(net);
        self.result.samples.iter().map(|s| s.volts[k]).collect()
    }

    /// Current of probe `name` in every sample.
    #[must_use]
    pub fn amps(&self, name: &str) -> Vec<f64> {
        let k = self.probe(name);
        self.result.samples.iter().map(|s| s.amps[k]).collect()
    }

    /// (potential column or None for ground, probe column, sign) per terminal.
    fn columns(&self) -> Vec<(Option<usize>, usize, f64)> {
        self.terms
            .iter()
            .map(|t| {
                let v = (t.at != "0").then(|| self.node(&t.at));
                (v, self.probe(&t.probe), t.sign)
            })
            .collect()
    }
}

/// Largest `G * |v|` of the whole circuit at every sample (LoHuWiKa#245): G = conductance of an
/// R or C element, v = potential of its pins against ground. h is the step that ends at the
/// sample. Diodes, transistors and switches are left out: that only makes the limit tighter.
#[must_use]
pub fn largest_gv(tr: &Trace) -> Vec<f64> {
    let per_h = match tr.method {
        Method::Trapezoid => 2.0,
        _ => 1.0,
    };
    let elems: Vec<(Linear, Vec<usize>)> = tr
        .linear
        .iter()
        .map(|(id, e)| {
            let pins = tr.terms.iter().filter(|t| t.device == *id && t.at != "0");
            (*e, pins.map(|t| tr.node(&t.at)).collect())
        })
        .collect();
    let s = &tr.result.samples;
    (0..s.len())
        .map(|k| {
            let h = if k > 0 {
                s[k].time - s[k - 1].time
            } else {
                f64::INFINITY
            };
            elems.iter().fold(0.0_f64, |m, (e, pins)| {
                let g = match *e {
                    Linear::R(ohms) => 1.0 / ohms,
                    Linear::C(farads) => per_h * farads / h,
                };
                pins.iter().fold(m, |m, &n| m.max(g * s[k].volts[n].abs()))
            })
        })
        .collect()
}

/// R9 line.
#[must_use]
pub fn line(inv: &str, circuit: &str, t: f64, at: &str, value: f64, limit: &str) -> String {
    format!("{inv}: {circuit}: t={t:e}, {at}, value={value:e}, limit={limit}")
}

/// `Err` with the R9 line when `|value| > limit` or `value` is not finite.
fn within(
    inv: &str,
    circuit: &str,
    t: f64,
    at: &str,
    value: f64,
    limit: f64,
) -> Result<(), String> {
    if value.abs() > limit || !value.is_finite() {
        return Err(line(inv, circuit, t, at, value, &format!("{limit:e}")));
    }
    Ok(())
}

/// Worst `|sum| / limit` of a check and its R9 line (NaN counts as infinite).
#[derive(Debug, Clone, PartialEq)]
pub struct Worst {
    /// `|sum| / limit`; the check passes when it is at most 1.
    pub ratio: f64,
    /// R9 line of that point.
    pub line: String,
}

impl Worst {
    fn none() -> Self {
        Self {
            ratio: 0.0,
            line: String::new(),
        }
    }

    fn see(&mut self, value: f64, limit: f64, line: impl FnOnce() -> String) {
        let ratio = if value.is_finite() {
            value.abs() / limit
        } else {
            f64::INFINITY
        };
        if ratio > self.ratio || self.line.is_empty() {
            self.ratio = ratio;
            self.line = line();
        }
    }

    fn check(self) -> Result<(), String> {
        if self.ratio <= 1.0 {
            Ok(())
        } else {
            Err(self.line)
        }
    }
}

/// R1 worst point: `|sum v_k i_k|` against `rel * sum |v_k i_k| + abs` at every sample.
/// Branch k is one device terminal: v_k its potential against ground, i_k the current into
/// the device there. With node potentials this is Tellegen's theorem for any network.
#[must_use]
pub fn tellegen_worst(tr: &Trace, rel: f64, abs: f64) -> Worst {
    let cols = tr.columns();
    let mut w = Worst::none();
    for s in &tr.result.samples {
        let (mut sum, mut mag) = (0.0_f64, 0.0_f64);
        for &(v, i, sign) in &cols {
            let p = v.map_or(0.0, |v| s.volts[v]) * sign * s.amps[i];
            sum += p;
            mag += p.abs();
        }
        let limit = rel * mag + abs;
        w.see(sum, limit, || {
            line(
                "TELLEGEN",
                &tr.name,
                s.time,
                &format!("branch=all {}", cols.len()),
                sum,
                &format!("{limit:e}"),
            )
        });
    }
    w
}

/// R1: [`tellegen_worst`] within its limit.
///
/// # Errors
/// Worst violating sample as R9 line `TELLEGEN: ...`.
pub fn tellegen(tr: &Trace, rel: f64, abs: f64) -> Result<(), String> {
    tellegen_worst(tr, rel, abs).check()
}

/// R2 worst point: `|sum i|` against `rel * sum |i| + abs + rounding * eps * Gv` at every circuit
/// net (ground only without a hidden ground) and over the terminals of every device (the
/// device as a cut set; not for library parts with a hidden ground). `Gv`: [`largest_gv`].
#[must_use]
pub fn kcl_worst(tr: &Trace, rel: f64, abs: f64, rounding: f64) -> Worst {
    let cols = tr.columns();
    let mut groups: Vec<(String, Vec<usize>)> = Vec::new();
    let mut add = |key: String, k: usize| match groups.iter_mut().find(|(n, _)| *n == key) {
        Some((_, v)) => v.push(k),
        None => groups.push((key, vec![k])),
    };
    for (k, t) in tr.terms.iter().enumerate() {
        if t.node != "0" || !tr.hidden_ground {
            add(format!("node={}", t.node), k);
        }
        if !tr.parts.contains(&t.device) {
            add(format!("node={}(device)", t.device), k);
        }
    }
    let mut w = Worst::none();
    for (s, gv) in tr.result.samples.iter().zip(largest_gv(tr)) {
        for (name, ks) in &groups {
            let (mut sum, mut mag) = (0.0_f64, 0.0_f64);
            for &k in ks {
                let (_, i, sign) = cols[k];
                sum += sign * s.amps[i];
                mag += s.amps[i].abs();
            }
            let limit = rel * mag + abs + rounding * f64::EPSILON * gv;
            w.see(sum, limit, || {
                line("KCL", &tr.name, s.time, name, sum, &format!("{limit:e}"))
            });
        }
    }
    w
}

/// R2: [`kcl_worst`] within its limit.
///
/// # Errors
/// Worst violation as R9 line `KCL: ...`.
pub fn kcl(tr: &Trace, rel: f64, abs: f64, rounding: f64) -> Result<(), String> {
    kcl_worst(tr, rel, abs, rounding).check()
}

/// R3 trapezoid: `|E_n - e_ref| <= rel * e_ref` for every sample from `from` on.
///
/// # Errors
/// First violation as R9 line `ENERGY: ...`.
pub fn energy_kept(
    circuit: &str,
    t: &[f64],
    e: &[f64],
    e_ref: f64,
    from: usize,
    rel: f64,
) -> Result<(), String> {
    for k in from..e.len() {
        let drift = (e[k] - e_ref) / e_ref;
        within("ENERGY", circuit, t[k], "node=E", drift, rel)?;
    }
    Ok(())
}

/// R3 backward Euler: `E_n < E_(n-1)` for every sample.
///
/// # Errors
/// First violation as R9 line `ENERGY: ...` (value: `E_n - E_(n-1)`, limit `<0`).
pub fn energy_decreasing(circuit: &str, t: &[f64], e: &[f64]) -> Result<(), String> {
    for k in 1..e.len() {
        let d = e[k] - e[k - 1];
        if d >= 0.0 || !d.is_finite() {
            return Err(line("ENERGY", circuit, t[k], "node=E", d, "<0"));
        }
    }
    Ok(())
}

fn same_grid(inv: &str, circuit: &str, a: &Trace, b: &Trace) -> Result<(), String> {
    let (ta, tb) = (a.times(), b.times());
    if ta.len() != tb.len() {
        return Err(line(
            inv,
            circuit,
            0.0,
            "node=grid",
            tb.len() as f64,
            &format!("{} samples", ta.len()),
        ));
    }
    for (x, y) in ta.iter().zip(&tb) {
        if x != y {
            return Err(line(inv, circuit, *x, "node=grid", *y, &format!("{x:e}")));
        }
    }
    Ok(())
}

/// Columns compared by R4 and R5: every net and every probe.
fn signals(tr: &Trace) -> Vec<(String, bool, usize)> {
    let mut v: Vec<(String, bool, usize)> = tr
        .result
        .nodes
        .iter()
        .enumerate()
        .skip(1)
        .map(|(k, n)| (format!("node={n}"), true, k))
        .collect();
    v.extend(
        tr.result
            .currents
            .iter()
            .enumerate()
            .map(|(k, n)| (format!("branch={n}"), false, k)),
    );
    v
}

fn value(s: &lohuwika_core::sim::circuit::Sample, volts: bool, k: usize) -> f64 {
    if volts {
        s.volts[k]
    } else {
        s.amps[k]
    }
}

/// R4: `|x_both - (x_a + x_b)| <= rel * (|x_a| + |x_b|)` for every net and probe, every
/// sample. Needs the same time grid in all three runs.
///
/// # Errors
/// First violation as R9 line `SUPERPOSITION: ...`.
pub fn superposition(both: &Trace, a: &Trace, b: &Trace, rel: f64) -> Result<(), String> {
    let name = &both.name;
    same_grid("SUPERPOSITION", name, both, a)?;
    same_grid("SUPERPOSITION", name, both, b)?;
    let sig = signals(both);
    for ((s, sa), sb) in both
        .result
        .samples
        .iter()
        .zip(&a.result.samples)
        .zip(&b.result.samples)
    {
        for (label, volts, k) in &sig {
            let (x, xa, xb) = (
                value(s, *volts, *k),
                value(sa, *volts, *k),
                value(sb, *volts, *k),
            );
            let d = x - (xa + xb);
            let limit = rel * (xa.abs() + xb.abs());
            within("SUPERPOSITION", name, s.time, label, d, limit)?;
        }
    }
    Ok(())
}

/// R5: scaled run: nets equal, currents times `k` equal to the base run,
/// `|x_k - x| <= rel * |x|`.
///
/// # Errors
/// First violation as R9 line `SCALING: ...`.
pub fn scaling(base: &Trace, scaled: &Trace, k: f64, rel: f64) -> Result<(), String> {
    let name = format!("{} k={k:e}", base.name);
    same_grid("SCALING", &name, base, scaled)?;
    let sig = signals(base);
    for (s, sk) in base.result.samples.iter().zip(&scaled.result.samples) {
        for (label, volts, col) in &sig {
            let x = value(s, *volts, *col);
            let xk = value(sk, *volts, *col) * if *volts { 1.0 } else { k };
            let d = xk - x;
            let limit = rel * x.abs();
            within("SCALING", &name, s.time, label, d, limit)?;
        }
    }
    Ok(())
}

/// Largest `|x - exact(t)|` over the samples, with its time.
#[must_use]
pub fn max_error(t: &[f64], x: &[f64], exact: impl Fn(f64) -> f64) -> (f64, f64) {
    let mut worst = (0.0, 0.0);
    for (&ti, &xi) in t.iter().zip(x) {
        let e = (xi - exact(ti)).abs();
        if e > worst.0 || e.is_nan() {
            worst = (e, ti);
        }
    }
    worst
}

/// R6: errors `(e, t of e)` at steps h, h/2, h/4, ...: every `log2(e_h / e_h/2)` within
/// `tol` of `order`.
///
/// # Errors
/// First violation as R9 line `ORDER: ...` (t of the finer run's largest error).
pub fn order(
    circuit: &str,
    node: &str,
    errors: &[(f64, f64)],
    order: f64,
    tol: f64,
) -> Result<(), String> {
    for w in errors.windows(2) {
        let observed = lohuwika_math::ln(w[0].0 / w[1].0) / std::f64::consts::LN_2;
        if (observed - order).abs() > tol || !observed.is_finite() {
            return Err(line(
                "ORDER",
                circuit,
                w[1].1,
                &format!("node={node}"),
                observed,
                &format!("{order}+-{tol}"),
            ));
        }
    }
    Ok(())
}

/// R7: `|v - v_exact| <= bound` at every sample.
///
/// # Errors
/// First violation as R9 line `MMS: ...`.
pub fn mms(
    circuit: &str,
    node: &str,
    t: &[f64],
    v: &[f64],
    exact: impl Fn(f64) -> f64,
    bound: f64,
) -> Result<(), String> {
    for (&ti, &vi) in t.iter().zip(v) {
        let d = vi - exact(ti);
        within("MMS", circuit, ti, &format!("node={node}"), d, bound)?;
    }
    Ok(())
}

/// R9 shape of a checker error: one line, invariant prefix and all fields.
pub fn assert_r9(err: &str, inv: &str) {
    assert!(!err.contains('\n'), "not one line: {err}");
    assert!(err.starts_with(&format!("{inv}: ")), "prefix {inv}: {err}");
    for f in [": t=", ", value=", ", limit="] {
        assert!(err.contains(f), "no {f} in {err}");
    }
    assert!(
        err.contains(", node=") || err.contains(", branch="),
        "no node= or branch= in {err}"
    );
}
