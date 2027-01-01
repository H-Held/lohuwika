// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#165: packed binary file, `--digits`, `--save` / `.save`, `--thin`, errors.

use crate::support;

use support::{cli, meas_value, Scratch, Table};

/// Pulse into an RC low pass.
const RC: &str =
    "* rc\nV1 in 0 PULSE(0 1 1u 1n 1n 5u 10u)\nR1 in out 1k\nC1 out 0 1n\n.tran 10n 40u\n";

fn netlist(s: &mut Scratch, name: &str, extra: &str) -> String {
    s.write(name, &format!("{RC}{extra}.end\n"))
}

/// A file the scratch directory removes at the end.
fn output(s: &mut Scratch, name: &str) -> String {
    s.write(name, "")
}

fn usage(args: &[&str], text: &str) {
    let r = cli(args);
    assert_eq!(r.code, 2, "{args:?}: {}", r.err);
    assert_eq!(
        r.err,
        format!("lohuwika: error: {text}\nRun 'lohuwika --help' for usage.\n")
    );
}

#[test]
fn packed_file_converts_to_the_same_csv() {
    let mut s = Scratch::new();
    let n = netlist(&mut s, "rc.cir", "");
    let (bin, csv) = (output(&mut s, "rc.bin"), output(&mut s, "back.csv"));
    let direct = cli(&["run", &n]);
    assert_eq!(direct.code, 0, "{}", direct.err);
    assert_eq!(cli(&["run", "--format", "bin", "-o", &bin, &n]).code, 0);
    let raw = std::fs::read(&bin).expect("bin");
    assert_eq!(&raw[..8], b"LHWKTAB2");
    assert_eq!(cli(&["convert", &bin, "-o", &csv]).code, 0);
    assert_eq!(std::fs::read_to_string(&csv).expect("csv"), direct.out);
}

#[test]
fn fewer_digits_give_a_smaller_file_within_the_digits() {
    let mut s = Scratch::new();
    let n = netlist(&mut s, "rc.cir", "");
    let (all, nine) = (output(&mut s, "all.bin"), output(&mut s, "nine.bin"));
    assert_eq!(cli(&["run", "--format", "bin", "-o", &all, &n]).code, 0);
    assert_eq!(
        cli(&["run", "--format", "bin", "--digits", "9", "-o", &nine, &n]).code,
        0
    );
    let size = |p: &str| std::fs::metadata(p).expect("size").len();
    assert!(size(&nine) < size(&all), "{} {}", size(&nine), size(&all));
    let (a, b) = (cli(&["convert", &all]), cli(&["convert", &nine]));
    let (a, b) = (Table::parse(&a.out), Table::parse(&b.out));
    assert_eq!(a.col("time"), b.col("time"));
    for (x, y) in a.col("v(out)").iter().zip(b.col("v(out)")) {
        // 10 digits of CSV on both sides plus 9 digits of the file.
        assert!((x - y).abs() <= 2e-9 * x.abs() + 1e-300, "{x} {y}");
    }
}

#[test]
fn bad_options_are_usage_errors() {
    let mut s = Scratch::new();
    let n = netlist(&mut s, "rc.cir", "");
    let bin = output(&mut s, "x.bin");
    let digits = "option --digits needs a number from 6 to 17";
    for d in ["3", "abc", "18"] {
        usage(
            &["run", "--format", "bin", "--digits", d, "-o", &bin, &n],
            digits,
        );
    }
    usage(
        &["run", "--digits", "9", &n],
        "option --digits needs --format bin",
    );
    let thin = "option --thin needs a relative error above 0 and below 1";
    for e in ["0", "-1", "1", "x"] {
        usage(&["run", "--thin", e, &n], thin);
    }
}

#[test]
fn save_keeps_time_and_the_chosen_columns() {
    let mut s = Scratch::new();
    let n = netlist(&mut s, "save.cir", ".save v(out)\n");
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("time,v(out)\n"), "{}", &r.out[..40]);
    // `--save` wins over `.save`.
    let r = cli(&["run", "--save", "V(IN)", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("time,v(in)\n"), "{}", &r.out[..40]);
    let full = Table::parse(&cli(&["run", &netlist(&mut s, "full.cir", "")]).out);
    let saved = Table::parse(&cli(&["run", &n]).out);
    assert_eq!(full.col("v(out)"), saved.col("v(out)"));
}

#[test]
fn measurements_see_signals_that_are_not_saved() {
    let mut s = Scratch::new();
    let n = netlist(
        &mut s,
        "meas.cir",
        ".save v(out)\n.meas tran vmax MAX v(in)\n",
    );
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("time,v(out)\n"));
    assert!((meas_value(&r.err, "vmax") - 1.0).abs() < 1e-9, "{}", r.err);
}

#[test]
fn unknown_saved_signals_are_errors() {
    let mut s = Scratch::new();
    let n = netlist(&mut s, "nope.cir", ".save v(nope)\n");
    let r = cli(&["run", &n]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{n}:6: error: .save: unknown signal 'v(nope)'\n")
    );
    assert!(r.out.is_empty());
    let r = cli(&["run", "--save", "i(x)", &netlist(&mut s, "rc.cir", "")]);
    assert_eq!(r.code, 1);
    assert_eq!(r.err, "lohuwika: error: --save: unknown signal 'i(x)'\n");
}

// LoHuWiKa#184: `.save` without a signal, with a word, or with two nets in one `v(...)`.
#[test]
fn save_syntax_errors() {
    let mut s = Scratch::new();
    for (k, line) in [".save", ".save all", ".save v(a,b)"].iter().enumerate() {
        let n = netlist(&mut s, &format!("syntax{k}.cir"), &format!("{line}\n"));
        let r = cli(&["run", &n]);
        assert_eq!(r.code, 1, "{line}");
        assert_eq!(
            r.err,
            format!("{n}:6: error: .save: expected v(net) or i(name)\n"),
            "{line}"
        );
        assert!(r.out.is_empty(), "{line}");
    }
}

#[test]
fn thinning_drops_rows_keeps_edges_and_tells_the_counts() {
    let mut s = Scratch::new();
    let n = netlist(&mut s, "rc.cir", "");
    let full = cli(&["run", &n]);
    let thin = cli(&["run", "--thin", "1e-3", &n]);
    assert_eq!(thin.code, 0, "{}", thin.err);
    let (a, b) = (Table::parse(&full.out), Table::parse(&thin.out));
    let (before, after) = (a.col("time").len(), b.col("time").len());
    assert!(after < before / 2, "{after} of {before}");
    assert!(
        thin.err
            .contains(&format!("notice: --thin kept {after} of {before} rows\n")),
        "{}",
        thin.err
    );
    let top = |t: &Table| t.col("v(in)").iter().copied().fold(f64::MIN, f64::max);
    assert_eq!(top(&a), top(&b));
    assert_eq!(a.col("time").last(), b.col("time").last());
}
