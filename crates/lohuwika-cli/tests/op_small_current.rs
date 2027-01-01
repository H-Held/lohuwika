// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#181: small currents into a node without a DC path, and nodes that look similar
//! but have a real operating point.

use crate::support;

use support::{cli, Scratch, Table, NO_OP_WARNING, SOLVERS};

/// First and last `v(x)`, and standard error.
fn run(elements: &str, options: &str) -> (f64, f64, String) {
    let mut s = Scratch::new();
    let net = s.write(
        "op_s.cir",
        &format!("s\n{elements}{options}.tran 1u 1m\n.end\n"),
    );
    let r = cli(&["run", &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    let t = Table::parse(&r.out);
    let c = t.col("v(x)");
    (c[0], *c.last().expect("rows"), r.err)
}

#[test]
fn small_currents_into_capacitors_start_from_zero() {
    // Alone, below a supply, through a resistor, through a source, as B and as G element.
    let cases = [
        ("I1 0 x 0.5n\nC1 x 0 10p\n", 0.05),
        ("V1 s 0 1000\nR1 s 0 1k\nI1 0 x 0.5n\nC1 x 0 10p\n", 0.05),
        ("V1 s 0 12\nR1 s 0 1k\nI1 0 x 5p\nC1 x 0 1p\n", 0.005),
        ("I1 0 y 0.5n\nR1 y x 1k\nC1 x 0 10p\n", 0.05),
        ("I1 0 y 0.5n\nVm y x 0\nC1 x 0 10p\n", 0.05),
        ("V1 s 0 1\nB1 0 x i={ 0.5n*v(s) }\nC1 x 0 10p\n", 0.05),
        ("V1 s 0 1\nG1 0 x s 0 0.5n\nC1 x 0 10p\n", 0.05),
        ("I1 x 0 0.5n\nC1 x 0 10p\n", -0.05),
    ];
    for options in SOLVERS {
        for (net, want) in cases {
            let (first, last, err) = run(net, options);
            assert_eq!(err, NO_OP_WARNING, "{net}");
            assert_eq!(first, 0.0, "{net}");
            assert!((last / want - 1.0).abs() < 0.01, "{net}: {last}");
        }
    }
}

/// Negative: real operating points stay, without a warning.
#[test]
fn leakage_nodes_and_high_resistances_keep_their_operating_point() {
    let model = ".model dm d(is=1e-14)\n";
    let cases = [
        // Node between two blocking diodes at 325 V.
        (
            format!("V1 s 0 325\nD1 x s dm\nD2 0 x dm\nC1 x 0 10p\n{model}"),
            80.0,
            170.0,
        ),
        // Off MOSFET with a load, current source elsewhere in the circuit.
        (
            "V1 s 0 24\nR1 s x 1k\nM1 x 0 0 0 nm\n.model nm nmos(vto=2 kp=1)\nI1 s 0 1\n"
                .to_owned(),
            23.99,
            24.01,
        ),
        // 0.5 nA through 1 GOhm, and 1 uA through 10 MOhm to 10 V.
        (
            "I1 0 x 0.5n\nR1 x 0 1g\nC1 x 0 1p\n".to_owned(),
            0.498,
            0.502,
        ),
        (
            "I1 0 x 1u\nR1 x 0 10meg\nC1 x 0 1p\n".to_owned(),
            9.99,
            10.01,
        ),
    ];
    for options in SOLVERS {
        for (net, low, high) in &cases {
            let (first, _, err) = run(net, options);
            assert_eq!(err, "", "{net}");
            assert!(first >= *low && first <= *high, "{net}: {first}");
        }
        let step = "V1 in 0 pulse(0 10 0.1m 1u 1u 1 2)\nC1 in x 1n\nC2 x 0 1n\n";
        let (first, last, err) = run(step, options);
        assert_eq!(err, "");
        assert_eq!(first, 0.0);
        assert!((last - 5.0).abs() < 0.01, "{last}");
    }
}

#[test]
fn op_of_a_small_current_into_a_capacitor_is_an_error() {
    let mut s = Scratch::new();
    let net = s.write("op_s1.cir", "s\nI1 0 x 0.5n\nC1 x 0 10p\n.op\n.end\n");
    let r = cli(&["run", &net]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(
        r.err.ends_with("op_s1.cir: error: simulation failed: operating point: a current flows into a node without a DC path\n"),
        "{}",
        r.err
    );
}
