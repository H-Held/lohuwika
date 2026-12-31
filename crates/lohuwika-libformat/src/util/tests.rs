// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Limits of the helpers; one plain case per public function is in `tests/public_api.rs`.

use super::*;

#[test]
fn a_suggestion_allows_one_edit_per_started_three_characters() {
    // Limit = ceil(len / 3): 3 characters 1, 4 characters 2.
    assert_eq!(suggest("abx", &["abc"]), "abc");
    assert_eq!(suggest("axx", &["abc"]), "");
    assert_eq!(suggest("abxx", &["abcd"]), "abcd");
    assert_eq!(suggest("axxx", &["abcd"]), "");
}

#[test]
fn a_prefix_of_three_characters_counts_as_close() {
    assert_eq!(suggest("res", &["resistance"]), "resistance");
    assert_eq!(suggest("re", &["resistance"]), "");
}

#[test]
fn a_case_difference_is_suggested_but_an_exact_word_is_not() {
    assert_eq!(suggest("ohm", &["Ohm"]), "Ohm");
    assert_eq!(suggest("Ohm", &["Ohm"]), "");
    assert_eq!(suggest("x", &[""]), "");
}

#[test]
fn a_hint_lists_the_candidates_when_none_is_close() {
    assert_eq!(
        suggestion_hint("zzzzzz", &["name", "unit", "min"], "keys", 2),
        "allowed keys: `name`, `unit`, ..."
    );
}

#[test]
fn join_quoted_marks_only_omitted_items() {
    assert_eq!(join_quoted(&["a", "b"], 2), "`a`, `b`");
    assert_eq!(join_quoted(&["a", "b", "c"], 2), "`a`, `b`, ...");
}

#[test]
fn version_numbers_have_at_most_nine_digits_and_no_leading_zero() {
    let v = parse_semver("999999999.0.10").expect("nine digits");
    assert_eq!((v.major, v.minor, v.patch), (999_999_999, 0, 10));
    for text in [
        "1000000000.0.0",
        "0.01.0",
        "0.0.00",
        "1..3",
        "1.2.3.4",
        "v1.2.3",
        "1.2.+3",
        "1.2.3-",
        "1.2.3-a_b",
        "1.2.3+build",
    ] {
        assert!(parse_semver(text).is_none(), "{text:?}");
    }
}

#[test]
fn each_comparator_includes_or_excludes_its_own_version() {
    let holds = |req: &str, v: &str| {
        version_satisfies(
            &parse_semver(v).expect("version"),
            &parse_version_req(req).expect("requirement"),
        )
    };
    // (requirement, below, equal, above) for 1.2.3 (SPEC section 2).
    for (req, below, equal, above) in [
        ("=1.2.3", false, true, false),
        ("1.2.3", false, true, false),
        (">1.2.3", false, false, true),
        (">=1.2.3", false, true, true),
        ("<1.2.3", true, false, false),
        ("<=1.2.3", true, true, false),
    ] {
        assert_eq!(holds(req, "1.2.2"), below, "{req} below");
        assert_eq!(holds(req, "1.2.3"), equal, "{req} equal");
        assert_eq!(holds(req, "1.2.4"), above, "{req} above");
    }
    // `~`: same major and minor, at least the given version.
    assert!(holds("~1.2.3", "1.2.9"));
    assert!(!holds("~1.2.3", "1.2.2") && !holds("~1.2.3", "1.3.0") && !holds("~1.2.3", "2.2.3"));
    // `^`: same major, at least the given version.
    assert!(holds("^1.2.3", "1.9.0"));
    assert!(!holds("^1.2.3", "1.2.2") && !holds("^1.2.3", "2.0.0"));
    // All comparators must hold.
    assert!(holds(">=1.0.0, <2.0.0", "1.9.9"));
    assert!(!holds(">=1.0.0, <2.0.0", "2.0.0"));
}

#[test]
fn an_empty_or_bad_comparator_rejects_the_whole_requirement() {
    for text in [
        ">=1.0.0,",
        ",1.0.0",
        ">= 1.0",
        "=>1.0.0",
        "1.0.0 2.0.0",
        "  ",
    ] {
        assert!(parse_version_req(text).is_none(), "{text:?}");
    }
}

#[test]
fn iso_date_checks_month_and_day_ranges_and_separators() {
    for text in ["2026-01-01", "2026-12-31"] {
        assert!(is_iso_date(text), "{text}");
    }
    for text in [
        "2026-00-10",
        "2026-13-10",
        "2026-10-00",
        "2026-10-32",
        "2026/10/10",
        "2026-10/10",
        "2x26-10-10",
        "2026-10-100",
    ] {
        assert!(!is_iso_date(text), "{text}");
    }
}

#[test]
fn a_name_may_not_start_or_continue_with_a_forbidden_character() {
    assert!(!is_library_name("-a") && !is_library_name("") && !is_library_name("a.b"));
    assert!(!is_category("a/") && !is_category("/a") && !is_category("A/b"));
    assert!(!is_part_id("generic_R") && !is_part_id("Generic_r"));
    assert!(!is_element_name("_r") && !is_element_name("r.1") && !is_element_name(""));
}

#[test]
fn fmt_g_switches_notation_after_rounding_to_six_digits() {
    // C %g: scientific for an exponent below -4 or from 6 on, taken after rounding.
    for (v, want) in [
        (999_999.0, "999999"),
        (999_999.4, "999999"),
        (999_999.6, "1e+06"),
        (1_234_567.0, "1.23457e+06"),
        (0.0001, "0.0001"),
        (0.000_099_999_96, "0.0001"),
        (0.000_099_999, "9.9999e-05"),
        (-2.5e-7, "-2.5e-07"),
        (1e100, "1e+100"),
        (-0.0, "-0"),
        (f64::NEG_INFINITY, "-inf"),
    ] {
        assert_eq!(fmt_g(v), want, "{v:e}");
    }
}

#[test]
fn json_escape_keeps_other_characters() {
    assert_eq!(
        json_escape("\\\r\t\u{1f} \u{e9}"),
        "\\\\\\r\\t\\u001f \u{e9}"
    );
}

#[test]
fn display_path_strips_every_leading_dot_slash_only() {
    assert_eq!(display_path("./.\\a/./b"), "a/./b");
    assert_eq!(display_path("../a"), "../a");
}

#[test]
fn the_first_byte_that_is_not_utf8_is_placed_by_line_and_byte_column() {
    // Byte order mark and CR do not count; the column counts bytes (é takes two).
    let text = b"\xef\xbb\xbfab\r\ncd\r\xc3\xa9\xfc";
    assert_eq!(not_utf8(text), Some((3, 3, 0xfc)));
    assert_eq!(not_utf8(b"\xfc"), Some((1, 1, 0xfc)));
    assert_eq!(not_utf8(b"\xef\xbb\xbfa\n\xc3\xa9"), None);
}
