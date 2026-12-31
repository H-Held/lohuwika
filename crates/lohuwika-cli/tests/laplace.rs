// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#078: `E`/`G` with `laplace=`.

use crate::support;

use support::{broken_links, cli, repo_doc, Run, Scratch};

/// Step of 1 V at 0 s into `lines`, run with `args`: the result and the rows (time, `v(out)`).
fn step(lines: &str, args: &[&str]) -> (Run, Vec<(f64, f64)>) {
    let mut s = Scratch::new();
    let netlist = format!("step\nV1 in 0 pulse(0 1 0 1p 1p 1 2)\n{lines}\n.end\n");
    let netlist = s.write("n.cir", &netlist);
    let csv = s.write("n.csv", "");
    let r = cli(&[&["run", &netlist, "-o", &csv], args].concat());
    let text = std::fs::read_to_string(&csv).expect("csv");
    let mut lines = text.lines();
    let head = lines.next().unwrap_or("");
    let column = head.split(',').position(|c| c == "v(out)").unwrap_or(0);
    let rows = lines
        .map(|l| {
            let cells: Vec<f64> = l.split(',').map(|c| c.parse().expect("number")).collect();
            (cells[0], cells[column])
        })
        .collect();
    (r, rows)
}

/// Largest distance of the rows from `f`.
fn distance(rows: &[(f64, f64)], f: impl Fn(f64) -> f64) -> f64 {
    assert!(rows.len() > 50, "{}", rows.len());
    rows.iter()
        .map(|&(t, v)| (v - f(t)).abs())
        .fold(0.0, f64::max)
}

fn low_pass(tau: f64) -> impl Fn(f64) -> f64 {
    move |t| 1.0 - lohuwika_math::exp(-t.max(0.0) / tau)
}

#[test]
fn c1_c2_c16_first_order_low_pass() {
    let e = "E1 out 0 in 0 laplace=1/(1+s*1m)\n.tran 10u 8m";
    let g = "G1 0 out in 0 Laplace = {1/(1+s*tau)}\nR1 out 0 1\n.param tau=1m\n.tran 10u 8m";
    for (lines, args) in [
        (e, &[][..]),
        (e, &["--fixed-step", "--max-step", "2u"][..]),
        (g, &[][..]),
        (
            "E1 out 0 in 0 laplace=1/(1+s*1m)\n.options method=gear\n.tran 1u 8m",
            &[][..],
        ),
    ] {
        let (r, rows) = step(lines, args);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let error = distance(&rows, low_pass(1e-3));
        assert!(error < 1e-3, "{lines}: {error}");
        // C16: the check sees a time constant that is 1 % off.
        assert!(distance(&rows, low_pass(1.01e-3)) > 3e-3);
    }
}

