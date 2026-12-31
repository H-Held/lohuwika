// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#041: `lohuwika comm check`, `[[comm_tolerance]]` in `run` and `test`, docs. C7 and
//! C8 (violations of a run): `src/comm_cmd.rs`.

use crate::support;

use lohuwika_libformat::comm::{Limit, Tolerances, Unit};
use serde_json::{json, Value};
use support::{broken_links, cli, repo_doc, Run, Scratch};

const NETLIST: &str = "rc\nV1 in 0 1\nR1 in out 1k\nC1 out 0 1n\n.tran 1u 10u\n.end\n";

/// `comm check` of `protocol mode` with `more`.
fn check(protocol: &str, mode: &str, more: &[&str]) -> Run {
    let mut args = vec!["comm", "check", "--protocol", protocol, "--mode", mode];
    args.extend(more);
    cli(&args)
}

fn uart(tx: &str, more: &[&str]) -> Run {
    let mut args = vec!["--tx-baud", tx, "--rx-baud", "9600"];
    args.extend(more);
    check("uart", "8N1", &args)
}

fn change(limit: &str, reason: &str) -> String {
    format!("[[comm_tolerance]]\nprotocol = \"uart\"\nmode = \"8N1\"\nlimit = {limit}\n{reason}")
}

const REASON: &str = "reason = \"own receiver\"\n";
const NOTICE: &str =
    "notice: tolerance for uart 8N1 changed by user: 4.0 % -> 4.4 % (reason: own receiver)";

