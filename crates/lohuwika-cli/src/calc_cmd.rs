// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `lohuwika calc <tool>` (LoHuWiKa#069, #111): small design calculators without a netlist. Formulas,
//! output and error codes: `docs/api/calc.md`.

use std::borrow::Cow;
use std::f64::consts::PI;
use std::io::Write;

use lohuwika_layout::dc::via_resistance;
use lohuwika_layout::ipc2221::{area_mm2, current_a, K_INNER, K_OUTER};
use serde_json::{Map, Value};

use crate::report::usage_code;
use crate::{usage_error, EXIT_INPUT, EXIT_OK};

mod sizing;

/// Default temperature rise, K.
const DELTA_T: f64 = 10.0;
/// Default copper thickness of a trace, um.
const COPPER_UM: f64 = 35.0;
/// Default plating of a via barrel, um (as `layout dc`).
const PLATING_UM: f64 = 25.0;
/// Default length of a via, mm.
const VIA_MM: f64 = 1.6;
/// Temperature of the via resistance, degrees Celsius.
const VIA_C: f64 = 20.0;
/// A value this close (relative) to a series value is that value: `3 / 0.01` is 300 Ohm.
const ROUNDING: f64 = 1e-9;

/// No standard wire is thick enough: the input is valid, so exit 1 and no hint on the usage.
const E_NO_WIRE: &str = "E1390";

/// Error: code (empty: none) and text.
struct Bad(&'static str, String);

impl Bad {
    fn plain(text: String) -> Self {
        Self("", text)
    }
}

/// One tool: name, options with a value, options without, function.
struct Tool {
    name: &'static str,
    values: &'static [&'static str],
    flags: &'static [&'static str],
    run: fn(&Opts) -> Result<Vec<Row>, Bad>,
}

const TOOLS: [Tool; 10] = [
    Tool {
        name: "trace-width",
        values: &["--current", "--delta-t", "--copper-um"],
        flags: &["--inner"],
        run: trace_width,
    },
    Tool {
        name: "divider",
        values: &["--vin", "--vout", "--series"],
        flags: &[],
        run: divider,
    },
    Tool {
        name: "rc",
        values: &["--r", "--c", "--f"],
        flags: &[],
        run: rc,
    },
    Tool {
        name: "led",
        values: &["--vs", "--vf", "--i", "--series"],
        flags: &[],
        run: led,
    },
    Tool {
        name: "via",
        values: &["--drill", "--plating-um", "--length-mm"],
        flags: &[],
        run: via,
    },
    Tool {
        name: "wire",
        values: &[
            "--current",
            "--length",
            "--max-drop",
            "--voltage",
            "--material",
            "--temp",
        ],
        flags: &["--round-trip"],
        run: sizing::wire,
    },
    Tool {
        name: "awg",
        values: &["--awg", "--mm2"],
        flags: &[],
        run: sizing::awg,
    },
    Tool {
        name: "shunt",
        values: &["--current", "--range", "--power-margin", "--series"],
        flags: &[],
        run: sizing::shunt,
    },
    Tool {
        name: "ripple",
        values: &["--vin", "--vout", "--f", "--l", "--ripple"],
        flags: &[],
        run: sizing::ripple,
    },
    Tool {
        name: "decap",
        values: &["--i-step", "--dv", "--t", "--f-max", "--esl"],
        flags: &[],
        run: sizing::decap,
    },
];

/// How a number is printed: SI prefix before the unit, or the unit as it is.
#[derive(Clone, Copy)]
enum Unit {
    Si(&'static str),
    Plain(&'static str),
}

/// One line of the result: JSON key, label, value.
struct Row {
    key: &'static str,
    label: &'static str,
    value: Cell,
}

enum Cell {
    Num(f64, Unit),
    Text(Cow<'static, str>),
}

fn num(key: &'static str, label: &'static str, v: f64, unit: Unit) -> Row {
    Row {
        key,
        label,
        value: Cell::Num(v, unit),
    }
}

fn word(key: &'static str, text: impl Into<Cow<'static, str>>) -> Row {
    Row {
        key,
        label: key,
        value: Cell::Text(text.into()),
    }
}

/// Options of one call; the last one of a name counts.
struct Opts<'a> {
    tool: &'static str,
    values: Vec<(&'a str, &'a str)>,
    flags: Vec<&'a str>,
}

impl Opts<'_> {
    fn text(&self, name: &str) -> Option<&str> {
        self.values
            .iter()
            .rev()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| *v)
    }

