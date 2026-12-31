// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Binary CLI tests: the ctest `cli_binary_*` cases of `engine/CMakeLists.txt` (semantics of
//! `engine/tests/cli/run_cli.cmake`) and the byte-for-byte comparison with every case of
//! `engine-golden/cli` (stdout, standard error and exit code).

use crate::support;

use std::fs;
use std::path::Path;

use support::{binary, fixture, CLI_FIXTURES, CLI_GOLDEN, SPICE_FIXTURES};

/// The ctest cases: name, exit code, standard error (after trimming, as run_cli.cmake does).
const CTEST_CASES: [(&str, i32, &str); 8] = [
    ("rc_ok", 0, ""),
    (
        "malformed_subckt",
        1,
        "malformed_subckt.cir:3: error: s: .ends missing",
    ),
    (
        "malformed_paren",
        1,
        "malformed_paren.cir:2: error: v1: missing ')' after pulse(",
    ),
    (
        "unknown_element",
        1,
        "unknown_element.cir:3: error: z1: element type not supported",
    ),
    (
        "missing_node",
        1,
        "missing_node.cir:3: error: r1: too few nodes (2 expected)",
    ),
    (
        "invalid_number",
        1,
        "invalid_number.cir:3: error: r1: invalid number '1x2k'",
    ),
    (
        "ic_unknown_node",
        1,
        "ic_unknown_node.cir:4: error: .ic: unknown node 'x'",
    ),
    (
        "floating_node",
        1,
        "floating_node.cir:4: error: node 'x' has no DC path to ground (floating)",
    ),
];

#[test]
fn ctest_cases_match_exit_code_and_stderr() {
    for (name, code, stderr) in CTEST_CASES {
        let netlist = format!("{name}.cir");
        let (got_code, out, err) = binary(CLI_FIXTURES, &["run", &netlist]);
        let err = err.trim();
        assert_eq!(got_code, code, "{name}: exit code, stderr {err:?}");
        assert_eq!(err, stderr, "{name}: stderr");
        if code == 0 {
            assert!(
                out.starts_with("time,"),
                "{name}: CSV header, got {:?}",
                &out[..out.len().min(40)]
            );
        }
    }
}

