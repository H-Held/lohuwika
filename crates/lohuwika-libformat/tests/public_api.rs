// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! One positive and one negative test for every public function of
//! lohuwika-libformat. Negative tests assert the exact code and message where
//! the function reports diagnostics.

use std::path::{Path, PathBuf};

use lohuwika_libformat::csv::{check_increasing, load_csv};
use lohuwika_libformat::ctx::{matches, opt, req, vt_name, Ctx, Misplaced, VT};
use lohuwika_libformat::diag::{
    find_code, render_report_json, render_report_text, Diagnostics, Loc, Severity, CODES,
};
use lohuwika_libformat::expr::{
    builtin_functions, find_function, is_reserved_name, parse_assignment, parse_expression, UseKind,
};
use lohuwika_libformat::library::{glob_files, has_wildcards, ConflictPolicy, LibrarySet};
use lohuwika_libformat::part::{check_part_file, check_part_set};
use lohuwika_libformat::paths::{
    canonical_key, fs_join, is_dir, is_file, join_display, lexically_normal, parent_dir,
    parent_display,
};
use lohuwika_libformat::toml;
use lohuwika_libformat::units::{
    is_known_unit, known_units, parse_quantity, unit_suggestion, QuantityError,
};
use lohuwika_libformat::util::*;

fn library() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../library")
}

