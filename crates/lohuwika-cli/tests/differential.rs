// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Differential test of the Rust `lohuwika` against the C++ `lohuwika` binary.
//!
//! Ignored by default. Run with the C++ binary in the environment variable `LOHUWIKA_CPP`:
//!
//! ```text
//! LOHUWIKA_CPP=/path/to/engine/lohuwika.exe cargo test -p lohuwika-cli --test differential -- --ignored
//! ```
//!
//! Inputs: the `run` lines of `differential_inputs.txt` (LoHuWiKa#215: the C++ tool of commit
//! 759ab38 does not know newer features), each in `run` (adaptive) and `run --fixed-step`. Every case runs in the
//! netlist's directory with the basename on the command line (the convention of the golden
//! files). The C++ tool writes CRLF on Windows; its output is compared after CRLF is turned into
//! LF. Standard output, standard error and exit code must be identical.

mod support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use support::MALFORMED;

/// Path of the input list.
const INPUTS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/differential_inputs.txt");

/// Input list: netlists to compare and left out ones with their reason.
#[derive(Debug, PartialEq, Eq)]
struct Inputs {
    run: Vec<String>,
    skip: Vec<(String, String)>,
}

/// Parse the input list; an unknown line or a `skip` without a reason is an error.
fn parse_inputs(text: &str) -> Result<Inputs, String> {
    let mut inputs = Inputs {
        run: Vec::new(),
        skip: Vec::new(),
    };
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(path) = line.strip_prefix("run ") {
            inputs.run.push(path.trim().to_owned());
        } else if let Some((path, reason)) =
            line.strip_prefix("skip ").and_then(|l| l.split_once('|'))
        {
            if reason.trim().is_empty() {
                return Err(format!("line {}: skip without a reason", n + 1));
            }
            inputs
                .skip
                .push((path.trim().to_owned(), reason.trim().to_owned()));
        } else {
            return Err(format!("line {}: not `run` or `skip`: {line}", n + 1));
        }
    }
    Ok(inputs)
}

/// The committed list.
fn inputs() -> Inputs {
    parse_inputs(&fs::read_to_string(INPUTS).expect("input list")).expect("valid input list")
}

/// Repository root.
fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Lists only netlists that exist, at least 30, none twice; every left out one has a reason.
#[test]
fn input_list_is_valid() {
    let list = inputs();
    assert!(list.run.len() >= 30, "{} netlists listed", list.run.len());
    let mut all: Vec<&String> = list.run.iter().collect();
    all.extend(list.skip.iter().map(|(p, _)| p));
    for path in &all {
        assert!(root().join(path).exists(), "no such input: {path}");
    }
    let count = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), count, "input listed twice");
}

#[test]
fn input_list_errors_are_found() {
    let err = |text: &str| parse_inputs(text).expect_err("invalid list accepted");
    assert_eq!(
        err("run a.cir\nskip b.cir |  "),
        "line 2: skip without a reason"
    );
    assert_eq!(err("skip b.cir"), "line 1: not `run` or `skip`: skip b.cir");
    assert_eq!(err("c.cir"), "line 1: not `run` or `skip`: c.cir");
}

/// Every `.cir` file under `dir`, recursively, skipping build and VCS directories.
fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !name.starts_with('.') && !name.starts_with("target") && name != "build" {
                collect(&p, out);
            }
        } else if p.extension().is_some_and(|x| x == "cir") {
            out.push(p);
        }
    }
}

