// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#019: `run --progress=json`, the checks C1 to C20 of the ticket. The estimate of the
//! remaining time without waiting: unit tests in `src/progress.rs`.

mod support;

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use serde_json::{json, Value};
use support::{cli, Run, Scratch, ROOT};

const JSON: &str = "--progress=json";
const OFTEN: [&str; 3] = [JSON, "--progress-interval", "1m"];

fn circuit(name: &str) -> String {
    format!("{}/tests/data/steady/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(net: &str, args: &[&str]) -> Run {
    let mut all = vec!["run", net];
    all.extend(args);
    cli(&all)
}

/// Progress lines and the messages between them.
fn split(err: &str) -> (String, String) {
    let progress = |l: &&str| l.starts_with('{') && l.contains("\"event\":");
    let (lines, rest): (Vec<&str>, Vec<&str>) = err.split_inclusive('\n').partition(progress);
    (lines.concat(), rest.concat())
}

/// Every rule that holds for the lines of any run; the parsed lines, or the number of the first
/// wrong one and what is wrong.
fn checked(text: &str) -> Result<Vec<Value>, String> {
    let mut all: Vec<Value> = Vec::new();
    let count = text.lines().count();
    for (k, line) in text.lines().enumerate() {
        let wrong = |what: &str| Err(format!("line {}: {what}", k + 1));
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return wrong("no JSON");
        };
        let event = match k {
            0 => "start",
            _ if k + 1 == count => "done",
            _ => "progress",
        };
        if v["schema"] != 1 || v["event"] != event {
            return wrong("schema or event");
        }
        let cache =
            json!({"enabled": false, "hits": 0, "misses": 0, "recomputed": 0, "dropped": 0});
        if v["patterns"]["cache"] != cache {
            return wrong("cache");
        }
        if v["fraction"]
            .as_f64()
            .is_some_and(|f| !(0.0..=1.0).contains(&f))
        {
            return wrong("fraction");
        }
        for key in ["wall_s", "t", "steps", "rejected", "newton_iters"] {
            let before = all.last().and_then(|b| b[key].as_f64());
            if before.is_some() && v[key].as_f64() < before {
                return wrong(key);
            }
        }
        // R2: both limits.
        let known = event == "progress"
            && v["fraction"].as_f64() >= Some(0.01)
            && v["wall_s"].as_f64() >= Some(1.0);
        if v["eta_s"].is_number() != known || v["eta_quality"].is_string() != known {
            return wrong("eta_s");
        }
        all.push(v);
    }
    Ok(all)
}

/// The lines of a run, checked.
fn lines(r: &Run) -> Vec<Value> {
    let all = checked(&split(&r.err).0).unwrap_or_else(|e| panic!("{e}: {}", r.err));
    assert!(all.len() >= 2, "{}", r.err);
    all
}

fn usage(error: &str) -> String {
    format!("lohuwika: {error}\nRun 'lohuwika --help' for usage.\n")
}

