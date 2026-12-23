// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#079: `lohuwika fit rational`, from the CSV to a run with the written subcircuit.

mod support;

use std::f64::consts::{LN_10, PI};
use std::fmt::Write as _;
use std::fs;

use lohuwika_math::linalg::Complex;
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
