// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Output files of `lohuwika run` and `lohuwika convert`; `--threads` never changes them.

use crate::support;

use std::fs;

use support::{cli, fixture, unique_temp_dir, CLI_FIXTURES};

/// Enough rows for several pieces of the writer.
const RC: &str = "* rc\nV1 in 0 SIN(0 1 1k)\nR1 in out 1k\nC1 out 0 1u\n.tran 1u 20m\n.end\n";
/// Starts, then fails: the step limit is reached.
const LIMIT: &str = "5000";

#[test]
fn file_equals_standard_output_for_every_thread_count() {
    let dir = unique_temp_dir("lohuwika-stream");
    fs::create_dir_all(&dir).expect("folder");
    let net = dir.join("rc.cir").to_string_lossy().into_owned();
    let out = dir.join("out.csv").to_string_lossy().into_owned();
    fs::write(&net, RC).expect("netlist");
    let want = cli(&["run", &net]);
    assert_eq!(want.code, 0, "{}", want.err);
    for threads in ["1", "2", "4", "1000", "auto"] {
        let r = cli(&["run", "--threads", threads, "-o", &out, &net]);
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
        let got = fs::read_to_string(&out).expect("output");
        assert!(got == want.out, "threads {threads}");
    }
    assert_eq!(
        fs::read_dir(&dir).expect("folder").count(),
        2,
        "no part file"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn failed_run_keeps_the_old_output_and_leaves_no_part_file() {
    let dir = unique_temp_dir("lohuwika-stream");
    fs::create_dir_all(&dir).expect("folder");
    let net = dir.join("rc.cir").to_string_lossy().into_owned();
    let out = dir.join("out.csv").to_string_lossy().into_owned();
    fs::write(&net, RC).expect("netlist");
    fs::write(&out, "old").expect("old output");
    let r = cli(&["run", "--max-steps", LIMIT, "-o", &out, &net]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.starts_with(&format!(
            "{net}: error: simulation failed: maximum step count {LIMIT} exceeded at t = "
        )),
        "{}",
        r.err
    );
    assert_eq!(fs::read_to_string(&out).expect("output"), "old");
    assert_eq!(
        fs::read_dir(&dir).expect("folder").count(),
        2,
        "no part file"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn bad_thread_counts_are_usage_errors() {
    let net = fixture(CLI_FIXTURES, "rc_ok.cir");
    for bad in ["0", "-1", "abc", ""] {
        let r = cli(&["run", "--threads", bad, &net]);
        assert_eq!(r.code, 2, "{bad}");
        assert_eq!(
            r.err,
            "lohuwika: error: option --threads needs a positive integer or 'auto'\n\
             Run 'lohuwika --help' for usage.\n"
        );
        assert!(r.out.is_empty());
    }
    assert_eq!(cli(&["run", "--threads"]).code, 2);
}

/// Folder with the netlist; the paths of the netlist and of two files in the folder.
fn folder() -> (std::path::PathBuf, [String; 3]) {
    let dir = unique_temp_dir("lohuwika-table");
    fs::create_dir_all(&dir).expect("folder");
    let path = |f: &str| dir.join(f).to_string_lossy().into_owned();
    let files = [path("rc.cir"), path("rc.bin"), path("rc.csv")];
    fs::write(&files[0], RC).expect("netlist");
    (dir, files)
}

#[test]
fn converted_binary_file_equals_the_csv_of_the_run() {
    let (dir, [net, bin, csv]) = folder();
    let want = cli(&["run", &net]);
    assert_eq!(want.code, 0, "{}", want.err);
    let r = cli(&["run", "--format", "bin", "-o", &bin, &net]);
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
    for threads in ["1", "3", "auto"] {
        let r = cli(&["convert", "--threads", threads, &bin, "-o", &csv]);
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, "", ""));
        let got = fs::read_to_string(&csv).expect("CSV");
        assert!(got == want.out, "threads {threads}");
    }
    let r = cli(&["convert", &bin]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r.out == want.out);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn damaged_table_keeps_the_old_csv() {
    let (dir, [net, bin, csv]) = folder();
    assert_eq!(cli(&["run", "--format", "bin", "-o", &bin, &net]).code, 0);
    let whole = fs::read(&bin).expect("table");
    fs::write(&bin, &whole[..whole.len() - 1]).expect("table");
    fs::write(&csv, "old").expect("old CSV");
    for (input, message) in [
        (&bin, "table file is damaged or incomplete"),
        (&net, "not a LoHuWiKa table file"),
    ] {
        let r = cli(&["convert", input, "-o", &csv]);
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        assert_eq!(r.err, format!("{input}: error: {message}\n"));
        assert_eq!(fs::read_to_string(&csv).expect("CSV"), "old");
    }
    // The table itself as output: refused, not emptied.
    fs::write(&bin, &whole).expect("table");
    let r = cli(&["convert", &bin, "-o", &bin]);
    assert_eq!(
        (r.code, r.err.lines().next()),
        (
            2,
            Some("lohuwika: error: the CSV file must not be the table file")
        )
    );
    assert!(fs::read(&bin).expect("table") == whole);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wrong_convert_and_format_options_are_usage_errors() {
    let net = fixture(CLI_FIXTURES, "rc_ok.cir");
    let usage = |args: &[&str]| {
        let r = cli(args);
        assert_eq!((r.code, r.out.as_str()), (2, ""), "{args:?}");
        r.err.lines().next().unwrap_or_default().to_owned()
    };
    assert_eq!(
        usage(&["convert"]),
        "lohuwika: error: convert needs a table file"
    );
    assert_eq!(
        usage(&["convert", "a.bin", "b.bin"]),
        "lohuwika: error: more than one table file given"
    );
    assert_eq!(
        usage(&["convert", "--fast", "a.bin"]),
        "lohuwika: error: unknown option '--fast'"
    );
    assert_eq!(
        usage(&["run", "--format", "xml", &net]),
        "lohuwika: error: option --format needs csv or bin"
    );
}

/// LoHuWiKa#175 R1: `-o` writes an existing file in place; mode, hard links and the content
/// seen through the link follow (Base before 161; 161 renamed a part file over it).
#[cfg(unix)]
#[test]
fn output_file_keeps_mode_and_hard_links() {
    use std::os::unix::fs::{MetadataExt, PermissionsExt};
    let dir = unique_temp_dir("lohuwika-keep");
    fs::create_dir_all(&dir).expect("folder");
    let net = dir.join("rc.cir").to_string_lossy().into_owned();
    let out = dir.join("out.csv");
    let link = dir.join("link.csv");
    fs::write(&net, RC).expect("netlist");
    fs::write(&out, "old").expect("old output");
    fs::set_permissions(&out, fs::Permissions::from_mode(0o600)).expect("mode");
    fs::hard_link(&out, &link).expect("hard link");
    let before = fs::metadata(&out).expect("metadata");
    let r = cli(&["run", "-o", &out.to_string_lossy(), &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    let after = fs::metadata(&out).expect("metadata");
    assert_eq!(after.mode() & 0o777, 0o600);
    assert_eq!(after.nlink(), 2);
    assert_eq!(
        (after.ino(), after.uid(), after.gid()),
        (before.ino(), before.uid(), before.gid())
    );
    let text = fs::read_to_string(&out).expect("output");
    assert!(text.starts_with("time,"), "{text}");
    assert_eq!(fs::read_to_string(&link).expect("link"), text);
    assert_eq!(
        fs::read_dir(&dir).expect("folder").count(),
        3,
        "no part file"
    );
    let _ = fs::remove_dir_all(&dir);
}

/// LoHuWiKa#175 edge cases: a read-only file stays as it was, with the error of Base; a
/// symbolic link is followed.
#[cfg(unix)]
#[test]
fn read_only_output_and_symbolic_link() {
    use std::os::unix::fs::PermissionsExt;
    let dir = unique_temp_dir("lohuwika-readonly");
    fs::create_dir_all(&dir).expect("folder");
    let net = dir.join("rc.cir").to_string_lossy().into_owned();
    let out = dir.join("out.csv");
    fs::write(&net, RC).expect("netlist");
    fs::write(&out, "old").expect("old output");
    fs::set_permissions(&out, fs::Permissions::from_mode(0o400)).expect("mode");
    // Root may write anyway: the check needs a file that refuses writing.
    if fs::OpenOptions::new().write(true).open(&out).is_err() {
        let path = out.to_string_lossy().into_owned();
        let r = cli(&["run", "-o", &path, &net]);
        assert_eq!(r.code, 1);
        assert_eq!(r.err, format!("lohuwika: error: cannot write '{path}'\n"));
        assert_eq!(fs::read_to_string(&out).expect("output"), "old");
    }
    fs::set_permissions(&out, fs::Permissions::from_mode(0o600)).expect("mode");
    let link = dir.join("link.csv");
    std::os::unix::fs::symlink(&out, &link).expect("symbolic link");
    let r = cli(&["run", "-o", &link.to_string_lossy(), &net]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(fs::symlink_metadata(&link)
        .expect("link")
        .file_type()
        .is_symlink());
    assert!(fs::read_to_string(&out)
        .expect("output")
        .starts_with("time,"));
    let _ = fs::remove_dir_all(&dir);
}

/// LoHuWiKa#175 R3: Ctrl+C (SIGINT) during a run leaves no file next to the output, and the
/// old content stays when the run had not reached the writing.
#[cfg(unix)]
#[test]
fn interrupted_run_leaves_no_part_file() {
    use std::process::Command;
    let dir = unique_temp_dir("lohuwika-sigint");
    fs::create_dir_all(&dir).expect("folder");
    let net = dir.join("long.cir");
    let out = dir.join("out.csv");
    // Long enough to be running when the signal comes.
    fs::write(
        &net,
        "* long\nV1 in 0 SIN(0 1 1k)\nR1 in out 1k\nC1 out 0 1u\n.tran 1n 10\n.end\n",
    )
    .expect("netlist");
    fs::write(&out, "old").expect("old output");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["run", "-o", &out.to_string_lossy(), &net.to_string_lossy()])
        .spawn()
        .expect("start lohuwika");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let sent = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .expect("kill");
    assert!(sent.success());
    let status = child.wait().expect("wait");
    assert!(
        !status.success(),
        "the run ended by itself before the signal"
    );
    let mut names: Vec<String> = fs::read_dir(&dir)
        .expect("folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["long.cir", "out.csv"]);
    assert_eq!(fs::read_to_string(&out).expect("output"), "old");
    let _ = fs::remove_dir_all(&dir);
}
