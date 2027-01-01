// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Directives `.meas tran`, `.check` (LoHuWiKa#054) and `.fft` (LoHuWiKa#060): syntax, windows, names (E1002 to E1004),
//! then the signal lookup after the elements (E1000).

use std::collections::HashMap;

use super::diagnostic::{fail, Result};
use super::Importer;
use crate::expr::{parse_expression, parse_spice_number, ControlKind};
use crate::measure::{
    Check, Dir, Edge, Fft, Figure, Formula, Measure, Probe, Setup, Shape, Sig, Signal, Spec, Stat,
    POINTS,
};
use crate::netlist::{Directive, SourceLoc};
use crate::pins::{pin_signal, PinError};

/// A resistor by name: nets and resistance, for `i(<resistor>)`.
pub(crate) type Resistors = HashMap<String, (String, String, f64)>;

/// Tokens of one `.meas` line with a cursor; errors are E1002 with the line number.
pub(super) struct Cursor<'a> {
    t: &'a [String],
    k: usize,
    name: String,
    what: &'static str,
    loc: &'a SourceLoc,
}

impl<'a> Cursor<'a> {
    /// At the word after `.meas`.
    pub(super) fn meas(d: &'a Directive) -> Self {
        Self {
            t: &d.tokens,
            k: 1,
            name: d.tokens.get(2).cloned().unwrap_or_else(|| "?".to_owned()),
            what: ".meas",
            loc: &d.loc,
        }
    }

    pub(super) fn err<T>(&self, reason: impl AsRef<str>) -> Result<T> {
        fail(
            self.loc,
            format!(
                "E1002: {} {}: {} (line {})",
                self.what,
                self.name,
                reason.as_ref(),
                self.loc.line
            ),
        )
    }

    /// The word after the next one.
    pub(super) fn second(&self) -> Option<&str> {
        self.t.get(self.k + 1).map(String::as_str)
    }

    pub(super) fn peek(&self) -> Option<&str> {
        self.t.get(self.k).map(String::as_str)
    }

    pub(super) fn next(&mut self) -> Option<&str> {
        let t = self.t.get(self.k).map(String::as_str);
        self.k += 1;
        t
    }

    /// `v(<net>)`, `v(<a>,<b>)` or `i(<element>)`.
    pub(super) fn signal(&mut self) -> Result<Sig> {
        let kind = self.next().map(str::to_owned);
        let volts = match kind.as_deref() {
            Some("v") => true,
            Some("i") => false,
            Some(other) => return self.err(format!("expected v(...) or i(...), got '{other}'")),
            None => return self.err("signal missing"),
        };
        if self.next() != Some("(") {
            return self.err("expected v(<net>), v(<a>,<b>) or i(<element>)");
        }
        let mut nets = Vec::new();
        while let Some(tok) = self.next() {
            if tok == ")" {
                break;
            }
            if tok == "(" || tok == "=" {
                return self.err("expected v(<net>), v(<a>,<b>) or i(<element>)");
            }
            nets.push(tok.to_owned());
        }
        if self.t.get(self.k - 1).map(String::as_str) != Some(")")
            || nets.is_empty()
            || nets.len() > if volts { 2 } else { 1 }
        {
            return self.err("expected v(<net>), v(<a>,<b>) or i(<element>)");
        }
        let c = if volts { 'v' } else { 'i' };
        Ok(Sig {
            text: format!("{c}({})", nets.join(",")),
            volts,
            nets,
            probe: Probe::Unresolved,
        })
    }

    /// A signal with its unit, or an expression `{...}` of signals (LoHuWiKa#220; the netlist
    /// has checked its syntax and replaced its parameters).
    fn signal_or_formula(&mut self) -> Result<(Sig, &'static str)> {
        let Some(text) = self.peek().filter(|t| t.starts_with('{')) else {
            let sig = self.signal()?;
            let unit = unit_of(&sig);
            return Ok((sig, unit));
        };
        let text = text.to_owned();
        self.k += 1;
        let formula = parse_expression(&text)
            .map_err(|e| e.message().to_owned())
            .and_then(|e| Formula::new(&e));
        match formula {
            Ok(f) => {
                let unit = f.unit();
                let sig = Sig {
                    text,
                    volts: false,
                    nets: Vec::new(),
                    probe: Probe::Formula(Box::new(f)),
                };
                Ok((sig, unit))
            }
            Err(why) => self.err(why),
        }
    }