    /// Positive number of `name`, `None` when the option is not given.
    fn number(&self, name: &str) -> Result<Option<f64>, Bad> {
        let Some(text) = self.text(name) else {
            return Ok(None);
        };
        Self::positive(name, text, si_number(text)).map(Some)
    }

    /// `v` read from `text` when it is a number above 0.
    fn positive(name: &str, text: &str, v: Option<f64>) -> Result<f64, Bad> {
        match v {
            None => Err(Bad::plain(format!("{name}: cannot read value '{text}'"))),
            Some(v) if v > 0.0 => Ok(v),
            Some(_) => Err(Bad("E1080", format!("{name} must be > 0"))),
        }
    }

    fn needed(&self, name: &str) -> Result<f64, Bad> {
        self.number(name)?.ok_or_else(|| self.needs(name))
    }

    fn needs(&self, what: &str) -> Bad {
        Bad::plain(format!("calc {} needs {what}", self.tool))
    }

    /// Series of `--series` (default E24) as hundredths of one decade.
    fn series(&self) -> Result<(&'static str, Vec<u32>), Bad> {
        const E12: [u32; 12] = [100, 120, 150, 180, 220, 270, 330, 390, 470, 560, 680, 820];
        const E24: [u32; 24] = [
            100, 110, 120, 130, 150, 160, 180, 200, 220, 240, 270, 300, 330, 360, 390, 430, 470,
            510, 560, 620, 680, 750, 820, 910,
        ];
        match self.text("--series") {
            Some("E12") => Ok(("E12", E12.to_vec())),
            None | Some("E24") => Ok(("E24", E24.to_vec())),
            Some("E96") => Ok(("E96", e96())),
            Some(_) => Err(Bad::plain("--series needs E12, E24 or E96".to_owned())),
        }
    }
}

/// E96 of IEC 60063: `10^(n/96)` rounded to three digits.
fn e96() -> Vec<u32> {
    (0..96)
        .map(|n| lohuwika_math::powf(10.0, 2.0 + f64::from(n) / 96.0).round() as u32)
        .collect()
}

/// Number with an SI suffix: `4700`, `4.7k`, `4k7`, `4R7`, `100n`, `1e-6`. `M` is mega, `m`
/// milli. `None` for anything else.
fn si_number(text: &str) -> Option<f64> {
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let v: f64 = if let Some((at, exp)) = text.char_indices().find_map(|(k, c)| {
        let exp = match c {
            'p' => -12,
            'n' => -9,
            'u' | 'µ' => -6,
            'm' => -3,
            'R' => 0,
            'k' | 'K' => 3,
            'M' => 6,
            'G' => 9,
            _ => return None,
        };
        Some((k, exp))
    }) {
        let (head, tail) = (&text[..at], &text[at..]);
        let tail = &tail[tail.chars().next()?.len_utf8()..];
        let body = head.strip_prefix('-').unwrap_or(head);
        // `4.7k` or `4k7`, not both.
        let whole = digits(body);
        let decimal = body
            .split_once('.')
            .is_some_and(|(a, b)| digits(a) && digits(b));
        match (whole, decimal, tail) {
            (true, _, "") | (_, true, "") => format!("{head}e{exp}").parse().ok()?,
            (true, _, t) if digits(t) => format!("{head}.{t}e{exp}").parse().ok()?,
            _ => return None,
        }
    } else {
        let numeric = |b: u8| b.is_ascii_digit() || b"+-.eE".contains(&b);
        if !text.bytes().all(numeric) {
            return None;
        }
        text.parse().ok()?
    };
    v.is_finite().then_some(v)
}