#[test]
fn c3_second_order_overshoot() {
    let lines = ".param w0=6283 z=0.3\n\
                 E1 out 0 in 0 laplace=w0^2/(s^2+2*z*w0*s+w0^2)\n.tran 1u 4m 0 2u";
    let (r, rows) = step(lines, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let peak = rows.iter().map(|r| r.1).fold(0.0, f64::max);
    // exp(-pi z / sqrt(1 - z^2)) = 0.372326
    let z = 0.3_f64;
    let want = lohuwika_math::exp(-std::f64::consts::PI * z / (1.0 - z * z).sqrt());
    assert!(((peak - 1.0) / want - 1.0).abs() < 5e-3, "{peak} {want}");
}

#[test]
fn c5_pure_delay() {
    let lines = "E1 out 0 in 0 laplace=exp(-s*1m)/(1+s*1m)\n.tran 10u 8m";
    let (r, rows) = step(lines, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let error = distance(&rows, |t| low_pass(1e-3)(t - 1e-3));
    assert!(error < 1e-3, "{error}");
    let late = distance(&rows, |t| low_pass(1e-3)(t - 1.01e-3));
    assert!(late > 5e-3, "{late}");
}

#[test]
fn c7_operating_point_is_h_of_zero() {
    let mut s = Scratch::new();
    for (h, want) in [
        ("5/(1+s)", 5.0),
        ("(3+s)/(2+s)", 1.5),
        ("4*s/(1+s)", 0.0),
        ("7", 7.0),
        ("exp(-s)*2/(1+s*1u)^20", 2.0),
    ] {
        let n = format!("op\nV1 in 0 1\nE1 out 0 in 0 laplace={h}\n.op\n.end\n");
        let r = cli(&["run", &s.write("n.cir", &n)]);
        let line = r.out.lines().find(|l| l.starts_with("v(out)"));
        let value = line.and_then(|l| l.split(',').nth(1)?.parse::<f64>().ok());
        let value = value.unwrap_or_else(|| panic!("{}{}", r.out, r.err));
        assert!(r.code == 0 && (value - want).abs() < 1e-6, "{h}: {value}");
    }
}

#[test]
fn c15_order_20() {
    let lines = "E1 out 0 in 0 laplace=1/(1+s*1u)^20\n.tran 10n 40u 0 10n";
    let (r, rows) = step(lines, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    // 1 - exp(-20) * sum of 20^k / k! for k < 20
    let sum = (1..20).fold((1.0, 1.0), |(term, sum), k| {
        let term = term * 20.0 / f64::from(k);
        (term, sum + term)
    });
    let want = 1.0 - lohuwika_math::exp(-20.0) * sum.1;
    assert!((want - 0.530).abs() < 1e-3);
    let near = rows
        .iter()
        .min_by(|a, b| (a.0 - 20e-6).abs().total_cmp(&(b.0 - 20e-6).abs()));
    let (t, v) = near.copied().expect("rows");
    assert!(
        (t - 20e-6).abs() < 6e-9 && (v / want - 1.0).abs() < 5e-3,
        "{t} {v}"
    );
}

#[test]
fn numerator_of_full_degree_and_two_sources() {
    // High-pass, inside a subcircuit used twice: states with their own names.
    let lines = ".subckt hp a b params: t=1m\nE1 b 0 a 0 laplace=s*t/(1+s*t)\n.ends\n\
                 X1 in out hp\nX2 in o2 hp t=2m\n.tran 10u 8m";
    let (r, rows) = step(lines, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let error = distance(&rows[1..], |t| lohuwika_math::exp(-t / 1e-3));
    assert!(error < 2e-3, "{error}");
}

#[test]
fn c4_c6_c9_c10_c12_c17_refused_expressions() {
    let term = "e1: laplace expression is not a rational function of s: ";
    for (h, want) in [
        ("1/(1+s^1.5)", format!("error E1120: {term}'s^1.5'")),
        (
            "exp(-s*1m)*exp(-s*1m)",
            format!("error E1120: {term}'exp(((-s)*0.001))*exp(((-s)*0.001))'"),
        ),
        ("sqrt(s)", format!("error E1120: {term}'sqrt(s)'")),
        (
            "s^2/(1+s)",
            "error E1121: e1: laplace numerator degree 2 above denominator degree 1".into(),
        ),
        (
            "1/(s-s)",
            "error E1122: e1: laplace denominator is zero".into(),
        ),
        (
            "1/(1+s)^25",
            "error E1123: e1: laplace order 25, limit 20".into(),
        ),
        (
            "1/(1+s*1e-200)^2",
            "error E1124: e1: laplace coefficients out of the number range".into(),
        ),
        ("1/(1+k*s)", "error: e1: unknown name 'k'".into()),
    ] {
        let (r, rows) = step(&format!("E1 out 0 in 0 laplace={h}\n.tran 1u 1m"), &[]);
        assert!(r.code == 1 && rows.is_empty(), "{h}: {}", r.err);
        assert!(
            r.err.trim_end().ends_with(&format!("n.cir:3: {want}")),
            "{}",
            r.err
        );
    }
    for kind in ["E", "G"] {
        let (r, rows) = step(&format!("{kind}1 out 0 laplace=1/(1+s)\n.tran 1u 1m"), &[]);
        let want = format!(
            "n.cir:3: error: {}1: laplace needs four nets: <out+> <out-> <in+> <in-> laplace=<expr>",
            kind.to_lowercase()
        );
        assert!(r.code == 1 && rows.is_empty(), "{}", r.err);
        assert!(r.err.trim_end().ends_with(&want), "{}", r.err);
    }
}

#[test]
fn c11_unstable_pole_is_a_warning() {
    let (r, rows) = step("E1 out 0 in 0 laplace=1/(1-s)\n.tran 1m 1 0 1m", &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let want = "n.cir:3: warning: e1: unstable pole at 1 rad/s";
    assert!(r.err.trim_end().ends_with(want), "{}", r.err);
    let error = distance(&rows, |t| 1.0 - lohuwika_math::exp(t));
    assert!(error < 5e-3, "{error}");
}

#[test]
fn c13_c14_page_has_valid_links() {
    let (doc, base) = repo_doc("docs/api/laplace.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("(import-asc.md", "(no-import-asc.md", 1);
    assert_eq!(broken_links(&bad, &base).len(), 1);
}
