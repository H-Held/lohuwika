// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Every command and option of lohuwika-libcheck: a positive and a negative
//! test each, with the exact exit code and message.

mod common;

use std::path::{Path, PathBuf};

use common::{describe, library_dir, run, scratch_dir, text};

const USAGE_HINT: &str = "\n\nRun `lohuwika-libcheck --help` for usage.\n";

fn stdout(o: &std::process::Output) -> String {
    text(&o.stdout)
}

fn stderr(o: &std::process::Output) -> String {
    text(&o.stderr)
}

#[test]
fn console_output_uses_text_mode_line_ends() {
    let o = run(&["--version"]);
    let expected: &[u8] = if cfg!(windows) {
        b"lohuwika-libcheck 0.1.0 (library format 0.1)\r\n"
    } else {
        b"lohuwika-libcheck 0.1.0 (library format 0.1)\n"
    };
    assert_eq!(o.stdout, expected);
}

fn code(o: &std::process::Output) -> Option<i32> {
    o.status.code()
}

// ------------------------------------------------------------ top level

#[test]
fn help_prints_usage_on_stdout() {
    for flag in ["--help", "-h", "help"] {
        let o = run(&[flag]);
        assert_eq!(code(&o), Some(0), "{flag}");
        assert!(
            stdout(&o)
                .starts_with("lohuwika-libcheck 0.1.0 - validator for LoHuWiKa part libraries"),
            "{flag}"
        );
        assert!(stderr(&o).is_empty(), "{flag}");
    }
}

#[test]
fn no_arguments_prints_usage_on_stderr_and_fails() {
    let o = run(&[]);
    assert_eq!(code(&o), Some(2), "{}", describe(&o));
    assert!(stdout(&o).is_empty());
    assert!(stderr(&o).starts_with("lohuwika-libcheck 0.1.0 - validator"));
}

#[test]
fn version_flag() {
    let o = run(&["--version"]);
    assert_eq!(code(&o), Some(0));
    assert_eq!(stdout(&o), "lohuwika-libcheck 0.1.0 (library format 0.1)\n");
}

