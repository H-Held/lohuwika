// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#111: `lohuwika calc wire|awg|shunt|ripple|decap`. Expected values: calculated by hand
//! from the formulas in `docs/api/calc.md`, AWG areas from the table of ASTM B258.

use crate::support;

use serde_json::Value;
use support::{broken_links, cli, repo_doc, Run};

fn calc(line: &str) -> Run {
    let mut args = vec!["calc"];
    args.extend(line.split_whitespace());
    cli(&args)
}

fn json(line: &str) -> Value {
    let r = calc(&format!("{line} --json"));
    assert_eq!((r.code, r.err.as_str()), (0, ""), "{line}");
    serde_json::from_str(&r.out).expect("JSON")
}

fn near(v: &Value, key: &str, want: f64, rel: f64) {
    let got = v[key].as_f64().unwrap_or_else(|| panic!("{key} in {v}"));
    assert!(
        (got - want).abs() <= rel * want.abs(),
        "{key}: {got}, want {want}"
    );
}

/// Exit 2, nothing on standard output, exactly `error` and the hint.
fn refused(line: &str, error: &str) {
    let r = calc(line);
    let text = format!("lohuwika: {error}\nRun 'lohuwika --help' for usage.\n");
    assert_eq!((r.code, r.err, r.out), (2, text, String::new()), "{line}");
}

const C1: &str = "wire --current 10 --length 5 --max-drop 3% --voltage 12 --round-trip";

#[test]
fn c1_wire_by_voltage_drop() {
    let v = json(C1);
    assert_eq!((&v["area_mm2"], &v["awg"]), (&6.0.into(), &"10".into()));
    near(&v, "drop_v", 10.0 * 0.017_241 * 10.0 / 6.0, 1e-12);
    near(&v, "drop_percent", 2.394_583_333, 1e-9);
    near(&v, "p_w", 2.8735, 1e-12);
    near(&v, "awg_drop_v", 0.3277, 1e-3);
    let text = calc(C1).out;
    assert!(text.contains("  checked                voltage drop only, not heating\n"));
    // One way only: half the drop, 4 mm2 -> 2.5 gives 0.345 V.
    let v = json(C1.trim_end_matches(" --round-trip"));
    assert_eq!(v["area_mm2"], 2.5);
}

#[test]
fn wire_material_temperature_and_default_drop() {
    // Aluminium at 75 C: 0.02826 * (1 + 0.00403 * 55) = 0.0345238; 0.36 V needs 9.59 mm2.
    let v = json("wire --current 10 --length 10 --voltage 12 --material al --temp 75");
    assert_eq!(
        (&v["area_mm2"], &v["material"]),
        (&10.0.into(), &"al".into())
    );
    near(&v, "max_drop_v", 0.36, 1e-12);
    near(&v, "drop_v", 0.345_238_29, 1e-7);
    // Colder than 20 C: less resistance.
    near(
        &json("wire --current 1 --length 100 --max-drop 1.5 --temp -20"),
        "drop_v",
        1.724_1 * (1.0 - 0.00393 * 40.0),
        1e-12,
    );
    // A drop that a size meets exactly: this size, not the next one.
    let v = json("wire --current 1 --length 1 --max-drop 0.017241");
    assert_eq!(v["area_mm2"], 1.0);
    // 4/0 has 107.2 mm2, no AWG size is thicker.
    let v = json("wire --current 200 --length 10 --max-drop 0.2");
    assert_eq!((&v["area_mm2"], &v["awg"]), (&185.0.into(), &"none".into()));
    assert!(v.get("awg_area_mm2").is_none());
}

#[test]
fn c2_c3_drop_that_cannot_be_met() {
    let r = calc("wire --current 1000 --length 100 --max-drop 0.1");
    let text =
        "lohuwika: error E1390: no standard cross-section up to 240 mm² meets the drop of 0.1 V\n";
    assert_eq!((r.code, r.err.as_str(), r.out.as_str()), (1, text, ""));
    // 3 % of 10 V in the message without round-off.
    let r = calc("wire --current 1000 --length 100 --voltage 10");
    assert!(r.err.ends_with("meets the drop of 0.3 V\n"), "{}", r.err);
    refused(
        "wire --current 1 --length 1 --max-drop 3%",
        "error E1391: --max-drop in % needs --voltage",
    );
}

#[test]
fn c4_awg_both_ways() {
    let v = json("awg --awg 12");
    near(&v, "area_mm2", 3.309, 1e-3);
    near(&v, "diameter_mm", 2.053, 1e-3);
    near(&v, "r_ohm_per_m", 5.211e-3, 1e-3);
    near(&json("awg --awg 4/0"), "diameter_mm", 11.684, 1e-3);
    near(&json("awg --awg 40"), "diameter_mm", 0.0799, 1e-3);
    assert_eq!(json("awg --awg 0")["awg"], "1/0");
    for (area, awg) in [
        ("3.31", "12"),
        ("1.5", "15"),
        ("107", "4/0"),
        ("300", "none"),
        ("0.001", "none"),
    ] {
        let v = json(&format!("awg --mm2 {area}"));
        assert_eq!(v["awg"], awg, "{area}");
        assert_eq!(v["area_mm2"].as_f64(), area.parse().ok(), "{area}");
    }
}

#[test]
fn c6_shunt() {
    let v = json("shunt --current 10 --range 50m");
    near(&v, "r_exact_ohm", 5e-3, 1e-12);
    near(&v, "p_w", 0.5, 1e-12);
    near(&v, "rating_w", 1.0, 1e-12);
    // E24 below 5 mOhm: the voltage stays inside the range.
    near(&v, "r_ohm", 4.7e-3, 1e-12);
    near(&v, "v_v", 47e-3, 1e-12);
    let v = json("shunt --current 5 --range 50m --power-margin 3 --series E12");
    near(&v, "r_ohm", 10e-3, 1e-12);
    near(&v, "rating_w", 0.75, 1e-12);
}

