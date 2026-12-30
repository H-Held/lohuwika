// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#067: pole-zero analysis `.pz`. Every reference is a formula of the circuit, written
//! out here; no value comes from the engine.

use crate::support;

use std::f64::consts::PI;
use std::fmt::Write;

use lohuwika_math::complex::Complex;
use support::{broken_links, cli, repo_doc, Run, Scratch, ROOT};

/// `run` of `text`; the file is called `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let library = format!("{ROOT}/library");
    let mut args = vec!["run", f.as_str()];
    if text.contains("generic_") {
        args.extend(["--library", &library]);
    }
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// Poles and zeros in Hz, and standard error.
struct Found {
    poles: Vec<Complex>,
    zeros: Vec<Complex>,
    err: String,
}

fn read(table: &str) -> [Vec<Complex>; 2] {
    let mut lines = table.lines();
    assert_eq!(lines.next(), Some("kind,real_hz,imag_hz"));
    let mut found = [Vec::new(), Vec::new()];
    for line in lines {
        let cells: Vec<&str> = line.split(',').collect();
        let [kind, re, im] = cells[..] else {
            panic!("{line}");
        };
        let number = |t: &str| t.parse::<f64>().expect("number");
        let k = match kind {
            "pole" => 0,
            "zero" => 1,
            _ => panic!("{line}"),
        };
        assert!(k == 1 || found[1].is_empty(), "poles come first: {table}");
        found[k].push(Complex::new(number(re), number(im)));
    }
    // Sorted by magnitude, then real part, then imaginary part.
    for list in &found {
        for two in list.windows(2) {
            let (a, b) = (two[0], two[1]);
            let equal = (a.abs() - b.abs()).abs() <= 1e-10 * b.abs();
            assert!(a.abs() < b.abs() || equal, "{table}");
        }
    }
    found
}

