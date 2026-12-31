// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Netlist export of a [`Circuit`] as JSON (C++ `Circuit::describe_json`).
//!
//! Format: `{"nets":[names], "parts":[{"id","type","nodes":{pin:net},"value","params",
//! "controls","instance","model"}]}`. Primitive ids are the type plus the device index (the
//! index also used by `#I<n>` controls; `#S<n>` is a slot of a state machine). Each instance with
//! ports adds a part of type `X` whose id is the instance name. Ground is reported as `"0"`.

use super::device::{is_ground, Kind, Term};
use super::{Circuit, TIME_CONTROL};

/// Quote and escape a string as a JSON string literal.
fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Number for JSON with round-trip precision (C `%.17g`); non-finite values give `null`.
/// Number as JSON text with round-trip precision (`null` for non-finite values).
pub fn json_number(v: f64) -> String {
    if !v.is_finite() {
        return "null".to_string();
    }
    format_g17(v)
}

/// C `printf("%.<precision>g", v)` for finite `v` (precision 0 counts as 1).
pub(crate) fn format_g(v: f64, precision: usize) -> String {
    let p = precision.max(1);
    if v == 0.0 {
        return if v.is_sign_negative() {
            "-0".into()
        } else {
            "0".into()
        };
    }
    // Exponent after rounding to `p` significant digits.
    let sci = format!("{:.*e}", p - 1, v);
    let (mantissa, exp) = sci.split_once('e').unwrap_or((&sci, "0"));
    let x: i32 = exp.parse().unwrap_or(0);
    if x < -4 || x >= p as i32 {
        let trimmed = strip_zeros(mantissa);
        let sign = if x < 0 { '-' } else { '+' };
        return format!("{trimmed}e{sign}{:02}", x.abs());
    }
    let decimals = (p as i32 - 1 - x).max(0) as usize;
    strip_zeros(&format!("{:.*}", decimals, v))
}

/// C `printf("%.17g", v)` for finite `v`.
pub(crate) fn format_g17(v: f64) -> String {
    format_g(v, 17)
}

/// Remove trailing zeros of the fraction and a dangling decimal point.
fn strip_zeros(s: &str) -> String {
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s.to_string()
    }
}

/// Net name for the export of instance ports: every ground alias is reported as `"0"`.
fn export_net(name: &str) -> String {
    if is_ground(name) {
        "0".to_string()
    } else {
        name.to_string()
    }
}

