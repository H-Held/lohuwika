// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Directives of the schematic: copied, put into the form LoHuWiKa reads, or kept as a comment.

use lohuwika_core::sim::circuit::interference::format_g6;

use super::read::word;
use super::{value, Netlist};
use crate::expr::parse_spice_number;
use crate::lexer::path_argument;

/// Element letters `lohuwika run` takes.
const ELEMENTS: &str = "rclvidqmsbegx";

pub(super) fn write(line: &str, out: &mut Netlist) {
    let (first, rest) = word(line);
    let name = first.to_ascii_lowercase();
    let new = match name.as_str() {
        ".tran" => tran(rest, out),
        ".meas" | ".measure" => meas(first, rest),
        ".options" | ".option" | ".opt" => return options(first, rest, out),
        ".lib" | ".include" | ".inc" => {
            let (file, section) = path_argument(line);
            if section.is_empty() && !file.is_empty() {
                return out.include(&file);
            }
            Some(line.to_owned())
        }
        ".step" => {
            let known = word(rest).0.eq_ignore_ascii_case("param");
            known.then(|| value::numbers(line))
        }
        // `.param a 5` is valid in LTspice.
        ".param" if !rest.contains('=') => {
            let (key, v) = word(rest);
            Some(value::numbers(&format!("{first} {key}={v}")))
        }
        ".param" | ".ic" | ".dc" => Some(value::numbers(line)),
        ".model" | ".subckt" => Some(value::assigned(line)),
        ".op" | ".ends" | ".save" | ".check" | ".fft" | ".probe" | ".tol" => Some(line.to_owned()),
        ".end" | ".backanno" => return,
        n => n
            .chars()
            .next()
            .filter(|&c| ELEMENTS.contains(c))
            .map(|c| value::element_line(c, line)),
    };
    match new {
        Some(l) => out.directives.push(l),
        None => out.unsupported(line),
    }
}

/// `.tran <stop>` and a print step of 0 are valid in LTspice. LoHuWiKa needs the step: a
/// thousandth of the time shown.
fn tran(rest: &str, out: &mut Netlist) -> Option<String> {
    let rest = value::numbers(rest);
    let (mut times, mut uic) = (Vec::new(), "");
    for w in rest.split_whitespace() {
        match w.to_ascii_lowercase().as_str() {
            "uic" => uic = " uic",
            "startup" | "steady" | "nodiscard" | "step" => {
                out.unsupported(&format!(".tran option {w}"));
            }
            _ => times.push(w.to_owned()),
        }
    }
    let zero = |w: &String| parse_spice_number(w) == Some(0.0);
    match times.len() {
        0 => return None,
        1 => times.insert(0, "0".to_owned()),
        _ => {}
    }
    if zero(&times[0]) {
        let start = times.get(2).cloned().unwrap_or_else(|| "0".to_owned());
        times[0] = match (parse_spice_number(&times[1]), parse_spice_number(&start)) {
            (Some(stop), Some(start)) => format_g6((stop - start) / 1000.0),
            _ => {
                let inner = |w: &str| format!("({})", w.trim_matches(['{', '}']));
                format!("{{({}-{})/1000}}", inner(&times[1]), inner(&start))
            }
        };
    }
    Some(format!(".tran {}{uic}", times.join(" ")))
}

/// Options LoHuWiKa knows stay; the others, for example of the plot, become a comment.
fn options(first: &str, rest: &str, out: &mut Netlist) {
    let (flags, pairs) = value::pairs(rest);
    let (mut kept, mut other) = (String::new(), flags);
    for (k, v) in pairs {
        let (key, low) = (k.to_ascii_lowercase(), v.to_ascii_lowercase());
        let known = match key.as_str() {
            "reltol" | "abstol" | "fast" => true,
            "method" => matches!(
                low.as_str(),
                "trap" | "trapezoidal" | "gear" | "euler" | "be"
            ),
            _ => false,
        };
        let v = if known { value::numbers(&v) } else { v };
        let list = if known { &mut kept } else { &mut other };
        list.push_str(&format!(" {k}={v}"));
    }
    if !kept.is_empty() {
        out.directives.push(format!("{first}{kept}"));
    }
    if !other.trim().is_empty() {
        out.unsupported(&format!("{first} {}", other.trim()));
    }
}

/// Keywords that end the expression of a measurement.
const KEYS: [&str; 11] = [
    "from", "to", "at", "trig", "targ", "val", "td", "rise", "fall", "cross", "when",
];

