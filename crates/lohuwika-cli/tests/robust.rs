// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#100: `lohuwika robust` (eval C1 to C14).

use crate::support;

use std::fs;

use serde_json::Value;
use support::{cli, validate_schema, Scratch, ROOT};

const SCHEMA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../docs/api/robust.schema.json"
);

/// 10 V divider, R1 = R2 = 10 kΩ, check 4.5 V to 5.5 V.
const DIVIDER: &str = "* 10 V divider
V1 in 0 10
R1 in out 10k
R2 out 0 10k
.tran 1u 10u
.meas tran vout avg v(out)
.check vout min=4.5 max=5.5
.end
";

/// NPN switch: Q1 has three pins.
const BJT: &str = "* npn switch
V1 vcc 0 5
R1 vcc c 1k
R2 vcc b 100k
Q1 c b 0 qn
.model qn npn bf=100
.tran 1u 10u
.meas tran vc avg v(c)
.check vc max=4.9
.end
";

/// Square root stage: `sqrt(6 - v(x))` has no real value once x rises above 6 V, so a
/// short of R1 or an open of R2 gives a NaN in the matrix (no convergence).
const SQRT: &str = "* square root stage
V1 in 0 10
R1 in x 10k
R2 x 0 10k
B1 out 0 V=sqrt(6-v(x))
R3 out 0 1k
.tran 1u 10u
.meas tran vx avg v(x)
.check vx min=4.5 max=5.5
.end
";

fn robust(s: &mut Scratch, netlist: &str, extra: &[&str]) -> support::Run {
    let path = s.write("t.cir", netlist);
    let mut args = vec!["robust", path.as_str()];
    args.extend_from_slice(extra);
    cli(&args)
}

/// Result column of the table rows, by `part fault` label.
fn rows(out: &str) -> Vec<(String, String)> {
    out.lines()
        .take_while(|l| !l.is_empty())
        .skip(1)
        .map(|l| {
            let c: Vec<&str> = l.split(" | ").map(str::trim).collect();
            (format!("{} {}", c[0], c[1]), c[2].to_owned())
        })
        .collect()
}

fn read_json(path: &std::path::Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).expect("JSON file")).expect("JSON")
}

fn schema() -> Value {
    serde_json::from_str(&fs::read_to_string(SCHEMA).expect("schema")).expect("schema JSON")
}

