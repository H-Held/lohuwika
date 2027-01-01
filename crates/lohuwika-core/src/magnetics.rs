// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Inductor construction data for the engine (LoHuWiKa#109): saturation curve `L(I)` and
//! ferrite bead impedance with DC-bias derating. The library format (`[inductor]`, SPEC
//! section 13.4) carries the same tables; libcheck reports the codes E1370 to E1372, the
//! engine repeats the checks with the same messages.
//!
//! ```
//! use lohuwika_core::magnetics::InductorCurve;
//! // 10 uH up to 1 A, 5 uH at 2 A: incremental inductance, linear between the points.
//! let c = InductorCurve::new("L1", &[(0.0, 10e-6), (1.0, 10e-6), (2.0, 5e-6)]).unwrap();
//! assert!((c.inductance(1.5) - 7.5e-6).abs() < 1e-18);
//! // Flux = integral of L over the current: 10 uWb up to 1 A, then 7.5 uWb more.
//! assert!((c.flux(2.0) - 17.5e-6).abs() < 1e-18);
//! assert!((c.flux(-2.0) + 17.5e-6).abs() < 1e-18);
//! ```

use crate::error::{invalid, Result};

/// Incremental inductance over DC current (`l_vs_current`), not rising.
///
/// The table holds the small-signal inductance `dPhi/dI` at a DC current, as inductor
/// datasheets show it. Between points the inductance is linear in the current; below the
/// first point it is the first value, above the last point the last value (the engine
/// notes this once per run). The curve is symmetric: `L(-I) = L(I)`.
#[derive(Debug, Clone, PartialEq)]
pub struct InductorCurve {
    name: String,
    /// `(amperes, henries)`, amperes strictly increasing from >= 0.
    points: Vec<(f64, f64)>,
    /// Flux at each point (integral of L from 0 A).
    flux_at: Vec<f64>,
}

impl InductorCurve {
    /// Checks and stores the table; `name` is used in messages.
    ///
    /// # Errors
    /// Empty table, negative or not strictly increasing currents, non-positive or
    /// non-finite inductance, or an inductance that rises with the current
    /// (`error E1370: <name>: l_vs_current must not rise with current`).
    pub fn new(name: &str, points: &[(f64, f64)]) -> Result<Self> {
        if points.is_empty() {
            return invalid(format!("{name}: l_vs_current needs at least one point"));
        }
        for (k, &(i, l)) in points.iter().enumerate() {
            if !(i >= 0.0 && i.is_finite() && l > 0.0 && l.is_finite()) {
                return invalid(format!(
                    "{name}: l_vs_current needs currents >= 0 and positive finite inductances"
                ));
            }
            if k > 0 {
                let (pi, pl) = points[k - 1];
                if i <= pi {
                    return invalid(format!(
                        "{name}: l_vs_current currents must be strictly increasing"
                    ));
                }
                if l > pl {
                    return invalid(format!(
                        "error E1370: {name}: l_vs_current must not rise with current"
                    ));
                }
            }
        }
        let mut flux_at = Vec::with_capacity(points.len());
        // Below the first point L is constant.
        let mut phi = points[0].0 * points[0].1;
        flux_at.push(phi);
        for w in points.windows(2) {
            let ((i0, l0), (i1, l1)) = (w[0], w[1]);
            phi += 0.5 * (l0 + l1) * (i1 - i0);
            flux_at.push(phi);
        }
        Ok(Self {
            name: name.to_string(),
            points: points.to_vec(),
            flux_at,
        })
    }

    /// The curve with its currents times `amperes` and its inductances times `henries` (0 is
    /// allowed: no flux) under another name (coupled windings, LoHuWiKa#328).
    pub(crate) fn scaled(&self, name: &str, amperes: f64, henries: f64) -> Self {
        let points = self.points.iter();
        let flux = self.flux_at.iter();
        Self {
            name: name.to_string(),
            points: points.map(|&(i, l)| (i * amperes, l * henries)).collect(),
            flux_at: flux.map(|phi| phi * (amperes * henries)).collect(),
        }
    }

    /// Name given to [`new`](Self::new).
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Current of the last table point in amperes.
    #[must_use]
    pub fn last_current(&self) -> f64 {
        self.points[self.points.len() - 1].0
    }