    /// The next `key = value`; `None`: another token or the end.
    fn pair(&mut self) -> Result<Option<(String, f64)>> {
        if self.k + 1 >= self.t.len() || self.t[self.k + 1] != "=" {
            return Ok(None);
        }
        let key = self.t[self.k].clone();
        let Some(raw) = self.t.get(self.k + 2) else {
            return self.err(format!("{key}= needs a value"));
        };
        let Some(v) = parse_spice_number(raw).filter(|v| v.is_finite()) else {
            return self.err(format!("{key}: invalid number '{raw}'"));
        };
        self.k += 3;
        Ok(Some((key, v)))
    }

    /// `key = value` pairs until a token that is not followed by `=`.
    pub(super) fn pairs(&mut self) -> Result<Vec<(String, f64)>> {
        let mut out = Vec::new();
        while let Some((key, v)) = self.pair()? {
            self.keep(&mut out, key, v)?;
        }
        Ok(out)
    }

    /// Add a pair; no key twice.
    fn keep(&self, out: &mut Vec<(String, f64)>, key: String, v: f64) -> Result<()> {
        if out.iter().any(|(k, _)| *k == key) {
            return self.err(format!("{key}= given twice"));
        }
        out.push((key, v));
        Ok(())
    }

    /// Window `from` to `to` of `pairs` inside `range`, by default all of it.
    pub(super) fn window(&self, pairs: &[(String, f64)], range: (f64, f64)) -> Result<(f64, f64)> {
        let from = get(pairs, "from").unwrap_or(range.0);
        let to = get(pairs, "to").unwrap_or(range.1);
        if from >= to || from < range.0 || to > range.1 {
            return self.err("empty window");
        }
        Ok((from, to))
    }

    /// `[from=<t>] [to=<t>] [n=<points>] [window=<name>] [fund=<f>]` (LoHuWiKa#060).
    fn spectrum(&mut self, range: (f64, f64)) -> Result<Setup> {
        let mut shape = None;
        let mut p = Vec::new();
        while self.peek().is_some() {
            if self.peek() == Some("window") && self.t.get(self.k + 1).is_some_and(|t| t == "=") {
                self.k += 2;
                let name = self.next().unwrap_or("nothing").to_owned();
                let Some(s) = Shape::parse(&name) else {
                    return self.err(format!(
                        "window= needs rect, hann or blackman, got '{name}'"
                    ));
                };
                if shape.replace(s).is_some() {
                    return self.err("window= given twice");
                }
                continue;
            }
            match self.pair()? {
                Some((key, v)) => self.keep(&mut p, key, v)?,
                None => break,
            }
        }
        self.end()?;
        self.only(&p, &["from", "to", "n", "window", "fund"])?;
        let (from, to) = self.window(&p, range)?;
        let points = match get(&p, "n") {
            None => None,
            // Compared as numbers first: every value left is a whole number up to 2^20.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            Some(n) if n.fract() == 0.0 && n >= 1.0 && n <= *POINTS.end() as f64 => {
                Some(n as usize)
            }
            Some(_) => Some(0),
        };
        if points.is_some_and(|n| !POINTS.contains(&n) || !n.is_power_of_two()) {
            return self.err("n= needs a power of 2 from 64 to 1048576");
        }
        let fund = get(&p, "fund");
        if fund.is_some_and(|f| f <= 0.0) {
            return self.err("fund= needs a frequency above 0");
        }
        Ok(Setup {
            from,
            to,
            points,
            shape: shape.unwrap_or(Shape::Hann),
            fund,
        })
    }

    pub(super) fn end(&self) -> Result<()> {
        match self.peek() {
            None => Ok(()),
            Some(t) => self.err(format!("unexpected '{t}'")),
        }
    }

    /// Only the keys in `allowed` may appear.
    pub(super) fn only(&self, pairs: &[(String, f64)], allowed: &[&str]) -> Result<()> {
        match pairs.iter().find(|(k, _)| !allowed.contains(&k.as_str())) {
            Some((k, _)) => self.err(format!(
                "unexpected '{k}=' (allowed: {})",
                allowed.join("=, ") + "="
            )),
            None => Ok(()),
        }
    }

    /// `<signal> val=<v> rise|fall|cross=<n>`.
    fn edge(&mut self, what: &str) -> Result<Edge> {
        let sig = self.signal()?;
        let p = self.pairs()?;
        self.only(&p, &["val", "rise", "fall", "cross"])?;
        let val = get(&p, "val");
        let dirs: Vec<&(String, f64)> = p.iter().filter(|(k, _)| k != "val").collect();
        let (Some(val), [(dir, n)]) = (val, dirs.as_slice()) else {
            return self.err(format!(
                "{what} needs val=<v> and one of rise=, fall=, cross=<n>"
            ));
        };
        if *n < 1.0 || n.fract() != 0.0 || *n > 1e9 {
            return self.err(format!("{dir}= needs a whole number from 1"));
        }
        let dir = match dir.as_str() {
            "rise" => Dir::Rise,
            "fall" => Dir::Fall,
            _ => Dir::Cross,
        };
        // Checked above: a whole number from 1 to 1e9.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let n = *n as usize;
        Ok(Edge { sig, val, dir, n })
    }
}

