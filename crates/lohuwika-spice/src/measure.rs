// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Measurements on transient results (`.meas tran`) and their limits (`.check`), LoHuWiKa#054.
//!
//! The importer parses the directives into [`Measure`] entries of
//! [`Simulation::measures`](crate::import::Simulation::measures); [`evaluate`] computes them on
//! the [`SimResult`] of the run. Between samples the curves are linear (the same lines a plot of
//! the CSV draws). Syntax and functions: `docs/api/measurements.md`.
//!
//! ```
//! use lohuwika_spice::import::{build_simulation, ImportOptions};
//! use lohuwika_spice::measure::{evaluate, Verdict};
//! use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
//!
//! let deck = read_spice_text(
//!     "t\nV1 a 0 DC 2\nR1 a 0 1k\n.tran 1u 1m\n.meas tran va max v(a)\n.check va min=1.9 max=2.1\n.end\n",
//!     ".",
//!     "m.cir",
//!     &ReadOptions::default(),
//! );
//! let sim = build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
//!     .expect("valid netlist");
//! let result = sim.circuit.run(&sim.settings).expect("run");
//! let out = evaluate(&sim.measures, &result);
//! assert!((out[0].value.unwrap() - 2.0).abs() < 1e-9);
//! assert_eq!(out[0].verdict, Verdict::Pass);
//! ```

use lohuwika_core::sim::circuit::{Sample, SimResult};

mod fft;
mod formula;
mod stream;
mod watch;
pub use fft::{Bin, Fft, Spectrum};
pub(crate) use fft::{Figure, Setup, Shape, POINTS};
pub(crate) use formula::Formula;
pub use stream::Stream;
pub use watch::Watch;

/// One `.meas tran` line, with the limits of its `.check` (if any).
#[derive(Debug, Clone, PartialEq)]
pub struct Measure {
    /// Name (lower case, as in the netlist).
    pub name: String,
    /// Unit of the value: `V`, `A`, `W`, `Ohm`, the same with `*s`, `s`, `%`, `dB`, `bit`, or `-`
    /// (expression without one of these units).
    pub unit: String,
    /// Netlist line of the `.meas`.
    pub line: usize,
    /// Limits of the `.check` line, if there is one.
    pub check: Option<Check>,
    pub(crate) spec: Spec,
    pub(crate) loc: crate::netlist::SourceLoc,
}

/// A signal that a [`Measure`] reads, for plots of the PDF report (LoHuWiKa#096).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignalRef {
    /// As written in the netlist, for example `v(out)`, `v(a,b)`, `i(r1)`.
    pub text: String,
    /// `true` for a voltage `v(...)`, `false` for a current `i(...)`.
    pub voltage: bool,
    /// Voltage: the nets (one or two). Current: the element name.
    pub nets: Vec<String>,
}

