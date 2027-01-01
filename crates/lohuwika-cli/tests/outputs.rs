// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#271: no output replaces an input or another output of the same call.

use crate::support;

use std::fs;
use std::path::PathBuf;

use support::{cli, unique_temp_dir};

const NET: &str = "* rc\nV1 in 0 PULSE(0 1 1u 1n 1n 5u 10u)\nR1 in out 1k\nC1 out 0 1n\n\
                   .include sub/part.inc\n.meas tran top max v(out)\n.check top max=2\n\
                   .fft v(out) n=64\n.fft v(in) n=64\n.tran 100n 20u\n.end\n";

/// Folder with a netlist and an included file; removed at the end.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let dir = unique_temp_dir("lohuwika-outputs");
        fs::create_dir_all(dir.join("sub")).expect("folder");
        let f = Self(dir);
        f.write("x.cir", NET);
        f.write("sub/part.inc", "R2 out 0 100k\n");
        f
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.0.join(name), text).expect("write");
    }

    fn path(&self, name: &str) -> String {
        format!("{}/{name}", self.0.display())
    }

    /// Names and contents of all files.
    fn state(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let mut files = Vec::new();
        for dir in [self.0.clone(), self.0.join("sub")] {
            for e in fs::read_dir(dir).expect("folder") {
                let p = e.expect("entry").path();
                if p.is_file() {
                    files.push((p.clone(), fs::read(&p).expect("read")));
                }
            }
        }
        files.sort();
        files
    }

    /// `args` is refused with exactly this text, and no file changes or is made.
    fn refused(&self, args: &[&str], text: &str) {
        let before = self.state();
        let r = cli(args);
        let want = format!("lohuwika: error: {text}\nRun 'lohuwika --help' for usage.\n");
        assert_eq!((r.code, r.out.as_str(), r.err), (2, "", want), "{args:?}");
        assert!(self.state() == before, "{args:?}: files changed");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// C1, C2: every output option of `run` with the netlist, also with another way to write it.
#[test]
fn an_output_that_is_the_netlist_is_refused() {
    let f = Folder::new();
    let net = f.path("x.cir");
    for same in [net.clone(), f.path("./x.cir"), f.path("sub/../x.cir")] {
        let is = |option: &str| format!("{option}: '{same}' is the netlist");
        f.refused(&["run", &net, "-o", &same], &is("-o"));
        f.refused(&["run", &net, "--output", &same], &is("-o"));
        f.refused(&["run", &net, "--format", "bin", "-o", &same], &is("-o"));
        f.refused(&["run", &net, "--op-out", &same], &is("--op-out"));
        f.refused(&["run", &net, "--fft-out", &same], &is("--fft-out"));
        for format in ["json", "junit", "html"] {
            f.refused(&["run", &net, "--report", format, &same], &is("--report"));
        }
        let live = format!("file:{same}");
        f.refused(&["run", &net, "--mc", "2", "--live", &live], &is("--live"));
        let args = ["run", &net, "--cosim", "no.toml", "--events", &same];
        f.refused(&args, &is("--events"));
        f.refused(&["robust", &net, "--json", &same], &is("--json"));
    }
}

/// Links are the same file, also one that leads to a file that is not there yet.
#[cfg(unix)]
#[test]
fn links_to_the_same_file_are_refused() {
    let f = Folder::new();
    let net = f.path("x.cir");
    std::os::unix::fs::symlink("x.cir", f.path("soft.csv")).expect("link");
    std::os::unix::fs::symlink("sub", f.path("folder")).expect("link");
    fs::hard_link(&net, f.path("hard.csv")).expect("link");
    for name in ["soft.csv", "hard.csv"] {
        let link = f.path(name);
        f.refused(
            &["run", &net, "-o", &link],
            &format!("-o: '{link}' is the netlist"),
        );
    }
    std::os::unix::fs::symlink("sub/new.csv", f.path("later.csv")).expect("link");
    let (later, new) = (f.path("later.csv"), f.path("folder/new.csv"));
    f.refused(
        &["run", &net, "-o", &new, "--op-out", &later],
        &format!("--op-out and -o write the same file '{new}'"),
    );
}

/// Included files, project file, `--reuse` file and files of a part library.
#[test]
fn an_output_that_is_another_input_is_refused() {
    let f = Folder::new();
    let net = f.path("x.cir");
    let inc = f.path("sub/part.inc");
    let text = format!("-o: '{inc}' is a file the netlist includes");
    f.refused(&["run", &net, "-o", &inc], &text);
    f.refused(&["run", &net, "--mc", "2", "-o", &inc], &text);
    f.write("x.lohuwika.toml", "[simulation]\ncache = false\n");
    let project = f.path("x.lohuwika.toml");
    f.refused(
        &["run", &net, "-o", &project],
        &format!("-o: '{project}' is the project file"),
    );
    f.write("old.bin", "old");
    let old = f.path("old.bin");
    f.refused(
        &["run", &net, "--reuse", &old, "-o", &old],
        &format!("-o: '{old}' is the file of --reuse"),
    );
    f.write(
        "sub/library.toml",
        "format_version = \"0.1\"\n[library]\nname = \"a\"\nversion = \"1.0.0\"\n\
         description = \"d\"\nlicense = \"CC0-1.0\"\nparts = []\n",
    );
    let (library, manifest) = (f.path("sub"), f.path("sub/library.toml"));
    f.refused(
        &["run", &net, "--library", &library, "-o", &manifest],
        &format!("-o: '{manifest}' is a file of a part library"),
    );
}

/// C1: two outputs in one file, there or not yet there.
#[test]
fn two_outputs_in_one_file_are_refused() {
    let f = Folder::new();
    let net = f.path("x.cir");
    f.write("old.csv", "old");
    for name in ["old.csv", "new.csv"] {
        let (a, b) = (f.path(name), f.path(&format!("sub/../{name}")));
        let both = |x: &str| format!("{x} and -o write the same file '{a}'");
        let live = format!("file:{b}");
        let args = ["run", &net, "--mc", "2", "--live", &live, "-o", &a];
        f.refused(&args, &both("--live"));
        f.refused(&["run", &net, "-o", &a, "--op-out", &b], &both("--op-out"));
        f.refused(
            &["run", &net, "-o", &a, "--fft-out", &b],
            &both("--fft-out"),
        );
        let args = ["run", &net, "-o", &a, "--report", "json", &b];
        f.refused(&args, &both("--report"));
    }
    // The second spectrum has its own file.
    let (spectrum, second) = (f.path("s.csv"), f.path("s-2.csv"));
    f.refused(
        &["run", &net, "--fft-out", &spectrum, "-o", &second],
        &format!("--fft-out and -o write the same file '{second}'"),
    );
    // So has every run with `-o <dir>/`.
    let (dir, run) = (f.path("sub/"), f.path("sub/2.csv"));
    let live = format!("file:{run}");
    f.refused(
        &["run", &net, "--mc", "2", "--live", &live, "-o", &dir],
        &format!("--live and -o write the same file '{run}'"),
    );
}

/// LoHuWiKa#283: a run of `-o <dir>/` does not replace an included file, one of a part library or
/// the file a link leads to.
#[test]
fn a_run_of_a_folder_that_is_an_input_is_refused() {
    let f = Folder::new();
    let (many, stepped) = (f.path("many.cir"), f.path("stepped.cir"));
    let net = "t\nV1 in 0 1\nR1 in out 1k\n.include sub/2.csv\n.tran 1u 10u\n";
    f.write("many.cir", &format!("{net}.end\n"));
    f.write(
        "stepped.cir",
        &format!("{net}.param x=1\n.step param x list 1 2\n.end\n"),
    );
    f.write("sub/2.csv", "R7 out 0 1k\n");
    let (dir, run) = (f.path("sub/"), f.path("sub/2.csv"));
    let text = format!("-o: '{run}' is a file the netlist includes");
    f.refused(&["run", &many, "--mc", "2", "-o", &dir], &text);
    f.refused(&["run", &many, "--wc", "-o", &dir], &text);
    f.refused(&["run", &stepped, "-o", &dir], &text);
    #[cfg(unix)]
    {
        fs::create_dir(f.0.join("runs")).expect("folder");
        std::os::unix::fs::symlink("../sub/2.csv", f.path("runs/1.csv")).expect("link");
        f.refused(
            &["run", &many, "--mc", "2", "-o", &f.path("runs/")],
            &format!(
                "-o: '{}' is a file the netlist includes",
                f.path("runs/1.csv")
            ),
        );
    }
    // Another ending: no run writes the file.
    let bin = ["run", &many, "--mc", "2", "--format", "bin", "-o", &dir];
    let r = cli(&bin);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(fs::read_to_string(&run).expect("part"), "R7 out 0 1k\n");
}

/// LoHuWiKa#283: the same for a CSV of a part library.
#[test]
fn a_run_of_a_folder_that_is_library_data_is_refused() {
    let f = Folder::new();
    let library = f.path("lib");
    fs::create_dir_all(f.0.join("lib/parts/data")).expect("folder");
    let from = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/loads/lib");
    let read = |name: &str| fs::read_to_string(format!("{from}/{name}")).expect("library");
    let csv = read("parts/data/generic_test_load.csv");
    f.write("lib/parts/data/2.csv", &csv);
    f.write("lib/library.toml", &read("library.toml"));
    f.write(
        "lib/parts/generic_test_load.toml",
        &read("parts/generic_test_load.toml").replace("data/generic_test_load.csv", "data/2.csv"),
    );
    let (net, dir) = (f.path("x.cir"), f.path("lib/parts/data/"));
    let run = f.path("lib/parts/data/2.csv");
    f.refused(
        &["run", &net, "--library", &library, "--mc", "2", "-o", &dir],
        &format!("-o: '{run}' is a file of a part library"),
    );
    assert_eq!(fs::read_to_string(&run).expect("data"), csv);
}

/// LoHuWiKa#286: measurement files of `.stim` lines, also in an included file with a path relative to
/// it, and the profiles of a library.
#[test]
fn a_file_of_a_stimulus_is_refused() {
    let f = Folder::new();
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/stimulus");
    let measured = "time[s],x[V]\n0,1\n1e-6,5\n";
    let part = "X1 a 0 generic_test_drive\nR1 a 0 1k\n.tran 100n 1u\n";
    let stim = |file: &str| format!("t\n{part}.param k=2\n.STIM X1 x pwl file={file}\n.end\n");
    let (net, csv) = (f.path("x.cir"), f.path("M.csv"));
    let text = |option: &str, file: &str| format!("{option}: '{file}' is a file of a '.stim' line");
    f.write("M.csv", measured);
    f.write("x.cir", &stim("M.csv col=x"));
    let run = ["run", &net, "--library", library];
    let with = |more: &[&str]| {
        [&run[..], more]
            .concat()
            .iter()
            .map(|a| (*a).to_owned())
            .collect()
    };
    let refused = |more: &[&str], text: &str| {
        let args: Vec<String> = with(more);
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        f.refused(&args, text);
    };
    refused(&["-o", &csv], &text("-o", &csv));
    refused(&["--report", "json", &csv], &text("--report", &csv));
    let live = format!("file:{csv}");
    refused(&["--mc", "2", "--live", &live], &text("--live", &csv));
    // Another output leaves the measurement alone.
    let (other, before) = (f.path("out.csv"), f.state());
    let r = cli(&[&run[..], &["-o", &other]].concat());
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    fs::remove_file(&other).expect("output");
    assert!(f.state() == before);

    // Blanks in the name; a value in the name; a file of a run.
    f.write("a b.csv", measured);
    f.write("x.cir", &stim("\"a b.csv\""));
    refused(&["-o", &f.path("a b.csv")], &text("-o", &f.path("a b.csv")));
    f.write("2.csv", measured);
    f.write("x.cir", &stim("{k}.csv"));
    refused(&["-o", &f.path("2.csv")], &text("-o", &f.path("2.csv")));
    let dir = f.path("");
    refused(&["--mc", "2", "-o", &dir], &text("-o", &f.path("2.csv")));

    f.write("sub/s.csv", measured);
    f.write("sub/part.inc", ".stim X1 x pwl file=s.csv\n");
    f.write("x.cir", &format!("t\n{part}.include sub/part.inc\n.end\n"));
    let inner = f.path("sub/s.csv");
    refused(&["-o", &inner], &text("-o", &inner));
}

/// LoHuWiKa#286: a profile of a part library.
#[test]
fn a_profile_of_a_library_is_refused() {
    let f = Folder::new();
    fs::create_dir_all(f.0.join("lib/profiles")).expect("folder");
    f.write(
        "lib/library.toml",
        "format_version = \"0.1\"\n[library]\nname = \"a\"\nversion = \"1.0.0\"\n\
         description = \"d\"\nlicense = \"CC0-1.0\"\nparts = []\n",
    );
    f.write("lib/profiles/day.csv", "time[s],x[V]\n0,1\n");
    let (net, library) = (f.path("x.cir"), f.path("lib"));
    let day = f.path("lib/profiles/day.csv");
    f.refused(
        &["run", &net, "--library", &library, "-o", &day],
        &format!("-o: '{day}' is a file of a part library"),
    );
    let text = fs::read_to_string(&day).expect("profile");
    assert_eq!(text, "time[s],x[V]\n0,1\n");
}

/// LoHuWiKa#283: `.fft` lines of included files count, those in comments of them do not.
#[test]
fn spectra_of_included_files_are_counted() {
    let f = Folder::new();
    let net = f.path("a.cir");
    f.write(
        "a.cir",
        "t\nV1 in 0 SIN(0 1 1k)\nR1 in out 1k\nC1 out 0 100n\n.tran 10u 10m\n.include sub/a.inc\n.end\n",
    );
    f.write(
        "sub/a.inc",
        "* .fft v(x)\n.FFT v(out) n=64\n.include b.inc\n",
    );
    f.write("sub/b.inc", ".fft v(in) n=64\n");
    let [first, second, third] = ["s.csv", "s-2.csv", "s-3.csv"].map(|n| f.path(n));
    f.refused(
        &["run", &net, "-o", &second, "--fft-out", &first],
        &format!("--fft-out and -o write the same file '{second}'"),
    );
    let r = cli(&["run", &net, "-o", &third, "--fft-out", &first]);
    assert_eq!(r.code, 0, "{}", r.err);
    for (file, start) in [
        (&first, "freq_hz,"),
        (&second, "freq_hz,"),
        (&third, "time,"),
    ] {
        let text = fs::read_to_string(file).expect("file");
        assert!(text.starts_with(start), "{file}: {text}");
    }
}

/// LoHuWiKa#283: files of an earlier run are written again.
#[test]
fn runs_of_a_folder_are_written_again() {
    let f = Folder::new();
    let (net, dir) = (f.path("x.cir"), f.path("runs/"));
    let args = ["run", &net, "--mc", "2", "--seed", "1", "-o", &dir];
    assert_eq!(cli(&args).code, 0);
    let first = fs::read_to_string(f.path("runs/2.csv")).expect("run");
    f.write("runs/2.csv", "old");
    let r = cli(&args);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        fs::read_to_string(f.path("runs/2.csv")).expect("run"),
        first
    );
    // Two old runs in one file (hard links) are no clash of two options.
    fs::remove_file(f.path("runs/2.csv")).expect("run");
    fs::hard_link(f.path("runs/1.csv"), f.path("runs/2.csv")).expect("link");
    let r = cli(&args);
    assert_eq!(r.code, 0, "{}", r.err);
}