#[test]
fn prog019_c01_c09_c11_c13_buck_with_pattern() {
    let mut args = OFTEN.to_vec();
    args.extend(["--steady", "v(out)"]);
    let r = run(&circuit("buck.cir"), &args);
    assert_eq!(r.code, 0, "{}", r.err);
    let all = lines(&r);
    assert!(all.len() >= 3, "{}", all.len());

    let (first, last) = (&all[0], &all[all.len() - 1]);
    assert_eq!(first["t_stop"], 2e-3);
    assert_eq!(
        (&first["nodes"], &first["elements"]),
        (&json!(6), &json!(10))
    );
    assert_eq!(first["version"], lohuwika_core::version::version());
    assert_eq!(
        (&last["status"], &last["exit_code"]),
        (&json!("ok"), &json!(0))
    );
    assert!(last["code"].is_null() && last["message"].is_null());
    assert_eq!(last["fraction"], 1.0);

    // The totals are those of `--timing`.
    let timed = run(&circuit("buck.cir"), &["--timing"]);
    let timed: Value = serde_json::from_str(&timed.err).expect("timing");
    for (key, name) in [
        ("steps", "accepted"),
        ("rejected", "rejected"),
        ("newton_iters", "newton_iterations"),
    ] {
        assert_eq!(last[key], timed[name], "{key}");
    }

    // C11: searching, then settled, never back.
    let status = |v: &Value| v["patterns"]["status"].as_str().map(str::to_owned);
    let order = ["searching", "not_settled", "settled"];
    let seen: Vec<usize> = all
        .iter()
        .map(|v| order.iter().position(|o| status(v).as_deref() == Some(o)))
        .map(|p| p.expect("status"))
        .collect();
    assert!(seen.windows(2).all(|w| w[0] <= w[1]), "{seen:?}");
    assert_eq!((seen[1], seen[seen.len() - 2]), (0, 2), "{seen:?}");
    assert!(all.iter().all(|v| v["patterns"]["enabled"] == true));
    let p = &last["patterns"];
    assert_eq!(p["probe"], "v(out)");
    let period = p["period_s"].as_f64().expect("period");
    assert!((period - 1e-5).abs() < 1e-8, "{period}");
    let text = split(&r.err).1;
    let at = text.strip_prefix("steady: settled at t=").expect("settled");
    let at: f64 = at
        .split(' ')
        .next()
        .and_then(|t| t.parse().ok())
        .expect("time");
    let settled = p["settled_at_s"].as_f64().expect("time");
    assert!((settled - at).abs() <= 1e-5 * at, "{settled} {at}");
    // Every edge but the first ends a cycle; the first cycle has none before it.
    let count = |key: &str| p[key].as_u64().expect("count");
    assert!(count("cycles_compared") + 2 <= count("edges_seen"));
    assert!(count("cycles_compared") >= 3);
}

#[test]
fn prog019_c02_unknown_mode_is_e0340() {
    let mut s = Scratch::new();
    let _ = s.write("keep.txt", "");
    let csv = s.path("o.csv");
    let csv = csv.to_string_lossy();
    let net = circuit("dc.cir");
    for args in [&["--progress=xml"][..], &["--progress", "xml"]] {
        let r = run(&net, &[args, &["-o", &csv]].concat());
        let want = "error E0340: --progress: unknown mode 'xml' (use none or json)";
        assert_eq!((r.code, r.err), (2, usage(want)));
        assert!(!s.path("o.csv").exists());
    }
    let r = run(&net, &["--progress"]);
    let want = "error: option --progress needs none or json";
    assert_eq!((r.code, r.err), (2, usage(want)));
}

#[test]
fn prog019_c03_interval_must_be_positive() {
    let net = circuit("dc.cir");
    for args in [
        &["--progress-interval", "0"][..],
        &["--progress-interval=-1", JSON],
        &[JSON, "--progress-interval", "0.0"],
    ] {
        let r = run(&net, args);
        let want = "error E0341: --progress-interval must be > 0";
        assert_eq!((r.code, r.err), (2, usage(want)), "{args:?}");
    }
    let r = run(&net, &[JSON, "--progress-interval", "often"]);
    let want = "error: option --progress-interval needs a time in seconds";
    assert_eq!((r.code, r.err), (2, usage(want)));
    let r = run(&net, &["--progress-interval", "1"]);
    let want = "error: option --progress-interval needs --progress=json";
    assert_eq!((r.code, r.err), (2, usage(want)));
}

#[test]
fn prog019_c04_none_and_no_option_write_nothing() {
    let net = circuit("dc.cir");
    let quiet = run(&net, &[]);
    assert_eq!((quiet.code, quiet.err.as_str()), (0, ""));
    for args in [
        &["--progress=none"][..],
        &["--progress", "none", "--progress-interval", "1"],
        // The last one counts.
        &[JSON, "--progress=none"],
    ] {
        let r = run(&net, args);
        assert_eq!(
            (r.code, r.err, r.out),
            (0, String::new(), quiet.out.clone())
        );
    }
}

