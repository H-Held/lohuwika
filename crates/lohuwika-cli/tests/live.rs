// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#112: `lohuwika run --live`, results of many runs as a stream.

mod support;

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, ChildStderr, Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::Value;
use support::{broken_links, cli, repo_doc, Scratch};

/// Low pass near its limit frequency: about half of the runs pass.
const LOW_PASS: &str = "* rc low pass\nV1 in 0 sin(0 1 1k)\nR1 in out 1k\nC1 out 0 159n\n\
     .tol R1 5\n.tol C1 10\n.tran 5u 3m\n.meas tran amp max v(out) from=2m to=3m\n\
     .check amp min=0.69 max=0.73\n.end\n";

/// The faster the ringing, the more steps: some runs exceed 700 steps.
const RINGING: &str = "* ringing\nV1 in 0 pulse(0 1 0 1u 1u 1 2)\nR1 in a 10\nL1 a out 1m\n\
     C1 out 0 1u\n.tol r 0\n.tol l 80\n.tol c 80\n.tran 100u 3m 0 1m\n\
     .meas tran amp max v(out)\n.check amp min=0\n.end\n";

fn lines(text: &str) -> Vec<Value> {
    text.lines()
        .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("{e}: {l}")))
        .collect()
}

fn of_kind<'a>(lines: &'a [Value], kind: &str) -> Vec<&'a Value> {
    lines.iter().filter(|l| l["kind"] == kind).collect()
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("number: {v}"))
}

/// Cells of the row `name` of the table of `--mc`: min, max, mean, sigma.
fn table(err: &str, name: &str) -> [String; 4] {
    let row = err.lines().find(|l| l.starts_with(&format!("{name} ")));
    let cells: Vec<&str> = row.expect("row").split('|').map(str::trim).collect();
    [2, 3, 4, 5].map(|k| cells[k].to_owned())
}

/// Six significant digits, as the table shows them.
fn six(v: f64) -> f64 {
    format!("{v:.5e}").parse().expect("number")
}

/// Whether the last statistics are the ones of the table and fit the runs of the stream.
fn agrees(all: &[Value], err: &str) -> bool {
    let last = of_kind(all, "mc_stats").pop().expect("statistics");
    let own = &last["meas"]["amp"];
    let same = table(err, "amp")
        .iter()
        .zip(["min", "max", "mean", "sigma"])
        .all(|(cell, key)| {
            six(number(&own[key])).to_bits() == cell.parse::<f64>().expect("cell").to_bits()
        });
    let mut runs = of_kind(all, "mc_run");
    runs.sort_by_key(|r| r["run"].as_u64());
    let values: Vec<f64> = runs.iter().map(|r| number(&r["meas"]["amp"])).collect();
    let (mean, sigma) = lohuwika_math::random::mean_sigma(&values).expect("values");
    same && number(&own["mean"]).to_bits() == mean.to_bits()
        && number(&own["sigma"]).to_bits() == sigma.to_bits()
}

