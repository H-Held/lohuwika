// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#105: conducted emissions, `lohuwika emi`, the artificial networks and the example.

use crate::support;

use std::f64::consts::{LN_10, PI, SQRT_2};
use std::fmt::Write as _;
use std::fs;

use serde_json::Value;
use support::{broken_links, cli, meas_value, repo_doc, Run, Scratch};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
const EXAMPLE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/emi-buck");

/// CSV of a run with the voltage `v(meas)` at `n` + 1 times up to `stop`.
fn table(stop: f64, n: usize, v: impl Fn(f64) -> f64) -> String {
    let mut text = "time,v(meas)\n".to_owned();
    for k in 0..=n {
        let t = stop * k as f64 / n as f64;
        writeln!(text, "{t:e},{:e}", v(t)).expect("text");
    }
    text
}

/// Sine of 1 MHz with this rms value over 10 us.
fn sine(rms: f64) -> String {
    table(10e-6, 4000, |t| {
        rms * SQRT_2 * lohuwika_math::sin(2.0 * PI * 1e6 * t)
    })
}

/// Pulses of 1 V and 100 ns every 1 ms, over 2 ms.
const PULSES: &str = "time,v(meas)\n0,0\n0.5e-3,0\n0.5e-3,1\n0.5001e-3,1\n0.5001e-3,0\n\
                      1.5e-3,0\n1.5e-3,1\n1.5001e-3,1\n1.5001e-3,0\n2e-3,0\n";

/// Runs `emi` with `--json` and returns the result too.
fn emi(dir: &mut Scratch, text: &str, more: &[&str]) -> (Run, Value) {
    let file = dir.write("r.csv", text);
    let json = dir.path("r.json").to_string_lossy().into_owned();
    let mut args = vec!["emi", &file, "--probe", "meas", "--json", &json];
    args.extend(more);
    let r = cli(&args);
    let v = fs::read_to_string(&json).expect("json");
    (r, serde_json::from_str(&v).expect("json"))
}

fn number(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or(f64::NAN)
}

/// `[peak, qp, avg]` at the frequency next to `f`.
fn levels(v: &Value, f: f64) -> [f64; 3] {
    let list = v["levels"].as_array().expect("levels");
    let off = |l: &Value| (number(l, "freq_hz") - f).abs();
    let l = list
        .iter()
        .min_by(|a, b| off(a).total_cmp(&off(b)))
        .expect("levels");
    ["peak_dbuv", "qp_dbuv", "avg_dbuv"].map(|k| number(l, k))
}

/// Impedance of an artificial network at its equipment side, from a current of 1 A.
fn impedance(part: &str, f: f64) -> f64 {
    let mut dir = Scratch::new();
    let stop = 60e-6_f64.max(20.0 / f);
    let from = stop - 2.0 / f;
    let step = 0.005 / f;
    let file = dir.write(
        "z.cir",
        &format!(
            "z\nV1 line 0 0\nX1 line eut meas 0 {part}\nI1 0 eut sin(0 1 {f})\n\
             .tran {step} {stop} 0 {step}\n.meas tran z pp v(eut) from={from} to={stop}\n.end\n"
        ),
    );
    let r = cli(&["run", "--record", "none", "--library", LIBRARY, &file]);
    assert_eq!(r.code, 0, "{}", r.err);
    meas_value(&r.err, "z") / 2.0
}

#[test]
fn c1_c11_c14_impedance_of_the_networks() {
    for f in [1e6, 3e6, 10e6, 30e6] {
        let z = impedance("generic_lisn_50uh", f);
        assert!((z - 50.0).abs() < 2.5, "{f}: {z}");
    }
    // 50 Ohm parallel to 50 uH: 3.135 Ohm at 10 kHz.
    let z = impedance("generic_lisn_50uh", 10e3);
    assert!((z / 3.135 - 1.0).abs() < 0.1, "{z}");
    // 50 Ohm parallel to 1 Ohm + 5 uH.
    let z = impedance("generic_lisn_5uh", 1e6);
    assert!((z / 26.2 - 1.0).abs() < 0.1, "{z}");
}

