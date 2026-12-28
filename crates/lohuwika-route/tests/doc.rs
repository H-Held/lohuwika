// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `docs/api/route.md` has a row for every error code of the router and the CLI.

use std::fs;

const DOC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/api/route.md");
const DIRS: [&str; 2] = [
    concat!(env!("CARGO_MANIFEST_DIR"), "/src"),
    concat!(env!("CARGO_MANIFEST_DIR"), "/../lohuwika-cli/src"),
];

/// Every router code `E136n` in the sources (range E1360 to E1369 of LoHuWiKa#107),
/// sorted. Other commands of `lohuwika-cli` have their own E13nn ranges.
fn codes() -> Vec<String> {
    let mut v = Vec::new();
    for dir in DIRS {
        for e in fs::read_dir(dir).expect("src").filter_map(Result::ok) {
            let text = fs::read_to_string(e.path()).unwrap_or_default();
            for (p, _) in text.match_indices("E136") {
                if let Some(code) = text.get(p..p + 5) {
                    if code[1..].chars().all(|c| c.is_ascii_digit()) {
                        v.push(code.to_owned());
                    }
                }
            }
        }
    }
    v.sort();
    v.dedup();
    v
}

fn missing(doc: &str, codes: &[String]) -> Vec<String> {
    let mut need: Vec<String> = [
        "## Command line",
        "## Exit codes and errors",
        "## JSON (`--json`)",
        "[route.layers]",
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect();
    need.extend(codes.iter().map(|c| format!("| {c} |")));
    need.into_iter()
        .filter(|n| !doc.contains(n.as_str()))
        .collect()
}

#[test]
fn doc_covers_every_code() {
    let c = codes();
    for want in [
        "E1360", "E1361", "E1362", "E1363", "E1364", "E1365", "E1366", "E1367", "E1368", "E1369",
    ] {
        assert!(
            c.contains(&want.to_owned()),
            "{want} not found in the sources"
        );
    }
    let doc = fs::read_to_string(DOC).expect("docs/api/route.md");
    assert_eq!(missing(&doc, &c), Vec::<String>::new());
}

#[test]
fn doc_check_finds_a_missing_code() {
    let doc = fs::read_to_string(DOC).expect("docs/api/route.md");
    let broken = doc.replace("| E1362 |", "| E13G2 |");
    assert_eq!(missing(&broken, &codes()), vec!["| E1362 |".to_owned()]);
}
