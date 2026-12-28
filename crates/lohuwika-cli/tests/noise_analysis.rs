// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#066: noise analysis `.noise`. Every reference is a formula or a small-signal
//! circuit solved here. C6 at one frequency only needs a test model: unit test of `noise_cmd`.

mod support;

use std::f64::consts::PI;
use support::{broken_links, cli, repo_doc, Run, Scratch, ROOT};

const BOLTZMANN: f64 = 1.380_649e-23;
const CHARGE: f64 = 1.602_176_634e-19;
/// 4 k T at 27 degC.
const THERMAL: f64 = 4.0 * BOLTZMANN * 300.15;
/// Thermal voltage of the models of the engine.
const VT: f64 = 0.025_85;

struct Table {
    names: Vec<String>,
    rows: Vec<Vec<f64>>,
}

impl Table {
    fn column(&self, name: &str) -> usize {
        let k = self.names.iter().position(|n| n == name);
        k.unwrap_or_else(|| panic!("no column {name} in {:?}", self.names))
    }
}

/// `run` of `text`; the file is called `t.cir` in the messages.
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

fn table(text: &str, more: &[&str]) -> (Table, String) {
    let r = run(text, more);
    assert_eq!(r.code, 0, "{}", r.err);
    let mut lines = r.out.lines();
    let head = lines.next().expect("header");
    let row = |l: &str| l.split(',').map(|v| v.parse().expect("number")).collect();
    let t = Table {
        names: head.split(',').map(str::to_owned).collect(),
        rows: lines.map(row).collect(),
    };
    assert!(t.rows.iter().all(|r| r.len() == t.names.len()));
    (t, r.err)
}

/// The noise of the line `integrated output noise: <v> V rms from <f> Hz to <f> Hz`.
fn integrated(err: &str) -> f64 {
    let start = "integrated output noise: ";
    let line = err.lines().find_map(|l| l.strip_prefix(start));
    let line = line.unwrap_or_else(|| panic!("no total in {err}"));
    let (value, rest) = line.split_once(' ').expect("unit");
    assert!(rest.starts_with("V rms from "), "{line}");
    value.parse().expect("number")
}

fn within(got: f64, want: f64, relative: f64) -> bool {
    (got - want).abs() <= relative * want.abs()
}

fn near(got: f64, want: f64, relative: f64) {
    assert!(within(got, want, relative), "{got} for {want}");
}

fn refused(text: &str, more: &[&str], code: i32, message: &str) {
    let r = run(text, more);
    let err = r.err.replace("Run 'lohuwika --help' for usage.\n", "");
    let line = format!("{message}\n");
    assert_eq!(
        (r.code, err.as_str(), r.out.as_str()),
        (code, line.as_str(), "")
    );
}

const RESISTOR: &str = "t\nI1 out 0 0\nR1 out 0 1k\n.noise v(out) I1 dec 1 1 1k\n";

#[test]
fn c1_c8_thermal_noise_of_a_resistor() {
    let (t, err) = table(RESISTOR, &[]);
    assert_eq!(
        t.names,
        ["freq_hz", "onoise_v_per_rthz", "inoise_v_per_rthz"]
    );
    assert_eq!(t.rows.len(), 4);
    for row in &t.rows {
        near(row[1], 4.07e-9, 0.01);
        near(row[1], (THERMAL * 1e3).sqrt(), 1e-9);
        // As a current of the input.
        near(row[2], (THERMAL / 1e3).sqrt(), 1e-8);
    }
    near(integrated(&err), (THERMAL * 1e3 * 999.0).sqrt(), 1e-5);
    assert_eq!(err.lines().count(), 1, "{err}");
}

