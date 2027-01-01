// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! CSV output of `lohuwika run`: numbers are written with C's `%.10g`.

use std::fmt::{self, Write as _};
use std::io::{self, Write};

use lohuwika_core::sim::circuit::SimResult;

/// Significant digits of the CSV numbers (C `%.10g`).
const PRECISION: i32 = 10;

/// Stack buffer for the intermediate formatting of one number (no heap allocation).
struct Scratch {
    data: [u8; 64],
    len: usize,
}

impl Scratch {
    fn new() -> Self {
        Self {
            data: [0; 64],
            len: 0,
        }
    }

    fn as_str(&self) -> &str {
        // Only ASCII is ever written (numbers and punctuation of `format!`).
        std::str::from_utf8(&self.data[..self.len]).unwrap_or("")
    }
}

impl fmt::Write for Scratch {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let bytes = s.as_bytes();
        let room = self.data.len() - self.len;
        let take = bytes.len().min(room);
        self.data[self.len..self.len + take].copy_from_slice(&bytes[..take]);
        self.len += take;
        Ok(())
    }
}

/// Append C `printf("%.10g", v)` to `out`: exponent form when the decimal exponent is below
/// -4 or at least 10, trailing zeros removed, `inf`, `-inf`, `nan` and signed zero as in C.
pub fn push_g10(out: &mut String, v: f64) {
    push_g(out, v, PRECISION);
}

/// [`push_g`] as a text of its own.
pub(crate) fn text_g(v: f64, precision: i32) -> String {
    let mut s = String::new();
    push_g(&mut s, v, precision);
    s
}

/// C `printf("%.*g", precision, v)`; see [`push_g10`].
pub(crate) fn push_g(out: &mut String, v: f64, precision: i32) {
    if v.is_nan() {
        out.push_str(if v.is_sign_negative() { "-nan" } else { "nan" });
        return;
    }
    if v.is_infinite() {
        out.push_str(if v < 0.0 { "-inf" } else { "inf" });
        return;
    }
    if v == 0.0 {
        out.push_str(if v.is_sign_negative() { "-0" } else { "0" });
        return;
    }
    // The exponent after rounding to precision digits decides the notation.
    let mut sci = Scratch::new();
    // Writing to a fixed buffer cannot fail; the buffer is large enough for any f64.
    let _ = write!(sci, "{:.*e}", (precision - 1) as usize, v);
    let text = sci.as_str();
    let Some((mantissa, exp)) = text.split_once('e') else {
        out.push_str(text);
        return;
    };
    let x: i32 = exp.parse().unwrap_or(0);
    if !(-4..precision).contains(&x) {
        out.push_str(strip_zeros(mantissa));
        out.push('e');
        out.push(if x < 0 { '-' } else { '+' });
        let digits = x.unsigned_abs();
        if digits < 10 {
            out.push('0');
        }
        let _ = write!(out, "{digits}");
        return;
    }
    let decimals = (precision - 1 - x) as usize;
    let mut fixed = Scratch::new();
    let _ = write!(fixed, "{v:.decimals$}");
    out.push_str(strip_zeros(fixed.as_str()));
}

/// Powers of five up to `5^32`: the product with a 53-bit mantissa fits 128 bits.
const POW5: [u128; 33] = {
    let mut p = [1_u128; 33];
    let mut i = 1;
    while i < p.len() {
        p[i] = p[i - 1] * 5;
        i += 1;
    }
    p
};

/// `v > 0` as `q * 10^(x - 9)` with `10^9 <= q < 10^10`, correctly rounded, in exact integer
/// arithmetic. `None` outside about `1e-23..1e10`, for subnormal numbers and for ties: the
/// caller uses the general way then.
fn ten_digits(v: f64) -> Option<(u64, i32)> {
    const LOW: u128 = 1_000_000_000;
    let bits = v.to_bits();
    let biased = ((bits >> 52) & 0x7ff) as i32;
    if biased == 0 {
        return None;
    }
    let mantissa = u128::from((bits & ((1 << 52) - 1)) | (1 << 52));
    // v = mantissa * 2^e; floor(log10 v) is `x`, seldom `x + 1`: the upper mantissa bits as
    // fraction of log2 v are at most 0.09 too small. 1292913986 = log10(2) * 2^32.
    let e = biased - 1075;
    let log2 = (bits >> 32 & 0x7fff_ffff) as i64 - (1023 << 20);
    let mut x = ((log2 * 1_292_913_986) >> 52) as i32;
    loop {
        let k = usize::try_from(9 - x).ok()?;
        let n = mantissa * *POW5.get(k)?;
        // v * 10^k = n * 2^-s
        let s = -(e + k as i32);
        let (q, rest, half) = if s > 0 {
            (n >> s, n & ((1_u128 << s) - 1), 1_u128 << (s - 1))
        } else {
            (n << -s, 0, 1)
        };
        if q >= 10 * LOW {
            x += 1;
            continue;
        }
        if q < LOW || rest == half {
            return None;
        }
        let q = q + u128::from(rest > half);
        return Some(if q == 10 * LOW {
            (LOW as u64, x + 1)
        } else {
            (q as u64, x)
        });
    }
}

