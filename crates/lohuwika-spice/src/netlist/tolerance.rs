// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `.tol` lines and the element values of tolerance runs (LoHuWiKa#063).
//!
//! `.tol <element|type> <percent> [dist=uniform|gauss]`: `<element>` a flattened R, C or L
//! name (`r1`, `r.x1.r2`), `<type>` the letter `r`, `c` or `l`. A line for an element wins
//! over the line for its type. Without a line: R 1 %, C 10 %, L 20 %, uniform. Gauss:
//! percent = 3σ. Every R, C and L element with a plain number as value is toleranced.
//!
//! `.tol <instance>.<parameter> <percent> [dist=uniform|gauss]` (LoHuWiKa#336): a `real`
//! parameter of a library part instance (`xstrip.length`), only with a part library. Only
//! named parameters are toleranced. Nominal ± percent must lie inside `min`/`max` of the
//! parameter (E1069); a Gauss draw outside them is drawn again.

use lohuwika_libformat::util::fmt_g;
use lohuwika_math::random::Random;

use super::model::{split_ratings, CardParam, FlatNetlist};
use super::step::StepError;
use crate::expr::parse_spice_number;
use crate::parts::{find_param, means_param, PartLibrary};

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
    /// Toleranced parameters of part instances; their names, values and tolerances follow
    /// those of the elements in `names`, `nominal` and `tolerance` (LoHuWiKa#336).
    pub params: Vec<PartTarget>,
    /// Smallest and largest allowed value of each entry of `nominal`; infinite for elements.
    pub bounds: Vec<(f64, f64)>,
}

/// A toleranced parameter of a part instance (LoHuWiKa#336).
#[derive(Clone, Debug, PartialEq)]
pub struct PartTarget {
    /// Index of the instance in [`FlatNetlist::parts`].
    pub part: usize,
    /// Name of the parameter in the part file.
    pub param: String,
    /// Names on the card that mean this parameter (`r` for `resistance`); replaced by a run.
    pub aliases: Vec<String>,
}

/// `.tol` target `<instance>.<parameter>` of a part instance: instance names start with `x`,
/// element names with `r`, `c` or `l`.
fn part_target(target: &str) -> Option<(&str, &str)> {
    target
        .starts_with('x')
        .then(|| target.rsplit_once('.'))
        .flatten()
        .filter(|(i, p)| !i.is_empty() && !p.is_empty())
}