/// `n` hundredths times `10^exp`, correctly rounded.
fn series_value(n: u32, exp: i32) -> f64 {
    let e = exp - 2;
    let p = lohuwika_math::powi(10.0, e.abs());
    if e >= 0 {
        f64::from(n) * p
    } else {
        f64::from(n) / p
    }
}

/// Decimal exponent of a number printed with `{:e}`.
fn exponent(sci: &str) -> i32 {
    sci.split_once('e')
        .and_then(|(_, e)| e.parse().ok())
        .unwrap_or(0)
}

/// Series values next to `x` > 0: largest at most `x`, smallest at least `x`.
fn neighbours(series: &[u32], x: f64) -> (f64, f64) {
    let exp = exponent(&format!("{x:e}"));
    let mut below = series_value(100, exp);
    for v in series[1..]
        .iter()
        .chain(&[1000])
        .map(|&n| series_value(n, exp))
    {
        if v > x * (1.0 + ROUNDING) {
            let hit = below >= x * (1.0 - ROUNDING);
            return (below, if hit { below } else { v });
        }
        below = v;
    }
    (below, below)
}

fn trace_width(o: &Opts) -> Result<Vec<Row>, Bad> {
    let current = o.needed("--current")?;
    let delta_t = o.number("--delta-t")?.unwrap_or(DELTA_T);
    let copper = o.number("--copper-um")?.unwrap_or(COPPER_UM);
    let (k, layer) = if o.flags.contains(&"--inner") {
        (K_INNER, "inner")
    } else {
        (K_OUTER, "outer")
    };
    let area = area_mm2(k, delta_t, current);
    Ok(vec![
        num("current_a", "current", current, Unit::Si("A")),
        num("delta_t_k", "temperature rise", delta_t, Unit::Plain("K")),
        num("copper_um", "copper thickness", copper, Unit::Plain("um")),
        word("layer", layer),
        num("area_mm2", "copper area", area, Unit::Plain("mm2")),
        num(
            "width_mm",
            "width",
            area / (copper * 1e-3),
            Unit::Plain("mm"),
        ),
    ])
}

fn divider(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (vin, vout) = (o.needed("--vin")?, o.needed("--vout")?);
    if vout >= vin {
        return Err(Bad("E1081", "--vout must be below --vin".to_owned()));
    }
    let (name, series) = o.series()?;
    // R1 / R2. The larger resistor takes every value of the decade from 10 kOhm.
    let ratio = vin / vout - 1.0;
    let mut best: Option<(f64, f64, f64, f64)> = None;
    for &n in &series {
        let large = series_value(n, 4);
        let small = if ratio >= 1.0 {
            large / ratio
        } else {
            large * ratio
        };
        let (a, b) = neighbours(&series, small);
        for s in [a, b] {
            let (r1, r2) = if ratio >= 1.0 { (large, s) } else { (s, large) };
            let v = vin * r2 / (r1 + r2);
            let e = (v / vout - 1.0) * 100.0;
            if best.map_or(true, |b| e.abs() < b.3.abs()) {
                best = Some((r1, r2, v, e));
            }
        }
    }
    let (r1, r2, v, e) = best.unwrap_or_default();
    Ok(vec![
        num("vin_v", "input voltage", vin, Unit::Si("V")),
        num("vout_target_v", "wanted output", vout, Unit::Si("V")),
        word("series", name),
        num("r1_ohm", "R1 (input to output)", r1, Unit::Si("Ohm")),
        num("r2_ohm", "R2 (output to ground)", r2, Unit::Si("Ohm")),
        num("vout_v", "output voltage", v, Unit::Si("V")),
        num("error_percent", "error", e, Unit::Plain("%")),
    ])
}

/// `1 / (2 pi a b)`: the third of R, C and f from the other two.
fn rc_third(a: f64, b: f64) -> f64 {
    1.0 / (2.0 * PI * a * b)
}