/// Unit of a signal's values: `V` or `A`.
fn unit_of(sig: &Sig) -> &'static str {
    if sig.volts {
        "V"
    } else {
        "A"
    }
}

/// Look up a key of `pairs`.
pub(super) fn get(pairs: &[(String, f64)], key: &str) -> Option<f64> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
}

impl super::Simulation {
    /// Where `sig` is in the result; `None`: unknown net or element.
    pub(super) fn probe(&self, sig: &Sig) -> Option<Probe> {
        let circuit = &self.circuit;
        let node = |net: &str| -> Option<usize> {
            // A net shorted inside a library part is another name of a node (LoHuWiKa#010).
            let net = circuit.canonical(net);
            if net == "0" || net.eq_ignore_ascii_case("gnd") {
                return Some(0);
            }
            circuit.node_names().iter().position(|n| n == net)
        };
        if sig.volts {
            let a = node(&sig.nets[0]);
            let b = sig.nets.get(1).map_or(Some(0), |n| node(n));
            return a.zip(b).map(|(a, b)| Probe::Diff(a, b));
        }
        let el = &sig.nets[0];
        let col = format!("i({el})");
        let currents = circuit.current_names();
        if let Some(k) = currents.iter().position(|c| c.eq_ignore_ascii_case(&col)) {
            return Some(Probe::Column(k));
        }
        let (a, b, ohms) = self.resistors.get(el)?;
        Some(Probe::Resistor(node(a)?, node(b)?, *ohms))
    }

    /// Make the current `i(<instance>.<pin>)` into a pin a result column (LoHuWiKa#219); other
    /// signals and columns that exist change nothing. Call it before the run. The equations
    /// stay as they are: all other columns keep their bits.
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    ///
    /// let deck = read_spice_text(
    ///     "t\n.subckt two p n\nR1 p n 1k\nR2 p n 1k\n.ends\nV1 a 0 DC 2\nX1 a 0 two\n.tran 1u 1m\n",
    ///     ".",
    ///     "m.cir",
    ///     &ReadOptions::default(),
    /// );
    /// let mut sim =
    ///     build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
    ///         .expect("valid netlist");
    /// sim.add_pin_current("i(x1.p)").expect("pin of X1");
    /// assert_eq!(sim.circuit.current_names(), ["i(v1)", "i(x1.p)"]);
    /// let e = sim.add_pin_current("i(x1.q)").unwrap_err();
    /// assert_eq!(e.to_string(), "E0521: instance x1 has no pin q");
    /// ```
    ///
    /// # Errors
    /// No such instance (E0520) or pin (E0521), or a pin without a defined current (E0522).
    pub fn add_pin_current(&mut self, signal: &str) -> std::result::Result<(), PinError> {
        let text: String = signal.to_ascii_lowercase().split_whitespace().collect();
        let Some(name) = pin_signal(&text) else {
            return Ok(());
        };
        let currents = self.circuit.current_names();
        if currents.iter().any(|c| c.eq_ignore_ascii_case(&text)) {
            return Ok(());
        }
        let terminals = self.pins.terminals(name)?;
        self.circuit
            .probe_terminals(&text, &terminals)
            .map_err(|e| PinError {
                code: "E0521",
                message: e.message().to_owned(),
            })
    }