#[test]
fn prog019_c05_c06_lines_never_go_back() {
    let r = run(&circuit("buck.cir"), &OFTEN);
    let text = split(&r.err).0;
    let count = checked(&text).expect("good lines").len();
    assert!(count > 6, "{count}");

    // C6: the checker finds each kind of damage and names the line.
    let good: Vec<&str> = text.lines().collect();
    // In the middle the values before it are above 0.
    let k = good.len() / 2;
    let damaged = |line: &str| {
        let mut bad = good.clone();
        bad[k] = line;
        let error = checked(&bad.join("\n")).expect_err("damage");
        let what = error.strip_prefix(&format!("line {}: ", k + 1));
        what.expect("number of the line").to_owned()
    };
    assert_eq!(damaged(&good[k][..good[k].len() - 9]), "no JSON");
    let changed = |key: &str, to: Value| {
        let mut v: Value = serde_json::from_str(good[k]).expect("JSON");
        v[key] = to;
        damaged(&v.to_string())
    };
    assert_eq!(changed("steps", json!(0)), "steps");
    assert_eq!(changed("t", json!(0.0)), "t");
    assert_eq!(changed("fraction", json!(1.5)), "fraction");
    // TC-030-1: a line after 1 s of a slow run has an estimate, there its absence is the damage.
    let v: Value = serde_json::from_str(good[k]).expect("JSON");
    let other = if v["eta_s"].is_null() {
        json!(1.0)
    } else {
        Value::Null
    };
    assert_eq!(changed("eta_s", other), "eta_s");
}

/// A run that starts again at a finer fast level: time and counters do not go back.
#[test]
fn a_repeated_run_does_not_go_back() {
    let net = format!("{ROOT}/scripts/bench/suite50/netlists/smps_s2_boost_gate.cir");
    let text = std::fs::read_to_string(net).expect("netlist");
    let mut s = Scratch::new();
    let net = s.write(
        "boost.cir",
        &text.replace(".tran 40n 17u 0 40n uic", ".tran 40n 17u 0 uic"),
    );
    let args = ["--fast=3", JSON, "--progress-interval", "1n"];
    let r = run(&net, &args);
    assert!(r.err.contains("result computed at level 2"), "{}", r.err);
    let all = lines(&r);
    let two = run(&net, &["--fast=2", JSON]);
    let steps = |all: &[Value]| all[all.len() - 1]["steps"].as_u64().expect("steps");
    // The steps given up count too.
    assert!(steps(&all) > steps(&lines(&two)));
    assert_eq!(r.out, two.out);
}

#[test]
fn prog019_c08_c12_c18_short_run_without_steady() {
    let r = run(&circuit("buck.cir"), &[JSON, "--progress-interval", "1000"]);
    let all = lines(&r);
    assert_eq!(all.len(), 2, "{}", r.err);
    assert_eq!(split(&r.err).1, "");
    let r = run(&circuit("dc.cir"), &OFTEN);
    for v in all.iter().chain(&lines(&r)) {
        assert!(v["eta_s"].is_null() && v["eta_quality"].is_null());
        let p = &v["patterns"];
        assert_eq!(
            (&p["enabled"], &p["status"]),
            (&json!(false), &json!("off"))
        );
        assert!(p["probe"].is_null() && p["period_s"].is_null() && p["settled_at_s"].is_null());
        assert_eq!(
            (&p["edges_seen"], &p["cycles_compared"]),
            (&json!(0), &json!(0))
        );
    }
}

