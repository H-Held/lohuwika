// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Measurements on the rows while the run goes (LoHuWiKa#196, `lohuwika run --record none`).
//!
//! Each row is used once and dropped: the memory does not grow with the simulated time. The
//! values are the bits of [`evaluate`](super::evaluate) on the kept samples: every number is
//! computed with the same operations in the same order (window ends, folds, sums, crossings).
//! `duty` needs the samples between the first and the last rise, and the last rise is known
//! only at the end: refused (E1073). So are the figures of a spectrum.

use super::formula::ZeroSearch;
use super::{cross_time, ended, outcome, Dir, Edge, Formula, Measure, Outcome, Probe, Spec, Stat};
use crate::import::Diagnostic;
use lohuwika_core::sim::circuit::SimResult;

/// Point of a curve: `(time, value)`.
type Point = (f64, f64);

/// Evaluator of the `.meas` lines on rows `time, node voltages without ground, probed
/// currents` (the rows of `Circuit::run_rows` and `Table::rows` of `lohuwika-core`).
///
/// ```
/// use lohuwika_spice::import::{build_simulation, ImportOptions};
/// use lohuwika_spice::measure::{evaluate, Stream};
/// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
///
/// let deck = read_spice_text(
///     "t\nV1 a 0 pulse(0 2 0 1u 1u 1 2)\nR1 a 0 1k\n.tran 1u 1m\n.meas tran va max v(a)\n.end\n",
///     ".",
///     "m.cir",
///     &ReadOptions::default(),
/// );
/// let sim = build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
///     .expect("valid netlist");
/// let mut stream = Stream::new(&sim.measures, sim.circuit.node_names().len()).expect("streamable");
/// let result = sim.circuit.run_rows(&sim.settings, &mut |row| stream.push(row)).expect("run");
/// assert!(result.samples.is_empty());
/// let kept = sim.circuit.run(&sim.settings).expect("run");
/// assert_eq!(stream.finish(), evaluate(&sim.measures, &kept));
/// ```
#[derive(Debug, Clone)]
pub struct Stream {
    measures: Vec<Measure>,
    /// Columns of node voltages plus one (ground): the first current is at this index.
    nodes: usize,
    items: Vec<Item>,
    /// Search for divisions by zero, for measurements of an expression with a division.
    zeros: Vec<Option<(Formula, ZeroSearch)>>,
}

/// The search of [`Stream::zeros`] at its start.
fn zeros(measures: &[Measure]) -> Vec<Option<(Formula, ZeroSearch)>> {
    let search = |m: &Measure| m.spec.dividing().map(|(f, z)| (f.clone(), z));
    measures.iter().map(search).collect()
}

impl Stream {
    /// Evaluator of `measures` for rows of a circuit with `nodes` node names (ground
    /// included).
    ///
    /// # Errors
    /// The first measurement that needs the whole run (`duty`, `thd` and the like): `E1073: .meas <name>: needs
    /// the whole run, not with --record none` at its netlist line.
    pub fn new(measures: &[Measure], nodes: usize) -> Result<Self, Diagnostic> {
        if let Some(m) = measures.iter().find(|m| !Item::streams(&m.spec)) {
            return Err(Diagnostic::new(
                &m.loc,
                format!(
                    "E1073: .meas {}: needs the whole run, not with --record none",
                    m.name
                ),
            ));
        }
        Ok(Self {
            measures: measures.to_vec(),
            nodes,
            items: measures.iter().map(|m| Item::new(&m.spec)).collect(),
            zeros: zeros(measures),
        })
    }

    /// Use one row.
    pub fn push(&mut self, row: &[f64]) {
        let nodes = self.nodes;
        for item in &mut self.items {
            item.feed(row, nodes);
        }
        for (f, zero) in self.zeros.iter_mut().flatten() {
            if let Some(&time) = row.first() {
                zero.feed(time, f.value(|p| row_value(p, row, nodes)).1);
            }
        }
    }

    /// Forget every row: the run starts again (another solver or fast level).
    pub fn restart(&mut self) {
        self.items = self.measures.iter().map(|m| Item::new(&m.spec)).collect();
        self.zeros = zeros(&self.measures);
    }