#[test]
fn c2_c10_noise_of_a_low_pass() {
    let total = |points: u32| {
        let text = format!(
            "t\nV1 in 0 0\nR1 in out 1k\nC1 out 0 1n\n.noise v(out) V1 dec {points} 1 100Meg\n"
        );
        integrated(&table(&text, &[]).1)
    };
    let want = (BOLTZMANN * 300.15 / 1e-9).sqrt();
    near(want, 2.03e-6, 0.005);
    let got = total(10);
    assert!(within(got, want, 0.02), "{got}");
    // A value 10 % too high is found.
    assert!(!within(got * 1.1, want, 0.02));
    // The range ends at 100 MHz: 2 / pi atan(f / fc) of the power.
    let part = 2.0 / PI * lohuwika_math::atan(1e8 * 2.0 * PI * 1e-6);
    near(total(100), want * part.sqrt(), 1e-4);
}

#[test]
fn c3_shot_noise_of_a_diode() {
    let text = "t\nI1 0 d 1m\nD1 d 0 dx\n.model dx D(n=1)\n.noise v(d) I1 lin 1 1k 1k\n";
    let (t, _) = table(text, &[]);
    near(t.rows[0][1], 0.463e-9, 0.02);
    near(t.rows[0][1], (2.0 * CHARGE * 1e-3).sqrt() * VT / 1e-3, 1e-6);
    near(t.rows[0][2], (2.0 * CHARGE * 1e-3).sqrt(), 1e-6);
}

/// Common emitter stage: resistors, both shot noises, and the parts of each element.
const STAGE: &str = "t\nVcc vcc 0 12\nVb b 0 dc 0.7 ac 1\nRs b x 1k\nRc vcc c 1k\nQ1 c x 0 q\n\
                     .model q NPN(is=1e-14 bf=200)\n";

#[test]
fn c4_bipolar_stage_with_the_parts() {
    let op = run(&format!("{STAGE}.op\n"), &[]);
    let line = op.out.lines().find(|l| l.starts_with("v(c),"));
    let volts = line.and_then(|l| l.split(',').nth(1)).expect("v(c)");
    let ic = (12.0 - volts.parse::<f64>().expect("number")) / 1e3;
    assert!(ic > 1e-3);
    let (gm, ib) = (ic / VT, ic / 200.0);
    let (rs, rc) = (1e3, 1e3);
    let base = 1.0 / (1.0 / rs + gm / 200.0);
    let gain = gm * base / rs * rc;
    // V^2/Hz at the collector.
    let of_rs = THERMAL / rs * (base * gm * rc) * (base * gm * rc);
    let of_rc = THERMAL * rc;
    let shot = |amps: f64| 2.0 * CHARGE * amps;
    let of_q1 = shot(ib) * (base * gm * rc) * (base * gm * rc) + shot(ic) * rc * rc;
    let text = format!("{STAGE}.noise v(c) Vb dec 2 10 1k\n");
    let (t, _) = table(&text, &["--noise-detail"]);
    assert_eq!(
        t.names[3..],
        ["rs", "rc", "q1"].map(|n| format!("onoise_v_per_rthz({n})"))
    );
    for row in &t.rows {
        for (got, want) in row[3..].iter().zip([of_rs, of_rc, of_q1]) {
            near(*got, want.sqrt(), 1e-4);
        }
        near(row[1], (of_rs + of_rc + of_q1).sqrt(), 1e-4);
        near(row[2], row[1] / gain, 1e-4);
        // The powers of the parts give the whole.
        let sum: f64 = row[3..].iter().map(|v| v * v).sum();
        near(sum, row[1] * row[1], 1e-3);
        near(sum, row[1] * row[1], 1e-10);
    }
    // The other columns are the same without the option.
    let (plain, _) = table(&text, &[]);
    assert_eq!(plain.names.len(), 3);
    for (a, b) in plain.rows.iter().zip(&t.rows) {
        assert_eq!(a[..], b[..3]);
    }
}

