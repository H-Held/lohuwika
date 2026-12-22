// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Lossless packing of result rows (LoHuWiKa#165): blocks that leave the RAM and the binary
//! file `LHWKTAB2` (docs/api/table-file.md).
//!
//! Per block and column: predict each value from the last three of the block (quadratic, with
//! the real time steps; the time column against the row number), read prediction and value as
//! ordered integers, subtract, zigzag; then 32 values share one width in bits. Close values give
//! small numbers. All bits come back, also NaN, infinity, `-0.0` and denormal numbers. The
//! prediction uses only `+`, `-`, `*`, `/` in a fixed order, so every system computes the same
//! bits. Without dependencies; trial and measurements: `tickets/165-compact-results/reference`.

/// Mantissa bits of an `f64`.
pub const ALL_BITS: u32 = 52;

/// Values that share one width.
const GROUP: usize = 32;

/// Ordered integer of `x` without its `d` lowest bits: neighbours differ by 1; `-0.0` is -1.
fn key(x: f64, d: u32) -> i64 {
    let b = x.to_bits();
    let m = ((b & (u64::MAX >> 1)) >> d) as i64;
    if b >> 63 == 1 {
        -1 - m
    } else {
        m
    }
}

fn unkey(k: i64, d: u32) -> f64 {
    f64::from_bits(if k < 0 {
        ((-1 - k) as u64) << d | 1 << 63
    } else {
        (k as u64) << d
    })
}

fn zig(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}

fn zag(u: u64) -> i64 {
    (u >> 1) as i64 ^ -((u & 1) as i64)
}

/// `x` with `bits` bits of mantissa, rounded half up on the bit pattern; NaN and infinity
/// unchanged. `bits >= 52`: `x` itself.
///
/// ```
/// use lohuwika_core::sim::circuit::pack::round_bits;
/// assert_eq!(round_bits(1.0 + 1.0 / 3.0, 52), 1.0 + 1.0 / 3.0);
/// assert!((round_bits(1.0 / 3.0, 30) - 1.0 / 3.0).abs() < 1e-9 / 3.0);
/// assert_eq!(round_bits(-0.0, 10).to_bits(), (-0.0_f64).to_bits());
/// ```
#[must_use]
pub fn round_bits(x: f64, bits: u32) -> f64 {
    if bits >= ALL_BITS || !x.is_finite() {
        return x;
    }
    let d = ALL_BITS - bits;
    let b = x.to_bits();
    f64::from_bits((b + (1 << (d - 1))) >> d << d)
}

/// Mantissa bits for at least `digits` significant decimal digits: relative error at most
/// `10^-digits`. 17 digits and more: all bits.
///
/// ```
/// use lohuwika_core::sim::circuit::pack::digits_to_bits;
/// assert_eq!(digits_to_bits(17), 52);
/// assert_eq!(digits_to_bits(9), 29);
/// assert_eq!(digits_to_bits(6), 19);
/// ```
#[must_use]
pub fn digits_to_bits(digits: u32) -> u32 {
    if digits >= 17 {
        return ALL_BITS;
    }
    // Rounding to b bits: relative error at most 2^-(b + 1) <= 10^-digits.
    // log2(10) = 3.3219...; ceil(digits * 3.3219) - 1 bits, as an integer formula.
    let need = (digits * 33_219).div_ceil(10_000);
    need.saturating_sub(1).clamp(1, ALL_BITS)
}

/// Prediction of `y[i]` from `y[i - 3..i]` at the abscissae `t`.
fn predict(t: &[f64], y: &[f64], i: usize) -> f64 {
    if i == 0 {
        return 0.0;
    }
    if i == 1 {
        return y[0];
    }
    let h = t[i - 1] - t[i - 2];
    if h <= 0.0 || h.is_nan() {
        return y[i - 1];
    }
    let lin = y[i - 1] + (y[i - 1] - y[i - 2]) * ((t[i] - t[i - 1]) / h);
    if i == 2 {
        return lin;
    }
    let h2 = t[i - 2] - t[i - 3];
    if h2 <= 0.0 || h2.is_nan() {
        return lin;
    }
    let dt = t[i] - t[i - 1];
    let dd = ((y[i - 1] - y[i - 2]) / h - (y[i - 2] - y[i - 3]) / h2) / (h + h2);
    lin + dd * dt * (dt + h)
}

