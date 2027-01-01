// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Curves of part files as functions (library/SPEC.md section 13, LoHuWiKa#011).

use lohuwika_core::expr::TapeCurve;
use lohuwika_libformat::part::def::{CurveDef, Extrapolation, Interpolation};

/// Curve with everything its evaluation needs.
#[derive(Debug, Clone, PartialEq)]
pub struct CurveTable {
    def: CurveDef,
    /// Slope at every point, only for `cubic`.
    slopes: Vec<f64>,
}

impl CurveTable {
    /// Curve of `def`, whose `x` increases strictly and has at least two points.
    ///
    /// ```
    /// use lohuwika_libformat::part::def::{CurveDef, Extrapolation, Interpolation};
    /// use lohuwika_spice::expr::CurveTable;
    /// let c = CurveTable::new(CurveDef {
    ///     name: "load".into(),
    ///     x: vec![0.0, 10.0],
    ///     y: vec![1.0, 3.0],
    ///     x_unit: "V".into(),
    ///     interpolation: Interpolation::Linear,
    ///     extrapolation: Extrapolation::Clamp,
    /// });
    /// assert_eq!(c.at(5.0), (2.0, 0.2));
    /// assert_eq!(c.at(11.0), (3.0, 0.0));
    /// ```
    #[must_use]
    pub fn new(def: CurveDef) -> Self {
        let slopes = match def.interpolation {
            Interpolation::Cubic => monotone_slopes(&def.x, &def.y),
            Interpolation::Linear | Interpolation::Step => Vec::new(),
        };
        Self { def, slopes }
    }

    /// Name in the part file.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.def.name
    }

    /// The x values.
    #[must_use]
    pub fn x(&self) -> &[f64] {
        &self.def.x
    }

    /// Unit of x.
    #[must_use]
    pub fn x_unit(&self) -> &str {
        &self.def.x_unit
    }

    /// Lowest and highest x when a value outside is an error, see [`Self::at`].
    #[must_use]
    pub fn required_range(&self) -> Option<(f64, f64)> {
        let error = self.def.extrapolation == Extrapolation::Error;
        self.def
            .x
            .first()
            .copied()
            .zip(self.def.x.last().copied())
            .filter(|_| error)
    }

    /// Value and slope at `v`. With `extrapolation = "error"` the end points count outside: an
    /// iteration of the solver may pass there, only its result must not.
    #[must_use]
    pub fn at(&self, v: f64) -> (f64, f64) {
        let (x, y) = (&self.def.x, &self.def.y);
        let (Some(&first), Some(&last)) = (x.first(), x.last()) else {
            return (0.0, 0.0);
        };
        if v.is_nan() {
            return (v, v);
        }
        if v < first || v > last {
            let k = if v < first { 0 } else { x.len() - 1 };
            return match self.def.extrapolation {
                Extrapolation::Zero => (0.0, 0.0),
                Extrapolation::Clamp | Extrapolation::Error => (y[k], 0.0),
                Extrapolation::Linear => {
                    let slope = self.end_slope(k);
                    (y[k] + slope * (v - x[k]), slope)
                }
            };
        }
        // Segment `k` from x[k] to x[k + 1]; the last point belongs to the last segment.
        let k = x.partition_point(|p| *p <= v).clamp(1, x.len() - 1) - 1;
        let (width, rise) = (x[k + 1] - x[k], y[k + 1] - y[k]);
        let part = (v - x[k]) / width;
        match self.def.interpolation {
            Interpolation::Step if v == last => (y[k + 1], 0.0),
            Interpolation::Step => (y[k], 0.0),
            Interpolation::Linear if v == last => (y[k + 1], rise / width),
            Interpolation::Linear => (y[k] + part * rise, rise / width),
            Interpolation::Cubic => {
                let (a, b) = (self.slopes[k] * width, self.slopes[k + 1] * width);
                // Hermite form around y[k].
                let (c2, c3) = (3.0 * rise - 2.0 * a - b, a + b - 2.0 * rise);
                let value = y[k] + part * (a + part * (c2 + part * c3));
                let slope = (a + part * (2.0 * c2 + 3.0 * part * c3)) / width;
                (value, slope)
            }
        }
    }

    /// Slope of the first (`k` = 0) or last segment at its end.
    fn end_slope(&self, k: usize) -> f64 {
        let (x, y) = (&self.def.x, &self.def.y);
        let j = k.max(1);
        match self.def.interpolation {
            Interpolation::Step => 0.0,
            Interpolation::Linear => (y[j] - y[j - 1]) / (x[j] - x[j - 1]),
            Interpolation::Cubic => self.slopes[k],
        }
    }
}

