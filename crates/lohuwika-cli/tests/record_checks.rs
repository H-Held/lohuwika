// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#195: `run --record checks` and `run --window`.

mod support;

use std::path::Path;

use support::{binary, cli, Run, Scratch};

const NET: &str = "t\nV1 in 0 PULSE(0 5 0 1u 1u 1m 2m)\nR1 in mid 1k\nR2 mid 0 1k\n\
     C1 mid 0 100n\n.tran 100u 10m\n";
const MEAS: &str = ".meas tran vmid max v(mid)\n.check vmid min=1\n";

fn run(s: &mut Scratch, net: &str, args: &[&str]) -> Run {
    let path = s.write("n.cir", net);
    let mut all = vec!["run", path.as_str()];
    all.extend(args);
    cli(&all)
}

fn usage(error: &str) -> String {
    format!("lohuwika: {error}\nRun 'lohuwika --help' for usage.\n")
}

fn path(s: &Scratch, name: &str) -> String {
    s.path(name).to_string_lossy().into_owned()
}

/// The columns `names` of `csv`, only rows with `keep(time)`; the text of every cell stays.
fn picked(csv: &str, names: &[&str], keep: impl Fn(f64) -> bool) -> String {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().expect("header").split(',').collect();
    let at = |n: &str| head.iter().position(|h| *h == n).expect("column");
    let (time, at): (usize, Vec<usize>) = (at("time"), names.iter().map(|n| at(n)).collect());
    let mut out = names.join(",") + "\n";
    for line in lines {
        let cells: Vec<&str> = line.split(',').collect();
        if keep(cells[time].parse().expect("time")) {
            let row: Vec<&str> = at.iter().map(|&k| cells[k]).collect();
            out += &(row.join(",") + "\n");
        }
    }
    out
}

#[test]
fn c1_only_time_and_the_measured_signals() {
    let mut s = Scratch::new();
    let net = format!("{NET}{MEAS}.end\n");
    let full = run(&mut s, &net, &[]);
    let r = run(&mut s, &net, &["--record", "checks"]);
    assert_eq!((r.code, &r.err), (0, &full.err));
    assert!(r.out.starts_with("time,v(mid)\n"));
    assert_eq!(r.out, picked(&full.out, &["time", "v(mid)"], |_| true));
    // `all` is the default.
    assert_eq!(run(&mut s, &net, &["--record", "all"]).out, full.out);
}

#[test]
fn every_probe_kind_gives_its_columns() {
    let mut s = Scratch::new();
    // Difference, current of a source, resistor current (from its two nodes), expression.
    for (meas, names) in [
        ("max v(in,mid)", vec!["time", "v(in)", "v(mid)"]),
        ("max i(v1)", vec!["time", "i(v1)"]),
        ("max i(r1)", vec!["time", "v(in)", "v(mid)"]),
        ("avg {v(mid)*i(v1)}", vec!["time", "v(mid)", "i(v1)"]),
        (
            "trig v(in) val=2 rise=1 targ v(mid) val=2 rise=1",
            vec!["time", "v(in)", "v(mid)"],
        ),
    ] {
        let net = format!("{NET}.meas tran m {meas}\n.end\n");
        let full = run(&mut s, &net, &[]);
        let r = run(&mut s, &net, &["--record", "checks"]);
        assert_eq!((r.code, &r.err), (0, &full.err), "{meas}");
        assert_eq!(r.out, picked(&full.out, &names, |_| true), "{meas}");
    }
}

#[test]
fn c2_c9_checks_without_a_measurement_is_e1071() {
    let mut s = Scratch::new();
    let error = usage("error E1071: --record checks needs a .meas");
    let step = format!("{NET}.param x=1\n.step param x 1 2 1\n.end\n");
    let tol = format!("{NET}.tol R 5\n.end\n");
    for (net, more) in [
        (format!("{NET}.end\n"), vec![]),
        (step, vec![]),
        (tol.clone(), vec!["--mc", "5", "--seed", "1"]),
        (tol, vec!["--wc"]),
    ] {
        let mut args = vec!["--record", "checks"];
        args.extend(more);
        let r = run(&mut s, &net, &args);
        assert_eq!(
            (r.code, r.err, r.out),
            (2, error.clone(), String::new()),
            "{args:?}"
        );
    }
}

#[test]
fn c9_save_and_other_options_with_checks() {
    let mut s = Scratch::new();
    let net = format!("{NET}{MEAS}.end\n");
    let r = run(&mut s, &net, &["--save", "v(mid)", "--record", "checks"]);
    let error = usage("error: --save cannot be used with --record checks");
    assert_eq!((r.code, r.err), (2, error));
    let r = run(&mut s, &net, &["--window", "1m,2m", "--record", "none"]);
    let error = usage("error: --window cannot be used with --record none");
    assert_eq!((r.code, r.err), (2, error));
}

