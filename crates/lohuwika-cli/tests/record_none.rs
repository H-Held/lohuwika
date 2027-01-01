// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#196: `run --record none`, measurements while the run goes (eval C1 to C4).

mod support;

use std::path::{Path, PathBuf};

use serde_json::Value;
use support::{cli, Run, Scratch, ROOT, SOLVERS};

const DOC: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/api/measurements.md"
);

/// Every `.cir` below `dir` with a `.meas` line.
fn netlists(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("directory")
        .map(|e| e.expect("entry").path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            netlists(&p, out);
        } else if p.extension().is_some_and(|e| e == "cir") {
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            if text
                .lines()
                .any(|l| l.trim_start().to_ascii_lowercase().starts_with(".meas"))
            {
                out.push(p);
            }
        }
    }
}

/// Measurements of a JSON report: names, values and times as their shortest decimal text,
/// which is equal only for equal bits.
fn measurements(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).expect("report written");
    let v: Value = serde_json::from_str(&text).expect("JSON report");
    v["measurements"].clone()
}

/// Run `netlist` normally and with `--record none` (plus `extra`): same exit code, same
/// standard error, same measurement bits; nothing on standard output with `none`.
fn same(s: &Scratch, netlist: &str, extra: &[&str], tag: &str) -> (Run, Run) {
    let (a, b) = (
        s.path(&format!("{tag}-all.json")),
        s.path(&format!("{tag}-none.json")),
    );
    let (a_text, b_text) = (a.to_string_lossy(), b.to_string_lossy());
    let mut all = vec!["run", netlist, "--report", "json", &a_text];
    all.extend_from_slice(extra);
    let mut none = vec![
        "run", "--record", "none", netlist, "--report", "json", &b_text,
    ];
    none.extend_from_slice(extra);
    let (all, none) = (cli(&all), cli(&none));
    assert_eq!(none.code, all.code, "{netlist}: {}", none.err);
    assert_eq!(none.err, all.err, "{netlist}");
    assert!(none.out.is_empty(), "{netlist}: no CSV expected");
    if a.exists() || b.exists() {
        assert_eq!(measurements(&b), measurements(&a), "{netlist}");
    }
    let _ = std::fs::remove_file(&a);
    let _ = std::fs::remove_file(&b);
    (all, none)
}

/// `duty` line of a netlist file, for the expected E1073.
fn duty_line(text: &str) -> Option<(usize, String)> {
    text.lines().enumerate().find_map(|(k, l)| {
        let w: Vec<String> = l.split_whitespace().map(str::to_ascii_lowercase).collect();
        (w.len() > 3 && w[0].starts_with(".meas") && w[3] == "duty").then(|| (k + 1, w[2].clone()))
    })
}

/// Every streamable function, windows inside and at the ends, on both solvers and in fast
/// mode.
const ALL_FUNCTIONS: &str = "* all functions
V1 in 0 sin(2 3 1k)
R1 in out 1k
C1 out 0 47n
R3 out mid 470
C2 mid 0 22n
.tran 2u 6m
.meas tran vmax max v(out)
.meas tran vmin min v(out) from=1.5m to=4.25m
.meas tran vavg avg v(out,mid)
.meas tran vrms rms v(out) from=0 to=6m
.meas tran vpp pp v(mid) from=2.001m to=2.9m
.meas tran q integ i(r1)
.meas tran v3 find v(out) at=3.3333m
.meas tran vend find v(out) at=6m
.meas tran t5 trig v(out) val=1 rise=2 targ v(out) val=1 fall=3
.meas tran tlate trig v(out) val=1 cross=2 targ v(mid) val=0.05 rise=4
.meas tran tnever trig v(out) val=9 rise=1 targ v(out) val=1 rise=1
.meas tran di i_step i(r3) at=3m window=0.2m
.meas tran ip i_peak i(r3) from=1m to=5m
.check vmax min=1 max=6
.check t5 max=1.1m
.end
";

