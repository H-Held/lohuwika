// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Loads and curves in the engine (LoHuWiKa#011), one test per check of the ticket.

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{cli, unique_temp_dir, Run, Scratch, Table, ROOT};

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/loads/lib");

/// `run` of `body` with the test library; the path is cut from the messages.
fn run(library: &str, body: &str) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut r = cli(&["run", "--library", library, &path]);
    r.err = r.err.replace(&path, "t.cir");
    r
}

fn table(r: &Run) -> Table {
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    Table::parse(&r.out)
}

/// `V(a)` from 2 V to 12 V in 10 ms at one load of the test part.
fn ramp(settings: &str) -> Table {
    let body =
        format!("V1 a 0 PWL(0 2 10m 12)\nX1 a 0 generic_test_load {settings}\n.tran 10u 10m");
    table(&run(LIB, &body))
}

/// Values of an operating point: name to value.
fn op(library: &str, body: &str) -> impl Fn(&str) -> f64 {
    let r = run(library, &format!("{body}\n.op"));
    assert_eq!(r.code, 0, "{}", r.err);
    move |name: &str| {
        let line = r
            .out
            .lines()
            .find_map(|l| l.strip_prefix(&format!("{name},")));
        let value = line.and_then(|l| l.split(',').next());
        value.expect(name).parse().expect("number")
    }
}

fn close(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want.abs(), "{got}, not {want}");
}

/// Folder with a changed library, removed at the end.
struct Lib(PathBuf);

impl Lib {
    /// The test library, `file` below `parts` with `old` replaced by `new`.
    fn changed(file: &str, old: &str, new: &str) -> Self {
        let lib = Self(unique_temp_dir("lohuwika-lib011"));
        fs::create_dir_all(lib.0.join("parts/data")).expect("folder");
        for f in [
            "library.toml",
            "parts/generic_test_load.toml",
            "parts/data/generic_test_load.csv",
        ] {
            fs::copy(Path::new(LIB).join(f), lib.0.join(f)).expect("copy");
        }
        let path = lib.0.join("parts").join(file);
        let text = fs::read_to_string(&path).expect("file");
        assert!(text.contains(old), "{file} has no {old}");
        fs::write(&path, text.replacen(old, new, 1)).expect("write");
        lib
    }

    /// The shipped fan without its state machine, which only makes the speed pulses
    /// (LoHuWiKa#229), with `old` replaced by `new`.
    fn fan(old: &str, new: &str) -> Self {
        let lib = Self::changed("generic_test_load.toml", "", "");
        let loads = format!("{ROOT}/library/parts/loads");
        let text = fs::read_to_string(format!("{loads}/generic_fan_4pin.toml")).expect("fan");
        let cut = |from: &str| text.find(from).expect("section");
        let model = &text[..cut("[[model.outputs]]")];
        let tests = &text[cut("[[tests]]")..cut("[[tests]]\nname = \"tach_pulses\"")];
        let part = format!("{model}{tests}");
        assert!(part.contains(old));
        fs::write(
            lib.0.join("parts/generic_fan_4pin.toml"),
            part.replacen(old, new, 1),
        )
        .expect("write");
        let data = "data/generic_fan_4pin.csv";
        fs::copy(format!("{loads}/{data}"), lib.0.join("parts").join(data)).expect("copy");
        lib
    }

