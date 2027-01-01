// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Directives of the schematic: copied, put into the form LoHuWiKa reads, or kept as a comment.

use lohuwika_core::sim::circuit::interference::format_g6;

use super::read::word;
use super::{value, Netlist};
use crate::expr::parse_spice_number;
use crate::lexer::path_argument;

/// Element letters `lohuwika run` takes.
const ELEMENTS: &str = "rclvidqmsbegxkf";

/// Whether `line` is an `.ac` line in a form of `lohuwika run`; LTspice also has `.ac list`.
pub(super) fn is_ac(line: &str) -> bool {
    let (name, rest) = word(line);
    let kind = word(rest).0.to_ascii_lowercase();
    name.eq_ignore_ascii_case(".ac") && matches!(kind.as_str(), "dec" | "oct" | "lin")
}

/// Whether `line` is a `.noise` line in a form of `lohuwika run`; LTspice also has `list`.
fn is_noise(line: &str) -> bool {
    let (name, rest) = word(line);
    let kind = rest.split_once(')').map(|(_, r)| word(word(r).1).0);
    let kind = kind.unwrap_or_default().to_ascii_lowercase();
    name.eq_ignore_ascii_case(".noise") && matches!(kind.as_str(), "dec" | "oct" | "lin")
}

/// Whether `line` is a `.pz` line in the form of SPICE and `lohuwika run`.
fn is_pole_zero(line: &str) -> bool {
    let words: Vec<String> = line
        .split_whitespace()
        .map(str::to_ascii_lowercase)
        .collect();
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [".pz", _, _, _, _, input, wanted] => {
            matches!(input, "vol" | "cur") && matches!(wanted, "pol" | "zer" | "pz")
        }
        _ => false,
    }
}

/// Whether `line` is a `.temp` line in a form of `lohuwika run`: one number or one `{expression}`.
fn is_temperature(line: &str) -> bool {
    let given = word(line).1.trim();
    match given.strip_prefix('{') {
        Some(expression) => expression.find('}') == Some(expression.len().wrapping_sub(1)),
        None => parse_spice_number(&value::numbers(given)).is_some(),
    }
}

/// Whether `line` is an `.hb` line in the form of `lohuwika run`: frequency and harmonics.
fn is_harmonic(line: &str) -> bool {
    let (name, rest) = word(line);
    let (hz, harmonics) = word(rest);
    name.eq_ignore_ascii_case(".hb") && !hz.is_empty() && !harmonics.trim().is_empty()
}

/// Whether `line` is a `.dc` line in a form of `lohuwika run`; LTspice also has `list`, `dec` and `oct`.
fn is_sweep(line: &str) -> bool {
    let form = |w: &str| {
        let forms = ["list", "dec", "oct", "lin"];
        forms.iter().any(|f| w.eq_ignore_ascii_case(f))
    };
    word(line).0.eq_ignore_ascii_case(".dc") && !line.split_whitespace().any(form)
}

/// Whether `lohuwika run` takes the element `line` of `kind`. Only `K` and `F` are looked at: a `K` line
/// couples two inductors, with a factor between -1 and 1, and `F` has no `POLY`.
fn is_element(kind: char, line: &str) -> bool {
    let names = if kind == 'k' { 3 } else { 4 };
    let last = value::behind_words(line, names);
    let expression = last.starts_with('{') && last.ends_with('}');
    match kind {
        'k' => {
            expression || parse_spice_number(&value::numbers(last)).is_some_and(|k| k.abs() < 1.0)
        }
        'f' => expression || parse_spice_number(&value::numbers(last)).is_some(),
        _ => true,
    }
}

/// Whether the `lines` of a sheet have `.noise`, `.pz` or `.hb`, and no other analysis.
pub(super) fn without_measures<'a>(mut lines: impl Iterator<Item = &'a str> + Clone) -> bool {
    let other = |l: &str| {
        let name = word(l).0.to_ascii_lowercase();
        is_ac(l) || is_sweep(l) || name == ".tran"
    };
    let alone = |l| is_noise(l) || is_pole_zero(l) || is_harmonic(l);
    lines.clone().any(alone) && !lines.any(other)
}