/// `text` as keyword and text pairs; the first keyword is the function.
fn clauses(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let (mut depth, mut start) = (0, None);
    let mut words: Vec<(usize, usize)> = Vec::new();
    for (k, c) in text.char_indices().chain([(text.len(), ' ')]) {
        let part = c.is_ascii_alphanumeric() || c == '_' || c == '.';
        match (part, start) {
            (true, None) => start = Some(k),
            (false, Some(s)) => {
                if depth == 0 {
                    words.push((s, k));
                }
                start = None;
            }
            _ => {}
        }
        match c {
            '(' | '{' => depth += 1,
            ')' | '}' => depth -= 1,
            _ => {}
        }
    }
    let is_key = |n: usize, &(s, e): &(usize, usize)| {
        n == 0 || KEYS.contains(&text[s..e].to_ascii_lowercase().as_str())
    };
    let keys: Vec<(usize, usize)> = words
        .iter()
        .enumerate()
        .filter(|(n, w)| is_key(*n, w))
        .map(|(_, w)| *w)
        .collect();
    for (n, &(s, e)) in keys.iter().enumerate() {
        let end = keys.get(n + 1).map_or(text.len(), |k| k.0);
        out.push((text[s..e].to_owned(), text[e..end].trim().to_owned()));
    }
    out
}

/// `v(a)`, `i(a)` or `{...}`; an expression without braces gets them.
fn signal(text: &str) -> String {
    let inner = |s: &str| !s[..s.len() - 1].contains([')', '(']);
    let low = text.to_ascii_lowercase();
    let plain = (low.starts_with("v(") || low.starts_with("i("))
        && text.ends_with(')')
        && inner(&text[2..]);
    if plain || text.starts_with('{') {
        text.to_owned()
    } else {
        format!("{{{text}}}")
    }
}

/// `.meas` with the freedom of LTspice: analysis missing, `from 1m` for `from=1m`,
/// `trig v(a)=1` for `trig v(a) val=1`, expressions without braces.
fn meas(first: &str, rest: &str) -> Option<String> {
    let (analysis, rest) = word(rest);
    match analysis.to_ascii_lowercase().as_str() {
        "tran" | "dc" => {}
        "ac" | "op" | "tf" | "noise" => return None,
        _ => return measure(first, "tran", analysis, rest),
    }
    let (name, more) = word(rest);
    measure(first, analysis, name, more)
}

