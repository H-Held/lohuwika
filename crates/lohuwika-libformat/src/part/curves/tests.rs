// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `[[curves]]`: columns and units of the data file (SPEC section 13).

use std::sync::atomic::{AtomicUsize, Ordering};

use crate::part::testing::{errors, with};

/// Errors of `PART` with a curve over a data file with the rows `rows`; `file` in a message is
/// written `FILE`.
fn curve(rows: &str, keys: &str) -> Vec<(String, String)> {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    let file = format!("lohuwika-curve-{}-{n}.csv", std::process::id());
    let path = std::env::temp_dir().join(&file);
    // The part of `errors` is written to the same folder.
    let csv = format!("# Source: made for a test\nvoltage,current\nV,A\n{rows}");
    std::fs::write(&path, csv).expect("write data");
    let part = with(&format!(
        "[[curves]]\nname = \"c\"\nfile = \"{file}\"\n{keys}\n"
    ));
    let found = errors(&part);
    std::fs::remove_file(&path).expect("remove data");
    found
        .into_iter()
        .map(|(c, m)| (c, m.replace(&file, "FILE")))
        .collect()
}

fn keys(x: &str, x_unit: &str, y: &str, y_unit: &str) -> String {
    format!("x = \"{x}\"\ny = \"{y}\"\nx_unit = \"{x_unit}\"\ny_unit = \"{y_unit}\"")
}

fn error(code: &str, message: &str) -> [(String, String); 1] {
    [(code.to_owned(), message.to_owned())]
}

const ROWS: &str = "0,1\n1,1\n";

#[test]
fn units_are_those_of_the_file() {
    assert_eq!(curve(ROWS, &keys("voltage", "V", "current", "A")), []);
    assert_eq!(
        curve(ROWS, &keys("voltage", "V", "current", "V")),
        error(
            "E0031",
            "`y_unit` is `V`, but column `current` of `FILE` is in `A`"
        )
    );
    // Only the unknown unit is reported, not also that it differs from the file.
    assert_eq!(
        curve(ROWS, &keys("voltage", "Volt", "current", "A")),
        error("E0030", "unknown unit `Volt` in curve `c`")
    );
}

#[test]
fn a_second_column_used_as_x_increases_too() {
    assert_eq!(
        curve(ROWS, &keys("current", "A", "voltage", "V")),
        error(
            "E0092",
            "column `current` is not strictly increasing (1 is followed by 1)"
        )
    );
    assert_eq!(
        curve("0,1\n1,2\n", &keys("current", "A", "voltage", "V")),
        []
    );
}
