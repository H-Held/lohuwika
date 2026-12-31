// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Small-signal analysis `.ac dec|oct|lin <points> <fstart> <fstop>`, `ac <mag> [<phase>]` of the
//! sources and `.meas ac` (LoHuWiKa#065). Format: `docs/api/ac-analysis.md`.

use lohuwika_core::sim::circuit::{Sample, SimResult};
use lohuwika_math::complex::Complex;

use super::diagnostic::{fail, Diagnostic, Result};
use super::measure::{get, Cursor};
use super::values::number;
use super::Importer;
use crate::expr::parse_spice_number;
use crate::measure::{evaluate, Dir, Edge, Measure, Outcome, Probe, Sig, Spec, Stat};
use crate::netlist::{Directive, FlatElement, SourceLoc};

/// Most points of one `.ac` line.
pub const MAX_AC_POINTS: u64 = 1_000_000;

/// The `.ac` line of a netlist, for
/// [`Circuit::small_signal`](lohuwika_core::sim::circuit::Circuit::small_signal).
#[derive(Debug, Clone, PartialEq)]
pub struct AcSweep {
    /// Frequencies in Hz, rising, at least one.
    pub frequencies: Vec<f64>,
    /// Device index and small signal of the sources with an ac magnitude other than 0.
    pub stimulus: Vec<(usize, Complex)>,
    /// Location of the line.
    pub loc: SourceLoc,
    /// The `.loop` line (LoHuWiKa#239): the loop gain instead of the node voltages.
    pub probe: Option<LoopProbe>,
    /// Signals of `.meas ac`; measurement `k` reads signal `k`.
    pub(crate) signals: Vec<AcSignal>,
}

/// The voltage source of `.loop <probe>`, for
/// [`Linear::loop_gain`](lohuwika_core::sim::circuit::Linear::loop_gain).
#[derive(Debug, Clone, PartialEq)]
pub struct LoopProbe {
    /// Name of the source, lower case.
    pub name: String,
    /// Its device index.
    pub device: usize,
    /// Location of the line.
    pub loc: SourceLoc,
}

/// What a signal of `.meas ac` takes from the complex value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Db,
    Phase,
    Re,
    Im,
}

/// `mag_db(<net>)`, `phase_deg(i(<element>))` and so on.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AcSignal {
    part: Part,
    /// The voltage or current.
    pub(super) of: Sig,
}

impl AcSignal {
    /// Curve over the points; the phase without jumps of 360 degrees.
    fn curve(&self, rows: &[Row<'_>]) -> Vec<f64> {
        let mut last: Option<f64> = None;
        let mut turns = 0.0;
        rows.iter()
            .map(|row| {
                let z = row.value(&self.of.probe);
                match self.part {
                    Part::Db => z.db(),
                    Part::Re => z.re,
                    Part::Im => z.im,
                    Part::Phase => {
                        let angle = z.degrees();
                        if let Some(last) = last {
                            turns -= ((angle - last) / 360.0).round();
                        }
                        last = Some(angle);
                        angle + 360.0 * turns
                    }
                }
            })
            .collect()
    }
}

/// One point: node voltages without ground, then currents.
struct Row<'a> {
    nodes: usize,
    values: &'a [Complex],
}

impl Row<'_> {
    fn value(&self, probe: &Probe) -> Complex {
        let v = |k: usize| match k {
            0 => Complex::ZERO,
            _ => self.values[k - 1],
        };
        match *probe {
            Probe::Diff(a, b) => v(a) - v(b),
            Probe::Column(k) => self.values[self.nodes + k],
            Probe::Resistor(a, b, ohms) => (v(a) - v(b)) * (1.0 / ohms),
            // The import resolves every signal and knows no expression here.
            Probe::Unresolved | Probe::Formula(_) => Complex::new(f64::NAN, f64::NAN),
        }
    }
}

