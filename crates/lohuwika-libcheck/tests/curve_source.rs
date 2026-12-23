// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#288: W0096 for a curve file without `# Source: <text>`. Written at run time instead of
//! fixtures below `library/tests`: the C++ program of `differential.rs` does not know the code.

mod common;

use common::{describe, library_dir, run, scratch_dir};

const TEXT: &str = "curve file does not name the source of its data";

/// Checks a library of `parts` copies of `curves_interpolation` whose `data/iv.csv` is `iv`: exit
/// code, and code, message, file and line of every message.
fn check(name: &str, iv: &str, parts: usize, options: &[&str]) -> (Option<i32>, Vec<String>) {
    let dir = scratch_dir(&format!("curve_source_{name}"));
    std::fs::create_dir_all(dir.join("data")).expect("folder");
    let fixture = library_dir().join("tests/valid");
    let part = std::fs::read_to_string(fixture.join("curves_interpolation.toml")).expect("part");
    let id = part
        .lines()
        .find_map(|l| l.strip_prefix("id = \"")?.strip_suffix('"'))
        .expect("id");
    for k in 0..parts {
        let text = part.replacen(id, &format!("{id}_{k}"), 1);
        std::fs::write(dir.join(format!("part{k}.toml")), text).expect("part file");
    }
    // Used by two curves of the part.
    let table = std::fs::read_to_string(fixture.join("data/table.csv")).expect("table");
    let table = format!("# Source: made for this test\n{table}");
    std::fs::write(dir.join("data/table.csv"), table).expect("table file");
    std::fs::write(dir.join("data/iv.csv"), iv).expect("curve file");
    let folder = dir.to_string_lossy().into_owned();
    let mut args = vec!["check", "--format=json"];
    args.extend(options);
    args.push(&folder);
    let out = run(&args);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let found = json["diagnostics"].as_array().expect("list").iter();
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    let found = found.map(|d| {
        let file = text(&d["file"]);
        let file = file.rsplit('/').next().unwrap_or_default();
        let (severity, code) = (text(&d["severity"]), text(&d["code"]));
        format!(
            "{file}:{}: {severity} {code}: {}",
            d["line"],
            text(&d["message"])
        )
    });
    (out.status.code(), found.collect())
}

const ROWS: &str = "voltage,current\nV,A\n0,0\n1,0.001\n2,0.003\n";

#[test]
fn c1_a_missing_source_is_a_warning() {
    let want = vec![format!("iv.csv:1: warning W0096: {TEXT}")];
    let license = format!("# SPDX-License-Identifier: CC-BY-4.0\n{ROWS}");
    assert_eq!(check("missing", &license, 1, &[]), (Some(0), want.clone()));
    // As for other warnings.
    let denied = check("denied", &license, 1, &["--deny-warnings"]);
    assert_eq!(denied, (Some(1), want.clone()));
    // Not a line of its own, another word, a data line.
    let other = format!("# The Source: me\n# Sources: me\n{ROWS}");
    assert_eq!(check("other", &other, 1, &[]), (Some(0), want));
}

#[test]
fn c1_an_empty_source_is_a_warning_at_its_line() {
    let want = vec![format!("iv.csv:2: warning W0096: {TEXT}")];
    let empty = format!("# SPDX-License-Identifier: CC-BY-4.0\n# Source:  \n{ROWS}");
    assert_eq!(check("empty", &empty, 1, &[]), (Some(0), want.clone()));
    let windows = empty.replace('\n', "\r\n");
    assert_eq!(check("empty_crlf", &windows, 1, &[]), (Some(0), want));
}

#[test]
fn c1_a_file_of_several_parts_is_reported_once() {
    let want = vec![format!("iv.csv:1: warning W0096: {TEXT}")];
    assert_eq!(check("shared", ROWS, 3, &[]), (Some(0), want));
}

#[test]
fn c2_a_file_with_its_source_has_no_warning() {
    let text = format!("# Source: own estimate\n{ROWS}");
    let windows = text.replace('\n', "\r\n");
    let mark = format!("\u{feff}{text}");
    let behind = format!("#\n# Source:\n{ROWS}#Source: own estimate\n");
    for (name, iv) in [
        ("with", &text),
        ("with_crlf", &windows),
        ("with_mark", &mark),
        ("behind", &behind),
    ] {
        let got = check(name, iv, 2, &["--deny-warnings"]);
        assert_eq!(got, (Some(0), vec![]), "{name}");
    }
}

/// A broken file has its error only.
#[test]
fn a_broken_file_has_no_second_message() {
    let (code, found) = check("broken", "voltage,current\nV,A\n0,0\n1,x\n", 1, &[]);
    assert_eq!(code, Some(1));
    assert_eq!(found, ["iv.csv:4: error E0091: `x` is not a plain number"]);
}

#[test]
fn explain_has_the_text_of_the_code() {
    let out = run(&["explain", "W0096"]);
    assert!(out.status.success(), "{}", describe(&out));
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.starts_with("# W0096: curve file without source"));
}
