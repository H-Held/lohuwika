// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers for tests of the analyses over the frequency (`.ac`, `.noise`, `.loop`).

#![allow(dead_code)]

use super::support::{cli, Run, Scratch, ROOT};

/// Result by columns; the first one is the frequency.
pub struct Table {
    pub names: Vec<String>,
    pub rows: Vec<Vec<f64>>,
}

impl Table {
    pub fn parse(csv: &str) -> Self {
        let mut lines = csv.lines();
        let head = lines.next().expect("header");
        let row = |l: &str| l.split(',').map(|v| v.parse().expect("number")).collect();
        let t = Self {
            names: head.split(',').map(str::to_owned).collect(),
            rows: lines.map(row).collect(),
        };
        assert!(t.rows.iter().all(|r| r.len() == t.names.len()));
        t
    }

    pub fn column(&self, name: &str) -> usize {
        let k = self.names.iter().position(|n| n == name);
        k.unwrap_or_else(|| panic!("no column {name} in {:?}", self.names))
    }
}

/// `run` of `text` with the options `more`, and with the library of the repository when a part of it
/// is used; the file is called `t.cir` in the messages.
pub fn run(text: &str, more: &[&str]) -> Run {
    let mut s = Scratch::new();
    let f = s.write("t.cir", text);
    let library = format!("{ROOT}/library");
    let mut args = vec!["run", f.as_str()];
    if text.contains("generic_") && !more.contains(&"--library") {
        args.extend(["--library", &library]);
    }
    args.extend(more);
    let mut r = cli(&args);
    r.err = r.err.replace(&f, "t.cir");
    r
}

/// The exit code, exactly this message and no output.
pub fn refused(text: &str, more: &[&str], code: i32, message: &str) {
    let r = run(text, more);
    let err = r.err.replace("Run 'lohuwika --help' for usage.\n", "");
    let line = format!("{message}\n");
    assert_eq!(
        (r.code, err.as_str(), r.out.as_str()),
        (code, line.as_str(), "")
    );
}