    /// True if `|amps|` lies above the last table point.
    #[must_use]
    pub fn beyond_table(&self, amps: f64) -> bool {
        amps.abs() > self.last_current()
    }

    /// Segment index `k` with `points[k].0 <= x < points[k + 1].0`, or `None` outside.
    fn segment(&self, x: f64) -> Option<usize> {
        if x < self.points[0].0 || x >= self.last_current() {
            return None;
        }
        // Tables are short; a linear scan is fine.
        (0..self.points.len() - 1).find(|&k| x < self.points[k + 1].0)
    }

    /// Incremental inductance in henries at `amps` (either sign).
    #[must_use]
    pub fn inductance(&self, amps: f64) -> f64 {
        let x = amps.abs();
        let first = self.points[0];
        if x < first.0 {
            return first.1;
        }
        self.inductance_in(self.segment(x), x)
    }

    /// Inductance at `x >= points[0].0` in segment `k` (from [`segment`](Self::segment));
    /// `None`: the last point.
    fn inductance_in(&self, k: Option<usize>, x: f64) -> f64 {
        match k {
            Some(k) => {
                let ((i0, l0), (i1, l1)) = (self.points[k], self.points[k + 1]);
                l0 + (l1 - l0) * (x - i0) / (i1 - i0)
            }
            None => self.points[self.points.len() - 1].1,
        }
    }

    /// Flux linkage in webers at `amps`: the integral of [`inductance`](Self::inductance)
    /// from 0 A, odd in the current.
    #[must_use]
    pub fn flux(&self, amps: f64) -> f64 {
        self.flux_and_inductance(amps).0
    }

    /// [`flux`](Self::flux) and [`inductance`](Self::inductance) at `amps` with one segment
    /// search, the same values (compiled solver, LoHuWiKa#163).
    #[must_use]
    pub(crate) fn flux_and_inductance(&self, amps: f64) -> (f64, f64) {
        let x = amps.abs();
        let first = self.points[0];
        if x < first.0 {
            return ((first.1 * x).copysign(amps), first.1);
        }
        // One segment search for the flux and the inductance (per Newton step).
        let seg = self.segment(x);
        let k = seg.unwrap_or(self.points.len() - 1);
        let (i0, l0) = self.points[k];
        let l = self.inductance_in(seg, x);
        (
            (self.flux_at[k] + 0.5 * (l0 + l) * (x - i0)).copysign(amps),
            l,
        )
    }

    /// Notice text for a current above the last point (see [`beyond_table`](Self::beyond_table)).
    #[must_use]
    pub fn notice(&self, amps: f64) -> String {
        format!(
            "{}: current {} A above the last l_vs_current point ({} A); inductance of the last point used",
            self.name,
            short(amps.abs()),
            short(self.last_current())
        )
    }
}

/// Ferrite bead: impedance magnitude over frequency at 0 A and its DC-bias derating.
///
/// `Z(f, I) = Z_f(f) * Z_I(I) / Z_I(0)`: the frequency curve `z_vs_frequency` scaled by the
/// derating table `z_vs_current` (measured at `z_reference_frequency`). `Z_f` is
/// interpolated log-log (impedance curves are straight on log axes), `Z_I` linearly in the
/// current. Below the first or above the last point the end value holds; a current above
/// the last derating point is noted once in [`notices`](Self::notices).
///
/// ```
/// use lohuwika_core::magnetics::FerriteBead;
/// let mut bead = FerriteBead::new(
///     "FB1",
///     &[(1e6, 5.0), (100e6, 105.0), (1e9, 60.0)],
///     &[(0.0, 105.0), (1.0, 15.0), (2.0, 4.0)],
///     100e6,
/// ).unwrap();
/// assert!((bead.impedance(100e6, 1.0) - 15.0).abs() < 1e-9);
/// assert!(bead.notices().is_empty());
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct FerriteBead {
    name: String,
    z_f: Vec<(f64, f64)>,
    z_i: Vec<(f64, f64)>,
    notices: Vec<String>,
}

