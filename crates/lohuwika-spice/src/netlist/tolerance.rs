// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `.tol` lines and the element values of tolerance runs (LoHuWiKa#063).
//!
//! `.tol <element|type> <percent> [dist=uniform|gauss]`: `<element>` a flattened R, C or L
//! name (`r1`, `r.x1.r2`), `<type>` the letter `r`, `c` or `l`. A line for an element wins
//! over the line for its type. Without a line: R 1 %, C 10 %, L 20 %, uniform. Gauss:
//! percent = 3σ. Every R, C and L element with a plain number as value is toleranced.

use lohuwika_math::random::Random;

use super::model::{split_ratings, FlatNetlist};
use super::step::StepError;
use crate::expr::parse_spice_number;

/// Most runs of `--mc` (E1061).
pub const MAX_MC_RUNS: usize = 100_000;
/// Most corner runs of `--wc`; more elements use the sensitivity method.
pub const MAX_CORNERS: usize = 1024;

/// Tolerance of one element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// Relative tolerance, `0.01` for 1 %.
    pub relative: f64,
    /// Normal distribution with `relative` = 3σ; else uniform.
    pub gauss: bool,
}

/// The toleranced elements of a netlist.
#[derive(Clone, Debug, PartialEq)]
pub struct Toleranced {
    /// Flattened element names, in netlist order.
    pub names: Vec<String>,
    /// Index of each element in [`FlatNetlist::elements`].
    pub elements: Vec<usize>,
    /// Nominal values.
    pub nominal: Vec<f64>,
    /// Tolerance of each element.
    pub tolerance: Vec<Tolerance>,
}

/// Default tolerance of an element letter.
fn default_tolerance(kind: char) -> f64 {
    match kind {
        'r' => 0.01,
        'c' => 0.10,
        _ => 0.20,
    }
}

fn error(code: &'static str, d: &super::model::Directive, message: String) -> StepError {
    StepError {
        code,
        message,
        loc: d.loc.clone(),
    }
}

/// The toleranced elements of `flat` with their `.tol` lines. Errors: E1062 (unknown
/// element), E1063 (syntax, percent outside 0 to 100, a target twice).
pub fn tolerances(flat: &FlatNetlist) -> Result<Toleranced, StepError> {
    // (target, tolerance); target a letter or a flattened name.
    let mut given: Vec<(String, Tolerance)> = Vec::new();
    for d in flat.directives.iter().filter(|d| d.name == ".tol") {
        let syntax = || {
            error(
                "E1063",
                d,
                ".tol: expected <element|type> <percent> [dist=uniform|gauss]".to_owned(),
            )
        };
        // From the text: the tokens split `dist=gauss` at `=`.
        let mut text = d.text.clone();
        while text.contains(" =") || text.contains("= ") {
            text = text.replace(" =", "=").replace("= ", "=");
        }
        let t: Vec<&str> = text.split_whitespace().collect();
        if t.len() < 3 || t.len() > 4 {
            return Err(syntax());
        }
        let target = t[1].to_owned();
        let percent = parse_spice_number(t[2]).ok_or_else(syntax)?;
        if !(0.0..100.0).contains(&percent) {
            return Err(error(
                "E1063",
                d,
                format!(".tol {target}: percent must be 0 or more and below 100"),
            ));
        }
        let gauss = match t.get(3).copied() {
            None | Some("dist=uniform") => false,
            Some("dist=gauss") => true,
            Some(_) => return Err(syntax()),
        };
        let is_type = matches!(target.as_str(), "r" | "c" | "l");
        if !is_type
            && !flat
                .elements
                .iter()
                .any(|e| e.name == target && matches!(e.kind, 'r' | 'c' | 'l'))
        {
            return Err(error(
                "E1062",
                d,
                format!(".tol: unknown element '{target}'"),
            ));
        }
        if given.iter().any(|(g, _)| *g == target) {
            return Err(error("E1063", d, format!(".tol: '{target}' given twice")));
        }
        let tolerance = Tolerance {
            relative: percent / 100.0,
            gauss,
        };
        given.push((target, tolerance));
    }
    let find = |key: &str| given.iter().find(|(g, _)| g == key).map(|(_, t)| *t);
    let mut t = Toleranced {
        names: Vec::new(),
        elements: Vec::new(),
        nominal: Vec::new(),
        tolerance: Vec::new(),
    };
    for (k, e) in flat.elements.iter().enumerate() {
        // Limits (`pmax=0.25`) stay as they are.
        let split = split_ratings(e);
        let args = split.as_ref().map_or(&e.args, |(rest, _)| rest);
        // `tc1=`, `tc2=` and `tnom=` of an R stay as they are too (LoHuWiKa#218).
        let keyed = e.kind == 'r' && crate::import::has_resistor_keys(args);
        if !matches!(e.kind, 'r' | 'c' | 'l') || !(args.len() == 1 || keyed) {
            continue;
        }
        let Some(v) = parse_spice_number(&e.args[0]).filter(|v| v.is_finite()) else {
            continue;
        };
        let tolerance = find(&e.name)
            .or_else(|| find(&e.kind.to_string()))
            .unwrap_or(Tolerance {
                relative: default_tolerance(e.kind),
                gauss: false,
            });
        t.names.push(e.name.clone());
        t.elements.push(k);
        t.nominal.push(v);
        t.tolerance.push(tolerance);
    }
    Ok(t)
}