    /// Outcomes in netlist order, as [`evaluate`](super::evaluate) gives them, of a run that
    /// reached its stop time. For one that may have ended early: [`Stream::finish_run`].
    #[must_use]
    pub fn finish(self) -> Vec<Outcome> {
        self.finish_at(None)
    }

    /// Outcomes in netlist order, as [`evaluate`](super::evaluate) gives them, also after an
    /// early end of the run; `ran`: what the run returned (LoHuWiKa#273).
    #[must_use]
    pub fn finish_run(self, ran: &SimResult) -> Vec<Outcome> {
        self.finish_at(ended(ran))
    }

    fn finish_at(self, end: Option<f64>) -> Vec<Outcome> {
        self.measures
            .iter()
            .zip(self.items)
            .zip(self.zeros)
            .map(|((m, item), zero)| {
                let computed = match zero.and_then(|(_, z)| z.finish()) {
                    Some(why) => Err(why),
                    None => item.finish(),
                };
                outcome(m, m.spec.cut(end, computed))
            })
            .collect()
    }
}

/// Value of a probe in a row, as `value` gives it on the sample `Table::into_samples` makes
/// of the row: ground 0, node `k` in column `k`, current `k` in column `nodes + k`.
pub(super) fn row_value(p: &Probe, row: &[f64], nodes: usize) -> f64 {
    let v = |k: usize| {
        if k == 0 || k >= nodes {
            0.0
        } else {
            row.get(k).copied().unwrap_or(0.0)
        }
    };
    match p {
        &Probe::Diff(a, b) => v(a) - v(b),
        &Probe::Column(k) => row.get(nodes + k).copied().unwrap_or(f64::NAN),
        &Probe::Resistor(a, b, ohms) => (v(a) - v(b)) / ohms,
        Probe::Formula(f) => f.value(|p| row_value(p, row, nodes)).0,
        Probe::Unresolved => f64::NAN,
    }
}

/// State of one measurement.
#[derive(Debug, Clone)]
pub(super) enum Item {
    Stat {
        f: Stat,
        probe: Probe,
        span: f64,
        window: Window,
        acc: StatAcc,
    },
    Find {
        probe: Probe,
        at: AtTime,
    },
    Trig {
        trig: (Probe, Window, EdgeAcc),
        targ: (Probe, Window, EdgeAcc),
    },
    Step {
        probe: Probe,
        at: f64,
        before: (f64, Window, StatAcc),
        after: (f64, Window, StatAcc),
    },
}

impl Item {
    /// Whether `spec` needs no kept rows.
    pub(super) fn streams(spec: &Spec) -> bool {
        !matches!(
            spec,
            Spec::Duty { .. } | Spec::Spectrum { .. } | Spec::When { .. }
        )
    }

    pub(super) fn new(spec: &Spec) -> Self {
        match spec {
            Spec::Stat { f, sig, from, to } => Item::Stat {
                f: *f,
                probe: sig.probe.clone(),
                span: to - from,
                window: Window::new(*from, *to),
                acc: StatAcc::default(),
            },
            Spec::Find { sig, at } => Item::Find {
                probe: sig.probe.clone(),
                at: AtTime::new(*at),
            },
            Spec::Trig {
                trig,
                targ,
                from,
                to,
            } => {
                let edge = |e: &Edge| {
                    (
                        e.sig.probe.clone(),
                        Window::new(*from, *to),
                        EdgeAcc::new(e),
                    )
                };
                Item::Trig {
                    trig: edge(trig),
                    targ: edge(targ),
                }
            }
            Spec::Step { sig, at, span } => {
                // As `compute`: windows `[at - span, at]` and `[at, at + span]`, length
                // `to - from`.
                let mean =
                    |from: f64, to: f64| (to - from, Window::new(from, to), StatAcc::default());
                Item::Step {
                    probe: sig.probe.clone(),
                    at: *at,
                    before: mean(at - span, *at),
                    after: mean(*at, at + span),
                }
            }
            Spec::Duty { .. } | Spec::Spectrum { .. } | Spec::When { .. } => {
                unreachable!("refused by Stream::new")
            }
        }
    }

