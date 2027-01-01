// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! DC sweep `.dc <source> <start> <stop> <incr> [<source2> ...]` (LoHuWiKa#064). Format:
//! `docs/api/dc-sweep.md`.

use super::diagnostic::{fail, Result};
use super::temperature::temperature_problem;
use super::values::number;
use super::Importer;
use crate::netlist::{Directive, SourceLoc};

/// Most points of one `.dc` line (E1042).
pub const MAX_DC_POINTS: u64 = 1_000_000;

/// What a [`DcAxis`] changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DcTarget {
    /// The voltage or current source with this device index, for
    /// [`Circuit::set_source`](lohuwika_core::sim::circuit::Circuit::set_source).
    Source(usize),
    /// The `.param` [`DcAxis::name`]: the netlist is built again with
    /// [`flatten_stepped`](crate::netlist::flatten_stepped).
    Param,
    /// The circuit temperature in degC: the netlist is built again with
    /// [`ImportOptions::temperature`](crate::import::ImportOptions::temperature).
    Temp,
}

/// One swept quantity of a `.dc` line.
#[derive(Debug, Clone, PartialEq)]
pub struct DcAxis {
    /// Source, parameter or `temp` (lower case).
    pub name: String,
    /// What changes.
    pub target: DcTarget,
    /// `V`, `A`, `degC` or `-` (parameter).
    pub unit: &'static str,
    /// Values in sweep order, at least one.
    pub values: Vec<f64>,
}

/// The `.dc` line of a netlist.
#[derive(Debug, Clone, PartialEq)]
pub struct DcSweep {
    /// The first axis runs fastest; one or two.
    pub axes: Vec<DcAxis>,
    /// Location of the line.
    pub loc: SourceLoc,
}

impl DcSweep {
    /// Column names of the axes: their names. A parameter with the name of the other axis is
    /// `param(<name>)` (LoHuWiKa#262).
    #[must_use]
    pub fn columns(&self) -> Vec<String> {
        let same = matches!(self.axes.as_slice(), [a, b] if a.name == b.name);
        let column = |a: &DcAxis| match a.target {
            DcTarget::Param if same => format!("param({})", a.name),
            _ => a.name.clone(),
        };
        self.axes.iter().map(column).collect()
    }

    /// Values of all points in run order, one per axis: the first axis runs once for each value
    /// of the second.
    pub fn points(&self) -> impl Iterator<Item = Vec<f64>> + '_ {
        let outer = self.axes.get(1).map(|a| a.values.as_slice());
        let count = outer.map_or(1, <[f64]>::len);
        (0..count).flat_map(move |k| {
            self.axes[0].values.iter().map(move |&v| {
                let second = outer.map(|o| o[k]);
                std::iter::once(v).chain(second).collect()
            })
        })
    }
}

const SYNTAX: &str = ".dc: expected <source> <start> <stop> <incr> [<source2> <start2> <stop2> \
                      <incr2>], source: V or I source, temp or param <name>";

/// Number of values `a, a + d, ...` up to `b`.
fn count(a: f64, b: f64, d: f64) -> Option<f64> {
    if d == 0.0 || (b - a) * d < 0.0 {
        return None;
    }
    Some(((b - a) / d + 1e-9).floor() + 1.0)
}

