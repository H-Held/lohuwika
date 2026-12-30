// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! The tests of the former C++ CTest list that are not fixtures:
//! library_parts, codes_listed, every_code_has_negative_test and the merge
//! checks. Kept as a 1:1 mirror of that list.

mod common;

use common::{check_expected, describe, library_dir, run, scratch_dir};

#[test]
fn library_parts_validate_without_warnings() {
    let o = run(&["check", "--deny-warnings", "."]);
    assert!(o.status.success(), "{}", describe(&o));
}

#[test]
fn codes_listed_as_json() {
    let o = run(&["codes", "--format=json"]);
    assert!(o.status.success(), "{}", describe(&o));
}

/// cmake/check_coverage.cmake: every code of `codes` has a fixture whose
/// `.expected` file names it.
#[test]
fn every_code_has_negative_test() {
    let o = run(&["codes"]);
    assert!(o.status.success(), "{}", describe(&o));
    let listed: Vec<String> = String::from_utf8_lossy(&o.stdout)
        .lines()
        .filter_map(|l| {
            let code = l.get(..5)?;
            let ok = code.starts_with(['E', 'W']) && code[1..].bytes().all(|b| b.is_ascii_digit());
            ok.then(|| code.to_string())
        })
        .collect();
    // TC-109-1: 58 -> 61, LoHuWiKa#109 adds E1370 to E1372 (docs/TEST_CHANGES.md).
    // TC-177-3: 61 -> 63, LoHuWiKa#177 adds E1471 and E1472.
    // TC-288-1: 63 -> 64, LoHuWiKa#288 adds W0096.
    // TC-296-1: 64 -> 78, LoHuWiKa#296 adds E0260 to E0273. Their fixtures are next to the tests that
    // run them (`stimulus_codes.rs` of both crates); no other code may have its fixture there.
    // TC-319-3: 78 -> 79, LoHuWiKa#319 adds E0206 (docs/TEST_CHANGES.md).
    // TC-216-1: 79 -> 80, LoHuWiKa#216 adds E0501 (docs/TEST_CHANGES.md).
    // TC-038-1: 80 -> 83, LoHuWiKa#038 adds E0920 to E0922 (docs/TEST_CHANGES.md).
    assert_eq!(listed.len(), 83, "codes listed: {listed:?}");

    let crates = library_dir().join("../crates");
    let mut tested: Vec<String> = Vec::new();
    // TC-216-2: the fixtures of LoHuWiKa#216 are next to `charge.rs`, which runs them; only E0501
    // and E0082 may be there (docs/TEST_CHANGES.md).
    type Allowed = fn(&str) -> bool;
    let stimulus: Allowed = |c| ("E0260"..="E0273").contains(&c);
    let charge: Allowed = |c| ["E0501", "E0082"].contains(&c);
    // TC-038-2: the same for LoHuWiKa#038 and `fuse.rs` with E0920 to E0922.
    let fuse: Allowed = |c| ("E0920"..="E0922").contains(&c);
    let any: Allowed = |_| true;
    let dirs = [
        (library_dir().join("tests/invalid"), any),
        (
            crates.join("lohuwika-libcheck/tests/fixtures/stimulus"),
            stimulus,
        ),
        (
            crates.join("lohuwika-cli/tests/data/stimulus_codes"),
            stimulus,
        ),
        (
            crates.join("lohuwika-libcheck/tests/fixtures/charge"),
            charge,
        ),
        (crates.join("lohuwika-libcheck/tests/fixtures/fuse"), fuse),
    ];
    for (dir, allowed) in dirs {
        for entry in std::fs::read_dir(&dir)
            .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !name.ends_with(".expected") {
                continue;
            }
            let text = std::fs::read_to_string(entry.path()).unwrap_or_default();
            for line in text.lines() {
                if let Some(code) = line.strip_prefix("code: ").map(str::trim) {
                    assert!(allowed(code), "{name}: belongs to tests/invalid");
                    tested.push(code.to_string());
                }
            }
        }
    }
    let missing: Vec<&String> = listed.iter().filter(|c| !tested.contains(c)).collect();
    assert!(
        missing.is_empty(),
        "codes without a negative test in tests/invalid: {missing:?}"
    );
}

/// Merge output of the fixtures in library/tests/merge.
#[test]
fn merge_override_result_validates() {
    let out = scratch_dir("ctest-merge-validates");
    let out_s = out.to_str().unwrap_or_default();
    let m = run(&[
        "merge",
        "--force",
        "-o",
        out_s,
        "tests/merge/base",
        "tests/merge/vendor",
    ]);
    assert!(m.status.success(), "{}", describe(&m));
    let c = run(&["check", "--deny-warnings", out_s]);
    assert!(c.status.success(), "{}", describe(&c));
}

#[test]
fn merge_override_applied_in_report() {
    let out = scratch_dir("ctest-merge-applied");
    let out_s = out.to_str().unwrap_or_default();
    let m = run(&[
        "merge",
        "--force",
        "-o",
        out_s,
        "tests/merge/base",
        "tests/merge/vendor",
    ]);
    assert!(m.status.success(), "{}", describe(&m));
    let report = std::fs::read_to_string(out.join("MERGE_REPORT.json")).expect("MERGE_REPORT.json");
    assert!(report.contains("\"kept\": \"merge-test-vendor\", \"dropped\": \"merge-test-base\""));
}

#[test]
fn merge_conflict_is_error() {
    check_expected(
        "tests/merge/conflict.expected",
        &[
            "merge",
            "--force",
            "-o",
            scratch_dir("ctest-merge-conflict")
                .to_str()
                .unwrap_or_default(),
            "tests/merge/base",
            "tests/merge/conflict",
        ],
    );
}

#[test]
fn merge_conflict_policy_last() {
    let out = scratch_dir("ctest-merge-last");
    let o = run(&[
        "merge",
        "--force",
        "--on-conflict=last",
        "-o",
        out.to_str().unwrap_or_default(),
        "tests/merge/base",
        "tests/merge/conflict",
    ]);
    assert!(o.status.success(), "{}", describe(&o));
}

#[test]
fn selftest_passes() {
    let o = run(&["selftest"]);
    assert!(o.status.success(), "{}", describe(&o));
}

#[test]
fn explain_known_code_has_wrong_section() {
    let o = run(&["explain", "E0004"]);
    assert!(String::from_utf8_lossy(&o.stdout).contains("## Wrong"));
}

#[test]
fn explain_unknown_code_fails() {
    assert!(!run(&["explain", "E9999"]).status.success());
}

#[test]
fn usage_unknown_command_fails() {
    assert!(!run(&["chekc"]).status.success());
}