impl Measure {
    /// The function of the `.meas` line: `max`, `min`, `avg`, `rms`, `pp`, `integ`, `find`,
    /// `trig/targ`, `when`, `duty`, `i_step`, `i_peak`, `thd`, `snr`, `sinad`, `sfdr` or `enob`.
    #[must_use]
    pub fn function(&self) -> &'static str {
        match &self.spec {
            Spec::Stat { f, .. } => match f {
                Stat::Max => "max",
                Stat::Min => "min",
                Stat::Avg => "avg",
                Stat::Rms => "rms",
                Stat::Pp => "pp",
                Stat::Integ => "integ",
                Stat::Peak => "i_peak",
            },
            Spec::Find { .. } => "find",
            Spec::Trig { .. } => "trig/targ",
            Spec::When { .. } => "when",
            Spec::Duty { .. } => "duty",
            Spec::Step { .. } => "i_step",
            Spec::Spectrum { figure, .. } => figure.name(),
        }
    }

    /// Columns of a solver row (`time, node voltages without ground, currents`) that this
    /// measurement reads, ascending; `nodes` is the number of node names with ground
    /// (LoHuWiKa#195). The current of a resistor is computed from its two node voltages.
    #[must_use]
    pub fn columns(&self, nodes: usize) -> Vec<usize> {
        let mut out = Vec::new();
        let mut spec = self.spec.clone();
        for sig in spec.signals_mut() {
            match sig.probe {
                Probe::Diff(a, b) | Probe::Resistor(a, b, _) => {
                    out.extend([a, b].into_iter().filter(|&k| k > 0));
                }
                Probe::Column(k) => out.push(nodes + k),
                Probe::Unresolved | Probe::Formula(_) => {}
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The signals of this measurement in the order of the `.meas` line, each once.
    ///
    /// ```
    /// use lohuwika_spice::import::{build_simulation, ImportOptions};
    /// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
    ///
    /// let deck = read_spice_text(
    ///     "t\nV1 a 0 DC 2\nR1 a 0 1k\n.tran 1u 1m\n.meas tran va max v(a)\n.end\n",
    ///     ".",
    ///     "m.cir",
    ///     &ReadOptions::default(),
    /// );
    /// let sim = build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
    ///     .expect("valid netlist");
    /// let s = sim.measures[0].signals();
    /// assert_eq!(s.len(), 1);
    /// assert_eq!(s[0].text, "v(a)");
    /// assert!(s[0].voltage);
    /// ```
    #[must_use]
    pub fn signals(&self) -> Vec<SignalRef> {
        let sigs: Vec<&Sig> = match &self.spec {
            Spec::Stat { sig, .. }
            | Spec::Find { sig, .. }
            | Spec::Duty { sig, .. }
            | Spec::Step { sig, .. }
            | Spec::Spectrum { sig, .. } => vec![sig],
            Spec::Trig { trig, targ, .. } => vec![&trig.sig, &targ.sig],
            Spec::When { edge, .. } => vec![&edge.sig],
        };
        // The signals of an expression, not the expression (LoHuWiKa#220).
        let sigs = sigs.into_iter().flat_map(|s| match &s.probe {
            Probe::Formula(f) => f.sigs.iter().collect(),
            _ => vec![s],
        });
        let mut out: Vec<SignalRef> = Vec::new();
        for s in sigs {
            if out.iter().all(|o| o.text != s.text) {
                out.push(SignalRef {
                    text: s.text.clone(),
                    voltage: s.volts,
                    nets: s.nets.clone(),
                });
            }
        }
        out
    }
}

/// A signal by name, for programs that show curves (LoHuWiKa#071). From
/// [`Simulation::signal`](crate::import::Simulation::signal).
#[derive(Debug, Clone, PartialEq)]
pub struct Signal {
    pub(crate) sig: Sig,
    /// Node names with ground.
    pub(crate) nodes: usize,
}

impl Signal {
    /// `V` or `A`.
    #[must_use]
    pub fn unit(&self) -> &'static str {
        if self.sig.volts {
            "V"
        } else {
            "A"
        }
    }

    /// Value in a solver row `time, node voltages without ground, currents`.
    #[must_use]
    pub fn value(&self, row: &[f64]) -> f64 {
        stream::row_value(&self.sig.probe, row, self.nodes)
    }
}

/// Limits of one `.check` line (at least one of both is set).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Check {
    /// Lowest allowed value.
    pub min: Option<f64>,
    /// Highest allowed value.
    pub max: Option<f64>,
}

impl Check {
    /// Whether `v` lies within the limits (bounds included).
    #[must_use]
    pub fn holds(&self, v: f64) -> bool {
        self.min.map_or(true, |m| v >= m) && self.max.map_or(true, |m| v <= m)
    }
}

/// Result of a [`Check`] on one measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Value within the limits.
    Pass,
    /// Value outside the limits, or undefined.
    Fail,
    /// No `.check` for this measurement.
    Unchecked,
}

impl Verdict {
    /// `PASS`, `FAIL` or `-` (the column of the table).
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Verdict::Pass => "PASS",
            Verdict::Fail => "FAIL",
            Verdict::Unchecked => "-",
        }
    }
}

