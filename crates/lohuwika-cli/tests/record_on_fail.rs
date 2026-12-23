// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#197: `--record on-fail` and `--record pre-post=<x>,<y>`: of many runs only the rows
//! of those with a failed check.

mod support;

use std::collections::BTreeSet;
use std::path::Path;

use support::{cli, Run, Scratch, ROOT};

const REPEATED: &str = "notice: a check failed: the run is repeated to record all its rows\n";

/// Low pass at its limit frequency for `stop`; about half of the tolerance runs fail `check`.
fn low_pass(stop: &str, meas: &str, check: &str) -> String {
    format!(
        "* rc\nV1 in 0 sin(0 1 1k)\nR1 in out 1k\nC1 out 0 159n\n.tol R1 5\n.tol C1 10\n\
         .tran 5u {stop} 0 5u\n.meas tran m {meas}\n.check m {check}\n.end\n"
    )
}

fn mc(net: &str, n: &str, args: &[&str]) -> Run {
    cli(&[&["run", "--mc", n, "--seed", "3", net], args].concat())
}

/// Rows of run `k`.
fn of_run(csv: &str, k: usize) -> Vec<&str> {
    let head = format!("{k},");
    csv.lines().filter(|l| l.starts_with(&head)).collect()
}

/// Runs with rows.
fn runs(csv: &str) -> BTreeSet<usize> {
    let first = |l: &str| l.split(',').next().and_then(|c| c.parse().ok());
    csv.lines().filter_map(first).collect()
}

/// Cell `k` of a row.
fn cell(row: &str, k: usize) -> f64 {
    let cell = row.split(',').nth(k);
    cell.and_then(|c| c.parse().ok()).expect("number")
}

/// `on-fail` gives the rows of `all`, of exactly the runs whose peak is above 0.76.
fn assert_rows_of_failed_runs(net: &str, n: usize) -> Run {
    let count = n.to_string();
    let all = mc(net, &count, &[]);
    let r = mc(net, &count, &["--record", "on-fail"]);
    assert_eq!(r.code, all.code, "{}", r.err);
    assert_eq!(all.out.lines().next(), r.out.lines().next());
    let failed: BTreeSet<usize> = (1..=n)
        .filter(|k| of_run(&all.out, *k).iter().any(|l| cell(l, 5) > 0.76))
        .collect();
    assert!(!failed.is_empty() && failed.len() < n);
    assert_eq!(runs(&r.out), failed);
    for k in failed {
        assert!(of_run(&r.out, k) == of_run(&all.out, k), "run {k}");
    }
    r
}

#[test]
fn c1_c7_only_rows_of_failed_runs() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("3m", "max v(out)", "max=0.76"));
    let r = assert_rows_of_failed_runs(&net, 100);
    assert!(!r.err.contains("repeated"), "{}", r.err);
    // The statistics count every run.
    let plain = mc(&net, "100", &[]);
    assert_eq!(r.err, plain.err);
}

#[test]
fn c5_no_run_fails() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("3m", "max v(out)", "max=2"));
    let head = "run,r1,c1,time,v(in),v(out),i(v1)\n";
    let r = mc(&net, "20", &["--record", "on-fail"]);
    assert_eq!((r.code, r.out.as_str()), (0, head));
    assert!(r.err.ends_with("yield 20/20\n"), "{}", r.err);
    // An old file is replaced, as CSV and packed.
    let out = s.write("old.bin", "old");
    let args = ["--record", "on-fail", "-o", &out];
    assert_eq!(mc(&net, "20", &args).code, 0);
    assert_eq!(std::fs::read_to_string(&out).expect("file"), head);
    let args = [&args[..], &["--format", "bin"]].concat();
    assert_eq!(mc(&net, "20", &args).code, 0);
    let back = cli(&["convert", &out]);
    assert_eq!((back.code, back.out.as_str()), (0, head), "{}", back.err);
}

