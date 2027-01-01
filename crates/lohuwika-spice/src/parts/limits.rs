// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Range in which a part works (LoHuWiKa#177, library/SPEC.md section 6.2), checked on the
//! rows of a run.
//!
//! The check reads the rows only. The solver, its steps and its results do not change.

use lohuwika_core::sim::circuit::{Circuit, OperatingPoint, Sample};

use crate::expr::{evaluate, ControlKind, Instr, OpCode, Tape};

/// A value counts as outside from this relative distance on: rounding of the solver at
/// exactly the limit is no violation.
const ROUNDING: f64 = 1e-9;

/// The same for a limit of 0: voltages in V, everything else. The solver connects every node to
/// ground with 1 TOhm, so a pin at 0 V is some nanovolts away from it (LoHuWiKa#260).
const ZERO_VOLTS: f64 = 1e-6;
const ZERO_OTHER: f64 = 1e-9;

/// One limit of one part instance.
#[derive(Debug, Clone, PartialEq)]
pub struct PartLimit {
    /// Flattened instance name.
    pub instance: String,
    /// Part id.
    pub part: String,
    /// `damage` or `malfunction`.
    pub effect: String,
    /// Name in the part file, or `<pin>.<key>`.
    pub name: String,
    /// Unit of the value and the limits.
    pub unit: String,
    /// Lowest allowed value.
    pub min: Option<f64>,
    /// Highest allowed value.
    pub max: Option<f64>,
    /// Violations up to this time in s do not count.
    pub min_time: f64,
    /// Text for the user.
    pub message: Option<String>,
    pub(crate) value: Tape,
    pub(crate) when: Option<Tape>,
}

impl PartLimit {
    /// The limit is the end of the data of a curve with `extrapolation = "error"`.
    #[must_use]
    pub fn is_curve_range(&self) -> bool {
        self.name.starts_with(super::expand::CURVE_RANGE)
    }

    /// The value or a limit is not a number: nothing shows that the part works (LoHuWiKa#318).
    fn is_undefined(&self, x: f64) -> bool {
        x.is_nan() || self.min.is_some_and(f64::is_nan) || self.max.is_some_and(f64::is_nan)
    }

    /// Distance of `x` from the allowed range, 0 inside. Without a number it is infinite.
    fn beyond(&self, x: f64) -> f64 {
        if self.is_undefined(x) {
            return f64::INFINITY;
        }
        let above = |over: f64, limit: f64| {
            let rounding = match (limit == 0.0, self.unit.as_str()) {
                (false, _) => limit.abs() * ROUNDING,
                (true, "V") => ZERO_VOLTS,
                (true, _) => ZERO_OTHER,
            };
            if over > rounding {
                over
            } else {
                0.0
            }
        };
        let high = self.max.map_or(0.0, |m| above(x - m, m));
        let low = self.min.map_or(0.0, |m| above(m - x, m));
        high.max(low)
    }

    /// The limit on the side of `x`.
    fn side(&self, x: f64) -> f64 {
        match (self.min, self.max) {
            (Some(min), Some(max)) if x < max => min,
            (Some(min), None) => min,
            (_, max) => max.unwrap_or(0.0),
        }
    }

    /// The limit that a violation with the worst value `x` names, and whether it is the lowest
    /// allowed value. Without a number: the limit that is none, else the highest.
    fn violated(&self, x: f64) -> (f64, bool) {
        if !self.is_undefined(x) {
            let limit = self.side(x);
            return (limit, x < limit);
        }
        match (self.min, self.max) {
            (Some(min), None) => (min, true),
            (Some(min), Some(max)) if min.is_nan() && !max.is_nan() => (min, true),
            (_, max) => (max.unwrap_or(0.0), false),
        }
    }
}

/// A limit that the run violated.
#[derive(Debug, Clone, PartialEq)]
pub struct LimitViolation {
    /// Flattened instance name.
    pub instance: String,
    /// Part id.
    pub part: String,
    /// `damage` or `malfunction`.
    pub effect: String,
    /// Name of the limit.
    pub name: String,
    /// Unit of `worst` and `limit`.
    pub unit: String,
    /// Value furthest outside. NaN: the value was not a number.
    pub worst: f64,
    /// Time of `worst` in s.
    pub worst_at: f64,
    /// The limit that `worst` violates. NaN: the limit is not a number.
    pub limit: f64,
    /// `limit` is the lowest allowed value, not the highest.
    pub below: bool,
    /// Start of the first violation on the side of `worst` in s.
    pub first: f64,
    /// Total time outside in s.
    pub outside: f64,
    /// Text of the part file for the user.
    pub message: Option<String>,
}