impl FerriteBead {
    /// Checks and stores the tables. `z_vs_current` may be empty (no derating).
    ///
    /// # Errors
    /// Empty frequency table, non-positive values, x values not strictly increasing, or a
    /// non-positive reference frequency.
    pub fn new(
        name: &str,
        z_vs_frequency: &[(f64, f64)],
        z_vs_current: &[(f64, f64)],
        reference_frequency: f64,
    ) -> Result<Self> {
        let ok = |t: &[(f64, f64)], positive_x: bool| {
            t.iter().all(|&(x, y)| {
                x.is_finite()
                    && y.is_finite()
                    && y > 0.0
                    && if positive_x { x > 0.0 } else { x >= 0.0 }
            }) && t.windows(2).all(|w| w[1].0 > w[0].0)
        };
        if z_vs_frequency.is_empty() || !ok(z_vs_frequency, true) || !ok(z_vs_current, false) {
            return invalid(format!(
                "{name}: bead tables need positive values and strictly increasing x"
            ));
        }
        if !(reference_frequency > 0.0 && reference_frequency.is_finite()) {
            return invalid(format!("{name}: z_reference_frequency must be positive"));
        }
        // `z_vs_current` was measured at `reference_frequency`; only its ratio to the 0 A
        // value is used, so both tables need not agree exactly at that frequency.
        Ok(Self {
            name: name.to_string(),
            z_f: z_vs_frequency.to_vec(),
            z_i: z_vs_current.to_vec(),
            notices: Vec::new(),
        })
    }

    /// Impedance magnitude in ohms at `hertz` for the DC operating current `amps` (either
    /// sign), for example the current of an operating point.
    pub fn impedance(&mut self, hertz: f64, amps: f64) -> f64 {
        // Only the first notice is kept: no text after that.
        if self.notices.is_empty() {
            self.notices.extend(self.notice(amps));
        }
        self.magnitude(hertz, amps)
    }

    /// [`impedance`](Self::impedance) without a notice.
    fn magnitude(&self, hertz: f64, amps: f64) -> f64 {
        let zf = log_log(&self.z_f, hertz);
        if self.z_i.is_empty() {
            return zf;
        }
        zf * linear(&self.z_i, amps.abs()) / self.z_i[0].1
    }

    /// Notice text for a current above the last point of `z_vs_current`.
    pub(crate) fn notice(&self, amps: f64) -> Option<String> {
        let (last, _) = *self.z_i.last()?;
        let x = amps.abs();
        (x > last).then(|| {
            format!(
                "{}: current {} A above the last z_vs_current point ({} A); impedance of the last point used",
                self.name,
                short(x),
                short(last)
            )
        })
    }

    /// Impedance from the tables over that of `ohms` parallel to `henries`, at the DC current
    /// `amps`. Below the first and above the last frequency of the table the factor there holds.
    pub(crate) fn factor(&self, hertz: f64, amps: f64, [henries, ohms]: [f64; 2]) -> f64 {
        let hz = hertz.clamp(self.z_f[0].0, self.z_f[self.z_f.len() - 1].0);
        let x = 2.0 * std::f64::consts::PI * hz * henries;
        // |j x R / (R + j x)|
        let model = x * ohms / (x * x + ohms * ohms).sqrt();
        self.magnitude(hz, amps) / model
    }

    /// Notices of this bead (at most one).
    #[must_use]
    pub fn notices(&self) -> &[String] {
        &self.notices
    }
}

/// Linear interpolation in a table with strictly increasing x, clamped at the ends.
fn linear(t: &[(f64, f64)], x: f64) -> f64 {
    if x <= t[0].0 {
        return t[0].1;
    }
    for w in t.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x < x1 {
            return y0 + (y1 - y0) * (x - x0) / (x1 - x0);
        }
    }
    t[t.len() - 1].1
}

/// Log-log interpolation in a table with positive values, clamped at the ends.
fn log_log(t: &[(f64, f64)], x: f64) -> f64 {
    if x <= t[0].0 {
        return t[0].1;
    }
    for w in t.windows(2) {
        let ((x0, y0), (x1, y1)) = (w[0], w[1]);
        if x < x1 {
            let s = lohuwika_math::ln(x / x0) / lohuwika_math::ln(x1 / x0);
            return y0 * lohuwika_math::powf(y1 / y0, s);
        }
    }
    t[t.len() - 1].1
}

/// Short number text for notices: 6 decimals, trailing zeros removed.
fn short(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    s.to_string()
}

#[cfg(test)]
mod tests {
    use super::{FerriteBead, InductorCurve};