#[test]
fn c1_c3_c4_c5_c6_stream_on_standard_output() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", LOW_PASS);
    let plain = cli(&["run", "--mc", "200", "--seed", "3", &n]);
    let r = cli(&["run", "--mc", "200", "--seed", "3", "--live", "stdout", &n]);
    assert_eq!((r.code, &r.err), (plain.code, &plain.err));
    let mut all = lines(&r.out);
    assert_eq!(all[0]["kind"], "hello");
    assert_eq!(all[0]["live_version"], 1);

    let runs = of_kind(&all, "mc_run");
    let mut numbers: Vec<u64> = runs.iter().filter_map(|r| r["run"].as_u64()).collect();
    numbers.sort_unstable();
    assert_eq!(numbers, (1..=200).collect::<Vec<u64>>());
    for r in &runs {
        let v = number(&r["meas"]["amp"]);
        let pass = (0.69..=0.73).contains(&v);
        assert_eq!(r["checks"]["amp"], if pass { "pass" } else { "fail" });
        assert!((950.0..=1050.0).contains(&number(&r["values"]["r1"])));
        assert!(number(&r["values"]["c1"]) > 0.0 && r.get("error").is_none());
    }
    // The seed and the number of a run give it again, as the last one.
    let seventh = runs.iter().find(|r| r["run"] == 7).expect("run 7");
    let seed = seventh["seed"].to_string();
    let again = cli(&["run", "--mc", "7", "--seed", &seed, "--live", "stdout", &n]);
    let again = lines(&again.out);
    let last = of_kind(&again, "mc_run");
    let last = last.iter().find(|r| r["run"] == 7).expect("run 7");
    assert_eq!(last, seventh);

    let stats = of_kind(&all, "mc_stats");
    assert!(stats.len() >= 2);
    let done: Vec<u64> = stats.iter().filter_map(|s| s["done"].as_u64()).collect();
    assert!(done.windows(2).all(|w| w[0] < w[1]), "{done:?}");
    for (s, done) in stats.iter().zip(&done) {
        assert_eq!(s["total"], 200);
        let hist = &s["meas"]["amp"]["hist"];
        assert_eq!(hist["edges"].as_array().map(Vec::len), Some(21));
        let counts = hist["counts"].as_array().expect("counts");
        let sum: u64 = counts.iter().filter_map(Value::as_u64).sum();
        assert_eq!((counts.len(), sum), (20, *done));
    }
    let last = stats[stats.len() - 1];
    assert_eq!(done[done.len() - 1], 200);
    let passed = runs.iter().filter(|r| r["checks"]["amp"] == "pass").count();
    assert!(plain.err.contains(&format!("yield {passed}/200")));
    assert_eq!(number(&last["yield"]), passed as f64 / 200.0);
    let worst = last["worst"].as_array().expect("worst");
    assert_eq!(worst.len(), 10);
    let margins: Vec<f64> = worst.iter().map(|w| number(&w["margin"])).collect();
    assert!(margins.windows(2).all(|w| w[0] <= w[1]), "{margins:?}");
    // The furthest value outside of 0.69 to 0.73, as a part of these 0.04.
    let off = |r: &&Value| (0.02 - (number(&r["meas"]["amp"]) - 0.71).abs()) / 0.04;
    let lowest = runs.iter().map(off).fold(f64::INFINITY, f64::min);
    assert!((margins[0] - lowest).abs() < 1e-9);

    // C6: one changed value of a run is found.
    assert!(agrees(&all, &plain.err));
    let k = all.iter().position(|l| l["run"] == 7).expect("run 7");
    all[k]["meas"]["amp"] = 0.7.into();
    assert!(!agrees(&all, &plain.err));
}

#[test]
fn c2_without_the_option_nothing_changes() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", LOW_PASS);
    let args = ["run", "--mc", "20", "--seed", "3", &n];
    let plain = cli(&args);
    assert!(plain.out.starts_with("run,r1,c1,time,"));
    assert!(!plain.out.contains("kind") && !plain.err.contains("live"));
    // To a file: the CSV on standard output is the same too, the file grows.
    let file = s.path("live.jsonl").to_string_lossy().into_owned();
    let target = format!("file:{file}");
    for count in 1..=2 {
        let mut args = args.to_vec();
        args.extend(["--live", &target]);
        let r = cli(&args);
        assert!(r.out == plain.out && r.err == plain.err && r.code == plain.code);
        let all = lines(&std::fs::read_to_string(&file).expect("file"));
        assert_eq!(of_kind(&all, "hello").len(), count);
        assert_eq!(of_kind(&all, "mc_run").len(), 20 * count);
    }
}

#[test]
fn c8_c9_c10_errors() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", LOW_PASS);
    let run = |args: &[&str]| {
        let mut all = vec!["run", n.as_str()];
        all.extend(args);
        let r = cli(&all);
        assert_eq!(r.out, "");
        (r.code, r.err)
    };
    let mc = ["--mc", "2", "--seed", "1", "--live"];
    let want = "error E1411: --live tcp accepts only 127.0.0.1 or ::1\n";
    let got = run(&[&mc[..], &["tcp:10.0.0.5:9000"]].concat());
    assert_eq!(got, (2, want.to_owned()));

    let used = TcpListener::bind("127.0.0.1:0").expect("port");
    let port = used.local_addr().expect("address").port();
    let target = format!("tcp:127.0.0.1:{port}");
    let (code, err) = run(&[&mc[..], &[target.as_str()]].concat());
    assert_eq!(code, 1);
    let want = format!("error E1410: cannot open live port {port}: ");
    assert!(err.starts_with(&want) && err.lines().count() == 1, "{err}");

    let want = "error E1412: --live needs --mc or --step\n";
    assert_eq!(run(&["--live", "stdout"]), (2, want.to_owned()));
    assert_eq!(run(&["--wc", "--live", "stdout"]), (2, want.to_owned()));

    let (code, err) = run(&[&mc[..], &["file:no-such-folder/x"]].concat());
    let want = "lohuwika: error: cannot write 'no-such-folder/x'\n";
    assert_eq!((code, err.as_str()), (1, want));
}

#[test]
fn c13_one_run() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", LOW_PASS);
    let r = cli(&["run", "--mc", "1", "--seed", "3", "--live", "stdout", &n]);
    let all = lines(&r.out);
    let last = *of_kind(&all, "mc_stats").last().expect("statistics");
    let own = &last["meas"]["amp"];
    assert_eq!((&last["done"], &last["total"]), (&1.into(), &1.into()));
    assert_eq!(number(&own["sigma"]), 0.0);
    assert_eq!(own["min"], own["max"]);
    assert_eq!(own["min"], own["mean"]);
    assert_eq!(own["hist"]["counts"][0], 1);
}