/// Describe the netlist as JSON (see the module documentation).
pub(crate) fn describe_json(c: &Circuit) -> String {
    let net = |i: usize| json_string(&c.names[i]);
    let mut out = String::from("{\"nets\":[");
    for (i, name) in c.names.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&json_string(name));
    }
    out.push_str("],\"parts\":[");
    let mut first = true;
    for (k, p) in c.devices.iter().enumerate() {
        let kind = p.kind();
        let ty: &str;
        // Pin name and node per terminal; parameters as (name, value) pairs.
        let pins: Vec<(&str, usize)>;
        let mut params: Vec<(&str, f64)> = Vec::new();
        let mut value = f64::NAN;
        let mut wave = "";
        match kind {
            Kind::R | Kind::C | Kind::L => {
                ty = match kind {
                    Kind::R => "R",
                    Kind::C => "C",
                    _ => "L",
                };
                pins = vec![("1", p.a), ("2", p.b)];
                value = p.v;
            }
            Kind::V | Kind::I => {
                ty = if kind == Kind::V { "V" } else { "I" };
                pins = vec![("+", p.a), ("-", p.b)];
                if kind == Kind::I && !p.shaped {
                    value = p.v;
                } else {
                    let w = &p.wave;
                    value = w.at(0.0);
                    wave = if let Some(s) = &w.special {
                        s.name()
                    } else if !w.trace.is_empty() {
                        "pwl"
                    } else if w.sine {
                        "sin"
                    } else if w.pulse {
                        "pulse"
                    } else {
                        "dc"
                    };
                    if w.pulse {
                        params = vec![
                            ("low", w.low),
                            ("high", w.high),
                            ("delay", w.delay),
                            ("rise", w.rise),
                            ("fall", w.fall),
                            ("on", w.on),
                            ("period", w.period),
                        ];
                        if w.cycles > 0 {
                            params.push(("cycles", w.cycles as f64));
                        }
                    } else if w.sine {
                        params = vec![
                            ("offset", w.low),
                            ("amplitude", w.high),
                            ("freq", w.freq),
                            ("delay", w.delay),
                            ("damping", w.damping),
                            ("phase", w.phase),
                        ];
                    } else if !w.trace.is_empty() {
                        params = vec![("points", w.trace.len() as f64)];
                    }
                }
            }
            Kind::D => {
                ty = "D";
                pins = vec![("a", p.a), ("k", p.b)];
                value = p.v;
                params = vec![("is", p.v), ("vt", p.p)];
                if p.r > 0.0 {
                    params.push(("bv", p.t));
                    params.push(("ibv", p.u));
                    params.push(("nbv", p.q));
                }
            }
            Kind::Nmos | Kind::Pmos => {
                ty = if kind == Kind::Nmos { "NMOS" } else { "PMOS" };
                pins = vec![("d", p.a), ("g", p.c), ("s", p.b)];
                value = p.v;
                params = vec![("k", p.v), ("vto", p.p), ("lambda", p.q)];
            }
            Kind::Npn | Kind::Pnp => {
                ty = if kind == Kind::Npn { "NPN" } else { "PNP" };
                pins = vec![("c", p.a), ("b", p.c), ("e", p.b)];
                value = p.p;
                params = vec![("is", p.v), ("bf", p.p), ("br", p.q)];
                if p.s != 0.02585 {
                    params.push(("vt", p.s));
                }
                if p.r != 0.0 {
                    params.push(("vaf", 1.0 / p.r));
                }
                if p.t != 0.0 {
                    params.push(("var", 1.0 / p.t));
                }
            }
            Kind::Sw => {
                ty = "SW";
                pins = vec![("1", p.a), ("2", p.b), ("cp", p.c), ("cn", p.d)];
                params = vec![
                    ("ron", p.v),
                    ("roff", p.p),
                    ("vt", p.q),
                    ("vh", p.r),
                    ("initial", if p.initial { 1.0 } else { 0.0 }),
                ];
            }
            Kind::Drv => {
                ty = "DRV";
                pins = vec![("in", p.a), ("out", p.c), ("vdd", p.d), ("gnd", p.b)];
                params = vec![
                    ("r_high", p.v),
                    ("r_low", p.p),
                    ("threshold", p.q),
                    ("hysteresis", p.r),
                    ("delay_on", p.s),
                    ("delay_off", p.t),
                ];
            }
            Kind::Led => {
                ty = "LED";
                pins = vec![("a", p.a), ("k", p.b)];
                params = vec![
                    ("k", p.led.k),
                    ("u0", p.led.u0),
                    ("s", p.led.s),
                    ("p", p.led.p),
                    ("temp_c", p.led.temp_c),
                    ("tc_v_per_k", p.led.tc_v_per_k),
                ];
            }
            Kind::Charge => {
                ty = "Q";
                pins = vec![("+", p.a), ("-", p.b)];
            }
            Kind::Bi | Kind::Bv => {
                ty = if kind == Kind::Bi { "BI" } else { "BV" };
                pins = vec![("+", p.a), ("-", p.b)];
                if let Some((_, seconds)) = p.delay {
                    params = vec![("delay", seconds)];
                }
            }
        }
        // Junction charges of this device with SPICE parameter names (FC once).
        let mut fc_listed = false;
        for j in c.junctions.iter().filter(|j| j.part == k) {
            match j.role {
                "" => params.extend([
                    ("cjo", j.cj0),
                    ("vj", j.vj),
                    ("m", j.m),
                    ("fc", j.fc),
                    ("tt", j.tt),
                ]),
                "be" => params.extend([("cje", j.cj0), ("vje", j.vj), ("mje", j.m), ("tf", j.tt)]),
                _ => params.extend([("cjc", j.cj0), ("vjc", j.vj), ("mjc", j.m), ("tr", j.tt)]),
            }
            if !j.role.is_empty() && !fc_listed {
                params.push(("fc", j.fc));
            }
            fc_listed = true;
        }
        out.push_str(if first { "{" } else { ",{" });
        first = false;
        out.push_str(&format!(
            "\"id\":{},\"type\":{}",
            json_string(&format!("{ty}{k}")),
            json_string(ty)
        ));
        out.push_str(",\"nodes\":{");
        for (i, (pin, node)) in pins.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!("{}:{}", json_string(pin), net(*node)));
        }
        out.push_str(&format!("}},\"value\":{}", json_number(value)));
        if !wave.is_empty() {
            out.push_str(&format!(",\"wave\":{}", json_string(wave)));
        }
        if !params.is_empty() {
            out.push_str(",\"params\":{");
            for (i, (name, v)) in params.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(&format!("{}:{}", json_string(name), json_number(*v)));
            }
            out.push('}');
        }
        if matches!(kind, Kind::Bi | Kind::Bv) {
            out.push_str(",\"controls\":[");
            for (i, t) in p.terms.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                match *t {
                    Term::Time => out.push_str(&json_string(TIME_CONTROL)),
                    Term::Current(dev) => out.push_str(&json_string(&format!("#I{dev}"))),
                    Term::Node(n) => out.push_str(&net(n)),
                    Term::Slot(k) => {
                        out.push_str(&json_string(&super::machine::slot_control(k)));
                    }
                }
            }
            out.push(']');
        }
        if !p.probe.is_empty() {
            out.push_str(&format!(",\"probe\":{}", json_string(&p.probe)));
        }
        match p.instance {
            Some(index) => {
                let inst = &c.instances[index];
                out.push_str(&format!(
                    ",\"instance\":{},\"model\":{}",
                    json_string(&inst.name),
                    json_string(&inst.model)
                ));
            }
            None => out.push_str(",\"instance\":null,\"model\":null"),
        }
        out.push('}');
    }
    // One part of type "X" per instance with declared ports (subcircuit view of the model).
    for inst in &c.instances {
        if inst.ports.is_empty() {
            continue;
        }
        out.push_str(if first { "{" } else { ",{" });
        first = false;
        out.push_str(&format!(
            "\"id\":{},\"type\":\"X\",\"nodes\":{{",
            json_string(&inst.name)
        ));
        for (i, (pin, net_name)) in inst.ports.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&format!(
                "{}:{}",
                json_string(pin),
                json_string(&export_net(net_name))
            ));
        }
        out.push_str(&format!(
            "}},\"value\":null,\"instance\":{},\"model\":{}}}",
            json_string(&inst.name),
            json_string(&inst.model)
        ));
    }
    out.push_str("]}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_written_as_printf_g_writes_them() {
        // C standard, %g: exponent form below 1e-4 and from 10^precision on.
        for (v, p, want) in [
            (0.0, 6, "0"),
            (-0.0, 6, "-0"),
            (1e-4, 6, "0.0001"),
            (1e-5, 6, "1e-05"),
            (123456.0, 6, "123456"),
            (1234567.0, 6, "1.23457e+06"),
            (9.99995e5, 3, "1e+06"),
            (-2.5, 6, "-2.5"),
            (100.0, 3, "100"),
            (2.0, 0, "2"),
            (1e-100, 2, "1e-100"),
        ] {
            assert_eq!(format_g(v, p), want, "{v:e} with {p}");
        }
    }

    #[test]
    fn a_number_that_is_not_finite_is_null_in_json() {
        for v in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(json_number(v), "null", "{v}");
        }
        // 17 digits keep every bit of a double.
        assert_eq!(json_number(0.1), "0.10000000000000001");
    }

    #[test]
    fn a_json_string_escapes_quotes_backslashes_and_control_characters() {
        assert_eq!(json_string("a\"b\\c"), "\"a\\\"b\\\\c\"");
        assert_eq!(json_string("\n\r\t\u{1}"), "\"\\n\\r\\t\\u0001\"");
        assert_eq!(json_string("µΩ /"), "\"µΩ /\"");
    }
}
