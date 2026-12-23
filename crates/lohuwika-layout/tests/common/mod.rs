// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Helpers of the layout tests: fixtures, scratch copies, JSON runs.

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use lohuwika_layout::{run, LayoutError, Options};
use serde_json::Value;

pub const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures");

pub fn fixture(name: &str) -> PathBuf {
    Path::new(FIXTURES).join(name)
}

/// Empty scratch directory of one test; removed on drop.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Self {
        let p = std::env::temp_dir().join(format!("lohuwika-layout-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    /// Copy a fixture into the directory; returns the copy.
    pub fn copy(&self, name: &str) -> PathBuf {
        let to = self.0.join(name);
        fs::copy(fixture(name), &to).expect("copy fixture");
        to
    }

    pub fn write(&self, name: &str, text: &str) -> PathBuf {
        let to = self.0.join(name);
        fs::write(&to, text).expect("write file");
        to
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Options for `info --json` on `board`.
pub fn info(board: &Path) -> Options {
    let mut o = Options::new("info", board);
    o.json = true;
    o
}

/// Run and parse the JSON answer.
pub fn json(opts: &Options) -> Value {
    let out = run(opts).expect("layout run");
    serde_json::from_str(&out.stdout).expect("JSON answer")
}

/// Run and expect an error.
pub fn error(opts: &Options) -> LayoutError {
    run(opts).expect_err("layout error expected")
}

/// `v` as a number.
pub fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

/// `text` with the only `from` replaced by `to`.
pub fn changed(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

/// Pads of a part: number, x, net.
type Pads<'a> = &'a [(&'a str, f64, &'a str)];

/// Piece of a track on F.Cu: from, to, width, net.
pub type Segment = ((f64, f64), (f64, f64), f64, &'static str);

/// Board with a shunt R1 (pads 1.4 x 3.4 mm at x = 26.95 on net A and 33.05 on net B, y = 20) between
/// J1 (18, 20) and J2 (42, 20). U1 at y = `y` measures: pad 1 on net A at x = `x`, pad 2 on net B at
/// the mirrored place. All nets are current nets: no net tie.
pub fn shunt_board(x: f64, y: f64, tracks: &[Segment]) -> String {
    let mut text = String::from(
        "(kicad_pcb (version 20260206) (generator \"test\") (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n",
    );
    let one = [("1", 0.0, "A")];
    let two = [("2", 0.0, "B")];
    let shunt = [("1", -3.05, "A"), ("2", 3.05, "B")];
    let meas = [("1", x - 30.0, "A"), ("2", 30.0 - x, "B")];
    let parts: [(&str, (f64, f64), &str, Pads<'_>); 4] = [
        ("R1", (30.0, 20.0), "1.4 3.4", &shunt),
        ("J1", (18.0, 20.0), "5 5", &one),
        ("J2", (42.0, 20.0), "5 5", &two),
        ("U1", (30.0, y), "0.4 0.9", &meas),
    ];
    for (name, (x, y), size, pads) in parts {
        text += &format!(
            "(footprint \"own:{name}\" (layer \"F.Cu\") (at {x} {y} 0)\n\
             (property \"Reference\" \"{name}\" (at 0 0) (layer \"F.SilkS\"))\n"
        );
        for (number, x, net) in pads {
            // The connectors have one pad.
            let number = if name.starts_with('J') { "1" } else { number };
            text += &format!(
                "(pad \"{number}\" smd rect (at {x} 0 0) (size {size}) (layers \"F.Cu\") (net \"{net}\"))\n"
            );
        }
        text += ")\n";
    }
    for ((x, y), (u, v), width, net) in tracks {
        text += &format!(
            "(segment (start {x:.6} {y:.6}) (end {u:.6} {v:.6}) (width {width}) (layer \"F.Cu\") \
             (net \"{net}\"))\n"
        );
    }
    text + "(gr_rect (start 10 5) (end 50 35) (stroke (width 0.05) (type solid)) (fill no) \
            (layer \"Edge.Cuts\")))\n"
}

/// The pieces of a track through `places`.
pub fn line(places: &[(f64, f64)], width: f64, net: &'static str) -> Vec<Segment> {
    places
        .windows(2)
        .map(|w| (w[0], w[1], width, net))
        .collect()
}