/// The base resistance is a part of its transistor.
#[test]
fn series_resistance_counts_for_its_element() {
    let with = STAGE.replace("bf=200", "bf=200 rb=1k");
    let (t, _) = table(
        &format!("{with}.noise v(c) Vb lin 1 1k 1k\n"),
        &["--noise-detail"],
    );
    assert_eq!(t.names.len(), 6, "{:?}", t.names);
    let row = &t.rows[0];
    // As large as Rs and with the same way to the output; the shot noise comes on top.
    assert!(row[t.column("onoise_v_per_rthz(q1)")] > row[3]);
}

#[test]
fn channel_and_flicker_noise_of_a_mosfet() {
    // Saturation: Id = 1 mA, gm = 2 mS, without lambda.
    let stage = |kind: &str, sign: &str, noise: &str| {
        format!(
            "t\nVdd vdd 0 {sign}10\nVg g 0 dc {sign}2 ac 1\nRd vdd d 2k\nM1 d g 0 0 m\n\
             .model m {kind}(kp=2m vto={sign}1 {noise})\n.noise v(d) Vg dec 1 1 1Meg\n"
        )
    };
    let (gm, rd) = (2e-3, 2e3);
    for (kind, sign) in [("NMOS", ""), ("PMOS", "-")] {
        for (noise, kf, af) in [
            ("", 0.0, 1.0),
            ("kf=1e-15", 1e-15, 1.0),
            ("kf=1e-13 af=1.5", 1e-13, 1.5),
        ] {
            let (t, _) = table(&stage(kind, sign, noise), &["--noise-detail"]);
            assert_eq!(t.rows.len(), 7);
            for row in &t.rows {
                let flicker = kf * lohuwika_math::powf(1e-3, af) / row[0];
                let m1 = (THERMAL * 2.0 / 3.0 * gm + flicker) * rd * rd;
                near(row[4], m1.sqrt(), 1e-6);
                near(row[1], (m1 + THERMAL * rd).sqrt(), 1e-6);
                near(row[2], row[1] / (gm * rd), 1e-6);
            }
        }
    }
    // Without a drain current the channel is a resistor: 1 / (2 mS (5 - 1)).
    let (t, _) = table(
        "t\nVg g 0 5\nI1 d 0 0\nM1 d g 0 0 m\n.model m NMOS(kp=2m vto=1 kf=1e-12)\n\
         .noise v(d) I1 lin 1 1 1\n",
        &[],
    );
    near(t.rows[0][1], (THERMAL * 125.0).sqrt(), 1e-6);
    let message = "t.cir:5: error: m1: kf must not be negative, af must be positive";
    refused(&stage("NMOS", "", "kf=-1"), &[], 1, message);
}

#[test]
fn c5_c9_input_and_first_frequency() {
    let with = |line: &str| format!("t\nI1 out 0 0\nR1 out 0 1k\n{line}\n");
    for name in ["R1", "nothing"] {
        let name_low = name.to_lowercase();
        refused(
            &with(&format!(".noise v(out) {name} dec 1 1 1k")),
            &[],
            1,
            &format!("t.cir:4: error E1170: .noise: '{name_low}' is not an independent source"),
        );
    }
    for start in ["0", "-5"] {
        refused(
            &with(&format!(".noise v(out) I1 dec 1 {start} 1k")),
            &[],
            1,
            "t.cir:4: error E1171: .noise: fstart must be > 0",
        );
    }
}

