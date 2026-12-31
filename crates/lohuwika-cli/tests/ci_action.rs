// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#056: links of `docs/ci.md` (C8, C10, C11) and the self-test of the action script
//! (C1 to C5). The action supports Linux x86_64 runners only (ticket scope), so the
//! self-test runs on Linux.

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{broken_links, repo_doc, ROOT};

fn doc() -> (String, PathBuf) {
    repo_doc("docs/ci.md")
}

#[test]
fn c8_c10_ci_doc_links_exist() {
    let (text, base) = doc();
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    for need in [
        "| 0 |",
        "| 1 |",
        "| 2 |",
        "| 3 |",
        "GitLab",
        "docker run",
        "uses: H-Held/lohuwika",
    ] {
        assert!(text.contains(need), "missing {need}");
    }
}

#[test]
fn c11_broken_link_is_found_and_named() {
    let (text, base) = doc();
    let broken = format!("{text}\nSee [x](../nope/missing.md).\n");
    assert_eq!(broken_links(&broken, &base), ["../nope/missing.md"]);
}

#[test]
fn action_files_exist_outside_github_dir() {
    // C9 is a git check; here: the action and examples are where the ticket puts them.
    for f in [
        "action.yml",
        "Dockerfile",
        ".dockerignore",
        "scripts/ci-action.sh",
        "examples/ci/pass/rc.cir",
        "examples/ci/fail/rc_slow.cir",
        "examples/ci/selftest.sh",
    ] {
        assert!(Path::new(ROOT).join(f).is_file(), "missing {f}");
    }
    let action = fs::read_to_string(Path::new(ROOT).join("action.yml")).expect("action.yml");
    for need in [
        "using: composite",
        "version:",
        "netlists:",
        "report-dir:",
        "binary:",
        "failed:",
    ] {
        assert!(action.contains(need), "action.yml: missing {need}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn c1_to_c5_action_selftest() {
    let out = std::process::Command::new("bash")
        .arg(Path::new(ROOT).join("examples/ci/selftest.sh"))
        .arg(env!("CARGO_BIN_EXE_lohuwika"))
        .output()
        .expect("bash");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "selftest failed:\n{err}");
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "selftest ok");
}