#[test]
fn prog019_c10_failed_run() {
    let net = circuit("singular.cir");
    let plain = run(&net, &[]);
    assert_eq!(plain.code, 1);
    let r = run(&net, &[JSON]);
    assert_eq!((r.code, &r.out), (plain.code, &plain.out));
    let (_, text) = split(&r.err);
    assert_eq!(text, plain.err);
    let all = lines(&r);
    let last = &all[all.len() - 1];
    assert_eq!(
        (&last["status"], &last["exit_code"]),
        (&json!("error"), &json!(1))
    );
    assert_eq!(last["code"], "E1013");
    let message = last["message"].as_str().expect("message");
    assert!(
        message.starts_with("simulation failed: MNA singular"),
        "{message}"
    );
    assert!(
        text.ends_with(&format!("{net}: error: {message}\n")),
        "{text}"
    );

    // Before the run: nothing is known about the circuit.
    let r = run("no-such-file.cir", &[JSON]);
    let all = lines(&r);
    assert_eq!((r.code, all.len()), (1, 2));
    assert!(all[0]["nodes"].is_null() && all[0]["fraction"].is_null());
    assert_eq!(all[1]["message"], "cannot read 'no-such-file.cir'");
}

/// A failed check is no failed run.
#[test]
fn a_failed_check_is_ok_with_exit_code_3() {
    let mut s = Scratch::new();
    let net =
        "t\nV1 a 0 1\nR1 a 0 1k\n.tran 10u 1m\n.meas tran x max v(a)\n.check x max=0.5\n.end\n";
    let net = s.write("check.cir", net);
    for extra in [&[][..], &["--record", "none"]] {
        let plain = run(&net, extra);
        let r = run(&net, &[&[JSON][..], extra].concat());
        assert_eq!((r.code, r.out.as_str()), (3, plain.out.as_str()));
        assert_eq!(split(&r.err).1, plain.err);
        let all = lines(&r);
        let last = &all[all.len() - 1];
        assert_eq!(
            (&last["status"], &last["exit_code"]),
            (&json!("ok"), &json!(3))
        );
        assert_eq!(last["code"], "E1001");
        assert!(last["steps"].as_u64() > Some(0));
    }
}

#[test]
fn prog019_c14_no_pattern() {
    let r = run(&circuit("dc.cir"), &[JSON, "--steady", "auto"]);
    assert_eq!(r.code, 0);
    let all = lines(&r);
    let last = &all[all.len() - 1]["patterns"];
    assert_eq!(last["status"], "no_pattern");
    assert!(last["period_s"].is_null());
    // Not known before the detector chose.
    let first = &all[0]["patterns"];
    assert_eq!(first["status"], "searching");
    assert!(first["probe"].is_null());
}

fn ladder(n: usize, stop: &str) -> String {
    let mut t = "ladder\nV1 n0 0 1\n".to_owned();
    for i in 1..=n {
        let _ = writeln!(t, "R{i} n{} n{i} 1k\nC{i} n{i} 0 1u", i - 1);
    }
    t + &format!(".tran 2u {stop} 0 2u uic\n.end\n")
}

fn diodes(n: usize) -> String {
    let mut t = "diodes\nV1 p 0 5\nR1 p d0 1k\n.model dm D(Is=1e-14)\n".to_owned();
    for i in 0..n {
        let _ = writeln!(t, "D{i} d{i} d{} dm", i + 1);
    }
    t + &format!("R2 d{n} 0 100\n.tran 1u 100u 0 1u uic\n.end\n")
}

fn switches(n: usize) -> String {
    let mut t = "mos\nV1 vdd 0 12\nV2 g 0 PULSE(0 5 10u 100n 100n 50u 100u)\n\
                 .model mm NMOS(Vto=2 Kp=0.5 Lambda=0.01)\n"
        .to_owned();
    for i in 0..n {
        let _ = writeln!(t, "R{i} vdd d{i} 100\nM{i} d{i} g 0 0 mm W=1 L=1");
    }
    t + ".tran 100n 70u 0 100n uic\n.end\n"
}

