// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Values as LTspice writes them.

use lohuwika_core::sim::circuit::interference::format_g6;

use crate::expr::parse_spice_number;

/// Functions with the name of a net or device as argument.
const PROBES: [&str; 13] = [
    "v",
    "i",
    "ib",
    "ic",
    "id",
    "ie",
    "ig",
    "is",
    "ix",
    // Of `.meas ac`.
    "mag_db",
    "phase_deg",
    "re",
    "im",
];

fn is_ohm(c: char) -> bool {
    matches!(c, '\u{3a9}' | '\u{2126}')
}

/// `4K7` is 4.7K in LTspice; LoHuWiKa would read 4K. The ohm sign of a number goes. Names stay: the
/// argument of `V()` and `I()`, a word before `=`, text in quotes.
pub(super) fn numbers(text: &str) -> String {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '.' || c == '$';
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find(|c| part(c) || c == '"') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        if let Some(quoted) = rest.strip_prefix('"') {
            let end = quoted.find('"').map_or(rest.len(), |n| n + 2);
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        }
        let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
        let (w, after) = rest.split_at(end);
        let next = after.trim_start();
        rest = after;
        if next.starts_with('(') && PROBES.iter().any(|p| w.eq_ignore_ascii_case(p)) {
            let end = after.find(')').unwrap_or(after.len());
            out.push_str(w);
            out.push_str(&after[..end]);
            rest = &after[end..];
        } else if next.starts_with('=') && !next.starts_with("==") {
            out.push_str(w);
        } else {
            out.push_str(&number(w));
        }
    }
    out + rest
}

/// [`numbers`] from the first `=` on. The words before it are names.
pub(super) fn assigned(text: &str) -> String {
    let (names, values) = text.split_at(text.find('=').unwrap_or(text.len()));
    names.to_owned() + &numbers(values)
}

fn separator(c: char) -> bool {
    c.is_whitespace() || c == ','
}

/// `text` split behind its first `n` words.
fn split_words(text: &str, n: usize) -> (&str, &str) {
    let mut rest = text;
    for _ in 0..n {
        rest = rest.trim_start_matches(separator);
        rest = &rest[rest.find(separator).unwrap_or(rest.len())..];
    }
    text.split_at(text.len() - rest.len())
}

/// `text` behind its first `n` words.
pub(super) fn behind_words(text: &str, n: usize) -> &str {
    split_words(text, n).1.trim_matches(separator)
}

/// [`numbers`] behind the first `n` words.
fn behind(text: &str, n: usize) -> String {
    let (names, values) = split_words(text, n);
    names.to_owned() + &numbers(values)
}

/// Whether the text of an `E` or `G` element behind its output nets has a keyword in place of the
/// two input nets. `vol 0 4k7` starts with a net: a name and a value follow.
fn keyword(text: &str) -> Option<String> {
    let bracket = |c: char| matches!(c, '=' | '(' | '{' | '"' | '\'');
    let text = text.trim_start_matches(separator);
    let end = text.find(|c| separator(c) || bracket(c));
    let (w, rest) = text.split_at(end.unwrap_or(text.len()));
    let w = w.to_ascii_lowercase();
    if !["value", "vol", "cur", "table", "laplace", "freq", "poly"].contains(&w.as_str()) {
        return None;
    }
    let (net, value) = split_words(rest, 1);
    let value = value.trim_start_matches(separator);
    let is_net = !net.contains(bracket) && !value.is_empty() && !value.starts_with('=');
    (!is_net).then_some(w)
}

/// Numbers in the text of an element of `kind` behind its nets. Names of models and
/// subcircuits like `2N2222` stay.
pub(super) fn element(kind: char, text: &str) -> String {
    match kind {
        // `POLY(1) in 0 ...`: nets between the numbers. `lohuwika run` does not take it.
        'e' | 'g' if keyword(text).is_some_and(|w| w == "poly") => text.to_owned(),
        'r' | 'c' | 'l' | 'v' | 'i' | 'b' | 'e' | 'g' => numbers(text),
        'd' | 'f' => behind(text, 1),
        _ => assigned(text),
    }
}