#[test]
fn files_of_failed_runs_only() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("3m", "max v(out)", "max=0.76"));
    let dir = s.path("runs").to_string_lossy().into_owned() + "/";
    for format in ["csv", "bin"] {
        let out = ["-o", dir.as_str(), "--format", format];
        assert_eq!(mc(&net, "8", &out).code, 3);
        let file = |k: usize| Path::new(&dir).join(format!("{k}.{format}"));
        assert!((1..=8).all(|k| file(k).exists()));
        let want = runs(&mc(&net, "8", &["--record", "on-fail"]).out);
        assert_eq!(
            mc(&net, "8", &[&out[..], &["--record", "on-fail"]].concat()).code,
            3
        );
        let left: BTreeSet<usize> = (1..=8).filter(|k| file(*k).exists()).collect();
        assert_eq!(left, want, "{format}");
    }
}

/// Rows of `pre-post=<x>,<y>` of each run are the ones around row `at(rows)` of the full run.
fn assert_around(net: &str, x: usize, y: usize, at: impl Fn(&[&str]) -> usize) -> Run {
    let all = mc(net, "30", &[]);
    let r = mc(net, "30", &["--record", &format!("pre-post={x},{y}")]);
    let failed = runs(&r.out);
    assert_eq!(failed, runs(&mc(net, "30", &["--record", "on-fail"]).out));
    assert!(!failed.is_empty(), "{}", r.err);
    for k in failed {
        let full = of_run(&all.out, k);
        let at = at(&full);
        let want = &full[at.saturating_sub(x)..(at + y + 1).min(full.len())];
        assert_eq!(of_run(&r.out, k), want, "run {k}");
    }
    assert!(!r.err.contains("repeated"), "{}", r.err);
    r
}

#[test]
fn c2_c7_rows_around_the_failure() {
    let mut s = Scratch::new();
    let above = |rows: &[&str]| rows.iter().position(|l| cell(l, 5) > 0.76).expect("above");
    let net = s.write("max.cir", &low_pass("3m", "max v(out)", "max=0.76"));
    let r = assert_around(&net, 10, 10, above);
    assert!(runs(&r.out).iter().all(|k| of_run(&r.out, *k).len() == 21));
    assert_around(&net, 0, 1, above);
    assert_around(&net, 3, 0, above);
    // Also with a measurement that needs the whole run.
    let duty = ".meas tran d duty v(in) val=0.5\n.end";
    let text = low_pass("3m", "max v(out)", "max=0.76").replace(".end", duty);
    let net = s.write("duty.cir", &text);
    assert_around(&net, 10, 10, above);
    // Known only after the last row.
    let net = s.write("avg.cir", &low_pass("3m", "avg v(out)", "min=1"));
    assert_around(&net, 5, 5, |rows| rows.len() - 1);
    // After the window.
    let net = s.write(
        "find.cir",
        &low_pass("3m", "find v(out) at=1.0012m", "min=1"),
    );
    assert_around(&net, 2, 2, |rows| {
        rows.iter()
            .position(|l| cell(l, 3) > 1.0012e-3)
            .expect("later")
    });
}

/// Motor whose net `x1.t_rise` the part shorts to ground; with `thermal` it is a real net.
fn motor(kind: &str, line: &str) -> String {
    format!(
        "* motor\n.param r=1\nV1 a 0 dc 12\nR1 a b {{r}}\nX1 b 0 generic_motor_dc {kind}\n.tol R1 5\n\
         .tran 1m 20m\n{line}.meas tran w max v(a)\n.check w max=5\n.end\n"
    )
}