fn tmp(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("libformat-api")
        .join(name);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

fn write(path: &Path, text: &str) -> String {
    std::fs::write(path, text).expect("write fixture");
    path.to_string_lossy().into_owned()
}

// ------------------------------------------------------------------ diag

#[test]
fn find_code_is_case_insensitive() {
    assert_eq!(find_code("e0004").map(|c| c.code), Some("E0004"));
}

#[test]
fn find_code_rejects_unknown_code() {
    assert!(find_code("E9999").is_none());
}

#[test]
fn code_table_is_sorted_and_complete() {
    // TC-109-1: 58 -> 61, LoHuWiKa#109 adds E1370 to E1372 (docs/TEST_CHANGES.md).
    // TC-177-3: 61 -> 63, LoHuWiKa#177 adds E1471 and E1472.
    // TC-288-1: 63 -> 64, LoHuWiKa#288 adds W0096.
    // TC-296-1: 64 -> 78, LoHuWiKa#296 adds E0260 to E0273.
    // TC-319-3: 78 -> 79, LoHuWiKa#319 adds E0206 (docs/TEST_CHANGES.md).
    // TC-216-1: 79 -> 80, LoHuWiKa#216 adds E0501 (docs/TEST_CHANGES.md).
    // TC-038-1: 80 -> 83, LoHuWiKa#038 adds E0920 to E0922 (docs/TEST_CHANGES.md).
    assert_eq!(CODES.len(), 83);
    // ascending by the number after the letter (E0040 before W0041)
    let numbers: Vec<&str> = CODES.iter().map(|c| &c.code[1..]).collect();
    assert!(numbers.windows(2).all(|w| w[0] < w[1]), "{numbers:?}");
    assert_eq!(
        find_code("W0041").map(|c| c.severity),
        Some(Severity::Warning)
    );
}

#[test]
fn severity_names() {
    assert_eq!(Severity::Error.name(), "error");
    assert_eq!(Severity::Warning.name(), "warning");
}

#[test]
fn loc_new_builds_location() {
    let l = Loc::new("a.toml", 3, 4);
    assert_eq!((l.file.as_str(), l.line, l.col), ("a.toml", 3, 4));
    assert_eq!(Loc::default().line, 0, "default is the whole file");
}

#[test]
fn report_takes_severity_from_table() {
    let mut d = Diagnostics::new();
    d.report("W0041", Loc::new("f", 1, 1), "m", "", 1);
    d.report("E0004", Loc::new("f", 2, 1), "m", "", 1);
    assert_eq!((d.errors(), d.warnings()), (1, 1));
}

#[test]
fn report_unknown_code_counts_as_error() {
    let mut d = Diagnostics::new();
    d.report("X9999", Loc::new("f", 1, 1), "m", "", 1);
    assert_eq!(d.errors(), 1);
    assert_eq!(d.items()[0].code, "X9999");
}

#[test]
fn report_at_uses_caret_of_one() {
    let mut d = Diagnostics::new();
    d.report_at("E0005", Loc::new("f", 1, 1), "missing");
    assert_eq!(d.items()[0].len, 1);
    assert!(d.items()[0].hint.is_empty());
}

#[test]
fn report_clamps_caret_length() {
    let mut d = Diagnostics::new();
    d.report("E0005", Loc::new("f", 1, 1), "m", "", 0);
    assert_eq!(d.items()[0].len, 1, "a caret is at least one character");
}

#[test]
fn add_source_first_text_wins() {
    let mut d = Diagnostics::new();
    d.add_source("f.toml", "first = 1\n");
    d.add_source("f.toml", "second = 2\n");
    d.report("E0004", Loc::new("f.toml", 1, 1), "m", "", 5);
    let text = d.render_text(&d.items()[0].clone());
    assert!(text.contains("1 | first = 1"), "{text}");
    assert!(!text.contains("second"));
}

#[test]
fn finalize_sorts_and_removes_exact_duplicates() {
    let mut d = Diagnostics::new();
    d.report("E0004", Loc::new("b.toml", 1, 1), "x", "", 1);
    d.report("E0004", Loc::new("a.toml", 9, 1), "x", "", 1);
    d.report("E0004", Loc::new("a.toml", 9, 1), "x", "other hint", 1);
    d.finalize();
    assert_eq!(
        d.items().len(),
        2,
        "same code, message and location are duplicates"
    );
    assert_eq!(d.items()[0].loc.file, "a.toml");
}

#[test]
fn finalize_keeps_different_messages() {
    let mut d = Diagnostics::new();
    d.report("E0004", Loc::new("a.toml", 1, 1), "one", "", 1);
    d.report("E0004", Loc::new("a.toml", 1, 1), "two", "", 1);
    d.finalize();
    assert_eq!(d.items().len(), 2);
}

#[test]
fn error_and_warning_counts_are_zero_when_empty() {
    let d = Diagnostics::new();
    assert_eq!((d.errors(), d.warnings()), (0, 0));
    assert!(d.items().is_empty());
}

#[test]
fn render_text_shows_snippet_caret_and_hint() {
    let mut d = Diagnostics::new();
    d.add_source("p.toml", "name = \"x\"\n");
    d.report(
        "E0012",
        Loc::new("p.toml", 1, 8),
        "bad name",
        "use lower case",
        3,
    );
    let item = d.items()[0].clone();
    let text = d.render_text(&item);
    assert!(text.starts_with("error[E0012]: bad name\n"));
    assert!(text.contains("1 | name = \"x\"\n"));
    assert!(text.contains("  |        ^^^\n"), "{text}");
    assert!(text.ends_with(" = hint: use lower case\n"));
}

#[test]
fn render_text_without_source_has_no_snippet() {
    let mut d = Diagnostics::new();
    d.report(
        "E0002",
        Loc::new("missing.toml", 0, 0),
        "cannot read",
        "",
        1,
    );
    let text = d.render_text(&d.items()[0].clone());
    assert_eq!(text, "error[E0002]: cannot read\n--> missing.toml\n");
}

#[test]
fn render_report_text_summary_and_details_line() {
    let mut d = Diagnostics::new();
    d.report("E0004", Loc::new("f", 1, 1), "m", "", 1);
    let text = render_report_text(&d, 1);
    assert!(text.ends_with("checked 1 file: 1 error, 0 warnings\nFor details on a code, run `lohuwika-libcheck explain E0004`.\n"), "{text}");
}

#[test]
fn render_report_text_without_diagnostics() {
    let text = render_report_text(&Diagnostics::new(), 0);
    assert_eq!(text, "checked 0 files: 0 errors, 0 warnings\n");
}

#[test]
fn render_report_json_contains_items_and_summary() {
    let mut d = Diagnostics::new();
    d.report("E0004", Loc::new("f", 2, 3), "say \"hi\"", "h", 4);
    let json = render_report_json(&d, 2);
    let v: serde_json::Value = serde_json::from_str(&json).expect("valid JSON");
    assert_eq!(v["diagnostics"][0]["message"], "say \"hi\"");
    assert_eq!(v["diagnostics"][0]["column"], 3);
    assert_eq!(v["summary"]["files"], 2);
}

#[test]
fn render_report_json_empty_list() {
    let json = render_report_json(&Diagnostics::new(), 0);
    assert!(json.contains("\"diagnostics\": [],"), "{json}");
    serde_json::from_str::<serde_json::Value>(&json).expect("valid JSON");
}

// ------------------------------------------------------------------ util

#[test]
fn c_space_set() {
    assert!(is_c_space(' ') && is_c_space('\t') && is_c_space('\x0b'));
    assert!(!is_c_space('a'));
}

#[test]
fn edit_distance_known_value() {
    assert_eq!(edit_distance("kitten", "sitting"), 3);
    assert_eq!(edit_distance("", "abc"), 3);
}

#[test]
fn to_lower_is_ascii_only() {
    assert_eq!(to_lower("AbC"), "abc");
    assert_eq!(to_lower("\u{c9}"), "\u{c9}");
}

#[test]
fn suggest_finds_close_word() {
    assert_eq!(suggest("nmae", &["name", "value"]), "name");
}

#[test]
fn suggest_rejects_distant_word() {
    assert_eq!(suggest("zzzzzz", &["name"]), "");
}

#[test]
fn suggestion_hint_did_you_mean() {
    assert_eq!(
        suggestion_hint("nmae", &["name"], "keys", 12),
        "did you mean `name`?"
    );
}

#[test]
fn suggestion_hint_without_candidates() {
    let none: [&str; 0] = [];
    assert_eq!(
        suggestion_hint("x", &none, "keys", 12),
        "no keys is defined here"
    );
}

#[test]
fn join_quoted_limits_items() {
    assert_eq!(join_quoted(&["a", "b"], 0), "`a`, `b`");
    assert_eq!(join_quoted(&["a", "b"], 1), "`a`, ...");
}

#[test]
fn join_quoted_empty() {
    let none: [&str; 0] = [];
    assert_eq!(join_quoted(&none, 0), "");
}

#[test]
fn trim_removes_c_space() {
    assert_eq!(trim("  x \t"), "x");
    assert_eq!(trim("x"), "x");
}

#[test]
fn split_keeps_empty_pieces() {
    assert_eq!(split("a,b", ','), vec!["a", "b"]);
    assert_eq!(split("", ','), vec![""]);
}

#[test]
fn json_escape_quotes_and_controls() {
    assert_eq!(json_escape("a\"b\n"), "a\\\"b\\n");
    assert_eq!(json_escape("\u{1}"), "\\u0001");
}

#[test]
fn display_path_uses_forward_slashes() {
    assert_eq!(display_path(".\\x\\y"), "x/y");
    assert_eq!(display_path("a/b"), "a/b");
}

#[test]
fn read_text_reads_existing_file() {
    let p = library().join("tests/valid/part_minimal.toml");
    assert!(read_text(&p).is_some_and(|t| t.contains("format_version")));
}

#[test]
fn read_text_missing_file_is_none() {
    assert!(read_text(&library().join("tests/no_such_file.toml")).is_none());
}

#[test]
fn lower_ident_rules() {
    assert!(is_lower_ident("abc_1"));
    assert!(!is_lower_ident("Abc") && !is_lower_ident("1a") && !is_lower_ident(""));
}

#[test]
fn part_id_rules() {
    assert!(is_part_id("generic_r_1"));
    assert!(!is_part_id("generic_") && !is_part_id("resistor"));
}

#[test]
fn pin_name_rules() {
    assert!(is_pin_name("A_1"));
    assert!(!is_pin_name("a-b"));
}

#[test]
fn element_name_rules() {
    assert!(is_element_name("R1"));
    assert!(!is_element_name("1R"));
}

#[test]
fn library_name_rules() {
    assert!(is_library_name("lib-x"));
    assert!(!is_library_name("Lib"));
}

#[test]
fn category_rules() {
    assert!(is_category("passive/resistor"));
    assert!(!is_category("a//b"));
}

#[test]
fn iso_date_rules() {
    assert!(is_iso_date("2026-11-27"));
    assert!(!is_iso_date("2026-13-01") && !is_iso_date("2026-1-01"));
}

#[test]
fn semver_parsing() {
    let v = parse_semver("1.2.3-rc.1").expect("valid");
    assert_eq!(
        (v.major, v.minor, v.patch, v.pre.as_str()),
        (1, 2, 3, "rc.1")
    );
    assert!(parse_semver("1.2").is_none());
    assert!(parse_semver("01.2.3").is_none());
}

#[test]
fn semver_ordering() {
    use std::cmp::Ordering;
    let rel = parse_semver("1.0.0").expect("valid");
    let pre = parse_semver("1.0.0-rc").expect("valid");
    let next = parse_semver("1.0.1").expect("valid");
    assert_eq!(compare_semver(&rel, &pre), Ordering::Greater);
    assert_eq!(compare_semver(&rel, &next), Ordering::Less);
}

/// LoHuWiKa#394 C3: the list of SemVer 2.0.0 section 11, and numbers that do not fit `u64`.
#[test]
fn t394_prereleases_have_the_order_of_semver() {
    use std::cmp::Ordering;
    let list = [
        "1.0.0-alpha",
        "1.0.0-alpha.1",
        "1.0.0-alpha.beta",
        "1.0.0-beta",
        "1.0.0-beta.2",
        "1.0.0-beta.11",
        "1.0.0-rc.1",
        "1.0.0-rc.2",
        "1.0.0-rc.10",
        "1.0.0-rc.99999999999999999999",
        "1.0.0-rc.100000000000000000000",
        "1.0.0",
    ];
    let all = list.map(|v| parse_semver(v).expect(v));
    for (i, a) in all.iter().enumerate() {
        for (k, b) in all.iter().enumerate() {
            assert_eq!(compare_semver(a, b), i.cmp(&k), "{} {}", list[i], list[k]);
        }
    }
    // The text decides, not its length.
    let (long, short) = ("1.0.0-alphabet", "1.0.0-beta");
    let order = compare_semver(
        &parse_semver(long).expect(long),
        &parse_semver(short).expect(short),
    );
    assert_eq!(order, Ordering::Less);
}

/// LoHuWiKa#402 C1, C2: the form of a prerelease (SemVer 2.0.0 section 9).
#[test]
fn t402_only_well_formed_prereleases_are_versions() {
    for v in [
        "1.0.0-rc.1",
        "1.0.0-0",
        "1.0.0-0a.x-y",
        "1.0.0-a.10.0",
        "1.0.0--",
    ] {
        assert!(parse_semver(v).is_some(), "{v}");
    }
    for v in [
        "1.0.0-rc.01",
        "1.0.0-rc..1",
        "1.0.0-.",
        "1.0.0-",
        "1.0.0-00",
        "1.0.0-a.",
        "1.0.0-ä",
    ] {
        assert!(parse_semver(v).is_none(), "{v}");
    }
}

/// LoHuWiKa#394 C1, C2: the rule of `^` as `library/SPEC.md` says it.
#[test]
fn t394_caret_keeps_the_first_number_that_is_not_0() {
    let fits = |req: &str, v: &str| {
        version_satisfies(
            &parse_semver(v).expect(v),
            &parse_version_req(req).expect(req),
        )
    };
    for (req, v) in [("^0.2.0", "0.2.5"), ("^1.2.0", "1.9.0")] {
        assert!(fits(req, v), "{req} {v}");
    }
    for (req, v) in [
        ("^0.2.0", "0.3.0"),
        ("^1.2.0", "2.0.0"),
        ("^0.2.3", "0.2.2"),
    ] {
        assert!(!fits(req, v), "{req} {v}");
    }
    let spec = include_str!("../../../library/SPEC.md");
    assert!(spec.contains("`^0.2.0` accepts `0.2.5`, not `0.3.0`"));
}

#[test]
fn version_requirement_parsing() {
    assert_eq!(
        parse_version_req(">=1.0.0, <2.0.0").map(|r| r.len()),
        Some(2)
    );
    assert!(parse_version_req("").is_none());
    assert!(parse_version_req("=").is_none());
}

#[test]
fn version_requirement_satisfaction() {
    let req = parse_version_req("^1.2.0").expect("valid");
    assert!(version_satisfies(
        &parse_semver("1.5.0").expect("valid"),
        &req
    ));
    assert!(!version_satisfies(
        &parse_semver("2.0.0").expect("valid"),
        &req
    ));
}

#[test]
fn normalize_newlines_converts_crlf_and_cr() {
    assert_eq!(normalize_newlines("a\r\nb\rc"), "a\nb\nc");
    assert_eq!(normalize_newlines("abc"), "abc");
}

#[test]
fn fmt_g_matches_c_percent_g() {
    assert_eq!(fmt_g(1000.0), "1000");
    assert_eq!(fmt_g(0.00123), "0.00123");
    assert_eq!(fmt_g(1e-5), "1e-05");
    assert_eq!(fmt_g(2.0), "2");
    assert_eq!(fmt_g(f64::INFINITY), "inf");
    assert_eq!(fmt_g(f64::NAN), "nan");
}

// ------------------------------------------------------------------ units

#[test]
fn known_unit_checks() {
    assert!(is_known_unit("Ohm"));
    assert!(!is_known_unit("ohm"));
    assert!(known_units().iter().any(|u| u == "V"));
}

#[test]
fn quantity_with_prefix() {
    let r = parse_quantity("4.7 kOhm");
    assert_eq!(r.kind(), QuantityError::None);
    assert!((r.q.value - 4700.0).abs() < 1e-9);
    assert_eq!(r.q.unit, "Ohm");
    assert!(r.q.has_prefix);
}

#[test]
fn quantity_plain_unit() {
    let r = parse_quantity("1 V");
    assert_eq!((r.q.value, r.q.unit.as_str()), (1.0, "V"));
}

#[test]
fn quantity_malformed_number() {
    assert_eq!(parse_quantity("1.2.3").kind(), QuantityError::Malformed);
    assert_eq!(parse_quantity("").kind(), QuantityError::Malformed);
}

#[test]
fn quantity_unknown_unit() {
    let r = parse_quantity("5 bogus");
    assert_eq!(r.kind(), QuantityError::UnknownUnit);
    assert_eq!(r.bad_unit, "bogus");
}

#[test]
fn unit_suggestion_typo() {
    assert_eq!(unit_suggestion("Ohn"), "Ohm");
    assert_eq!(unit_suggestion("zzzz"), "");
}

// ------------------------------------------------------------------ csv

fn csv_file(name: &str, text: &str) -> (String, String) {
    let p = write(&tmp("csv").join(name), text);
    (p, format!("tests/{name}"))
}

#[test]
fn csv_loads_valid_table() {
    let (p, disp) = csv_file("good.csv", "t,i\ns,A\n0,1\n1,2\n");
    let mut d = Diagnostics::new();
    let t = load_csv(&p, &disp, &mut d);
    assert!(t.ok, "{:?}", d.items());
    assert_eq!(t.names, vec!["t", "i"]);
    assert_eq!(t.column_index("i"), Some(1));
    assert!(d.items().is_empty());
}

#[test]
fn csv_column_index_missing() {
    let (p, disp) = csv_file("missing_col.csv", "t,i\ns,A\n0,1\n1,2\n");
    let mut d = Diagnostics::new();
    let t = load_csv(&p, &disp, &mut d);
    assert_eq!(t.column_index("nope"), None);
}

#[test]
fn csv_quotes_are_rejected() {
    let (p, disp) = csv_file("quoted.csv", "t,i\ns,A\n\"0\",1\n1,2\n");
    let mut d = Diagnostics::new();
    let t = load_csv(&p, &disp, &mut d);
    assert!(!t.ok);
    assert_eq!(d.items()[0].code, "E0091");
    assert_eq!(
        d.items()[0].message,
        "quotes and semicolons are not allowed in data files"
    );
}

#[test]
fn csv_missing_file_reports_e0002() {
    let mut d = Diagnostics::new();
    let t = load_csv("/no/such/file.csv", "x.csv", &mut d);
    assert!(!t.ok);
    assert_eq!(d.items()[0].code, "E0002");
    assert_eq!(d.items()[0].message, "cannot read data file");
}

#[test]
fn csv_is_cached() {
    let (p, disp) = csv_file("cached.csv", "t,i\ns,A\n0,1\n1,2\n");
    let mut d = Diagnostics::new();
    let a = load_csv(&p, &disp, &mut d);
    let b = load_csv(&p, &disp, &mut d);
    assert!(std::rc::Rc::ptr_eq(&a, &b));
}

#[test]
fn check_increasing_accepts_sorted_column() {
    let (p, disp) = csv_file("sorted.csv", "t,i\ns,A\n0,1\n1,2\n");
    let mut d = Diagnostics::new();
    let t = load_csv(&p, &disp, &mut d);
    assert!(check_increasing(&t, 0, &disp, &mut d));
    assert!(d.items().is_empty());
}

#[test]
fn check_increasing_reports_e0092_once() {
    let (p, disp) = csv_file("unsorted.csv", "t,i\ns,A\n0,1\n0,2\n");
    let mut d = Diagnostics::new();
    let t = load_csv(&p, &disp, &mut d);
    assert!(!check_increasing(&t, 0, &disp, &mut d));
    assert!(!check_increasing(&t, 0, &disp, &mut d));
    assert_eq!(d.items().len(), 1);
    assert_eq!(d.items()[0].code, "E0092");
    assert_eq!(
        d.items()[0].message,
        "column `t` is not strictly increasing (0 is followed by 0)"
    );
}

#[test]
fn check_increasing_rejects_out_of_range_column() {
    let (p, disp) = csv_file("range.csv", "t,i\ns,A\n0,1\n1,2\n");
    let mut d = Diagnostics::new();
    let t = load_csv(&p, &disp, &mut d);
    assert!(!check_increasing(&t, 9, &disp, &mut d));
}

// ------------------------------------------------------------------ expr

#[test]
fn builtin_function_table_and_lookup() {
    assert!(builtin_functions().iter().any(|f| f.name == "sqrt"));
    assert_eq!(find_function("v").map(|f| f.name), Some("V"));
    assert!(find_function("nosuch").is_none());
}

#[test]
fn reserved_names() {
    assert!(is_reserved_name("time"));
    assert!(is_reserved_name("sqrt"));
    assert!(!is_reserved_name("resistance"));
}

#[test]
fn expression_records_names() {
    let r = parse_expression("a + 2 * b");
    assert!(r.ok);
    let names: Vec<&str> = r
        .uses
        .iter()
        .filter(|u| u.kind == UseKind::Name)
        .map(|u| u.name.as_str())
        .collect();
    assert_eq!(names, vec!["a", "b"]);
}

#[test]
fn expression_single_equals_is_error() {
    let r = parse_expression("a = 1");
    assert!(!r.ok);
    assert_eq!(
        r.error,
        "single `=` is not an operator; use `==` to compare"
    );
}

#[test]
fn expression_ends_too_early() {
    let r = parse_expression("1 +");
    assert!(!r.ok);
    assert_eq!(r.error, "expression ends too early");
}

#[test]
fn expression_empty_is_error() {
    let r = parse_expression("   ");
    assert!(!r.ok);
    assert_eq!(r.error, "empty expression");
}

#[test]
fn assignment_parses_target_and_expression() {
    let (r, target, pos) = parse_assignment("x = V(out)");
    assert!(r.ok, "{}", r.error);
    assert_eq!((target.as_str(), pos), ("x", 0));
    assert!(r
        .uses
        .iter()
        .any(|u| u.kind == UseKind::Node && u.name == "out"));
}

#[test]
fn assignment_requires_variable_form() {
    let (r, _, _) = parse_assignment("x == 1");
    assert!(!r.ok);
    assert_eq!(
        r.error,
        "an action must have the form `variable = expression`"
    );
}

// ------------------------------------------------------------------ toml

#[test]
fn toml_parse_builds_tree() {
    let t = toml::parse("a = 1\n[b]\nc = \"x\"\n").expect("valid");
    assert_eq!(t.get("a").and_then(toml::Node::as_f64), Some(1.0));
    assert_eq!(
        t.get("b")
            .and_then(toml::Node::as_table)
            .and_then(|b| b.get("c"))
            .and_then(toml::Node::as_str),
        Some("x")
    );
    assert!(t.contains("b") && !t.contains("zz"));
}

#[test]
fn toml_parse_error_has_position_and_prefix() {
    let e = toml::parse("a = \"unterminated\nb = 1\n").expect_err("invalid");
    assert!(
        e.message.starts_with("TOML syntax error: "),
        "{}",
        e.message
    );
    assert_eq!(e.pos.line, 1);
}

#[test]
fn toml_node_type_names() {
    let t = toml::parse("a = 1\nb = true\nc = 1979-05-27\n").expect("valid");
    let name = |k: &str| t.get(k).map(toml::Node::type_name);
    assert_eq!(name("a"), Some("an integer"));
    assert_eq!(name("b"), Some("a boolean"));
    assert_eq!(name("c"), Some("a date"));
}

#[test]
fn toml_positions_are_one_based() {
    let t = toml::parse("a = 1\n  b = 2\n").expect("valid");
    let b = t.entry("b").expect("entry b");
    assert_eq!((b.key_span.start.line, b.key_span.start.col), (2, 3));
}

// ------------------------------------------------------------------ ctx

#[test]
fn key_spec_helpers_and_vt_names() {
    assert!(!opt("a", VT::String).required);
    assert!(req("a", VT::String).required);
    assert_eq!(vt_name(VT::Int), "an integer");
    assert_eq!(Misplaced::new("x", "hint").hint, "hint");
}

#[test]
fn matches_checks_types() {
    let t = toml::parse("n = 3\ns = \"x\"\nl = [1, 2]\n").expect("valid");
    assert!(matches(t.get("n").expect("n"), VT::Number));
    assert!(!matches(t.get("n").expect("n"), VT::String));
    assert!(matches(t.get("l").expect("l"), VT::Array));
    assert!(!matches(t.get("l").expect("l"), VT::ArrayOfTables));
}

#[test]
fn ctx_keys_accepts_known_keys() {
    let t = toml::parse("name = \"x\"\n").expect("valid");
    let mut d = Diagnostics::new();
    let ok = Ctx::new(&mut d, "f.toml").keys(&t, "[part]", &[req("name", VT::String)], &[]);
    assert!(ok);
    assert!(d.items().is_empty());
}

#[test]
fn ctx_keys_reports_unknown_key_e0004() {
    let t = toml::parse("nmae = \"x\"\n").expect("valid");
    let mut d = Diagnostics::new();
    let ok = Ctx::new(&mut d, "f.toml").keys(&t, "[part]", &[req("name", VT::String)], &[]);
    assert!(!ok);
    assert_eq!(d.items()[0].code, "E0004");
    assert_eq!(d.items()[0].message, "unknown key `nmae` in [part]");
    assert_eq!(d.items()[0].hint, "did you mean `name`?");
}

#[test]
fn ctx_keys_reports_missing_required_e0005() {
    let t = toml::parse("zzzzzzzzzz = 1\n").expect("valid");
    let mut d = Diagnostics::new();
    Ctx::new(&mut d, "f.toml").keys(&t, "[part]", &[req("name", VT::String)], &[]);
    // the unknown key is not close to `name`, so `name` is reported missing
    assert!(d
        .items()
        .iter()
        .any(|i| i.code == "E0005" && i.message == "missing required key `name` in [part]"));
    // a close misspelling suppresses the missing-key error (as in the reference tool)
    let t2 = toml::parse("nmae = 1\n").expect("valid");
    let mut d2 = Diagnostics::new();
    Ctx::new(&mut d2, "f.toml").keys(&t2, "[part]", &[req("name", VT::String)], &[]);
    assert!(d2.items().iter().all(|i| i.code != "E0005"));
}

#[test]
fn ctx_keys_reports_wrong_type_e0006() {
    let t = toml::parse("name = 1\n").expect("valid");
    let mut d = Diagnostics::new();
    Ctx::new(&mut d, "f.toml").keys(&t, "[part]", &[req("name", VT::String)], &[]);
    assert_eq!(d.items()[0].code, "E0006");
    assert_eq!(d.items()[0].hint, "put the value in quotes");
}

#[test]
fn ctx_keys_reports_misplaced_key() {
    let t = toml::parse("pins = 1\n").expect("valid");
    let mut d = Diagnostics::new();
    Ctx::new(&mut d, "f.toml").keys(
        &t,
        "[part]",
        &[],
        &[Misplaced::new("pins", "write [[pins]]")],
    );
    assert_eq!(d.items()[0].message, "key `pins` is not allowed in [part]");
    assert_eq!(d.items()[0].hint, "write [[pins]]");
}

#[test]
fn ctx_choice_accepts_listed_value() {
    let t = toml::parse("role = \"power\"\n").expect("valid");
    let mut d = Diagnostics::new();
    let got = Ctx::new(&mut d, "f.toml").choice(&t, "role", &["power", "ground"], "[pin]");
    assert_eq!(got.as_deref(), Some("power"));
    assert!(d.items().is_empty());
}

#[test]
fn ctx_choice_rejects_other_value_e0007() {
    let t = toml::parse("role = \"pwr\"\n").expect("valid");
    let mut d = Diagnostics::new();
    let got = Ctx::new(&mut d, "f.toml").choice(&t, "role", &["power", "ground"], "[pin]");
    assert!(got.is_none());
    assert_eq!(d.items()[0].code, "E0007");
    assert_eq!(
        d.items()[0].message,
        "`role` in [pin] must be one of `power`, `ground`, found `pwr`"
    );
    // "pwr" is too far from "power" for a suggestion
    assert_eq!(d.items()[0].hint, "allowed values: `power`, `ground`");
}

#[test]
fn ctx_value_len_counts_quoted_strings() {
    let t = toml::parse("a = \"abc\"\n").expect("valid");
    let mut d = Diagnostics::new();
    let ctx = Ctx::new(&mut d, "f.toml");
    assert_eq!(ctx.value_len(t.get("a").expect("a")), 5);
}

#[test]
fn ctx_key_at_and_table_positions() {
    let t = toml::parse("[part]\nname = 1\n").expect("valid");
    let mut d = Diagnostics::new();
    let ctx = Ctx::new(&mut d, "f.toml");
    let part = t.get("part").and_then(toml::Node::as_table).expect("part");
    assert_eq!(ctx.at_table(part).line, 1);
    assert_eq!(ctx.key_at(part, "name").line, 2);
    assert_eq!(
        ctx.key_at(part, "absent").line,
        1,
        "absent key falls back to the table"
    );
}

// ------------------------------------------------------------------ paths

#[test]
fn lexically_normal_resolves_dots() {
    assert_eq!(lexically_normal("a/./b/../c"), "a/c");
    assert_eq!(lexically_normal("../x"), "../x");
    assert_eq!(lexically_normal(""), ".");
}

#[test]
fn join_display_joins_and_normalises() {
    assert_eq!(join_display("tests/a", "../b/c.toml"), "tests/b/c.toml");
    assert_eq!(join_display("", "x.toml"), "x.toml");
}

#[test]
fn parent_helpers() {
    assert_eq!(parent_display("tests/a/library.toml"), "tests/a");
    assert_eq!(parent_display("library.toml"), "");
    assert_eq!(parent_dir("tests/a/x.toml"), "tests/a");
    assert_eq!(parent_dir("x.toml"), ".");
}

#[test]
fn canonical_key_is_stable() {
    let p = library().join("tests");
    assert_eq!(
        canonical_key(&p.to_string_lossy()),
        canonical_key(&p.join(".").to_string_lossy())
    );
}

#[test]
fn canonical_key_falls_back_for_missing_path() {
    let key = canonical_key("no/such/dir/x.toml");
    assert!(key.ends_with("no/such/dir/x.toml"), "{key}");
}

#[test]
fn fs_join_and_file_checks() {
    let p = fs_join(
        &library().to_string_lossy(),
        "tests/valid/part_minimal.toml",
    );
    assert!(is_file(&p));
    assert!(!is_dir(&p));
    assert!(is_dir(&library().join("tests")));
    assert!(!is_file(&library().join("tests/none.toml")));
}

// ------------------------------------------------------------------ library

#[test]
fn library_load_reads_manifest_and_parts() {
    let mut d = Diagnostics::new();
    let mut set = LibrarySet::new();
    let path = library().join("tests/valid/manifest_dependencies/app/library.toml");
    let idx = set.load(&mut d, &path.to_string_lossy(), "app");
    assert!(set.libs[idx].manifest_ok);
    assert!(!set.libs[idx].parts.is_empty());
    assert!(set.files_read() >= 2);
    assert!(d.errors() == 0, "{:?}", d.items());
}

#[test]
fn library_load_missing_manifest_reports_e0002() {
    let mut d = Diagnostics::new();
    let mut set = LibrarySet::new();
    let idx = set.load(&mut d, "no/such/library.toml", "no/such/library.toml");
    assert!(!set.libs[idx].manifest_ok);
    assert_eq!(d.items()[0].code, "E0002");
    assert_eq!(d.items()[0].message, "cannot read library manifest");
}

#[test]
fn library_order_puts_dependencies_first() {
    let mut d = Diagnostics::new();
    let mut set = LibrarySet::new();
    let app = set.load(
        &mut d,
        &library()
            .join("tests/valid/manifest_dependencies/app/library.toml")
            .to_string_lossy(),
        "app",
    );
    let order = set.order(&[app]);
    assert_eq!(order.last(), Some(&app));
    assert!(order.len() >= 2);
}

#[test]
fn library_order_of_nothing_is_empty() {
    assert!(LibrarySet::new().order(&[]).is_empty());
}

#[test]
fn library_merge_applies_override() {
    let mut d = Diagnostics::new();
    let mut set = LibrarySet::new();
    let base = set.load(
        &mut d,
        &library()
            .join("tests/merge/base/library.toml")
            .to_string_lossy(),
        "base",
    );
    let vendor = set.load(
        &mut d,
        &library()
            .join("tests/merge/vendor/library.toml")
            .to_string_lossy(),
        "vendor",
    );
    let ordered = set.order(&[base, vendor]);
    let mut records = Vec::new();
    let merged = set.merge(&mut d, &ordered, ConflictPolicy::Error, &mut records);
    assert_eq!(merged.len(), 3);
    assert!(records.iter().any(|r| r.reason.starts_with("override")));
}

#[test]
fn library_merge_conflict_reports_e0123() {
    let mut d = Diagnostics::new();
    let mut set = LibrarySet::new();
    let base = set.load(
        &mut d,
        &library()
            .join("tests/merge/base/library.toml")
            .to_string_lossy(),
        "base",
    );
    let conflict = set.load(
        &mut d,
        &library()
            .join("tests/merge/conflict/library.toml")
            .to_string_lossy(),
        "conflict",
    );
    let ordered = set.order(&[base, conflict]);
    let mut records = Vec::new();
    set.merge(&mut d, &ordered, ConflictPolicy::Error, &mut records);
    assert!(d.items().iter().any(|x| x.code == "E0123"));
}

#[test]
fn library_merge_policy_last_keeps_later_library() {
    let mut d = Diagnostics::new();
    let mut set = LibrarySet::new();
    let base = set.load(
        &mut d,
        &library()
            .join("tests/merge/base/library.toml")
            .to_string_lossy(),
        "base",
    );
    let conflict = set.load(
        &mut d,
        &library()
            .join("tests/merge/conflict/library.toml")
            .to_string_lossy(),
        "conflict",
    );
    let ordered = set.order(&[base, conflict]);
    let mut records = Vec::new();
    set.merge(&mut d, &ordered, ConflictPolicy::Last, &mut records);
    assert!(records
        .iter()
        .any(|r| r.reason == "on-conflict=last" && r.kept_library == "merge-test-conflict"));
    assert!(d.items().iter().all(|x| x.code != "E0123"));
}

#[test]
fn glob_files_matches_pattern() {
    let files = glob_files(&library().join("tests/valid").to_string_lossy(), "*.toml");
    assert!(files.iter().any(|f| f == "part_minimal.toml"));
    assert!(files
        .iter()
        .all(|f| f.ends_with(".toml") && !f.contains('/')));
}

#[test]
fn glob_files_missing_directory_is_empty() {
    assert!(glob_files("no/such/dir", "*.toml").is_empty());
}

#[test]
fn has_wildcards_detects_patterns() {
    assert!(has_wildcards("parts/*.toml"));
    assert!(!has_wildcards("parts/a.toml"));
}

// ------------------------------------------------------------------ part

#[test]
fn check_part_file_reads_identity() {
    let mut d = Diagnostics::new();
    let p = library().join("tests/valid/part_minimal.toml");
    let info = check_part_file(
        &p.to_string_lossy(),
        "tests/valid/part_minimal.toml",
        &mut d,
    );
    assert!(info.loaded);
    assert!(info.id.starts_with("generic_"));
    assert!(d.errors() == 0, "{:?}", d.items());
}

/// LoHuWiKa#109 C11: stray-field values of `[inductor]` through the API.
#[test]
fn check_part_file_reads_inductor_stray_field() {
    let mut d = Diagnostics::new();
    let p = library().join("tests/valid/inductor_stray_field.toml");
    let info = check_part_file(&p.to_string_lossy(), "inductor_stray_field.toml", &mut d);
    assert_eq!(d.errors() + d.warnings(), 0, "{:?}", d.items());
    let ind = info.inductor.expect("[inductor]");
    assert_eq!(ind.construction, "gapped_ferrite");
    assert_eq!(ind.gap_position.as_deref(), Some("center_leg"));
    assert_eq!(ind.gap_width_mm, Some(0.3));
    assert_eq!(ind.stray_dipole, Some(2e-6));
    assert_eq!(ind.stray_axis.as_deref(), Some("z"));
    assert_eq!(ind.rated_current, Some(2.0));
    assert_eq!(ind.l_vs_current.len(), 3);
    assert!((ind.l_vs_current[1].1 - 9.5e-6).abs() < 1e-18);
}

/// LoHuWiKa#109 C12: a negative gap width is E0033 and leaves the value out.
#[test]
fn check_part_file_rejects_negative_gap_width() {
    let mut d = Diagnostics::new();
    let p = library().join("tests/invalid/E0033_inductor_gap_width.toml");
    let info = check_part_file(&p.to_string_lossy(), "gap.toml", &mut d);
    assert_eq!(d.items().len(), 1, "{:?}", d.items());
    assert_eq!(d.items()[0].code, "E0033");
    assert_eq!(
        d.items()[0].message,
        "`gap_width_mm` (-1) in [inductor] must not be negative"
    );
    assert_eq!(info.inductor.expect("[inductor]").gap_width_mm, None);
}

#[test]
fn modified_wheeler_square_and_invalid() {
    use lohuwika_libformat::part::modified_wheeler;
    let l = modified_wheeler("square", 10.0, 0.004, 0.012).expect("valid");
    // 2.34 * 4e-7 pi * 100 * 0.008 / (1 + 2.75 * 0.5)
    let hand = 2.34 * 4e-7 * std::f64::consts::PI * 100.0 * 0.008 / 2.375;
    assert!((l - hand).abs() < 1e-15);
    assert_eq!(modified_wheeler("square", 10.0, 0.012, 0.004), None);
}

#[test]
fn check_part_file_missing_reports_e0002() {
    let mut d = Diagnostics::new();
    let info = check_part_file("no/such/part.toml", "no/such/part.toml", &mut d);
    assert!(!info.loaded);
    assert_eq!(d.items()[0].code, "E0002");
    assert_eq!(d.items()[0].message, "cannot read file");
}

#[test]
fn check_part_set_reports_duplicate_ids() {
    let mut d = Diagnostics::new();
    let p = library().join("tests/valid/part_minimal.toml");
    let a = check_part_file(&p.to_string_lossy(), "a.toml", &mut d);
    let b = check_part_file(&p.to_string_lossy(), "b.toml", &mut d);
    check_part_set(&[&a, &b], &mut d, true, true);
    assert!(d.items().iter().any(|x| x.code == "E0011"));
}

#[test]
fn check_part_set_without_duplicate_check_is_silent() {
    let mut d = Diagnostics::new();
    let p = library().join("tests/valid/part_minimal.toml");
    let a = check_part_file(&p.to_string_lossy(), "a.toml", &mut d);
    let b = check_part_file(&p.to_string_lossy(), "b.toml", &mut d);
    let before = d.items().len();
    check_part_set(&[&a, &b], &mut d, false, false);
    assert_eq!(d.items().len(), before);
}

// ------------------------------------------------------- node and table API

#[test]
fn node_accessors_return_value_for_matching_type() {
    let t = toml::parse("s = \"x\"\ni = 3\nf = 1.5\nb = true\na = [1]\nt = { k = 1 }\n")
        .expect("valid");
    let get = |k: &str| t.get(k).expect("key");
    assert_eq!(get("s").as_str(), Some("x"));
    assert_eq!(get("i").as_i64(), Some(3));
    assert_eq!(get("i").as_f64(), Some(3.0));
    assert_eq!(get("f").as_f64(), Some(1.5));
    assert_eq!(get("b").as_bool(), Some(true));
    assert_eq!(get("a").as_array().map(<[toml::Node]>::len), Some(1));
    assert!(get("t").as_table().is_some_and(|x| x.contains("k")));
    assert!(get("s").is_string() && get("i").is_integer() && get("i").is_number());
    assert!(get("f").is_float() && get("f").is_number() && get("b").is_bool());
    assert!(get("a").is_array() && get("t").is_table());
}

#[test]
fn node_accessors_return_none_for_other_types() {
    let t = toml::parse("s = \"x\"\nf = 1.5\n").expect("valid");
    let get = |k: &str| t.get(k).expect("key");
    assert_eq!(get("s").as_i64(), None, "a string is not an integer");
    assert_eq!(get("s").as_f64(), None);
    assert_eq!(get("s").as_bool(), None);
    assert!(get("s").as_table().is_none() && get("s").as_array().is_none());
    assert!(!get("f").is_integer() && !get("f").is_string() && !get("f").is_bool());
}

#[test]
fn table_get_and_contains_negative_cases() {
    let t = toml::parse("a = 1\n").expect("valid");
    assert!(t.get("missing").is_none());
    assert!(t.entry("missing").is_none());
    assert!(!t.contains("missing"));
    assert_eq!(t.entry("a").map(|e| e.key.as_str()), Some("a"));
}

#[test]
fn ctx_str_boolean_strings_helpers() {
    let t = toml::parse("name = \"x\"\nflag = true\nlist = [\"a\", 1, \"b\"]\n").expect("valid");
    let mut d = Diagnostics::new();
    let ctx = Ctx::new(&mut d, "f.toml");
    assert_eq!(ctx.str(&t, "name").as_deref(), Some("x"));
    assert_eq!(ctx.str(&t, "flag"), None, "a boolean is not a string");
    assert_eq!(ctx.boolean(&t, "flag"), Some(true));
    assert_eq!(ctx.boolean(&t, "name"), None);
    assert_eq!(
        ctx.strings(&t, "list"),
        vec!["a", "b"],
        "non-string elements are skipped"
    );
    assert!(ctx.strings(&t, "absent").is_empty());
}

#[test]
fn ctx_value_len_for_non_string_and_multiline() {
    let t = toml::parse("n = 4.7\narr = [\n  1,\n  2\n]\n").expect("valid");
    let mut d = Diagnostics::new();
    let ctx = Ctx::new(&mut d, "f.toml");
    assert_eq!(
        ctx.value_len(t.get("n").expect("n")),
        3,
        "source width of a number"
    );
    assert_eq!(
        ctx.value_len(t.get("arr").expect("arr")),
        1,
        "multi-line values have a caret of one"
    );
}

#[test]
fn ctx_report_and_report1_record_diagnostics() {
    let mut d = Diagnostics::new();
    {
        let mut ctx = Ctx::new(&mut d, "f.toml");
        ctx.report("E0005", Loc::new("f.toml", 1, 1), "m1", "h1", 2);
        ctx.report1("W0041", Loc::new("f.toml", 2, 1), "m2", "h2");
    }
    assert_eq!(d.errors(), 1);
    assert_eq!(d.warnings(), 1);
    assert_eq!(d.items()[0].len, 2);
    assert_eq!(d.items()[1].hint, "h2");
}

#[test]
fn vt_names_and_matches_negative() {
    assert_eq!(vt_name(VT::Bool), "a boolean (true or false)");
    let t = toml::parse("s = \"x\"\n").expect("valid");
    assert!(!matches(t.get("s").expect("s"), VT::Bool));
    assert!(matches(t.get("s").expect("s"), VT::Any));
}

#[test]
fn quantity_error_kind_none_for_plain_number() {
    assert_eq!(parse_quantity("2").kind(), QuantityError::None);
}

#[test]
fn deep_expressions_parse_without_stack_overflow() {
    // C++ libcheck accepts 3000 nested parentheses and crashes at 10000; the parser keeps
    // its nesting on an explicit stack, so both parse on the 1 MiB default stack.
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(|| {
            let n = 10_000;
            let parens = format!("{}V(inp, inn){}", "(".repeat(n), ")".repeat(n));
            let r = parse_expression(&parens);
            assert!(r.ok, "10000 parentheses: {}", r.error);
            // Two node names and the call of V().
            assert_eq!(r.uses.len(), 3);
            let calls = format!("{}V(inp){}", "abs(".repeat(5_000), ")".repeat(5_000));
            let r = parse_expression(&calls);
            assert!(r.ok, "5000 nested calls: {}", r.error);
            // Negative: the error of a deep expression is still reported at its position.
            let bad = format!("{}1 +", "(".repeat(n));
            let r = parse_expression(&bad);
            assert!(!r.ok);
            assert_eq!(r.err_pos, bad.len());
            assert_eq!(r.error, "expression ends too early");
        })
        .expect("thread starts")
        .join()
        .expect("no stack overflow or panic");
}