/// Append the groups of `r`: one byte width, then the values with that many bits each, low
/// bits first.
fn put_groups(r: &[u64], out: &mut Vec<u8>) {
    for g in r.chunks(GROUP) {
        let w = 64 - g.iter().fold(0, |a, b| a | b).leading_zeros();
        out.push(w as u8);
        let (mut acc, mut n) = (0_u128, 0_u32);
        for &v in g {
            acc |= u128::from(v) << n;
            n += w;
            while n >= 8 {
                out.push(acc as u8);
                acc >>= 8;
                n -= 8;
            }
        }
        if n > 0 {
            out.push(acc as u8);
        }
    }
}

/// Read `count` values of [`put_groups`] at `*at`; `None` when `b` ends early or a width is
/// above 64.
fn get_groups(b: &[u8], at: &mut usize, count: usize, r: &mut Vec<u64>) -> Option<()> {
    r.clear();
    while r.len() < count {
        let w = u32::from(*b.get(*at)?);
        if w > 64 {
            return None;
        }
        *at += 1;
        let m = (count - r.len()).min(GROUP);
        let (mut acc, mut n) = (0_u128, 0_u32);
        let mask = if w == 64 { u64::MAX } else { (1_u64 << w) - 1 };
        for _ in 0..m {
            while n < w {
                acc |= u128::from(*b.get(*at)?) << n;
                *at += 1;
                n += 8;
            }
            r.push(acc as u64 & mask);
            acc >>= w;
            n -= w;
        }
    }
    Some(())
}

/// Go past `count` values of [`put_groups`] at `*at`; `None` as [`get_groups`].
fn skip_groups(b: &[u8], at: &mut usize, count: usize) -> Option<()> {
    let mut left = count;
    while left > 0 {
        let w = usize::from(*b.get(*at)?);
        if w > 64 {
            return None;
        }
        let m = left.min(GROUP);
        *at += 1 + (m * w).div_ceil(8);
        left -= m;
    }
    (*at <= b.len()).then_some(())
}

/// Scratch buffers of [`pack`] and [`unpack`].
#[derive(Debug, Default)]
pub struct Packer {
    t: Vec<f64>,
    index: Vec<f64>,
    column: Vec<f64>,
    residuals: Vec<u64>,
}

impl Packer {
    fn index(&mut self, n: usize) {
        if self.index.len() != n {
            self.index.clear();
            self.index.extend((0..n).map(|k| k as f64));
        }
    }

    /// Append rows `values` (row by row, `columns` values each, time first) packed to `out`.
    /// The time column keeps all bits; the others keep `bits` bits of mantissa
    /// ([`round_bits`]; [`ALL_BITS`]: lossless).
    ///
    /// # Panics
    /// If `values` is not a whole number of rows.
    pub fn pack(&mut self, values: &[f64], columns: usize, bits: u32, out: &mut Vec<u8>) {
        assert!(columns > 0 && values.len() % columns == 0, "whole rows");
        let rows = values.len() / columns;
        self.index(rows);
        self.t.clear();
        self.t.extend(values.iter().step_by(columns));
        for j in 0..columns {
            let b = if j == 0 { ALL_BITS } else { bits.min(ALL_BITS) };
            let d = ALL_BITS - b;
            self.column.clear();
            self.column.extend(
                values[j..]
                    .iter()
                    .step_by(columns)
                    .map(|&x| round_bits(x, b)),
            );
            let abscissa = if j == 0 { &self.index } else { &self.t };
            self.residuals.clear();
            for i in 0..rows {
                let p = key(round_bits(predict(abscissa, &self.column, i), b), d);
                self.residuals
                    .push(zig(key(self.column[i], d).wrapping_sub(p)));
            }
            put_groups(&self.residuals, out);
        }
    }

    /// Rows of one [`Packer::pack`] call (`rows` rows, `columns` values, `bits` as packed),
    /// appended to `values`. Returns the bytes read, `None` if `bytes` is damaged or too short.
    pub fn unpack(
        &mut self,
        bytes: &[u8],
        rows: usize,
        columns: usize,
        bits: u32,
        values: &mut Vec<f64>,
    ) -> Option<usize> {
        self.unpack_columns(bytes, rows, columns, bits, None, values)
    }

