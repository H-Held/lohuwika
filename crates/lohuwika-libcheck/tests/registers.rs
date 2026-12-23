// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#098: `[registers]` of a part file. Copies of the library part instead of fixtures below
//! `library/tests`: the C++ program of `differential.rs` does not know the table.

mod common;

use common::{describe, library_dir, run, scratch_dir};

/// The part of 098 with `from` replaced by `to`: exit code, and code, message and line of the
/// errors.
fn check(name: &str, from: &str, to: &str) -> (Option<i32>, Vec<String>) {
    check_part("generic_power_monitor_20bit", name, from, to)
}

/// [`check`] for the library part `id`.
fn check_part(id: &str, name: &str, from: &str, to: &str) -> (Option<i32>, Vec<String>) {
    let part = library_dir().join(format!("parts/{id}.toml"));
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

/// Line of `text` in the part file of 098.
fn line(text: &str) -> usize {
    line_of("generic_power_monitor_20bit", text)
}

/// Line of `text` in the file of the library part `id`.
fn line_of(id: &str, text: &str) -> usize {
    let part = library_dir().join(format!("parts/{id}.toml"));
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

/// LoHuWiKa#099: `[registers.spi]` and `[registers.alert]`.
const SPI: &str = "generic_power_monitor_20bit_spi";

#[test]
fn c1_spi_part_and_values_as_expressions() {
    let (from, to) = ("f_max = \"10 MHz\"", "f_max = \"{1e7}\"");
    assert_eq!(check_part(SPI, "spi_valid", from, to), (Some(0), vec![]));
    let (from, to) = ("v_low = \"0.4 V\"", "v_low = 1.19");
    assert_eq!(check_part(SPI, "spi_low", from, to), (Some(0), vec![]));
}

/// TC-297-1: the text of the pin has no `abs_max_current` any more (docs/TEST_CHANGES.md).
#[test]
fn c2_spi_part_without_the_pin_sdo() {
    let pin = "[[pins]]\nname = \"sdo\"\nrole = \"output\"\ndriver = \"tristate\"\n\
               description = \"SPI data output, high impedance while cs is high\"\n\
               abs_min_voltage = \"-0.3 V\"\n\n";
    let (code, errors) = check_part(SPI, "spi_no_sdo", pin, "");
    let line = line_of(SPI, "nodes = [\"cs\"") - pin.lines().count();
    let want = format!("{line} error[E0040]: unknown node `sdo` in `nodes` of [registers.spi]");
    assert!(code == Some(1) && errors.contains(&want), "{errors:?}");
}

#[test]
fn errors_of_spi_and_alert() {
    for (name, from, to, at, want) in [
        (
            "spi_missing",
            "f_max = \"10 MHz\"\n",
            "",
            "[registers.spi]",
            "E0005]: missing required key `f_max` in [registers.spi]",
        ),
        (
            "spi_key",
            "f_max = \"10 MHz\"",
            "f_max = \"10 MHz\"\nmode = 1",
            "r_out",
            "E0004]: unknown key `mode` in [registers.spi]",
        ),
        (
            "spi_count",
            "[\"cs\", \"sclk\", \"sdi\", \"sdo\"]",
            "[\"cs\", \"sclk\", \"sdi\"]",
            "nodes = [\"cs\"",
            "E0042]: `nodes` of [registers.spi] needs 4 nodes, found 3",
        ),
        (
            "spi_supply",
            "supply = \"vs\"",
            "supply = \"vdd\"",
            "supply = ",
            "E0040]: unknown node `vdd` in `supply` of [registers.spi]",
        ),
        (
            "spi_levels",
            "v_low = \"0.4 V\"",
            "v_low = \"1.2 V\"",
            "v_low",
            "E0034]: `v_low` of [registers.spi] must be below `v_high`",
        ),
        (
            "spi_clock",
            "f_max = \"10 MHz\"",
            "f_max = 0",
            "f_max",
            "E0033]: `f_max` of [registers.spi] must be positive",
        ),
        (
            "spi_unit",
            "f_max = \"10 MHz\"",
            "f_max = \"10 V\"",
            "f_max",
            "E0031]: `10 V` is in `V`, but `f_max` in [registers.spi] expects `Hz`",
        ),
        (
            "alert_node",
            "node = \"alert\"",
            "node = \"alarm\"",
            "node = ",
            "E0040]: unknown node `alarm` in `node` of [registers.alert]",
        ),
        (
            "alert_ohms",
            "r_on = \"{r_alert}\"",
            "r_on = \"-1 Ohm\"",
            "r_on = ",
            "E0033]: `r_on` of [registers.alert] must be positive",
        ),
    ] {
        let line = line_of(SPI, at);
        let want = format!("{line} error[{want}");
        let (code, errors) = check_part(SPI, name, from, to);
        // A pin or parameter that nothing uses any more gives a warning, not an error.
        assert_eq!((code, errors), (Some(1), vec![want]), "{name}");
    }
}

/// LoHuWiKa#238: `[registers.i2c]`.
const I2C: &str = "generic_power_monitor_20bit_i2c";

#[test]
fn c1_i2c_part_with_other_times() {
    let (from, to) = ("t_hd_dat = \"10 ns\"", "t_hd_dat = \"100 ns\"");
    assert_eq!(check_part(I2C, "i2c_valid", from, to), (Some(0), vec![]));
}

/// ADCRANGE is a bit of the register CONFIG, no part data: the key is unknown.
#[test]
fn c2_i2c_part_with_adcrange() {
    let (from, to) = ("device_id = 0x2281\n", "device_id = 0x2281\nadcrange = 7\n");
    let line = line_of(I2C, "device_id") + 1;
    let want = format!("{line} error[E0004]: unknown key `adcrange` in [registers]");
    let got = check_part(I2C, "i2c_adcrange", from, to);
    assert_eq!(got, (Some(1), vec![want]));
}

#[test]
fn errors_of_i2c() {
    let spi = "[registers.spi]\nnodes = [\"scl\", \"sda\", \"a0\", \"a1\"]\nsupply = \"vs\"\n\
               v_low = 0.4\nv_high = 1.2\nf_max = 1e6\nr_out = 30\n\n[registers.i2c]\n";
    for (name, from, to, at, want) in [
        (
            "i2c_missing",
            "t_out = \"100 ns\"\n",
            "",
            "[registers.i2c]",
            "E0005]: missing required key `t_out` in [registers.i2c]",
        ),
        (
            "i2c_key",
            "t_out = \"100 ns\"",
            "t_out = \"100 ns\"\nt_sp = \"50 ns\"",
            "r_on = \"{r_sda}\"",
            "E0004]: unknown key `t_sp` in [registers.i2c]",
        ),
        (
            "i2c_count",
            "[\"scl\", \"sda\", \"a0\", \"a1\"]",
            "[\"scl\", \"sda\"]",
            "nodes = [\"scl\"",
            "E0042]: `nodes` of [registers.i2c] needs 4 nodes, found 2",
        ),
        (
            "i2c_node",
            "[\"scl\", \"sda\", \"a0\", \"a1\"]",
            "[\"scl\", \"sda\", \"a0\", \"a2\"]",
            "nodes = [\"scl\"",
            "E0040]: unknown node `a2` in `nodes` of [registers.i2c]",
        ),
        (
            "i2c_levels",
            "v_high = \"1.2 V\"",
            "v_high = \"0.3 V\"",
            "v_low",
            "E0034]: `v_low` of [registers.i2c] must be below `v_high`",
        ),
        (
            "i2c_time",
            "t_hd_dat = \"10 ns\"",
            "t_hd_dat = 0",
            "t_hd_dat",
            "E0033]: `t_hd_dat` of [registers.i2c] must be positive",
        ),
        (
            "i2c_unit",
            "t_hd_dat = \"10 ns\"",
            "t_hd_dat = \"10 V\"",
            "t_hd_dat",
            "E0031]: `10 V` is in `V`, but `t_hd_dat` in [registers.i2c] expects `s`",
        ),
        (
            "i2c_out",
            "t_out = \"100 ns\"",
            "t_out = \"9 ns\"",
            "t_out",
            "E0034]: `t_out` of [registers.i2c] must not be below `t_hd_dat`",
        ),
    ] {
        let line = line_of(I2C, at);
        let want = format!("{line} error[{want}");
        assert_eq!(
            check_part(I2C, name, from, to),
            (Some(1), vec![want]),
            "{name}"
        );
    }
    let (code, errors) = check_part(I2C, "i2c_spi", "[registers.i2c]\n", spi);
    let line = line_of(I2C, "[registers.i2c]") + spi.lines().count() - 1;
    let want = format!("{line} error[E0004]: [registers] has `spi` and `i2c`");
    assert_eq!((code, errors), (Some(1), vec![want]));
}
