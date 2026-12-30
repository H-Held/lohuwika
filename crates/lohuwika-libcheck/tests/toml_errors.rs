// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Malformed TOML files (tests/fixtures/toml_errors): each must give exactly one
//! E0001 at the stated line and column, with the stated message, in text and
//! JSON output, and exit code 1. Byte-level UTF-8 errors are included.

mod common;

use std::path::PathBuf;
use std::process::Command;

/// (file, line, column, message)
const CASES: &[(&str, usize, usize, &str)] = &[
    (
        "array_missing_comma.toml",
        1,
        8,
        r#"TOML syntax error: expected `,` or `]` between array values, found `2`"#,
    ),
    (
        "control_char_in_string.toml",
        1,
        10,
        r#"TOML syntax error: Error while parsing string: unescaped control characters other than TAB (U+0009) are explicitly prohibited"#,
    ),
    (
        "control_char_outside_string.toml",
        1,
        6,
        r#"TOML syntax error: the control character U+0007 is not allowed after the value: a value must be followed by the end of the line or a comment"#,
    ),
    (
        "dotted_then_plain_redefined.toml",
        2,
        1,
        r#"TOML syntax error: key `a` is defined more than once in this table: each key may be set only once"#,
    ),
    (
        "duplicate_key.toml",
        2,
        1,
        r#"TOML syntax error: key `a` is defined more than once in this table: each key may be set only once"#,
    ),
    (
        "duplicate_table.toml",
        3,
        1,
        r#"TOML syntax error: table `[t]` is defined more than once: each table header may be used only once"#,
    ),
    (
        "empty_table_name.toml",
        1,
        2,
        r#"TOML syntax error: the table name is empty: write a name between the brackets, for example [name]"#,
    ),
    (
        "float_without_fraction.toml",
        1,
        7,
        r#"TOML syntax error: invalid number: a decimal point must be followed by digits"#,
    ),
    (
        "inline_table_trailing_comma.toml",
        1,
        12,
        r#"TOML syntax error: a trailing comma is not allowed in an inline table: remove the `,` before `}`"#,
    ),
    (
        "invalid_date.toml",
        1,
        10,
        r#"TOML syntax error: invalid date or time: a value is out of range (month 01-12, day 01-31, hour 00-23, minute and second 00-59)"#,
    ),
    (
        "invalid_escape.toml",
        1,
        10,
        r#"TOML syntax error: unknown escape sequence `\q` in a string; valid escapes are \b \t \n \f \r \" \\ \uXXXX \UXXXXXXXX"#,
    ),
    (
        "invalid_integer.toml",
        1,
        7,
        r#"TOML syntax error: `x` is not allowed after the value: a value must be followed by the end of the line or a comment"#,
    ),
    (
        "invalid_unicode_escape.toml",
        1,
        9,
        r#"TOML syntax error: invalid \u escape: expected 4 hexadecimal digits after \u"#,
    ),
    (
        "invalid_utf8_byte.toml",
        2,
        5,
        r#"TOML syntax error: the file is not valid UTF-8: byte 0xFF is not part of a UTF-8 character; save TOML files as UTF-8"#,
    ),
    (
        "invalid_utf8_in_string.toml",
        1,
        9,
        r#"TOML syntax error: the file is not valid UTF-8: byte 0xC3 is not part of a UTF-8 character; save TOML files as UTF-8"#,
    ),
    (
        "invalid_value_character.toml",
        1,
        5,
        r#"TOML syntax error: invalid value, found `@`: a value must be a string ("..."), a number, true or false, a date, an array or an inline table"#,
    ),
    (
        "junk_after_table_header.toml",
        1,
        5,
        r#"TOML syntax error: `x` is not allowed after the table header `[a] x`: only a comment may follow it"#,
    ),
    (
        "key_with_space.toml",
        1,
        3,
        r#"TOML syntax error: expected `=` after the key, found `b`"#,
    ),
    (
        "leading_zero_integer.toml",
        1,
        6,
        r#"TOML syntax error: leading zeros are not allowed in numbers: remove them"#,
    ),
    (
        "line_without_key.toml",
        1,
        1,
        r#"TOML syntax error: a line must start with a key, but this line starts with `=`"#,
    ),
    (
        "missing_equals.toml",
        1,
        6,
        r#"TOML syntax error: expected `=` after the key, found `"`"#,
    ),
    (
        "missing_value.toml",
        1,
        7,
        r#"TOML syntax error: missing value after `=`: write a value such as "text", 1, true or [1, 2]"#,
    ),
    (
        "missing_value_eof.toml",
        1,
        8,
        r#"TOML syntax error: missing value after `=`: write a value such as "text", 1, true or [1, 2]"#,
    ),
    (
        "misspelled_bool.toml",
        1,
        5,
        r#"TOML syntax error: invalid value `tru`: a value must be a string ("..."), a number, true or false, a date, an array or an inline table; did you mean `true`?"#,
    ),
    (
        "newline_in_basic_string.toml",
        1,
        14,
        r#"TOML syntax error: Error while parsing string: unescaped control characters other than TAB (U+0009) are explicitly prohibited"#,
    ),
    (
        "text_after_value.toml",
        1,
        7,
        r#"TOML syntax error: `b` is not allowed after the value: a value must be followed by the end of the line or a comment"#,
    ),
    (
        "unclosed_array.toml",
        1,
        10,
        r#"TOML syntax error: the array is not closed: expected `]`, found the end of the line"#,
    ),
    (
        "unclosed_inline_table.toml",
        1,
        12,
        r#"TOML syntax error: the inline table is not closed: expected `}` on the same line"#,
    ),
    (
        "unclosed_table_header.toml",
        1,
        6,
        r#"TOML syntax error: the table header is not closed: expected `]` after the table name, found the end of the line"#,
    ),
    (
        "unterminated_basic_string.toml",
        1,
        12,
        r#"TOML syntax error: Error while parsing string: unescaped control characters other than TAB (U+0009) are explicitly prohibited"#,
    ),
    (
        "unterminated_basic_string_eof.toml",
        1,
        12,
        r#"TOML syntax error: the string is not closed: add the closing quote"#,
    ),
    (
        "unterminated_literal_string.toml",
        1,
        12,
        r#"TOML syntax error: the string is not closed on this line: add the closing quote before the end of the line"#,
    ),
];