    /// Names of the pin currents that are result columns, see
    /// [`add_pin_current`](Self::add_pin_current).
    #[must_use]
    pub fn pin_columns(&self) -> Vec<String> {
        self.circuit.terminal_probes().map(str::to_owned).collect()
    }

    /// The signal `v(<net>)`, `v(<a>,<b>)` or `i(<element>)`, also the current of a resistor and
    /// the columns of library parts; `None`: no such signal (LoHuWiKa#071).
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    ///
    /// let deck = read_spice_text(
    ///     "t\nV1 a 0 DC 2\nR1 a 0 1k\n.tran 1u 1m\n.end\n",
    ///     ".",
    ///     "m.cir",
    ///     &ReadOptions::default(),
    /// );
    /// let sim = build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
    ///     .expect("valid netlist");
    /// let i = sim.signal("i(R1)").expect("resistor");
    /// // Row: time, v(a), i(v1).
    /// assert_eq!((i.unit(), i.value(&[0.0, 2.0, -0.002])), ("A", 0.002));
    /// assert!(sim.signal("v(nope)").is_none());
    /// ```
    #[must_use]
    pub fn signal(&self, name: &str) -> Option<Signal> {
        let text: String = name.to_ascii_lowercase().split_whitespace().collect();
        let (kind, rest) = text.split_once('(')?;
        let nets: Vec<String> = rest
            .strip_suffix(')')?
            .split(',')
            .map(str::to_owned)
            .collect();
        let volts = kind == "v";
        let most = if volts { 2 } else { 1 };
        if !(volts || kind == "i") || nets.len() > most || nets.iter().any(String::is_empty) {
            return None;
        }
        let nodes = self.circuit.node_names().len();
        let mut sig = Sig {
            text,
            volts,
            nets,
            probe: Probe::Unresolved,
        };
        sig.probe = self.probe(&sig).or_else(|| {
            // A column that only the view of the library parts has.
            let (names, from) = self.shown_columns();
            let same = |n: &String| n.eq_ignore_ascii_case(&sig.nets[0]);
            let k = if volts {
                names.nodes.iter().skip(1).position(same)? + 1
            } else {
                let same = |n: &String| n.eq_ignore_ascii_case(&sig.text);
                names.nodes.len() + names.currents.iter().position(same)?
            };
            let k = *from.get(k)?;
            (sig.nets.len() == 1).then(|| {
                if k < nodes {
                    Probe::Diff(k, 0)
                } else {
                    Probe::Column(k - nodes)
                }
            })
        })?;
        Some(Signal { sig, nodes })
    }
}

