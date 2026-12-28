// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#239: loop gain `.loop <probe>`. Every reference is a formula of the loop.

mod support;

use lohuwika_math::complex::Complex;
use std::f64::consts::PI;
use support::{broken_links, cli, repo_doc, Run, Scratch};

/// `run` of `text`; the file is called `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let mut args = vec!["run", f.as_str()];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// Rows of the table with `--ac-format ri`: frequency and loop gain.
fn curve(text: &str) -> (Vec<(f64, Complex)>, String) {
    let r = run(text, &["--ac-format", "ri"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let mut lines = r.out.lines();
    assert_eq!(lines.next(), Some("freq_hz,re(loop),im(loop)"));
    let rows = lines.map(|l| {
        let v: Vec<f64> = l.split(',').map(|v| v.parse().expect("number")).collect();
        (v[0], Complex::new(v[1], v[2]))
    });
    (rows.collect(), r.err)
}

/// Value and frequency of the line `<name> margin: <value> <unit> at <f> Hz`.
fn margin(err: &str, name: &str, unit: &str) -> (f64, f64) {
    let start = format!("{name} margin: ");
    let line = err.lines().find_map(|l| l.strip_prefix(&start));
    let line = line.unwrap_or_else(|| panic!("no {name} margin in {err}"));
    let words: Vec<&str> = line.split(' ').collect();
    assert_eq!((words[1], words[2], words[4]), (unit, "at", "Hz"), "{line}");
    let number = |k: usize| words[k].parse().expect("number");
    (number(0), number(3))
}

fn near(got: f64, want: f64, limit: f64) {
    assert!((got - want).abs() <= limit, "{got} for {want}");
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

/// T(s) = K / (s (1 + s / p2)), p2 = 1e6 rad/s, K = 2 p2 / 3.
const INTEGRATOR: &str = "t\nG1 a 0 x 0 1m\nC1 a 0 1.5n\nG2 0 y a 0 1m\nR2 y 0 1k\nC2 y 0 1n\n\
                          Vp y x 0\n.loop Vp\n";

#[test]
fn c3_phase_margin_of_60_degrees() {
    // The crossing lies between the points also with 2 of them per decade.
    for points in [2, 50] {
        let (rows, err) = curve(&format!("{INTEGRATOR}.ac dec {points} 100 10Meg\n"));
        for &(f, t) in &rows {
            let s = Complex::new(0.0, 2.0 * PI * f);
            // The engine puts 1 pS beside the source G1.
            let integrator = s + Complex::from(1e-12 / 1.5e-9);
            let want = Complex::from(2e6 / 3.0) / (integrator * (Complex::ONE + s * 1e-6));
            assert!((t - want).abs() < 1e-6 * want.abs(), "{f}: {t:?} {want:?}");
        }
        let (degrees, hz) = margin(&err, "phase", "deg");
        near(degrees, 60.0, 1e-3);
        near(hz, 1e6 / 3f64.sqrt() / (2.0 * PI), 1.0);
        // The phase only comes close to -180 degrees.
        assert!(err.ends_with("gain margin: none\n"), "{err}");
    }
}

/// Three equal poles at 1 kHz, `k` at DC. `R1` to `R3` with their capacitors, buffered.
fn three_poles(k: f64, probe: &str) -> String {
    let c = 1.0 / (2.0 * PI * 1e6);
    format!(
        "t\nE1 a 0 0 x {k}\nR1 a b 1k\nC1 b 0 {c}\nE2 c 0 b 0 1\nR2 c d 1k\nC2 d 0 {c}\n\
         E3 e 0 d 0 1\nR3 e y 1k\nC3 y 0 {c}\nVp {probe}\n.loop Vp\n"
    )
}

#[test]
fn both_margins_of_three_poles() {
    for k in [4.0, 16.0] {
        let text = format!("{}.ac dec 7 10 100k\n", three_poles(k, "y x 0"));
        let r = run(&text, &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert!(r.out.starts_with("freq_hz,mag_db(loop),phase_deg(loop)\n"));
        assert_eq!(r.err.lines().count(), 2, "{}", r.err);
        // |T| = k / (1 + w^2)^1.5 = 1, and phase -180 degrees at w = sqrt(3) with |T| = k / 8.
        let w = (lohuwika_math::powf(k, 2.0 / 3.0) - 1.0).sqrt();
        let (degrees, hz) = margin(&r.err, "phase", "deg");
        near(
            degrees,
            180.0 - 3.0 * lohuwika_math::atan(w).to_degrees(),
            1e-3,
        );
        near(hz, 1e3 * w, 0.01);
        let (db, hz) = margin(&r.err, "gain", "dB");
        near(db, -Complex::from(k / 8.0).db(), 1e-4);
        near(hz, 1e3 * 3f64.sqrt(), 0.01);
        assert_eq!((degrees > 0.0, db > 0.0), (k < 8.0, k < 8.0));
    }
}

/// A gain below 0 dB everywhere, and a phase that stays above -180 degrees.
#[test]
fn c6_no_crossing() {
    let text = "t\nG1 y 0 x 0 0.5m\nR1 y 0 1k\nC1 y 0 1n\nVp y x 0\n.loop Vp\n.ac dec 5 1 1Meg\n";
    let r = run(text, &[]);
    assert_eq!(r.code, 0);
    assert_eq!(r.err, "phase margin: none\ngain margin: none\n");
    assert_eq!(r.out.lines().count(), 32);
}

/// Both sides of the probe load each other; the result does not depend on the place.
#[test]
fn a_loaded_probe_at_two_places() {
    let loop_with = |one: &str, two: &str| {
        let text = format!(
            "t\nG1 {one} 0 x 0 20m\nR1 y1 0 1k\nC1 y1 0 2n\n{two}\nR2 x 0 500\nC2 x 0 3n\n\
             .loop Vp\n.ac dec 3 1k 10Meg\n"
        );
        curve(&text).0
    };
    let between = loop_with("y1", "Rs y1 z 200\nVp z x 0");
    let at_output = loop_with("g", "Vp g y1 0\nRs y1 x 200");
    assert_eq!((between.len(), at_output.len()), (13, 13));
    for (one, two) in between.iter().zip(&at_output) {
        let y = |r: f64, c: f64| Complex::new(1.0 / r, 2.0 * PI * one.0 * c);
        // Output current 20 mS v(x) into R1 || C1 || (Rs + R2 || C2).
        let input = Complex::ONE / y(500.0, 3e-9);
        let all = Complex::ONE / (y(1e3, 2e-9) + Complex::ONE / (input + Complex::from(200.0)));
        let want = all * 0.02 * input / (input + Complex::from(200.0));
        for t in [one.1, two.1] {
            assert!((t - want).abs() < 1e-6 * want.abs(), "{t:?} for {want:?}");
        }
    }
}

/// Middlebrook takes the passive way around the loop out: 0 without an amplifier.
#[test]
fn a_passive_ring_has_no_loop_gain() {
    let (rows, err) = curve(
        "t\nR1 y a 1k\nC1 a 0 1n\nR2 a x 2k\nR3 y 0 1k\nVp y x 0\n.loop Vp\n.ac dec 1 1k 1Meg\n",
    );
    assert!(rows.iter().all(|(_, t)| t.abs() < 1e-12), "{rows:?}");
    assert_eq!(err, "phase margin: none\ngain margin: none\n");
}

/// Delay of 1 ms and one pole: the phase goes on below -360 degrees.
#[test]
fn a_delay_turns_the_phase_more_than_once() {
    let text = "t\nE1 y 0 0 x laplace=20*exp(-s*1m)/(1+s*1m)\nR1 y 0 1k\nVp y x 0\n.loop Vp\n\
                .ac dec 200 1 10k\n";
    let (_, err) = curve(text);
    // |T| = 1 at w = sqrt(399) / 1 ms.
    let w = 399f64.sqrt();
    let phase = (w + lohuwika_math::atan(w)).to_degrees();
    assert!(phase > 720.0);
    let (degrees, hz) = margin(&err, "phase", "deg");
    near(degrees, 180.0 - phase, 1e-2);
    near(hz, 1e3 * w / (2.0 * PI), 0.01);
    // Many crossings of odd multiples of 180 degrees, one line.
    let line = err.lines().nth(1).expect("gain margin");
    assert!(line.contains(" (closest to 0 dB of "), "{line}");
}

/// The first phase alone does not tell -190 from 170 degrees; the slope does.
#[test]
fn the_turn_of_the_first_phase() {
    // Two integrators and a pole: always beyond -180 degrees, unstable.
    let lag = "t\nG1 a 0 x 0 1m\nC1 a 0 1u\nG2 b 0 a 0 1m\nC2 b 0 1u\nG3 y 0 b 0 1m\nR3 y 0 1k\n\
               C3 y 0 0.2u\nVp y x 0\n.loop Vp\n.ac dec 20 100 100k\n";
    let (rows, err) = curve(lag);
    let t = rows[0].1.degrees();
    assert!(t > 90.0, "{t}");
    // T = 1 / (w^2 sqrt(1 + (0.2 w)^2)), w in 1000 / s.
    let mut w = 1.0_f64;
    for _ in 0..100 {
        w = 1.0 / (1.0 + 0.04 * w * w).sqrt().sqrt();
    }
    let (degrees, hz) = margin(&err, "phase", "deg");
    near(degrees, -lohuwika_math::atan(0.2 * w).to_degrees(), 1e-2);
    near(hz, 1e3 * w / (2.0 * PI), 0.01);
    // Two high-passes of 1 kHz with gain 10: rises from +180 degrees, so the first crossing
    // has a lead.
    let c = 1.0 / (2.0 * PI * 1e6);
    let lead = format!(
        "t\nE1 a 0 0 x 10\nC1 a b {c}\nR1 b 0 1k\nE2 c 0 b 0 1\nC2 c y {c}\nR2 y 0 1k\nVp y x 0\n\
         .loop Vp\n.ac dec 20 10 100k\n"
    );
    let (_, err) = curve(&lead);
    // 10 w^2 / (1 + w^2) = 1 at w = 1 / 3, phase 180 - 2 atan(w).
    let (degrees, hz) = margin(&err, "phase", "deg");
    near(
        degrees,
        2.0 * lohuwika_math::atan(1.0 / 3.0).to_degrees(),
        1e-3,
    );
    near(hz, 1e3 / 3.0, 0.01);
}

#[test]
fn a_probe_against_the_signal_gives_a_notice() {
    let text = format!("{}.ac dec 7 10 100k\n", three_poles(4.0, "x y 0"));
    let r = run(&text, &[]);
    assert_eq!(r.code, 0);
    let notice = "notice: .loop: the signal seems to run from the second to the first node of vp: \
                  exchange its nodes\n";
    assert!(r.err.ends_with(notice), "{}", r.err);
}

#[test]
fn ac_values_and_saved_signals_have_no_effect() {
    let plain = format!("{INTEGRATOR}.ac dec 5 1k 1Meg\n");
    let want = run(&plain, &[]);
    let text = plain.replace("Vp y x 0\n", "Vp y x 0\nI1 0 a ac 3\n.save v(y)\n");
    let r = run(&text, &[]);
    assert_eq!((r.code, r.out.as_str()), (0, want.out.as_str()));
    let notice = "t.cir:9: notice: .save and .probe have no effect with .loop: the table has only \
                  the loop gain\n";
    assert_eq!(r.err, format!("{notice}{}", want.err));
    let r = run(&plain, &["--record", "none"]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "", want.err.as_str())
    );
}

#[test]
fn a_probe_in_a_subcircuit() {
    let ac = ".ac dec 5 1k 1Meg\n";
    let want = run(&format!("{INTEGRATOR}{ac}"), &[]);
    let body = INTEGRATOR.replace("t\n", "").replace(".loop Vp\n", "");
    let text = format!("t\n.subckt loop y\n{body}.ends\nX1 y loop\n.loop v.x1.vp\n{ac}");
    let r = run(&text, &[]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, want.out.as_str(), want.err.as_str())
    );
}

#[test]
fn c9_unknown_probe() {
    let text = INTEGRATOR.replace(".loop Vp", ".loop Vx") + ".ac dec 5 1k 1Meg\n";
    refused(
        &text,
        &[],
        1,
        "t.cir:8: error E1000: .loop: unknown signal 'vx'",
    );
}

#[test]
fn malformed_lines() {
    let ac = ".ac dec 5 1k 1Meg\n";
    let with = |line: &str| INTEGRATOR.replace(".loop Vp", line) + ac;
    let expected = "t.cir:8: error: .loop: expected <probe>, a voltage source in the loop";
    refused(&with(".loop"), &[], 1, expected);
    refused(&with(".loop Vp dec"), &[], 1, expected);
    refused(
        &with(".loop R2"),
        &[],
        1,
        "t.cir:8: error: .loop: 'r2' is not a voltage source",
    );
    refused(
        &with("I1 0 y 0\n.loop I1"),
        &[],
        1,
        "t.cir:9: error: .loop: 'i1' is not a voltage source",
    );
    refused(
        &with("V2 s 0 1\nR9 s 0 1k\n.loop V2"),
        &[],
        1,
        "t.cir:10: error: .loop: 'v2' ends at ground, it is not in a loop",
    );
    refused(
        &with(".loop Vp\n.loop Vp"),
        &[],
        1,
        "t.cir:9: error: .loop: only one line (first in line 8)",
    );
    for more in ["", ".tran 1u 1m\n", ".op\n"] {
        refused(
            &format!("{INTEGRATOR}{more}"),
            &[],
            1,
            "t.cir:8: error: .loop: needs a .ac line for the frequencies",
        );
    }
    refused(
        &(with(".loop Vp") + ".meas ac m max mag_db(y)\n"),
        &[],
        1,
        "t.cir:10: error: .meas: not together with .loop",
    );
    refused(
        &with(".loop Vp"),
        &["--save", "v(y)"],
        2,
        "lohuwika: error: --save cannot be used with .loop",
    );
}

#[test]
fn c7_c8_links_of_the_page() {
    let (doc, base) = repo_doc("docs/api/loop-gain.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    for heading in ["## Method", "## Limits"] {
        assert!(doc.contains(heading), "{heading}");
    }
    let bad = doc.replacen("](ac-analysis.md", "](no-such-page.md", 1);
    assert_eq!(broken_links(&bad, &base), ["no-such-page.md"]);
}

/// Margins of [`three_poles`] with gain 20: 180 - 3 atan(w) at w^2 = 20^(2/3) - 1, and 8 / 20.
fn margins_of_20(sweep: &str) {
    let r = run(&format!("{}{sweep}\n", three_poles(20.0, "y x 0")), &[]);
    let w = (lohuwika_math::powf(20.0, 2.0 / 3.0) - 1.0).sqrt();
    // Two lines: no warning and one crossing each.
    assert_eq!((r.code, r.err.lines().count()), (0, 2), "{}", r.err);
    assert!(!r.err.contains("crossings"), "{}", r.err);
    let (degrees, hz) = margin(&r.err, "phase", "deg");
    near(
        degrees,
        180.0 - 3.0 * lohuwika_math::atan(w).to_degrees(),
        1e-3,
    );
    near(hz, 1e3 * w, 0.01);
    let (db, hz) = margin(&r.err, "gain", "dB");
    near(db, Complex::from(8.0 / 20.0).db(), 1e-4);
    near(hz, 1e3 * 3f64.sqrt(), 0.01);
}

/// LoHuWiKa#327 C1: the phase turns by 251 degrees between the points. The table keeps the
/// points of `.ac`.
#[test]
fn t327_c1_few_points_give_the_right_margins() {
    for sweep in [".ac lin 2 100 100k", ".ac dec 1 1 100k", ".ac lin 3 1 1Meg"] {
        margins_of_20(sweep);
    }
    let text = format!("{}.ac lin 2 100 100k\n", three_poles(20.0, "y x 0"));
    let (rows, _) = curve(&text);
    let hz: Vec<f64> = rows.iter().map(|r| r.0).collect();
    assert_eq!(hz, [100.0, 1e5]);
}

/// LoHuWiKa#327 C2.
#[test]
fn t327_c2_ten_points_per_decade() {
    margins_of_20(".ac dec 10 1 100k");
}

/// LoHuWiKa#327: a resonance with Q = 100 between two points of `dec 10`. The phase turns by
/// 180 degrees within 1 % of the frequency; its direction is only seen inside.
#[test]
fn t327_a_sharp_resonance_turns_the_phase_to_the_right_side() {
    // T = 5 / (1 + s / (Q w0) + (s / w0)^2), then a pole at 2 w0; w0 = 1.1 kHz.
    let w0 = 2.0 * PI * 1.1e3;
    let (l, c) = (1.0 / w0, 1.0 / w0);
    let text = format!(
        "t\nE1 a 0 0 x 5\nR1 a b 0.01\nL1 b d {l}\nC1 d 0 {c}\nE2 e 0 d 0 1\nR2 e y 1k\n\
         C2 y 0 {}\nVp y x 0\n.loop Vp\n",
        1.0 / (2.0 * w0 * 1e3)
    );
    let margins = |sweep: &str| {
        let r = run(&format!("{text}{sweep}\n"), &[]);
        assert_eq!((r.code, r.err.lines().count()), (0, 2), "{}", r.err);
        (margin(&r.err, "phase", "deg"), margin(&r.err, "gain", "dB"))
    };
    let (fine, coarse) = (
        margins(".ac dec 2000 10 100k"),
        margins(".ac dec 10 10 100k"),
    );
    assert!(fine.0 .0 < 0.0 && fine.1 .0 < 0.0, "{fine:?}");
    near(coarse.0 .0, fine.0 .0, 1e-3);
    near(coarse.1 .0, fine.1 .0, 1e-3);
}