impl Toleranced {
    /// `flat` with the element values `values` (one per toleranced element).
    #[must_use]
    pub fn apply(&self, flat: &FlatNetlist, values: &[f64]) -> FlatNetlist {
        let mut f = flat.clone();
        for (&k, v) in self.elements.iter().zip(values) {
            // `{:e}` is the shortest text that gives back the same bits.
            f.elements[k].args[0] = format!("{v:e}");
        }
        f
    }

    /// `n` random runs from `seed`: per run one value per element with a tolerance above 0,
    /// in element order (elements with 0 % take no random number). Uniform in nominal ±
    /// tolerance from one number; Gauss with σ = tolerance / 3 from two numbers, drawn again
    /// when the value would not be positive.
    #[must_use]
    pub fn monte_carlo(&self, n: usize, seed: u64) -> Vec<Vec<f64>> {
        let mut r = Random::new(seed);
        (0..n)
            .map(|_| {
                self.nominal
                    .iter()
                    .zip(&self.tolerance)
                    .map(|(&v, t)| {
                        if t.relative == 0.0 {
                            return v;
                        }
                        if !t.gauss {
                            return v * (1.0 + t.relative * (2.0 * r.uniform() - 1.0));
                        }
                        loop {
                            let f = 1.0 + t.relative / 3.0 * r.gauss();
                            if f > 0.0 {
                                break v * f;
                            }
                        }
                    })
                    .collect()
            })
            .collect()
    }

    /// Indexes of the elements with a tolerance above 0.
    fn varied(&self) -> Vec<usize> {
        (0..self.nominal.len())
            .filter(|&k| self.tolerance[k].relative > 0.0)
            .collect()
    }

    /// Value of element `k` at its lower (`false`) or upper (`true`) edge.
    fn edge(&self, k: usize, up: bool) -> f64 {
        let r = self.tolerance[k].relative;
        self.nominal[k] * if up { 1.0 + r } else { 1.0 - r }
    }

    /// All corners, `None` when more than [`MAX_CORNERS`]. Corner `i`: element `j` of the
    /// varied elements at its upper edge when bit `j` of `i` is set; the first varied
    /// element changes slowest.
    #[must_use]
    pub fn corners(&self) -> Option<Vec<Vec<f64>>> {
        let varied = self.varied();
        let count = 1usize.checked_shl(u32::try_from(varied.len()).ok()?)?;
        if count > MAX_CORNERS {
            return None;
        }
        let last = varied.len();
        Some(
            (0..count)
                .map(|i| {
                    let mut v = self.nominal.clone();
                    for (j, &k) in varied.iter().enumerate() {
                        v[k] = self.edge(k, i >> (last - 1 - j) & 1 == 1);
                    }
                    v
                })
                .collect(),
        )
    }

    /// Sensitivity runs: nominal first, then each varied element alone at its upper edge.
    /// Returns the runs and the element of each run after the first.
    #[must_use]
    pub fn sensitivity(&self) -> (Vec<Vec<f64>>, Vec<usize>) {
        let varied = self.varied();
        let mut runs = vec![self.nominal.clone()];
        for &k in &varied {
            let mut v = self.nominal.clone();
            v[k] = self.edge(k, true);
            runs.push(v);
        }
        (runs, varied)
    }