impl Importer<'_> {
    /// Parse every `.meas` and `.check` (after `.tran`, which gives the default window).
    pub(super) fn measurements(&mut self, lines: &[&Directive]) -> Result<()> {
        let sweep = self.sweep_range();
        let nested = self.sim.dc.as_ref().is_some_and(|s| s.axes.len() > 1);
        let mut measures: Vec<Measure> = Vec::new();
        for d in lines.iter().filter(|d| d.name != ".check") {
            let m = match sweep {
                _ if self.sim.ac.is_some() => self.parse_meas_ac(d)?,
                Some(axis) => parse_meas_dc(d, axis, nested)?,
                None => parse_meas(d, self.tran.start, self.tran.stop)?,
            };
            if let Some(first) = measures.iter().find(|o| o.name == m.name) {
                return fail(
                    &d.loc,
                    format!(
                        "E1003: .meas '{}' defined twice (lines {}, {})",
                        m.name, first.line, m.line
                    ),
                );
            }
            measures.push(m);
        }
        let mut checked: HashMap<String, usize> = HashMap::new();
        for d in lines.iter().filter(|d| d.name == ".check") {
            let mut c = Cursor {
                t: &d.tokens,
                k: 1,
                name: d.tokens.get(1).cloned().unwrap_or_else(|| "?".to_owned()),
                what: ".check",
                loc: &d.loc,
            };
            if c.peek().map_or(true, |t| t == "=") {
                return c.err("expected .check <name> [min=<v>] [max=<v>]");
            }
            c.k = 2;
            let p = c.pairs()?;
            c.only(&p, &["min", "max"])?;
            c.end()?;
            let check = Check {
                min: get(&p, "min"),
                max: get(&p, "max"),
            };
            match (check.min, check.max) {
                (None, None) => return c.err("needs min=<v> or max=<v>"),
                (Some(lo), Some(hi)) if lo > hi => return c.err("min above max"),
                _ => {}
            }
            if let Some(first) = checked.insert(c.name.clone(), d.loc.line) {
                return c.err(format!("checked twice (lines {first}, {})", d.loc.line));
            }
            let Some(m) = measures.iter_mut().find(|m| m.name == c.name) else {
                return fail(&d.loc, format!("E1004: .check '{}': no such .meas", c.name));
            };
            m.check = Some(check);
        }
        self.sim.measures = measures;
        Ok(())
    }

    /// Parse every `.fft` line (LoHuWiKa#060).
    pub(super) fn ffts(&mut self, lines: &[&Directive]) -> Result<()> {
        for d in lines {
            let mut c = Cursor {
                t: &d.tokens,
                k: 1,
                name: "?".to_owned(),
                what: ".fft",
                loc: &d.loc,
            };
            let sig = c.signal()?;
            c.name.clone_from(&sig.text);
            let setup = c.spectrum((self.tran.start, self.tran.stop))?;
            self.sim.ffts.push(Fft {
                sig,
                setup,
                loc: d.loc.clone(),
            });
        }
        Ok(())
    }

    /// Pin currents named by `.save`, `.probe`, `.meas` and `.fft` as result columns.
    pub(super) fn pin_currents(&mut self) -> Result<()> {
        let mut wanted = std::mem::take(&mut self.probes);
        wanted.extend(self.sim.save.iter().cloned());
        if let Some(ac) = &self.sim.ac {
            let lines = ac.signals.iter().zip(&self.sim.measures);
            wanted.extend(lines.map(|(s, m)| (s.of.text.clone(), m.loc.clone())));
        }
        for m in &mut self.sim.measures {
            let texts = m.spec.signals_mut().into_iter().map(|s| s.text.clone());
            wanted.extend(texts.map(|text| (text, m.loc.clone())));
        }
        wanted.extend(
            self.sim
                .ffts
                .iter()
                .map(|f| (f.sig.text.clone(), f.loc.clone())),
        );
        for (signal, loc) in wanted {
            if let Err(e) = self.sim.add_pin_current(&signal) {
                return fail(&loc, e.to_string());
            }
        }
        Ok(())
    }

    /// [`Circuit::keep_net`](lohuwika_core::sim::circuit::Circuit::keep_net) for the nets of all
    /// signals that `.save`, `.meas`, `.check`, `.fft` or a limit of a library part names.
    pub(super) fn keep_signals(&mut self) {
        let sim = &mut self.sim;
        let saved = sim.save.iter().filter_map(|(text, _)| sim.signal(text));
        let mut probes: Vec<Probe> = saved.map(|s| s.sig.probe).collect();
        for m in &mut sim.measures {
            probes.extend(m.spec.signals_mut().into_iter().map(|s| s.probe.clone()));
        }
        probes.extend(sim.ffts.iter().map(|f| f.sig.probe.clone()));
        let names = sim.circuit.node_names();
        let mut nets = Vec::new();
        for p in &probes {
            if let Probe::Diff(a, b) | Probe::Resistor(a, b, _) = p {
                nets.extend([names[*a].clone(), names[*b].clone()]);
            }
        }
        for tape in (sim.limits.iter()).flat_map(|l| [Some(&l.value), l.when.as_ref()]) {
            let controls = tape.iter().flat_map(|t| &t.controls);
            let nodes = controls.filter(|c| c.kind == ControlKind::Node);
            nets.extend(nodes.map(|c| c.name.clone()));
        }
        for net in nets {
            sim.circuit.keep_net(&net);
        }
    }

    /// Find every signal of the measurements and of `.fft` in the circuit (E1000 when unknown).
    pub(super) fn resolve_measurements(&mut self) -> Result<()> {
        if self.sim.ac.is_some() {
            return self.resolve_ac();
        }
        let mut measures = std::mem::take(&mut self.sim.measures);
        let mut ffts = std::mem::take(&mut self.sim.ffts);
        let sim = &self.sim;
        let probe = |sig: &Sig| sim.probe(sig);
        for m in &mut measures {
            for sig in m.spec.signals_mut() {
                let Some(found) = probe(sig) else {
                    return fail(
                        &m.loc,
                        format!("E1000: .meas {}: unknown signal '{}'", m.name, sig.text),
                    );
                };
                sig.probe = found;
            }
        }
        for f in &mut ffts {
            let Some(found) = probe(&f.sig) else {
                let text = format!("E1000: .fft: unknown signal '{}'", f.sig.text);
                return fail(&f.loc, text);
            };
            f.sig.probe = found;
        }
        self.sim.ffts = ffts;
        self.sim.measures = measures;
        Ok(())
    }
}