    pub(super) fn feed(&mut self, row: &[f64], nodes: usize) {
        let Some(&time) = row.first() else {
            return;
        };
        match self {
            Item::Stat {
                probe, window, acc, ..
            } => window.feed((time, row_value(probe, row, nodes)), &mut |q| acc.feed(q)),
            Item::Find { probe, at } => at.feed((time, row_value(probe, row, nodes))),
            Item::Trig { trig, targ } => {
                for (probe, window, edge) in [trig, targ] {
                    if edge.found.is_none() {
                        let p = (time, row_value(probe, row, nodes));
                        window.feed(p, &mut |q| edge.feed(q));
                    }
                }
            }
            Item::Step {
                probe,
                before,
                after,
                ..
            } => {
                let p = (time, row_value(probe, row, nodes));
                for (_, window, acc) in [before, after] {
                    window.feed(p, &mut |q| acc.feed(q));
                }
            }
        }
    }

    /// Value and time, or why undefined: the result of `compute`.
    fn finish(self) -> Result<(f64, Option<f64>), String> {
        match self {
            Item::Stat {
                f,
                span,
                mut window,
                mut acc,
                ..
            } => {
                window.finish(&mut |q| acc.feed(q));
                Ok(acc.value(f, span))
            }
            Item::Find { at, .. } => Ok((at.finish(), Some(at.t))),
            Item::Trig { trig, targ } => {
                let t0 = edge_finish(trig).ok_or("trig not reached")?;
                let t1 = edge_finish(targ).ok_or("targ not reached")?;
                Ok((t1 - t0, Some(t1)))
            }
            Item::Step {
                at,
                mut before,
                mut after,
                ..
            } => {
                let mean = |(span, w, acc): &mut (f64, Window, StatAcc)| {
                    w.finish(&mut |q| acc.feed(q));
                    acc.value(Stat::Avg, *span).0
                };
                let (b, a) = (mean(&mut before), mean(&mut after));
                Ok((a - b, Some(at)))
            }
        }
    }
}

/// Crossing time of an edge after the end of the run (the window end may still be open).
fn edge_finish((_, mut window, mut edge): (Probe, Window, EdgeAcc)) -> Option<f64> {
    if edge.found.is_none() {
        window.finish(&mut |q| edge.feed(q));
    }
    edge.found
}

/// Linear value of the curve at `t`, as `at_time` on the whole curve.
#[derive(Debug, Clone)]
pub(super) struct AtTime {
    t: f64,
    seen: bool,
    /// Last point at or before `t`.
    lo: Option<Point>,
    pub(super) value: Option<f64>,
}

impl AtTime {
    fn new(t: f64) -> Self {
        Self {
            t,
            seen: false,
            lo: None,
            value: None,
        }
    }

    fn feed(&mut self, p: Point) {
        if self.value.is_some() {
            return;
        }
        let t = self.t;
        if !self.seen {
            self.seen = true;
            if t <= p.0 {
                // At or before the first point: its value.
                self.value = Some(p.1);
                return;
            }
        }
        if p.0 <= t {
            self.lo = Some(p);
            return;
        }
        // First point after `t`: the later one of the points at equal times before it.
        let Some((t0, v0)) = self.lo else {
            return;
        };
        let (t1, v1) = p;
        self.value = Some(if t1 <= t0 {
            v1
        } else {
            v0 + (v1 - v0) * (t - t0) / (t1 - t0)
        });
    }

    /// The value; after the curve: its last value; no curve: `NaN`.
    fn finish(&self) -> f64 {
        self.value.or(self.lo.map(|p| p.1)).unwrap_or(f64::NAN)
    }
}

/// The curve cut to `[from, to]` with linear end points, as `window`, point by point.
#[derive(Debug, Clone)]
pub(super) struct Window {
    from: f64,
    to: f64,
    start: AtTime,
    end: AtTime,
    started: bool,
    pub(super) done: bool,
}

impl Window {
    fn new(from: f64, to: f64) -> Self {
        Self {
            from,
            to,
            start: AtTime::new(from),
            end: AtTime::new(to),
            started: false,
            done: false,
        }
    }