#[test]
fn unknown_command_suggests_a_command() {
    let o = run(&["chekc"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown command `chekc`; did you mean `check`?{USAGE_HINT}")
    );
}

#[test]
fn unknown_command_without_suggestion() {
    let o = run(&["frobnicate"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown command `frobnicate`{USAGE_HINT}")
    );
}

#[test]
fn selftest_command() {
    let o = run(&["selftest"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert!(
        stdout(&o).ends_with(" codes, all documented\r\n")
            || stdout(&o).ends_with(" codes, all documented\n")
    );
}

// ------------------------------------------------------------ check

#[test]
fn check_valid_file_has_no_diagnostics() {
    let o = run(&["check", "--deny-warnings", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert!(stdout(&o).contains("checked 1 file: 0 errors, 0 warnings"));
}

#[test]
fn check_json_format_positive() {
    let o = run(&["check", "--format=json", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(0));
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("valid JSON");
    assert_eq!(v["schema"], "lohuwika-libcheck-diagnostics/1");
    assert_eq!(v["summary"]["errors"], 0);
}

#[test]
fn check_json_format_text_is_default() {
    let o = run(&["check", "--format=text", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(0));
    assert!(stdout(&o).starts_with("checked 1 file"));
}

#[test]
fn check_unknown_format_value_is_usage_error() {
    let o = run(&["check", "--format=xml", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown format `xml` (use text or json){USAGE_HINT}")
    );
    assert!(stdout(&o).is_empty());
}

#[test]
fn check_without_paths_is_usage_error() {
    let o = run(&["check"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: check needs at least one path{USAGE_HINT}")
    );
}

#[test]
fn check_unknown_option_is_usage_error() {
    let o = run(&["check", "--bogus", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown option `--bogus`{USAGE_HINT}")
    );
}

#[test]
fn check_merge_option_is_unknown_for_check() {
    let o = run(&["check", "-o", "out", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown option `-o`{USAGE_HINT}")
    );
}

#[test]
fn check_missing_path_reports_e0002() {
    let o = run(&["check", "tests/does_not_exist.toml"]);
    assert_eq!(code(&o), Some(1), "{}", describe(&o));
    assert!(
        stdout(&o).contains("error[E0002]: path does not exist"),
        "{}",
        stdout(&o)
    );
    assert!(stdout(&o).contains("--> tests/does_not_exist.toml\n"));
}

#[test]
fn check_deny_warnings_turns_warning_into_failure() {
    let without = run(&["check", "tests/invalid/W0041_unused_pin.toml"]);
    assert_eq!(code(&without), Some(0), "{}", describe(&without));
    assert!(stdout(&without).contains("warning[W0041]: pin `sense` is not used by the model"));
    let with = run(&[
        "check",
        "--deny-warnings",
        "tests/invalid/W0041_unused_pin.toml",
    ]);
    assert_eq!(code(&with), Some(1), "{}", describe(&with));
}

#[test]
fn check_unreadable_manifest_reports_e0002() {
    // A manifest that exists but names a missing part file.
    let o = run(&[
        "check",
        "tests/invalid/E0002_listed_file_missing/library.toml",
    ]);
    assert_eq!(code(&o), Some(1));
    assert!(stdout(&o)
        .contains("error[E0002]: file `parts/missing.toml` listed in `parts` does not exist"));
}

#[test]
fn check_directory_without_manifest_checks_every_toml() {
    let o = run(&["check", "--format=json", "tests/valid/data"]);
    // data/ holds CSV files only: nothing to check, no diagnostics.
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert!(stdout(&o).contains("\"files\": 0"));
}

// ------------------------------------------------------------ explain

#[test]
fn explain_known_code_prints_long_text() {
    let o = run(&["explain", "E0004"]);
    assert_eq!(code(&o), Some(0));
    assert!(stdout(&o).contains("## Wrong"));
}

#[test]
fn explain_is_case_insensitive() {
    let o = run(&["explain", "e0004"]);
    assert_eq!(code(&o), Some(0));
    assert!(stdout(&o).contains("## Wrong"));
}

#[test]
fn explain_unknown_code_is_usage_error() {
    let o = run(&["explain", "E9999"]);
    assert_eq!(code(&o), Some(2));
    assert!(
        stderr(&o).starts_with("lohuwika-libcheck: unknown code `E9999`"),
        "{}",
        stderr(&o)
    );
    assert!(stderr(&o).contains("Run `lohuwika-libcheck codes` for the list."));
}

#[test]
fn explain_without_code_is_usage_error() {
    let o = run(&["explain"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: explain needs exactly one code, e.g. `lohuwika-libcheck explain E0004`{USAGE_HINT}")
    );
}

#[test]
fn explain_with_two_codes_is_usage_error() {
    let o = run(&["explain", "E0001", "E0002"]);
    assert_eq!(code(&o), Some(2));
    assert!(stderr(&o).contains("explain needs exactly one code"));
}

// ------------------------------------------------------------ codes

#[test]
fn codes_text_lists_all_codes() {
    let o = run(&["codes"]);
    assert_eq!(code(&o), Some(0));
    let text = stdout(&o);
    assert!(
        text.lines()
            .next()
            .is_some_and(|l| l.starts_with("E0001  error   TOML syntax error")),
        "{text}"
    );
    assert!(text.contains("W0041  warning pin not used by the model"));
    // TC-109-1: 58 -> 61, LoHuWiKa#109 adds E1370 to E1372 (docs/TEST_CHANGES.md).
    // TC-177-3: 61 -> 63, LoHuWiKa#177 adds E1471 and E1472.
    // TC-288-1: 63 -> 64, LoHuWiKa#288 adds W0096.
    // TC-296-1: 64 -> 78, LoHuWiKa#296 adds E0260 to E0273.
    // TC-319-3: 78 -> 79, LoHuWiKa#319 adds E0206 (docs/TEST_CHANGES.md).
    // TC-216-1: 79 -> 80, LoHuWiKa#216 adds E0501 (docs/TEST_CHANGES.md).
    // TC-038-1: 80 -> 83, LoHuWiKa#038 adds E0920 to E0922 (docs/TEST_CHANGES.md).
    assert_eq!(text.lines().count(), 83);
    assert!(text.contains("E1370  error   inductance rises with current"));
}

#[test]
fn codes_json_lists_all_codes() {
    let o = run(&["codes", "--format=json"]);
    assert_eq!(code(&o), Some(0));
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("valid JSON");
    // TC-109-1: 58 -> 61, TC-177-3: 61 -> 63 (docs/TEST_CHANGES.md).
    // TC-288-1: 63 -> 64, LoHuWiKa#288 adds W0096.
    // TC-296-1: 64 -> 78, LoHuWiKa#296 adds E0260 to E0273.
    // TC-319-3: 78 -> 79, LoHuWiKa#319 adds E0206 (docs/TEST_CHANGES.md).
    // TC-216-1: 79 -> 80, LoHuWiKa#216 adds E0501 (docs/TEST_CHANGES.md).
    // TC-038-1: 80 -> 83, LoHuWiKa#038 adds E0920 to E0922 (docs/TEST_CHANGES.md).
    assert_eq!(v.as_array().map(Vec::len), Some(83));
    assert_eq!(v[0]["code"], "E0001");
}

#[test]
fn codes_takes_no_arguments() {
    let o = run(&["codes", "E0001"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: codes takes no arguments{USAGE_HINT}")
    );
}

#[test]
fn codes_unknown_format_is_usage_error() {
    let o = run(&["codes", "--format=yaml"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown format `yaml` (use text or json){USAGE_HINT}")
    );
}

// ------------------------------------------------------------ merge

const BASE: &str = "tests/merge/base";
const VENDOR: &str = "tests/merge/vendor";

#[test]
fn merge_override_writes_library_and_report() {
    let out = scratch_dir("cli-merge-override");
    let o = run(&[
        "merge",
        "--force",
        "-o",
        out.to_str().unwrap_or_default(),
        BASE,
        VENDOR,
    ]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert!(stderr(&o).contains("merge: wrote"), "{}", stderr(&o));
    assert!(out.join("library.toml").is_file());
    let report = std::fs::read_to_string(out.join("MERGE_REPORT.json")).expect("report written");
    assert!(report.contains("\"kept\": \"merge-test-vendor\", \"dropped\": \"merge-test-base\""));
}

#[test]
fn merge_json_format_prints_diagnostics_as_json() {
    let out = scratch_dir("cli-merge-json");
    let o = run(&[
        "merge",
        "--format=json",
        "--force",
        "-o",
        out.to_str().unwrap_or_default(),
        BASE,
        VENDOR,
    ]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).expect("valid JSON");
    assert_eq!(v["schema"], "lohuwika-libcheck-diagnostics/1");
}

#[test]
fn merge_on_conflict_first_and_last_resolve_conflict() {
    for (policy, reason) in [("first", "on-conflict=first"), ("last", "on-conflict=last")] {
        let out = scratch_dir(&format!("cli-merge-{policy}"));
        let flag = format!("--on-conflict={policy}");
        let o = run(&[
            "merge",
            "--force",
            &flag,
            "-o",
            out.to_str().unwrap_or_default(),
            BASE,
            "tests/merge/conflict",
        ]);
        assert_eq!(code(&o), Some(0), "{policy}: {}", describe(&o));
        let report =
            std::fs::read_to_string(out.join("MERGE_REPORT.json")).expect("report written");
        assert!(report.contains(reason), "{policy}: {report}");
    }
}

#[test]
fn merge_error_policy_is_default_and_fails_on_conflict() {
    let out = scratch_dir("cli-merge-error");
    let o = run(&[
        "merge",
        "--force",
        "-o",
        out.to_str().unwrap_or_default(),
        BASE,
        "tests/merge/conflict",
    ]);
    assert_eq!(code(&o), Some(1), "{}", describe(&o));
    assert!(stdout(&o).contains("error[E0123]"));
    assert!(stderr(&o).contains("merge: nothing written because of the errors above"));
    assert!(
        !out.join("library.toml").exists(),
        "nothing may be written on errors"
    );
}

#[test]
fn merge_without_output_dir_is_usage_error() {
    let o = run(&["merge", BASE, VENDOR]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: merge needs an output directory: -o <dir>{USAGE_HINT}")
    );
}

#[test]
fn merge_with_one_manifest_is_usage_error() {
    let out = scratch_dir("cli-merge-one");
    let o = run(&["merge", "-o", out.to_str().unwrap_or_default(), BASE]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: merge needs at least two library manifests{USAGE_HINT}")
    );
}

#[test]
fn merge_dash_o_without_value_is_usage_error() {
    let o = run(&["merge", BASE, "-o"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: -o needs a directory{USAGE_HINT}")
    );
}

#[test]
fn merge_unknown_on_conflict_value_is_usage_error() {
    let out = scratch_dir("cli-merge-bad-policy");
    let o = run(&[
        "merge",
        "--on-conflict=newest",
        "-o",
        out.to_str().unwrap_or_default(),
        BASE,
        VENDOR,
    ]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: unknown --on-conflict value `newest` (use error, first or last){USAGE_HINT}")
    );
}

#[test]
fn merge_existing_output_without_force_is_output_error() {
    let out = scratch_dir("cli-merge-exists");
    let out_s = out.to_str().unwrap_or_default();
    let first = run(&["merge", "-o", out_s, BASE, VENDOR]);
    assert_eq!(code(&first), Some(0), "{}", describe(&first));
    let second = run(&["merge", "-o", out_s, BASE, VENDOR]);
    assert_eq!(code(&second), Some(3), "{}", describe(&second));
    assert!(
        stderr(&second).contains("already exists; use --force to overwrite"),
        "{}",
        stderr(&second)
    );
}

#[test]
fn merge_missing_manifest_reports_e0002_and_writes_nothing() {
    let out = scratch_dir("cli-merge-missing");
    let o = run(&[
        "merge",
        "--force",
        "-o",
        out.to_str().unwrap_or_default(),
        BASE,
        "tests/merge/nope",
    ]);
    assert_eq!(code(&o), Some(1), "{}", describe(&o));
    assert!(stdout(&o).contains("error[E0002]: library manifest not found"));
    assert!(!out.join("library.toml").exists());
}

#[test]
fn merge_identical_part_is_warning_and_fails_with_deny_warnings() {
    let base = "tests/invalid/W0124_identical_part/base";
    let app = "tests/invalid/W0124_identical_part";
    let ok_out = scratch_dir("cli-merge-w0124-ok");
    let ok = run(&[
        "merge",
        "--force",
        "-o",
        ok_out.to_str().unwrap_or_default(),
        base,
        app,
    ]);
    assert_eq!(code(&ok), Some(0), "{}", describe(&ok));
    assert!(stdout(&ok).contains("warning[W0124]"));

    let deny_out = scratch_dir("cli-merge-w0124-deny");
    let deny = run(&[
        "merge",
        "--force",
        "--deny-warnings",
        "-o",
        deny_out.to_str().unwrap_or_default(),
        base,
        app,
    ]);
    assert_eq!(code(&deny), Some(1), "{}", describe(&deny));
    assert!(stderr(&deny).contains("merge: nothing written because of the errors above"));
    assert!(!deny_out.join("library.toml").exists());
}

/// Writes a file below a scratch directory.
fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("directory");
    std::fs::write(path, text).expect("file written");
}

/// Writes the library `name` with the given `parts` entries into `dir`.
fn put_library(dir: &Path, name: &str, parts: &[&str]) {
    let text = format!(
        "format_version = \"0.1\"\n\n[library]\nname = \"{name}\"\nversion = \"0.1.0\"\n\
         description = \"Merge test\"\nlicense = \"CC-BY-4.0\"\nparts = {parts:?}\n"
    );
    put(&dir.join("library.toml"), &text);
}

/// Text of a small valid part with the given id.
fn part_text(id: &str) -> String {
    let part = library_dir().join("tests/merge/base/parts/generic_merge_base_only.toml");
    let part = std::fs::read_to_string(part).expect("part file");
    part.replace("generic_merge_base_only", id)
}

/// [`part_text`] with a curve in the data file `data/curve.csv`.
fn part_with_data(id: &str) -> String {
    let curve = "\n[[curves]]\nname = \"i_v\"\nfile = \"data/curve.csv\"\nx = \"v\"\ny = \"i\"\nx_unit = \"V\"\ny_unit = \"A\"\n";
    part_text(id) + curve
}

/// Libraries `p1` (part below `parts/`) and `p2` (part in `../common/`), an own file of the user in
/// `work/common/x.toml`, where the merge into `work/out` wrote before LoHuWiKa#293.
fn libraries_with_a_part_outside(name: &str) -> PathBuf {
    let dir = scratch_dir(name);
    put_library(&dir.join("p1"), "one", &["parts/a.toml"]);
    put(&dir.join("p1/parts/a.toml"), &part_text("generic_merge_a"));
    put_library(&dir.join("p2"), "two", &["../common/x.toml"]);
    put(&dir.join("common/x.toml"), &part_text("generic_merge_x"));
    put(&dir.join("work/common/x.toml"), "my own file\n");
    dir
}

fn merge_in(cwd: &Path, args: &[&str]) -> std::process::Output {
    std::process::Command::new(common::tool())
        .current_dir(cwd)
        .arg("merge")
        .args(args)
        .output()
        .expect("the lohuwika-libcheck test binary must start")
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// LoHuWiKa#293 C1, C4: a part from outside of its library gets a place inside of `-o`.
#[test]
fn merge_keeps_a_part_from_outside_of_its_library_inside_of_the_output() {
    let dir = libraries_with_a_part_outside("cli-merge-outside");
    let work = dir.join("work");
    // `out3/two/../../common` would be `work/common`.
    put_library(
        &dir.join("p2"),
        "two",
        &["../../cli-merge-outside/common/x.toml"],
    );
    let o = merge_in(&work, &["-o", "out3", "../p1", "../p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert_eq!(read(work.join("common/x.toml")), "my own file\n");
    let names: Vec<_> = std::fs::read_dir(&work).expect("work").flatten().collect();
    assert_eq!(names.len(), 2, "only `common` and `out3`: {names:?}");
    let place = "two/external/generic_merge_x/x.toml";
    assert_eq!(
        read(work.join("out3").join(place)),
        part_text("generic_merge_x")
    );
    assert!(read(work.join("out3/library.toml")).contains(&format!(
        "parts = [\n  \"one/parts/a.toml\",\n  \"{place}\",\n]"
    )));
    let out = work.join("out3");
    let c = run(&["check", "--deny-warnings", out.to_str().expect("UTF-8")]);
    assert_eq!(code(&c), Some(0), "{}", describe(&c));
}

/// LoHuWiKa#293 C1: the example of the ticket, `two/../common` in the output directory itself.
#[test]
fn merge_replaces_no_file_next_to_the_library_directories() {
    let dir = libraries_with_a_part_outside("cli-merge-outside-same");
    let work = dir.join("work");
    let o = merge_in(&work, &["-o", ".", "../p1", "../p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert_eq!(read(work.join("common/x.toml")), "my own file\n");
}

/// LoHuWiKa#293 R3: outside parts with the same file name, and with data files, do not meet, also not
/// in a directory `external` of the library itself.
#[test]
fn merge_gives_outside_parts_separate_places() {
    let dir = scratch_dir("cli-merge-same-place");
    put_library(&dir.join("p1"), "one", &["parts/a.toml"]);
    put(&dir.join("p1/parts/a.toml"), &part_text("generic_merge_a"));
    put_library(
        &dir.join("p2"),
        "two",
        &["../c1/x.toml", "../c2/x.toml", "external/y.toml"],
    );
    for (folder, id, last) in [("c1", "generic_merge_x1", 1), ("c2", "generic_merge_x2", 2)] {
        put(&dir.join(folder).join("x.toml"), &part_with_data(id));
        put(
            &dir.join(folder).join("data/curve.csv"),
            &format!("v,i\nV,A\n0,0\n1,{last}\n"),
        );
    }
    put(
        &dir.join("p2/external/y.toml"),
        &part_text("generic_merge_y"),
    );
    let o = merge_in(&dir, &["-o", "out", "p1", "p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    let two = dir.join("out/two");
    assert_eq!(
        read(two.join("external-2/generic_merge_x1/data/curve.csv")),
        "v,i\nV,A\n0,0\n1,1\n"
    );
    assert_eq!(
        read(two.join("external-2/generic_merge_x2/data/curve.csv")),
        "v,i\nV,A\n0,0\n1,2\n"
    );
    assert!(two.join("external/y.toml").is_file());
    let c = merge_check(&dir.join("out"));
    assert_eq!(code(&c), Some(0), "{}", describe(&c));
}

fn merge_check(out: &Path) -> std::process::Output {
    run(&["check", out.to_str().expect("UTF-8")])
}

/// LoHuWiKa#293: names that differ only in case are one file on Windows. (Only a file system with
/// both names can show it.)
#[cfg(target_os = "linux")]
#[test]
fn merge_result_has_no_names_that_differ_only_in_case() {
    let dir = scratch_dir("cli-merge-case");
    put_library(&dir.join("p1"), "one", &["parts/a.toml", "parts/A.toml"]);
    put(&dir.join("p1/parts/a.toml"), &part_text("generic_merge_a"));
    put(&dir.join("p1/parts/A.toml"), &part_text("generic_merge_b"));
    put_library(&dir.join("p2"), "two", &["c.toml"]);
    put(&dir.join("p2/c.toml"), &part_text("generic_merge_c"));
    let o = merge_in(&dir, &["-o", "out", "p1", "p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    let one = dir.join("out/one");
    assert_eq!(read(one.join("parts/a.toml")), part_text("generic_merge_a"));
    assert!(!one.join("parts/A.toml").exists());
    assert_eq!(
        read(one.join("external/generic_merge_b/A.toml")),
        part_text("generic_merge_b")
    );
}

/// LoHuWiKa#293 C2, C3: a part file in the output directory is replaced only with `--force`.
#[test]
fn merge_replaces_a_part_file_only_with_force() {
    let dir = libraries_with_a_part_outside("cli-merge-in-the-way");
    let mine = dir.join("out/one/parts/a.toml");
    put(&mine, "my own file\n");
    let o = merge_in(&dir, &["-o", "out", "p1", "p2"]);
    assert_eq!(code(&o), Some(3), "{}", describe(&o));
    assert_eq!(
        stderr(&o),
        "lohuwika-libcheck: `out/one/parts/a.toml` already exists; use --force to overwrite\n"
    );
    assert_eq!(read(mine.clone()), "my own file\n");
    assert!(!dir.join("out/library.toml").exists(), "nothing written");
    assert!(!dir.join("out/two").exists(), "nothing written");

    let o = merge_in(&dir, &["--force", "-o", "out", "p1", "p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert_eq!(read(mine), part_text("generic_merge_a"));

    // An empty output directory, and one with other files, need no `--force`.
    put(&dir.join("other/notes.txt"), "notes\n");
    let o = merge_in(&dir, &["-o", "other", "p1", "p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert_eq!(read(dir.join("other/notes.txt")), "notes\n");
}

/// LoHuWiKa#293 R2: a report without `library.toml`, and a file or a directory in the wrong place.
#[test]
fn merge_names_what_is_in_the_way() {
    let dir = libraries_with_a_part_outside("cli-merge-wrong-kind");
    put(&dir.join("o1/MERGE_REPORT.json"), "mine");
    put(&dir.join("o2/one"), "mine");
    put(&dir.join("o3/one/parts/a.toml/mine"), "mine");
    for (args, message) in [
        (
            vec!["-o", "o1"],
            "`o1/MERGE_REPORT.json` already exists; use --force to overwrite",
        ),
        (vec!["--force", "-o", "o2"], "`o2/one` is not a directory"),
        (
            vec!["--force", "-o", "o3"],
            "`o3/one/parts/a.toml` is a directory",
        ),
    ] {
        let o = merge_in(&dir, &[&args[..], &["p1", "p2"]].concat());
        assert_eq!(code(&o), Some(3), "{}", describe(&o));
        assert_eq!(stderr(&o), format!("lohuwika-libcheck: {message}\n"));
        let out = dir.join(args.last().expect("a directory"));
        assert!(!out.join("library.toml").exists(), "nothing written");
    }
    assert_eq!(read(dir.join("o1/MERGE_REPORT.json")), "mine");
    assert_eq!(read(dir.join("o2/one")), "mine");
}

/// LoHuWiKa#293 R1: links in the output directory do not lead outside, also with `--force`.
#[cfg(unix)]
#[test]
fn merge_does_not_follow_links_in_the_output_directory() {
    let dir = libraries_with_a_part_outside("cli-merge-links");
    put(&dir.join("mine/parts/a.toml"), "my own file\n");
    std::fs::create_dir_all(dir.join("o1")).expect("directory");
    std::os::unix::fs::symlink("../mine", dir.join("o1/one")).expect("link");
    std::fs::create_dir_all(dir.join("o2/one/parts")).expect("directory");
    std::os::unix::fs::symlink(
        "../../../mine/parts/a.toml",
        dir.join("o2/one/parts/a.toml"),
    )
    .expect("link");
    for (out, link) in [("o1", "o1/one"), ("o2", "o2/one/parts/a.toml")] {
        let o = merge_in(&dir, &["--force", "-o", out, "p1", "p2"]);
        assert_eq!(code(&o), Some(3), "{}", describe(&o));
        assert_eq!(
            stderr(&o),
            format!(
                "lohuwika-libcheck: `{link}` is a link; merge writes only inside of the output directory\n"
            )
        );
        assert!(!dir.join(out).join("library.toml").exists());
    }
    // A hard link: the file in the output directory is replaced, the other name keeps its text.
    std::fs::create_dir_all(dir.join("o3/one/parts")).expect("directory");
    std::fs::hard_link(
        dir.join("mine/parts/a.toml"),
        dir.join("o3/one/parts/a.toml"),
    )
    .expect("hard link");
    let o = merge_in(&dir, &["--force", "-o", "o3", "p1", "p2"]);
    assert_eq!(code(&o), Some(0), "{}", describe(&o));
    assert_eq!(read(dir.join("mine/parts/a.toml")), "my own file\n");
    assert_eq!(
        read(dir.join("o3/one/parts/a.toml")),
        part_text("generic_merge_a")
    );
}

/// LoHuWiKa#217 C6, C9: mistakes in a copy of `generic_opamp` name the parameter.
#[test]
fn check_names_the_wrong_opamp_parameter() {
    let part = library_dir().join("parts/generic_opamp.toml");
    let part = std::fs::read_to_string(part).expect("part file");
    let dir = scratch_dir("opamp_parameter");
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("generic_opamp.toml");
    for (old, new, text) in [
        (
            "default = 0.5e6",
            "default = 0",
            "error[E0033]: `default` (0) of parameter `slew_rate` is outside [1, inf]",
        ),
        (
            "params = { i_out_max",
            "params = { slewrate = 1, i_out_max",
            "error[E0075]: unknown parameter `slewrate` in `params` of test `short_circuit_current`",
        ),
    ] {
        assert!(part.contains(old));
        let changed = part.replacen(old, new, 1);
        std::fs::write(&file, &changed).expect("write");
        let o = run(&["check", &file.to_string_lossy()]);
        assert_eq!(code(&o), Some(1), "{}", describe(&o));
        assert!(stdout(&o).contains(text), "{}", describe(&o));
        assert_eq!(std::fs::read_to_string(&file).expect("read"), changed);
    }
}

/// LoHuWiKa#287: `coupling` needs two `L` elements to couple. Not a fixture in `library/tests`: the
/// C++ program does not know `[inductor]`.
#[test]
fn coupling_without_two_inductors_is_e1371() {
    let part = library_dir().join("parts/generic_inductor_coupled.toml");
    let good = std::fs::read_to_string(part).expect("part file");
    let dir = scratch_dir("coupling_287");
    std::fs::create_dir_all(&dir).expect("folder");
    let line = good.lines().position(|l| l == "coupling = -0.6");
    let line = line.expect("coupling") + 1;
    let check = |name: &str, text: &str| {
        let path = dir.join(name);
        std::fs::write(&path, text).expect("part file");
        let o = run(&["check", &path.to_string_lossy()]);
        (code(&o), stdout(&o) + &stderr(&o))
    };
    let (status, out) = check("two.toml", &good);
    assert_eq!(status, Some(0), "{out}");

    let l2 = good.split("[[model.elements]]").nth(3).expect("L2");
    assert!(l2.contains("name = \"L2\""), "{l2}");
    let third = l2.replace("\"L2\"", "\"L3\"");
    let one = good.replace(l2, &l2.replace("\"L\"", "\"C\"").replace("l =", "c ="));
    let three = good.replace(l2, &format!("{l2}[[model.elements]]{third}"));
    for (name, text, found) in [("one.toml", one, 1), ("three.toml", three, 3)] {
        let (status, out) = check(name, &text);
        assert_eq!(status, Some(1), "{out}");
        let message = format!(
            "error[E1371]: generic_inductor_coupled: coupling needs exactly two `L` elements in \
             [model], found {found}\n"
        );
        assert!(out.starts_with(&message), "{out}");
        let place = format!("{name}:{line}:12\n");
        let second = out.lines().nth(1).map(|l| format!("{l}\n"));
        assert!(second.is_some_and(|l| l.ends_with(&place)), "{out}");
        assert_eq!(out.matches("error[").count(), 1, "{out}");
    }
}

#[test]
fn list_without_paths_is_usage_error() {
    let o = run(&["list", "--format=json"]);
    assert_eq!(code(&o), Some(2));
    assert_eq!(
        stderr(&o),
        format!("lohuwika-libcheck: list needs at least one path{USAGE_HINT}")
    );
    assert!(stdout(&o).is_empty());
    let o = run(&["list", "tests/valid/part_minimal.toml"]);
    assert_eq!(code(&o), Some(0), "{}", stderr(&o));
}
