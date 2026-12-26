// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#242: `lohuwika import kicad`. The projects in `data/kicad` are own work, made for
//! this test (see `data/kicad/README.md`).

mod support;

use std::path::{Path, PathBuf};

use lohuwika_spice::kicad;
use support::{cli, Run};

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/kicad")
        .join(name)
}

fn text(path: &Path) -> String {
    std::fs::read_to_string(path).expect("test data")
}

fn import(args: &[&str]) -> Run {
    cli(&[&["import", "kicad"], args].concat())
}

/// Nets as lines `name<TAB>ref.pin ...`, the form of the reference lists.
fn net_lines(nets: &[kicad::Net]) -> Vec<String> {
    let mut v: Vec<String> = nets
        .iter()
        .map(|n| {
            let pins: Vec<String> = n.pins.iter().map(|(r, p)| format!("{r}.{p}")).collect();
            format!("{}\t{}", n.name, pins.join(" "))
        })
        .collect();
    v.sort();
    v
}

fn reference_list(path: &Path) -> Vec<String> {
    text(path)
        .lines()
        .filter(|l| !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn c2_hierarchy_units_bus_rotation_equal_kicad() {
    let nets = kicad::nets(&data("hier/hier.kicad_sch")).expect("nets");
    assert_eq!(net_lines(&nets), reference_list(&data("hier/hier.nets")));
}

/// Every project with a reference list `<name>.nets`: wires, crossings and junctions, power
/// symbols, label names, orientations, name choice across sheets.
#[test]
fn c2_c3_every_reference_list_equals_kicad() {
    let mut seen = Vec::new();
    for dir in std::fs::read_dir(data("")).expect("data").flatten() {
        for f in std::fs::read_dir(dir.path()).expect("project").flatten() {
            let p = f.path();
            if p.extension().is_some_and(|e| e == "nets") {
                let nets = kicad::nets(&p.with_extension("kicad_sch")).expect("nets");
                assert_eq!(net_lines(&nets), reference_list(&p), "{}", p.display());
                seen.push(dir.file_name().to_string_lossy().into_owned());
            }
        }
    }
    seen.sort();
    assert_eq!(
        seen,
        [
            "hier",
            "names-local",
            "names-parent",
            "orientation",
            "power-names",
            "wires"
        ]
    );
}
