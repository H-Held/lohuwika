// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! CSV with a curve over the frequency for `lohuwika fit rational` (LoHuWiKa#079).

use std::f64::consts::{LN_10, PI};

use lohuwika_math::linalg::Complex;
use lohuwika_math::vector_fit::Sample;

use crate::pdf_report::Failure;

const HEADS: [&str; 2] = ["freq_hz,re,im", "freq_hz,mag_db,phase_deg"];
/// Frequencies and sizes of values inside of this leave room for their squares and products.
const LOW: f64 = 1e-30;
const HIGH: f64 = 1e30;

/// The samples of `text`, the content of `file`.
pub(super) fn parse(file: &str, text: &str) -> Result<Vec<Sample>, Failure> {
    let wrong =
        |line: usize, what: &str| Failure::code("E1132", format!("{file} line {line}: {what}"));
    let mut polar: Option<bool> = None;
    let mut samples: Vec<Sample> = Vec::new();
    let mut last = 0.0;
    let mut lines = 0;
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    for (k, line) in text.lines().enumerate() {
        lines = k + 1;
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cells: Vec<&str> = line.split(',').map(str::trim).collect();
        let Some(polar) = polar else {
            let head = cells.join(",").to_ascii_lowercase();
            let known = HEADS.iter().position(|h| *h == head);
            polar = Some(known.ok_or_else(|| wrong(lines, &no_header()))? == 1);
            continue;
        };
        let [f, a, b] = cells[..] else {
            let what = format!("expected 3 values, found {}", cells.len());
            return Err(wrong(lines, &what));
        };
        let number = |cell: &str| {
            let v = cell.parse::<f64>().ok().filter(|v| v.is_finite());
            v.ok_or_else(|| wrong(lines, &format!("'{cell}' is not a finite number")))
        };
        let (f, a, b) = (number(f)?, number(a)?, number(b)?);
        if f <= 0.0 {
            return Err(wrong(lines, "frequency must be above 0"));
        }
        if !(LOW..=HIGH).contains(&f) {
            return Err(wrong(lines, "frequency must be from 1e-30 to 1e30 Hz"));
        }
        if f <= last {
            return Err(Failure::code(
                "E1131",
                format!("{file} line {lines}: frequency not increasing"),
            ));
        }
        last = f;
        let value = if polar {
            let size = lohuwika_math::exp(a / 20.0 * LN_10);
            let angle = b.rem_euclid(360.0) / 180.0 * PI;
            Complex::new(
                size * lohuwika_math::cos(angle),
                size * lohuwika_math::sin(angle),
            )
        } else {
            Complex::new(a, b)
        };
        if value == Complex::default() && !polar {
            return Err(wrong(lines, "the value is 0 and has no level in dB"));
        }
        if !(LOW..=HIGH).contains(&value.abs()) {
            return Err(wrong(
                lines,
                "the size of the value must be from 1e-30 to 1e30",
            ));
        }
        samples.push(Sample {
            omega: 2.0 * PI * f,
            value,
        });
    }
    if polar.is_none() {
        return Err(wrong(lines.max(1), &no_header()));
    }
    Ok(samples)
}

fn no_header() -> String {
    format!("expected the header '{}' or '{}'", HEADS[0], HEADS[1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_headers_give_the_same_values() {
        let a = "\u{feff}# from a meter\r\nFreq_Hz, Re, Im\r\n\r\n10,0,-2\r\n1e3,3,0\r\n";
        let db = 20.0 * lohuwika_math::ln(2.0) / LN_10;
        let b = format!("freq_hz,mag_db,phase_deg\n10,{db:e},-90\n1000,9.542425094393248,720");
        let (a, b) = (
            parse("a", a).expect("valid"),
            parse("b", &b).expect("valid"),
        );
        assert_eq!((a.len(), b.len()), (2, 2));
        for (a, b) in a.iter().zip(&b) {
            assert_eq!(a.omega, b.omega);
            assert!((a.value - b.value).abs() < 1e-14, "{a:?} {b:?}");
        }
        let none = parse("c", "freq_hz,re,im\n").expect("only a header");
        assert!(none.is_empty());
    }

    #[test]
    fn wrong_lines_are_named() {
        let head = "expected the header 'freq_hz,re,im' or 'freq_hz,mag_db,phase_deg'";
        for (text, want) in [
            ("", format!("E1132: f line 1: {head}")),
            ("# only this\n", format!("E1132: f line 1: {head}")),
            ("\nfreq,re,im\n", format!("E1132: f line 2: {head}")),
            ("1,2,3\n", format!("E1132: f line 1: {head}")),
            (
                "freq_hz,re,im\n1,2\n",
                "E1132: f line 2: expected 3 values, found 2".into(),
            ),
            (
                "freq_hz,re,im\n1,2,3,4\n",
                "E1132: f line 2: expected 3 values, found 4".into(),
            ),
            (
                "freq_hz,re,im\n1,2,x\n",
                "E1132: f line 2: 'x' is not a finite number".into(),
            ),
            (
                "freq_hz,re,im\n1,nan,3\n",
                "E1132: f line 2: 'nan' is not a finite number".into(),
            ),
            (
                "freq_hz,re,im\n0,2,3\n",
                "E1132: f line 2: frequency must be above 0".into(),
            ),
            (
                "freq_hz,re,im\n-5,2,3\n",
                "E1132: f line 2: frequency must be above 0".into(),
            ),
            (
                "freq_hz,re,im\n1e31,2,3\n",
                "E1132: f line 2: frequency must be from 1e-30 to 1e30 Hz".into(),
            ),
            (
                "freq_hz,re,im\n1,2,3\n\n1,2,3\n",
                "E1131: f line 4: frequency not increasing".into(),
            ),
            (
                "freq_hz,re,im\n1,0,0\n",
                "E1132: f line 2: the value is 0 and has no level in dB".into(),
            ),
            (
                "freq_hz,re,im\n1,1e200,0\n",
                "E1132: f line 2: the size of the value must be from 1e-30 to 1e30".into(),
            ),
            (
                "freq_hz,mag_db,phase_deg\n1,-1e9,0\n",
                "E1132: f line 2: the size of the value must be from 1e-30 to 1e30".into(),
            ),
        ] {
            let e = parse("f", text).expect_err(text);
            assert_eq!(e.lines, [format!("error {want}")]);
        }
    }
}