/// `v(x1.t_rise)` in all rows; `args` with `pre-post=3,3` gives rows of the whole output.
fn assert_part_of_all(net: &str, args: &[&str]) -> Vec<f64> {
    let library = format!("{ROOT}/library");
    let run = |record: &str| {
        let r = cli(&[
            &["run", "--library", &library, "--record", record, net],
            args,
        ]
        .concat());
        assert_eq!(r.code, 3, "{}", r.err);
        r.out
    };
    let (all, part) = (run("all"), run("pre-post=3,3"));
    assert_eq!(run("on-fail"), all);
    let whole: BTreeSet<&str> = all.lines().collect();
    for row in part.lines() {
        assert!(
            whole.contains(row),
            "{row}\n{}",
            all.lines().next().expect("head")
        );
    }
    let head = part.lines().next().expect("head");
    let column = |name: &str| head.split(',').position(|n| n == name).expect(name);
    let (time, net) = (column("time"), column("v(x1.t_rise)"));
    assert!(part.lines().skip(1).any(|l| cell(l, time) > 0.0));
    part.lines().skip(1).map(|l| cell(l, net)).collect()
}

/// LoHuWiKa#314 C1: a net that a part shorts to ground is 0, not the time.
#[test]
fn t314_a_net_at_ground_is_0_in_every_mode() {
    let mut s = Scratch::new();
    let step = s.write("step.cir", &motor("", ".step param r list 1 2\n"));
    let tolerance = s.write("tol.cir", &motor("", ""));
    let only = ["--save", "v(x1.t_rise)"];
    let runs: [(&str, &[&str]); 4] = [
        (&step, &[]),
        (&step, &only),
        (&tolerance, &["--mc", "2", "--seed", "3"]),
        (&tolerance, &["--wc"]),
    ];
    for (net, args) in runs {
        let values = assert_part_of_all(net, args);
        assert!(values.len() >= 8, "{args:?}");
        assert!(values.iter().all(|v| *v == 0.0), "{args:?}: {values:?}");
    }
    // The binary file has the same values.
    let library = format!("{ROOT}/library");
    let base = ["run", "--library", &library, "--record", "pre-post=3,3"];
    let file = s.path("o.lhw").display().to_string();
    let r = cli(&[&base[..], &["--format", "bin", "-o", &file, &step]].concat());
    assert_eq!(r.code, 3, "{}", r.err);
    let csv = cli(&["convert", &file]);
    assert_eq!(
        (csv.code, csv.out),
        (0, cli(&[&base[..], &[&step]].concat()).out)
    );
}

/// LoHuWiKa#314, negative: the same net with the feature `thermal` is not at ground and keeps
/// its values.
#[test]
fn t314_the_net_with_its_feature_is_not_0() {
    let mut s = Scratch::new();
    let net = s.write("step.cir", &motor("+thermal", ".step param r list 1 2\n"));
    let values = assert_part_of_all(&net, &[]);
    assert!(values.iter().any(|v| *v > 0.0), "{values:?}");
}

#[test]
fn single_runs() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("3m", "max v(out)", "max=2"));
    // Nothing to save: the whole run.
    let r = cli(&["run", "--record", "on-fail", &net]);
    assert_eq!((r.code, r.out), (0, cli(&["run", &net]).out));
    let r = cli(&["run", "--record", "pre-post=1,1", &net]);
    let want = "lohuwika: error: --record pre-post needs --mc, --wc or .step\n";
    assert_eq!((r.code, r.out.as_str()), (2, ""));
    assert!(r.err.starts_with(want), "{}", r.err);
}

#[test]
fn c4_c6_errors() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("3m", "max v(out)", "max=2"));
    let text = low_pass("3m", "max v(out)", "max=2").replace(".check m max=2\n", "");
    let bare = s.write("bare.cir", &text);
    let usage = "Run 'lohuwika --help' for usage.\n";
    for (net, value, more, want) in [
        (
            &bare,
            "on-fail",
            &[][..],
            "error E1075: --record on-fail needs a .check",
        ),
        (
            &bare,
            "pre-post=1,1",
            &[],
            "error E1075: --record on-fail needs a .check",
        ),
        (
            &net,
            "pre-post=0,0",
            &[],
            "error E1076: pre-post needs x + y > 0",
        ),
        (
            &net,
            "pre-post=1",
            &[],
            "error: option --record needs all, none, checks, on-fail or pre-post=<x>,<y>",
        ),
        (
            &net,
            "pre-post=1,1",
            &["--window", "1m,2m"],
            "error: --window cannot be used with --record pre-post",
        ),
    ] {
        let r = mc(net, "3", &[&["--record", value], more].concat());
        let want = format!("lohuwika: {want}\n{usage}");
        assert_eq!((r.code, r.out.as_str(), r.err), (2, "", want), "{value}");
    }
}

