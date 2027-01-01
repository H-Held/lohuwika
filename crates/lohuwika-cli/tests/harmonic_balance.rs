// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#083: harmonic balance `.hb`. The references are formulas, long transients and
//! shooting. A transient has errors of its own: each reference is checked against a second one
//! with other time steps first.

use crate::support;

use std::f64::consts::TAU;

use lohuwika_math::complex::Complex;
use support::{broken_links, cli, repo_doc, Run, Scratch, Table, ROOT};

/// `run` of `text`; the file is called `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let library = format!("{ROOT}/library");
    let mut args = vec!["run", f.as_str()];
    if text.contains("generic_") {
        args.extend(["--library", &library]);
    }
    // The charges of LoHuWiKa#216.
    let charges = format!("{ROOT}/crates/lohuwika-cli/tests/data/charge/lib");
    if text.contains("generic_test_") {
        args.truncate(2);
        args.extend(["--library", &charges]);
    }
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// The run fails with exactly `message` and prints no result.
fn refused(text: &str, more: &[&str], code: i32, message: &str) {
    let r = run(text, more);
    assert_eq!((r.code, r.out.as_str()), (code, ""), "{text}{}", r.err);
    let first = r.err.lines().next().unwrap_or_default();
    assert_eq!(first, message, "{text}{}", r.err);
}

/// Harmonics of one net or current of a table of `.hb`.
fn harmonics(table: &str, name: &str) -> Vec<Complex> {
    let t = Table::parse(table);
    let size = t.col(&format!("{name}_mag"));
    let phase = t.col(&format!("{name}_phase"));
    let both = size.iter().zip(phase);
    both.map(|(s, p)| Complex::polar(*s, *p)).collect()
}