    /// [`Packer::unpack`] of the columns `keep` only (ascending, below `columns`; `None`: all).
    /// The others are not computed (LoHuWiKa#226), but their length is checked: the bytes read
    /// are the same.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::pack::{Packer, ALL_BITS};
    /// let rows = [0.0, 1.0, 2.0, 0.5, 3.0, 4.0]; // two rows: time, a, b
    /// let (mut p, mut bytes, mut kept) = (Packer::default(), Vec::new(), Vec::new());
    /// p.pack(&rows, 3, ALL_BITS, &mut bytes);
    /// let read = p.unpack_columns(&bytes, 2, 3, ALL_BITS, Some(&[0, 2]), &mut kept);
    /// assert_eq!(read, Some(bytes.len()));
    /// assert_eq!(kept, [0.0, 2.0, 0.5, 4.0]);
    /// ```
    pub fn unpack_columns(
        &mut self,
        bytes: &[u8],
        rows: usize,
        columns: usize,
        bits: u32,
        keep: Option<&[usize]>,
        values: &mut Vec<f64>,
    ) -> Option<usize> {
        let count = rows.checked_mul(columns)?;
        // Every group of 32 values takes at least its width byte.
        if count.div_ceil(GROUP) > bytes.len().saturating_add(columns) {
            return None;
        }
        let width = keep.map_or(columns, <[usize]>::len);
        let start = values.len();
        values.resize(start + rows * width, 0.0);
        self.index(rows);
        let mut at = 0;
        self.t.clear();
        for j in 0..columns {
            let place = keep.map_or(Some(j), |k| k.iter().position(|&c| c == j));
            // The time is needed for the other columns.
            if place.is_none() && j > 0 {
                skip_groups(bytes, &mut at, rows)?;
                continue;
            }
            let b = if j == 0 { ALL_BITS } else { bits.min(ALL_BITS) };
            let d = ALL_BITS - b;
            get_groups(bytes, &mut at, rows, &mut self.residuals)?;
            self.column.clear();
            for i in 0..rows {
                let abscissa = if j == 0 { &self.index } else { &self.t };
                let p = key(round_bits(predict(abscissa, &self.column, i), b), d);
                let y = unkey(p.wrapping_add(zag(self.residuals[i])), d);
                self.column.push(y);
            }
            if j == 0 {
                self.t.extend_from_slice(&self.column);
            }
            if let Some(place) = place {
                for (k, &y) in self.column.iter().enumerate() {
                    values[start + k * width + place] = y;
                }
            }
        }
        Some(at)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(values: &[f64], columns: usize, bits: u32) -> (Vec<f64>, usize) {
        let mut p = Packer::default();
        let mut bytes = Vec::new();
        p.pack(values, columns, bits, &mut bytes);
        let mut back = Vec::new();
        let used = p
            .unpack(&bytes, values.len() / columns, columns, bits, &mut back)
            .expect("unpack");
        assert_eq!(used, bytes.len());
        (back, bytes.len())
    }

    /// xorshift, deterministic.
    fn random(state: &mut u64) -> u64 {
        *state ^= *state << 13;
        *state ^= *state >> 7;
        *state ^= *state << 17;
        *state
    }

    #[test]
    fn every_bit_comes_back_also_of_special_values() {
        let special = [
            0.0,
            -0.0,
            f64::NAN,
            -f64::NAN,
            f64::from_bits(0x7ff0_0000_0000_0001),
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::MIN_POSITIVE,
            f64::MIN_POSITIVE / 3.0,
            -f64::from_bits(1),
            f64::MAX,
            f64::MIN,
        ];
        let mut state = 0x9e37_79b9_7f4a_7c15;
        let mut values = Vec::new();
        for k in 0..5000 {
            values.push(k as f64 * 1e-6);
            values.push(special[k % special.len()]);
            values.push(f64::from_bits(random(&mut state)));
        }
        let (back, size) = round_trip(&values, 3, ALL_BITS);
        assert!(back
            .iter()
            .zip(&values)
            .all(|(a, b)| a.to_bits() == b.to_bits()));
        // Random bit patterns: at most 103 % of 8 bytes per value.
        assert!(size * 100 <= values.len() * 8 * 103, "{size}");
    }

    #[test]
    fn random_bits_cost_at_most_three_percent_more() {
        let mut state = 7;
        let values: Vec<f64> = (0..4096 * 4)
            .map(|_| f64::from_bits(random(&mut state)))
            .collect();
        let (back, size) = round_trip(&values, 4, ALL_BITS);
        assert!(back
            .iter()
            .zip(&values)
            .all(|(a, b)| a.to_bits() == b.to_bits()));
        assert!(size * 100 <= values.len() * 8 * 103, "{size}");
    }

    #[test]
    fn smooth_signals_get_small() {
        let mut values = Vec::new();
        for k in 0..4096 {
            let t = k as f64 * 1e-7 + (k % 7) as f64 * 1e-9;
            values.extend([t, 1.0 - t * 3e3, 5.0 * t / (t + 1e-4)]);
        }
        let (back, size) = round_trip(&values, 3, ALL_BITS);
        assert!(back
            .iter()
            .zip(&values)
            .all(|(a, b)| a.to_bits() == b.to_bits()));
        assert!(size * 2 < values.len() * 8, "{size}");
    }

    #[test]
    fn fewer_bits_keep_time_exact_and_values_within_the_digits() {
        let mut values = Vec::new();
        for k in 0..3000 {
            let t = k as f64 / 3e7;
            values.extend([t, 1.0 / (k as f64 + 3.0), -2.5e-7 * k as f64]);
        }
        let bits = digits_to_bits(9);
        let (back, small) = round_trip(&values, 3, bits);
        let (_, full) = round_trip(&values, 3, ALL_BITS);
        assert!(small < full);
        for (k, (a, b)) in back.iter().zip(&values).enumerate() {
            if k % 3 == 0 {
                assert_eq!(a.to_bits(), b.to_bits());
            } else {
                assert!((a - b).abs() <= 1e-9 * b.abs(), "{a} {b}");
            }
        }
    }

    /// LoHuWiKa#226: chosen columns have the bits of the full unpacking, for every choice; a cut
    /// or a bad width in a column that is not chosen is found.
    #[test]
    fn chosen_columns_equal_the_full_rows() {
        let mut state = 11;
        for rows in [1, 31, 32, 33, 4096] {
            let values: Vec<f64> = (0..rows)
                .flat_map(|k| {
                    let t = k as f64 * 1e-6;
                    [t, t * t, f64::from_bits(random(&mut state)), 0.0]
                })
                .collect();
            for bits in [ALL_BITS, digits_to_bits(9)] {
                let mut p = Packer::default();
                let (mut bytes, mut full) = (Vec::new(), Vec::new());
                p.pack(&values, 4, bits, &mut bytes);
                p.unpack(&bytes, rows, 4, bits, &mut full).expect("unpack");
                for mask in 0..16_usize {
                    let keep: Vec<usize> = (0..4).filter(|j| mask >> j & 1 == 1).collect();
                    let mut got = vec![7.0];
                    let read = p.unpack_columns(&bytes, rows, 4, bits, Some(&keep), &mut got);
                    assert_eq!(read, Some(bytes.len()));
                    let want = full.chunks(4).flat_map(|r| keep.iter().map(|&j| r[j]));
                    assert!(got[1..]
                        .iter()
                        .map(|v| v.to_bits())
                        .eq(want.map(f64::to_bits)));
                }
                let mut out = Vec::new();
                let cut = &bytes[..bytes.len() - 1];
                assert!(p
                    .unpack_columns(cut, rows, 4, bits, Some(&[0]), &mut out)
                    .is_none());
            }
        }
        let mut p = Packer::default();
        let mut bytes = Vec::new();
        p.pack(&[0.0, 1.0], 2, ALL_BITS, &mut bytes);
        // Time 0: one width byte. Then the width of the second column.
        assert_eq!(bytes[0], 0);
        bytes[1] = 65;
        assert!(p
            .unpack_columns(&bytes, 1, 2, ALL_BITS, Some(&[0]), &mut Vec::new())
            .is_none());
    }

    #[test]
    fn damaged_bytes_give_none_and_no_panic() {
        let values: Vec<f64> = (0..300).map(|k| k as f64).collect();
        let mut p = Packer::default();
        let mut bytes = Vec::new();
        p.pack(&values, 3, ALL_BITS, &mut bytes);
        let mut out = Vec::new();
        assert!(p
            .unpack(&bytes[..bytes.len() - 1], 100, 3, ALL_BITS, &mut out)
            .is_none());
        let mut bad = bytes.clone();
        bad[0] = 200;
        out.clear();
        assert!(p.unpack(&bad, 100, 3, ALL_BITS, &mut out).is_none());
        out.clear();
        assert!(p.unpack(&[], usize::MAX, 3, ALL_BITS, &mut out).is_none());
    }
}