fn pz(text: &str) -> Found {
    let r = run(text, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let [poles, zeros] = read(&r.out);
    Found {
        poles,
        zeros,
        err: r.err,
    }
}

/// Every value of `want` (rad/s) is in `got` (Hz) once, and nothing else.
fn is(got: &[Complex], want: &[Complex], relative: f64) -> bool {
    let mut left = got.to_vec();
    let all = want.iter().all(|w| {
        let w = *w * (1.0 / (2.0 * PI));
        let near = left
            .iter()
            .position(|g| (*g - w).abs() <= relative * w.abs());
        near.map(|k| left.swap_remove(k)).is_some()
    });
    all && left.is_empty()
}

#[track_caller]
fn same(got: &[Complex], want: &[Complex], relative: f64) {
    assert!(is(got, want, relative), "{got:?} for {want:?} rad/s");
}

fn real<const N: usize>(values: [f64; N]) -> Vec<Complex> {
    values.map(Complex::from).to_vec()
}

/// Roots of `a s^2 + b s + c`.
fn quadratic(a: f64, b: f64, c: f64) -> Vec<Complex> {
    let under = b * b - 4.0 * a * c;
    if under < 0.0 {
        let (re, im) = (-b / (2.0 * a), (-under).sqrt() / (2.0 * a));
        vec![Complex::new(re, im), Complex::new(re, -im)]
    } else {
        let far = -(b + under.sqrt().copysign(b)) / 2.0;
        real([far / a, c / far])
    }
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

const LOW_PASS: &str = "t\nV1 in 0 0\nR1 in out 1k\nC1 out 0 1u\n.pz in 0 out 0 vol pz\n";

#[test]
fn c1_low_pass() {
    let r = run(LOW_PASS, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let [poles, zeros] = read(&r.out);
    assert_eq!((poles.len(), zeros.len()), (1, 0));
    assert!((poles[0].re + 159.15).abs() <= 1e-3 * 159.15);
    same(&poles, &real([-1e3]), 1e-11);
    // A pole 0.2 % away is not the right one.
    assert!(!is(&poles, &real([-1.002e3]), 1e-3));
    // The input needs no source of its own, and `cur` leaves it open: no way for the charge but
    // through the 1 kOhm to ground.
    let text = "t\nR0 in 0 1k\nR1 in out 1k\nC1 out 0 1u\n.pz in 0 out 0 vol pz\n";
    same(&pz(text).poles, &real([-1e3]), 1e-11);
    let f = pz(&text.replace("vol", "cur"));
    same(&f.poles, &real([-500.0]), 1e-11);
    assert!(f.zeros.is_empty());
}

#[test]
fn c2_series_resonance() {
    for (ohms, relative) in [(10.0, 1e-11), (1e3, 1e-11), (2.0 * 1e3_f64.sqrt(), 1e-6)] {
        let text = format!(
            "t\nV1 in 0 0\nR1 in a {ohms}\nL1 a out 1m\nC1 out 0 1u\n.pz in 0 out 0 vol pz\n"
        );
        let f = pz(&text);
        same(&f.poles, &quadratic(1e-9, ohms * 1e-6, 1.0), relative);
        assert!(f.zeros.is_empty());
        assert_eq!(f.err, "");
    }
    // At the inductor: two zeros at 0. At the resistor: one.
    let text = "t\nV1 in 0 0\nR1 in a 10\nL1 out 0 1m\nC1 a out 1u\n.pz in 0 out 0 vol pz\n";
    same(&pz(text).zeros, &real([0.0, 0.0]), 0.0);
    let text = "t\nV1 in 0 0\nR1 out 0 10\nL1 in a 1m\nC1 a out 1u\n.pz in 0 out 0 vol pz\n";
    same(&pz(text).zeros, &real([0.0]), 0.0);
}

#[test]
fn which_part_and_order() {
    let text =
        "t\nV1 in 0 0\nR1 in a 10\nL1 a out 1m\nC1 b 0 1u\nR2 out b 5\n.pz in 0 out 0 vol pz\n";
    // H = (1 + s 5 C) / (1 + s 15 C + s^2 L C)
    let all = run(text, &[]).out;
    let [poles, zeros] = read(&all);
    same(&poles, &quadratic(1e-9, 15e-6, 1.0), 1e-11);
    same(&zeros, &real([-2e5]), 1e-11);
    // The pair is exact, the negative imaginary part first.
    assert!(poles[0].im < 0.0 && poles[0].im == -poles[1].im && poles[0].re == poles[1].re);
    let only = |word: &str| run(&text.replace("vol pz", word), &[]).out;
    let lines = |kind: &str| -> String {
        let kept = |l: &&str| !l.starts_with(kind);
        all.lines().filter(kept).map(|l| format!("{l}\n")).collect()
    };
    assert_eq!(only("vol pol"), lines("zero"));
    assert_eq!(only("vol zer"), lines("pole"));
    // Exchanged nodes only change the sign of the transfer function.
    assert_eq!(run(&text.replace("in 0 out 0", "0 in 0 out"), &[]).out, all);
}

#[test]
fn c8_divider_has_no_poles() {
    let text = "t\nV1 in 0 0\nR1 in out 1k\nR2 out 0 1k\n.pz in 0 out 0 vol pz\n";
    let r = run(text, &[]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (0, "kind,real_hz,imag_hz\n", "")
    );
}

/// Ladder of `n` equal stages, driven by a voltage: the poles are
/// `-4/(R C) sin^2((2k-1) pi / (2 (2n+1)))`, k = 1 to n.
fn ladder(n: usize) -> (String, Vec<Complex>) {
    let mut text = "t\nV1 n0 0 0\n".to_owned();
    for k in 1..=n {
        let _ = writeln!(text, "R{k} n{} n{k} 1k\nC{k} n{k} 0 1n", k - 1);
    }
    let _ = writeln!(text, ".pz n0 0 n{n} 0 vol pz");
    let pole = |k: usize| {
        let angle = (2 * k - 1) as f64 * PI / (2 * (2 * n + 1)) as f64;
        let sine = lohuwika_math::sin(angle);
        Complex::from(-4e6 * sine * sine)
    };
    (text, (1..=n).map(pole).collect())
}

#[test]
fn ladders() {
    for n in [2, 7, 40, 150] {
        let (text, want) = ladder(n);
        let f = pz(&text);
        same(&f.poles, &want, 1e-9);
        assert!(f.zeros.is_empty(), "{n}: {:?}", f.zeros);
        assert_eq!(f.err, "");
    }
}

#[test]
fn c5_too_many_nodes() {
    let nodes = |n| ladder(n - 1).0;
    let line = |n: usize| 2 + 2 * (n - 1) + 1;
    for n in [3000, 2001] {
        let message = format!("t.cir:{}: error E1180: .pz: {n} nodes, limit 2000", line(n));
        refused(&nodes(n), &[], 1, &message);
    }
}

#[test]
fn c7_unknown_node() {
    for (k, name) in ["no", "in2", "x1.a", "b7"].into_iter().enumerate() {
        let mut at = ["in", "0", "out", "gnd"];
        at[k] = name;
        let text = LOW_PASS.replace("in 0 out 0", &at.join(" "));
        let message = format!("t.cir:5: error E1181: .pz: unknown node '{name}'");
        refused(&text, &[], 1, &message);
    }
    let text = LOW_PASS.replace("in 0 out 0", "in 0 out gnd");
    assert_eq!(pz(&text).poles.len(), 1);
}

#[test]
fn twin_t_notch() {
    // Balanced: zeros at +-j/(R C) and -1/(R C). Poles for a voltage at the input and no load:
    // the real pole -1/(R C) and the roots of 1 + 4 s R C + (s R C)^2.
    let text = "t\nV1 in 0 0\nR1 in a 10k\nR2 a out 10k\nC3 a 0 20n\nC1 in b 10n\nC2 b out 10n\n\
                R3 b 0 5k\n.pz in 0 out 0 vol pz\n";
    let f = pz(text);
    let w = 1e4;
    let mut want = quadratic(1.0, 4.0 * w, w * w);
    want.push(Complex::from(-w));
    same(&f.poles, &want, 1e-9);
    let zeros = [
        Complex::new(0.0, w),
        Complex::new(0.0, -w),
        Complex::from(-w),
    ];
    same(&f.zeros, &zeros, 1e-9);
    assert_eq!(
        f.err,
        "notice: .pz: poles that are zeros too: 1, first at -1591.55 Hz. The output does not \
         show them\n"
    );
}

#[test]
fn a_hidden_pole_and_a_near_one() {
    // The low-pass at the output again: seen from `in`, all poles are zeros too.
    let f = pz(&LOW_PASS.replace("out 0 vol", "in 0 vol"));
    same(&f.poles, &real([-1e3]), 1e-11);
    same(&f.zeros, &real([-1e3]), 1e-11);
    assert!(f.err.contains("poles that are zeros too: 1,"), "{}", f.err);
    // A compensated divider, 0.1 % beside the balance: both stay, 0.1 % apart, no notice.
    let text = "t\nV1 in 0 0\nR1 in out 9k\nC1 in out 1.001n\nR2 out 0 1k\nC2 out 0 9n\n\
                .pz in 0 out 0 vol pz\n";
    let f = pz(text);
    same(&f.zeros, &real([-1.0 / (9e3 * 1.001e-9)]), 1e-10);
    let siemens = 1.0 / 9e3 + 1e-3;
    same(&f.poles, &real([-siemens / 10.001e-9]), 1e-10);
    assert_eq!(f.err, "");
}

#[test]
fn equal_stages_behind_buffers_stay_exact() {
    // Eight equal poles: as one polynomial they would be known to 1 % only.
    let mut text = "t\nV1 b0 0 0\n".to_owned();
    for k in 1..=8 {
        let _ = writeln!(
            text,
            "R{k} b{} a{k} 1k\nC{k} a{k} 0 1n\nE{k} b{k} 0 a{k} 0 1",
            k - 1
        );
    }
    text += ".pz b0 0 b8 0 vol pz\n";
    let f = pz(&text);
    same(&f.poles, &[Complex::from(-1e6); 8], 1e-12);
    assert!(f.zeros.is_empty() && f.err.is_empty(), "{}", f.err);
}

#[test]
fn equal_stages_in_a_loop() {
    // (1 + s T)^9 = -1e-30: nine poles on a small circle around -1/T, 4.6e-4 / T wide. As one
    // polynomial with rounded coefficients they would be a circle of 1.7e-2 / T.
    let mut text = "t\nV1 in 0 0\nB1 b0 0 v=v(in)-1e-30*v(b9)\n".to_owned();
    for k in 1..=9 {
        let _ = writeln!(
            text,
            "R{k} b{} a{k} 1k\nC{k} a{k} 0 1n\nE{k} b{k} 0 a{k} 0 1",
            k - 1
        );
    }
    text += ".pz in 0 b9 0 vol pz\n";
    let f = pz(&text);
    let radius = lohuwika_math::powf(1e-30, 1.0 / 9.0);
    let want: Vec<Complex> = (0..9)
        .map(|k| {
            let turn = Complex::polar(radius, 180.0 + 40.0 * f64::from(k));
            (turn - Complex::ONE) * 1e6
        })
        .collect();
    same(&f.poles, &want, 1e-9);
    assert!(!is(&f.poles, &[Complex::from(-1e6); 9], 1e-4));
    assert!(f.zeros.is_empty());
    assert_eq!(f.err, "");
}

#[test]
fn what_rounding_hides_is_told() {
    // V(a) - V(b) = 1/2 - R4 / (R3 + R4 + s C R3 R4): the zero (R4 - R3) / (C R3 R4) comes from the
    // difference of two arms. 1e-9 of them is still exact to 1e-6, of 1e-14 rounding (1e-16)
    // leaves some percent.
    let bridge = |ohms: &str, farad: &str| {
        pz(&format!(
            "t\nV1 in 0 0\nR1 in a 1k\nR2 a 0 1k\nR3 in b 1k\nR4 b 0 {ohms}\nC4 b 0 {farad}\n\
             .pz in 0 a b vol pz\n"
        ))
    };
    let f = bridge("1000.000001", "1n");
    same(&f.zeros, &real([1e-6 / (1e-9 * 1e6)]), 1e-6);
    assert_eq!(f.err, "");
    let f = bridge("1000.00000000001", "10f");
    let want = 1e-11 / (1e-14 * 1e6);
    assert_eq!(f.zeros.len(), 1);
    assert!(is(&f.zeros, &real([want]), 0.2), "{:?}", f.zeros);
    let warning = "warning: .pz: the zero at ";
    assert!(f.err.contains(warning), "{}", f.err);
    assert!(f
        .err
        .contains(" Hz is not certain: rounding can move it by "));
}

#[test]
fn bipolar_stage() {
    // Hybrid-pi with the capacitances of the junctions left out: Cp and Cm are parts here.
    // Zero of the feedback capacitance at +gm / Cm, poles of the 2 x 2 node matrix.
    let text = "t\nV1 vcc 0 10\nI1 0 b 10u\nRs in b 10k\nCs in 0 1u\nQ1 c b 0 qx\nRc vcc c 5k\n\
                Cp b 0 20p\nCm b c 2p\n.model qx NPN(is=1e-15 bf=100)\n";
    // `in` is held by the voltage input. The bias current then comes from I1 alone: with `in`
    // at the voltage of the base in the operating point (Cs carries no DC).
    let f = pz(&format!("{text}.pz in 0 c 0 vol pz\n"));
    let (ic, vt) = (1e-3, 0.025_85);
    let (gm, gp, gs, gl) = (ic / vt, ic / vt / 100.0, 1e-4, 2e-4);
    let (cp, cm) = (20e-12, 2e-12);
    // (gs + gp + s (cp + cm)) (gl + s cm) + s cm (gm - s cm) = 0
    let a = cp * cm;
    let b = (gs + gp) * cm + gl * (cp + cm) + gm * cm;
    let c = (gs + gp) * gl;
    same(&f.poles, &quadratic(a, b, c), 1e-4);
    same(&f.zeros, &real([gm / cm]), 1e-4);
    assert_eq!(f.err, "", "a zero on the right is stable");
}

#[test]
fn unstable_circuit_and_transfer_function() {
    // H = (s + 200) (s - 50) / ((s - 30) (s^2 + 20 s + 1e4))
    let text = "t\nV1 in 0 0\nR0 in 0 1k\n\
                E1 out 0 in 0 laplace=(s+200)*(s-50)/((s-30)*(s^2+20*s+1e4))\n\
                R1 out 0 1k\n.pz in 0 out 0 vol pz\n";
    let f = pz(text);
    let mut want = quadratic(1.0, 20.0, 1e4);
    want.push(Complex::from(30.0));
    same(&f.poles, &want, 1e-9);
    same(&f.zeros, &real([-200.0, 50.0]), 1e-9);
    let notice = "notice: .pz: poles with a positive real part: 1. The circuit is not stable\n";
    assert!(f.err.ends_with(notice), "{}", f.err);
}

#[test]
fn wide_range_of_time_constants() {
    // 1 ps to 1000 s behind buffers, and in one ladder: two poles 1e12 apart.
    let text = "t\nV1 in 0 0\nR1 in a 1\nC1 a 0 1p\nR2 a out 1Meg\nC2 out 0 1m\n\
                .pz in 0 out 0 vol pz\n";
    let f = pz(text);
    // 1 + s (R1 C1 + R1 C2 + R2 C2) + s^2 R1 C1 R2 C2
    let want = quadratic(1e-12 * 1e3, 1e-12 + 1e-3 + 1e3, 1.0);
    same(&f.poles, &want, 1e-9);
    assert!(f.zeros.is_empty() && f.err.is_empty(), "{}", f.err);
}

#[test]
fn library_op_amp() {
    // Integrator with a zero: the feedback has R2 = 10 kOhm and C = 10 nF in series, a wide
    // op-amp puts the zero at -1/(R2 C) = -1e4 rad/s.
    let text = "t\nVp vp 0 15\nVn vn 0 -15\nV1 in 0 0\nR1 in n 10k\nR2 n x 10k\nC1 x out 10n\n\
                R3 n out 1Meg\nXU1 0 n out vp vn generic_opamp\n.pz in 0 out 0 vol pz\n";
    let f = pz(text);
    let near = |list: &[Complex], w: f64, limit: f64| {
        list.iter()
            .any(|z| (*z * (2.0 * PI) - Complex::from(w)).abs() < limit * w.abs())
    };
    assert!(near(&f.zeros, -1e4, 0.01), "{:?}", f.zeros);
    // (R2 + R3) C: the pole of the feedback network.
    assert!(
        near(&f.poles, -1.0 / (1.01e6 * 1e-8), 0.01),
        "{:?}",
        f.poles
    );
    assert!(!f.err.contains("warning"), "{}", f.err);
}

#[test]
fn no_list_no_solution_no_influence() {
    let delay = "t\nV1 in 0 0\nR1 in 0 1k\nE1 out 0 in 0 laplace=exp(-s*1m)\nR2 out 0 1k\n\
                 .pz in 0 out 0 vol pz\n";
    refused(
        delay,
        &[],
        1,
        "t.cir: error E1182: .pz: element e1 (model e) has a delay or an own function of the \
         frequency: no finite list of poles and zeros",
    );
    // The input voltage closes a loop of voltage sources.
    let text = "t\nV1 in a 0\nV2 a 0 0\nR1 in out 1k\nC1 out 0 1u\n.pz in 0 out 0 vol pz\n";
    refused(
        text,
        &[],
        1,
        "t.cir: error E1183: .pz: the circuit has no unique solution at any frequency, for \
         example a loop of voltage sources with the input",
    );
    // Its current goes: V2 alone is no loop.
    assert_eq!(
        pz(&text.replace("in 0 out 0 vol", "in a out 0 vol"))
            .poles
            .len(),
        1
    );
    // No way to the output, by the pattern and by a balanced bridge. The poles are given.
    let message = "t.cir: error E1184: .pz: the input has no influence on the output: no \
                   transfer function, no zeros\n";
    let apart = "t\nV1 in 0 0\nR1 in 0 1k\nR2 out 0 1k\nC2 out 0 1u\n.pz in 0 out 0 vol pz\n";
    let bridge = "t\nV1 in 0 0\nR1 in a 1k\nR2 a 0 3k\nR3 in b 1.1k\nR4 b 0 3.3k\nR5 a b 700\n\
                  C5 a b 1u\n.pz in 0 a b vol pz\n";
    for (text, siemens) in [(apart, 1e-3), (bridge, 1.0 / 700.0 + 1.0 / (750.0 + 825.0))] {
        let r = run(text, &[]);
        assert_eq!((r.code, r.err.as_str()), (1, message));
        let [poles, zeros] = read(&r.out);
        same(&poles, &real([-siemens / 1e-6]), 1e-9);
        assert!(zeros.is_empty());
        refused(
            &text.replace("vol pz", "vol zer"),
            &[],
            1,
            message.trim_end(),
        );
        assert_eq!(run(&text.replace("vol pz", "vol pol"), &[]).code, 0);
    }
    // 1 % beside the balance there is an influence: one zero, where the two halves are equal.
    assert_eq!(run(&bridge.replace("3.3k", "3.333k"), &[]).code, 0);
}

/// LoHuWiKa#344: the zeros alone know a circuit without a unique solution too, by its loop of
/// sources and by a part that floats (there the input reaches the output).
#[test]
fn zeros_alone_of_a_circuit_without_a_solution() {
    let looped = "t\nV1 in a 0\nV2 a 0 0\nR1 in out 1k\nC1 out 0 1u\n.pz in 0 out 0 vol pz\n";
    let message = "t.cir: error E1183: .pz: the circuit has no unique solution at any frequency, \
                   for example a loop of voltage sources with the input";
    for wanted in ["pz", "pol", "zer"] {
        let text = looped.replace(" pz\n", &format!(" {wanted}\n"));
        refused(&text, &[], 1, message);
    }
    // With a resistor in the loop there is one solution.
    let open = looped.replace("V2 a 0 0", "R2 a 0 1");
    let r = run(&open.replace("vol pz", "vol zer"), &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

#[test]
fn malformed_lines() {
    let with = |line: &str| LOW_PASS.replace(".pz in 0 out 0 vol pz", line);
    let syntax = "t.cir:5: error: .pz: expected <in+> <in-> <out+> <out-> vol|cur pol|zer|pz";
    for line in [
        ".pz",
        ".pz in 0 out 0",
        ".pz in 0 out 0 vol",
        ".pz in 0 out 0 volt pz",
        ".pz in 0 out 0 vol all",
        ".pz in 0 out 0 vol pz 1",
        ".pz in out vol pz",
    ] {
        refused(&with(line), &[], 1, syntax);
    }
    let one = |line: &str, message: &str| {
        refused(&with(line), &[], 1, &format!("t.cir:5: error: {message}"));
    };
    one(
        ".pz in in out 0 vol pz",
        ".pz: both nodes of the input are the same",
    );
    one(
        ".pz in 0 0 gnd vol pz",
        ".pz: both nodes of the output are the same",
    );
    let two = |more: &str, line: usize, message: &str| {
        let text = format!("{LOW_PASS}{more}\n");
        refused(&text, &[], 1, &format!("t.cir:{line}: error: {message}"));
    };
    two(
        ".pz in 0 out 0 vol pol",
        6,
        ".pz: only one line (first in line 5)",
    );
    for (line, name) in [
        (".tran 1u 1m", ".tran"),
        (".ac dec 1 1 10", ".ac"),
        (".dc V1 0 1 1", ".dc"),
        (".noise v(out) V1 dec 1 1 10", ".noise"),
    ] {
        two(
            line,
            5,
            &format!(".pz: not together with {name} in one netlist"),
        );
    }
    two(".meas tran m max v(out)", 6, ".meas: not together with .pz");
    two(".fft v(out)", 6, ".fft: not together with .pz");
}

#[test]
fn options_and_files() {
    for (more, option) in [
        (&["--format", "bin", "-o", "x.bin"][..], "--format bin"),
        (&["--thin", "0.1"], "--thin"),
        (&["--save", "v(out)"], "--save"),
    ] {
        let message = format!("lohuwika: error: {option} cannot be used with .pz");
        refused(LOW_PASS, more, 2, &message);
    }
    let r = run(&format!("{LOW_PASS}.save v(out)\n"), &["--record", "none"]);
    let notice = "t.cir:6: notice: .save and .probe have no effect with .pz\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", notice));
    let mut s = Scratch::new();
    let f = s.write("t.cir", LOW_PASS);
    let [csv, op, missing] =
        ["out.csv", "op.csv", "no/such/out.csv"].map(|n| s.path(n).to_string_lossy().into_owned());
    let r = cli(&["run", &f, "-o", &csv, "--op-out", &op]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let file = |p: &str| std::fs::read_to_string(p).expect("table");
    assert_eq!(file(&csv), run(LOW_PASS, &[]).out);
    assert!(file(&op).contains("v(out)"));
    let r = cli(&["run", &f, "-o", &missing]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains(&missing), "{}", r.err);
}

#[test]
fn c4_c9_c10_links_of_the_page() {
    let (doc, base) = repo_doc("docs/api/pole-zero.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("](ac-analysis.md", "](no-such-page.md", 1);
    assert_eq!(broken_links(&bad, &base), ["no-such-page.md"]);
}

mod speed_medium {
    use super::*;

    #[test]
    fn ladder_with_1000_nodes() {
        let (text, want) = ladder(999);
        let f = pz(&text);
        same(&f.poles, &want, 1e-6);
        assert!(f.zeros.is_empty());
        assert_eq!(f.err, "");
    }
}
