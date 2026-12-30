// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#358: `.options reduce=1` on the command line program.

use crate::support;

use support::{cli, Scratch, Table};

/// Two resistors in series, two capacitors in parallel.
const RC: &str = "* rc\nV1 in 0 PULSE(0 1 10u 1u 1u 100u 400u)\nR1 in m 400\nR2 m out 600\n\
                  C1 out 0 4n\nC2 out 0 6n\n.tran 1u 400u\n";
const MERGED: &str = "notice: reduce: 2 of 5 elements merged (series resistors: 1, parallel \
                      resistors: 0, parallel capacitors: 1)\n";
/// Only the capacitors.
const NODE_STAYS: &str = "notice: reduce: 1 of 5 elements merged (series resistors: 0, parallel \
                          resistors: 0, parallel capacitors: 1)\n";

fn run_ok(args: &[&str]) -> support::Run {
    let r = cli(args);
    assert_eq!(r.code, 0, "{args:?}: stderr {}", r.err);
    r
}

fn run_with(s: &mut Scratch, lines: &str) -> support::Run {
    let file = s.write("x.cir", &format!("{RC}{lines}.end\n"));
    run_ok(&["run", &file])
}

#[test]
fn all_columns_stay_and_the_notice_tells_what_was_merged() {
    let mut s = Scratch::new();
    let plain = run_with(&mut s, "");
    let small = run_with(&mut s, ".options reduce=1\n");
    assert_eq!(small.err, MERGED);
    let (a, b) = (Table::parse(&plain.out), Table::parse(&small.out));
    let head = |r: &support::Run| r.out.lines().next().map(str::to_owned);
    assert_eq!(head(&plain), head(&small));
    for name in ["time", "v(in)", "v(m)", "v(out)", "i(v1)"] {
        let (x, y) = (a.col(name), b.col(name));
        assert_eq!(x.len(), y.len());
        // reltol and abstol of the run; no value is above 1.
        for (x, y) in x.iter().zip(y) {
            assert!((x - y).abs() <= 1e-4 + 1e-8, "{name}: {x} {y}");
        }
    }
}

#[test]
fn off_is_the_output_without_the_option() {
    let mut s = Scratch::new();
    let plain = run_with(&mut s, "");
    let off = run_with(&mut s, ".options reduce=0\n");
    assert_eq!((off.out, off.err), (plain.out, String::new()));
}

/// Negative: a signal the netlist names keeps the node, by its voltage or by the current of a
/// resistor at it.
#[test]
fn a_named_signal_keeps_the_node() {
    let mut s = Scratch::new();
    for lines in [
        ".save v(m) v(out)\n",
        ".meas tran x max v(m)\n",
        ".meas tran x max v(in,m)\n",
        ".meas tran x avg {v(in,m)*i(r2)}\n",
        ".meas tran x max i(r2)\n.check x max=1\n",
        ".fft v(m) n=64\n",
    ] {
        let r = run_with(&mut s, &format!("{lines}.options reduce=1\n"));
        assert!(r.err.starts_with(NODE_STAYS), "{lines}: {}", r.err);
    }
    // Other signals do not.
    let r = run_with(&mut s, ".meas tran x max v(out)\n.options reduce=1\n");
    assert!(r.err.starts_with(MERGED), "{}", r.err);
}

/// Negative: `.probe` of a pin whose current is that of the merged elements.
#[test]
fn a_probed_pin_keeps_its_elements() {
    let mut s = Scratch::new();
    let text = "* pin\n.subckt two a b\nR1 a m 1k\nR2 m b 1k\nC1 b 0 1n\n.ends\n\
                V1 in 0 PULSE(0 1 10u 1u 1u 100u 400u)\nX1 in out two\nC2 out 0 1n\n.tran 1u 400u\n\
                .options reduce=1\n";
    let free = s.write("free.cir", text);
    let r = run_ok(&["run", &free]);
    assert!(r.err.contains("series resistors: 1,"), "{}", r.err);
    assert!(r.err.contains("parallel capacitors: 1)"), "{}", r.err);
    let probed = s.write("probed.cir", &format!("{text}.probe i(x1.a) i(x1.b)\n"));
    let r = run_ok(&["run", &probed]);
    assert_eq!(r.err, "notice: reduce: no element merged\n");
}