/// Numbers of a whole element line of `kind`.
pub(super) fn element_line(kind: char, line: &str) -> String {
    match kind {
        'r' | 'c' | 'l' | 'v' | 'i' | 'b' | 'k' => behind(line, 3),
        'd' | 'f' => behind(line, 4),
        'e' | 'g' => match keyword(split_words(line, 3).1) {
            Some(w) if w == "poly" => line.to_owned(),
            Some(_) => behind(line, 3),
            None => behind(line, 5),
        },
        _ => assigned(line),
    }
}

fn number(w: &str) -> String {
    let of_number = w.starts_with(|c: char| c.is_ascii_digit() || c == '.');
    let w: &str = if of_number || w.chars().all(is_ohm) {
        &w.replace(is_ohm, "")
    } else {
        w
    };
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

/// `AC` alone has the DC value 0; `SINE` is `SIN`; `PULSE` with an edge of 0 s gets one of a tenth
/// of the shorter level.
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
            ("{R}\u{2126}", "{R}"),
            ("a\u{3a9}4k7", "a\u{3a9}4k7"),
        ] {
            assert_eq!(numbers(given), want);
        }
    }

    /// LoHuWiKa#266: only numbers change.
    #[test]
    fn names_stay() {
        for (given, want) in [
            ("V=V(1p8)*2", "V=V(1p8)*2"),
            ("{v (1p8, 2n2)*4k7}", "{v (1p8, 2n2)*4.7k}"),
            ("I(R_3p3)+Ic(3p3)", "I(R_3p3)+Ic(3p3)"),
            ("if(V(net_1k)>4k7,1e3,2n2)", "if(V(net_1k)>4.7k,1e3,2.2n)"),
            ("V(3p3", "V(3p3"),
            ("4k7=1k5", "4k7=1.5k"),
            ("1k5==4k7", "1.5k==4.7k"),
            ("PWL file=\"4k7 .txt\" 4k7", "PWL file=\"4k7 .txt\" 4.7k"),
            ("file=\"4k7", "file=\"4k7"),
        ] {
            assert_eq!(numbers(given), want);
        }
    }

    #[test]
    fn elements_by_kind() {
        for (given, want) in [
            ("R9 3p3 1p8 4K7", "R9 3p3 1p8 4.7K"),
            ("R9 3p3,1p8 4K7", "R9 3p3,1p8 4.7K"),
            ("C1 a 0 4n7 ic=1m5", "C1 a 0 4.7n ic=1.5m"),
            ("V1 3p3 0 SINE(0 1 4K7)", "V1 3p3 0 SINE(0 1 4.7K)"),
            ("D1 3p3 0 1N4148 1k5", "D1 3p3 0 1N4148 1.5k"),
            ("Q1 3p3 b 0 2N2222 m=1k5", "Q1 3p3 b 0 2N2222 m=1.5k"),
            ("X1 3p3 0 1N4148 r=4K7", "X1 3p3 0 1N4148 r=4.7K"),
            ("X1 3p3 0 1N4148", "X1 3p3 0 1N4148"),
            ("E1 a 0 3p3 0 4k7", "E1 a 0 3p3 0 4.7k"),
            (
                "E1 3p3 0 value={V(1p8)*4k7}",
                "E1 3p3 0 value={V(1p8)*4.7k}",
            ),
            ("G1 3p3 0 POLY(1) 1p8 0 0 1", "G1 3p3 0 POLY(1) 1p8 0 0 1"),
            ("R1", "R1"),
        ] {
            let kind = given[..1].to_ascii_lowercase().chars().next();
            assert_eq!(element_line(kind.expect("kind"), given), want);
        }
        assert_eq!(element('d', "1N4148 1k5"), "1N4148 1.5k");
        assert_eq!(element('f', "V4k7 4k7"), "V4k7 4.7k");
        assert_eq!(element('g', "POLY(1) 1p8 0 0 1"), "POLY(1) 1p8 0 0 1");
        assert_eq!(element('x', "2N2222 r=4K7"), "2N2222 r=4.7K");
    }

    /// LoHuWiKa#280: a net may start with a keyword or be called like one.
    #[test]
    fn nets_like_keywords() {
        for (given, want) in [
            ("E2 a 0 vol_p 1p8 1k5", "E2 a 0 vol_p 1p8 1.5k"),
            ("E1 a 0 poly_in 0 4k7", "E1 a 0 poly_in 0 4.7k"),
            ("G1 a 0 cur+ 1p8 4k7", "G1 a 0 cur+ 1p8 4.7k"),
            ("E1 a 0 freq.x,1p8 4k7", "E1 a 0 freq.x,1p8 4.7k"),
            ("E1 a 0 vol 1p8 4k7", "E1 a 0 vol 1p8 4.7k"),
            ("G1 a 0 CUR 1p8 4k7", "G1 a 0 CUR 1p8 4.7k"),
            ("E1 a 0 table, 1p8 4k7", "E1 a 0 table, 1p8 4.7k"),
            ("E1 a 0 Freq 1p8 4k7", "E1 a 0 Freq 1p8 4.7k"),
            ("E1 a 0 value 1p8 4k7", "E1 a 0 value 1p8 4.7k"),
            ("E1 a 0 poly 1p8 4k7", "E1 a 0 poly 1p8 4.7k"),
            (
                "E1 a 0 vol 1p8 laplace=1/(1+s/4k7)",
                "E1 a 0 vol 1p8 laplace=1/(1+s/4.7k)",
            ),
            (
                "E1 a 0 vol 1p8 table=(0 0 1 4k7)",
                "E1 a 0 vol 1p8 table=(0 0 1 4.7k)",
            ),
        ] {
            let kind = given[..1].to_ascii_lowercase().chars().next();
            assert_eq!(element_line(kind.expect("kind"), given), want);
        }
    }

    /// Negative: a keyword is no net, the numbers behind it change.
    #[test]
    fn keywords_are_no_nets() {
        for (given, want) in [
            ("VOL=4k7*V(1p8)", "VOL=4.7k*V(1p8)"),
            ("vol = 4k7", "vol = 4.7k"),
            ("Cur =4k7*2k2 + 1", "Cur =4.7k*2.2k + 1"),
            ("VALUE={4k7 * 2k2}", "VALUE={4.7k * 2.2k}"),
            ("value {4k7 * 2k2}", "value {4.7k * 2.2k}"),
            ("value 4k7", "value 4.7k"),
            (
                "TABLE {V(1p8)} = (4k7,1) (1,2k2)",
                "TABLE {V(1p8)} = (4.7k,1) (1,2.2k)",
            ),
            ("table=(4k7 1, 1 2k2)", "table=(4.7k 1, 1 2.2k)"),
            ("table V(1p8) (4k7,1)", "table V(1p8) (4.7k,1)"),
            ("table x = (4k7,2k2)", "table x = (4.7k,2.2k)"),
            (
                "LAPLACE {V(1p8)} = {1/(1+s/4k7)}",
                "LAPLACE {V(1p8)} = {1/(1+s/4.7k)}",
            ),
            (
                "FREQ {V(1p8)} = (4k7,1,2k2)",
                "FREQ {V(1p8)} = (4.7k,1,2.2k)",
            ),
            ("freq = (4k7,1,2k2)", "freq = (4.7k,1,2.2k)"),
            ("POLY(1) 1p8 0 0 4k7", "POLY(1) 1p8 0 0 4k7"),
            ("poly (2) 1p8 0 3p3 0 0 4k7", "poly (2) 1p8 0 3p3 0 0 4k7"),
        ] {
            for (kind, start) in [('e', "E1 a 0 "), ('g', "G1 a,0 ")] {
                let line = format!("{start}{given}");
                assert_eq!(element_line(kind, &line), format!("{start}{want}"));
            }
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
