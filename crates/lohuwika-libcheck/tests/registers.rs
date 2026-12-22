// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#098: `[registers]` of a part file. Copies of the library part instead of fixtures below
//! `library/tests`: the C++ program of `differential.rs` does not know the table.

mod common;

use common::{describe, library_dir, run, scratch_dir};

/// The part with `from` replaced by `to`: exit code, and code, message and line of the errors.
fn check(name: &str, from: &str, to: &str) -> (Option<i32>, Vec<String>) {
    let part = library_dir().join("parts/generic_power_monitor_20bit.toml");
    let text = std::fs::read_to_string(part).expect("part");
    assert_eq!(text.matches(from).count(), 1, "{from}");
    let dir = scratch_dir(&format!("registers_{name}"));
    std::fs::create_dir_all(&dir).expect("folder");
    let file = dir.join("part.toml");
    std::fs::write(&file, text.replacen(from, to, 1)).expect("file");
    let out = run(&["check", "--deny-warnings", &file.to_string_lossy()]);
    let text = describe(&out);
    let lines: Vec<&str> = text.lines().collect();
    let errors = lines.windows(2).filter(|w| w[0].starts_with("error["));
    let errors = errors.map(|w| {
        let line = w[1].rsplit(':').nth(1).unwrap_or("");
        format!("{line} {}", w[0])
    });
    (out.status.code(), errors.collect())
}

/// Line of `text` in the part file.
fn line(text: &str) -> usize {
    let part = library_dir().join("parts/generic_power_monitor_20bit.toml");
    let file = std::fs::read_to_string(part).expect("part");
    1 + file.lines().position(|l| l.starts_with(text)).expect(text)
}

#[test]
fn valid_ids_and_nodes() {
    for (name, to) in [("low", "device_id = 0"), ("high", "device_id = 65535")] {
        assert_eq!(check(name, "device_id = 0x2281", to), (Some(0), vec![]));
    }
}

#[test]
fn errors_name_code_and_line() {
    let table = line("[registers]");
    for (name, from, to, want) in [
        (
            "missing",
            "device_id = 0x2281\n",
            "",
            format!("{table} error[E0005]: missing required key `device_id` in [registers]"),
        ),
        (
            "key",
            "device_id = 0x2281\n",
            "device_id = 0x2281\nadcrange = 7\n",
            format!(
                "{} error[E0004]: unknown key `adcrange` in [registers]",
                line("device_id") + 1
            ),
        ),
        (
            "model",
            "\"power_monitor_20bit\"",
            "\"power_monitor_16bit\"",
            format!(
                "{} error[E0007]: `model` in [registers] must be one of `power_monitor_20bit`, \
                 found `power_monitor_16bit`",
                table + 1
            ),
        ),
        (
            "id",
            "0x2281",
            "0x12281",
            format!(
                "{} error[E0033]: `device_id` of [registers] must be from 0 to 65535",
                line("device_id")
            ),
        ),
        (
            "node",
            "shunt = [\"inp\", \"inn\"]",
            "shunt = [\"inp\", \"in_n\"]",
            format!(
                "{} error[E0040]: unknown node `in_n` in `shunt` of [registers]",
                line("shunt =")
            ),
        ),
        (
            "count",
            "bus = [\"vbus\", \"gnd\"]",
            "bus = [\"vbus\"]",
            format!(
                "{} error[E0042]: `bus` of [registers] needs 2 nodes, found 1",
                line("bus =")
            ),
        ),
    ] {
        assert_eq!(check(name, from, to), (Some(1), vec![want]), "{name}");
    }
    let (code, errors) = check(
        "old",
        "format_version = \"0.2\"",
        "format_version = \"0.1\"",
    );
    let want = format!("{table} error[E0003]: `[registers]` needs format_version `0.2`");
    assert!(code == Some(1) && errors.contains(&want), "{errors:?}");
}