/// Value of one measurement after the run.
#[derive(Debug, Clone, PartialEq)]
pub struct Outcome {
    /// Name of the measurement.
    pub name: String,
    /// Value; `None` when undefined (trigger, target or period not reached).
    pub value: Option<f64>,
    /// Time in s the value belongs to (LoHuWiKa#142): `find` its `at`, `max`/`min` the first
    /// point of the window with that value, `trig/targ` the target crossing. `None` for window
    /// functions (`avg`, `rms`, `pp`, `integ`, `duty`) and when the value is undefined.
    pub time: Option<f64>,
    /// Unit of the value.
    pub unit: String,
    /// Limits of its `.check`, if any.
    pub check: Option<Check>,
    /// PASS, FAIL or no check.
    pub verdict: Verdict,
    /// Why the value is undefined, for example `trig not reached`.
    pub reason: Option<String>,
}

impl Outcome {
    /// Code and text of a measurement that is an error, not only undefined (LoHuWiKa#220):
    /// `E0530`, `.meas <name>: division by zero at t=<s>`; of a spectrum `E1005`, `E1030`,
    /// `E1031`.
    #[must_use]
    pub fn error(&self) -> Option<(&str, String)> {
        let (code, text) = self.reason.as_deref()?.split_once(": ")?;
        let coded = code.len() == 5
            && code.starts_with('E')
            && code[1..].bytes().all(|b| b.is_ascii_digit());
        coded.then(|| (code, format!(".meas {}: {text}", self.name)))
    }

    /// Whether the value is undefined because the run ended early, before the measurement was
    /// complete (LoHuWiKa#273, `--steady-stop`).
    #[must_use]
    pub fn cut_off(&self) -> bool {
        self.reason.as_deref().is_some_and(|r| r.contains(ENDED))
    }
}

/// Statistic over a window (R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stat {
    Max,
    Min,
    Avg,
    Rms,
    Pp,
    Integ,
    /// Largest absolute value (LoHuWiKa#106).
    Peak,
}

/// Direction of a threshold crossing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dir {
    Rise,
    Fall,
    Cross,
}

/// Where a signal comes from in the result.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Probe {
    /// Not yet looked up (between parsing and the end of the import).
    Unresolved,
    /// `v(a) - v(b)` by node index (0 is ground).
    Diff(usize, usize),
    /// Column of [`SimResult::currents`].
    Column(usize),
    /// Current of a resistor: `(v(a) - v(b)) / ohms`.
    Resistor(usize, usize, f64),
    /// Expression of signals (LoHuWiKa#220).
    Formula(Box<Formula>),
}

/// A signal of a `.meas` line, or an expression of signals (then `nets` is empty).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Sig {
    /// As written, for messages: `v(out)`, `v(a,b)`, `i(r1)`.
    pub text: String,
    /// `v`: the nets; `i`: the element in `nets[0]`.
    pub volts: bool,
    pub nets: Vec<String>,
    pub probe: Probe,
}

/// Threshold crossing: `<signal> val=<v> rise|fall|cross=<n>`.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Edge {
    pub sig: Sig,
    pub val: f64,
    pub dir: Dir,
    pub n: usize,
}

/// What a measurement computes; windows are absolute times inside the `.tran` range.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Spec {
    Stat {
        f: Stat,
        sig: Sig,
        from: f64,
        to: f64,
    },
    Find {
        sig: Sig,
        at: f64,
    },
    Trig {
        trig: Edge,
        targ: Edge,
        from: f64,
        to: f64,
    },
    /// Value of the axis at a crossing (LoHuWiKa#064, only `.meas dc`).
    When {
        edge: Edge,
        from: f64,
        to: f64,
    },
    Duty {
        sig: Sig,
        val: f64,
        from: f64,
        to: f64,
    },
    /// Mean in `span` after `at` minus the mean in `span` before (LoHuWiKa#106).
    Step {
        sig: Sig,
        at: f64,
        span: f64,
    },
    /// Figure of the spectrum (LoHuWiKa#060).
    Spectrum {
        figure: Figure,
        sig: Sig,
        setup: Setup,
    },
}

