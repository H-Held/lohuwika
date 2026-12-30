// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#063: `.tol`, `lohuwika run --mc` / `--seed` / `--wc`.

use crate::support;

use support::{cli, Scratch, ROOT};

/// Divider 10 V, 2 x 1 kΩ (default tolerance 1 %), `vmid` at 5 µs.
fn divider(extra: &str) -> String {
    format!(
        "* divider\nV1 in 0 10\nR1 in mid 1k\nR2 mid 0 1k\n.tran 1u 10u\n\
         .meas tran vmid find v(mid) at=5u\n{extra}.end\n"
    )
}

/// Row of `name` in the statistics table: name, unit, min, max, mean, sigma, yield.
fn stats(err: &str, name: &str) -> Vec<String> {
    let line = err
        .lines()
        .find(|l| l.starts_with(&format!("{name} ")))
        .unwrap_or_else(|| panic!("{name} in {err}"));
    line.split('|').map(|c| c.trim().to_owned()).collect()
}

fn number(cell: &str) -> f64 {
    cell.parse().unwrap_or_else(|_| panic!("number: {cell}"))
}

/// Value column `name` of the CSV.
fn column(csv: &str, name: &str) -> Vec<f64> {
    let mut lines = csv.lines();
    let head: Vec<&str> = lines.next().expect("header").split(',').collect();
    let at = head.iter().position(|h| *h == name).expect("column");
    lines
        .map(|l| number(l.split(',').nth(at).expect("cell")))
        .collect()
}

/// Values of column `name` at time 0 (one per run).
fn per_run(csv: &str, name: &str) -> Vec<f64> {
    let time = column(csv, "time");
    column(csv, name)
        .into_iter()
        .zip(time)
        .filter(|(_, t)| *t == 0.0)
        .map(|(v, _)| v)
        .collect()
}