fn measure(first: &str, analysis: &str, name: &str, text: &str) -> Option<String> {
    let text = value::numbers(text);
    let mut out = format!("{first} {analysis} {name}");
    let list = clauses(&text);
    let function = list.first()?.0.to_ascii_lowercase();
    if !matches!(
        function.as_str(),
        "max" | "min" | "avg" | "rms" | "pp" | "integ" | "find" | "trig" | "when"
    ) || (function == "when" && analysis.eq_ignore_ascii_case("tran"))
    {
        // Functions only LoHuWiKa has stay as they are.
        let own = [
            "duty", "i_step", "i_peak", "thd", "snr", "sinad", "sfdr", "enob",
        ];
        return own
            .contains(&function.as_str())
            .then(|| format!("{out} {text}"));
    }
    for (n, (key, arg)) in list.iter().enumerate() {
        let arg = arg.strip_prefix('=').map_or(arg.as_str(), str::trim);
        match key.to_ascii_lowercase().as_str() {
            "trig" | "targ" | "when" => {
                let level = (arg
                    .find(')')
                    .and_then(|k| arg[k..].find('=').map(|e| k + e)))
                .map(|k| (arg[..k].trim(), arg[k + 1..].trim()));
                match level {
                    // `find ... when ...` is not known, `when` alone is (.meas dc).
                    _ if n > 0 && key.eq_ignore_ascii_case("when") => return None,
                    Some((s, v)) => out.push_str(&format!(" {key} {s} val={v}")),
                    None => out.push_str(&format!(" {key} {arg}")),
                }
            }
            "td" => return None,
            _ if n == 0 => out.push_str(&format!(" {key} {}", signal(arg))),
            _ => out.push_str(&format!(" {key}={arg}")),
        }
    }
    // LTspice takes the first crossing when none is named.
    let named = |k: &str| ["rise", "fall", "cross"].contains(&k.to_ascii_lowercase().as_str());
    if function == "when" && !list.iter().any(|(k, _)| named(k)) {
        out.push_str(" cross=1");
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(line: &str) -> Vec<String> {
        let mut out = Netlist::default();
        write(line, &mut out);
        assert!(out.elements.is_empty());
        out.directives
    }

    #[test]
    fn transient_forms() {
        for (given, want) in [
            (".tran 1u 1m", ".tran 1u 1m"),
            (".tran 10m", ".tran 1e-05 10m"),
            (".TRAN 0 10m 5m 1u uic", ".tran 5e-06 10m 5m 1u uic"),
            (".tran {T}", ".tran {((T)-(0))/1000} {T}"),
        ] {
            assert_eq!(written(given), [want]);
        }
        let want = [
            "* not supported by lohuwika: .tran option startup",
            ".tran 1e-06 1m",
        ];
        assert_eq!(written(".tran 1m startup"), want);
        assert_eq!(written(".tran"), ["* not supported by lohuwika: .tran"]);
    }

    #[test]
    fn measurement_forms() {
        for (given, want) in [
            (".meas tran a max v(out)", ".meas tran a max v(out)"),
            (
                ".meas a AVG V(out) FROM 1m TO 2m",
                ".meas tran a AVG V(out) FROM=1m TO=2m",
            ),
            (".meas tran x max V(3p3)", ".meas tran x max V(3p3)"),
            (
                ".meas tran x max V(3p3)*4k7",
                ".meas tran x max {V(3p3)*4.7k}",
            ),
            (
                ".meas TRAN p avg V(in)*I(V1) from=1m to=2m",
                ".meas TRAN p avg {V(in)*I(V1)} from=1m to=2m",
            ),
            (
                ".meas tran a find v(x,y) at 4k7",
                ".meas tran a find v(x,y) at=4.7k",
            ),
            (
                ".meas tran t TRIG v(a)=1 RISE=1 TARG v(b) val=2 FALL=2",
                ".meas tran t TRIG v(a) val=1 RISE=1 TARG v(b) val=2 FALL=2",
            ),
            (
                ".meas dc x when v(b)=2",
                ".meas dc x when v(b) val=2 cross=1",
            ),
            (
                ".meas tran d duty v(a) val=1",
                ".meas tran d duty v(a) val=1",
            ),
        ] {
            assert_eq!(written(given), [want]);
        }
        for line in [
            ".meas ac g max mag(v(out))",
            ".meas tran x param a*b",
            ".meas tran x find v(a) when v(b)=2",
            ".meas dc x find v(a) when v(b)=2",
            ".meas tran x when v(b)=2",
            ".meas tran t trig v(a)=1 td=1u rise=1 targ v(b)=1 rise=1",
            ".meas tran",
        ] {
            assert_eq!(
                written(line),
                [format!("* not supported by lohuwika: {line}")]
            );
        }
    }

    #[test]
    fn other_directives() {
        for (given, want) in [
            (".param R=4k7", ".param R=4.7k"),
            (".param a 5k", ".param a=5k"),
            (".lib my.lib", ".include \"my.lib\""),
            (".inc sub\\my.lib", ".include \"sub/my.lib\""),
            (".lib my.lib fast", ".lib my.lib fast"),
            (".model 1N4148 D(Is=1n)", ".model 1N4148 D(Is=1n)"),
            ("R9 a 0 1k", "R9 a 0 1k"),
            ("R9 a b 4K7", "R9 a b 4.7K"),
            (".model 1N4148 D(Rs=4R7)", ".model 1N4148 D(Rs=4.7)"),
            (".subckt 2N2222 c b e r=4K7", ".subckt 2N2222 c b e r=4.7K"),
            (".options reltol=1m5", ".options reltol=1.5m"),
            (".ic V(3p3)=1m5", ".ic V(3p3)=1.5m"),
            ("K1 L1 L2 1", "* not supported by lohuwika: K1 L1 L2 1"),
            (
                ".step temp 0 50 10",
                "* not supported by lohuwika: .step temp 0 50 10",
            ),
        ] {
            assert_eq!(written(given), [want]);
        }
        let want = [
            ".options reltol=1e-4",
            "* not supported by lohuwika: .options plotwinsize=0",
        ];
        assert_eq!(written(".options plotwinsize=0 reltol=1e-4"), want);
        assert!(written(".backanno").is_empty());
    }
}
