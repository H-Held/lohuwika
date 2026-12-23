// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#200: `run --shoot --jobs`: periods at once, same bits; `shoot200_cNN` is check CNN of
//! the ticket. The interface of the crate: `crates/lohuwika-core/tests/shooting.rs`.

mod support;

use std::time::Instant;

use lohuwika_core::sim::circuit::{CircuitCopies, Settings, ShootSettings};
use lohuwika_spice::import::{build_simulation, ImportOptions, Simulation};
use lohuwika_spice::netlist::{load_spice_file, FlattenOptions, ReadOptions};
use support::{cli, Run, Scratch};

/// Least speed-up per thread (R2 of the ticket).
const PER_THREAD: f64 = 0.6;

fn data(name: &str) -> String {
    format!("{}/tests/data/shooting/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// RC ladder with `n` states at a pulse source with a period of 10 us.
fn ladder(n: usize) -> String {
    let mut text = "RC ladder\nV1 n0 0 pulse(0 5 0 0.1u 0.1u 4.9u 10u)\n".to_owned();
    for k in 1..=n {
        let nano = 1 + k % 5;
        text += &format!("R{k} n{} n{k} 100\nC{k} n{k} 0 {nano}n\n", k - 1);
    }
    text + &format!("RL n{n} 0 10k\n.tran 50n 10u\n.end\n")
}

/// `Err` when exit code, waveform or messages are not the same bytes.
fn same(a: &Run, b: &Run) -> Result<(), String> {
    if a.code != b.code || a.err != b.err {
        return Err(format!("{} {}\n{} {}", a.code, a.err, b.code, b.err));
    }
    let differs = |(x, y): &(&str, &str)| x != y;
    match a.out.lines().zip(b.out.lines()).position(|p| differs(&p)) {
        Some(line) => Err(format!("line {}", line + 1)),
        None if a.out == b.out => Ok(()),
        None => Err("length".to_owned()),
    }
}

/// The run with 1, 2 and 8 threads and without `--jobs` is the same; the one with 1.
fn same_for_every_number(path: &str, args: &[&str]) -> Run {
    let run = |jobs: &[&str]| cli(&[&["run", path], args, jobs].concat());
    let one = run(&["--jobs", "1"]);
    for jobs in [&["--jobs", "2"][..], &["--jobs", "8"], &[]] {
        assert_eq!(same(&one, &run(jobs)), Ok(()), "{path} {jobs:?}");
    }
    one
}

#[test]
fn shoot200_c01_every_number_of_jobs_gives_the_same_bits() {
    let mut s = Scratch::new();
    let ladder = s.write("ladder.cir", &ladder(16));
    // Newton iterations with a matrix that is used again, a function, and a part that switches.
    let boost = s.write(
        "boost.cir",
        "boost\nV1 in 0 5\nVG g 0 pulse(0 10 0 20n 20n 4u 10u)\nL1 in sw 22u\nM1 sw g 0 0 nm\n\
         D1 sw out dm\nC1 out 0 22u\nB1 out 0 I={v(out)/5+0.01*v(out)*v(out)}\n\
         .model nm nmos(vto=2 kp=5)\n.model dm d(is=1e-9 n=1.2 cjo=200p tt=5n)\n\
         .tran 0.1u 20u\n.end\n",
    );
    for path in [data("buck.cir"), ladder, boost] {
        let one = same_for_every_number(&path, &["--shoot", "10u"]);
        assert_eq!(one.code, 0, "{}", one.err);
        assert!(one
            .out
            .starts_with("# shooting: period=1e-05 s, iterations="));
    }
}

/// The same error, whichever thread meets it first.
#[test]
fn errors_do_not_depend_on_the_jobs() {
    let one = same_for_every_number(&data("growing.cir"), &["--shoot", "1e-5"]);
    assert!(one.err.contains("error[E0363]"), "{}", one.err);
    let args = ["--shoot", "1e-5", "--shoot-iter", "1"];
    let one = same_for_every_number(&data("buck.cir"), &args);
    assert!(one.err.contains("error[E0360]"), "{}", one.err);
}

/// Every thread builds its own circuit: with the library and the pin currents of the run.
#[test]
fn library_parts_and_pin_currents_are_in_every_thread() {
    let mut s = Scratch::new();
    let path = s.write(
        "part.cir",
        "part\nV1 in 0 sin(0 1 1k)\nR1 in a 100\nX1 a k generic_led\nC1 a 0 1u\nR2 k 0 10\n\
         C2 k 0 1u\n.tran 5u 1m\n.end\n",
    );
    let library = format!("{}/../../library", env!("CARGO_MANIFEST_DIR"));
    let signals = "v(a),i(x1.a)";
    let args = ["--shoot", "1m", "--library", &library, "--save", signals];
    let one = same_for_every_number(&path, &args);
    assert_eq!(one.code, 0, "{}", one.err);
    assert!(one.out.contains("i(x1.a)"), "{}", one.out);
}

#[test]
fn shoot200_c03_one_wrong_bit_is_found() {
    let mut s = Scratch::new();
    let path = s.write("ladder.cir", &ladder(3));
    let run = || cli(&["run", &path, "--shoot", "10u", "--jobs", "1"]);
    let (one, mut other) = (run(), run());
    assert_eq!(same(&one, &other), Ok(()));
    let last = other.out.trim_end().len() - 1;
    let digit = other.out.remove(last);
    // The lowest bit of the last digit.
    other.out.insert(last, char::from(digit as u8 ^ 1));
    let lines = one.out.lines().count();
    assert_eq!(same(&one, &other), Err(format!("line {lines}")));
}

/// `Err` when `many` is not at least [`PER_THREAD`] times `threads` faster than `one`.
fn fast_enough(one: f64, many: f64, threads: u32) -> Result<f64, String> {
    let (got, least) = (one / many, PER_THREAD * f64::from(threads));
    if got >= least {
        Ok(got)
    } else {
        Err(format!("{got:.1} < {least:.1}, rejected"))
    }
}

#[test]
fn shoot200_c04_no_speed_up_is_found() {
    let e = fast_enough(0.5, 0.5, 8).expect_err("same time");
    assert_eq!(e, "1.0 < 4.8, rejected");
    assert_eq!(fast_enough(0.5, 0.1, 8), Ok(5.0));
}

#[test]
fn shoot200_c05_more_jobs_than_periods() {
    let path = data("dc.cir");
    let run = |jobs: &str| cli(&["run", &path, "--shoot", "5m", "--jobs", jobs]);
    let one = run("1");
    assert_eq!(one.code, 0, "{}", one.err);
    for jobs in ["8", "1000"] {
        assert_eq!(same(&one, &run(jobs)), Ok(()));
    }
}

#[test]
fn jobs_must_be_a_number_above_0() {
    let r = cli(&["run", &data("dc.cir"), "--shoot", "5m", "--jobs", "0"]);
    let want = "lohuwika: error E1052: --jobs needs 1 or more\n";
    assert!(r.err.starts_with(want), "{}", r.err);
    assert_eq!((r.code, r.out.as_str()), (2, ""));
}

fn load(path: &str) -> Option<Simulation> {
    let flat = load_spice_file(path, &ReadOptions::default(), &FlattenOptions::default());
    build_simulation(&flat, &ImportOptions::default()).ok()
}

/// C2: only the shooting, with the circuits of the threads. Prints one line per number of threads.
#[test]
#[ignore = "benchmark: needs an idle machine with 8 cores"]
fn shoot200_c02_speed_up() {
    let mut s = Scratch::new();
    let mut slow = Vec::new();
    for states in [16, 32] {
        let path = s.write("ladder.cir", &ladder(states));
        let simulation = load(&path).expect("circuit");
        let seconds = |threads: usize| {
            let path = path.clone();
            let copies = CircuitCopies::new(move || load(&path).map(|s| s.circuit));
            let settings = Settings {
                threads,
                copies: Some(copies),
                ..simulation.settings.clone()
            };
            let mut times: Vec<f64> = (0..5)
                .map(|_| {
                    let begin = Instant::now();
                    let shoot = ShootSettings::new(1e-5);
                    let found = simulation.circuit.shoot(&settings, &shoot);
                    assert_eq!(found.expect("solution").x0.len(), states);
                    begin.elapsed().as_secs_f64()
                })
                .collect();
            times.sort_by(f64::total_cmp);
            times[2]
        };
        let one = seconds(1);
        for threads in [2, 4, 8] {
            let many = seconds(threads as usize);
            let what = fast_enough(one, many, threads);
            println!("{states} states, {threads} threads: {one:.4} s, {many:.4} s, {what:?}");
            slow.extend(what.err());
        }
    }
    assert!(slow.is_empty(), "{slow:?}");
}
