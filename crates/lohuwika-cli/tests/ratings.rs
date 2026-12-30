// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#070: part ratings of `run` (eval C1 to C6, C9, C11 to C13) and of library parts.

use crate::support;

use support::{cli, Scratch, SOLVERS};

/// `R1` with 100 Ohm and `limits` at the source `source`, run for 1 ms.
fn resistor(source: &str, limits: &str) -> String {
    format!("t\nV1 a 0 {source}\nR1 a 0 100 {limits}\n.tran 1u 1m\n.end\n")
}

/// Rows of the violation table without its head: cells per row.
fn rows(err: &str) -> Vec<Vec<String>> {
    err.lines()
        .filter(|l| l.contains(" | ") && !l.starts_with("element "))
        .map(|l| l.split('|').map(|c| c.trim().to_owned()).collect())
        .collect()
}

const PMAX_TABLE: &str = "element | quantity | limit  | worst   | at  | time above\n\
                          r1      | power    | 0.25 W | 1.000 W | 0 s | 0.001 s\n";

#[test]
fn c1_c4_power_above_the_limit_gives_a_row_and_exit_0() {
    let mut s = Scratch::new();
    for solver in SOLVERS {
        let text = resistor("10", "pmax=0.25").replace(".tran", &format!("{solver}.tran"));
        let f = s.write("c1.cir", &text);
        for args in [
            vec!["run", &f],
            vec!["run", &f, "--ratings", "warn"],
            vec!["run", &f, "--record", "none"],
            vec!["run", &f, "--fixed-step"],
        ] {
            let r = cli(&args);
            assert_eq!((r.code, r.err.as_str()), (0, PMAX_TABLE), "{args:?}");
        }
    }
}

#[test]
fn c2_c12_no_violation_is_one_line() {
    let mut s = Scratch::new();
    let f = s.write("c2.cir", &resistor("4", "pmax=0.25"));
    let r = cli(&["run", &f, "--ratings", "strict"]);
    assert_eq!((r.code, r.err.as_str()), (0, "ratings: no violations\n"));
}

