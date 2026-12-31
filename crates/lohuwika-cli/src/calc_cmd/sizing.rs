// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Calculators for wires, shunts, the ripple of a buck converter and decoupling (LoHuWiKa#111).

use std::f64::consts::PI;

use super::{neighbours, num, si_number, word, Bad, Opts, Row, Unit, ROUNDING};

/// Standard cross-sections, mm2: IEC 60228 from 0.5, below that the usual sizes of thin wires.
const CROSS_SECTIONS: [f64; 21] = [
    0.14, 0.25, 0.34, 0.5, 0.75, 1.0, 1.5, 2.5, 4.0, 6.0, 10.0, 16.0, 25.0, 35.0, 50.0, 70.0, 95.0,
    120.0, 150.0, 185.0, 240.0,
];
/// Voltage drop without `--max-drop`, percent of `--voltage`.
const MAX_DROP_PERCENT: f64 = 3.0;
/// Range of `--temp`, degrees Celsius: the linear law of the resistance holds.
const TEMP_C: std::ops::RangeInclusive<f64> = -50.0..=200.0;
/// Thickest and thinnest AWG size: 4/0 is -3.
const AWG: std::ops::RangeInclusive<i32> = -3..=40;
/// Power rating of a shunt over its power.
const POWER_MARGIN: f64 = 2.0;

