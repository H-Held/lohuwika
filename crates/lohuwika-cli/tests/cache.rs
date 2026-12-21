// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#166: `run --cache`, `--reuse`, `cache info|clear`.

mod support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{cli, meas_value, unique_temp_dir};

/// RC low pass with a diode model and an included resistor.
const NET: &str = "* title one\nV1 in 0 PULSE(0 1 1u 1n 1n 5u 10u)\nR1 in out 1k\nC1 out 0 1n\n\
                   D1 out 0 dm\n.model dm d is=1e-14\n.include part.inc\n.tran 10n 40u\n.end\n";
const PART: &str = "R2 out 0 100k\n";
/// Project file: every run is stored, cache folder next to it.
const PROJECT: &str = "[simulation]\ncache_min_seconds = 0\ncache_dir = \"cache\"\n";

/// A folder with netlist, included file and project file; removed at the end.
struct Project {
    dir: PathBuf,
}

impl Project {
    fn new(project: &str) -> Self {
        let dir = unique_temp_dir("lohuwika-cache-test");
        fs::create_dir_all(&dir).expect("folder");
        let p = Self { dir };
        p.write("rc.cir", NET);
        p.write("part.inc", PART);
        p.write("rc.lohuwika.toml", project);
        p
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.dir.join(name), text).expect("write");
    }

    fn edit(&self, name: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.dir.join(name)).expect("read");
        assert!(text.contains(from), "{from} in {text}");
        self.write(name, &text.replacen(from, to, 1));
    }

    fn path(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }

    fn cache(&self) -> PathBuf {
        self.dir.join("cache")
    }

    fn entries(&self) -> usize {
        fs::read_dir(self.cache()).map_or(0, |r| r.count())
    }

    fn run(&self, args: &[&str]) -> support::Run {
        let net = self.path("rc.cir");
        let mut all = vec!["run"];
        all.extend_from_slice(args);
        all.push(&net);
        let r = cli(&all);
        assert_eq!(r.code, 0, "{args:?}: {}", r.err);
        r
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn hit(err: &str) -> bool {
    err.starts_with("cache: hit, result of ")
        && err.lines().next().is_some_and(|l| l.ends_with(" UTC"))
}

/// C1, C16: the second run is a hit with the same output.
#[test]
fn second_run_is_a_hit_with_the_same_output() {
    let p = Project::new(PROJECT);
    let first = p.run(&["--cache"]);
    assert_eq!(first.err, "cache: stored\n");
    let second = p.run(&["--cache"]);
    assert!(hit(&second.err), "{}", second.err);
    assert_eq!(first.out, second.out);
    assert_eq!(p.entries(), 1);
    // The project file alone switches it on; `--no-cache` wins.
    p.write("rc.lohuwika.toml", &format!("{PROJECT}cache = true\n"));
    assert!(hit(&p.run(&[]).err));
    assert_eq!(p.run(&["--no-cache"]).err, "");
}

/// C2: without the option no folder appears.
#[test]
fn no_cache_folder_without_the_option() {
    let p = Project::new(PROJECT);
    assert_eq!(p.run(&[]).err, "");
    assert_eq!(p.run(&["--cache", "--no-cache"]).err, "");
    assert_eq!(p.run(&["--no-cache", "--cache"]).err, "");
    assert!(!p.cache().exists());
}

/// C3, C16: every change of a value is a miss that names the changed line; the output equals a
/// run without cache.
#[test]
fn changes_that_can_change_values_are_misses() {
    let p = Project::new(PROJECT);
    p.run(&["--cache"]);
    let cases: [(&str, &str, &str, &str); 5] = [
        ("rc.cir", "R1 in out 1k", "R1 in out 1.1k", "R1 in out 1.1k"),
        ("rc.cir", "C1 out 0 1n", "C1 out2 0 1n", "C1 out2 0 1n"),
        ("rc.cir", "is=1e-14", "is=2e-14", ".model dm d is=2e-14"),
        ("part.inc", "100k", "200k", "R2 out 0 200k"),
        ("rc.cir", ".tran 10n 40u", ".tran 10n 30u", ".tran 10n 30u"),
    ];
    for (file, from, to, line) in cases {
        p.edit(file, from, to);
        let r = p.run(&["--cache"]);
        assert_eq!(
            r.err,
            format!("cache: miss, changed: {line}\ncache: stored\n")
        );
        assert_eq!(r.out, p.run(&[]).out, "{line}");
    }
    p.edit("rc.cir", ".tran", ".options reltol=1e-4\n.tran");
    let r = p.run(&["--cache"]);
    assert!(
        r.err
            .starts_with("cache: miss, changed: .options reltol=1e-4\n"),
        "{}",
        r.err
    );
    let r = p.run(&["--cache", "--fast=2"]);
    // Fast mode changes the largest step first (no tmax in the netlist).
    assert!(
        r.err.contains("cache: miss, changed: max_step = "),
        "{}",
        r.err
    );
    assert!(!hit(&r.err));
}

/// C4: comments, spaces, title, threads and measurements give a hit; the new measurement is
/// computed from the stored waveforms.
#[test]
fn changes_without_effect_on_values_are_hits() {
    let p = Project::new(PROJECT);
    let first = p.run(&["--cache"]);
    p.edit("rc.cir", "* title one", "* another title\n* a comment");
    p.edit("rc.cir", "R1 in out 1k", "R1   in  out\t1k ; inline");
    assert!(hit(&p.run(&["--cache", "--threads", "1"]).err));
    p.edit("rc.cir", ".tran", ".meas tran top MAX v(out)\n.tran");
    let r = p.run(&["--cache"]);
    assert!(hit(&r.err), "{}", r.err);
    assert_eq!(r.out, first.out);
    let fresh = p.run(&[]);
    assert_eq!(meas_value(&r.err, "top"), meas_value(&fresh.err, "top"));
}

/// C5, C6, C7: `--reuse` of a binary result file.
#[test]
fn reuse_takes_a_fitting_file_only() {
    let p = Project::new("");
    let (bin, csv) = (p.path("old.bin"), p.path("new.csv"));
    p.run(&["--format", "bin", "-o", &bin]);
    let r = p.run(&["--reuse", &bin]);
    assert_eq!(r.out, p.run(&[]).out);
    p.edit("rc.cir", "R1 in out 1k", "R1 in out 2k");
    let r = cli(&["run", "--reuse", &bin, "-o", &csv, &p.path("rc.cir")]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1460: stored result does not fit: changed: R1 in out 2k\n"
    );
    assert!(!Path::new(&csv).exists());
    // A file without key: thinned (or a version 1 file).
    p.run(&["--format", "bin", "--thin", "1e-3", "-o", &bin]);
    let r = cli(&["run", "--reuse", &bin, &p.path("rc.cir")]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1461: result file has no circuit information\n"
    );
}

/// LoHuWiKa#187 C1: the file of a run with a `.tran` start lacks the rows before it, which
/// measurements need: `--reuse` refuses it with E1461 instead of other values.
#[test]
fn reuse_refuses_a_file_without_the_rows_before_the_start() {
    let p = Project::new("");
    p.edit(
        "rc.cir",
        ".tran 10n 40u",
        ".meas tran vmax max v(out)\n.tran 10n 40u 20u",
    );
    let (bin, csv) = (p.path("old.bin"), p.path("new.csv"));
    p.run(&["--format", "bin", "-o", &bin]);
    let before = fs::read(&bin).expect("file");
    let r = cli(&["run", "--reuse", &bin, "-o", &csv, &p.path("rc.cir")]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error E1461: result file has no circuit information\n"
    );
    assert!(!Path::new(&csv).exists());
    assert_eq!(fs::read(&bin).expect("file"), before);
}

/// LoHuWiKa#187 C2, edge cases: no start or start 0 (the first sample; a start below 0 is
/// refused by `.tran`) drops no row; `--reuse` gives the output and measurement of a new run.
#[test]
fn reuse_takes_a_file_whose_start_drops_no_row() {
    for start in ["", " 0"] {
        let p = Project::new("");
        let tran = format!(".meas tran vmax max v(out)\n.tran 10n 40u{start}");
        p.edit("rc.cir", ".tran 10n 40u", &tran);
        let bin = p.path("old.bin");
        p.run(&["--format", "bin", "-o", &bin]);
        let r = p.run(&["--reuse", &bin]);
        let fresh = p.run(&[]);
        assert_eq!(r.out, fresh.out, "start '{start}'");
        assert_eq!(
            meas_value(&r.err, "vmax"),
            meas_value(&fresh.err, "vmax"),
            "start '{start}'"
        );
    }
}

/// C8: a damaged entry is simulated again.
#[test]
fn damaged_entry_is_simulated_again() {
    let p = Project::new(PROJECT);
    let first = p.run(&["--cache"]);
    let entry = fs::read_dir(p.cache())
        .expect("cache")
        .next()
        .expect("entry")
        .expect("entry");
    let mut bytes = fs::read(entry.path()).expect("entry");
    let at = bytes.len() / 2;
    bytes[at] ^= 0x40;
    fs::write(entry.path(), bytes).expect("damage");
    let r = p.run(&["--cache"]);
    assert_eq!(
        r.err,
        "lohuwika: warning W1460: cache entry damaged, simulated again\ncache: stored\n"
    );
    assert_eq!(r.out, first.out);
    assert!(hit(&p.run(&["--cache"]).err));
}

/// C10: short runs are not stored by default.
#[test]
fn short_runs_are_not_stored() {
    let p = Project::new("[simulation]\ncache_dir = \"cache\"\n");
    assert_eq!(p.run(&["--cache"]).err, "");
    assert_eq!(p.entries(), 0);
}

/// C11: limit, `cache info`, `cache clear`.
#[test]
fn size_limit_info_and_clear() {
    let p = Project::new(&format!("{PROJECT}cache_max_megabytes = 0.001\n"));
    p.run(&["--cache"]);
    // Larger than the limit: removed at once.
    assert_eq!(p.entries(), 0);
    p.write("rc.lohuwika.toml", PROJECT);
    p.run(&["--cache"]);
    let net = p.path("rc.cir");
    let info = cli(&["cache", "info", &net]);
    assert_eq!(info.code, 0);
    assert!(info.out.contains("entries: 1\n"), "{}", info.out);
    let clear = cli(&["cache", "clear", &net]);
    assert_eq!(clear.code, 0);
    assert!(
        clear.out.starts_with("cache: 1 entries removed from "),
        "{}",
        clear.out
    );
    assert_eq!(p.entries(), 0);
}

/// Cleanup 203 (K6 of cleanup 184): over the limit the entry used longest ago goes first; a
/// hit counts as a use.
#[test]
fn eviction_removes_the_entry_used_longest_ago() {
    let p = Project::new(PROJECT);
    let a = p.run(&["--cache"]);
    assert_eq!(a.err, "cache: stored\n");
    let size: u64 = fs::read_dir(p.cache())
        .expect("cache folder")
        .map(|e| e.expect("entry").metadata().expect("size").len())
        .sum();
    // Room for two entries, not for three.
    let megabytes = 2.5 * size as f64 / 1e6;
    p.write(
        "rc.lohuwika.toml",
        &format!("{PROJECT}cache_max_megabytes = {megabytes}\n"),
    );
    p.edit("rc.cir", "R1 in out 1k", "R1 in out 2k");
    assert!(p.run(&["--cache"]).err.ends_with("cache: stored\n"));
    assert_eq!(p.entries(), 2);
    // A is used again: B is now the entry used longest ago.
    p.edit("rc.cir", "R1 in out 2k", "R1 in out 1k");
    assert!(hit(&p.run(&["--cache"]).err));
    p.edit("rc.cir", "R1 in out 1k", "R1 in out 3k");
    assert!(p.run(&["--cache"]).err.ends_with("cache: stored\n"));
    assert_eq!(p.entries(), 2);
    p.edit("rc.cir", "R1 in out 3k", "R1 in out 1k");
    assert!(hit(&p.run(&["--cache"]).err), "A was removed");
    p.edit("rc.cir", "R1 in out 1k", "R1 in out 2k");
    assert!(!hit(&p.run(&["--cache"]).err), "B was kept");
}

/// C12: a folder that cannot be written gives a warning, the run succeeds.
#[cfg(unix)]
#[test]
fn unwritable_cache_folder_is_a_warning() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new("[simulation]\ncache_min_seconds = 0\ncache_dir = \"ro/cache\"\n");
    let ro = p.dir.join("ro");
    fs::create_dir(&ro).expect("folder");
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o555)).expect("read only");
    // An administrator may write anyway: then there is nothing to check.
    if fs::create_dir(ro.join("probe")).is_err() {
        let r = p.run(&["--cache"]);
        assert!(
            r.err
                .starts_with("lohuwika: warning W1461: cache not writable: "),
            "{}",
            r.err
        );
        assert!(!r.out.is_empty());
    }
    fs::set_permissions(&ro, fs::Permissions::from_mode(0o755)).expect("writable");
}

