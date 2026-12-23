// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! First row at which a `.check` is sure to fail, while the run goes (LoHuWiKa#197).

use super::stream::Item;
use super::{Check, Measure, Spec, Stat};

/// Watches the `.check` lines on the rows of a run (as [`Stream`](super::Stream)).
///
/// `max`, `min`, `pp` and `i_peak` can fail at any row, the others at the end of their window or
/// when their value is known. `duty`, spectra, a value that stays undefined and a window up to
/// the end of the run are known only after the last row: no row fails here.
///
/// ```
/// use lohuwika_spice::import::{build_simulation, ImportOptions};
/// use lohuwika_spice::measure::Watch;
/// use lohuwika_spice::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};
///
/// let deck = read_spice_text(
///     "t\nV1 a 0 pwl(0 0 1m 1)\nR1 a 0 1k\n.tran 1u 1m\n.meas tran va max v(a)\n.check va max=0.5\n.end\n",
///     ".",
///     "m.cir",
///     &ReadOptions::default(),
/// );
/// let sim = build_simulation(&flatten(&deck, &FlattenOptions::default()), &ImportOptions::default())
///     .expect("valid netlist");
/// let mut watch = Watch::new(&sim.measures, sim.circuit.node_names().len());
/// let mut first = None;
/// sim.circuit
///     .run_rows(&sim.settings, &mut |row| {
///         if watch.fails(row) {
///             first.get_or_insert(row[0]);
///         }
///     })
///     .expect("run");
/// assert!((first.expect("fails") - 0.5e-3).abs() < 2e-6);
/// ```
#[derive(Debug, Clone)]
pub struct Watch {
    nodes: usize,
    specs: Vec<(Check, Spec)>,
    items: Vec<Item>,
}

impl Watch {
    /// Watch the checks of `measures` on rows of a circuit with `nodes` node names (ground
    /// included).
    #[must_use]
    pub fn new(measures: &[Measure], nodes: usize) -> Self {
        let specs = measures.iter().filter(|m| Item::streams(&m.spec));
        let specs = specs.filter_map(|m| Some((m.check?, m.spec.clone())));
        let mut watch = Self {
            nodes,
            specs: specs.collect(),
            items: Vec::new(),
        };
        watch.restart();
        watch
    }

    /// Use one row; whether a check is now sure to fail.
    pub fn fails(&mut self, row: &[f64]) -> bool {
        let mut fails = false;
        for ((check, _), item) in self.specs.iter().zip(&mut self.items) {
            item.feed(row, self.nodes);
            fails |= item.fails(check);
        }
        fails
    }

    /// Forget every row: the run starts again.
    pub fn restart(&mut self) {
        self.items = self.specs.iter().map(|(_, s)| Item::new(s)).collect();
    }
}

impl Item {
    /// Whether no further row can make `check` pass.
    fn fails(&self, check: &Check) -> bool {
        let wrong = |v: f64| !(v.is_finite() && check.holds(v));
        match self {
            Item::Stat {
                f,
                span,
                window,
                acc,
                ..
            } => {
                let value = || acc.value(*f, *span).0;
                if window.done {
                    return wrong(value());
                }
                match f {
                    // They only grow (`min`: only falls).
                    Stat::Max | Stat::Pp | Stat::Peak => check.max.is_some_and(|m| value() > m),
                    Stat::Min => check.min.is_some_and(|m| value() < m),
                    Stat::Avg | Stat::Rms | Stat::Integ => false,
                }
            }
            Item::Find { at, .. } => at.value.is_some_and(wrong),
            Item::Trig { trig, targ } => match (trig.2.found, targ.2.found) {
                (Some(a), Some(b)) => wrong(b - a),
                (None, _) if trig.1.done => true,
                (_, None) => targ.1.done,
                (None, Some(_)) => false,
            },
            Item::Step { before, after, .. } => {
                let mean = |(span, _, acc): &(f64, _, super::stream::StatAcc)| {
                    acc.value(Stat::Avg, *span).0
                };
                after.1.done && wrong(mean(after) - mean(before))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::stream::tests::{measure, sig};
    use super::super::{Dir, Edge, Probe};
    use super::*;

    /// First row, from 0, at which the check fails on the curve `v`, one row per second.
    fn first(spec: Spec, min: Option<f64>, max: Option<f64>, v: &[f64]) -> Option<usize> {
        let mut m = measure("m", spec);
        m.check = Some(Check { min, max });
        let mut w = Watch::new(&[m], 2);
        let rows = |w: &mut Watch| {
            let mut rows = v.iter().enumerate();
            rows.position(|(k, v)| w.fails(&[f64::from(k as u32), *v]))
        };
        let found = rows(&mut w);
        // Again from the start: the same.
        w.restart();
        assert_eq!(rows(&mut w), found);
        found
    }

    fn stat(f: Stat, from: f64, to: f64) -> Spec {
        let sig = sig(Probe::Diff(1, 0));
        Spec::Stat { f, sig, from, to }
    }

    const V: [f64; 7] = [0.0, 1.0, 3.0, -4.0, 0.0, 0.0, 0.0];

    #[test]
    fn extremes_fail_at_the_row_that_leaves_the_limit() {
        for (f, max, row) in [
            (Stat::Max, 2.0, 2),
            (Stat::Pp, 5.0, 3),
            (Stat::Peak, 3.5, 3),
        ] {
            assert_eq!(first(stat(f, 0.0, 6.0), None, Some(max), &V), Some(row));
            assert_eq!(first(stat(f, 0.0, 6.0), None, Some(9.0), &V), None);
        }
        assert_eq!(
            first(stat(Stat::Min, 0.0, 6.0), Some(-1.0), None, &V),
            Some(3)
        );
        // Before the window nothing counts.
        assert_eq!(first(stat(Stat::Max, 3.5, 6.0), None, Some(2.0), &V), None);
    }

    #[test]
    fn a_window_value_fails_after_the_window() {
        assert_eq!(
            first(stat(Stat::Avg, 0.0, 2.0), None, Some(1.0), &V),
            Some(3)
        );
        assert_eq!(first(stat(Stat::Avg, 0.0, 2.0), None, Some(2.0), &V), None);
        // `max` below its lower limit, too.
        assert_eq!(
            first(stat(Stat::Max, 0.0, 2.0), Some(5.0), None, &V),
            Some(3)
        );
        // A window up to the last row is open to the end.
        assert_eq!(first(stat(Stat::Avg, 0.0, 6.0), Some(5.0), None, &V), None);
    }

    #[test]
    fn points_and_times_fail_when_they_are_known() {
        let find = Spec::Find {
            sig: sig(Probe::Diff(1, 0)),
            at: 1.5,
        };
        assert_eq!(first(find.clone(), Some(2.5), None, &V), Some(2));
        assert_eq!(first(find, Some(1.5), None, &V), None);
        let edge = |val, dir| Edge {
            sig: sig(Probe::Diff(1, 0)),
            val,
            dir,
            n: 1,
        };
        let trig = |val, to| Spec::Trig {
            trig: edge(0.5, Dir::Rise),
            targ: edge(val, Dir::Fall),
            from: 0.0,
            to,
        };
        assert_eq!(first(trig(0.5, 6.0), None, Some(1.0), &V), Some(3));
        assert_eq!(first(trig(0.5, 6.0), None, Some(3.0), &V), None);
        // Never reached: known after the window.
        assert_eq!(first(trig(-9.0, 4.0), None, Some(3.0), &V), Some(5));
    }
}
