// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#216 C2: a charge element without `q` is E0501, the file stays as it was. The part
//! with `q` is valid, and `ddt()` outside of a branch expression is E0082. The fixtures in
//! `fixtures/charge` are not below `library/tests`: the old C++ program of the differential test
//! does not know them (TC-216-2).

mod common;

use std::path::Path;
use std::process::Command;

use common::{check_expected, describe, run, scratch_dir};

const PARTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lohuwika-cli/tests/data/charge/lib/parts"
);

/// `check` of the test part `generic_test_charge_linear` after `edit`: exit code, stdout, and
/// whether the file kept its bytes.
fn check_linear(name: &str, edit: impl Fn(&str) -> String) -> (Option<i32>, String, bool) {
    let dir = scratch_dir(&format!("charge_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let text = std::fs::read_to_string(Path::new(PARTS).join("generic_test_charge_linear.toml"))
        .expect("part");
    let text = edit(&text);
    let file = dir.join("part.toml");
    std::fs::write(&file, &text).expect("write");
    let out = Command::new(common::tool())
        .current_dir(&dir)
        .args(["check", "part.toml"])
        .output()
        .expect("the lohuwika-libcheck test binary must start");
    let kept = std::fs::read_to_string(&file).expect("read") == text;
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    (out.status.code(), lf(&(stdout + &stderr)), kept)
}

/// Console text with `\n` line ends.
///
/// TC-339-1: on Windows the tool ends every console line with `\r\n` (`console_bytes` in
/// `src/cli.rs`, checked by `cli.rs`), so these tests compared `\n` texts with `\r\n` output.
/// On Linux and macOS the output has no `\r`, so nothing changes there. A wrong code, place or
/// text still fails.
fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

const Q_LINE: &str = "q = \"c * V(p, n)\"\n";

#[test]
fn c2_charge_without_q_is_e0501() {
    let (code, text, kept) = check_linear("no_q", |t| {
        assert_eq!(t.matches(Q_LINE).count(), 1);
        t.replace(Q_LINE, "")
    });
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("error[E0501]: charge element Q1: missing q\n  --> part.toml:35:1\n"),
        "{text}"
    );
    assert!(text.contains("checked 1 file: 1 error, "), "{text}");
    assert!(kept);
}

#[test]
fn c2_charge_with_q_is_valid() {
    let (code, text, kept) = check_linear("with_q", str::to_owned);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("checked 1 file: 0 errors, "), "{text}");
    assert!(kept);
}

#[test]
fn ddt_in_q_is_e0082() {
    let (code, text, _) = check_linear("ddt_in_q", |t| {
        t.replace(Q_LINE, "q = \"c * ddt(V(p, n))\"\n")
    });
    assert_eq!(code, Some(1), "{text}");
    let want = "error[E0082]: `ddt()` in `q` in element `Q1` (`charge`) is not allowed\n";
    assert!(text.contains(want), "{text}");
}

#[test]
fn q_on_another_element_is_e0004() {
    let (code, text, _) = check_linear("q_on_r", |t| {
        t.replace("type = \"charge\"", "type = \"R\"\nparams = { r = \"1k\" }")
    });
    assert_eq!(code, Some(1), "{text}");
    let want = "error[E0004]: key `q` is not allowed for element `Q1` (`R`)\n";
    assert!(text.contains(want), "{text}");
}

#[test]
fn explain_e0501() {
    let out = common::run(&["explain", "E0501"]);
    let text = lf(&String::from_utf8_lossy(&out.stdout));
    assert_eq!(out.status.code(), Some(0), "{}", describe(&out));
    assert!(
        text.starts_with("# E0501: charge element without q\n"),
        "{text}"
    );
}

/// Fixtures, as `lohuwika-libcheck` sees them from the library folder.
const FIXTURES: &str = "../crates/lohuwika-libcheck/tests/fixtures/charge";

#[test]
fn every_fixture_gives_its_message() {
    for name in ["E0501_charge_without_q", "E0082_ddt_outside_branch"] {
        let toml = format!("{FIXTURES}/{name}.toml");
        let before = std::fs::read(common::library_dir().join(&toml)).expect("fixture");
        check_expected(&format!("{FIXTURES}/{name}.expected"), &["check", &toml]);
        let after = std::fs::read(common::library_dir().join(&toml)).expect("fixture");
        assert_eq!(before, after, "{name} changed");
    }
}

#[test]
fn valid_fixture_has_no_message() {
    let toml = format!("{FIXTURES}/valid_charge_and_ddt.toml");
    let out = run(&["check", "--deny-warnings", &toml]);
    let text = describe(&out);
    assert_eq!(out.status.code(), Some(0), "{text}");
    assert!(
        String::from_utf8_lossy(&out.stdout).contains("checked 1 file: 0 errors, 0 warnings"),
        "{text}"
    );
}