/// Tape with the columns of its controls in a [`LimitCheck`] row. The last column holds 0 V.
struct Probe<'a> {
    tape: &'a Tape,
    columns: Vec<usize>,
    /// Columns `a`, `b` of a tape that is only `row[a] - row[b]`.
    pair: Option<(usize, usize)>,
}

impl<'a> Probe<'a> {
    fn new(tape: &'a Tape, circuit: &Circuit, currents: &[String]) -> Self {
        let nodes = circuit.node_names();
        let zero = nodes.len() + currents.len();
        let column = |kind: &ControlKind, name: &str| match kind {
            ControlKind::Time => Some(0),
            ControlKind::Node => {
                let net = circuit.canonical(name);
                // Node 0 is ground, column 0 the time.
                nodes.iter().position(|n| n == net).filter(|k| *k > 0)
            }
            ControlKind::Current => currents
                .iter()
                .position(|c| c == name)
                .map(|k| nodes.len() + k),
        };
        let columns: Vec<usize> = tape
            .controls
            .iter()
            .map(|c| column(&c.kind, &c.name).unwrap_or(zero))
            .collect();
        let mut probe = Self {
            tape,
            columns,
            pair: None,
        };
        if let Some((a, b, [])) = difference(&probe, zero) {
            probe.pair = Some((a, b));
        }
        probe
    }

    fn value(&self, row: &[f64]) -> f64 {
        if let Some((a, b)) = self.pair {
            return row[a] - row[b];
        }
        let controls: Vec<f64> = self.columns.iter().map(|&k| row[k]).collect();
        evaluate::<f64>(self.tape, &controls)
    }
}

/// The columns `a` and `b` of a tape that starts with `row[a]` or `row[a] - row[b]`, and the
/// rest of its operations. `zero`: the column that holds 0 V.
fn difference<'t>(probe: &Probe<'t>, zero: usize) -> Option<(usize, usize, &'t [Instr])> {
    let code = probe.tape.code.as_slice();
    let column = |i: &Instr| probe.columns[i.arg as usize];
    match code {
        [a, b, op, rest @ ..]
            if (a.op, b.op, op.op) == (OpCode::Control, OpCode::Control, OpCode::Sub) =>
        {
            Some((column(a), column(b), rest))
        }
        [a, rest @ ..] if a.op == OpCode::Control => Some((column(a), zero, rest)),
        _ => None,
    }
}

/// Condition `row[a] - row[b] > level`, or `<` with `less`.
#[derive(Debug, Clone, Copy)]
struct Level {
    a: usize,
    b: usize,
    level: f64,
    less: bool,
}

impl Level {
    /// `None`: another condition.
    fn new(probe: &Probe<'_>, zero: usize) -> Option<Self> {
        let (a, b, rest) = difference(probe, zero)?;
        let [c, op] = rest else { return None };
        let less = match (c.op, op.op) {
            (OpCode::Const, OpCode::Gt) => false,
            (OpCode::Const, OpCode::Lt) => true,
            _ => return None,
        };
        let level = probe.tape.constants[c.arg as usize];
        Some(Self { a, b, level, less })
    }

    fn holds(&self, row: &[f64]) -> bool {
        let x = row[self.a] - row[self.b];
        if self.less {
            x < self.level
        } else {
            x > self.level
        }
    }
}

/// Fast look at a limit: nothing to do while `low <= row[a] - row[b] <= high` or while its
/// condition does not hold. Nearly every limit is a voltage, a difference of two or the magnitude
/// of a current, and nearly every row is inside.
#[derive(Debug, Clone, Copy)]
struct Quick {
    a: usize,
    b: usize,
    low: f64,
    high: f64,
    when: Option<Level>,
    /// Number of the limit.
    k: usize,
    /// The value was outside in the row before.
    open: bool,
}