#[test]
fn c1_open_and_short_of_both_resistors_break_the_check() {
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        rows(&r.out),
        [
            ("- baseline", "pass"),
            ("R1 open", "breaks: vout"),
            ("R1 short", "breaks: vout"),
            ("R2 open", "breaks: vout"),
            ("R2 short", "breaks: vout"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    assert!(r
        .out
        .ends_with("robust: 4 faults, 4 break at least one check\n"));
}

#[test]
fn c2_drift_of_5_percent_breaks_nothing() {
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &["--faults", "drift", "--drift", "5"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        rows(&r.out),
        [
            ("- baseline", "pass"),
            ("R1 drift +5%", "pass"),
            ("R1 drift -5%", "pass"),
            ("R2 drift +5%", "pass"),
            ("R2 drift -5%", "pass"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    assert!(r
        .out
        .ends_with("robust: 4 faults, 0 break at least one check\n"));
}

#[test]
fn drift_of_60_percent_breaks_the_check() {
    // 10 V * 16k / (4k + 16k) = 8 V: out of 4.5 V to 5.5 V.
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &["--faults", "drift", "--drift", "60"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r
        .out
        .ends_with("robust: 4 faults, 4 break at least one check\n"));
}

#[test]
fn named_source_gets_faults() {
    let mut s = Scratch::new();
    let r = robust(
        &mut s,
        DIVIDER,
        &["--parts", "v1", "--faults", "short,drift"],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        rows(&r.out),
        [
            ("- baseline", "pass"),
            ("V1 short", "breaks: vout"),
            ("V1 drift +20%", "breaks: vout"),
            ("V1 drift -20%", "breaks: vout"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
}

/// LoHuWiKa#127 R1: `--drift 7` shows `7%` (not `7.000000000000001%`) in the table and the
/// JSON; `--drift 5.5` shows `5.5%`.
#[test]
fn drift_label_shows_the_percentage_as_given() {
    let mut s = Scratch::new();
    let json = s.path("r.json");
    let path = json.to_str().expect("path").to_owned();
    for (d, up, down) in [("7", "+7%", "-7%"), ("5.5", "+5.5%", "-5.5%")] {
        let r = robust(
            &mut s,
            DIVIDER,
            &[
                "--parts", "r1", "--faults", "drift", "--drift", d, "--json", &path,
            ],
        );
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(
            rows(&r.out),
            [
                ("- baseline".to_owned(), "pass".to_owned()),
                (format!("R1 drift {up}"), "pass".to_owned()),
                (format!("R1 drift {down}"), "pass".to_owned()),
            ]
        );
        let v = read_json(&json);
        assert_eq!(v["variants"][0]["detail"], up);
        assert_eq!(v["variants"][1]["detail"], down);
    }
    let _ = fs::remove_file(&json);
}

/// LoHuWiKa#127 R2: drift of a mains source with harmonics runs both variants (was E1341
/// `harmonic order 3.6 must be an integer`); only the rms is scaled.
#[test]
fn drift_of_mains_with_harmonics_scales_the_rms() {
    let netlist = "* mains into 1k
V1 in 0 mains(rms=230 f=50 harm=(3 5 0))
R1 in 0 1k
.tran 20u 40m
.meas tran vrms rms v(in)
.check vrms min=225 max=235
.end
";
    let mut s = Scratch::new();
    let json = s.path("m.json");
    let r = robust(
        &mut s,
        netlist,
        &[
            "--parts",
            "v1",
            "--faults",
            "drift",
            "--json",
            json.to_str().expect("path"),
        ],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(
        rows(&r.out),
        [
            ("- baseline", "pass"),
            ("V1 drift +20%", "breaks: vrms"),
            ("V1 drift -20%", "breaks: vrms"),
        ]
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
    );
    let v = read_json(&json);
    let _ = fs::remove_file(&json);
    // rms of the fundamental plus 5 % third harmonic: 230 * sqrt(1 + 0.05^2).
    let base = v["baseline"]["measurements"][0]["value"]
        .as_f64()
        .expect("value");
    for (k, f) in [(0, 1.2), (1, 0.8)] {
        assert_eq!(v["variants"][k]["error"], Value::Null);
        let x = v["variants"][k]["measurements"][0]["value"]
            .as_f64()
            .expect("value");
        assert!((x / base - f).abs() < 1e-6, "{k}: {x} / {base}");
    }
}

#[test]
fn c3_drift_out_of_range_is_e1313() {
    let mut s = Scratch::new();
    for d in ["0", "100", "-5", "150", "x", ""] {
        let r = robust(&mut s, DIVIDER, &["--drift", d]);
        assert_eq!(r.code, 2, "--drift {d}");
        assert_eq!(
            r.err,
            "lohuwika: error E1313: --drift must be > 0 and < 100\nRun 'lohuwika --help' for usage.\n"
        );
        assert!(r.out.is_empty());
    }
}

#[test]
fn c4_unknown_part_is_e1312() {
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &["--parts", "R1,R9"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error E1312: unknown part 'R9'\nRun 'lohuwika --help' for usage.\n"
    );
    assert!(r.out.is_empty());
}

#[test]
fn parts_limits_the_faults() {
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &["--parts", "r2"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r
        .out
        .ends_with("robust: 2 faults, 2 break at least one check\n"));
}

#[test]
fn c5_netlist_without_check_is_e1310() {
    let mut s = Scratch::new();
    let text = DIVIDER.replace(".check vout min=4.5 max=5.5\n", "");
    let r = robust(&mut s, &text, &[]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .ends_with("error E1310: robust needs at least one .check in the netlist\n"),
        "{}",
        r.err
    );
    assert!(r.out.is_empty());
}

#[test]
fn c6_failing_baseline_is_e1311() {
    let mut s = Scratch::new();
    let text = DIVIDER.replace("min=4.5 max=5.5", "min=1 max=2");
    let r = robust(&mut s, &text, &[]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.ends_with(
            "error E1311: baseline run fails check 'vout'; fix it before the robustness test\n"
        ),
        "{}",
        r.err
    );
    assert!(r.out.is_empty());
}

#[test]
fn c7_json_is_valid_and_summary_printed() {
    let mut s = Scratch::new();
    let json = s.path("r.json");
    let r = robust(&mut s, DIVIDER, &["--json", json.to_str().expect("path")]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r
        .out
        .ends_with("robust: 4 faults, 4 break at least one check\n"));
    let v = read_json(&json);
    let _ = fs::remove_file(&json);
    assert_eq!(validate_schema(&schema(), &v), Vec::<String>::new());
    assert_eq!(v["summary"]["faults"], 4);
    assert_eq!(v["summary"]["breaking"], 4);
    assert_eq!(v["variants"][0]["part"], "R1");
    assert_eq!(v["variants"][0]["fault"], "open");
    assert_eq!(v["variants"][0]["failed_checks"][0], "vout");
    assert_eq!(v["parts"][1]["part"], "R2");
    assert_eq!(v["parts"][1]["breaking"], 2);
    let base = v["baseline"]["measurements"][0]["value"]
        .as_f64()
        .expect("value");
    assert!((base - 5.0).abs() < 1e-6, "{base}");
}

#[test]
fn c8_schema_rejects_a_missing_required_field() {
    let mut s = Scratch::new();
    let json = s.path("r.json");
    let r = robust(&mut s, DIVIDER, &["--json", json.to_str().expect("path")]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v = read_json(&json);
    let _ = fs::remove_file(&json);
    let mut bad = v.clone();
    bad.as_object_mut().expect("object").remove("summary");
    assert_eq!(
        validate_schema(&schema(), &bad),
        ["$: required 'summary' missing"]
    );
    let mut bad = v.clone();
    bad["variants"][2]
        .as_object_mut()
        .expect("variant")
        .remove("failed_checks");
    assert_eq!(
        validate_schema(&schema(), &bad),
        ["$.variants[2]: required 'failed_checks' missing"]
    );
    let mut bad = v;
    bad["variants"][0]["result"] = Value::from("maybe");
    assert_eq!(validate_schema(&schema(), &bad).len(), 1);
}

#[test]
fn c9_variant_without_convergence_breaks_and_run_continues() {
    let mut s = Scratch::new();
    let json = s.path("r.json");
    let r = robust(&mut s, SQRT, &["--json", json.to_str().expect("path")]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v = read_json(&json);
    let _ = fs::remove_file(&json);
    let variants = v["variants"].as_array().expect("variants");
    let label = |x: &Value| {
        format!(
            "{} {}",
            x["part"].as_str().expect("part"),
            x["fault"].as_str().expect("fault")
        )
    };
    let failed: Vec<String> = variants
        .iter()
        .filter(|x| !x["error"].is_null())
        .map(label)
        .collect();
    assert_eq!(failed, ["R1 short", "R2 open"]);
    for x in variants.iter().filter(|x| !x["error"].is_null()) {
        assert_eq!(x["result"], "breaks");
        assert_eq!(x["error"]["code"], "E1013");
        assert!(x["error"]["message"]
            .as_str()
            .expect("message")
            .starts_with("simulation failed: MNA has NaN or infinite coefficients"));
        assert!(x["measurements"].as_array().expect("array").is_empty());
    }
    // The run went on after the failures: all 8 variants have a result.
    assert_eq!(variants.len(), 8);
    assert_eq!(
        rows(&r.out)[2],
        (
            "R1 short".to_owned(),
            "breaks: no convergence (E1013: simulation failed: MNA has NaN or infinite coefficients (t=0 s, dt=9.54e-14 s))".to_owned()
        )
    );
    assert!(r
        .out
        .ends_with("robust: 8 faults, 4 break at least one check\n"));
}

#[test]
fn c10_json_is_the_same_for_1_and_8_threads() {
    let mut s = Scratch::new();
    let path = s.write("t.cir", BJT);
    let mut texts = Vec::new();
    for t in ["1", "8"] {
        let json = s.path(&format!("r{t}.json"));
        let r = cli(&[
            "robust",
            &path,
            "--faults",
            "open,short,drift",
            "--threads",
            t,
            "--json",
            json.to_str().expect("path"),
        ]);
        assert_eq!(r.code, 0, "{}", r.err);
        texts.push((r.out, fs::read(&json).expect("JSON")));
        let _ = fs::remove_file(&json);
    }
    assert_eq!(texts[0], texts[1]);
}

#[test]
fn c11_zero_threads_is_e1314() {
    let mut s = Scratch::new();
    for t in ["0", "-1", "two"] {
        let r = robust(&mut s, DIVIDER, &["--threads", t]);
        assert_eq!(r.code, 2, "--threads {t}");
        assert_eq!(
            r.err,
            "lohuwika: error E1314: --threads must be a whole number of at least 1\nRun 'lohuwika --help' for usage.\n"
        );
    }
}

#[test]
fn c12_three_pin_part_has_three_shorts() {
    let mut s = Scratch::new();
    let r = robust(&mut s, BJT, &["--parts", "Q1", "--faults", "short"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let labels: Vec<String> = rows(&r.out).into_iter().map(|(l, _)| l).collect();
    assert_eq!(
        labels,
        [
            "- baseline",
            "Q1 short pins 1-2",
            "Q1 short pins 1-3",
            "Q1 short pins 2-3"
        ]
    );
    assert!(r.out.contains("robust: 3 faults, "));
}

#[test]
fn c13_baseline_is_the_first_row() {
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &[]);
    let mut lines = r.out.lines();
    assert_eq!(lines.next(), Some("part | fault    | result"));
    assert_eq!(lines.next(), Some("-    | baseline | pass"));
    assert_eq!(lines.next(), Some("R1   | open     | breaks: vout"));
}

#[test]
fn c14_converging_variant_is_not_marked_no_convergence() {
    let mut s = Scratch::new();
    let json = s.path("r.json");
    let r = robust(&mut s, DIVIDER, &["--json", json.to_str().expect("path")]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v = read_json(&json);
    let _ = fs::remove_file(&json);
    for x in v["variants"].as_array().expect("variants") {
        assert!(x["error"].is_null(), "{x}");
    }
    assert!(!r.out.contains("no convergence"));
}

#[test]
fn unknown_fault_and_usage_errors() {
    let mut s = Scratch::new();
    let r = robust(&mut s, DIVIDER, &["--faults", "open,melt"]);
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error E1315: unknown fault 'melt'; known: open, short, drift\nRun 'lohuwika --help' for usage.\n"
    );
    let r = cli(&["robust"]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            2,
            "lohuwika: error: robust needs a netlist file\nRun 'lohuwika --help' for usage.\n"
        )
    );
    let r = robust(&mut s, DIVIDER, &["--json"]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            2,
            "lohuwika: error: option --json needs a file name\nRun 'lohuwika --help' for usage.\n"
        )
    );
    let r = robust(&mut s, DIVIDER, &["--fast"]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (
            2,
            "lohuwika: error: unknown option '--fast'\nRun 'lohuwika --help' for usage.\n"
        )
    );
}

#[test]
fn missing_netlist_is_exit_1() {
    let r = cli(&["robust", "no-such-file.cir"]);
    assert_eq!(r.code, 1);
    assert_eq!(r.err, "lohuwika: error: cannot read 'no-such-file.cir'\n");
}

#[test]
fn rc_example_runs() {
    // RC low pass of examples/ with a drift that keeps its checks.
    let path = format!("{ROOT}/examples/rc-lowpass/circuit.cir");
    let r = cli(&["robust", &path, "--faults", "drift", "--drift", "1"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("robust: 4 faults, "), "{}", r.out);
}

/// No operating point: B1 turns off when its output is high. B2 has no real value when x
/// rises above 6 V.
const NO_OP: &str = "* no operating point
B1 b 0 V=v(c)>0.5 ? 0 : 1
R1 b c 1k
C1 c 0 1u
V1 in 0 10
R2 in x 10k
R3 x 0 10k
C2 x 0 1n
B2 out 0 V=sqrt(6-v(x))
R4 out 0 1k
.tran 1u 100u
.meas tran vx avg v(x) from=50u
.check vx min=4.5 max=5.5
.end
";

/// LoHuWiKa#159 C1: one warning per run, in the order of the table, for any `--threads`.
#[test]
fn t159_c1_warnings_name_the_run() {
    let mut s = Scratch::new();
    let warning = "warning: Operating point not found; transient starts from 0 V.";
    let want =
        |runs: &[&str]| -> String { runs.iter().map(|r| format!("{r}: {warning}\n")).collect() };
    for threads in ["1", "8"] {
        let args = ["--parts", "R2,R4", "--threads", threads];
        let r = robust(&mut s, NO_OP, &args);
        let runs = ["base", "R2 open", "R2 short", "R4 open", "R4 short"];
        assert_eq!((r.code, r.err), (0, want(&runs)));
        // The short of R2 fails after its warning.
        let short = rows(&r.out).into_iter().find(|(n, _)| n == "R2 short");
        let text = short.expect("row").1;
        assert!(text.starts_with("breaks: no convergence (E1013"), "{text}");
    }
    let args = ["--parts", "R4", "--faults", "drift", "--drift", "5"];
    let r = robust(&mut s, NO_OP, &args);
    assert_eq!(r.err, want(&["base", "R4 drift +5%", "R4 drift -5%"]));
    // A baseline that fails its check: warning first, then the error.
    let r = robust(&mut s, &NO_OP.replace("max=5.5", "max=4.6"), &[]);
    let rest = r.err.strip_prefix(&want(&["base"])).expect("warning");
    assert_eq!(r.code, 1);
    assert!(rest.contains("error E1311"), "{rest}");
}

/// LoHuWiKa#159 C2, C3: no warning, nothing on standard error.
#[test]
fn t159_c3_no_warning_is_silent() {
    let r = robust(&mut Scratch::new(), DIVIDER, &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// LoHuWiKa#300 C1, C2: `run` fails the checks of these netlists, a transient passes them.
/// `robust` refuses them, prints no result and writes no JSON file.
#[test]
fn t300_c1_c2_other_analyses_are_e1316() {
    let gain = "* gain\nV1 a 0 ac 1\nR1 a b 1k\nC1 b 0 10u\n.ac dec 20 1 100k\n\
                .meas ac gain max mag_db(b) from=1k to=2k\n.check gain min=-3\n.end\n";
    let sweep = "* sweep\nV1 a 0 5\nR1 a b 1k\nR2 b 0 1k\n.dc V1 0 5 1\n\
                 .meas dc g1 find v(b) at=1\n.check g1 min=2\n.end\n";
    let point = "* point\nV1 a 0 5\nR1 a 0 1k\n.op\n.end\n";
    for (netlist, run_code) in [(gain, 3), (sweep, 3), (point, 0)] {
        let mut s = Scratch::new();
        let file = s.write("t.cir", netlist);
        assert_eq!(cli(&["run", &file]).code, run_code);
        let json = std::path::Path::new(&file).with_file_name("never.json");
        let r = cli(&["robust", &file, "--json", &json.to_string_lossy()]);
        let want = format!("{file}: error E1316: robust needs a .tran analysis in the netlist\n");
        assert_eq!((r.code, r.out.as_str(), r.err), (1, "", want));
        assert!(!json.exists());
    }
}

/// LoHuWiKa#300: no analysis at all is the import error of `lohuwika run`, as before.
#[test]
fn t300_netlist_without_analysis() {
    let mut s = Scratch::new();
    let file = s.write("t.cir", &DIVIDER.replace(".tran 1u 10u\n", ""));
    let r = cli(&["robust", &file]);
    let run = cli(&["run", &file]);
    assert!(r.err.contains("no .tran directive"), "{}", r.err);
    assert_eq!((r.code, r.out.as_str(), r.err), (1, "", run.err));
}

/// LoHuWiKa#300 C3: the whole report of a `.tran` netlist, as in `docs/api/robust.md`.
#[test]
fn t300_c3_tran_netlist_keeps_its_report() {
    let r = robust(&mut Scratch::new(), DIVIDER, &[]);
    let want = "part | fault    | result\n\
                -    | baseline | pass\n\
                R1   | open     | breaks: vout\n\
                R1   | short    | breaks: vout\n\
                R2   | open     | breaks: vout\n\
                R2   | short    | breaks: vout\n\n\
                part | faults | breaking\n\
                R1   | 2      | 2\n\
                R2   | 2      | 2\n\
                robust: 4 faults, 4 break at least one check\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (0, want, ""));
}

/// LoHuWiKa#324 C1, C2: `run` fails step 2 of this netlist. `robust` sees no step, so it refuses
/// the netlist, prints no result and writes no JSON file. Without `.step` it runs as before.
#[test]
fn t324_c1_c2_steps_are_refused() {
    let net = "* robust and .step\nV1 in 0 pulse(0 5 0 1u 1u 1 2)\n.param r=1k\n\
               .step param r list 1k 100k\nR1 in out {r}\nC1 out 0 1u\n.tran 10u 10m\n\
               .meas tran vend find v(out) at=9m\n.check vend min=4.9 max=5.1\n.end\n";
    let step = ".step param r list 1k 100k\n";
    let mut s = Scratch::new();
    let file = s.write("t.cir", net);
    assert_eq!(cli(&["run", &file]).code, 3);
    let json = s.path("never.json");
    let mut refused = |net: &str, want: &str| {
        let file = s.write("t.cir", net);
        let r = cli(&["robust", &file, "--json", &json.to_string_lossy()]);
        let want = want.replace("<file>", &file);
        assert_eq!((r.code, r.out.as_str(), r.err), (1, "", want));
        assert!(!json.exists());
    };
    let used = "<file>: error: robust cannot be used with .step\n";
    refused(net, used);
    refused(&net.replace(step, ".STEP dec param r 1k 10k 2\n"), used);
    // Lines that `lohuwika run` refuses, with its text.
    refused(
        &net.replace(step, ".step param r list 1k x\n"),
        "<file>:4: error E1053: .step: 'x' is no number\n",
    );
    let temperature = "<file>:4: error E1053: .step: expected 'param <name> <start> <stop> <incr>', \
                       'param <name> list <values>' or 'dec|oct param <name> <start> <stop> <points>'\n";
    refused(&net.replace(step, ".step temp 0 50 10\n"), temperature);
    // Another analysis keeps the message of LoHuWiKa#300.
    refused(
        &net.replace(".tran 10u 10m\n", ".op\n").replace(
            ".meas tran vend find v(out) at=9m\n.check vend min=4.9 max=5.1\n",
            "",
        ),
        "<file>: error E1316: robust needs a .tran analysis in the netlist\n",
    );

    let file = s.write(
        "t.cir",
        &net.replace(step, "* .step param r list 1k 100k\n"),
    );
    let r = cli(&["robust", &file]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert!(r.out.contains("-    | baseline | pass\n"), "{}", r.out);
}

/// Transformer without load: 1 V at 1 mH, coupled with 0.9.
const TRANSFORMER: &str = "* transformer
V1 a 0 PULSE(0 1 0 1n 1n 1 2)
L1 a 0 1m
L2 b 0 1m
K1 L1 L2 0.9
R1 b 0 1meg
.options method=gear
.tran 10n 10u
.meas tran ip min i(V1)
.meas tran vb max v(b)
.check ip min=LIMIT
.check vb min=-1u
.end
";

/// LoHuWiKa#404 C1, C2: the coupling stays, so a short of the secondary is seen by the primary.
#[test]
fn t404_c1_c2_faults_of_coupled_inductors() {
    let mut s = Scratch::new();
    let result = |s: &mut Scratch, limit: &str, part: &str, fault: &str| {
        let net = TRANSFORMER.replace("LIMIT", limit);
        let r = robust(s, &net, &["--parts", part, "--faults", fault]);
        assert!(!r.out.contains("E1452"), "{}", r.out);
        let line = r.out.lines().find(|l| l.contains(&format!("| {fault}")));
        line.unwrap_or_else(|| panic!("{}{}", r.out, r.err))
            .to_owned()
    };
    // 1 V / (1 mH (1 - 0.81)) for 10 us is 52.6 mA, without the short 10 mA.
    assert!(result(&mut s, "-55m", "L2", "short").contains("pass"));
    assert!(result(&mut s, "-50m", "L2", "short").contains("breaks: ip"));
    // An open winding carries nothing and gives nothing to the other one.
    assert!(result(&mut s, "-11m", "L1", "open").contains("pass"));
    let net = TRANSFORMER
        .replace("LIMIT", "-11m")
        .replace("vb min=-1u", "vb min=0.5");
    let r = robust(&mut s, &net, &["--parts", "L1", "--faults", "open"]);
    assert!(
        r.out.contains("breaks: vb") && !r.out.contains("E1452"),
        "{}",
        r.out
    );
}
