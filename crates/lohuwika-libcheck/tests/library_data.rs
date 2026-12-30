// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#315: data files of parts in several libraries. Written at run time instead of fixtures
//! below `library/tests`: the C++ program of `differential.rs` compares the part text only.

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Output;

use common::{describe, scratch_dir};

const PART: &str = include_str!("fixtures/library_data/table_load.toml");

fn iv(last: u32) -> String {
    format!("# Source: made for this test\nvoltage,current\nV,A\n0,0\n10,{last}\n")
}

fn put(path: &Path, bytes: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().expect("a parent")).expect("folder");
    std::fs::write(path, bytes).expect("file written");
}

/// The library `name` in `dir` with the part `id`; `more` goes behind the manifest.
fn library(dir: &Path, name: &str, id: &str, data: impl AsRef<[u8]>, more: &str) {
    let manifest = format!(
        "format_version = \"0.2\"\n\n[library]\nname = \"{name}\"\nversion = \"0.1.0\"\n\
         description = \"Test\"\nlicense = \"CC-BY-4.0\"\nparts = [\"parts/*.toml\"]\n{more}"
    );
    put(&dir.join("library.toml"), manifest);
    let part = PART.replace("generic_table_load", id);
    // As in a checkout with LF, also on Windows.
    put(&dir.join("parts/load.toml"), part.replace("\r\n", "\n"));
    put(&dir.join("parts/data/iv.csv"), data);
}

/// Libraries `a` (1 A) and `b` with the same part and the data `data_b`.
fn pair(name: &str, data_b: impl AsRef<[u8]>) -> PathBuf {
    let dir = scratch_dir(&format!("library_data_{name}"));
    library(&dir.join("a"), "lib-a", "generic_table_load", iv(1), "");
    library(&dir.join("b"), "lib-b", "generic_table_load", data_b, "");
    dir
}

fn tool(dir: &Path, args: &[&str]) -> Output {
    std::process::Command::new(common::tool())
        .current_dir(dir)
        .args(args)
        .output()
        .expect("the lohuwika-libcheck test binary must start")
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

/// `code file:line:column message` of every message.
fn messages(out: &Output) -> Vec<String> {
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(out)));
    let list = json["diagnostics"].as_array().expect("list").iter();
    let word = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_owned();
    list.map(|d| {
        format!(
            "{} {}:{}:{} {}",
            word(&d["code"]),
            word(&d["file"]),
            d["line"],
            d["column"],
            word(&d["message"])
        )
    })
    .collect()
}

/// Every file below `dir` with its bytes.
fn files(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut open = vec![dir.to_path_buf()];
    while let Some(d) = open.pop() {
        for entry in std::fs::read_dir(&d).expect("folder").flatten() {
            let path = entry.path();
            if path.is_dir() {
                open.push(path);
            } else {
                found.insert(path.clone(), std::fs::read(&path).expect("file"));
            }
        }
    }
    found
}

const CONFLICT: &str = "part `generic_table_load` is defined by library `lib-a` (version 0.1.0, \
    a/parts/load.toml) and by library `lib-b` (version 0.1.0); their data files `data/iv.csv` differ";

/// C1: the text of the part is the same, the table is not.
#[test]
fn c1_other_data_is_a_conflict() {
    let dir = pair("conflict", iv(5));
    let o = tool(&dir, &["merge", "--format=json", "-o", "out", "a", "b"]);
    assert_eq!(o.status.code(), Some(1), "{}", describe(&o));
    let want = format!("E0123 b/parts/load.toml:5:6 {CONFLICT}");
    assert_eq!(messages(&o), [want]);
    assert!(!dir.join("out").exists());
    let other = tool(&dir, &["merge", "--format=json", "-o", "out", "b", "a"]);
    assert_eq!(other.status.code(), Some(1), "{}", describe(&other));
    assert!(messages(&other)[0].starts_with("E0123 a/parts/load.toml:5:6 "));
}

