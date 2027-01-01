#!/usr/bin/env python3
# SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
# Copyright 2026 The LoHuWiKa Authors
"""Self-test of scripts/test-levels.py on a small made-up workspace.

Run: python3 scripts/test-levels-selftest.py
"""

import contextlib
import importlib.util
import io
import os
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location("test_levels", os.path.join(HERE, "test-levels.py"))
levels = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(levels)

FILES = {
    "crates/lohuwika-cli/Cargo.toml": '[package]\nname = "lohuwika-cli"\n',
    "crates/lohuwika-cli/src/lib.rs": """
//! ```
//! lohuwika_cli::run(&[]);
//! ```
//!
//! ```text
//! not a test
//! ```
use std::process::Command;

pub fn run(args: &[String]) -> i32 { if args.len() > 9 { launch(); } args.len() as i32 }

fn launch() { Command::new("tool").status().ok(); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn src_plain() { assert_eq!(1, 1); }

    #[test]
    fn src_starts_a_program() { launch(); }

    #[test]
    fn src_starts_behind_a_glob() { Command::new("sleep").spawn().ok(); }

    #[test]
    fn src_runs_the_command_line() { assert_eq!(run(&[]), 0); }

    #[cfg(unix)]
    #[test]
    fn only_on_unix() { Command::new("true").status().ok(); }

    #[cfg(windows)]
    #[test]
    fn only_on_windows() {}
}
""",
    "crates/lohuwika-cli/tests/support/mod.rs": """
use std::process::Command;

pub struct Repo;
impl Repo {
    pub fn new() -> Self {
        Command::new("git").status().ok();
        Repo
    }
}

pub struct Quiet;
impl Quiet {
    pub fn start() -> Self { Quiet }
    pub fn go(&self) {}
}

pub struct Loud;
impl Loud {
    pub fn start() -> Self { Loud }
    pub fn go(&self) { Command::new("x").status().ok(); }
}

pub fn links(text: &str) -> Vec<&str> { text.split(' ').collect() }

pub fn cli(args: &[String]) -> i32 { lohuwika_cli::run(args) }
""",
    "crates/lohuwika-cli/tests/cases.rs": """
mod support;

use support::{cli, links, Loud, Quiet, Repo};

#[test]
fn vec_new_is_not_repo_new() {
    let v: Vec<u8> = Vec::new();
    assert!(v.is_empty() && links("a").len() == 1);
}

#[test]
fn repo_new_starts_git() { Repo::new(); }

fn run(text: &str) -> usize { text.len() }

#[test]
fn own_run_is_no_command_line() { assert_eq!(run("ab"), 2); }

#[test]
fn run_of_the_crate_is_the_command_line() { lohuwika_cli::run(&[]); }

#[test]
fn command_line_through_a_helper() { cli(&[]); }

#[test]
fn library_call() { lohuwika_cli::other(); }

#[test]
fn helper_only() { assert_eq!(links("a b").len(), 2); }

#[test]
fn method_of_the_quiet_type() {
    let q = Quiet::start();
    q.go();
}

#[test]
fn method_of_the_loud_type() {
    let l = Loud::start();
    l.go();
}

#[test]
fn binary_of_the_crate() { let _ = env!("CARGO_BIN_EXE_lohuwika"); }

#[test]
#[ignore = "needs a running KiCad 10"]
fn needs_kicad() {}

#[test]
#[ignore = "benchmark: needs a quiet machine"]
fn needs_a_quiet_machine() { lohuwika_cli::other(); }

mod speed_slow {
    macro_rules! cases {
        ($($name:ident)*) => {$(
            #[test]
            fn $name() { lohuwika_cli::run(&[]); }
        )*};
    }
    cases! { first second }
}
""",
    "crates/lohuwika-mcp/Cargo.toml": '[package]\nname = "lohuwika-mcp"\n',
    "crates/lohuwika-mcp/src/lib.rs": """
pub struct Server { pub lohuwika_bin: Option<u8>, pub path: Option<u8> }
impl Server {
    pub fn call(&self) { self.lohuwika_status(); }
    pub fn lohuwika_status(&self) { std::process::Command::new("lohuwika").status().ok(); }
}
""",
    "crates/lohuwika-mcp/tests/server.rs": """
use lohuwika_mcp::Server;

fn server() -> Server {
    let mut s = Server { lohuwika_bin: Some(1), path: Some(1) };
    s.lohuwika_bin = None;
    s.path = None;
    s
}

#[test]
fn search_switched_off() {
    let s: Server = server();
    s.call();
}

#[test]
fn search_on_this_machine() {
    let s = Server { lohuwika_bin: None, path: Some(1) };
    s.call();
}
""",
}

WANT = {
    "tests::src_plain": "unit",
    "tests::src_starts_a_program": "e2e",
    "tests::src_starts_behind_a_glob": "e2e",
    "tests::src_runs_the_command_line": "int-cli",
    "tests::only_on_unix": "e2e",
    "tests::only_on_windows": "unit",
    "vec_new_is_not_repo_new": "unit",
    "repo_new_starts_git": "e2e",
    "own_run_is_no_command_line": "unit",
    "run_of_the_crate_is_the_command_line": "int-cli",
    "command_line_through_a_helper": "int-cli",
    "library_call": "int-lib",
    "helper_only": "unit",
    "method_of_the_quiet_type": "unit",
    "method_of_the_loud_type": "e2e",
    "binary_of_the_crate": "e2e",
    "needs_kicad": "e2e",
    "needs_a_quiet_machine": "int-lib",
    "speed_slow::first": "int-cli",
    "speed_slow::second": "int-cli",
    "search_switched_off": "int-lib",
    "search_on_this_machine": "unclear",
    "crates/lohuwika-cli/src/lib.rs - (line 2)": "doc",
}


