// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#294: `nan`, infinite and too large numbers in library files. Copies of the valid fixtures
//! instead of new fixtures: the C++ program of `differential.rs` accepts these numbers.

mod common;

use std::path::PathBuf;

use common::{describe, library_dir, run, scratch_dir};

/// A copy of the folder of valid fixtures (one level and `data/`) with one text replaced in `file`.
fn copy(name: &str, file: &str, from: &str, to: &str) -> (PathBuf, usize) {
    let source = library_dir().join("tests/valid");
    let dir = scratch_dir(&format!("finite_{name}"));
    std::fs::create_dir_all(dir.join("data")).expect("folder");
    for e in std::fs::read_dir(source.join("data")).expect("data") {
        let e = e.expect("entry");
        std::fs::copy(e.path(), dir.join("data").join(e.file_name())).expect("copy");
    }
    let text = std::fs::read_to_string(source.join(file)).expect("fixture");
    let at = text
        .find(from)
        .unwrap_or_else(|| panic!("{from} in {file}"));
    std::fs::write(dir.join(file), text.replacen(from, to, 1)).expect("file");
    let line = 1 + text[..at].matches('\n').count();
    (dir, line)
}

/// Checks `part` of a copy and gives the exit code and `code file:line message` of every error.
fn check(dir: &std::path::Path, part: &str) -> (Option<i32>, Vec<String>) {
    let out = run(&["check", "--format=json", &dir.join(part).to_string_lossy()]);
    let json: serde_json::Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", describe(&out)));
    let list = json["diagnostics"].as_array().cloned().unwrap_or_default();
    let show = |d: &serde_json::Value| {
        let file = d["file"].as_str().unwrap_or_default();
        format!(
            "{} {}:{} {}",
            d["code"].as_str().unwrap_or_default(),
            file.rsplit('/').next().unwrap_or_default(),
            d["line"],
            d["message"].as_str().unwrap_or_default()
        )
    };
    (out.status.code(), list.iter().map(show).collect())
}

/// Every kind of value: `(fixture, text, replacement, place in the message)`.
const KINDS: &[(&str, &str, &str, &str)] = &[
    (
        "limits",
        "max = \"5 V\"",
        "max = #",
        "`max` in limit `v_max`",
    ),
    (
        "limits",
        "min_time = \"1 us\"",
        "min_time = #",
        "`min_time` in limit `v_work`",
    ),
    (
        "limits",
        "default = \"1 kOhm\"",
        "default = #",
        "`default` in parameter `resistance`",
    ),
    (
        "ratings",
        "vmax = \"50 V\"",
        "vmax = #",
        "`vmax` in [ratings]",
    ),
    (
        "inductor_stray_field",
        "rated_current = \"2 A\"",
        "rated_current = #",
        "`rated_current` in [inductor]",
    ),
    (
        "power_states",
        "current_a = \"10 mA\"",
        "current_a = #",
        "`current_a` in [[power_states]]",
    ),
    (
        "power_states",
        "peak_a = 0.25",
        "peak_a = #",
        "`peak_a` in [[peaks]]",
    ),
    (
        "parameters_all_types",
        "max = \"1 MOhm\"",
        "max = #",
        "`max` in parameter `resistance`",
    ),
    (
        "parameters_all_types",
        "absolute = \"2 mV\"",
        "absolute = #",
        "`absolute` in `tolerance` of parameter `offset`",
    ),
    (
        "tests_waveforms",
        "stop = \"2 ms\"",
        "stop = #",
        "`stop` in test `transient`",
    ),
    (
        "tests_waveforms",
        "to = \"5 V\"",
        "to = #",
        "`to` in `sweep` of test `sweep`",
    ),
    (
        "tests_waveforms",
        "abs_tol = \"1 uA\"",
        "abs_tol = #",
        "`abs_tol` in [[tests.expect]] entry 1 of test `operating_point`",
    ),
];