#[test]
fn rc_ok_binary_writes_csv_to_file_with_dash_o() {
    let dir = std::env::temp_dir().join(format!("lohuwika-cli-o-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("temp dir");
    let target = dir.join("rc.csv");
    let target_str = target.to_string_lossy().into_owned();
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let (code, out, err) = binary(CLI_FIXTURES, &["run", "-o", &target_str, &netlist]);
    let written = fs::read_to_string(&target).expect("CSV file written");
    let _ = fs::remove_dir_all(&dir);
    assert_eq!(code, 0, "exit code, stderr {err}");
    assert!(out.is_empty(), "no standard output with -o");
    assert!(err.is_empty(), "no standard error");
    assert!(
        written.starts_with("time,v(in),v(out),i(v1)\n"),
        "header of the file"
    );
    let (_, stdout, _) = binary(CLI_FIXTURES, &["run", &netlist]);
    assert_eq!(written, stdout, "file content equals standard output");
}

/// Netlist directory of a golden case: the CLI fixtures, or the SPICE fixtures for `basic`.
fn golden_dir(name: &str) -> &'static str {
    if Path::new(CLI_FIXTURES).join(format!("{name}.cir")).exists() {
        CLI_FIXTURES
    } else {
        SPICE_FIXTURES
    }
}

/// Expected standard error of a golden case for a platform with path separator `separator`.
///
/// Test-Change TC-001-1: the golden files were written on Windows. `engine-golden/README.md`
/// ("Known issues") states that the include message contains the platform separator. Only this
/// one message in `basic` is adapted; every other byte must match.
/// Test-Change TC-331-7: `K` lines run since LoHuWiKa#331, the C++ program of the golden file did not
/// know them. Exactly its line about `k1` is left out.
fn golden_stderr(name: &str, golden: &str, separator: char) -> String {
    const WINDOWS: &str = r"file not found: @INC@\part.inc";
    const NO_K: &str = "basic.cir:25: error: k1: coupled inductors are not supported\n";
    if name != "basic" {
        return golden.to_owned();
    }
    assert_eq!(
        golden.matches(WINDOWS).count(),
        1,
        "include message in basic.stderr"
    );
    assert_eq!(golden.matches(NO_K).count(), 1, "k1 line in basic.stderr");
    golden.replace(NO_K, "").replace(
        WINDOWS,
        &format!("file not found: @INC@{separator}part.inc"),
    )
}

#[test]
fn golden_stderr_adapts_the_include_separator() {
    let k = "basic.cir:25: error: k1: coupled inductors are not supported\n";
    let windows = concat!(r"a\b", "\n", r"x: file not found: @INC@\part.inc", "\n");
    let unix = concat!(r"a\b", "\n", "x: file not found: @INC@/part.inc", "\n");
    let golden = format!("{k}{windows}");
    assert_eq!(golden_stderr("basic", &golden, '/'), unix);
    assert_eq!(golden_stderr("basic", &golden, '\x5c'), windows);
}

#[test]
fn golden_stderr_keeps_other_cases_unchanged() {
    let golden = r"x: file not found: @INC@\part.inc";
    assert_eq!(golden_stderr("other", golden, '/'), golden);
}

#[test]
#[should_panic(expected = "include message in basic.stderr")]
fn golden_stderr_rejects_a_missing_include_message() {
    golden_stderr("basic", "x: file not found: @INC@-part.inc", '/');
}

#[test]
#[should_panic(expected = "k1 line in basic.stderr")]
fn golden_stderr_rejects_a_missing_k_line() {
    golden_stderr("basic", r"x: file not found: @INC@\part.inc", '/');
}

#[test]
fn every_cli_golden_case_matches_byte_for_byte() {
    let mut cases = 0;
    let mut failures = Vec::new();
    let mut entries: Vec<_> = fs::read_dir(CLI_GOLDEN)
        .expect("engine-golden/cli")
        .map(|e| e.expect("directory entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "exit"))
        .collect();
    entries.sort();
    for exit_path in entries {
        let name = exit_path
            .file_stem()
            .expect("file stem")
            .to_string_lossy()
            .into_owned();
        let golden = |ext: &str| {
            fs::read(Path::new(CLI_GOLDEN).join(format!("{name}.{ext}"))).expect("golden file")
        };
        let want_exit: i32 = String::from_utf8(golden("exit"))
            .expect("exit file")
            .trim()
            .parse()
            .expect("exit code");
        let want_csv = golden("csv");
        let want_err = golden_stderr(
            &name,
            &String::from_utf8(golden("stderr")).expect("stderr file"),
            std::path::MAIN_SEPARATOR,
        );
        let netlist = format!("{name}.cir");
        let dir = golden_dir(&name);
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_lohuwika"))
            .args(["run", &netlist])
            .current_dir(dir)
            .output()
            .expect("run lohuwika binary");
        cases += 1;
        let got_exit = out.status.code().unwrap_or(-1);
        if got_exit != want_exit {
            failures.push(format!("{name}: exit {got_exit}, golden {want_exit}"));
        }
        if out.stdout != want_csv {
            failures.push(format!("{name}: stdout differs from {name}.csv"));
        }
        if out.stderr != want_err.as_bytes() {
            failures.push(format!("{name}: stderr differs from {name}.stderr"));
        }
    }
    assert!(cases > 0, "no CLI golden cases found in {CLI_GOLDEN}");
    assert!(
        failures.is_empty(),
        "{cases} cases, failures:\n{}",
        failures.join("\n")
    );
}

/// The short alias `lhw` and the binary of the old tool name behave like `lohuwika`.
#[test]
fn alias_binaries_behave_like_lohuwika() {
    let main = std::process::Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .arg("--version")
        .output()
        .expect("run lohuwika");
    assert!(main.status.success());
    let aliases = [
        env!("CARGO_BIN_EXE_lhw"),
        env!("CARGO_BIN_EXE_mspice"), // alter-name-fallback
    ];
    for alias in aliases {
        let out = std::process::Command::new(alias)
            .arg("--version")
            .output()
            .expect("run alias binary");
        assert_eq!(out.status.code(), main.status.code(), "{alias}");
        assert_eq!(out.stdout, main.stdout, "{alias}");
        assert_eq!(out.stderr, main.stderr, "{alias}");
    }
}
