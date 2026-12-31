// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Formulas in the loops of the compiled solver (LoHuWiKa#192): the same CSV as with every
//! formula in the interpreter (`LOHUWIKA_FORMULAS=interpreter`, the state before), and the
//! reason of a formula left to the interpreter in `--timing`.

use crate::support;

use serde_json::Value;
use std::process::Command;
use support::Scratch;

const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/formulas");

/// CSV, exit code, the `--timing` line and the other lines of standard error of
/// `lohuwika run --timing <netlist>`, with every formula in the interpreter if `interpreter`.
fn run(netlist: &str, interpreter: bool) -> (String, i32, Value, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_lohuwika"));
    c.args(["run", "--timing", netlist]);
    if interpreter {
        c.env("LOHUWIKA_FORMULAS", "interpreter");
    } else {
        c.env_remove("LOHUWIKA_FORMULAS");
    }
    let out = c.output().expect("run lohuwika");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    let (rest, line) = err
        .trim_end()
        .rsplit_once('\n')
        .unwrap_or(("", err.trim_end()));
    let timing = serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {err}"));
    (
        String::from_utf8_lossy(&out.stdout).into_owned(),
        out.status.code().unwrap_or(-1),
        timing,
        rest.to_owned(),
    )
}

/// C1: `filt_l3` (opamps with `tanh`, chirp with `sin`) and `timer_l1` (`tanh`
/// comparators) give the same CSV bytes, so the same SHA-256, with the formulas in the loops
/// and in the interpreter.
#[test]
fn suite_circuits_give_the_csv_of_the_interpreter() {
    for name in ["filt_l3.cir", "timer_l1.cir"] {
        let netlist = format!("{DATA}/{name}");
        let (loops, code, timing, _) = run(&netlist, false);
        let (interpreted, code_i, timing_i, _) = run(&netlist, true);
        assert_eq!((code, code_i), (0, 0), "{name}");
        assert_eq!(timing["solver"], "machine code", "{name}: {timing}");
        assert_eq!(timing["fallback"], Value::Null, "{name}: {timing}");
        assert_eq!(timing["interpreted"], Value::Null, "{name}: {timing}");
        assert_eq!(
            timing_i["interpreted"], "LOHUWIKA_FORMULAS=interpreter",
            "{name}: {timing_i}"
        );
        assert!(loops.lines().count() > 1000, "{name}");
        assert!(loops == interpreted, "{name}: the CSV differs");
    }
}

/// C2: division by zero, `ln(0)`, `sqrt(-1)`: the same CSV, or the same error, as the
/// interpreter.
#[test]
fn edge_values_give_what_the_interpreter_gives() {
    let mut s = Scratch::new();
    // Name, formula, the run stops with the interpreter's error.
    let cases = [
        ("div", "V=1/(v(a)-v(a))", true),
        ("ln", "V=ln(max(v(a)-0.5, 0))", true),
        ("sqrt", "V=sqrt(v(a)-0.5)", true),
        ("nan_if", "V=sqrt(v(a)-0.5) > 0.1 ? 1 : 2", false),
        ("pole", "V=1/(v(a)-0.5)", false),
        ("abs_min", "V=min(abs(v(a)-0.5), 0.2)/(v(a)-0.5)", false),
    ];
    for (name, expr, fails) in cases {
        let netlist = s.write(
            &format!("{name}.cir"),
            &format!(
                "* {name}\nV1 a 0 PWL(0 0 1m 1)\nB1 o 0 {expr}\nR1 o 0 1k\n.tran 10u 1m\n.end\n"
            ),
        );
        let (loops, code, timing, err) = run(&netlist, false);
        let (interpreted, code_i, timing_i, err_i) = run(&netlist, true);
        assert_eq!((code, &err), (code_i, &err_i), "{name}");
        assert!(loops == interpreted, "{name}: the CSV differs");
        assert_eq!(timing["accepted"], timing_i["accepted"], "{name}");
        assert_eq!(code != 0, fails, "{name}: {err}");
        if fails {
            assert!(
                err.ends_with("error: simulation failed: MNA has NaN or infinite coefficients (t=0 s, dt=4.77e-12 s)"),
                "{name}: {err}"
            );
        }
    }
}

/// C5: a formula with more controls than exact derivatives allow stays in the interpreter;
/// `--timing` names the reason, the run stays compiled, the CSV is the interpreter's.
#[test]
fn a_formula_outside_the_loops_is_named_in_timing() {
    let mut s = Scratch::new();
    let nodes: Vec<String> = (1..=9).map(|k| format!("n{k}")).collect();
    let mut text = String::from("* nine controls\nV1 n1 0 SIN(0 1 1k)\n");
    for w in nodes.windows(2) {
        text.push_str(&format!("R{} {} {} 1k\n", w[0], w[0], w[1]));
    }
    text.push_str("R9 n9 0 1k\n");
    let sum: Vec<String> = nodes.iter().map(|n| format!("v({n})")).collect();
    text.push_str(&format!(
        "B1 o 0 V=tanh({})\nR10 o 0 1k\n.tran 10u 2m\n.end\n",
        sum.join("+")
    ));
    let netlist = s.write("nine.cir", &text);
    let (loops, code, timing, _) = run(&netlist, false);
    assert_eq!(code, 0, "{timing}");
    assert_eq!(timing["interpreted"], "formula with more than 8 controls");
    assert_eq!(timing["fallback"], Value::Null, "{timing}");
    assert_eq!(timing["solver"], "machine code", "{timing}");
    let (interpreted, _, _, _) = run(&netlist, true);
    assert!(loops == interpreted, "the CSV differs");
}
