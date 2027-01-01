// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#199: RAM budget, one file per run and `--timing` with `.step`, `--mc`, `--wc`.

mod support;

use std::path::Path;

use support::{binary, cli, Run, Scratch, ROOT};

const NOTICE: &str = "notice: --jobs 1 because of --max-ram\n";

fn rc(extra: &str) -> String {
    format!("t\n.param r=1k\nV1 a 0 PULSE(0 1 0 1u 1u 1m 2m)\nR1 a b {{r}}\nC1 b 0 100n\n{extra}")
}

fn run(net: &str, args: &[&str]) -> Run {
    cli(&[&["run", net], args].concat())
}

fn path(s: &Scratch, name: &str) -> String {
    s.path(name).to_string_lossy().into_owned()
}

/// `-o` value of a folder.
fn folder(s: &Scratch, name: &str) -> String {
    path(s, name) + "/"
}

fn read(dir: &str, file: &str) -> String {
    let path = Path::new(dir).join(file);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// Names of the files in `dir`, sorted.
fn files(dir: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .expect("folder")
        .map(|f| f.expect("file").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The file of run `k` as cut out of the single CSV with `front` columns in front.
fn cut(csv: &str, k: usize, front: usize) -> String {
    let rest = |l: &str| l.splitn(front + 1, ',').last().expect("cells").to_owned() + "\n";
    let mut lines = csv.lines();
    let mut out = rest(lines.next().expect("header"));
    let mine = lines.filter(|l| l.split(',').next() == Some(&k.to_string()));
    out.extend(mine.map(rest));
    out
}

fn records(err: &str) -> Vec<serde_json::Value> {
    err.lines()
        .filter(|l| l.starts_with('{'))
        .map(|l| serde_json::from_str(l).expect("JSON"))
        .collect()
}

/// R1, R4, C1, C5: 8 results of more than 9 MB each, a budget for 4 of them. Needs less
/// memory than all results, same output.
#[test]
fn c1_c5_the_budget_limits_the_runs_at_once() {
    let mut s = Scratch::new();
    let net = s.write(
        "big.cir",
        &rc(".tran 1u 300m 0 1u\n.step param r list 1k 2k 3k 4k 5k 6k 7k 8k\n"),
    );
    let mut csv = Vec::new();
    for (name, args) in [
        ("one.csv", &["--jobs", "1"][..]),
        ("many.csv", &["--jobs", "8", "--max-ram", "40M", "--timing"]),
    ] {
        let out = path(&s, name);
        let all = [&["run", &net, "-o", &out], args].concat();
        let (code, _, err) = binary(ROOT, &all);
        assert_eq!(code, 0, "{err}");
        assert!(!err.contains("notice"), "{err}");
        csv.push(std::fs::read(&out).expect("csv"));
        if let Some(sum) = records(&err).last() {
            let table = sum["samples"].as_u64().expect("rows") * 4 * 8;
            assert!(table > 70_000_000, "{table}");
            if let Some(peak) = sum["peak_rss_bytes"].as_u64() {
                // 40 MiB + 10 %, and at most 20 MiB for the program and its buffers.
                assert!(peak <= 64 << 20, "{peak}");
            }
        }
    }
    assert!(csv[0] == csv[1], "output differs");
}

/// R2, C2: `<dir>/<run>.csv` is the CSV of a single run.
#[test]
fn c2_one_file_per_run() {
    let mut s = Scratch::new();
    let net = s.write("mc.cir", &rc(".tran 10u 2m\n.tol R 5\n"));
    let single = run(&net, &["--mc", "5", "--seed", "1"]);
    assert_eq!(single.code, 0, "{}", single.err);
    let dir = folder(&s, "new/out");
    let r = run(&net, &["--mc", "5", "--seed", "1", "-o", &dir]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert_eq!(files(&dir), ["1.csv", "2.csv", "3.csv", "4.csv", "5.csv"]);
    // In front in the single CSV: `run`, `r1` and `c1` (default tolerance).
    for k in 1..=5 {
        assert_eq!(read(&dir, &format!("{k}.csv")), cut(&single.out, k, 3));
        // The files do not have the values of the run: they are on standard error.
        assert!(r.err.contains(&format!("run {k}/5: r1=")), "{}", r.err);
    }

    let net = s.write("s.cir", &rc(".tran 10u 2m\n.step param r list 1k 2k\n"));
    let single = run(&net, &[]);
    let r = run(&net, &["-o", &dir, "--jobs", "2"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(read(&dir, "2.csv"), cut(&single.out, 2, 2));
    // Files of other runs stay.
    assert_eq!(files(&dir).len(), 5);
}

/// The binary file of a run converts to its CSV.
#[test]
fn c2_binary_files_per_run() {
    let mut s = Scratch::new();
    let net = s.write("s.cir", &rc(".tran 10u 2m\n.step param r list 1k 2k\n"));
    let single = run(&net, &[]);
    let dir = folder(&s, "bin");
    let r = run(&net, &["-o", &dir, "--format", "bin"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(files(&dir), ["1.bin", "2.bin"]);
    let csv = cli(&["convert", &format!("{dir}2.bin")]);
    assert_eq!((csv.code, csv.out), (0, cut(&single.out, 2, 2)));
}

/// A failed run: its error line instead of rows, or no binary file, also not an old one.
#[test]
fn a_failed_run_leaves_no_rows() {
    let mut s = Scratch::new();
    let net = s.write(
        "s.cir",
        &rc(".tran 10u 2m\n.step param r list 1k -1 2k\nR2 b 0 {sqrt(r)}\n"),
    );
    let dir = folder(&s, "f");
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(Path::new(&dir).join("2.bin"), "old").expect("old file");
    let r = run(&net, &["-o", &dir]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(r.err.contains("step 2 failed"), "{}", r.err);
    let line = read(&dir, "2.csv");
    assert!(
        line.starts_with("step 2: error ") && line.lines().count() == 1,
        "{line}"
    );
    assert!(read(&dir, "3.csv").starts_with("time,v(a),v(b),i(v1)\n"));
    let r = run(&net, &["-o", &dir, "--format", "bin"]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert_eq!(files(&dir), ["1.bin", "1.csv", "2.csv", "3.bin", "3.csv"]);
}

/// C4: the folder is a file. Nothing runs, the file stays.
#[test]
fn c4_a_file_in_place_of_the_folder_is_an_error() {
    let mut s = Scratch::new();
    let net = s.write("s.cir", &rc(".tran 10u 2m\n.step param r list 1k 2k\n"));
    let file = s.write("out", "keep");
    let dir = file.clone() + "/";
    let r = run(&net, &["-o", &dir]);
    let error = format!("lohuwika: error: cannot write '{dir}'\n");
    assert_eq!((r.code, r.err), (1, error));
    assert_eq!(std::fs::read_to_string(&file).expect("file"), "keep");
    // Without several runs `-o` needs a file.
    let net = s.write("one.cir", &rc(".tran 10u 2m\n"));
    let dir = folder(&s, "none");
    let r = run(&net, &["-o", &dir]);
    let error = format!("lohuwika: error: cannot write '{dir}'\n");
    assert_eq!(r.code, 1);
    assert!(r.err.ends_with(&error), "{}", r.err);
}

/// R3, C3: a record per run and the sum.
#[test]
fn c3_timing_gives_a_record_per_run_and_the_sum() {
    let mut s = Scratch::new();
    let net = s.write("s.cir", &rc(".tran 10u 2m\n.tol R 5\n"));
    let steps = s.write("t.cir", &rc(".tran 10u 2m\n.step param r list 1k 2k 3k\n"));
    for (net, args) in [
        (&steps, &["--timing"][..]),
        (&steps, &["--timing", "--record", "none", "--jobs", "1"]),
        (&net, &["--timing", "--mc", "3"]),
    ] {
        let r = run(net, args);
        assert_eq!(r.code, 0, "{}", r.err);
        let all = records(&r.err);
        assert_eq!(all.len(), 4, "{args:?}: {}", r.err);
        let (sum, runs) = all.split_last().expect("records");
        for (k, t) in runs.iter().enumerate() {
            assert_eq!(
                (t["run"].as_u64(), t.get("runs")),
                (Some(k as u64 + 1), None)
            );
            assert!(t["samples"].as_u64() > Some(100), "{t}");
        }
        assert_eq!((sum["runs"].as_u64(), sum.get("run")), (Some(3), None));
        for key in ["samples", "accepted", "newton_iterations"] {
            let total: u64 = runs.iter().filter_map(|t| t[key].as_u64()).sum();
            assert_eq!(sum[key].as_u64(), Some(total), "{key}");
        }
        let solve: f64 = runs.iter().filter_map(|t| t["solve_s"].as_f64()).sum();
        assert!((sum["solve_s"].as_f64().expect("s") - solve).abs() < 1e-6);
    }
}

/// C7: a single run has one record without the keys of many runs.
#[test]
fn c7_a_single_run_has_one_record() {
    let mut s = Scratch::new();
    let net = s.write("one.cir", &rc(".tran 10u 2m\n"));
    let all = records(&run(&net, &["--timing"]).err);
    assert_eq!(all.len(), 1);
    assert_eq!((all[0].get("run"), all[0].get("runs")), (None, None));
}

/// C6, C8: the notice only when one result alone is larger than the budget.
#[test]
fn c6_c8_notice_only_for_a_budget_below_one_result() {
    let mut s = Scratch::new();
    let net = s.write("s.cir", &rc(".tran 10u 2m\n.step param r list 1k 2k 3k\n"));
    let full = run(&net, &["--jobs", "1"]);
    let notices = |ram: &str, jobs: &str| {
        let r = run(&net, &["--jobs", jobs, "--max-ram", ram]);
        assert_eq!((r.code, r.out == full.out), (0, true), "{}", r.err);
        r.err.matches(NOTICE).count()
    };
    assert_eq!(notices("1K", "3"), 1);
    assert_eq!(notices("1K", "1"), 0);
    assert_eq!(notices("1G", "3"), 0);
}

#[test]
fn help_and_docs_name_the_folder_and_the_records() {
    let help = cli(&["--help"]).out;
    assert!(help.contains("<dir>/"), "{help}");
    for (doc, words) in [
        (
            "docs/api/step.md",
            &["<dir>/", "--max-ram", NOTICE.trim_end()][..],
        ),
        ("docs/api/timing.md", &["`run`", "`runs`"]),
    ] {
        let (text, base) = support::repo_doc(doc);
        for word in words {
            assert!(text.contains(word), "{doc}: {word}");
        }
        assert_eq!(support::broken_links(&text, &base), Vec::<String>::new());
    }
}

/// LoHuWiKa#305: the memory of written results is not kept by the threads that made them.
mod speed_medium {
    use super::*;

    /// 16 results of more than 9 MB each.
    const STEPS: &str =
        ".tran 1u 300m 0 1u\n.step param r list 1k 2k 3k 4k 5k 6k 7k 8k 9k 10k 11k 12k 13k 14k 15k 16k\n";

    /// R2: a budget for one result; the runs take turns on 4 threads. Without the fix the
    /// peak is 42 MiB to 54 MiB.
    #[test]
    fn written_results_leave_the_memory() {
        let mut s = Scratch::new();
        let net = s.write("big.cir", &rc(STEPS));
        // `Scratch` removes the files it has written.
        let out = s.write("out.csv", "");
        let args = ["--jobs", "4", "--max-ram", "10.5M", "--timing"];
        let (code, _, err) = binary(ROOT, &[&["run", &net, "-o", &out], &args[..]].concat());
        assert_eq!(code, 0, "{err}");
        assert!(!err.contains("notice"), "{err}");
        let all = records(&err);
        let sum = all.last().expect("sum");
        assert!(sum["samples"].as_u64() > Some(4_800_000), "{sum}");
        if let Some(peak) = sum["peak_rss_bytes"].as_u64() {
            // As in C1: budget + 10 %, and at most 20 MiB for the program and its buffers.
            assert!(peak * 100 <= (1155 + 2000) << 20, "{peak}");
        }
    }

    /// C2: nobody reads the output. A budget for all results exceeds the limit of C1, a
    /// budget for 4 does not.
    #[test]
    #[cfg(target_os = "linux")]
    fn waiting_results_stay_in_the_budget() {
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let mut s = Scratch::new();
        let net = s.write("big.cir", &rc(STEPS));
        // Peak memory in bytes once it is above `limit`, or when it has not grown for 5 s.
        let peak = |ram: &str, limit: u64| {
            let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
                .args(["run", &net, "--jobs", "8", "--max-ram", ram])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("run lohuwika binary");
            let status = format!("/proc/{}/status", child.id());
            let (mut top, mut since) = (0, Instant::now());
            while top <= limit && since.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(20));
                let text = std::fs::read_to_string(&status).expect("status");
                let line = text.lines().find(|l| l.starts_with("VmHWM:"));
                let kib = line.and_then(|l| l.split_whitespace().nth(1)?.parse().ok());
                let now = kib.unwrap_or(0_u64) * 1024;
                if now > top {
                    (top, since) = (now, Instant::now());
                }
            }
            child.kill().expect("kill");
            child.wait().expect("end");
            top
        };
        let limit = 64 << 20;
        let all = peak("400M", limit);
        assert!(all > limit, "{all}");
        let four = peak("40M", limit);
        // At least 3 results are there: the budget is used.
        assert!(four > 30 << 20 && four <= limit, "{four}");
    }
}

/// LoHuWiKa#367 C1, C2: options that many runs do not use are refused before anything is written.
#[test]
fn t367_unused_options_are_refused() {
    let mut s = Scratch::new();
    let plain = s.write("n.cir", &rc(".tran 10u 2m\n"));
    let step = s.write("step.cir", &rc(".tran 10u 2m\n.step param r 1 2 1\n"));
    let out = path(&s, "out.csv");
    for option in [
        &["--ac-format", "ri"][..],
        &["--noise-detail"],
        &["--strict"],
    ] {
        for (net, many, what) in [
            (&plain, &["--mc", "2", "--seed", "1"][..], "--mc"),
            (&plain, &["--wc"], "--wc"),
            (&step, &[], ".step"),
        ] {
            let r = cli(&[&["run", net, "-o", &out], many, option].concat());
            let want = format!(
                "lohuwika: error: {} cannot be used with {what}\nRun 'lohuwika --help' for usage.\n",
                option[0]
            );
            assert_eq!((r.code, r.out.as_str(), r.err), (2, "", want));
            assert!(!std::path::Path::new(&out).exists());
        }
    }
    // A single run still takes --strict.
    let r = cli(&["run", &plain, "-o", &out, "--strict"]);
    assert_eq!(r.code, 0, "{}", r.err);
}