/// Mode bits of `path` (rights only).
#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

/// Run the built binary with `--cache` under umask 022 (usual default: files 644).
#[cfg(unix)]
fn run_umask_022(p: &Project) {
    let out = std::process::Command::new("sh")
        .args(["-c", "umask 022; exec \"$0\" run --cache \"$1\""])
        .arg(env!("CARGO_BIN_EXE_lohuwika"))
        .arg(p.path("rc.cir"))
        .output()
        .expect("run lohuwika under sh");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{err}");
    assert_eq!(err, "cache: stored\n");
}

/// Only cache entry of the project.
#[cfg(unix)]
fn only_entry(p: &Project) -> PathBuf {
    let all: Vec<PathBuf> = fs::read_dir(p.cache())
        .expect("cache folder")
        .map(|e| e.expect("entry").path())
        .collect();
    assert_eq!(all.len(), 1, "{all:?}");
    assert!(all[0].extension().is_some_and(|x| x == "bin"), "{all:?}");
    all[0].clone()
}

/// LoHuWiKa#189 C1: under umask 022 a new entry is readable by the user only (600), a new
/// folder too (700). Mode bits are checked by metadata, so this also holds as root.
#[cfg(unix)]
#[test]
fn entries_are_readable_by_the_user_only() {
    let p = Project::new(PROJECT);
    run_umask_022(&p);
    assert_eq!(mode(&p.cache()), 0o700);
    assert_eq!(mode(&only_entry(&p)), 0o600);
}