impl Quick {
    /// `zero`: the column that holds 0 V.
    fn new(k: usize, w: &Watch<'_>, zero: usize) -> Self {
        let l = w.limit;
        let low = l.min.unwrap_or(f64::NEG_INFINITY);
        let high = l.max.unwrap_or(f64::INFINITY);
        let (a, b, low, high) = match difference(&w.value, zero) {
            Some((a, b, [])) => (a, b, low, high),
            Some((a, b, [op])) if op.op == OpCode::Abs && l.min.is_none() => (a, b, -high, high),
            // Any other expression: always a full look.
            _ => (zero, zero, f64::INFINITY, f64::NEG_INFINITY),
        };
        Self {
            a,
            b,
            low,
            high,
            when: w.level,
            k,
            open: false,
        }
    }

    fn inside(&self, row: &[f64]) -> bool {
        let x = row[self.a] - row[self.b];
        // No branch: this runs for every limit in every row.
        (x >= self.low) & (x <= self.high)
    }

    /// Nothing to do for `row`.
    fn quiet(&self, row: &[f64]) -> bool {
        !self.open && (self.inside(row) || self.when.is_some_and(|w| !w.holds(row)))
    }
}

/// Value furthest outside: distance, value, time.
type Worst = (f64, f64, f64);

/// Place in [`Stretch::sides`] of a value or limit that is not a number.
const UNDEFINED: usize = 2;

/// One uninterrupted time outside.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    start: f64,
    /// First time below the lowest value, above the highest (LoHuWiKa#277) and
    /// [without a number](UNDEFINED).
    sides: [Option<f64>; 3],
    worst: Worst,
}

#[derive(Debug, Clone, Default)]
struct State {
    now: Option<Stretch>,
    /// As [`Stretch::sides`], of the times that count.
    first: [Option<f64>; 3],
    worst: Option<Worst>,
    outside: f64,
}

impl State {
    /// The time outside ends at `t`.
    fn close(&mut self, min_time: f64, t: f64) {
        let Some(s) = self.now.take() else { return };
        let length = t - s.start;
        if min_time > 0.0 && length <= min_time {
            return;
        }
        for (first, side) in self.first.iter_mut().zip(s.sides) {
            *first = first.or(side);
        }
        self.outside += length;
        if self.worst.map_or(true, |w| s.worst.0 > w.0) {
            self.worst = Some(s.worst);
        }
    }
}

/// One limit with its expressions and its state.
struct Watch<'a> {
    limit: &'a PartLimit,
    value: Probe<'a>,
    when: Option<Probe<'a>>,
    /// `when` as a [`Level`], if it is one.
    level: Option<Level>,
    state: State,
}

impl Watch<'_> {
    /// Full look at `row` after the row `before`; a straight line between the two. Returns
    /// whether the value is outside.
    fn look(&mut self, before: Option<&[f64]>, row: &[f64]) -> bool {
        let l = self.limit;
        let counts = |row: &[f64]| match (&self.level, &self.when) {
            (Some(level), _) => level.holds(row),
            (None, Some(when)) => when.value(row) != 0.0,
            (None, None) => true,
        };
        let t = row[0];
        let x = self.value.value(row);
        let distance = l.beyond(x);
        // Time at which the value crosses the limit between the two rows.
        // Without a number there is no line: the time of this row.
        let crossing = |before: &[f64], outside: f64, x0: f64| {
            if l.is_undefined(x) || l.is_undefined(x0) {
                return t;
            }
            let share = ((l.side(outside) - x0) / (x - x0)).clamp(0.0, 1.0);
            before[0] + share * (t - before[0])
        };
        let s = &mut self.state;
        if distance > 0.0 && counts(row) {
            let worst = (distance, x, t);
            let start = || match before.filter(|b| counts(b)) {
                Some(b) => crossing(b, x, self.value.value(b)),
                None => t,
            };
            let side = if l.is_undefined(x) {
                UNDEFINED
            } else {
                usize::from(x >= l.side(x))
            };
            if let Some(now) = &mut s.now {
                if distance > now.worst.0 {
                    now.worst = worst;
                }
                // The value can jump from one side to the other.
                now.sides[side].get_or_insert_with(start);
            } else {
                let start = start();
                let mut sides = [None; 3];
                sides[side] = Some(start);
                s.now = Some(Stretch {
                    start,
                    sides,
                    worst,
                });
            }
        } else if s.now.is_some() {
            let end = match before.filter(|_| counts(row)) {
                Some(b) => {
                    let x0 = self.value.value(b);
                    crossing(b, x0, x0)
                }
                None => t,
            };
            s.close(l.min_time, end);
        }
        s.now.is_some()
    }
}

