// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#079: `lohuwika fit rational`, from the CSV to a run with the written subcircuit.

mod support;

use std::f64::consts::{LN_10, PI};
use std::fmt::Write as _;
use std::fs;
use std::sync::OnceLock;

use lohuwika_libformat::toml::Node;
use lohuwika_math::linalg::Complex;
use serde_json::{json, Value};
use support::{broken_links, cli, meas_value, repo_doc, Run, Scratch, Table};

fn real(v: f64) -> Complex {
    Complex::new(v, 0.0)
}

fn parallel(a: Complex, b: Complex) -> Complex {
    a * b / (a + b)
}

/// `n` frequencies in Hz, equal steps of the logarithm.
fn sweep(low: f64, high: f64, n: usize) -> Vec<f64> {
    let turn = lohuwika_math::ln(high / low) / (n - 1) as f64;
    let at = |k: usize| low * lohuwika_math::exp(turn * k as f64);
    (0..n).map(at).collect()
}

/// CSV `freq_hz,re,im` of `h(s)`.
fn cartesian(freqs: &[f64], mut h: impl FnMut(Complex) -> Complex) -> String {
    let mut text = "freq_hz,re,im\n".to_owned();
    for f in freqs {
        let z = h(Complex::new(0.0, 2.0 * PI * f));
        writeln!(text, "{f:e},{:e},{:e}", z.re, z.im).expect("text");
    }
    text
}

/// CSV `freq_hz,mag_db,phase_deg` of `h(s)`.
fn polar(freqs: &[f64], h: impl Fn(Complex) -> Complex) -> String {
    let mut text = "freq_hz,mag_db,phase_deg\n".to_owned();
    for f in freqs {
        let z = h(Complex::new(0.0, 2.0 * PI * f));
        let db = 20.0 * lohuwika_math::ln(z.abs()) / LN_10;
        let degrees = 2.0 * lohuwika_math::atan(z.im / (z.abs() + z.re)) * 180.0 / PI;
        writeln!(text, "{f:e},{db:e},{degrees:e}").expect("text");
    }
    text
}

/// Poles -2000, -4e6 and -1e4 +- 2e5j rad/s. The pair alone is not passive.
fn four_poles(s: Complex) -> Complex {
    let pair = Complex::new(-1e4, 2e5);
    let residue = Complex::new(3e5, -2e4);
    real(5e4) / (s + real(2e3))
        + real(8e7) / (s + real(4e6))
        + residue / (s - pair)
        + residue.conj() / (s - pair.conj())
        + real(0.5)
}

/// 10 uF with 5 mOhm and 1 nH.
fn capacitor(s: Complex) -> Complex {
    real(1.0) / s.scale(10e-6) + real(5e-3) + s.scale(1e-9)
}

/// The capacitor parallel to 100 nF with 20 mOhm and 0.5 nH, behind 10 Ohm parallel to 1 uH.
fn network(s: Complex) -> Complex {
    let small = real(1.0) / s.scale(100e-9) + real(20e-3) + s.scale(0.5e-9);
    parallel(capacitor(s), small) + parallel(real(10.0), s.scale(1e-6))
}

/// The same network as netlist lines between `a` and 0.
const NETWORK: &str = "Lx a m 1u\nRx a m 10\nC1 m m1 10u\nR1 m1 m2 5m\nL1 m2 0 1n\n\
                       C2 m m3 100n\nR2 m3 m4 20m\nL2 m4 0 0.5n\n";

/// The same numbers in every run, normal distribution.
fn noise(seed: u64) -> impl FnMut() -> Complex {
    let mut r = lohuwika_math::random::Random::new(seed);
    move || Complex::new(r.gauss(), r.gauss())
}

fn fit(file: &str, order: usize, more: &[&str]) -> Run {
    let order = order.to_string();
    cli(&[&["fit", "rational", file, "--order", &order], more].concat())
}

/// Poles of the report: real part and imaginary part >= 0, sorted by size.
fn poles(report: &str) -> Vec<Complex> {
    let list = report
        .lines()
        .skip_while(|l| *l != "poles (rad/s):")
        .skip(1);
    let list = list.take_while(|l| l.starts_with("  ") && !l.contains("left out"));
    let mut poles: Vec<Complex> = list
        .map(|l| {
            let mut parts = l.trim().trim_end_matches('j').split(" +- ");
            let mut next = || parts.next().map_or(0.0, |p| p.parse().expect("number"));
            Complex::new(next(), next())
        })
        .collect();
    poles.sort_by(|a, b| a.abs().total_cmp(&b.abs()));
    poles
}

/// The number after `label` in the report.
fn figure(report: &str, label: &str) -> f64 {
    let rest = report.split(label).nth(1).expect(label);
    let word = rest.split_whitespace().next().expect(label);
    word.parse().expect(label)
}

const FOUR: [Complex; 3] = [
    Complex::new(-2e3, 0.0),
    Complex::new(-1e4, 2e5),
    Complex::new(-4e6, 0.0),
];

fn assert_poles(report: &str, want: &[Complex], tolerance: f64) {
    let got = poles(report);
    assert_eq!(got.len(), want.len(), "{report}");
    for (g, w) in got.iter().zip(want) {
        assert!((*g - *w).abs() < tolerance * w.abs(), "{g:?} {w:?}");
    }
}

