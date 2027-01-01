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
    // TC-047-3: E0943 and E0944 of `field --freq` (LoHuWiKa#047, `src/field/emc.rs`).
    assert_eq!(codes, ["E0940", "E0941", "E0942", "E0943", "E0944"]);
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

/// Sections and code rows of the `hf` tool that `doc` lacks.
fn missing_hf(doc: &str, codes: &[String]) -> Vec<String> {
    codes
        .iter()
        .map(|c| format!("| {c} |"))
        .chain(
            [
                "## Tool `hf`: high-frequency current (PEEC, LoHuWiKa#049)",
                "[hf]",
                "`--freq <list>`",
                "`frequencies[].segments`",
                "PEEC matrix ill-conditioned (cond <c>); results may be inaccurate",
            ]
            .map(str::to_owned),
        )
        .filter(|n| !doc.contains(n.as_str()))
        .collect()
}

#[test]
fn doc_covers_the_hf_tool_and_its_codes() {
    // LoHuWiKa#049: every `E095n` of `src/peec` has a row, and the hf sections exist.
    let codes = codes(&[&format!("{SRC}/peec")], "E095");
    assert_eq!(codes, ["E0950", "E0951", "E0952"]);
    let doc = fs::read_to_string(DOC).expect("docs/api/layout.md");
    assert_eq!(missing_hf(&doc, &codes), Vec::<String>::new());
    // A missing row is found.
    let broken = doc.replace("| E0951 |", "| E0915 |");
    assert_eq!(missing_hf(&broken, &codes), ["| E0951 |"]);
}

const KELVIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/layout/kelvin.md");

/// What is missing in `docs/layout/kelvin.md`: error codes, finding kinds, targets of links.
fn missing_kelvin(doc: &str) -> Vec<String> {
    let source = fs::read_to_string(format!("{SRC}/kelvin.rs")).expect("source");
    let kinds = source.split('"').filter(|s| {
        s.starts_with("kelvin_") && s.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    });
    let kinds: std::collections::BTreeSet<&str> = kinds.collect();
    let mut out: Vec<String> = kinds
        .into_iter()
        .map(|k| format!("`{k}`"))
        .chain(["E0740", "E0741"].map(str::to_owned))
        .filter(|n| !doc.contains(n.as_str()))
        .collect();
    let folder = std::path::Path::new(KELVIN).parent().expect("folder");
    for link in doc.split("](").skip(1).filter_map(|l| l.split(')').next()) {
        let (file, anchor) = link.split_once('#').unwrap_or((link, ""));
        let text = fs::read_to_string(folder.join(file)).unwrap_or_default();
        // As GitHub: lower case, spaces to `-`, only letters, digits, `-` and `_`.
        let heading = |l: &str| -> String {
            let l = l
                .trim_start_matches('#')
                .trim()
                .to_lowercase()
                .replace(' ', "-");
            l.chars()
                .filter(|c| c.is_alphanumeric() || "-_".contains(*c))
                .collect()
        };
        let found = text
            .lines()
            .any(|l| l.starts_with('#') && heading(l) == anchor);
        if text.is_empty() || !(anchor.is_empty() || found) {
            out.push(link.to_owned());
        }
    }
    out
}

/// LoHuWiKa#085 C21, C26.
#[test]
fn kelvin_doc_explains_every_finding_and_code() {
    let doc = fs::read_to_string(KELVIN).expect("docs/layout/kelvin.md");
    assert_eq!(missing_kelvin(&doc), Vec::<String>::new());
    assert!(doc.contains("youtube.com/watch?v=RnZk9kaUJ9w"));
    assert_eq!(missing_kelvin(&doc.replace("E0741", "")), ["E0741"]);
    let broken = doc
        .replace("`kelvin_no_tap`", "")
        .replace("layout.md#tool", "layout.md#tol");
    assert_eq!(
        missing_kelvin(&broken),
        [
            "`kelvin_no_tap`",
            "../api/layout.md#tol-kelvin-sense-connection-of-shunts-lohuwika085"
        ]
    );
}

/// Sections and code rows of the `peec` tool that `doc` lacks (LoHuWiKa#080).
fn missing_peec(doc: &str, codes: &[String]) -> Vec<String> {
    codes
        .iter()
        .map(|c| format!("| {c} |"))
        .chain(
            [
                "## Tool `peec`: reduced model of the board network (PRIMA, LoHuWiKa#080)",
                "`--reduce <order>`",
                "`--ports <plus>:<minus>,...`",
                "`--fmax <Hz>`",
                "`-o <model.cir>`",
                "`passivity`",
            ]
            .map(str::to_owned),
        )
        .filter(|n| !doc.contains(n.as_str()))
        .collect()
}

#[test]
fn doc_covers_the_peec_tool_and_its_codes() {
    let codes = codes(&[&format!("{SRC}/peec")], "E114");
    assert_eq!(
        codes,
        ["E1140", "E1141", "E1142", "E1143", "E1144", "E1145"]
    );
    let doc = fs::read_to_string(DOC).expect("docs/api/layout.md");
    assert_eq!(missing_peec(&doc, &codes), Vec::<String>::new());
    let broken = doc.replace("| E1144 |", "| E1414 |");
    assert_eq!(missing_peec(&broken, &codes), ["| E1144 |"]);
}

/// LoHuWiKa#037: the codes, columns, keys and options of `thermal`.
#[test]
fn doc_covers_the_thermal_tool_and_its_codes() {
    let doc = fs::read_to_string(DOC).expect("layout.md");
    let codes = codes(&[&format!("{SRC}/thermal")], "E091");
    assert_eq!(codes, ["E0910", "E0911", "E0912"]);
    assert_eq!(missing(&doc, &codes), Vec::<String>::new());
    let (_, own) = doc.split_once("## Tool `thermal`").expect("section");
    let own = own.split("\n## ").next().expect("text");
    let source = fs::read_to_string(format!("{SRC}/thermal/config.rs")).expect("config.rs");
    let keys: Vec<&str> = source
        .lines()
        .filter_map(|l| l.trim().strip_prefix("pub ")?.split_once(": "))
        .map(|(key, _)| key)
        .filter(|k| !["reference", "place", "heat_sources", "fixed"].contains(k))
        .collect();
    assert_eq!(keys.len(), 16, "{keys:?}");
    for key in keys {
        assert!(own.contains(&format!("\n{key} = ")), "{key}");
    }
    for name in [
        "`stored_j`",
        "`energy_error`",
        "`I(<name>)`",
        "`T(<REF.PAD>)`",
    ] {
        assert!(own.contains(name), "{name}");
    }
    for option in ["--t-end <s>", "--steady", "--csv <file>", "--png-every <s>"] {
        assert!(doc.contains(&format!("| `{option}` |")), "{option}");
    }
}
