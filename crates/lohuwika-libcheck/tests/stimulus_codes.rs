// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#296: the codes of stimuli and measurement files (E0260 to E0273) have an `explain` text.
//!
//! Their fixtures are in `tests/fixtures/stimulus`, not below `library/tests`, because the C++ program
//! of `differential.rs` does not know the codes. `<code>_<what>.expected` names the stimulus that takes
//! the place of `STIMULUS` in `part.toml` (and, with `drive`, the name of its drive), and the message.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use common::{describe, run, scratch_dir};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/stimulus")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The value of `key: value` in an expectation file.
fn value<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|l| l.strip_prefix(key)?.strip_prefix(": "))
}

/// Checks `part.toml` with the stimulus and the drive name: exit code, and per message its code,
/// text, file and line.
fn check(name: &str, stimulus: &str, drive: &str) -> (Option<i32>, Vec<[String; 4]>) {
    let dir = scratch_dir(&format!("stimulus_{name}"));
    std::fs::create_dir_all(dir.join("data")).expect("folder");
    for e in std::fs::read_dir(fixtures().join("data")).expect("data") {
        let e = e.expect("entry");
        std::fs::copy(e.path(), dir.join("data").join(e.file_name())).expect("copy");
    }
    let part = read(&fixtures().join("part.toml"));
    let from = "stim = { x = \"STIMULUS\" }";
    assert_eq!(part.matches(from).count(), 1);
    let part = part.replace(from, &format!("stim = {{ {drive} = \"{stimulus}\" }}"));
    std::fs::write(dir.join("part.toml"), part).expect("part");
    let out = Command::new(common::tool())
        .current_dir(&dir)
        .args(["check", "--deny-warnings", "--format=json", "part.toml"])
        .output()
        .expect("the lohuwika-libcheck test binary must start");
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().cloned().unwrap_or_default();
    let show = |d: &serde_json::Value| {
        let text = |key: &str| d[key].as_str().unwrap_or_default().to_owned();
        [
            text("code"),
            text("message"),
            text("file"),
            d["line"].to_string(),
        ]
    };
    (out.status.code(), list.iter().map(show).collect())
}

#[test]
fn every_fixture_gives_its_message() {
    let mut count = 0;
    for e in std::fs::read_dir(fixtures()).expect("fixtures") {
        let path = e.expect("entry").path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let Some(name) = name.strip_suffix(".expected") else {
            continue;
        };
        let text = read(&path);
        let get = |key: &str| {
            value(&text, key)
                .unwrap_or_else(|| panic!("{name}: no `{key}`"))
                .to_owned()
        };
        assert!(name.starts_with(&get("code")), "{name}");
        let want = [get("code"), get("message"), get("file"), get("line")];
        let drive = value(&text, "drive").unwrap_or("x");
        let got = check(name, &get("stimulus"), drive);
        assert_eq!(got, (Some(1), vec![want]), "{name}");
        count += 1;
    }
    assert_eq!(count, 11);
}

#[test]
fn good_stimuli_give_no_message() {
    for (name, stimulus) in [
        ("constant", "constant 5"),
        ("ramp", "ramp 0 10 1m 3m"),
        ("random", "random 5 0.5 100 seed=1"),
        ("pwl", "pwl file=data/good.csv"),
    ] {
        assert_eq!(check(name, stimulus, "x"), (Some(0), vec![]), "{stimulus}");
    }
}

/// C1 and C2 of the ticket.
#[test]
fn explain_knows_the_codes() {
    for n in 260..=273 {
        let code = format!("E0{n}");
        let o = run(&["explain", &code]);
        let text = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
        assert_eq!(o.status.code(), Some(0), "{}", describe(&o));
        assert!(text.starts_with(&format!("# {code}: ")), "{text}");
        for section in ["\n## Wrong\n\n```", "\n## Correct\n\n```"] {
            assert!(text.contains(section), "{code}: {text}");
        }
        let o = run(&["codes"]);
        let list = String::from_utf8_lossy(&o.stdout).into_owned();
        assert!(list.contains(&format!("{code}  error   ")), "{list}");
    }
    let o = run(&["explain", "E0299"]);
    assert_eq!(o.status.code(), Some(2), "{}", describe(&o));
    let text = String::from_utf8_lossy(&o.stderr).into_owned();
    assert!(text.contains("unknown code `E0299`"), "{text}");
}

/// Codes like `E0260` or `W0096` in `text`, as whole words.
fn codes_in(text: &str) -> Vec<String> {
    let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
    text.split(|c: char| !word(c))
        .filter(|w| w.len() == 5 && w.starts_with(['E', 'W']))
        .filter(|w| w[1..].bytes().all(|b| b.is_ascii_digit()))
        .map(str::to_owned)
        .collect()
}

/// Codes of `sources` (name and text, tests at the end of a file left out) that are not in `known`,
/// with the name of the first source.
fn codes_without_a_text(sources: &[(String, String)], known: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (name, text) in sources {
        let code = text.split("#[cfg(test)]").next().unwrap_or_default();
        for c in codes_in(code) {
            if !known.contains(&c) && !out.iter().any(|o| o.starts_with(&c)) {
                out.push(format!("{c} in {name}"));
            }
        }
    }
    out
}

/// Rust files below `dir`.
fn sources(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())) {
        let path = e.expect("entry").path();
        if path.is_dir() {
            out.extend(sources(&path));
        } else if path.extension().is_some_and(|e| e == "rs") {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            out.push((name.into_owned(), read(&path)));
        }
    }
    out
}

/// R2: a code in the source of the check without an `explain` text is found. The engine has its own
/// codes, listed in `docs/api`; of these, only the ones that both programs print count here.
#[test]
fn every_code_in_the_source_has_a_text() {
    let known: Vec<String> = std::fs::read_dir(common::library_dir().join("docs/errors"))
        .expect("docs/errors")
        .map(|e| e.expect("entry").file_name().to_string_lossy()[..5].to_owned())
        .collect();
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut check = sources(&crates.join("lohuwika-libformat/src"));
    check.extend(sources(&crates.join("lohuwika-libcheck/src")));
    assert!(check.len() > 30, "{} files", check.len());
    let missing = codes_without_a_text(&check, &known);
    assert_eq!(missing, Vec::<String>::new());

    let mut engine = sources(&crates.join("lohuwika-spice/src"));
    engine.extend(sources(&crates.join("lohuwika-cli/src")));
    let mut missing = codes_without_a_text(&engine, &known);
    missing.retain(|c| ("E0260".."E0274").contains(&&c[..5]));
    assert_eq!(missing, Vec::<String>::new());
}

/// C3 of the ticket.
#[test]
fn a_code_without_a_text_is_found() {
    let source = |text: &str| vec![("a.rs".to_owned(), text.to_owned())];
    let known = ["E0260".to_owned()];
    let text = "report(\"E0260\"); report(\"E0299\"); format!(\"error[W0298]\"); E0299";
    assert_eq!(
        codes_without_a_text(&source(text), &known),
        ["E0299 in a.rs", "W0298 in a.rs"]
    );
    let text = "x(\"E0260\"); // E02991, NE0299\n#[cfg(test)]\nmod tests { \"E9999\" }";
    assert!(codes_without_a_text(&source(text), &known).is_empty());
}
