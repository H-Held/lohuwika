// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The `Value` field of R, C and L as a SPICE number: `4k7` -> `4.7k`, `1M` -> `1Meg`,
//! `100nF` -> `100n`. SI prefixes as KiCad: `M` is mega, `m` is milli.

fn suffix(prefix: &str) -> Option<&'static str> {
    Some(match prefix {
        "" | "R" | "r" => "",
        "f" => "f",
        "p" => "p",
        "n" => "n",
        "u" | "µ" | "μ" => "u",
        "m" => "m",
        "k" | "K" => "k",
        "M" | "Meg" | "meg" | "MEG" => "Meg",
        "G" => "G",
        "T" => "T",
        _ => return None,
    })
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

/// SPICE value of `text` for element letter `kind` (`r`, `c` or `l`), `None` when it is no
/// number.
pub(crate) fn spice_value(text: &str, kind: char) -> Option<String> {
    let mut t: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    t = t.replace(',', ".");
    let units: &[&str] = match kind {
        'r' => &["Ohms", "ohms", "Ohm", "ohm", "Ω"],
        'c' => &["F"],
        'l' => &["H"],
        _ => &[],
    };
    for u in units {
        if let Some(rest) = t.strip_suffix(u) {
            if !rest.is_empty() {
                t = rest.to_owned();
            }
            break;
        }
    }
    let start = t
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(t.len());
    let (number, rest) = t.split_at(start);
    let prefix_len = rest
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(rest.len());
    let (prefix, tail) = rest.split_at(prefix_len);
    if (prefix == "R" || prefix == "r") && kind != 'r' {
        return None;
    }
    let unit = suffix(prefix)?;
    let mantissa = if tail.is_empty() {
        let (a, b) = number.split_once('.').unwrap_or((number, "0"));
        if !digits(a) || !(b.is_empty() || digits(b)) {
            return None;
        }
        number.to_owned()
    } else {
        // `4k7`: the prefix is the decimal point.
        if prefix.is_empty() || !digits(number) || !digits(tail) {
            return None;
        }
        format!("{number}.{tail}")
    };
    Some(format!("{mantissa}{unit}"))
}

#[cfg(test)]
mod tests {
    use super::spice_value;

    #[test]
    fn values_of_kicad_fields() {
        let cases = [
            ("1k", 'r', "1k"),
            ("4k7", 'r', "4.7k"),
            ("4R7", 'r', "4.7"),
            ("100R", 'r', "100"),
            ("1M", 'r', "1Meg"),
            ("2.2 kΩ", 'r', "2.2k"),
            ("10ohm", 'r', "10"),
            ("100n", 'c', "100n"),
            ("100nF", 'c', "100n"),
            ("4µ7", 'c', "4.7u"),
            ("10uH", 'l', "10u"),
            ("1m", 'l', "1m"),
            ("0,5", 'c', "0.5"),
            ("22", 'c', "22"),
        ];
        for (text, kind, want) in cases {
            assert_eq!(spice_value(text, kind).as_deref(), Some(want), "{text}");
        }
    }

    #[test]
    fn texts_that_are_no_number() {
        for (text, kind) in [
            ("R", 'r'),
            ("C", 'c'),
            ("10k 1%", 'r'),
            ("", 'r'),
            ("4R7", 'c'),
            ("1x", 'r'),
            ("k1", 'r'),
            ("1.2.3", 'r'),
            ("1k2k", 'r'),
        ] {
            assert_eq!(spice_value(text, kind), None, "{text}");
        }
    }
}