#[test]
fn c8_ripple_and_inductance() {
    let v = json("ripple --vin 12 --vout 5 --f 500k --l 10u");
    near(&v, "ripple_a", 7.0 / 12.0, 1e-12);
    near(&v, "duty", 5.0 / 12.0, 1e-12);
    let out = calc("ripple --vin 12 --vout 5 --f 500k --l 10u").out;
    assert!(out.contains("  duty cycle             0.4167\n"), "{out}");
    let v = json("ripple --vin 12 --vout 5 --f 500k --ripple 0.5");
    near(&v, "l_h", 35.0 / 3.0 * 1e-6, 1e-12);
}

#[test]
fn c9_buck_only_lowers() {
    for line in ["--vin 5 --vout 12", "--vin 5 --vout 5"] {
        refused(
            &format!("ripple {line} --f 500k --l 10u"),
            "error E1392: buck needs --vout below --vin",
        );
    }
}

#[test]
fn c10_decoupling() {
    let v = json("decap --i-step 1 --dv 50m --t 1u");
    near(&v, "c_f", 20e-6, 1e-12);
    assert!(v.get("resonance").is_none());
    // 1 nH and 20 uF: 1 / (2 pi sqrt(2e-14)) = 1.125395 MHz.
    let line = "decap --i-step 1 --dv 50m --t 1u --esl 1n --f-max";
    let v = json(&format!("{line} 10M"));
    near(&v, "f_res_hz", 1.125_395e6, 1e-6);
    assert_eq!(v["resonance"], "below f-max");
    assert_eq!(json(&format!("{line} 1M"))["resonance"], "at least f-max");
}

#[test]
fn c5_c7_c11_values_must_be_positive() {
    for (line, option) in [
        ("awg --mm2 0", "--mm2"),
        ("shunt --current -1 --range 50m", "--current"),
        ("decap --i-step 1 --dv 0 --t 1u", "--dv"),
        ("wire --current 1 --length 0 --max-drop 1", "--length"),
        ("wire --current 1 --length 1 --max-drop 0", "--max-drop"),
        (
            "wire --current 1 --length 1 --max-drop -3% --voltage 5",
            "--max-drop",
        ),
        ("ripple --vin 12 --vout 5 --f 0 --l 1u", "--f"),
    ] {
        refused(line, &format!("error E1080: {option} must be > 0"));
    }
}

#[test]
fn wrong_options_name_the_tool() {
    let temp = "error: --temp needs a value from -50 to 200";
    for (line, error) in [
        (
            "wire --current 1 --length 1",
            "error: calc wire needs --max-drop or --voltage",
        ),
        (
            "wire --length 1 --max-drop 1",
            "error: calc wire needs --current",
        ),
        (
            "wire --current 1 --length 1 --max-drop %",
            "error: --max-drop: cannot read value '%'",
        ),
        (
            "wire --current 1 --length 1 --max-drop 1 --material ag",
            "error: --material needs cu or al",
        ),
        ("wire --current 1 --length 1 --max-drop 1 --temp 201", temp),
        ("wire --current 1 --length 1 --max-drop 1 --temp hot", temp),
        ("awg", "error: calc awg needs --awg or --mm2"),
        (
            "awg --awg 12 --mm2 1",
            "error: calc awg takes only one of --awg, --mm2",
        ),
        (
            "awg --awg 41",
            "error: --awg needs a size from 4/0 to 40, got '41'",
        ),
        (
            "awg --awg 5/0",
            "error: --awg needs a size from 4/0 to 40, got '5/0'",
        ),
        (
            "shunt --current 1 --range 1 --power-margin 0.9",
            "error: --power-margin must be at least 1",
        ),
        (
            "ripple --vin 12 --vout 5 --f 1k",
            "error: calc ripple needs --l or --ripple",
        ),
        (
            "ripple --vin 12 --vout 5 --f 1k --l 1u --ripple 1",
            "error: calc ripple takes only one of --l, --ripple",
        ),
        (
            "decap --i-step 1 --dv 1 --t 1 --f-max 1M",
            "error: calc decap needs --esl with --f-max",
        ),
        (
            "decap --i-step 1 --dv 1 --t 1 --esl 1n",
            "error: calc decap needs --f-max with --esl",
        ),
    ] {
        refused(line, error);
    }
}

#[test]
fn c12_json_has_the_values_of_the_text() {
    for line in [
        C1,
        "awg --awg 12",
        "shunt --current 10 --range 50m",
        "ripple --vin 12 --vout 5 --f 500k --l 10u",
        "decap --i-step 1 --dv 50m --t 1u --f-max 10M --esl 1n",
    ] {
        let v = json(line);
        let tool = line.split(' ').next().expect("tool");
        assert_eq!(v["tool"], tool);
        // One text line per key, after the title.
        let text = calc(line).out;
        let keys = v.as_object().expect("object").len();
        assert_eq!(text.lines().count(), keys, "{text}");
    }
    assert!(calc(C1).out.contains("  voltage drop           287.4 mV\n"));
}

#[test]
fn c13_doc_links_and_help() {
    let (text, base) = repo_doc("docs/api/calc.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let broken = format!("{text}\n[x](no-such-page.md)\n");
    assert_eq!(broken_links(&broken, &base), ["no-such-page.md"]);
    let help = cli(&["--help"]).out;
    for tool in ["wire", "awg", "shunt", "ripple", "decap"] {
        assert!(
            help.contains(&format!("  lohuwika calc {tool} --")),
            "{tool}"
        );
        assert!(text.contains(&format!("\n## `{tool}`\n")), "{tool}");
    }
}