#[test]
fn c1_every_function_on_every_solver_and_fast_mode() {
    let mut s = Scratch::new();
    for (k, solver) in SOLVERS.iter().enumerate() {
        let text = ALL_FUNCTIONS.replace(".end", &format!("{solver}.end"));
        let path = s.write(&format!("all{k}.cir"), &text);
        let (all, _) = same(&s, &path, &[], &format!("s{k}"));
        assert_eq!(all.code, 0, "{}", all.err);
        assert!(
            all.err
                .starts_with("warning: .meas tnever: trig not reached\n"),
            "{}",
            all.err
        );
        for fast in ["--fast=1", "--fast=3", "--fixed-step"] {
            same(&s, &path, &[fast], &format!("s{k}{fast}"));
        }
    }
}

#[test]
fn c1_a_failed_check_gives_exit_3_and_e1001_as_a_normal_run() {
    let mut s = Scratch::new();
    let text = ALL_FUNCTIONS.replace(".check t5 max=1.1m", ".check t5 max=1u");
    let path = s.write("fail.cir", &text);
    let (_, none) = same(&s, &path, &[], "fail");
    assert_eq!(none.code, 3);
    assert!(
        none.err.ends_with("error E1001: 1 of 2 checks failed\n"),
        "{}",
        none.err
    );
}

#[test]
fn r4_step_mc_and_wc_give_only_the_tables() {
    let mut s = Scratch::new();
    let step = s.write(
        "step.cir",
        "* step\n.param r=1k\nV1 in 0 pulse(0 5 0 1u 1u 1 2)\nR1 in out {r}\nC1 out 0 1u\n\
         .tran 10u 5m\n.step param r list 500 1k 2k\n.meas tran v1 find v(out) at=1m\n\
         .meas tran rise trig v(out) val=0.5 rise=1 targ v(out) val=4.5 rise=1\n\
         .check rise max=5m\n.end\n",
    );
    let tol = s.write(
        "tol.cir",
        "* tol\nV1 in 0 pulse(0 5 0 1u 1u 1 2)\nR1 in out 1k\nC1 out 0 1u\n.tol R1 5\n\
         .tol C1 10\n.tran 10u 5m\n.meas tran v1 find v(out) at=1m\n.check v1 min=3 max=4\n.end\n",
    );
    for args in [
        vec!["run", step.as_str()],
        vec!["run", tol.as_str(), "--mc", "20", "--seed", "7"],
        vec!["run", tol.as_str(), "--wc"],
    ] {
        let all = cli(&args);
        let mut none_args = args.clone();
        none_args.extend(["--record", "none"]);
        let none = cli(&none_args);
        assert!(!all.out.is_empty(), "the normal run writes the CSV");
        assert!(none.out.is_empty(), "{args:?}: no CSV with --record none");
        assert_eq!(none.code, all.code, "{args:?}");
        assert_eq!(none.err, all.err, "{args:?}");
        assert!(
            none.err
                .lines()
                .any(|l| l.starts_with("v1 ") || l.contains("| v1 ")),
            "{}",
            none.err
        );
    }
}

#[test]
fn r4_step_with_duty_fails_every_step_with_e1073() {
    let mut s = Scratch::new();
    let path = s.write(
        "stepduty.cir",
        "* step duty\n.param r=1k\nV1 in 0 pulse(0 5 0 1u 1u 0.2m 1m)\nR1 in out {r}\n\
         C1 out 0 1n\n.tran 10u 5m\n.step param r list 1k 2k\n.meas tran d duty v(out) val=2.5\n.end\n",
    );
    let r = cli(&["run", &path, "--record", "none"]);
    assert_eq!(r.code, 1, "{}", r.err);
    let line =
        format!("{path}:8: error E1073: .meas d: needs the whole run, not with --record none\n");
    assert_eq!(r.err.matches(&line).count(), 2, "{}", r.err);
    assert!(
        r.err
            .ends_with("lohuwika: error: .step: step 1, 2 failed\n"),
        "{}",
        r.err
    );
    assert!(r.out.is_empty());
}