/// The circuits of `examples/bench_circuits.rs` as netlists, and `buck.cir`; both solvers.
#[test]
fn prog019_c15_the_result_stays() {
    let mut s = Scratch::new();
    let buck = std::fs::read_to_string(circuit("buck.cir")).expect("netlist");
    for (name, text) in [
        ("rc10", ladder(10, "1m")),
        ("rc100", ladder(100, "1m")),
        ("diode20", diodes(20)),
        ("mos4", switches(4)),
        ("mos32", switches(32)),
        ("buck", buck),
    ] {
        for (solver, options) in [("machine", ""), ("general", ".options method=gear\n")] {
            let text = text.replace(".end\n", &format!("{options}.end\n"));
            // The general solver needs 1.5 s for the whole buck.cir.
            let (text, every) = match (name, solver) {
                ("buck", "general") => (text.replace(" 2m ", " 200u "), "1m"),
                ("buck", _) => (text, "1m"),
                _ => (text, "10u"),
            };
            let net = s.write(&format!("{name}-{solver}.cir"), &text);
            let plain = run(&net, &[]);
            assert_eq!(plain.code, 0, "{name}: {}", plain.err);
            assert!(plain.out.lines().count() > 50, "{name}");
            let r = run(&net, &[JSON, "--progress-interval", every]);
            assert_eq!(r.code, 0);
            assert!(r.out == plain.out, "{name} {solver}: other CSV");
            assert_eq!(split(&r.err).1, plain.err);
            assert!(lines(&r).len() > 2, "{name} {solver}");
        }
    }
}

/// The other ways through `run`.
#[test]
fn the_result_stays_with_other_options() {
    let mut s = Scratch::new();
    let text = std::fs::read_to_string(circuit("buck.cir")).expect("netlist");
    let net = s.write("buck.cir", &text.replace(" 2m ", " 500u "));
    for extra in [
        &["--save", "v(out)"][..],
        &["--window", "10u,50u"],
        &["--fixed-step"],
        &["--steady", "v(gate)", "--steady-stop"],
    ] {
        let plain = run(&net, extra);
        let r = run(&net, &[&OFTEN[..], extra].concat());
        assert_eq!((plain.code, r.code), (0, 0), "{extra:?}: {}", plain.err);
        assert!(r.out == plain.out, "{extra:?}: other CSV");
        assert_eq!(split(&r.err).1, plain.err, "{extra:?}");
        assert!(lines(&r).len() > 2, "{extra:?}");
    }
}

/// Relative cost of `with` against `without`, medians.
fn cost(without: &mut [f64], with: &mut [f64]) -> f64 {
    let median = |v: &mut [f64]| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    median(with) / median(without) - 1.0
}

const COST: f64 = 0.01;

#[test]
fn prog019_c16_the_cost_limit_is_checked() {
    let without = [1.0, 1.0, 9.0, 1.0, 1.0];
    assert!(cost(&mut without.clone(), &mut [1.005, 5.0, 1.009, 1.005, 1.0]) <= COST);
    assert!(cost(&mut without.clone(), &mut [1.02, 1.02, 1.0, 1.02, 1.03]) > COST);
}

#[test]
#[ignore = "benchmark: needs a quiet machine"]
fn prog019_c16_costs_at_most_one_percent() {
    let mut s = Scratch::new();
    let net = s.write("rc100.cir", &ladder(100, "400m"));
    let (mut without, mut with) = (Vec::new(), Vec::new());
    for k in 0..6 {
        for (args, times) in [
            (&["--record", "none"][..], &mut without),
            (&["--record", "none", JSON], &mut with),
        ] {
            let begin = std::time::Instant::now();
            assert_eq!(run(&net, args).code, 0);
            // The first one warms up.
            if k > 0 {
                times.push(begin.elapsed().as_secs_f64());
            }
        }
    }
    let part = cost(&mut without, &mut with);
    println!("without {without:?}, with {with:?}: {part:+.4}");
    assert!(part <= COST, "{part}");
}