/// One `.meas dc` line; windows are values of the swept quantity `(lowest, highest, unit)`.
fn parse_meas_dc(d: &Directive, axis: (f64, f64, &str), nested: bool) -> Result<Measure> {
    let mut c = Cursor::meas(d);
    match c.next().map(str::to_owned).as_deref() {
        Some("dc") => {}
        Some(other) if c.peek().is_some() => {
            return c.err(format!("only '.meas dc' works with .dc, got '{other}'"))
        }
        _ => return c.err("expected .meas dc <name> <function> ..."),
    }
    if nested {
        return c.err("needs a .dc with one source");
    }
    let Some(name) = c.next().map(str::to_owned) else {
        return c.err("name missing");
    };
    let range = (axis.0, axis.1);
    let func = c.next().map(str::to_owned);
    let stat = match func.as_deref() {
        Some("max") => Some(Stat::Max),
        Some("min") => Some(Stat::Min),
        Some("avg") => Some(Stat::Avg),
        Some("rms") => Some(Stat::Rms),
        Some("pp") => Some(Stat::Pp),
        _ => None,
    };
    let (spec, unit) = match (func.as_deref(), stat) {
        (_, Some(f)) => {
            let (sig, unit) = c.signal_or_formula()?;
            let p = c.pairs()?;
            c.only(&p, &["from", "to"])?;
            let (from, to) = c.window(&p, range)?;
            (Spec::Stat { f, sig, from, to }, unit)
        }
        (Some("find"), _) => {
            let (sig, unit) = c.signal_or_formula()?;
            let p = c.pairs()?;
            c.only(&p, &["at"])?;
            let Some(at) = get(&p, "at") else {
                return c.err("find needs at=<value>");
            };
            if at < range.0 || at > range.1 {
                return c.err("empty window");
            }
            (Spec::Find { sig, at }, unit)
        }
        (Some("when"), _) => {
            let edge = c.edge("when")?;
            let (from, to) = range;
            (Spec::When { edge, from, to }, axis.2)
        }
        (Some(other), _) => {
            return c.err(format!(
                "unknown function '{other}' for .meas dc (max, min, avg, rms, pp, find, when)"
            ))
        }
        (None, _) => return c.err("function missing"),
    };
    let unit = unit.to_owned();
    c.end()?;
    Ok(Measure {
        name,
        unit,
        line: d.loc.line,
        check: None,
        spec,
        loc: d.loc.clone(),
    })
}