fn rc(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (r, c, f) = (o.number("--r")?, o.number("--c")?, o.number("--f")?);
    let (r, c) = match (r, c, f) {
        (Some(_), Some(_), Some(_)) => {
            return Err(Bad::plain(
                "calc rc takes only two of --r, --c, --f".to_owned(),
            ))
        }
        (Some(r), Some(c), None) => (r, c),
        (Some(r), None, Some(f)) => (r, rc_third(f, r)),
        (None, Some(c), Some(f)) => (rc_third(f, c), c),
        (Some(_), None, None) => return Err(o.needs("--c or --f")),
        (None, Some(_), None) => return Err(o.needs("--r or --f")),
        (None, None, Some(_)) => return Err(o.needs("--r or --c")),
        (None, None, None) => return Err(o.needs("two of --r, --c, --f")),
    };
    Ok(vec![
        num("r_ohm", "R", r, Unit::Si("Ohm")),
        num("c_f", "C", c, Unit::Si("F")),
        num("tau_s", "time constant", r * c, Unit::Si("s")),
        num(
            "f_hz",
            "-3 dB frequency",
            f.unwrap_or(rc_third(r, c)),
            Unit::Si("Hz"),
        ),
    ])
}

fn led(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (vs, vf, i) = (o.needed("--vs")?, o.needed("--vf")?, o.needed("--i")?);
    if vs <= vf {
        return Err(Bad("E1082", "--vs must be above --vf".to_owned()));
    }
    let (name, series) = o.series()?;
    let exact = (vs - vf) / i;
    let (_, r) = neighbours(&series, exact);
    let real = (vs - vf) / r;
    Ok(vec![
        num("vs_v", "supply voltage", vs, Unit::Si("V")),
        num("vf_v", "LED voltage", vf, Unit::Si("V")),
        num("i_target_a", "wanted current", i, Unit::Si("A")),
        num("r_exact_ohm", "exact resistor", exact, Unit::Si("Ohm")),
        word("series", name),
        num("r_ohm", "resistor", r, Unit::Si("Ohm")),
        num("i_a", "current", real, Unit::Si("A")),
        num(
            "p_w",
            "power in the resistor",
            real * real * r,
            Unit::Si("W"),
        ),
    ])
}

fn via(o: &Opts) -> Result<Vec<Row>, Bad> {
    let drill = o.needed("--drill")?;
    let plating = o.number("--plating-um")?.unwrap_or(PLATING_UM);
    let length = o.number("--length-mm")?.unwrap_or(VIA_MM);
    let outer = drill / 2.0;
    let inner = (outer - plating * 1e-3).max(0.0);
    let area = PI * (outer * outer - inner * inner);
    Ok(vec![
        num("drill_mm", "drill", drill, Unit::Plain("mm")),
        num("plating_um", "plating", plating, Unit::Plain("um")),
        num("length_mm", "length", length, Unit::Plain("mm")),
        num("area_mm2", "copper area", area, Unit::Plain("mm2")),
        num(
            "r_ohm",
            "resistance at 20 C",
            via_resistance(drill, plating, length, VIA_C),
            Unit::Si("Ohm"),
        ),
        num("delta_t_k", "temperature rise", DELTA_T, Unit::Plain("K")),
        num(
            "current_a",
            "current",
            current_a(K_INNER, DELTA_T, area),
            Unit::Si("A"),
        ),
    ])
}

/// `v` with four significant digits.
fn digits4(v: f64) -> String {
    if v == 0.0 {
        return "0".to_owned();
    }
    // Decimal exponent after rounding to four digits.
    let sci = format!("{v:.3e}");
    let exp = exponent(&sci);
    if (-4..4).contains(&exp) {
        format!("{v:.*}", usize::try_from(3 - exp).unwrap_or(0))
    } else {
        sci
    }
}