    /// Corner with every element in `elements` at the edge that moves a value by `slope`
    /// (difference at the upper edge minus nominal) up (`up`) or down; an element with
    /// slope 0 stays nominal.
    #[must_use]
    pub fn corner(&self, elements: &[usize], slope: &[f64], up: bool) -> Vec<f64> {
        let mut v = self.nominal.clone();
        for (&k, &s) in elements.iter().zip(slope) {
            if s != 0.0 {
                v[k] = self.edge(k, (s > 0.0) == up);
            }
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist::{flatten, read_spice_text, FlattenOptions, ReadOptions};

    fn flat(text: &str) -> FlatNetlist {
        let deck = read_spice_text(text, ".", "t.cir", &ReadOptions::default());
        flatten(&deck, &FlattenOptions::default())
    }

    const DIVIDER: &str = "* d\nV1 in 0 10\nR1 in mid 1k\nR2 mid 0 1k\nC1 mid 0 1u\n.tran 1u 10u\n";

    #[test]
    fn defaults_and_lines() {
        let t = tolerances(&flat(DIVIDER)).expect("valid");
        assert_eq!(t.names, ["r1", "r2", "c1"]);
        assert_eq!(t.nominal, [1000.0, 1000.0, 1e-6]);
        let r: Vec<f64> = t.tolerance.iter().map(|t| t.relative).collect();
        assert_eq!(r, [0.01, 0.01, 0.10]);
        let t = tolerances(&flat(&format!("{DIVIDER}.tol r 5\n.tol R2 0 dist=gauss\n")))
            .expect("valid");
        assert_eq!(t.tolerance[0].relative, 0.05);
        assert_eq!(t.tolerance[1].relative, 0.0);
        assert!(t.tolerance[1].gauss);
        let mc = t.monte_carlo(20, 3);
        assert!(mc.iter().all(|v| v[1] == 1000.0));
        assert!(mc.iter().all(|v| (950.0..=1050.0).contains(&v[0])));
        assert_eq!(mc, t.monte_carlo(20, 3));
        assert_ne!(mc, t.monte_carlo(20, 4));
    }

    #[test]
    fn errors() {
        let e = tolerances(&flat(&format!("{DIVIDER}.tol R99 5\n"))).expect_err("unknown");
        assert_eq!(
            (e.code, e.message.as_str()),
            ("E1062", ".tol: unknown element 'r99'")
        );
        for bad in [
            ".tol r",
            ".tol r x",
            ".tol r 100",
            ".tol r -1",
            ".tol r 1 dist=x",
            ".tol r 1\n.tol r 2",
        ] {
            let e = tolerances(&flat(&format!("{DIVIDER}{bad}\n"))).expect_err(bad);
            assert_eq!(e.code, "E1063", "{bad}");
        }
    }

    #[test]
    fn corners_and_sensitivity() {
        let t = tolerances(&flat(&format!("{DIVIDER}.tol c 0\n"))).expect("valid");
        let c = t.corners().expect("4 corners");
        assert_eq!(c.len(), 4);
        assert_eq!(c[0][..2], [990.0, 990.0]);
        assert_eq!(c[1][..2], [990.0, 1010.0]);
        assert_eq!(c[3][..2], [1010.0, 1010.0]);
        assert!(c.iter().all(|v| v[2] == 1e-6));
        let (runs, varied) = t.sensitivity();
        assert_eq!(varied, [0, 1]);
        assert_eq!(runs.len(), 3);
        assert_eq!(t.corner(&varied, &[1.0, -1.0], true)[..2], [1010.0, 990.0]);
        assert_eq!(t.corner(&varied, &[1.0, 0.0], false)[..2], [990.0, 1000.0]);
        let mut many = String::from("* many\nV1 a 0 1\n");
        for k in 0..11 {
            many.push_str(&format!("R{k} a 0 1k\n"));
        }
        assert!(tolerances(&flat(&many)).expect("valid").corners().is_none());
    }

    #[test]
    fn apply_sets_exact_values() {
        let f = flat(DIVIDER);
        let t = tolerances(&f).expect("valid");
        let v = [1_010.000_000_000_1, 0.1 + 0.2, 1e-6];
        let g = t.apply(&f, &v);
        for (k, &e) in t.elements.iter().enumerate() {
            let back = parse_spice_number(&g.elements[e].args[0]).expect("number");
            assert_eq!(back.to_bits(), v[k].to_bits());
        }
    }
}