// C1, C11, C12: 1000 runs, mean 5 V, all within 1 %, one column per element.
#[test]
fn monte_carlo_divider() {
    let mut s = Scratch::new();
    let n = s.write("div.cir", &divider(""));
    let r = cli(&["run", "--mc", "1000", "--seed", "1", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("run,r1,r2,time,"), "{}", &r.out[..40]);
    let row = stats(&r.err, "vmid");
    assert!((number(&row[4]) - 5.0).abs() < 0.01, "{row:?}");
    assert!(
        number(&row[2]) >= 4.95 && number(&row[3]) <= 5.05,
        "{row:?}"
    );
    assert_eq!(row[6], "-");
    assert!(!r.err.contains("notice: seed"), "{}", r.err);
    let r1 = per_run(&r.out, "r1");
    assert_eq!(r1.len(), 1000);
    assert!(r1.iter().all(|v| (990.0..=1010.0).contains(v)));
    let n = s.write("wide.cir", &divider(".check vmid min=4.9 max=5.1\n"));
    let r = cli(&["run", "--mc", "100", "--seed", "5", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(stats(&r.err, "vmid")[6], "100/100");
    assert!(r.err.ends_with("yield 100/100\n"), "{}", r.err);
}

// C2, C3: same seed same bytes (also with other job counts), other seed other bytes; a
// seed is printed when none is given.
#[test]
fn seed_decides_the_values() {
    let mut s = Scratch::new();
    let n = s.write("div.cir", &divider(""));
    let a = cli(&["run", "--mc", "50", "--seed", "7", "--jobs", "1", &n]);
    let b = cli(&["run", "--mc", "50", "--seed", "7", "--jobs", "4", &n]);
    assert!(a.out == b.out);
    assert_eq!(a.err, b.err);
    let c = cli(&["run", "--mc", "50", "--seed", "8", &n]);
    assert!(a.out != c.out);
    let d = cli(&["run", "--mc", "3", &n]);
    assert_eq!(d.code, 0, "{}", d.err);
    let seed: u64 = d
        .err
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("notice: seed "))
        .and_then(|v| v.parse().ok())
        .expect("notice: seed <s>");
    let again = cli(&["run", "--mc", "3", "--seed", &seed.to_string(), &n]);
    assert!(again.out == d.out);
}

// C4: two elements, four corners, min and max of the divider.
#[test]
fn worst_case_corners() {
    let mut s = Scratch::new();
    let n = s.write("div.cir", &divider(""));
    let r = cli(&["run", "--wc", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.err
            .starts_with("notice: worst case: method corners, 4 runs\n"),
        "{}",
        r.err
    );
    let row = stats(&r.err, "vmid");
    assert!((number(&row[2]) - 4.95).abs() < 0.001, "{row:?}");
    assert!((number(&row[3]) - 5.05).abs() < 0.001, "{row:?}");
    assert_eq!(per_run(&r.out, "r1"), [990.0, 990.0, 1010.0, 1010.0]);
}

// C5: tight limits fail some runs: yield below n, exit 3.
#[test]
fn yield_below_all_runs_fails() {
    let mut s = Scratch::new();
    let n = s.write("tight.cir", &divider(".check vmid min=4.98 max=5.02\n"));
    let r = cli(&["run", "--mc", "1000", "--seed", "1", &n]);
    assert_eq!(r.code, 3, "{}", r.err);
    let y = stats(&r.err, "vmid")[6].clone();
    let passed: usize = y
        .strip_suffix("/1000")
        .and_then(|p| p.parse().ok())
        .expect("yield");
    assert!(passed < 1000 && passed > 0, "{y}");
    assert!(
        r.err.ends_with(&format!("error E1001: yield {y}\n")),
        "{}",
        r.err
    );
}

// C6: no `.tol` for C: C at 1 µF ± 10 % in the corners.
#[test]
fn capacitor_default_tolerance() {
    let mut s = Scratch::new();
    let n = s.write(
        "rc.cir",
        "* rc\nV1 in 0 1\nR1 in out 1k\nC1 out 0 1u\n.tol r 0\n.tran 1u 10u\n.end\n",
    );
    let r = cli(&["run", "--wc", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let c: Vec<f64> = per_run(&r.out, "c1");
    assert_eq!(c.len(), 2);
    assert!(
        (c[0] / 0.9e-6 - 1.0).abs() < 1e-12 && (c[1] / 1.1e-6 - 1.0).abs() < 1e-12,
        "{c:?}"
    );
}

// C7, C8, C9: errors.
#[test]
fn tolerance_errors() {
    let mut s = Scratch::new();
    let n = s.write("div.cir", &divider(""));
    let usage = |args: &[&str], text: &str| {
        let r = cli(args);
        assert_eq!(r.code, 2, "{args:?}");
        assert_eq!(
            r.err,
            format!("lohuwika: error {text}\nRun 'lohuwika --help' for usage.\n")
        );
    };
    usage(
        &["run", "--mc", "10", "--wc", &n],
        "E1060: choose --mc or --wc",
    );
    for bad in ["0", "100001", "x"] {
        usage(
            &["run", "--mc", bad, &n],
            "E1061: --mc needs 1 to 100000 runs",
        );
    }
    let r = cli(&["run", "--seed", "3", &n]);
    assert_eq!(r.code, 2);
    assert!(
        r.err.starts_with("lohuwika: error: --seed needs --mc\n"),
        "{}",
        r.err
    );
    let r = cli(&["run", "--wc", "--thin", "0.01", &n]);
    assert_eq!(r.code, 2);
    assert!(
        r.err
            .starts_with("lohuwika: error: --thin cannot be used with --wc\n"),
        "{}",
        r.err
    );
    let bad = s.write("bad.cir", &divider(".tol R99 5\n"));
    let r = cli(&["run", "--mc", "5", &bad]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{bad}:7: error E1062: .tol: unknown element 'r99'\n")
    );
    let bad = s.write("syntax.cir", &divider(".tol r 120\n"));
    let r = cli(&["run", "--wc", &bad]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .contains("error E1063: .tol r: percent must be 0 or more and below 100"),
        "{}",
        r.err
    );
    // Without --mc and --wc a `.tol` line changes nothing.
    let plain = cli(&["run", &n]);
    let with_tol = cli(&["run", &s.write("tol.cir", &divider(".tol r 5\n"))]);
    assert_eq!(with_tol.code, 0, "{}", with_tol.err);
    assert!(plain.out == with_tol.out);
}

// C10: 11 elements give 2048 corners: sensitivity method, at most 24 runs, right extremes.
#[test]
fn worst_case_sensitivity() {
    let mut s = Scratch::new();
    // Six 1k in series above mid, five 1k below: vmid = 10 * 5k / 11k.
    // R0 from t0 (10 V) to t1, ..., R10 from t10 to ground; mid is t6.
    let mut text = String::from("* chain\nV1 t0 0 10\n");
    for k in 0..11 {
        let to = if k == 10 {
            "0".to_owned()
        } else {
            format!("t{}", k + 1)
        };
        text.push_str(&format!("R{k} t{k} {to} 1k\n"));
    }
    text.push_str(".tran 1u 10u\n.meas tran vmid find v(t6) at=5u\n.end\n");
    let n = s.write("chain.cir", &text);
    let r = cli(&["run", "--wc", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let notice = r.err.lines().next().expect("notice");
    let runs: usize = notice
        .strip_prefix("notice: worst case: method sensitivity, ")
        .and_then(|t| t.strip_suffix(" runs"))
        .and_then(|t| t.parse().ok())
        .unwrap_or_else(|| panic!("{notice}"));
    assert!(runs <= 24, "{runs}");
    assert_eq!(per_run(&r.out, "r0").len(), runs);
    // Max: resistors above at -1 %, below at +1 %; min the other way.
    let high = 10.0 * 5.0 * 1.01 / (5.0 * 1.01 + 6.0 * 0.99);
    let low = 10.0 * 5.0 * 0.99 / (5.0 * 0.99 + 6.0 * 1.01);
    let row = stats(&r.err, "vmid");
    assert!((number(&row[3]) - high).abs() < 1e-4, "{row:?} {high}");
    assert!((number(&row[2]) - low).abs() < 1e-4, "{row:?} {low}");
    let r = cli(&[
        "run",
        "--wc",
        &s.write("nomeas.cir", &text.replace(".meas", "*")),
    ]);
    assert_eq!(r.code, 1);
    assert!(
        r.err
            .contains("error E1064: --wc with more than 1024 corners needs a .meas"),
        "{}",
        r.err
    );
}

// C13: `.tol R1 0` keeps R1 at its nominal value.
#[test]
fn zero_tolerance_keeps_the_value() {
    let mut s = Scratch::new();
    let n = s.write("zero.cir", &divider(".tol R1 0\n"));
    let r = cli(&["run", "--mc", "10", "--seed", "2", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(per_run(&r.out, "r1").iter().all(|v| *v == 1000.0));
    assert!(per_run(&r.out, "r2").iter().any(|v| *v != 1000.0));
}

// Cleanup 203 (C10): a part of a library without `.tol` is not toleranced, and `.tol` on the
// part instance without a parameter is E1062. Since LoHuWiKa#336 a part parameter can be
// toleranced (`t336_c1_part_parameter_in_monte_carlo`); the name of this test is older.
#[test]
fn library_parts_are_not_toleranced() {
    let mut s = Scratch::new();
    let parts = "* parts\nV1 in 0 5\nX1 in out generic_resistor r=1k\nR2 out 0 1k\n\
                 .tran 1u 2u\n.meas tran vout find v(out) at=1u\n";
    let library = format!("{ROOT}/library");
    let n = s.write("parts.cir", &format!("{parts}.end\n"));
    let r = cli(&["run", "--wc", "--library", &library, &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.starts_with("run,r2,time,"), "{}", &r.out[..40]);
    assert!(
        r.err
            .starts_with("notice: worst case: method corners, 2 runs\n"),
        "{}",
        r.err
    );
    let bad = s.write("bad.cir", &format!("{parts}.tol x1 5\n.end\n"));
    let r = cli(&["run", "--wc", "--library", &library, &bad]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{bad}:7: error E1062: .tol: unknown element 'x1'\n")
    );
}

// Cleanup 203 (C10): tolerance runs without `.tran` fail with E1063.
#[test]
fn tolerance_without_tran_fails() {
    let mut s = Scratch::new();
    let n = s.write("op.cir", "* op\nV1 a 0 1\nR1 a 0 1k\n.op\n.end\n");
    let r = cli(&["run", "--mc", "2", "--seed", "1", &n]);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(
        r.err.contains(&format!(
            "{n}: error E1063: --mc and --wc needs a .tran analysis\n"
        )),
        "{}",
        r.err
    );
    assert!(
        r.err.ends_with("lohuwika: error: --mc: run 1, 2 failed\n"),
        "{}",
        r.err
    );
}

// Cleanup 203 (C10): `dist=gauss`: percent = 3 sigma, mean at the nominal value.
#[test]
fn gauss_tolerance() {
    let mut s = Scratch::new();
    let n = s.write("gauss.cir", &divider(".tol R1 3 dist=gauss\n.tol R2 0\n"));
    let r = cli(&["run", "--mc", "2000", "--seed", "4", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let r1 = per_run(&r.out, "r1");
    let mean = r1.iter().sum::<f64>() / r1.len() as f64;
    let sigma =
        (r1.iter().map(|v| (v - mean) * (v - mean)).sum::<f64>() / (r1.len() - 1) as f64).sqrt();
    assert!((mean - 1000.0).abs() < 1.0, "{mean}");
    assert!((sigma - 10.0).abs() < 0.5, "{sigma}");
    // Unlike uniform, some values lie beyond the percent (3 sigma: about 0.3 %).
    assert!(r1.iter().any(|v| (v - 1000.0).abs() > 30.0));
}

/// LoHuWiKa#336: LED strip of 1 m on 12 V; `extra` before `.end`, `card` after the part id.
fn strip(card: &str, extra: &str) -> String {
    format!(
        "* strip\nV1 in 0 12\nXstrip in 0 generic_led_strip{card}\n.tran 1u 10u\n\
         .meas tran iv find i(V1) at=5u\n{extra}.end\n"
    )
}

/// Rows of the CSV `csv` of run `run` without the columns `run` and the value column, with the
/// header cut the same way.
fn rows_of_run(csv: &str, run: usize) -> String {
    let cut = |l: &str| l.splitn(3, ',').nth(2).unwrap_or("").to_owned();
    let mut lines = csv.lines();
    let mut text = cut(lines.next().expect("header")) + "\n";
    for l in lines.filter(|l| l.split(',').next() == Some(&run.to_string())) {
        text.push_str(&cut(l));
        text.push('\n');
    }
    text
}

// LoHuWiKa#336 C1: 20 runs vary the length of the strip inside 10 % and inside [0.01 m, 50 m].
#[test]
fn t336_c1_part_parameter_in_monte_carlo() {
    let mut s = Scratch::new();
    let library = format!("{ROOT}/library");
    let n = s.write("strip.cir", &strip("", ".tol Xstrip.length 10\n"));
    let r = cli(&[
        "run",
        "--library",
        &library,
        "--mc",
        "20",
        "--seed",
        "1",
        &n,
    ]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.out.starts_with("run,xstrip.length,time,"),
        "{}",
        &r.out[..40]
    );
    let length = per_run(&r.out, "xstrip.length");
    assert_eq!(length.len(), 20);
    assert!(
        length
            .iter()
            .all(|v| (0.9..=1.1).contains(v) && (0.01..=50.0).contains(v)),
        "{length:?}"
    );
    assert!(length.iter().any(|v| *v != length[0]), "{length:?}");
    // The current follows the length: about 1.2 A/m at 12 V, less with the rail drop.
    let row = stats(&r.err, "iv");
    assert!(number(&row[3]) - number(&row[2]) > 0.05, "{row:?}");
    // Same seed, same bytes, also with other job counts.
    let again = cli(&[
        "run",
        "--library",
        &library,
        "--mc",
        "20",
        "--seed",
        "1",
        "--jobs",
        "1",
        &n,
    ]);
    assert!(again.out == r.out);
}

// LoHuWiKa#336 R1: `--wc` takes the edges of a part parameter, with the R, C and L first.
#[test]
fn t336_worst_case_of_a_part_parameter() {
    let mut s = Scratch::new();
    let library = format!("{ROOT}/library");
    let text = strip(" length=2", ".tol Xstrip.length 10\n")
        .replace("V1 in 0 12\n", "V1 vs 0 12\nR1 vs in 0.1\n");
    let n = s.write("strip.cir", &text);
    let r = cli(&["run", "--library", &library, "--wc", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(
        r.err
            .starts_with("notice: worst case: method corners, 4 runs\n"),
        "{}",
        r.err
    );
    assert!(
        r.out.starts_with("run,r1,xstrip.length,time,"),
        "{}",
        &r.out[..40]
    );
    assert_eq!(per_run(&r.out, "xstrip.length"), [1.8, 2.2, 1.8, 2.2]);
    assert_eq!(per_run(&r.out, "r1"), [0.099, 0.099, 0.101, 0.101]);
}

// LoHuWiKa#336 C2 and edge cases: exact code and text, nothing runs.
#[test]
fn t336_c2_wrong_part_targets() {
    let mut s = Scratch::new();
    let library = format!("{ROOT}/library");
    for (k, (card, tol, text)) in [
        ("", ".tol Xstrip.nosuch 10", "E1065: .tol xstrip.nosuch: unknown parameter 'nosuch' for part 'generic_led_strip'"),
        ("", ".tol Xstrip.length 100", "E1063: .tol xstrip.length: percent must be 0 or more and below 100"),
        ("", ".tol Xother.length 10", "E1062: .tol: unknown part instance 'xother'"),
        ("", ".tol Xstrip.length 99.95", "E1069: .tol xstrip.length: 99.95 % gives 0.0005 to 1.9995, outside [0.01, 50] of parameter 'length'"),
        (" length={0.5*2}", ".tol Xstrip.length 10", "E1068: .tol xstrip.length: the value of 'length' is an expression; a toleranced parameter needs a number"),
    ]
    .iter()
    .enumerate()
    {
        let n = s.write(&format!("bad{k}.cir"), &strip(card, &format!("{tol}\n")));
        for method in [&["--mc", "5"][..], &["--wc"][..]] {
            let mut args = vec!["run", "--library", &library];
            args.extend(method);
            args.push(&n);
            let r = cli(&args);
            assert_eq!((r.code, r.out.as_str()), (1, ""), "{tol}");
            assert_eq!(r.err, format!("{n}:6: error {text}\n"), "{tol}");
        }
    }
    // Without --library the part parameter cannot be checked.
    let n = s.write("nolib.cir", &strip("", ".tol Xstrip.length 10\n"));
    let r = cli(&["run", "--mc", "5", &n]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert_eq!(
        r.err,
        format!("{n}:6: error E1062: .tol: 'xstrip.length' needs a part library: give --library <dir>\n")
    );
}

// LoHuWiKa#336 C5 (R3): run 3 equals the netlist with the drawn length written by hand. The
// value comes from SplitMix64 of `lohuwika-math`, as docs/api/tolerance.md describes it: one
// uniform number per run, nominal · (1 + 0.1 · (2u - 1)).
#[test]
fn t336_c5_drawn_value_written_by_hand() {
    let mut s = Scratch::new();
    let library = format!("{ROOT}/library");
    let n = s.write("strip.cir", &strip("", ".tol Xstrip.length 10\n"));
    let mc = cli(&[
        "run",
        "--library",
        &library,
        "--mc",
        "20",
        "--seed",
        "1",
        &n,
    ]);
    assert_eq!(mc.code, 0, "{}", mc.err);
    let mut random = lohuwika_math::random::Random::new(1);
    let drawn: Vec<f64> = (0..3)
        .map(|_| 1.0 * (1.0 + 0.1 * (2.0 * random.uniform() - 1.0)))
        .collect();
    let third = per_run(&mc.out, "xstrip.length")[2];
    assert!(
        (third - drawn[2]).abs() <= 1e-9 * drawn[2],
        "{third} {drawn:?}"
    );
    let by_hand = s.write("hand.cir", &strip(&format!(" length={:e}", drawn[2]), ""));
    let plain = cli(&["run", "--library", &library, &by_hand]);
    assert_eq!(plain.code, 0, "{}", plain.err);
    assert!(
        rows_of_run(&mc.out, 3) == plain.out,
        "run 3 differs from the netlist by hand"
    );
    // Run 2 has another length, so other rows.
    assert!(rows_of_run(&mc.out, 2) != plain.out);
}

// LoHuWiKa#336 C6 (R4): integer, enum, boolean, string and fixed parameters: exact code and
// text, nothing runs.
#[test]
fn t336_c6_parameters_without_tolerance() {
    let mut s = Scratch::new();
    let part = std::fs::read_to_string(format!(
        "{ROOT}/library/tests/valid/parameters_all_types.toml"
    ))
    .expect("fixture");
    s.write("parameters.toml", &part);
    s.write(
        "library.toml",
        "format_version = \"0.2\"\n\n[library]\nname = \"t336\"\nversion = \"0.1.0\"\n\
         description = \"Parameter types\"\nlicense = \"CC-BY-4.0\"\nauthors = [\"t\"]\n\
         parts = [\"parameters.toml\"]\n",
    );
    let library = s.path("").to_string_lossy().into_owned();
    let netlist = |tol: &str| {
        format!(
            "* types\nV1 a 0 1\nX1 a 0 generic_valid_parameters resistance=2k\n.tol {tol}\n\
             .tran 1u 2u\n.end\n"
        )
    };
    let id = "generic_valid_parameters";
    for (k, (tol, text)) in [
        ("X1.stages 5", format!("E1066: .tol x1.stages: parameter 'stages' of part '{id}' is integer; only real parameters have a tolerance")),
        ("X1.dielectric 5", format!("E1066: .tol x1.dielectric: parameter 'dielectric' of part '{id}' is enum; only real parameters have a tolerance")),
        ("X1.enabled 5", format!("E1066: .tol x1.enabled: parameter 'enabled' of part '{id}' is boolean; only real parameters have a tolerance")),
        ("X1.label 5", format!("E1066: .tol x1.label: parameter 'label' of part '{id}' is string; only real parameters have a tolerance")),
        ("X1.r_internal 5", format!("E1067: .tol x1.r_internal: parameter 'r_internal' of part '{id}' is not adjustable")),
    ]
    .iter()
    .enumerate()
    {
        let n = s.write(&format!("t{k}.cir"), &netlist(tol));
        let r = cli(&["run", "--library", &library, "--mc", "3", "--seed", "1", &n]);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{tol}");
        assert_eq!(r.err, format!("{n}:4: error {text}\n"), "{tol}");
    }
    // The real parameter of the same part is toleranced.
    let n = s.write("ok.cir", &netlist("X1.resistance 5"));
    let r = cli(&["run", "--library", &library, "--mc", "3", "--seed", "1", &n]);
    assert_eq!(r.code, 0, "{}", r.err);
    let values = per_run(&r.out, "x1.resistance");
    assert!(
        values.iter().all(|v| (1900.0..=2100.0).contains(v)),
        "{values:?}"
    );
}