/// The numbers 0 to 99 as two digits.
const PAIRS: [[u8; 2]; 100] = {
    let mut p = [[b'0'; 2]; 100];
    let mut i = 0;
    while i < p.len() {
        p[i] = [b'0' + (i / 10) as u8, b'0' + (i % 10) as u8];
        i += 1;
    }
    p
};

/// [`push_g10`] for a byte buffer: the same text, about ten times faster for ordinary values.
pub(crate) fn write_g10(out: &mut Vec<u8>, v: f64) {
    if v == 0.0 {
        out.extend_from_slice(if v.is_sign_negative() { b"-0" } else { b"0" });
        return;
    }
    let digits = if v.is_finite() {
        ten_digits(v.abs())
    } else {
        None
    };
    let Some((q, x)) = digits else {
        let mut text = String::new();
        push_g10(&mut text, v);
        out.extend_from_slice(text.as_bytes());
        return;
    };
    // The ten digits, then zeros: copies of a fixed length need no call (LoHuWiKa#364 R6).
    let mut d = [b'0'; 20];
    let low = (q % 100_000_000) as u32;
    let pairs = [
        (q / 100_000_000) as u32,
        low / 1_000_000,
        low / 10_000 % 100,
        low / 100 % 100,
        low % 100,
    ];
    for (to, pair) in d.chunks_exact_mut(2).zip(pairs) {
        to.copy_from_slice(&PAIRS[pair as usize]);
    }
    let used = d[..10]
        .iter()
        .rposition(|&c| c != b'0')
        .map_or(1, |p| p + 1);
    // At most sign, `0.000` and ten digits, or sign, ten digits, point and exponent.
    let mut text = [0_u8; 32];
    text[0] = b'-';
    let mut n = usize::from(v < 0.0);
    if (0..PRECISION).contains(&x) {
        let whole = x as usize + 1;
        text[n..n + 10].copy_from_slice(&d[..10]);
        n += whole;
        if used > whole {
            text[n] = b'.';
            text[n + 1..n + 11].copy_from_slice(&d[whole..whole + 10]);
            n += 1 + used - whole;
        }
    } else if (-4..0).contains(&x) {
        text[n..n + 5].copy_from_slice(b"0.000");
        n += (1 - x) as usize;
        text[n..n + 10].copy_from_slice(&d[..10]);
        n += used;
    } else {
        text[n] = d[0];
        n += 1;
        if used > 1 {
            text[n] = b'.';
            text[n + 1..n + 10].copy_from_slice(&d[1..10]);
            n += used;
        }
        // `ten_digits` gives -23 <= x < 11: two digits.
        let [tens, ones] = PAIRS[x.unsigned_abs() as usize];
        text[n..n + 4].copy_from_slice(&[b'e', if x < 0 { b'-' } else { b'+' }, tens, ones]);
        n += 4;
    }
    out.extend_from_slice(&text[..n]);
}

/// C `printf("%.10g", v)` as a new string (see [`push_g10`]).
///
/// ```
/// use lohuwika_cli::format_g10;
/// assert_eq!(format_g10(0.001), "0.001");
/// assert_eq!(format_g10(1e-5), "1e-05");
/// assert_eq!(format_g10(1.0 / 3.0), "0.3333333333");
/// assert_eq!(format_g10(-2.5e12), "-2.5e+12");
/// ```
#[must_use]
pub fn format_g10(v: f64) -> String {
    let mut s = String::new();
    push_g10(&mut s, v);
    s
}

/// Remove trailing zeros of a decimal fraction, and the point when nothing follows it.
fn strip_zeros(s: &str) -> &str {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.')
    } else {
        s
    }
}

/// Header line: `time`, the node voltages (without ground), then the probed currents.
pub(crate) fn header(nodes: &[String], currents: &[String]) -> String {
    let mut header = String::from("time");
    for name in nodes.iter().skip(1) {
        header.push_str(&format!(",v({name})"));
    }
    for c in currents {
        header.push(',');
        header.push_str(c);
    }
    header.push('\n');
    header
}

