// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Differential test against the C++ reference tool. Not run by default:
//!
//!   LOHUWIKA_LIBCHECK_CPP=<path to lohuwika-libcheck.exe> \
//!     cargo test -p lohuwika-libcheck --test differential -- --ignored --nocapture
//!
//! Every fixture of library/tests, except the lines of `differential_skip.txt`
//! (LoHuWiKa#215), is checked in text and JSON mode, with and
//! without --deny-warnings; stdout, stderr and the exit code must match byte
//! by byte. Merge outputs (library.toml, MERGE_REPORT.json and the copied
//! parts) must match too.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{library_dir, scratch_dir};

fn run_tool(exe: &str, args: &[String]) -> Output {
    Command::new(exe)
        .current_dir(library_dir())
        .args(args)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {exe}: {e}"))
}

/// Files below `dir` as (relative path, bytes), sorted.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(base, &p, out);
            } else if let Ok(bytes) = std::fs::read(&p) {
                let rel = p
                    .strip_prefix(base)
                    .unwrap_or(&p)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((rel, bytes));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// Names of the fixtures: valid entries and invalid `.expected` targets.
fn fixture_args() -> Vec<(String, Vec<String>)> {
    let lib = library_dir();
    let mut targets: Vec<(String, String)> = Vec::new();
    for e in std::fs::read_dir(lib.join("tests/valid"))
        .expect("tests/valid")
        .flatten()
    {
        let name = e.file_name().to_string_lossy().into_owned();
        let is_dir = e.file_type().is_ok_and(|t| t.is_dir());
        if name.ends_with(".toml") || (is_dir && name != "data") {
            targets.push((format!("valid {name}"), format!("tests/valid/{name}")));
        }
    }
    for e in std::fs::read_dir(lib.join("tests/invalid"))
        .expect("tests/invalid")
        .flatten()
    {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(stem) = name.strip_suffix(".expected") {
            let file = format!("tests/invalid/{stem}.toml");
            let target = if lib.join(&file).is_file() {
                file
            } else {
                format!("tests/invalid/{stem}")
            };
            targets.push((format!("invalid {stem}"), target));
        }
    }
    targets.sort();
    let mut cases = Vec::new();
    for (label, target) in targets {
        cases.push((label.clone(), vec!["check".into(), target.clone()]));
        cases.push((
            label.clone(),
            vec!["check".into(), "--deny-warnings".into(), target.clone()],
        ));
        cases.push((
            label.clone(),
            vec!["check".into(), "--format=json".into(), target.clone()],
        ));
        cases.push((
            label,
            vec![
                "check".into(),
                "--deny-warnings".into(),
                "--format=json".into(),
                target,
            ],
        ));
    }
    cases.push((
        "library".into(),
        vec!["check".into(), "--deny-warnings".into(), "library".into()],
    ));
    cases.push((
        "library .".into(),
        vec!["check".into(), "--deny-warnings".into(), ".".into()],
    ));
    cases.push((
        "library json".into(),
        vec![
            "check".into(),
            "--deny-warnings".into(),
            "--format=json".into(),
            ".".into(),
        ],
    ));
    for (label, args) in [
        ("codes", vec!["codes"]),
        ("codes json", vec!["codes", "--format=json"]),
        ("selftest", vec!["selftest"]),
        ("explain", vec!["explain", "E0004"]),
        ("explain unknown", vec!["explain", "E9999"]),
        ("usage", vec!["chekc"]),
    ] {
        cases.push((label.into(), args.into_iter().map(String::from).collect()));
    }
    cases
}

/// Left out cases: fixture path below library/tests or case label, and the reason.
fn skipped() -> Vec<(String, String)> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/differential_skip.txt");
    let text = std::fs::read_to_string(path).expect("skip list");
    text.lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let (case, reason) = l.split_once('|').expect("`<case> | <reason>`");
            (case.trim().to_owned(), reason.trim().to_owned())
        })
        .collect()
}

/// True when `case` names this run: its label or its fixture file.
fn names(case: &str, label: &str, args: &[String]) -> bool {
    case == label || args.last() == Some(&format!("tests/{case}"))
}

/// Every left out case exists and has a reason; most cases stay in.
#[test]
fn skip_list_is_valid() {
    let (cases, skip) = (fixture_args(), skipped());
    for (case, reason) in &skip {
        assert!(!reason.is_empty(), "{case}: no reason");
        assert!(
            cases.iter().any(|(l, a)| names(case, l, a)),
            "no such case: {case}"
        );
    }
    let left_out = |(l, a): &&(String, Vec<String>)| skip.iter().any(|(c, _)| names(c, l, a));
    let out = cases.iter().filter(left_out).count();
    assert!(out * 4 < cases.len(), "{out} of {} left out", cases.len());
}

