// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Unit conversions, quoted fields and the thermal table; the checks of the ticket are in
//! `tests/measurement.rs`.

use super::*;

fn column(unit: &str, value: f64) -> Column {
    Column {
        name: "x".into(),
        unit: unit.into(),
        values: vec![value],
    }
}

#[test]
fn every_unit_converts_to_its_si_unit() {
    // (unit, value, SI unit, value by the definition of the unit)
    for (unit, v, si, want) in [
        ("mA", 250.0, "A", 0.25),
        ("mW", 1500.0, "W", 1.5),
        ("mN*m", 20.0, "N*m", 0.02),
        ("%", 40.0, "1", 0.4),
        ("us", 3.0, "s", 3e-6),
        ("degC", 25.0, "K", 298.15),
        ("W/m2", 800.0, "W/m2", 800.0),
    ] {
        let c = column(unit, v);
        assert_eq!(c.si_unit(), si, "{unit}");
        // 1e-12 relative: two rounded operations.
        assert!((c.si()[0] - want).abs() <= 1e-12 * want, "{unit}");
    }
}

#[test]
fn a_value_converts_only_between_units_of_one_quantity() {
    let celsius = column("K", 273.15).in_unit("degC").expect("temperature");
    assert!(celsius[0].abs() <= 1e-12);
    let rpm = column("rad/s", std::f64::consts::PI)
        .in_unit("rpm")
        .expect("speed");
    assert!((rpm[0] - 30.0).abs() <= 1e-12);
    assert_eq!(column("V", 1.0).in_unit("A"), None);
    assert_eq!(column("V", 1.0).in_unit("kV"), None);
}

#[test]
fn a_quoted_field_keeps_commas_and_doubled_quotes() {
    assert_eq!(
        fields(" \"a,b\" , \"c\"\"d\" ,,e\"f"),
        ["a,b", "c\"d", "", "e\"f"]
    );
}

#[test]
fn a_header_cell_needs_a_name_and_a_closing_bracket() {
    assert_eq!(header_cell("v_1 [ mV ]"), Some(("v_1", "mV")));
    for cell in ["[V]", "1v[V]", "v[V] x", "v-a[V]", "v V]", "v"] {
        assert_eq!(header_cell(cell), None, "{cell}");
    }
}

#[test]
fn a_thermal_table_gives_its_temperature_columns_until_the_steady_state() {
    let text = "t_s,\"T(U1.3)\",P(U1),T(R1)\n0,25,1,26\n10,35,1,36\ninf,90,1,91\n";
    let m = parse(text, "t.csv").expect("thermal table");
    assert_eq!(m.time, [0.0, 10.0]);
    let got: Vec<(&str, &str, &[f64])> = m
        .columns
        .iter()
        .map(|c| (c.name.as_str(), c.unit.as_str(), c.values.as_slice()))
        .collect();
    assert_eq!(
        got,
        [
            ("T(U1.3)", "degC", &[25.0, 35.0][..]),
            ("T(R1)", "degC", &[26.0, 36.0][..]),
        ]
    );
}

#[test]
fn a_thermal_table_without_temperatures_is_rejected() {
    let e = parse("# c\nt_s,P(U1)\n0,1\n", "t.csv").expect_err("no temperature");
    assert_eq!((e.code, e.line), ("E0273", 2));
    assert_eq!(
        e.message,
        "measurement 't.csv': no column T(<REF>): add the part to [[heat_source]] or its pads to \
         the config"
    );
}

#[test]
fn problems_of_a_thermal_table_keep_the_line_of_the_file() {
    let cases = [
        (
            "t_s,T(R1)\n0,25\n\n# c\n1,26,7\n",
            "E0262",
            "row 4 has 3 fields, header has 2",
        ),
        (
            "t_s,T(R1)\n1,25\n\n# c\n1,26\n",
            "E0260",
            "time not strictly increasing at row 2",
        ),
    ];
    for (text, code, message) in cases {
        let e = parse(text, "t.csv").expect_err("broken");
        assert_eq!(
            (e.code, e.line, e.message),
            (code, 5, format!("measurement 't.csv': {message}"))
        );
    }
}