    fn dir(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lib011_c01_fixed_current() {
    let at = op(LIB, "V1 a 0 5\nX1 a 0 generic_test_load +amps");
    close(at("i(v1)"), -20e-3);
    close(at("s(x1.fixed_amps)"), 20e-3);
}

#[test]
fn fixed_resistance_and_current_of_a_branch() {
    // `follower` takes twice the current of `fixed_ohms`.
    let at = op(LIB, "V1 a 0 5\nX1 a 0 generic_test_load +ohms +own_current");
    close(at("s(x1.fixed_ohms)"), 5e-3);
    close(at("s(x1.follower)"), 10e-3);
    close(at("i(v1)"), -15e-3);
}

#[test]
fn lib011_c02_key_of_another_mode() {
    let lib = Lib::changed(
        "generic_test_load.toml",
        "input = \"V(p, n)\"",
        "expr = \"V(p, n)\"",
    );
    let line = 1 + fs::read_to_string(lib.0.join("parts/generic_test_load.toml"))
        .expect("part")
        .lines()
        .position(|l| l == "expr = \"V(p, n)\"")
        .expect("line");
    let text = "error[E0004]: key `expr` is not used with mode `curve` in branch `from_curve`";
    let r = cli(&["library-test", &lib.dir()]);
    assert_eq!(r.code, 1);
    let want = format!("parts/generic_test_load.toml:{line}:1: {text}");
    assert!(r.out.replace('\\', "/").contains(&want), "{}", r.out);
}

#[test]
fn lib011_c03_c24_constant_power_and_its_column() {
    let t = ramp("+watts");
    assert!(t.col("time").len() > 900);
    let rows = t
        .col("v(a)")
        .iter()
        .zip(t.col("i(v1)"))
        .zip(t.col("s(x1.fixed_watts)"));
    for ((v, source), branch) in rows {
        close(-source, 1.0 / v);
        close(*branch, -source);
    }
}

#[test]
fn lib011_c04_below_v_min_a_resistor() {
    for load in ["+watts", "+low_watts"] {
        let at = op(LIB, &format!("V1 a 0 0.1\nX1 a 0 generic_test_load {load}"));
        close(at("i(v1)"), -0.4);
    }
    // At v_min both laws agree.
    let at = op(LIB, "V1 a 0 0.5\nX1 a 0 generic_test_load +watts");
    close(at("i(v1)"), -2.0);
}

#[test]
fn constant_power_starts_from_zero_behind_a_resistor() {
    // 12 V, 1 Ohm, 3 W: V^2 - 12 V + 3 = 0. At v_min the source gives 11.5 A, the load takes 6 A.
    let want = 6.0 + f64::sqrt(33.0);
    let load = "R1 s a 1\nC1 a 0 1u\nX1 a 0 generic_test_load +watts p_load=3";
    close(op(LIB, &format!("V1 s 0 12\n{load}"))("v(a)"), want);
    let t = table(&run(
        LIB,
        &format!("V1 s 0 PWL(0 0 1m 12)\n{load}\n.tran 1u 2m"),
    ));
    close(*t.col("v(a)").last().expect("row"), want);
}

#[test]
fn lib011_c13_fan_current_from_its_curve() {
    let lib = Lib::fan("", "");
    let r = cli(&["library-test", &lib.dir(), "--part", "generic_fan_4pin"]);
    let passed = ["full_speed_pwm_open", "half_duty", "inrush"]
        .map(|t| format!("PASS generic_fan_4pin {t}\n"))
        .concat();
    let sum = "library-test: 3 passed, 0 failed, 0 parts skipped, 0 parts without test\n";
    assert_eq!((r.code, r.out), (0, passed + sum));
    // A steady 50 %: the curve has 0.08 A at 40 % and 0.12 A at 60 %.
    let lib = Lib::fan(
        "expr = \"V(pwm, gnd) > v_pwm_threshold ? 100 : 0\"",
        "expr = \"50\"",
    );
    let at = op(
        &lib.dir(),
        "V1 a 0 12\nX1 0 a t p generic_fan_4pin -inrush\nR1 t 0 1k",
    );
    close(at("s(x1.motor)"), 0.1);
}

#[test]
fn curves_between_and_outside_of_their_points() {
    let body = "V1 a 0 PWL(0 0 10m 5)\nX1 a 0 generic_test_load +table\n.tran 10u 10m";
    let t = table(&run(LIB, body));
    for (v, i) in t.col("v(a)").iter().zip(t.col("s(x1.from_curve)")) {
        let want = if *v < 1.0 {
            0.02 * v
        } else {
            (0.02 + 0.005 * (v - 1.0)).min(0.03)
        };
        assert!((i - want).abs() < 1e-9, "{v}: {i}");
    }
    // `iv_smooth(5)` continues its last segment, which is flat; `iv_step(time * 1k)` is 0 from
    // 4 ms on. Its jumps are in the result to the nanosecond.
    let body = "V1 a 0 5\nX1 a 0 generic_test_load +smooth\n.tran 1m 10m";
    let t = table(&run(LIB, body));
    let step = |ms: f64| match ms {
        ms if ms < 1.0 => 0.0,
        ms if ms < 3.0 => 0.02,
        ms if ms <= 4.0 => 0.03,
        _ => 0.0,
    };
    for (time, i) in t.col("time").iter().zip(t.col("s(x1.from_two)")) {
        let ms = time * 1e3;
        if [1.0, 3.0, 4.0]
            .iter()
            .all(|jump: &f64| (ms - jump).abs() > 1e-6)
        {
            assert!((i - 0.03 - step(ms)).abs() < 1e-9, "{time}: {i}");
        }
    }
}

/// LoHuWiKa#275: at 1 V and -1 V the derivative was not a number and the run ended with
/// `MNA has NaN or infinite coefficients`.
#[test]
fn asin_and_acos_of_a_voltage_at_and_beyond_one() {
    let half = std::f64::consts::FRAC_PI_2;
    let lib = |expr: &str| {
        let new = format!("{expr} * 1m");
        Lib::changed(
            "generic_test_load.toml",
            "iv_smooth(V(p, n)) + iv_step(time * 1k)",
            &new,
        )
    };
    let load = "X1 a 0 generic_test_load +smooth";
    // 10 digits in the output and the leakage of the solver, 1e-12 S.
    let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-11, "{got}, not {want}");
    let (asin, acos) = (lib("asin(V(p, n))"), lib("acos(V(p, n))"));
    for (volts, want) in [(1, half), (-1, -half), (2, half), (-2, -half)] {
        let source = format!("V1 a 0 {volts}\n{load}");
        near(op(&asin.dir(), &source)("i(v1)"), -want * 1e-3);
        near(op(&acos.dir(), &source)("i(v1)"), -(half - want) * 1e-3);
    }
    // Behind a resistor the solver has to find the point: exactly 1 V, inside and outside.
    for (source, volts) in [
        (1.0 + half, 1.0),
        (2.0 + half, 2.0),
        (0.5 + half / 3.0, 0.5),
    ] {
        let body = format!("V1 s 0 {source}\nR1 s a 1k\n{load}");
        let got = op(&asin.dir(), &body)("v(a)");
        assert!((got - volts).abs() < 1e-6, "{got}, not {volts}");
    }
    // Ramps through both ends, also with the usual guard.
    let guard = lib("asin(max(min(V(p, n), 1), -1))");
    for lib in [&guard, &asin] {
        let body = format!("V1 a 0 PWL(0 -2 4m 2)\n{load}\n.tran 10u 4m");
        let t = table(&run(&lib.dir(), &body));
        assert!(t.col("time").len() > 300);
        for (v, i) in t.col("v(a)").iter().zip(t.col("s(x1.from_two)")) {
            // Close to 1 V the last printed digit of the voltage decides.
            if (v.abs() - 1.0).abs() > 1e-6 {
                let want = v.clamp(-1.0, 1.0).asin() * 1e-3;
                assert!((i - want).abs() < 1e-9, "{v}: {i}, not {want}");
            }
        }
    }
}

#[test]
fn a_curve_that_must_not_leave_its_data() {
    let body = |v: &str| format!("V1 a 0 {v}\nX1 a 0 generic_test_load +strict\n.tran 10u 10m");
    table(&run(LIB, &body("PWL(0 0 10m 4)")));
    let r = run(LIB, &body("PWL(0 0 10m 5)"));
    let text =
        "error E1470: x1 (generic_test_load): malfunction: curve 'iv_strict': 5 V above max \
                4 V, first at 0.008 s: the data of the curve ends there\n";
    assert_eq!((r.code, r.err.as_str()), (3, text));
    let lib = Lib::changed(
        "generic_test_load.toml",
        "value = \"2 V\"",
        "value = \"4.5 V\"",
    );
    let r = cli(&["library-test", &lib.dir()]);
    let text = "error[E0206]: part generic_test_load test strict_inside: curve 'iv_strict' used \
                at 4.5 V, outside of its data\n";
    assert_eq!(r.code, 1);
    assert!(r.out.contains(text), "{}", r.out);
}

#[test]
fn lib011_c14_curve_that_goes_back() {
    let lib = Lib::changed("data/generic_test_load.csv", "3,0.03", "0.5,0.03");
    let r = run(&lib.dir(), "V1 a 0 1\nX1 a 0 generic_test_load +table\n.op");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    for text in ["error[E0092]: ", "`voltage`", "1 is followed by 0.5"] {
        assert!(r.err.contains(text), "{}", r.err);
    }
}

#[test]
fn lib011_c15_curve_file_missing() {
    let lib = Lib::changed("data/generic_test_load.csv", "", "");
    fs::remove_file(lib.0.join("parts/data/generic_test_load.csv")).expect("remove");
    let r = run(&lib.dir(), "V1 a 0 1\nX1 a 0 generic_test_load +table\n.op");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    for text in ["error[E0090]: ", "data/generic_test_load.csv"] {
        assert!(r.err.contains(text), "{}", r.err);
    }
}

#[test]
fn lib011_c18_shipped_loads() {
    let r = cli(&["library-test", &format!("{ROOT}/library")]);
    assert_eq!(r.code, 0, "{}", r.out);
    for pass in [
        "generic_led_strip one_metre_at_12v",
        "generic_led_strip half_brightness_short_strip",
        "generic_load_custom fixed_only",
        "generic_load_custom curve_only",
        "generic_load_custom all_three_swept",
    ] {
        assert!(r.out.contains(&format!("PASS {pass}\n")), "{}", r.out);
    }
    for skip in r.out.lines().filter(|l| l.starts_with("SKIP ")) {
        // TC-230-1: noise sources are no longer skipped (LoHuWiKa#230).
        assert!(skip.ends_with("state machine needs LoHuWiKa#229"), "{skip}");
    }
}

#[test]
fn lib011_c19_wrong_value_of_the_fan() {
    let lib = Lib::fan("value = \"0.22 A\"", "value = \"0.242 A\"");
    let r = cli(&["library-test", &lib.dir(), "--part", "generic_fan_4pin"]);
    assert_eq!(r.code, 1);
    let text =
        "error[E0206]: part generic_fan_4pin test full_speed_pwm_open probe I(v12): got 0.22";
    assert!(r.out.contains(text), "{}", r.out);
}

#[test]
fn lib011_c25_unknown_branch_column() {
    let r = run(
        LIB,
        "V1 a 0 5\nX1 a 0 generic_test_load +amps\n.tran 10u 1m\n.probe s(x1.nothing)",
    );
    let text = "t.cir:5: error: .probe: expected v(net) or i(name)\n";
    assert_eq!((r.code, r.out.as_str(), r.err.as_str()), (1, "", text));
}

#[test]
fn values_the_engine_refuses() {
    let load = |file_old: &str, file_new: &str, card: &str, text: &str| {
        let lib = Lib::changed("generic_test_load.toml", file_old, file_new);
        let r = run(
            &lib.dir(),
            &format!("V1 a 0 5\nX1 a 0 generic_test_load {card}\n.op"),
        );
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        assert!(r.err.ends_with(&format!(": {text}\n")), "{}", r.err);
    };
    let ohms = "error[E0211]: resistance of branch 'fixed_ohms' must be positive";
    load("", "", "+ohms r_load=0", ohms);
    let volts = "error[E0209]: branch 'fixed_ohms': the value must not depend on time, V() or I()";
    load(
        "value = \"{r_load}\"",
        "value = \"{V(p, n)}\"",
        "+ohms",
        volts,
    );
    let signal = "[[model.signals]]\nname = \"table_v\"\nexpr = \"V(p, n)\"\nunit = \"V\"\n\n\
                  [[model.branches]]\nname = \"table_v\"";
    let same = "error[E0209]: branch 'table_v': a signal has the same name, both are one result \
                column";
    load(
        "[[model.branches]]\nname = \"from_curve\"",
        signal,
        "+table",
        same,
    );
}

/// LoHuWiKa#260 R2: a curve in a branch of a condition counts only while the branch is used.
#[test]
fn strict_curve_counts_only_in_the_used_branch() {
    let formula = |expr: &str| {
        let text = format!("mode = \"formula\"\nexpr = \"{expr}\"");
        let old = "mode = \"curve\"\ncurve = \"iv_strict\"\ninput = \"V(p, n)\"";
        Lib::changed("generic_test_load.toml", old, &text)
    };
    let body = "V1 a 0 5\nX1 a 0 generic_test_load +strict\n.tran 1u 10u";
    let outside = "error E1470: x1 (generic_test_load): malfunction: curve 'iv_strict': 5 V above \
                   max 4 V, first at 0 s: the data of the curve ends there\n";
    for (expr, want) in [
        ("V(p, n) > 4 ? 0.1 : iv_strict(V(p, n))", ""),
        ("V(p, n) <= 4 ? iv_strict(V(p, n)) : 0.1", ""),
        (
            "if(V(p, n) > 4, 0.1, V(p, n) > 3 ? iv_strict(V(p, n)) : 0)",
            "",
        ),
        ("V(p, n) > 4 ? iv_strict(V(p, n)) : 0.1", outside),
        ("V(p, n) > 6 ? 0.1 : iv_strict(V(p, n))", outside),
        // One use without a condition is enough.
        (
            "(V(p, n) > 4 ? 0.1 : iv_strict(V(p, n))) + iv_strict(V(p, n))",
            outside,
        ),
    ] {
        let r = run(&formula(expr).dir(), body);
        let code = if want.is_empty() { 0 } else { 3 };
        assert_eq!((r.code, r.err.as_str()), (code, want), "{expr}");
    }
}

/// LoHuWiKa#277: the first time or point belongs to the side that the message names.
#[test]
fn a_curve_left_on_both_sides_names_the_first_time_of_the_worse_side() {
    let line = |text: &str| {
        let line = "error E1470: x1 (generic_test_load): malfunction: curve 'iv_strict': ";
        format!("{line}{text}: the data of the curve ends there\n")
    };
    let above = "6 V above max 4 V, first at ";
    let below = "-3 V below min 0 V, first at ";
    for (body, want) in [
        // 1 V per ms: -1 V at 0, 4 V at 5 ms.
        ("PWL(0 -1 7m 6)\n.tran 10u 7m", format!("{above}0.005 s")),
        // From one side to the other in one step of 1 ns, without a row between.
        (
            "PWL(0 -1 1m -1 1.000001m 6)\n.tran 10u 2m 0 10u",
            format!("{above}0.001 s"),
        ),
        // Twice above, then further below.
        (
            "PWL(0 1 1m 5 2m 1 3m 5 4m 1 8m -3)\n.tran 10u 8m",
            format!("{below}0.005 s"),
        ),
        ("0\n.dc V1 -1 6 1", format!("{above}v1 = 5")),
        ("0\n.dc V1 6 -1 -1", format!("{above}v1 = 6")),
        ("0\n.dc V1 -3 5 1", format!("{below}v1 = -3")),
        ("0\n.dc V1 5 -3 -1", format!("{below}v1 = -1")),
        // One side: as before.
        ("0\n.dc V1 0 6 1", format!("{above}v1 = 5")),
        ("PWL(0 0 6m 6)\n.tran 10u 6m", format!("{above}0.004 s")),
    ] {
        let r = run(
            LIB,
            &format!("X1 a 0 generic_test_load +strict\nV1 a 0 {body}"),
        );
        assert_eq!(
            (r.code, r.err.as_str()),
            (3, line(&want).as_str()),
            "{body}"
        );
    }
}

/// LoHuWiKa#260 R3: a sweep tells once per curve that it left the data, and still writes all
/// points.
#[test]
fn dc_sweep_beyond_the_data_of_a_strict_curve() {
    let text = "curve 'iv_strict': 6 V above max 4 V, first at v1 = 5: the data of the curve ends \
                there\n";
    let body = "V1 a 0 5\nX1 a 0 generic_test_load +strict\n.dc V1 3 6 1";
    let r = run(LIB, body);
    let want = format!("error E1470: x1 (generic_test_load): malfunction: {text}");
    assert_eq!((r.code, r.err.as_str()), (3, want.as_str()));
    assert_eq!(r.out.lines().count(), 5);
    let inside = run(LIB, &body.replace("3 6 1", "1 4 1"));
    assert_eq!((inside.code, inside.err.as_str()), (0, ""));
    // The sweep of a parameter builds the circuit again.
    let body = "V1 a 0 {v}\n.param v=1\nX1 a 0 generic_test_load +strict\n.dc param v 3 6 1";
    let r = run(LIB, body);
    let want = want.replace("v1 = 5", "v = 5");
    assert_eq!((r.code, r.err.as_str()), (3, want.as_str()));
}

/// A `.dc` sweep of `v` over a strict load and `R9`, which has no valid value from v = 7 on.
fn sweep_that_stops(range: &str) -> String {
    format!(
        "t\nV1 a 0 {{v}}\n.param v=1\nX1 a 0 generic_test_load +strict\nR9 a 0 {{7-v}}\n\
         .dc param v {range}\n.end\n"
    )
}

const STOPS: &str = "resistor must be positive finite";

/// LoHuWiKa#285: a sweep that stops at a later point still tells what the points before left,
/// then why it stopped; also in the report.
#[test]
fn dc_sweep_that_stops_tells_the_errors_of_the_points_before() {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &sweep_that_stops("3 7 1"));
    let json = s.path("r.json").to_string_lossy().into_owned();
    let limit = "x1 (generic_test_load): malfunction: curve 'iv_strict': 6 V above max 4 V, first \
                 at v = 5: the data of the curve ends there";
    let sweep = |mode: &str| {
        let args = ["run", "--library", LIB, "--ratings", mode];
        cli(&[&args[..], &["--report", "json", &json, &path]].concat())
    };
    let r = sweep("strict");
    let lines: Vec<&str> = r.err.lines().collect();
    assert_eq!((r.code, lines.len()), (1, 2), "{}", r.err);
    assert_eq!(lines[0], format!("error E1470: {limit}"));
    assert!(lines[1].contains(STOPS), "{}", r.err);
    // The points before are written.
    assert_eq!(r.out.lines().count(), 5, "{}", r.out);
    let report = std::fs::read_to_string(&json).expect("report");
    let (first, second) = (report.find(limit), report.find(STOPS));
    assert!(first.is_some() && first < second, "{report}");

