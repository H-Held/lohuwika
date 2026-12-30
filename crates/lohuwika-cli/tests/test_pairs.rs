// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#003: `docs/TEST_PAIRS.md` names a positive and a negative test that exist for every
//! command, option, diagnostic code and listed feature.

use crate::support;

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use support::{broken_links, cli, repo_doc, ROOT};

/// One table row.
struct Row {
    feature: String,
    positive: Vec<String>,
    negative: Vec<String>,
}

fn rows(doc: &str) -> Vec<Row> {
    let words = |cell: &str| -> Vec<String> {
        let names = cell.split('`').skip(1).step_by(2);
        names.map(str::to_owned).collect()
    };
    doc.lines()
        .filter(|l| l.starts_with("| ") && !l.contains("| Positive | Negative |"))
        .map(|l| {
            let cells: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
            let cell = |k: usize| words(cells.get(k).copied().unwrap_or(""));
            Row {
                feature: cells[0].replace('`', ""),
                positive: cell(1),
                negative: cell(2),
            }
        })
        .collect()
}

/// True when `text` has `fn name` with `#[test]` and without `#[ignore]` above it.
fn has_test(text: &str, name: &str) -> bool {
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let start = format!("fn {name}(");
    lines.iter().enumerate().any(|(k, l)| {
        let above = || lines[..k].iter().rev().take_while(|a| a.starts_with("#["));
        l.starts_with(&start)
            && above().any(|a| *a == "#[test]")
            && !above().any(|a| a.starts_with("#[ignore"))
    })
}

/// True when the test `name` (form: head of the document) exists.
fn exists(name: &str) -> bool {
    let root = Path::new(ROOT);
    if let Some(fixture) = name.strip_prefix("library/") {
        let p = root.join("library/tests").join(fixture);
        return if fixture.starts_with("invalid/") {
            p.with_extension("expected").is_file()
        } else {
            fixture.starts_with("valid/") && (p.is_dir() || p.with_extension("toml").is_file())
        };
    }
    let Some(((krate, file), test)) = name
        .split_once("::")
        .and_then(|(place, test)| Some((place.split_once('/')?, test)))
    else {
        return false;
    };
    ["tests", "src"].iter().any(|folder| {
        let p = root.join(format!("crates/lohuwika-{krate}/{folder}/{file}.rs"));
        fs::read_to_string(p).is_ok_and(|text| has_test(&text, test))
    })
}

/// Commands and options of the help text, as in the tables.
fn commands_and_options(help: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut section = "";
    for line in help.lines() {
        if !line.starts_with(' ') {
            section = line
                .strip_prefix("Options of ")
                .map(|s| s.split([':', '(']).next().unwrap_or("").trim())
                .unwrap_or("");
        }
        if let Some(rest) = line.strip_prefix("  lohuwika ") {
            let word = |w: &&str| w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
            let words: Vec<&str> = rest.split_whitespace().take_while(word).take(2).collect();
            // `--help` stands alone; `calc rc --r`: the option belongs to the tool.
            let second = words.get(1).is_some_and(|w| !w.starts_with("--"));
            let alone = words.first().is_some_and(|w| w.starts_with("--"));
            let words = &words[..words.len().min(1 + usize::from(second && !alone))];
            if !words.is_empty() {
                found.insert(format!("lohuwika {}", words.join(" ")));
            }
        } else if let Some(option) = line
            .strip_prefix("  ")
            .filter(|l| l.starts_with('-'))
            .and_then(|l| l.split_whitespace().find(|w| w.starts_with("--")))
        {
            // `--fast[=1|2|3]`
            let option = option.split('[').next().unwrap_or(option);
            found.insert(format!("{section} {option}").trim().to_owned());
        }
    }
    found
}

/// Files with the ending `.rs` below `dir`.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("folder").flatten() {
        let p = entry.path();
        if p.is_dir() {
            sources(&p, found);
        } else if p.extension().is_some_and(|x| x == "rs") {
            found.push(p);
        }
    }
}

/// Codes (`E` or `W` and four digits) in the program text: no comments, no unit tests.
fn codes_in(text: &str) -> BTreeSet<String> {
    let program = text.split("#[cfg(test)]\nmod ").next().unwrap_or("");
    let mut found = BTreeSet::new();
    for line in program.lines().filter(|l| !l.trim().starts_with("//")) {
        for word in line.split(|c: char| !c.is_ascii_alphanumeric()) {
            let digits = word.strip_prefix(['E', 'W']).unwrap_or("");
            if digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()) {
                found.insert(word.to_owned());
            }
        }
    }
    found
}