impl TapeCurve for CurveTable {
    fn at(&self, x: f64) -> (f64, f64) {
        Self::at(self, x)
    }
}

/// Slopes of the monotone cubic of Fritsch and Carlson (SIAM J. Numer. Anal. 17, 1980).
fn monotone_slopes(x: &[f64], y: &[f64]) -> Vec<f64> {
    let secants: Vec<f64> = x
        .windows(2)
        .zip(y.windows(2))
        .map(|(x, y)| (y[1] - y[0]) / (x[1] - x[0]))
        .collect();
    let (Some(&first), Some(&last)) = (secants.first(), secants.last()) else {
        return vec![0.0; x.len()];
    };
    let mut m = vec![first];
    m.extend(secants.windows(2).map(|d| {
        if d[0] * d[1] > 0.0 {
            0.5 * (d[0] + d[1])
        } else {
            0.0
        }
    }));
    m.push(last);
    for (k, d) in secants.iter().enumerate() {
        if *d == 0.0 {
            (m[k], m[k + 1]) = (0.0, 0.0);
            continue;
        }
        let (a, b) = (m[k] / d, m[k + 1] / d);
        let size = a * a + b * b;
        if size > 9.0 {
            let shrink = 3.0 / size.sqrt();
            (m[k], m[k + 1]) = (shrink * a * d, shrink * b * d);
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(interpolation: Interpolation, extrapolation: Extrapolation) -> CurveTable {
        CurveTable::new(CurveDef {
            name: "c".into(),
            x: vec![0.0, 1.0, 3.0, 4.0],
            y: vec![0.0, 2.0, 3.0, 3.0],
            x_unit: "V".into(),
            interpolation,
            extrapolation,
        })
    }

    #[test]
    fn values_and_slopes_between_the_points() {
        let c = curve(Interpolation::Linear, Extrapolation::Clamp);
        assert_eq!(c.at(0.5), (1.0, 2.0));
        assert_eq!(c.at(2.0), (2.5, 0.5));
        assert_eq!(c.at(4.0), (3.0, 0.0));
        let c = curve(Interpolation::Step, Extrapolation::Clamp);
        assert_eq!(
            [0.0, 0.99, 1.0, 2.9, 3.0, 4.0].map(|v| c.at(v).0),
            [0.0, 0.0, 2.0, 2.0, 3.0, 3.0]
        );
    }

    #[test]
    fn the_cubic_hits_the_points_and_never_overshoots() {
        let c = curve(Interpolation::Cubic, Extrapolation::Clamp);
        for (x, y) in [(0.0, 0.0), (1.0, 2.0), (3.0, 3.0), (4.0, 3.0)] {
            assert!((c.at(x).0 - y).abs() < 1e-15);
        }
        let mut before = 0.0;
        for k in 0..=4000 {
            let x = f64::from(k) / 1000.0;
            let (y, slope) = c.at(x);
            assert!(
                y >= before - 1e-15 && y <= 3.0 + 1e-15 && slope >= -1e-12,
                "{x}: {y} {slope}"
            );
            // The slope is the derivative.
            let h = 1e-6;
            if (0.001..3.999).contains(&x) && k % 1000 != 0 {
                let d = (c.at(x + h).0 - c.at(x - h).0) / (2.0 * h);
                assert!((d - slope).abs() < 1e-6, "{x}: {d} {slope}");
            }
            before = y;
        }
    }

    #[test]
    fn outside_of_the_points() {
        let at = |i, e| [curve(i, e).at(-1.0).0, curve(i, e).at(6.0).0];
        for i in [
            Interpolation::Linear,
            Interpolation::Step,
            Interpolation::Cubic,
        ] {
            assert_eq!(at(i, Extrapolation::Clamp), [0.0, 3.0]);
            assert_eq!(at(i, Extrapolation::Error), [0.0, 3.0]);
            assert_eq!(at(i, Extrapolation::Zero), [0.0, 0.0]);
        }
        assert_eq!(
            at(Interpolation::Linear, Extrapolation::Linear),
            [-2.0, 3.0]
        );
        assert_eq!(at(Interpolation::Step, Extrapolation::Linear), [0.0, 3.0]);
        let c = curve(Interpolation::Cubic, Extrapolation::Linear);
        assert_eq!(c.at(-1.0).0, -c.at(0.0).1);
        assert!(c.at(f64::NAN).0.is_nan());
    }

    #[test]
    fn only_error_requires_the_range() {
        let range = |e| curve(Interpolation::Linear, e).required_range();
        assert_eq!(range(Extrapolation::Error), Some((0.0, 4.0)));
        assert_eq!(range(Extrapolation::Zero), None);
    }
}