def log(windows_names):
    """A `cargo test` log with the names of the made-up workspace."""
    out = []
    for header, names in windows_names:
        out.append(header)
        out.extend("test %s ... ok" % n for n in names)
    return "\n".join(out) + "\n"


class Levels(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.folder = tempfile.TemporaryDirectory()
        cls.root = cls.folder.name
        for name, text in FILES.items():
            path = os.path.join(cls.root, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8") as f:
                f.write(text)
        cls.rows = levels.collect(levels.Workspace(cls.root), levels.PLATFORMS)

    @classmethod
    def tearDownClass(cls):
        cls.folder.cleanup()

    def run_main(self, *args):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            try:
                code = levels.main(["--root", self.root] + list(args))
            except SystemExit as e:
                code = e.code
        return code, out.getvalue(), err.getvalue()

    def test_every_level(self):
        self.assertEqual({k[2]: r["level"] for k, r in self.rows.items()}, WANT)

    def test_listed_test_programs(self):
        files = {
            "Cargo.toml": '[package]\nname = "lohuwika-two"\nautotests = false\n\n'
            '[[test]]\nname = "suite"\npath = "tests/suites/suite.rs"\n',
            "src/lib.rs": "pub fn call() {}\n",
            "tests/suites/suite.rs": '#[path = "../support/mod.rs"]\nmod support;\n'
            '#[path = "../one.rs"]\nmod one;\n',
            "tests/support/mod.rs": "pub fn help() { lohuwika_two::call(); }\n",
            "tests/one.rs": "use crate::support;\n#[test]\nfn through_the_suite() { support::help(); }\n",
            "tests/unlisted.rs": "#[test]\nfn never_built() {}\n",
        }
        with tempfile.TemporaryDirectory() as root:
            for name, text in files.items():
                path = os.path.join(root, "crates", "lohuwika-two", name)
                os.makedirs(os.path.dirname(path), exist_ok=True)
                with open(path, "w", encoding="utf-8") as f:
                    f.write(text)
            rows = levels.collect(levels.Workspace(root), levels.PLATFORMS)
        self.assertEqual(
            {k[2]: r["level"] for k, r in rows.items()}, {"one::through_the_suite": "int-lib"}
        )

    def test_platforms(self):
        by_name = {k[2]: r["platforms"] for k, r in self.rows.items()}
        self.assertEqual(by_name["tests::only_on_unix"], ["linux"])
        self.assertEqual(by_name["tests::only_on_windows"], ["windows"])
        self.assertEqual(by_name["tests::src_plain"], ["windows", "linux"])

    def names(self):
        lib = [n for n in WANT if n.startswith("tests::") and n != "tests::only_on_unix"]
        cases = [
            n for n in WANT if not n.startswith(("tests::", "crates/", "search_"))
        ]
        return [
            ("     Running unittests src\\lib.rs (target\\release\\deps\\lohuwika_cli-0a.exe)", lib),
            ("     Running tests\\cases.rs (target\\release\\deps\\cases-0a.exe)", cases),
            (
                "     Running tests\\server.rs (target\\release\\deps\\server-0a.exe)",
                ["search_switched_off", "search_on_this_machine"],
            ),
            ("   Doc-tests lohuwika_cli", ["crates\\lohuwika-cli\\src\\lib.rs - (line 2)"]),
        ]

    def check(self, sections):
        path = os.path.join(self.root, "run.log")
        with open(path, "w", encoding="utf-8") as f:
            f.write(log(sections))
        return self.run_main("--check", path)

    def test_check_passes_on_the_same_names(self):
        code, out, _ = self.check(self.names())
        self.assertEqual(
            (code, out), (0, "check (windows): %d names in log, %d in source, 0 differences\n" % (22, 22))
        )

    def test_check_names_every_difference(self):
        sections = self.names()
        sections[1][1].remove("helper_only")
        sections[1][1].append("made_up")
        code, out, _ = self.check(sections)
        self.assertEqual(code, 1)
        self.assertEqual(
            out.splitlines()[:2],
            [
                "only in log:    lohuwika-cli tests/cases.rs made_up",
                "only in source: lohuwika-cli tests/cases.rs helper_only",
            ],
        )

    def test_check_refuses_a_log_without_tests(self):
        code, out, _ = self.check([])
        self.assertEqual((code, out), (1, "check: no test programs in the log\n"))

    def test_wrong_root_and_log_are_usage_errors(self):
        code, _, err = self.run_main("--check", os.path.join(self.root, "none.log"))
        self.assertEqual(code, 2)
        self.assertIn("error: no such log: ", err)
        code, _, err = self.run_main("--root", os.path.join(self.root, "none"))
        self.assertEqual(code, 2)
        self.assertIn("error: no crates/ folder in ", err)

    def test_csv(self):
        path = os.path.join(self.root, "tests.csv")
        code, out, _ = self.run_main("--csv", path)
        self.assertEqual(code, 0)
        self.assertIn("lohuwika-mcp", out)
        with open(path, encoding="utf-8") as f:
            lines = f.read().splitlines()
        self.assertEqual(lines[0], "crate,target,test,level,ignored,platforms,reason")
        self.assertEqual(len(lines), 1 + len(WANT))


if __name__ == "__main__":
    unittest.main()