/// Table and messages of a run that has to succeed.
fn hb(text: &str) -> (String, String) {
    let r = run(text, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    (r.out, r.err)
}

/// Harmonics 0 to 5 of `name` in the period of a transient that starts at `start`.
fn of_transient(t: &Table, name: &str, start: f64, hz: f64) -> Vec<Complex> {
    let (time, v) = (t.col("time"), t.col(name));
    let count = 4096;
    let mut at = 1;
    let mut sums = vec![Complex::ZERO; 6];
    for i in 0..count {
        let turns = f64::from(i) / f64::from(count);
        let now = start + turns / hz;
        while at + 1 < time.len() && time[at] < now {
            at += 1;
        }
        let part = (now - time[at - 1]) / (time[at] - time[at - 1]);
        let value = v[at - 1] + part * (v[at] - v[at - 1]);
        for (k, sum) in sums.iter_mut().enumerate() {
            let scale = if k == 0 { 1.0 } else { 2.0 } / f64::from(count);
            *sum += Complex::polar(value * scale, -360.0 * ((k as f64 * turns) % 1.0));
        }
    }
    sums
}

/// `text` with the line of the analysis replaced.
fn instead(text: &str, analysis: &str) -> String {
    let lines = text
        .lines()
        .map(|l| if l.starts_with(".hb") { analysis } else { l });
    lines.collect::<Vec<_>>().join("\n") + "\n"
}

/// Harmonics of `name` in the last of `periods` periods, with steps that differ in the second
/// value: both must agree within `limit` of the largest harmonic.
fn reference(text: &str, name: &str, hz: f64, periods: u32, limit: f64) -> Vec<Complex> {
    let of = |steps: f64, tolerance: &str| {
        let (stop, start) = (f64::from(periods) / hz, f64::from(periods - 1) / hz);
        let step = 1.0 / hz / steps;
        let line =
            format!(".options reltol={tolerance} abstol=1e-10\n.tran {step} {stop} {start} {step}");
        let r = run(&instead(text, &line), &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        of_transient(&Table::parse(&r.out), name, start, hz)
    };
    let (good, other) = (of(2000.0, "1e-6"), of(1300.0, "1e-5"));
    let miss = distance(&other, &good);
    assert!(
        miss < limit,
        "the reference of {name} is only good to {miss:.2e}"
    );
    good
}

/// Largest difference of the harmonics that both have, relative to the largest one.
fn distance(got: &[Complex], want: &[Complex]) -> f64 {
    let size = want.iter().fold(0.0_f64, |a, w| a.max(w.abs()));
    let miss = got.iter().zip(want).map(|(g, w)| (*g - *w).abs());
    miss.fold(0.0_f64, f64::max) / size
}

const LOW_PASS: &str = "rc
V1 in 0 SIN(0 1 1k)
R1 in out 1k
C1 out 0 100n
.hb 1k 5
";

const CLIPPER: &str = "clipper
V1 in 0 SIN(0 5 1k)
R1 in out 1k
D1 out 0 DM
D2 0 out DM
.model DM D(IS=1e-14 N=1)
.hb 1k 20
";

#[test]
fn c1_low_pass() {
    let (out, err) = hb(LOW_PASS);
    assert_eq!(err, "");
    let head = "harmonic,freq_hz,in_mag,in_phase,out_mag,out_phase,i(v1)_mag,i(v1)_phase\n";
    assert!(out.starts_with(head), "{out}");
    let t = Table::parse(&out);
    assert_eq!(t.col("harmonic"), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    assert_eq!(t.col("freq_hz"), [0.0, 1e3, 2e3, 3e3, 4e3, 5e3]);
    let v = harmonics(&out, "out");
    // 1 / (1 + j w R C) of a sine, which is a cosine at -90 degrees.
    let want = Complex::polar(1.0, -90.0) / Complex::new(1.0, TAU * 1e3 * 1e-4);
    assert!((v[1] - want).abs() < 1e-11, "{:?} for {want:?}", v[1]);
    for k in [0, 2, 3, 4, 5] {
        assert!(v[k].abs() < 1e-12, "{k}: {:?}", v[k]);
    }
    // The same as `.ac`.
    let ac = instead(LOW_PASS, ".ac lin 1 1k 1k").replace("SIN(0 1 1k)", "ac 1 -90");
    let r = run(&ac, &["--ac-format", "ri"]);
    let t = Table::parse(&r.out);
    let ac = Complex::new(t.col("re(out)")[0], t.col("im(out)")[0]);
    assert!((v[1] - ac).abs() < 1e-11);
}

#[test]
fn c2_clipper_equals_a_long_transient() {
    let (out, _) = hb(CLIPPER);
    let got = harmonics(&out, "out");
    let want = reference(CLIPPER, "v(out)", 1e3, 5, 1e-4);
    for k in [1, 3] {
        let miss = (got[k] - want[k]).abs() / want[1].abs();
        assert!(miss < 5e-3, "harmonic {k}: {miss:.2e}");
    }
}

#[test]
fn c5_two_harmonics_are_too_few_for_the_clipper() {
    let (out, err) = hb(&instead(CLIPPER, ".hb 1k 2"));
    let want = reference(CLIPPER, "v(out)", 1e3, 5, 1e-4);
    let miss = (harmonics(&out, "out")[1] - want[1]).abs() / want[1].abs();
    assert!(miss > 5e-3, "{miss:.2e}");
    // The run tells it.
    let warning =
        "warning: .hb: too few harmonics: with twice as many, a harmonic of out changes by ";
    assert!(err.starts_with(warning), "{err}");
    let notice = "notice: .hb: a harmonic of out above the last one of the table has ";
    assert!(err.contains(notice), "{err}");
    // Enough of them: no message.
    assert_eq!(hb(&instead(CLIPPER, ".hb 1k 80")).1, "");
}

#[test]
fn c3_waveform_of_one_period() {
    let mut s = Scratch::new();
    // Twenty harmonics are good for the first ones, not for the corners of the waveform.
    let clipper = CLIPPER.replace("1k 20", "1k 80");
    let f = s.write("t.cir", &clipper);
    let [time, csv] = ["t.csv", "h.csv"].map(|n| s.path(n).to_string_lossy().into_owned());
    let r = cli(&["run", &f, "--hb-time", &time, "-o", &csv]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let read = |p: &str| std::fs::read_to_string(p).expect("table");
    assert_eq!(read(&csv), run(&clipper, &[]).out);
    let got = Table::parse(&read(&time));
    assert_eq!(got.names, ["time", "v(in)", "v(out)", "i(v1)"]);
    let t = got.col("time");
    assert_eq!((t[0], t[t.len() - 1]), (0.0, 1e-3));
    assert_eq!(t.len(), 1025);
    let r = run(
        &instead(CLIPPER, ".options reltol=1e-6\n.tran 1u 5m 4m 1u"),
        &[],
    );
    let want = Table::parse(&r.out);
    for name in ["v(in)", "v(out)", "i(v1)"] {
        let size = want.col(name).iter().fold(0.0_f64, |a, v| a.max(v.abs()));
        for (t, v) in t.iter().zip(got.col(name)) {
            let miss = (v - want.at(name, 4e-3 + t)).abs() / size;
            assert!(miss < 1e-2, "{name} at {t}: {miss:.2e}");
        }
    }
}

#[test]
fn hb_time_needs_the_analysis_and_a_file() {
    let text = instead(LOW_PASS, ".tran 1u 1m");
    let usage = "lohuwika: error: --hb-time needs a .hb analysis";
    refused(&text, &["--hb-time", "t.csv"], 2, usage);
    let r = cli(&["run", "t.cir", "--hb-time"]);
    assert_eq!(r.code, 2);
    assert!(
        r.err
            .starts_with("lohuwika: error: option --hb-time needs a file name"),
        "{}",
        r.err
    );
    let r = run(LOW_PASS, &["--hb-time", "no/such/t.csv"]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("no/such/t.csv"), "{}", r.err);
}

#[test]
fn c4_no_operating_point() {
    let r = run(
        "nc\nV1 a 0 SIN(0 1 1k)\nR2 a 0 1\nB1 x 0 i=atan(v(x)-5)\nR1 x 0 1meg\n.hb 1k 5\n",
        &[],
    );
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let start = "t.cir: error E1040: operating point did not converge (largest update ";
    assert!(r.err.starts_with(start), "{}", r.err);
    assert_eq!(r.err.lines().count(), 1);
}

/// A switch that its own output opens and closes: a relaxation circuit that a sine drives.
const RELAXATION: &str = "switch
V1 in 0 SIN(3 2 1k)
R1 in a 10k
C1 a 0 10n
S1 a 0 a 0 SW
.model SW SW(RON=100 ROFF=1g VT=3.5 VH=0.5)
.hb 1k 30
";

#[test]
fn c6_hard_switching() {
    // The steady state exists: two transients agree, and two periods of them.
    let far = reference(RELAXATION, "v(a)", 1e3, 40, 5e-3);
    let near = reference(RELAXATION, "v(a)", 1e3, 20, 5e-3);
    assert!(distance(&near, &far) < 5e-3);
    let r = run(RELAXATION, &[]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    let lines: Vec<&str> = r.err.lines().collect();
    let number = lines[0]
        .strip_prefix("t.cir: error E1150: .hb did not converge (residual ")
        .and_then(|l| l.strip_suffix(')'))
        .unwrap_or_else(|| panic!("{}", r.err));
    assert!(number.parse::<f64>().expect("number") > 1.0);
    assert_eq!(lines[1], "hint: try more harmonics or shooting (030)");
    let last = "notice: .hb: largest change of the last step at ";
    assert!(lines[2].starts_with(last) && lines.len() == 3, "{}", r.err);
}

#[test]
fn c7_number_of_harmonics() {
    let text = |n: &str| instead(LOW_PASS, &format!(".hb 1k {n}"));
    let message = "t.cir:5: error E1151: .hb harmonics must be 1 to 1000";
    for n in ["0", "1001", "-3", "2.5"] {
        refused(&text(n), &[], 1, message);
    }
    for n in ["1", "1000"] {
        let (out, _) = hb(&text(n));
        assert_eq!(out.lines().count(), n.parse::<usize>().expect("number") + 2);
    }
}

#[test]
fn c8_sources_that_are_no_harmonic() {
    let with = |source: &str| LOW_PASS.replace("SIN(0 1 1k)", source);
    let not = "t.cir: error E1152: source v1 frequency";
    let bad = |source: &str, text: &str| refused(&with(source), &[], 1, &format!("{not} {text}"));
    bad("SIN(0 1 1.5k)", "1500 is not a harmonic of 1000");
    bad("SIN(0 1 100)", "100 is not a harmonic of 1000");
    bad(
        "PULSE(0 1 0 1u 1u 0.3m 0.7m)",
        "1428.57 is not a harmonic of 1000",
    );
    bad(
        "SIN(0 1 30k)",
        "30000 is harmonic 30 of 1000, above the 5 harmonics of .hb",
    );
    // A harmonic is fine.
    let v = harmonics(&hb(&with("SIN(0 1 3k)")).0, "in");
    assert!((v[3].abs() - 1.0).abs() < 1e-11 && v[1].abs() < 1e-12);
}

#[test]
fn sources_without_a_period() {
    let end = "source v1 does not repeat with 1000 Hz:";
    for (source, why) in [
        ("SIN(0 1 1k 0 100)", "it is damped"),
        ("PWL(0 0 1m 1)", "a pwl source has an end"),
    ] {
        let text = LOW_PASS.replace("SIN(0 1 1k)", source);
        refused(&text, &[], 1, &format!("t.cir: error E1153: {end} {why}"));
    }
    // Its period would be the end of a transient.
    let text = LOW_PASS.replace("SIN(0 1 1k)", "PULSE(0 1 0 1u 1u 0.3m)");
    let message = format!("t.cir:2: error E1153: {end} the pulse has no period");
    refused(&text, &[], 1, &message);
    let formula = |f: &str| LOW_PASS.replace("V1 in 0 SIN(0 1 1k)", &format!("B1 in 0 V={f}"));
    let why = "its formula of the time gives other values in later periods";
    let message = format!("t.cir: error E1153: source b1 does not repeat with 1000 Hz: {why}");
    refused(&formula("sin(2*pi*1.5k*time)"), &[], 1, &message);
    refused(&formula("time > 5m ? 1 : 0"), &[], 1, &message);
    let v = harmonics(&hb(&formula("cos(2*pi*2k*time)")).0, "in");
    assert!((v[2] - Complex::ONE).abs() < 1e-9, "{:?}", v[2]);
}

/// LoHuWiKa#373 R4: the other reasons why a source does not repeat.
#[test]
fn t373_every_reason_of_a_source_without_a_period() {
    let once = "it happens once";
    for (source, why) in [
        (
            "PULSE(0 1 0 1u 1u 0.3m 1m 5)",
            "it ends after its last pulse",
        ),
        ("mains(rms=230 f=1k dips=(0.1 0.1 50))", "it has dips"),
        ("esd(level=2k)", once),
        ("surge(level=1k)", once),
        ("eft(level=1k)", "its pulses are far shorter than a period"),
        (
            "wifi(amp=1 burst=0.2m duty=20 rise=0.3m)",
            "its edges are longer than its pauses",
        ),
    ] {
        let text = LOW_PASS.replace("SIN(0 1 1k)", source);
        let end = "source v1 does not repeat with 1000 Hz:";
        refused(&text, &[], 1, &format!("t.cir: error E1153: {end} {why}"));
    }
    // Without dips and with short edges both have harmonics.
    let of = |source: &str| {
        let text = LOW_PASS.replace("SIN(0 1 1k)", source);
        harmonics(&hb(&text).0, "in")
    };
    let mains = of("mains(rms=230 f=1k)");
    assert!((mains[1].abs() / (230.0 * 2.0_f64.sqrt()) - 1.0).abs() < 1e-9);
    let wifi = of("wifi(amp=1 burst=0.5m duty=50 rise=1u)");
    assert!((wifi[0].re - 0.499).abs() < 2e-3, "{:?}", wifi[0]);
}

/// LoHuWiKa#373 R4: a delay of the circuit cannot start in the middle of a transient, so nobody
/// knows whether the steady state is stable, and the program says so.
#[test]
fn t373_notice_of_an_unchecked_steady_state() {
    let notice = "notice: .hb: not checked whether the steady state is stable: ";
    let text = LOW_PASS.replace(
        ".hb",
        "E1 far 0 out 0 laplace=exp(-s*0.1m)\nR2 far 0 1k\n.hb",
    );
    let (_, err) = hb(&text);
    let line = err.lines().find(|l| l.contains(notice));
    let line = line.unwrap_or_else(|| panic!("{err}"));
    assert!(line.contains("delayed source between "), "{line}");
    let (_, err) = hb(LOW_PASS);
    assert!(!err.contains("not checked whether"), "{err}");
}

#[test]
fn rectifier_equals_shooting() {
    let text = "rectifier
V1 in 0 SIN(0 10 1k)
R1 in a 10
D1 a out DM
C1 out 0 10u
R2 out 0 100
.model DM D(IS=1e-12 N=1.5)
.hb 1k 100
";
    let got = harmonics(&hb(text).0, "out");
    let r = run(
        &instead(text, ".options reltol=1e-6\n.tran 0.5u 1m 0 0.5u"),
        &["--shoot", "1m"],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let table: String = r
        .out
        .lines()
        .filter(|l| !l.starts_with('#'))
        .fold(String::new(), |s, l| s + l + "\n");
    let want = of_transient(&Table::parse(&table), "v(out)", 0.0, 1e3);
    let miss = distance(&got, &want);
    assert!(miss < 2e-4, "{miss:.2e}");
}

#[test]
fn amplifier_and_mixer() {
    // Two slow capacitors: 400 periods of a transient. The parts of each harmonic of the output
    // are far smaller than its bias.
    let text = "amplifier
VCC vcc 0 12
V1 in 0 SIN(0 20m 1k)
C1 in b 10u
R1 vcc b 47k
R2 b 0 10k
RC vcc c 4.7k
RE e 0 1k
CE e 0 100u
Q1 c b e QN
C2 c out 1u
RL out 0 10k
.model QN NPN(IS=1e-14 BF=200 CJE=10p CJC=4p TF=0.3n)
.hb 1k 10
";
    let (out, err) = hb(text);
    assert_eq!(err, "");
    let want = reference(text, "v(out)", 1e3, 400, 5e-4);
    let miss = distance(&harmonics(&out, "out")[..6], &want);
    assert!(miss < 1e-3, "{miss:.2e}");
    // sin a sin b = (cos(a - b) - cos(a + b)) / 2
    let text = "mixer
V1 a 0 SIN(0 1 10k)
V2 b 0 SIN(0 1 11k)
B1 c 0 V=v(a)*v(b)
R1 c 0 1k
.hb 1k 25
";
    let v = harmonics(&hb(text).0, "c");
    for (k, v) in v.iter().enumerate() {
        let want = match k {
            1 => 0.5,
            21 => -0.5,
            _ => 0.0,
        };
        assert!((*v - Complex::from(want)).abs() < 1e-9, "{k}: {v:?}");
    }
}

#[test]
fn a_solution_the_circuit_leaves_is_no_result() {
    // Positive feedback without a limit: a disturbance grows by e per period.
    let text = "amplifier
V1 in 0 SIN(0 1 1k)
R1 in p 10k
C1 p 0 100n
R2 p o 10k
B1 o 0 V=3*v(p)
.hb 1k 5
";
    let r = run(text, &[]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    let start = "t.cir: error E1157: .hb: the circuit does not stay in the steady state found: \
                 after 20 periods of a transient ";
    assert!(r.err.starts_with(start), "{}", r.err);
    let end = " %\nhint: use a transient (.tran) or shooting (030)\n";
    assert!(r.err.ends_with(end), "{}", r.err);
    // Half of the gain: 1 / (1 + 1 - 1.5 + j w R C).
    let (out, err) = hb(&text.replace("3*v", "1.5*v"));
    assert_eq!(err, "");
    let want = Complex::polar(1.0, -90.0) / Complex::new(0.5, TAU);
    assert!((harmonics(&out, "p")[1] - want).abs() < 1e-9);
}

#[test]
fn a_schmitt_trigger_keeps_its_state() {
    // The input is below its thresholds. Near to the operating point is a solution in which the
    // output follows the input; no real circuit stays there.
    let text = "schmitt trigger
V1 a 0 SIN(0 0.3 1k)
R1 a p 10k
R2 p o 20k
B1 x 0 V=5*tanh(2*v(p))
R3 x o 100
C1 o 0 10n
.hb 1k 15
";
    let (out, err) = hb(text);
    assert_eq!(err, "");
    let o = harmonics(&out, "o");
    assert!(o[0].abs() > 4.9 && o[1].abs() < 0.1, "{o:?}");
}

#[test]
fn direct_voltages_that_are_free() {
    let text = "choke\nV1 in 0 SIN(0 1 1k)\nL1 in 0 1m\n.hb 1k 5\n";
    let message =
        "t.cir: error E1155: .hb: the direct voltages or currents are not unique: i(v1), \
                   i(l1). A node needs a path for direct current to ground, a loop of voltage \
                   sources and inductors needs a resistance";
    refused(text, &[], 1, message);
    let (out, _) = hb(&text.replace("L1 in 0 1m", "R1 in a 1\nL1 a 0 1m"));
    let want = Complex::polar(1.0, -90.0) / Complex::new(1.0, TAU);
    assert!((harmonics(&out, "i(l1)")[1] - want).abs() < 1e-11);
}

#[test]
fn a_resonance_without_losses() {
    // 1 / (2 pi sqrt(L C)) is exactly f0 with these values.
    let text = "tank\nI1 0 a SIN(0 1m {f})\nL1 a 0 1\nC1 a 0 1\n.param f={1/(2*pi)}\n.hb {f} 3\n";
    let message = "t.cir: error E1155: .hb: no unique solution at harmonic 1 (0.159155 Hz): a, \
                   i(l1). A resonance there has no losses";
    refused(text, &[], 1, message);
    let (out, _) = hb(&text.replace("C1 a 0 1\n", "C1 a 0 1\nR1 a 0 50\n"));
    assert!((harmonics(&out, "a")[1].abs() - 0.05).abs() < 1e-11);
}

#[test]
fn a_part_with_a_memory_is_refused() {
    let text = "esp\nV1 a 0 3.3\nR1 b 0 100\nXU1 a 0 a b 0 generic_relay\n.hb 1k 5\n";
    let r = run(text, &[]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert!(r.err.contains("error E1154: .hb: "), "{}", r.err);
    assert!(r.err.ends_with(" is not supported\n"), "{}", r.err);
    // A part of diodes and resistors runs.
    let text = "led\nV1 a 0 SIN(3 1 1k)\nR1 a b 100\nXD1 b 0 generic_led\n.hb 1k 10\n";
    hb(text);
}

#[test]
fn charges_and_ddt_of_a_part() {
    // A linear charge and `c ddt(v)` are capacitors: 1 / (1 + j w R C).
    let want = Complex::polar(1.0, -90.0) / Complex::new(1.0, TAU * 1e3 * 1e3 * 1e-7);
    for part in ["generic_test_charge_linear", "generic_test_ddt"] {
        let line = format!("X1 out 0 {part} c=100n");
        let (out, err) = hb(&LOW_PASS.replace("C1 out 0 100n", &line));
        assert_eq!(err, "", "{part}");
        let v = harmonics(&out, "out");
        assert!(
            (v[1] - want).abs() < 1e-9,
            "{part}: {:?} for {want:?}",
            v[1]
        );
        assert!(v[2..].iter().all(|v| v.abs() < 1e-9), "{part}: {v:?}");
    }
    // q = 100 nF v + 100 nF/V^2 v^3.
    let cubic = "cubic
V1 in 0 SIN(0.5 2 1k)
R1 in b 1k
X1 b 0 generic_test_charge_cubic c0=100n k=100n
.hb 1k 30
";
    let (out, err) = hb(cubic);
    assert_eq!(err, "");
    let miss = distance(
        &harmonics(&out, "b"),
        &reference(cubic, "v(b)", 1e3, 12, 1e-3),
    );
    assert!(miss < 1e-3, "{miss:.2e}");
}

#[test]
fn too_many_harmonics_for_the_memory() {
    let mut text = "diodes\nV1 in 0 SIN(0 1 1k)\n.model DM D(IS=1e-14)\n".to_owned();
    for k in 0..3000 {
        text += &format!("R{k} in a{k} 1k\nD{k} a{k} 0 DM\n");
    }
    let r = run(&(text.clone() + ".hb 1k 1000\n"), &[]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    let start = "t.cir: error E1156: .hb: 1000 harmonics of this circuit need ";
    assert!(r.err.starts_with(start), "{}", r.err);
    assert!(r.err.ends_with(" MiB, limit 1024 MiB\n"), "{}", r.err);
}

#[test]
fn malformed_lines() {
    let with = |line: &str| format!("{LOW_PASS}{line}\n");
    let at = |line: u32, text: &str| format!("t.cir:{line}: error: {text}");
    for line in [".hb", ".hb 1k", ".hb 1k 5 7"] {
        refused(
            &instead(LOW_PASS, line),
            &[],
            1,
            &at(5, ".hb: expected <f0> <harmonics>"),
        );
    }
    for line in [".hb 0 5", ".hb -1k 5"] {
        refused(
            &instead(LOW_PASS, line),
            &[],
            1,
            &at(5, ".hb: f0 must be > 0"),
        );
    }
    refused(
        &with(".hb 2k 3"),
        &[],
        1,
        &at(6, ".hb: only one line (first in line 5)"),
    );
    for (line, name) in [
        (".tran 1u 1m", ".tran"),
        (".dc V1 0 1 1", ".dc"),
        (".ac lin 1 1k 1k", ".ac"),
        (".noise v(out) V1 lin 1 1k 1k", ".noise"),
        (".pz in 0 out 0 vol pz", ".pz"),
    ] {
        let text = format!(".hb: not together with {name} in one netlist");
        refused(&with(line), &[], 1, &at(5, &text));
    }
    for (line, name) in [
        (".meas tran x max v(out)", ".meas"),
        (".fft v(out)", ".fft"),
    ] {
        refused(
            &with(line),
            &[],
            1,
            &at(6, &format!("{name}: not together with .hb")),
        );
    }
}

#[test]
fn options_and_files() {
    for (more, option) in [
        (&["--format", "bin", "-o", "x.bin"][..], "--format bin"),
        (&["--thin", "0.1"], "--thin"),
    ] {
        let message = format!("lohuwika: error: {option} cannot be used with .hb");
        refused(LOW_PASS, more, 2, &message);
    }
    let r = run(LOW_PASS, &["--save", "v(out)"]);
    assert_eq!(
        r.out.lines().next(),
        Some("harmonic,freq_hz,out_mag,out_phase")
    );
    let r = run(&format!("{LOW_PASS}.save i(v1)\n"), &[]);
    assert_eq!(
        r.out.lines().next(),
        Some("harmonic,freq_hz,i(v1)_mag,i(v1)_phase")
    );
    assert_eq!(run(LOW_PASS, &["--save", "v(x)"]).code, 1);
    let r = run(LOW_PASS, &["--record", "none"]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    let more = ["--record", "none", "--hb-time", "t.csv"];
    refused(
        LOW_PASS,
        &more,
        2,
        "lohuwika: error: --hb-time cannot be used with --record none",
    );
    let mut s = Scratch::new();
    let f = s.write("t.cir", LOW_PASS);
    let [csv, op, page] =
        ["out.csv", "op.csv", "page.html"].map(|n| s.path(n).to_string_lossy().into_owned());
    let r = cli(&[
        "run", &f, "-o", &csv, "--op-out", &op, "--report", "html", &page,
    ]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let file = |p: &str| std::fs::read_to_string(p).expect("table");
    assert_eq!(file(&csv), run(LOW_PASS, &[]).out);
    assert!(file(&op).contains("v(out)"));
    assert!(file(&page).contains("harmonic balance"));
    let r = cli(&["run", &f, "-o", &csv, "--hb-time", &csv]);
    assert_eq!(r.code, 2, "{}", r.err);
    assert!(r.err.contains("--hb-time"), "{}", r.err);
}

#[test]
fn other_commands_refuse_the_analysis() {
    let mut s = Scratch::new();
    let f = s.write("t.cir", LOW_PASS);
    let stepped = s.write(
        "s.cir",
        &LOW_PASS.replace("1k\nC1", "{x}\n.param x=1k\n.step param x 1k 2k 1k\nC1"),
    );
    let says = |args: &[&str], code: i32, text: &str| {
        let r = cli(args);
        assert_eq!((r.code, r.out.as_str()), (code, ""), "{args:?}: {}", r.err);
        assert!(r.err.contains(text), "{args:?}: {}", r.err);
    };
    let r = cli(&["run", &stepped]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (1, "step 1: error E1053\nstep 2: error E1053\n")
    );
    assert!(
        r.err.contains("error E1053: .step needs a .tran analysis"),
        "{}",
        r.err
    );
    let r = cli(&["run", &f, "--mc", "1"]);
    assert_eq!((r.code, r.out.as_str()), (1, "run 1: error E1063\n"));
    assert!(
        r.err
            .contains("error E1063: --mc and --wc needs a .tran analysis"),
        "{}",
        r.err
    );
    let test = "netlist = \"t.cir\"\n[[tests]]\nname = \"a\"\nrun = { analysis = \"tran\", stop = \"5 ms\" }\n\
                expect = [{ probe = \"v(out)\", at = \"1 ms\", min = \"0 V\" }]\n";
    let project = s.write("p.lohuwika.toml", test);
    let r = cli(&["test", &project]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!((r.out + &r.err).contains("no .tran directive"));
    says(
        &["run", &f, "--shoot", "1m"],
        2,
        "--shoot needs a .tran analysis",
    );
    says(
        &["run", &f, "--steady", "v(out)"],
        2,
        "--steady needs a .tran analysis",
    );
    says(
        &["robust", &f],
        1,
        "error E1316: robust needs a .tran analysis in the netlist",
    );
}

#[test]
fn import_of_a_schematic_keeps_the_line() {
    let mut s = Scratch::new();
    let asc = "Version 4\nSHEET 1 880 680\nWIRE 0 0 100 0\nTEXT 0 100 Left 2 !.hb 1k 5\n";
    let f = s.write("t.asc", asc);
    let net = s.path("t.cir").to_string_lossy().into_owned();
    let r = cli(&["import", "asc", &f, "-o", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    // TC-369-1: since LoHuWiKa#369 the line is copied, as `run` takes it.
    assert!(!r.err.contains("not supported by lohuwika"), "{}", r.err);
    let netlist = std::fs::read_to_string(&net).expect("netlist");
    assert!(netlist.lines().any(|l| l == ".hb 1k 5"), "{netlist}");
}

#[test]
fn c9_c10_links_of_the_page() {
    let (doc, base) = repo_doc("docs/api/hb.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("](shooting.md", "](no-such-page.md", 1);
    assert_eq!(broken_links(&bad, &base), ["no-such-page.md"]);
}

/// LoHuWiKa#370 C1: a delay of `wifi` and `rfam` changes nothing when it is a multiple of the period.
#[test]
fn t370_c1_delayed_interference() {
    for (source, delay, line) in [
        ("wifi(amp=5 burst=0.3m duty=30", "30m", ".hb 1k 40"),
        ("rfam(level=1 f=20k fm=1k depth=0.8", "7m", ".hb 1k 40"),
    ] {
        let text = |delay: &str| {
            format!(
                "t\nV1 in 0 {source}{delay})\nR1 in out 1k\nD1 out 0 DM\n.model DM D(IS=1e-14 N=1)\n{line}\n"
            )
        };
        let (at_once, _) = hb(&text(""));
        let (late, _) = hb(&text(&format!(" delay={delay}")));
        for net in ["in", "out"] {
            let (a, b) = (harmonics(&at_once, net), harmonics(&late, net));
            assert_eq!(a.len(), 41);
            for (k, (a, b)) in a.iter().zip(&b).enumerate() {
                assert!((*a - *b).abs() < 1e-6, "{source} {net} {k}: {a:?} {b:?}");
            }
        }
    }
}

/// LoHuWiKa#370 C3: a sine without a frequency would get the one of a transient.
#[test]
fn t370_c3_sine_without_a_frequency() {
    let text = LOW_PASS.replace("SIN(0 1 1k)", "SIN(0 5)");
    let message =
        "t.cir:2: error E1153: source v1 does not repeat with 1000 Hz: the sine has no frequency";
    refused(&text, &[], 1, message);
}

/// LoHuWiKa#370 C4, C5: tables that `.hb` does not use give a warning.
#[test]
fn t370_c4_c5_unused_tables() {
    let text = |part: &str| format!("t\nV1 in 0 SIN(0 1 1k)\n{part}\nR1 out 0 50\n.hb 1k 3\n");
    let (_, err) = hb(&text("X1 in out generic_ferrite_bead"));
    let want = "t.cir:3: warning: x1: z_vs_frequency and z_vs_current of part 'generic_ferrite_bead' have no \
                effect: harmonic balance uses L and R of the model\n";
    assert_eq!(err, want);
    let (_, err) = hb(&text("L1 in out 1u"));
    assert_eq!(err, "");
}
