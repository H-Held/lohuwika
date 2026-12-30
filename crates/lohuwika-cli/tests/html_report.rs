// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#071: `lohuwika run --report html <file>` and `--report-signals`.

use crate::support;

use support::{cli, Run, Scratch};

const MEAS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/meas");
const RC: &str = "t\nV1 in 0 PULSE(0 5 0 1u 1u 1m 2m)\nR1 in out 1k\nC1 out 0 100n\n";

/// Run `netlist` with an HTML report; the run and the page.
fn page(s: &Scratch, netlist: &str, args: &[&str]) -> (Run, String) {
    let file = s.path("r.html").to_string_lossy().into_owned();
    let csv = s.path("r.csv").to_string_lossy().into_owned();
    let mut all = vec!["run", netlist, "--report", "html", &file];
    if !args.contains(&"none") {
        all.extend(["-o", &csv]);
    }
    all.extend(args);
    let r = cli(&all);
    let html = std::fs::read_to_string(&file).unwrap_or_else(|e| panic!("{e}: {}", r.err));
    (r, html)
}

/// Texts of the elements `tag` of the page.
fn all<'a>(html: &'a str, tag: &str) -> Vec<&'a str> {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    html.split(&open)
        .skip(1)
        .filter_map(|p| p.split_once('>')?.1.split_once(&close).map(|(t, _)| t))
        .collect()
}

/// Labels of the plots: `voltage over time: v(a) v(b)`.
fn plots(html: &str) -> Vec<&str> {
    html.split("aria-label=\"")
        .skip(1)
        .filter_map(|p| p.split('"').next())
        .collect()
}

/// C1, C3, C9: one file without outside links, with name, version and the checks.
#[test]
fn c1_c3_c9_one_page_with_the_checks() {
    let s = Scratch::new();
    let net = format!("{MEAS}/rc_check_pass.cir");
    let plain = cli(&["run", &net]);
    let (r, html) = page(&s, &net, &[]);
    assert_eq!((r.code, &r.err), (0, &plain.err));
    assert!(html.starts_with("<!DOCTYPE html>\n") && html.ends_with("</html>\n"));
    for bad in ["<script", "src=", "href=", "http://", "https://", "url("] {
        assert!(!html.contains(bad), "{bad}");
    }
    assert_eq!(all(&html, "h1"), ["LoHuWiKa: rc_check_pass.cir"]);
    let version = format!(
        "<th>LoHuWiKa version</th><td>{}</td>",
        lohuwika_core::version::version()
    );
    assert!(html.contains(&version));
    assert!(html.contains("<td class=\"pass\">PASS</td>") && !html.contains(">FAIL<"));
    assert!(html.contains("<th>analysis</th><td>transient</td>"));
    assert!(html.contains(" UTC</td>") && html.contains(" ms</td>"));
    // A shared page holds no local folder.
    assert!(!html.contains(MEAS));
}