impl AcSweep {
    /// The measurements on the results `rows` of the
    /// [`frequencies`](Self::frequencies), as
    /// [`Linear::sweep`](lohuwika_core::sim::circuit::Linear::sweep) gives them; `nodes`: number
    /// of nodes without ground. Between two points a curve is a line over the logarithm of the
    /// frequency.
    #[must_use]
    pub fn evaluate(
        &self,
        measures: &[Measure],
        rows: &[Vec<Complex>],
        nodes: usize,
    ) -> Vec<Outcome> {
        let rows: Vec<Row<'_>> = rows.iter().map(|values| Row { nodes, values }).collect();
        // The curves as current columns over ln(f): the measurements of the transient do the rest.
        let curves: Vec<Vec<f64>> = self.signals.iter().map(|s| s.curve(&rows)).collect();
        let samples = self.frequencies.iter().zip(0..rows.len());
        let result = SimResult {
            samples: samples
                .map(|(hz, k)| Sample {
                    time: lohuwika_math::ln(*hz),
                    volts: Vec::new(),
                    amps: curves.iter().map(|c| c[k]).collect(),
                })
                .collect(),
            ..SimResult::default()
        };
        let mut outcomes = evaluate(measures, &result);
        for (o, m) in outcomes.iter_mut().zip(measures) {
            if matches!(m.spec, Spec::When { .. }) {
                if let Some(at) = o.value.map(lohuwika_math::exp) {
                    o.value = Some(at);
                    if let Some(check) = &o.check {
                        o.verdict = verdict(check.holds(at));
                    }
                }
            }
            // The place is no time.
            o.time = None;
        }
        outcomes
    }
}

fn verdict(holds: bool) -> crate::measure::Verdict {
    if holds {
        crate::measure::Verdict::Pass
    } else {
        crate::measure::Verdict::Fail
    }
}

const SYNTAX: &str = ".ac: expected dec|oct|lin <points> <fstart> <fstop>";

/// `ac [<mag> [<phase>]]` from `args[*i]` on, after the word `ac`: magnitude 1 and phase 0
/// degrees when missing.
pub(super) fn stimulus(e: &FlatElement, i: &mut usize) -> Result<Complex> {
    let mut given = [1.0, 0.0];
    for v in &mut given {
        match e.args.get(*i) {
            Some(text) if parse_spice_number(text).is_some() => {
                *v = number(&e.loc, &format!("{} ac", e.name), text)?;
                *i += 1;
            }
            _ => break,
        }
    }
    Ok(Complex::polar(given[0], given[1]))
}

/// The frequencies of `dec|oct|lin <points> <fstart> <fstop>`, the last `words` of the line `d`.
pub(super) fn frequency_list(d: &Directive, words: &[String], syntax: &str) -> Result<Vec<f64>> {
    let name = &d.name;
    let [kind, points, from, to] = words else {
        return fail(&d.loc, syntax);
    };
    let ratio = match kind.as_str() {
        "dec" => 10.0,
        "oct" => 2.0,
        "lin" => 0.0,
        _ => return fail(&d.loc, syntax),
    };
    let n = number(&d.loc, &format!("{name} points"), points)?;
    let from = number(&d.loc, &format!("{name} fstart"), from)?;
    let to = number(&d.loc, &format!("{name} fstop"), to)?;
    if n < 1.0 || n.fract() != 0.0 {
        let text = format!("{name}: points must be a whole number from 1");
        return fail(&d.loc, text);
    }
    if !(from > 0.0 && to >= from) {
        return fail(&d.loc, format!("{name}: needs 0 < fstart <= fstop"));
    }
    let count = if ratio == 0.0 {
        n
    } else {
        let decades = lohuwika_math::ln(to / from) / lohuwika_math::ln(ratio);
        (decades * n + 1e-9).floor() + 1.0
    };
    if count > MAX_AC_POINTS as f64 {
        let text = format!("{name} gives {count} points, limit {MAX_AC_POINTS}");
        return fail(&d.loc, text);
    }
    // At most MAX_AC_POINTS, checked above.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = count as u32;
    let value = |k: u32| {
        let k = f64::from(k);
        let f = if ratio != 0.0 {
            from * lohuwika_math::powf(ratio, k / n)
        } else if n > 1.0 {
            from + (to - from) * k / (n - 1.0)
        } else {
            from
        };
        // The last frequency without the rounding.
        if (f - to).abs() <= 1e-9 * to {
            to
        } else {
            f
        }
    };
    Ok((0..count).map(value).collect())
}

