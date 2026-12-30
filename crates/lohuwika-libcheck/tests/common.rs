// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers shared by the integration tests. They mirror the CMake ctests of
//! library/tools/libcheck: the tool runs in the library directory, and the
//! `.expected` comparison follows cmake/run_expect.cmake.

#![allow(dead_code)]

use std::path::PathBuf;
use std::process::{Command, Output};

/// The library directory (`library/` of the repository).
pub fn library_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

/// Path of the tool built by this crate.
pub fn tool() -> &'static str {
    env!("CARGO_BIN_EXE_lohuwika-libcheck")
}

/// Runs the tool in the library directory.
pub fn run(args: &[&str]) -> Output {
    Command::new(tool())
        .current_dir(library_dir())
        .args(args)
        .output()
        .expect("the lohuwika-libcheck test binary must start")
}

/// A directory for test outputs, unique per name.
pub fn scratch_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// Console text with CRLF line ends (Windows text mode, as the reference
/// tool writes it) turned back into LF for comparisons.
pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// Describes a failed command: status, stdout and stderr.
pub fn describe(out: &Output) -> String {
    format!(
        "status {:?}\n--- stdout ---\n{}\n--- stderr ---\n{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Positive test: `check --deny-warnings <target>` must succeed.
pub fn check_valid(target: &str) {
    let out = run(&["check", "--deny-warnings", target]);
    assert!(
        out.status.success(),
        "expected no errors and no warnings in {target}:\n{}",
        describe(&out)
    );
}

/// The value of `key: value` in an expectation file: the first line that
/// starts with the key, with surrounding whitespace removed.
fn expected_value(text: &str, key: &str) -> String {
    let prefix = format!("{key}: ");
    for line in text.split('\n') {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.trim().to_string();
        }
    }
    String::new()
}

/// Negative test with the comparison of cmake/run_expect.cmake. `args` are
/// the command arguments without `--format=json`, which is inserted after
/// the first one. The expectation file must name `code` and `message`.
pub fn check_expected_args(expected: &str, args: &[&str]) {
    let text = std::fs::read_to_string(library_dir().join(expected))
        .unwrap_or_else(|e| panic!("cannot read {expected}: {e}"));
    let want_code = expected_value(&text, "code");
    let want_message = expected_value(&text, "message");
    let want_file = expected_value(&text, "file");
    let want_line = expected_value(&text, "line");
    assert!(
        !want_code.is_empty() && !want_message.is_empty(),
        "{expected}: needs `code:` and `message:` lines"
    );

    let mut full: Vec<&str> = Vec::with_capacity(args.len() + 1);
    full.push(args[0]);
    full.push("--format=json");
    full.extend_from_slice(&args[1..]);
    let out = run(&full);
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let json: serde_json::Value = serde_json::from_str(&stdout)
        .unwrap_or_else(|e| panic!("output is not valid JSON ({e}):\n{}", describe(&out)));
    let diags = json["diagnostics"].as_array().cloned().unwrap_or_default();
    assert_eq!(
        diags.len(),
        1,
        "expected exactly 1 diagnostic, got {}:\n{stdout}",
        diags.len()
    );
    let d = &diags[0];
    let got_code = d["code"].as_str().unwrap_or_default();
    let got_message = d["message"].as_str().unwrap_or_default();
    let got_file = d["file"].as_str().unwrap_or_default();
    let got_line = d["line"].to_string();

    let mut fail = String::new();
    if got_code != want_code {
        fail += &format!("code: expected {want_code}, got {got_code}\n");
    }
    if got_message != want_message {
        fail += &format!("message:\n  expected: {want_message}\n  got:      {got_message}\n");
    }
    if !want_file.is_empty() && got_file != want_file {
        fail += &format!("file: expected {want_file}, got {got_file}\n");
    }
    if !want_line.is_empty() && got_line != want_line {
        fail += &format!("line: expected {want_line}, got {got_line}\n");
    }
    let want_rc = if want_code.starts_with('E') { 1 } else { 0 };
    if out.status.code() != Some(want_rc) {
        fail += &format!(
            "exit code: expected {want_rc}, got {:?}\n",
            out.status.code()
        );
    }
    assert!(
        fail.is_empty(),
        "{expected}:\n{fail}\nfull output:\n{}",
        describe(&out)
    );
}

/// Negative test of an `.expected` file; `args` are the command line arguments (for example
/// `check <target>`).
pub fn check_expected(expected: &str, args: &[&str]) {
    check_expected_args(expected, args);
}