#[test]
fn c3_duty_needs_the_whole_run_e1073() {
    let mut s = Scratch::new();
    let path = s.write(
        "duty.cir",
        "* duty\nV1 in 0 pulse(0 5 0 1u 1u 0.2m 1m)\nR1 in 0 1k\n.tran 10u 5m\n\
         .meas tran vmax max v(in)\n.meas tran d duty v(in) val=2.5\n.end\n",
    );
    let r = cli(&["run", "--record", "none", &path]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{path}:6: error E1073: .meas d: needs the whole run, not with --record none\n")
    );
    assert!(r.out.is_empty());
    // The same netlist runs normally.
    let r = cli(&["run", &path]);
    assert_eq!(r.code, 0, "{}", r.err);
}

#[test]
fn c4_record_none_with_output_is_e1074_and_writes_no_file() {
    let mut s = Scratch::new();
    let path = s.write("rc.cir", ALL_FUNCTIONS);
    let csv = s.path("x.csv");
    let csv = csv.to_string_lossy();
    for args in [
        vec!["run", "--record", "none", "-o", &csv, &path],
        vec![
            "run", &path, "--output", &csv, "--record", "none", "--format", "bin",
        ],
    ] {
        let r = cli(&args);
        assert_eq!(r.code, 2);
        assert_eq!(
            r.err,
            "lohuwika: error E1074: --record none writes no file\nRun 'lohuwika --help' for usage.\n"
        );
        assert!(r.out.is_empty());
        assert!(!Path::new(csv.as_ref()).exists(), "no file");
    }
}

#[test]
fn options_that_need_the_rows_are_usage_errors() {
    let mut s = Scratch::new();
    let path = s.write("rc.cir", ALL_FUNCTIONS);
    let file = s.path("f.txt");
    let file = file.to_string_lossy();
    for (extra, option) in [
        (vec!["--save", "v(out)"], "--save"),
        (vec!["--format", "csv"], "--format"),
        (vec!["--thin", "0.01"], "--thin"),
        (vec!["--op-out", &file], "--op-out"),
        (vec!["--cosim", &file], "--cosim"),
        (vec!["--power", &file], "--power"),
        (vec!["--reuse", &file], "--reuse"),
    ] {
        let mut args = vec!["run", &path, "--record", "none"];
        args.extend(extra);
        let r = cli(&args);
        assert_eq!(r.code, 2, "{option}");
        assert_eq!(
            r.err,
            format!(
                "lohuwika: error: {option} cannot be used with --record none\nRun 'lohuwika --help' for usage.\n"
            )
        );
        assert!(!Path::new(file.as_ref()).exists());
    }
    // TC-195-1: `checks` is a value since LoHuWiKa#195.
    // TC-197-1: the message lists `on-fail` and `pre-post` too since LoHuWiKa#197.
    for bad in ["check", "None", ""] {
        let r = cli(&["run", &path, "--record", bad]);
        assert_eq!(r.code, 2);
        assert_eq!(
            r.err,
            "lohuwika: error: option --record needs all, none, checks, on-fail or pre-post=<x>,<y>\nRun 'lohuwika --help' for usage.\n"
        );
    }
    let r = cli(&["run", &path, "--record"]);
    assert_eq!(r.code, 2);
    assert!(r.err.starts_with(
        "lohuwika: error: option --record needs all, none, checks, on-fail or pre-post=<x>,<y>\n"
    ));
}