/// LoHuWiKa#283: a config with the default name from before the rename is an input when it is
/// read, that is without a config with the new name.
#[test]
fn a_config_with_the_old_name_is_refused() {
    let f = Folder::new();
    f.write("b.kicad_pcb", "(kicad_pcb)");
    f.write("mspice-layout.toml", ""); // alter-name-fallback
    f.write("mspice-mech.toml", ""); // alter-name-fallback
    let board = f.path("b.kicad_pcb");
    let [layout, mech] = ["mspice-layout.toml", "mspice-mech.toml"].map(|n| f.path(n)); // alter-name-fallback
    let cases = [
        (
            vec!["layout", "dc", &board, "--loss-out", &layout],
            "--loss-out",
            &layout,
        ),
        (vec!["route", &board, "--json", &layout], "--json", &layout),
        (
            vec!["mech", "modal", &board, "--json", &mech],
            "--json",
            &mech,
        ),
    ];
    for (args, option, file) in &cases {
        f.refused(args, &format!("{option}: '{file}' is the config file"));
    }
    // With the new name there, the old one is not read. The broken board ends the call later.
    f.write("lohuwika-layout.toml", "");
    f.write("lohuwika-mech.toml", "");
    for (args, _, file) in &cases {
        let r = cli(args);
        assert!(!r.err.contains("is the config file"), "{file}: {}", r.err);
    }
}

