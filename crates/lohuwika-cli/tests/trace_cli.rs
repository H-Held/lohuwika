// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! `--trace`, `LOHUWIKA_TRACE`, `trace stats` and `trace compare` (LoHuWiKa#045): eval checks C5,
//! C7, C8, C10, C11 through the command line.

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{json, Value};
use support::{fixture, CLI_FIXTURES};

/// Empty scratch directory of one test; removed on drop.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let p =
            std::env::temp_dir().join(format!("lohuwika-cli-trace-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).expect("scratch directory");
        Self(p)
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn s(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Run {
    code: i32,
    out: String,
    err: String,
}

/// In-process call with an explicit `LOHUWIKA_TRACE` value.
fn cli_env(args: &[&str], env: Option<&str>) -> Run {
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lohuwika_cli::run_with_trace_env(&args, env, &mut out, &mut err);
    Run {
        code,
        out: String::from_utf8(out).expect("UTF-8"),
        err: String::from_utf8(err).expect("UTF-8"),
    }
}

fn cli(args: &[&str]) -> Run {
    cli_env(args, None)
}

/// Records of all `*.jsonl` files in `dir`.
fn records(dir: &Path) -> Vec<Value> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .expect("read dir")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    files.sort();
    files
        .iter()
        .flat_map(|f| {
            fs::read_to_string(f)
                .expect("read trace")
                .lines()
                .map(|l| serde_json::from_str::<Value>(l).expect("JSON line"))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// One record line for fixtures.
fn line(seq: u64, tool: &str, bytes: u64) -> String {
    json!({
        "seq": seq, "t_start": format!("2026-12-09T10:00:{:02}.000Z", seq % 60), "duration_ms": 1.0,
        "client": "cli", "tool": tool, "args": {"seq": seq}, "args_bytes": 9,
        "result_bytes": bytes, "result_tokens_est": bytes.div_ceil(4), "detail": "none",
        "paged": false, "error_code": null, "error_text": null,
    })
    .to_string()
}

fn write_trace(path: &Path, calls: &[(&str, u64)]) {
    let text: Vec<String> = calls
        .iter()
        .enumerate()
        .map(|(k, (tool, bytes))| line(k as u64 + 1, tool, *bytes))
        .collect();
    fs::write(path, text.join("\n") + "\n").expect("write trace fixture");
}

#[test]
fn c5_trace_option_records_a_run() {
    let d = Dir::new("c5");
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let plain = cli(&["run", &netlist]);
    let traced = cli(&["--trace", &d.s(), "run", &netlist]);
    assert_eq!(
        (traced.code, &traced.out),
        (0, &plain.out),
        "result unchanged"
    );
    let first = traced.err.lines().next().unwrap_or("");
    let file = first
        .strip_prefix("trace on: ")
        .expect("stderr line 'trace on: <file>'");
    assert!(
        Path::new(file).starts_with(d.path()) && file.ends_with(".jsonl"),
        "{file}"
    );
    assert_eq!(traced.err.lines().count(), 1, "{}", traced.err);
    let recs = records(d.path());
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0]["tool"], "run");
    assert_eq!(recs[0]["client"], "cli");
    // The checkout can lie below the home directory (CI: /home/runner): then the path is `~/...`.
    let home = lohuwika_trace::TraceOptions::new("cli").home;
    let shown = lohuwika_trace::redact::Redactor::new(home.as_deref()).text(&netlist);
    assert_eq!(recs[0]["args"], json!(["run", shown]));
    assert_eq!(recs[0]["result_bytes"], plain.out.len());
    assert_eq!(recs[0]["error_code"], Value::Null);
}

#[test]
fn failing_command_is_recorded_with_exit_code_and_stderr() {
    let d = Dir::new("fail");
    let r = cli(&["--trace", &d.s(), "run", "nope.cir"]);
    assert_eq!(r.code, 1);
    let recs = records(d.path());
    assert_eq!(recs[0]["error_code"], "exit 1");
    assert_eq!(
        recs[0]["error_text"],
        "lohuwika: error: cannot read 'nope.cir'"
    );
    assert_eq!(recs[0]["result_bytes"], 0);
}

#[test]
fn env_switches_trace_on_and_option_wins() {
    let env_dir = Dir::new("env");
    let opt_dir = Dir::new("env-opt");
    let r = cli_env(&["--version"], Some(&env_dir.s()));
    assert!(r.code == 0 && r.err.starts_with("trace on: "), "{}", r.err);
    assert_eq!(records(env_dir.path())[0]["tool"], "version");

    let r = cli_env(&["--trace", &opt_dir.s(), "--version"], Some(&env_dir.s()));
    assert_eq!(r.code, 0);
    assert_eq!(
        records(env_dir.path()).len(),
        1,
        "env dir got no second record"
    );
    assert_eq!(records(opt_dir.path()).len(), 1);
}

#[test]
fn trace_is_off_by_default_and_with_empty_env() {
    for env in [None, Some("")] {
        let r = cli_env(&["--version"], env);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{env:?}");
    }
}

#[test]
fn env_variable_reaches_the_binary() {
    let d = Dir::new("bin");
    let out = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .arg("--version")
        .env("LOHUWIKA_TRACE", d.path())
        .output()
        .expect("run lohuwika");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && err.starts_with("trace on: "),
        "{err}"
    );
    assert_eq!(records(d.path()).len(), 1);
}

/// The old variable name still turns the trace on; the new name wins if both are set.
#[test]
fn old_env_name_is_a_fallback() {
    let old = Dir::new("old-env");
    let out = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .arg("--version")
        .env_remove("LOHUWIKA_TRACE")
        .env("MSPICE_TRACE", old.path()) // alter-name-fallback
        .output()
        .expect("run lohuwika");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success() && err.starts_with("trace on: "),
        "{err}"
    );
    assert_eq!(records(old.path()).len(), 1);

    let new = Dir::new("new-env");
    let other = Dir::new("other-env");
    let out = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .arg("--version")
        .env("LOHUWIKA_TRACE", new.path())
        .env("MSPICE_TRACE", other.path()) // alter-name-fallback
        .output()
        .expect("run lohuwika");
    assert!(out.status.success());
    assert_eq!(records(new.path()).len(), 1);
    assert!(records(other.path()).is_empty());
}

#[test]
fn c10_unwritable_trace_warns_and_keeps_the_result() {
    let d = Dir::new("c10");
    let blocker = d.path().join("file");
    fs::write(&blocker, "x").expect("write");
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let plain = cli(&["run", &netlist]);
    let r = cli(&["--trace", &blocker.to_string_lossy(), "run", &netlist]);
    assert_eq!((r.code, &r.out), (0, &plain.out));
    let prefix = format!(
        "lohuwika: warning: cannot write trace {}: ",
        blocker.display()
    );
    assert!(
        r.err.starts_with(&prefix) && r.err.ends_with("; trace off\n"),
        "{}",
        r.err
    );
    assert_eq!(r.err.lines().count(), 1);
}

#[test]
fn c7_compare_reports_and_exits_0() {
    let d = Dir::new("c7");
    let (old, new) = (d.path().join("old.jsonl"), d.path().join("new.jsonl"));
    write_trace(&old, &[("A", 1000), ("A", 1000), ("B", 10)]);
    write_trace(&new, &[("A", 1500), ("A", 1500), ("C", 10)]);
    let r = cli(&[
        "trace",
        "compare",
        &old.to_string_lossy(),
        &new.to_string_lossy(),
    ]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let a = r
        .out
        .lines()
        .find(|l| l.starts_with("A "))
        .expect("row of A");
    assert_eq!(a.matches("+50 %").count(), 2, "{a}");
    assert!(
        r.out
            .lines()
            .any(|l| l.starts_with("B ") && l.contains(" gone ")),
        "{}",
        r.out
    );
    assert!(
        r.out
            .lines()
            .any(|l| l.starts_with("C ") && l.contains(" new ")),
        "{}",
        r.out
    );

    let j = cli(&[
        "trace",
        "compare",
        "--json",
        &old.to_string_lossy(),
        &new.to_string_lossy(),
    ]);
    let v: Value = serde_json::from_str(&j.out).expect("JSON report");
    assert_eq!(v[0]["tool"], "A");
    assert_eq!(v[0]["total_change_percent"], 50.0);
}

#[test]
fn c8_fail_above_exits_1_and_names_the_tool() {
    let d = Dir::new("c8");
    let (old, new) = (d.path().join("old.jsonl"), d.path().join("new.jsonl"));
    write_trace(&old, &[("A", 1000), ("B", 100)]);
    write_trace(&new, &[("A", 1500), ("B", 110)]);
    let (o, n) = (old.to_string_lossy(), new.to_string_lossy());
    let r = cli(&["trace", "compare", &o, &n, "--fail-above", "20"]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "lohuwika: error: tool A grew +50 % in total result_bytes, more than --fail-above 20 %\n\
         lohuwika: error: tool A grew +50 % in median result_bytes, more than --fail-above 20 %\n"
    );
    // B grew 10 %: below the limit, not named. With a limit of 50 % nothing fails.
    let r = cli(&["trace", "compare", &o, &n, "--fail-above", "50"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

#[test]
fn c11_stats_skips_corrupt_lines() {
    let d = Dir::new("c11");
    let f = d.path().join("t.jsonl");
    fs::write(
        &f,
        format!("{}\n{{broken\n{}\n", line(1, "A", 10), line(2, "A", 30)),
    )
    .expect("write");
    let r = cli(&["trace", "stats", &f.to_string_lossy()]);
    assert_eq!(r.code, 0);
    assert_eq!(
        r.err,
        format!(
            "lohuwika: warning: skipped corrupt line 2 in {}\n",
            f.display()
        )
    );
    assert!(
        r.out
            .starts_with("trace stats: 2 calls, 1 tools, 1 files\n"),
        "{}",
        r.out
    );
    let row = r
        .out
        .lines()
        .find(|l| l.starts_with("A "))
        .expect("row of A");
    let cols: Vec<&str> = row.split_whitespace().collect();
    assert_eq!(cols, vec!["A", "2", "40", "30", "11", "1", "0"]);

    let j = cli(&["trace", "stats", "--json", &f.to_string_lossy()]);
    let v: Value = serde_json::from_str(&j.out).expect("JSON report");
    assert_eq!(v["tools"][0]["result_bytes"], 40);
    assert_eq!(
        v["warnings"][0],
        format!("skipped corrupt line 2 in {}", f.display())
    );
}

#[test]
fn trace_command_input_errors() {
    let d = Dir::new("input-err");
    let missing = d.path().join("missing.jsonl");
    let r = cli(&["trace", "stats", &missing.to_string_lossy()]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.starts_with(&format!(
            "lohuwika: error: cannot read '{}': ",
            missing.display()
        )),
        "{}",
        r.err
    );
    let r = cli(&["trace", "stats", &d.s()]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!(
            "lohuwika: error: no trace files (*.jsonl) in '{}'\n",
            d.path().display()
        )
    );
}

#[test]
fn trace_usage_errors() {
    let hint = "Run 'lohuwika --help' for usage.\n";
    for (args, msg) in [
        (vec!["--trace"], "option --trace needs a directory"),
        (vec!["--trace="], "option --trace needs a directory"),
        (vec!["trace"], "trace needs 'stats' or 'compare'"),
        (vec!["trace", "show"], "unknown trace command 'show'"),
        (
            vec!["trace", "stats"],
            "trace stats needs one trace file or directory",
        ),
        (
            vec!["trace", "stats", "a", "b"],
            "trace stats needs one trace file or directory",
        ),
        (
            vec!["trace", "stats", "--fail-above", "5", "a"],
            "unknown option '--fail-above'",
        ),
        (
            vec!["trace", "compare", "a"],
            "trace compare needs an old and a new trace",
        ),
        (
            vec!["trace", "compare", "a", "b", "--fail-above", "x"],
            "option --fail-above needs a percentage >= 0, got 'x'",
        ),
        (
            vec!["trace", "compare", "a", "b", "--fail-above", "-1"],
            "option --fail-above needs a percentage >= 0, got '-1'",
        ),
        (
            vec!["trace", "compare", "a", "b", "--fail-above"],
            "option --fail-above needs a percentage >= 0, got ''",
        ),
    ] {
        let r = cli(&args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(r.err, format!("lohuwika: error: {msg}\n{hint}"), "{args:?}");
        assert_eq!(r.out, "", "{args:?}");
    }
}

#[test]
fn help_lists_the_trace_commands() {
    let r = cli(&["--help"]);
    assert_eq!(r.code, 0);
    for s in [
        "--trace <dir>",
        "LOHUWIKA_TRACE",
        "lohuwika trace stats",
        "lohuwika trace compare",
        "--fail-above",
    ] {
        assert!(r.out.contains(s), "help misses {s}");
    }
}

#[test]
fn fail_above_counts_growth_from_zero_as_infinite() {
    // Cleanup 084: growth from 0 bytes had only a unit test of the text.
    let d = Dir::new("inf");
    let (old, new) = (d.path().join("old.jsonl"), d.path().join("new.jsonl"));
    write_trace(&old, &[("A", 0), ("B", 100)]);
    write_trace(&new, &[("A", 100), ("B", 100)]);
    let (o, n) = (old.to_string_lossy(), new.to_string_lossy());
    let r = cli(&["trace", "compare", &o, &n, "--fail-above", "1000000"]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err
            .lines()
            .all(|l| l.starts_with("lohuwika: error: tool A grew +inf %")),
        "{}",
        r.err
    );
    assert!(!r.err.is_empty());
}

#[test]
fn trace_equals_form_records_a_run() {
    // Cleanup 084: `--trace=<dir>` had only the empty-value error test.
    let d = Dir::new("eq");
    let netlist = fixture(CLI_FIXTURES, "rc_ok.cir");
    let r = cli(&[&format!("--trace={}", d.s()), "run", &netlist]);
    assert_eq!(r.code, 0, "{}", r.err);
    let recs = records(d.path());
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0]["tool"], "run");
}

// 088 C3, C4: `version` and `help` only when they ran.
#[test]
fn tool_name_is_the_command_that_ran() {
    for (args, code, tool) in [
        (&["--version"][..], 0, "version"),
        (&["--version", "--json"], 0, "version"),
        (&["--help"], 0, "help"),
        (&[], 0, "help"),
        (&["--version", "x"], 2, "usage"),
        (&["--version", "--json", "x"], 2, "usage"),
        (&["--help", "x"], 2, "usage"),
        (&["--nope"], 2, "usage"),
        (&["nope"], 2, "nope"),
    ] {
        let d = Dir::new("tool");
        let path = d.s();
        let r = cli(&[&["--trace", path.as_str()], args].concat());
        assert_eq!(r.code, code, "{args:?}");
        let recs = records(d.path());
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0]["tool"], tool, "{args:?}");
        assert_eq!(recs[0]["result_bytes"], r.out.len(), "{args:?}");
    }
}

/// Cells of every table row of a page, unescaped; the class of the row first.
fn page_rows(page: &str) -> Vec<Vec<String>> {
    let plain = |s: &str| {
        let s = s.replace("&lt;", "<").replace("&gt;", ">");
        let s = s.replace("&quot;", "\"").replace("&#39;", "'");
        s.replace("&amp;", "&")
    };
    page.split("<tr")
        .skip(1)
        .map(|r| {
            let r = r.split("</tr>").next().expect("row");
            let class = r.split('>').next().unwrap_or("").trim().to_owned();
            let cells = r.split("<td").skip(1).map(|c| {
                let c = c.split_once('>').expect("cell").1;
                plain(c.split("</td>").next().expect("cell"))
            });
            std::iter::once(class).chain(cells).collect()
        })
        .collect()
}

/// LoHuWiKa#075 C1, C4, C5: the page holds the numbers of `--json`, escaped, without links.
#[test]
fn html_stats_equal_the_json_answer() {
    let d = Dir::new("html-stats");
    let (f, page) = (d.path().join("t.jsonl"), d.path().join("s.html"));
    let mut text: Vec<String> = vec![
        line(1, "A", 1000),
        line(2, "A", 21).replace("\"duration_ms\":1.0", "\"duration_ms\":2.345"),
        line(3, "<b>x</b> & \"y\"", 30),
    ];
    for k in 4..7 {
        let call = line(k, "C", 0).replace(&format!("{{\"seq\":{k}}}"), "{\"p\":\"<i>\"}");
        text.push(
            call.replace("\"error_code\":null", "\"error_code\":\"E1\"")
                .replace("\"error_text\":null", "\"error_text\":\"a < b\""),
        );
    }
    fs::write(&f, text.join("\n")).expect("write");
    let (from, to) = (f.to_string_lossy(), page.to_string_lossy());
    let plain = cli(&["trace", "stats", &from, "--json"]);
    let r = cli(&["trace", "stats", &from, "--json", "--html", &to]);
    assert_eq!((r.code, r.err.as_str(), &r.out), (0, "", &plain.out));
    let html = fs::read_to_string(&page).expect("page");
    let rows = page_rows(&html);
    let v: Value = serde_json::from_str(&r.out).expect("JSON");
    // Every row of the JSON tables is a row of the page.
    let row = |entry: &Value, keys: &[&str]| -> bool {
        rows.iter().any(|cells| {
            cells.len() == keys.len() + 1
                && keys.iter().zip(&cells[1..]).all(|(k, c)| match &entry[*k] {
                    Value::Number(n) => c.parse::<f64>().ok() == n.as_f64(),
                    Value::String(s) if *k == "file" => s.ends_with(c.as_str()) && !c.contains('/'),
                    Value::String(s) => c == s,
                    other => {
                        let text = other.to_string();
                        c == &text
                    }
                })
        })
    };
    let tables: [(&str, &[&str], usize); 4] = [
        (
            "tools",
            &[
                "tool",
                "calls",
                "result_bytes",
                "max_result_bytes",
                "result_tokens_est",
                "median_duration_ms",
                "errors",
            ],
            3,
        ),
        (
            "largest",
            &["tool", "seq", "result_bytes", "file", "line"],
            6,
        ),
        (
            "repeats",
            &["tool", "args", "count", "first_seq", "span_ms"],
            1,
        ),
        (
            "error_loops",
            &["tool", "error_code", "error_text", "count", "first_seq"],
            1,
        ),
    ];
    for (name, keys, count) in tables {
        let entries = v[name].as_array().expect("list");
        assert_eq!(entries.len(), count, "{name}");
        for e in entries {
            assert!(row(e, keys), "{name}: {e} not in {rows:?}");
        }
    }
    // The check itself notices a wrong number.
    let mut wrong = v["tools"][0].clone();
    wrong["result_bytes"] = json!(1022);
    assert!(!row(&wrong, tables[0].1));
    assert_eq!(html.matches("<rect ").count(), 6);
    assert!(html.contains("&lt;b&gt;x&lt;/b&gt; &amp; &quot;y&quot;"));
    for bad in ["<b>x", "<i>", "http:", "https:", "src=", "href=", "<script"] {
        assert!(!html.contains(bad), "{bad}");
    }
    assert!(!html.contains(&d.s()), "local folder in the page");
}

/// LoHuWiKa#075 C2, C3: only rows above `--fail-above` are red, exit code as without `--html`.
#[test]
fn html_compare_marks_rows_above_the_limit() {
    let d = Dir::new("html-compare");
    let (old, new) = (d.path().join("old.jsonl"), d.path().join("new.jsonl"));
    write_trace(&old, &[("A", 1000), ("B", 100), ("G", 1)]);
    write_trace(&new, &[("A", 1200), ("B", 101), ("N", 5000)]);
    let page = d.path().join("c.html");
    let (old, new, to) = (
        old.to_string_lossy(),
        new.to_string_lossy(),
        page.to_string_lossy(),
    );
    for (limit, code, red) in [("10", 1, vec!["A"]), ("50", 0, vec![])] {
        let args = ["trace", "compare", &old, &new, "--fail-above", limit];
        let plain = cli(&args);
        let r = cli(&[&args[..], &["--html", &to]].concat());
        assert_eq!((r.code, &r.out, &r.err), (code, &plain.out, &plain.err));
        assert_eq!(plain.code, code);
        let html = fs::read_to_string(&page).expect("page");
        let rows = page_rows(&html);
        let marked: Vec<&str> = rows
            .iter()
            .filter(|r| r[0].contains("over"))
            .map(|r| r[1].as_str())
            .collect();
        assert_eq!(marked, red, "{limit}");
        let a = rows
            .iter()
            .find(|r| r.len() > 1 && r[1] == "A")
            .expect("row A");
        assert_eq!(
            a[2..],
            ["both", "1000", "1200", "+20 %", "1000", "1200", "+20 %"]
        );
        let n = rows
            .iter()
            .find(|r| r.len() > 1 && r[1] == "N")
            .expect("row N");
        assert_eq!(n[2..], ["new", "0", "5000", "-", "0", "5000", "-"]);
    }
}

/// LoHuWiKa#075 C6, C7, C8: folder missing, empty trace, no file name.
#[test]
fn html_errors_and_the_empty_trace() {
    let d = Dir::new("html-errors");
    let f = d.path().join("t.jsonl");
    fs::write(&f, "").expect("write");
    let (from, page) = (f.to_string_lossy(), d.path().join("s.html"));
    for args in [
        &["trace", "stats", &from][..],
        &["trace", "compare", &from, &from][..],
    ] {
        let r = cli(&[args, &["--html", &page.to_string_lossy()]].concat());
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let html = fs::read_to_string(&page).expect("page");
        assert!(html.contains("<p>no calls in trace</p>") && !html.contains("<table"));
        let bad = d.path().join("none").join("s.html");
        let r = cli(&[args, &["--html", &bad.to_string_lossy()]].concat());
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        let want = format!("lohuwika: error E1013: cannot write {}: ", bad.display());
        assert!(
            r.err.starts_with(&want) && r.err.lines().count() == 1,
            "{}",
            r.err
        );
        for last in [&["--html"][..], &["--html", "--json"][..]] {
            let r = cli(&[args, last].concat());
            let want = "lohuwika: error: option --html needs a file name\n";
            assert!(r.code == 2 && r.err.starts_with(want), "{}", r.err);
        }
    }
}
