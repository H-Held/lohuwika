// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! RAM budget of the results: `run --max-ram <size>` and `max_ram` in `[simulation]` of the
//! project file (LoHuWiKa#194). Rows above the budget go packed to a temporary file.

/// Code of an invalid `--max-ram`.
pub(crate) const CODE: &str = "E1070";
/// Text of an invalid `--max-ram`.
pub(crate) const USAGE: &str = "--max-ram needs a size like 512M or 8G, or auto";

/// Value of `--max-ram` or `max_ram`: `Some(None)` for `auto`, `Some(Some(bytes))`, `None` for
/// an invalid value. Size: a number of bytes, or with `K`, `M`, `G`, `T` (either case) times
/// 1024, 1024^2, 1024^3, 1024^4; a decimal point is allowed (`1.5G`). At least 1 byte.
pub(crate) fn parse(text: &str) -> Option<Option<u64>> {
    if text == "auto" {
        return Some(None);
    }
    let (number, power) = match text.char_indices().last()? {
        (k, c) if c.is_ascii_alphabetic() => {
            let power = match c.to_ascii_uppercase() {
                'K' => 1,
                'M' => 2,
                'G' => 3,
                'T' => 4,
                _ => return None,
            };
            (&text[..k], power)
        }
        _ => (text, 0),
    };
    let digits = number.chars().filter(char::is_ascii_digit).count();
    let points = number.chars().filter(|&c| c == '.').count();
    if digits == 0 || points > 1 || digits + points != number.len() {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    let unit = [
        1.0,
        1024.0,
        1_048_576.0,
        1_073_741_824.0,
        1_099_511_627_776.0,
    ][power];
    let bytes = (value * unit).floor();
    // `u64::MAX as f64` rounds up to 2^64: below it every value fits.
    (bytes >= 1.0 && bytes < u64::MAX as f64).then_some(Some(bytes as u64))
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn sizes_with_and_without_unit() {
        assert_eq!(parse("auto"), Some(None));
        assert_eq!(parse("1"), Some(Some(1)));
        assert_eq!(parse("4096"), Some(Some(4096)));
        assert_eq!(parse("512M"), Some(Some(512 << 20)));
        assert_eq!(parse("512m"), Some(Some(512 << 20)));
        assert_eq!(parse("8G"), Some(Some(8 << 30)));
        assert_eq!(parse("1.5G"), Some(Some(3 << 29)));
        assert_eq!(parse("2k"), Some(Some(2048)));
        assert_eq!(parse("1T"), Some(Some(1 << 40)));
    }

    #[test]
    fn invalid_sizes_are_refused() {
        for bad in [
            "",
            "0",
            "0M",
            "-1",
            "-1G",
            "8X",
            "G",
            "1.2.3G",
            "1e9",
            "+5M",
            " 8G",
            "8G ",
            "8GB",
            "Auto",
            "0.5",
            "nan",
            "inf",
            "99999999999T",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }
}