#[test]
fn c3_window_cuts_rows_not_measurements() {
    let mut s = Scratch::new();
    let net = format!("{NET}{MEAS}.meas tran late max v(mid) from=5m to=6m\n.end\n");
    let full = run(&mut s, &net, &[]);
    let inside = |t: f64| (1e-3..=2e-3).contains(&t);
    let names = ["time", "v(in)", "v(mid)", "i(v1)"];
    let r = run(&mut s, &net, &["--window", "1m,2m"]);
    assert_eq!((r.code, &r.err), (0, &full.err));
    assert_eq!(r.out, picked(&full.out, &names, inside));
    assert!(r.out.lines().count() > 10);
    // Both options, and a window with `--save`.
    for args in [["--record", "checks"], ["--save", "v(mid)"]] {
        let r = run(&mut s, &net, &["--window", "1m,2m", args[0], args[1]]);
        assert_eq!(
            r.out,
            picked(&full.out, &["time", "v(mid)"], inside),
            "{args:?}"
        );
    }
    // Without measurements.
    let net = format!("{NET}.end\n");
    let r = run(&mut s, &net, &["--window", "1m,2m"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(r.out, picked(&full.out, &names, inside));
}

#[test]
fn c4_bad_windows_are_e1072() {
    let mut s = Scratch::new();
    let net = format!("{NET}.tol R 5\n{MEAS}.end\n");
    let error = usage("error E1072: --window needs t1 < t2 inside the .tran time");
    for bad in [
        "2m,1m", "1m,1m", "1m", "", "a,b", "-1m,1m", "1m,11m", "1m,2m,3m",
    ] {
        let r = run(&mut s, &net, &["--window", bad]);
        assert_eq!(
            (r.code, r.err, r.out),
            (2, error.clone(), String::new()),
            "{bad}"
        );
    }
    let r = run(
        &mut s,
        &net,
        &["--window", "1m,11m", "--mc", "3", "--seed", "1"],
    );
    assert_eq!((r.code, r.err), (2, error.clone()));
    let r = run(&mut s, &net, &["--window"]);
    assert_eq!((r.code, r.err), (2, error));
}

#[test]
fn c6_the_whole_time_changes_nothing() {
    let mut s = Scratch::new();
    let net = format!("{NET}{MEAS}.end\n");
    let files = ["a", "b"].map(|n| path(&s, n));
    let mut bytes = Vec::new();
    for (file, args) in files.iter().zip([&[][..], &["--window", "0,10m"][..]]) {
        for format in ["csv", "bin"] {
            let mut all = vec!["-o", file.as_str(), "--format", format];
            all.extend(args);
            assert_eq!(run(&mut s, &net, &all).code, 0);
            bytes.push(std::fs::read(file).expect("result"));
        }
    }
    assert_eq!(bytes[0], bytes[2]);
    // The binary file holds the time of the run: compare what a reader sees of it.
    let csv = files.map(|f| cli(&["convert", &f]).out);
    assert_eq!(csv[0], csv[1]);
    assert_eq!(csv[0].as_bytes(), bytes[0]);
}

#[test]
fn c8_many_runs_as_csv_and_as_a_binary_file() {
    let mut s = Scratch::new();
    let step = NET.replace("R1 in mid 1k", "R1 in mid {r}")
        + ".param r=1k\n.step param r list 1k 2k 3k\n"
        + MEAS;
    let tol = format!("{NET}.tol R 5\n{MEAS}");
    for (net, more, first) in [
        (step, vec![], vec!["step", "r"]),
        (
            tol.clone(),
            vec!["--mc", "5", "--seed", "7"],
            vec!["run", "r1", "r2", "c1"],
        ),
        (tol, vec!["--wc"], vec!["run", "r1", "r2", "c1"]),
    ] {
        let net = net + ".end\n";
        let full = run(&mut s, &net, &more);
        let names = [first.clone(), vec!["time", "v(mid)"]].concat();
        for (window, keep) in [(None, 0.0..=1.0), (Some("1m,2m"), 1e-3..=2e-3)] {
            let mut args = more.clone();
            args.extend(["--record", "checks"]);
            args.extend(window.iter().flat_map(|w| ["--window", w]));
            let want = picked(&full.out, &names, |t| keep.contains(&t));
            let r = run(&mut s, &net, &args);
            assert_eq!((r.code, &r.err), (0, &full.err), "{args:?}");
            assert_eq!(r.out, want, "{args:?}");
            let file = path(&s, "many.bin");
            args.extend(["--format", "bin", "-o", &file]);
            let r = run(&mut s, &net, &args);
            assert_eq!((r.code, &r.err), (0, &full.err), "{args:?}");
            assert_eq!(cli(&["convert", &file]).out, want, "{args:?}");
        }
        // Every column, too.
        let file = path(&s, "all.bin");
        let mut args = more.clone();
        args.extend(["--format", "bin", "-o", &file]);
        assert_eq!(run(&mut s, &net, &args).code, 0);
        assert_eq!(cli(&["convert", &file]).out, full.out);
    }
}

#[test]
fn a_binary_file_leaves_failed_runs_out() {
    let mut s = Scratch::new();
    let net = NET.replace("R1 in mid 1k", "R1 in mid {r}") + ".param r=1k\n.step param r list ";
    let file = path(&s, "some.bin");
    let args = ["--format", "bin", "-o", &file];
    let r = run(&mut s, &format!("{net}1k 0 2k\n.end\n"), &args);
    assert_eq!(r.code, 1);
    assert!(
        r.err.ends_with("lohuwika: error: .step: step 2 failed\n"),
        "{}",
        r.err
    );
    let csv = cli(&["convert", &file]).out;
    let steps: Vec<&str> = csv.lines().skip(1).map(|l| &l[..2]).collect();
    assert!(steps.contains(&"1,") && steps.contains(&"3,") && !steps.contains(&"2,"));
    // No run at all: no file.
    let none = path(&s, "none.bin");
    let r = run(
        &mut s,
        &format!("{net}0\n.end\n"),
        &["--format", "bin", "-o", &none],
    );
    assert_eq!(r.code, 1);
    assert!(!Path::new(&none).exists());
}

#[test]
fn measurements_of_the_whole_run_still_work() {
    let mut s = Scratch::new();
    let net = format!("{NET}.meas tran d duty v(mid) val=1\n.end\n");
    let full = run(&mut s, &net, &[]);
    let r = run(&mut s, &net, &["--record", "checks", "--window", "1m,2m"]);
    let notice = ".meas d needs the whole run: all signals stay in memory, only the chosen \
                  ones are written\n";
    let (first, rest) = r.err.split_once('\n').expect("notice");
    assert!(
        first.starts_with("notice: ") && first.ends_with(notice.trim_end()),
        "{first}"
    );
    assert_eq!((r.code, rest), (0, full.err.as_str()));
    let inside = |t: f64| (1e-3..=2e-3).contains(&t);
    assert_eq!(r.out, picked(&full.out, &["time", "v(mid)"], inside));
}

/// R3, C7: 120 columns, one of them measured. The other columns must never be in memory.
#[test]
fn c7_the_other_columns_need_no_memory() {
    let mut s = Scratch::new();
    let mut net = String::from("t\nV1 n0 0 SIN(0 1 1k)\n");
    for k in 1..=118 {
        net += &format!("R{k} n{} n{k} 10\nC{k} n{k} 0 1n\n", k - 1);
    }
    net += ".options method=trap\n.tran 0.5u 20m 0 0.5u\n.meas tran m max v(n118)\n.end\n";
    let net = s.write("wide.cir", &net);
    let out = path(&s, "wide.bin");
    let mut peak = Vec::new();
    let mut rows = 0;
    for record in ["all", "checks"] {
        let args = ["run", &net, "--record", record, "--fixed-step", "--timing"];
        let args = [
            &args[..],
            &["--threads", "1", "--format", "bin", "-o", &out],
        ]
        .concat();
        let (code, _, err) = binary(support::ROOT, &args);
        assert_eq!(code, 0, "{err}");
        let line = err.lines().find(|l| l.starts_with('{')).expect("timing");
        let v: serde_json::Value = serde_json::from_str(line).expect("JSON");
        assert_eq!(v["spilled_bytes"], 0, "{line}");
        rows = v["samples"].as_u64().expect("rows");
        peak.push(v["peak_rss_bytes"].as_u64().expect("peak"));
    }
    let table = rows * 120 * 8;
    assert!(table > 30_000_000, "{rows} rows");
    assert!(peak[1] + table / 2 <= peak[0], "{peak:?}, table {table}");
}

#[test]
fn help_and_docs_name_the_options_and_codes() {
    let help = cli(&["--help"]).out;
    assert!(help.contains("--record all|none|checks") && help.contains("--window <t1>,<t2>"));
    let (text, base) = support::repo_doc("docs/api/table-file.md");
    for word in ["--record checks", "--window", "E1071", "E1072"] {
        assert!(text.contains(word), "{word}");
    }
    assert_eq!(support::broken_links(&text, &base), Vec::<String>::new());
}
