// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `scripts/test-levels.py` (docs/TESTING.md, "Test levels"): its self-test, and its error for
//! a folder that is no repository.

mod support;

use std::path::Path;
use std::process::{Command, Output};

use support::ROOT;

fn python(script: &str, args: &[&str]) -> Output {
    Command::new(if cfg!(windows) { "python" } else { "python3" })
        .arg(Path::new(ROOT).join("scripts").join(script))
        .args(args)
        .output()
        .expect("python 3")
}

#[test]
fn test_levels_selftest_passes() {
    let out = python("test-levels-selftest.py", &[]);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "selftest failed:\n{err}");
}

#[test]
fn test_levels_refuses_a_folder_without_crates() {
    let out = python("test-levels.py", &["--root", "no-such-folder"]);
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        err.contains("error: no crates/ folder in no-such-folder"),
        "{err}"
    );
}
