// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Values as LTspice writes them.

use lohuwika_core::sim::circuit::interference::format_g6;

use crate::expr::parse_spice_number;

/// `4K7` is 4.7K in LTspice; LoHuWiKa would read 4K. The ohm sign goes.
pub(super) fn numbers(text: &str) -> String {
    let text = text.replace(['\u{3a9}', '\u{2126}'], "");
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '$';
    let mut out = String::new();
    let mut rest = text.as_str();
    while let Some(start) = rest.find(part) {
        let end = rest[start..]
            .find(|c| !part(c))
            .map_or(rest.len(), |n| start + n);
        out.push_str(&rest[..start]);
        out.push_str(&number(&rest[start..end]));
        rest = &rest[end..];
    }
    out + rest
}

fn number(w: &str) -> String {
    let digits = |s: &str| s.bytes().take_while(u8::is_ascii_digit).count();
    let whole = digits(w);
    let (whole, rest) = w.split_at(whole);
    let letters = rest.bytes().take_while(u8::is_ascii_alphabetic).count();
    let (scale, fraction) = rest.split_at(letters);
    let known = matches!(
        scale.to_ascii_lowercase().as_str(),
        "t" | "g" | "meg" | "k" | "r" | "m" | "u" | "n" | "p" | "f"
    );
    if whole.is_empty() || !known || fraction.is_empty() || digits(fraction) != fraction.len() {
        return w.to_owned();
    }
    let scale = if scale.eq_ignore_ascii_case("r") {
        ""
    } else {
        scale
    };
    format!("{whole}.{fraction}{scale}")
}

/// `text` split at its assignments `key=value`: the text before them and the pairs, keys as
/// written.
pub(super) fn pairs(text: &str) -> (String, Vec<(String, String)>) {
    let mut depth = 0;
    let mut quoted = false;
    let mut keys: Vec<(usize, usize)> = Vec::new();
    let mut word = 0;
    for (k, c) in text.char_indices() {
        match c {
            '"' => quoted = !quoted,
            _ if quoted => {}
            '(' | '{' => depth += 1,
            ')' | '}' => depth -= 1,
            '=' if depth == 0 => {
                let key = text[word..k].trim();
                if !key.is_empty() && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    keys.push((word, k));
                }
            }
            _ => {}
        }
        // A word starts after white space, except the white space before `=`.
        if c.is_whitespace() && !quoted && !text[k..].trim_start().starts_with('=') {
            word = k + c.len_utf8();
        }
    }
    let head = text[..keys.first().map_or(text.len(), |k| k.0)]
        .trim()
        .to_owned();
    let mut out = Vec::new();
    for (n, &(start, eq)) in keys.iter().enumerate() {
        let end = keys.get(n + 1).map_or(text.len(), |k| k.0);
        let value = text[eq + 1..end].trim().to_owned();
        out.push((text[start..eq].trim().to_owned(), value));
    }
    (head, out)
}

/// `AC` alone has the DC value 0; `SINE` is `SIN`; `PULSE` with an edge of 0 s gets one of a tenth of the shorter level.
pub(super) fn source(name: &str, text: &str, warnings: &mut Vec<String>) -> String {
    let end = text.find(|c: char| !c.is_ascii_alphabetic());
    let (function, rest) = text.split_at(end.unwrap_or(text.len()));
    if function.eq_ignore_ascii_case("ac") {
        return format!("0 {text}");
    }
    if function.eq_ignore_ascii_case("sine") {
        return format!("SIN{rest}");
    }
    if !function.eq_ignore_ascii_case("pulse") {
        return text.to_owned();
    }
    let Some((inner, tail)) = rest
        .trim_start()
        .strip_prefix('(')
        .and_then(|r| r.split_once(')'))
    else {
        return text.to_owned();
    };
    let separator = |c: char| c.is_whitespace() || c == ',';
    let mut v: Vec<String> = inner
        .split(separator)
        .filter(|w| !w.is_empty())
        .map(str::to_owned)
        .collect();
    let number = |k: usize| v.get(k).and_then(|w: &String| parse_spice_number(w));
    let zero = [3, 4].map(|k| number(k) == Some(0.0));
    let (Some(on), true) = (number(5), zero[0] || zero[1]) else {
        return text.to_owned();
    };
    let off = number(6).filter(|&p| p > on).map_or(on, |p| p - on);
    let edge = format_g6(on.min(off) / 10.0);
    for (k, _) in zero.iter().enumerate().filter(|z| *z.1) {
        v[k + 3].clone_from(&edge);
    }
    warnings.push(format!("{name}: edge of 0 s replaced by {edge} s"));
    format!("{function}({}){tail}", v.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_letter_as_decimal_point() {
        for (given, want) in [
            ("4K7", "4.7K"),
            ("1Meg5", "1.5Meg"),
            ("4R7", "4.7"),
            ("{2*4k7+R1}", "{2*4.7k+R1}"),
            ("10k\u{3a9}", "10k"),
            ("4.7k", "4.7k"),
            ("1u", "1u"),
            ("10u5x", "10u5x"),
            ("1e3", "1e3"),
            ("R4k7", "R4k7"),
        ] {
            assert_eq!(numbers(given), want);
        }
    }

    #[test]
    fn pairs_after_the_value() {
        let (head, p) = pairs("1u V = 50 Irms=0 mfg=\"A b=c\" Rser={a + 1}");
        assert_eq!(head, "1u");
        let p: Vec<(&str, &str)> = p.iter().map(|(k, v)| (&k[..], &v[..])).collect();
        let want = [
            ("V", "50"),
            ("Irms", "0"),
            ("mfg", "\"A b=c\""),
            ("Rser", "{a + 1}"),
        ];
        assert_eq!(p, want);
        assert_eq!(
            pairs("PULSE(0 5 a=b)"),
            ("PULSE(0 5 a=b)".to_owned(), vec![])
        );
        assert_eq!(pairs("V=V(a)*2").1, [("V".to_owned(), "V(a)*2".to_owned())]);
    }

    #[test]
    fn source_functions() {
        let mut w = Vec::new();
        assert_eq!(
            source("V1", "SINE(0 1 1k) AC 1", &mut w),
            "SIN(0 1 1k) AC 1"
        );
        assert_eq!(
            source("V1", "PULSE(0 5 0 1n 1n 5u)", &mut w),
            "PULSE(0 5 0 1n 1n 5u)"
        );
        assert_eq!(source("V1", "5", &mut w), "5");
        assert_eq!(source("V1", "AC 1", &mut w), "0 AC 1");
        assert!(w.is_empty());
        let r = source("V1", "PULSE(0 5 0 0 1n 8u 10u)", &mut w);
        assert_eq!(r, "PULSE(0 5 0 2e-07 1n 8u 10u)");
        assert_eq!(w, ["V1: edge of 0 s replaced by 2e-07 s"]);
    }
}
