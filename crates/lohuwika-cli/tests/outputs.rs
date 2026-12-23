// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#271: no output replaces an input or another output of the same call.

mod support;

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