/// Keys that only take a TOML number.
#[test]
fn plain_numbers_must_be_finite() {
    for (k, (fixture, from, to, place)) in [
        (
            "parameters_all_types",
            "relative = 0.05",
            "relative = #",
            "`relative` in `tolerance` of parameter `resistance`",
        ),
        (
            "parameters_all_types",
            "sigma = 3",
            "sigma = #",
            "`sigma` in `tolerance` of parameter `offset`",
        ),
        (
            "tests_waveforms",
            "rel_tol = 0.001",
            "rel_tol = #",
            "`rel_tol` in [[tests.expect]] entry 1 of test `operating_point`",
        ),
        (
            "tests_waveforms",
            "[1e-3, 1e-6]",
            "[1e-3, #]",
            "`points` in stimulus `ipwl` of test `transient`",
        ),
        (
            "tests_waveforms",
            "[1e-3, 1e-6]",
            "[#, 1e-6]",
            "`points` in stimulus `ipwl` of test `transient`",
        ),
        (
            "state_machine_full",
            "init = 0",
            "init = #",
            "`init` in [[model.state_machine.variables]] entry 1",
        ),
        (
            "inductor_stray_field",
            "gap_width_mm = 0.3",
            "gap_width_mm = #",
            "`gap_width_mm` in [inductor]",
        ),
        (
            "power_states",
            "clock_scaling_a_per_mhz = 0.0005",
            "clock_scaling_a_per_mhz = #",
            "`clock_scaling_a_per_mhz` in [[power_states]]",
        ),
    ]
    .iter()
    .enumerate()
    {
        let file = format!("{fixture}.toml");
        for (n, bad) in ["nan", "inf", "-inf"].iter().enumerate() {
            let (dir, line) = copy(
                &format!("plain_{k}_{n}"),
                &file,
                from,
                &to.replace('#', bad),
            );
            let want = format!("E0033 {file}:{line} {place} is not a finite number");
            assert_eq!(check(&dir, &file), (Some(1), vec![want]), "{to} {bad}");
        }
    }
}

/// Data files of curves: `nan` and `inf` were no plain numbers before; `1e999` was one.
#[test]
fn curve_cells_must_be_finite() {
    let part = "curves_interpolation.toml";
    let csv = std::fs::read_to_string(library_dir().join("tests/valid/data/iv.csv")).expect("csv");
    // The last row with numbers: comment lines can follow.
    let rows = (1..).zip(csv.lines());
    let rows = rows.filter(|(_, l)| l.contains(',') && !l.starts_with('#'));
    let (line, last) = rows.last().expect("a row");
    let (x, _) = last.split_once(',').expect("two cells");
    for (n, (cell, text)) in [
        ("1e999", "`1e999` is too large"),
        ("-1e999", "`-1e999` is too large"),
        ("nan", "`nan` is not a plain number"),
        ("inf", "`inf` is not a plain number"),
    ]
    .iter()
    .enumerate()
    {
        let (dir, _) = copy(&format!("csv_{n}"), part, "[part]", "[part]");
        let bad = csv.replacen(last, &format!("{x},{cell}"), 1);
        std::fs::write(dir.join("data/iv.csv"), bad).expect("csv");
        let want = format!("E0091 iv.csv:{line} {text}");
        assert_eq!(check(&dir, part), (Some(1), vec![want]), "{cell}");
    }
    let (dir, _) = copy("csv_good", part, "[part]", "[part]");
    let good = csv.replacen(last, &format!("{x},1e300"), 1);
    std::fs::write(dir.join("data/iv.csv"), good).expect("csv");
    assert_eq!(check(&dir, part), (Some(0), vec![]));
}

/// Numbers in expressions, also with a suffix: the engine refuses them too.
#[test]
fn numbers_in_expressions_must_be_finite() {
    for (n, (number, good)) in [
        ("1e999", false),
        ("1e300g", false),
        ("1e300", true),
        ("1e290g", true),
    ]
    .iter()
    .enumerate()
    {
        let to = format!("max = \"{{{number}}}\"");
        let (dir, line) = copy(&format!("expr_{n}"), "limits.toml", "max = \"5 V\"", &to);
        let want = if *good {
            (Some(0), vec![])
        } else {
            let text = format!("E0080 limits.toml:{line} syntax error in `max` in limit `v_max`: `{number}` is too large");
            (Some(1), vec![text])
        };
        assert_eq!(check(&dir, "limits.toml"), want, "{number}");
    }
}

mod speed_medium {
    use super::*;

    #[test]
    fn values_must_be_finite() {
        for (k, (fixture, from, to, place)) in KINDS.iter().enumerate() {
            let file = format!("{fixture}.toml");
            for (n, bad) in ["nan", "inf", "-inf", "\"1e999\"", "\"1e308 k\""]
                .iter()
                .enumerate()
            {
                let (dir, line) =
                    copy(&format!("kind_{k}_{n}"), &file, from, &to.replace('#', bad));
                let want = format!("E0033 {file}:{line} {place} is not a finite number");
                assert_eq!(check(&dir, &file), (Some(1), vec![want]), "{fixture} {bad}");
            }
            // The largest and smallest numbers of the ticket are numbers. Another rule can still
            // refuse them (for example `default` above `max`), but not as "not finite".
            for (n, good) in ["1e300", "-0.0", "5e-324"].iter().enumerate() {
                let (dir, _) = copy(
                    &format!("good_{k}_{n}"),
                    &file,
                    from,
                    &to.replace('#', good),
                );
                let (_, errors) = check(&dir, &file);
                assert!(
                    errors.iter().all(|e| !e.contains("finite")),
                    "{fixture} {good}: {errors:?}"
                );
            }
        }
    }
}
