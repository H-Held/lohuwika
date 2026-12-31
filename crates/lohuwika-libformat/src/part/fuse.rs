// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[fuse]` (SPEC section 13.6, LoHuWiKa#038): ratings of a fuse with the data of its element,
//! and the time windows of its time-current curve.
//!
//! Element: `c_th * dT/dt = I^2 * R(T) - (T - T_ambient) / r_th` with
//! `R(T) = r_cold * (1 + tempco * (T - 25 degC))`. It blows at `T = t_melt`. For a constant
//! current this has a closed solution, so the curve is checked without the engine.

use lohuwika_math::{exp, ln};

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};
use crate::units::{parse_quantity, QuantityError};
use crate::util::fmt_g;

use super::checker::{array_of_tables, PartChecker};

/// Temperature in degC of `r_cold` and of the curve.
pub const T_REF: f64 = 25.0;

/// Parameter with the rated current.
pub const RATING: &str = "rating_a";

/// Parameters that a row of `[[fuse.ratings]]` sets.
const ROW: [&str; 3] = ["r_cold", "c_th", "r_th"];

/// Parameters with one value for all ratings.
const MATERIAL: [&str; 2] = ["t_melt", "tempco"];

/// Relative difference of two ratings that are the same.
const SAME: f64 = 1e-9;

/// Element of a fuse at one rating, in SI units and degC.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuseElement {
    /// Rated current in A.
    pub rating_a: f64,
    /// Resistance at 25 degC in Ohm.
    pub r_cold: f64,
    /// Heat capacity in J/K.
    pub c_th: f64,
    /// Thermal resistance to the surroundings in K/W.
    pub r_th: f64,
    /// Melting temperature in degC.
    pub t_melt: f64,
    /// Temperature coefficient of the resistance in 1/K.
    pub tempco: f64,
}

impl FuseElement {
    /// Time in s until the element melts at a constant `multiple` of the rated current that
    /// starts at `ambient` degC; infinite: never.
    ///
    /// ```
    /// use lohuwika_libformat::part::fuse::FuseElement;
    /// let e = FuseElement {
    ///     rating_a: 1.0, r_cold: 0.1, c_th: 0.01, r_th: 1e3, t_melt: 425.0, tempco: 0.0,
    /// };
    /// // Without tempco and losses: C * 400 K / (I^2 * R).
    /// assert!((e.t_blow(100.0, 25.0) - 0.004).abs() < 1e-5);
    /// assert_eq!(e.t_blow(1.0, 25.0), f64::INFINITY);
    /// ```
    #[must_use]
    pub fn t_blow(&self, multiple: f64, ambient: f64) -> f64 {
        let rise = self.t_melt - ambient;
        if rise <= 0.0 {
            return 0.0;
        }
        let amps = multiple * self.rating_a;
        let cold = amps * amps * self.r_cold;
        // Power at the ambient temperature; it changes by `slope` per K, losses included.
        let power = cold * (1.0 + self.tempco * (ambient - T_REF));
        let slope = cold * self.tempco - 1.0 / self.r_th;
        let x = slope * rise / power;
        if x <= -1.0 {
            f64::INFINITY
        } else if x.abs() < 1e-9 {
            self.c_th * rise / power
        } else {
            self.c_th / slope * ln(1.0 + x)
        }
    }
}

/// `[[fuse.curve]]`: time window at one multiple of the rated current.
#[derive(Debug, Clone, PartialEq)]
pub struct FusePoint {
    /// Multiple of the rated current.
    pub multiple: f64,
    /// Shortest allowed time in s, 0 without one.
    pub t_min: f64,
    /// Longest allowed time in s, infinite without one.
    pub t_max: f64,
    /// Ratings in A with this window, from and to.
    pub ratings: (f64, f64),
}

impl FusePoint {
    /// The window holds for this rating.
    #[must_use]
    pub fn applies(&self, rating: f64) -> bool {
        let (from, to) = self.ratings;
        rating >= from * (1.0 - SAME) && rating <= to * (1.0 + SAME)
    }

    /// Text of E0921 when `element` of part `id` misses the window.
    #[must_use]
    pub fn miss(&self, id: &str, element: &FuseElement) -> Option<String> {
        let t = element.t_blow(self.multiple, T_REF);
        if t >= self.t_min && t <= self.t_max {
            return None;
        }
        Some(miss_text(
            id,
            element.rating_a,
            self.multiple,
            t,
            (self.t_min, self.t_max),
        ))
    }
}

