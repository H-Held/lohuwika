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

/// LoHuWiKa#227 C2, C3: a copy of the program hits the entry of the original, a changed program
/// with the same version and the same path does not.
#[cfg(unix)]
#[test]
fn another_build_never_takes_the_entry() {
    use std::io::Write;
    use std::process::Command;
    let p = Project::new(PROJECT);
    let program = p.dir.join("lohuwika-copy");
    fs::copy(env!("CARGO_BIN_EXE_lohuwika"), &program).expect("copy");
    let run = |program: &Path| {
        // Another test that starts a process can hold the just written file for a moment
        // (`Text file busy`, 26).
        let out = (0..500)
            .find_map(|_| {
                let r = Command::new(program)
                    .args(["run", "--cache", &p.path("rc.cir")])
                    .output();
                match r {
                    Err(e) if e.raw_os_error() == Some(26) => {
                        std::thread::sleep(std::time::Duration::from_millis(20));
                        None
                    }
                    r => Some(r.expect("start")),
                }
            })
            .expect("program file stays busy");
        assert!(out.status.success(), "{out:?}");
        String::from_utf8(out.stderr).expect("UTF-8")
    };
    assert_eq!(
        run(Path::new(env!("CARGO_BIN_EXE_lohuwika"))),
        "cache: stored\n"
    );
    assert!(hit(&run(&program)));
    let mut f = fs::OpenOptions::new()
        .append(true)
        .open(&program)
        .expect("open");
    f.write_all(b"x").expect("append");
    drop(f);
    let err = run(&program);
    assert!(err.starts_with("cache: miss, changed: engine "), "{err}");
    assert!(err.ends_with("cache: stored\n"), "{err}");
    assert!(hit(&run(&program)));
}

/// LoHuWiKa#226 R3: a hit that reads only the saved columns writes what a run without cache
/// writes: CSV, binary, thinned, one thread, `.save` in the netlist, with a measurement.
#[test]
fn hit_with_chosen_columns_has_the_same_output() {
    let p = Project::new(PROJECT);
    let file = p.path("out.bin");
    let cases: [&[&str]; 6] = [
        &["--save", "v(out)"],
        &["--save", "v(out)", "--threads", "1"],
        &["--save", "i(v1)", "--save", "v(in)"],
        &["--save", "v(out)", "--thin", "1e-3"],
        &["--save", "v(out)", "--format", "bin", "-o", &file],
        &["--format", "bin", "--digits", "9", "-o", &file],
    ];
    let both = |args: &[&str], meas: &str| {
        let written = |r: &support::Run| {
            let bytes = fs::read(&file).unwrap_or_default();
            let _ = fs::remove_file(&file);
            (r.out.clone(), bytes)
        };
        let run = p.run(args);
        let fresh = written(&run);
        let mut cached = args.to_vec();
        cached.push("--cache");
        let r = p.run(&cached);
        assert!(hit(&r.err), "{args:?}: {}", r.err);
        assert!(r.err.contains(meas), "{args:?}: {}", r.err);
        assert!(written(&r) == fresh, "{args:?}");
        assert!(fresh.0.len() + fresh.1.len() > 1000, "{args:?}");
    };
    p.run(&["--cache"]);
    for args in cases {
        both(args, "");
    }
    p.edit("rc.cir", ".tran", ".save v(out)\n.tran");
    both(&[], "");
    // The measurement needs a column that is not saved.
    p.edit("rc.cir", ".tran", ".meas tran top max v(in)\n.tran");
    both(&[], "top");
}

