// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#060: `.fft`, `--fft-out` and the figures of a spectrum in `.meas` (eval C1 to C12).

use crate::support;

use std::fmt::Write;

use lohuwika_math::random::Random;
use support::{broken_links, cli, meas_value, repo_doc, Run, Scratch};

/// 1 kHz, 1 V, 10 periods, and `more` on top; then `lines`.
fn sine(more: &str, lines: &str) -> String {
    format!(
        "t\nV1 a 0 SIN(0 1 1k)\nB1 out 0 V={{v(a){more}}}\nR1 out 0 1k\n\
         .tran 1u 10m 0 1u\n{lines}.end\n"
    )
}

/// 1 % at 2 kHz.
const SECOND: &str = "+0.01*sin(2*3.14159265358979*2000*time)";

fn run(s: &mut Scratch, net: &str, args: &[&str]) -> Run {
    let net = s.write("n.cir", net);
    cli(&[&["run", net.as_str(), "--save", "v(out)"], args].concat())
}

/// Columns of the first row of the `.fft` table: signal, fund_hz, amplitude, unit, thd_%,
/// snr_db, sinad_db, sfdr_db, enob_bit.
fn row(r: &Run) -> Vec<String> {
    let mut lines = r.err.lines().skip_while(|l| !l.starts_with("signal "));
    let cells = |l: &str| l.split('|').map(|c| c.trim().to_owned()).collect();
    let head: Vec<String> = cells(lines.next().unwrap_or_else(|| panic!("{}", r.err)));
    assert_eq!(
        head.join(" "),
        "signal fund_hz amplitude unit thd_% snr_db sinad_db sfdr_db enob_bit"
    );
    cells(lines.next().expect("a row"))
}

fn num(cells: &[String], k: usize) -> f64 {
    cells[k].parse().unwrap_or_else(|_| panic!("{cells:?}"))
}

#[test]
fn c1_a_second_harmonic_of_one_percent() {
    let mut s = Scratch::new();
    for window in ["", " window=hann", " window=blackman", " from=1m to=9.3m"] {
        let r = run(
            &mut s,
            &sine(SECOND, &format!(".fft v(out){window}\n")),
            &[],
        );
        assert_eq!(r.code, 0, "{}", r.err);
        let c = row(&r);
        assert_eq!((c[0].as_str(), c[3].as_str()), ("v(out)", "V"));
        assert!((num(&c, 1) - 1000.0).abs() < 5.0, "{window} {c:?}");
        assert!((num(&c, 2) - 1.0).abs() < 1e-3, "{window} {c:?}");
        assert!((num(&c, 4) - 1.0).abs() < 0.05, "{window} {c:?}");
    }
}

