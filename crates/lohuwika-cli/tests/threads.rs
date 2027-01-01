// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#008: `lohuwika run --threads` and `threads` of the project file: the cores of one
//! run, with the same output for every count.

use crate::support;

use serde_json::Value;
use std::fmt::Write as _;
use support::{cli, Scratch};

const USAGE: &str = "Run 'lohuwika --help' for usage.\n";

/// `n` MOSFET switches, each with its own drain resistor and capacitor, from one gate pulse:
/// independent blocks, large enough for several cores.
fn mos_bank(n: usize) -> String {
    let mut s = String::from(
        "* MOS bank for LoHuWiKa#008\nVDD vdd 0 12\nVG g 0 pulse(0 5 1u 100n 100n 4u 10u)\n\
         .model nm nmos (level=1 kp=2 vto=0.5 lambda=0.01)\n",
    );
    for i in 0..n {
        let _ = writeln!(s, "RD{i} vdd d{i} {}", 100 + i);
        let _ = writeln!(s, "M{i} d{i} g 0 0 nm");
        let _ = writeln!(s, "CD{i} d{i} 0 100p");
    }
    s.push_str(".tran 20n 20u\n.end\n");
    s
}

fn timing(err: &str) -> Value {
    let line = err.lines().last().unwrap_or_default();
    serde_json::from_str(line).unwrap_or_else(|_| panic!("JSON in {err}"))
}

fn cores() -> u64 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u64)
}

/// C4: `--threads` takes a whole number from 1 or `auto`; otherwise a usage error and no file.
#[test]
fn threads_option_needs_a_positive_integer_or_auto() {
    let mut s = Scratch::new();
    let net = s.write("bank.cir", &mos_bank(4));
    let out = s.path("out.csv").to_string_lossy().into_owned();
    let text = "lohuwika: error: option --threads needs a positive integer or 'auto'\n";
    for bad in [
        &["--threads", "0"][..],
        &["--threads", "-1"],
        &["--threads", "abc"],
    ] {
        let mut args = vec!["run", "-o", &out];
        args.extend_from_slice(bad);
        args.push(&net);
        let r = cli(&args);
        assert_eq!(
            (r.code, r.err.as_str()),
            (2, &*format!("{text}{USAGE}")),
            "{bad:?}"
        );
    }
    let r = cli(&["run", "-o", &out, &net, "--threads"]);
    assert_eq!((r.code, r.err.as_str()), (2, &*format!("{text}{USAGE}")));
    assert!(!s.path("out.csv").exists());
    let help = cli(&["--help"]);
    assert!(help.out.contains("--threads"), "{}", help.out);
}

/// C7, C15: every thread count and the project file give the same output; stats `threads`
/// follows `--threads` > project file > `auto`.
#[test]
fn every_thread_count_gives_the_same_output() {
    let mut s = Scratch::new();
    let net = s.write("bank.cir", &mos_bank(160));
    let run = |args: &[&str]| {
        let mut all = vec!["run", "--timing"];
        all.extend_from_slice(args);
        all.push(&net);
        let r = cli(&all);
        assert_eq!(r.code, 0, "{}", r.err);
        let t = timing(&r.err);
        (r.out, t["threads"].as_u64().expect("threads"))
    };
    let (one, used) = run(&["--threads", "1"]);
    assert_eq!(used, 1);
    for k in ["2", "4", "auto"] {
        let (out, used) = run(&["--threads", k]);
        assert!(out == one, "output with --threads {k} differs");
        let most = k.parse().map_or(cores(), |k: u64| k.min(cores()));
        assert!((1..=most).contains(&used), "{k}: {used}");
        if k == "2" {
            assert_eq!(
                used, most,
                "a number given is used when the circuit has the blocks"
            );
        }
    }
    s.write("bank.lohuwika.toml", "[simulation]\nthreads = 2\n");
    let (out, used) = run(&[]);
    assert!(out == one);
    assert_eq!(used, 2.min(cores()));
    let (out, used) = run(&["--threads", "1"]);
    assert!(out == one);
    assert_eq!(used, 1);
    s.write("bank.lohuwika.toml", "[simulation]\nthreads = \"auto\"\n");
    let (out, _) = run(&[]);
    assert!(out == one);
}

/// R1: a small run stays on one core whatever the limit.
#[test]
fn a_small_run_takes_one_core() {
    let mut s = Scratch::new();
    let net = s.write("bank.cir", &mos_bank(2));
    for k in ["8", "auto"] {
        let r = cli(&["run", "--timing", "--threads", k, &net]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(timing(&r.err)["threads"], 1, "{k}");
    }
}

/// LoHuWiKa#193 R2: a run of fewer than 1000 steps (`tstop / largest step`) is too short for
/// the team: `auto` stays on one core, a number given still takes its cores; same output.
#[test]
fn a_short_run_with_auto_takes_one_core() {
    let mut s = Scratch::new();
    // 100 steps of at most 20 ns: work as in `every_thread_count_gives_the_same_output`.
    let net = s.write(
        "short.cir",
        &mos_bank(160).replace(".tran 20n 20u", ".tran 20n 2u"),
    );
    let run = |k: &str| {
        let r = cli(&["run", "--timing", "--threads", k, &net]);
        assert_eq!(r.code, 0, "{}", r.err);
        let used = timing(&r.err)["threads"].as_u64().expect("threads");
        (r.out, used)
    };
    let (auto, used) = run("auto");
    assert_eq!(used, 1, "auto on a short run");
    let (two, used) = run("2");
    assert_eq!(used, 2.min(cores()), "a number given is the user's choice");
    assert!(two == auto);
}

/// C16: a wrong `threads` in the project file is a usage error with file and line.
#[test]
fn threads_of_the_project_file_needs_a_positive_integer_or_auto() {
    let mut s = Scratch::new();
    let net = s.write("bank.cir", &mos_bank(4));
    let out = s.path("out.csv").to_string_lossy().into_owned();
    let project = s.path("bank.lohuwika.toml").to_string_lossy().into_owned();
    for bad in ["0", "-3", "\"abc\"", "2.5"] {
        s.write(
            "bank.lohuwika.toml",
            &format!("[simulation]\n\nthreads = {bad}\n"),
        );
        let r = cli(&["run", "-o", &out, &net]);
        let text =
            format!("lohuwika: error: {project}:3: threads needs a positive integer or 'auto'\n");
        assert_eq!(
            (r.code, r.err.as_str()),
            (2, &*format!("{text}{USAGE}")),
            "{bad}"
        );
        assert!(!s.path("out.csv").exists(), "{bad}");
    }
    // Without the key: automatic, no error.
    s.write("bank.lohuwika.toml", "[simulation]\n");
    let r = cli(&["run", "-o", &out, &net]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}