/// `v(out)` of every row is that of the divider with the values of its run. Limit: the operating
/// point has 1e-12 S to ground at each of 3 nodes behind at most 4 kOhm, and 10 digits are written.
fn divider(table: &Table, r1: &str, r2: f64, r3: f64) {
    for (v, r1) in table.col("v(out)").iter().zip(table.col(r1)) {
        let want = r3 / (r1 + r2 + r3);
        assert!((v - want).abs() <= 3.0 * 4e3 * 1e-12, "{r1}: {v} {want}");
    }
}

/// The values of each step are merged, not those of the first one.
#[test]
fn every_step_merges_its_own_values() {
    let mut s = Scratch::new();
    let text = "* step\n.param r=1k\nV1 in 0 1\nR1 in m {r}\nR2 m out 1k\nR3 out 0 1k\n\
                .step param r list 1k 2k 3k\n.tran 1u 10u\n.options reduce=1\n.end\n";
    let file = s.write("x.cir", text);
    let r = run_ok(&["run", &file]);
    let merged = r.err.matches("reduce: 2 of 4 elements merged").count();
    assert_eq!(merged, 3, "{}", r.err);
    let table = Table::parse(&r.out);
    assert!(table.col("r").contains(&3e3));
    divider(&table, "r", 1e3, 1e3);
}

#[test]
fn another_value_is_an_error() {
    let mut s = Scratch::new();
    let file = s.write("x.cir", &format!("{RC}.options reduce=2\n.end\n"));
    let r = cli(&["run", &file]);
    assert_eq!(r.code, 1);
    assert_eq!(r.out, "");
    assert_eq!(
        r.err,
        format!("{file}:8: error: .options reduce: expected 0 or 1\n")
    );
}

/// Negative: a limit of a library part reads the net at its pin `n`; only `c` is left out.
#[test]
fn a_limit_of_a_part_keeps_its_nets() {
    const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/limits/lib");
    let mut s = Scratch::new();
    let text = "* limit\nV1 a 0 1\nX1 a b generic_lim_power\nR1 b c 1k\nR2 c 0 1k\n.tran 10u 2m\n\
                .options reduce=1\n.end\n";
    let file = s.write("x.cir", text);
    let r = run_ok(&["run", &file, "--library", LIB]);
    assert!(r.err.contains("(series resistors: 1,"), "{}", r.err);
}

/// Every run of a Monte Carlo analysis merges the values it has drawn.
#[test]
fn tolerances_come_before_the_merge() {
    let mut s = Scratch::new();
    let text = "* mc\nV1 in 0 1\nR1 in m 1k\nR2 m out 1k\nR3 out 0 1k\n.tol R1 10\n.tol r 0\n\
                .meas tran x find v(out) at=5u\n.tran 1u 10u\n.options reduce=1\n.end\n";
    let file = s.write("x.cir", text);
    let r = run_ok(&["run", &file, "--mc", "5", "--seed", "1"]);
    let merged = r.err.matches("reduce: 1 of 4 elements merged").count();
    assert_eq!(merged, 5, "{}", r.err);
    let table = Table::parse(&r.out);
    let drawn = table.col("r1");
    assert!(drawn.first() != drawn.last(), "the runs differ");
    divider(&table, "r1", 1e3, 1e3);
}

/// Negative: `.options reduce=1` changes nothing but a transient.
#[test]
fn other_analyses_do_not_change() {
    let mut s = Scratch::new();
    let circuit = "* rc\nV1 in 0 DC 1 AC 1\nR1 in m 400\nR2 m out 600\nC1 out 0 4n\nC2 out 0 6n\n";
    for analysis in [
        ".op",
        ".dc V1 0 1 0.1",
        ".ac dec 5 1k 1meg",
        ".noise v(out) V1 dec 5 1k 1meg",
        ".pz in 0 out 0 vol pz",
    ] {
        let mut run = |line: &str| {
            let file = s.write("x.cir", &format!("{circuit}{analysis}\n{line}.end\n"));
            let r = run_ok(&["run", &file]);
            (r.out, r.err)
        };
        let plain = run("");
        assert_eq!(run(".options reduce=1\n"), plain, "{analysis}");
        assert!(plain.0.len() + plain.1.len() > 20, "{analysis}: {plain:?}");
    }
}