/// Text of E0921.
fn miss_text(id: &str, rating: f64, multiple: f64, t: f64, window: (f64, f64)) -> String {
    let show = |x: f64| fmt_g(round4(x));
    let blew = if t.is_finite() {
        format!("blew at {} s", show(t))
    } else {
        "did not blow".to_owned()
    };
    format!(
        "'{id}' {} A misses curve point {}×I_N: {blew}, allowed {} to {} s",
        fmt_g(rating),
        fmt_g(multiple),
        show(window.0),
        show(window.1)
    )
}

/// `x` with 4 significant digits.
fn round4(x: f64) -> f64 {
    format!("{x:.3e}").parse().unwrap_or(x)
}

/// `[fuse]` of a part file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FuseDef {
    /// Elements in file order.
    pub ratings: Vec<FuseElement>,
    /// Time windows in file order.
    pub curve: Vec<FusePoint>,
}

/// Why a rating is refused: code and text.
pub type RatingError = (&'static str, String);

impl FuseDef {
    /// Element of the rating `amps` of part `id`.
    ///
    /// # Errors
    /// E0922 for a rating that is not above 0, E0920 for one that is not in the list.
    pub fn element(&self, id: &str, amps: f64) -> Result<&FuseElement, RatingError> {
        if amps.is_nan() || amps <= 0.0 {
            return Err(("E0922", "rating must be > 0".to_owned()));
        }
        let same = |e: &&FuseElement| (e.rating_a - amps).abs() <= SAME * amps;
        self.ratings.iter().find(same).ok_or_else(|| {
            let list: Vec<String> = self.ratings.iter().map(|e| fmt_g(e.rating_a)).collect();
            let text = format!(
                "rating {} A not available for '{id}'; allowed: {}",
                fmt_g(amps),
                list.join(", ")
            );
            ("E0920", text)
        })
    }
}

/// Largest ratio between a point and the fitted time in [`fit`], both ways.
pub const FIT_FACTOR: f64 = 2.0;

/// Fit `r_th` and `c_th` of `start` to `points` (multiple of the rated current, time in s) at
/// 25 degC: least squares of the logarithm of the times.
///
/// # Errors
/// Text of E0921 for the point that the fit misses by the largest factor, if that is above
/// [`FIT_FACTOR`]. `None`: the points give no two values, they need two different multiples.
pub fn fit(
    id: &str,
    start: &FuseElement,
    points: &[(f64, f64)],
) -> Result<FuseElement, Option<String>> {
    let first = points.first().ok_or(None)?.0;
    let lowest = points.iter().fold(first, |a, p| a.min(p.0));
    let highest = points.iter().fold(first, |a, p| a.max(p.0));
    // Largest multiple without blowing, from r_th alone: the losses at the melting temperature.
    let rise = start.t_melt - T_REF;
    let hot = start.r_cold * (1.0 + start.tempco * rise);
    let at = |hold: f64| {
        let amps = hold * start.rating_a;
        let r_th = rise / (amps * amps * hot);
        let unit = FuseElement {
            r_th,
            c_th: 1.0,
            ..*start
        };
        // Times grow in proportion to c_th: the best one is the geometric mean of the ratios.
        let logs: Vec<f64> = points
            .iter()
            .map(|&(k, t)| ln(t) - ln(unit.t_blow(k, T_REF)))
            .collect();
        let mean = logs.iter().sum::<f64>() / logs.len() as f64;
        let error: f64 = logs.iter().map(|l| (l - mean) * (l - mean)).sum();
        let fitted = FuseElement {
            c_th: exp(mean),
            ..unit
        };
        (error, fitted)
    };
    // The hold current lies below the lowest multiple. u = ln(1 / share - 1) covers both ends.
    let hold = |u: f64| lowest / (1.0 + exp(u));
    let error = |u: f64| at(hold(u)).0;
    let step = 0.25;
    let grid = |i: i32| -20.0 + step * f64::from(i);
    let best = (0..=100)
        .min_by(|&a, &b| error(grid(a)).total_cmp(&error(grid(b))))
        .unwrap_or(0);
    let (mut a, mut b) = (grid(best) - step, grid(best) + step);
    let golden = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..80 {
        let (c, d) = (b - golden * (b - a), a + golden * (b - a));
        if error(c) < error(d) {
            b = d;
        } else {
            a = c;
        }
    }
    let fitted = at(hold((a + b) / 2.0)).1;
    let off = |&(k, t): &(f64, f64)| (ln(fitted.t_blow(k, T_REF)) - ln(t)).abs();
    let worst = points.iter().max_by(|a, b| off(a).total_cmp(&off(b)));
    match worst {
        Some(p) if off(p) > ln(FIT_FACTOR) => {
            let t = fitted.t_blow(p.0, T_REF);
            let window = (p.1 / FIT_FACTOR, p.1 * FIT_FACTOR);
            Err(Some(miss_text(id, start.rating_a, p.0, t, window)))
        }
        _ if highest <= lowest * (1.0 + SAME) => Err(None),
        _ => Ok(fitted),
    }
}

impl PartChecker<'_> {
    /// Check `[fuse]` of the part file `root`, after the parameters.
    pub(crate) fn check_fuse(&mut self, root: &Table) {
        let Some(t) = root.get("fuse").and_then(Node::as_table) else {
            return;
        };
        let errors = self.ctx.diags.errors();
        let loc = self.ctx.at_table(t);
        self.needs_new_format(loc, "`[fuse]`");
        self.ctx.keys(
            t,
            "[fuse]",
            &[
                req("ratings", VT::ArrayOfTables),
                req("curve", VT::ArrayOfTables),
            ],
            &[],
        );
        let params = array_of_tables(root, "parameters")
            .and_then(Node::as_array)
            .unwrap_or_default();
        let default = |name: &str| {
            let named = |t: &&Table| t.get("name").and_then(Node::as_str) == Some(name);
            let p = params.iter().filter_map(Node::as_table).find(named)?;
            let v = p.get("default")?;
            v.as_f64().or_else(|| {
                let q = parse_quantity(v.as_str()?);
                (q.kind() == QuantityError::None).then_some(q.q.value)
            })
        };
        for name in std::iter::once(RATING).chain(ROW).chain(MATERIAL) {
            if default(name).is_none() {
                let loc = self.ctx.at_table(t);
                let text = format!("[fuse] needs the parameter `{name}` with a number as default");
                let hint = "SPEC.md section 13.6 lists the parameters of a fuse";
                self.ctx.report("E0005", loc, text, hint, 1);
            }
        }
        // LoHuWiKa#371: a choice or a text counts as its index in the simulation, not as its number.
        for p in params.iter().filter_map(Node::as_table) {
            let text = |key: &str| p.get(key).and_then(Node::as_str).unwrap_or_default();
            let (name, ty) = (text("name"), text("type"));
            let needed = name == RATING || ROW.contains(&name) || MATERIAL.contains(&name);
            if needed && matches!(ty, "enum" | "string") && default(name).is_some() {
                let (loc, len) = self.place(p, "type");
                let text =
                    format!("[fuse] needs the parameter `{name}` of type `real` or `integer`");
                let hint = "SPEC.md section 13.6 lists the parameters of a fuse";
                self.ctx.report("E0005", loc, text, hint, len);
            }
        }
        let [t_melt, tempco] = MATERIAL.map(|n| default(n).unwrap_or(0.0));
        let mut fuse = FuseDef::default();
        let mut places = Vec::new();
        for row in rows(t, "ratings") {
            let where_ = "[[fuse.ratings]]";
            let keys = [
                req(RATING, VT::Value),
                req(ROW[0], VT::Value),
                req(ROW[1], VT::Value),
                req(ROW[2], VT::Value),
            ];
            self.ctx.keys(row, where_, &keys, &[]);
            let rating_a = row
                .get(RATING)
                .and_then(|n| self.node_quantity(n, "A", &format!("`{RATING}` in {where_}")));
            if rating_a.is_some_and(|v| v <= 0.0) {
                let (loc, len) = self.place(row, RATING);
                let hint = "rated current in A";
                self.ctx
                    .report("E0922", loc, "rating must be > 0", hint, len);
                continue;
            }
            let values = [(ROW[0], "Ohm"), (ROW[1], "J/K"), (ROW[2], "K/W")]
                .map(|(key, unit)| self.positive_quantity(row, key, unit, where_));
            let (Some(rating_a), [Some(r_cold), Some(c_th), Some(r_th)]) = (rating_a, values)
            else {
                continue;
            };
            if fuse.element("", rating_a).is_ok() {
                let (loc, len) = self.place(row, RATING);
                let text = format!("rating {} A is given twice", fmt_g(rating_a));
                self.ctx
                    .report("E0013", loc, text, "keep one row per rating", len);
                continue;
            }
            places.push(self.place(row, RATING));
            fuse.ratings.push(FuseElement {
                rating_a,
                r_cold,
                c_th,
                r_th,
                t_melt,
                tempco,
            });
        }
        for row in rows(t, "curve") {
            fuse.curve.extend(self.fuse_point(row));
        }
        for (key, empty) in [
            ("ratings", rows(t, "ratings").next().is_none()),
            ("curve", rows(t, "curve").next().is_none()),
        ] {
            if empty && t.contains(key) {
                let (loc, len) = self.place(t, key);
                let text = format!("[fuse] needs at least one [[fuse.{key}]] entry");
                self.ctx.report("E0005", loc, text, "", len);
            }
        }
        if self.ctx.diags.errors() > errors {
            return;
        }
        let id = self.info.id.clone();
        if let Err((code, text)) = fuse.element(&id, default(RATING).unwrap_or(0.0)) {
            let loc = self.ctx.at_table(t);
            let hint = "the default of `rating_a` must be one of [[fuse.ratings]]";
            self.ctx.report(code, loc, text, hint, 1);
        }
        for (element, (loc, len)) in fuse.ratings.iter().zip(places) {
            let points = fuse.curve.iter().filter(|p| p.applies(element.rating_a));
            for text in points.filter_map(|p| p.miss(&id, element)) {
                let hint = "fit `r_th` and `c_th`: `lohuwika-libcheck explain E0921`";
                self.ctx.report("E0921", loc.clone(), text, hint, len);
            }
        }
        self.info.fuse = Some(fuse);
    }

    fn fuse_point(&mut self, row: &Table) -> Option<FusePoint> {
        let where_ = "[[fuse.curve]]";
        let keys = [
            req("multiple", VT::Value),
            opt("t_min", VT::Value),
            opt("t_max", VT::Value),
            opt("rating_from", VT::Value),
            opt("rating_to", VT::Value),
            opt("assumed", VT::Bool),
            req("source", VT::String),
        ];
        self.ctx.keys(row, where_, &keys, &[]);
        let multiple = self.positive_quantity(row, "multiple", "1", where_);
        let t_min = self.positive_quantity(row, "t_min", "s", where_);
        let t_max = self.positive_quantity(row, "t_max", "s", where_);
        let from = self.positive_quantity(row, "rating_from", "A", where_);
        let to = self.positive_quantity(row, "rating_to", "A", where_);
        if !row.contains("t_min") && !row.contains("t_max") {
            let loc = self.ctx.at_table(row);
            let text = "[[fuse.curve]] needs `t_min`, `t_max` or both";
            let hint = "without `t_max` the fuse may hold for ever";
            self.ctx.report("E0005", loc, text, hint, 1);
        }
        for (low, high, key, other) in [
            (t_min, t_max, "t_min", "t_max"),
            (from, to, "rating_from", "rating_to"),
        ] {
            if let (Some(a), Some(b)) = (low, high) {
                if a > b {
                    let (loc, len) = self.place(row, key);
                    let text = format!("`{key}` in {where_} is above `{other}`");
                    self.ctx.report("E0034", loc, text, "", len);
                }
            }
        }
        Some(FusePoint {
            multiple: multiple?,
            t_min: t_min.unwrap_or(0.0),
            t_max: t_max.unwrap_or(f64::INFINITY),
            ratings: (from.unwrap_or(0.0), to.unwrap_or(f64::INFINITY)),
        })
    }
}

/// Tables of the array `key`.
fn rows<'t>(t: &'t Table, key: &str) -> impl Iterator<Item = &'t Table> {
    array_of_tables(t, key)
        .and_then(Node::as_array)
        .unwrap_or_default()
        .iter()
        .filter_map(Node::as_table)
}

#[cfg(test)]
mod tests;
