// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#216: charge elements `q(V)` and `ddt()` in parts. Circuits and test parts in
//! `data/charge/`, limits of the requirements in `data/charge/limits.txt`.

use crate::support;

use std::path::Path;

use support::{broken_links, cli, repo_doc, Run, Scratch, Table};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/charge");

/// A limit of `limits.txt`.
fn limit(name: &str) -> f64 {
    let text = std::fs::read_to_string(format!("{DIR}/limits.txt")).expect("limits");
    text.lines()
        .filter(|l| !l.starts_with('#'))
        .find_map(|l| l.strip_prefix(name)?.strip_prefix(' '))
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or_else(|| panic!("limit {name}"))
}

fn netlist(name: &str) -> String {
    std::fs::read_to_string(format!("{DIR}/{name}")).expect("netlist")
}

/// `run` of `text` with the test library and `more`; the file is `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let lib = format!("{DIR}/lib");
    let mut args = vec!["run", "--library", lib.as_str(), f.as_str()];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir").replace('\\', "/");
    r
}

/// Table of a run without any message.
fn table(text: &str, more: &[&str]) -> Table {
    let r = run(text, more);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{text}");
    Table::parse(&r.out)
}

/// `text` with `from` replaced by `to`, which must occur once.
fn with(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// Points where column `a` misses column `b` by more than R4 allows: `<a> at <t>: <x> != <y>`.
fn misses(t: &Table, pairs: &[(&str, &str)]) -> Vec<String> {
    let (rel, abs) = (limit("rel"), limit("abs"));
    let time = t.col("time");
    let mut out = Vec::new();
    for (a, b) in pairs {
        for (k, (x, y)) in t.col(a).iter().zip(t.col(b)).enumerate() {
            // A NaN is a miss too.
            let close = (x - y).abs() <= rel * y.abs() + abs;
            if !close {
                out.push(format!("{a} at {}: {x:e} != {y:e}", time[k]));
            }
        }
    }
    out
}

const LINEAR_PAIRS: [(&str, &str); 2] = [("v(b)", "v(a)"), ("i(vmb)", "i(vma)")];

#[test]
fn c1_linear_equivalent() {
    let t = table(&netlist("lin.cir"), &[]);
    assert!(t.col("time").len() > 1000);
    assert_eq!(misses(&t, &LINEAR_PAIRS), Vec::<String>::new());
}

#[test]
fn c12_capacitance_off_by_1e_3_is_rejected() {
    let text = with(&netlist("lin.cir"), "C1 a2 0 1n", "C1 a2 0 1.001n");
    let t = table(&text, &[]);
    let m = misses(&t, &LINEAR_PAIRS);
    assert!(m.len() > t.col("time").len() / 2, "{}", m.len());
}

/// `lin.cir` with the B element `c ddt(v)` in place of the charge.
/// C3: X1 is `i = c ddt(v)`. Like every B element it has GMIN = 1e-12 S across its nodes (SPICE
/// GMIN), up to 2e-12 A at 2 V: above the absolute 1e-12 A of R4. So the linear side gets the
/// same 1e12 Ohm, and both sides are the same circuit.
fn ddt_netlist(farads: &str) -> String {
    let instance = format!("X1 b2 0 generic_test_ddt c={farads}");
    let text = with(
        &netlist("lin.cir"),
        "X1 b2 0 generic_test_charge_linear c=1n",
        &instance,
    );
    with(&text, "C1 a2 0 1n\n", "C1 a2 0 1n\nRg a2 0 1e12\n")
}

#[test]
fn c3_ddt_in_part() {
    let t = table(&ddt_netlist("1n"), &[]);
    assert_eq!(misses(&t, &LINEAR_PAIRS), Vec::<String>::new());
    // Negative: another capacitance in the expression is seen.
    let t = table(&ddt_netlist("1.001n"), &[]);
    assert!(misses(&t, &LINEAR_PAIRS).len() > t.col("time").len() / 2);
}

#[test]
fn c4_ddt_in_a_netlist_is_e0500() {
    let text = "t\n.param p={ddt(1)}\nV1 a 0 1\nR1 a 0 1\n.tran 1u 2u\n.end\n";
    let r = run(text, &[]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            1,
            "",
            "t.cir:2: error E0500: ddt() is only allowed in part expressions\n"
        )
    );
    let text = "t\nV1 a 0 sin(0 1 1k)\nR1 a b 1\nB1 b 0 I={1n*ddt(v(b))}\n.tran 1u 2u\n.end\n";
    let r = run(text, &[]);
    assert_eq!(
        (r.code, r.out.as_str(), r.err.as_str()),
        (
            1,
            "",
            "t.cir:4: error E0500: ddt() is only allowed in part expressions\n"
        )
    );
}

/// `q = c0 v + k v^3` of `generic_test_charge_cubic` with `c0` = 1 nF, `k` = 1 nF/V^2.
fn cubic_q(v: f64) -> f64 {
    1e-9 * v + 1e-9 * v * v * v
}