/// Output of one tool run: exit code, standard output and standard error with LF endings.
#[derive(Debug, PartialEq, Eq)]
struct Output {
    code: i32,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

fn lf(bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(bytes.len());
    let mut k = 0;
    while k < bytes.len() {
        if bytes[k] == b'\r' && bytes.get(k + 1) == Some(&b'\n') {
            k += 1;
            continue;
        }
        out.push(bytes[k]);
        k += 1;
    }
    out
}

/// `Some(lossy)` when the outputs are equal, or equal after lossy UTF-8 decoding of the C++
/// output (`lossy` true; only for outputs that are not valid UTF-8). `None` when they differ.
///
/// The C++ tool prints the raw bytes of a netlist line in its messages, the Rust netlist
/// reader keeps text as `String` and writes U+FFFD for each invalid byte. Only this case is
/// compared that way (see `binary_bytes.cir`).
fn lossy_equal(want: &Output, got: &Output) -> Option<bool> {
    if want == got {
        return Some(false);
    }
    if want.code != got.code {
        return None;
    }
    let text = |b: &[u8]| String::from_utf8(b.to_vec()).is_err();
    if !(text(&want.stdout) || text(&want.stderr)) {
        return None;
    }
    let same = String::from_utf8_lossy(&want.stdout) == String::from_utf8_lossy(&got.stdout)
        && String::from_utf8_lossy(&want.stderr) == String::from_utf8_lossy(&got.stderr);
    same.then_some(true)
}

fn run_tool(tool: &Path, dir: &Path, args: &[&str]) -> Output {
    let out = Command::new(tool)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {}: {e}", tool.display()));
    Output {
        code: out.status.code().unwrap_or(-1),
        stdout: lf(&out.stdout),
        stderr: lf(&out.stderr),
    }
}

#[test]
#[ignore = "needs the C++ lohuwika binary in LOHUWIKA_CPP"]
fn rust_cli_matches_cpp_cli_on_all_netlists() {
    let cpp =
        std::env::var_os("LOHUWIKA_CPP").expect("set LOHUWIKA_CPP to the C++ lohuwika binary");
    let cpp = PathBuf::from(cpp);
    let rust = PathBuf::from(env!("CARGO_BIN_EXE_lohuwika"));

    let list = inputs();
    let files: Vec<PathBuf> = list.run.iter().map(|p| root().join(p)).collect();
    let mut found = Vec::new();
    collect(&root(), &mut found);
    for file in &found {
        let rel = file.strip_prefix(root()).expect("below the root");
        let rel = rel.to_string_lossy().replace('\\', "/");
        let skipped =
            |(p, _): &(String, String)| *p == rel || (p.ends_with('/') && rel.starts_with(p));
        if !list.run.contains(&rel) && !list.skip.iter().any(skipped) {
            println!("not in differential_inputs.txt: {rel}");
        }
    }

    let mut cases = 0;
    let mut differences = Vec::new();
    let mut lossy_cases = Vec::new();
    for file in &files {
        let dir = file.parent().expect("netlist directory");
        let name = file
            .file_name()
            .expect("file name")
            .to_string_lossy()
            .into_owned();
        for args in [
            vec!["run", name.as_str()],
            vec!["run", name.as_str(), "--fixed-step"],
        ] {
            cases += 1;
            let want = run_tool(&cpp, dir, &args);
            let got = run_tool(&rust, dir, &args);
            if let Some(lossy) = lossy_equal(&want, &got) {
                if lossy {
                    lossy_cases.push((file.clone(), format!("{} {:?}", file.display(), args)));
                }
                continue;
            }
            if want != got {
                differences.push(format!(
                    "{} {:?}:\n  C++:  exit {} stderr {:?} stdout {} bytes\n  Rust: exit {} stderr {:?} stdout {} bytes",
                    file.display(),
                    args,
                    want.code,
                    String::from_utf8_lossy(&want.stderr),
                    want.stdout.len(),
                    got.code,
                    String::from_utf8_lossy(&got.stderr),
                    got.stdout.len(),
                ));
            }
        }
    }
    println!(
        "differential: {cases} cases, {} differences, {} compared after lossy UTF-8 decoding: {:?}",
        differences.len(),
        lossy_cases.len(),
        lossy_cases.iter().map(|(_, c)| c).collect::<Vec<_>>()
    );
    // C++ echoes invalid input bytes, Rust prints U+FFFD in their place (same position and
    // meaning). Only netlists that are themselves not valid UTF-8 may differ that way.
    let wrong: Vec<&String> = lossy_cases
        .iter()
        .filter(|(f, _)| std::str::from_utf8(&std::fs::read(f).expect("netlist readable")).is_ok())
        .map(|(_, c)| c)
        .collect();
    assert!(
        wrong.is_empty(),
        "only non-UTF-8 netlists may use the lossy comparison: {wrong:?}"
    );
    assert!(
        differences.is_empty(),
        "differences:\n{}",
        differences.join("\n")
    );
}

/// `std::stod` throws `std::out_of_range` for `1e400` in the C++ tool, the exception is not
/// caught and the process terminates. The Rust tool reports `invalid number`.
#[test]
#[ignore = "needs the C++ lohuwika binary in LOHUWIKA_CPP"]
fn known_cpp_abort_is_reported_as_an_error_by_rust() {
    let rust = PathBuf::from(env!("CARGO_BIN_EXE_lohuwika"));
    let out = run_tool(&rust, Path::new(MALFORMED), &["run", "huge_number.cir"]);
    assert_eq!(out.code, 1);
    assert_eq!(
        String::from_utf8_lossy(&out.stderr),
        "huge_number.cir:3: error: r1: invalid number '1e400'\n"
    );
}