impl Importer<'_> {
    /// Read the `.ac` line.
    pub(super) fn frequencies(&mut self, d: &Directive) -> Result<()> {
        if let Some(first) = &self.sim.ac {
            let text = format!(".ac: only one line (first in line {})", first.loc.line);
            return fail(&d.loc, text);
        }
        let [_, words @ ..] = d.tokens.as_slice() else {
            return fail(&d.loc, SYNTAX);
        };
        let frequencies = frequency_list(d, words, SYNTAX)?;
        self.sim.ac = Some(AcSweep {
            frequencies,
            stimulus: Vec::new(),
            loc: d.loc.clone(),
            probe: None,
            signals: Vec::new(),
        });
        Ok(())
    }

    /// The `.loop <probe>` line of `lines`; `measures`: the `.meas` and `.check` lines.
    pub(super) fn loop_line(
        &mut self,
        lines: &[&Directive],
        measures: &[&Directive],
    ) -> Result<()> {
        let Some(d) = lines.first() else {
            return Ok(());
        };
        if let Some(second) = lines.get(1) {
            let text = format!(".loop: only one line (first in line {})", d.loc.line);
            return fail(&second.loc, text);
        }
        let [_, name] = d.tokens.as_slice() else {
            return fail(
                &d.loc,
                ".loop: expected <probe>, a voltage source in the loop",
            );
        };
        let Some(ac) = &mut self.sim.ac else {
            return fail(&d.loc, ".loop: needs a .ac line for the frequencies");
        };
        if let Some(m) = measures.first() {
            return fail(&m.loc, format!("{}: not together with .loop", m.name));
        }
        ac.probe = Some(LoopProbe {
            name: name.clone(),
            device: usize::MAX,
            loc: d.loc.clone(),
        });
        if let Some((_, loc)) = self.sim.save.first().or(self.probes.first()) {
            let text =
                ".save and .probe have no effect with .loop: the table has only the loop gain";
            self.sim.notices.push(Diagnostic::new(loc, text));
        }
        Ok(())
    }

    /// Find the voltage source of `.loop` (E1000).
    fn resolve_loop(&mut self, probe: &mut LoopProbe) -> Result<()> {
        let Some(e) = self.net.elements.iter().find(|e| e.name == probe.name) else {
            let text = format!("E1000: .loop: unknown signal '{}'", probe.name);
            return fail(&probe.loc, text);
        };
        match self.sources.get(&e.name) {
            Some(&(device, _)) if e.kind == 'v' => probe.device = device,
            _ => {
                let text = format!(".loop: '{}' is not a voltage source", e.name);
                return fail(&probe.loc, text);
            }
        }
        if e.nodes.iter().any(|n| self.sim.circuit.node(n) == 0) {
            let text = format!(".loop: '{}' ends at ground, it is not in a loop", e.name);
            return fail(&probe.loc, text);
        }
        Ok(())
    }

    /// Keep the ac value of the source `e`.
    pub(super) fn drive(&mut self, e: &FlatElement, value: Complex) {
        self.driven.push((e.name.clone(), value));
    }

    /// Devices of the sources with an ac magnitude (E1160), nets of the measurements (E1000).
    pub(super) fn resolve_ac(&mut self) -> Result<()> {
        let Some(mut ac) = self.sim.ac.take() else {
            return Ok(());
        };
        if let Some(probe) = &mut ac.probe {
            self.resolve_loop(probe)?;
            self.sim.ac = Some(ac);
            return Ok(());
        }
        let driven = self.driven.iter().filter(|(_, v)| *v != Complex::ZERO);
        ac.stimulus = driven
            .filter_map(|(name, v)| Some((self.sources.get(name)?.0, *v)))
            .collect();
        if ac.stimulus.is_empty() {
            return fail(&ac.loc, "E1160: .ac: no source with ac magnitude");
        }
        for (s, m) in ac.signals.iter_mut().zip(&self.sim.measures) {
            let Some(found) = self.sim.probe(&s.of) else {
                let text = format!("E1000: .meas {}: unknown signal '{}'", m.name, s.of.text);
                return fail(&m.loc, text);
            };
            s.of.probe = found;
        }
        self.sim.ac = Some(ac);
        Ok(())
    }

    /// One `.meas ac` line: `max|min|pp <signal> [from=] [to=]`, `find <signal> at=<f>` or
    /// `when <signal>=<value> [rise|fall|cross=<n>]`.
    pub(super) fn parse_meas_ac(&mut self, d: &Directive) -> Result<Measure> {
        let mut c = Cursor::meas(d);
        match c.next().map(str::to_owned).as_deref() {
            Some("ac") => {}
            Some(other) if c.peek().is_some() => {
                return c.err(format!("only '.meas ac' works with .ac, got '{other}'"))
            }
            _ => return c.err("expected .meas ac <name> <function> ..."),
        }
        let Some(name) = c.next().map(str::to_owned) else {
            return c.err("name missing");
        };
        let Some(ac) = &mut self.sim.ac else {
            return c.err("needs a .ac analysis");
        };
        let (Some(&low), Some(&high)) = (ac.frequencies.first(), ac.frequencies.last()) else {
            return c.err("needs a .ac analysis");
        };
        let func = c.next().map(str::to_owned);
        let stat = match func.as_deref() {
            Some("max") => Some(Stat::Max),
            Some("min") => Some(Stat::Min),
            Some("pp") => Some(Stat::Pp),
            Some("find" | "when") => None,
            Some(other) => {
                return c.err(format!(
                    "unknown function '{other}' for .meas ac (max, min, pp, find, when)"
                ))
            }
            None => return c.err("function missing"),
        };
        let signal = signal(&mut c)?;
        let mut unit = match (signal.part, signal.of.volts) {
            (Part::Db, _) => "dB",
            (Part::Phase, _) => "deg",
            (_, true) => "V",
            (_, false) => "A",
        };
        // The curve of the signal, see `AcSweep::evaluate`.
        let sig = Sig {
            text: signal.of.text.clone(),
            volts: signal.of.volts,
            nets: signal.of.nets.clone(),
            probe: Probe::Column(ac.signals.len()),
        };
        let ln = lohuwika_math::ln;
        let window = |c: &Cursor<'_>, p: &[(String, f64)]| -> Result<(f64, f64)> {
            let (from, to) = c.window(p, (low, high))?;
            Ok((ln(from), ln(to)))
        };
        let spec = if let Some(f) = stat {
            let p = c.pairs()?;
            c.only(&p, &["from", "to"])?;
            // One frequency is a window here.
            let (from, to) = if p.is_empty() {
                (ln(low), ln(high))
            } else {
                window(&c, &p)?
            };
            Spec::Stat { f, sig, from, to }
        } else if func.as_deref() == Some("find") {
            let p = c.pairs()?;
            c.only(&p, &["at"])?;
            let Some(at) = get(&p, "at") else {
                return c.err("find needs at=<frequency>");
            };
            if at < low || at > high {
                return c.err("empty window");
            }
            Spec::Find { sig, at: ln(at) }
        } else {
            unit = "Hz";
            let level = if c.peek() == Some("=") {
                c.next();
                let text = c.next().unwrap_or("nothing").to_owned();
                match parse_spice_number(&text).filter(|v| v.is_finite()) {
                    Some(v) => Some(v),
                    None => return c.err(format!("when: invalid number '{text}'")),
                }
            } else {
                None
            };
            let p = c.pairs()?;
            c.only(&p, &["val", "rise", "fall", "cross", "from", "to"])?;
            let given: Vec<f64> = level.into_iter().chain(get(&p, "val")).collect();
            let [val] = given[..] else {
                return c.err("when needs one value: when <signal>=<value>");
            };
            let mut dirs = p.iter().filter_map(|(key, n)| match key.as_str() {
                "rise" => Some((Dir::Rise, *n)),
                "fall" => Some((Dir::Fall, *n)),
                "cross" => Some((Dir::Cross, *n)),
                _ => None,
            });
            let (dir, n) = dirs.next().unwrap_or((Dir::Cross, 1.0));
            if dirs.next().is_some() {
                return c.err("when takes one of rise=, fall=, cross=<n>");
            }
            if n < 1.0 || n.fract() != 0.0 || n > 1e9 {
                return c.err("rise=, fall=, cross= need a whole number from 1");
            }
            // Checked above: a whole number from 1 to 1e9.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = n as usize;
            let (from, to) = if get(&p, "from").or(get(&p, "to")).is_some() {
                window(&c, &p)?
            } else {
                (ln(low), ln(high))
            };
            let edge = Edge { sig, val, dir, n };
            Spec::When { edge, from, to }
        };
        c.end()?;
        ac.signals.push(signal);
        Ok(Measure {
            name,
            unit: unit.to_owned(),
            line: d.loc.line,
            check: None,
            spec,
            loc: d.loc.clone(),
        })
    }
}

