// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The reader of measurement files (LoHuWiKa#012, `library/SPEC.md` section 19): `lib012_cNN` is
//! check CNN of the ticket.

use std::fs;
use std::path::{Path, PathBuf};

use lohuwika_libformat::measurement::{is_measurement, parse, parse_axis, read, Axis, Measurement};

fn good(text: &str) -> Measurement {
    parse(text, "m.csv").expect("measurement")
}

fn error(text: &str) -> String {
    parse(text, "m.csv").expect_err("broken").to_string()
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want.abs(), "{got}, not {want}");
}

#[test]
fn lib012_c21_units_become_si() {
    let m = good("time[s],speed[rpm],v[mV],way[km/h]\n0,600,250,36\n");
    let first = |name: &str| m.column(name).expect("column").si()[0];
    close(first("speed"), 62.831_853_071_795_86);
    close(first("v"), 0.25);
    close(first("way"), 10.0);
    // `time[ms]` in seconds.
    assert_eq!(good("time[ms],v[V]\n0,1\n250,1\n").time, [0.0, 0.25]);
    // Another quantity has no value in the unit.
    let speed = m.column("SPEED").expect("names without case");
    assert!(speed.in_unit("rad/s").is_some());
    assert!(speed.in_unit("A").is_none());
}

#[test]
fn lib012_c22_time_must_increase() {
    assert_eq!(
        error("time[s],x[V]\n0,1\n1,1\n1,2\n"),
        "error[E0260]: measurement 'm.csv': time not strictly increasing at row 3"
    );
}

#[test]
fn lib012_c23_unknown_unit() {
    assert_eq!(
        error("time[s],x[furlong]\n0,1\n"),
        "error[E0261]: measurement 'm.csv': unknown unit 'furlong' in column 'x'"
    );
}

#[test]
fn lib012_c24_number_of_fields() {
    let want = |row, n| {
        format!("error[E0262]: measurement 'm.csv': row {row} has {n} fields, header has 2")
    };
    assert_eq!(error("time[s],x[V]\n0,1\n1,2,3\n"), want(2, 3));
    assert_eq!(error("time[s],x[V]\n0\n"), want(1, 1));
}

#[test]
fn lib012_c25_finite_numbers_only() {
    for v in ["nan", "inf", "", "1.5V"] {
        assert_eq!(
            error(&format!("time[s],x[V]\n0,1\n1,{v}\n")),
            "error[E0263]: measurement 'm.csv': value not a finite number at row 2, column 'x'"
        );
    }
    assert!(error("time[s],x[V]\nnan,1\n").contains("E0263"));
}

/// LoHuWiKa#294: also a number without a finite value in SI units; 1e300 is a number.
#[test]
fn numbers_must_be_finite_in_si_units() {
    for (unit, v) in [("rpm", "1e308"), ("V", "1e999"), ("V", "-1e999")] {
        assert_eq!(
            error(&format!("time[s],x[{unit}]\n0,1\n1,{v}\n")),
            "error[E0263]: measurement 'm.csv': value not a finite number at row 2, column 'x'"
        );
    }
    let m = parse("time[s],x[rpm]\n0,1e300\n1,-0.0\n", "m.csv").expect("finite");
    assert!(m.columns[0].si().iter().all(|v| v.is_finite()));
}

#[test]
fn lib012_c26_file_not_found() {
    let e = read(Path::new("no/such.csv"), "no/such.csv").expect_err("missing");
    assert_eq!(
        e.to_string(),
        "error[E0264]: measurement 'no/such.csv' not found or unreadable"
    );
    let shipped: PathBuf =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library/profiles/gusty_wind.csv");
    let before = fs::read(&shipped).expect("file");
    let m = read(&shipped, "gusty_wind.csv").expect("measurement");
    assert_eq!((m.time.len(), m.columns.len()), (601, 1));
    // C30: reading changes nothing.
    assert_eq!(fs::read(&shipped).expect("file"), before);
}

#[test]
fn header_problems_have_their_own_error() {
    for text in [
        "",
        "# only a comment\n",
        "time[s],x\n0,1\n",
        "t[s],x[V]\n0,1\n",
        "time[V],x[V]\n0,1\n",
        "time[s]\n0\n",
        "time[s],x[V],X[A]\n0,1,2\n",
        "time[s],x[V]\n",
    ] {
        let got = error(text);
        assert!(
            got.starts_with("error[E0273]: measurement 'm.csv': "),
            "{text:?}: {got}"
        );
    }
    // Comments, empty lines, CR LF, spaces and a byte order mark are fine.
    let m = good("\u{feff}# Source: x\r\n\r\ntime[s] , x[V]\r\n0, 1\r\n\r\n# half\r\n1 ,2");
    assert_eq!(m.columns[0].values, [1.0, 2.0]);
}

#[test]
fn choice_of_a_column() {
    let m = good("time[s],a[V],b[A]\n0,1,2\n");
    assert_eq!(m.choose(Some("B")).expect("column").name, "b");
    assert!(m.choose(None).is_err() && m.choose(Some("c")).is_err());
    let one = good("time[s],a[V]\n0,1\n");
    assert_eq!(one.choose(None).expect("only column").name, "a");
}

#[test]
fn other_tables_are_no_measurements() {
    assert!(is_measurement("# c\ntime[s],x[V]\n0,1\n"));
    assert!(!is_measurement("time,x\n0,1\n"));
}

// LoHuWiKa#292: the swept value instead of the time.
#[test]
fn axis_of_a_sweep() {
    let sweep = |text: &str, unit: &str| parse_axis(text, "m.csv", Axis::Sweep(unit));
    let m = sweep("v[mV],i[mA]\n-500,1\n500,2\n", "V").expect("sweep in V");
    assert_eq!(m.time, [-0.5, 0.5]);
    assert_eq!(good("time[us],x[V]\n0,1\n500,2\n").time, [0.0, 5e-4]);
    for (text, unit, want) in [
        (
            "time[s],x[V]\n0,1\n",
            "V",
            "E0273]: measurement 'm.csv': the first column must be the sweep in V, not time[s]",
        ),
        (
            "v[V],x[V]\n0,1\n",
            "A",
            "E0273]: measurement 'm.csv': the first column must be the sweep in A, not v[V]",
        ),
        (
            "v[V]\n0\n",
            "V",
            "E0273]: measurement 'm.csv': no column besides the sweep",
        ),
        (
            "v[V],x[V]\n1,1\n0,1\n",
            "V",
            "E0260]: measurement 'm.csv': v not strictly increasing at row 2",
        ),
    ] {
        let got = sweep(text, unit).expect_err("broken").to_string();
        assert_eq!(got, format!("error[{want}"));
    }
}