#[test]
fn c14_failed_runs_go_into_the_stream() {
    let mut s = Scratch::new();
    let n = s.write("ringing.cir", RINGING);
    let args = ["--mc", "30", "--seed", "1", "--max-steps", "700"];
    let r = cli(&[&["run", "--live", "stdout"], &args[..], &[n.as_str()]].concat());
    assert_eq!(r.code, 1);
    let all = lines(&r.out);
    let runs = of_kind(&all, "mc_run");
    assert_eq!(runs.len(), 30);
    let (failed, ran): (Vec<&Value>, Vec<&Value>) =
        runs.iter().partition(|r| r.get("error").is_some());
    assert!(!failed.is_empty() && !ran.is_empty());
    for f in &failed {
        assert_eq!(f["error"], "E1013");
        assert_eq!(f["checks"], serde_json::json!({"amp": "fail"}));
        assert_eq!(f["meas"], serde_json::json!({}));
        assert!(number(&f["values"]["l1"]) > 0.0);
    }
    assert!(ran.iter().all(|r| r["checks"]["amp"] == "pass"));
    let last = *of_kind(&all, "mc_stats").last().expect("statistics");
    assert_eq!(number(&last["yield"]), ran.len() as f64 / 30.0);
    // A failed run is worse than any value.
    assert_eq!(last["worst"][0]["margin"], Value::Null);
}

#[test]
fn steps_have_no_seed() {
    let mut s = Scratch::new();
    let text = LOW_PASS.replace("R1 in out 1k", "R1 in out {r}").replace(
        ".tol R1 5\n.tol C1 10\n",
        ".param r=1k\n.step param r list 1k 0 2k\n",
    );
    let n = s.write("step.cir", &text);
    let r = cli(&["run", "--live", "stdout", &n]);
    let all = lines(&r.out);
    let mut runs = of_kind(&all, "mc_run");
    runs.sort_by_key(|r| r["run"].as_u64());
    let values: Vec<f64> = runs.iter().map(|r| number(&r["values"]["r"])).collect();
    assert_eq!(values, [1e3, 0.0, 2e3]);
    assert!(runs.iter().all(|r| r["seed"].is_null()));
    assert_eq!(runs[1]["checks"]["amp"], "fail");
    assert!(runs[1]["error"].is_string());
}

/// A divider whose upper resistor `r` has the values `list`; a resistor of 0 is refused.
fn divider(list: &str) -> String {
    format!(
        "* divider\nV1 a 0 1\nR1 a b {{r}}\nR2 b 0 1k\n.param r=1k\n.step param r list {list}\n\
         .tran 1u 10u\n.meas tran m max v(b)\n.meas tran low min v(b)\n.check m max=0.6\n.end\n"
    )
}

/// The runs in run order and the last statistics.
fn divided(list: &str, jobs: &str) -> (Vec<Value>, Value) {
    let mut s = Scratch::new();
    let n = s.write("first.cir", &divider(list));
    let r = cli(&["run", "--live", "stdout", "--jobs", jobs, &n]);
    let all = lines(&r.out);
    let mut runs: Vec<Value> = of_kind(&all, "mc_run").into_iter().cloned().collect();
    runs.sort_by_key(|r| r["run"].as_u64());
    let last = of_kind(&all, "mc_stats").pop().expect("statistics");
    (runs, last.clone())
}

/// LoHuWiKa#268 C1: a first run that cannot be built fails its check; the others count.
#[test]
fn the_first_run_cannot_be_built() {
    for jobs in ["1", "3"] {
        let (runs, last) = divided("0 1k 2k", jobs);
        assert_eq!(runs.len(), 3);
        assert_eq!(runs[0]["error"], "E1012");
        assert_eq!(runs[0]["meas"], serde_json::json!({}));
        for (r, verdict) in runs.iter().zip(["fail", "pass", "pass"]) {
            assert_eq!(r["checks"], serde_json::json!({"m": verdict}));
        }
        assert_eq!((&last["done"], &last["total"]), (&3.into(), &3.into()));
        assert_eq!(number(&last["yield"]), 2.0 / 3.0);
        for name in ["m", "low"] {
            let own = &last["meas"][name];
            assert!((number(&own["min"]) - 1.0 / 3.0).abs() < 1e-6, "{own}");
            assert!((number(&own["max"]) - 0.5).abs() < 1e-6, "{own}");
        }
        let worst = serde_json::json!({"run": 1, "check": "m", "margin": null});
        assert_eq!(last["worst"][0], worst);
    }
}