/// `mag_db|phase_deg|re|im ( <net> )`, or with `v(<a>,<b>)` or `i(<element>)` inside.
fn signal(c: &mut Cursor<'_>) -> Result<AcSignal> {
    const EXPECTED: &str = "expected mag_db(...), phase_deg(...), re(...) or im(...) of a net, \
                            v(<a>,<b>) or i(<element>)";
    let part = match c.next() {
        Some("mag_db") => Part::Db,
        Some("phase_deg") => Part::Phase,
        Some("re") => Part::Re,
        Some("im") => Part::Im,
        _ => return c.err(EXPECTED),
    };
    if c.next() != Some("(") {
        return c.err(EXPECTED);
    }
    let of = if c.second() == Some("(") {
        c.signal()?
    } else {
        match c.next() {
            Some(net) if !matches!(net, "(" | ")" | "=") => Sig {
                text: format!("v({net})"),
                volts: true,
                nets: vec![net.to_owned()],
                probe: Probe::Unresolved,
            },
            _ => return c.err(EXPECTED),
        }
    };
    if c.next() != Some(")") {
        return c.err(EXPECTED);
    }
    Ok(AcSignal { part, of })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(line: &str) -> std::result::Result<Vec<f64>, String> {
        let words: Vec<String> = line.split(' ').map(str::to_owned).collect();
        let d = Directive {
            name: ".ac".to_owned(),
            tokens: Vec::new(),
            text: String::new(),
            loc: SourceLoc::default(),
        };
        frequency_list(&d, &words, SYNTAX).map_err(|e| e.diagnostics()[0].message.clone())
    }

    #[test]
    fn linear_points_include_both_ends() {
        assert_eq!(list("lin 3 10 20"), Ok(vec![10.0, 15.0, 20.0]));
        assert_eq!(list("lin 1 10 20"), Ok(vec![10.0]));
    }

    #[test]
    fn logarithmic_points_are_counted_per_decade_or_octave() {
        assert_eq!(list("dec 1 1 1000"), Ok(vec![1.0, 10.0, 100.0, 1000.0]));
        assert_eq!(list("oct 1 1 8"), Ok(vec![1.0, 2.0, 4.0, 8.0]));
        // 1500 is not reached: the last point stays below it.
        assert_eq!(list("dec 1 1 1500").map(|f| f.len()), Ok(4));
    }

    #[test]
    fn a_frequency_list_needs_a_whole_count_and_rising_positive_ends() {
        for (line, want) in [
            ("dec 0 1 10", ".ac: points must be a whole number from 1"),
            ("dec 1.5 1 10", ".ac: points must be a whole number from 1"),
            ("lin 2 0 10", ".ac: needs 0 < fstart <= fstop"),
            ("lin 2 10 9", ".ac: needs 0 < fstart <= fstop"),
            ("log 2 1 10", SYNTAX),
            ("lin 1000001 1 2", ".ac gives 1000001 points, limit 1000000"),
        ] {
            assert_eq!(list(line), Err(want.to_owned()), "{line}");
        }
    }

    #[test]
    fn a_stimulus_takes_magnitude_and_phase_until_the_next_word() {
        let value = |args: &[&str]| {
            let e = FlatElement {
                kind: 'v',
                name: String::new(),
                path: String::new(),
                local_name: String::new(),
                nodes: Vec::new(),
                pins: Vec::new(),
                model: String::new(),
                refs: Vec::new(),
                args: args.iter().map(|a| (*a).to_owned()).collect(),
                expr_key: String::new(),
                expr_text: String::new(),
                expr: None,
                series_ohms: None,
                loc: SourceLoc::default(),
            };
            let mut i = 0;
            (stimulus(&e, &mut i).expect("numbers"), i)
        };
        assert_eq!(value(&[]), (Complex::polar(1.0, 0.0), 0));
        assert_eq!(value(&["2", "sin"]), (Complex::polar(2.0, 0.0), 1));
        assert_eq!(value(&["2", "90", "3"]), (Complex::polar(2.0, 90.0), 2));
    }
}
