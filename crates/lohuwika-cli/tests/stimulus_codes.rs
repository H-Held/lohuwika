// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#296: fixtures of the stimulus codes that only `lohuwika` prints: E0264, E0271 and E0272.
//! The other codes from E0260 to E0273 have theirs in `lohuwika-libcheck`, `tests/fixtures/stimulus`.
//! `tests/data/stimulus_codes/<code>_<what>.expected` names the only message of the netlist next to it.

use crate::support;

use std::path::Path;

use support::cli;

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/stimulus");
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/stimulus_codes");

/// Run of a netlist: exit code, and standard error without the folder of the fixtures.
fn run(name: &str) -> (i32, String) {
    let path = Path::new(FIXTURES).join(format!("{name}.cir"));
    let r = cli(&["run", "--library", LIB, &path.to_string_lossy()]);
    assert_eq!(r.out, "");
    let folder = format!("{}/", FIXTURES.replace('\\', "/"));
    let err = r.err.replace('\\', "/");
    (r.code, err.replace(&folder, ""))
}

#[test]
fn every_fixture_gives_its_message() {
    let mut count = 0;
    for e in std::fs::read_dir(FIXTURES).expect("fixtures") {
        let path = e.expect("entry").path();
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(name) = file.strip_suffix(".expected") else {
            continue;
        };
        let text = std::fs::read_to_string(&path).expect("expectation");
        let get = |key: &str| {
            let line = text
                .lines()
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(": "));
            line.unwrap_or_else(|| panic!("{name}: no `{key}`"))
        };
        assert!(name.starts_with(get("code")), "{name}");
        let want = format!(
            "{name}.cir:{}:1: error[{}]: {}\n",
            get("line"),
            get("code"),
            get("message")
        );
        assert_eq!(run(name), (1, want), "{name}");
        count += 1;
    }
    assert_eq!(count, 3);
}
