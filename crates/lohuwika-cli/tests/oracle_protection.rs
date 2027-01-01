// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#213: test oracle folders are protected files (C1 to C6).

use crate::support;

use support::{broken_anchors, broken_links, repo_doc};

const ORACLE: &str = "`crates/*/tests/oracle/**`";
const GOLDEN: &str = "`engine-golden/**`";

/// Text of the section `## Protected files` of `docs/WORKFLOW.md`.
fn protected_section() -> String {
    let (text, _) = repo_doc("docs/WORKFLOW.md");
    let start = text
        .find("\n## Protected files")
        .expect("section Protected files");
    let rest = &text[start + 1..];
    let end = rest[3..].find("\n## ").map_or(rest.len(), |e| e + 3);
    rest[..end].to_owned()
}

/// Lines of `.github/CODEOWNERS` without comments and blank lines.
fn owner_lines() -> Vec<String> {
    let (text, _) = repo_doc(".github/CODEOWNERS");
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn c1_c2_workflow_protects_oracle_folders_only() {
    let s = protected_section();
    assert!(s.contains(ORACLE), "no {ORACLE} in Protected files");
    assert!(s.contains(GOLDEN), "no {GOLDEN} in Protected files");
    // Test code is named once, and only as not protected.
    assert_eq!(s.matches("`crates/*/tests/*.rs`").count(), 1);
    assert!(
        s.contains("Test code\n(`crates/*/tests/*.rs`) is not protected."),
        "test code listed as protected"
    );
}

#[test]
fn c3_c4_codeowners_names_henry_for_both_paths_only() {
    let lines = owner_lines();
    assert_eq!(
        lines,
        ["/crates/*/tests/oracle/ @H-Held", "/engine-golden/ @H-Held"]
    );
    assert!(lines.iter().all(|l| !l.contains(".rs")), "test code owned");
}

#[test]
fn c5_testing_states_the_oracle_rule() {
    let (text, base) = repo_doc("docs/TESTING.md");
    let start = text.find("\n## Oracle data").expect("section Oracle data");
    let s = &text[start..];
    assert!(s.contains("Oracle data only in `crates/<crate>/tests/oracle/`"));
    assert!(s.contains("No limit literal in test code"));
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let (workflow, _) = repo_doc("docs/WORKFLOW.md");
    let docs = [
        ("WORKFLOW.md", workflow.as_str()),
        ("TESTING.md", text.as_str()),
    ];
    assert_eq!(broken_anchors(&text, &docs), Vec::<String>::new());
    assert_eq!(broken_anchors(&workflow, &docs), Vec::<String>::new());
}

#[test]
fn c6_broken_oracle_links_are_found_and_named() {
    let (text, base) = repo_doc("docs/TESTING.md");
    let (workflow, _) = repo_doc("docs/WORKFLOW.md");
    let file = text.replace(
        "[protected files](WORKFLOW.md#protected-files)",
        "[protected files](WORKFLOWS.md#protected-files)",
    );
    assert_eq!(broken_links(&file, &base), ["WORKFLOWS.md"]);
    let anchor = workflow.replace("(TESTING.md#oracle-data)", "(TESTING.md#oracle-dat)");
    let docs = [("TESTING.md", text.as_str())];
    assert_eq!(broken_anchors(&anchor, &docs), ["TESTING.md#oracle-dat"]);
}