/// `v` with four significant digits and an SI prefix from pico to giga.
fn si_text(v: f64, unit: &str) -> String {
    const PREFIX: [&str; 8] = ["p", "n", "u", "m", "", "k", "M", "G"];
    let exp = exponent(&format!("{v:.3e}"));
    let k = (exp.div_euclid(3) + 4).clamp(0, 7);
    let scale = lohuwika_math::powi(10.0, 3 * (k - 4).abs());
    let v = if k >= 4 { v / scale } else { v * scale };
    format!(
        "{} {}{unit}",
        digits4(v),
        PREFIX[usize::try_from(k).unwrap_or(4)]
    )
}

fn text(tool: &str, rows: &[Row]) -> String {
    let mut out = format!("calc {tool}\n");
    for r in rows {
        let v = match &r.value {
            Cell::Num(v, Unit::Si(u)) => si_text(*v, u),
            Cell::Num(v, Unit::Plain("")) => digits4(*v),
            Cell::Num(v, Unit::Plain(u)) => format!("{} {u}", digits4(*v)),
            Cell::Text(t) => t.to_string(),
        };
        out.push_str(&format!("  {:<22} {v}\n", r.label));
    }
    out
}

fn json(tool: &str, rows: &[Row]) -> String {
    let mut m = Map::new();
    m.insert("tool".to_owned(), Value::from(tool));
    for r in rows {
        let v = match &r.value {
            Cell::Num(v, _) => Value::from(*v),
            Cell::Text(t) => Value::from(&**t),
        };
        m.insert(r.key.to_owned(), v);
    }
    format!("{}\n", Value::Object(m))
}

/// Parse the options of `tool` and calculate.
fn calculate(tool: &Tool, args: &[String]) -> Result<(Vec<Row>, bool), Bad> {
    let mut o = Opts {
        tool: tool.name,
        values: Vec::new(),
        flags: Vec::new(),
    };
    let mut as_json = false;
    let mut it = args.iter().map(String::as_str);
    while let Some(a) = it.next() {
        if a == "--json" {
            as_json = true;
        } else if tool.flags.contains(&a) {
            o.flags.push(a);
        } else if tool.values.contains(&a) {
            let v = it
                .next()
                .ok_or_else(|| Bad::plain(format!("option {a} needs a value")))?;
            o.values.push((a, v));
        } else {
            return Err(Bad::plain(format!(
                "unknown option '{a}' for calc {}",
                tool.name
            )));
        }
    }
    let rows = (tool.run)(&o)?;
    let finite = |r: &Row| match r.value {
        Cell::Num(v, _) => v.is_finite(),
        Cell::Text(_) => true,
    };
    if !rows.iter().all(finite) {
        return Err(Bad::plain(format!(
            "calc {}: result out of range",
            tool.name
        )));
    }
    Ok((rows, as_json))
}

