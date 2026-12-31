// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#222: diode breakdown knee `nbv`. Default `n` as in ngspice, ngspice 47 reference
//! around `bv` (`data/diode_nbv/knee.ngspice.txt`, `gen_ngspice.sh`), library parts, E0545.

use crate::support;

use std::path::Path;

use support::{broken_links, cli, repo_doc, Run, Scratch, Table};

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/diode_nbv");

/// The meters of the diodes in `knee.cir`, in the column order of the reference.
const METERS: [&str; 2] = ["i(vm1)", "i(vm2)"];

/// ngspice reference: swept voltage, one current per meter, and the relative limit.
struct Reference {
    rows: Vec<Vec<f64>>,
    rel_limit: f64,
}

impl Reference {
    fn read() -> Self {
        let text = std::fs::read_to_string(format!("{DIR}/knee.ngspice.txt")).expect("reference");
        let rel_limit = text
            .lines()
            .find_map(|l| l.strip_prefix("# rel_limit "))
            .and_then(|l| l.split_whitespace().next())
            .expect("rel_limit line")
            .parse()
            .expect("rel_limit number");
        let rows = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim_start().starts_with("v-sweep"))
            .map(|l| {
                l.split_whitespace()
                    .map(|v| v.parse().expect("number"))
                    .collect()
            })
            .collect();
        Self { rows, rel_limit }
    }

    /// Points where `t` misses the reference by more than the limit:
    /// `<meter> at <v>: want <x>, got <y>`.
    fn misses(&self, t: &Table) -> Vec<String> {
        let swept = t.col("v1");
        assert_eq!(swept.len(), self.rows.len(), "number of points");
        let mut out = Vec::new();
        for (k, row) in self.rows.iter().enumerate() {
            assert_eq!(swept[k], row[0], "swept value of point {k}");
            for (m, meter) in METERS.iter().enumerate() {
                let (want, got) = (row[m + 1], t.col(meter)[k]);
                if got.is_nan() || (got - want).abs() > self.rel_limit * want.abs() {
                    out.push(format!("{meter} at {}: want {want:e}, got {got:e}", row[0]));
                }
            }
        }
        out
    }
}

/// `run` of `text` with the options `more`; the file is `t.cir` in the messages.
fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let mut args = vec!["run", f.as_str()];
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir").replace('\\', "/");
    r
}

/// Table of a run without any message.
fn table(text: &str, more: &[&str]) -> (Table, String) {
    let r = run(text, more);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{text}");
    (Table::parse(&r.out), r.out)
}

fn knee() -> String {
    std::fs::read_to_string(format!("{DIR}/knee.cir")).expect("netlist")
}

/// `text` with the `.model` line of `name` replaced by `line`.
fn with_model(text: &str, name: &str, line: &str) -> String {
    let start = format!(".model {name} ");
    let new: String = text
        .lines()
        .map(|l| if l.starts_with(&start) { line } else { l })
        .fold(String::new(), |all, l| all + l + "\n");
    assert_ne!(new, text, "no model {name}");
    new
}

const DZ_NBV1: &str = ".model dz d(is=1e-14 n=2 bv=5 nbv=1)";
const DZ_NBV2: &str = ".model dz d(is=1e-14 n=2 bv=5 nbv=2)";

#[test]
fn c1_knee_equals_ngspice() {
    let reference = Reference::read();
    assert_eq!(reference.rows.len(), 21);
    let (t, _) = table(&knee(), &[]);
    assert_eq!(reference.misses(&t), Vec::<String>::new());
}

#[test]
fn c2_curve_with_nbv_1_is_rejected() {
    // Same model as `dz` (n = 2, no nbv), computed with nbv = 1. Every point of `dz` misses,
    // except -bv: there the knee is set so that both carry ibv.
    let reference = Reference::read();
    let (t, _) = table(&with_model(&knee(), "dz", DZ_NBV1), &[]);
    let misses = reference.misses(&t);
    assert_eq!(misses.len(), 20, "{misses:?}");
    assert!(
        !misses.iter().any(|m| m.starts_with("i(vm1) at -5:")),
        "{misses:?}"
    );
    assert!(
        misses.iter().all(|m| m.starts_with("i(vm1) at ")),
        "{misses:?}"
    );
}

#[test]
fn c8_default_is_n() {
    let (_, without) = table(&knee(), &[]);
    let (_, two) = table(&with_model(&knee(), "dz", DZ_NBV2), &[]);
    let (_, one) = table(&with_model(&knee(), "dz", DZ_NBV1), &[]);
    assert_eq!(without, two);
    assert_ne!(without, one);
}

#[test]
fn c3_n_1_without_nbv_equals_nbv_1() {
    // R3: with n = 1 the default stays 1, so the result keeps its bytes.
    let net = with_model(&knee(), "dz", ".model dz d(is=1e-14 bv=5)");
    let (_, without) = table(&net, &[]);
    let one = with_model(&net, "dz", ".model dz d(is=1e-14 bv=5 nbv=1)");
    assert_eq!(without, table(&one, &[]).1);
    let two = with_model(&net, "dz", ".model dz d(is=1e-14 bv=5 nbv=2)");
    assert_ne!(without, table(&two, &[]).1);
}