fn corpus_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/toml_errors")
}

fn run_in_corpus(file: &str, extra: &[&str]) -> std::process::Output {
    let mut args: Vec<&str> = vec!["check"];
    args.extend_from_slice(extra);
    args.push(file);
    Command::new(common::tool())
        .current_dir(corpus_dir())
        .args(&args)
        .output()
        .expect("the lohuwika-libcheck test binary must start")
}

#[test]
fn every_corpus_file_has_an_expectation() {
    let mut on_disk: Vec<String> = std::fs::read_dir(corpus_dir())
        .expect("corpus directory exists")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".toml"))
        .collect();
    on_disk.sort();
    let mut listed: Vec<String> = CASES.iter().map(|c| c.0.to_string()).collect();
    listed.sort();
    assert_eq!(on_disk, listed);
    assert!(listed.len() >= 30, "the corpus has {} files", listed.len());
}

/// A data file that is not UTF-8 is reported as a malformed cell, without a panic.
#[test]
fn non_utf8_csv_cell_is_reported_without_panic() {
    let dir = corpus_dir().join("../non_utf8");
    let out = Command::new(common::tool())
        .current_dir(&dir)
        .args(["check", "--format=json", "part.toml"])
        .output()
        .expect("the lohuwika-libcheck test binary must start");
    assert_eq!(out.status.code(), Some(1), "{}", common::describe(&out));
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).expect("JSON output");
    let first = &v["diagnostics"][0];
    assert_eq!(first["code"], "E0091");
    assert_eq!(first["file"], "data/bad.csv");
    assert_eq!(first["line"], 4);
    assert_eq!(first["column"], 3);
    assert!(first["message"]
        .as_str()
        .is_some_and(|m| m.ends_with("is not a plain number")));
}

mod speed_medium {
    use super::*;

    #[test]
    fn syntax_errors_report_position_and_message_json() {
        for (file, line, col, message) in CASES {
            let out = run_in_corpus(file, &["--format=json"]);
            assert_eq!(
                out.status.code(),
                Some(1),
                "{file}: {}",
                common::describe(&out)
            );
            let v: serde_json::Value = serde_json::from_slice(&out.stdout)
                .unwrap_or_else(|e| panic!("{file}: output is not JSON ({e})"));
            let diags = v["diagnostics"].as_array().cloned().unwrap_or_default();
            assert_eq!(diags.len(), 1, "{file}: {diags:?}");
            assert_eq!(diags[0]["code"], "E0001", "{file}");
            assert_eq!(diags[0]["file"], *file, "{file}");
            assert_eq!(diags[0]["line"], *line, "{file}: line");
            assert_eq!(diags[0]["column"], *col, "{file}: column");
            assert_eq!(diags[0]["message"], *message, "{file}: message");
        }
    }

    #[test]
    fn syntax_errors_report_the_same_message_in_text_output() {
        for (file, line, col, message) in CASES {
            let out = run_in_corpus(file, &[]);
            assert_eq!(out.status.code(), Some(1), "{file}");
            let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            let head = format!("error[E0001]: {message}\n --> {file}:{line}:{col}\n");
            assert!(text.starts_with(&head), "{file}:\n{text}");
        }
    }
}
