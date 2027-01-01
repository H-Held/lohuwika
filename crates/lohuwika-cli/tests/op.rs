// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#061: `.op` and `--op-out` of `lohuwika run` (eval C1 to C3, C5 to C9). C4 and C10:
//! `lohuwika-core/tests/operating_point.rs`.

use crate::support;

use std::fs;

use support::{cli, Scratch, Table, NO_OP_WARNING};

const NOTICE: &str = "notice: op converged with";

/// Rows `name -> value` of an operating point CSV; checks header and units.
fn op_rows(text: &str) -> Vec<(String, f64)> {
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("name,value,unit"), "{text}");
    let rows: Vec<(String, f64)> = lines
        .map(|l| {
            let cells: Vec<&str> = l.split(',').collect();
            assert_eq!(cells.len(), 3, "{l}");
            let unit = if cells[0].starts_with("v(") { "V" } else { "A" };
            assert_eq!(cells[2], unit, "{l}");
            (cells[0].to_owned(), cells[1].parse().expect("number"))
        })
        .collect();
    let mut sorted = rows.clone();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(rows, sorted, "sorted by name");
    rows
}

fn value(rows: &[(String, f64)], name: &str) -> f64 {
    rows.iter()
        .find(|(n, _)| n == name)
        .unwrap_or_else(|| panic!("{name} missing"))
        .1
}

#[test]
fn c1_divider() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_div.cir",
        "div\nV1 in 0 10\nR1 in mid 1k\nR2 mid 0 1k\n.op\n.end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    let rows = op_rows(&r.out);
    assert_eq!(
        rows.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        ["i(v1)", "v(in)", "v(mid)"]
    );
    assert!((value(&rows, "v(mid)") - 5.0).abs() < 5e-4);
    assert!((value(&rows, "i(v1)") + 5e-3).abs() < 5e-7);
    assert!((value(&rows, "v(in)") - 10.0).abs() < 1e-9);
    // C9: no aid needed, no notice.
    assert!(!r.err.contains(NOTICE), "{}", r.err);
}

const DIODE: &str = "diode\nV1 vcc 0 5\nR1 vcc a 1k\nD1 a 0 dm\n.model dm d(is=1e-14)\n";

#[test]
fn c2_diode_matches_the_transient_start() {
    let mut s = Scratch::new();
    let op = s.write("op_diode.cir", &format!("{DIODE}.op\n.end\n"));
    let tran = s.write("op_diode_t.cir", &format!("{DIODE}.tran 1u 10u\n.end\n"));
    let r = cli(&["run", &op]);
    assert_eq!(r.code, 0, "{}", r.err);
    let va = value(&op_rows(&r.out), "v(a)");
    let t = cli(&["run", &tran]);
    assert_eq!(t.code, 0, "{}", t.err);
    let t0 = Table::parse(&t.out).col("v(a)")[0];
    assert!(
        (va - t0).abs() <= 0.01 * t0.abs(),
        "op {va}, transient {t0}"
    );
    // Same code: the printed values are equal.
    assert_eq!(va, t0);
    assert!(va > 0.6 && va < 0.75, "{va}");
}

const RC: &str = "rc\nV1 in 0 1\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 10u\n";

#[test]
fn c3_c8_op_out_writes_the_file_and_keeps_the_transient() {
    let mut s = Scratch::new();
    let plain = s.write("op_rc.cir", &format!("{RC}.end\n"));
    let with_op = s.write("op_rc_op.cir", &format!("{RC}.op\n.end\n"));
    let base = cli(&["run", &plain]);
    assert_eq!(base.code, 0, "{}", base.err);
    // C8: `.op` with `.tran` and without --op-out: only the transient CSV.
    let r = cli(&["run", &with_op]);
    assert_eq!((r.code, r.out.as_str()), (0, base.out.as_str()));
    assert!(r.err.is_empty(), "{}", r.err);
    // C3: --op-out writes the operating point, the transient CSV is unchanged.
    let file = s.path("op_rc_op.csv");
    let file_text = file.to_string_lossy().into_owned();
    let r = cli(&["run", &with_op, "--op-out", &file_text]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(r.out, base.out);
    let text = fs::read_to_string(&file).expect("op.csv");
    let _ = fs::remove_file(&file);
    let rows = op_rows(&text);
    assert_eq!(
        rows.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
        ["i(v1)", "v(in)", "v(out)"]
    );
    let t0 = Table::parse(&base.out);
    assert_eq!(value(&rows, "v(out)"), t0.col("v(out)")[0]);
}

#[test]
fn op_alone_with_output_file() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_out.cir",
        "div\nV1 in 0 10\nR1 in mid 1k\nR2 mid 0 1k\n.op\n.end\n",
    );
    let file = s.path("op_out.csv");
    let r = cli(&["run", &net, "-o", &file.to_string_lossy()]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.is_empty());
    let text = fs::read_to_string(&file).expect("csv");
    let _ = fs::remove_file(&file);
    assert_eq!(op_rows(&text).len(), 3);
}