    /// Feed a point of the curve; window points go to `out` in order.
    fn feed(&mut self, p: Point, out: &mut dyn FnMut(Point)) {
        if self.done {
            return;
        }
        if !self.started {
            self.start.feed(p);
            if let Some(v) = self.start.value {
                self.started = true;
                out((self.from, v));
            }
        }
        if self.started && p.0 > self.from && p.0 < self.to {
            out(p);
        }
        self.end.feed(p);
        if let Some(v) = self.end.value {
            self.done = true;
            out((self.to, v));
        }
    }

    /// End of the curve: the end points not yet given.
    fn finish(&mut self, out: &mut dyn FnMut(Point)) {
        if !self.started {
            self.started = true;
            out((self.from, self.start.finish()));
        }
        if !self.done {
            self.done = true;
            out((self.to, self.end.finish()));
        }
    }
}

/// Folds and integrals of `stat` over the window points, with the first points of the
/// extremes (`first_time_of` and the time of `i_peak`).
#[derive(Debug, Clone)]
pub(super) struct StatAcc {
    max: f64,
    min: f64,
    integ: f64,
    square: f64,
    prev: Option<Point>,
    /// Index and time of the first point with the current `max` (`min`).
    max_at: Option<(usize, f64)>,
    min_at: Option<(usize, f64)>,
    count: usize,
}

impl Default for StatAcc {
    fn default() -> Self {
        Self {
            max: f64::NEG_INFINITY,
            min: f64::INFINITY,
            integ: 0.0,
            square: 0.0,
            prev: None,
            max_at: None,
            min_at: None,
            count: 0,
        }
    }
}

impl StatAcc {
    fn feed(&mut self, q: Point) {
        let k = self.count;
        self.count += 1;
        let x = q.1;
        // A new extreme moves its first point; an equal value keeps the earlier one. The
        // first `-inf` (`+inf`) point counts for a max (min) that never rose (fell).
        let max = f64::max(self.max, x);
        if max > self.max || (self.max_at.is_none() && x == max) {
            self.max_at = Some((k, q.0));
        }
        self.max = max;
        let min = f64::min(self.min, x);
        if min < self.min || (self.min_at.is_none() && x == min) {
            self.min_at = Some((k, q.0));
        }
        self.min = min;
        if let Some((t0, a)) = self.prev {
            let (t1, b) = q;
            let dt = t1 - t0;
            self.integ += (a + b) / 2.0 * dt;
            // Exact integral of the square of a straight line.
            self.square += (a * a + a * b + b * b) / 3.0 * dt;
        }
        self.prev = Some(q);
    }

    /// Value of `f` over a window of length `span`, and its time as `compute` gives it.
    pub(super) fn value(&self, f: Stat, span: f64) -> (f64, Option<f64>) {
        let (max, min) = (self.max, self.min);
        let v = match f {
            Stat::Max => max,
            Stat::Min => min,
            Stat::Pp => max - min,
            Stat::Integ => self.integ,
            Stat::Peak => max.max(-min),
            Stat::Avg => self.integ / span,
            Stat::Rms => (self.square / span).sqrt(),
        };
        let time = match f {
            Stat::Max => self.max_at.map(|p| p.1),
            Stat::Min => self.min_at.map(|p| p.1),
            // First point with `|value| == v`: a point equal to max or to min.
            Stat::Peak => [
                self.max_at.filter(|_| max.abs() == v),
                self.min_at.filter(|_| min.abs() == v),
            ]
            .into_iter()
            .flatten()
            .min_by_key(|p| p.0)
            .map(|p| p.1),
            Stat::Avg | Stat::Rms | Stat::Pp | Stat::Integ => None,
        };
        (v, time)
    }
}

/// The `n`-th crossing of an edge over the window points, as `crossing`.
#[derive(Debug, Clone)]
pub(super) struct EdgeAcc {
    val: f64,
    dir: Dir,
    n: usize,
    count: usize,
    prev: Option<Point>,
    pub(super) found: Option<f64>,
}

impl EdgeAcc {
    fn new(e: &Edge) -> Self {
        Self {
            val: e.val,
            dir: e.dir,
            n: e.n,
            count: 0,
            prev: None,
            found: None,
        }
    }