impl Spec {
    /// Every signal, for the lookup at the end of the import.
    pub(crate) fn signals_mut(&mut self) -> Vec<&mut Sig> {
        let sigs = match self {
            Spec::Stat { sig, .. }
            | Spec::Find { sig, .. }
            | Spec::Duty { sig, .. }
            | Spec::Step { sig, .. }
            | Spec::Spectrum { sig, .. } => vec![sig],
            Spec::Trig { trig, targ, .. } => vec![&mut trig.sig, &mut targ.sig],
            Spec::When { edge, .. } => vec![&mut edge.sig],
        };
        let mut out = Vec::new();
        for sig in sigs {
            if matches!(sig.probe, Probe::Formula(_)) {
                if let Probe::Formula(f) = &mut sig.probe {
                    out.extend(&mut f.sigs);
                }
            } else {
                out.push(sig);
            }
        }
        out
    }

    /// Last time the value depends on; `None`: known only from the curve (crossings).
    fn until(&self) -> Option<f64> {
        match self {
            Spec::Stat { to, .. } | Spec::Duty { to, .. } => Some(*to),
            Spec::Find { at, .. } => Some(*at),
            Spec::Step { at, span, .. } => Some(at + span),
            Spec::Spectrum { setup, .. } => Some(setup.to),
            Spec::Trig { .. } | Spec::When { .. } => None,
        }
    }

    /// `computed`, unless the run ended early at `end` and the value needs later times
    /// (LoHuWiKa#273): after the last sample a curve holds its value, which is no result. A
    /// crossing that was found is one.
    fn cut(
        &self,
        end: Option<f64>,
        computed: Result<(f64, Option<f64>), String>,
    ) -> Result<(f64, Option<f64>), String> {
        let Some(end) = end else {
            return computed;
        };
        match self.until() {
            Some(t) => match missing(t, end) {
                Some(why) => Err(why),
                None => computed,
            },
            None => computed.map_err(|why| format!("{why}, {ENDED}{} s", short(end))),
        }
    }

    /// The expression and the window it is used in, if it can divide by zero.
    fn dividing(&self) -> Option<(&Formula, formula::ZeroSearch)> {
        let (sig, from, to) = match self {
            Spec::Stat { sig, from, to, .. } => (sig, *from, *to),
            Spec::Find { sig, at } => (sig, *at, *at),
            _ => return None,
        };
        match &sig.probe {
            Probe::Formula(f) if f.divides() => Some((f, formula::ZeroSearch::new(from, to))),
            _ => None,
        }
    }
}

/// Start of the text about a run that ended early.
const ENDED: &str = "run ended at t=";

/// `t` with 6 significant digits, without an exponent.
fn short(t: f64) -> f64 {
    format!("{t:.5e}").parse().unwrap_or(t)
}

/// Why a value that needs the curve up to `t` is undefined after a run that ended at `end`;
/// `None`: the run has reached `t`, by the rule of its time loop (1e-14 s).
fn missing(t: f64, end: f64) -> Option<String> {
    (t > end + 1e-14).then(|| format!("{ENDED}{} s, before {} s", short(end), short(t)))
}

/// Time at which the run ended early, if it did.
fn ended(r: &SimResult) -> Option<f64> {
    r.pattern.as_ref()?.ended_at_s
}

/// Evaluate every measurement on the result of the run, in netlist order. A measurement that
/// needs times after an early end of the run
/// ([`PatternReport::ended_at_s`](lohuwika_core::pattern::PatternReport::ended_at_s)) is
/// undefined.
#[must_use]
pub fn evaluate(measures: &[Measure], result: &SimResult) -> Vec<Outcome> {
    measures
        .iter()
        .map(|m| outcome(m, m.spec.cut(ended(result), compute(&m.spec, result))))
        .collect()
}

/// Outcome of `m` from its computed value and time, or why it is undefined.
fn outcome(m: &Measure, computed: Result<(f64, Option<f64>), String>) -> Outcome {
    let (value, time, reason) = match computed {
        Ok((v, t)) if v.is_finite() => (Some(v), t, None),
        Ok(_) => (None, None, Some("value not finite".to_owned())),
        Err(r) => (None, None, Some(r)),
    };
    let verdict = match (&m.check, value) {
        (None, _) => Verdict::Unchecked,
        (Some(c), Some(v)) if c.holds(v) => Verdict::Pass,
        (Some(_), _) => Verdict::Fail,
    };
    Outcome {
        name: m.name.clone(),
        value,
        time,
        unit: m.unit.clone(),
        check: m.check,
        verdict,
        reason,
    }
}

