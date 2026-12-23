// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#030: `run --shoot`; `shoot030_cNN` is check CNN of the ticket. The times of C10 are in
//! the summary of the ticket.

mod support;

use std::time::Instant;

use lohuwika_core::sim::circuit::{Settings, ShootResult, ShootSettings};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
use support::{cli, Run, Scratch, Table};

const PERIOD: f64 = 1e-5;

fn data(name: &str) -> String {
    format!("{}/tests/data/shooting/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn text(name: &str) -> String {
    std::fs::read_to_string(data(name)).expect("netlist")
}

/// `buck.cir` without its measurements, for `stop` as written in a netlist.
fn buck_until(stop: &str) -> String {
    let keep = |l: &&str| !l.starts_with(".meas") && !l.starts_with(".check");
    let lines: Vec<String> = text("buck.cir")
        .lines()
        .filter(keep)
        .map(|l| l.replace(".tran 0.1u 6m", &format!(".tran 0.1u {stop}")))
        .collect();
    lines.join("\n")
}

/// `run` of a file of the ticket; its path is `<name>` on standard error.
fn run(name: &str, args: &[&str]) -> Run {
    let path = data(name);
    let mut all = vec!["run", path.as_str()];
    all.extend(args);
    let mut r = cli(&all);
    r.err = r.err.replace(&path, name);
    r
}

/// `run` of `body` with a title line and `.end`; its path is `t.cir` on standard error.
fn run_text(body: &str, args: &[&str]) -> Run {
    let mut s = Scratch::new();
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut all = vec!["run", path.as_str()];
    all.extend(args);
    let mut r = cli(&all);
    r.err = r.err.replace(&path, "t.cir");
    r
}

/// Period and iterations of the comment line, and the table after it.
fn split(r: &Run) -> (String, usize, Table) {
    assert_eq!(r.code, 0, "{}", r.err);
    let (first, rest) = r.out.split_once('\n').expect("lines");
    let first = first.strip_prefix("# shooting: period=").expect("comment");
    let (period, iterations) = first.split_once(" s, iterations=").expect("comment");
    let iterations = iterations.parse().expect("number");
    (period.to_owned(), iterations, Table::parse(rest))
}

/// Failed with exactly this text on standard error and nothing on standard output.
fn failed(r: &Run, code: i32, err: &str) {
    assert_eq!((r.code, r.err.as_str(), r.out.as_str()), (code, err, ""));
}

fn usage(error: &str) -> String {
    format!("lohuwika: error: {error}\nRun 'lohuwika --help' for usage.\n")
}

fn load(path: &str) -> Simulation {
    let flat = load_spice_file(path, &ReadOptions::default(), &FlattenOptions::default());
    let Ok(s) = build_simulation(&flat, &ImportOptions::default()) else {
        panic!("import of {path}");
    };
    s
}

fn shoot(name: &str, period: f64) -> Result<ShootResult, lohuwika_core::Error> {
    let s = load(&data(name));
    s.circuit.shoot(&s.settings, &ShootSettings::new(period))
}

/// Every column of `short` over its first period equals `long` over its last one, which ends at
/// `stop`, at 20 times.
fn same_period(long: &Table, short: &Table, stop: f64, period: f64, columns: &[&str]) {
    for name in columns {
        for k in 0..20 {
            let phase = (f64::from(k) + 0.37) / 20.0 * period;
            let (a, b) = (long.at(name, stop - period + phase), short.at(name, phase));
            let limit = 1e-6 + 1e-3 * a.abs();
            assert!((a - b).abs() <= limit, "{name} at {phase}: {a} {b}");
        }
    }
}

#[test]
fn shoot030_c01_buck_converges() {
    let r = run("buck.cir", &["--shoot", "1e-5"]);
    let (period, iterations, table) = split(&r);
    assert_eq!(period, "1e-05");
    assert!((2..=8).contains(&iterations), "{iterations}");
    assert_eq!(table.names[..2], ["time", "v(vin)"]);
    let found = shoot("buck.cir", PERIOD).expect("solution");
    assert!(found.residual <= 1.0, "{}", found.residual);
    assert_eq!(found.iterations, iterations);
}

#[test]
fn shoot030_c02_period_zero_is_e0362() {
    for period in ["0", "-1u"] {
        let r = run("buck.cir", &["--shoot", period]);
        let want = "lohuwika: error E0362: shooting: period must be > 0\n";
        assert!(r.code == 2 && r.out.is_empty(), "{}", r.out);
        assert!(r.err.starts_with(want), "{}", r.err);
    }
}

/// TC-173-1: LoHuWiKa#173 makes `auto` a value of `--shoot`; without `--steady` it is E0361, exit 1
/// (docs/TEST_CHANGES.md). Before, `auto` was no number and a usage error.
#[test]
fn shoot030_c03_auto_needs_a_probe() {
    let s = Scratch::new();
    let out = s.path("out.csv");
    let file = out.to_string_lossy().into_owned();
    let r = run("buck.cir", &["--shoot", "auto", "-o", &file]);
    let want = "buck.cir: error[E0361]: --shoot auto needs --steady <probe>\n";
    failed(&r, 1, want);
    let r = run("buck.cir", &["--shoot", "soon", "-o", &file]);
    failed(&r, 2, &usage("option --shoot needs a period in seconds"));
    assert!(!out.exists());
}

#[test]
fn shoot030_c04_one_iteration_is_too_few() {
    let r = run("buck.cir", &["--shoot", "1e-5", "--shoot-iter", "1"]);
    let want = "buck.cir: error[E0360]: shooting: no convergence after 1 iterations, residual ";
    let residual = r.err.strip_prefix(want).expect(&r.err).trim_end();
    assert!(residual.parse::<f64>().expect("number") > 1.0, "{residual}");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
}

#[test]
fn shoot030_c05_dc_needs_one_iteration() {
    let (_, iterations, table) = split(&run("dc.cir", &["--shoot", "1m"]));
    assert_eq!(iterations, 1);
    let out = table.col("v(out)");
    assert!(out.iter().all(|v| (v - 5.0).abs() < 1e-6), "{out:?}");
}

#[test]
fn shoot030_c06_first_period_equals_the_settled_run() {
    let mut s = Scratch::new();
    let long = s.write("long.cir", &buck_until("20m"));
    let window = ["--window", "19.98m,20m"];
    let long = cli(&["run", window[0], window[1], &long]);
    assert_eq!(long.code, 0, "{}", long.err);
    let long = Table::parse(&long.out);
    let (_, _, short) = split(&run_text(&buck_until("0.5m"), &["--shoot", "1e-5"]));
    assert_eq!(short.names, long.names);
    assert_eq!(short.col("time")[0].to_bits(), 0);
    let end = short.col("time").last().expect("rows");
    assert!((end - 5e-4).abs() < 1e-12, "{end}");
    let columns: Vec<&str> = long.names[1..].iter().map(String::as_str).collect();
    same_period(&long, &short, 0.02, PERIOD, &columns);
}

#[test]
fn shoot030_c07_growing_is_e0363() {
    let s = Scratch::new();
    let out = s.path("out.csv");
    let file = out.to_string_lossy().into_owned();
    let r = run("growing.cir", &["--shoot", "1e-5", "-o", &file]);
    let want = "growing.cir: error[E0363]: shooting: circuit has no periodic solution near the \
                start (period map singular)\n";
    failed(&r, 1, want);
    assert!(!out.exists());
}

/// The answer to another start comes from normal runs that start with `.ic`.
#[test]
fn shoot030_c08_matrix_equals_the_response() {
    let body = |a: f64, b: f64, stop: f64| {
        format!(
            "test\nV1 in 0 sin(1 1 1k)\nR1 in a 1k\nC1 a 0 1u\nD1 a b dm\nC2 b 0 0.5u\n\
             R2 b 0 2k\n.model dm d(is=1e-9 n=2)\n.ic v(a)={a:?} v(b)={b:?}\n\
             .options reltol=1e-7 abstol=1e-9\n.tran 2u {stop:?} uic\n.end\n"
        )
    };
    let mut s = Scratch::new();
    let mut circuit = |a: f64, b: f64, stop: f64| load(&s.write("t.cir", &body(a, b, stop)));
    let period = 1e-3;
    let c = circuit(0.0, 0.0, 2.0 * period);
    let shoot = ShootSettings::new(period);
    let found = c.circuit.shoot(&c.settings, &shoot).expect("solution");
    assert_eq!(found.states, ["v(a)", "v(b)"]);
    assert!(found.phi.len() == 2 && found.phi.iter().all(|r| r.len() == 2));
    let mut end = |a: f64, b: f64| {
        let c = circuit(a, b, period);
        let r = c.circuit.run(&c.settings).expect("run");
        let last = r.samples.last().expect("samples");
        let of = |n: &str| {
            let k = c.circuit.node_names().iter().position(|m| m == n);
            last.volts[k.expect("node")]
        };
        [of("a"), of("b")]
    };
    let x = &found.x0;
    let base = end(x[0], x[1]);
    for (end, start) in base.iter().zip(x) {
        assert!((end - start).abs() < 1e-5, "{base:?} {x:?}");
    }
    let dx = [2e-3, -1e-3];
    let (up, down) = (
        end(x[0] + dx[0], x[1] + dx[1]),
        end(x[0] - dx[0], x[1] - dx[1]),
    );
    let size = found
        .phi
        .iter()
        .flatten()
        .fold(0.0_f64, |m, v| m.max(v.abs()))
        * 2e-3;
    for (i, row) in found.phi.iter().enumerate() {
        let change = 0.5 * (up[i] - down[i]);
        let told = row[0] * dx[0] + row[1] * dx[1];
        assert!((change - told).abs() <= 1e-3 * size, "{change} {told}");
    }
}

#[test]
fn shoot030_c09_api_with_period_zero() {
    for period in [0.0, -1.0] {
        let e = shoot("buck.cir", period).expect_err("no period");
        assert_eq!(e.message(), "E0362: shooting: period must be > 0");
    }
}

/// The state is found, and the first period of the steady state is there, in less time than the
/// settled run needs.
#[test]
fn shoot030_c10_faster_than_the_settled_run() {
    let mut s = Scratch::new();
    let mut seconds = |stop: &str, args: &[&str]| {
        let path = s.write("t.cir", &buck_until(stop));
        let begin = Instant::now();
        let r = cli(&[&["run", &path], args].concat());
        assert_eq!(r.code, 0, "{}", r.err);
        begin.elapsed().as_secs_f64()
    };
    let shooting = seconds("10u", &["--shoot", "1e-5"]);
    let long = seconds("20m", &[]);
    assert!(shooting <= long, "{shooting} {long}");
}

#[test]
fn shoot030_c11_wrong_period_is_no_silent_success() {
    let r = run("buck.cir", &["--shoot", "1.1e-5"]);
    let want = "warning: shooting: source between 'drive' and '0' does not repeat with the period \
                1.1e-5 s\nbuck.cir: error[E0360]: shooting: no convergence after ";
    assert!(r.err.starts_with(want), "{}", r.err);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
}

#[test]
fn shoot030_c12_without_the_option_nothing_changes() {
    let example = format!(
        "{}/../../examples/buck-12v-to-5v/circuit.cir",
        env!("CARGO_MANIFEST_DIR")
    );
    let example = std::fs::read_to_string(example).expect("example");
    assert_eq!(text("buck.cir"), example);
    for name in ["buck.cir", "dc.cir"] {
        let r = run(name, &[]);
        assert_eq!(r.code, 0, "{}", r.err);
        assert!(r.out.starts_with("time,"), "{name}");
    }
}

/// The circuits of this ticket are its own: none of them is in the folder of LoHuWiKa#018.
#[test]
fn shoot030_c13_own_circuits() {
    for name in ["dc.cir", "growing.cir"] {
        let title = text(name).lines().next().map(str::to_owned);
        let title = title.expect("title");
        let dir = format!("{}/tests/data/steady", env!("CARGO_MANIFEST_DIR"));
        for file in std::fs::read_dir(dir).expect("folder") {
            let other = std::fs::read(file.expect("entry").path()).expect("file");
            let other = String::from_utf8_lossy(&other).into_owned();
            assert!(!other.contains(&title), "{name}");
        }
    }
}

#[test]
fn limits_can_be_changed() {
    let iterations = |args: &[&str]| {
        let all = [&["--shoot", "10u"], args].concat();
        split(&run_text(&buck_until("10u"), &all)).1
    };
    let usual = iterations(&[]);
    assert_eq!(iterations(&["--shoot-iter", &usual.to_string()]), usual);
    assert!(iterations(&["--shoot-tol", "1e-2"]) <= usual);
    assert!(iterations(&["--shoot-tol", "1e-7"]) >= usual);
}

#[test]
fn wrong_values_and_options() {
    let iterations = "option --shoot-iter needs a whole number of at least 1";
    let tolerance = "option --shoot-tol needs a relative tolerance above 0 and below 1";
    for (args, error) in [
        (&["--shoot"][..], "option --shoot needs a period in seconds"),
        (&["--shoot", "1u", "--shoot-iter", "0"], iterations),
        (&["--shoot", "1u", "--shoot-iter", "x"], iterations),
        (&["--shoot", "1u", "--shoot-tol", "0"], tolerance),
        (&["--shoot", "1u", "--shoot-tol", "1"], tolerance),
        (&["--shoot-iter", "3"], "--shoot-iter needs --shoot"),
        (&["--shoot-tol", "1u"], "--shoot-tol needs --shoot"),
        (
            &["--shoot", "1u", "--steady", "auto"],
            "--shoot cannot be used with --steady",
        ),
        (
            &["--shoot", "1u", "--format", "bin", "-o", "x.bin"],
            "--shoot cannot be used with --format bin",
        ),
        (
            &["--shoot", "1u", "--reuse", "x.bin"],
            "--shoot cannot be used with --reuse",
        ),
    ] {
        failed(&run("dc.cir", args), 2, &usage(error));
    }
    let circuit = "V1 a 0 1\nR1 a b 1k\nC1 b 0 1u\n";
    let r = run_text(&format!("{circuit}.op"), &["--shoot", "1u"]);
    failed(&r, 2, &usage("--shoot needs a .tran analysis"));
    let steps = format!("{circuit}.param x=1\n.step param x 1 2 1\n.tran 1u 1m");
    for (body, args) in [
        (steps.as_str(), &["--shoot", "1u"][..]),
        (
            &format!("{circuit}.tran 1u 1m"),
            &["--shoot", "1u", "--mc", "2"],
        ),
    ] {
        let r = run_text(body, args);
        assert!(r.code != 0 && r.out.is_empty(), "{}", r.err);
        assert!(r.err.contains("--shoot"), "{}", r.err);
    }
}

#[test]
fn a_period_longer_than_the_run_is_e0367() {
    let r = run("dc.cir", &["--shoot", "6m"]);
    let want = "dc.cir: error[E0367]: shooting: period 6e-3 s is longer than the run of 5e-3 s\n";
    failed(&r, 1, want);
}

#[test]
fn a_run_of_one_period_is_enough() {
    let (_, _, table) = split(&run("dc.cir", &["--shoot", "5m"]));
    assert_eq!(table.col("time").last(), Some(&5e-3));
}

/// A direct current in an inductor without resistance, and the charge of a node between
/// capacitors: every value repeats.
#[test]
fn states_that_can_have_any_value_are_e0363() {
    let source = "V1 a 0 sin(0 1 1k)\n";
    for rest in ["L1 a 0 1m", "C1 a m 1u\nC2 m 0 1u"] {
        let r = run_text(&format!("{source}{rest}\n.tran 5u 10m"), &["--shoot", "1m"]);
        let want = "t.cir: error[E0363]: shooting: circuit has no periodic solution near the \
                    start (period map singular)\n";
        failed(&r, 1, want);
    }
}

#[test]
fn parts_with_other_memory_are_e0365() {
    let delay = "V1 in 0 pulse(0 1 0 1u 1u 0.3m 1m)\nR1 out 0 1k\n\
                 E1 out 0 in 0 laplace={exp(-0.1m*s)/(1+1m*s)}\n.tran 5u 10m";
    let r = run_text(delay, &["--shoot", "1m"]);
    let want = "t.cir: error[E0365]: shooting: delayed source between 'e1#delay' and '0' has a \
                memory that shooting cannot set\n";
    failed(&r, 1, want);

    let machine = "V1 din 0 pulse(0 5 0.1m 1u 1u 1m 2m)\nV2 vdd 0 5\n\
                   X1 din vdd 0 generic_test_receiver\n.tran 10u 20m";
    let library = format!("{}/tests/data/loads/machines", env!("CARGO_MANIFEST_DIR"));
    let r = run_text(machine, &["--shoot", "2m", "--library", &library]);
    let want = "t.cir: error[E0365]: shooting: state machine 'x1' has a memory that shooting \
                cannot set\n";
    failed(&r, 1, want);

    let monitor = "V1 bus 0 12\nVS vs 0 3.3\nXU1 bus load bus vs 0 generic_power_monitor_20bit\n\
                   R1 load 0 10\n.tran 10u 5m";
    let library = format!("{}/../../library", env!("CARGO_MANIFEST_DIR"));
    let r = run_text(monitor, &["--shoot", "1m", "--library", &library]);
    let want = "t.cir: error[E0365]: shooting: power monitor 'xu1' has a memory that shooting \
                cannot set\n";
    failed(&r, 1, want);
}

/// The second source only drives a resistor, so no state sees that it does not repeat.
#[test]
fn a_source_with_another_period_is_e0366() {
    let body = "V1 in 0 sin(0 1 1k)\nR1 in out 1k\nC1 out 0 1u\nR2 b 0 1k\n";
    let want = "t.cir: error[E0366]: shooting: source between 'b' and '0' does not repeat with \
                the period 1e-3 s\n";
    for other in [
        "V2 b 0 sin(0 1 1.5k)",
        "V2 b 0 pulse(0 1 0 1u 1u 0.1m 0.3m)",
        // The first period has no pulse before 0.8 ms, the second one does.
        "V2 b 0 pulse(0 1 0.8m 1u 1u 0.5m 1m)",
        "I2 b 0 pwl(0 0 1.5m 0 1.6m 1m)",
        "B2 b 0 V={time}",
    ] {
        let r = run_text(&format!("{body}{other}\n.tran 5u 10m"), &["--shoot", "1m"]);
        failed(&r, 1, want);
    }
    // Half and a third of the period.
    for other in ["V2 b 0 sin(0 1 2k)", "V2 b 0 pulse(0 1 0 1u 1u 0.1m 0.5m)"] {
        let r = run_text(&format!("{body}{other}\n.tran 5u 10m"), &["--shoot", "1m"]);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{other}");
    }
}

#[test]
fn a_later_load_step_gives_a_notice() {
    let body = "V1 in 0 pulse(0 1 0 1u 1u 0.3m 1m)\nR1 in out 1k\nC1 out 0 10u\n\
                I1 out 0 pwl(0 0 5m 0 5.001m 0.1m)\n.tran 5u 10m";
    let r = run_text(body, &["--shoot", "1m"]);
    let want =
        "notice: shooting: source between 'out' and '0' changes after the second period; the \
                run starts in the steady state before that\n";
    assert_eq!(r.err, want);
    let (_, _, t) = split(&r);
    let of = |at: f64| t.at("v(out)", at);
    assert!((of(4e-3) - of(0.0)).abs() < 1e-5);
    assert!(of(10e-3) < of(0.0) - 0.02);
}

/// Every kind of memory that shooting sets, against a long run.
#[test]
fn circuits_with_memory_match_the_settled_run() {
    let boost = "V1 in 0 5\nVG g 0 pulse(0 10 0 20n 20n 4u 10u)\nL1 in sw 22u\nM1 sw g 0 0 nm\n\
                 D1 sw out dm\nC1 out 0 22u\nR1 out 0 5\n.model nm nmos(vto=2 kp=5)\n\
                 .model dm d(is=1e-9 n=1.2 cjo=200p tt=5n)";
    let laplace = "V1 in 0 pulse(0 1 0 1u 1u 0.3m 1m)\nE1 out 0 in 0 laplace={1/(1+2m*s+4u*s*s)}\n\
                   R1 out 0 1k";
    let amplifier = "V1 vcc 0 12\nV2 in 0 sin(0 10m 1k)\nC1 in b 1u\nR1 vcc b 47k\nR2 b 0 10k\n\
                     RC vcc c 2.2k\nRE e 0 470\nCE e 0 10u\nQ1 c b e qn\nC2 c out 1u\n\
                     RL out 0 10k\n.model qn npn(is=1e-14 bf=200 cje=10p cjc=4p tf=0.3n)";
    let rectifier = "V1 in 0 sin(0 10 50)\nD1 in out dm\nC1 out 0 470u\nR1 out 0 100\n\
                     .model dm d(is=1e-9 n=1.5 cjo=100p)";
    for (body, step, period, stop, columns) in [
        (boost, "0.1u", 1e-5, 5e-3, &["v(out)", "i(l1)"][..]),
        (laplace, "5u", 1e-3, 0.06, &["v(out)"]),
        (amplifier, "5u", 1e-3, 0.3, &["v(b)", "v(c)", "v(e)"]),
        (rectifier, "20u", 2e-2, 1.0, &["v(out)"]),
    ] {
        let of = |stop: f64| format!("{body}\n.tran {step} {stop:?}");
        let long = run_text(&of(stop), &[]);
        assert_eq!(long.code, 0, "{}", long.err);
        let short = run_text(&of(period), &["--shoot", &format!("{period:?}")]);
        let (_, _, short) = split(&short);
        same_period(&Table::parse(&long.out), &short, stop, period, columns);
    }
}

/// The time constant is 2000 periods: the residual of the first start is small, but it is far
/// from the end. Negative: the start is not taken as settled.
#[test]
fn a_slow_state_is_not_taken_as_settled() {
    let body = "V1 a 0 sin(1 1 1k)\nR1 a m 200k\nC1 m 0 10u\n.ic v(m)=0.99\n.tran 5u 1m uic";
    let (_, iterations, t) = split(&run_text(body, &["--shoot", "1m", "--shoot-tol", "1e-4"]));
    assert!(iterations > 1);
    let start = t.col("v(m)")[0];
    assert!((start - 1.0).abs() < 1e-3, "{start}");
}

#[test]
fn readers_of_a_result_skip_the_comment() {
    let mut s = Scratch::new();
    let csv = s.path("r.csv").to_string_lossy().into_owned();
    let r = run("buck.cir", &["--shoot", "1e-5", "-o", &csv]);
    assert_eq!(r.code, 0, "{}", r.err);
    let with = std::fs::read_to_string(&csv).expect("result");
    let (_, without) = with.split_once('\n').expect("comment");
    let plain = s.write("p.csv", without);
    let emi = |file: &str| cli(&["emi", file, "--probe", "sw", "--period", "10u"]);
    let (a, b) = (emi(&csv), emi(&plain));
    assert_eq!(a.code, b.code, "{}", a.err);
    assert!(!a.out.is_empty() && !a.err.contains("error"), "{}", a.err);
    assert_eq!(a.out.replace(&csv, &plain), b.out);

    let fixture = "../lohuwika-layout/tests/fixtures/buck_good.kicad_pcb";
    let board = format!("{}/{fixture}", env!("CARGO_MANIFEST_DIR"));
    let config = s.write(
        "loops.toml",
        "[[loop]]\nname = \"hot\"\ncurrent_signal = \"i(l1)\"\n\
         pads = [\"C1.1\", \"Q1.D\", \"Q1.S\", \"Q2.D\", \"Q2.S\", \"C1.2\"]\n",
    );
    let loops = |file: &str| {
        cli(&[
            "layout", "loops", &board, "--config", &config, "--json", "--sim", file,
        ])
    };
    let (a, b) = (loops(&csv), loops(&plain));
    assert_eq!((a.code, &a.out), (0, &b.out), "{}", a.err);
    assert!(a.out.contains("max_di_dt"), "{}", a.out);
    let _ = std::fs::remove_file(&csv);
}

#[test]
fn the_cache_is_off() {
    let r = run("dc.cir", &["--shoot", "5m", "--cache"]);
    assert_eq!((r.code, r.err.as_str()), (0, "cache: off for --shoot\n"));
    let of = |shoot| {
        let s = Settings {
            shoot,
            ..Settings::default()
        };
        s.key_text()
    };
    let (none, a, b) = (
        of(None),
        of(Some(ShootSettings::new(1.0))),
        of(Some(ShootSettings::new(2.0))),
    );
    assert!(!none.contains("shoot") && a != none && a != b);
}

/// Measurements see the steady state, with and without the waveform; `.save` and `--window` choose
/// what follows the comment.
#[test]
fn measurements_and_choice_of_rows() {
    let short = |t: &str| t.replace("5.5m", "0.1m").replace("6m", "0.2m");
    let body = short(&text("buck.cir")).replace(".end\n", "");
    let r = run_text(&body, &["--shoot", "1e-5"]);
    assert_eq!(r.code, 0, "{}", r.err);
    let none = run_text(&body, &["--shoot", "1e-5", "--record", "none"]);
    assert_eq!((none.code, none.out.contains("# shooting")), (0, false));
    for run in [&r, &none] {
        assert!((support::meas_value(&run.err, "iload") - 0.99746).abs() < 1e-4);
    }
    let args = [
        "--shoot",
        "1e-5",
        "--save",
        "v(out)",
        "--window",
        "0.1m,0.2m",
    ];
    let (_, _, table) = split(&run_text(&body, &args));
    assert_eq!(table.names, ["time", "v(out)"]);
    assert!(table.col("time")[0] > 0.9e-4);
}

#[test]
fn the_page_explains_the_codes() {
    let (doc, dir) = support::repo_doc("docs/api/shooting.md");
    for code in ["E0360", "E0362", "E0363", "E0365", "E0366", "E0367"] {
        assert!(doc.contains(&format!("**{code} explained:**")), "{code}");
    }
    assert_eq!(support::broken_links(&doc, &dir), Vec::<String>::new());
    let help = cli(&["--help"]).out;
    for option in ["--shoot <", "--shoot-iter <n>", "--shoot-tol <rel>"] {
        assert!(help.contains(option) && doc.contains(option), "{option}");
    }
}

/// First column whose row at t = 0 is not the row one period later, and its two values.
fn first_row_differs(t: &Table, period: f64) -> Option<(String, f64, f64)> {
    t.names[1..].iter().find_map(|name| {
        let (a, b) = (t.col(name)[0], t.at(name, period));
        // The accuracy of the run (reltol, abstol).
        ((a - b).abs() > 1e-6 + 1e-3 * b.abs()).then(|| (name.clone(), a, b))
    })
}

/// LoHuWiKa#299: the current of a source is no state, it was the one of the iteration before.
#[test]
fn shoot299_c01_first_row_is_the_row_one_period_later() {
    let pwm = format!(
        "{}/tests/data/steady/pwm_rc.cir",
        env!("CARGO_MANIFEST_DIR")
    );
    let (_, _, t) = split(&cli(&["run", &pwm, "--shoot", "5e-5"]));
    assert!(t.names.contains(&"i(vp)".to_owned()), "{:?}", t.names);
    assert_eq!(first_row_differs(&t, 5e-5), None);
    // Nodes without a capacitance, and currents into the pins of a part.
    let mut s = Scratch::new();
    let path = s.write(
        "part.cir",
        "part\nV1 in 0 sin(1 1 1k 0 0 50)\nR1 in m 100\nR3 m a 100\nX1 a k generic_led\n\
         C1 a 0 1u\nR2 k 0 10\n.tran 5u 2m uic\n.end\n",
    );
    let library = format!("{}/../../library", env!("CARGO_MANIFEST_DIR"));
    let save = "v(m),v(a),v(k),i(v1),i(x1.a)";
    let args = ["--shoot", "1m", "--library", &library, "--save", save];
    let r = cli(&[&["run", path.as_str()][..], &args].concat());
    let (_, _, t) = split(&r);
    assert_eq!(t.names.len(), 6, "{:?}", t.names);
    assert_eq!(first_row_differs(&t, 1e-3), None);
}

/// Negative: the old value of the ticket is found.
#[test]
fn shoot299_c02_the_old_current_is_rejected() {
    let pwm = format!(
        "{}/tests/data/steady/pwm_rc.cir",
        env!("CARGO_MANIFEST_DIR")
    );
    let (_, _, mut t) = split(&cli(&["run", &pwm, "--shoot", "5e-5"]));
    let current = t.cols.get_mut("i(vp)").expect("column");
    current[0] = 1.86e-4;
    let (name, old, _) = first_row_differs(&t, 5e-5).expect("difference");
    assert_eq!((name.as_str(), old), ("i(vp)", 1.86e-4));
}

/// LoHuWiKa#299, found by LoHuWiKa#298: a node without a capacitance had a wrong voltage in the first
/// row, so a `.check` failed and `--ratings strict` found a violation that is none.
#[test]
fn shoot299_checks_and_ratings_see_the_right_first_row() {
    let of = |least: &str, vmax: &str| {
        let body = format!(
            "V1 a 0 pulse(0 5 0 1u 1u 50u 100u)\nR1 a b 1k\nC1 b 0 10u\nR2 b m 10k vmax={vmax}\n\
             R3 m 0 10k\n.tran 1u 200u\n.meas tran least min v(m)\n.check least min={least}"
        );
        run_text(&body, &["--shoot", "100u", "--ratings", "strict"])
    };
    let r = of("1.2", "1.3");
    let (_, _, t) = split(&r);
    assert_eq!(first_row_differs(&t, 1e-4), None);
    let first = |name: &str| t.col(name)[0];
    assert!((first("v(m)") - 1.2112).abs() < 1e-4, "{}", first("v(m)"));
    assert!((first("v(m)") - 0.5 * first("v(b)")).abs() < 1e-6);
    assert!(r.err.contains("ratings: no violations"), "{}", r.err);
    // Negative: what is too much in every row is still found.
    let r = of("1.3", "1.3");
    assert_eq!(r.code, 3, "{}", r.err);
    assert!(!r.err.contains("E1090"), "{}", r.err);
    let r = of("1.2", "1.2");
    assert_eq!(r.code, 3, "{}", r.err);
    let end = "error E1090: 1 rating violations\n";
    assert!(r.err.ends_with(end), "{}", r.err);
}