/// Everything that needs a row: commands and options of both programs, codes of all crates.
fn needed() -> BTreeSet<String> {
    let mut found = commands_and_options(&cli(&["--help"]).out);
    let mut files = Vec::new();
    for krate in fs::read_dir(Path::new(ROOT).join("crates"))
        .expect("crates")
        .flatten()
    {
        let src = krate.path().join("src");
        if src.is_dir() {
            sources(&src, &mut files);
        }
    }
    for f in files {
        found.extend(codes_in(&fs::read_to_string(f).expect("source")));
    }
    let main = Path::new(ROOT).join("crates/lohuwika-libcheck/src/main.rs");
    let main = fs::read_to_string(main).expect("main.rs");
    let list = main.split("let commands = [").nth(1).expect("commands");
    let list = list.split(']').next().expect("end of the list");
    let names = list.split('"').skip(1).step_by(2);
    found.extend(names.map(|c| format!("lohuwika-libcheck {c}")));
    found
}

/// Error lines of the document, empty when all is well.
fn problems(doc: &str, needed: &BTreeSet<String>) -> Vec<String> {
    let rows = rows(doc);
    let mut errors = Vec::new();
    let mut missing = |feature: &str, kind: &str| {
        errors.push(format!("TEST_PAIRS: {feature}: missing {kind} test"));
    };
    for feature in needed {
        if !rows.iter().any(|r| r.feature == *feature) {
            missing(feature, "positive");
            missing(feature, "negative");
        }
    }
    for r in &rows {
        for (kind, tests) in [("positive", &r.positive), ("negative", &r.negative)] {
            if tests.is_empty() {
                missing(&r.feature, kind);
            }
        }
    }
    for r in &rows {
        for name in r.positive.iter().chain(&r.negative) {
            if !exists(name) {
                errors.push(format!("TEST_PAIRS: {}: unknown test {name}", r.feature));
            }
        }
    }
    errors
}

#[test]
fn every_feature_has_a_test_pair() {
    let (doc, base) = repo_doc("docs/TEST_PAIRS.md");
    let needed = needed();
    for known in [
        "lohuwika run",
        "run --save",
        "lohuwika calc rc",
        "E0001",
        "W1461",
    ] {
        assert!(needed.contains(known), "{known} not in {needed:?}");
    }
    let errors = problems(&doc, &needed);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
}

#[test]
fn help_and_sources_are_read() {
    let help = "Usage:\n  lohuwika [--trace <dir>] <command>\n  lohuwika run [options] <n>   text\n\
                \x20 lohuwika calc rc --r <Ohm>\n  lohuwika cache info|clear\n  lohuwika --help   text\n\n\
                Options of mech modal (doc):\n  -o, --out[=x] <file>  text --other\n                    --more\n";
    let want = [
        "lohuwika --help",
        "lohuwika cache",
        "lohuwika calc rc",
        "lohuwika run",
        "mech modal --out",
    ];
    assert!(commands_and_options(help).iter().eq(want), "{help}");
    let text = "// E0001\nf(\"E0002\", \"W0003: x\"); let e = E12345;\n#[cfg(test)]\nmod tests { \"E0004\" }";
    assert!(codes_in(text).iter().eq(["E0002", "W0003"]));
}

mod speed_medium {
    use super::*;

    #[test]
    fn missing_and_unknown_tests_are_found() {
        let (doc, _) = repo_doc("docs/TEST_PAIRS.md");
        let needed = needed();
        let row = doc
            .lines()
            .find(|l| l.starts_with("| E1081 |"))
            .expect("row");
        let negative = rows(row)[0].negative[0].clone();
        let with = |new: &str| problems(&doc.replace(row, new), &needed);

        let both = ["positive", "negative"].map(|k| format!("TEST_PAIRS: E1081: missing {k} test"));
        assert_eq!(with(""), both, "code without a row");
        let empty = row.replace(&format!("`{negative}`"), "");
        assert_eq!(with(&empty), ["TEST_PAIRS: E1081: missing negative test"]);
        for unknown in [
            "cli/calc_cli::nope",
            "cli/nope::c5_via",
            "nope",
            // A helper function, an ignored test, fixtures that do not exist.
            "cli/calc_cli::refused",
            "cli/differential::rust_cli_matches_cpp_cli_on_all_netlists",
            "library/invalid/E1081_nope",
            "library/valid/nope",
        ] {
            assert_eq!(
                with(&row.replace(&negative, unknown)),
                [format!("TEST_PAIRS: E1081: unknown test {unknown}")]
            );
        }
    }
}
