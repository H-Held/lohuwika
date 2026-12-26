// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Own `f64` maths functions with the same result bits on every system.
//!
//! `std` calls the maths library of the system (glibc, the MinGW runtime,
//! ...). These round differently, so the same circuit gives other results on
//! Windows and Linux. This crate computes every function with basic IEEE 754
//! operations only (`+ - * /`, conversions, `sqrt`-free), without `mul_add`
//! and without a path that depends on the CPU. Rust does not contract
//! `a * b + c` into an FMA, so the result bits are the same with and without
//! `-C target-feature=+fma`. There is no runtime path selection.
//!
//! Sources (both MIT, full licence texts in the module files, list in
//! `THIRD_PARTY.md`):
//! - `exp`, `ln`, `powf`: ARM Optimized Routines v24.01, variant without FMA.
//! - `ln_1p`, `sin`, `cos`, `atan`, `tanh`, `sinh`, `cosh`, `cbrt`:
//!   rust-lang/libm 0.2.11 (musl / FreeBSD msun).
//!
//! Error against correctly rounded values (checked in `tests/reference.rs`):
//! at most 1 ulp for `exp`, `ln`, `ln_1p`, `powf`, `sin`, `cos`; at most 2 ulp
//! for the others. The functions never panic; invalid input gives NaN.

mod aor;
pub mod complex;
pub mod expm;
mod fdlibm;
pub mod fft;
pub mod krylov;
pub mod levenberg;
pub mod linalg;
pub mod random;
pub mod vector_fit;

/// `e^x`. `exp(710)` is infinity, `exp(-746)` is 0.
#[inline]
pub fn exp(x: f64) -> f64 {
    aor::exp(x)
}

/// Natural logarithm. NaN for `x < 0`, minus infinity for `+0` and `-0`.
#[inline]
pub fn ln(x: f64) -> f64 {
    aor::log(x)
}

/// `ln(1 + x)`, exact for small `x`. NaN for `x < -1`, minus infinity for
/// `x = -1`.
#[inline]
pub fn ln_1p(x: f64) -> f64 {
    fdlibm::log1p(x)
}

/// `x^y`. NaN for finite `x < 0` and finite `y` that is not an integer.
/// `powf(NaN, 0)` and `powf(1, NaN)` are 1.
#[inline]
pub fn powf(x: f64, y: f64) -> f64 {
    aor::pow(x, y)
}

/// Sine. NaN for infinite input.
#[inline]
pub fn sin(x: f64) -> f64 {
    fdlibm::sin(x)
}

/// Cosine. NaN for infinite input.
#[inline]
pub fn cos(x: f64) -> f64 {
    fdlibm::cos(x)
}

/// Arc tangent.
#[inline]
pub fn atan(x: f64) -> f64 {
    fdlibm::atan(x)
}

/// Hyperbolic tangent.
#[inline]
pub fn tanh(x: f64) -> f64 {
    fdlibm::tanh(x)
}

/// Hyperbolic sine.
#[inline]
pub fn sinh(x: f64) -> f64 {
    fdlibm::sinh(x)
}

/// Hyperbolic cosine.
#[inline]
pub fn cosh(x: f64) -> f64 {
    fdlibm::cosh(x)
}

/// Cube root.
#[inline]
pub fn cbrt(x: f64) -> f64 {
    fdlibm::cbrt(x)
}

/// `x^n` for an integer exponent, by binary powering in a fixed order (LoHuWiKa#009 R2):
/// multiply the factor for every set bit of `|n|` from the lowest bit up, square `x` between
/// the bits, and for `n < 0` return `1 / product`. Same algorithm as `__powidf2` of
/// `compiler_builtins`. `f64::powi` is not used: on Windows GNU it calls the libgcc version,
/// which gives other bits for some inputs. Not correctly rounded (like `std`).
#[inline]
pub fn powi(x: f64, n: i32) -> f64 {
    let mut base = x;
    let mut bits = n.unsigned_abs();
    let mut product = 1.0;
    loop {
        if bits & 1 != 0 {
            product *= base;
        }
        bits >>= 1;
        if bits == 0 {
            break;
        }
        base *= base;
    }
    if n < 0 {
        1.0 / product
    } else {
        product
    }
}
