// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#315: two libraries have the same part text but other data files.

use crate::support;

use std::path::{Path, PathBuf};

use support::{cli, unique_temp_dir, Table};

const PART: &str =
    include_str!("../../lohuwika-libcheck/tests/fixtures/library_data/table_load.toml");

/// Libraries `a` and `b`, a netlist and a project; removed on drop.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    std::fs::write(path, text).expect("file");
}

impl Dir {
    /// `b` depends on `a`; the last current of the tables in A.
    fn new(currents: [u32; 2]) -> Self {
        let dir = Self(unique_temp_dir("lohuwika-library-data"));
        let needs =
            "\n[[dependencies]]\nname = \"lib-a\"\npath = \"../a\"\nversion = \">=0.1.0\"\n";
        for ((name, last), more) in ["a", "b"].iter().zip(currents).zip(["", needs]) {
            let lib = dir.0.join(name);
            let manifest = format!(
                "format_version = \"0.2\"\n\n[library]\nname = \"lib-{name}\"\nversion = \"0.1.0\"\n\
                 description = \"Test\"\nlicense = \"CC-BY-4.0\"\nparts = [\"parts/*.toml\"]\n{more}"
            );
            put(&lib.join("library.toml"), &manifest);
            put(&lib.join("parts/load.toml"), PART);
            let iv = format!("# Source: test\nvoltage,current\nV,A\n0,0\n10,{last}\n");
            put(&lib.join("parts/data/iv.csv"), &iv);
        }
        put(
            &dir.0.join("n.cir"),
            "t\nV1 in 0 10\nXU1 in 0 generic_table_load\n.tran 1u 10u\n.end\n",
        );
        put(
            &dir.0.join("n.lohuwika.toml"),
            "netlist = \"n.cir\"\n[[tests]]\nname = \"input\"\n\
             run = { analysis = \"tran\", stop = \"10 us\" }\n\
             expect = [{ probe = \"v(in)\", at = \"1 us\", min = \"9 V\" }]\n",
        );
        dir
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_string_lossy().into_owned()
    }

    /// Exit code, output and messages with `/` and without the folder.
    fn call(&self, args: &[&str]) -> (i32, String, String) {
        let r = cli(args);
        let folder = self.0.to_string_lossy().replace('\\', "/") + "/";
        let err = r.err.replace('\\', "/").replace(&folder, "");
        (r.code, r.out, err)
    }
}

fn conflict(first: &str, later: &str) -> String {
    format!(
        "{later}/parts/load.toml:5:6: error[E0123]: part `generic_table_load` is defined by library \
         `lib-{first}` (version 0.1.0, {first}/parts/load.toml) and by library `lib-{later}` \
         (version 0.1.0); their data files `data/iv.csv` differ\n"
    )
}

#[test]
fn c1_run_and_test_refuse_other_data() {
    let dir = Dir::new([1, 5]);
    let (a, b) = (dir.path("a"), dir.path("b"));
    let (netlist, project) = (dir.path("n.cir"), dir.path("n.lohuwika.toml"));
    let csv = dir.path("n.csv");
    // `b` needs `a`, so `a` is always the first of the two.
    for (one, two) in [(&a, &b), (&b, &a)] {
        let args = [
            "run",
            &netlist,
            "--library",
            one,
            "--library",
            two,
            "-o",
            &csv,
        ];
        let (code, out, err) = dir.call(&args);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert_eq!(err, conflict("a", "b"));
        assert!(!Path::new(&csv).exists());
        let args = ["test", &project, "--library", one, "--library", two];
        let (code, out, err) = dir.call(&args);
        assert_eq!(code, 1, "{out}{err}");
        assert!(!out.contains("PASS"), "{out}");
        assert!(err.contains(&conflict("a", "b")), "{err}");
    }
}

/// Without a dependency the order of `--library` decided about the result.
#[test]
fn c1_run_in_both_orders() {
    let dir = Dir::new([1, 5]);
    let manifest = std::fs::read_to_string(dir.0.join("b/library.toml")).expect("manifest");
    let alone = manifest.split("\n[[dependencies]]").next().expect("text");
    put(&dir.0.join("b/library.toml"), alone);
    let netlist = dir.path("n.cir");
    for (one, two) in [("a", "b"), ("b", "a")] {
        let (first, later) = (dir.path(one), dir.path(two));
        let args = ["run", &netlist, "--library", &first, "--library", &later];
        let (code, out, err) = dir.call(&args);
        assert_eq!((code, out.as_str()), (1, ""), "{err}");
        assert_eq!(err, conflict(one, two));
    }
}

#[test]
fn c1_library_test_refuses_other_data() {
    let dir = Dir::new([1, 5]);
    let (code, out, err) = dir.call(&["library-test", &dir.path("b")]);
    assert_eq!(code, 1, "{out}{err}");
    assert!(!out.contains("PASS"), "{out}");
    assert!(err.contains(&conflict("a", "b")), "{err}");
}

#[test]
fn c2_same_data_runs_as_before() {
    let dir = Dir::new([5, 5]);
    let (a, b) = (dir.path("a"), dir.path("b"));
    let netlist = dir.path("n.cir");
    let args = ["run", &netlist, "--library", &a, "--library", &b];
    let (code, out, err) = dir.call(&args);
    assert_eq!((code, err.as_str()), (0, ""));
    let last = Table::parse(&out).col("i(v1)").last().copied();
    assert!(last.is_some_and(|i| (i + 5.0).abs() < 1e-6), "{last:?}");
    let (code, out, err) = dir.call(&["library-test", &b]);
    assert_eq!(code, 0, "{out}{err}");
    assert!(out.contains("PASS generic_table_load current"), "{out}");
}
