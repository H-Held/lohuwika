// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Complex numbers for the small-signal analysis (LoHuWiKa#065).

use std::f64::consts::{LN_10, PI};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

/// `re + j im`
///
/// ```
/// use lohuwika_math::complex::Complex;
/// let z = Complex::new(0.0, 2.0) * Complex::new(0.0, 2.0);
/// assert_eq!(z, Complex::new(-4.0, 0.0));
/// assert_eq!((z.abs(), z.degrees()), (4.0, 180.0));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Complex {
    /// Real part.
    pub re: f64,
    /// Imaginary part.
    pub im: f64,
}

impl Complex {
    /// 0
    pub const ZERO: Self = Self::new(0.0, 0.0);
    /// 1
    pub const ONE: Self = Self::new(1.0, 0.0);

    /// `re + j im`
    #[inline]
    #[must_use]
    pub const fn new(re: f64, im: f64) -> Self {
        Self { re, im }
    }

    /// Number with the magnitude `size` and the angle `degrees`; exact at multiples of 90.
    ///
    /// ```
    /// use lohuwika_math::complex::Complex;
    /// assert_eq!(Complex::polar(2.0, -90.0), Complex::new(0.0, -2.0));
    /// ```
    #[must_use]
    pub fn polar(size: f64, degrees: f64) -> Self {
        let turn = degrees % 360.0;
        let quarter = (turn / 90.0).round();
        let rest = (turn - 90.0 * quarter) * (PI / 180.0);
        let (c, s) = (crate::cos(rest) * size, crate::sin(rest) * size);
        // `+ 0.0`: no negative zero.
        let z = match quarter as i32 {
            0 | 4 | -4 => Self::new(c, s),
            1 | -3 => Self::new(-s, c),
            2 | -2 => Self::new(-c, -s),
            _ => Self::new(s, -c),
        };
        Self::new(z.re + 0.0, z.im + 0.0)
    }

    /// Magnitude, without overflow of the squares.
    #[must_use]
    pub fn abs(self) -> f64 {
        let (a, b) = (self.re.abs(), self.im.abs());
        let (large, small) = if a < b { (b, a) } else { (a, b) };
        if large == 0.0 || large.is_infinite() {
            return large;
        }
        let ratio = small / large;
        large * (1.0 + ratio * ratio).sqrt()
    }

    /// `|re| + |im|`: a size for comparisons, cheaper than [`abs`](Self::abs).
    #[inline]
    #[must_use]
    pub fn size(self) -> f64 {
        self.re.abs() + self.im.abs()
    }

    /// Magnitude in dB, `20 log10 |z|`; minus infinity for 0.
    ///
    /// ```
    /// use lohuwika_math::complex::Complex;
    /// assert!((Complex::new(0.0, 0.1).db() + 20.0).abs() < 1e-12);
    /// ```
    #[must_use]
    pub fn db(self) -> f64 {
        crate::ln(self.abs()) * (20.0 / LN_10)
    }

    /// Angle in degrees, above -180 and up to 180; 0 for 0.
    ///
    /// ```
    /// use lohuwika_math::complex::Complex;
    /// assert_eq!(Complex::new(-1.0, -0.0).degrees(), 180.0);
    /// assert_eq!(Complex::new(1.0, -1.0).degrees(), -45.0);
    /// ```
    #[must_use]
    pub fn degrees(self) -> f64 {
        let (a, b) = (self.re.abs(), self.im.abs());
        if a == 0.0 && b == 0.0 {
            return 0.0;
        }
        // Angle in the first quarter.
        let first = if b <= a {
            crate::atan(b / a) * (180.0 / PI)
        } else {
            90.0 - crate::atan(a / b) * (180.0 / PI)
        };
        let upper = if self.re < 0.0 { 180.0 - first } else { first };
        if self.im < 0.0 {
            -upper
        } else {
            upper
        }
    }

    /// Both parts are finite.
    #[must_use]
    pub fn is_finite(self) -> bool {
        self.re.is_finite() && self.im.is_finite()
    }
}

impl From<f64> for Complex {
    fn from(re: f64) -> Self {
        Self::new(re, 0.0)
    }
}

impl Add for Complex {
    type Output = Self;
    #[inline]
    fn add(self, b: Self) -> Self {
        Self::new(self.re + b.re, self.im + b.im)
    }
}

impl AddAssign for Complex {
    #[inline]
    fn add_assign(&mut self, b: Self) {
        *self = *self + b;
    }
}

impl Sub for Complex {
    type Output = Self;
    #[inline]
    fn sub(self, b: Self) -> Self {
        Self::new(self.re - b.re, self.im - b.im)
    }
}

impl SubAssign for Complex {
    #[inline]
    fn sub_assign(&mut self, b: Self) {
        *self = *self - b;
    }
}

impl Neg for Complex {
    type Output = Self;
    #[inline]
    fn neg(self) -> Self {
        Self::new(-self.re, -self.im)
    }
}

impl Mul for Complex {
    type Output = Self;
    #[inline]
    fn mul(self, b: Self) -> Self {
        Self::new(
            self.re * b.re - self.im * b.im,
            self.re * b.im + self.im * b.re,
        )
    }
}

impl Mul<f64> for Complex {
    type Output = Self;
    #[inline]
    fn mul(self, k: f64) -> Self {
        Self::new(self.re * k, self.im * k)
    }
}

impl Div for Complex {
    type Output = Self;
    /// Method of Smith: no overflow of the squares.
    #[inline]
    fn div(self, b: Self) -> Self {
        if b.im.abs() <= b.re.abs() {
            let r = b.im / b.re;
            let d = b.re + b.im * r;
            Self::new((self.re + self.im * r) / d, (self.im - self.re * r) / d)
        } else {
            let r = b.re / b.im;
            let d = b.re * r + b.im;
            Self::new((self.re * r + self.im) / d, (self.im * r - self.re) / d)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Complex;

    fn near(a: Complex, b: Complex, limit: f64) -> bool {
        (a - b).abs() <= limit * b.abs()
    }

    #[test]
    fn arithmetic() {
        let (a, b) = (Complex::new(3.0, -4.0), Complex::new(-0.5, 2.0));
        assert_eq!(a + b, Complex::new(2.5, -2.0));
        assert_eq!(a - b, Complex::new(3.5, -6.0));
        assert_eq!(a * b, Complex::new(6.5, 8.0));
        assert_eq!(a.abs(), 5.0);
        for d in [b, Complex::new(2.0, 0.5), Complex::new(0.0, 1e200)] {
            assert!(near(a / d * d, a, 1e-15), "{d:?}");
        }
        assert!(!(a / Complex::ZERO).is_finite());
    }

    #[test]
    fn size_and_angle_without_overflow() {
        assert_eq!(Complex::new(1e200, 1e200).abs(), 1e200 * 2f64.sqrt());
        assert_eq!(Complex::ZERO.db(), f64::NEG_INFINITY);
        assert_eq!(Complex::ZERO.degrees(), 0.0);
        for k in -179..=180 {
            let want = f64::from(k);
            let z = Complex::polar(2.0, want);
            assert!((z.degrees() - want).abs() < 1e-13 * 180.0, "{k}");
            assert!((z.abs() - 2.0).abs() < 1e-15 * 4.0, "{k}");
        }
        for (k, want) in [(0, (1.0, 0.0)), (1, (0.0, 1.0)), (3, (0.0, -1.0))] {
            for turn in [-360, 0, 720] {
                let z = Complex::polar(1.0, f64::from(turn + 90 * k));
                assert_eq!((z.re, z.im), want, "{k} {turn}");
            }
        }
    }
}