/// C1: also for a library and its dependency in `check`; an override decides.
#[test]
fn c1_check_compares_the_data_of_a_dependency() {
    let dir = scratch_dir("library_data_dependency");
    let needs = "\n[[dependencies]]\nname = \"lib-a\"\npath = \"../a\"\nversion = \">=0.1.0\"\n";
    let wins = format!(
        "{needs}\n[[overrides]]\nid = \"generic_table_load\"\nlibrary = \"lib-a\"\nreason = \"Test\"\n"
    );
    library(&dir.join("a"), "lib-a", "generic_table_load", iv(1), "");
    library(&dir.join("b"), "lib-b", "generic_table_load", iv(5), needs);
    library(&dir.join("c"), "lib-c", "generic_table_load", iv(5), &wins);
    let o = tool(&dir, &["check", "--format=json", "b"]);
    assert_eq!(o.status.code(), Some(1), "{}", describe(&o));
    let found = messages(&o);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("E0123 b/parts/load.toml:5:6 "));
    assert!(found[0].ends_with("; their data files `data/iv.csv` differ"));
    let o = tool(&dir, &["check", "--deny-warnings", "c"]);
    assert_eq!(o.status.code(), Some(0), "{}", describe(&o));
}

#[test]
fn c1_on_conflict_decides_about_the_data() {
    let dir = pair("on_conflict", iv(5));
    for (policy, kept, last) in [("first", "lib-a", 1), ("last", "lib-b", 5)] {
        let option = format!("--on-conflict={policy}");
        let o = tool(&dir, &["merge", &option, "-o", policy, "a", "b"]);
        assert_eq!(o.status.code(), Some(0), "{}", describe(&o));
        let out = dir.join(policy);
        let data = std::fs::read(out.join(kept).join("parts/data/iv.csv")).expect("data");
        assert_eq!(data, iv(last).as_bytes());
        let report = std::fs::read_to_string(out.join("MERGE_REPORT.json")).expect("report");
        assert!(report.contains(&format!("\"reason\": \"on-conflict={policy}\"")));
    }
}

/// C2: the same data, also with other line ends.
#[test]
fn c2_same_data_is_used_once() {
    for (name, data) in [("same", iv(1)), ("line_ends", iv(1).replace('\n', "\r\n"))] {
        let dir = pair(name, data);
        let o = tool(&dir, &["merge", "--format=json", "-o", "out", "a", "b"]);
        assert_eq!(o.status.code(), Some(0), "{}", describe(&o));
        assert_eq!(
            messages(&o),
            [
                "W0124 b/parts/load.toml:5:6 part `generic_table_load` is identical in libraries \
              `lib-a` and `lib-b`; it is used once"
            ]
        );
    }
}

#[test]
fn a_missing_data_file_is_not_the_same() {
    let dir = pair("missing", iv(1));
    std::fs::remove_file(dir.join("b/parts/data/iv.csv")).expect("removed");
    let o = tool(&dir, &["merge", "--format=json", "-o", "out", "a", "b"]);
    assert_eq!(o.status.code(), Some(1), "{}", describe(&o));
    let codes: Vec<String> = messages(&o).iter().map(|m| m[..5].to_owned()).collect();
    assert_eq!(codes, ["E0123", "E0090"]);
}

/// C3: `-o` is a source library, a folder around it, or leads there on another way.
#[test]
fn c3_merge_keeps_the_files_of_the_sources() {
    let dir = scratch_dir("library_data_sources");
    library(&dir.join("a"), "lib-a", "generic_table_a", iv(1), "");
    library(&dir.join("p/lib-b"), "lib-b", "generic_table_b", iv(5), "");
    std::fs::create_dir_all(dir.join("empty")).expect("folder");
    let before = files(&dir);
    for (out, file, name) in [
        ("a", "a/library.toml", "lib-a"),
        ("empty/../a", "empty/../a/library.toml", "lib-a"),
        ("p", "p/lib-b/parts/load.toml", "lib-b"),
    ] {
        for force in [&["--force"][..], &[]] {
            let o = tool(
                &dir,
                &[&["merge", "-o", out, "a", "p/lib-b"], force].concat(),
            );
            assert_eq!(o.status.code(), Some(3), "{}", describe(&o));
            assert_eq!(
                text(&o.stderr),
                format!(
                    "lohuwika-libcheck: `{file}` is a file of the source library `{name}`; \
                     choose another output directory\n"
                )
            );
            assert_eq!(files(&dir), before, "{out}");
        }
    }
    // From inside of the library.
    let o = tool(
        &dir.join("a"),
        &["merge", "--force", "-o", ".", ".", "../p/lib-b"],
    );
    assert_eq!(o.status.code(), Some(3), "{}", describe(&o));
    assert_eq!(files(&dir), before);
}