#[test]
fn a_window_and_chosen_columns_stay() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("3m", "max v(out)", "max=0.76"));
    let part = ["--window", "1m,2m", "--save", "v(out)"];
    let all = mc(&net, "20", &part);
    let r = mc(&net, "20", &[&part[..], &["--record", "on-fail"]].concat());
    let failed = runs(&r.out);
    assert!(!failed.is_empty() && failed.len() < 20);
    for k in failed {
        assert!(of_run(&r.out, k) == of_run(&all.out, k), "run {k}");
    }
}

/// LoHuWiKa#267 C2: a small budget changes no byte, with any number of jobs.
#[test]
fn the_budget_does_not_change_the_output() {
    let mut s = Scratch::new();
    // 36000 rows, 1.15 MB: above 1 MiB.
    let text = low_pass("180m", "max v(out)", "max=0.76");
    let net = s.write("rc.cir", &text);
    for record in ["on-fail", "pre-post=20000,10"] {
        let plain = mc(&net, "4", &["--record", record, "--jobs", "1"]);
        let failed = runs(&plain.out).len();
        assert!(plain.code == 3 && failed > 0 && failed < 4, "{}", plain.err);
        for (jobs, ram, notice) in [("1", "1M", false), ("8", "1M", true), ("8", "8M", false)] {
            let args = ["--record", record, "--jobs", jobs, "--max-ram", ram];
            let r = mc(&net, "4", &args);
            assert!(r.code == 3 && r.out == plain.out, "{args:?}");
            let alone = "notice: --jobs 1 because of --max-ram\n";
            let head = if notice { alone } else { "" };
            assert_eq!(r.err, format!("{head}{}", plain.err), "{args:?}");
        }
    }
}

/// LoHuWiKa#267 R1: also the rows of a single run leave the RAM above the budget.
#[test]
fn rows_above_the_budget_go_to_the_temporary_file() {
    let mut s = Scratch::new();
    let net = s.write("rc.cir", &low_pass("180m", "max v(out)", "max=0"));
    let spilled = |ram: &str| {
        let args = ["--record", "on-fail", "--timing", "--max-ram", ram];
        let err = mc(&net, "1", &args).err;
        let record = err.lines().find(|l| l.contains("\"run\"")).expect("record");
        let (_, json) = record.split_at(record.find('{').expect("object"));
        let v: serde_json::Value = serde_json::from_str(json).expect("json");
        v["spilled_bytes"].as_u64().expect("number")
    };
    assert!(spilled("1M") > 0);
    // Large: the tests beside this one count too.
    assert_eq!(spilled("4G"), 0);
}

mod speed_medium {
    use super::*;

    /// 200 000 rows of 4 columns: more than the 4 MiB a run keeps.
    #[test]
    fn c3_a_long_run_is_repeated() {
        let mut s = Scratch::new();
        let text = low_pass("1", "max v(out)", "max=0.76").replace("1k)", "10)");
        let text = text.replace("159n", "15.9u");
        let net = s.write("long.cir", &text);
        let r = assert_rows_of_failed_runs(&net, 6);
        let failed = runs(&r.out).len();
        assert_eq!(r.err.matches(REPEATED).count(), failed, "{}", r.err);
        // With the measurement known only at the end.
        let text = text
            .replace("max v(out)", "avg v(out)")
            .replace("max=0.76", "min=1");
        let net = s.write("avg.cir", &text);
        let all = mc(&net, "2", &[]);
        let r = mc(&net, "2", &["--record", "on-fail"]);
        assert!(r.out == all.out && r.code == 3);
        assert_eq!(r.err.matches(REPEATED).count(), 2, "{}", r.err);
    }
}