    fn feed(&mut self, q: Point) {
        if self.found.is_some() {
            return;
        }
        if let Some((t0, a)) = self.prev {
            let (t1, b) = q;
            let val = self.val;
            let rise = a < val && b >= val;
            let fall = a > val && b <= val;
            let hit = match self.dir {
                Dir::Rise => rise,
                Dir::Fall => fall,
                Dir::Cross => rise || fall,
            };
            if hit {
                self.count += 1;
                if self.count == self.n {
                    self.found = Some(cross_time(t0, a, t1, b, val));
                }
            }
        }
        self.prev = Some(q);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{evaluate, Sig};
    use super::*;
    use lohuwika_core::sim::circuit::Sample;

    /// Small deterministic generator (no dependency): numbers in `[0, 1)`.
    struct Lcg(u64);

    impl Lcg {
        fn next(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            #[allow(clippy::cast_precision_loss, reason = "53 random bits")]
            let x = (self.0 >> 11) as f64;
            x / (1u64 << 53) as f64
        }
    }

    pub(crate) fn sig(probe: Probe) -> Sig {
        Sig {
            text: "s".into(),
            volts: true,
            nets: vec!["a".into()],
            probe,
        }
    }

    pub(crate) fn measure(name: &str, spec: Spec) -> Measure {
        Measure {
            name: name.into(),
            unit: "V".into(),
            line: 1,
            check: Some(super::super::Check {
                min: Some(-0.5),
                max: Some(0.5),
            }),
            spec,
            loc: crate::netlist::SourceLoc::default(),
        }
    }

    /// Every streamable function on windows inside, at and outside the samples.
    fn measures(r: &mut Lcg, end: f64) -> Vec<Measure> {
        let probes = [
            Probe::Diff(1, 0),
            Probe::Diff(1, 2),
            Probe::Column(0),
            Probe::Resistor(2, 0, 1e3),
            Probe::Column(5),
            Probe::Diff(0, 9),
        ];
        let mut out = Vec::new();
        for (k, p) in probes.iter().enumerate() {
            let from = (r.next() * 0.6 - 0.1) * end;
            let to = from + (r.next() * 0.8 + 0.01) * end;
            let windows = [
                (from, to),
                (0.0, end),
                (end * 0.25, end * 0.25 + end / 64.0),
            ];
            for (w, (from, to)) in windows.into_iter().enumerate() {
                for f in [
                    Stat::Max,
                    Stat::Min,
                    Stat::Avg,
                    Stat::Rms,
                    Stat::Pp,
                    Stat::Integ,
                    Stat::Peak,
                ] {
                    let spec = Spec::Stat {
                        f,
                        sig: sig(p.clone()),
                        from,
                        to,
                    };
                    out.push(measure(&format!("s{k}{w}{f:?}"), spec));
                }
                let mut edge = |dir, n| Edge {
                    sig: sig(p.clone()),
                    val: r.next() - 0.5,
                    dir,
                    n,
                };
                let spec = Spec::Trig {
                    trig: edge(Dir::Rise, 1),
                    targ: edge(Dir::Cross, 1 + (k + w) % 4),
                    from,
                    to,
                };
                out.push(measure(&format!("t{k}{w}"), spec));
                let spec = Spec::Trig {
                    trig: edge(Dir::Fall, 2),
                    targ: edge(Dir::Rise, 3),
                    from,
                    to,
                };
                out.push(measure(&format!("u{k}{w}"), spec));
            }
            for at in [-1.0, 0.0, r.next() * end, end, 2.0 * end] {
                let spec = Spec::Find {
                    sig: sig(p.clone()),
                    at,
                };
                out.push(measure(&format!("f{k}{at}"), spec));
            }
            let spec = Spec::Step {
                sig: sig(p.clone()),
                at: r.next() * end,
                span: r.next() * end / 4.0 + 1e-9,
            };
            out.push(measure(&format!("i{k}"), spec));
        }
        out
    }

    /// Curve with steps of random size, repeated times, flat parts and signed zeros.
    fn rows(r: &mut Lcg, n: usize) -> Vec<Vec<f64>> {
        let mut t = 0.0;
        let mut out = Vec::new();
        let mut v = [0.0; 3];
        for k in 0..n {
            if k > 0 && r.next() > 0.1 {
                t += r.next() * 1e-3;
            }
            for x in &mut v {
                let u = r.next();
                *x = if u < 0.1 {
                    *x
                } else if u < 0.15 {
                    -0.0
                } else if u < 0.2 {
                    0.0
                } else {
                    (r.next() - 0.5) * 2.0
                };
            }
            out.push(vec![t, v[0], v[1], v[2]]);
        }
        out
    }

    fn result(rows: &[Vec<f64>]) -> SimResult {
        SimResult {
            samples: rows
                .iter()
                .map(|row| Sample {
                    time: row[0],
                    volts: vec![0.0, row[1], row[2]],
                    amps: vec![row[3]],
                })
                .collect(),
            ..SimResult::default()
        }
    }

    /// Name and verdict, bits of value and time, reason.
    type Bits = (String, Option<u64>, Option<u64>, Option<String>);

    fn bits(o: &[Outcome]) -> Vec<Bits> {
        o.iter()
            .map(|o| {
                (
                    format!("{} {:?}", o.name, o.verdict),
                    o.value.map(f64::to_bits),
                    o.time.map(f64::to_bits),
                    o.reason.clone(),
                )
            })
            .collect()
    }

    fn streamed(measures: &[Measure], rows: &[Vec<f64>]) -> Vec<Outcome> {
        let mut s = Stream::new(measures, 3).expect("streamable");
        for row in rows {
            s.push(row);
        }
        s.finish()
    }

    #[test]
    fn stream_gives_the_bits_of_evaluate() {
        let mut r = Lcg(196);
        for n in [0, 1, 2, 3, 5, 40, 400] {
            for _ in 0..20 {
                let rows = rows(&mut r, n);
                let end = rows.last().map_or(1e-3, |row| row[0].max(1e-3));
                let m = measures(&mut r, end);
                assert_eq!(
                    bits(&streamed(&m, &rows)),
                    bits(&evaluate(&m, &result(&rows)))
                );
            }
        }
    }

    /// LoHuWiKa#220: the same for expressions, also with divisions by zero.
    #[test]
    fn stream_gives_the_bits_of_evaluate_for_expressions() {
        let mut r = Lcg(220);
        let (mut errors, mut values) = (0, 0);
        for n in [0, 1, 2, 5, 40] {
            for _ in 0..40 {
                let rows = rows(&mut r, n);
                let end = rows.last().map_or(1e-3, |row| row[0].max(1e-3));
                let mut m = measures(&mut r, end);
                m.retain(|m| matches!(m.spec, Spec::Stat { .. } | Spec::Find { .. }));
                for (k, m) in m.iter_mut().enumerate() {
                    let text = ["{v(a)*i(r1)-v(b)}", "{i(r1)/v(a)}"][k % 2];
                    let e = crate::expr::parse_expression(text).expect("syntax");
                    let mut f = Formula::new(&e).expect("valid");
                    for s in &mut f.sigs {
                        s.probe = match s.text.as_str() {
                            "v(a)" => Probe::Diff(1, 0),
                            "v(b)" => Probe::Diff(2, 0),
                            _ => Probe::Column(0),
                        };
                    }
                    for s in m.spec.signals_mut() {
                        s.probe = Probe::Formula(Box::new(f.clone()));
                    }
                }
                let all = evaluate(&m, &result(&rows));
                assert_eq!(bits(&streamed(&m, &rows)), bits(&all));
                errors += all.iter().filter(|o| o.error().is_some()).count();
                values += all.iter().filter(|o| o.value.is_some()).count();
            }
        }
        assert!(errors > 100 && values > 100, "{errors} {values}");
    }

    /// LoHuWiKa#273: after an early end too, and no value is invented.
    #[test]
    fn stream_gives_the_bits_of_evaluate_after_an_early_end() {
        use lohuwika_core::sim::circuit::{Circuit, Settings, Waveform};
        use std::slice::from_ref;
        let mut c = Circuit::new();
        c.voltage("a", "0", Waveform::default(), "i(v1)")
            .expect("source");
        c.resistor("a", "0", 1e3).expect("resistor");
        let pattern = Some(lohuwika_core::pattern::PatternSettings::default());
        let ran = Settings {
            stop: 1e-3,
            pattern,
            ..Settings::default()
        };
        let mut report = c.run(&ran).expect("run").pattern;
        let mut r = Lcg(273);
        let (mut cut, mut kept) = (0, 0);
        for n in [1, 2, 5, 40, 400] {
            for _ in 0..20 {
                let rows = rows(&mut r, n);
                let last = rows.last().map_or(0.0, |row| row[0]);
                let mut all = result(&rows);
                // The measurements belong to a run twice as long.
                let m = measures(&mut r, (2.0 * last).max(1e-3));
                let full = evaluate(&m, &all);
                report.as_mut().expect("report").ended_at_s = Some(last);
                all.pattern.clone_from(&report);
                let early = evaluate(&m, &all);
                let mut s = Stream::new(&m, 3).expect("streamable");
                rows.iter().for_each(|row| s.push(row));
                assert_eq!(bits(&s.finish_run(&all)), bits(&early));
                for ((m, full), early) in m.iter().zip(&full).zip(&early) {
                    let late = m.spec.until().is_some_and(|t| t > last + 1e-14);
                    if late {
                        assert!(early.cut_off() && early.value.is_none());
                        assert_eq!(early.verdict, super::super::Verdict::Fail);
                        cut += 1;
                    } else if full.value.is_some() {
                        assert_eq!(bits(from_ref(early)), bits(from_ref(full)));
                        kept += 1;
                    }
                }
            }
        }
        assert!(cut > 1000 && kept > 1000, "{cut} {kept}");
    }

    #[test]
    fn peak_time_is_the_first_point_at_max_or_min() {
        // |v| = 1 first at t = 1 (min -1), then at t = 2 (max 1); and the mirror.
        for (rows, want) in [
            (
                vec![
                    vec![0.0, 0.5, 0.0, 0.0],
                    vec![1.0, -1.0, 0.0, 0.0],
                    vec![2.0, 1.0, 0.0, 0.0],
                    vec![3.0, 0.0, 0.0, 0.0],
                ],
                1.0,
            ),
            (
                vec![
                    vec![0.0, 0.5, 0.0, 0.0],
                    vec![1.0, 1.0, 0.0, 0.0],
                    vec![2.0, -1.0, 0.0, 0.0],
                    vec![3.0, 0.0, 0.0, 0.0],
                ],
                1.0,
            ),
        ] {
            let spec = Spec::Stat {
                f: Stat::Peak,
                sig: sig(Probe::Diff(1, 0)),
                from: 0.0,
                to: 3.0,
            };
            let m = [measure("p", spec)];
            let o = streamed(&m, &rows);
            assert_eq!((o[0].value, o[0].time), (Some(1.0), Some(want)));
            assert_eq!(bits(&o), bits(&evaluate(&m, &result(&rows))));
        }
    }

    #[test]
    fn restart_forgets_the_rows_before() {
        let mut r = Lcg(7);
        let (a, b) = (rows(&mut r, 50), rows(&mut r, 60));
        let m = measures(&mut r, 0.02);
        let mut s = Stream::new(&m, 3).expect("streamable");
        for row in &a {
            s.push(row);
        }
        s.restart();
        for row in &b {
            s.push(row);
        }
        assert_eq!(bits(&s.finish()), bits(&evaluate(&m, &result(&b))));
        // A wrong evaluator is found: the rows of `a` give other values.
        assert_ne!(bits(&streamed(&m, &a)), bits(&evaluate(&m, &result(&b))));
    }

    #[test]
    fn duty_is_refused_with_e1073() {
        let mut m = measure(
            "pwm",
            Spec::Duty {
                sig: sig(Probe::Diff(1, 0)),
                val: 1.0,
                from: 0.0,
                to: 1.0,
            },
        );
        m.loc.file = "d.cir".into();
        m.loc.line = 4;
        let e = Stream::new(
            &[
                measure(
                    "x",
                    Spec::Find {
                        sig: sig(Probe::Diff(1, 0)),
                        at: 0.0,
                    },
                ),
                m,
            ],
            3,
        )
        .expect_err("duty needs the whole run");
        assert_eq!(
            e.format(),
            "d.cir:4: error E1073: .meas pwm: needs the whole run, not with --record none"
        );
    }
}