/// LoHuWiKa#189: an existing folder with wider rights keeps them (no change of the user's
/// folder); entries in it still get 600, no temporary file stays.
#[cfg(unix)]
#[test]
fn existing_wide_folder_keeps_its_rights_entries_stay_private() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new(PROJECT);
    fs::create_dir(p.cache()).expect("folder");
    fs::set_permissions(p.cache(), fs::Permissions::from_mode(0o755)).expect("mode");
    run_umask_022(&p);
    assert_eq!(mode(&p.cache()), 0o755);
    assert_eq!(mode(&only_entry(&p)), 0o600);
}

/// C13: no cache for co-simulation.
#[test]
fn no_cache_for_co_simulation() {
    let p = Project::new(PROJECT);
    p.write("x.toml", "x\n");
    let r = cli(&[
        "run",
        "--cache",
        "--cosim",
        &p.path("x.toml"),
        &p.path("rc.cir"),
    ]);
    assert!(
        r.err.starts_with("cache: off for co-simulation\n"),
        "{}",
        r.err
    );
    assert!(!p.cache().exists());
}

#[test]
fn bad_project_and_option_errors() {
    let p = Project::new("[simulation]\ncache = 1\n");
    let r = cli(&["run", &p.path("rc.cir")]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!(
            "{}:2: error: cache must be true or false\n",
            p.path("rc.lohuwika.toml")
        )
    );
    let r = cli(&["run", "--reuse"]);
    assert_eq!(r.code, 2);
    assert!(r
        .err
        .starts_with("lohuwika: error: option --reuse needs a result file\n"));
}