/// True when a `.tol` line of `flat` names a parameter of a part instance, which needs the part
/// library in [`tolerances_with_parts`].
#[must_use]
pub fn tolerates_part_parameters(flat: &FlatNetlist) -> bool {
    flat.directives
        .iter()
        .filter(|d| d.name == ".tol")
        .any(|d| d.tokens.get(1).is_some_and(|t| part_target(t).is_some()))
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
/// element), E1063 (syntax, percent outside 0 to 100, a target twice). A part parameter as
/// target gives E1062: see [`tolerances_with_parts`].
pub fn tolerances(flat: &FlatNetlist) -> Result<Toleranced, StepError> {
    tolerances_with_parts(flat, None)
}

/// A parameter of a part instance checked for a `.tol` line (LoHuWiKa#336).
struct Checked {
    target: PartTarget,
    nominal: f64,
    bounds: (f64, f64),
}

/// Check the `.tol` target `instance`.`name` of `flat` with `relative` tolerance. Errors:
/// E1062 (no library, no such instance), E1065 to E1069. `None`: the part is not in the library; the import
/// reports it.
fn check_part(
    flat: &FlatNetlist,
    library: Option<&PartLibrary>,
    d: &super::model::Directive,
    (instance, name): (&str, &str),
    relative: f64,
) -> Result<Option<Checked>, StepError> {
    let target = format!("{instance}.{name}");
    let Some(library) = library else {
        return Err(error(
            "E1062",
            d,
            format!(".tol: '{target}' needs a part library: give --library <dir>"),
        ));
    };
    let Some(k) = flat.parts.iter().position(|c| c.name == instance) else {
        return Err(error(
            "E1062",
            d,
            format!(".tol: unknown part instance '{instance}'"),
        ));
    };
    let card = &flat.parts[k];
    let Some(def) = library.find(&card.part).and_then(|f| f.def.as_ref()) else {
        return Ok(None);
    };
    let bad = |code, why: String| Err(error(code, d, format!(".tol {target}: {why}")));
    let Some(p) = find_param(def, name) else {
        return bad(
            "E1065",
            format!("unknown parameter '{name}' for part '{}'", def.id),
        );
    };
    if !matches!(p.ty.as_str(), "real" | "") {
        return bad(
            "E1066",
            format!(
                "parameter '{name}' of part '{}' is {}; only real parameters have a tolerance",
                def.id, p.ty
            ),
        );
    }
    if !p.adjustable {
        return bad(
            "E1067",
            format!("parameter '{name}' of part '{}' is not adjustable", def.id),
        );
    }
    let given: Vec<&CardParam> = card
        .params
        .iter()
        .filter(|g| means_param(def, &g.name, &p.name))
        .collect();
    let nominal = match given.last() {
        Some(g) if g.text.starts_with(['{', '\'']) => {
            return bad(
                "E1068",
                format!("the value of '{name}' is an expression; a toleranced parameter needs a number"),
            );
        }
        Some(g) => g.value.as_ref().ok().copied(),
        None => library
            .parameter(card, &p.name)
            .and_then(|q| q.value),
    };
    let Some(nominal) = nominal.filter(|v| v.is_finite()) else {
        return bad(
            "E1068",
            format!("parameter '{name}' has no number; a toleranced parameter needs a number"),
        );
    };
    let bounds = (
        p.min.unwrap_or(f64::NEG_INFINITY),
        p.max.unwrap_or(f64::INFINITY),
    );
    let (a, b) = (nominal * (1.0 - relative), nominal * (1.0 + relative));
    let (lo, hi) = (a.min(b), a.max(b));
    if lo < bounds.0 || hi > bounds.1 {
        return bad(
            "E1069",
            format!(
                "{} % gives {} to {}, outside [{}, {}] of parameter '{name}'",
                fmt_g(relative * 100.0),
                fmt_g(lo),
                fmt_g(hi),
                fmt_g(bounds.0),
                fmt_g(bounds.1)
            ),
        );
    }
    Ok(Some(Checked {
        target: PartTarget {
            part: k,
            param: p.name.clone(),
            aliases: given.iter().map(|g| g.name.clone()).collect(),
        },
        nominal,
        bounds,
    }))
}

/// [`tolerances`] with the parameters of part instances of `library` (LoHuWiKa#336), in the
/// order of their `.tol` lines. Further errors: E1062 (no such instance, or no library), E1065
/// (unknown parameter), E1066 (not `real`), E1067 (not adjustable), E1068 (expression or no
/// number), E1069 (nominal ± percent outside `min`/`max`).
pub fn tolerances_with_parts(
    flat: &FlatNetlist,
    library: Option<&PartLibrary>,
) -> Result<Toleranced, StepError> {
    // (target, tolerance); target a letter or a flattened name.
    let mut given: Vec<(String, Tolerance)> = Vec::new();
    // (target, checked parameter, tolerance).
    let mut parts: Vec<(String, Checked, Tolerance)> = Vec::new();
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
        let tolerance = Tolerance {
            relative: percent / 100.0,
            gauss,
        };
        if let Some(split) = part_target(&target) {
            let Some(c) = check_part(flat, library, d, split, tolerance.relative)? else {
                continue;
            };
            let same = |(_, o, _): &&(String, Checked, Tolerance)| {
                o.target.part == c.target.part && o.target.param == c.target.param
            };
            if parts.iter().any(|p| same(&p)) {
                return Err(error("E1063", d, format!(".tol: '{target}' given twice")));
            }
            parts.push((target, c, tolerance));
            continue;
        }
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
        given.push((target, tolerance));
    }
    let find = |key: &str| given.iter().find(|(g, _)| g == key).map(|(_, t)| *t);
    let mut t = Toleranced {
        names: Vec::new(),
        elements: Vec::new(),
        nominal: Vec::new(),
        tolerance: Vec::new(),
        params: Vec::new(),
        bounds: Vec::new(),
    };
    for (k, e) in flat.elements.iter().enumerate() {
        // Limits (`pmax=0.25`) stay as they are.
        let words = split_ratings(e).map_or(e.args.len(), |(rest, _)| rest.len());
        if !matches!(e.kind, 'r' | 'c' | 'l') || words != 1 {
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
        t.bounds.push((f64::NEG_INFINITY, f64::INFINITY));
    }
    for (target, c, tolerance) in parts {
        t.names.push(target);
        t.nominal.push(c.nominal);
        t.tolerance.push(tolerance);
        t.bounds.push(c.bounds);
        t.params.push(c.target);
    }
    Ok(t)
}

impl Toleranced {
    /// `flat` with the element values `values` (one per toleranced element, then one per
    /// toleranced part parameter).
    #[must_use]
    pub fn apply(&self, flat: &FlatNetlist, values: &[f64]) -> FlatNetlist {
        let mut f = flat.clone();
        for (&k, v) in self.elements.iter().zip(values) {
            // `{:e}` is the shortest text that gives back the same bits.
            f.elements[k].args[0] = format!("{v:e}");
        }
        let rest = values.get(self.elements.len()..).unwrap_or(&[]);
        for (p, &v) in self.params.iter().zip(rest) {
            let card = &mut f.parts[p.part];
            card.params.retain(|g| !p.aliases.contains(&g.name));
            card.params.push(CardParam {
                name: p.param.clone(),
                text: format!("{v:e}"),
                value: Ok(v),
            });
        }
        f
    }

    /// `n` random runs from `seed`: per run one value per element with a tolerance above 0,
    /// in element order, then per part parameter (entries with 0 % take no random number).
    /// Uniform in nominal ± tolerance from one number; Gauss with σ = tolerance / 3 from two
    /// numbers, drawn again when the value would change its sign or leave the bounds.
    #[must_use]
    pub fn monte_carlo(&self, n: usize, seed: u64) -> Vec<Vec<f64>> {
        let mut r = Random::new(seed);
        (0..n)
            .map(|_| {
                self.nominal
                    .iter()
                    .zip(&self.tolerance)
                    .zip(&self.bounds)
                    .map(|((&v, t), &(lo, hi))| {
                        if t.relative == 0.0 {
                            return v;
                        }
                        if !t.gauss {
                            return v * (1.0 + t.relative * (2.0 * r.uniform() - 1.0));
                        }
                        loop {
                            let f = 1.0 + t.relative / 3.0 * r.gauss();
                            if f > 0.0 && (lo..=hi).contains(&(v * f)) {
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