#[test]
fn prog019_c17_nobody_reads_the_lines() {
    let net = circuit("buck.cir");
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["run", &net, JSON, "--progress-interval", "1m"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start");
    let mut first = String::new();
    let mut err = BufReader::new(child.stderr.take().expect("stderr"));
    err.read_line(&mut first).expect("line");
    assert!(first.contains("\"event\":\"start\""), "{first}");
    drop(err);
    let out = child.wait_with_output().expect("end");
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stdout == run(&net, &[]).out.as_bytes(), "other CSV");
}

/// `--mc` and the others have many runs.
#[test]
fn many_runs_have_no_progress() {
    let net = circuit("dc.cir");
    for (args, what) in [(&["--mc", "2"][..], "--mc"), (&["--wc"], "--wc")] {
        let r = run(&net, &[&[JSON][..], args].concat());
        let want = usage(&format!("error: --progress cannot be used with {what}"));
        assert_eq!((r.code, r.err), (2, want));
        let r = run(&net, &[&["--progress=none"][..], args].concat());
        assert!(!r.err.contains("--progress"), "{}", r.err);
    }
    let mut s = Scratch::new();
    let net = s.write(
        "step.cir",
        "t\n.param r=1k\nV1 a 0 1\nR1 a 0 {r}\n.step param r list 1k 2k\n.tran 10u 1m\n.end\n",
    );
    let r = run(&net, &[JSON]);
    let want = usage("error: --progress cannot be used with .step");
    assert_eq!((r.code, r.err), (2, want));
}

/// An operating point has no time.
#[test]
fn without_a_transient_the_time_is_null() {
    let mut s = Scratch::new();
    let net = s.write("op.cir", "t\nV1 a 0 1\nR1 a 0 1k\n.op\n.end\n");
    let r = run(&net, &[JSON]);
    let all = lines(&r);
    assert_eq!((r.code, all.len()), (0, 2));
    for v in &all {
        assert!(["t", "t_stop", "fraction", "eta_s"]
            .iter()
            .all(|k| v[*k].is_null()));
    }
    assert_eq!(all[1]["status"], "ok");
}

/// Runs with power states: start and end only, with the totals.
#[test]
fn power_states_have_a_start_and_an_end() {
    let lib = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/power/lib");
    let mut s = Scratch::new();
    let net = s.write(
        "p.cir",
        "t\nV1 vdd 0 3.3\nXU1 vdd 0 generic_test_mcu\n.tran 100u 20m\n.end\n",
    );
    let states = "time_s,part,domain,state,clock_hz\n0.01,XU1,cpu,light_sleep,\n";
    let states = s.write("p.csv", states);
    let args = ["--library", lib, "--power", &states];
    let plain = run(&net, &args);
    let r = run(&net, &[&OFTEN[..], &args].concat());
    assert_eq!((r.code, &r.out), (0, &plain.out));
    let all = lines(&r);
    assert_eq!(all.len(), 2);
    assert_eq!(all[1]["fraction"], 1.0);
    assert!(all[1]["steps"].as_u64() > Some(0));
}

/// The messages of the HTML report have no progress lines; an unwritable report is the error of
/// the last line.
#[test]
fn reports_and_progress() {
    let s = Scratch::new();
    let html = s.path("r.html");
    let r = run(
        &circuit("singular.cir"),
        &[JSON, "--report", "html", &html.to_string_lossy()],
    );
    assert_eq!(r.code, 1, "{}", r.err);
    let page = std::fs::read_to_string(&html).expect("page");
    std::fs::remove_file(&html).expect("remove");
    assert!(page.contains("Operating point not found") && !page.contains("newton_iters"));

    let none = s.path("none").join("r.json");
    let r = run(
        &circuit("dc.cir"),
        &[JSON, "--report", "json", &none.to_string_lossy()],
    );
    let all = lines(&r);
    let last = &all[all.len() - 1];
    assert_eq!((r.code, &last["code"]), (1, &json!("E1011")));
    assert_eq!(last["status"], "error");
}