#[test]
fn c2_c4_detectors_agree_on_a_sine() {
    let mut dir = Scratch::new();
    let (r, v) = emi(&mut dir, &sine(1e-3), &["--period", "1u"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let [peak, qp, avg] = levels(&v, 1e6);
    assert!((peak - 60.0).abs() < 0.5, "{peak}");
    assert!((qp - peak).abs() < 0.5 && (avg - peak).abs() < 0.5);
    // Nothing beside the sine.
    assert!(levels(&v, 2e6)[0] < 0.0);
    assert!(r.out.contains("peak: no limit\n"), "{}", r.out);
}

/// CISPR 16-1-1, clause 4, table 3, band B: for the same reading, pulses of 1 kHz are 4.5 dB
/// weaker than those of 100 Hz, which read 6.6 dB below their peak: 2.1 dB. The standard itself
/// was not opened; how the second value is checked: `pulse_response_of_band_b` in `emi.rs` of
/// `lohuwika-core`.
#[test]
fn c3_quasi_peak_of_pulses() {
    let mut dir = Scratch::new();
    let (r, v) = emi(&mut dir, PULSES, &["--period", "1m"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let [peak, qp, avg] = levels(&v, 1e6);
    assert!((peak - qp - 2.1).abs() < 1.5, "{peak} {qp}");
    // Peak of the filter: 2 * 1 V * 100 ns * impulse bandwidth, here 9.58 kHz.
    let want = 20.0 * lohuwika_math::ln(2.0 * 100e-9 * 9.58e3 / SQRT_2 * 1e6) / LN_10;
    assert!((peak - want).abs() < 0.5, "{peak} {want}");
    // Mean of the envelope: one line of the spectrum, 2 * 1 V * 100 ns / 1 ms, or more.
    assert!(avg > 42.0 && avg < qp - 10.0, "{avg}");
}

#[test]
fn c5_c7_c16_limit_of_class_b() {
    let mut dir = Scratch::new();
    let png = dir.path("r.png").to_string_lossy().into_owned();
    // A square wave of 200 kHz: many lines in the band.
    let square = table(20e-6, 8000, |t| f64::from((t * 200e3).fract() < 0.5) * 0.02);
    let more = ["--period", "5u", "--limit", "cispr32-b", "--png", &png];
    let (r, v) = emi(&mut dir, &square, &more);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(r
        .out
        .contains("limit cispr32-b assumes generic_lisn_50uh\n"));
    assert!(!r.out.contains("generic_lisn_5uh"));
    let worst = v["worst_margins"].as_array().expect("list");
    assert_eq!(worst.len(), 10);
    let margins: Vec<f64> = worst.iter().map(|m| number(m, "margin_db")).collect();
    assert!(margins.windows(2).all(|w| w[0] <= w[1]), "{margins:?}");
    for m in worst {
        let f = number(m, "freq_hz");
        let below =
            10.0 * lohuwika_math::ln(f.min(500e3) / 150e3) / lohuwika_math::ln(500.0 / 150.0);
        let qp = if f > 5.000_01e6 { 60.0 } else { 66.0 - below };
        let limit = if m["detector"] == "qp" { qp } else { qp - 10.0 };
        assert!((number(m, "limit_dbuv") - limit).abs() < 0.01, "{m}");
        let margin = number(m, "limit_dbuv") - number(m, "level_dbuv");
        assert!((number(m, "margin_db") - margin).abs() < 0.011, "{m}");
    }
    let verdicts: Vec<(&str, &str)> = v["verdicts"]
        .as_array()
        .expect("list")
        .iter()
        .map(|d| {
            let text = |k: &str| d[k].as_str().unwrap_or_default();
            (text("detector"), text("result"))
        })
        .collect();
    assert_eq!(
        verdicts,
        [("peak", "no limit"), ("qp", "FAIL"), ("avg", "FAIL")]
    );
    // The image differs from the one without the limit.
    let with = fs::read(&png).expect("png");
    assert!(with.starts_with(b"\x89PNG\r\n\x1a\n"));
    let _ = emi(&mut dir, &square, &["--period", "5u", "--png", &png]);
    assert!(fs::read(&png).expect("png") != with);
}

#[test]
fn c6_c9_c10_errors() {
    let mut dir = Scratch::new();
    let file = dir.write("r.csv", &sine(1e-3));
    let run = |more: &[&str]| {
        let mut args = vec!["emi", file.as_str()];
        args.extend(more);
        let r = cli(&args);
        assert_eq!(r.out, "");
        (r.code, r.err)
    };
    let want = "error E1352: unknown limit 'foo'; use cispr32-a, cispr32-b, cispr25-5 or a file\n";
    let got = run(&["--probe", "meas", "--limit", "foo"]);
    assert_eq!(got, (2, want.to_owned()));
    let want =
        "error E1350: run length 0.00001 s too short for RBW 9 kHz; need at least 0.00045 s\n";
    assert_eq!(run(&["--probe", "meas"]), (1, want.to_owned()));
    let want = format!("error E1351: node 'nope' not in result '{file}'\n");
    assert_eq!(run(&["--probe", "nope"]), (1, want));
    let want = "error E1353: period 0.001 s is longer than the run of 0.00001 s\n";
    let got = run(&["--probe", "meas", "--period", "1m"]);
    assert_eq!(got, (1, want.to_owned()));
    let limit = dir.write("l.csv", "freq_hz,limit_dbuv,detector\n1e6,50,rms\n");
    let want =
        format!("error E1354: invalid limit file '{limit}':2: detector must be peak, qp or avg\n");
    let got = run(&["--probe", "meas", "--limit", &limit]);
    assert_eq!(got, (2, want));
}

/// 272: the shortest period that message and docs name is accepted, 1 % less is not.
#[test]
fn shortest_named_period_is_accepted() {
    let (docs, _) = repo_doc("docs/api/emi.md");
    assert!(docs.contains("33.4 ns to 50 ms"));
    let mut dir = Scratch::new();
    let square = table(
        1e-6,
        4000,
        |t| if t % 33.4e-9 < 16.7e-9 { 1e-3 } else { 0.0 },
    );
    for period in ["33.4n", "3.34e-8"] {
        let (r, v) = emi(&mut dir, &square, &["--period", period]);
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        assert_eq!(v["levels"].as_array().map(Vec::len), Some(1));
    }
    let file = dir.write("r.csv", &square);
    for period in ["33.066n", "33.3n"] {
        let r = cli(&["emi", &file, "--probe", "meas", "--period", period]);
        let shown = lohuwika_spice::expr::parse_spice_number(period).expect("number");
        let want = format!("error E1353: period {shown} s must be between 3.34e-8 s and 0.05 s\n");
        assert_eq!((r.code, r.out, r.err), (1, String::new(), want));
    }
}

#[test]
fn files_that_are_no_result() {
    let mut dir = Scratch::new();
    for (text, what) in [
        ("f,v(meas)\n", "not a LoHuWiKa table file"),
        ("time\n", ""),
        ("time,v(meas)\n0,0\n1,x\n", "line 3: no finite number"),
        ("time,v(meas)\n0,0\n1\n", "line 3: no finite number"),
        (
            "time,v(meas)\n1,0\n0,0\n",
            "line 3: the time falls; one run per file",
        ),
    ] {
        let file = dir.write("r.csv", text);
        let r = cli(&["emi", &file, "--probe", "meas"]);
        let want = if what.is_empty() {
            format!("error E1351: node 'meas' not in result '{file}'\n")
        } else {
            format!("error E1355: '{file}' is not a result of 'lohuwika run': {what}\n")
        };
        assert_eq!((r.code, r.err), (1, want));
    }
    let r = cli(&["emi", "no-such-file.csv", "--probe", "meas"]);
    assert_eq!(r.code, 1);
    let start = "lohuwika: error: cannot read 'no-such-file.csv': ";
    assert!(r.err.starts_with(start), "{}", r.err);
}

#[test]
fn wrong_command_lines() {
    for (args, want) in [
        (&["emi"][..], "emi needs a result file of 'run -o'"),
        (&["emi", "a"], "emi needs --probe <node>"),
        (&["emi", "a", "b"], "unexpected argument 'b'"),
        (&["emi", "a", "--rbw", "1"], "unknown option '--rbw'"),
        (&["emi", "a", "--probe"], "option --probe needs a value"),
        (
            &["emi", "a", "--period", "0"],
            "option --period needs a time above 0",
        ),
        (
            &["emi", "a", "--detector", "peak,rms"],
            "option --detector needs a list of peak, qp, avg",
        ),
        (&["emi", "a", "--json"], "option --json needs a value"),
        (&["emi", "a", "--png"], "option --png needs a value"),
    ] {
        let r = cli(args);
        let want = format!("lohuwika: error: {want}\nRun 'lohuwika --help' for usage.\n");
        assert_eq!((r.code, r.err), (2, want));
    }
}

#[test]
fn c12_c15_limit_of_class_5() {
    let mut dir = Scratch::new();
    // 1 MHz: limits 54, 41 and 34 dBuV. 14 dBuV are 20 dB below the lowest.
    let quiet = sine(1e-6 * lohuwika_math::powf(10.0, 14.0 / 20.0));
    let more = ["--period", "1u", "--limit", "cispr25-5"];
    let (r, v) = emi(&mut dir, &quiet, &more);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("limit cispr25-5 assumes generic_lisn_5uh\n"));
    for (d, margin) in [("peak", 40.0), ("qp", 27.0), ("avg", 20.0)] {
        let line = r.out.lines().find(|l| l.starts_with(&format!("{d}: ")));
        let line = line.expect("verdict");
        assert!(
            line.starts_with(&format!("{d}: PASS, worst margin ")),
            "{line}"
        );
        let all = v["verdicts"].as_array().expect("list");
        let own = all.iter().find(|x| x["detector"] == d).expect("verdict");
        assert!(
            (number(own, "worst_margin_db") - margin).abs() < 0.1,
            "{own}"
        );
    }
    // 6 dB above the average limit only.
    let loud = sine(1e-6 * lohuwika_math::powf(10.0, 40.0 / 20.0));
    let (r, _) = emi(&mut dir, &loud, &more);
    assert_eq!(r.code, 3);
    assert!(r.out.contains("qp: PASS, worst margin 1.0"), "{}", r.out);
    assert!(r.out.contains("avg: FAIL, worst margin -6.0"), "{}", r.out);
}

#[test]
fn own_limit_file_and_chosen_detectors() {
    let mut dir = Scratch::new();
    let limit = dir.write(
        "own.csv",
        "# network: my_network\nfreq_hz,limit_dbuv,detector\n1e6,59,peak\n2e6,59,peak\n",
    );
    let more = [
        "--period",
        "1u",
        "--limit",
        &limit,
        "--detector",
        "avg,peak",
    ];
    let (r, v) = emi(&mut dir, &sine(1e-3), &more);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(r
        .out
        .contains(&format!("limit {limit} assumes my_network\n")));
    assert!(r.out.contains("peak: FAIL, worst margin -1.0"), "{}", r.out);
    assert!(r.out.contains("avg: no limit\n") && !r.out.contains("qp"));
    assert!(v["levels"][0]["qp_dbuv"].is_null());
    assert_eq!(r.err, "");
}

#[test]
fn c17_short_run_has_no_quasi_peak() {
    let mut dir = Scratch::new();
    let more = ["--limit", "cispr32-b"];
    let wave = table(3e-3, 60_000, |t| {
        1e-3 * SQRT_2 * lohuwika_math::sin(2.0 * PI * 1e6 * t)
    });
    let (r, v) = emi(&mut dir, &wave, &more);
    let notice = "notice: quasi-peak needs at least 1 s of signal; use --period <s>\n";
    assert_eq!(r.err, notice);
    assert!(r.out.contains("qp: not available\n"), "{}", r.out);
    // Straight lines between 20 points per period: 0.07 dB below the sine.
    let [peak, qp, avg] = levels(&v, 1e6);
    assert!(
        (peak - 60.0).abs() < 0.5 && (avg - 60.0).abs() < 0.5,
        "{peak} {avg}"
    );
    assert!(qp.is_nan());
    // The average line is broken, quasi-peak gives no verdict.
    assert_eq!(r.code, 3);
    assert!(r.out.contains("avg: FAIL, worst margin -1"), "{}", r.out);
}

/// Worst margin of a netlist of the example against CISPR 25 class 5.
fn worst_margin(netlist: &str) -> f64 {
    let dir = Scratch::new();
    let path = |name: &str| dir.path(name).to_string_lossy().into_owned();
    let (csv, json) = (path("e.bin"), path("e.json"));
    let r = cli(&[
        "run",
        "--library",
        LIBRARY,
        "--format",
        "bin",
        "-o",
        &csv,
        netlist,
    ]);
    // The check of the example may fail with a changed filter.
    assert!(r.code == 0 || r.code == 3, "{}", r.err);
    let r = cli(&[
        "emi",
        &csv,
        "--probe",
        "meas",
        "--period",
        "5u",
        "--limit",
        "cispr25-5",
        "--json",
        &json,
    ]);
    assert_eq!(r.err, "");
    let v: Value = serde_json::from_str(&fs::read_to_string(json).expect("json")).expect("json");
    number(&v["worst_margins"][0], "margin_db")
}

/// The check of the example: the filter improves the worst margin by 20 dB or more.
fn filter_works(with: f64, without: f64) -> bool {
    with - without >= 20.0
}

mod speed_medium {
    use super::*;

    #[test]
    fn c8_c13_filter_of_the_example() {
        let without = worst_margin(&format!("{EXAMPLE}/no-filter.cir"));
        let with = worst_margin(&format!("{EXAMPLE}/circuit.cir"));
        assert!(filter_works(with, without), "{with} {without}");
        assert!(with > 0.0 && without < 0.0, "{with} {without}");

        // A copy with the choke of the filter shorted.
        let mut dir = Scratch::new();
        for name in ["converter.inc", "circuit.cir"] {
            let text = fs::read_to_string(format!("{EXAMPLE}/{name}")).expect("example");
            let text = text.replace("\nLf eut vin 10u\n", "\nRf eut vin 1m\n");
            dir.write(name, &text);
        }
        let copy = dir.path("circuit.cir");
        let text = fs::read_to_string(&copy).expect("copy");
        assert!(text.contains("Rf eut vin 1m") && !text.contains("Lf"));
        let shorted = worst_margin(&copy.to_string_lossy());
        assert!(!filter_works(shorted, without), "{shorted} {without}");
    }
}

#[test]
fn result_is_a_source_of_the_report() {
    let mut dir = Scratch::new();
    let project = dir.write("p.lohuwika.toml", "");
    let _ = emi(
        &mut dir,
        &sine(1e-3),
        &["--period", "1u", "--limit", "cispr32-b"],
    );
    let r = cli(&["report", &project, "--list-checks"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(
        r.out,
        "emi.meas.avg\tr.json\nemi.meas.peak\tr.json\nemi.meas.qp\tr.json\n"
    );
}

#[test]
fn docs_links() {
    let (text, base) = repo_doc("docs/api/emi.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let broken = broken_links("[x](no-such-file.md)", &base);
    assert_eq!(broken.len(), 1, "{broken:?}");
}