/// Largest `|integral of i dt - (q(v(t)) - q(v(t1)))|` over the accepted points from `t1`, the
/// first point after the start; the integral by the trapezoid rule. With its time.
fn charge_error(time: &[f64], v: &[f64], i: &[f64]) -> (f64, f64) {
    let (mut integral, mut worst) = (0.0, (0.0, 0.0));
    for k in 2..time.len() {
        integral += 0.5 * (time[k] - time[k - 1]) * (i[k] + i[k - 1]);
        let e = (integral - (cubic_q(v[k]) - cubic_q(v[1]))).abs();
        if e > worst.0 || e.is_nan() {
            worst = (e, time[k]);
        }
    }
    worst
}

/// `cubic.cir` with fixed steps of T/50: time, voltage and current of the charge.
fn cubic_run() -> (Vec<f64>, Vec<f64>, Vec<f64>) {
    let t = table(&netlist("cubic.cir"), &["--fixed-step"]);
    let time = t.col("time").to_vec();
    assert!((time[time.len() - 1] - 0.1).abs() < 1e-12, "100 periods");
    // The fixed steps of T/50 are cut where a step leaves the interpolation of the sine.
    assert_eq!(time[1], 20e-6);
    (time, t.col("v(c)").to_vec(), t.col("i(vm)").to_vec())
}

mod speed_medium {
    use super::*;

    #[test]
    fn c5_conserves_charge() {
        let (time, v, i) = cubic_run();
        let (e, at) = charge_error(&time, &v, &i);
        assert!(e <= limit("charge"), "{e:e} C at {at} s");
    }

    #[test]
    fn c6_capacitance_times_dv_is_rejected() {
        // The same voltages, with the current C(v) dv/dt of the step that ends at each point.
        let (time, v, _) = cubic_run();
        let mut i = vec![0.0; time.len()];
        for k in 1..time.len() {
            let farads = 1e-9 + 3e-9 * v[k] * v[k];
            i[k] = farads * (v[k] - v[k - 1]) / (time[k] - time[k - 1]);
        }
        let (e, at) = charge_error(&time, &v, &i);
        assert!(e > limit("charge"), "{e:e} C at {at} s");
    }
}

/// Plateau of `miller.cir` and its reference `Qgd / I`: the drain falls from 99.9 % to 0.1 %
/// of 10 V. Qgd is the charge of `cgd0 v0 atan(vdg / v0)` from vdg = 10 V - vth to -vth.
fn plateau(cgd0: &str) -> (f64, f64) {
    let text = with(
        &netlist("miller.cir"),
        "generic_test_gate_charge\n",
        &format!("generic_test_gate_charge cgd0={cgd0}\n"),
    );
    let t = table(&text, &[]);
    let (time, vd) = (t.col("time"), t.col("v(d)"));
    let cross = |level: f64| {
        (1..time.len())
            .find(|&k| vd[k] < level && vd[k - 1] >= level)
            .map(|k| {
                let f = (vd[k - 1] - level) / (vd[k - 1] - vd[k]);
                time[k - 1] + f * (time[k] - time[k - 1])
            })
            .expect("drain crosses the level")
    };
    let length = cross(0.01) - cross(9.99);
    let (v0, vth, amps) = (2.0, 3.0, 1e-3);
    let q = |vdg: f64| 10e-9 * v0 * lohuwika_math::atan(vdg / v0);
    (length, (q(10.0 - vth) - q(-vth)) / amps)
}

#[test]
fn c7_miller_plateau() {
    let (length, reference) = plateau("10n");
    assert!(
        (length - reference).abs() <= limit("plateau") * reference,
        "{length:e} s, Qgd / I = {reference:e} s"
    );
}

#[test]
fn c8_no_plateau_without_qgd() {
    let (_, reference) = plateau("10n");
    let (length, _) = plateau("0");
    assert!(
        length < limit("plateau") * reference,
        "{length:e} s against {reference:e} s"
    );
}

#[test]
fn c9_charge_with_a_kink_at_0_v() {
    // q = c abs(v) through 0 V: the slope jumps from -c to c.
    let text = "t\nV1 a 0 sin(0 1 1k)\nVm a b 0\nX1 b 0 generic_test_charge_abs c=1n\n\
                .tran 1u 3m\n.end\n";
    let t = table(text, &[]);
    let i = t.col("i(vm)");
    assert!(i.iter().all(|x| x.is_finite()));
    assert!((t.col("time")[i.len() - 1] - 3e-3).abs() < 1e-12);
}

