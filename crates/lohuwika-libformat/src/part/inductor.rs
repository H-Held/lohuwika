// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[inductor]` (SPEC section 13.4, LoHuWiKa#109): construction, saturation table,
//! coupling, ferrite bead impedance, PCB spiral geometry and the stray-field
//! parameters for the magnetic coupling check (LoHuWiKa#110).

use crate::ctx::{opt, req, VT};
use crate::toml::{Node, Table};
use crate::units::{known_units, parse_quantity, QuantityError};
use crate::util::{fmt_g, suggest};

use super::checker::PartChecker;
use super::info::{InductorInfo, SpiralGeometry};

/// Values of `construction`.
pub const CONSTRUCTIONS: &[&str] = &[
    "drum_unshielded",
    "drum_shielded",
    "toroid",
    "gapped_ferrite",
    "pot_core",
    "coupled",
    "thin_film_chip",
    "multilayer_chip",
    "ferrite_bead",
    "pcb_spiral",
];

/// Values of `gap_position`.
pub const GAP_POSITIONS: &[&str] = &["center_leg", "outer_leg", "none"];

/// Lower bound of the x values of a pair table ([`PartChecker::pairs`]).
#[derive(Clone, Copy)]
enum XMin {
    /// x >= 0 (currents).
    Zero,
    /// x > 0: the bead frequency table is interpolated log-log, like `FerriteBead::new`
    /// requires (LoHuWiKa#131).
    AboveZero,
}

/// Values of `winding_return` (toroids only).
pub const WINDING_RETURNS: &[&str] = &["top", "outside"];

/// Values of `stray_axis` (axis of the dipole in the part frame, z = normal to the board).
pub const STRAY_AXES: &[&str] = &["x", "y", "z"];

/// Values of `spiral_shape`.
pub const SPIRAL_SHAPES: &[&str] = &["square", "hexagonal", "octagonal"];

/// Vacuum permeability in H/m.
const MU0: f64 = 4.0e-7 * std::f64::consts::PI;

/// Inductance of a planar spiral with the modified Wheeler formula (Mohan, del Mar
/// Hershenson, Boyd, Lee: "Simple accurate expressions for planar spiral inductances",
/// IEEE JSSC 34 (10), 1999, eq. 1 and table 1):
/// `L = K1 * mu0 * n^2 * d_avg / (1 + K2 * rho)`, `d_avg = (d_out + d_in) / 2`,
/// `rho = (d_out - d_in) / (d_out + d_in)`. Diameters in metres, result in henries.
/// Returns `None` for an unknown shape or `d_out <= d_in`.
///
/// ```
/// use lohuwika_libformat::part::modified_wheeler;
/// let l = modified_wheeler("square", 10.0, 0.004, 0.012).unwrap();
/// assert!((l - 0.9905e-6).abs() < 1e-9);
/// ```
pub fn modified_wheeler(shape: &str, turns: f64, d_in: f64, d_out: f64) -> Option<f64> {
    let (k1, k2) = match shape {
        "square" => (2.34, 2.75),
        "hexagonal" => (2.33, 3.82),
        "octagonal" => (2.25, 3.55),
        _ => return None,
    };
    if d_in.is_nan() || d_in < 0.0 || d_out <= d_in {
        return None;
    }
    let d_avg = 0.5 * (d_out + d_in);
    let rho = (d_out - d_in) / (d_out + d_in);
    Some(k1 * MU0 * turns * turns * d_avg / (1.0 + k2 * rho))
}

impl SpiralGeometry {
    /// Inductance from the geometry ([`modified_wheeler`]); `None` if the geometry is
    /// invalid.
    pub fn inductance(&self) -> Option<f64> {
        modified_wheeler(
            &self.shape,
            self.turns,
            self.inner_diameter,
            self.outer_diameter,
        )
    }
}