/// `lohuwika calc <tool> ...`.
pub(crate) fn calc_command(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> i32 {
    let names: Vec<&str> = TOOLS.iter().map(|t| t.name).collect();
    let Some((name, rest)) = args.split_first() else {
        return usage_error(err, &format!("calc needs a tool: {}", names.join(", ")));
    };
    let Some(tool) = TOOLS.iter().find(|t| t.name == name) else {
        return usage_error(
            err,
            &format!("unknown calc tool '{name}' (tools: {})", names.join(", ")),
        );
    };
    match calculate(tool, rest) {
        Ok((rows, as_json)) => {
            let s = if as_json {
                json(tool.name, &rows)
            } else {
                text(tool.name, &rows)
            };
            let _ = out.write_all(s.as_bytes());
            EXIT_OK
        }
        Err(Bad("", msg)) => usage_error(err, &msg),
        Err(Bad(E_NO_WIRE, msg)) => {
            let _ = writeln!(err, "lohuwika: error {E_NO_WIRE}: {msg}");
            EXIT_INPUT
        }
        Err(Bad(code, msg)) => usage_code(err, code, &msg),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const E12: [u32; 12] = [100, 120, 150, 180, 220, 270, 330, 390, 470, 560, 680, 820];

    #[test]
    fn a_value_between_two_series_values_gets_both() {
        for (x, want) in [
            (1000.0, (1000.0, 1000.0)),
            // Above the last value of a decade: the first of the next one.
            (950.0, (820.0, 1000.0)),
            // Inside the round-off limit of 1e-9: still the series value.
            (1000.0 * (1.0 + 1e-12), (1000.0, 1000.0)),
            (1000.0 * (1.0 - 1e-12), (1000.0, 1000.0)),
            // Outside of it: two different values.
            (1000.0 * (1.0 + 1e-6), (1000.0, 1200.0)),
            (1000.0 * (1.0 - 1e-6), (820.0, 1000.0)),
        ] {
            assert_eq!(neighbours(&E12, x), want, "{x}");
        }
    }

    #[test]
    fn series_values_below_one_are_correctly_rounded() {
        assert_eq!(series_value(470, -3), 0.0047);
        // 200 / 1e11; 200 * (1 / 1e11) is one bit off.
        assert_eq!(series_value(200, -9), 2e-9);
        assert_eq!(series_value(470, 4), 47_000.0);
    }

    #[test]
    fn e96_has_the_values_of_iec_60063() {
        let s = e96();
        assert_eq!(s.len(), 96);
        assert_eq!(s[..5], [100, 102, 105, 107, 110]);
        assert_eq!((s[48], s[94], s[95]), (316, 953, 976));
        assert!(s.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn four_digits_switch_to_exponent_form_outside_1e_4_to_1e6() {
        for (v, want) in [
            (0.0, "0"),
            (1e-4, "0.0001000"),
            (0.000_099_99, "9.999e-5"),
            (999.96, "1000"),
            // Rounds to 1.000e6: outside.
            (999_999.0, "1.000e6"),
        ] {
            assert_eq!(digits4(v), want, "{v}");
        }
    }

    #[test]
    fn si_prefix_follows_the_rounded_value_and_stops_at_pico_and_giga() {
        for (v, want) in [
            (999.94, "999.9 Ohm"),
            (999.96, "1.000 kOhm"),
            (-0.0027, "-2.700 mOhm"),
            // Exponent -4: the group below, not the one towards zero.
            (2e-4, "200.0 uOhm"),
            (1e-15, "0.001000 pOhm"),
            (5e12, "5000 GOhm"),
        ] {
            assert_eq!(si_text(v, "Ohm"), want, "{v}");
        }
    }

    #[test]
    fn a_negative_value_with_a_suffix_is_read() {
        assert_eq!(si_number("-4k7"), Some(-4700.0));
        assert_eq!(si_number("-2m"), Some(-0.002));
    }

    #[test]
    fn a_sign_in_the_wrong_place_is_not_a_number() {
        for bad in ["", "-k", "--4k", "+4k7", "4k-7", "4.7.1k"] {
            assert_eq!(si_number(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_last_option_of_a_name_counts() {
        let o = Opts {
            tool: "rc",
            values: vec![("--r", "0"), ("--c", "1u"), ("--r", "2k")],
            flags: Vec::new(),
        };
        assert_eq!(o.number("--r").ok(), Some(Some(2000.0)));
        assert_eq!(o.number("--f").ok(), Some(None));
    }

    /// LoHuWiKa#395 C1, C2: four digits, never five or six in front of the point.
    #[test]
    fn t395_every_value_has_four_digits() {
        for (v, want) in [
            (1234.5678, "1235"),
            (9999.4, "9999"),
            (9999.6, "1.000e4"),
            (12345.6, "1.235e4"),
            (999_949.0, "9.999e5"),
            (-12345.6, "-1.235e4"),
            (1.5e6, "1.500e6"),
            (0.000_123_45, "0.0001234"),
            (0.0, "0"),
        ] {
            assert_eq!(digits4(v), want, "{v}");
        }
        // With a prefix nothing changes below 1000 G.
        assert_eq!(si_text(12345.6, "V"), "12.35 kV");
        assert_eq!(si_text(1.23456e13, "Hz"), "1.235e4 GHz");
    }
}