#[test]
fn c2_a_pure_sine() {
    let mut s = Scratch::new();
    let r = run(&mut s, &sine("", ".fft v(out) window=rect\n"), &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let c = row(&r);
    assert!(num(&c, 4) < 0.01, "{c:?}");
    assert!(num(&c, 7) > 80.0, "{c:?}");
}

#[test]
fn c3_eight_bits() {
    // Steps of 1/128 from -1 to 1: 256 values.
    let mut s = Scratch::new();
    let net = "t\nV1 a 0 SIN(0 0.998 997)\n\
         B1 out 0 V={floor(v(a)*128+0.5)/128}\nR1 out 0 1k\n.tran 1u 20m 0 0.5u\n\
         .fft v(out) n=16384 fund=997\n.end\n";
    let r = run(&mut s, net, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let c = row(&r);
    assert!((num(&c, 8) - 8.0).abs() < 0.3, "{c:?}");
}

#[test]
fn c4_the_spectrum_as_a_file() {
    let mut s = Scratch::new();
    let (one, two) = (s.path("f.csv"), s.path("f-2.csv"));
    let lines = ".fft v(out) n=1024\n.fft v(a) n=64\n";
    let r = run(
        &mut s,
        &sine(SECOND, lines),
        &["--fft-out", one.to_str().expect("path")],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let read = |p: &std::path::Path| -> Vec<Vec<f64>> {
        let text = std::fs::read_to_string(p).expect("spectrum");
        let rows = text
            .strip_prefix("freq_hz,magnitude_db,phase_deg\n")
            .expect("header");
        let cells = |l: &str| l.split(',').map(|c| c.parse().expect("number")).collect();
        rows.lines().map(cells).collect()
    };
    let rows = read(&one);
    assert_eq!(rows.len(), 513);
    let top = rows
        .iter()
        .max_by(|a, b| a[1].total_cmp(&b[1]))
        .expect("rows");
    assert_eq!(top[0], 1000.0);
    assert!(
        top[1].abs() < 0.01 && (top[2] + 90.0).abs() < 0.1,
        "{top:?}"
    );
    let second = &rows[20];
    assert_eq!(second[0], 2000.0);
    assert!((second[1] + 40.0).abs() < 0.05, "{second:?}");
    assert_eq!(read(&two).len(), 33);
}

#[test]
fn c5_too_few_samples() {
    let mut s = Scratch::new();
    let net = "t\nV1 out 0 SIN(0 1 1k)\nR1 out 0 1k\n.tran 100u 2.9m 0 100u\n.fft v(out)\n.end\n";
    let r = {
        let net = s.write("n.cir", net);
        cli(&["run", &net, "--fixed-step"])
    };
    assert_eq!(r.code, 1, "{}", r.err);
    assert_eq!(
        r.err,
        "error E1030: .fft v(out): only 30 samples in window, need 64\n"
    );
    // The waveform is written: header and 30 rows.
    assert_eq!(r.out.lines().count(), 31);
}

#[test]
fn c6_noise_has_no_fundamental() {
    let mut s = Scratch::new();
    let mut r = Random::new(60);
    let mut points = String::new();
    for k in 0..1100 {
        let _ = write!(points, "{}u {} ", k, 2.0 + 0.1 * r.gauss());
    }
    let net = |fund: &str| {
        let lines = format!("R1 out 0 1k\n.tran 1u 1.024m 0 1u\n.fft v(out) n=1024{fund}\n.end\n");
        format!("t\nV1 out 0 PWL({points})\n{lines}")
    };
    let none = run(&mut s, &net(""), &[]);
    assert_eq!(none.code, 1, "{}", none.err);
    assert_eq!(
        none.err,
        "error E1031: .fft v(out): no fundamental found; set fund=<f>\n"
    );
    let set = run(&mut s, &net(" fund=100k"), &[]);
    assert_eq!(set.code, 0, "{}", set.err);
    assert_eq!(row(&set)[1], "100000");
}

#[test]
fn c7_harmonics_above_nyquist() {
    let mut s = Scratch::new();
    let net = "t\nV1 out 0 SIN(0 1 400k)\nR1 out 0 1k\n.tran 10n 1.024m 0 10n\n\
               .fft v(out) n=1024\n.end\n";
    let r = run(&mut s, net, &[]);
    assert_eq!(r.code, 0, "{}", r.err);
    let notices: String = (2..=10)
        .map(|k| format!("notice: harmonic {k} above Nyquist, not counted\n"))
        .collect();
    assert!(r.err.starts_with(&notices), "{}", r.err);
    let c = row(&r);
    assert!((num(&c, 1) - 4e5).abs() < 2e3, "{c:?}");
    assert_eq!(c[4], "-");
}

#[test]
fn c8_c9_figures_as_measurements_with_limits() {
    let mut s = Scratch::new();
    let lines = |max: &str| {
        format!(
            ".meas tran t thd v(out)\n.check t max={max}\n.meas tran a snr v(out) window=rect\n\
             .meas tran b sinad v(out) n=4096\n.meas tran c sfdr v(out) fund=1k\n\
             .meas tran d enob v(out) from=1m to=9m\n"
        )
    };
    let pass = run(&mut s, &sine(SECOND, &lines("2")), &[]);
    assert_eq!(pass.code, 0, "{}", pass.err);
    let v = |name: &str| meas_value(&pass.err, name);
    assert!((v("t") - 1.0).abs() < 0.05);
    assert!(v("a") > 80.0);
    assert!((v("b") - 40.0).abs() < 0.1 && (v("c") - 40.0).abs() < 0.1);
    assert!((v("d") - (40.0 - 1.76) / 6.02).abs() < 0.02);
    for unit in ["| %  ", "| dB ", "| bit "] {
        assert!(pass.err.contains(unit), "{unit}: {}", pass.err);
    }
    let fail = run(&mut s, &sine(SECOND, &lines("0.5")), &[]);
    assert_eq!(fail.code, 3, "{}", fail.err);
    assert!(
        fail.err.ends_with("error E1001: 1 of 1 checks failed\n"),
        "{}",
        fail.err
    );
}

#[test]
fn c10_a_file_without_a_spectrum() {
    let mut s = Scratch::new();
    let out = s.path("f.csv");
    let r = run(
        &mut s,
        &sine("", ""),
        &["--fft-out", out.to_str().expect("path")],
    );
    assert_eq!(r.code, 2);
    assert_eq!(
        r.err,
        "lohuwika: error E1032: --fft-out needs a .fft directive\n\
         Run 'lohuwika --help' for usage.\n"
    );
    assert!(r.out.is_empty() && !out.exists());
    let r = run(&mut s, &sine("", ".fft v(out)\n"), &["--fft-out"]);
    assert_eq!(r.code, 2);
    assert!(r.err.contains("option --fft-out needs a file name"));
    let missing = s.path("none").join("f.csv");
    let missing = missing.to_str().expect("path");
    let r = run(&mut s, &sine("", ".fft v(out)\n"), &["--fft-out", missing]);
    assert_eq!(r.code, 1);
    let want = format!("lohuwika: error: cannot write '{missing}'\n");
    assert!(r.err.contains(&want), "{}", r.err);
}

#[test]
fn wrong_lines_stop_before_the_run() {
    let mut s = Scratch::new();
    let usage = "expected v(<net>), v(<a>,<b>) or i(<element>)";
    for (line, why) in [
        (".fft", "E1002: .fft ?: signal missing (line 6)"),
        (".fft out", "E1002: .fft ?: expected v(...) or i(...), got 'out' (line 6)"),
        (".fft v out", &format!("E1002: .fft ?: {usage} (line 6)")),
        (".fft v(x)", "E1000: .fft: unknown signal 'v(x)'"),
        (
            ".fft v(out) window=flat",
            "E1002: .fft v(out): window= needs rect, hann or blackman, got 'flat' (line 6)",
        ),
        (
            ".fft v(out) window=rect window=hann",
            "E1002: .fft v(out): window= given twice (line 6)",
        ),
        (".fft v(out) n=64 n=64", "E1002: .fft v(out): n= given twice (line 6)"),
        (
            ".fft v(out) n=1000",
            "E1002: .fft v(out): n= needs a power of 2 from 64 to 1048576 (line 6)",
        ),
        (
            ".fft v(out) n=2097152",
            "E1002: .fft v(out): n= needs a power of 2 from 64 to 1048576 (line 6)",
        ),
        (
            ".fft v(out) fund=0",
            "E1002: .fft v(out): fund= needs a frequency above 0 (line 6)",
        ),
        (".fft v(out) from=5m to=2m", "E1002: .fft v(out): empty window (line 6)"),
        (".fft v(out) to=11m", "E1002: .fft v(out): empty window (line 6)"),
        (
            ".fft v(out) at=1m",
            "E1002: .fft v(out): unexpected 'at=' (allowed: from=, to=, n=, window=, fund=) (line 6)",
        ),
        (".fft v(out) fast", "E1002: .fft v(out): unexpected 'fast' (line 6)"),
        (
            ".meas tran t thd v(out) n=65",
            "E1002: .meas t: n= needs a power of 2 from 64 to 1048576 (line 6)",
        ),
    ] {
        let r = run(&mut s, &sine("", &format!("{line}\n")), &[]);
        assert_eq!(r.code, 1, "{line}: {}", r.err);
        let want = format!(":6: error {why}\n");
        assert!(r.err.ends_with(&want), "{line}: {}", r.err);
        assert!(r.out.is_empty());
    }
}

#[test]
fn a_fundamental_outside_the_spectrum() {
    let mut s = Scratch::new();
    let lines = ".fft v(out) n=64 fund=5k\n.meas tran t thd v(out) n=64 fund=50\n";
    let r = run(&mut s, &sine("", lines), &[]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        "error E1005: .meas t: fund=50 not between 100 and 3200 Hz\n\
         error E1005: .fft v(out): fund=5000 not between 100 and 3200 Hz\n"
    );
}

#[test]
fn runs_without_a_spectrum_say_so() {
    let mut s = Scratch::new();
    let net = s.write("r.cir", &sine("", ".fft v(out)\n"));
    let r = cli(&["run", &net, "--record", "none"]);
    assert_eq!(r.code, 1);
    let want =
        format!("{net}:6: error E1073: .fft v(out): needs the whole run, not with --record none\n");
    assert_eq!(r.err, want);
    let r = cli(&["run", &net, "--record", "none", "--fft-out", "f"]);
    assert_eq!(r.code, 2);
    assert!(r
        .err
        .contains("--fft-out cannot be used with --record none"));

    let step = sine(
        "",
        ".fft v(out)\n.step param r list 1 2\n.param r=1\nR2 out 0 {r}\n",
    );
    let step = s.write("s.cir", &step);
    for (args, what) in [
        (vec!["run", &step], ".step"),
        (vec!["run", &net, "--mc", "2", "--seed", "1"], "--mc"),
        (vec!["run", &net, "--wc"], "--wc"),
    ] {
        let r = cli(&args);
        let notice = format!("notice: .fft is not evaluated with {what}; use .meas tran");
        assert!(r.err.contains(&notice), "{what}: {}", r.err);
        assert!(!r.err.contains("signal |"), "{what}");
        let r = cli(&[args.as_slice(), &["--fft-out", "f"]].concat());
        assert_eq!(r.code, 2);
        let refused = format!("--fft-out cannot be used with {what}");
        assert!(r.err.contains(&refused), "{what}: {}", r.err);
    }
}

#[test]
fn c11_c12_the_links_of_the_page() {
    let (doc, dir) = repo_doc("docs/api/fft.md");
    assert_eq!(broken_links(&doc, &dir), Vec::<String>::new());
    let bad = doc.replacen("(measurements.md", "(no-measurements.md", 1);
    assert_ne!(bad, doc);
    let found = broken_links(&bad, &dir);
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("no-measurements.md"), "{found:?}");
}