#[test]
fn c1_c2_poles_of_a_known_function() {
    let mut dir = Scratch::new();
    let freqs = sweep(10.0, 10e6, 200);
    let a = dir.write("a.csv", &cartesian(&freqs, four_poles));
    let b = dir.write("b.csv", &polar(&freqs, four_poles));
    for file in [&a, &b] {
        let r = fit(file, 4, &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        assert_poles(&r.out, &FOUR, 1e-3);
        assert!(figure(&r.out, "rms error ") < 1e-6, "{}", r.out);
        assert!((figure(&r.out, "constant: ") - 0.5).abs() < 5e-4);
        // Without -o nothing is written.
        assert!(!r.out.contains("written"), "{}", r.out);
    }
}

/// Odd orders, more poles than the curve has, and one too few.
#[test]
fn orders_beside_the_true_one() {
    let mut dir = Scratch::new();
    let freqs = sweep(10.0, 100e6, 200);
    let file = dir.write("z.csv", &cartesian(&freqs, capacitor));
    for order in [1, 3] {
        let r = fit(&file, order, &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        assert!(figure(&r.out, "rms error ") < 1e-4, "{}", r.out);
        let l = figure(&r.out, "factor of s: ");
        assert!((l / 1e-9 - 1.0).abs() < 1e-3, "{l}");
        assert!(r.out.contains("passive: yes\n"), "{}", r.out);
    }
    let file = dir.write("h.csv", &cartesian(&freqs, four_poles));
    let r = fit(&file, 3, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    // The report tells that this model does not follow the curve.
    assert!(figure(&r.out, "rms error ") > 0.1, "{}", r.out);
    // One pole at three points: the smallest problem.
    let file = dir.write("p.csv", &cartesian(&[1.0, 2.0, 3.0], |_| real(4.0)));
    let r = fit(&file, 1, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!((figure(&r.out, "constant: ") - 4.0).abs() < 1e-9);
}

/// C3: `c3_poles_on_the_right_go_to_the_left` in `vector_fit.rs` starts on the right side; here the
/// curve itself has its poles there.
#[test]
fn c3_unstable_curve_gives_a_stable_model() {
    let mut dir = Scratch::new();
    let freqs = sweep(10.0, 10e6, 100);
    let curve = |s: Complex| real(1e5) / (s - real(3e4)) + real(3.0);
    let file = dir.write("u.csv", &cartesian(&freqs, curve));
    let r = fit(&file, 1, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let p = poles(&r.out);
    assert!(p.len() == 1 && p[0].re < 0.0, "{}", r.out);
    assert!(figure(&r.out, "rms error ") > 0.1, "{}", r.out);
}

/// Difference of `v(a)` and `v(b)` over a run, and the largest `v(a)`.
fn compare(dir: &mut Scratch, netlist: &str) -> (f64, f64) {
    let file = dir.write("run.cir", netlist);
    let r = cli(&["run", "--save", "v(a),v(b)", &file]);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{netlist}");
    let t = Table::parse(&r.out);
    assert!(t.col("time").len() > 200);
    let pairs = t.col("v(a)").iter().zip(t.col("v(b)"));
    pairs.fold((0.0, 0.0), |(d, m): (f64, f64), (a, b)| {
        (d.max((a - b).abs()), m.max(a.abs()))
    })
}

/// The whole way: impedance of a circuit, fit, run of the model beside the circuit.
///
/// Tolerance: the integration method gives a linear system the same values in whatever states it
/// is written, and both circuits share the time steps. What stays is the fit (below 1e-6 here) and
/// the limit of the step control and of Newton, `reltol` = 1e-3 of the peak.
#[test]
fn c4_c5_model_beside_the_circuit_in_a_transient() {
    let mut dir = Scratch::new();
    let freqs = sweep(100.0, 500e6, 300);
    let file = dir.write("z.csv", &cartesian(&freqs, network));
    for more in [&["laplace", "--passive"][..], &["rlc"][..]] {
        let form = more[0];
        let model = dir.write("Net-1.cir", "");
        let more = [&["-o", &model, "--form"], more].concat();
        let r = fit(&file, 4, &more);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        assert!(figure(&r.out, "rms error ") < 1e-4, "{}", r.out);
        let text = fs::read_to_string(&model).expect("model");
        assert!(text.contains("\n.subckt net_1 p n\n"), "{text}");
        assert_eq!(text.contains("laplace="), form == "laplace", "{text}");
        for source in [
            "I1 0 a pulse(0 2 0 50n 50n 1u 3u)\nI2 0 b pulse(0 2 0 50n 50n 1u 3u)",
            "V1 in 0 pulse(0 5 0 50n 50n 1u 3u)\nRa in a 0.5\nRb in b 0.5",
        ] {
            let netlist = format!(
                "beside\n.include Net-1.cir\n{source}\n{NETWORK}Xm b 0 net_1\n\
                     .tran 2n 5u 0 2n\n.end\n"
            );
            let (off, peak) = compare(&mut dir, &netlist);
            assert!(peak > 0.5 && off < 1e-3 * peak, "{form}: {off} of {peak}");
        }
        // The comparison sees a resistor that is 1 % off.
        let wrong = NETWORK.replace("Rx a m 10\n", "Rx a m 10.1\n");
        let netlist = format!(
            "wrong\n.include Net-1.cir\nI1 0 a pulse(0 2 0 5n 5n 1u 3u)\n\
                 I2 0 b pulse(0 2 0 5n 5n 1u 3u)\n{wrong}Xm b 0 net_1\n.tran 1n 1u 0 1n\n.end\n"
        );
        let (off, peak) = compare(&mut dir, &netlist);
        assert!(off > 2e-3 * peak, "{off} of {peak}");
    }
}

/// Size of the voltage at the pins of the model in `lines` for a sine of 1 A or 1 V.
fn level(dir: &mut Scratch, lines: &str, f: f64, settle: f64) -> f64 {
    let stop = settle + 5.0 / f;
    let from = stop - 2.0 / f;
    let step = 0.004 / f;
    let netlist = format!(
        "level\n.include m.cir\n{}\n.tran {step} {stop} 0 {step}\n\
         .meas tran pp pp v(out) from={from} to={stop}\n.end\n",
        lines.replace("{f}", &f.to_string())
    );
    let file = dir.write("sine.cir", &netlist);
    let r = cli(&["run", "--record", "none", &file]);
    assert_eq!(r.code, 0, "{}", r.err);
    meas_value(&r.err, "pp") / 2.0
}

/// C4 and C5 against the data themselves: sines through the model. The function needs negative
/// values, so the RLC form has controlled sources.
#[test]
fn c4_c5_sines_match_the_data() {
    let mut dir = Scratch::new();
    let freqs = sweep(10.0, 10e6, 200);
    let file = dir.write("h.csv", &cartesian(&freqs, four_poles));
    let model = dir.write("m.cir", "");
    let impedance = "I1 0 out sin(0 1 {f})\nXm out 0 m";
    let transfer = "V1 in 0 sin(0 1 {f})\nXm out 0 in 0 m\nR1 out 0 1k";
    for (more, lines) in [
        (["--form", "laplace"], impedance),
        (["--form", "rlc"], impedance),
        (["--kind", "transfer"], transfer),
    ] {
        let r = fit(&file, 4, &[&["-o", &model], &more[..]].concat());
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        assert_eq!(r.out.contains("passive"), more[0] == "--form", "{}", r.out);
        if more[1] == "rlc" {
            let line = "rlc: 1 of 3 parts need controlled sources\n";
            assert!(r.out.contains(line), "{}", r.out);
        }
        let mut sum = 0.0;
        let points = [3e3, 20e3, 32e3, 100e3, 2e6];
        for f in points {
            // The slowest pole has 0.5 ms.
            let got = level(&mut dir, lines, f, 5e-3_f64.min(100.0 / f));
            let want = four_poles(Complex::new(0.0, 2.0 * PI * f)).abs();
            let db = 20.0 * lohuwika_math::ln(got / want) / LN_10;
            sum += db * db;
        }
        let rms = (sum / points.len() as f64).sqrt();
        assert!(rms < 0.1, "{more:?}: {rms} dB");
    }
}

/// A skin effect grows with the root of the frequency: only R and L, no controlled source.
#[test]
fn c5_rlc_of_a_rising_resistance_has_only_positive_parts() {
    let mut dir = Scratch::new();
    let freqs = sweep(10.0, 10e6, 150);
    // Three steps of the resistance, 10 mOhm at 0 Hz.
    let curve = |s: Complex| {
        real(10e-3)
            + parallel(real(50e-3), s.scale(1e-6))
            + parallel(real(200e-3), s.scale(400e-9))
            + parallel(real(1.0), s.scale(200e-9))
            + s.scale(5e-9)
    };
    let file = dir.write("skin.csv", &cartesian(&freqs, curve));
    let model = dir.write("skin.cir", "");
    let r = fit(&file, 3, &["--form", "rlc", "-o", &model]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r
        .out
        .contains("rlc: 0 of 3 parts need controlled sources\n"));
    let text = fs::read_to_string(&model).expect("model");
    let first = |l: &&str| !l.starts_with(['*', '.']);
    let kinds: String = text
        .lines()
        .filter(first)
        .filter_map(|l| l.chars().next())
        .collect();
    assert_eq!(kinds.len(), 8, "{text}");
    assert!(!kinds.contains(['E', 'G', 'C']), "{text}");
    let netlist = "skin\n.include skin.cir\nI1 0 a pulse(0 1 0 1u 1u 20u 50u)\n\
                   I2 0 b pulse(0 1 0 1u 1u 20u 50u)\nR0 a a1 10m\nR1 a1 a2 50m\nL1 a1 a2 1u\n\
                   R2 a2 a3 200m\nL2 a2 a3 400n\nR3 a3 a4 1\nL3 a3 a4 200n\nL4 a4 0 5n\n\
                   Xm b 0 skin\n.tran 50n 100u 0 50n\n.end\n";
    let (off, peak) = compare(&mut dir, netlist);
    assert!(peak > 0.1 && off < 1e-3 * peak, "{off} of {peak}");
}

/// Real part of the written `laplace=` model, checked with the numbers in the report.
fn lowest(report: &str) -> f64 {
    figure(report, " Hz: lowest ")
}

#[test]
fn c6_passive_model_of_a_capacitor() {
    let mut dir = Scratch::new();
    let freqs = sweep(100.0, 100e6, 200);
    let mut next = noise(1);
    for part in [0.0, 0.02, 0.1] {
        let curve = |s| capacitor(s) * (real(1.0) + next().scale(part));
        let file = dir.write("c.csv", &cartesian(&freqs, curve));
        for order in ["1", "4", "7"] {
            let r = cli(&["fit", "rational", &file, "--order", order, "--passive"]);
            assert_eq!((r.code, r.err.as_str()), (0, ""));
            assert!(r.out.contains("\npassive: yes\n"), "{}", r.out);
            assert!(lowest(&r.out) >= 0.0, "{}", r.out);
        }
    }
}

const NOT_PASSIVE: &str =
    "warning: the model is not passive, a run with it can grow without end; use --passive\n";

#[test]
fn c7_model_that_is_not_passive_is_reported() {
    let mut dir = Scratch::new();
    let freqs = sweep(100.0, 100e6, 200);
    let mut next = noise(6);
    let curve = |s| capacitor(s) * (real(1.0) + next().scale(0.2));
    let file = dir.write("c.csv", &cartesian(&freqs, curve));
    let model = dir.write("c.cir", "");
    let r = fit(&file, 5, &["-o", &model]);
    assert_eq!((r.code, r.err.as_str()), (0, NOT_PASSIVE));
    assert!(r.out.contains("\npassive: no\n"), "{}", r.out);
    assert!(lowest(&r.out) < 0.0, "{}", r.out);
    let text = fs::read_to_string(&model).expect("model");
    assert!(text.contains("* passive: no\n"), "{text}");
    let before = figure(&r.out, "rms error ");
    // The same data with --passive: a small change is enough.
    let r = fit(&file, 5, &["-o", &model, "--passive"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r.out.contains("\npassive: yes\n"), "{}", r.out);
    assert!(lowest(&r.out) >= 0.0, "{}", r.out);
    assert!(figure(&r.out, "rms error ") < before + 1.0, "{}", r.out);
    // A negative resistance cannot be fitted passively, but the model is passive.
    let file = dir.write("n.csv", &cartesian(&freqs, |_| real(-5.0)));
    let r = fit(&file, 2, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, NOT_PASSIVE));
    let r = fit(&file, 2, &["--passive"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r.out.contains("\npassive: yes\n"), "{}", r.out);
    assert!(figure(&r.out, "largest phase error ") > 90.0, "{}", r.out);
}

/// Fewer than 3 points per pole, frequencies that do not rise, damaged data. Nothing is written.
#[test]
fn c8_c9_wrong_data() {
    let mut dir = Scratch::new();
    let model = dir.path("m.cir");
    let output = model.to_string_lossy().into_owned();
    let points = |n: usize| cartesian(&sweep(1.0, 1e3, n), |_| real(1.0));
    let head = "expected the header 'freq_hz,re,im' or 'freq_hz,mag_db,phase_deg'";
    let lines = |code: &str, line: usize, what: &str| format!("{code}: @ line {line}: {what}");
    for (text, want) in [
        (
            points(5),
            "E1130: fit: 5 points too few for order 4 (need 12)".to_owned(),
        ),
        (
            points(11),
            "E1130: fit: 11 points too few for order 4 (need 12)".to_owned(),
        ),
        (
            "freq_hz,re,im\n".to_owned(),
            "E1130: fit: 0 points too few for order 4 (need 12)".to_owned(),
        ),
        (
            "freq_hz,re,im\n10,1,0\n30,1,0\n20,1,0\n".to_owned(),
            lines("E1131", 4, "frequency not increasing"),
        ),
        (
            "freq_hz,re,im\n10,1,0\n10,1,0\n".to_owned(),
            lines("E1131", 3, "frequency not increasing"),
        ),
        ("f,re,im\n10,1,0\n".to_owned(), lines("E1132", 1, head)),
        (String::new(), lines("E1132", 1, head)),
        (
            "freq_hz,re,im\n10,1,0\n20,1\n".to_owned(),
            lines("E1132", 3, "expected 3 values, found 2"),
        ),
        (
            "freq_hz,re,im\n10,1,0\n20,1,abc\n".to_owned(),
            lines("E1132", 3, "'abc' is not a finite number"),
        ),
        (
            "freq_hz,re,im\n0,1,0\n".to_owned(),
            lines("E1132", 2, "frequency must be above 0"),
        ),
        (
            "freq_hz,re,im\n-1,1,0\n".to_owned(),
            lines("E1132", 2, "frequency must be above 0"),
        ),
        // All values 0.
        (
            cartesian(&sweep(1.0, 1e3, 20), |_| real(0.0)),
            lines("E1132", 2, "the value is 0 and has no level in dB"),
        ),
    ] {
        let file = dir.write("d.csv", &text);
        let r = fit(&file, 4, &["-o", &output]);
        let want = format!("error {}\n", want.replace('@', &file));
        assert_eq!((r.code, r.err, r.out.as_str()), (1, want, ""));
        assert!(!model.exists());
    }
    // 12 points are enough.
    let file = dir.write("d.csv", &points(12));
    assert_eq!(fit(&file, 4, &[]).code, 0);
}

#[test]
fn output_equal_to_the_input_is_refused() {
    let mut dir = Scratch::new();
    let text = cartesian(&sweep(10.0, 1e6, 30), capacitor);
    let file = dir.write("z.csv", &text);
    let other = dir.path(".").join("z.csv").to_string_lossy().into_owned();
    for output in [&file, &other] {
        let r = fit(&file, 1, &["-o", output]);
        let want = format!("error E1133: fit: output '{output}' is the input file\n");
        assert_eq!((r.code, r.err, r.out.as_str()), (1, want, ""));
        assert_eq!(fs::read_to_string(&file).expect("input"), text);
    }
    // Another file that exists is replaced.
    let model = dir.write("z.cir", "old");
    let r = fit(&file, 1, &["-o", &model]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r
        .out
        .ends_with(&format!("subcircuit 'z' written to '{model}'\n")));
    let model = fs::read_to_string(&model).expect("model");
    assert!(model.starts_with("* ") && model.ends_with("\n.ends z\n"));
}

/// A hard link is the input under another name; without an input file the text is another one.
#[cfg(unix)]
#[test]
fn output_that_is_a_hard_link_to_the_input_is_refused() {
    let mut dir = Scratch::new();
    let text = cartesian(&sweep(10.0, 1e6, 30), capacitor);
    let file = dir.write("z.csv", &text);
    let link = dir.path("link.cir").to_string_lossy().into_owned();
    std::fs::hard_link(&file, &link).expect("link");
    let r = fit(&file, 1, &["-o", &link]);
    let want = format!("error E1133: fit: output '{link}' is the input file\n");
    assert_eq!((r.code, r.err), (1, want));
    assert_eq!(std::fs::read_to_string(&file).expect("input"), text);
    let none = dir.path("none.csv").to_string_lossy().into_owned();
    let r = fit(&none, 1, &["-o", &none]);
    assert!(r.code == 1 && r.err.contains("cannot read"), "{}", r.err);
}

#[test]
fn files_that_cannot_be_read_or_written() {
    let mut dir = Scratch::new();
    let r = fit("no-such-file.csv", 1, &[]);
    let start = "lohuwika: error: cannot read 'no-such-file.csv': ";
    assert!(r.code == 1 && r.err.starts_with(start), "{}", r.err);
    let file = dir.write("z.csv", &cartesian(&sweep(10.0, 1e6, 30), capacitor));
    let output = dir.path("no").join("m.cir").to_string_lossy().into_owned();
    let r = fit(&file, 1, &["-o", &output]);
    let start = format!("lohuwika: error: cannot write '{output}': ");
    assert!(r.code == 1 && r.err.starts_with(&start), "{}", r.err);
    assert_eq!(r.out, "");
}

/// Random values have no poles: the steps never settle. The best model is written all the same.
#[test]
fn fit_that_does_not_converge_warns_and_writes() {
    let mut dir = Scratch::new();
    let mut next = noise(4);
    let file = dir.write("r.csv", &cartesian(&sweep(10.0, 1e8, 40), |_| next()));
    let model = dir.write("r.cir", "");
    let r = fit(&file, 8, &["-o", &model, "--kind", "transfer"]);
    assert_eq!(r.code, 0);
    assert!(r.out.contains(", 50 iterations\n"), "{}", r.out);
    let e = r.out.split("rms error ").nth(1).expect("error");
    let e = e.split(' ').next().expect("error");
    let want = format!("warning: fit did not converge; rms error {e} dB\n");
    assert_eq!(r.err, want);
    let text = fs::read_to_string(&model).expect("model");
    assert!(text.contains(".subckt r outp outn inp inn\n"), "{text}");
}

#[test]
fn wrong_command_lines() {
    let order = "option --order needs a whole number from 1 to 100";
    for (args, want) in [
        (&["fit"][..], "fit needs a method: rational"),
        (&["fit", "poly"], "unknown fit 'poly'"),
        (&["fit", "rational"], "fit rational needs a CSV file"),
        (
            &["fit", "rational", "a.csv"],
            "fit rational needs --order <n>",
        ),
        (&["fit", "rational", "a", "--order"], order),
        (&["fit", "rational", "a", "--order", "0"], order),
        (&["fit", "rational", "a", "--order", "-1"], order),
        (&["fit", "rational", "a", "--order", "2.5"], order),
        (&["fit", "rational", "a", "--order", "101"], order),
        (&["fit", "rational", "a", "b"], "unexpected argument 'b'"),
        (
            &["fit", "rational", "a", "--orders", "1"],
            "unknown option '--orders'",
        ),
        (
            &["fit", "rational", "a", "-o"],
            "option -o needs a file name",
        ),
        (
            &["fit", "rational", "a", "--output"],
            "option --output needs a file name",
        ),
        (
            &["fit", "rational", "a", "--form", "rc"],
            "option --form needs laplace or rlc",
        ),
        (
            &["fit", "rational", "a", "--kind", "y"],
            "option --kind needs impedance or transfer",
        ),
        (
            &[
                "fit",
                "rational",
                "a",
                "--order",
                "1",
                "--kind",
                "transfer",
                "--passive",
            ],
            "option --passive is only for an impedance, not for --kind transfer",
        ),
        (
            &[
                "fit", "rational", "a", "--order", "1", "--kind", "transfer", "--form", "rlc",
            ],
            "option --form rlc is only for an impedance, not for --kind transfer",
        ),
    ] {
        let r = cli(args);
        let want = format!("lohuwika: error: {want}\nRun 'lohuwika --help' for usage.\n");
        assert_eq!((r.code, r.err), (2, want), "{args:?}");
    }
}

/// The order and frequencies where one polynomial would have lost its digits.
#[test]
fn high_order_at_high_frequencies_keeps_its_accuracy() {
    let mut dir = Scratch::new();
    // 15 lossy resonances from 1 MHz to 3 GHz in series, 30 poles.
    let mut lines = String::new();
    let mut parts = Vec::new();
    for k in 0..15 {
        let f = 1e6 * lohuwika_math::powf(1.77, f64::from(k));
        let (l, c, r) = (5.0 / (2.0 * PI * f), 0.2 / (2.0 * PI * f), 60.0);
        writeln!(
            lines,
            "L{k} n{k} n{0} {l:e}\nC{k} n{k} n{0} {c:e}\nR{k} n{k} n{0} {r}",
            k + 1
        )
        .expect("text");
        parts.push((l, c, r));
    }
    let lines = lines.replace("n0 ", "a ").replace("n15 ", "0 ");
    let curve = |s: Complex| {
        parts.iter().fold(real(0.0), |z, &(l, c, r)| {
            z + real(1.0) / (real(1.0 / r) + s.scale(c) + real(1.0) / s.scale(l))
        })
    };
    let file = dir.write("z.csv", &cartesian(&sweep(1e5, 20e9, 600), curve));
    for form in ["laplace", "rlc"] {
        let model = dir.write("high.cir", "");
        let r = fit(&file, 30, &["-o", &model, "--form", form]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        assert!(figure(&r.out, "max error ") < 1e-6, "{}", r.out);
        let netlist = format!(
            "high\n.include high.cir\nI1 0 a pulse(0 1 0 1n 1n 50n 300n)\n\
             I2 0 b pulse(0 1 0 1n 1n 50n 300n)\n{lines}Xm b 0 high\n.tran 100p 100n 0 100p\n.end\n"
        );
        let (off, peak) = compare(&mut dir, &netlist);
        assert!(peak > 1.0 && off < 1e-3 * peak, "{form}: {off} of {peak}");
    }
}

#[test]
fn c10_c11_links_of_the_docs() {
    let (text, base) = repo_doc("docs/api/fit-rational.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let broken = text.replace("](laplace.md", "](laplacian.md");
    assert_ne!(broken, text);
    let found = broken_links(&broken, &base);
    assert!(found.iter().all(|l| l == "laplacian.md") && !found.is_empty());
}

// `lohuwika fit <netlist>` (LoHuWiKa#013): `fit013_cNN` is check CNN of the ticket.

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/fit");
/// Values of `motor.cir`.
const TRUTH: [f64; 3] = [3.3, 0.021, 2.2e-5];
const MOTOR_TARGETS: [&str; 4] = [
    "--target",
    "i(X1.Lw)=current",
    "--target",
    "v(X1.omega)=speed",
];
const MOTOR_PARAMS: [&str; 6] = [
    "--param",
    "X1.r_winding",
    "--param",
    "X1.k_e",
    "--param",
    "X1.inertia",
];

fn data(name: &str) -> String {
    format!("{DATA}/{name}")
}

fn library() -> String {
    format!("{}/library", support::ROOT)
}

/// `lohuwika fit <netlist>` with the shipped library.
fn fit_motor(netlist: &str, measurement: &str, more: &[&str]) -> Run {
    let (library, netlist) = (library(), netlist.to_owned());
    let head = ["fit", &netlist, "--library", &library, "--measurement"];
    cli(&[&head, &[measurement][..], more].concat())
}

/// The command of C1 with `more`, and its report.
fn motor(measurement: &str, more: &[&str]) -> (Run, Value) {
    let dir = Scratch::new();
    let report = dir.path("report.json").to_string_lossy().into_owned();
    let args = [&MOTOR_PARAMS, &MOTOR_TARGETS[..], more, &["-o", &report]].concat();
    let r = fit_motor(&data("motor_fit.cir"), &data(measurement), &args);
    let json = json_file(&report);
    let _ = fs::remove_file(&report);
    (r, json)
}

fn json_file(path: &str) -> Value {
    let text = fs::read_to_string(path).expect("report");
    serde_json::from_str(&text).expect("JSON")
}

/// The run of C1, made once.
fn clean() -> &'static (Run, Value) {
    static RUN: OnceLock<(Run, Value)> = OnceLock::new();
    RUN.get_or_init(|| motor("measurement_clean.csv", &[]))
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

fn assert_near(got: f64, want: f64, tolerance: f64) {
    let far = (got - want).abs() > tolerance * want.abs();
    assert!(!far, "{got} instead of {want}");
}

/// The fit fails with exactly this line and exit code 1.
fn assert_refused(r: &Run, want: &str) {
    assert_eq!((r.code, r.err.as_str()), (1, format!("{want}\n").as_str()));
}

/// One resistor of the test library at a 1 A sine current source, so `v(a)` is linear in it.
const OHM: &str = "resistor\nI1 0 a sin(0 1 10)\n{X1}\n.tran 100u 0.1 0 100u\n.end\n";

/// 200 points over 0.1 s of `current(t)`-shaped values.
fn curve(column: &str, value: impl Fn(usize, f64) -> f64) -> String {
    let mut text = format!("time[s],{column}\n");
    for k in 0..200 {
        let t = 0.1 * k as f64 / 199.0;
        let i = lohuwika_math::sin(2.0 * PI * 10.0 * t);
        writeln!(text, "{t:e},{:e}", value(k, i)).expect("text");
    }
    text
}

/// Fit of [`OHM`] with `card` as its part, with the test library.
fn fit_ohm(card: &str, measurement: &str, more: &[&str]) -> (Run, Value) {
    let mut dir = Scratch::new();
    let netlist = dir.write("ohm.cir", &OHM.replace("{X1}", card));
    let measured = dir.write("m.csv", measurement);
    let report = dir.path("r.json").to_string_lossy().into_owned();
    let library = data("lib");
    let head = ["fit", &netlist, "--library", &library, "-o", &report];
    let mut r = cli(&[&head, &["--measurement", &measured][..], more].concat());
    for (path, name) in [(&netlist, "ohm.cir"), (&measured, "m.csv")] {
        r.err = r.err.replace(path.as_str(), name);
    }
    let json = fs::read_to_string(&report)
        .map_or(Value::Null, |t| serde_json::from_str(&t).expect("JSON"));
    let _ = fs::remove_file(&report);
    (r, json)
}

/// Current and speed of a DC motor at time `t` after a step of 12 V from rest, the closed solution of
/// `L i' = V - R i - k_e w`, `J w' = k_t i - b w`.
fn motor_formula([r, ke, j]: [f64; 3], t: f64) -> (f64, f64) {
    let (v, l, kt, b) = (12.0, 1e-3, 0.021, 1e-6);
    let end = v * kt / (r * b + kt * ke);
    let half = (r / l + b / j) / 2.0;
    let root = (half * half - (r * b + kt * ke) / (l * j)).sqrt();
    // The slow one without cancellation.
    let fast = -half - root;
    let slow = (r * b + kt * ke) / (l * j) / fast;
    let (es, ef) = (lohuwika_math::exp(slow * t), lohuwika_math::exp(fast * t));
    let w = end * (1.0 - (fast * es - slow * ef) / (fast - slow));
    let slope = -end * fast * slow * (es - ef) / (fast - slow);
    ((j * slope + b * w) / kt, w)
}

/// Measurement of [`motor_formula`] at 200 times.
fn formula_file(values: [f64; 3]) -> String {
    let mut text = "time[ms],current[mA],speed[rpm]\n".to_owned();
    for k in 1..=200 {
        let ms = 2.5 * f64::from(k);
        let (i, w) = motor_formula(values, ms / 1e3);
        writeln!(text, "{ms},{:e},{:e}", i * 1e3, w * 30.0 / PI).expect("text");
    }
    text
}

#[test]
fn fit013_c01_true_values_are_found() {
    let (r, report) = clean();
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    for (k, want) in TRUTH.iter().enumerate() {
        assert_near(number(&report["parameters"][k]["value"]), *want, 0.01);
    }
    for k in 0..2 {
        assert!(number(&report["targets"][k]["nrmse"]) <= 1e-3);
    }
    let head = "fit of 3 parameters to 200 points: converged after ";
    assert!(r.out.starts_with(head), "{}", r.out);
}

/// The measurement does not come from the simulator, and it has other units.
#[test]
fn fit013_measurement_from_the_closed_solution() {
    let mut dir = Scratch::new();
    let m = dir.write("m.csv", &formula_file(TRUTH));
    let args = [&MOTOR_PARAMS[..], &MOTOR_TARGETS].concat();
    let report = dir.path("r.json").to_string_lossy().into_owned();
    let args = [&args[..], &["-o", &report]].concat();
    let r = fit_motor(&data("motor_fit.cir"), &m, &args);
    let json = json_file(&report);
    let _ = fs::remove_file(&report);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    for (k, want) in TRUTH.iter().enumerate() {
        assert_near(number(&json["parameters"][k]["value"]), *want, 0.01);
    }
    for (k, unit) in ["A", "rad/s"].iter().enumerate() {
        assert!(number(&json["targets"][k]["nrmse"]) <= 1e-3, "{json}");
        assert_eq!(json["targets"][k]["unit"], *unit);
    }
}

#[test]
fn fit013_c02_c03_unknown_parameter_and_instance() {
    let fit = |p: &str| {
        let args = [&["--param", p], &MOTOR_TARGETS[..]].concat();
        fit_motor(
            &data("motor_fit.cir"),
            &data("measurement_clean.csv"),
            &args,
        )
    };
    let want = "error[E0290]: unknown parameter 'nothing' for instance 'X1'";
    assert_refused(&fit("X1.nothing"), want);
    assert_refused(&fit("X9.r_winding"), "error[E0290]: unknown instance 'X9'");
}

#[test]
fn fit013_c04_unknown_column_and_probe() {
    let m = data("measurement_clean.csv");
    let fit = |t: &str| {
        let args = [&MOTOR_PARAMS[..], &["--target", t]].concat();
        fit_motor(&data("motor_fit.cir"), &m, &args)
    };
    let want = format!("error[E0292]: measurement column 'wrongcol' not found in '{m}'");
    assert_refused(&fit("v(X1.omega)=wrongcol"), &want);
    let want = "error[E0292]: probe 'v(X1.nothing)' not found";
    assert_refused(&fit("v(X1.nothing)=speed"), want);
}

#[test]
fn fit013_c05_same_input_same_report() {
    let again = motor("measurement_clean.csv", &[]);
    assert_eq!(again.0.out, clean().0.out);
    assert_eq!(again.1.to_string(), clean().1.to_string());
}

#[test]
fn fit013_c06_noise_of_one_percent() {
    let (r, report) = motor("measurement_noisy.csv", &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    for (k, want) in TRUTH.iter().enumerate() {
        let p = &report["parameters"][k];
        assert_near(number(&p["value"]), *want, 0.05);
        // The linear estimate has the right size.
        let error = (number(&p["value"]) - want).abs();
        assert!(error < 5.0 * number(&p["std_err"]), "{p}");
    }
    for k in 0..2 {
        let nrmse = number(&report["targets"][k]["nrmse"]);
        assert!((0.005..=0.02).contains(&nrmse), "{nrmse}");
    }
}

/// Fit of the motor with `r_winding` in `card` and the bounds `bounds` to `measurement`.
fn bounded(card: &str, bounds: &str, measurement: &str) -> (Run, Value) {
    let mut dir = Scratch::new();
    let text = fs::read_to_string(data("motor_fit.cir")).expect("netlist");
    let text = text.replace("generic_motor_dc", &format!("generic_motor_dc {card}"));
    let netlist = dir.write("motor.cir", &text);
    let measured = dir.write("m.csv", measurement);
    let report = dir.path("r.json").to_string_lossy().into_owned();
    let p = format!("X1.r_winding={bounds}");
    let own = ["--param", &p, "-o", &report];
    let args = [&own, &MOTOR_PARAMS[2..], &MOTOR_TARGETS].concat();
    let r = fit_motor(&netlist, &measured, &args);
    let json = json_file(&report);
    let _ = fs::remove_file(&report);
    (r, json)
}

const AT_BOUND: &str = "warning: W0290 parameter 'X1.r_winding' not identifiable from the data\n\
                        notice: 'X1.r_winding': the value is at a bound, the best one can be outside\n";

#[test]
fn fit013_c07_truth_outside_of_the_bounds() {
    let clean = fs::read_to_string(data("measurement_clean.csv")).expect("data");
    let (r, json) = bounded("r_winding=7", "5..10", &clean);
    assert_eq!((r.code, r.err.as_str()), (0, AT_BOUND));
    let p = &json["parameters"][0];
    assert_eq!(number(&p["value"]), 5.0);
    assert_eq!(
        (&p["at_bound"], &p["std_err"]),
        (&json!(true), &Value::Null)
    );
    assert_eq!(json["identifiable"], false);
}

#[test]
fn fit013_c08_report() {
    let report = &clean().1;
    assert_eq!(report["fit_report"], 1);
    for p in report["parameters"].as_array().expect("list") {
        let e = number(&p["std_err"]);
        assert!(e > 0.0 && e.is_finite(), "{p}");
    }
    for t in report["targets"].as_array().expect("list") {
        assert!(number(&t["r2"]) >= 0.999, "{t}");
    }
    let first = &report["parameters"][0];
    let want = json!([2.0, 1e-3, 1e5, false]);
    let got = json!([
        first["start"],
        first["min"],
        first["max"],
        first["at_bound"]
    ]);
    assert_eq!(got, want);
}

#[test]
fn fit013_c09_converged() {
    let report = &clean().1;
    assert_eq!(report["stop_reason"], "converged");
    assert!(report["iterations"].as_u64().expect("count") <= 50);
}

#[test]
fn fit013_c10_no_convergence() {
    let dir = Scratch::new();
    let toml = dir.path("p.toml").to_string_lossy().into_owned();
    let more = ["--max-iter", "1", "--write-params", &toml];
    let (r, report) = motor("measurement_clean.csv", &more);
    let cost = report["cost"].as_f64().expect("cost");
    let want = format!(
        "error[E0295]: no convergence after 1 iterations, cost {}, best values written to report",
        lohuwika_cli::format_g10(cost)
    );
    assert_refused(&r, &want);
    assert_eq!(report["stop_reason"], "max_iter");
    assert_eq!(report["iterations"], 1);
    assert!(!dir.path("p.toml").exists());
}

const PRODUCT: &str = "X1 a 0 generic_test_product";

#[test]
fn fit013_c11_only_the_product_counts() {
    // 1 A through 600 Ohm.
    let args = "--param X1.p --param X1.q --param X1.extra --target v(a)=v";
    let args: Vec<&str> = args.split(' ').collect();
    let (r, json) = fit_ohm(PRODUCT, &curve("v[V]", |_, i| 600.0 * i), &args);
    let warning = |p: &str, why: &str| {
        format!(
            "warning: W0290 parameter 'X1.{p}' not identifiable from the data\n\
             notice: 'X1.{p}': {why}\n"
        )
    };
    let instead = |o: &str| format!("a change of 'X1.{o}' can make up for a change of it");
    let want = warning("p", &instead("q"))
        + &warning("q", &instead("p"))
        + &warning("extra", "it does not change the targets");
    assert_eq!((r.code, r.err.as_str()), (0, want.as_str()));
    assert_eq!(json["identifiable"], false);
    let value = |k: usize| number(&json["parameters"][k]["value"]);
    assert_near(value(0) * value(1), 600.0, 1e-3);
    assert_eq!(value(2), 1.0);
}

#[test]
fn fit013_c12_all_parameters_identifiable() {
    let (r, report) = clean();
    assert_eq!(r.err, "");
    assert_eq!(report["identifiable"], true);
}

/// A new file name in a folder of its own.
#[test]
fn fit013_c13_c14_file_with_the_values() {
    let mut dir = Scratch::new();
    let path = dir.path("fitted.toml").to_string_lossy().into_owned();
    let more = ["--write-params", &path];
    let (r, report) = motor("measurement_clean.csv", &more);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let text = fs::read_to_string(&path).expect("file");
    let toml = lohuwika_libformat::toml::parse(&text).expect("TOML");
    let list = toml.get("instances").and_then(Node::as_array);
    let instance = list.expect("instances")[0].as_table().expect("table");
    let word = |key: &str| instance.get(key).and_then(Node::as_str);
    assert_eq!(word("name"), Some("X1"));
    assert_eq!(word("part"), Some("generic_motor_dc"));
    let params = instance.get("params").and_then(Node::as_table);
    let params = params.expect("params");
    for (k, name) in ["r_winding", "k_e", "inertia"].iter().enumerate() {
        let value = params.get(name).and_then(Node::as_f64).expect("number");
        assert_near(value, number(&report["parameters"][k]["value"]), 1e-9);
    }
    // Again: nothing is overwritten.
    dir.write("fitted.toml", &text);
    let args = [&MOTOR_PARAMS[..], &MOTOR_TARGETS, &more].concat();
    let r = fit_motor(
        &data("motor_fit.cir"),
        &data("measurement_clean.csv"),
        &args,
    );
    let want = format!("error[E0296]: '{path}' already exists, not overwritten");
    assert_refused(&r, &want);
    assert_eq!(fs::read_to_string(&path).expect("file"), text);
}

/// Content of all inputs of the fits.
fn inputs() -> Vec<Vec<u8>> {
    let part = format!("{}/parts/loads/generic_motor_dc.toml", library());
    let names = ["motor_fit.cir", "measurement_clean.csv", "lib/library.toml"];
    let own = names.iter().map(|n| data(n));
    let own = own.chain([data("lib/parts/generic_test_product.toml"), part]);
    own.map(|p| fs::read(p).expect("input")).collect()
}

#[test]
fn fit013_c15_inputs_stay() {
    let before = inputs();
    assert_eq!(motor("measurement_clean.csv", &[]).0.code, 0);
    assert!(before == inputs());
    // An output that is an input is refused.
    let mut dir = Scratch::new();
    let m = dir.write("m.csv", "time[s],current[A],speed[rad/s]\n0,1,2\n");
    let args = [&MOTOR_PARAMS[..], &MOTOR_TARGETS, &["-o", &m]].concat();
    let r = fit_motor(&data("motor_fit.cir"), &m, &args);
    assert_eq!(r.code, 2);
    let want = format!("lohuwika: error: -o: '{m}' is the measurement\n");
    assert!(r.err.starts_with(&want), "{}", r.err);
}

#[test]
fn fit013_c16_parameter_that_is_not_adjustable() {
    let before = inputs();
    let fit = |p: &str| {
        let args = ["--param", p, "--target", "v(a)=v"];
        fit_ohm(PRODUCT, &curve("v[V]", |_, i| i), &args).0
    };
    let want = "error[E0291]: parameter 'X1.fixed' is not adjustable";
    assert_refused(&fit("X1.fixed"), want);
    let want =
        "error[E0291]: parameter 'X1.count' is not adjustable: type integer, a fit needs real";
    assert_refused(&fit("X1.count"), want);
    assert!(before == inputs());
}

#[test]
fn fit013_c17_too_few_points() {
    let fit = |rows: usize| {
        let text = formula_file(TRUTH);
        let text: Vec<&str> = text.lines().take(rows + 1).collect();
        let mut dir = Scratch::new();
        let m = dir.write("m.csv", &text.join("\n"));
        let args = [&MOTOR_PARAMS[..], &MOTOR_TARGETS].concat();
        fit_motor(&data("motor_fit.cir"), &m, &args)
    };
    let want = "error[E0293]: 3 measurement points for 3 parameters (need at least 4)";
    assert_refused(&fit(3), want);
    assert_eq!(fit(4).code, 0);
}

#[test]
fn fit013_c18_wrong_bounds() {
    let fit = |p: &str| {
        let args = [&["--param", p], &MOTOR_TARGETS[..]].concat();
        let m = data("measurement_clean.csv");
        fit_motor(&data("motor_fit.cir"), &m, &args)
    };
    let head = "error[E0294]: bounds of 'X1.r_winding':";
    let want = format!("{head} min >= max");
    assert_refused(&fit("X1.r_winding=5..2"), &want);
    assert_refused(&fit("X1.r_winding=5..5"), &want);
    let want = format!("{head} start value 2 outside [5, 10]");
    assert_refused(&fit("X1.r_winding=5..10"), &want);
    // Wider than the part allows.
    let want = format!(
        "notice: bounds of 'X1.r_winding': the part allows only [0.001, 100000]\n\
         {head} start value 2 outside [0.001, 1]"
    );
    assert_refused(&fit("X1.r_winding=0..1"), &want);
}

#[test]
fn fit013_c20_simulation_fails_at_the_start() {
    let v = curve("v[V]", |_, i| 4.0 * i);
    let args = ["--param", "X1.p=0..10", "--target", "v(a)=v"];
    let (r, report) = fit_ohm("X1 a 0 generic_test_open p=0", &v, &args);
    let head = "error[E0297]: simulation failed at start values: ";
    assert!(r.code == 1 && r.err.starts_with(head), "{}", r.err);
    assert!(r.err.trim_end().len() > head.len() && r.err.lines().count() == 1);
    assert_eq!(report, Value::Null);
    // From another start the bound 0 does no harm.
    let (r, report) = fit_ohm("X1 a 0 generic_test_open p=9", &v, &args);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_near(number(&report["parameters"][0]["value"]), 4.0, 1e-3);
}

#[test]
fn fit013_c21_report_that_cannot_be_written() {
    let before = inputs();
    let fit = |file: &str| {
        let args = [&MOTOR_PARAMS[..], &MOTOR_TARGETS, &["-o", file]].concat();
        let m = data("measurement_clean.csv");
        fit_motor(&data("motor_fit.cir"), &m, &args)
    };
    let file = "/nonexistent_dir/report.json";
    let want = format!("error[E0298]: cannot write report '{file}'");
    assert_refused(&fit(file), &want);
    assert!(!std::path::Path::new("/nonexistent_dir").exists());
    // A folder.
    let want = format!("error[E0298]: cannot write report '{DATA}'");
    assert_refused(&fit(DATA), &want);
    assert!(before == inputs());
}

/// LoHuWiKa#323: refused before the fit, so without the table of the fit and without a report.
#[test]
fn t323_values_that_cannot_be_written_are_refused_first() {
    let dir = Scratch::new();
    let report = dir.path("report.json").display().to_string();
    let missing = dir.path("nodir/x.toml").display().to_string();
    let refused = |file: &str| {
        let more = ["--write-params", file, "-o", &report];
        let args = [&MOTOR_PARAMS[..], &MOTOR_TARGETS, &more].concat();
        let m = data("measurement_clean.csv");
        let r = fit_motor(&data("motor_fit.cir"), &m, &args);
        assert_refused(&r, &format!("lohuwika: error: cannot write '{file}'"));
        assert!(!std::path::Path::new(&report).exists());
    };
    refused(&missing);
    assert!(!dir.path("nodir").exists());
    // A folder that takes no file.
    #[cfg(target_os = "linux")]
    refused("/proc/x.toml");
}

#[test]
fn fit013_c22_poor_fit_is_reported() {
    let measured = formula_file([50.0, 0.021, 2.2e-5]);
    let (r, json) = bounded("r_winding=2", "1..10", &measured);
    assert_eq!(r.code, 0);
    assert!(r.err.contains(AT_BOUND), "{}", r.err);
    assert_eq!(json["parameters"][0]["at_bound"], true);
    assert_eq!(number(&json["parameters"][0]["value"]), 10.0);
    assert!(number(&json["targets"][0]["nrmse"]) > 0.05, "{json}");
}

/// `v = p * i` with errors: value and standard error of the line through the origin.
#[test]
fn fit013_standard_error_of_a_resistor() {
    let mut noise = noise(3);
    let errors: Vec<f64> = (0..200).map(|_| 0.05 * noise().re).collect();
    let v = |k: usize, i: f64| 4.0 * i + errors[k];
    let (mut ii, mut iv, mut points) = (0.0, 0.0, Vec::new());
    let text = curve("i[A]", |_, i| i);
    for (k, line) in text.lines().skip(1).enumerate() {
        let i: f64 = line
            .split(',')
            .nth(1)
            .expect("cell")
            .parse()
            .expect("number");
        ii += i * i;
        iv += i * v(k, i);
        points.push((i, v(k, i)));
    }
    let p = iv / ii;
    let rest: f64 = points.iter().map(|(i, v)| (v - p * i) * (v - p * i)).sum();
    let error = (rest / 199.0 / ii).sqrt();
    let args = ["--param", "X1.p", "--target", "v(a)=v"];
    let (r, json) = fit_ohm("X1 a 0 generic_test_open p=9", &curve("v[V]", v), &args);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let got = &json["parameters"][0];
    assert_near(number(&got["value"]), p, 1e-3);
    assert_near(number(&got["std_err"]), error, 1e-2);
    assert_near(
        number(&json["targets"][0]["rmse"]),
        (rest / 200.0).sqrt(),
        1e-3,
    );
    // No limits in the part.
    assert_eq!((&got["min"], &got["max"]), (&Value::Null, &Value::Null));
}

/// Two columns that contradict each other: the weights decide.
#[test]
fn fit013_weights() {
    // Same probe against 10 Ohm and 20 Ohm. With x = p / 10 the cost is
    // wa * (x - 1)^2 + wb * (x / 2 - 1)^2, so p = 10 * (wa + wb / 2) / (wa + wb / 4).
    let mut text = "time[s],a[V],b[V]\n".to_owned();
    for line in curve("i[A]", |_, i| i).lines().skip(1) {
        let (t, i) = line.split_once(',').expect("cells");
        let i: f64 = i.parse().expect("number");
        writeln!(text, "{t},{:e},{:e}", 10.0 * i, 20.0 * i).expect("text");
    }
    let base = "--param X1.p --target v(a)=a --target v(a)=b";
    for (weight, wa, wb) in [
        ("", 1.0, 1.0),
        (" --weight a=9", 9.0, 1.0),
        (" --weight B=100", 1.0, 100.0),
    ] {
        let args = format!("{base}{weight}");
        let args: Vec<&str> = args.split(' ').collect();
        let (r, json) = fit_ohm("X1 a 0 generic_test_open p=9", &text, &args);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let want = 10.0 * (wa + wb / 2.0) / (wa + wb / 4.0);
        assert_near(number(&json["parameters"][0]["value"]), want, 1e-3);
    }
}

/// A part inside of a `.subckt`, and a pin current as probe.
#[test]
fn fit013_part_in_a_subcircuit() {
    let card = "X1 a 0 half\n.subckt half p n\nXr p n generic_test_open p={2*k}\n.ends\n.param k=2";
    let args = ["--param", "X1.Xr.p", "--target", "v(a)=v"];
    let (r, json) = fit_ohm(card, &curve("v[V]", |_, i| 7.0 * i), &args);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let p = &json["parameters"][0];
    assert_eq!(number(&p["start"]), 4.0);
    assert_near(number(&p["value"]), 7.0, 1e-3);
}

/// The resistance is a stair of the parameter: no small step changes anything.
#[test]
fn fit013_stop_before_convergence_is_a_warning() {
    let args = ["--param", "X1.p", "--target", "v(a)=v"];
    let card = "X1 a 0 generic_test_stair";
    let (r, json) = fit_ohm(card, &curve("v[V]", |_, i| 20.0 * i), &args);
    let want =
        "warning: W0291 the fit stopped before it converged: no smaller step lowers the cost\n";
    assert!(r.code == 0 && r.err.ends_with(want), "{}", r.err);
    assert_eq!(json["stop_reason"], "step_too_small");
}

#[test]
fn fit013_time_and_unit_of_the_measurement() {
    let args = ["--param", "X1.p", "--target", "v(a)=v"];
    let fit = |text: &str| fit_ohm("X1 a 0 generic_test_open p=9", text, &args).0;
    let want = "error[E0300]: measurement at 0.2 s, the simulation runs from 0 to 0.1 s";
    assert_refused(&fit("time[s],v[V]\n0,0\n0.1,1\n0.2,1\n"), want);
    let want = "error[E0300]: measurement at -0.01 s, the simulation runs from 0 to 0.1 s";
    assert_refused(&fit("time[s],v[V]\n-0.01,0\n0.1,1\n"), want);
    let want = "error[E0301]: measurement column 'v' in mA does not fit probe 'v(a)' in V";
    assert_refused(&fit("time[s],v[mA]\n0,0\n0.1,1\n"), want);
    let r = fit("time[s],v[V]\n0,0\n0.1,x\n");
    assert!(
        r.code == 1 && r.err.starts_with("error[E0263]: "),
        "{}",
        r.err
    );
    // The last time of the run is still inside.
    assert_eq!(fit("time[ms],v[mV]\n0,0\n25,4000\n100,0\n").code, 0);
}

#[test]
fn fit013_netlists_without_a_fit() {
    let mut dir = Scratch::new();
    let m = dir.write(
        "m.csv",
        "time[s],v[V]\n0,0\n1u,1\n".replace("1u", "1e-6").as_str(),
    );
    let library = data("lib");
    let mut fit = |card: &str| {
        let n = dir.write("n.cir", &format!("t\nI1 0 a 1\n{card}\n.end\n"));
        let args = ["--param", "X1.p", "--target", "v(a)=v"];
        let head = ["fit", &n, "--library", &library, "--measurement", &m];
        let mut r = cli(&[&head, &args[..]].concat());
        r.err = r.err.replace(&n, "n.cir");
        r
    };
    let want = "error[E0297]: simulation failed at start values: the netlist has no .tran analysis";
    assert_refused(&fit("X1 a 0 generic_test_open\n.op"), want);
    let want = "n.cir: error: fit cannot be used with .step";
    let step = "X1 a 0 generic_test_open\n.param k=1\n.step param k 1 2 1\n.tran 1u 1m";
    assert_refused(&fit(step), want);
    let want = "n.cir:3:1: error[E0200]: unknown part 'generic_nothing'";
    assert_refused(&fit("X1 a 0 generic_nothing\n.tran 1u 1m"), want);
}

#[test]
fn fit013_wrong_command_lines() {
    let param = "option --param needs <instance>.<parameter>[=<min>..<max>]";
    let target = "option --target needs <probe>=<column>";
    let weight = "option --weight needs <column>=<number above 0>";
    let iter = "option --max-iter needs a whole number, 1 or more";
    let all = "--library l --measurement m --param x.p --target v(a)=c";
    for (args, want) in [
        ("--library l", "fit needs a netlist"),
        ("n.cir --param x.p", "fit needs --library <dir>"),
        ("n.cir --library l", "fit needs --measurement <csv>"),
        (
            "n.cir --library l --measurement m",
            "fit needs --param <instance>.<parameter>",
        ),
        (
            "n.cir --library l --measurement m --param x.p",
            "fit needs --target <probe>=<column>",
        ),
        ("n.cir --library", "option --library needs a directory"),
        (
            "n.cir --measurement",
            "option --measurement needs a file name",
        ),
        (
            "n.cir --measurement a --measurement b",
            "option --measurement given twice",
        ),
        ("n.cir --param p", param),
        ("n.cir --param x.p=1", param),
        ("n.cir --param x.p=1..b", param),
        ("n.cir --target v(a)", target),
        ("n.cir --target =c", target),
        ("n.cir --param x.p --weight c", weight),
        ("n.cir --param x.p --weight c=0", weight),
        ("n.cir --param x.p --max-iter 0", iter),
        ("n.cir --param x.p --max-iter 1.5", iter),
        ("n.cir --param x.p -o", "option -o needs a file name"),
        (
            "n.cir --param x.p --write-params",
            "option --write-params needs a file name",
        ),
        ("n.cir --param x.p --orders", "unknown option '--orders'"),
        ("n.cir --param x.p b.cir", "unexpected argument 'b.cir'"),
        (
            &format!("n.cir {all} --weight d=2"),
            "option --weight: column 'd' has no --target",
        ),
        (
            &format!("n.cir {all} --weight c=2 --weight C=3"),
            "option --weight: column 'C' given twice",
        ),
        (
            &format!("n.cir {all} -o same --write-params same"),
            "-o and --write-params write the same file 'same'",
        ),
    ] {
        let list: Vec<&str> = ["fit"].into_iter().chain(args.split(' ')).collect();
        let r = cli(&list);
        let want = format!("lohuwika: error: {want}\nRun 'lohuwika --help' for usage.\n");
        assert_eq!((r.code, r.err), (2, want), "{args}");
    }
    let r = cli(&[&["fit", "no.cir"][..], &all.split(' ').collect::<Vec<_>>()].concat());
    assert_refused(&r, "lohuwika: error: cannot read 'no.cir'");
    let args = ["--param", "X1.p", "--param", "x1.P", "--target", "v(a)=v"];
    let (r, _) = fit_ohm("X1 a 0 generic_test_open", &curve("v[V]", |_, i| i), &args);
    assert_refused(&r, "lohuwika: error: parameter 'x1.P' given twice");
}

#[test]
fn fit013_links_of_the_docs() {
    let (text, base) = repo_doc("docs/api/fit-parameters.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    for code in [
        "E0290", "E0291", "E0298", "E0300", "E0301", "W0290", "W0291",
    ] {
        assert!(text.contains(&format!("| {code} |")), "{code}");
    }
}

mod speed_medium {
    use super::*;

    /// Also a limit for the time of a fit, so in this class although it is fast.
    #[test]
    fn fit013_c19_time_of_a_fit() {
        let begin = std::time::Instant::now();
        assert_eq!(motor("measurement_clean.csv", &[]).0.code, 0);
        let time = begin.elapsed().as_secs_f64();
        assert!(time <= 60.0, "{time} s");
    }
}