#[test]
fn c1_rate_inside_the_limit() {
    let r = uart("9615", &[]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let mut lines = r.out.lines();
    let first = lines.next();
    assert_eq!(first, Some("uart 8N1: mismatch 0.1563 %, limit 4.0 %: ok"));
    let source = "source: Microchip ATmega8A data sheet, section 24.8.3, table 24-2";
    assert!(
        lines.next().is_some_and(|l| l.starts_with(source)),
        "{}",
        r.out
    );
    // Exactly the limit is inside; slower counts as faster; upper and lower case are the same.
    assert_eq!(uart("9984", &[]).code, 0);
    assert_eq!(uart("9216", &[]).code, 0);
    let r = check(
        "UART",
        "7e1",
        &["--tx-baud", "115.2k", "--rx-baud", "115200"],
    );
    assert!(r
        .out
        .starts_with("uart 7E1: mismatch 0.0000 %, limit 4.0 %: ok\n"));
}

#[test]
fn c2_rate_outside_of_the_limit() {
    let r = uart("10000", &[]);
    let first = r.out.lines().next();
    assert_eq!(
        (r.code, first),
        (
            3,
            Some("uart 8N1: mismatch 4.1667 %, limit 4.0 %: violation")
        )
    );
    assert_eq!(uart("9985", &[]).code, 3);
    assert_eq!(uart("9215", &[]).code, 3);
    let r = uart("10000", &["--json"]);
    let v: Value = serde_json::from_str(&r.out).expect("JSON");
    assert_eq!(
        (r.code, &v["result"], &v["limit"]),
        (3, &json!("violation"), &json!(4.0))
    );
    assert_eq!(
        (&v["override"], &v["verified"]),
        (&Value::Null, &json!(true))
    );
}

#[test]
fn c5_override_with_reason_and_notice() {
    let mut s = Scratch::new();
    let file = s.write("p.lohuwika.toml", &change("4.4", REASON));
    let r = uart("10000", &["--config", &file]);
    assert_eq!((r.code, r.err), (0, format!("{NOTICE}\n")));
    assert_eq!(
        r.out,
        "uart 8N1: mismatch 4.1667 %, limit 4.4 %: ok\n\
         source: project file (reason: own receiver)\n"
    );
    let r = uart("10000", &["--config", &file, "--json"]);
    let v: Value = serde_json::from_str(&r.out).expect("JSON");
    let want = json!({"protocol": "uart", "mode": "8N1", "unit": "%", "old": 4.0, "new": 4.4,
        "reason": "own receiver"});
    assert_eq!(v["override"], want);
    // 276: source and `verified` belong to the own limit, not to the table.
    assert_eq!(
        (&v["limit"], &v["source"], &v["verified"]),
        (
            &json!(4.4),
            &json!("project file (reason: own receiver)"),
            &json!(false)
        )
    );
    // Another mode keeps its limit, without a notice.
    let more = ["--tx-baud", "10000", "--rx-baud", "9600", "--config", &file];
    let r = check("uart", "8N2", &more);
    assert_eq!((r.code, r.err.as_str()), (3, ""));
    // 276: and its source: the same JSON as without the project file.
    let more = ["--tx-baud", "10000", "--rx-baud", "9600", "--json"];
    let plain = check("uart", "8N2", &more);
    let r = check("uart", "8N2", &[&more[..], &["--config", &file]].concat());
    assert_eq!((r.code, &r.out), (3, &plain.out));
    let v: Value = serde_json::from_str(&r.out).expect("JSON");
    assert_eq!(v["override"], Value::Null);
    let source = v["source"].as_str().expect("source");
    assert!(!source.is_empty() && !source.contains("project file"));
}

#[test]
fn c6_wrong_overrides() {
    let mut s = Scratch::new();
    let start = "error E0801: tolerance override for uart 8N1 needs a reason\n";
    for reason in ["", "reason = \"  \"\n"] {
        let file = s.write("p.lohuwika.toml", &change("4.4", reason));
        let r = uart("10000", &["--config", &file]);
        assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", start));
    }
    let twice = change("4.4", REASON) + &change("4.2", REASON);
    for (text, line, problem) in [
        (
            change("0", REASON),
            4,
            "limit must be a number above 0, in %",
        ),
        (
            change("\"4 %\"", REASON),
            4,
            "limit must be a number above 0, in %",
        ),
        (
            change("4.4", "reason = 5\n"),
            5,
            "comm_tolerance needs reason as a string",
        ),
        (
            change("4.4\nlimits = 1", REASON),
            5,
            "unknown key 'limits' in comm_tolerance",
        ),
        (twice, 6, "tolerance for uart 8N1 given twice"),
        (
            "comm_tolerance = 5\n".to_owned(),
            1,
            "comm_tolerance must be [[comm_tolerance]] tables",
        ),
    ] {
        let file = s.write("p.lohuwika.toml", &text);
        let r = uart("10000", &["--config", &file]);
        let want = format!("error E1304: invalid project file {file}:{line}: {problem}\n");
        assert_eq!((r.code, r.err), (1, want));
    }
    let r = uart("10000", &["--config", "missing.toml"]);
    let start = "error E1303: cannot read project 'missing.toml': ";
    assert!(r.code == 1 && r.err.starts_with(start), "{}", r.err);
}

#[test]
fn c10_unknown_protocol_or_mode() {
    let known = "known: uart: 5N1, 5N2, 6N1, ";
    let r = check("rs999", "8N1", &["--tx-baud", "1", "--rx-baud", "1"]);
    let start = format!("error E0802: unknown protocol 'rs999' or mode '8N1'; {known}");
    assert!(r.code == 1 && r.err.starts_with(&start), "{}", r.err);
    assert!(
        r.err
            .trim_end()
            .ends_with("lin: synced, slave-slave, unsynced"),
        "{}",
        r.err
    );
    let r = check("uart", "8X1", &["--tx-baud", "1", "--rx-baud", "1"]);
    let start = format!("error E0802: unknown protocol 'uart' or mode '8X1'; {known}");
    assert!(r.code == 1 && r.err.starts_with(&start), "{}", r.err);
    let mut s = Scratch::new();
    let text = change("4.4", REASON).replace("8N1", "8X1");
    let file = s.write("p.lohuwika.toml", &text);
    let r = uart("9600", &["--config", &file]);
    assert!(r.code == 1 && r.err.starts_with(&start), "{}", r.err);
}

#[test]
fn c11_override_above_the_physical_limit() {
    let mut s = Scratch::new();
    let file = s.write("p.lohuwika.toml", &change("6", REASON));
    let r = uart("10000", &["--config", &file]);
    let want = "warning: uart 8N1 limit 6.0 % is above the physical limit 4.54 %; frames will fail";
    assert_eq!((r.code, r.err.lines().last()), (0, Some(want)));
}

#[test]
fn clock_limits_and_rows_without_a_value() {
    let r = check("i2c", "fast", &["--tx-baud", "400k"]);
    let want = "i2c fast: rate 400000 Hz, limit 400000 Hz: ok";
    assert_eq!((r.code, r.out.lines().next()), (0, Some(want)));
    assert_eq!(check("i2c", "fast", &["--tx-baud", "401k"]).code, 3);
    // SPI: the highest clock of the receiving part.
    let r = check("spi", "any", &["--tx-baud", "8meg", "--rx-baud", "10meg"]);
    let want = "spi any: rate 8000000 Hz, limit 10000000 Hz: ok";
    assert_eq!((r.code, r.out.lines().next()), (0, Some(want)));
    let r = check("spi", "any", &["--tx-baud", "12meg", "--rx-baud", "10meg"]);
    assert_eq!(r.code, 3);
    let more = ["--tx-baud", "500k", "--rx-baud", "400k"];
    let r = check("can", "500k", &more);
    let notice = "notice: no tolerance known for can 500k; not checked\n";
    assert_eq!((r.code, r.err.as_str()), (0, notice));
    assert_eq!(r.out, "can 500k: not checked\n");
    // The user may give the missing limit.
    let mut s = Scratch::new();
    let text = change("0.5", REASON)
        .replace("uart", "can")
        .replace("8N1", "500k");
    let file = s.write("p.lohuwika.toml", &text);
    let r = check("can", "500k", &[&more[..], &["--config", &file]].concat());
    let notice =
        "notice: tolerance for can 500k changed by user: none -> 0.5 % (reason: own receiver)";
    assert_eq!((r.code, r.err.trim_end()), (3, notice));
}

#[test]
fn wrong_command_lines() {
    let base = ["--protocol", "uart", "--mode", "8N1"];
    for (args, want) in [
        (vec![], "comm needs a command: check"),
        (vec!["list"], "unknown comm command 'list'"),
        (vec!["check"], "comm check needs --protocol"),
        (
            vec!["check", "--protocol", "uart"],
            "comm check needs --mode",
        ),
        (
            [&["check"], &base[..]].concat(),
            "comm check needs --tx-baud",
        ),
        (
            [&["check"], &base[..], &["--tx-baud", "1"]].concat(),
            "comm check needs --rx-baud",
        ),
        (
            vec!["check", "--tx-baud", "0"],
            "option --tx-baud needs a rate above 0",
        ),
        (
            vec!["check", "--rx-baud", "x"],
            "option --rx-baud needs a rate above 0",
        ),
        (vec!["check", "--mode"], "option --mode needs a value"),
        (vec!["check", "--baud", "1"], "unknown option '--baud'"),
        (vec!["check", "9600"], "unexpected argument '9600'"),
    ] {
        let r = cli(&[&["comm"], &args[..]].concat());
        let first = r.err.lines().next();
        let want = format!("lohuwika: error: {want}");
        assert_eq!(
            (r.code, r.out.as_str(), first),
            (2, "", Some(want.as_str()))
        );
    }
}

/// R3: every run names the change, on standard error and in the report files.
#[test]
fn runs_name_the_override() {
    let mut s = Scratch::new();
    let netlist = s.write("rc.cir", NETLIST);
    let plain = cli(&["run", &netlist]);
    s.write("rc.lohuwika.toml", &change("4.4", REASON));
    let files = ["r.json", "r.xml", "r.html"].map(|f| s.write(f, ""));
    let [json, xml, html] = &files;
    let r = cli(&[
        "run", &netlist, "--strict", "--report", "json", json, "--report", "junit", xml,
        "--report", "html", html,
    ]);
    assert_eq!((r.code, r.out), (0, plain.out));
    assert_eq!(r.err, format!("{NOTICE}\n{}", plain.err));
    let read = |f: &str| std::fs::read_to_string(f).expect("report");
    let v: Value = serde_json::from_str(&read(json)).expect("JSON");
    assert_eq!(v["comm_overrides"][0]["reason"], "own receiver");
    let schema: Value =
        serde_json::from_str(&repo_doc("docs/api/report.schema.json").0).expect("schema");
    let row = &schema["properties"]["comm_overrides"]["items"]["properties"];
    let keys = |v: &Value| {
        v.as_object()
            .expect("object")
            .keys()
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(row), keys(&v["comm_overrides"][0]));
    let line = "<property name=\"comm_tolerance\" value=\"notice: tolerance for uart 8N1 changed";
    assert!(read(xml).contains(line), "{}", read(xml));
    assert!(read(html).contains("tolerance for uart 8N1 changed by user"));
    // Many runs: once.
    let swept = NETLIST.replace(".end", ".param r=1k\n.step param r list 1k 2k\n.end");
    let swept = s.write("rc.cir", &swept);
    let r = cli(&["run", &swept]);
    assert_eq!((r.code, r.err.matches(NOTICE).count()), (0, 1), "{}", r.err);
}

#[test]
fn run_with_an_override_without_reason_fails() {
    let mut s = Scratch::new();
    let netlist = s.write("rc.cir", NETLIST);
    s.write("rc.lohuwika.toml", &change("4.4", ""));
    let json = s.write("r.json", "");
    let r = cli(&["run", &netlist, "--report", "json", &json]);
    let text = "tolerance override for uart 8N1 needs a reason";
    let line = format!("error E0801: {text}\n");
    assert_eq!((r.code, r.out.as_str(), r.err), (1, "", line));
    let v: Value =
        serde_json::from_str(&std::fs::read_to_string(&json).expect("report")).expect("JSON");
    assert_eq!(v["errors"], json!([{"code": "E0801", "message": text}]));
}

const TESTS: &str = "netlist = \"rc.cir\"\n[[tests]]\nname = \"level\"\n\
    run = { analysis = \"tran\", stop = \"10 us\" }\n\
    expect = [{ probe = \"v(in)\", at = \"5 us\", min = \"0.9 V\" }]\n";

#[test]
fn c9_test_report_lists_the_override() {
    let mut s = Scratch::new();
    s.write("rc.cir", NETLIST);
    let file = s.write(
        "rc.lohuwika.toml",
        &(TESTS.to_owned() + &change("4.4", REASON)),
    );
    let r = cli(&["test", &file]);
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(
        (r.code, &lines[1..]),
        (0, &[NOTICE, "1 passed, 0 failed, 0 errors"][..])
    );
    assert_eq!(r.err, format!("{NOTICE}\n"));
    let r = cli(&["test", &file, "--json"]);
    let v: Value = serde_json::from_str(&r.out).expect("JSON");
    assert_eq!(
        (v["comm_overrides"][0]["new"].as_f64(), r.code),
        (Some(4.4), 0)
    );
    // Without an override the key is missing.
    let file = s.write("rc.lohuwika.toml", TESTS);
    let v: Value = serde_json::from_str(&cli(&["test", &file, "--json"]).out).expect("JSON");
    assert!(v.get("comm_overrides").is_none());
}

#[test]
fn c12_test_run_with_an_override_without_reason_fails() {
    let mut s = Scratch::new();
    s.write("rc.cir", NETLIST);
    let file = s.write("rc.lohuwika.toml", &(TESTS.to_owned() + &change("4.4", "")));
    let r = cli(&["test", &file]);
    let want = "error E0801: tolerance override for uart 8N1 needs a reason\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", want));
}