/// One `.meas` line. Windows must lie inside `[start, stop]` of `.tran`.
fn parse_meas(d: &Directive, start: f64, stop: f64) -> Result<Measure> {
    let mut c = Cursor::meas(d);
    let analysis = c.next().map(str::to_owned);
    match analysis.as_deref() {
        Some("tran") => {}
        Some(other) if c.peek().is_some() => {
            return c.err(format!("only '.meas tran' is supported, got '{other}'"))
        }
        _ => return c.err("expected .meas tran <name> <function> ..."),
    }
    let Some(name) = c.next().map(str::to_owned) else {
        return c.err("name missing");
    };
    let func = c.next().map(str::to_owned);
    let range = (start, stop);
    let (spec, unit) = match func.as_deref() {
        Some(f @ ("max" | "min" | "avg" | "rms" | "pp" | "integ" | "i_peak")) => {
            let f = match f {
                "max" => Stat::Max,
                "min" => Stat::Min,
                "avg" => Stat::Avg,
                "rms" => Stat::Rms,
                "pp" => Stat::Pp,
                "i_peak" => Stat::Peak,
                _ => Stat::Integ,
            };
            let (sig, unit) = if f == Stat::Peak {
                (c.signal()?, "A")
            } else {
                c.signal_or_formula()?
            };
            if f == Stat::Peak && sig.volts {
                return c.err("i_peak needs a current i(<element>)");
            }
            let p = c.pairs()?;
            c.only(&p, &["from", "to"])?;
            let (from, to) = c.window(&p, range)?;
            let mut unit = unit.to_owned();
            if f == Stat::Integ && unit != "-" {
                unit.push_str("*s");
            }
            (Spec::Stat { f, sig, from, to }, unit)
        }
        Some("find") => {
            let (sig, unit) = c.signal_or_formula()?;
            let p = c.pairs()?;
            c.only(&p, &["at"])?;
            let Some(at) = get(&p, "at") else {
                return c.err("find needs at=<t>");
            };
            if at < start || at > stop {
                return c.err("empty window");
            }
            (Spec::Find { sig, at }, unit.to_owned())
        }
        Some("i_step") => {
            let sig = c.signal()?;
            if sig.volts {
                return c.err("i_step needs a current i(<element>)");
            }
            let p = c.pairs()?;
            c.only(&p, &["at", "window"])?;
            let (Some(at), Some(span)) = (get(&p, "at"), get(&p, "window")) else {
                return c.err("i_step needs at=<t> and window=<t>");
            };
            if span <= 0.0 || at - span < start || at + span > stop {
                return c.err("empty window");
            }
            (Spec::Step { sig, at, span }, "A".to_owned())
        }
        Some("trig") => {
            let trig = c.edge("trig")?;
            if c.next() != Some("targ") {
                return c.err("expected targ <signal> val=<v> rise|fall|cross=<n> after trig");
            }
            let targ = c.edge("targ")?;
            let spec = Spec::Trig {
                trig,
                targ,
                from: start,
                to: stop,
            };
            (spec, "s".to_owned())
        }
        Some("duty") => {
            let sig = c.signal()?;
            let p = c.pairs()?;
            c.only(&p, &["val", "from", "to"])?;
            let Some(val) = get(&p, "val") else {
                return c.err("duty needs val=<v>");
            };
            let (from, to) = c.window(&p, range)?;
            (Spec::Duty { sig, val, from, to }, "%".to_owned())
        }
        Some(other) => {
            let Some(figure) = Figure::parse(other) else {
                return c.err(format!(
                    "unknown function '{other}' (max, min, avg, rms, pp, integ, find, trig, \
                     duty, i_step, i_peak, thd, snr, sinad, sfdr, enob)"
                ));
            };
            let sig = c.signal()?;
            let setup = c.spectrum(range)?;
            let unit = figure.unit().to_owned();
            (Spec::Spectrum { figure, sig, setup }, unit)
        }
        None => return c.err("function missing"),
    };
    c.end()?;
    Ok(Measure {
        name,
        unit,
        line: d.loc.line,
        check: None,
        spec,
        loc: d.loc.clone(),
    })
}

#[cfg(test)]
mod syntax_tests {
    use super::super::testing::{import, problem};

    fn deck(line: &str) -> String {
        format!("V1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n{line}")
    }

    fn refused(line: &str, what: &str, reason: &str) {
        let want = format!("E1002: {what}: {reason} (line 5)");
        assert_eq!(problem(&deck(line)).1, want, "{line}");
    }

    #[test]
    fn a_measurement_line_must_be_complete() {
        refused(
            ".meas op m max v(a)",
            ".meas m",
            "only '.meas tran' is supported, got 'op'",
        );
        refused(".meas tran m", ".meas m", "function missing");
        refused(".meas tran m find v(a)", ".meas m", "find needs at=<t>");
        refused(".meas tran m duty v(a)", ".meas m", "duty needs val=<v>");
    }

    #[test]
    fn an_edge_number_is_a_whole_number_from_one() {
        let line =
            |n: &str| format!(".meas tran m trig v(a) val=0.5 rise={n} targ v(a) val=0.5 fall=1");
        assert!(import(&deck(&line("1"))).is_ok());
        for n in ["0", "1.5"] {
            refused(&line(n), ".meas m", "rise= needs a whole number from 1");
        }
    }

    #[test]
    fn a_check_needs_a_name() {
        refused(
            ".check",
            ".check ?",
            "expected .check <name> [min=<v>] [max=<v>]",
        );
    }
}