impl Importer<'_> {
    /// Read the `.dc` line; its sources are looked up by [`Importer::resolve_sweep`].
    pub(super) fn sweep(&mut self, d: &Directive) -> Result<()> {
        if let Some(first) = &self.sim.dc {
            let text = format!(".dc: only one line (first in line {})", first.loc.line);
            return fail(&d.loc, text);
        }
        let mut words = d.tokens[1..].iter();
        let mut axes = Vec::new();
        let mut total = 1.0;
        while let Some(first) = words.next() {
            let (target, name) = match first.as_str() {
                "param" => (DcTarget::Param, words.next()),
                "temp" => (DcTarget::Temp, Some(first)),
                _ => (DcTarget::Source(usize::MAX), Some(first)),
            };
            let (Some(name), Some(a), Some(b), Some(c), true) = (
                name,
                words.next(),
                words.next(),
                words.next(),
                axes.len() < 2,
            ) else {
                return fail(&d.loc, SYNTAX);
            };
            let a = number(&d.loc, ".dc start", a)?;
            let b = number(&d.loc, ".dc stop", b)?;
            let c = number(&d.loc, ".dc incr", c)?;
            let Some(n) = count(a, b, c) else {
                let text = ".dc: the increment does not lead from start to stop";
                return fail(&d.loc, text);
            };
            if target == DcTarget::Temp {
                // One end is the coldest point.
                if let Some(text) = temperature_problem(if b < a { b } else { a }) {
                    return fail(&d.loc, format!("E0510: .dc temp: {text}"));
                }
            }
            total *= n;
            axes.push((name.clone(), target, (a, b, c, n)));
        }
        if axes.is_empty() {
            return fail(&d.loc, SYNTAX);
        }
        if axes.len() == 2 && (&axes[0].0, axes[0].1) == (&axes[1].0, axes[1].1) {
            return fail(&d.loc, format!(".dc: {} given twice", axes[0].0));
        }
        if total.is_nan() || total > MAX_DC_POINTS as f64 {
            let text = format!("E1042: .dc gives {total} points, limit {MAX_DC_POINTS}");
            return fail(&d.loc, text);
        }
        let axis = |(name, target, (a, b, c, n)): (String, DcTarget, (f64, f64, f64, f64))| {
            // At most MAX_DC_POINTS, checked above.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = n as u32;
            let value = |k: u32| {
                let v = a + c * f64::from(k);
                // The stop value without the rounding of the sum.
                if (v - b).abs() <= 1e-9 * c.abs() {
                    b
                } else {
                    v
                }
            };
            DcAxis {
                name,
                target,
                unit: if target == DcTarget::Temp {
                    "degC"
                } else {
                    "-"
                },
                values: (0..n).map(value).collect(),
            }
        };
        self.sim.dc = Some(DcSweep {
            axes: axes.into_iter().map(axis).collect(),
            loc: d.loc.clone(),
        });
        Ok(())
    }

    /// Range of the axis for `.meas dc`: first value, last value, unit.
    pub(super) fn sweep_range(&self) -> Option<(f64, f64, &'static str)> {
        let axes = &self.sim.dc.as_ref()?.axes;
        let (first, last) = (axes[0].values.first()?, axes[0].values.last()?);
        // The unit of a source is known by its name before the elements are read.
        let unit = match (axes[0].target, axes[0].name.as_bytes().first()) {
            (DcTarget::Source(_), Some(b'v')) => "V",
            (DcTarget::Source(_), _) => "A",
            _ => axes[0].unit,
        };
        Some((first.min(*last), first.max(*last), unit))
    }

    /// Find the swept sources in the circuit (E1043).
    pub(super) fn resolve_sweep(&mut self) -> Result<()> {
        let Some(sweep) = &mut self.sim.dc else {
            return Ok(());
        };
        for axis in &mut sweep.axes {
            match axis.target {
                DcTarget::Source(_) => {
                    let Some(&(device, unit)) = self.sources.get(&axis.name) else {
                        let text = format!("E1043: .dc: unknown source '{}'", axis.name);
                        return fail(&sweep.loc, text);
                    };
                    axis.target = DcTarget::Source(device);
                    axis.unit = unit;
                }
                DcTarget::Temp | DcTarget::Param => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::testing::{import, problem};
    use super::*;

    #[test]
    fn a_sweep_counts_both_ends_despite_rounding() {
        // 0, 0.1, 0.2, 0.3: (0.3 - 0) / 0.1 is just below 3.
        assert_eq!(count(0.0, 0.3, 0.1), Some(4.0));
        assert_eq!(count(1.0, 0.0, -0.5), Some(3.0));
        assert_eq!(count(2.0, 2.0, 1.0), Some(1.0));
        assert_eq!(count(0.0, 1.0, 0.4), Some(3.0));
    }

    #[test]
    fn a_step_of_zero_or_away_from_the_stop_has_no_count() {
        assert_eq!(count(0.0, 1.0, 0.0), None);
        assert_eq!(count(0.0, 1.0, -0.1), None);
        assert_eq!(count(1.0, 0.0, 0.1), None);
    }

    fn axis(name: &str, target: DcTarget, values: &[f64]) -> DcAxis {
        DcAxis {
            name: name.to_owned(),
            target,
            unit: "-",
            values: values.to_vec(),
        }
    }

    #[test]
    fn the_first_axis_runs_fastest_and_a_parameter_keeps_its_own_column() {
        let sweep = DcSweep {
            axes: vec![
                axis("v1", DcTarget::Source(0), &[1.0, 2.0]),
                axis("v1", DcTarget::Param, &[5.0, 6.0]),
            ],
            loc: SourceLoc::default(),
        };
        let points: Vec<Vec<f64>> = sweep.points().collect();
        assert_eq!(points, [[1.0, 5.0], [2.0, 5.0], [1.0, 6.0], [2.0, 6.0]]);
        assert_eq!(sweep.columns(), ["v1", "param(v1)"]);
    }

    #[test]
    fn a_million_points_is_the_limit() {
        // 1000 * 1000 points.
        let body = "V1 a 0 1\nI1 a 0 1\nR1 a 0 1\n.dc v1 1 1000 1 i1 1 1000 1";
        let dc = import(body).expect("at the limit").dc.expect("a .dc");
        assert_eq!(dc.points().count(), 1_000_000);
        // 0, 1, ... 1000000.
        let body = "V1 a 0 1\nR1 a 0 1\n.dc v1 0 1000000 1";
        assert_eq!(
            problem(body).1,
            "E1042: .dc gives 1000001 points, limit 1000000"
        );
    }
}