pub(super) fn write(line: &str, out: &mut Netlist) {
    let (first, rest) = word(line);
    let name = first.to_ascii_lowercase();
    let new = match name.as_str() {
        ".tran" => tran(rest, out),
        ".ac" => is_ac(line).then(|| value::numbers(line)),
        ".noise" => is_noise(line).then(|| value::numbers(line)),
        ".pz" => is_pole_zero(line).then(|| line.to_owned()),
        ".hb" => is_harmonic(line).then(|| value::numbers(line)),
        ".dc" => is_sweep(line).then(|| value::numbers(line)),
        ".temp" => is_temperature(line).then(|| value::numbers(line)),
        // `run` refuses it next to `.noise`, `.pz` and `.hb`; LTspice skips one of another analysis.
        ".meas" | ".measure" if out.no_measures => None,
        ".meas" | ".measure" => meas(first, rest, out.ac),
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
        ".param" | ".ic" => Some(value::numbers(line)),
        ".model" | ".subckt" => Some(value::assigned(line)),
        // From `.check` on lines that only LoHuWiKa has.
        ".op" | ".ends" | ".save" | ".check" | ".fft" | ".loop" | ".probe" | ".stim" | ".tol"
        | ".board" => Some(line.to_owned()),
        ".end" | ".backanno" => return,
        n => n
            .chars()
            .next()
            .filter(|&c| ELEMENTS.contains(c) && is_element(c, line))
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
/// `trig v(a)=1` for `trig v(a) val=1`, expressions without braces. `ac`: the sheet has an `.ac`
/// line; without one LTspice skips `.meas ac`.
fn meas(first: &str, rest: &str, ac: bool) -> Option<String> {
    let (analysis, rest) = word(rest);
    match analysis.to_ascii_lowercase().as_str() {
        "tran" | "dc" => {}
        "ac" if ac => {
            let (name, more) = word(rest);
            return measure_ac(&format!("{first} {analysis} {name}"), more);
        }
        "ac" | "op" | "tf" | "noise" => return None,
        _ => return measure(first, "tran", analysis, rest),
    }
    let (name, more) = word(rest);
    measure(first, analysis, name, more)
}

/// `mag_db(...)`, `phase_deg(...)`, `re(...)` or `im(...)` of one net, voltage or current.
fn ac_signal(text: &str) -> bool {
    let Some((part, rest)) = text.split_once('(') else {
        return false;
    };
    let part = part.trim().to_ascii_lowercase();
    let Some(of) = rest.trim_end().strip_suffix(')').map(str::trim) else {
        return false;
    };
    let probe = of.split_once('(').map_or(Some(of), |(kind, name)| {
        let known = ["v", "i"].contains(&kind.trim().to_ascii_lowercase().as_str());
        name.strip_suffix(')').filter(|_| known)
    });
    matches!(part.as_str(), "mag_db" | "phase_deg" | "re" | "im")
        && probe.is_some_and(|p| !p.is_empty() && !p.contains(['(', ')', '{', '}', '*', '/']))
}

/// `.meas ac` with the functions and signals of `lohuwika run`; `head`: the words up to the name.
fn measure_ac(head: &str, text: &str) -> Option<String> {
    let text = value::numbers(text);
    let list = clauses(&text);
    let ((function, arg), pairs) = list.split_first()?;
    let (signal, level) = match function.to_ascii_lowercase().as_str() {
        "max" | "min" | "pp" | "find" => (arg.as_str(), None),
        "when" => match arg.rsplit_once('=') {
            Some((signal, level)) => (signal.trim(), Some(level.trim())),
            None => (arg.as_str(), None),
        },
        _ => return None,
    };
    if !ac_signal(signal) {
        return None;
    }
    let mut out = format!("{head} {function} {signal}");
    if let Some(level) = level {
        out.push_str(&format!(" val={level}"));
    }
    for (key, arg) in pairs {
        let low = key.to_ascii_lowercase();
        if !["from", "to", "at", "val", "rise", "fall", "cross"].contains(&low.as_str()) {
            return None;
        }
        out.push_str(&format!(" {key}={}", arg.trim_start_matches('=').trim()));
    }
    Some(out)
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

    /// LoHuWiKa#303: `run` has `.ac` and `.meas ac`.
    #[test]
    fn small_signal_forms() {
        let ac_sheet = |line: &str| {
            let mut out = Netlist {
                ac: true,
                ..Netlist::default()
            };
            write(line, &mut out);
            (out.directives, out.warnings)
        };
        for (given, want) in [
            (".ac dec 10 1 1Meg", ".ac dec 10 1 1Meg"),
            (".AC oct 5 4k7 {F}", ".AC oct 5 4.7k {F}"),
            (
                ".meas AC g MAX mag_db(V(3p3)) FROM 1k TO 4k7",
                ".meas AC g MAX mag_db(V(3p3)) FROM=1k TO=4.7k",
            ),
            (
                ".meas ac g pp phase_deg(3p3)",
                ".meas ac g pp phase_deg(3p3)",
            ),
            (
                ".meas ac r find re(V(a,b)) at 1k",
                ".meas ac r find re(V(a,b)) at=1k",
            ),
            (
                ".meas ac f when mag_db(out)=-3 fall=1",
                ".meas ac f when mag_db(out) val=-3 fall=1",
            ),
            (
                ".meas ac f when im(I(R1)) val=1m",
                ".meas ac f when im(I(R1)) val=1m",
            ),
        ] {
            assert_eq!(ac_sheet(given), (vec![want.to_owned()], vec![]));
        }
        for line in [
            ".ac",
            ".ac list 1 2 3",
            ".meas ac",
            ".meas ac g max mag(v(out))",
            ".meas ac g max v(out)",
            ".meas ac g max mag_db(v(a)*v(b))",
            ".meas ac g max mag_db(v(a))-mag_db(v(b))",
            ".meas ac g avg mag_db(out)",
            ".meas ac g find mag_db(out) when phase_deg(out)=0",
            ".meas ac b trig mag_db(out)=-3 rise=1 targ mag_db(out)=-3 fall=1",
            ".meas noise n integ v(onoise)",
        ] {
            let text = format!("not supported by lohuwika: {line}");
            assert_eq!(ac_sheet(line), (vec![format!("* {text}")], vec![text]));
        }
        // Without `.ac` in the sheet the measurement would stop the run.
        let line = ".meas ac g max mag_db(out)";
        assert_eq!(
            written(line),
            [format!("* not supported by lohuwika: {line}")]
        );
    }

    /// LoHuWiKa#357: `run` takes one temperature.
    #[test]
    fn temperature_forms() {
        for (given, want) in [
            (".temp 50", ".temp 50"),
            (".TEMP -40", ".TEMP -40"),
            (".temp 4k7", ".temp 4.7k"),
            (".temp {T}", ".temp {T}"),
            (".temp {T + 4k7}", ".temp {T + 4.7k}"),
        ] {
            assert_eq!(written(given), [want]);
        }
        for line in [
            ".temp",
            ".temp 0 25 85",
            ".temp 0,85",
            ".temp hot",
            ".temp {T} 85",
            ".temp {T} {U}",
            ".temp {T",
        ] {
            let want = format!("* not supported by lohuwika: {line}");
            assert_eq!(written(line), [want]);
        }
    }

    /// LoHuWiKa#326: `run` has `.noise`, and the other analysis without `.meas` is `.pz`.
    #[test]
    fn noise_and_pole_zero_forms() {
        for (given, want) in [
            (".noise V(out) V1 dec 5 1 1k", ".noise V(out) V1 dec 5 1 1k"),
            (
                ".NOISE V(3p3, b) I1 OCT 3 4k7 {F}",
                ".NOISE V(3p3, b) I1 OCT 3 4.7k {F}",
            ),
            (".noise v(a,b) V1 lin 9 1 9", ".noise v(a,b) V1 lin 9 1 9"),
            (".pz in 0 out 0 vol pz", ".pz in 0 out 0 vol pz"),
            (".PZ 3p3 0 4k7 0 CUR POL", ".PZ 3p3 0 4k7 0 CUR POL"),
            (".loop Vp", ".loop Vp"),
            (".stim X1 x steps 0:1 1m:3", ".stim X1 x steps 0:1 1m:3"),
        ] {
            assert_eq!(written(given), [want]);
        }
        for line in [
            ".noise",
            ".noise V(out)",
            ".noise V(out) V1 list 1 2 3",
            ".noise V(out) V1 5 1 1k",
            ".pz in 0 out 0 vol",
            ".pz in 0 out 0 vol all",
            // TC-357-1: a list; one temperature stays now.
            ".temp 0 50",
            ".tf V(out) V1",
        ] {
            assert_eq!(
                written(line),
                [format!("* not supported by lohuwika: {line}")]
            );
        }
        let noise = ".noise V(out) V1 dec 5 1 1k";
        for (sheet, only) in [
            (&[noise, ".op"][..], true),
            (&[noise, ".ac list 1 2"], true),
            (&[".pz in 0 out 0 vol pz"], true),
            (&[".pz in 0 out 0 vol pz", ".tran 1m"], false),
            (&[noise, ".tran 1m"], false),
            (&[noise, ".DC V1 0 1 1"], false),
            (&[noise, ".ac dec 5 1 1k"], false),
            (&[".noise V(out) V1 list 1"], false),
        ] {
            assert_eq!(without_measures(sheet.iter().copied()), only, "{sheet:?}");
        }
    }

    /// LoHuWiKa#369: `run` has `.hb`, `K` and `F` lines; `.dc` has no list.
    #[test]
    fn harmonic_coupling_and_sweep_forms() {
        for (given, want) in [
            (".hb 1k 9", ".hb 1k 9"),
            (".HB 4k7 {N}", ".HB 4.7k {N}"),
            ("K1 L1 L2 0.99", "K1 L1 L2 0.99"),
            ("k_t L1 L2 -.5", "k_t L1 L2 -.5"),
            ("K1 L4k7 L2 {k}", "K1 L4k7 L2 {k}"),
            ("K1 L1 L2 {1 - 1m5}", "K1 L1 L2 {1 - 1.5m}"),
            ("F1 3p3 0 V4k7 4k7", "F1 3p3 0 V4k7 4.7k"),
            ("f1 a 0 V1 {2 * 4k7}", "f1 a 0 V1 {2 * 4.7k}"),
            (".dc V1 0 5 4k7", ".dc V1 0 5 4.7k"),
            (".dc V1 0 5 1 I2 0 1 1", ".dc V1 0 5 1 I2 0 1 1"),
        ] {
            assert_eq!(written(given), [want]);
        }
        for line in [
            ".hb",
            ".hb 1k",
            "K1 L1 L2 1",
            "K1 L1 L2 -1",
            "K1 L1 L2 1.5",
            "K1 L1 L2",
            "K1 L1 L2 L3 0.9",
            "K1 L1 L2 tight",
            "F1 a 0 V1",
            "F1 a 0 POLY(1) V1 0 1",
            "F1 a 0 value = 5",
            ".dc V1 list 1 2 3",
            ".dc V1 0 5 1 I2 LIST 1 2",
            ".dc V1 dec 1 10 5",
        ] {
            let want = format!("* not supported by lohuwika: {line}");
            assert_eq!(written(line), [want]);
        }
        let hb = ".hb 1k 9";
        assert!(without_measures([hb].into_iter()));
        assert!(without_measures([hb, ".dc V1 list 1 2"].into_iter()));
        assert!(!without_measures([hb, ".tran 1m"].into_iter()));
        assert!(!without_measures([".hb"].into_iter()));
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
