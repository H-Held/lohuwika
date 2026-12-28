// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#325: a net between blocked diodes with a small `rs` was up to 7.5 % off without a message,
//! and fixed steps stopped there. The last bit of `1 / rs` in the matrix hid the leakage.
//! Reference: the one current of the string, from the diode law by bisection. No engine value.

mod support;

use support::{cli, Scratch, Table, SOLVERS};

const RS: [&str; 9] = ["0", "1u", "1m", "10m", "50m", "0.1", "1", "10", "100"];
const MODES: [&[&str]; 3] = [&[], &["--fixed-step"], &["--max-step", "20u"]];
const IS: f64 = 1e-12;
const GMIN: f64 = 1e-12;
const VT: f64 = 0.02585;
const LOAD: f64 = 1e9;

fn ohms(text: &str) -> f64 {
    lohuwika_spice::expr::parse_spice_number(text).expect("number")
}

/// `count` diodes in series from `n0`, the last net with 1 GOhm to ground.
fn string(count: usize, model: &str, options: &str) -> String {
    let mut text = String::from("* string\nV1 n0 0 sin(0 325 50)\n");
    for k in 1..=count {
        text += &format!("D{k} n{} n{k} dd\n", k - 1);
    }
    text + &format!("R9 n{count} 0 1G\n.model dd d(is=1e-12 {model})\n{options}.tran 100u 20m\n")
}

fn run(text: &str, args: &[&str]) -> Table {
    let mut s = Scratch::new();
    let path = s.write("net.cir", text);
    let r = cli(&[&["run", &path], args].concat());
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{text}{args:?}");
    Table::parse(&r.out)
}

/// Middle of the interval that `above` narrows down to nothing.
fn bisect(mut low: f64, mut high: f64, above: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..80 {
        let middle = 0.5 * (low + high);
        if above(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    0.5 * (low + high)
}

/// Voltage of the net behind the first of `count` diodes at the source voltage `volts`. All of
/// them carry the same current, so they have the same voltage: the only unknown.
fn first_net(volts: f64, count: usize, rs: f64) -> f64 {
    let amps = |v: f64| IS * (lohuwika_math::exp(v / VT) - 1.0) + GMIN * v;
    let sum = |v: f64| count as f64 * (v + rs * amps(v)) + LOAD * amps(v);
    let v = bisect(-400.0, 1.0, |v| sum(v) > volts);
    volts - v - rs * amps(v)
}

/// Largest deviation of the net behind the first diode, relative to its size (at least 1 V).
fn worst(t: &Table, count: usize, rs: f64) -> f64 {
    let rows = t.col("v(n0)").iter().zip(t.col("v(n1)"));
    rows.map(|(&source, &net)| {
        let want = first_net(source, count, rs);
        (net - want).abs() / want.abs().max(1.0)
    })
    .fold(0.0, f64::max)
}

fn lowest(t: &Table) -> f64 {
    t.col("v(n1)").iter().copied().fold(0.0, f64::min)
}

#[test]
fn c1_c2_every_series_resistance_gives_the_same_voltage() {
    for options in SOLVERS {
        for rs in RS {
            for mode in MODES {
                let t = run(&string(2, &format!("rs={rs}"), options), mode);
                assert!(t.col("time").len() > 100);
                let off = worst(&t, 2, ohms(rs));
                assert!(off < 1e-4, "rs={rs} {options}{mode:?}: {off}");
            }
        }
    }
}

/// The minimum of the ticket, by hand: 0.500251 of the peak.
#[test]
fn c1_minimum_of_the_ticket() {
    let want = first_net(-325.0, 2, 0.0);
    assert!((want + 162.581_709).abs() < 1e-6, "{want}");
    for rs in RS {
        let text = string(2, &format!("rs={rs}"), "");
        let low = lowest(&run(&text, &["--fixed-step"]));
        assert!((low - want).abs() < 1e-3, "rs={rs}: {low}");
    }
}

#[test]
fn a_longer_string_shares_the_voltage() {
    for rs in ["1m", "10m"] {
        for mode in MODES {
            let t = run(&string(5, &format!("rs={rs}"), ""), mode);
            let off = worst(&t, 5, ohms(rs));
            assert!(off < 1e-4, "rs={rs} {mode:?}: {off}");
        }
    }
}

/// Negative: the check of these tests finds the error of the ticket.
#[test]
fn a_lost_leakage_is_noticed() {
    let t = Table::parse("time,v(n0),v(n1)\n0,0,0\n0.015,-325,-163.4386\n");
    assert!(worst(&t, 2, 1e-2) > 5e-3);
    let t = Table::parse("time,v(n0),v(n1)\n0,0,0\n0.015,-325,-162.5817\n");
    assert!(worst(&t, 2, 1e-2) < 1e-6);
}

/// Edge case: a junction capacitance holds the net, the values agreed before and still do.
#[test]
fn with_a_junction_capacitance_the_values_agree() {
    let low = |rs: &str| lowest(&run(&string(2, &format!("cjo=10p rs={rs}"), ""), &[]));
    let want = low("0");
    for rs in RS {
        assert!((low(rs) - want).abs() < 1e-3 * want.abs(), "rs={rs}");
    }
}