/// Checks the rows of a run against the limits of its parts.
pub struct LimitCheck<'a> {
    /// Limits without a [`Level`], which are inside in nearly every row, and those with one,
    /// which may be outside for a long time while it does not hold.
    always: Vec<Quick>,
    sometimes: Vec<Quick>,
    watches: Vec<Watch<'a>>,
    /// Number of limits whose value was outside in the row before.
    open: usize,
    currents: Vec<String>,
    /// This row and the one before, each with a last column 0; empty: no row yet.
    row: Vec<f64>,
    before: Vec<f64>,
}

impl<'a> LimitCheck<'a> {
    /// Check for rows `time, node voltages without ground, probed currents` of `circuit`.
    #[must_use]
    pub fn new(limits: &'a [PartLimit], circuit: &Circuit) -> Self {
        let currents = circuit.current_names();
        let zero = circuit.node_names().len() + currents.len();
        let probe = |t| Probe::new(t, circuit, &currents);
        let watches: Vec<Watch<'a>> = limits
            .iter()
            .map(|limit| {
                let when = limit.when.as_ref().map(probe);
                Watch {
                    limit,
                    value: probe(&limit.value),
                    level: when.as_ref().and_then(|w| Level::new(w, zero)),
                    when,
                    state: State::default(),
                }
            })
            .collect();
        let quick = watches.iter().enumerate();
        let (always, sometimes) = quick
            .map(|(k, w)| Quick::new(k, w, zero))
            .partition(|q| q.when.is_none());
        Self {
            always,
            sometimes,
            watches,
            open: 0,
            currents,
            row: Vec::new(),
            before: Vec::new(),
        }
    }

    /// Use one row.
    pub fn row(&mut self, row: &[f64]) {
        std::mem::swap(&mut self.row, &mut self.before);
        self.row.clear();
        self.row.extend_from_slice(row);
        self.row.push(0.0);
        let row = self.row.as_slice();
        let before = (!self.before.is_empty()).then_some(self.before.as_slice());
        let calm = self.open == 0 && self.always.iter().fold(true, |all, q| all & q.inside(row));
        let always = self.always.iter_mut().filter(|_| !calm);
        for q in always.chain(&mut self.sometimes) {
            if !q.quiet(row) {
                self.open -= usize::from(q.open);
                q.open = self.watches[q.k].look(before, row);
                self.open += usize::from(q.open);
            }
        }
    }

    /// Use an operating point, as a run of one row at 0 s that lasts longer than any
    /// `min_time`.
    pub fn operating_point(&mut self, op: &OperatingPoint) {
        let amps = |name: &String| {
            let hit = op.currents.iter().find(|(n, _)| n == name);
            hit.map_or(0.0, |(_, a)| *a)
        };
        let row: Vec<f64> = std::iter::once(0.0)
            .chain(op.voltages.iter().map(|(_, v)| *v))
            .chain(self.currents.iter().map(amps))
            .collect();
        self.lasting(&row);
    }

    /// Use a point of a sweep, as [`operating_point`](Self::operating_point).
    pub fn sweep_point(&mut self, s: &Sample) {
        let nodes = s.volts.iter().skip(1);
        let row: Vec<f64> = std::iter::once(&0.0)
            .chain(nodes)
            .chain(&s.amps)
            .copied()
            .collect();
        self.lasting(&row);
    }

    /// A state that lasts: longer than any `min_time`.
    fn lasting(&mut self, row: &[f64]) {
        self.row(row);
        for w in &mut self.watches {
            w.state.close(0.0, 0.0);
        }
    }

    /// Forget every row: the run starts again.
    pub fn restart(&mut self) {
        self.row.clear();
        self.before.clear();
        self.open = 0;
        for q in self.always.iter_mut().chain(&mut self.sometimes) {
            q.open = false;
        }
        for w in &mut self.watches {
            w.state = State::default();
        }
    }

