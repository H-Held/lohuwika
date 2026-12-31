// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#020: `lohuwika --version --json`, the examples of `docs/api/VERSION.md`, and the
//! API version in the README (eval C1 to C4, C8 to C11). C5 to C7c: unit tests in
//! `lohuwika-core/src/version.rs`.

use crate::support;

use std::fs;
use std::path::Path;

use lohuwika_core::version::{check_compat, API_VERSION, PACKAGE_VERSION, RPC_INCOMPATIBLE};
use serde_json::Value;
use support::{cli, repo_doc, Scratch, ROOT};

const HINT: &str = "Run 'lohuwika --help' for usage.\n";

/// Output of `lohuwika --version --json` as JSON.
fn version_json() -> Value {
    let r = cli(&["--version", "--json"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.err.is_empty(), "{}", r.err);
    assert_eq!(r.out.lines().count(), 1, "one line: {}", r.out);
    serde_json::from_str(&r.out).expect("JSON")
}

/// `version` of `[workspace.package]` in the root `Cargo.toml`.
fn cargo_version() -> String {
    let text = fs::read_to_string(Path::new(ROOT).join("Cargo.toml")).expect("Cargo.toml");
    let mut in_package = false;
    for line in text.lines() {
        if line.starts_with('[') {
            in_package = line.trim() == "[workspace.package]";
        } else if in_package {
            if let Some(v) = line.strip_prefix("version = ") {
                return v.trim_matches('"').to_owned();
            }
        }
    }
    panic!("no version in [workspace.package]");
}

#[test]
fn c1_version_json_fields() {
    let v = version_json();
    let keys: Vec<&String> = v.as_object().expect("object").keys().collect();
    assert_eq!(
        keys.len(),
        5,
        "name, version, api, protocol, library_format: {v}"
    );
    assert_eq!(v["name"], "lohuwika");
    assert_eq!(v["version"], cargo_version().as_str());
    assert_eq!(v["api"], API_VERSION);
    assert_eq!(v["protocol"], 0);
    // TC-070-1: library format 0.2 (LoHuWiKa#070 R1).
    assert_eq!(v["library_format"], "0.2");
}

#[test]
fn library_format_matches_the_shipped_library() {
    // The validator reads one format; the library in the repository uses it.
    let text = fs::read_to_string(Path::new(ROOT).join("library/library.toml")).expect("library");
    let want = format!(
        "format_version = \"{}\"",
        version_json()["library_format"].as_str().expect("text")
    );
    assert!(text.lines().any(|l| l.trim() == want), "{want}");
}

#[test]
fn c2_json_alone_is_an_unknown_command() {
    let r = cli(&["--json"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        format!("lohuwika: error: unknown command '--json'\n{HINT}")
    );
    assert!(r.out.is_empty());
}

/// `Ok` if `out` is exactly `LoHuWiKa <want>` plus newline and `<want>` has the form
/// `x.y.z` or `x.y.z-pre` (digits without leading zeros; pre-release of dot-separated,
/// non-empty identifiers of ASCII letters, digits and `-`, SemVer 2.0.0).
/// TC-138-1: same rule as `version_form` in `lohuwika-core/tests/core_version.rs`;
/// before, `-` inside the pre-release failed and empty identifiers passed.
fn version_line(out: &str, want: &str) -> Result<(), String> {
    let v = out
        .strip_prefix("LoHuWiKa ")
        .and_then(|rest| rest.strip_suffix('\n'))
        .ok_or_else(|| format!("not 'LoHuWiKa <version>': {out:?}"))?;
    let (core, pre) = match v.split_once('-') {
        Some((core, pre)) => (core, Some(pre)),
        None => (v, None),
    };
    let parts: Vec<&str> = core.split('.').collect();
    let number = |p: &str| {
        !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && (p == "0" || !p.starts_with('0'))
    };
    let identifier =
        |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let pre_ok = match pre {
        Some(pre) => pre.split('.').all(identifier),
        None => true,
    };
    if parts.len() != 3 || !parts.iter().all(|p| number(p)) || !pre_ok {
        return Err(format!("not x.y.z[-pre]: {v:?}"));
    }
    if v != want {
        return Err(format!("version {v} instead of {want}"));
    }
    Ok(())
}

#[test]
fn c3_plain_version_unchanged() {
    // TC-132-1: was `r.out == "LoHuWiKa 0.1.0-dev\n"`; a release (drop `-dev`) failed
    // it (LoHuWiKa#132, LoHuWiKa#115 R4). Now the Cargo version plus the form.
    let r = cli(&["--version"]);
    assert_eq!(r.code, 0);
    assert_eq!(r.out, format!("LoHuWiKa {}\n", env!("CARGO_PKG_VERSION")));
    assert_eq!(version_line(&r.out, env!("CARGO_PKG_VERSION")), Ok(()));
    assert_eq!(env!("CARGO_PKG_VERSION"), cargo_version());
    assert!(r.err.is_empty());
}

#[test]
fn c3_wrong_version_lines_fail() {
    for (out, want, msg) in [
        ("LoHuWiKa 0.1.0\n", "0.1.0", None),
        ("LoHuWiKa 0.1.0-dev\n", "0.1.0-dev", None),
        (
            "LoHuWiKa  0.1.0\n",
            "0.1.0",
            Some("not x.y.z[-pre]: \" 0.1.0\""),
        ),
        (
            "LoHuWiKa 0.2.0\n",
            "0.1.0",
            Some("version 0.2.0 instead of 0.1.0"),
        ),
        (
            "LoHuWiKa 0.1.0-dev\n",
            "0.1.0",
            Some("version 0.1.0-dev instead of 0.1.0"),
        ),
        (
            "lohuwika 0.1.0\n",
            "0.1.0",
            Some("not 'LoHuWiKa <version>': \"lohuwika 0.1.0\\n\""),
        ),
        (
            "LoHuWiKa 0.1.0",
            "0.1.0",
            Some("not 'LoHuWiKa <version>': \"LoHuWiKa 0.1.0\""),
        ),
        ("LoHuWiKa 0.1\n", "0.1", Some("not x.y.z[-pre]: \"0.1\"")),
        (
            "LoHuWiKa 0.1.0-\n",
            "0.1.0-",
            Some("not x.y.z[-pre]: \"0.1.0-\""),
        ),
        // LoHuWiKa#138: SemVer pre-release, same rule as `version_form` in lohuwika-core.
        ("LoHuWiKa 1.0.0-rc-1\n", "1.0.0-rc-1", None),
        ("LoHuWiKa 1.2.3-rc.1\n", "1.2.3-rc.1", None),
        (
            "LoHuWiKa 0.1.0-a..b\n",
            "0.1.0-a..b",
            Some("not x.y.z[-pre]: \"0.1.0-a..b\""),
        ),
        (
            "LoHuWiKa 0.1.0-dev.\n",
            "0.1.0-dev.",
            Some("not x.y.z[-pre]: \"0.1.0-dev.\""),
        ),
    ] {
        assert_eq!(
            version_line(out, want),
            msg.map_or(Ok(()), |m| Err(m.to_owned())),
            "{out:?}"
        );
    }
}

#[test]
fn c4_other_arguments_after_version_are_usage_errors() {
    for (args, msg) in [
        (&["--version", "extra"][..], "unexpected argument 'extra'"),
        (
            &["--version", "--json", "extra"][..],
            "unexpected argument 'extra'",
        ),
        (&["--version", "--yaml"][..], "unknown option '--yaml'"),
        (
            &["--version", "--json", "--json"][..],
            "unknown option '--json'",
        ),
    ] {
        let r = cli(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.err, format!("lohuwika: error: {msg}\n{HINT}"), "{args:?}");
        assert!(r.out.is_empty(), "{args:?}");
    }
}

#[test]
fn version_json_through_the_binary() {
    let (code, out, err) = support::binary(ROOT, &["--version", "--json"]);
    assert_eq!(code, 0, "{err}");
    let v: Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(v, version_json());
}

/// JSON code blocks of `text` after the heading `from`.
fn json_blocks(text: &str, from: &str) -> Vec<Value> {
    let start = text.find(from).unwrap_or_else(|| panic!("heading {from}"));
    let mut out = Vec::new();
    let mut rest = &text[start..];
    while let Some(p) = rest.find("```json\n") {
        let body = &rest[p + 8..];
        let end = body.find("```").expect("closing fence");
        out.push(serde_json::from_str(&body[..end]).unwrap_or_else(|e| {
            panic!("example is not JSON: {e}\n{}", &body[..end]);
        }));
        rest = &body[end + 3..];
    }
    out
}

/// Answer of the compatibility rule of `docs/api/VERSION.md` to `request`, without the
/// method: `Ok(())` or `(code, message)`.
fn rule(request: &Value) -> Result<(), (i64, String)> {
    let Some(expect) = request["expect_api"].as_str() else {
        return Ok(());
    };
    let client = &request["client"];
    let name = client["name"].as_str().unwrap_or("client");
    let version = client["version"].as_str().unwrap_or("0.0.0");
    check_compat(name, version, expect).map_err(|e| (i64::from(RPC_INCOMPATIBLE), e.to_string()))
}

/// `value` with the build version (`0.1.0-dev` on `dev`) replaced by its release form
/// (`0.1.0`): the doc examples show the release, so a release changes only
/// `Cargo.toml` (LoHuWiKa#115).
fn as_release(value: Value) -> Value {
    let release = PACKAGE_VERSION
        .strip_suffix("-dev")
        .unwrap_or(PACKAGE_VERSION);
    let text = value.to_string().replace(PACKAGE_VERSION, release);
    serde_json::from_str(&text).expect("JSON")
}

#[test]
fn c8_c9_rpc_examples_follow_the_rule() {
    // TC-115-1: the examples show the release version; the build version is
    // compared without `-dev` (LoHuWiKa#115 R4: a release changes only Cargo.toml).
    let (text, _) = repo_doc("docs/api/VERSION.md");
    let cli_example = json_blocks(&text, "## Command line");
    assert_eq!(
        cli_example[0],
        as_release(version_json()),
        "command line example"
    );

    let blocks = json_blocks(&text, "### Valid example");
    assert_eq!(blocks.len(), 4, "request and response, valid and invalid");
    for pair in blocks.chunks(2) {
        let (request, response) = (&pair[0], &pair[1]);
        assert_eq!(request["jsonrpc"], "2.0");
        assert_eq!(response["id"], request["id"]);
        assert_eq!(response["lohuwika_api"], API_VERSION);
    }
    // C8: the valid request passes and gets the object of R1.
    assert_eq!(rule(&blocks[0]), Ok(()));
    assert_eq!(blocks[0]["method"], "lohuwika.version");
    assert_eq!(blocks[1]["result"], as_release(version_json()));
    // C9: the invalid request is refused with -32010 and the R3 text.
    let (code, message) = rule(&blocks[2]).expect_err("invalid example must fail");
    assert_eq!(code, -32010);
    assert_eq!(blocks[3]["error"]["code"], code);
    assert_eq!(
        blocks[3]["error"]["message"],
        as_release(Value::String(message))
    );
    assert!(blocks[3].get("result").is_none());
}

#[test]
fn c9_rule_details() {
    // Without expect_api: not checked. Without client: name `client`, version 0.0.0.
    assert_eq!(rule(&serde_json::json!({"method": "x"})), Ok(()));
    let (_, message) = rule(&serde_json::json!({"expect_api": "9.0"})).expect_err("fails");
    assert!(
        message.starts_with("incompatible versions: client 0.0.0 needs LoHuWiKa api 9.0"),
        "{message}"
    );
    let (code, message) = rule(&serde_json::json!({"expect_api": "x"})).expect_err("fails");
    assert_eq!((code, message.as_str()), (-32010, "invalid version 'x'"));
}

#[test]
fn c10_api_version_defined_once() {
    let mut found = Vec::new();
    let mut dirs = vec![Path::new(ROOT).join("crates")];
    while let Some(dir) = dirs.pop() {
        for e in fs::read_dir(&dir).expect("dir").flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "target") {
                    dirs.push(p);
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                let text = fs::read_to_string(&p).expect("source");
                for line in text.lines() {
                    if line.contains(concat!("const ", "API_VERSION", ":")) {
                        found.push(format!("{}: {line}", p.display()));
                    }
                }
            }
        }
    }
    assert_eq!(found.len(), 1, "{found:?}");
}