/// The UART rows against the formula of the source, with S samples per bit, first and middle
/// sample of the vote SF and SM.
#[test]
fn uart_rows_follow_from_the_sampling() {
    let table = Tolerances::builtin();
    for (tail, s, sf, sm) in [("", 16.0, 8.0, 9.0), ("-x8", 8.0, 4.0, 5.0)] {
        for (mode, d) in [
            ("5N1", 5.0),
            ("6N1", 6.0),
            ("7N1", 7.0),
            ("8N1", 8.0),
            ("8E1", 9.0),
            ("9E1", 10.0),
        ] {
            let (row, name) = table.find("uart", &format!("{mode}{tail}")).expect("row");
            let slow = (d + 1.0) * s / (s - 1.0 + d * s + sf);
            let fast = (d + 2.0) * s / ((d + 1.0) * s + sm);
            let physical = 100.0 * f64::min(1.0 - slow, fast - 1.0);
            let hard = row.hard_limit.expect("value");
            assert!((hard - physical).abs() < 0.05, "{name}: {hard} {physical}");
            assert!(matches!(row.limit, Limit::Value(v) if v < hard), "{name}");
        }
    }
    assert!(table.0.iter().all(|t| t.verified));
    let rate = |t: &&lohuwika_libformat::comm::Tolerance| t.unit == Unit::Hertz;
    assert_eq!(table.0.iter().filter(rate).count(), 4);
}

#[test]
fn c13_c14_page_with_formula_table_and_rules() {
    let (doc, base) = repo_doc("docs/api/comm-tolerance.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("(test.md", "(no-test.md", 1);
    assert_eq!(broken_links(&bad, &base).len(), 1);
    assert!(broken_links(&bad, &base)[0].starts_with("no-test.md"));
    assert!(doc.contains("|f_tx − f_rx| / f_rx"));
    // The page has the values of the file.
    let shown = |v: f64, u: Unit| match u {
        Unit::Percent => format!("{v:?} %"),
        Unit::Hertz => format!("{} kHz", v / 1e3),
    };
    let row_of = |t: &lohuwika_libformat::comm::Tolerance| {
        let limit = match t.limit {
            Limit::Value(v) => shown(v, t.unit),
            Limit::Part => "receiving part".to_owned(),
            Limit::Missing => "none".to_owned(),
        };
        let hard = t.hard_limit.map_or("-".to_owned(), |v| shown(v, t.unit));
        format!("| {} | `{}` | {limit} | {hard} |", t.protocol, t.mode)
    };
    for t in &Tolerances::builtin().0 {
        assert!(doc.contains(&row_of(t)), "{}", row_of(t));
    }
}