#[test]
fn c5_aid_is_reported() {
    // i = atan(v - 5): a direct Newton solve from 0 V diverges; the capacitor lets the
    // pseudo-transient continuation walk to 5 V.
    let mut s = Scratch::new();
    let net = s.write(
        "op_aid.cir",
        "aid\nB1 x 0 i=atan(v(x)-5)\nR1 x 0 1meg\nC1 x 0 1u\n.op\n.end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        r.err,
        "notice: op converged with pseudo-transient continuation\n"
    );
    assert!((value(&op_rows(&r.out), "v(x)") - 5.0).abs() < 1e-4);
}

#[test]
fn c6_parallel_voltage_sources_keep_the_engine_error() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_par.cir",
        "par\nV1 a 0 5\nV2 a 0 3\nR1 a 0 1k\n.op\n.end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{net}: error: simulation failed: MNA singular or ill-conditioned matrix\n")
    );
    assert!(r.out.is_empty());
}

#[test]
fn c7_no_convergence_is_e1040() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_nc.cir",
        "nc\nB1 x 0 i=atan(v(x)-5)\nR1 x 0 1meg\n.op\n.end\n",
    );
    let report = s.path("op_nc.json");
    let r = cli(&["run", &net, "--report", "json", &report.to_string_lossy()]);
    assert_eq!(r.code, 1);
    // TC-095-1: `last residual` became `largest update` (Henry 2026-12-11: the
    // number is the scaled Newton update, not the KCL residual).
    let prefix = format!("{net}: error E1040: operating point did not converge (largest update ");
    assert!(r.err.starts_with(&prefix), "{}", r.err);
    assert!(r.err.ends_with(" at node x)\n"), "{}", r.err);
    assert!(r.out.is_empty());
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&report).expect("report")).expect("JSON");
    let _ = fs::remove_file(&report);
    assert_eq!(json["status"], "error");
    assert_eq!(json["errors"][0]["code"], "E1040");
}

#[test]
fn op_with_arguments_is_an_import_error() {
    let mut s = Scratch::new();
    let net = s.write("op_arg.cir", "arg\nV1 a 0 1\nR1 a 0 1k\n.op all\n.end\n");
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.contains("4: error: .op: unexpected argument 'all'"),
        "{}",
        r.err
    );
}

#[test]
fn op_with_meas_but_without_tran_needs_tran() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_meas.cir",
        "meas\nV1 a 0 1\nR1 a 0 1k\n.op\n.meas tran m max v(a)\n.end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("no .tran directive"), "{}", r.err);
}

#[test]
fn op_out_without_file_is_a_usage_error() {
    let r = cli(&["run", "x.cir", "--op-out"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error: option --op-out needs a file name\nRun 'lohuwika --help' for usage.\n"
    );
}

#[test]
fn op_out_without_op_in_the_netlist_still_writes() {
    let mut s = Scratch::new();
    let net = s.write("op_noop.cir", &format!("{RC}.end\n"));
    let file = s.path("op_noop.csv");
    let r = cli(&["run", &net, "--op-out", &file.to_string_lossy()]);
    assert_eq!(r.code, 0, "{}", r.err);
    let text = fs::read_to_string(&file).expect("op.csv");
    let _ = fs::remove_file(&file);
    assert_eq!(op_rows(&text).len(), 3);
}

#[test]
fn unwritable_op_out_is_an_error() {
    let mut s = Scratch::new();
    let net = s.write("op_bad.cir", &format!("{RC}.op\n.end\n"));
    let bad = s.path("missing-dir/op.csv");
    let bad_text = bad.to_string_lossy().into_owned();
    let r = cli(&["run", &net, "--op-out", &bad_text]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .ends_with(&format!("lohuwika: error: cannot write '{bad_text}'\n")),
        "{}",
        r.err
    );
}

/// LoHuWiKa#179: the helper conductance of 1e-12 S is no DC path.
#[test]
fn op_of_a_current_into_a_capacitor_is_an_error() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_no_path.cir",
        "no dc path\nI1 0 x 1u\nC1 x 0 10n\n.op\n.end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert_eq!(r.out, "");
    assert!(
        r.err.ends_with(
            "op_no_path.cir: error: simulation failed: operating point: a current flows into a node without a DC path\n"
        ),
        "{}",
        r.err
    );
}

/// LoHuWiKa#179: regulator with an ideal integrator, supply off at t = 0. Before, the
/// integrator started at 8e8 V and the output stayed at the supply of 24 V.
#[test]
fn integrator_regulator_starts_from_zero_and_regulates() {
    let mut s = Scratch::new();
    let net = s.write(
        "op_regulator.cir",
        "regulator\n\
         V1 in 0 pwl(0 0 0.1m 0 0.2m 24 10m 24)\n\
         Vr ref 0 1\n\
         Bi 0 ci i={ 2m*(v(ref) - v(fb)) }\n\
         C1 ci 0 1u\n\
         Bo o 0 v={ min(v(in), max(v(ci), 0)*10) }\n\
         R1 o out 0.1\n\
         C2 out 0 1u\n\
         R2 out fb 40k\n\
         R3 fb 0 10k\n\
         .tran 1u 10m\n\
         .end\n",
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(r.err, NO_OP_WARNING);
    let t = Table::parse(&r.out);
    assert_eq!(t.col("v(ci)")[0], 0.0);
    let out = *t.col("v(out)").last().expect("rows");
    assert!((out - 5.0).abs() < 0.05, "{out}");
}
