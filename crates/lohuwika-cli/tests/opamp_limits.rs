// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#217: features `slew_limit` and `current_limit` of `generic_opamp`.

use crate::support;

use support::{broken_links, cli, repo_doc, Run, Scratch, ROOT};

const SUPPLY: &str = "VP vp 0 15\nVN vn 0 -15\n";

fn run(body: &str, library: &str) -> Run {
    let mut s = Scratch::new();
    let net = s.write("n.cir", &format!("t\n{SUPPLY}{body}\n.end\n"));
    let mut r = cli(&["run", "--library", library, &net]);
    r.err = r.err.replace(&net, "n.cir");
    r
}

fn shipped() -> String {
    format!("{ROOT}/library")
}

/// Column `name` of a waveform.
fn column(r: &Run, name: &str) -> Vec<f64> {
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let mut lines = r.out.lines();
    let head = lines.next().expect("header");
    let k = head.split(',').position(|n| n == name).expect("column");
    lines
        .map(|l| l.split(',').nth(k).expect("cell").parse().expect("number"))
        .collect()
}

/// `v(out)` of an operating point.
fn out(r: &Run) -> f64 {
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let line = r.out.lines().find_map(|l| l.strip_prefix("v(out),"));
    let value = line.and_then(|l| l.split(',').next()).expect("v(out)");
    value.parse().expect("number")
}

/// Buffer without a load, 10 V up at 5 us and down at 55 us.
fn buffer(settings: &str) -> Run {
    let body = format!(
        "VI in 0 PULSE(-5 5 5u 10n 10n 50u 200u)\n\
         X1 in out out vp vn generic_opamp {settings}\n.tran 50n 100u"
    );
    run(&body, &shipped())
}

/// Steepest slope of `v(out)` in V/s, up and down.
fn slopes(r: &Run) -> (f64, f64) {
    let (t, v) = (column(r, "time"), column(r, "v(out)"));
    let (mut up, mut down) = (0.0_f64, 0.0_f64);
    for k in 1..t.len() {
        let s = (v[k] - v[k - 1]) / (t[k] - t[k - 1]);
        (up, down) = (up.max(s), down.min(s));
    }
    (up, down)
}

/// C1: never faster than `slew_rate`, and exactly that fast on both ramps.
#[test]
fn c1_the_output_ramps_with_the_slew_rate() {
    for (settings, rate) in [
        ("+slew_limit", 0.5e6),
        ("+slew_limit slew_rate=2meg", 2e6),
        ("+slew_limit +current_limit", 0.5e6),
    ] {
        let r = buffer(settings);
        let (up, down) = slopes(&r);
        assert!(up <= 1.01 * rate && -down <= 1.01 * rate, "{up} {down}");
        // From -2 V to 2 V.
        let (t, v) = (column(&r, "time"), column(&r, "v(out)"));
        let ramp: Vec<usize> = (0..t.len())
            .filter(|&k| t[k] < 50e-6 && v[k].abs() < 2.0)
            .collect();
        let (a, b) = (ramp[0], ramp[ramp.len() - 1]);
        let slope = (v[b] - v[a]) / (t[b] - t[a]);
        assert!((slope / rate - 1.0).abs() < 0.02, "{settings}: {slope}");
        // Settled before the way back.
        let k = t.iter().position(|&t| t > 54e-6).expect("54 us");
        assert!((v[k] - 5.0).abs() < 1e-3, "{}", v[k]);
    }
}

/// C2: the limit comes from the feature.
#[test]
fn c2_without_the_feature_the_step_is_fast() {
    let (up, down) = slopes(&buffer(""));
    assert!(up > 5e6 && down < -5e6, "{up} {down}");
}

/// C3, C4: a shorted output, sourcing and sinking.
#[test]
fn c3_c4_a_shorted_output() {
    for (input, sign) in [("1", 1.0), ("-1", -1.0)] {
        let short = |settings: &str| {
            let body = format!(
                "VI in 0 {input}\nX1 in 0 out vp vn generic_opamp {settings}\n\
                 VS out 0 0\n.tran 1u 10u"
            );
            column(&run(&body, &shipped()), "i(vs)")
        };
        for i in short("+current_limit i_out_max=50m") {
            assert!((sign * i - 0.05).abs() < 0.0005, "{i}");
        }
        // (15 V - 1.5 V) / 50 Ohm.
        for i in short("") {
            assert!((sign * i - 0.27).abs() < 1e-6, "{i}");
        }
    }
}