/// Value of one measurement and the time it belongs to, or why it is undefined.
fn compute(spec: &Spec, r: &SimResult) -> Result<(f64, Option<f64>), String> {
    if let Some((f, mut zero)) = spec.dividing() {
        for s in &r.samples {
            zero.feed(s.time, f.value(|p| value(p, s)).1);
        }
        if let Some(why) = zero.finish() {
            return Err(why);
        }
    }
    match spec {
        Spec::Stat { f, sig, from, to } => {
            let w = window(&curve(&sig.probe, r), *from, *to);
            let v = stat(*f, &w, to - from);
            let time = match f {
                Stat::Max | Stat::Min => first_time_of(&w, v),
                Stat::Peak => w.iter().find(|p| p.1.abs() == v).map(|p| p.0),
                Stat::Avg | Stat::Rms | Stat::Pp | Stat::Integ => None,
            };
            Ok((v, time))
        }
        Spec::Find { sig, at } => Ok((at_time(&curve(&sig.probe, r), *at), Some(*at))),
        Spec::Trig {
            trig,
            targ,
            from,
            to,
        } => {
            let t0 = crossing(&window(&curve(&trig.sig.probe, r), *from, *to), trig)
                .ok_or("trig not reached")?;
            let t1 = crossing(&window(&curve(&targ.sig.probe, r), *from, *to), targ)
                .ok_or("targ not reached")?;
            Ok((t1 - t0, Some(t1)))
        }
        Spec::When { edge, from, to } => {
            let w = window(&curve(&edge.sig.probe, r), *from, *to);
            let at = crossing(&w, edge).ok_or("value not reached")?;
            Ok((at, Some(at)))
        }
        Spec::Step { sig, at, span } => {
            let c = curve(&sig.probe, r);
            let mean = |from: f64, to: f64| stat(Stat::Avg, &window(&c, from, to), to - from);
            Ok((mean(*at, at + span) - mean(at - span, *at), Some(*at)))
        }
        Spec::Spectrum { figure, sig, setup } => {
            let s = fft::spectrum(&curve(&sig.probe, r), setup)?;
            Ok((figure.of(&s), None))
        }
        Spec::Duty { sig, val, from, to } => {
            let w = window(&curve(&sig.probe, r), *from, *to);
            duty(&w, *val)
                .map(|d| (d, None))
                .ok_or_else(|| "period not reached (fewer than 2 rises)".to_owned())
        }
    }
}

/// Value of a probe in one sample.
fn value(p: &Probe, s: &Sample) -> f64 {
    let v = |k: usize| s.volts.get(k).copied().unwrap_or(0.0);
    match p {
        &Probe::Diff(a, b) => v(a) - v(b),
        &Probe::Column(k) => s.amps.get(k).copied().unwrap_or(f64::NAN),
        &Probe::Resistor(a, b, ohms) => (v(a) - v(b)) / ohms,
        Probe::Formula(f) => f.value(|p| value(p, s)).0,
        Probe::Unresolved => f64::NAN,
    }
}

/// `(time, value)` of every sample.
fn curve(p: &Probe, r: &SimResult) -> Vec<(f64, f64)> {
    r.samples.iter().map(|s| (s.time, value(p, s))).collect()
}

/// Linear value at `t` (first or last value outside the curve).
fn at_time(c: &[(f64, f64)], t: f64) -> f64 {
    let Some(&(t_first, v_first)) = c.first() else {
        return f64::NAN;
    };
    if t <= t_first {
        return v_first;
    }
    // Last sample at or before t (the later one of samples at equal times).
    let k = c.partition_point(|&(ts, _)| ts <= t);
    if k >= c.len() {
        return c[c.len() - 1].1;
    }
    let (t0, v0) = c[k - 1];
    let (t1, v1) = c[k];
    if t1 <= t0 {
        return v1;
    }
    v0 + (v1 - v0) * (t - t0) / (t1 - t0)
}

