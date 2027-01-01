// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#180: a DC voltage across an inductor without resistance has no operating point.

use crate::support;

use support::{cli, Scratch, Table, NO_OP_WARNING, SOLVERS};

/// First and last value of `column`, and standard error.
fn run(elements: &str, options: &str, column: &str) -> (f64, f64, String) {
    let mut s = Scratch::new();
    let net = s.write(
        "op_l.cir",
        &format!("l\n{elements}{options}.tran 1u 1m\n.end\n"),
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    let c = t.col(column);
    (c[0], *c.last().expect("rows"), r.err)
}

#[test]
fn current_of_an_ideal_inductor_starts_from_zero() {
    for options in SOLVERS {
        let (first, last, err) = run("V1 in 0 1\nL1 in x 1m\nVm x 0 0\n", options, "i(vm)");
        assert_eq!(err, NO_OP_WARNING);
        assert_eq!(first, 0.0);
        assert!((last - 1.0).abs() < 0.01, "{last}");
    }
}

/// Negative: a resistance, however small, gives an operating point; so does a source at 0 V.
#[test]
fn real_operating_points_stay() {
    for options in SOLVERS {
        let (first, last, err) = run("V1 in 0 1\nL1 in x 1m\nR1 x 0 1u\n", options, "i(v1)");
        assert_eq!(err, "");
        assert!((first / -1e6 - 1.0).abs() < 0.01, "{first}");
        assert!((last / -1e6 - 1.0).abs() < 0.01, "{last}");
        let zero = "V1 in 0 0\nL1 in x 1m\nVm x 0 0\n";
        assert_eq!(run(zero, options, "i(vm)"), (0.0, 0.0, String::new()));
        // Output filter of a converter: 12 V, 50 mOhm, 22 uH, 6 Ohm.
        let filter = "V1 in 0 12\nR1 in a 50m\nL1 a out 22u\nC1 out 0 100u\nR2 out 0 6\n";
        let (first, _, err) = run(filter, options, "v(out)");
        assert_eq!(err, "");
        assert!((first - 11.9008).abs() < 1e-3, "{first}");
    }
}

#[test]
fn op_of_an_ideal_inductor_at_a_source_is_an_error() {
    let mut s = Scratch::new();
    let net = s.write("op_l1.cir", "l\nV1 x 0 1\nL1 x 0 1m\n.op\n.end\n");
    let r = cli(&["run", &net]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(
        r.err.ends_with("op_l1.cir: error: simulation failed: operating point: a DC voltage across an inductor without resistance\n"),
        "{}",
        r.err
    );
}