/// `api` of the compatibility table of the README, or why it cannot be read.
fn readme_api(text: &str) -> Result<String, String> {
    let start = text
        .find("## Compatibility")
        .ok_or("no section Compatibility")?;
    let rows: Vec<Vec<&str>> = text[start..]
        .lines()
        .filter(|l| l.starts_with('|'))
        .take(3)
        .map(|l| l.trim_matches('|').split('|').map(str::trim).collect())
        .collect();
    let [head, _, row] = rows.as_slice() else {
        return Err("table needs a header and one row".into());
    };
    let col = head
        .iter()
        .position(|c| *c == "api")
        .ok_or("no column api")?;
    row.get(col)
        .map(|c| (*c).to_owned())
        .ok_or_else(|| "row too short".into())
}

/// Error when the README table does not show `api`.
fn readme_check(path: &Path, api: &str) -> Result<(), String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let found = readme_api(&text)?;
    if found == api {
        Ok(())
    } else {
        Err(format!("README api {found}, lohuwika api {api}"))
    }
}

#[test]
fn c11_readme_shows_the_api() {
    let api = version_json()["api"].as_str().expect("api").to_owned();
    let readme = Path::new(ROOT).join("README.md");
    assert_eq!(readme_check(&readme, &api), Ok(()));
    // A temporary copy with another value fails.
    let text = fs::read_to_string(&readme).expect("README");
    let changed = text.replacen(&format!("| {api} |"), "| 9.9 |", 1);
    assert_ne!(changed, text, "api cell found");
    let mut scratch = Scratch::new();
    let copy = scratch.write("README-020.md", &changed);
    assert_eq!(
        readme_check(Path::new(&copy), &api),
        Err(format!("README api 9.9, lohuwika api {api}"))
    );
}