/// The curve cut to `[from, to]`, with linear end points.
fn window(c: &[(f64, f64)], from: f64, to: f64) -> Vec<(f64, f64)> {
    let mut w = vec![(from, at_time(c, from))];
    w.extend(c.iter().copied().filter(|&(t, _)| t > from && t < to));
    w.push((to, at_time(c, to)));
    w
}

/// Statistic of a piecewise linear window of length `span`.
fn stat(f: Stat, w: &[(f64, f64)], span: f64) -> f64 {
    let max = w.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
    let min = w.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
    let (mut integ, mut square) = (0.0, 0.0);
    for p in w.windows(2) {
        let ((t0, a), (t1, b)) = (p[0], p[1]);
        let dt = t1 - t0;
        integ += (a + b) / 2.0 * dt;
        // Exact integral of the square of a straight line.
        square += (a * a + a * b + b * b) / 3.0 * dt;
    }
    match f {
        Stat::Max => max,
        Stat::Min => min,
        Stat::Pp => max - min,
        Stat::Integ => integ,
        Stat::Peak => max.max(-min),
        Stat::Avg => integ / span,
        Stat::Rms => (square / span).sqrt(),
    }
}

/// Time of the first point of the window with value `v` (time of `max` or `min`).
fn first_time_of(w: &[(f64, f64)], v: f64) -> Option<f64> {
    w.iter().find(|p| p.1 == v).map(|p| p.0)
}

/// Times of every crossing of `val` in direction `dir`, in time order.
fn crossings(w: &[(f64, f64)], val: f64, dir: Dir) -> impl Iterator<Item = f64> + '_ {
    w.windows(2).filter_map(move |p| {
        let ((t0, a), (t1, b)) = (p[0], p[1]);
        let rise = a < val && b >= val;
        let fall = a > val && b <= val;
        let hit = match dir {
            Dir::Rise => rise,
            Dir::Fall => fall,
            Dir::Cross => rise || fall,
        };
        hit.then(|| cross_time(t0, a, t1, b, val))
    })
}

/// Time of the `n`-th crossing of `e.val` in the direction of `e`.
fn crossing(w: &[(f64, f64)], e: &Edge) -> Option<f64> {
    crossings(w, e.val, e.dir).nth(e.n - 1)
}

/// Time where the line from `(t0, a)` to `(t1, b)` reaches `val`.
fn cross_time(t0: f64, a: f64, t1: f64, b: f64, val: f64) -> f64 {
    if b == a {
        t1
    } else {
        t0 + (val - a) / (b - a) * (t1 - t0)
    }
}

