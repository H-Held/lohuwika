// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `autotests = false`: a file of `tests/` runs only if a `[[test]]` program of `Cargo.toml`
//! holds it, as its own path or as a module of a file of `tests/suites/`. Every file must be in
//! exactly one.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const CRATE: &str = env!("CARGO_MANIFEST_DIR");

/// `path` of every `[[test]]` entry.
fn entries(manifest: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut in_test = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_test = line == "[[test]]";
        } else if in_test && line.starts_with("path") {
            found.extend(line.split('"').nth(1).map(str::to_owned));
        }
    }
    found
}

/// File names of the modules `#[path = "../x.rs"]` + `mod x;` of a suite.
fn members(suite: &str) -> Vec<String> {
    let lines: Vec<&str> = suite.lines().map(str::trim).collect();
    let pairs = lines.windows(2).filter_map(|w| {
        let name = w[0]
            .strip_prefix("#[path = \"../")?
            .strip_suffix(".rs\"]")?;
        (w[1] == format!("mod {name};")).then(|| format!("{name}.rs"))
    });
    pairs.filter(|f| !f.contains('/')).collect()
}

/// Error lines, empty when all is well. `files`: the `.rs` files of `tests/`. `suites`: the
/// files of `tests/suites/` with their text, by path from the crate.
fn problems(manifest: &str, files: &[String], suites: &BTreeMap<String, String>) -> Vec<String> {
    let mut errors = Vec::new();
    if !manifest.lines().any(|l| l.trim() == "autotests = false") {
        errors.push("Cargo.toml: 'autotests = false' is missing".to_owned());
    }
    let entries = entries(manifest);
    for suite in suites.keys() {
        if !entries.contains(suite) {
            errors.push(format!("{suite}: no [[test]] entry"));
        }
    }
    let mut programs: BTreeMap<String, Vec<&str>> = BTreeMap::new();
    for entry in &entries {
        let held = match suites.get(entry) {
            Some(text) => members(text),
            None => entry
                .strip_prefix("tests/")
                .map(str::to_owned)
                .into_iter()
                .collect(),
        };
        for file in held {
            programs.entry(file).or_default().push(entry);
        }
    }
    for file in files {
        match programs.get(file).map_or(&[][..], Vec::as_slice) {
            [_] => {}
            [] => errors.push(format!("tests/{file}: in no test program")),
            more => errors.push(format!("tests/{file}: in {}", more.join(" and "))),
        }
    }
    errors
}

/// Names of the `.rs` files of `dir`.
fn sources(dir: &Path) -> Vec<String> {
    let mut found: Vec<String> = fs::read_dir(dir)
        .expect("folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".rs"))
        .collect();
    found.sort();
    found
}

fn repository() -> (String, Vec<String>, BTreeMap<String, String>) {
    let root = Path::new(CRATE);
    let manifest = fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
    let suites = sources(&root.join("tests/suites"))
        .into_iter()
        .map(|name| {
            let path = format!("tests/suites/{name}");
            let text = fs::read_to_string(root.join(&path)).expect("suite");
            (path, text)
        })
        .collect();
    (manifest, sources(&root.join("tests")), suites)
}

#[test]
fn every_test_file_is_in_exactly_one_program() {
    let (manifest, files, suites) = repository();
    assert!(files.len() > 100 && !suites.is_empty());
    let errors = problems(&manifest, &files, &suites);
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

#[test]
fn a_file_outside_or_twice_and_a_missing_entry_are_found() {
    let (manifest, files, suites) = repository();
    let suite = "tests/suites/suite_analyses.rs";
    let line = "#[path = \"../op.rs\"]\nmod op;\n";
    let text = suites[suite].replace('\r', "");
    assert!(text.contains(line));
    let with = |new: String| {
        let mut changed = suites.clone();
        changed.insert(suite.to_owned(), new);
        problems(&manifest, &files, &changed)
    };

    assert_eq!(
        with(text.replace(line, "")),
        ["tests/op.rs: in no test program"]
    );
    let commented = text.replace(line, "// #[path = \"../op.rs\"]\n// mod op;\n");
    assert_eq!(with(commented), ["tests/op.rs: in no test program"]);
    let twice = format!("tests/op.rs: in {suite} and {suite}");
    assert_eq!(with(format!("{text}{line}")), [twice]);
    let also_alone = format!("{manifest}\n[[test]]\nname = \"op\"\npath = \"tests/op.rs\"\n");
    assert_eq!(
        problems(&also_alone, &files, &suites),
        [format!("tests/op.rs: in {suite} and tests/op.rs")]
    );

    let mut new_file = files.clone();
    new_file.push("new.rs".to_owned());
    assert_eq!(
        problems(&manifest, &new_file, &suites),
        ["tests/new.rs: in no test program"]
    );
    // Entry of a single file, then of a suite.
    let without = |path: &str| {
        let line = format!("path = \"{path}\"");
        assert!(manifest.contains(&line), "{path}");
        problems(&manifest.replace(&line, ""), &files, &suites)
    };
    assert_eq!(
        without("tests/timing.rs"),
        ["tests/timing.rs: in no test program"]
    );
    let lost = without(suite);
    assert_eq!(lost[0], format!("{suite}: no [[test]] entry"));
    assert!(lost.contains(&"tests/op.rs: in no test program".to_owned()));
    let auto = manifest.replace("autotests = false", "");
    assert_eq!(
        problems(&auto, &files, &suites),
        ["Cargo.toml: 'autotests = false' is missing"]
    );
}