/// Keys only allowed for one or a few constructions: (key, constructions).
const RESTRICTED: &[(&str, &[&str])] = &[
    ("coupling", &["coupled"]),
    ("z_vs_frequency", &["ferrite_bead"]),
    ("z_vs_current", &["ferrite_bead"]),
    ("z_reference_frequency", &["ferrite_bead"]),
    ("turns", &["pcb_spiral"]),
    ("inner_diameter", &["pcb_spiral"]),
    ("outer_diameter", &["pcb_spiral"]),
    ("trace_width", &["pcb_spiral"]),
    ("spiral_shape", &["pcb_spiral"]),
    ("ground_plane_distance", &["pcb_spiral"]),
    ("winding_return", &["toroid"]),
    ("winding_return_radius", &["toroid"]),
];

/// Keys a construction needs: (construction, keys).
const REQUIRED: &[(&str, &[&str])] = &[
    ("coupled", &["coupling"]),
    ("ferrite_bead", &["z_vs_frequency"]),
    (
        "pcb_spiral",
        &["turns", "inner_diameter", "outer_diameter", "trace_width"],
    ),
];

impl PartChecker<'_> {
    pub(crate) fn check_inductor(&mut self, t: &Table) {
        let where_ = "[inductor]";
        self.ctx.keys(
            t,
            where_,
            &[
                req("construction", VT::String),
                opt("rated_current", VT::Value),
                opt("l_vs_current", VT::Array),
                opt("coupling", VT::Number),
                opt("z_vs_frequency", VT::Array),
                opt("z_vs_current", VT::Array),
                opt("z_reference_frequency", VT::Value),
                opt("turns", VT::Number),
                opt("inner_diameter", VT::Value),
                opt("outer_diameter", VT::Value),
                opt("trace_width", VT::Value),
                opt("spiral_shape", VT::String),
                opt("ground_plane_distance", VT::Value),
                opt("stray_dipole", VT::Value),
                opt("stray_axis", VT::String),
                opt("gap_position", VT::String),
                opt("gap_width_mm", VT::Number),
                opt("winding_return", VT::String),
                opt("winding_return_radius", VT::Value),
            ],
            &[],
        );
        let mut info = InductorInfo::default();
        let construction = self.ctx.choice(t, "construction", CONSTRUCTIONS, where_);
        if let Some(c) = &construction {
            info.construction = c.clone();
            for (key, allowed) in RESTRICTED {
                if allowed.contains(&c.as_str()) {
                    continue;
                }
                if let Some(e) = t.entry(key) {
                    let loc = self.ctx.at_pos(e.key_span.start);
                    self.ctx.report(
                        "E0004",
                        loc,
                        format!("key `{key}` is not allowed in {where_} with construction `{c}`"),
                        format!("`{key}` belongs to construction {}", quoted(allowed)),
                        key.len(),
                    );
                }
            }
            for (cons, keys) in REQUIRED {
                if *cons != c.as_str() {
                    continue;
                }
                for key in *keys {
                    if !t.contains(key) {
                        let loc = self.ctx.at_table(t);
                        self.ctx.report(
                            "E0005",
                            loc,
                            format!(
                                "missing required key `{key}` in {where_} with construction `{c}`"
                            ),
                            format!("add `{key} = ...`"),
                            1,
                        );
                    }
                }
            }
        }
        let id = self.info.id.clone();

        info.rated_current = self.positive_quantity(t, "rated_current", "A", where_);
        info.l_vs_current = self.pairs(t, "l_vs_current", ("A", "H"), XMin::Zero, where_);
        for w in 1..info.l_vs_current.len() {
            if info.l_vs_current[w].1 > info.l_vs_current[w - 1].1 {
                if let Some(n) = t
                    .get("l_vs_current")
                    .and_then(Node::as_array)
                    .and_then(|a| a.get(w))
                {
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E1370",
                        loc,
                        format!("{id}: l_vs_current must not rise with current"),
                        format!(
                            "{} H at {} A is above {} H at {} A",
                            fmt_g(info.l_vs_current[w].1),
                            fmt_g(info.l_vs_current[w].0),
                            fmt_g(info.l_vs_current[w - 1].1),
                            fmt_g(info.l_vs_current[w - 1].0)
                        ),
                        len,
                    );
                }
                break;
            }
        }

        if let Some(n) = t.get("coupling").filter(|n| n.is_number()) {
            let k = n.as_f64().unwrap_or(f64::NAN);
            if k.abs() < 1.0 {
                info.coupling = Some(k);
            } else {
                let loc = self.ctx.at(n);
                let len = self.ctx.value_len(n);
                self.ctx.report(
                    "E1371",
                    loc,
                    format!("{id}: coupling k must satisfy |k| < 1"),
                    "k is the coupling factor M / sqrt(L1 * L2); |k| = 1 is an ideal transformer, which the inductor model does not cover",
                    len,
                );
            }
        }

        info.z_vs_frequency =
            self.pairs(t, "z_vs_frequency", ("Hz", "Ohm"), XMin::AboveZero, where_);
        info.z_vs_current = self.pairs(t, "z_vs_current", ("A", "Ohm"), XMin::Zero, where_);
        info.z_reference_frequency =
            self.positive_quantity(t, "z_reference_frequency", "Hz", where_);
        if t.contains("z_vs_current") && !t.contains("z_reference_frequency") {
            let loc = self.ctx.at_table(t);
            self.ctx.report(
                "E0005",
                loc,
                format!(
                    "missing required key `z_reference_frequency` in {where_} with `z_vs_current`"
                ),
                "add the frequency at which the derating table was measured, e.g. \"100 MHz\"",
                1,
            );
        }

        if construction.as_deref() == Some("pcb_spiral") {
            let turns = match t.get("turns").and_then(Node::as_f64) {
                Some(v) if v > 0.0 && v.is_finite() => Some(v),
                Some(v) => {
                    self.out_of_range(t, "turns", v, where_);
                    None
                }
                None => None,
            };
            let d_in = self.nonnegative_quantity(t, "inner_diameter", "m", where_);
            let d_out = self.positive_quantity(t, "outer_diameter", "m", where_);
            let width = self.positive_quantity(t, "trace_width", "m", where_);
            let shape = self
                .ctx
                .choice(t, "spiral_shape", SPIRAL_SHAPES, where_)
                .or_else(|| (!t.contains("spiral_shape")).then(|| "square".to_string()));
            if let (Some(din), Some(dout)) = (d_in, d_out) {
                if dout <= din {
                    let n = t.get("outer_diameter").unwrap_or(&t.entries[0].value);
                    let loc = self.ctx.at(n);
                    let len = self.ctx.value_len(n);
                    self.ctx.report(
                        "E1372",
                        loc,
                        format!("{id}: outer diameter must be larger than inner"),
                        format!(
                            "outer_diameter is {} m, inner_diameter {} m",
                            fmt_g(dout),
                            fmt_g(din)
                        ),
                        len,
                    );
                } else if let (Some(turns), Some(trace_width), Some(shape)) = (turns, width, shape)
                {
                    info.spiral = Some(SpiralGeometry {
                        shape,
                        turns,
                        inner_diameter: din,
                        outer_diameter: dout,
                        trace_width,
                    });
                }
            }
            info.ground_plane_distance =
                self.positive_quantity(t, "ground_plane_distance", "m", where_);
        }

        info.stray_dipole = self.nonnegative_quantity(t, "stray_dipole", "m^2", where_);
        info.stray_axis = self.ctx.choice(t, "stray_axis", STRAY_AXES, where_);
        info.gap_position = self.ctx.choice(t, "gap_position", GAP_POSITIONS, where_);
        if let Some(v) = t.get("gap_width_mm").and_then(Node::as_f64) {
            if v >= 0.0 && v.is_finite() {
                info.gap_width_mm = Some(v);
            } else {
                self.out_of_range(t, "gap_width_mm", v, where_);
            }
        }
        info.winding_return = self
            .ctx
            .choice(t, "winding_return", WINDING_RETURNS, where_);
        info.winding_return_radius =
            self.positive_quantity(t, "winding_return_radius", "m", where_);
        if construction.as_deref() == Some("toroid") && t.contains("winding_return_radius") {
            for key in ["winding_return", "stray_dipole"] {
                if !t.contains(key) {
                    let loc = self.ctx.at_table(t);
                    self.ctx.report(
                        "E0005",
                        loc,
                        format!(
                            "missing required key `{key}` in {where_} with `winding_return_radius`"
                        ),
                        "the return wire is compared with the turn of the winding around the ring",
                        1,
                    );
                }
            }
        }
        self.info.inductor = Some(info);
    }

    /// The engine couples the two `L` elements of the model: any other number of them would leave
    /// `coupling` without effect (LoHuWiKa#287). Only for a model without errors.
    pub(crate) fn check_windings(&mut self, root: &Table) {
        let coupled = |i: &InductorInfo| i.construction == "coupled" && i.coupling.is_some();
        if !self.info.inductor.as_ref().is_some_and(coupled) {
            return;
        }
        let table = |key: &str| root.get(key).and_then(Node::as_table);
        let (Some(model), Some(n)) = (
            table("model"),
            table("inductor").and_then(|t| t.get("coupling")),
        ) else {
            return;
        };
        let is_l = |t: &Table, key: &str| t.get(key).and_then(Node::as_str) == Some("L");
        let elements = model.get("elements").and_then(Node::as_array);
        let found = usize::from(is_l(model, "element"))
            + elements
                .unwrap_or_default()
                .iter()
                .filter_map(Node::as_table)
                .filter(|e| is_l(e, "type"))
                .count();
        if found != 2 {
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            self.ctx.report(
                "E1371",
                loc,
                format!(
                    "{}: coupling needs exactly two `L` elements in [model], found {found}",
                    self.info.id
                ),
                "write each winding as an element of type `L`, its first node is the dotted end",
                len,
            );
        }
    }

    /// E0033 for a value outside its range; `[0, inf]` or `(0, inf]` per key.
    fn out_of_range(&mut self, t: &Table, key: &str, v: f64, where_: &str) {
        let Some(n) = t.get(key) else { return };
        if !v.is_finite() {
            return self.not_finite(n, key, where_);
        }
        let loc = self.ctx.at(n);
        let len = self.ctx.value_len(n);
        let range = if matches!(
            key,
            "gap_width_mm"
                | "stray_dipole"
                | "inner_diameter"
                | "current_a"
                | "clock_scaling_a_per_mhz"
        ) {
            "must not be negative"
        } else {
            "must be positive"
        };
        self.ctx.report(
            "E0033",
            loc,
            format!("`{key}` ({}) in {where_} {range}", fmt_g(v)),
            "",
            len,
        );
    }

    pub(super) fn positive_quantity(
        &mut self,
        t: &Table,
        key: &str,
        unit: &str,
        where_: &str,
    ) -> Option<f64> {
        let n = t.get(key)?;
        let v = self.node_quantity(n, unit, &format!("`{key}` in {where_}"))?;
        if v > 0.0 && v.is_finite() {
            Some(v)
        } else {
            self.out_of_range(t, key, v, where_);
            None
        }
    }

    pub(super) fn nonnegative_quantity(
        &mut self,
        t: &Table,
        key: &str,
        unit: &str,
        where_: &str,
    ) -> Option<f64> {
        let n = t.get(key)?;
        let v = self.node_quantity(n, unit, &format!("`{key}` in {where_}"))?;
        if v >= 0.0 && v.is_finite() {
            Some(v)
        } else {
            self.out_of_range(t, key, v, where_);
            None
        }
    }

    /// A table of `[x, y]` pairs: x at least `x_min` (see [`XMin`]) and strictly
    /// increasing (E0092), y positive (E0033). Returns the pairs read so far without error.
    fn pairs(
        &mut self,
        t: &Table,
        key: &str,
        units: (&str, &str),
        x_min: XMin,
        where_: &str,
    ) -> Vec<(f64, f64)> {
        let mut out: Vec<(f64, f64)> = Vec::new();
        let Some(n) = t.get(key) else {
            return out;
        };
        let Some(a) = n.as_array() else {
            return out;
        };
        if a.is_empty() {
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            self.ctx.report(
                "E0006",
                loc,
                format!("`{key}` in {where_} must have at least one [x, y] pair"),
                format!("e.g. {key} = [[\"0 {}\", \"1 {}\"]]", units.0, units.1),
                len,
            );
            return out;
        }
        for (i, e) in a.iter().enumerate() {
            let what = format!("entry {} of `{key}` in {where_}", i + 1);
            let pair = e.as_array().filter(|p| p.len() == 2);
            let Some(p) = pair else {
                let loc = self.ctx.at(e);
                let len = self.ctx.value_len(e);
                self.ctx.report(
                    "E0006",
                    loc,
                    format!("{what} must be a pair [x, y], found {}", e.type_name()),
                    format!("write [\"1 {}\", \"2 {}\"]", units.0, units.1),
                    len,
                );
                return Vec::new();
            };
            let x = self.node_quantity(&p[0], units.0, &what);
            let y = self.node_quantity(&p[1], units.1, &what);
            let (Some(x), Some(y)) = (x, y) else {
                return Vec::new();
            };
            let x_ok = x.is_finite()
                && match x_min {
                    XMin::Zero => x >= 0.0,
                    XMin::AboveZero => x > 0.0,
                };
            if !x_ok || !(y > 0.0 && y.is_finite()) {
                let bad = if x_ok { &p[1] } else { &p[0] };
                let loc = self.ctx.at(bad);
                let len = self.ctx.value_len(bad);
                let x_rule = match x_min {
                    XMin::Zero => "x must not be negative",
                    XMin::AboveZero => "x must be positive",
                };
                self.ctx.report(
                    "E0033",
                    loc,
                    format!(
                        "{what}: {x_rule} and y must be positive, found [{}, {}]",
                        fmt_g(x),
                        fmt_g(y)
                    ),
                    "",
                    len,
                );
                return Vec::new();
            }
            if let Some(&(px, _)) = out.last() {
                if x <= px {
                    let loc = self.ctx.at(&p[0]);
                    let len = self.ctx.value_len(&p[0]);
                    self.ctx.report(
                        "E0092",
                        loc,
                        format!(
                            "x of `{key}` is not strictly increasing ({} is followed by {})",
                            fmt_g(px),
                            fmt_g(x)
                        ),
                        "sort the pairs by x and remove duplicate x values",
                        len,
                    );
                    return Vec::new();
                }
            }
            out.push((x, y));
        }
        out
    }

    /// A number or quantity string in `unit` (E0006, E0032, E0030, E0031).
    pub(super) fn node_quantity(&mut self, n: &Node, unit: &str, what: &str) -> Option<f64> {
        if n.is_number() {
            return n.as_f64();
        }
        let Some(text) = n.as_str() else {
            let loc = self.ctx.at(n);
            let len = self.ctx.value_len(n);
            self.ctx.report(
                "E0006",
                loc,
                format!(
                    "{what} must be a number or quantity, found {}",
                    n.type_name()
                ),
                format!("write a quantity such as \"1 {unit}\""),
                len,
            );
            return None;
        };
        let q = parse_quantity(text);
        let loc = self.ctx.at(n);
        let len = self.ctx.value_len(n);
        match q.kind() {
            QuantityError::Malformed => {
                self.ctx.report(
                    "E0032",
                    loc,
                    format!("`{text}` is not a valid quantity"),
                    format!("write a number with optional SI prefix and unit, e.g. \"1 {unit}\""),
                    len,
                );
                None
            }
            QuantityError::UnknownUnit => {
                let sug = suggest(&q.bad_unit, &known_units());
                let hint = if sug.is_empty() {
                    format!("the unit is `{unit}`")
                } else {
                    format!("did you mean `{sug}`?")
                };
                self.ctx.report(
                    "E0030",
                    loc,
                    format!("unknown unit `{}` in `{text}`", q.bad_unit),
                    hint,
                    len,
                );
                None
            }
            QuantityError::None => {
                if !q.q.unit.is_empty() && q.q.unit != unit {
                    self.ctx.report(
                        "E0031",
                        loc,
                        format!("`{text}` is in `{}`, but {what} expects `{unit}`", q.q.unit),
                        format!("write the value in `{unit}`"),
                        len,
                    );
                    return None;
                }
                Some(q.q.value)
            }
        }
    }
}

fn quoted(items: &[&str]) -> String {
    items
        .iter()
        .map(|s| format!("`{s}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests;