/// Names of the fields of the lines, nested ones as `patterns.cache.hits`.
fn fields(v: &Value, before: &str, all: &mut BTreeSet<String>) {
    for (key, v) in v.as_object().into_iter().flatten() {
        let name = format!("{before}{key}");
        fields(v, &format!("{name}."), all);
        all.insert(name);
    }
}

/// Difference between the fields of the lines and those of the tables in `doc`.
fn undocumented(doc: &str, lines: &[Value]) -> Vec<String> {
    let mut have = BTreeSet::new();
    lines.iter().for_each(|v| fields(v, "", &mut have));
    let part = doc.split("\n## Fields\n").nth(1).expect("fields");
    let part = part.split("\n##").next().unwrap_or(part);
    let named: BTreeSet<String> = part
        .lines()
        .filter_map(|l| l.strip_prefix("| `")?.split_once('`'))
        .map(|(name, _)| name.to_owned())
        .collect();
    have.symmetric_difference(&named).cloned().collect()
}

#[test]
fn prog019_c19_c20_every_field_is_documented() {
    let doc = std::fs::read_to_string(format!("{ROOT}/docs/integration/PROGRESS_JSON.md"));
    let doc = doc.expect("doc").replace("\r\n", "\n");
    let all = lines(&run(&circuit("buck.cir"), &OFTEN));
    assert_eq!(undocumented(&doc, &all), Vec::<String>::new());
    // The examples of the document have the same fields as the program.
    let examples: Vec<Value> = doc
        .lines()
        .filter(|l| l.starts_with('{'))
        .map(|l| serde_json::from_str(l).expect("example"))
        .collect();
    assert_eq!(undocumented(&doc, &examples), Vec::<String>::new());
    // C20
    for name in ["rejected", "patterns.cache.dropped"] {
        let line = doc
            .lines()
            .find(|l| l.starts_with(&format!("| `{name}`")))
            .expect("row");
        let less = doc.replace(line, "");
        assert_eq!(undocumented(&less, &all), [name]);
    }
}

mod speed_medium {
    use super::*;

    /// `buck.cir` with a later stop time, until the run needs enough wall time on this machine:
    /// 40 ms take 2.3 s on one and 0.7 s on another.
    #[test]
    fn prog019_c07_remaining_time() {
        let mut s = Scratch::new();
        let text = std::fs::read_to_string(circuit("buck.cir")).expect("netlist");
        let mut run_to = |stop: u32| {
            let net = s.write("long.cir", &text.replace(" 2m ", &format!(" {stop}m ")));
            let more = [JSON, "--progress-interval", "50m", "--record", "none"];
            let r = run(&net, &more);
            assert_eq!(r.code, 0, "{}", r.err);
            // `lines` checks when `eta_s` is a number.
            let all = lines(&r);
            let end = all[all.len() - 1]["wall_s"].as_f64().expect("time");
            (all, end)
        };
        let mut stop = 40;
        let (mut all, mut end) = run_to(stop);
        while end < 1.5 && stop < 5_000 {
            stop *= 3;
            (all, end) = run_to(stop);
        }
        assert!(end > 1.0, "{end}: too short for this check");
        let last = &all[all.len() - 1];
        assert_eq!(last["fraction"], 1.0);
        let late = &all[all.len() - 2];
        assert!(late["fraction"].as_f64() >= Some(0.9), "{late}");
        assert_eq!(late["eta_quality"], "good");
        let left = end - late["wall_s"].as_f64().expect("time");
        let eta = late["eta_s"].as_f64().expect("estimate");
        assert!(eta >= 0.0 && eta <= left + 0.2 * end, "{eta} {left}");
    }
}
