// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Directives `.meas tran` and `.check` (LoHuWiKa#054): syntax, windows, names (E1002 to E1004),
//! then the signal lookup after the elements (E1000).

use std::collections::HashMap;

use super::diagnostic::{fail, Result};
use super::Importer;
use crate::expr::{parse_expression, parse_spice_number};
use crate::measure::{Check, Dir, Edge, Formula, Measure, Probe, Sig, Spec, Stat};
use crate::netlist::{Directive, SourceLoc};

/// A resistor by name: nets and resistance, for `i(<resistor>)`.
pub(crate) type Resistors = HashMap<String, (String, String, f64)>;

/// Tokens of one `.meas` line with a cursor; errors are E1002 with the line number.
struct Cursor<'a> {
    t: &'a [String],
    k: usize,
    name: String,
    what: &'static str,
    loc: &'a SourceLoc,
}

impl Cursor<'_> {
    fn err<T>(&self, reason: impl AsRef<str>) -> Result<T> {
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

    fn peek(&self) -> Option<&str> {
        self.t.get(self.k).map(String::as_str)
    }

    fn next(&mut self) -> Option<&str> {
        let t = self.t.get(self.k).map(String::as_str);
        self.k += 1;
        t
    }

    /// `v(<net>)`, `v(<a>,<b>)` or `i(<element>)`.
    fn signal(&mut self) -> Result<Sig> {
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

    /// `key = value` pairs until a token that is not followed by `=`.
    fn pairs(&mut self) -> Result<Vec<(String, f64)>> {
        let mut out = Vec::new();
        while self.k + 1 < self.t.len() && self.t[self.k + 1] == "=" {
            let key = self.t[self.k].clone();
            let Some(raw) = self.t.get(self.k + 2) else {
                return self.err(format!("{key}= needs a value"));
            };
            let Some(v) = parse_spice_number(raw).filter(|v| v.is_finite()) else {
                return self.err(format!("{key}: invalid number '{raw}'"));
            };
            if out.iter().any(|(k, _)| *k == key) {
                return self.err(format!("{key}= given twice"));
            }
            out.push((key, v));
            self.k += 3;
        }
        Ok(out)
    }

    fn end(&self) -> Result<()> {
        match self.peek() {
            None => Ok(()),
            Some(t) => self.err(format!("unexpected '{t}'")),
        }
    }

    /// Only the keys in `allowed` may appear.
    fn only(&self, pairs: &[(String, f64)], allowed: &[&str]) -> Result<()> {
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
fn get(pairs: &[(String, f64)], key: &str) -> Option<f64> {
    pairs.iter().find(|(k, _)| k == key).map(|(_, v)| *v)
}

impl Importer<'_> {
    /// Parse every `.meas` and `.check` (after `.tran`, which gives the default window).
    pub(super) fn measurements(&mut self, lines: &[&Directive]) -> Result<()> {
        let (start, stop) = (self.tran.start, self.tran.stop);
        let mut measures: Vec<Measure> = Vec::new();
        for d in lines.iter().filter(|d| d.name != ".check") {
            let m = parse_meas(d, start, stop)?;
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

    /// Find every signal of the measurements in the circuit (E1000 when unknown).
    pub(super) fn resolve_measurements(&mut self) -> Result<()> {
        let mut measures = std::mem::take(&mut self.sim.measures);
        let circuit = &self.sim.circuit;
        let nodes = circuit.node_names();
        let currents = circuit.current_names();
        let node = |net: &str| -> Option<usize> {
            // A net shorted inside a library part is another name of a node (LoHuWiKa#010).
            let net = circuit.canonical(net);
            if net == "0" || net.eq_ignore_ascii_case("gnd") {
                return Some(0);
            }
            nodes.iter().position(|n| n == net)
        };
        for m in &mut measures {
            for sig in m.spec.signals_mut() {
                let probe = if sig.volts {
                    let a = node(&sig.nets[0]);
                    let b = sig.nets.get(1).map_or(Some(0), |n| node(n));
                    a.zip(b).map(|(a, b)| Probe::Diff(a, b))
                } else {
                    let el = &sig.nets[0];
                    let col = format!("i({el})");
                    if let Some(k) = currents.iter().position(|c| c.eq_ignore_ascii_case(&col)) {
                        Some(Probe::Column(k))
                    } else {
                        self.resistors.get(el).and_then(|(a, b, ohms)| {
                            Some(Probe::Resistor(node(a)?, node(b)?, *ohms))
                        })
                    }
                };
                let Some(probe) = probe else {
                    return fail(
                        &m.loc,
                        format!("E1000: .meas {}: unknown signal '{}'", m.name, sig.text),
                    );
                };
                sig.probe = probe;
            }
        }
        self.sim.measures = measures;
        Ok(())
    }
}

/// One `.meas` line. Windows must lie inside `[start, stop]` of `.tran`.
fn parse_meas(d: &Directive, start: f64, stop: f64) -> Result<Measure> {
    let mut c = Cursor {
        t: &d.tokens,
        k: 1,
        name: d.tokens.get(2).cloned().unwrap_or_else(|| "?".to_owned()),
        what: ".meas",
        loc: &d.loc,
    };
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
    let window = |c: &Cursor, p: &[(String, f64)]| -> Result<(f64, f64)> {
        let from = get(p, "from").unwrap_or(start);
        let to = get(p, "to").unwrap_or(stop);
        if from >= to || from < start || to > stop {
            return c.err("empty window");
        }
        Ok((from, to))
    };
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
            let (from, to) = window(&c, &p)?;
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
            let (from, to) = window(&c, &p)?;
            (Spec::Duty { sig, val, from, to }, "%".to_owned())
        }
        Some(other) => {
            return c.err(format!(
                "unknown function '{other}' (max, min, avg, rms, pp, integ, find, trig, duty, \
                 i_step, i_peak)"
            ))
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