/// The input does not reach the output, or both halves of a bridge the same.
#[test]
fn c6_no_gain() {
    for (circuit, points) in [
        ("V1 a 0 0\nR9 a 0 1k\nR1 b 0 1k\nR2 c 0 1k", 4),
        ("V1 a 0 0\nR1 a b 1k\nR2 b 0 3k\nR3 a c 1k\nR4 c 0 3k", 4),
    ] {
        let r = run(&format!("t\n{circuit}\n.noise v(b,c) V1 dec 1 1 1k\n"), &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(
            r.out.lines().filter(|l| l.ends_with(",inf")).count(),
            points
        );
        let notice = "notice: .noise: no gain from v1 to the output at 4 of 4 frequencies, first \
                      at 1 Hz: inoise is inf there\n";
        assert!(r.err.starts_with(notice), "{}", r.err);
    }
}

#[test]
fn c7_capacitors_and_inductors_have_no_noise() {
    let (t, err) = table(
        "t\nV1 in 0 0\nL1 in out 1m\nC1 out 0 1n\nC2 in out 2n\n.noise v(out) V1 dec 3 1 1k\n",
        &["--noise-detail"],
    );
    assert_eq!(t.names.len(), 3);
    assert_eq!(t.rows.len(), 10);
    assert!(t.rows.iter().all(|r| r[1..] == [0.0, 0.0]), "{:?}", t.rows);
    assert_eq!(integrated(&err), 0.0);
}

/// Noise of a voltage between two nets, against the bridge solved by hand.
#[test]
fn differential_output() {
    let (t, _) = table(
        "t\nV1 a 0 0\nR1 a b 1k\nR2 b 0 3k\nR3 a c 2k\nR4 c 0 2k\n.noise v(b,c) V1 lin 1 1 1\n",
        &[],
    );
    // Both sides on their own: 1k || 3k and 2k || 2k.
    let want = (THERMAL * (750.0 + 1000.0)).sqrt();
    near(t.rows[0][1], want, 1e-9);
    near(t.rows[0][2], want / 0.25, 1e-9);
}

#[test]
fn temperature_of_the_thermal_noise() {
    let text = format!("{RESISTOR}.temp 127\n");
    let (t, err) = table(&text, &[]);
    near(t.rows[0][1], (4.0 * BOLTZMANN * 400.15 * 1e3).sqrt(), 1e-9);
    let notice =
        "t.cir:5: notice: .temp: only the thermal noise depends on it, the operating point \
                  does not\n";
    assert!(err.starts_with(notice), "{err}");
    let with = |more: &str| format!("{RESISTOR}{more}\n");
    let error = |line: usize, text: &str| format!("t.cir:{line}: error: .temp: {text}");
    let one = error(5, "expected one temperature in degC");
    refused(&with(".temp"), &[], 1, &one);
    refused(&with(".temp 25 50"), &[], 1, &one);
    refused(
        &with(".temp -273.15"),
        &[],
        1,
        &error(5, "must be above -273.15"),
    );
    refused(
        &with(".temp 25\n.temp 50"),
        &[],
        1,
        &error(6, "only one line (first in line 5)"),
    );
    // Without .noise as before.
    let text = "t\nV1 a 0 1\nR1 a 0 1k\n.temp 50\n.tran 1u 1m\n";
    let message = error(4, "directive not supported by lohuwika run");
    refused(text, &[], 1, &message);
}

/// Amplifier with gain 11 around the op-amp of the library, which has no noise itself.
#[test]
fn op_amp_with_noisy_resistors() {
    let text = "t\nVp vp 0 15\nVn vn 0 -15\nV1 in 0 0\nRs in p 5k\nRg n 0 1k\nRf out n 10k\n\
                XU1 p n out vp vn generic_opamp\n.noise v(out) V1 lin 1 10 10\n";
    let (t, err) = table(text, &["--noise-detail"]);
    let want = THERMAL * (5e3 * 121.0 + 1e3 * 100.0 + 10e3);
    near(t.rows[0][1], want.sqrt(), 5e-3);
    near(t.rows[0][2], want.sqrt() / 11.0, 5e-3);
    let notice = "t.cir:9: notice: .noise: library parts only have the noise of their resistors, \
                  diodes, transistors and switches, an op-amp has no input noise\n";
    assert!(err.starts_with(notice), "{err}");
}

#[test]
fn noise_sources_of_parts_are_named() {
    let lib = format!("{ROOT}/crates/lohuwika-cli/tests/data/loads/noise");
    let text = "t\nV1 a 0 0\nX1 a b generic_test_noise\nR1 b 0 1k\n.noise v(b) V1 lin 1 1k 1k\n";
    let (_, err) = table(text, &["--library", &lib]);
    let notice = "t.cir:5: notice: .noise: without the noise sources x1.noise\n";
    assert!(err.starts_with(notice), "{err}");
}

#[test]
fn switch_and_diode_without_a_current() {
    // Closed: 10 Ohm. The other half of the output comes from R1.
    let (t, _) = table(
        "t\nVc c 0 5\nI1 a 0 0\nS1 a 0 c 0 sw\nR1 a 0 10\n.model sw sw(vt=2.5 ron=10)\n\
         .noise v(a) I1 lin 1 1 1\n",
        &["--noise-detail"],
    );
    near(t.rows[0][1], (THERMAL * 5.0).sqrt(), 1e-9);
    assert_eq!(t.rows[0][3], t.rows[0][4]);
    let (t, _) = table(
        "t\nI1 d 0 0\nD1 d 0 dx\nR1 d 0 1k\n.model dx D\n.noise v(d) I1 lin 1 1 1\n",
        &["--noise-detail"],
    );
    assert_eq!(t.rows[0][t.column("onoise_v_per_rthz(d1)")], 0.0);
}

#[test]
fn malformed_lines() {
    let with = |line: &str| format!("t\nI1 out 0 0\nR1 out 0 1k\n{line}\n");
    let one = |line: &str, message: &str| {
        refused(&with(line), &[], 1, &format!("t.cir:4: error{message}"));
    };
    let syntax =
        ": .noise: expected v(<out>[,<ref>]) <source> dec|oct|lin <points> <fstart> <fstop>";
    for line in [
        ".noise",
        ".noise out I1 dec 1 1 1k",
        ".noise i(I1) I1 dec 1 1 1k",
        ".noise v() I1 dec 1 1 1k",
        ".noise v(out,0,0) I1 dec 1 1 1k",
        ".noise v(out)",
        ".noise v(out) I1",
        ".noise v(out) I1 dec 1 1",
        ".noise v(out) I1 log 1 1 1k",
        ".noise v(out) I1 dec 1 1 1k 5",
    ] {
        one(line, syntax);
    }
    one(
        ".noise v(out) I1 dec 0 1 1k",
        ": .noise: points must be a whole number from 1",
    );
    one(
        ".noise v(out) I1 dec 1 10 1",
        ": .noise: needs 0 < fstart <= fstop",
    );
    one(
        ".noise v(out) I1 lin 2e6 1 10",
        ": .noise gives 2000000 points, limit 1000000",
    );
    one(
        ".noise v(out) I1 dec 1 x 10",
        ": .noise fstart: invalid number 'x'",
    );
    one(
        ".noise v(out,no) I1 dec 1 1 10",
        " E1000: .noise: unknown signal 'v(out,no)'",
    );
    let two = |more: &str, line: usize, message: &str| {
        let text = format!("{RESISTOR}{more}\n");
        refused(&text, &[], 1, &format!("t.cir:{line}: error: {message}"));
    };
    two(
        ".noise v(out) I1 dec 1 1 1k",
        5,
        ".noise: only one line (first in line 4)",
    );
    for (line, name) in [
        (".tran 1u 1m", ".tran"),
        (".ac dec 1 1 10", ".ac"),
        (".dc I1 0 1 1", ".dc"),
    ] {
        let message = format!(".noise: not together with {name} in one netlist");
        two(line, 4, &message);
    }
    two(
        ".meas ac m max mag_db(out)",
        5,
        ".meas: not together with .noise",
    );
    two(".fft v(out)", 5, ".fft: not together with .noise");
}

#[test]
fn options_and_files() {
    for (more, option) in [
        (&["--format", "bin", "-o", "x.bin"][..], "--format bin"),
        (&["--thin", "0.1"], "--thin"),
        (&["--save", "v(out)"], "--save"),
    ] {
        let message = format!("lohuwika: error: {option} cannot be used with .noise");
        refused(RESISTOR, more, 2, &message);
    }
    let ac = "t\nV1 a 0 ac 1\nR1 a 0 1k\n.ac dec 1 1 10\n";
    refused(
        ac,
        &["--noise-detail"],
        2,
        "lohuwika: error: --noise-detail needs a .noise analysis",
    );
    refused(
        RESISTOR,
        &["--ac-format", "ri"],
        2,
        "lohuwika: error: --ac-format needs a .ac analysis",
    );
    let r = run(&format!("{RESISTOR}.save v(out)\n"), &["--record", "none"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""));
    let notice = "t.cir:5: notice: .save and .probe have no effect with .noise\n";
    assert!(r.err.starts_with(notice), "{}", r.err);
    let mut s = Scratch::new();
    let f = s.write("t.cir", RESISTOR);
    let [csv, missing] =
        ["out.csv", "no/such/out.csv"].map(|n| s.path(n).to_string_lossy().into_owned());
    let r = cli(&["run", &f, "-o", &csv]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let text = std::fs::read_to_string(&csv).expect("table");
    assert_eq!(text, run(RESISTOR, &[]).out);
    let r = cli(&["run", &f, "-o", &missing]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains(&missing), "{}", r.err);
}

#[test]
fn links_of_the_page() {
    let (doc, base) = repo_doc("docs/api/noise-analysis.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("](ac-analysis.md", "](no-such-page.md", 1);
    assert_eq!(broken_links(&bad, &base), ["no-such-page.md"]);
}

/// LoHuWiKa#327 C3: the output of the op-amp stands at its supply, so nothing comes through.
#[test]
fn t327_c3_a_gain_of_rounding_is_none() {
    let text = "t\nV1 in 0 0\nVp vp 0 5\nVm vm 0 -5\nX1 in m vp vm out generic_opamp\n\
                R1 out m 10k\nR2 m 0 1k\nRl out 0 10k\n.noise v(out) V1 dec 1 10 100k\n";
    let r = run(text, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let rows: Vec<&str> = r.out.lines().skip(1).collect();
    assert_eq!(rows.len(), 5);
    assert!(rows.iter().all(|l| l.ends_with(",inf")), "{rows:?}");
    let notice = "notice: .noise: no gain from v1 to the output at 5 of 5 frequencies, first at \
                  10 Hz: inoise is inf there\n";
    assert!(r.err.contains(notice), "{}", r.err);
}

/// LoHuWiKa#327 C4: real gains of -200 dB and less, also next to large currents and as the
/// difference of two voltages.
#[test]
fn t327_c4_a_gain_of_minus_200_db_stays() {
    for (circuit, output, gain) in [
        ("R1 in out 1G\nR2 out 0 0.1\nR3 in 0 1m", "out", 1e-10),
        (
            "E1 a 0 in 0 1e-5\nR1 a 0 1m\nE2 b 0 a 0 1e-7\nR2 b out 1k",
            "out",
            1e-12,
        ),
        // 1 / (2 pi f R C)
        ("R1 in out 1k\nC1 out 0 159.154943m\nR3 in 0 1", "out", 1e-9),
        (
            "E1 a 0 in 0 1\nE2 b 0 in 0 1.0000000001\nR1 b out 1k",
            "out,a",
            1e-10,
        ),
    ] {
        let text = format!("t\nV1 in 0 0\n{circuit}\n.noise v({output}) V1 lin 1 1Meg 1Meg\n");
        let (t, err) = table(&text, &[]);
        assert!(!err.contains("no gain"), "{circuit}: {err}");
        near(t.rows[0][1] / t.rows[0][2], gain, 1e-4);
    }
}
