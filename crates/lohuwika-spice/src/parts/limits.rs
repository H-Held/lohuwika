// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Range in which a part works (LoHuWiKa#177, library/SPEC.md section 6.2), checked on the
//! rows of a run.
//!
//! The check reads the rows only. The solver, its steps and its results do not change.

use lohuwika_core::sim::circuit::{Circuit, OperatingPoint};

use crate::expr::{evaluate, ControlKind, Tape};

/// A value counts as outside from this relative distance on: rounding of the solver at
/// exactly the limit is no violation.
const ROUNDING: f64 = 1e-9;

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
    /// Distance of `x` from the allowed range, 0 inside.
    fn beyond(&self, x: f64) -> f64 {
        let above = |over: f64, limit: f64| {
            if over > limit.abs() * ROUNDING {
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
    /// Value furthest outside.
    pub worst: f64,
    /// Time of `worst` in s.
    pub worst_at: f64,
    /// The limit that `worst` violates.
    pub limit: f64,
    /// `limit` is the lowest allowed value, not the highest.
    pub below: bool,
    /// Start of the first violation in s.
    pub first: f64,
    /// Total time outside in s.
    pub outside: f64,
    /// Text of the part file for the user.
    pub message: Option<String>,
}

/// Where a tape finds a value in a row.
#[derive(Debug, Clone, Copy)]
enum Column {
    Row(usize),
    /// Ground.
    Zero,
}

/// Tape with the columns of its controls.
struct Probe<'a> {
    tape: &'a Tape,
    columns: Vec<Column>,
}

impl<'a> Probe<'a> {
    fn new(tape: &'a Tape, circuit: &Circuit, currents: &[String]) -> Self {
        let nodes = circuit.node_names();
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
        let columns = tape
            .controls
            .iter()
            .map(|c| column(&c.kind, &c.name).map_or(Column::Zero, Column::Row))
            .collect();
        Self { tape, columns }
    }

    fn value(&self, row: &[f64], controls: &mut Vec<f64>) -> f64 {
        controls.clear();
        controls.extend(self.columns.iter().map(|c| match c {
            Column::Row(k) => row.get(*k).copied().unwrap_or(0.0),
            Column::Zero => 0.0,
        }));
        evaluate::<f64>(self.tape, controls)
    }
}

/// Value furthest outside: distance, value, time.
type Worst = (f64, f64, f64);

/// One uninterrupted time outside.
#[derive(Debug, Clone, Copy)]
struct Stretch {
    start: f64,
    worst: Worst,
}

#[derive(Debug, Clone, Default)]
struct State {
    /// Row before: time, value, whether the limit counted.
    last: Option<(f64, f64, bool)>,
    now: Option<Stretch>,
    first: Option<f64>,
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
        self.first.get_or_insert(s.start);
        self.outside += length;
        if self.worst.map_or(true, |w| s.worst.0 > w.0) {
            self.worst = Some(s.worst);
        }
    }

    /// Value `x` at `t`; straight line from the row before.
    fn feed(&mut self, l: &PartLimit, t: f64, x: f64, counts: bool) {
        let distance = l.beyond(x);
        // Share of the way from `inside` to `outside` at which the value leaves the range.
        let leaves = |inside: f64, outside: f64| {
            ((l.side(outside) - inside) / (outside - inside)).clamp(0.0, 1.0)
        };
        if counts && distance > 0.0 {
            let start = match self.last {
                Some((t0, x0, true)) if self.now.is_none() => t0 + leaves(x0, x) * (t - t0),
                _ => t,
            };
            let s = self.now.get_or_insert(Stretch {
                start,
                worst: (distance, x, t),
            });
            if distance > s.worst.0 {
                s.worst = (distance, x, t);
            }
        } else if self.now.is_some() {
            let end = match self.last {
                Some((t0, x0, _)) if counts => t - leaves(x, x0) * (t - t0),
                _ => t,
            };
            self.close(l.min_time, end);
        }
        self.last = Some((t, x, counts));
    }
}

/// Checks the rows of a run against the limits of its parts.
pub struct LimitCheck<'a> {
    limits: &'a [PartLimit],
    probes: Vec<(Probe<'a>, Option<Probe<'a>>)>,
    states: Vec<State>,
    currents: Vec<String>,
    controls: Vec<f64>,
}

impl<'a> LimitCheck<'a> {
    /// Check for rows `time, node voltages without ground, probed currents` of `circuit`.
    #[must_use]
    pub fn new(limits: &'a [PartLimit], circuit: &Circuit) -> Self {
        let currents = circuit.current_names();
        let probe = |t| Probe::new(t, circuit, &currents);
        Self {
            limits,
            probes: limits
                .iter()
                .map(|l| (probe(&l.value), l.when.as_ref().map(probe)))
                .collect(),
            states: vec![State::default(); limits.len()],
            currents,
            controls: Vec::new(),
        }
    }

    /// Use one row.
    pub fn row(&mut self, row: &[f64]) {
        let Some(&t) = row.first() else { return };
        for ((l, (value, when)), s) in self.limits.iter().zip(&self.probes).zip(&mut self.states) {
            let x = value.value(row, &mut self.controls);
            let counts = when
                .as_ref()
                .map_or(true, |w| w.value(row, &mut self.controls) != 0.0);
            s.feed(l, t, x, counts);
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
        self.row(&row);
        // This state lasts: longer than any `min_time`.
        self.states.iter_mut().for_each(|s| s.close(0.0, 0.0));
    }

    /// Forget every row: the run starts again.
    pub fn restart(&mut self) {
        self.states.fill(State::default());
    }

    /// Violated limits, sorted by their first time.
    #[must_use]
    pub fn finish(self) -> Vec<LimitViolation> {
        let mut found = Vec::new();
        for (l, mut s) in self.limits.iter().zip(self.states) {
            if let Some((t, ..)) = s.last {
                s.close(l.min_time, t);
            }
            let (Some(first), Some((_, worst, worst_at))) = (s.first, s.worst) else {
                continue;
            };
            let limit = l.side(worst);
            found.push(LimitViolation {
                instance: l.instance.clone(),
                part: l.part.clone(),
                effect: l.effect.clone(),
                name: l.name.clone(),
                unit: l.unit.clone(),
                worst,
                worst_at,
                limit,
                below: worst < limit,
                first,
                outside: s.outside,
                message: l.message.clone(),
            });
        }
        found.sort_by(|a, b| a.first.total_cmp(&b.first));
        found
    }
}