/// LoHuWiKa#256: ratings and the HTML report see all columns of a stored result, also when
/// `--save` chooses others.
#[test]
fn stored_result_gives_the_same_ratings_and_curves() {
    let p = Project::new(PROJECT);
    p.write(
        "rc.cir",
        "* title\nV1 in 0 5\nR0 in 0 1k pmax=10m\nR1 in out 1k\nR2 out 0 1k\n.tran 1u 1m\n.end\n",
    );
    let (page, stored) = (p.path("page.html"), p.path("all.bin"));
    let rated = ["--ratings", "strict", "--save", "v(out)"];
    let paged = ["--report", "html", &page, "--save", "v(in)"];
    let curves = || {
        let text = fs::read_to_string(&page).expect("page");
        let svg = text.find("<svg").expect("curves");
        text[svg..text.rfind("</svg>").expect("end of the curves")].to_owned()
    };
    let net = p.path("rc.cir");
    // `Project::run` accepts exit code 0 only.
    let run = |args: &[&str]| cli(&[&["run"], args, &[&net]].concat());
    let fresh = run(&rated);
    assert_eq!(fresh.code, 3, "{}", fresh.err);
    assert!(fresh.err.contains("E1090"), "{}", fresh.err);
    p.run(&paged);
    let want = curves();
    p.run(&["--cache", "--format", "bin", "-o", &stored]);
    for from in [&["--cache"][..], &["--reuse", &stored]] {
        let r = run(&[&rated[..], from].concat());
        assert_eq!(r.code, 3, "{from:?}: {}", r.err);
        assert!(r.err.ends_with(&fresh.err), "{from:?}: {}", r.err);
        assert_eq!(r.out, fresh.out, "{from:?}");
        fs::remove_file(&page).expect("old page");
        p.run(&[&paged[..], from].concat());
        assert!(curves() == want, "{from:?}: other curves");
    }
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

/// LoHuWiKa#191 R3: a cut entry (end block missing) is found while reading the rows of the hit:
/// W1460, simulated again, same output.
#[test]
fn cut_entry_is_simulated_again() {
    let p = Project::new(PROJECT);
    let first = p.run(&["--cache"]);
    let entry = only_entry(&p);
    let bytes = fs::read(&entry).expect("entry");
    fs::write(&entry, &bytes[..bytes.len() - 1]).expect("cut");
    let r = p.run(&["--cache"]);
    assert_eq!(
        r.err,
        "lohuwika: warning W1460: cache entry damaged, simulated again\ncache: stored\n"
    );
    assert_eq!(r.out, first.out);
    assert!(hit(&p.run(&["--cache"]).err));
}

/// LoHuWiKa#191 R3: `--reuse` of a file with a damaged block: same error as before, exit 1, no
/// output file. A fitting file of the same run is taken.
#[test]
fn reuse_of_a_damaged_file_is_the_damaged_file_error() {
    let p = Project::new("");
    let (bin, csv) = (p.path("old.bin"), p.path("new.csv"));
    p.run(&["--format", "bin", "-o", &bin]);
    let mut bytes = fs::read(&bin).expect("file");
    let at = bytes.len() / 2;
    bytes[at] ^= 0x40;
    fs::write(&bin, &bytes).expect("damage");
    let r = cli(&["run", "--reuse", &bin, "-o", &csv, &p.path("rc.cir")]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("lohuwika: error E1012: {bin}: table file is damaged or incomplete\n")
    );
    assert!(!Path::new(&csv).exists());
    bytes[at] ^= 0x40;
    fs::write(&bin, &bytes).expect("repair");
    assert_eq!(p.run(&["--reuse", &bin]).out, p.run(&[]).out);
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

/// LoHuWiKa#257: files of the user in the cache folder stay, whatever their ending.
#[test]
fn only_own_files_are_removed() {
    let p = Project::new(&format!("{PROJECT}cache_max_megabytes = 0.001\n"));
    fs::create_dir_all(p.cache()).expect("folder");
    let own = "0123456789abcdef-0123456789abcdef.bin";
    let users = [
        "firmware.bin",
        "notes.tmp",
        "ABCDEF0123456789-0123456789abcdef.bin",
        "0123456789abcdef-0123456789abcdef.bin.old.tmp",
    ];
    for f in users {
        p.write(&format!("cache/{f}"), &"x".repeat(2000));
    }
    let r = p.run(&["--cache"]);
    // Over the limit at once: not stored.
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    p.write(&format!("cache/{own}"), "x");
    p.write(&format!("cache/{own}.12-34.tmp"), "x");
    let net = p.path("rc.cir");
    let info = cli(&["cache", "info", &net]);
    assert!(info.out.contains("entries: 1\n"), "{}", info.out);
    let clear = cli(&["cache", "clear", &net]);
    assert!(
        clear.out.starts_with("cache: 1 entries removed"),
        "{}",
        clear.out
    );
    let mut left: Vec<String> = fs::read_dir(p.cache())
        .expect("folder")
        .map(|e| e.expect("entry").file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    let mut want = users.to_vec();
    want.sort_unstable();
    assert_eq!(left, want);
}

/// LoHuWiKa#257: the entries in a cache folder inside of the library are no part of the key.
#[test]
fn cache_folder_in_the_library_folder_hits() {
    let p = Project::new(PROJECT);
    p.write(
        "library.toml",
        "format_version = \"0.1\"\n[library]\nname = \"empty\"\nversion = \"0.1.0\"\n\
         description = \"No parts.\"\nlicense = \"CC-BY-4.0\"\nauthors = [\"Test\"]\nparts = []\n",
    );
    let library = p.dir.to_string_lossy().into_owned();
    let run = || p.run(&["--library", &library, "--cache"]);
    assert!(run().err.ends_with("cache: stored\n"));
    let second = run();
    assert!(hit(&second.err), "{}", second.err);
    assert_eq!(p.entries(), 1);
    // Another file of the library still counts.
    p.write("note.txt", "x");
    assert!(!hit(&run().err));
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

/// LoHuWiKa#228 C1: a slow lookup does not count as run time. The newest entry of the netlist is
/// a named pipe: the lookup waits until its other end opens.
#[cfg(target_os = "linux")]
#[test]
fn slow_lookup_is_no_run_time() {
    use std::time::{Duration, Instant};
    const WAIT: Duration = Duration::from_millis(1500);
    let p = Project::new(PROJECT);
    p.run(&["--cache"]);
    let entry = fs::read_dir(p.cache())
        .expect("cache")
        .next()
        .expect("one entry")
        .expect("entry")
        .path();
    fs::remove_file(&entry).expect("remove");
    let made = std::process::Command::new("mkfifo")
        .arg(&entry)
        .status()
        .expect("mkfifo");
    assert!(made.success());
    p.edit("rc.cir", "R1 in out 1k", "R1 in out 2k");
    p.edit("rc.lohuwika.toml", "= 0", "= 1");
    let pipe = entry.clone();
    let other_end = std::thread::spawn(move || {
        std::thread::sleep(WAIT);
        // Without a reader this fails at once: try again, so the run never waits for good.
        use std::os::unix::fs::OpenOptionsExt;
        const O_NONBLOCK: i32 = 0o4000;
        (0..300).any(|_| {
            let open = fs::File::options()
                .write(true)
                .custom_flags(O_NONBLOCK)
                .open(&pipe)
                .is_ok();
            if !open {
                std::thread::sleep(Duration::from_millis(100));
            }
            open
        })
    });
    let start = Instant::now();
    let r = p.run(&["--cache"]);
    assert!(other_end.join().expect("thread"), "no lookup of the entry");
    assert!(start.elapsed() >= WAIT, "the lookup did not wait");
    assert_eq!(r.err, "", "nothing stored");
    assert_eq!(p.entries(), 1, "only the pipe");
}

/// LoHuWiKa#228 C2: a run above the limit is stored.
#[test]
fn run_above_the_limit_is_stored() {
    let p = Project::new(&PROJECT.replace("= 0", "= 1e-9"));
    assert_eq!(p.run(&["--cache"]).err, "cache: stored\n");
    assert_eq!(p.entries(), 1);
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

/// Part file of a resistor `id` with `value` (LoHuWiKa#188).
fn part_toml(id: &str, value: &str) -> String {
    format!(
        "format_version = \"0.1\"\n\n[part]\nid = \"{id}\"\nname = \"Load\"\nversion = \"0.1.0\"\n\
         category = \"test/valid\"\ndescription = \"Cache test load.\"\n\
         author = \"The LoHuWiKa Authors\"\nlicense = \"CC-BY-4.0\"\nquality = \"draft\"\n\n\
         [part.source]\nkind = \"estimate\"\ntitle = \"Cache test fixture\"\n\n\
         [[pins]]\nname = \"p\"\nrole = \"analog\"\n\n[[pins]]\nname = \"n\"\nrole = \"analog\"\n\n\
         [[parameters]]\nname = \"resistance\"\ntype = \"real\"\nunit = \"Ohm\"\n\
         default = \"{value}\"\n\n[model]\nkind = \"primitive\"\nelement = \"R\"\n\
         nodes = [\"p\", \"n\"]\nparams = {{ r = \"{{resistance}}\" }}\n"
    )
}

/// Manifest of library `name`; `dependency` is a `[[dependencies]]` path.
fn manifest(name: &str, dependency: Option<(&str, &str)>) -> String {
    let mut text = format!(
        "format_version = \"0.1\"\n\n[library]\nname = \"{name}\"\nversion = \"1.0.0\"\n\
         description = \"Cache test library\"\nlicense = \"CC0-1.0\"\nparts = [\"parts/*.toml\"]\n"
    );
    if let Some((dep, path)) = dependency {
        text.push_str(&format!(
            "\n[[dependencies]]\nname = \"{dep}\"\npath = \"{path}\"\n"
        ));
    }
    text
}

/// Library `lib/app` with a dependency `lib/base` outside it; the netlist uses the part of
/// `lib/base`. Returns the `--library` folder.
fn dependency_project() -> (Project, String) {
    let p = Project::new(PROJECT);
    for d in ["lib/app/parts", "lib/base/parts"] {
        fs::create_dir_all(p.dir.join(d)).expect("folder");
    }
    p.write(
        "lib/app/library.toml",
        &manifest("cache-app", Some(("cache-base", "../base"))),
    );
    p.write(
        "lib/app/parts/generic_cache_marker.toml",
        &part_toml("generic_cache_marker", "1 kOhm"),
    );
    p.write("lib/base/library.toml", &manifest("cache-base", None));
    p.write(
        "lib/base/parts/generic_cache_load.toml",
        &part_toml("generic_cache_load", "100 kOhm"),
    );
    p.write("part.inc", "X2 out 0 generic_cache_load\n");
    let app = p.path("lib/app");
    (p, app)
}

/// 188 C1, C2: a changed part in a dependency outside the `--library` folder is a miss with
/// the new values; unchanged, a hit.
#[test]
fn changed_part_of_a_library_dependency_is_a_miss() {
    let (p, app) = dependency_project();
    let first = p.run(&["--cache", "--library", &app]);
    assert_eq!(first.err, "cache: stored\n");
    let second = p.run(&["--cache", "--library", &app]);
    assert!(hit(&second.err), "{}", second.err);
    assert_eq!(second.out, first.out);
    p.edit(
        "lib/base/parts/generic_cache_load.toml",
        "100 kOhm",
        "2 kOhm",
    );
    let r = p.run(&["--cache", "--library", &app]);
    let file = p
        .path("lib/base/parts/generic_cache_load.toml")
        .replace('\\', "/");
    let line = r.err.lines().next().unwrap_or_default();
    let sum = line
        .strip_prefix(&format!("cache: miss, changed: {file} "))
        .unwrap_or_else(|| panic!("{}", r.err));
    assert!(
        sum.len() == 16 && sum.bytes().all(|b| b.is_ascii_hexdigit()),
        "{line}"
    );
    assert_eq!(r.err.lines().nth(1), Some("cache: stored"));
    assert_ne!(r.out, first.out);
    assert_eq!(r.out, p.run(&["--library", &app]).out);
}

/// 188: a missing dependency gives the error of the library loader, as without `--cache`; no
/// entry is stored.
#[test]
fn missing_library_dependency_is_the_loader_error() {
    let (p, app) = dependency_project();
    fs::remove_dir_all(p.dir.join("lib/base")).expect("remove");
    let net = p.path("rc.cir");
    let plain = cli(&["run", "--library", &app, &net]);
    let cached = cli(&["run", "--cache", "--library", &app, &net]);
    assert_eq!(plain.code, 1);
    let lib = p.path("lib").replace('\\', "/");
    assert_eq!(
        plain.err,
        format!(
            "{lib}/app/library.toml:12:8: error[E0121]: dependency `cache-base`: no library \
             manifest at `{lib}/base`\n"
        )
    );
    assert_eq!((cached.code, cached.err), (plain.code, plain.err));
    assert_eq!(p.entries(), 0);
}

/// 188 C3: links to the parent folder inside a library neither crash nor hang (two links: the
/// old walk followed 2^40 paths); the key is built.
#[cfg(unix)]
#[test]
fn link_loop_in_a_library_folder_builds_the_key() {
    let (p, app) = dependency_project();
    for name in ["up", "up2"] {
        std::os::unix::fs::symlink("..", p.dir.join("lib/app").join(name)).expect("link");
    }
    let net = p.path("rc.cir");
    let (send, receive) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let runs: Vec<(i32, String)> = (0..2)
            .map(|_| {
                let r = cli(&["run", "--cache", "--library", &app, &net]);
                (r.code, r.err)
            })
            .collect();
        let _ = send.send(runs);
    });
    let runs = receive
        .recv_timeout(std::time::Duration::from_secs(60))
        .expect("runs end within 60 s");
    assert_eq!(runs[0], (0, "cache: stored\n".to_owned()));
    assert_eq!(runs[1].0, 0);
    assert!(hit(&runs[1].1), "{}", runs[1].1);
}

/// The first file in the cache folder of `p`: key and result text as in a result file written
/// before LoHuWiKa#270, with all folders.
fn file_of_the_old_form(p: &Project) -> String {
    let entry = fs::read_dir(p.cache()).expect("cache").next();
    let path = entry.expect("entry").expect("entry").path();
    path.to_string_lossy().into_owned()
}

/// 270 C1: a binary result file holds file names, but no folder of the netlist, of the library
/// or of its dependency. The cache entry of the same run keeps them.
#[test]
fn binary_file_holds_no_folder() {
    let (p, app) = dependency_project();
    let bin = p.path("old.bin");
    let r = p.run(&["--cache", "--library", &app, "--format", "bin", "-o", &bin]);
    assert_eq!(r.err, "cache: stored\n");
    let text = |file: &str| {
        String::from_utf8_lossy(&fs::read(file).expect("file"))
            .replace("\\\\", "/")
            .replace('\\', "/")
    };
    let (shared, stored) = (text(&bin), text(&file_of_the_old_form(&p)));
    let folder = p.dir.file_name().expect("name").to_string_lossy();
    for part in [&*folder, "lib/app", "lib/base", "/parts", "/library.toml"] {
        assert!(!shared.contains(part), "{part}");
        assert!(stored.contains(part), "{part}");
    }
    for name in [
        "\"netlist\":\"rc.cir\"",
        "\nlibrary.toml ",
        "\ngeneric_cache_marker.toml ",
        "\ngeneric_cache_load.toml ",
    ] {
        assert!(shared.contains(name), "{name}");
    }
}

/// 270 C2: `--reuse` takes the new form and the old one, with the output of a new run.
#[test]
fn reuse_takes_both_forms_of_the_file() {
    let (p, app) = dependency_project();
    let bin = p.path("new.bin");
    let library = ["--library", app.as_str()];
    p.run(&[&library[..], &["--cache", "--format", "bin", "-o", &bin]].concat());
    let fresh = p.run(&library);
    for file in [bin, file_of_the_old_form(&p)] {
        let r = p.run(&[&library[..], &["--reuse", &file]].concat());
        assert_eq!((r.out, r.err), (fresh.out.clone(), fresh.err.clone()));
    }
}

/// 270: another library folder with the same files is refused, a moved netlist is not, both as
/// before. The message names the whole path, for both forms of the file.
#[test]
fn reuse_from_another_folder_decides_as_before() {
    let (p, app) = dependency_project();
    let bin = p.path("new.bin");
    p.run(&["--cache", "--library", &app, "--format", "bin", "-o", &bin]);
    fs::create_dir_all(p.dir.join("moved")).expect("folder");
    for f in ["rc.cir", "part.inc"] {
        fs::copy(p.dir.join(f), p.dir.join("moved").join(f)).expect("copy");
    }
    fs::rename(p.dir.join("lib"), p.dir.join("lib2")).expect("rename");
    let app2 = p.path("lib2/app");
    let first = Path::new(&app2).join("library.toml");
    let changed = format!(
        "lohuwika: error E1460: stored result does not fit: changed: {} ",
        first.display()
    );
    let old = file_of_the_old_form(&p);
    let mut lines = Vec::new();
    for file in [&bin, &old] {
        let net = p.path("rc.cir");
        let r = cli(&["run", "--library", &app2, "--reuse", file, &net]);
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        let sum = r.err.strip_prefix(&changed).expect("message");
        assert_eq!(sum.trim_end().len(), 16, "{}", r.err);
        lines.push(r.err);
    }
    assert_eq!(lines[0], lines[1]);
    fs::rename(p.dir.join("lib2"), p.dir.join("lib")).expect("rename");
    for file in [&bin, &old] {
        let net = p.path("moved/rc.cir");
        let r = cli(&["run", "--library", &app, "--reuse", file, &net]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
    }
}