/// Cleanup 209: `--digits` and `--events`, the two options of the list in `run_command` that
/// `options_that_need_the_rows_are_usage_errors` does not name.
#[test]
fn digits_and_events_are_usage_errors_with_record_none() {
    let mut s = Scratch::new();
    let path = s.write("rc.cir", ALL_FUNCTIONS);
    let file = s.path("events.txt");
    let file = file.to_string_lossy();
    for (extra, option) in [
        (vec!["--digits", "8"], "--digits"),
        (vec!["--events", &file], "--events"),
    ] {
        let mut args = vec!["run", &path, "--record", "none"];
        args.extend(extra);
        let r = cli(&args);
        assert_eq!(r.code, 2, "{option}");
        assert_eq!(
            r.err,
            format!(
                "lohuwika: error: {option} cannot be used with --record none\n\
                 Run 'lohuwika --help' for usage.\n"
            )
        );
        assert!(r.out.is_empty(), "{option}");
        assert!(!Path::new(file.as_ref()).exists());
    }
    // Positive: the same `--digits` is fine with `--record all`.
    let bin = s.path("rc.bin");
    let bin = bin.to_string_lossy();
    let r = cli(&[
        "run", &path, "--record", "all", "--format", "bin", "--digits", "8", "-o", &bin,
    ]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(Path::new(bin.as_ref()).is_file());
    let _ = std::fs::remove_file(bin.as_ref());
}

/// Cleanup 209: `--cache` with `--record none` says that the cache is off and stores nothing;
/// the rest of standard error and the exit code are those of `--record none` alone.
#[test]
fn cache_is_off_with_record_none() {
    let mut s = Scratch::new();
    let path = s.write("rc.cir", ALL_FUNCTIONS);
    s.write(
        "rc.lohuwika.toml",
        "[simulation]\ncache_min_seconds = 0\ncache_dir = \"cache\"\n",
    );
    let plain = cli(&["run", &path, "--record", "none"]);
    let cached = cli(&["run", &path, "--record", "none", "--cache"]);
    assert_eq!(cached.code, plain.code, "{}", cached.err);
    assert_eq!(
        cached.err,
        format!("cache: off for --record none\n{}", plain.err)
    );
    assert!(cached.out.is_empty());
    assert!(!s.path("cache").exists(), "no cache folder");
    // Negative check of the check: a normal run with `--cache` does store.
    let stored = cli(&["run", &path, "--cache"]);
    assert_eq!(stored.code, 0, "{}", stored.err);
    assert!(s.path("cache").is_dir());
    let _ = std::fs::remove_dir_all(s.path("cache"));
}

#[test]
fn record_all_is_the_default_byte_for_byte() {
    let mut s = Scratch::new();
    let path = s.write("rc.cir", ALL_FUNCTIONS);
    let (a, b) = (
        cli(&["run", &path]),
        cli(&["run", &path, "--record", "all"]),
    );
    assert_eq!((a.code, &a.out, &a.err), (b.code, &b.out, &b.err));
    assert!(a.out.starts_with("time,"));
}

#[test]
fn no_meas_gives_no_output_and_exit_0() {
    let mut s = Scratch::new();
    let path = s.write(
        "plain.cir",
        "* plain\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 1m\n.end\n",
    );
    let r = cli(&["run", &path, "--record", "none"]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    // A simulation that fails still fails.
    let bad = s.write("bad.cir", "* bad\nV1 a 0 1\nV2 a 0 2\n.tran 1u 1m\n.end\n");
    let (all, none) = (cli(&["run", &bad]), cli(&["run", &bad, "--record", "none"]));
    assert_eq!(all.code, 1, "{}", all.err);
    assert_eq!((none.code, &none.err), (all.code, &all.err));
}

/// Release build, median of 3 runs: 3.9 s (2026-12-21, machine shared with 2 builds).
#[cfg(any(target_os = "linux", windows))]
mod speed_medium {
    use super::*;
    use support::binary;

    /// Peak RSS of `lohuwika run <args> --timing` (lowest of 3 runs: other processes only add).
    fn peak_rss(dir: &str, args: &[&str]) -> u64 {
        (0..3)
            .map(|_| {
                let mut a = args.to_vec();
                a.push("--timing");
                let (code, _, err) = binary(dir, &a);
                assert_eq!(code, 0, "{err}");
                let line = err.lines().last().expect("timing line");
                let v: Value = serde_json::from_str(line).expect("timing JSON");
                v["peak_rss_bytes"].as_u64().expect("peak RSS")
            })
            .min()
            .expect("3 runs")
    }

    #[test]
    fn c2_peak_rss_does_not_grow_with_the_simulated_time() {
        let mut s = Scratch::new();
        let rc = |stop: &str| {
            format!(
                "* RC, square wave\nV1 in 0 pulse(0 5 0 1u 1u 0.5m 1m)\nR1 in out 1k\nC1 out 0 100n\n\
                 .tran 1u {stop}\n.meas tran vmax max v(out)\n\
                 .meas tran tr trig v(out) val=1 rise=100 targ v(out) val=4 rise=100\n.end\n"
            )
        };
        let (t, t4) = (s.write("t.cir", &rc("0.25")), s.write("t4.cir", &rc("1")));
        let dir = std::env::temp_dir().to_string_lossy().into_owned();
        let (none_t, none_t4) = (
            peak_rss(&dir, &["run", &t, "--record", "none"]),
            peak_rss(&dir, &["run", &t4, "--record", "none"]),
        );
        assert!(
            none_t4 * 10 <= none_t * 11,
            "RSS(4T) {none_t4} > 1.1 RSS(T) {none_t}"
        );
        // The check finds a run that keeps the rows: the normal run grows.
        let (all_t, all_t4) = (
            peak_rss(&dir, &["run", &t, "-o", &s.path("t.csv").to_string_lossy()]),
            peak_rss(
                &dir,
                &["run", &t4, "-o", &s.path("t4.csv").to_string_lossy()],
            ),
        );
        let _ = std::fs::remove_file(s.path("t.csv"));
        let _ = std::fs::remove_file(s.path("t4.csv"));
        assert!(all_t4 * 10 > all_t * 11, "normal run: {all_t4} vs {all_t}");
    }

    #[test]
    fn c1_every_measurement_netlist_gives_the_same_bits() {
        let s = Scratch::new();
        let mut files = Vec::new();
        netlists(&Path::new(ROOT).join("examples"), &mut files);
        netlists(
            Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data")),
            &mut files,
        );
        assert!(files.len() >= 20, "{files:?}");
        let mut compared = 0;
        for (k, f) in files.iter().enumerate() {
            let path = f.to_string_lossy();
            let text = std::fs::read_to_string(f).expect("netlist");
            if let Some((line, name)) = duty_line(&text) {
                // C3 for every netlist with duty: refused before the run.
                let r = cli(&["run", "--record", "none", &path]);
                assert_eq!(r.code, 1, "{path}: {}", r.err);
                let want = format!(
                    "{path}:{line}: error E1073: .meas {name}: needs the whole run, not with --record none\n"
                );
                assert!(r.err.ends_with(&want), "{path}: {}", r.err);
                assert!(r.out.is_empty());
                continue;
            }
            let (all, _) = same(&s, &path, &[], &format!("f{k}"));
            if all.code != 1 {
                compared += 1;
            }
        }
        assert!(compared >= 12, "only {compared} netlists ran");
    }
}

#[test]
fn help_and_docs_name_the_mode_and_the_codes() {
    let r = cli(&["--help"]);
    assert!(r.out.contains("--record all|none"), "{}", r.out);
    let doc = std::fs::read_to_string(DOC).expect("measurements.md");
    let missing = |d: &str| -> Vec<&str> {
        ["E1073", "E1074"]
            .into_iter()
            .filter(|c| !d.contains(&format!("| {c} |")))
            .collect()
    };
    assert_eq!(missing(&doc), Vec::<&str>::new());
    assert_eq!(missing(&doc.replace("| E1074 |", "| E1074x |")), ["E1074"]);
    assert!(doc.contains("--record none"));
}