    /// Cleanup 203 (T2): one search gives exactly the values of `flux` and `inductance`, for
    /// both signs, below the first point, inside and beyond the table.
    #[test]
    fn flux_and_inductance_match_the_single_calls() {
        let curve = InductorCurve::new("L1", &[(0.5, 10e-6), (1.0, 8e-6), (2.0, 3e-6)])
            .expect("valid table");
        for amps in [0.0, 0.2, -0.2, 0.5, 0.75, -0.75, 1.5, -2.0, 3.0, -3.0] {
            let (phi, l) = curve.flux_and_inductance(amps);
            assert_eq!(phi.to_bits(), curve.flux(amps).to_bits(), "{amps}");
            assert_eq!(l.to_bits(), curve.inductance(amps).to_bits(), "{amps}");
        }
        // Odd flux, even inductance.
        assert_eq!(curve.flux(-1.5), -curve.flux(1.5));
        assert_eq!(curve.inductance(-1.5), curve.inductance(1.5));
    }

    #[test]
    fn a_wrong_inductor_table_names_the_fault() {
        let values = "L1: l_vs_current needs currents >= 0 and positive finite inductances";
        let order = "L1: l_vs_current currents must be strictly increasing";
        for (table, text) in [
            (vec![], "L1: l_vs_current needs at least one point"),
            (vec![(-1.0, 1e-6)], values),
            (vec![(0.0, 0.0)], values),
            (vec![(0.0, f64::INFINITY)], values),
            (vec![(f64::NAN, 1e-6)], values),
            (vec![(1.0, 2e-6), (1.0, 1e-6)], order),
        ] {
            let err = InductorCurve::new("L1", &table).expect_err("refused");
            assert_eq!(err.message(), text, "{table:?}");
        }
        // Equal inductances do not rise.
        assert!(InductorCurve::new("L1", &[(0.0, 1e-6), (1.0, 1e-6)]).is_ok());
    }

    #[test]
    fn scaling_a_curve_scales_current_inductance_and_flux() {
        // 4 H up to 1 A, 2 H at 2 A; currents x 2, inductances x 0.5.
        let curve = InductorCurve::new("L1", &[(1.0, 4.0), (2.0, 2.0)]).expect("table");
        let scaled = curve.scaled("L2", 2.0, 0.5);
        assert_eq!(scaled.name(), "L2");
        assert_eq!(scaled.last_current(), 4.0);
        assert!(!scaled.beyond_table(-4.0) && scaled.beyond_table(-4.5));
        assert_eq!(scaled.inductance(3.0), 1.5);
        // Flux at 4 A: 2 A * 2 H + mean of 2 H and 1 H over 2 A = 7 Wb.
        assert_eq!(scaled.flux(4.0), 7.0);
        let off = curve.scaled("L3", 1.0, 0.0);
        assert_eq!((off.inductance(1.5), off.flux(1.5)), (0.0, 0.0));
    }

    #[test]
    fn a_bead_needs_a_positive_reference_frequency() {
        for f in [0.0, -1.0, f64::INFINITY, f64::NAN] {
            let err = FerriteBead::new("FB1", &[(1e6, 5.0)], &[], f).expect_err("refused");
            assert_eq!(
                err.message(),
                "FB1: z_reference_frequency must be positive",
                "{f}"
            );
        }
    }

    #[test]
    fn a_bead_interpolates_on_log_axes_and_holds_its_ends() {
        // |Z| proportional to f between the points; half derating at 1 A.
        let mut bead = FerriteBead::new(
            "FB1",
            &[(1e6, 10.0), (1e8, 1000.0)],
            &[(0.0, 8.0), (2.0, 0.5)],
            1e6,
        )
        .expect("tables");
        // ln and pow round: a few ulp of 100.
        assert!((bead.impedance(1e7, 0.0) - 100.0).abs() < 1e-11);
        assert_eq!(bead.impedance(1.0, 0.0), 10.0);
        assert_eq!(bead.impedance(1e9, 0.0), 1000.0);
        // Linear in the current: 8 - 7.5 / 2 = 4.25 of 8, either sign.
        assert_eq!(bead.impedance(1.0, -1.0), 5.3125);
        assert!(bead.notice(2.0).is_none());
    }
}