/// Conductor: name, resistivity at 20 degrees Celsius in Ohm mm2/m, temperature coefficient 1/K.
struct Metal(&'static str, f64, f64);

const CU: Metal = Metal("cu", 0.017_241, 0.003_93);
const AL: Metal = Metal("al", 0.028_26, 0.004_03);

/// Diameter of an AWG size in mm (ASTM B258).
fn awg_mm(n: f64) -> f64 {
    0.127 * lohuwika_math::powf(92.0, (36.0 - n) / 39.0)
}

fn circle_mm2(d: f64) -> f64 {
    PI / 4.0 * d * d
}

/// `4/0` to `1/0`, `1` to `40`.
fn awg_name(n: i32) -> String {
    if n > 0 {
        n.to_string()
    } else {
        format!("{}/0", 1 - n)
    }
}

/// Number of an AWG size, `None` for anything outside 4/0 to 40.
fn awg_number(text: &str) -> Option<i32> {
    AWG.into_iter()
        .find(|&n| awg_name(n) == text || (n == 0 && text == "0"))
}

/// Limit of the voltage drop in V. Without `--max-drop`: 3 % of the voltage.
fn max_drop(o: &Opts, voltage: Option<f64>) -> Result<f64, Bad> {
    let Some(text) = o.text("--max-drop") else {
        return voltage
            .map(|v| v * MAX_DROP_PERCENT / 100.0)
            .ok_or_else(|| o.needs("--max-drop or --voltage"));
    };
    let Some(percent) = text.strip_suffix('%') else {
        return o.needed("--max-drop");
    };
    let percent = Opts::positive("--max-drop", text, si_number(percent))?;
    voltage
        .map(|v| v * percent / 100.0)
        .ok_or_else(|| Bad("E1391", "--max-drop in % needs --voltage".to_owned()))
}

pub(super) fn wire(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (current, length) = (o.needed("--current")?, o.needed("--length")?);
    let voltage = o.number("--voltage")?;
    let limit = max_drop(o, voltage)?;
    let Metal(name, rho_20, alpha) = match o.text("--material") {
        None | Some("cu") => CU,
        Some("al") => AL,
        Some(_) => return Err(Bad::plain("--material needs cu or al".to_owned())),
    };
    let temp = match o.text("--temp") {
        None => 20.0,
        Some(t) => si_number(t)
            .filter(|t| TEMP_C.contains(t))
            .ok_or_else(|| Bad::plain("--temp needs a value from -50 to 200".to_owned()))?,
    };
    let path = if o.flags.contains(&"--round-trip") {
        2.0 * length
    } else {
        length
    };
    let rho = rho_20 * (1.0 + alpha * (temp - 20.0));
    let drop = |area: f64| current * rho * path / area;
    let meets = |area: &f64| drop(*area) <= limit * (1.0 + ROUNDING);
    let Some(area) = CROSS_SECTIONS.into_iter().find(meets) else {
        // Four digits: 3 % of 10 V is not 0.30000000000000004 V.
        let shown: f64 = format!("{limit:.3e}").parse().unwrap_or(limit);
        return Err(Bad(
            super::E_NO_WIRE,
            format!("no standard cross-section up to 240 mm² meets the drop of {shown} V"),
        ));
    };
    let mut rows = vec![
        num("current_a", "current", current, Unit::Si("A")),
        num("length_m", "conductor length", path, Unit::Plain("m")),
        num("max_drop_v", "allowed drop", limit, Unit::Si("V")),
        word("material", name),
        num("temp_c", "temperature", temp, Unit::Plain("C")),
        num(
            "alpha_per_k",
            "temperature coeff.",
            alpha,
            Unit::Plain("1/K"),
        ),
        num("area_mm2", "cross-section", area, Unit::Plain("mm2")),
        num("drop_v", "voltage drop", drop(area), Unit::Si("V")),
    ];
    if let Some(v) = voltage {
        let percent = drop(area) / v * 100.0;
        rows.push(num(
            "drop_percent",
            "drop of voltage",
            percent,
            Unit::Plain("%"),
        ));
    }
    rows.push(num(
        "p_w",
        "power loss",
        drop(area) * current,
        Unit::Si("W"),
    ));
    let thinnest = AWG
        .rev()
        .map(|n| (n, circle_mm2(awg_mm(f64::from(n)))))
        .find(|(_, area)| meets(area));
    rows.push(word(
        "awg",
        thinnest.map_or("none".to_owned(), |t| awg_name(t.0)),
    ));
    if let Some((_, area)) = thinnest {
        rows.extend([
            num(
                "awg_area_mm2",
                "AWG cross-section",
                area,
                Unit::Plain("mm2"),
            ),
            num("awg_drop_v", "AWG voltage drop", drop(area), Unit::Si("V")),
            num(
                "awg_p_w",
                "AWG power loss",
                drop(area) * current,
                Unit::Si("W"),
            ),
        ]);
    }
    // A short wire can meet the drop and still get too hot.
    rows.push(word("checked", "voltage drop only, not heating"));
    Ok(rows)
}

pub(super) fn awg(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (name, d) = match (o.text("--awg"), o.number("--mm2")?) {
        (Some(_), Some(_)) => {
            return Err(Bad::plain(
                "calc awg takes only one of --awg, --mm2".to_owned(),
            ))
        }
        (None, None) => return Err(o.needs("--awg or --mm2")),
        (Some(text), None) => {
            let n = awg_number(text).ok_or_else(|| {
                Bad::plain(format!("--awg needs a size from 4/0 to 40, got '{text}'"))
            })?;
            (awg_name(n), awg_mm(f64::from(n)))
        }
        (None, Some(area)) => {
            let d = 2.0 * (area / PI).sqrt();
            // Nearest on the logarithmic scale of the sizes, so half a size away at most.
            let near = AWG.into_iter().find(|&n| {
                let n = f64::from(n);
                awg_mm(n + 0.5) <= d && d < awg_mm(n - 0.5)
            });
            (near.map_or("none".to_owned(), awg_name), d)
        }
    };
    let area = o.number("--mm2")?.unwrap_or(circle_mm2(d));
    Ok(vec![
        word("awg", name),
        num("diameter_mm", "diameter", d, Unit::Plain("mm")),
        num("area_mm2", "cross-section", area, Unit::Plain("mm2")),
        num(
            "r_ohm_per_m",
            "copper at 20 C",
            CU.1 / area,
            Unit::Si("Ohm/m"),
        ),
    ])
}

pub(super) fn shunt(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (current, range) = (o.needed("--current")?, o.needed("--range")?);
    let margin = o.number("--power-margin")?.unwrap_or(POWER_MARGIN);
    if margin < 1.0 {
        return Err(Bad::plain("--power-margin must be at least 1".to_owned()));
    }
    let (name, series) = o.series()?;
    let exact = range / current;
    // The value below: the voltage stays inside the range.
    let (r, _) = neighbours(&series, exact);
    let p = range * current;
    Ok(vec![
        num("current_a", "full current", current, Unit::Si("A")),
        num("range_v", "full-scale voltage", range, Unit::Si("V")),
        num("r_exact_ohm", "exact shunt", exact, Unit::Si("Ohm")),
        num("p_w", "power", p, Unit::Si("W")),
        num("rating_w", "power rating", p * margin, Unit::Si("W")),
        word("series", name),
        num("r_ohm", "series value", r, Unit::Si("Ohm")),
        num("v_v", "voltage on it", r * current, Unit::Si("V")),
    ])
}

pub(super) fn ripple(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (vin, vout, f) = (o.needed("--vin")?, o.needed("--vout")?, o.needed("--f")?);
    if vout >= vin {
        return Err(Bad("E1392", "buck needs --vout below --vin".to_owned()));
    }
    let duty = vout / vin;
    // Volt-seconds of one period on the inductor: ripple times inductance.
    let flux = (vin - vout) * duty / f;
    let (l, ripple) = match (o.number("--l")?, o.number("--ripple")?) {
        (Some(_), Some(_)) => {
            return Err(Bad::plain(
                "calc ripple takes only one of --l, --ripple".to_owned(),
            ))
        }
        (None, None) => return Err(o.needs("--l or --ripple")),
        (Some(l), None) => (l, flux / l),
        (None, Some(i)) => (flux / i, i),
    };
    Ok(vec![
        num("vin_v", "input voltage", vin, Unit::Si("V")),
        num("vout_v", "output voltage", vout, Unit::Si("V")),
        num("f_hz", "switching frequency", f, Unit::Si("Hz")),
        num("duty", "duty cycle", duty, Unit::Plain("")),
        num("l_h", "inductance", l, Unit::Si("H")),
        num("ripple_a", "ripple peak-to-peak", ripple, Unit::Si("A")),
    ])
}

pub(super) fn decap(o: &Opts) -> Result<Vec<Row>, Bad> {
    let (step, dv, t) = (o.needed("--i-step")?, o.needed("--dv")?, o.needed("--t")?);
    let c = step * t / dv;
    let mut rows = vec![
        num("i_step_a", "current step", step, Unit::Si("A")),
        num("dv_v", "allowed dip", dv, Unit::Si("V")),
        num("t_s", "time", t, Unit::Si("s")),
        num("c_f", "capacitance", c, Unit::Si("F")),
    ];
    match (o.number("--f-max")?, o.number("--esl")?) {
        (None, None) => {}
        (Some(_), None) => return Err(o.needs("--esl with --f-max")),
        (None, Some(_)) => return Err(o.needs("--f-max with --esl")),
        (Some(f_max), Some(esl)) => {
            let f = 1.0 / (2.0 * PI * (esl * c).sqrt());
            let side = if f < f_max { "below" } else { "at least" };
            rows.extend([
                num("f_max_hz", "highest frequency", f_max, Unit::Si("Hz")),
                num("f_res_hz", "self-resonance", f, Unit::Si("Hz")),
                word("resonance", format!("{side} f-max")),
            ]);
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts<'a>(values: &[(&'a str, &'a str)]) -> Opts<'a> {
        Opts {
            tool: "wire",
            values: values.to_vec(),
            flags: Vec::new(),
        }
    }

    fn refusal<T>(r: Result<T, Bad>) -> (&'static str, String) {
        match r {
            Ok(_) => panic!("accepted"),
            Err(Bad(code, text)) => (code, text),
        }
    }

    #[test]
    fn awg_sizes_end_at_4_0_and_40() {
        for (text, want) in [
            ("4/0", Some(-3)),
            ("1/0", Some(0)),
            ("0", Some(0)),
            ("1", Some(1)),
            ("40", Some(40)),
            ("41", None),
            ("5/0", None),
            ("-3", None),
            ("04", None),
        ] {
            assert_eq!(awg_number(text), want, "{text}");
        }
    }

    #[test]
    fn a_percent_drop_is_a_share_of_the_voltage() {
        let o = opts(&[("--max-drop", "5%")]);
        // 5 % of 12 V.
        assert_eq!(max_drop(&o, Some(12.0)).ok(), Some(0.6));
    }

    #[test]
    fn a_percent_drop_that_cannot_be_read_or_is_zero_is_refused() {
        for (text, want) in [
            ("x%", ("", "--max-drop: cannot read value 'x%'")),
            ("0%", ("E1080", "--max-drop must be > 0")),
        ] {
            let o = opts(&[("--max-drop", text)]);
            let got = refusal(max_drop(&o, Some(12.0)));
            assert_eq!(got, (want.0, want.1.to_owned()), "{text}");
        }
    }

    #[test]
    fn the_temperature_range_includes_minus_50_and_200() {
        let with = |t| {
            wire(&opts(&[
                ("--current", "1"),
                ("--length", "1"),
                ("--max-drop", "1"),
                ("--temp", t),
            ]))
        };
        assert!(with("-50").is_ok());
        assert!(with("200").is_ok());
        for t in ["-50.1", "200.1"] {
            let want = "--temp needs a value from -50 to 200".to_owned();
            assert_eq!(refusal(with(t)), ("", want), "{t}");
        }
    }

    #[test]
    fn a_power_margin_of_one_is_the_lowest() {
        let with = |m| {
            shunt(&opts(&[
                ("--current", "2"),
                ("--range", "0.1"),
                ("--power-margin", m),
            ]))
        };
        let rows = with("1").ok().expect("accepted");
        let rating = rows.iter().find(|r| r.key == "rating_w").expect("rating");
        // 2 A times 0.1 V, times 1.
        assert!(matches!(rating.value, super::super::Cell::Num(v, _) if v == 0.2));
        let want = "--power-margin must be at least 1".to_owned();
        assert_eq!(refusal(with("0.999")), ("", want));
    }
}