#[test]
fn ac_of_a_charge_equals_the_capacitor() {
    let text = with(&netlist("lin.cir"), ".tran 1u 3m", ".ac dec 10 1k 10meg");
    let text = with(&text, "V1 in 0 sin(0 2 1k)", "V1 in 0 0 ac 1");
    let r = run(&text, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let t = Table::parse(&r.out);
    let pairs = [
        ("mag_db(b)", "mag_db(a)"),
        ("phase_deg(b)", "phase_deg(a)"),
        ("mag_db(i(vmb))", "mag_db(i(vma))"),
        ("phase_deg(i(vmb))", "phase_deg(i(vma))"),
    ];
    let rel = limit("rel");
    for (a, b) in pairs {
        let (x, y) = (t.col(a), t.col(b));
        assert_eq!(x.len(), 41);
        let close = |(x, y): (&f64, &f64)| (x - y).abs() <= rel * y.abs().max(1.0);
        assert!(x.iter().zip(y).all(close), "{a}");
    }
    // Negative: 0.1 % more capacitance is seen in the phase.
    let text = with(&text, "C1 a2 0 1n", "C1 a2 0 1.001n");
    let t = Table::parse(&run(&text, &[]).out);
    let (x, y) = (t.col("phase_deg(b)"), t.col("phase_deg(a)"));
    assert!(x.iter().zip(y).any(|(x, y)| (x - y).abs() > 1e-3));
}

#[test]
fn c10_docs_list_charge_and_ddt() {
    let (spec, base) = repo_doc("library/SPEC.md");
    assert!(
        spec.contains("| `charge` charge element (only in `elements`) |"),
        "SPEC 9.2 row"
    );
    assert!(spec.contains("`ddt(x)`"), "SPEC 15.3 row");
    assert!(spec.contains("E0500 ddt() is only allowed in part expressions"));
    assert_eq!(broken_links(&spec, &base), Vec::<String>::new());
    let (api, base) = repo_doc("docs/api/library.md");
    assert!(api.contains("type = \"charge\""));
    assert_eq!(broken_links(&api, &base), Vec::<String>::new());
}

#[test]
fn c11_broken_link_in_a_copy_is_found() {
    let (spec, base) = repo_doc("library/SPEC.md");
    let mut s = Scratch::new();
    let copy = s.write(
        "SPEC.md",
        &format!("{spec}\nSee [q](docs/no-such-charge.md).\n"),
    );
    let text = std::fs::read_to_string(&copy).expect("copy");
    assert_eq!(broken_links(&text, &base), vec!["docs/no-such-charge.md"]);
    assert!(!Path::new(&base).join("docs/no-such-charge.md").exists());
}

#[test]
fn run_with_a_charge_without_q_is_e0501() {
    // A copy of the test library whose linear charge has no `q`; the part file stays as it was.
    let mut s = Scratch::new();
    let lib = format!("{DIR}/lib");
    let part = std::fs::read_to_string(format!("{lib}/parts/generic_test_charge_linear.toml"))
        .expect("part");
    let part = with(&part, "q = \"c * V(p, n)\"\n", "");
    std::fs::create_dir_all(s.path("lib/parts")).expect("folder");
    s.write(
        "lib/library.toml",
        &std::fs::read_to_string(format!("{lib}/library.toml")).expect("manifest"),
    );
    let file = s.write("lib/parts/generic_test_charge_linear.toml", &part);
    let net = s.write(
        "t.cir",
        "t\nV1 a 0 sin(0 1 1k)\nX1 a 0 generic_test_charge_linear\n.tran 1u 1m\n.end\n",
    );
    let dir = s.path("lib");
    let r = cli(&["run", "--library", &dir.to_string_lossy(), &net]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    let err = r.err.replace('\\', "/");
    assert!(
        err.contains(
            "generic_test_charge_linear.toml:35:1: error[E0501]: charge element Q1: missing q\n"
        ),
        "{err}"
    );
    assert_eq!(std::fs::read_to_string(&file).expect("part"), part);
}

/// LoHuWiKa#355: the charge equals the capacitor with the other integration method and in the
/// periodic solution too; a wrong capacitance is found there as well.
#[test]
fn bdf2_and_shooting_take_the_charge() {
    let trapezoidal = netlist("lin.cir");
    let gear = with(&trapezoidal, ".tran ", ".options method=gear\n.tran ");
    let v = |t: &Table| t.col("v(b)").to_vec();
    assert_ne!(v(&table(&gear, &[])), v(&table(&trapezoidal, &[])));
    let shoot: &[&str] = &["--shoot", "1m"];
    for (text, more) in [(&gear, &[][..]), (&trapezoidal, shoot), (&gear, shoot)] {
        let result = |text: &str| {
            let r = run(text, more);
            assert_eq!(r.code, 0, "{}", r.err);
            let rows: Vec<&str> = r.out.lines().filter(|l| !l.starts_with('#')).collect();
            Table::parse(&(rows.join("\n") + "\n"))
        };
        let t = result(text);
        assert!(t.col("time").len() > 1000);
        assert_eq!(misses(&t, &LINEAR_PAIRS), Vec::<String>::new());
        let t = result(&with(text, "C1 a2 0 1n", "C1 a2 0 1.001n"));
        let m = misses(&t, &LINEAR_PAIRS);
        assert!(m.len() > t.col("time").len() / 2, "{}", m.len());
    }
}