/// Write the result as CSV: `time`, the node voltages (without ground), then the probed
/// currents. Samples before `start` are skipped.
///
/// # Errors
/// Any error of the writer.
pub fn write_csv(r: &SimResult, start: f64, out: &mut dyn Write) -> io::Result<()> {
    out.write_all(header(&r.nodes, &r.currents).as_bytes())?;
    let mut text = Vec::new();
    for s in &r.samples {
        if s.time < start {
            continue;
        }
        text.clear();
        write_g10(&mut text, s.time);
        for v in s.volts.iter().skip(1).chain(&s.amps) {
            text.push(b',');
            write_g10(&mut text, *v);
        }
        text.push(b'\n');
        out.write_all(&text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fast(v: f64) -> String {
        let mut b = Vec::new();
        write_g10(&mut b, v);
        String::from_utf8(b).expect("ASCII")
    }

    /// The fast formatter gives the text of [`format_g10`] for random bits, random decimal
    /// magnitudes, powers of ten and their neighbours, ties and special values.
    #[test]
    // Test inputs only: both sides get the same value (LoHuWiKa#009 R3).
    #[allow(clippy::disallowed_methods)]
    fn fast_numbers_equal_the_general_ones() {
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let check = |v: f64| assert_eq!(fast(v), format_g10(v), "{v:e}");
        for i in 0..400_000 {
            let r = next();
            check(f64::from_bits(r));
            let unit = (r >> 11) as f64 / (1_u64 << 53) as f64;
            check((unit - 0.5) * 10_f64.powi(i % 40 - 26));
            // Few digits: zeros to strip, and ties at the 11th digit.
            check((r % 1_000_000) as f64 / 8192.0 * 10_f64.powi(i % 9 - 2));
        }
        for x in -30..20 {
            let p = 10_f64.powi(x);
            for v in [
                p,
                p * (1.0 - 1e-16),
                p * (1.0 + 3e-16),
                p * 0.999_999_999_95,
            ] {
                check(v);
                check(-v);
            }
        }
        for v in [
            0.0,
            -0.0,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NAN,
            f64::MAX,
            5e-324,
        ] {
            check(v);
        }
        for v in [
            12_345_678.125,
            12_345_678.375,
            1_234_567_890.5,
            1_234_567_891.5,
        ] {
            check(v);
        }
    }

    #[test]
    fn the_precision_decides_between_fixed_and_exponent_form() {
        for (v, want) in [
            (0.000_123_456, "0.000123"),
            (100.0, "100"),
            (1000.0, "1e+03"),
            (1_234_567.0, "1.23e+06"),
        ] {
            assert_eq!(text_g(v, 3), want, "{v}");
        }
    }

    #[test]
    fn ten_digit_text_at_the_limits_is_the_one_of_c() {
        for (v, want) in [
            (1e-4, "0.0001"),
            (9.999_999_999e-5, "9.999999999e-05"),
            (9_999_999_999.4, "9999999999"),
            (9_999_999_999.6, "1e+10"),
            (1e100, "1e+100"),
            // Exact ties go to the even digit.
            (1_234_567_890.5, "1234567890"),
            (1_234_567_891.5, "1234567892"),
            (-0.0, "-0"),
            (f64::NEG_INFINITY, "-inf"),
            (-f64::NAN, "-nan"),
        ] {
            assert_eq!(format_g10(v), want, "{v:e}");
            assert_eq!(fast(v), want, "{v:e}");
        }
    }

    #[test]
    fn the_exact_digits_round_up_into_the_next_decade() {
        assert_eq!(ten_digits(1.5), Some((1_500_000_000, 0)));
        assert_eq!(ten_digits(1_234_567_890.75), Some((1_234_567_891, 9)));
        assert_eq!(ten_digits(9_999_999_999.6), Some((1_000_000_000, 10)));
    }

    #[test]
    fn ties_subnormals_and_far_exponents_have_no_exact_digits() {
        for v in [1_234_567_890.5, f64::MIN_POSITIVE / 2.0, 1e11, 1e-30] {
            assert_eq!(ten_digits(v), None, "{v:e}");
        }
    }

    #[test]
    fn only_zeros_behind_the_point_are_removed() {
        for (s, want) in [("1.500", "1.5"), ("2.000", "2"), ("100", "100")] {
            assert_eq!(strip_zeros(s), want, "{s}");
        }
    }

    fn result() -> SimResult {
        use lohuwika_core::sim::circuit::Sample;
        let sample = |time, v| Sample {
            time,
            volts: vec![0.0, v],
            amps: vec![-v],
        };
        SimResult {
            nodes: vec!["0".to_owned(), "a".to_owned()],
            currents: vec!["i(r1)".to_owned()],
            samples: vec![sample(0.0, 1.0), sample(1.0, 2.0), sample(2.0, 3.0)],
            ..SimResult::default()
        }
    }

    #[test]
    fn rows_start_at_the_start_time_and_leave_out_ground() {
        let mut out = Vec::new();
        write_csv(&result(), 1.0, &mut out).expect("written");
        let text = String::from_utf8(out).expect("ASCII");
        assert_eq!(text, "time,v(a),i(r1)\n1,2,-2\n2,3,-3\n");
    }

    #[test]
    fn an_error_of_the_writer_is_returned() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::StorageFull.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let error = write_csv(&result(), 0.0, &mut Full).expect_err("full");
        assert_eq!(error.kind(), io::ErrorKind::StorageFull);
    }
}
