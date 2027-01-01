// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Key `winding_return_radius` of `[inductor]` (LoHuWiKa#290). The parts are changed copies of library
//! parts: the old C++ program of the differential test does not know the key.

mod common;

use common::{describe, library_dir, run, scratch_dir, text};

const RADIUS: &str = "winding_return_radius = \"6 mm\"";
const PLACE: &str = "winding_return = \"outside\"";

/// Exit code and standard output of `check` for the library part `name` with `old` replaced.
fn check(test: &str, name: &str, (old, new): (&str, &str)) -> (Option<i32>, String) {
    let part = library_dir().join(format!("parts/generic_inductor_{name}.toml"));
    let before = std::fs::read_to_string(part).expect("library part");
    assert_eq!(before.matches(old).count(), 1, "{old}");
    let dir = scratch_dir(&format!("winding_return_{test}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("part.toml");
    std::fs::write(&file, before.replace(old, new)).expect("write");
    let o = run(&["check", &file.to_string_lossy()]);
    println!("{}", describe(&o));
    (o.status.code(), text(&o.stdout))
}

#[test]
fn a_toroid_takes_the_radius_of_its_return_wire() {
    let (code, out) = check("valid", "toroid", (PLACE, &format!("{PLACE}\n{RADIUS}")));
    assert_eq!(code, Some(0));
    assert!(out.contains(" 0 errors"), "{out}");
}

#[test]
fn a_wrong_radius_is_an_error() {
    let zero = format!("{PLACE}\nwinding_return_radius = \"0 mm\"");
    let volts = format!("{PLACE}\nwinding_return_radius = \"6 V\"");
    let dipole = "stray_dipole = \"1e-4 m^2\"\n";
    let axis = "stray_axis = \"z\"";
    let missing = |key: &str| {
        format!(
            "error[E0005]: missing required key `{key}` in [inductor] with `winding_return_radius`"
        )
    };
    let cases = [
        ("place", "toroid", (PLACE, RADIUS), missing("winding_return")),
        (
            "other",
            "drum_unshielded",
            (axis, &*format!("{axis}\n{RADIUS}")),
            "error[E0004]: key `winding_return_radius` is not allowed in [inductor] with construction `drum_unshielded`"
                .to_owned(),
        ),
        ("zero", "toroid", (PLACE, &*zero), "error[E0033]: `winding_return_radius` (0) in [inductor] must be positive".to_owned()),
        ("volts", "toroid", (PLACE, &*volts), "error[E0031]: `6 V` is in `V`, but `winding_return_radius` in [inductor] expects `m`"
                .to_owned()),
    ];
    for (test, part, change, message) in cases {
        let (code, out) = check(test, part, change);
        assert_eq!(code, Some(1), "{test}");
        assert!(out.contains(&message), "{test}: {out}");
        assert!(out.contains(": 1 error, "), "{test}: {out}");
    }
    let old = format!("{dipole}{axis}\ngap_position = \"none\"\n{PLACE}");
    let new = format!("{axis}\ngap_position = \"none\"\n{PLACE}\n{RADIUS}");
    let (code, out) = check("dipole", "toroid", (&old, &new));
    assert_eq!(code, Some(1));
    assert!(out.contains(&missing("stray_dipole")), "{out}");
}
