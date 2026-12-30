// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#069: `lohuwika calc`. Expected values were calculated separately from the formulas in
//! `docs/api/calc.md` (Python, double precision).

use crate::support;

use serde_json::Value;
use support::{broken_links, cli, repo_doc};

/// `calc` with the words of `line`; it must succeed without diagnostics.
fn calc(line: &str) -> String {
    let mut args = vec!["calc"];
    args.extend(line.split_whitespace());
    let r = cli(&args);
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{line}");
    r.out
}

fn json(line: &str) -> Value {
    let out = calc(&format!("{line} --json"));
    assert_eq!(out.lines().count(), 1, "one line: {out}");
    serde_json::from_str(&out).expect("JSON")
}

fn near(v: &Value, key: &str, want: f64, rel: f64) {
    let got = v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"));
    assert!(
        (got - want).abs() <= rel * want.abs(),
        "{key}: {got}, want {want}"
    );
}

/// Exit 2, nothing on standard output, exactly `error` (text after `lohuwika: `).
fn refused(line: &str, error: &str) {
    let mut args = vec!["calc"];
    args.extend(line.split_whitespace());
    let r = cli(&args);
    assert_eq!(r.code, 2, "{line}");
    assert_eq!(
        r.err,
        format!("lohuwika: {error}\nRun 'lohuwika --help' for usage.\n"),
        "{line}"
    );
    assert_eq!(r.out, "", "{line}");
}

#[test]
fn c1_trace_width() {
    let v = json("trace-width --current 2");
    near(&v, "width_mm", 0.781_437_462_9, 1e-9);
    assert_eq!(v["layer"], "outer");
    let v = json("trace-width --current 1 --delta-t 20 --copper-um 70 --inner");
    near(&v, "width_mm", 0.256_548_905_3, 1e-9);
    assert_eq!(v["layer"], "inner");
    assert!(calc("trace-width --current 2").contains("\n  width                  0.7814 mm\n"));
}

#[test]
fn c2_divider_takes_the_best_pair_of_the_series() {
    let v = json("divider --vin 12 --vout 3.3 --series E24");
    assert_eq!((&v["r1_ohm"], &v["r2_ohm"]), (&24e3.into(), &9.1e3.into()));
    near(&v, "error_percent", -0.027_464_982, 1e-6);
    assert_eq!(v, json("divider --vin 12 --vout 3.3"), "E24 is the default");
    let v = json("divider --vin 12 --vout 3.3 --series E96");
    assert_eq!(
        (&v["r1_ohm"], &v["r2_ohm"]),
        (&13.7e3.into(), &5.23e3.into())
    );
    // Half: two equal resistors, no error. Output above the half: R2 is the larger one.
    let v = json("divider --vin 5 --vout 2.5 --series E12");
    assert_eq!(v["error_percent"], 0.0);
    let v = json("divider --vin 5 --vout 4 --series E12");
    let r = |k: &str| v[k].as_f64().expect("number");
    assert!(r("r2_ohm") >= 10e3 && r("r2_ohm") < 100e3 && r("r1_ohm") < r("r2_ohm"));
    assert!(calc("divider --vin 12 --vout 3.3").contains("\n  error                  -0.02746 %\n"));
}

#[test]
fn c3_rc_and_its_missing_part() {
    let out = calc("rc --r 1k --c 1u");
    assert!(out.contains("  time constant          1.000 ms\n"), "{out}");
    assert!(out.contains("  -3 dB frequency        159.2 Hz\n"), "{out}");
    near(&json("rc --r 1k --c 1u"), "f_hz", 159.154_943_091_9, 1e-12);
    near(&json("rc --r 1k --f 159.1549430919"), "c_f", 1e-6, 1e-12);
    near(&json("rc --c 1u --f 159.1549430919"), "r_ohm", 1e3, 1e-12);
}

#[test]
fn c4_led_takes_the_next_series_value_up() {
    let v = json("led --vs 5 --vf 2 --i 10m --series E12");
    assert_eq!(v["r_ohm"], 330.0);
    near(&v, "i_a", 3.0 / 330.0, 1e-12);
    near(&v, "p_w", 9.0 / 330.0, 1e-12);
    // Exactly a series value: not the next one, also with round-off (3 / 0.01).
    assert_eq!(json("led --vs 5 --vf 2 --i 10m")["r_ohm"], 300.0);
    // Next decade: 950 Ohm is above the last E24 value.
    assert_eq!(json("led --vs 11.5 --vf 2 --i 10m")["r_ohm"], 1000.0);
}