/// C4: a failed check is red, the exit code stays.
#[test]
fn c4_a_failed_check_is_shown_and_exits_3() {
    let mut s = Scratch::new();
    let text = format!("{RC}.tran 1u 1m\n.meas tran top max v(out)\n.check top max=1\n");
    let net = s.write("n.cir", &text);
    let (r, html) = page(&s, &net, &[]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(html.contains("<td class=\"fail\">FAIL</td>"));
    assert!(html.contains("<th>result</th><td class=\"fail\">FAILED</td>"));
    assert!(html.contains("<li>E1001: 1 of 1 checks failed</li>"));
}

/// C5, C11: the netlist is on the page as text.
#[test]
fn c5_c11_the_netlist_is_escaped() {
    let mut s = Scratch::new();
    let text = format!("{RC}* <script>alert(1)</script> & \"x\"\n.tran 1u 1m\n");
    let net = s.write("n.cir", &text);
    let (r, html) = page(&s, &net, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(!html.contains("<script"));
    let shown = all(&html, "pre")[0]
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&");
    assert_eq!(shown, text);
}

/// C2: 20 signals with 100 000 points are at most 5 MB; the curve keeps a one-sample spike.
#[test]
fn c2_twenty_long_signals_stay_small() {
    let mut s = Scratch::new();
    let mut text = String::from("t\nV1 n0 0 SIN(0 1 997k)\n");
    for k in 1..=20 {
        text += &format!("R{k} n{} n{k} 10\nC{k} n{k} 0 100p\n", k - 1);
    }
    text += "V2 p 0 PULSE(0 9 5.0003m 1n 1n 20n 1)\nR99 p 0 1k\n.tran 0.1u 10m 0 0.1u\n";
    let net = s.write("n.cir", &text);
    let list = (1..20).map(|k| format!("v(n{k})")).collect::<Vec<_>>();
    let list = format!("v(p),{}", list.join(","));
    let args = ["--fixed-step", "--report-signals", &list, "--timing"];
    let (r, html) = page(&s, &net, &args);
    assert_eq!(r.code, 0, "{}", r.err);
    let timing = r.err.lines().find(|l| l.starts_with('{')).expect("timing");
    let timing: serde_json::Value = serde_json::from_str(timing).expect("JSON");
    assert!(timing["samples"].as_u64() >= Some(100_000), "{timing}");
    assert_eq!(html.matches("<path class=\"c\"").count(), 20);
    assert!(
        html.len() > 500_000 && html.len() <= 5_000_000,
        "{}",
        html.len()
    );
    // The first plot goes up to 10 V for the spike of 9 V, the others stay at 1 V.
    let first = html.split("</svg>").next().expect("plot");
    assert!(first.contains("text-anchor=\"end\">10</text>"));
}

/// C10: currents have their own plot with the unit A, also of a resistor.
#[test]
fn c10_currents_have_the_unit_ampere() {
    let mut s = Scratch::new();
    let net = s.write("n.cir", &format!("{RC}.tran 1u 1m\n"));
    let (r, html) = page(&s, &net, &["--report-signals", "i(R1)"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(plots(&html), ["current over time: i(R1)"]);
    assert!(html.contains(">current [A]</text>") && !html.contains("[V]"));
    assert!(html.contains(">time [s]</text>"));
    // 5 V at 1 kOhm: the axis ends at 5 mA.
    assert!(html.contains("text-anchor=\"end\">5m</text>"));
    let list = "i(r1), V(in,out),v(OUT)";
    let (_, html) = page(&s, &net, &["--report-signals", list]);
    let want = [
        "voltage over time: V(in,out) v(OUT)",
        "current over time: i(r1)",
    ];
    assert_eq!(plots(&html), want);
}

/// C7: an unknown signal is a command line error; no report, no CSV.
#[test]
fn c7_an_unknown_signal_is_e1015() {
    let mut s = Scratch::new();
    let net = s.write("n.cir", &format!("{RC}.tran 1u 1m\n"));
    let (file, csv) = (s.path("r.html"), s.path("r.csv"));
    let (html, out) = (file.to_string_lossy(), csv.to_string_lossy());
    for bad in ["v(nope)", "i(c1)", "out", "v()", "i(r1,r1)"] {
        let list = format!("v(out),{bad}");
        let args = ["run", &net, "-o", &out, "--report", "html", &html];
        let r = cli(&[&args[..], &["--report-signals", &list]].concat());
        let text = format!(
            "lohuwika: error E1015: --report-signals: unknown signal '{bad}'\n\
             Run 'lohuwika --help' for usage.\n"
        );
        assert_eq!((r.code, r.err), (2, text));
        assert!(!file.exists() && !csv.exists());
    }
}

#[test]
fn bad_options_are_usage_errors() {
    let mut s = Scratch::new();
    let net = s.write("n.cir", &format!("{RC}.tran 1u 1m\n"));
    for (args, text) in [
        (
            &["--report-signals", "v(out)"][..],
            "error: option --report-signals needs --report html",
        ),
        (
            &["--report", "html", "x.html", "--report-signals", ""],
            "error: option --report-signals needs signals like v(out),i(R1)",
        ),
        (
            &["--report", "yaml", "x"],
            "error E1010: unknown report format 'yaml'; known: json, junit, html",
        ),
    ] {
        let r = cli(&[&["run", &net], args].concat());
        let text = format!("lohuwika: {text}\nRun 'lohuwika --help' for usage.\n");
        assert_eq!((r.code, r.err), (2, text));
    }
    let r = cli(&["run", &net, "--report", "html", "/nonexistent/r.html"]);
    assert_eq!(r.code, 1);
    let error = "lohuwika: error E1011: cannot write report /nonexistent/r.html: ";
    assert!(r.err.contains(error), "{}", r.err);
}

/// C8: the first 20 node voltages and a note; no note for 20.
#[test]
fn c8_more_than_twenty_signals_get_a_note() {
    let mut s = Scratch::new();
    for (nodes, note) in [
        (30, "20 of 30 signals shown; use --report-signals"),
        (20, ""),
    ] {
        let mut text = String::from("t\nV1 n1 0 SIN(0 1 1k)\n");
        for k in 2..=nodes {
            text += &format!("R{k} n{} n{k} 10\n", k - 1);
        }
        text += &format!("R1 n{nodes} 0 10\n.tran 10u 1m\n");
        let net = s.write("n.cir", &text);
        let (r, html) = page(&s, &net, &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert_eq!(html.matches("<path class=\"c\"").count(), 20);
        assert_eq!(plots(&html).len(), 4);
        assert_eq!(html.contains("signals shown"), !note.is_empty());
        assert_eq!(r.err.contains("signals shown"), !note.is_empty());
        if !note.is_empty() {
            assert!(html.contains(&format!("<p class=\"note\">{note}</p>")));
            assert!(r.err.contains(&format!("notice: --report html: {note}\n")));
        }
    }
}

/// Violated ratings and warnings are on the page, the file name without its folder.
#[test]
fn ratings_and_warnings_are_shown() {
    let mut s = Scratch::new();
    let text = format!("{RC}R2 in 0 1k pmax=1m\nR3 out 0 1meg pmax=1\n.tran 1u 1m\n.meas tran d trig v(out) val=9 rise=1 targ v(out) val=9 fall=1\n");
    let net = s.write("n.cir", &text);
    let (r, html) = page(&s, &net, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(html.contains("<tr class=\"over\"><td>r2</td><td>power</td><td>0.001 W</td>"));
    assert!(!html.contains("<td>r3</td>"));
    assert!(html.contains("<li>warning: .meas d: trig not reached</li>"));
    let fine = s.write("m.cir", &format!("{RC}R3 out 0 1meg pmax=1\n.tran 1u 1m\n"));
    let (_, html) = page(&s, &fine, &[]);
    assert!(html.contains("<p>no violations</p>"));
}

/// LoHuWiKa#251: messages about included files and library parts show no folder of the
/// command line, and `~` for the home folder. Standard error and the JSON report show it.
#[test]
fn messages_show_no_local_folder() {
    let mut s = Scratch::new();
    let root = s
        .path("")
        .to_string_lossy()
        .trim_end_matches(['/', '\\'])
        .to_owned();
    for sub in ["net/sub", "away", "lib/parts", "none"] {
        std::fs::create_dir_all(s.path(sub)).expect("folder");
    }
    let broken = "* one\n* two\nR1 a 0 abc\n";
    for file in ["net/inc.lib", "net/sub/inc.lib", "away/inc.lib"] {
        s.write(file, broken);
    }
    s.write(
        "lib/library.toml",
        "format_version = \"0.2\"\n[library]\nname = 5\n",
    );
    let library = format!("{root}/lib");
    let empty = format!("{root}/none");
    for (body, more, want) in [
        (".include inc.lib", &[][..], "<li>E1012: inc.lib:3: "),
        (".include sub/inc.lib", &[], "<li>E1012: sub/inc.lib:3: "),
        (
            &format!(".include {root}/away/inc.lib"),
            &[],
            "<li>E1012: ~/away/inc.lib:3: ",
        ),
        (
            "R1 a 0 1",
            &["--library", library.as_str()],
            ": lib/library.toml:",
        ),
        // LoHuWiKa#259: the folder itself.
        (
            "R1 a 0 1",
            &["--library", empty.as_str()],
            "<li>E0207: none: no library.toml<",
        ),
    ] {
        let net = s.write("net/n.cir", &format!("t\n{body}\n.tran 1u 1m\n.end\n"));
        let (page, json) = (s.path("r.html"), s.path("r.json"));
        let (page, json) = (page.to_string_lossy(), json.to_string_lossy());
        let r = std::process::Command::new(env!("CARGO_BIN_EXE_lohuwika"))
            .env("HOME", &root)
            .args([
                "run", &net, "--report", "html", &page, "--report", "json", &json,
            ])
            .args(more)
            .output()
            .expect("run");
        assert_eq!(r.status.code(), Some(1), "{body}");
        let html = std::fs::read_to_string(&*page).expect("page");
        let messages = html.split("<h2>Netlist</h2>").next().expect("messages");
        // Windows writes some paths with `\`, messages about libraries always have `/`.
        let slashes = |text: &str| text.replace("\\\\", "/").replace('\\', "/");
        let (messages, root) = (slashes(messages), slashes(&root));
        assert!(!messages.contains(&root), "{messages}");
        assert!(messages.contains(want), "{want}\n{messages}");
        let err = slashes(&String::from_utf8_lossy(&r.stderr));
        let json = slashes(&std::fs::read_to_string(&*json).expect("json"));
        assert!(err.contains(&root), "{err}");
        assert!(json.contains(&root), "{json}");
    }
}

/// Without a waveform the page still tells what happened.
#[test]
fn runs_without_a_waveform_have_a_page() {
    const NONE: &str = "<p class=\"note\">The run gave no waveform.</p>";
    let mut s = Scratch::new();
    let bad = s.write("bad.cir", "t\nR1 a 0 1k\nX1 a 0 nosuch\n.tran 1u 1m\n");
    let (r, html) = page(&s, &bad, &[]);
    assert_eq!(r.code, 1);
    assert!(html.contains("<td class=\"fail\">ERROR</td>") && html.contains(NONE));
    assert!(html.contains("<h2>Errors</h2>") && html.contains("X1 a 0 nosuch"));
    // The folder of the netlist is in the message, not on the page.
    let folder = s.path("").to_string_lossy().into_owned();
    assert!(r.err.contains(&folder) && !html.contains(&folder), "{html}");
    let net = s.write(
        "n.cir",
        &format!("{RC}.tran 1u 1m\n.meas tran m max v(in)\n"),
    );
    let (r, html) = page(&s, &net, &["--record", "none"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(html.contains(NONE) && html.contains("<tr><td>m</td><td class=\"n\">5</td>"));
}

/// The curves do not depend on what the CSV holds, and `--window` limits both.
#[test]
fn other_options_keep_their_output() {
    let mut s = Scratch::new();
    let text = format!("{RC}.tran 1u 1m\n.meas tran m max v(out)\n");
    let net = s.write("n.cir", &text);
    for args in [
        &["--save", "v(in)"][..],
        &["--record", "checks"],
        &["--window", "0.2m,0.4m"],
        &["--format", "bin"],
    ] {
        let out = s.path("plain").to_string_lossy().into_owned();
        let plain = cli(&[&["run", &net, "-o", &out], args].concat());
        let (r, html) = page(&s, &net, args);
        assert_eq!((r.code, plain.code), (0, 0), "{}", r.err);
        let read = |p| {
            let path = s.path(p).to_string_lossy().into_owned();
            if args.contains(&"bin") {
                // The file itself holds the time of the run.
                return cli(&["convert", &path]).out;
            }
            std::fs::read_to_string(&path).expect("file")
        };
        let csv = read("r.csv");
        assert!(
            csv.starts_with("time,v(") && read("plain") == csv,
            "{args:?}"
        );
        assert_eq!(plots(&html), ["voltage over time: v(in) v(out)"]);
        let window = args[0] == "--window";
        assert!(html.contains(">400u</text>"));
        assert_eq!(html.contains(">1m</text>"), !window, "{args:?}");
    }
}

/// Nets of library parts, by the names of the CSV.
#[test]
fn library_parts_are_found_by_name() {
    let s = Scratch::new();
    let data = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/library_parts");
    let (net, lib) = (
        format!("{data}/divider.cir"),
        format!("{}/library", support::ROOT),
    );
    let csv = cli(&["run", &net, "--library", &lib]);
    assert_eq!(csv.code, 0, "{}", csv.err);
    let head = csv.out.lines().next().expect("header").to_owned();
    let volts: Vec<&str> = head.split(',').filter(|n| n.starts_with("v(")).collect();
    let (r, html) = page(&s, &net, &["--library", &lib]);
    assert_eq!(r.code, 0, "{}", r.err);
    let shown: Vec<&str> = plots(&html)
        .iter()
        .flat_map(|p| p.split(' ').skip(3))
        .collect();
    assert_eq!(shown, volts);
}

#[test]
fn help_and_docs_name_the_format() {
    let help = cli(&["--help"]).out;
    assert!(help.contains("--report json|junit|html <file>"));
    assert!(help.contains("--report-signals <list>"));
    let (text, base) = support::repo_doc("docs/api/report.md");
    for word in ["--report html", "--report-signals", "E1015"] {
        assert!(text.contains(word), "{word}");
    }
    assert_eq!(support::broken_links(&text, &base), Vec::<String>::new());
}