    let warn = sweep("warn");
    let lines: Vec<&str> = warn.err.lines().collect();
    assert_eq!((warn.code, lines.len()), (1, 2), "{}", warn.err);
    assert_eq!(lines[0], format!("warning W1470: {limit}"));
    let off = sweep("off");
    assert_eq!((off.code, off.err.lines().count()), (1, 1), "{}", off.err);
}

/// LoHuWiKa#285: without a point before, or with all of them inside of the data, only the error
/// of the point that failed.
#[test]
fn dc_sweep_that_stops_without_earlier_errors_has_one_error() {
    let mut s = Scratch::new();
    for (range, rows) in [("7 9 1", 0), ("4 7 3", 2)] {
        let path = s.write("t.cir", &sweep_that_stops(range));
        let r = cli(&["run", "--library", LIB, &path]);
        assert_eq!((r.code, r.err.lines().count()), (1, 1), "{}", r.err);
        assert!(r.err.contains(STOPS), "{}", r.err);
        assert_eq!(r.out.lines().count(), rows, "{}", r.out);
    }
}

#[test]
fn dc_sweep_beyond_the_data_with_warn_and_off() {
    let mut s = Scratch::new();
    let net = "t\nV1 a 0 5\nX1 a 0 generic_test_load +strict\n.dc V1 3 6 1\n.end\n";
    let path = s.write("t.cir", net);
    let ratings = |mode: &str| cli(&["run", "--library", LIB, "--ratings", mode, &path]);
    let warn = ratings("warn");
    assert_eq!(warn.code, 0, "{}", warn.err);
    assert!(warn.err.starts_with("warning W1470: x1 "), "{}", warn.err);
    let off = ratings("off");
    assert_eq!((off.code, off.err.as_str()), (0, ""));
}

