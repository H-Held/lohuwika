// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `docs/api/layout.md` describes CLI, config format, JSON fields and every error code.

use std::fs;

const DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/api/layout.md");
const SRC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src");

/// Required parts of the doc that are missing.
fn missing(doc: &str, codes: &[String]) -> Vec<String> {
    let mut need: Vec<String> = [
        "## Command line",
        "## Exit codes and errors",
        "## Config file `lohuwika-layout.toml`",
        "## JSON (`--json`)",
        "## Baseline (`--save-baseline`, `--compare`)",
        "`board_sha256`, `config_sha256`",
        "`truncated`",
        "[[group]]",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    need.extend(codes.iter().map(|c| format!("| {c} |")));
    need.into_iter()
        .filter(|n| !doc.contains(n.as_str()))
        .collect()
}

/// Every code `"<prefix>..."` (5 characters, `E` and 4 digits) in the files of `dirs`, sorted,
/// without repeats.
fn codes(dirs: &[&str], prefix: &str) -> Vec<String> {
    let quoted = format!("\"{prefix}");
    let mut codes = Vec::new();
    for dir in dirs {
        for e in fs::read_dir(dir).expect("src").filter_map(Result::ok) {
            let text = fs::read_to_string(e.path()).unwrap_or_default();
            for (p, _) in text.match_indices(&quoted) {
                let Some(code) = text.get(p + 1..p + 6) else {
                    continue;
                };
                if code[1..].chars().all(|c| c.is_ascii_digit()) {
                    codes.push(code.to_owned());
                }
            }
        }
    }
    codes.sort();
    codes.dedup();
    codes
}

/// Every `"E07nn"` used in the top level of the source.
fn codes_in_source() -> Vec<String> {
    codes(&[SRC], "E07")
}

#[test]
fn doc_covers_cli_config_json_and_all_codes() {
    let codes = codes_in_source();
    assert_eq!(codes.first().map(String::as_str), Some("E0700"));
    assert!(codes.len() >= 9, "{codes:?}");
    let doc = fs::read_to_string(DOC).expect("docs/api/layout.md");
    assert_eq!(missing(&doc, &codes), Vec::<String>::new());
}

#[test]
fn doc_check_finds_a_missing_code() {
    let doc = fs::read_to_string(DOC).expect("docs/api/layout.md");
    let broken = doc.replace("| E0704 |", "| E07O4 |");
    assert_eq!(
        missing(&broken, &codes_in_source()),
        vec!["| E0704 |".to_owned()]
    );
}

#[test]
fn doc_covers_the_dc_tool_and_its_codes() {
    // LoHuWiKa#036: every `E09nn` of the source has a row, and the dc sections exist.
    let dc_dir = format!("{SRC}/dc");
    let codes = codes(&[SRC, &dc_dir], "E09");
    // TC-068-1: E0960 of `--ipc-check` (LoHuWiKa#068).
    assert_eq!(
        codes,
        ["E0900", "E0901", "E0902", "E0903", "E0904", "E0960"]
    );
    let doc = fs::read_to_string(DOC).expect("docs/api/layout.md");
    for need in codes.iter().map(|c| format!("| {c} |")).chain(
        [
            "## Tool `dc`: DC current in the copper (LoHuWiKa#036)",
            "[[dc_source]]",
            "[[dc_element]]",
            "`--loss-out <file>`",
            "`conservation_error_ppb`",
        ]
        .map(str::to_owned),
    ) {
        assert!(doc.contains(&need), "missing in layout.md: {need}");
    }
}

#[test]
fn doc_covers_the_field_tool_and_its_codes() {
    // LoHuWiKa#046: every `E094n` of `src/field` has a row, and the field sections exist.
    let field_dir = format!("{SRC}/field");
    let codes = codes(&[&field_dir], "E094");
    assert_eq!(codes, ["E0940", "E0941", "E0942"]);
    let doc = fs::read_to_string(DOC).expect("docs/api/layout.md");
    for need in codes.iter().map(|c| format!("| {c} |")).chain(
        [
            "## Tool `field`: current flow on the board (LoHuWiKa#046)",
            "[field]",
            "`--view <file>`",
            "`hotspots.necks`",
            "Henry agreed to mV",
        ]
        .map(str::to_owned),
    ) {
        assert!(doc.contains(&need), "missing in layout.md: {need}");
    }
}