/// LoHuWiKa#268 C1: no run can be built.
#[test]
fn no_run_can_be_built() {
    for jobs in ["1", "2"] {
        let (runs, last) = divided("0 0", jobs);
        let fails = serde_json::json!({"m": "fail"});
        assert_eq!(runs.len(), 2);
        assert!(runs.iter().all(|r| r["checks"] == fails), "{runs:?}");
        assert_eq!(number(&last["yield"]), 0.0);
        let none = serde_json::json!({"min": null, "max": null, "mean": null, "sigma": null,
            "hist": null});
        assert_eq!(last["meas"], serde_json::json!({"m": none, "low": none}));
    }
}

/// The program with a port of its own choice, and the port from its first line.
fn start(args: &[&str]) -> (Child, BufReader<ChildStderr>, u16) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .args(["run", "--seed", "1", "--live", "tcp:127.0.0.1:0"])
        .args(args)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start");
    let mut err = BufReader::new(child.stderr.take().expect("stderr"));
    let mut line = String::new();
    err.read_line(&mut line).expect("line");
    let port = line.trim().strip_prefix("notice: live port ");
    let port = port.and_then(|p| p.parse().ok()).expect("port");
    (child, err, port)
}

#[test]
fn c15_a_fast_reader_gets_every_line() {
    let mut s = Scratch::new();
    let n = s.write("rc.cir", LOW_PASS);
    let (mut child, mut err, port) = start(&["--mc", "400", "--jobs", "1", &n]);
    let mut text = String::new();
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
    let limit = Some(Duration::from_secs(60));
    stream.set_read_timeout(limit).expect("limit");
    stream.read_to_string(&mut text).expect("stream");
    let mut rest = String::new();
    err.read_to_string(&mut rest).expect("text");
    assert_eq!(child.wait().expect("end").code(), Some(3));
    assert!(!rest.contains("dropped"), "{rest}");
    let all = lines(&text);
    assert_eq!(all[0]["kind"], "hello");
    assert_eq!(of_kind(&all, "mc_run").len(), 400);
    assert_eq!(all[all.len() - 1]["done"], 400);
}

mod speed_medium {
    use super::*;

    /// 60 values with long names: about 3 kB per run.
    fn long_lines() -> String {
        let mut t = "* chain\nV1 n0 0 1\n".to_owned();
        for k in 1..=60 {
            writeln!(t, "Rlong_name_of_the_element_{k} n{} n{k} 1k", k - 1).expect("text");
        }
        t + "Rl n60 0 1k\n.tran 1u 20u\n.meas tran v find v(n60) at=10u\n.check v min=0\n.end\n"
    }

    /// The 10 % of the eval are measured by hand (`SUMMARY.md`): other tests share the machine.
    #[test]
    fn c7_a_sleeping_reader_does_not_stop_the_runs() {
        let mut s = Scratch::new();
        let n = s.write("chain.cir", &long_lines());
        let args = ["--mc", "10000", "--record", "none", &n];
        let begin = Instant::now();
        let (mut child, mut err, _) = start(&args);
        err.read_to_string(&mut String::new()).expect("text");
        assert_eq!(child.wait().expect("end").code(), Some(0));
        let alone = begin.elapsed();

        let begin = Instant::now();
        let (mut child, mut err, port) = start(&args);
        // Never reads; stays open to the end.
        let stream = TcpStream::connect(("127.0.0.1", port)).expect("connect");
        let mut text = String::new();
        err.read_to_string(&mut text).expect("text");
        assert_eq!(child.wait().expect("end").code(), Some(0));
        let asleep = begin.elapsed();
        drop(stream);
        assert!(text.contains("yield 10000/10000\n"), "{text}");
        let notice = text.lines().last().expect("notice");
        let dropped = notice
            .strip_prefix("notice: --live: reader 1 was too slow, ")
            .and_then(|t| t.strip_suffix(" lines dropped"))
            .and_then(|t| t.parse::<usize>().ok())
            .unwrap_or_else(|| panic!("{text}"));
        assert!((1..=10_100).contains(&dropped), "{dropped}");
        let limit = alone.mul_f64(1.5) + Duration::from_secs(1);
        assert!(asleep < limit, "{asleep:?} {alone:?}");
    }
}

#[test]
fn c11_c12_docs_links() {
    let (text, base) = repo_doc("docs/api/live.md");
    assert_eq!(broken_links(&text, &base), Vec::<String>::new());
    let copy = text.replace("](tolerance.md", "](no-such-file.md");
    assert!(copy != text);
    let broken = broken_links(&copy, &base);
    assert!(!broken.is_empty());
    assert!(
        broken.iter().all(|b| b.contains("no-such-file.md")),
        "{broken:?}"
    );
}