    /// Violated limits, sorted by their first time.
    #[must_use]
    pub fn finish(self) -> Vec<LimitViolation> {
        let mut found = Vec::new();
        let end = self.row.first().copied().unwrap_or(0.0);
        for w in self.watches {
            let (l, mut s) = (w.limit, w.state);
            s.close(l.min_time, end);
            let Some((_, worst, worst_at)) = s.worst else {
                continue;
            };
            let (limit, below) = l.violated(worst);
            let side = if l.is_undefined(worst) {
                UNDEFINED
            } else {
                usize::from(!below)
            };
            let first = s.first[side].unwrap_or(worst_at);
            found.push(LimitViolation {
                instance: l.instance.clone(),
                part: l.part.clone(),
                effect: l.effect.clone(),
                name: l.name.clone(),
                unit: l.unit.clone(),
                // The sign of a NaN depends on the processor: never `-nan`.
                worst: if worst.is_nan() { f64::NAN } else { worst },
                worst_at,
                limit,
                below,
                first,
                outside: s.outside,
                message: l.message.clone(),
            });
        }
        found.sort_by(|a, b| a.first.total_cmp(&b.first));
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn limit(unit: &str, min: Option<f64>, max: Option<f64>) -> PartLimit {
        PartLimit {
            instance: String::new(),
            part: String::new(),
            effect: String::new(),
            name: "v".to_owned(),
            unit: unit.to_owned(),
            min,
            max,
            min_time: 0.0,
            message: None,
            value: Tape::default(),
            when: None,
        }
    }

    #[test]
    fn rounding_at_the_limit_is_no_violation() {
        // Relative 1e-9 of 100 is 1e-7.
        let l = limit("V", Some(-100.0), Some(100.0));
        for x in [100.0, 100.000_000_05, -100.000_000_05] {
            assert_eq!(l.beyond(x), 0.0, "{x}");
        }
        for x in [100.000_001, -100.000_001] {
            assert!((l.beyond(x) - 1e-6).abs() < 1e-12, "{x}");
        }
    }

    #[test]
    fn a_limit_of_zero_has_an_absolute_margin_by_unit() {
        // 1 uV for volts, 1e-9 for everything else.
        let volts = limit("V", None, Some(0.0));
        assert_eq!(volts.beyond(1e-6), 0.0);
        assert_eq!(volts.beyond(2e-6), 2e-6);
        let amps = limit("A", Some(0.0), None);
        assert_eq!(amps.beyond(-1e-9), 0.0);
        assert_eq!(amps.beyond(-2e-9), 2e-9);
    }

    #[test]
    fn a_value_or_limit_that_is_no_number_is_outside() {
        assert_eq!(limit("V", None, Some(1.0)).beyond(f64::NAN), f64::INFINITY);
        assert_eq!(limit("V", Some(f64::NAN), None).beyond(0.0), f64::INFINITY);
        assert_eq!(limit("V", None, None).beyond(1e30), 0.0);
    }

    #[test]
    fn a_violation_names_the_limit_on_its_side() {
        let both = limit("V", Some(1.0), Some(5.0));
        assert_eq!(both.violated(0.0), (1.0, true));
        assert_eq!(both.violated(9.0), (5.0, false));
        // Without a number: the limit that is none, else the highest.
        assert_eq!(both.violated(f64::NAN), (5.0, false));
        assert_eq!(limit("V", Some(1.0), None).violated(f64::NAN), (1.0, true));
        let (value, below) = limit("V", Some(f64::NAN), Some(5.0)).violated(0.0);
        assert!(value.is_nan() && below);
    }

    #[test]
    fn a_time_outside_counts_only_when_longer_than_min_time() {
        let stretch = Stretch {
            start: 1.0,
            sides: [None, Some(1.0), None],
            worst: (0.5, 5.5, 1.0),
        };
        let mut state = State {
            now: Some(stretch),
            ..State::default()
        };
        // Exactly min_time: not counted.
        state.close(2.0, 3.0);
        assert!(state.now.is_none() && state.worst.is_none() && state.outside == 0.0);
        state.now = Some(stretch);
        state.close(2.0, 3.5);
        assert_eq!((state.outside, state.worst), (2.5, Some((0.5, 5.5, 1.0))));
        assert_eq!(state.first, [None, Some(1.0), None]);
    }
}