#[test]
#[ignore = "needs LOHUWIKA_LIBCHECK_CPP (path to the C++ lohuwika-libcheck)"]
fn differential_against_cpp_reference() {
    let Ok(cpp) = std::env::var("LOHUWIKA_LIBCHECK_CPP") else {
        panic!("set LOHUWIKA_LIBCHECK_CPP to the path of the C++ lohuwika-libcheck executable");
    };
    let rust = common::tool();
    let mut compared = 0usize;
    let mut differences: Vec<String> = Vec::new();
    let skip = skipped();
    for (label, args) in fixture_args() {
        if skip.iter().any(|(case, _)| names(case, &label, &args)) {
            continue;
        }
        let c = run_tool(&cpp, &args);
        let r = run_tool(rust, &args);
        compared += 1;
        if c.stdout != r.stdout || c.stderr != r.stderr || c.status.code() != r.status.code() {
            differences.push(format!("{label}: {args:?}"));
        }
    }

    // merge: stdout, stderr, exit code and the written files
    let merges: Vec<Vec<&str>> = vec![
        vec![
            "merge",
            "--force",
            "-o",
            "OUT",
            "tests/merge/base",
            "tests/merge/vendor",
        ],
        vec![
            "merge",
            "--force",
            "-o",
            "OUT",
            "tests/merge/base",
            "tests/merge/conflict",
        ],
        vec![
            "merge",
            "--force",
            "--on-conflict=last",
            "-o",
            "OUT",
            "tests/merge/base",
            "tests/merge/conflict",
        ],
        vec![
            "merge",
            "--format=json",
            "--force",
            "-o",
            "OUT",
            "tests/merge/base",
            "tests/merge/vendor",
        ],
        vec![
            "merge",
            "--force",
            "-o",
            "OUT",
            "tests/invalid/W0124_identical_part/base",
            "tests/invalid/W0124_identical_part",
        ],
    ];
    for (i, m) in merges.iter().enumerate() {
        let cdir = scratch_dir(&format!("diff-merge-cpp-{i}"));
        let rdir = scratch_dir(&format!("diff-merge-rs-{i}"));
        let cargs: Vec<String> = m
            .iter()
            .map(|a| {
                if *a == "OUT" {
                    cdir.to_string_lossy().into_owned()
                } else {
                    a.to_string()
                }
            })
            .collect();
        let rargs: Vec<String> = m
            .iter()
            .map(|a| {
                if *a == "OUT" {
                    rdir.to_string_lossy().into_owned()
                } else {
                    a.to_string()
                }
            })
            .collect();
        let c = run_tool(&cpp, &cargs);
        let r = run_tool(rust, &rargs);
        compared += 1;
        // The output directories differ between the two runs, so they are
        // replaced by a placeholder in the messages.
        let norm = |b: &[u8], d: &Path| {
            let native = d.to_string_lossy().into_owned();
            String::from_utf8_lossy(b)
                .replace(&native.replace('\\', "/"), "OUT")
                .replace(&native, "OUT")
        };
        let same_text = norm(&c.stdout, &cdir) == norm(&r.stdout, &rdir)
            && norm(&c.stderr, &cdir) == norm(&r.stderr, &rdir);
        let same_rc = c.status.code() == r.status.code();
        let files_c = tree(&cdir);
        let files_r = tree(&rdir);
        if !(same_text && same_rc) || files_c != files_r {
            differences.push(format!("merge {i}: {m:?}"));
        }
    }

    println!(
        "differential: compared {compared} runs, {} differences",
        differences.len()
    );
    for d in &differences {
        println!("  DIFFERENCE {d}");
    }
    assert!(differences.is_empty(), "{} differences", differences.len());
}

/// The malformed-TOML corpus: both tools must report one E0001 on the same
/// line (wording and columns may differ, see tests/toml_errors.rs).
#[test]
#[ignore = "needs LOHUWIKA_LIBCHECK_CPP (path to the C++ lohuwika-libcheck)"]
fn toml_errors_report_same_line_as_cpp() {
    let Ok(cpp) = std::env::var("LOHUWIKA_LIBCHECK_CPP") else {
        panic!("set LOHUWIKA_LIBCHECK_CPP to the path of the C++ lohuwika-libcheck executable");
    };
    let corpus = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/toml_errors");
    let mut files: Vec<String> = std::fs::read_dir(&corpus)
        .expect("corpus directory exists")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".toml"))
        .collect();
    files.sort();
    let mut differences: Vec<String> = Vec::new();
    for file in &files {
        let run_in = |exe: &str| {
            Command::new(exe)
                .current_dir(&corpus)
                .args(["check", "--format=json", file])
                .output()
                .unwrap_or_else(|e| panic!("cannot run {exe}: {e}"))
        };
        let c = run_in(&cpp);
        let r = run_in(common::tool());
        let first = |o: &std::process::Output| -> Option<(String, u64)> {
            let v: serde_json::Value = serde_json::from_slice(&o.stdout).ok()?;
            let d = v["diagnostics"].as_array()?.first()?.clone();
            Some((d["code"].as_str()?.to_string(), d["line"].as_u64()?))
        };
        let (cf, rf) = (first(&c), first(&r));
        if cf.as_ref().map(|x| (x.0.as_str(), x.1))
            != Some(("E0001", cf.as_ref().map_or(0, |x| x.1)))
            || rf.as_ref().map(|x| (x.0.as_str(), x.1)) != cf.as_ref().map(|x| (x.0.as_str(), x.1))
        {
            differences.push(format!("{file}: cpp {cf:?} rust {rf:?}"));
        }
    }
    println!(
        "toml errors: compared {} files, {} differences",
        files.len(),
        differences.len()
    );
    for d in &differences {
        println!("  DIFFERENCE {d}");
    }
    assert!(differences.is_empty(), "{differences:?}");
}