#[test]
fn c5_via() {
    let v = json("via --drill 0.3");
    near(&v, "r_ohm", 1.242_942_813_7e-3, 1e-9);
    near(&v, "current_a", 0.842_672_302_8, 1e-9);
    // Plating fills the hole: solid copper.
    near(
        &json("via --drill 0.2 --plating-um 500 --length-mm 1"),
        "area_mm2",
        std::f64::consts::PI * 0.01,
        1e-12,
    );
}

#[test]
fn c6_values_with_suffix() {
    for (text, want) in [
        ("4700", 4700.0),
        ("4.7k", 4700.0),
        ("4k7", 4700.0),
        ("4K7", 4700.0),
        ("4R7", 4.7),
        ("2M2", 2.2e6),
        ("1G", 1e9),
        ("33m", 33e-3),
        ("4.7e3", 4700.0),
        ("0.5", 0.5),
    ] {
        let v = json(&format!("rc --r {text} --c 1u"));
        assert_eq!(v["r_ohm"].as_f64(), Some(want), "{text}");
    }
    for (text, want) in [
        ("100n", 100e-9),
        ("2u2", 2.2e-6),
        ("1µ", 1e-6),
        ("22p", 22e-12),
    ] {
        let v = json(&format!("rc --r 1k --c {text}"));
        assert_eq!(v["c_f"].as_f64(), Some(want), "{text}");
    }
}

#[test]
fn c7_missing_option() {
    refused("rc --r 1k", "error: calc rc needs --c or --f");
    refused("rc --c 1u", "error: calc rc needs --r or --f");
    refused("rc --f 50", "error: calc rc needs --r or --c");
    refused("rc", "error: calc rc needs two of --r, --c, --f");
    refused(
        "rc --r 1 --c 1 --f 1",
        "error: calc rc takes only two of --r, --c, --f",
    );
    refused("trace-width", "error: calc trace-width needs --current");
    refused("divider --vin 5", "error: calc divider needs --vout");
    refused("led --vs 5 --vf 2", "error: calc led needs --i");
    refused("via", "error: calc via needs --drill");
}

#[test]
fn c8_c11_values_must_be_positive() {
    for (line, option) in [
        ("trace-width --current -1", "--current"),
        ("trace-width --current 1 --delta-t 0", "--delta-t"),
        ("trace-width --current 1 --copper-um 0", "--copper-um"),
        ("via --drill 0", "--drill"),
        ("via --drill 1 --plating-um -25", "--plating-um"),
        ("rc --r 0 --c 1u", "--r"),
        ("led --vs 5 --vf 2 --i -10m", "--i"),
    ] {
        refused(line, &format!("error E1080: {option} must be > 0"));
    }
}

#[test]
fn c9_c10_voltages_in_the_wrong_order() {
    for line in ["divider --vin 3 --vout 5", "divider --vin 5 --vout 5"] {
        refused(line, "error E1081: --vout must be below --vin");
    }
    for line in ["led --vs 2 --vf 3 --i 10m", "led --vs 3 --vf 3 --i 10m"] {
        refused(line, "error E1082: --vs must be above --vf");
    }
}

#[test]
fn c12_unreadable_values() {
    for bad in [
        "4k7x", "k", "4.7k2", "1e3k", "1.k", ".5k", "abc", "inf", "nan", "1e999", "4kk", "-", "5V",
    ] {
        refused(
            &format!("rc --r {bad} --c 1u"),
            &format!("error: --r: cannot read value '{bad}'"),
        );
    }
}

#[test]
fn usage_errors_name_the_tool_and_the_option() {
    // TC-111-1: five tools more since LoHuWiKa#111.
    let tools = "trace-width, divider, rc, led, via, wire, awg, shunt, ripple, decap";
    refused("", &format!("error: calc needs a tool: {tools}"));
    refused(
        "impedance",
        &format!("error: unknown calc tool 'impedance' (tools: {tools})"),
    );
    refused("rc --inner", "error: unknown option '--inner' for calc rc");
    refused("rc --r", "error: option --r needs a value");
    refused(
        "divider --vin 5 --vout 3 --series E48",
        "error: --series needs E12, E24 or E96",
    );
    refused(
        "rc --r 1e300 --c 1e300",
        "error: calc rc: result out of range",
    );
}

#[test]
fn c13_c14_doc_links_and_help() {
    let (text, base) = repo_doc("docs/api/calc.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let broken = text.replace("(layout.md)", "(layouts.md)");
    assert_eq!(broken_links(&broken, &base), ["layouts.md"]);
    let help = cli(&["--help"]).out;
    for tool in ["trace-width", "divider", "rc", "led", "via"] {
        assert!(
            help.contains(&format!("  lohuwika calc {tool} --")),
            "{tool}"
        );
        assert!(text.contains(&format!("\n## `{tool}`\n")), "{tool}");
    }
}
