// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#065: small-signal analysis `.ac` and `.meas ac`. C8 and C9 need a test model: unit
//! tests of `ac_cmd`.

mod support;

use lohuwika_math::complex::Complex;
use std::f64::consts::PI;
use support::{cli, meas_row, meas_value, Run, Scratch, ROOT};

/// Result by columns.
struct Table {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Table {
    fn parse(csv: &str) -> Self {
        let mut lines = csv.lines();
        let head = lines.next().expect("header");
        let row = |l: &str| l.split(',').map(|v| v.parse().expect("number")).collect();
        Self {
            names: head.split(',').map(str::to_owned).collect(),
            rows: lines.map(row).collect(),
        }
    }

    fn column(&self, name: &str) -> usize {
        let k = self.names.iter().position(|n| n == name);
        k.unwrap_or_else(|| panic!("no column {name} in {:?}", self.names))
    }

    /// Value of `name` in the row of the frequency `hz`.
    fn at(&self, hz: f64, name: &str) -> f64 {
        let row = self.rows.iter().find(|r| (r[0] / hz - 1.0).abs() < 1e-9);
        row.unwrap_or_else(|| panic!("no row {hz}"))[self.column(name)]
    }

    /// Complex value of a net or current with `--ac-format ri`.
    fn complex(&self, hz: f64, signal: &str) -> Complex {
        let [re, im] = ["re", "im"].map(|p| self.at(hz, &format!("{p}({signal})")));
        Complex::new(re, im)
    }
}

/// `run` of `text` with the library of the repository and the options `more`; the file is
/// called `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let library = format!("{ROOT}/library");
    let mut args = vec!["run", f.as_str()];
    if text.contains("generic_") && !more.contains(&"--library") {
        args.extend(["--library", &library]);
    }
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// Exit code 0 and the table.
fn table(text: &str, more: &[&str]) -> (Table, Run) {
    let r = run(text, more);
    assert_eq!(r.code, 0, "{}", r.err);
    (Table::parse(&r.out), r)
}

/// The exit code, exactly this message and no output.
fn refused(text: &str, more: &[&str], code: i32, message: &str) {
    let r = run(text, more);
    let usage = "Run 'lohuwika --help' for usage.\n";
    let err = r.err.replace(usage, "");
    let line = format!("{message}\n");
    assert_eq!(
        (r.code, err.as_str(), r.out.as_str()),
        (code, line.as_str(), "")
    );
}

fn near(got: f64, want: f64, relative: f64) {
    assert!(
        (got - want).abs() <= relative * want.abs(),
        "{got} for {want}"
    );
}

/// Corner at 1 kHz.
const RC: &str = "t\nV1 in 0 dc 0 ac 1\nR1 in out 1k\nC1 out 0 159.15n\n";

#[test]
fn c1_low_pass() {
    let (t, _) = table(&format!("{RC}.ac dec 20 10 100k\n"), &[]);
    let names = [
        "freq_hz",
        "mag_db(in)",
        "phase_deg(in)",
        "mag_db(out)",
        "phase_deg(out)",
        "mag_db(i(v1))",
        "phase_deg(i(v1))",
    ];
    assert_eq!(t.names, names);
    assert_eq!(t.rows.len(), 81);
    assert_eq!((t.rows[0][0], t.rows[80][0]), (10.0, 1e5));
    assert!((t.at(1e3, "mag_db(out)") + 3.01).abs() < 0.05);
    assert!((t.at(1e3, "phase_deg(out)") + 45.0).abs() < 0.5);
    // Every point against 1 / (1 + j w RC), the current of V1 flows out of its first node.
    for row in &t.rows {
        let wrc = 2.0 * PI * row[0] * 1e3 * 159.15e-9;
        let h = Complex::ONE / Complex::new(1.0, wrc);
        let i = -(Complex::ONE - h) * 1e-3;
        for (k, z) in [(1, Complex::ONE), (3, h), (5, i)] {
            assert!((row[k] - z.db()).abs() < 1e-8, "{row:?}");
            assert!((row[k + 1] - z.degrees()).abs() < 1e-7, "{row:?}");
        }
    }
}

/// Collector current of a common emitter stage without Early effect, from `.op`.
#[test]
fn c2_common_emitter() {
    let stage = "t\nVcc vcc 0 12\nVb b 0 dc 0.65 ac 1\nRc vcc c 1k\nQ1 c b 0 q\n\
                 .model q NPN(is=1e-15 bf=100 nf=1.2)\n";
    let op = run(&format!("{stage}.op\n"), &[]);
    let line = op.out.lines().find(|l| l.starts_with("v(c),"));
    let line = line.expect("collector voltage");
    let vc: f64 = line
        .split(',')
        .nth(1)
        .expect("value")
        .parse()
        .expect("number");
    let gm = (12.0 - vc) / 1e3 / (1.2 * 0.02585);
    let (t, _) = table(&format!("{stage}.ac lin 1 1k 1k\n"), &["--ac-format", "ri"]);
    near(t.at(1e3, "re(c)"), -gm * 1e3, 1e-3);
    assert_eq!(t.at(1e3, "im(c)"), 0.0);
}

#[test]
fn c3_common_source() {
    // Saturation: gm = kp (vgs - vto).
    let (t, _) = table(
        "t\nVdd vdd 0 10\nVg g 0 dc 2 ac 1\nRd vdd d 1k\nM1 d g 0 0 m\n\
         .model m NMOS(kp=2m vto=1)\n.ac lin 1 1k 1k\n",
        &["--ac-format", "ri"],
    );
    near(t.at(1e3, "re(d)"), -2e-3 * 1e3, 1e-3);
}

#[test]
fn c4_series_resonance() {
    let (t, r) = table(
        "t\nV1 in 0 ac 1\nL1 in a 1m\nC1 a out 1u\nR1 out 0 1\n.ac dec 2000 1k 100k\n\
         .meas ac top max mag_db(out)\n",
        &[],
    );
    let k = t.column("mag_db(out)");
    let top = t.rows.iter().max_by(|a, b| a[k].total_cmp(&b[k]));
    let top = top.expect("rows");
    near(top[0], 1.0 / (2.0 * PI * (1e-3_f64 * 1e-6).sqrt()), 0.005);
    near(meas_value(&r.err, "top"), top[k], 1e-5);
    assert_eq!(meas_row(&r.err, "top")[2], "dB");
}

#[test]
fn c5_real_and_imaginary_part() {
    let text = format!("{RC}.ac dec 10 10 100Meg\n");
    let (db, _) = table(&text, &["--ac-format", "db"]);
    let (ri, _) = table(&text, &["--ac-format", "ri"]);
    assert_eq!(ri.names[3..5], ["re(out)", "im(out)"]);
    assert_eq!(db.rows.len(), ri.rows.len());
    for (a, b) in db.rows.iter().zip(&ri.rows) {
        for k in [1, 3, 5] {
            let mag = lohuwika_math::powf(10.0, a[k] / 20.0);
            near(b[k] * b[k] + b[k + 1] * b[k + 1], mag * mag, 1e-9);
        }
    }
}

#[test]
fn c6_c12_measurements() {
    let (_, r) = table(
        &format!(
            "{RC}.ac dec 20 10 100k\n.meas ac f3db when mag_db(out)=-3\n\
             .meas ac never when mag_db(out)=-200\n\
             .meas ac same when mag_db(v(out,0)) val=-3 fall=1 from=100 to=10k\n\
             .meas ac f45 when phase_deg(out)=-45\n.meas ac low find mag_db(out) at=10\n\
             .meas ac size find re(v(in,out)) at=1k\n.meas ac amps max im(i(v1))\n\
             .meas ac span pp phase_deg(out) from=1k to=100k\n\
             .check f3db min=990 max=1010\n"
        ),
        &[],
    );
    let e = &r.err;
    near(meas_value(e, "f3db"), 1000.0, 0.01);
    assert_eq!(meas_row(e, "f3db")[2..], ["Hz", "990", "1010", "PASS"]);
    assert_eq!(meas_row(e, "never")[1], "undefined");
    assert!(
        e.contains("warning: .meas never: value not reached\n"),
        "{e}"
    );
    assert_eq!(meas_value(e, "same"), meas_value(e, "f3db"));
    near(meas_value(e, "f45"), 1000.0, 1e-3);
    assert!((meas_value(e, "low") + 4.34e-4).abs() < 1e-5);
    near(meas_value(e, "size"), 0.5, 1e-4);
    assert_eq!(meas_row(e, "size")[2], "V");
    // -(1 - h) / 1k: the largest imaginary part is at the corner, -0.5 mA.
    assert!(meas_value(e, "amps") < 0.0);
    assert_eq!(meas_row(e, "amps")[2], "A");
    near(meas_value(e, "span"), 90.0 - 45.0 - 0.573, 1e-3);
}

#[test]
fn a_failed_check_of_a_frequency_gives_exit_code_3() {
    let r = run(
        &format!(
            "{RC}.ac dec 20 10 100k\n.meas ac f3db when mag_db(out)=-3\n.check f3db max=900\n"
        ),
        &[],
    );
    assert_eq!(r.code, 3);
    assert!(
        r.err.ends_with("error E1001: 1 of 1 checks failed\n"),
        "{}",
        r.err
    );
}

/// Three RC stages turn the phase below -180 degrees: the measurement sees no jump there.
#[test]
fn the_measured_phase_is_continuous() {
    let mut text = "t\nV1 a 0 ac 1\n".to_owned();
    for (k, (from, to)) in [("a", "b"), ("b", "c"), ("c", "d")].iter().enumerate() {
        text += &format!("E{k} {to}1 0 {from} 0 1\nR{k} {to}1 {to} 1k\nC{k} {to} 0 1u\n");
    }
    text += ".ac dec 30 1 1Meg\n.meas ac f180 when phase_deg(d)=-180\n\
             .meas ac last min phase_deg(d)\n.meas ac f0 when phase_deg(d)=60\n";
    let (t, r) = table(&text, &[]);
    let corner = 1.0 / (2.0 * PI * 1e-3);
    near(meas_value(&r.err, "f180"), corner * 3f64.sqrt(), 1e-3);
    near(meas_value(&r.err, "last"), -270.0, 1e-3);
    assert_eq!(meas_row(&r.err, "f0")[1], "undefined");
    assert!(
        t.at(1e6, "phase_deg(d)") > 89.0,
        "the table stays within 180"
    );
}

#[test]
fn c7_no_source_with_a_magnitude() {
    let message = "t.cir:5: error E1160: .ac: no source with ac magnitude";
    for source in ["1", "1 ac 0", "ac 0 90"] {
        let text = format!("t\nV1 a 0 {source}\nR1 a b 1k\nC1 b 0 1u\n.ac dec 10 1 1k\n");
        refused(&text, &[], 1, message);
    }
    // One of several sources is enough.
    let text = "t\nV1 a 0 1\nI1 0 b ac 1m\nR1 a b 1k\n.ac dec 10 1 1k\n";
    let (t, _) = table(text, &["--ac-format", "ri"]);
    near(t.at(1.0, "re(b)"), 1.0, 1e-9);
}

#[test]
fn c10_a_ladder_with_5000_nodes() {
    let mut text = "t\nV1 n0 0 dc 1 ac 1\n".to_owned();
    for k in 0..5000 {
        text += &format!("R{k} n{k} n{} 10\nC{k} n{} 0 1n\n", k + 1, k + 1);
    }
    text += ".save v(n5000)\n.ac lin 100 10 1k\n";
    let begin = std::time::Instant::now();
    let (t, _) = table(&text, &[]);
    let seconds = begin.elapsed().as_secs_f64();
    assert_eq!((t.names.len(), t.rows.len()), (3, 100));
    assert!(seconds < 10.0, "{seconds} s");
    // The RC line of 50 kOhm and 5 uF: 1 / cosh(sqrt(j w R C)), here at 10 Hz.
    let root = (2.0 * PI * 10.0 * 5e4 * 5e-6_f64 / 2.0).sqrt();
    let (sh, c) = (lohuwika_math::sinh(root), lohuwika_math::cos(root));
    let mag_db = -10.0 * lohuwika_math::ln(sh * sh + c * c) / lohuwika_math::ln(10.0);
    assert!((t.at(10.0, "mag_db(n5000)") - mag_db).abs() < 0.01);
}

#[test]
fn c11_unknown_format() {
    let text = format!("{RC}.ac dec 20 10 100k\n");
    let message = "lohuwika: error E1163: --ac-format must be db or ri";
    refused(&text, &["--ac-format", "xyz"], 2, message);
    refused(&text, &["--ac-format"], 2, message);
    let other = "t\nV1 a 0 1\nR1 a 0 1k\n.op\n";
    let message = "lohuwika: error: --ac-format needs a .ac analysis";
    refused(other, &["--ac-format", "db"], 2, message);
}

#[test]
fn sweeps_and_source_values() {
    let first = |ac: &str| {
        let (t, _) = table(&format!("{RC}{ac}\n"), &[]);
        t.rows.iter().map(|r| r[0]).collect::<Vec<f64>>()
    };
    assert_eq!(first(".ac lin 3 50 150"), [50.0, 100.0, 150.0]);
    assert_eq!(first(".ac oct 1 1 10"), [1.0, 2.0, 4.0, 8.0]);
    assert_eq!(first(".ac dec 1 10 1k"), [10.0, 100.0, 1000.0]);
    assert_eq!(first(".AC LIN 1 7 70"), [7.0]);
    for (source, want) in [
        ("ac", Complex::ONE),
        ("sin(0 1 1k) ac 2 90", Complex::new(0.0, 2.0)),
        ("ac 1 180 dc 5", Complex::new(-1.0, 0.0)),
    ] {
        let text = format!("t\nV1 a 0 {source}\nR1 a 0 1k\n.ac lin 1 5 5\n");
        let (t, r) = table(&text, &["--ac-format", "ri"]);
        assert_eq!(
            (t.complex(5.0, "a"), r.err.as_str()),
            (want, ""),
            "{source}"
        );
    }
}

/// LoHuWiKa#302: the last of two `ac` values counts, as with `dc 1 dc 2`.
#[test]
fn t302_c1_the_last_ac_value_counts() {
    for (source, volts) in [
        ("ac 1 ac 2", Complex::from(2.0)),
        ("ac 2 ac", Complex::ONE),
        ("ac 1 90 ac 2 180", Complex::new(-2.0, 0.0)),
        // The phase of the first value does not stay.
        ("ac 1 90 dc 1 ac 3 dc 2", Complex::from(3.0)),
        ("ac 1 sin(0 1 1k) ac 4 90", Complex::new(0.0, 4.0)),
    ] {
        for (element, resistor, scale) in [("V1 a 0", "1k", 1.0), ("I1 0 a", "2", 2.0)] {
            let text = format!("t\n{element} {source}\nR1 a 0 {resistor}\n.ac lin 1 1 1\n");
            let (t, r) = table(&text, &["--ac-format", "ri"]);
            let got = (t.complex(1.0, "a"), r.err.as_str());
            assert_eq!(got, (volts * scale, ""), "{element} {source}");
        }
    }
    // Two sources still add up.
    let text = "t\nV1 a b ac 1\nV2 b 0 ac 2\nR1 a 0 1k\n.ac lin 1 1 1\n";
    let (t, _) = table(text, &["--ac-format", "ri"]);
    assert_eq!(t.complex(1.0, "a"), Complex::from(3.0));
}

#[test]
fn t302_c2_wrong_second_ac_value() {
    let bad = |source: &str, message: &str| {
        let text = format!("t\nV1 a 0 {source}\nR1 a 0 1k\n.ac lin 1 1 1\n");
        refused(&text, &[], 1, message);
    };
    bad("ac 1 ac x", "t.cir:2: error: v1: invalid number 'x'");
    bad(
        "ac 1 ac 1e999",
        "t.cir:2: error: v1: invalid number '1e999'",
    );
    // The last value is 0: nothing drives the circuit.
    bad(
        "ac 1 ac 0",
        "t.cir:4: error E1160: .ac: no source with ac magnitude",
    );
}

#[test]
fn malformed_lines() {
    let ac = |line: &str, message: &str| {
        refused(
            &format!("{RC}{line}\n"),
            &[],
            1,
            &format!("t.cir:5: error: {message}"),
        );
    };
    let syntax = ".ac: expected dec|oct|lin <points> <fstart> <fstop>";
    ac(".ac", syntax);
    ac(".ac dec 10 1", syntax);
    ac(".ac log 10 1 10", syntax);
    ac(".ac dec 10 1 10 5", syntax);
    ac(
        ".ac dec 0 1 10",
        ".ac: points must be a whole number from 1",
    );
    ac(
        ".ac dec 1.5 1 10",
        ".ac: points must be a whole number from 1",
    );
    ac(".ac dec 10 0 10", ".ac: needs 0 < fstart <= fstop");
    ac(".ac lin 10 20 10", ".ac: needs 0 < fstart <= fstop");
    ac(
        ".ac lin 2e6 1 10",
        ".ac gives 2000000 points, limit 1000000",
    );
    ac(".ac dec ten 1 10", ".ac points: invalid number 'ten'");
    refused(
        "t\nV1 a 0 ac 1\nR1 a 0 1k ac 1\n.ac dec 1 1 10\n",
        &[],
        1,
        "t.cir:3: error: r1: unexpected argument 'ac'",
    );
    let two = |more: &str, line: usize, message: &str| {
        let text = format!("{RC}.ac dec 10 1 10\n{more}\n");
        refused(&text, &[], 1, &format!("t.cir:{line}: error{message}"));
    };
    two(
        ".ac dec 10 1 10",
        6,
        ": .ac: only one line (first in line 5)",
    );
    two(
        ".tran 1u 1m",
        5,
        ": .ac: not together with .tran in one netlist",
    );
    two(
        ".dc V1 0 1 1",
        5,
        ": .ac: not together with .dc in one netlist",
    );
    two(".fft v(out)", 6, ": .fft: needs a .tran analysis, not .ac");
    let meas = |rest: &str, code: &str, reason: &str| {
        two(
            &format!(".meas {rest}"),
            6,
            &format!(" {code}: .meas m: {reason}"),
        );
    };
    let bad = |rest: &str, reason: &str| meas(rest, "E1002", &format!("{reason} (line 6)"));
    bad(
        "tran m max v(out)",
        "only '.meas ac' works with .ac, got 'tran'",
    );
    bad(
        "ac m avg mag_db(out)",
        "unknown function 'avg' for .meas ac (max, min, pp, find, when)",
    );
    let signal = "expected mag_db(...), phase_deg(...), re(...) or im(...) of a net, \
                  v(<a>,<b>) or i(<element>)";
    bad("ac m max v(out)", signal);
    bad("ac m max mag_db out", signal);
    bad("ac m max mag_db(out,in)", signal);
    bad(
        "ac m when mag_db(out)",
        "when needs one value: when <signal>=<value>",
    );
    bad("ac m when mag_db(out)=x", "when: invalid number 'x'");
    bad(
        "ac m when mag_db(out)=1 rise=1 fall=1",
        "when takes one of rise=, fall=, cross=<n>",
    );
    bad(
        "ac m when mag_db(out)=1 rise=0",
        "rise=, fall=, cross= need a whole number from 1",
    );
    bad("ac m find mag_db(out)", "find needs at=<frequency>");
    bad("ac m find mag_db(out) at=11", "empty window");
    bad("ac m max mag_db(out) from=5 to=2", "empty window");
    meas("ac m max mag_db(no)", "E1000", "unknown signal 'v(no)'");
}

#[test]
fn options_that_do_not_fit() {
    let text = format!("{RC}.ac dec 1 10 100\n.meas ac m max mag_db(out)\n.check m max=1\n");
    for (more, option) in [
        (&["--format", "bin", "-o", "x.bin"][..], "--format bin"),
        (&["--thin", "0.1"], "--thin"),
        (&["--record", "checks"], "--record checks"),
        (&["--record", "on-fail"], "--record on-fail"),
    ] {
        let message = format!("lohuwika: error: {option} cannot be used with .ac");
        refused(&text, more, 2, &message);
    }
    refused(
        &text,
        &["--save", "v(nope)"],
        1,
        "lohuwika: error: --save: unknown signal 'v(nope)'",
    );
    let r = run(&text, &["--record", "none"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    assert!(r.err.contains("m    | "), "{}", r.err);
}

#[test]
fn the_table_goes_to_a_file() {
    let mut s = Scratch::new();
    let f = s.write("t.cir", &format!("{RC}.ac dec 1 10 100\n"));
    let [csv, op, missing] = ["out.csv", "op.csv", "no/such/out.csv"]
        .map(|name| s.path(name).to_string_lossy().into_owned());
    let r = cli(&["run", &f, "-o", &csv, "--op-out", &op, "--save", "v(out)"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let text = std::fs::read_to_string(&csv).expect("table");
    assert!(
        text.starts_with("freq_hz,mag_db(out),phase_deg(out)\n10,"),
        "{text}"
    );
    assert_eq!(text.lines().count(), 3);
    let text = std::fs::read_to_string(&op).expect("operating point");
    assert!(text.starts_with("name,value,unit\n"), "{text}");
    let r = cli(&["run", &f, "-o", &missing]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("cannot write"), "{}", r.err);
}

#[test]
fn an_operating_point_that_is_not_found() {
    let r = run(
        "t\nV1 x 0 ac 1\nB1 y 0 i=atan(v(y)-5)\nR1 y 0 1meg\n.ac dec 1 1 10\n",
        &[],
    );
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let start = "t.cir: error E1040: operating point did not converge (largest update ";
    assert!(r.err.starts_with(start), "{}", r.err);
}

/// A slope that is infinite at the operating point is no model, and no silent 0.
#[test]
fn a_vertical_slope_is_refused() {
    // Nine controls: the transient takes finite differences there.
    let others = "v(out)*(v(a1)+v(a2)+v(a3)+v(a4)+v(a5)+v(a6)+v(a7))";
    let nets: String = (1..8).map(|k| format!("Ra{k} a{k} 0 1\n")).collect();
    refused(
        &format!("t\nV1 in 0 ac 1\nR1 in 0 1k\nB1 out 0 i=sqrt(abs(v(in)))+{others}\nR2 out 0 1k\n{nets}.ac dec 1 1 10\n"),
        &[],
        1,
        "t.cir: error E1161: .ac: element b1 (model b) has no small-signal model",
    );
}

/// Amplitude and phase of `v(out)` in a transient with a sine of `volts` at `hz` around the bias
/// `dc`, relative to it. The circuit has settled after `periods`.
fn by_transient(circuit: &str, dc: f64, volts: f64, hz: f64, periods: usize) -> Complex {
    const N: usize = 400;
    let step = 1.0 / hz / N as f64;
    let (from, to) = (periods as f64 / hz, (periods + 2) as f64 / hz);
    let text = format!(
        "t\nV1 in 0 sin({dc} {volts} {hz})\n{circuit}\n.options reltol=1e-6 abstol=1e-9\n\
         .tran {step:e} {to:e} {from:e} {step:e}\n.save v(out)\n"
    );
    let (t, _) = table(&text, &[]);
    // First Fourier coefficient over two periods, straight lines between the rows. Without the
    // bias: the rows do not cover the two periods to the last digit.
    let mut sum = Complex::ZERO;
    let bias = t.rows.iter().map(|r| r[1]).sum::<f64>() / t.rows.len() as f64;
    for pair in t.rows.windows(2) {
        let half = 0.5 * (pair[1][0] - pair[0][0]);
        for row in pair {
            let turn = Complex::polar(1.0, -360.0 * hz * row[0]);
            sum += turn * ((row[1] - bias) * half);
        }
    }
    let span = t.rows[t.rows.len() - 1][0] - t.rows[0][0];
    // sin(wt) has the coefficient -j / 2.
    sum * (2.0 / span / volts) * Complex::new(0.0, 1.0)
}

/// The analysis against transients with a small sine at the frequencies `at`.
fn compare(circuit: &str, dc: f64, volts: f64, at: &[(f64, usize)], tolerance: f64) {
    for &(hz, periods) in at {
        let text = format!("t\nV1 in 0 dc {dc} ac 1\n{circuit}\n.ac lin 1 {hz} {hz}\n");
        let (t, _) = table(&text, &["--ac-format", "ri"]);
        let (ac, tran) = (
            t.complex(hz, "out"),
            by_transient(circuit, dc, volts, hz, periods),
        );
        let error = (ac - tran).abs() / tran.abs();
        assert!(
            error < tolerance,
            "{hz} Hz: {ac:?}, transient {tran:?}: {error}"
        );
    }
}

#[test]
fn low_pass_as_in_a_transient() {
    let rc = "R1 in out 1k\nC1 out 0 159.15n";
    compare(rc, 0.0, 1.0, &[(100.0, 2), (1e3, 4), (1e4, 30)], 1e-3);
}

/// Every charge counts: emitter resistor bypassed, 10 kHz to 30 MHz.
#[test]
fn bipolar_amplifier_as_in_a_transient() {
    let stage = "Vcc vcc 0 12\nRs in b 1k\nRc vcc c 1k\nRe e 0 100\nCe e 0 10n\nQ1 c b e q\n\
                 .model q NPN(is=1e-15 bf=150 rb=50 cje=10p cjc=5p tf=0.4n)\n\
                 Q2 0 c out p\nR2 vcc out 1k\n.model p PNP(is=1e-15 bf=80 cje=8p cjc=8p tf=1n)";
    let at = [(1e4, 2), (1e6, 6), (3e7, 60)];
    compare(stage, 1.2, 1e-4, &at, 0.01);
}

#[test]
fn mosfet_amplifier_as_in_a_transient() {
    let stage = "Vdd vdd 0 10\nRs in g 10k\nRd vdd out 2k\nM1 out g 0 0 m\nCgd g out 2p\n\
                 Cgs g 0 10p\nD1 0 out d\n.model m NMOS(kp=2m vto=1 lambda=0.02)\n\
                 .model d D(is=1e-14 cjo=50p vj=0.7 m=0.4)";
    compare(stage, 2.0, 1e-3, &[(1e4, 2), (1e6, 10), (1e7, 60)], 0.01);
}

/// Inverting amplifier with gain 10; its bandwidth is 1 MHz / 11.
#[test]
fn library_op_amp_as_in_a_transient() {
    let stage =
        "Vp vp 0 15\nVn vn 0 -15\nR1 in x 1k\nR2 x out 10k\nXU1 0 x out vp vn generic_opamp";
    compare(stage, 0.1, 0.01, &[(1e3, 2), (1e5, 10)], 0.01);
    // The feature `slew_limit` is linear at the operating point: no other result.
    let slow = format!("{stage} +slew_limit");
    compare(&slow, 0.1, 0.01, &[(1e5, 10)], 0.01);
}

/// Pins, signals and meters of a part in the table.
#[test]
fn currents_and_signals_of_a_part() {
    let (t, r) = table(
        "t\nV1 in 0 ac 1\nVp vp 0 15\nVn vn 0 -15\nXU1 in out out vp vn generic_opamp\n\
         R1 out 0 1k\n.probe i(xu1.out)\n.ac lin 1 1k 1k\n.meas ac i find re(i(xu1.out)) at=1k\n",
        &["--ac-format", "ri"],
    );
    near(t.at(1e3, "re(out)"), 1.0, 1e-3);
    // The current into the output pin feeds the load.
    let (i, v) = (t.complex(1e3, "i(xu1.out)"), t.complex(1e3, "out"));
    assert!((i + v * 1e-3).abs() < 1e-9, "{i:?}");
    near(meas_value(&r.err, "i"), i.re, 1e-5);
    assert!(
        t.names.iter().any(|n| n == "re(s(xu1.v_target))"),
        "{:?}",
        t.names
    );
}

/// LoHuWiKa#078, check C8: the value of a transfer function is H(j w).
#[test]
fn transfer_function_with_a_delay() {
    let (t, r) = table(
        "t\nV1 in 0 ac 1\nE1 out 0 in 0 laplace=1/(1+s*1m)\nE2 late 0 in 0 laplace=exp(-s*1m)/(1+s*1m)\n\
         .ac lin 3 125 159.154943092\n.meas ac f3db when mag_db(out)=-3\n.save v(out) v(late)\n",
        &["--ac-format", "ri"],
    );
    near(meas_value(&r.err, "f3db"), 159.155, 0.01);
    let h = Complex::ONE / Complex::new(1.0, 2.0 * PI * 125.0 * 1e-3);
    assert!((t.complex(125.0, "out") - h).abs() < 1e-9);
    let late = h * Complex::polar(1.0, -45.0);
    assert!((t.complex(125.0, "late") - late).abs() < 1e-9);
}

/// A closed switch conducts although it starts open; the frequency does not move it.
#[test]
fn a_switch_has_the_state_of_its_control() {
    for (volts, gain) in [(5.0, 0.5), (0.0, 0.0)] {
        let (t, _) = table(
            &format!(
                "t\nV1 in 0 ac 1\nVc c 0 {volts}\nS1 in out c 0 sw\nR1 out 0 1\n\
                 .model sw sw(vt=2.5 ron=1 roff=1e12)\n.ac lin 1 1k 1k\n"
            ),
            &["--ac-format", "ri"],
        );
        assert!((t.at(1e3, "re(out)") - gain).abs() < 1e-9);
    }
}

/// Inductors are short at the operating point only.
#[test]
fn an_inductor_carries_the_bias() {
    let (t, _) = table(
        "t\nV1 in 0 dc 5 ac 1\nL1 in a 1m\nD1 a b d\nR1 b 0 1k\n.model d D(is=1e-14)\n\
         .ac lin 1 159154.943092 159154.943092\n",
        &["--ac-format", "ri"],
    );
    // About 4.3 mA: the diode has about 6 Ohm.
    let i = t.rows[0][t.column("re(b)")];
    let z = Complex::ONE / Complex::new(1000.0 + 0.02585 / 4.309e-3, 1000.0) * 1e3;
    near(i, z.re, 1e-3);
}

/// Folder with test parts below `tests/data/loads`.
fn test_library(name: &str) -> String {
    format!("{ROOT}/crates/lohuwika-cli/tests/data/loads/{name}")
}

/// The noise of a source is constant 0, its place in the circuit stays.
#[test]
fn a_noise_source_is_silent() {
    let lib = test_library("noise");
    let (t, _) = table(
        "t\nV1 a 0 ac 1\nX1 a b generic_test_noise\nR1 b 0 1k\n.ac lin 1 1k 1k\n",
        &["--ac-format", "ri", "--library", &lib],
    );
    assert_eq!(t.complex(1e3, "b"), Complex::ONE);
}

/// The state is the one of the operating point: 2 mA, no change with the input.
#[test]
fn a_state_machine_keeps_its_state() {
    let lib = test_library("machines");
    let (t, _) = table(
        "t\nV1 din 0 dc 2 ac 1\nR2 vcc vdd 100\nV2 vcc 0 5\nX1 din vdd 0 generic_test_receiver\n\
         .ac lin 1 1k 1k\n",
        &["--ac-format", "ri", "--library", &lib],
    );
    assert_eq!(t.at(1e3, "re(din)"), 1.0);
    assert!(t.complex(1e3, "vdd").abs() < 1e-9);
    assert_eq!(t.at(1e3, "re(s(x1.state))"), 0.0);
}

/// Band-pass with multiple feedback around the op-amp of the library, three sets of parts, against
/// the node equations solved here.
#[test]
fn band_pass_as_calculated() {
    for [r1, r2, r3, c] in [
        [10e3, 1e3, 100e3, 10e-9],
        [4.7e3, 220.0, 47e3, 4.7e-9],
        [1e3, 1e3, 22e3, 100e-9],
    ] {
        let text = format!(
            "t\nV1 in 0 ac 1\nVp vp 0 15\nVn vn 0 -15\nR1 in x {r1}\nR2 x 0 {r2}\nC1 x out {c}\n\
             C2 x n {c}\nR3 out n {r3}\nXU1 0 n out vp vn generic_opamp\n.ac dec 5 10 100k\n"
        );
        let (t, _) = table(&text, &["--ac-format", "ri"]);
        assert_eq!(t.rows.len(), 21);
        for row in &t.rows {
            let f = row[0];
            let real = Complex::from;
            let sc = Complex::new(0.0, 2.0 * PI * f * c);
            // Gain 1e5, 1 MHz, 50 Ohm at the output.
            let gain = real(1e5) / Complex::new(1.0, f * 1e5 / 1e6);
            let (g1, g2, g3, go) = (1.0 / r1, 1.0 / r2, 1.0 / r3, 1.0 / 50.0);
            // sc (x - n) = g3 (n - out) gives n = a x + b out.
            let a = sc / (sc + real(g3));
            let b = real(g3) / (sc + real(g3));
            // Output: go (-gain n - out) = sc (out - x) + g3 (out - n) gives out = h x.
            let feed = real(g3) - gain * go;
            let h = (sc + a * feed) / (sc + real(go + g3) - b * feed);
            // Node x: g1 (1 - x) = g2 x + sc (x - out) + sc (x - n).
            let n = a + b * h;
            let x = real(g1) / (real(g1 + g2) + sc * 2.0 - sc * (h + n));
            let (want, got) = (h * x, t.complex(f, "out"));
            assert!(
                (got - want).abs() < 1e-3 * want.abs(),
                "{f}: {got:?} {want:?}"
            );
        }
    }
}

/// Library parts with `time > 0 ? <law> : <start value>` (LoHuWiKa#301).
const MOTOR: &str = "t\nV1 a 0 dc 12 ac 1\nX1 a 0 generic_motor_dc\n";

/// `1 / (j 2 pi f)`.
fn integrated(z: Complex, hz: f64) -> Complex {
    z / Complex::new(0.0, 2.0 * PI * hz)
}

#[test]
fn t301_c1_the_angle_of_the_motor_follows_the_speed() {
    let text = format!("{MOTOR}.ac lin 3 1 3\n");
    let save = ["--save", "s(x1.speed),s(x1.angle)"];
    let (t, _) = table(&text, &[&save[..], &["--ac-format", "ri"]].concat());
    for hz in [1.0, 2.0, 3.0] {
        let want = integrated(t.complex(hz, "s(x1.speed)"), hz);
        let error = (t.complex(hz, "s(x1.angle)") - want).abs() / want.abs();
        assert!(error < 1e-9, "{hz} Hz: {error}");
    }
    let (t, _) = table(&text, &save);
    assert!((t.at(1.0, "mag_db(s(x1.angle))") - 19.867).abs() < 1e-3);
    assert!((t.at(1.0, "phase_deg(s(x1.angle))") + 141.04).abs() < 1e-2);
}

#[test]
fn t301_c2_state_of_charge() {
    for part in ["generic_battery_li_nmc", "generic_battery_li_lfp"] {
        let battery = format!("t\nX1 p 0 {part} soc_init=0.5 capacity_ah=2\n");
        for hz in [1e-4, 1e-3] {
            let text = format!("{battery}I1 p 0 dc 0 ac 1\n.ac lin 1 {hz} {hz}\n");
            let (t, _) = table(&text, &["--ac-format", "ri", "--save", "v(p),s(x1.soc)"]);
            // 1 A out of 2 Ah, without losses.
            let want = -integrated(Complex::ONE, hz) * (1.0 / 7200.0);
            let error = (t.complex(hz, "s(x1.soc)") - want).abs() / want.abs();
            assert!(error < 1e-6, "{part} {hz} Hz: {error}");
        }
    }
    let battery = "t\nX1 p 0 generic_battery_li_nmc soc_init=0.5\nI1 p 0 ";
    let text = format!("{battery}dc 0 ac 1\n.ac lin 1 0.1m 0.1m\n");
    let (t, _) = table(&text, &["--ac-format", "ri", "--save", "v(p),s(x1.soc)"]);
    let ohms = t.complex(1e-4, "p").abs();
    near(ohms, 0.1695, 5e-3);
    // A transient: the open-circuit voltage is a curve, and the pack discharges itself.
    let r = run(
        &format!("{battery}sin(0 0.05 0.1m)\n.tran 20 40k 30k 20\n.meas tran swing pp v(p)\n"),
        &["--record", "none"],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    near(meas_value(&r.err, "swing") / 0.1, ohms, 2e-2);
}

/// inertia dw/dt = torque - k_e i - friction w, with the default values of the part.
#[test]
fn t301_the_rotor_of_the_wind_turbine_moves() {
    let (t, _) = table(
        "t\nX1 a 0 generic_wind_turbine speed_start=20\nV1 b 0 dc 12 ac 1\nR1 b a 0.1\n\
         .ac lin 1 0.1 0.1\n",
        &["--ac-format", "ri"],
    );
    let [speed, torque, amps] = ["s(x1.speed_rotor)", "s(x1.torque_wind)", "i(x1.lgen)"]
        .map(|signal| t.complex(0.1, signal));
    let want = integrated((torque - amps * 0.3 - speed * 0.01) * 0.5, 0.1);
    assert!((speed - want).abs() < 1e-9 * want.abs(), "{speed:?}");
    near(speed.abs(), 0.216, 1e-2);
}

/// The operating point keeps the start values, with and without `.ac`.
#[test]
fn t301_c3_operating_point_holds_the_start_values() {
    let op = |text: &str| {
        let r = run(text, &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        r.out
    };
    let alone = op(&format!("{MOTOR}.op\n"));
    let value = |csv: &str, name: &str| -> f64 {
        let line = csv.lines().find(|l| l.starts_with(&format!("{name},")));
        let value = line.and_then(|l| l.split(',').nth(1));
        value.expect("row").parse().expect("number")
    };
    assert_eq!(value(&alone, "s(x1.angle)"), 0.0);
    assert!(value(&alone, "s(x1.speed)") > 1.0);
    let mut s = Scratch::new();
    let file = s.write("op.csv", "");
    op_out(&format!("{MOTOR}.ac lin 1 1 1\n"), &file, &alone);
    // Another supply is another operating point: the comparison finds it.
    let other = op(&format!("{MOTOR}.op\n").replace("dc 12", "dc 12.001"));
    assert_ne!(other, alone);
}

/// `--op-out` of `text` has exactly the content `want`.
fn op_out(text: &str, file: &str, want: &str) {
    let r = run(text, &["--op-out", file]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(std::fs::read_to_string(file).expect("file"), want);
}

/// `time` is just after 0: a ramp is still at its start, and it has no slope of its own.
#[test]
fn t301_other_uses_of_time() {
    for (expression, want) in [
        ("v(in)*(2+time*1k)", 2.0),
        ("v(in)*uramp(time-1m)", 0.0),
        ("v(in)*(time<1m ? 3 : 4)", 3.0),
        ("v(in)*(time>0 ? 5 : 6)", 5.0),
        ("v(in)+time", 1.0),
    ] {
        let text = format!("t\nV1 in 0 dc 1 ac 1\nB1 out 0 v={expression}\n.ac lin 1 1 1\n");
        let (t, _) = table(&text, &["--ac-format", "ri"]);
        let got = t.complex(1.0, "out");
        assert_eq!(got, Complex::from(want), "{expression}");
    }
}

/// Only the start branch fixes the node: no solution while the circuit runs, and no silent value.
#[test]
fn t301_a_law_without_a_solution_is_e1162() {
    let text = "t\nV1 in 0 ac 1\nR1 in 0 1k\nB1 x 0 v=time>0 ? v(x) : 1\n.ac lin 1 1 1\n";
    let message = "t.cir: error E1162: .ac: singular matrix at 1 Hz";
    refused(text, &[], 1, message);
}

/// Parts that short an own net to ground, that net, and signals behind it (LoHuWiKa#311).
const SHORTED: [(&str, &str, [&str; 2]); 2] = [
    (
        "V1 a 0 dc 12 ac 1\nX1 a 0 generic_motor_dc\n",
        "x1.t_rise",
        ["i(x1.lw)", "s(x1.speed)"],
    ),
    (
        "I1 p 0 dc 0 ac 1\nX1 p 0 generic_battery_li_nmc soc_init=0.5\n",
        "x1.guard",
        ["i(x1.bocv)", "s(x1.soc)"],
    ),
];

#[test]
fn t311_c1_a_value_for_every_name() {
    for (circuit, net, behind) in SHORTED {
        let text = format!("t\n{circuit}.ac lin 3 1 3\n");
        for (format, zero) in [("db", ["-inf", "0"]), ("ri", ["0", "0"])] {
            let r = run(&text, &["--ac-format", format]);
            assert_eq!(r.code, 0, "{}", r.err);
            let rows: Vec<Vec<&str>> = r.out.lines().map(|l| l.split(',').collect()).collect();
            assert_eq!(rows.len(), 4);
            // Columns of the signal in the whole table, and alone.
            let part = if format == "db" { "mag_db" } else { "re" };
            let columns = |name: &str| {
                let first = format!("{part}({name})");
                let k = rows[0].iter().position(|n| *n == first);
                let k = k.unwrap_or_else(|| panic!("no {first} in {:?}", rows[0]));
                rows.iter()
                    .map(|r| r[k..k + 2].join(","))
                    .collect::<Vec<_>>()
            };
            for row in &rows {
                assert_eq!(row.len(), rows[0].len(), "{net} {format}");
            }
            assert_eq!(columns(net)[1..], [&*zero.join(","); 3], "{net} {format}");
            for signal in behind {
                let alone = run(&text, &["--ac-format", format, "--save", signal]);
                let want: Vec<&str> = alone
                    .out
                    .lines()
                    .filter_map(|l| l.split_once(',').map(|(_, values)| values))
                    .collect();
                assert_eq!(columns(signal), want, "{signal} {format}");
            }
        }
    }
}

#[test]
fn t311_c2_the_net_itself_and_signals_behind_it() {
    let (circuit, net, _) = SHORTED[0];
    let text = format!(
        "t\n{circuit}.ac lin 3 1 3\n.meas ac net find re({net}) at=2\n\
         .meas ac amps find re(i(x1.lw)) at=2\n"
    );
    let (t, r) = table(&text, &["--ac-format", "ri"]);
    let amps = t.at(2.0, "re(i(x1.lw))");
    assert!(amps > 0.1);
    near(meas_value(&r.err, "amps"), amps, 1e-5);
    assert_eq!(meas_value(&r.err, "net"), 0.0);
    // Alone, in the other order, and in a file.
    let save = format!("i(x1.lw),v({net})");
    let r = run(&text, &["--save", &format!("v({net})")]);
    let want = format!("freq_hz,mag_db({net}),phase_deg({net})\n1,-inf,0\n2,-inf,0\n3,-inf,0\n");
    assert_eq!((r.code, r.out), (0, want));
    let mut s = Scratch::new();
    let csv = s.write("t.csv", "");
    let r = run(&text, &["--ac-format", "ri", "--save", &save, "-o", &csv]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    let file = Table::parse(&std::fs::read_to_string(&csv).expect("file"));
    assert_eq!(file.rows[1].len(), 5);
    assert_eq!(file.complex(2.0, net), Complex::ZERO);
    assert_eq!(file.at(2.0, "re(i(x1.lw))"), amps);
    // Wrong names, as before.
    refused(
        &format!("t\n{circuit}.ac lin 3 1 3\n"),
        &["--save", "v(x1.t_ris)"],
        1,
        "lohuwika: error: --save: unknown signal 'v(x1.t_ris)'",
    );
    refused(
        &text.replace("re(x1.t_rise)", "re(x1.t_ris)"),
        &[],
        1,
        "t.cir:5: error E1000: .meas net: unknown signal 'v(x1.t_ris)'",
    );
}

/// The tables of `.loop` and `.noise` next to such a part.
#[test]
fn t311_loop_and_noise_have_a_value_for_every_name() {
    let (circuit, ..) = SHORTED[0];
    let circuit = circuit.replace("X1 a 0", "R1 a b 1\nVp b c 0\nX1 c 0");
    for (line, option, columns) in [
        (".loop vp\n.ac lin 3 1 3", None, 3),
        (".noise v(b) V1 lin 3 1 3", None, 3),
        (".noise v(b) V1 lin 3 1 3", Some("--noise-detail"), 6),
    ] {
        let (t, _) = table(&format!("t\n{circuit}{line}\n"), option.as_slice());
        assert_eq!(t.rows.len(), 3);
        for row in &t.rows {
            assert_eq!(
                (t.names.len(), row.len()),
                (columns, columns),
                "{:?}",
                t.names
            );
        }
    }
}