#[test]
fn c5_nbv_not_above_zero_is_e0545() {
    for nbv in ["0", "-1"] {
        let line = format!(".model dn d(is=1e-12 n=1.2 bv=5 ibv=5m nbv={nbv})");
        let r = run(&with_model(&knee(), "dn", &line), &[]);
        assert_eq!(
            (r.code, r.out.as_str(), r.err.as_str()),
            (1, "", "t.cir:6: error E0545: diode dn: nbv must be > 0\n"),
            "nbv={nbv}"
        );
    }
    // Also without `bv`, where nbv has no effect: the value is still wrong.
    let r = run(
        "t\nV1 a 0 1\nD1 a 0 dx\n.model dx d(nbv=0)\n.op\n.end\n",
        &[],
    );
    assert_eq!(
        (r.code, r.err.as_str()),
        (1, "t.cir:3: error E0545: diode dx: nbv must be > 0\n")
    );
}

/// Part `generic_test_zener` (n = 2, bv = 5 V) next to the netlist model `dz` with `nbv`.
fn part_net(instance: &str, model: &str) -> String {
    format!(
        "t\nV1 a 0 0\nX1 a k1 generic_test_zener{instance}\nVm1 k1 0 0\nD2 a k2 dz\nVm2 k2 0 0\n\
         {model}\n.dc V1 -4.5 -5.5 -0.05\n.end\n"
    )
}

#[test]
fn c6_part_equals_netlist_model() {
    let lib = format!("{DIR}/lib");
    let more = ["--library", lib.as_str()];
    for (instance, model) in [
        ("", DZ_NBV2),
        (" nbv=1.5", ".model dz d(is=1e-14 n=2 bv=5 nbv=1.5)"),
    ] {
        let (t, _) = table(&part_net(instance, model), &more);
        assert_eq!(t.col("i(vm1)"), t.col("i(vm2)"), "{instance}");
        assert_eq!(t.col("i(vm1)").len(), 21);
    }
    // Negative: another nbv of the part gives another curve.
    let (t, _) = table(&part_net(" nbv=1", DZ_NBV2), &more);
    assert_ne!(t.col("i(vm1)"), t.col("i(vm2)"));
}

#[test]
fn c5_part_with_nbv_zero_is_e0545() {
    let lib = format!("{DIR}/lib");
    let r = run(&part_net(" nbv=0", DZ_NBV2), &["--library", &lib]);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert!(
        r.err
            .ends_with("generic_test_zener.toml:32:1: error[E0545]: diode x1: nbv must be > 0\n"),
        "{}",
        r.err
    );
}

/// The row of element `D` in SPEC 9.2.
fn spec_d_row(spec: &str) -> &str {
    spec.lines()
        .find(|l| l.starts_with("| `D` diode |"))
        .expect("D row")
}

#[test]
fn c6_docs_list_nbv_and_links_work() {
    let (spec, base) = repo_doc("library/SPEC.md");
    assert!(spec_d_row(&spec).contains("`nbv`"), "{}", spec_d_row(&spec));
    assert!(spec.contains("`nbv` defaults to `n`"));
    assert_eq!(broken_links(&spec, &base), Vec::<String>::new());
    let (readme, base) = repo_doc("crates/README.md");
    assert!(readme.contains("diode `is n bv ibv nbv cjo m vj fc tt rs`"));
    assert!(readme.contains("E0545 diode <model>: nbv must be > 0"));
    assert_eq!(broken_links(&readme, &base), Vec::<String>::new());
}

#[test]
fn c7_broken_link_in_a_copy_is_found() {
    let (spec, base) = repo_doc("library/SPEC.md");
    let mut s = Scratch::new();
    let copy = s.write(
        "SPEC.md",
        &format!("{spec}\nSee [nbv](docs/no-such-nbv.md).\n"),
    );
    let text = std::fs::read_to_string(&copy).expect("copy");
    // Checked against the folder of the real file, so all other links still resolve.
    assert_eq!(broken_links(&text, &base), vec!["docs/no-such-nbv.md"]);
    assert!(!Path::new(&base).join("docs/no-such-nbv.md").exists());
}

/// LoHuWiKa#355: `n` alone, without `bv`: twice the forward voltage at the same current, and no
/// breakdown whose knee `n` could move.
#[test]
fn n_without_bv_has_no_breakdown() {
    let current = |model: &str, source: &str| {
        let net = format!("t\n{source}\nD1 a 0 dx\n.model dx d({model})\n.op\n.end\n");
        let r = run(&net, &[]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let value = |name: &str| {
            let line = r.out.lines().find_map(|l| l.strip_prefix(name));
            let line = line.unwrap_or_else(|| panic!("{}", r.out));
            line.split(',').nth(1).expect("value").parse::<f64>()
        };
        value(if source.starts_with('I') {
            "v(a)"
        } else {
            "i(v1)"
        })
        .expect("number")
    };
    // v = n Vt ln(1 + i / is).
    let one = current("is=1e-14", "I1 0 a 1m");
    let two = current("is=1e-14 n=2", "I1 0 a 1m");
    assert!((two - 2.0 * one).abs() < 1e-6, "{two} {one}");
    // At -100 V only leakage; with `bv` it breaks down there.
    let leak = current("is=1e-14 n=2", "V1 0 a 100\nR1 a 0 1g");
    assert!(leak.abs() < 1e-6, "{leak}");
    let broken = current("is=1e-14 n=2 bv=5", "V1 0 b 10\nR1 b a 1k");
    assert!((broken.abs() - 5e-3).abs() < 5e-4, "{broken}");
}