/// R3: with a load the output is on the load line; below the limit nothing changes.
#[test]
fn the_load_line_and_the_operating_points() {
    let buffer = |load: &str, v: f64, settings: &str| {
        let body = format!(
            "VI in 0 {v}\nX1 in out out vp vn generic_opamp {settings}\nRL out 0 {load}\n.op"
        );
        out(&run(&body, &shipped()))
    };
    for settings in ["+current_limit", "+current_limit +slew_limit"] {
        for (load, v, want) in [
            ("100", 3.0, 3.0),
            ("100", 10.0, 4.0),
            ("100", -10.0, -4.0),
            ("1", 10.0, 0.04),
            ("10k", 10.0, 10.0),
        ] {
            let got = buffer(load, v, settings);
            assert!((got - want).abs() < 1e-3, "{settings} {load} {v}: {got}");
        }
    }
    // Without the current limit 10 V at 100 Ohm end at the supply limit: 13.5 V * 100 / 150.
    for settings in ["", "+slew_limit"] {
        assert!((buffer("100", 10.0, settings) - 9.0).abs() < 1e-3);
    }
}

/// The output leaves saturation at once, with the slew limit at the slew rate.
#[test]
fn recovery_from_saturation_at_the_slew_rate() {
    let gain_10 = |settings: &str| {
        let body = format!(
            "VI in 0 PULSE(2 1 100u 10n 10n 1 2)\nX1 in m out vp vn generic_opamp {settings}\n\
             R1 m 0 1k\nR2 out m 9k\n.tran 100n 120u"
        );
        let r = run(&body, &shipped());
        *column(&r, "v(out)").last().expect("row")
    };
    // 13.4 V to 10 V take 7 us at 0.5 V/us.
    assert!((gain_10("+slew_limit") - 10.0).abs() < 0.01);
    // TC-150-1: the pole stops at the output limits now (LoHuWiKa#150); before, the output was
    // still above 13 V here. `signal_state_limit.rs` checks that case on a copy without limits.
    assert!((gain_10("") - 10.0).abs() < 0.01);
}

/// C6 and the other values out of range, on the instance.
#[test]
fn c6_values_out_of_range() {
    for (settings, text) in [
        (
            "+slew_limit slew_rate=0",
            "n.cir:4:1: error[E0202]: parameter 'slew_rate' = 0 outside [1, inf]\n",
        ),
        (
            "+current_limit i_out_max=0",
            "n.cir:4:1: error[E0202]: parameter 'i_out_max' = 0 outside [1e-09, inf]\n",
        ),
        (
            "+current_limit r_out=0",
            "error[E0211]: x1.rdrive: resistor must be positive finite\n",
        ),
    ] {
        let body = format!("X1 vp out out vp vn generic_opamp {settings}\n.op");
        let r = run(&body, &shipped());
        assert_eq!(r.code, 1);
        assert!(r.err.ends_with(text), "{}", r.err);
        assert!(r.out.is_empty());
    }
}

/// C7, C8: part text and doc page.
#[test]
fn c7_c8_docs_name_the_features() {
    let part = std::fs::read_to_string(format!("{ROOT}/library/parts/generic_opamp.toml"));
    let part = part.expect("part file");
    let missing = part.split("Not modelled:").nth(1).expect("list");
    let missing = missing.split("\"\"\"").next().expect("end of the text");
    assert!(missing.contains("input offset"));
    assert!(!missing.contains("slew") && !missing.contains("output"));
    let (text, base) = repo_doc("docs/api/library.md");
    for word in ["slew_limit", "slew_rate", "current_limit", "i_out_max"] {
        assert!(text.contains(word), "{word}");
    }
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let broken = format!("{text}\n[x](no-such-page.md)\n");
    assert_eq!(broken_links(&broken, &base), ["no-such-page.md"]);
}