/// C3: a part that the merge drops, and its data, are files of a source too.
#[test]
fn c3_files_of_a_dropped_part_stay() {
    let dir = scratch_dir("library_data_dropped");
    // The folder of `lib-a` has the name of the other library.
    library(&dir.join("lib-b"), "lib-a", "generic_table_load", iv(1), "");
    library(&dir.join("x"), "lib-b", "generic_table_load", iv(5), "");
    let before = files(&dir);
    let args = [
        "merge",
        "--force",
        "--on-conflict=last",
        "-o",
        ".",
        "lib-b",
        "x",
    ];
    let o = tool(&dir, &args);
    assert_eq!(o.status.code(), Some(3), "{}", describe(&o));
    assert!(
        text(&o.stderr).contains("`lib-b/parts/load.toml` is a file of the source library `lib-a`")
    );
    assert_eq!(files(&dir), before);
}

/// A folder inside of a source library is fine, also a second time with `--force`.
#[test]
fn an_output_folder_inside_of_a_source_is_allowed() {
    let dir = scratch_dir("library_data_inside");
    library(&dir.join("a"), "lib-a", "generic_table_a", iv(1), "");
    library(&dir.join("b"), "lib-b", "generic_table_b", iv(5), "");
    for _ in 0..2 {
        let o = tool(&dir, &["merge", "--force", "-o", "a/merged", "a", "b"]);
        assert_eq!(o.status.code(), Some(0), "{}", describe(&o));
    }
}

/// C3: a link to the source library as output directory.
#[cfg(unix)]
#[test]
fn c3_a_link_to_a_source_is_refused() {
    let dir = scratch_dir("library_data_link");
    library(&dir.join("a"), "lib-a", "generic_table_a", iv(1), "");
    library(&dir.join("b"), "lib-b", "generic_table_b", iv(5), "");
    std::os::unix::fs::symlink("a", dir.join("link")).expect("link");
    let before = files(&dir.join("a"));
    let o = tool(&dir, &["merge", "--force", "-o", "link", "a", "b"]);
    assert_eq!(o.status.code(), Some(3), "{}", describe(&o));
    assert!(text(&o.stderr).contains("`link/library.toml` is a file of the source library `lib-a`"));
    assert_eq!(files(&dir.join("a")), before);
}

/// C4: byte order mark, CRLF, umlaut and no line end at the end.
#[test]
fn c4_merge_copies_the_bytes() {
    let data = "\u{feff}# Source: Müller\r\nvoltage,current\r\nV,A\n0,0\r\n10,5";
    let dir = scratch_dir("library_data_bytes");
    library(&dir.join("a"), "lib-a", "generic_table_a", iv(1), "");
    library(&dir.join("b"), "lib-b", "generic_table_b", data, "");
    let part = std::fs::read_to_string(dir.join("b/parts/load.toml")).expect("part");
    put(&dir.join("b/parts/load.toml"), part.replace('\n', "\r\n"));
    let o = tool(&dir, &["merge", "--deny-warnings", "-o", "out", "a", "b"]);
    assert_eq!(o.status.code(), Some(0), "{}", describe(&o));
    for file in ["parts/data/iv.csv", "parts/load.toml"] {
        let read = |d: &str| std::fs::read(dir.join(d).join(file)).expect("file");
        assert_eq!(read("out/lib-b"), read("b"), "{file}");
    }
}

