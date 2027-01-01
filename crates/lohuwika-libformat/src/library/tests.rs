// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Comparing data files of two copies of a part, and overrides without a dependency.

use super::*;

#[test]
fn line_ends_do_not_make_data_files_differ() {
    let same = |a: &str, b: &str| lines(a.as_bytes()).eq(lines(b.as_bytes()));
    assert!(same("a\r\nb\r\n", "a\nb\n"));
    assert!(same("a\rb", "a\nb"));
    assert!(same("a\r\n\r\nb", "a\n\nb"));
    // An empty line, a missing last line end and other text stay a difference.
    assert!(!same("a\r\nb", "a\n\nb"));
    assert!(!same("a\n", "a"));
    assert!(!same("a\nb", "a\nc"));
}

#[test]
fn an_override_of_a_library_that_is_not_loaded_before_is_rejected() {
    let set = LibrarySet {
        libs: vec![Library {
            name: "a".into(),
            overrides: vec![Override {
                id: "generic_x".into(),
                library: "b".into(),
                reason: "r".into(),
                loc: Loc::new("library.toml", 1, 1),
                len: 1,
                lib_loc: Loc::new("library.toml", 2, 1),
                lib_len: 1,
            }],
            ..Library::default()
        }],
        ..LibrarySet::default()
    };
    let mut d = Diagnostics::new();
    let merged = set.merge(&mut d, &[0], ConflictPolicy::Error, &mut Vec::new());
    assert!(merged.is_empty());
    let got: Vec<(&str, usize)> = d
        .items()
        .iter()
        .map(|i| (i.message.as_str(), i.loc.line))
        .collect();
    assert_eq!(
        got,
        [(
            "override of `generic_x` names library `b`, which is not a dependency of `a`",
            2
        )]
    );
}
