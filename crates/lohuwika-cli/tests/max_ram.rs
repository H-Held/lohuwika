// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#194: RAM budget of the results, `run --max-ram` and `max_ram` in the project file.

mod support;

use serde_json::Value;
use support::{cli, Scratch};

/// Pulse into an RC low pass, steps of at most 1 ns: about 300 000 rows of 3 values (7.2 MB),
/// 7 blocks of results.
const RC: &str = "* rc\nV1 in 0 PULSE(0 1 1u 1n 1n 5u 10u)\nR1 in out 1k\nC1 out 0 1n\n\
                  .tran 1n 300u 0 1n\n.end\n";

const E1070: &str = "lohuwika: error E1070: --max-ram needs a size like 512M or 8G, or auto\n\
                     Run 'lohuwika --help' for usage.\n";

/// The `--timing` line of a run.
fn timing(err: &str) -> Value {
    let line = err.lines().last().unwrap_or_default();
    serde_json::from_str(line).unwrap_or_else(|e| panic!("{e}: {err}"))
}

#[test]
fn a_small_budget_spills_and_gives_the_same_csv() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    let plain = cli(&["run", "--timing", &n]);
    let small = cli(&["run", "--timing", "--max-ram", "1M", &n]);
    assert_eq!((plain.code, small.code), (0, 0), "{}", small.err);
    assert!(plain.out.lines().count() > 300_000);
    assert!(plain.out == small.out, "CSV differs with --max-ram 1M");
    let (p, m) = (timing(&plain.err), timing(&small.err));
    assert_eq!(p["spilled_bytes"], 0, "{p}");
    assert_eq!(p["ram_budget"], "auto", "{p}");
    assert_eq!(m["ram_budget"], "max-ram", "{m}");
    assert_eq!(m["ram_budget_bytes"], 1 << 20, "{m}");
    // All blocks except the last one leave the RAM, packed.
    let spilled = m["spilled_bytes"].as_u64().expect("spilled_bytes");
    assert!(spilled > 1 << 20 && spilled < 7_200_000, "{m}");
    if cfg!(any(windows, target_os = "linux")) {
        let free = p["ram_free_bytes"].as_u64().expect("free RAM known");
        let budget = p["ram_budget_bytes"].as_u64().expect("budget known");
        // 60 % of the free room (plus results in RAM: none after the run, but other tests of
        // this process may hold some, and the free room changes between the two reads).
        assert!(budget > 0 && budget < free, "{p}");
    }
}

#[test]
fn a_large_budget_keeps_the_results_in_ram() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    let r = cli(&["run", "--timing", "--max-ram", "1T", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v = timing(&r.err);
    assert_eq!(v["spilled_bytes"], 0, "{v}");
    assert_eq!(v["ram_budget_bytes"], 1_u64 << 40, "{v}");
}

#[test]
fn a_budget_below_one_block_spills_at_once_without_error() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    let plain = cli(&["run", &n]);
    let tiny = cli(&["run", "--timing", "--max-ram", "1", &n]);
    assert_eq!(tiny.code, 0, "{}", tiny.err);
    assert_eq!(
        tiny.err.lines().count(),
        1,
        "only the timing line: {}",
        tiny.err
    );
    assert!(plain.out == tiny.out, "CSV differs with --max-ram 1");
    assert!(timing(&tiny.err)["spilled_bytes"].as_u64() > Some(1 << 20));
}

#[test]
fn packed_file_is_the_same_with_a_small_budget() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    let (a, b) = (s.write("a.bin", ""), s.write("b.bin", ""));
    assert_eq!(cli(&["run", "--format", "bin", "-o", &a, &n]).code, 0);
    let r = cli(&["run", "--format", "bin", "--max-ram", "1M", "-o", &b, &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    // The files hold the solve time (LoHuWiKa#166): compare the rows.
    let (ca, cb) = (cli(&["convert", &a]), cli(&["convert", &b]));
    assert_eq!((ca.code, cb.code), (0, 0));
    assert!(ca.out.lines().count() > 300_000);
    assert!(ca.out == cb.out, "rows of the bin files differ");
}

#[test]
fn invalid_sizes_give_e1070() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    for bad in ["0", "-1", "8X", "1.5.0G", "auto8", ""] {
        let r = cli(&["run", "--max-ram", bad, &n]);
        assert_eq!(r.code, 2, "{bad:?}");
        assert_eq!(r.err, E1070, "{bad:?}");
        assert!(r.out.is_empty(), "{bad:?}");
    }
    let r = cli(&["run", &n, "--max-ram"]);
    assert_eq!((r.code, r.err.as_str()), (2, E1070));
}

#[test]
fn project_file_sets_the_budget_and_the_option_wins() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    let plain = cli(&["run", &n]);
    for value in ["\"1M\"", "1048576"] {
        s.write(
            "rc.lohuwika.toml",
            &format!("[simulation]\nmax_ram = {value}\n"),
        );
        let r = cli(&["run", "--timing", &n]);
        assert_eq!(r.code, 0, "{}", r.err);
        let v = timing(&r.err);
        assert_eq!(v["ram_budget_bytes"], 1 << 20, "{value}: {v}");
        assert!(v["spilled_bytes"].as_u64() > Some(0), "{value}: {v}");
        assert!(plain.out == r.out, "{value}: CSV differs");
    }
    let r = cli(&["run", "--timing", "--max-ram", "auto", &n]);
    let v = timing(&r.err);
    assert_eq!(
        (v["ram_budget"].as_str(), &v["spilled_bytes"]),
        (Some("auto"), &Value::from(0))
    );
    let r = cli(&["run", "--timing", "--max-ram", "2M", &n]);
    assert_eq!(timing(&r.err)["ram_budget_bytes"], 2 << 20);
}

#[test]
fn invalid_project_values_are_usage_errors() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", RC);
    let project = s.path("rc.lohuwika.toml").display().to_string();
    for value in ["\"8X\"", "0", "-1", "true", "\"0M\""] {
        s.write(
            "rc.lohuwika.toml",
            &format!("[simulation]\nmax_ram = {value}\n"),
        );
        let r = cli(&["run", &n]);
        assert_eq!(r.code, 2, "{value}: {}", r.err);
        assert_eq!(
            r.err,
            format!(
                "lohuwika: error: {project}:2: max_ram needs a size like 512M or 8G, or auto\n\
                 Run 'lohuwika --help' for usage.\n"
            ),
            "{value}"
        );
        assert!(r.out.is_empty(), "{value}");
    }
}

#[test]
fn steps_with_a_small_budget_give_the_same_csv() {
    let mut s = Scratch::new();
    let stepped = RC.replace(
        "R1 in out 1k",
        "R1 in out {r}\n.param r=1k\n.step param r list 1k 2k 3k",
    );
    let n = s.write("step.cir", &stepped);
    let plain = cli(&["run", "--jobs", "3", &n]);
    let small = cli(&["run", "--jobs", "3", "--max-ram", "1M", &n]);
    assert_eq!((plain.code, small.code), (0, 0), "{}", small.err);
    assert!(plain.out.lines().count() > 3 * 300_000);
    assert!(plain.out == small.out, "step CSV differs with --max-ram 1M");
    let bad = cli(&["run", "--jobs", "3", "--max-ram", "8X", &n]);
    assert_eq!((bad.code, bad.err.as_str()), (2, E1070));
}
