// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#101: `[reference_layout]` of a part file (eval C5, C6). Copies of a library part instead of
//! fixtures below `library/tests`: the C++ program of `differential.rs` does not know the table. The
//! layout is invented.

mod common;

use common::{describe, library_dir, run, scratch_dir};

const LAYOUT: &str = r#"
[reference_layout.source]
title = "Test note TN-1"
revision = "rev. A"
section = "section 8"

[[reference_layout.roles]]
role = "vs"
pin = "6"
offset_mm = [4.5, -1]
rotation_deg = 90
max_distance_mm = 1.0

[[reference_layout.roles]]
role = "vs_bulk"
pin = "6"
offset_mm = [7.0, 0.5]
max_distance_mm = 3
"#;

fn library_part() -> String {
    let part = library_dir().join("parts/generic_power_monitor_20bit.toml");
    std::fs::read_to_string(part).expect("part") + LAYOUT
}

/// The part `text`: exit code, and line, code and message of the errors.
fn check(name: &str, text: &str) -> (Option<i32>, Vec<String>) {
    let dir = scratch_dir(&format!("reference_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("part.toml");
    std::fs::write(&file, text).expect("file");
    let out = run(&["check", "--deny-warnings", &file.to_string_lossy()]);
    let text = describe(&out);
    let lines: Vec<&str> = text.lines().collect();
    let errors = lines.windows(2).filter(|w| w[0].starts_with("error["));
    let errors = errors.map(|w| {
        let line = w[1].rsplit(':').nth(1).unwrap_or("");
        format!("{line} {}", w[0])
    });
    (out.status.code(), errors.collect())
}

#[test]
fn c5_a_part_with_a_reference_layout_is_valid() {
    assert_eq!(check("valid", &library_part()), (Some(0), vec![]));
}

#[test]
fn c6_wrong_values_name_key_and_line() {
    let good = library_part();
    // Line of `text`, the first one of the layout.
    let head = good.len() - LAYOUT.len();
    let line = |text: &str| {
        let at = head + LAYOUT.find(text).expect(text);
        1 + good[..at].matches('\n').count()
    };
    let first = "[[reference_layout.roles]] entry 1";
    for (name, from, to, at, want) in [
        (
            "one",
            "[4.5, -1]",
            "[1]",
            "offset_mm",
            "E0006]: `offset_mm` in role `vs` must be [x, y], two numbers in mm".to_owned(),
        ),
        (
            "infinite",
            "[4.5, -1]",
            "[inf, 1]",
            "offset_mm",
            "E0006]: `offset_mm` in role `vs` must be [x, y], two numbers in mm".to_owned(),
        ),
        (
            "text",
            "[4.5, -1]",
            "\"4.5 mm\"",
            "offset_mm",
            format!("E0006]: `offset_mm` in {first} must be an array, found a string"),
        ),
        (
            "missing",
            "offset_mm = [4.5, -1]\n",
            "",
            "[[reference_layout.roles]]",
            format!("E0005]: missing required key `offset_mm` in {first}"),
        ),
        (
            "rotation",
            "rotation_deg = 90",
            "rotation_deg = nan",
            "rotation_deg",
            "E0006]: `rotation_deg` in role `vs` must be a finite number".to_owned(),
        ),
        (
            "distance",
            "max_distance_mm = 1.0",
            "max_distance_mm = 0",
            "max_distance_mm",
            "E0033]: `max_distance_mm` (0) in role `vs` must be positive".to_owned(),
        ),
        (
            "role",
            "role = \"vs\"",
            "role = \"VS\"",
            "role = ",
            format!("E0012]: name `VS` of {first} is not valid"),
        ),
        (
            "twice",
            "\"vs_bulk\"",
            "\"vs\"",
            "role = \"vs_bulk\"",
            "E0013]: role `vs` is defined twice".to_owned(),
        ),
        (
            "pin",
            "role = \"vs\"\npin = \"6\"",
            "role = \"vs\"\npin = \"\"",
            "pin = ",
            "E0006]: `pin` in role `vs` must be a pad number of the footprint".to_owned(),
        ),
        (
            "source",
            "\"rev. A\"",
            "\" \"",
            "revision",
            "E0020]: `revision` in [reference_layout.source] is empty".to_owned(),
        ),
        (
            "key",
            "section = ",
            "figure = 3\nsection = ",
            "section = ",
            "E0004]: unknown key `figure` in [reference_layout.source]".to_owned(),
        ),
    ] {
        assert_eq!(LAYOUT.matches(from).count(), 1, "{from}");
        let text = format!("{}{}", &good[..head], LAYOUT.replace(from, to));
        let want = format!("{} error[{want}", line(at));
        assert_eq!(check(name, &text), (Some(1), vec![want]), "{name}");
    }
    let (old, new) = ("format_version = \"0.2\"", "format_version = \"0.1\"");
    let (code, errors) = check("old", &good.replace(old, new));
    let want = "error[E0003]: `[reference_layout]` needs format_version `0.2`";
    assert!(
        code == Some(1) && errors.iter().any(|e| e.ends_with(want)),
        "{errors:?}"
    );
    let empty = format!("{}[reference_layout]\nroles = []\n", &good[..head]);
    let (code, errors) = check("empty", &empty);
    let want = "error[E0005]: [reference_layout] needs at least one role";
    assert!(
        code == Some(1) && errors.iter().any(|e| e.ends_with(want)),
        "{errors:?}"
    );
}