/// High time share in % between the first and the last rise through `val` (whole periods).
fn duty(w: &[(f64, f64)], val: f64) -> Option<f64> {
    let rises: Vec<f64> = crossings(w, val, Dir::Rise).collect();
    let (&first, &last) = (rises.first()?, rises.last()?);
    if rises.len() < 2 || last <= first {
        return None;
    }
    let mut high = 0.0;
    for p in window(w, first, last).windows(2) {
        let ((t0, a), (t1, b)) = (p[0], p[1]);
        high += match (a > val, b > val) {
            (true, true) => t1 - t0,
            (false, false) => 0.0,
            (true, false) => cross_time(t0, a, t1, b, val) - t0,
            (false, true) => t1 - cross_time(t0, a, t1, b, val),
        };
    }
    Some(100.0 * high / (last - first))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sig() -> Sig {
        Sig {
            text: "v(a)".into(),
            volts: true,
            nets: vec!["a".into()],
            probe: Probe::Diff(1, 0),
        }
    }

    #[test]
    fn stats_of_a_ramp() {
        // v = t on [0, 2]: max 2, min 0, avg 1, integ 2, rms 2/sqrt(3).
        let w = [(0.0, 0.0), (2.0, 2.0)];
        assert_eq!(stat(Stat::Max, &w, 2.0), 2.0);
        assert_eq!(stat(Stat::Min, &w, 2.0), 0.0);
        assert_eq!(stat(Stat::Pp, &w, 2.0), 2.0);
        assert_eq!(stat(Stat::Integ, &w, 2.0), 2.0);
        assert_eq!(stat(Stat::Avg, &w, 2.0), 1.0);
        assert!((stat(Stat::Rms, &w, 2.0) - 2.0 / 3f64.sqrt()).abs() < 1e-12);
    }

    #[test]
    fn time_of_max_and_min_is_the_first_point_with_that_value() {
        // Peak 3 twice (t = 1 and t = 3): first one; flat signal: first point of the window.
        let w = [(0.0, 1.0), (1.0, 3.0), (2.0, 0.0), (3.0, 3.0), (4.0, 0.0)];
        assert_eq!(first_time_of(&w, stat(Stat::Max, &w, 4.0)), Some(1.0));
        assert_eq!(first_time_of(&w, stat(Stat::Min, &w, 4.0)), Some(2.0));
        let flat = [(0.5, 2.0), (1.0, 2.0), (1.5, 2.0)];
        assert_eq!(first_time_of(&flat, stat(Stat::Max, &flat, 1.0)), Some(0.5));
        // Interpolated window end (as the value): max at the end point t = 1.5.
        let c = [(0.0, 0.0), (2.0, 4.0)];
        let w = window(&c, 0.5, 1.5);
        assert_eq!(first_time_of(&w, stat(Stat::Max, &w, 1.0)), Some(1.5));
        // A value not in the window has no time.
        assert_eq!(first_time_of(&w, 9.0), None);
    }

    #[test]
    fn window_interpolates_its_ends() {
        let c = [(0.0, 0.0), (1.0, 10.0), (2.0, 0.0)];
        assert_eq!(
            window(&c, 0.5, 1.5),
            vec![(0.5, 5.0), (1.0, 10.0), (1.5, 5.0)]
        );
        assert_eq!(at_time(&c, 3.0), 0.0);
    }

    #[test]
    fn crossings_count_by_direction() {
        let w = [(0.0, 0.0), (1.0, 2.0), (2.0, 0.0), (3.0, 2.0)];
        let e = |dir, n| Edge {
            sig: sig(),
            val: 1.0,
            dir,
            n,
        };
        assert_eq!(crossing(&w, &e(Dir::Rise, 1)), Some(0.5));
        assert_eq!(crossing(&w, &e(Dir::Rise, 2)), Some(2.5));
        assert_eq!(crossing(&w, &e(Dir::Fall, 1)), Some(1.5));
        assert_eq!(crossing(&w, &e(Dir::Cross, 2)), Some(1.5));
        assert_eq!(crossing(&w, &e(Dir::Rise, 3)), None);
    }

    #[test]
    fn duty_needs_two_rises() {
        // Square wave high 1 of 4 time units, steep edges.
        let mut w = Vec::new();
        for k in 0..3 {
            let t = 4.0 * f64::from(k);
            w.extend([
                (t, 0.0),
                (t + 1e-6, 5.0),
                (t + 1.0, 5.0),
                (t + 1.0 + 1e-6, 0.0),
            ]);
        }
        let d = duty(&w, 2.5).expect("defined");
        assert!((d - 25.0).abs() < 1e-3, "{d}");
        assert_eq!(duty(&[(0.0, 1.0), (1.0, 1.0)], 2.5), None);
    }

    #[test]
    fn duty_of_a_triangle_uses_the_crossing_times() {
        // Triangle 0..4, period 2, threshold 2: high exactly half the time.
        let w = [(0.0, 0.0), (1.0, 4.0), (2.0, 0.0), (3.0, 4.0), (4.0, 0.0)];
        assert_eq!(duty(&w, 2.0), Some(50.0));
        // Threshold 3: high from 0.75 to 1.25 of each period: 25 %.
        assert_eq!(duty(&w, 3.0), Some(25.0));
    }

    #[test]
    fn check_bounds_are_inclusive() {
        let c = Check {
            min: Some(1.0),
            max: None,
        };
        assert!(c.holds(1.0));
        assert!(!c.holds(0.999));
    }
}