/// LoHuWiKa#355: a curve whose input is not a number. The solver refuses the point, so no check of
/// the range sees it.
#[test]
fn a_curve_with_an_input_that_is_not_a_number() {
    let input = "curve = \"iv_strict\"\ninput = \"V(p, n)\"";
    let root = "curve = \"iv_strict\"\ninput = \"sqrt(V(p, n) + 1)\"";
    let lib = Lib::changed("generic_test_load.toml", input, root);
    let body = |sweep: &str| format!("V1 a 0 1\nX1 a 0 generic_test_load +strict\n{sweep}");
    let r = run(&lib.dir(), &body(".dc V1 0 15 1"));
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let why = "did not converge (MNA has NaN or infinite coefficients)\n";
    let r = run(&lib.dir(), &body(".dc V1 -2 15 17"));
    assert_eq!(r.code, 1);
    assert!(r.err.ends_with(&format!(".dc point -2 {why}")), "{}", r.err);
    // The same in a test of the part.
    let path = lib.0.join("parts/generic_test_load.toml");
    let text = fs::read_to_string(&path).expect("part");
    fs::write(
        &path,
        text.replacen("value = \"2 V\"", "value = \"-2 V\"", 1),
    )
    .expect("write");
    let r = cli(&["library-test", &lib.dir()]);
    let text = "part generic_test_load test strict_inside: simulation failed: MNA has NaN or \
                infinite coefficients\n";
    assert_eq!(r.code, 1);
    assert!(r.out.contains(text), "{}", r.out);
}
