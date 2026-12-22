// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#041 C3, C4: `check` of the table of timing tolerances.

mod common;

use common::{library_dir, run, scratch_dir};

fn table() -> String {
    std::fs::read_to_string(library_dir().join("comm/tolerances.toml")).expect("table")
}

/// Exit code and standard output for `text`.
fn check(name: &str, text: &str) -> (Option<i32>, String) {
    let dir = scratch_dir(&format!("comm-{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("t.toml");
    std::fs::write(&file, text).expect("file");
    let out = run(&["check", &file.to_string_lossy()]);
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code(), text)
}

#[test]
fn c3_the_table_has_no_errors() {
    common::check_valid("comm/tolerances.toml");
    let sources = table().matches("\nsource = ").count();
    let missing = table().matches("status = \"missing\"").count();
    assert_eq!(sources + missing, table().matches("[[tolerance]]").count());
}

#[test]
fn c4_wrong_rows_are_named() {
    let row = "comm_format = \"0.1\"\n[[tolerance]]\nprotocol = \"uart\"\nmode = \"8N1\"\n\
               unit = \"%\"\nlimit = 4.0\nsource = \"book, section 1\"\n";
    assert_eq!(check("good", row).0, Some(0));
    let without = |key: &str| {
        let keep = |l: &&str| !l.starts_with(key);
        row.lines()
            .filter(keep)
            .map(|l| format!("{l}\n"))
            .collect::<String>()
    };
    let place = "tolerance `uart 8N1`";
    for (k, (text, code, want)) in [
        (
            without("source"),
            "E0005",
            format!("missing key `source` in {place}"),
        ),
        (
            without("limit"),
            "E0005",
            format!("missing key `limit` in {place}"),
        ),
        (
            row.replace("limit = 4.0", "limit = 4.0\nstatus = \"missing\""),
            "E0004",
            format!("`limit` with `status = \"missing\"` in {place}"),
        ),
        (
            row.replace("4.0", "-4.0"),
            "E0006",
            format!("`limit` in {place} must be above 0"),
        ),
        (
            row.replace("mode =", "also = [\"8n1\"]\nmode ="),
            "E0004",
            "mode `uart 8n1` given twice".to_owned(),
        ),
        (
            row.replace("0.1", "9.9"),
            "E0003",
            "unsupported `comm_format`".to_owned(),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let (exit, out) = check(&format!("bad{k}"), &text);
        assert_eq!(exit, Some(1), "{want}\n{out}");
        assert!(out.contains(code) && out.contains(&want), "{want}\n{out}");
    }
}