#[test]
fn a_netlist_without_limits_prints_nothing() {
    let mut s = Scratch::new();
    let f = s.write("n.cir", &resistor("10", ""));
    let r = cli(&["run", &f, "--ratings", "strict"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

#[test]
fn c3_strict_gives_exit_3_and_e1090() {
    let mut s = Scratch::new();
    let f = s.write("c3.cir", &resistor("10", "pmax=0.25"));
    let want = format!("{PMAX_TABLE}error E1090: 1 rating violations\n");
    for extra in [&[][..], &["--record", "none"]] {
        let mut args = vec!["run", &f, "--ratings", "strict"];
        args.extend_from_slice(extra);
        let r = cli(&args);
        assert_eq!((r.code, r.err.as_str()), (3, want.as_str()), "{extra:?}");
    }
    let report = s.path("r.json");
    let path = report.to_string_lossy();
    let r = cli(&["run", &f, "--ratings", "strict", "--report", "json", &path]);
    assert_eq!(r.code, 3);
    let text = std::fs::read_to_string(&report).expect("report");
    assert!(text.contains("E1090") && text.contains("1 rating violations"));
}

#[test]
fn c5_off_checks_nothing() {
    let mut s = Scratch::new();
    let f = s.write("c5.cir", &resistor("10", "pmax=0.25"));
    let r = cli(&["run", &f, "--ratings", "off"]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

/// The limits do not change the result.
#[test]
fn limits_leave_the_waveform_unchanged() {
    let mut s = Scratch::new();
    let plain = "t\nV1 in 0 pulse(0 5 0 1u 1u 0.2m 0.4m)\nR1 in c 100\nL1 in 0 1m\nD1 0 c dm\n\
                 C1 c 0 1u\nI1 c 0 50m\n.model dm d\n.tran 1u 1m\n.end\n";
    let rated = plain
        .replace("0.4m)", "0.4m) imax=1m")
        .replace("c 100", "c 100 vmax=1 pmax=1m")
        .replace("in 0 1m", "in 0 1m imax=1m")
        .replace("dm\nC1", "dm imax=1m\nC1")
        .replace("0 1u\n", "0 1u vmax=0.5\n")
        .replace("0 50m\n", "0 50m pavg=1m\n");
    let (a, b) = (s.write("a.cir", plain), s.write("b.cir", &rated));
    let (a, b) = (cli(&["run", &a]), cli(&["run", &b]));
    assert_eq!((a.code, b.code), (0, 0), "{}", b.err);
    assert_eq!(a.out, b.out);
    let found: Vec<(String, String)> = rows(&b.err)
        .into_iter()
        .map(|r| (r[0].clone(), r[1].clone()))
        .collect();
    let want = [
        ("v1", "current"),
        ("r1", "voltage"),
        ("r1", "power"),
        ("l1", "current"),
        ("d1", "current"),
        ("c1", "voltage"),
        ("i1", "average power"),
    ];
    assert_eq!(found, want.map(|(e, q)| (e.to_owned(), q.to_owned())));
}

#[test]
fn c6_average_below_the_limit() {
    let mut s = Scratch::new();
    let source = "pulse(0 10 0 1n 1n 0.01m 0.1m)";
    let f = s.write("c6.cir", &resistor(source, "pavg=0.2"));
    assert_eq!(cli(&["run", &f]).err, "ratings: no violations\n");
    let f = s.write("c6b.cir", &resistor(source, "pavg=0.2 pmax=0.5"));
    let found = rows(&cli(&["run", &f]).err);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0][1..4], ["power", "0.5 W", "1.000 W"]);
}

#[test]
fn c13_average_above_the_limit() {
    let mut s = Scratch::new();
    let source = "pulse(0 10 0 1n 1n 0.05m 0.1m)";
    let f = s.write("c13.cir", &resistor(source, "pavg=0.2"));
    let r = cli(&["run", &f, "--ratings", "strict"]);
    assert_eq!(r.code, 3);
    let found = rows(&r.err);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0],
        ["r1", "average power", "0.2 W", "0.5000 W", "-", "-"]
    );
}

#[test]
fn c9_a_limit_that_is_not_positive_is_e1091() {
    let mut s = Scratch::new();
    for (limit, key) in [
        ("vmax=0", "vmax"),
        ("pavg=-1", "pavg"),
        ("imax={1-1}", "imax"),
    ] {
        let f = s.write("c9.cir", &resistor("10", limit));
        let r = cli(&["run", &f]);
        assert_eq!(r.code, 1, "{limit}");
        assert_eq!(
            r.err,
            format!("{f}:3: error E1091: r1: {key} must be > 0\n")
        );
        assert!(r.out.is_empty());
    }
}

#[test]
fn unknown_keys_and_other_elements_keep_their_errors() {
    let mut s = Scratch::new();
    let f = s.write("u.cir", &resistor("10", "wmax=1"));
    let r = cli(&["run", &f]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{f}:3: error: r1: unexpected argument 'wmax'\n")
    );
    // A switch takes no limits.
    let text = "t\nV1 a 0 1\nS1 a 0 a 0 sm vmax=1\n.model sm sw\n.tran 1u 1m\n.end\n";
    let f = s.write("s.cir", text);
    let r = cli(&["run", &f]);
    assert_eq!(r.code, 1);
    assert_eq!(
        r.err,
        format!("{f}:3: error: s1: unexpected argument 'vmax'\n")
    );
}

#[test]
fn c11_exactly_the_limit_is_no_violation() {
    let mut s = Scratch::new();
    let f = s.write("c11.cir", &resistor("10", "pmax=1 vmax=10 imax=0.1 pavg=1"));
    assert_eq!(cli(&["run", &f]).err, "ratings: no violations\n");
}

#[test]
fn option_needs_one_of_its_values() {
    let mut s = Scratch::new();
    let f = s.write("o.cir", &resistor("10", ""));
    for args in [
        vec!["run", &f, "--ratings"],
        vec!["run", &f, "--ratings", "on"],
    ] {
        let r = cli(&args);
        assert_eq!(r.code, 2);
        assert!(r
            .err
            .starts_with("lohuwika: error: option --ratings needs warn, strict or off\n"));
    }
}

/// Transistors: voltage between collector and emitter, drain and source; current of the
/// collector, drain.
#[test]
fn transistors_are_checked_at_their_outer_nets() {
    let mut s = Scratch::new();
    let f = s.write(
        "q.cir",
        "t\nV1 c 0 10\nV2 b 0 5\nR1 c d 10\nM1 d b 0 0 mn w=2u l=1u vmax=5 imax=0.1\n\
         R2 c k 1k\nR3 b x 100k\nQ1 k x 0 qn vmax=20 imax=1m pmax=1m\n\
         .model mn nmos kp=0.01 vto=1\n.model qn npn bf=100 rc=10\n.tran 1u 1m\n.end\n",
    );
    let r = cli(&["run", &f]);
    let found: Vec<String> = rows(&r.err).iter().map(|r| r[..4].join(" ")).collect();
    // M1: 0.5 * 0.02 * 4^2 = 0.16 A, 10 V - 1.6 V. Q1: vbe = 25.85 mV * ln(ic / 1e-16) =
    // 0.812 V, ic = 100 * (5 V - vbe) / 100k = 4.188 mA, vce = 10 V - 1k * ic = 5.81 V.
    assert_eq!(found.len(), 4, "{}", r.err);
    assert_eq!(found[0], "m1 voltage 5 V 8.400 V");
    assert_eq!(found[1], "m1 current 0.1 A 0.1600 A");
    assert!(
        found[2].starts_with("q1 current 0.001 A 0.00418"),
        "{}",
        found[2]
    );
    assert!(
        found[3].starts_with("q1 power 0.001 W 0.0243"),
        "{}",
        found[3]
    );
}

#[test]
fn steps_and_tolerance_runs_count_all_runs() {
    let mut s = Scratch::new();
    let text = "t\n.param r=1\n.step param r list 25 50 200\nV1 a 0 10\n\
                R1 a 0 {r} pmax=1\n.tran 1u 1m\n.end\n";
    let f = s.write("s.cir", text);
    for extra in [&[][..], &["--record", "none"]] {
        let mut args = vec!["run", &f, "--ratings", "strict"];
        args.extend_from_slice(extra);
        let r = cli(&args);
        assert_eq!(r.code, 3, "{}", r.err);
        assert_eq!(rows(&r.err).len(), 2);
        assert!(r.err.ends_with("error E1090: 2 rating violations\n"));
    }
    let f = s.write("ok.cir", &text.replace("pmax=1", "pmax=5"));
    let r = cli(&["run", &f, "--ratings", "strict"]);
    assert_eq!(r.code, 0);
    assert!(r.err.ends_with("ratings: no violations\n"), "{}", r.err);
    // The value of a resistor with limits still gets its tolerance.
    let f = s.write("mc.cir", &resistor("10", "pmax=1"));
    let r = cli(&["run", &f, "--wc", "--ratings", "strict"]);
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(
        r.err.ends_with("error E1090: 1 rating violations\n"),
        "{}",
        r.err
    );
}

#[test]
fn saved_columns_and_the_operating_point() {
    let mut s = Scratch::new();
    let f = s.write("save.cir", &resistor("10", "pmax=0.25"));
    let r = cli(&["run", &f, "--save", "i(v1)"]);
    assert_eq!((r.code, r.err.as_str()), (0, PMAX_TABLE));
    assert!(r.out.starts_with("time,i(v1)\n"));
    let f = s.write("op.cir", "t\nV1 a 0 10\nR1 a 0 100 pmax=0.25\n.op\n.end\n");
    let r = cli(&["run", &f]);
    assert_eq!(
        (r.code, r.err.as_str()),
        (0, "notice: ratings are checked in a .tran analysis only\n")
    );
}

/// Library folder with one resistor part and the line `limits` in `[ratings]`.
fn library(s: &Scratch, limits: &str) -> String {
    let dir = s.path("lib");
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(
        dir.join("library.toml"),
        "format_version = \"0.2\"\n\n[library]\nname = \"rated\"\nversion = \"1.0.0\"\n\
         description = \"Ratings test\"\nlicense = \"CC0-1.0\"\nparts = [\"part.toml\"]\n",
    )
    .expect("manifest");
    let ratings = if limits.is_empty() {
        String::new()
    } else {
        format!("[ratings]\n{limits}\n\n")
    };
    let fixture = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../library/tests/valid/ratings.toml"
    );
    let text = std::fs::read_to_string(fixture).expect("fixture");
    let (head, rest) = text.split_once("[ratings]\n").expect("ratings");
    let (_, model) = rest.split_once("[model]\n").expect("model");
    std::fs::write(
        dir.join("part.toml"),
        format!("{head}{ratings}[model]\n{model}"),
    )
    .expect("part");
    dir.to_string_lossy().into_owned()
}

