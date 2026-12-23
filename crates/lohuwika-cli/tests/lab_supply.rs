// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Part `generic_power_supply_lab` (LoHuWiKa#235): `src235_cNN` is check CNN of the ticket.
//! Reference values: `data/lab_supply/reference.py`.

#[path = "support/part_file.rs"]
mod part_file;
mod support;

use part_file::{close, finite, reference, refused, run, table, value, PartFile};
use support::{cli, Table, ROOT};

const FILE: &str = "sources/generic_power_supply_lab.toml";
/// Largest error of the output voltage and of the current of a load, relative.
const EXACT: f64 = 1e-3;

/// The supply with a load of `ohms`.
fn loaded(settings: &str, ohms: f64, lines: &str) -> String {
    format!("X1 out 0 generic_power_supply_lab {settings}\nR1 out 0 {ohms}\n{lines}")
}

/// The supply with a voltage source of `volts` at its output.
fn forced(settings: &str, volts: f64) -> String {
    format!("X1 out 0 generic_power_supply_lab {settings}\nV1 out 0 {volts}\n.tran 1m 100m")
}

fn all(t: &Table, column: &str, ok: impl Fn(f64) -> bool) {
    let bad = t.col(column).iter().find(|v| !ok(**v));
    assert!(bad.is_none(), "{column} = {bad:?}");
}

/// Operating point with the load `ohms` against the reference.
fn point(ohms: f64) -> Table {
    let t = table(&loaded("", ohms, ".tran 1m 20m"));
    let want = reference("lab_supply");
    let at = |key: &str| value(&want, &format!("/loads/{ohms}/{key}"));
    for &v in t.col("s(x1.v_out)") {
        close(v, at("v_out"), EXACT);
    }
    for &i in t.col("s(x1.i_out)") {
        close(i, at("i_out"), EXACT);
    }
    all(&t, "s(x1.mode)", |m| m == at("mode"));
    t
}

#[test]
fn src235_c01_the_library_is_valid() {
    let text = std::fs::read_to_string(format!("{ROOT}/library/parts/{FILE}")).expect("part");
    assert!(text.contains("\nid = \"generic_power_supply_lab\"\n"));
    assert!(text.contains("\nquality = \"draft\"\n"));
    let id = "generic_power_supply_lab";
    let r = cli(&["library-test", &format!("{ROOT}/library"), "--part", id]);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{}", r.out);
    let last = "library-test: 4 passed, 0 failed, 0 parts skipped, 0 parts without test";
    assert_eq!(r.out.lines().last(), Some(last));
}

#[test]
fn src235_c03_every_limit_of_every_parameter_and_drive() {
    let part = PartFile::read(FILE);
    let runs = part.at_every_limit(|set, stim| loaded(set, 10.0, &format!("{stim}\n.tran 1m 1")));
    assert_eq!(runs, 2 * (5 + 3));
}

#[test]
fn src235_c04_constant_voltage() {
    let t = point(100.0);
    close(t.at("s(x1.v_out)", 0.02), 12.0 * 100.0 / 100.005, 1e-3);
    all(&t, "s(x1.mode)", |m| m == 1.0);
}

#[test]
fn src235_c05_constant_current() {
    let t = point(5.0);
    close(t.at("s(x1.i_out)", 0.02), 1.0, 0.02);
    for (v, i) in t.col("s(x1.v_out)").iter().zip(t.col("s(x1.i_out)")) {
        close(*v, i * 5.0, 1e-6);
    }
    all(&t, "s(x1.mode)", |m| m == 2.0);
}

#[test]
fn src235_c06_the_current_never_exceeds_the_limit() {
    for ohms in [20.0, 14.0, 12.0, 10.0, 5.0] {
        all(&point(ohms), "s(x1.i_out)", |i| i <= 1.02);
    }
}

#[test]
fn src235_c07_slew_rate() {
    let stim = ".stim X1 v_set steps 0:0 1m:10\n.tran 10u 4m 0 10u";
    let t = table(&loaded("", 100.0, stim));
    let (time, v) = (t.col("time"), t.col("s(x1.v_set_eff)"));
    let first = v.iter().position(|v| *v > 1e-9).expect("ramp");
    // The last row at 0 V is the start of the ramp.
    assert!(
        (time[first - 1] - 1e-3).abs() <= 1e-9,
        "{}",
        time[first - 1]
    );
    // Between 10 % and 90 % of the way, scaled to the whole way.
    let output = t.col("s(x1.v_out)");
    let cross = |level: f64| {
        let k = output.iter().position(|v| *v >= level).expect("level");
        let part = (level - output[k - 1]) / (output[k] - output[k - 1]);
        time[k - 1] + part * (time[k] - time[k - 1])
    };
    let slew = value(&reference("lab_supply"), "/slew_time_0_to_10_v");
    close((cross(9.0) - cross(1.0)) / 0.8, slew, 0.05);
    close(cross(9.99) - 1e-3, slew, 0.05);
    close(t.at("s(x1.v_out)", 4e-3), 10.0 * 100.0 / 100.005, 1e-3);
}