/// C5: Latin-1 in a comment. Data cells with such bytes had an error before.
#[test]
fn c5_a_curve_file_that_is_not_utf8() {
    let latin = |before: &str| {
        let mut data = format!("{before}voltage,current\nV,A\n0,0\n10,5\n# M").into_bytes();
        data.extend(b"\xfcller\n");
        data
    };
    for (name, data, place) in [
        ("latin", latin("# Source: me\n"), "6:4"),
        ("latin_crlf", latin("# Source: me\r\n"), "6:4"),
        ("latin_mark", latin("\u{feff}# Source: me\n"), "6:4"),
        (
            "latin_first",
            b"# Source: M\xfcller\nvoltage,current\nV,A\n0,0\n10,5\n".to_vec(),
            "1:12",
        ),
    ] {
        let dir = pair(name, data);
        let o = tool(&dir, &["check", "--format=json", "b"]);
        assert_eq!(o.status.code(), Some(1), "{}", describe(&o));
        assert_eq!(
            messages(&o),
            [format!(
                "E0091 b/parts/data/iv.csv:{place} the data file is not UTF-8: byte 0xfc"
            )]
        );
        let o = tool(
            &dir,
            &["merge", "--on-conflict=last", "-o", "out", "a", "b"],
        );
        assert_eq!(o.status.code(), Some(1), "{}", describe(&o));
        assert!(!dir.join("out").exists());
    }
}

/// C5: the same for a measurement file, in `stim` and as a reference of a test.
#[test]
fn c5_a_measurement_file_that_is_not_utf8() {
    let measured = |head: &str, comment: &[u8]| {
        [
            format!("# Source: me\n{head}\n0,0\n1,1\n# ").as_bytes(),
            comment,
            b"\n",
        ]
        .concat()
    };
    let drive = "[[drives]]\nname = \"heat\"\nunit = \"A\"\ndefault = 0\n\n[model]\n";
    let test = "\n[[tests]]\nname = \"measured\"\nanalysis = \"tran\"\nstop = \"1 s\"\n\
        stim = { heat = \"pwl file=data/heat.csv\" }\n\n\
        [[tests.stimulus]]\nname = \"v1\"\nnodes = [\"p\", \"n\"]\nsource = \"voltage\"\n\
        waveform = \"dc\"\nvalue = 0\n\n\
        [[tests.expect]]\nprobe = \"V(p, n)\"\nfile = \"data/u.csv\"\ncolumn = \"u\"\nabs_tol = 2\n";
    for (heat, u, want) in [
        (&b"M\xc3\xbcller"[..], &b"M\xc3\xbcller"[..], vec![]),
        (b"M\xfcller", b"me", vec!["heat"]),
        (b"me", b"M\xfcller", vec!["u"]),
    ] {
        let dir = pair("measured", iv(5));
        let part = PART.replace("\r\n", "\n").replace("[model]\n", drive) + test;
        put(&dir.join("b/parts/load.toml"), part);
        put(
            &dir.join("b/parts/data/heat.csv"),
            measured("time[s],i[A]", heat),
        );
        put(&dir.join("b/parts/data/u.csv"), measured("time[s],u[V]", u));
        let o = tool(&dir, &["check", "--format=json", "b"]);
        let line = |f: &&str| {
            format!("E0091 b/parts/data/{f}.csv:5:4 the data file is not UTF-8: byte 0xfc")
        };
        assert_eq!(messages(&o), want.iter().map(line).collect::<Vec<_>>());
        assert_eq!(o.status.code(), Some(i32::from(!want.is_empty())));
        // LoHuWiKa#354: a wrong cell keeps its message alone, in both files.
        for f in &want {
            let file = dir.join(format!("b/parts/data/{f}.csv"));
            let mut bytes = std::fs::read(&file).expect("file");
            let at = bytes.windows(3).position(|w| w == b"1,1").expect("cell");
            bytes[at + 2] = b'x';
            put(&file, bytes);
            let o = tool(&dir, &["check", "--format=json", "b"]);
            let found = messages(&o);
            assert_eq!(found.len(), 1, "{found:?}");
            assert!(!found[0].contains("UTF-8"), "{found:?}");
            assert!(found[0].contains(&format!("{f}.csv:4:")), "{found:?}");
            assert_eq!(o.status.code(), Some(1));
        }
    }
}
