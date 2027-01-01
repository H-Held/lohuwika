// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! SPICE numbers: mantissa with optional exponent, followed by a scale suffix.

/// Length of the mantissa (digits, point, exponent) at the start of `s`; 0 if none.
pub(crate) fn mantissa_length(s: &[u8]) -> usize {
    let mut i = 0;
    let mut digits = false;
    while i < s.len() && s[i].is_ascii_digit() {
        i += 1;
        digits = true;
    }
    if i < s.len() && s[i] == b'.' {
        i += 1;
        while i < s.len() && s[i].is_ascii_digit() {
            i += 1;
            digits = true;
        }
    }
    if !digits {
        return 0;
    }
    if i < s.len() && (s[i] == b'e' || s[i] == b'E') {
        let mut j = i + 1;
        if j < s.len() && (s[j] == b'+' || s[j] == b'-') {
            j += 1;
        }
        if j < s.len() && s[j].is_ascii_digit() {
            while j < s.len() && s[j].is_ascii_digit() {
                j += 1;
            }
            i = j;
        }
    }
    i
}

/// Lower-case first three characters of a suffix, ASCII.
fn lower_prefix(suf: &str, n: usize) -> String {
    suf.chars().take(n).collect::<String>().to_ascii_lowercase()
}

/// Decimal exponent of a SPICE suffix (letters after the mantissa); `None` for `mil`, which has no
/// decimal scale.
fn suffix_exponent(suf: &str) -> Option<i32> {
    if suf.is_empty() {
        return Some(0);
    }
    if lower_prefix(suf, 3) == "meg" {
        return Some(6);
    }
    if lower_prefix(suf, 3) == "mil" {
        return None;
    }
    Some(match suf.as_bytes()[0].to_ascii_lowercase() {
        b't' => 12,
        b'g' => 9,
        b'k' => 3,
        b'm' => -3,
        b'u' => -6,
        b'n' => -9,
        b'p' => -12,
        b'f' => -15,
        _ => 0, // other letters are units (V, A, Ohm, F, H, s) and ignored
    })
}

/// Value of mantissa `mant` with suffix `suf`, or `None` when it is out of range.
///
/// The suffix is applied as a decimal exponent before rounding, so `5u` is exactly `5e-6`
/// (as strtod reads it). Out of range is what the C++ reference rejects by throwing from
/// `std::stod` (`std::out_of_range`): an overflow to infinity, or a non-zero mantissa that
/// underflows into the subnormal range or to zero (`1e-308`, `1e-400`).
pub(crate) fn scaled_value(mant: &str, suf: &str) -> Option<f64> {
    let v = scaled_unchecked(mant, suf);
    let nonzero = mant
        .bytes()
        .take_while(|c| !matches!(c, b'e' | b'E'))
        .any(|c| matches!(c, b'1'..=b'9'));
    (v.is_finite() && !(nonzero && v.abs() < f64::MIN_POSITIVE)).then_some(v)
}

/// [`scaled_value`] without the range check (overflow gives infinity, underflow zero).
fn scaled_unchecked(mant: &str, suf: &str) -> f64 {
    let plain = || mant.parse::<f64>().unwrap_or(f64::NAN);
    let Some(ex) = suffix_exponent(suf) else {
        return plain() * 25.4e-6; // mil
    };
    if ex == 0 {
        return plain();
    }
    let (m, mut e) = match mant.find(['e', 'E']) {
        Some(p) => match mant[p + 1..].parse::<i32>() {
            Ok(x) => (&mant[..p], x),
            // Exponent too large for i32: 0 or infinity with every suffix.
            Err(_) => return plain(),
        },
        None => (mant, 0),
    };
    e = e.saturating_add(ex);
    format!("{m}e{e}").parse::<f64>().unwrap_or(f64::NAN)
}

/// Parse a SPICE number with suffix (`2n`, `1meg`, `10uF`, `.5`, `1e-3`, `-2k`).
///
/// Trailing letters after the scale suffix are ignored (units); any other trailing
/// character makes the text not a number. A number out of the double range (`1e400`,
/// `1e-400`, subnormal results) is `None` as well.
///
/// ```
/// use lohuwika_spice::expr::parse_spice_number;
/// assert_eq!(parse_spice_number("2n"), Some(2e-9));
/// assert_eq!(parse_spice_number("10uF"), Some(10e-6));
/// assert_eq!(parse_spice_number("1k2"), None);
/// // Out of range (the C++ reference throws std::out_of_range here):
/// assert_eq!(parse_spice_number("1e400"), None);
/// ```
pub fn parse_spice_number(text: &str) -> Option<f64> {
    let (sign, s) = match text.as_bytes().first() {
        Some(b'-') => (-1.0, &text[1..]),
        Some(b'+') => (1.0, &text[1..]),
        _ => (1.0, text),
    };
    let m = mantissa_length(s.as_bytes());
    if m == 0 {
        return None;
    }
    let suf = &s[m..];
    if !suf.bytes().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    Some(sign * scaled_value(&s[..m], suf)?)
}