#[test]
fn src235_c08_output_off() {
    let t = table(&loaded(
        "",
        100.0,
        ".stim X1 enable constant 0\n.tran 1m 100m",
    ));
    all(&t, "s(x1.i_out)", |i| i.abs() < 1e-9);
    all(&t, "s(x1.mode)", |m| m == 0.0);
}

/// Off and on again during a run: the load discharges the capacitor, then a ramp from 0 V.
#[test]
fn off_and_on_during_a_run() {
    let stim = ".stim X1 enable steps 0:1 5m:0 20m:1\n.tran 0.1m 25m 0 0.1m";
    let t = table(&loaded("", 100.0, stim));
    assert_eq!(t.at("s(x1.mode)", 4e-3), 1.0);
    assert_eq!(t.at("s(x1.mode)", 15e-3), 0.0);
    // 10 ms are 10 time constants of 10 uF and 100 Ohm.
    assert!(t.at("s(x1.v_out)", 15e-3) < 12.0 * 1e-4);
    // 0.6 ms after the start: 6 V at 10 V/ms.
    close(t.at("s(x1.v_out)", 20.6e-3), 6.0, 0.02);
    close(t.at("s(x1.v_out)", 25e-3), 12.0, 1e-3);
}

#[test]
fn src235_c09_no_current_into_the_supply() {
    let t = table(&forced("", 20.0));
    all(&t, "s(x1.i_out)", |i| (-1e-6..=0.0).contains(&i));
}

#[test]
fn src235_c10_sink_current() {
    let t = table(&forced("sink_current=0.5", 20.0));
    all(&t, "s(x1.i_out)", |i| (-0.5..=-0.49).contains(&i));
}

#[test]
fn src235_c11_negative_set_voltage() {
    let r = run(&loaded(
        "",
        100.0,
        ".stim X1 v_set constant -3\n.tran 1m 10m",
    ));
    let t = Table::parse(&r.out);
    let rows = t.col("time").len();
    let want = format!("warning: W0260 drive 'v_set' of 'X1' clamped to [0, 60] {rows} times\n");
    assert_eq!((r.code, r.err.as_str()), (0, want.as_str()));
    all(&t, "s(x1.v_set)", |v| v == 0.0);
    all(&t, "s(x1.v_out)", |v| v.abs() < 1e-9);
}

#[test]
fn src235_c47_output_resistance_zero() {
    let text = "error[E0202]: parameter 'r_out' = 0 outside [0.001, 10]";
    refused(&loaded("r_out=0", 100.0, ".tran 1m 1"), 2, text);
}

#[test]
fn src235_c50_signals() {
    for ohms in [100.0, 5.0] {
        let t = point(ohms);
        finite(&t);
        for name in [
            "mode",
            "v_out",
            "i_out",
            "p_out",
            "v_set_eff",
            "i_limit_eff",
        ] {
            assert!(t.names.contains(&format!("s(x1.{name})")), "{name}");
        }
        let (v, i) = (t.col("s(x1.v_out)"), t.col("s(x1.i_out)"));
        for (p, (v, i)) in t.col("s(x1.p_out)").iter().zip(v.iter().zip(i)) {
            close(*p, v * i, 1e-3);
            assert!(*p > 0.0);
        }
        all(&t, "s(x1.v_set_eff)", |v| v == 12.0);
        all(&t, "s(x1.i_limit_eff)", |i| i == 1.0);
    }
}

#[test]
fn src235_c51_values_of_mode() {
    let off = loaded("", 100.0, ".stim X1 enable constant 0\n.tran 1m 100m");
    let step = loaded("", 100.0, ".stim X1 v_set steps 0:0 1m:10\n.tran 10u 4m");
    let load = |ohms| loaded("", ohms, ".tran 1m 20m");
    let sink = forced("sink_current=0.5", 20.0);
    for body in [
        off,
        step,
        load(100.0),
        load(12.0),
        load(5.0),
        forced("", 20.0),
        sink,
    ] {
        all(&table(&body), "s(x1.mode)", |m| {
            [0.0, 1.0, 2.0].contains(&m)
        });
    }
}