/// LoHuWiKa#283: `test -o`, `robust --json` and `report --pdf` with included files and with the
/// waveforms and netlists of results.
#[test]
fn test_robust_and_report_refuse_what_they_read() {
    let f = Folder::new();
    f.write(
        "x.lohuwika.toml",
        "netlist = \"x.cir\"\n\n[[tests]]\nname = \"t\"\n\
         run = { analysis = \"tran\", stop = \"20 us\" }\n\
         expect = [{ probe = \"v(out)\", at = \"10 us\", max = \"2 V\" }]\n",
    );
    f.write("y.cir", &NET.replace("sub/part.inc", "sub/other.inc"));
    f.write("sub/other.inc", "R2 out 0 100k\n");
    let (project, net, other) = (f.path("x.lohuwika.toml"), f.path("x.cir"), f.path("y.cir"));
    let (json, csv) = (f.path("y.json"), f.path("y.csv"));
    let r = cli(&["run", &other, "-o", &csv, "--report", "json", &json]);
    assert_eq!(r.code, 0, "{}", r.err);
    let inc = f.path("sub/part.inc");
    let included = |option: &str| format!("{option}: '{inc}' is a file the netlist includes");
    f.refused(
        &["test", &project, "--test", "t", "-o", &inc],
        &included("-o"),
    );
    f.refused(&["robust", &net, "--json", &inc], &included("--json"));
    f.refused(&["report", &project, "--pdf", &inc], &included("--pdf"));
    f.refused(
        &["report", &project, "--pdf", &project],
        &format!("--pdf: '{project}' is the project file"),
    );
    for input in [&json, &csv, &other] {
        f.refused(
            &["report", &project, "--pdf", input],
            &format!("--pdf: '{input}' is an input of the report"),
        );
    }
    let of_result = f.path("sub/other.inc");
    f.refused(
        &["report", &project, "--pdf", &of_result],
        &format!("--pdf: '{of_result}' is a file the netlist includes"),
    );
    // An old report, whatever its name, is written again.
    for name in ["r.pdf", "report"] {
        let pdf = f.path(name);
        f.write(name, "old");
        let r = cli(&["report", &project, "--pdf", &pdf]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert!(fs::read(&pdf).expect("report").starts_with(b"%PDF"));
    }
}

/// C3: different files are written as before, also over old results.
#[test]
fn different_files_are_written() {
    let f = Folder::new();
    let net = f.path("x.cir");
    let plain = cli(&["run", &net]);
    assert_eq!(plain.code, 0, "{}", plain.err);
    let [o, op, fft, json] = ["o.csv", "op.csv", "fft.csv", "r.json"].map(|n| f.path(n));
    for _ in 0..2 {
        let r = cli(&[
            "run",
            &net,
            "-o",
            &o,
            "--op-out",
            &op,
            "--fft-out",
            &fft,
            "--report",
            "json",
            &json,
        ]);
        assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
        assert_eq!(fs::read_to_string(&o).expect("csv"), plain.out);
        for file in [&op, &fft, &f.path("fft-2.csv"), &json] {
            assert!(fs::metadata(file).expect("file").len() > 0, "{file}");
        }
    }
    assert_eq!(fs::read_to_string(&net).expect("netlist"), NET);
    // Many runs too.
    let live = format!("file:{}", f.path("live.jsonl"));
    let r = cli(&["run", &net, "--mc", "2", "--live", &live, "-o", &o]);
    assert_eq!(r.code, 0, "{}", r.err);
}

/// `/dev/shm` holds normal files.
#[cfg(target_os = "linux")]
#[test]
fn files_in_shared_memory_are_checked() {
    let name = format!("/dev/shm/lohuwika-outputs-{}.cir", std::process::id());
    if fs::write(&name, NET).is_err() {
        println!("skipped: no /dev/shm");
        return;
    }
    let r = cli(&["run", &name, "-o", &name]);
    let after = fs::read_to_string(&name).expect("netlist");
    let _ = fs::remove_file(&name);
    let want =
        format!("lohuwika: error: -o: '{name}' is the netlist\nRun 'lohuwika --help' for usage.\n");
    assert_eq!((r.code, r.err, after.as_str()), (2, want, NET));
}

/// Devices are no files: several outputs may go there.
#[cfg(unix)]
#[test]
fn devices_are_allowed() {
    let f = Folder::new();
    let net = f.path("x.cir");
    let null = "/dev/null";
    let r = cli(&[
        "run", &net, "-o", null, "--op-out", null, "--report", "json", null,
    ]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
}

/// The other commands with files.
#[test]
fn other_commands_refuse_their_inputs() {
    let f = Folder::new();
    f.write("r.csv", "time,v(meas)\n0,0\n1e-5,1\n");
    let (csv, same) = (f.path("r.csv"), f.path("sub/../r.csv"));
    for option in ["--json", "--png"] {
        f.refused(
            &["emi", &csv, "--probe", "meas", option, &same],
            &format!("{option}: '{same}' is the result file"),
        );
    }
    f.refused(
        &["convert", &csv, "-o", &same],
        "the CSV file must not be the table file",
    );
    f.write("t.jsonl", "");
    let trace = f.path("t.jsonl");
    f.refused(
        &["trace", "stats", &trace, "--html", &trace],
        &format!("--html: '{trace}' is a trace file"),
    );
    f.write("b.kicad_pcb", "(kicad_pcb)");
    let board = f.path("b.kicad_pcb");
    for (args, option) in [
        (&["layout", "dc", &board, "--png", &board][..], "--png"),
        (
            &["layout", "dc", &board, "--loss-out", &board],
            "--loss-out",
        ),
        (&["layout", "field", &board, "--view", &board], "--view"),
        (&["mech", "modal", &board, "--json", &board], "--json"),
        (&["route", &board, "--json", &board], "--json"),
    ] {
        f.refused(args, &format!("{option}: '{board}' is the board"));
    }
    f.write(
        "x.lohuwika.toml",
        "netlist = \"x.cir\"\n\n[[tests]]\nname = \"t\"\n\
         run = { analysis = \"tran\", stop = \"20 us\" }\n\
         expect = [{ probe = \"v(out)\", at = \"10 us\", max = \"2 V\" }]\n",
    );
    let (project, net) = (f.path("x.lohuwika.toml"), f.path("x.cir"));
    f.refused(
        &["test", &project, "--test", "t", "-o", &net],
        &format!("-o: '{net}' is the netlist"),
    );
    f.refused(
        &["report", &project, "--pdf", &net],
        &format!("--pdf: '{net}' is the netlist"),
    );
}

/// `import asc -o` with a link to the schematic.
#[cfg(unix)]
#[test]
fn import_does_not_replace_the_schematic() {
    let f = Folder::new();
    f.write("a.asc", "Version 4\nSHEET 1 880 680\n");
    let (asc, link) = (f.path("a.asc"), f.path("a.cir"));
    std::os::unix::fs::symlink("a.asc", &link).expect("link");
    f.refused(
        &["import", "asc", &asc, "-o", &link],
        &format!("-o: '{link}' is the schematic"),
    );
}

/// LoHuWiKa#037: every file of `layout thermal`, also each image in its folder.
#[test]
fn layout_thermal_protects_its_files() {
    let f = Folder::new();
    f.write("b.kicad_pcb", "(kicad_pcb)");
    f.write("sub/thermal_0002.png", "(kicad_pcb)");
    let (board, image) = (f.path("b.kicad_pcb"), f.path("sub/thermal_0002.png"));
    let folder = f.path("sub");
    // The names of the images are joined with the separator of the platform.
    let refused = |args: &[&str], text: &str| {
        let before = f.state();
        let r = cli(args);
        let want = format!("lohuwika: error: {text}\n").replace('\\', "/");
        assert_eq!((r.code, r.out.as_str()), (2, ""), "{args:?}");
        assert!(r.err.replace('\\', "/").starts_with(&want), "{}", r.err);
        assert!(f.state() == before, "{args:?}: files changed");
    };
    for option in ["--csv", "--view"] {
        let args = ["layout", "thermal", &board, "--t-end", "2", option, &board];
        refused(&args, &format!("{option}: '{board}' is the board"));
    }
    let images = ["--png-every", "1", "--png-dir", &folder];
    let call = |board: &str, more: &[&str], text: &str| {
        let args = [&["layout", "thermal", board][..], &images, more].concat();
        refused(&args, text);
    };
    let text = format!("--csv and --png-dir write the same file '{image}'");
    call(&board, &["--t-end", "2", "--csv", &image], &text);
    // The board has the name of the last image; with fewer images it is safe.
    let text = format!("--png-dir: '{image}' is the board");
    call(&image, &["--t-end", "2"], &text);
    let args = ["layout", "thermal", &image, "--t-end", "1.5"];
    let r = cli(&[&args[..], &images].concat());
    assert!(!r.err.contains("is the board"), "{}", r.err);
}