const PART: &str = "t\nV1 a 0 10\nR1 a b 100\nX1 b 0 generic_test_rated_resistor resistance=100\n\
                    .tran 1u 1m\n.end\n";

#[test]
fn c7_a_library_part_with_ratings_is_checked() {
    let mut s = Scratch::new();
    let f = s.write("x.cir", PART);
    // 5 V, 50 mA, 0.25 W at the part.
    let dir = library(
        &s,
        "vmax = \"4 V\"\nimax = \"40 mA\"\npmax = \"200 mW\"\npavg = \"1 W\"",
    );
    let r = cli(&["run", &f, "--library", &dir, "--ratings", "strict"]);
    assert_eq!(r.code, 3, "{}", r.err);
    let found: Vec<String> = rows(&r.err).iter().map(|r| r[..4].join(" ")).collect();
    assert_eq!(
        found,
        [
            "x1 voltage 4 V 5.000 V",
            "x1 current 0.04 A 0.05000 A",
            "x1 power 0.2 W 0.2500 W"
        ]
    );
    // The meters of the pins are no columns.
    assert_eq!(r.out.lines().next(), Some("time,v(a),v(b),i(v1)"));
    let op = s.path("op.csv");
    let op_text = op.to_string_lossy();
    let r = cli(&["run", &f, "--library", &dir, "--op-out", &op_text]);
    assert_eq!(r.code, 0);
    let op = std::fs::read_to_string(&op).expect("operating point");
    assert!(!op.contains('#'), "{op}");
    let dir = library(&s, "vmax = \"6 V\"\npavg = \"1 W\"");
    let r = cli(&["run", &f, "--library", &dir, "--ratings", "strict"]);
    assert_eq!((r.code, r.err.as_str()), (0, "ratings: no violations\n"));
}

#[test]
fn c8_a_negative_rating_of_a_part_is_refused() {
    let mut s = Scratch::new();
    let f = s.write("x.cir", PART);
    let dir = library(&s, "vmax = -5");
    let r = cli(&["run", &f, "--library", &dir]);
    assert_eq!(r.code, 1);
    assert!(
        r.err.contains("part.toml") && r.err.contains("`vmax` (-5) in [ratings] must be positive"),
        "{}",
        r.err
    );
}
