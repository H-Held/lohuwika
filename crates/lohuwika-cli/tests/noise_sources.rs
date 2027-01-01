// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Noise sources of parts (LoHuWiKa#230). The numbers of the checks are those of the ticket.

use crate::support;

use std::fs;
use std::path::{Path, PathBuf};

use support::{cli, unique_temp_dir, Run, Scratch, Table};

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/loads/noise");
const PART: &str = "parts/generic_test_noise.toml";

const BURST: &str = "type = \"burst\"\namplitude = \"{level}\"\nrate = \"20 Hz\"\n\
                     duration = \"5 ms\"\nseed = 7";
const WHITE: &str =
    "type = \"white\"\ndensity = \"1 mV/sqrt(Hz)\"\nbandwidth = \"10 kHz\"\nseed = 7";
const PINK: &str = "type = \"pink\"\ndensity = \"10 mV/sqrt(Hz)\"\nf_min = \"10 Hz\"\n\
                    f_max = \"10 kHz\"\nseed = 7";

/// Copy of the test library with other keys in `[model.noise]`, removed at the end.
struct Lib(PathBuf);

impl Lib {
    fn new(output: &str, keys: &str) -> Self {
        let lib = Self(unique_temp_dir("lohuwika-lib230"));
        fs::create_dir_all(lib.0.join("parts")).expect("folder");
        let from = |f: &str| Path::new(LIB).join(f);
        fs::copy(from("library.toml"), lib.0.join("library.toml")).expect("copy");
        let text = fs::read_to_string(from(PART)).expect("part");
        let (head, _) = text.split_once("[model.noise]").expect("noise table");
        let text =
            format!("{head}[model.noise]\noutput = \"{output}\"\nnodes = [\"p\", \"n\"]\n{keys}\n");
        fs::write(lib.0.join(PART), text).expect("write");
        lib
    }

    /// The source at 1 kOhm; paths are cut from the messages.
    fn run(&self, settings: &str, analysis: &str) -> Run {
        run(&self.0.to_string_lossy(), settings, analysis)
    }
}

impl Drop for Lib {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(library: &str, settings: &str, analysis: &str) -> Run {
    let mut s = Scratch::new();
    let body = format!("X1 a 0 generic_test_noise {settings}\nR1 a 0 1k\n{analysis}");
    let path = s.write("t.cir", &format!("test\n{body}\n.end\n"));
    let mut r = cli(&["run", "--library", library, &path]);
    r.err = r.err.replace(&path, "t.cir");
    r
}

/// CSV output of a run without errors.
fn csv(keys: &str, analysis: &str) -> String {
    let r = Lib::new("voltage", keys).run("", analysis);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    r.out
}

fn volts(csv: &str) -> Vec<f64> {
    Table::parse(csv).col("v(a)").to_vec()
}

fn error(keys: &str, analysis: &str, want: &str) {
    let r = Lib::new("voltage", keys).run("", analysis);
    assert_eq!(r.code, 1, "{}", r.err);
    assert!(r.err.contains(want), "{}\nwanted: {want}", r.err);
    assert_eq!(r.out, "");
}

#[test]
fn lib230_c10_same_seed_same_bytes() {
    let one = || run(LIB, "", ".tran 1m 1");
    let (a, b) = (one(), one());
    assert_eq!((a.code, a.err.as_str()), (0, ""));
    assert_eq!(a.out, b.out);
    let v = volts(&a.out);
    assert!(v.contains(&1.0), "no burst");
    assert!(v.contains(&0.0), "always on");
    assert!(v.iter().all(|v| (0.0..=1.0).contains(v)));
    // The keys used by the other tests are those of the file.
    assert_eq!(a.out, csv(BURST, ".tran 1m 1"));
}

#[test]
fn lib230_c11_other_seed_other_bursts() {
    let other = BURST.replace("seed = 7", "seed = 8");
    assert_ne!(csv(BURST, ".tran 1m 1"), csv(&other, ".tran 1m 1"));
}

#[test]
fn lib230_c12_seed_is_required() {
    for keys in [BURST, WHITE, PINK] {
        error(
            &keys.replace("\nseed = 7", ""),
            ".tran 1m 10m",
            "parts/generic_test_noise.toml:35:1: error[E0232]: noise source 'x1': seed required",
        );
    }
}

#[test]
fn lib230_c22_white_and_pink_same_seed_same_bytes() {
    for keys in [WHITE, PINK] {
        let a = csv(keys, ".tran 1m 20m");
        assert_eq!(a, csv(keys, ".tran 1m 20m"));
        let v = volts(&a);
        assert!(v.iter().any(|x| *x != v[0]), "constant");
    }
}

#[test]
fn lib230_c23_white_and_pink_other_seed_other_series() {
    for keys in [WHITE, PINK] {
        let other = keys.replace("seed = 7", "seed = 8");
        assert_ne!(csv(keys, ".tran 1m 20m"), csv(&other, ".tran 1m 20m"));
    }
}

/// Every shape at its extreme values and between them.
#[test]
fn ripple_shapes_and_phase() {
    let at = |keys: &str, t: f64| {
        let ripple =
            format!("type = \"ripple\"\namplitude = 2\nfrequency = \"100 Hz\"\noffset = 1\n{keys}");
        // Quarter periods lie on the print grid.
        Table::parse(&csv(&ripple, ".tran 0.5m 20m 0 20u")).at("v(a)", t)
    };
    let quarter = std::f64::consts::FRAC_PI_2;
    for (keys, want) in [
        ("".to_owned(), [1.0, 3.0, 1.0, -1.0]),
        ("shape = \"triangle\"".to_owned(), [1.0, 3.0, 1.0, -1.0]),
        ("shape = \"full_wave\"".to_owned(), [1.0, 3.0, 1.0, 3.0]),
        ("shape = \"half_wave\"".to_owned(), [1.0, 3.0, 1.0, 1.0]),
        // The ramp takes 99.9 % of the period.
        (
            "shape = \"sawtooth\"".to_owned(),
            [-1.0, 0.001, 1.002, 2.003],
        ),
        (format!("phase = {quarter}"), [3.0, 1.0, -1.0, 1.0]),
        (
            format!("shape = \"triangle\"\nphase = {quarter}"),
            [3.0, 1.0, -1.0, 1.0],
        ),
    ] {
        for (k, want) in want.into_iter().enumerate() {
            let got = at(&keys, 0.01 + 0.0025 * k as f64);
            assert!(
                (got - want).abs() < 1e-3,
                "{keys} quarter {k}: {got}, not {want}"
            );
        }
    }
}

#[test]
fn esd_pulses_have_peak_tail_and_count() {
    let keys = "type = \"esd\"\npeak = \"2 kV\"\nrise_time = \"1 ns\"\ndecay_time = \"60 ns\"\n\
                delay = \"1 us\"\ninterval = \"2 us\"\ncount = 2";
    let t = Table::parse(&csv(keys, ".tran 1n 8u"));
    let (time, v) = (t.col("time"), t.col("v(a)"));
    let peak = |from: f64, to: f64| {
        let inside = time.iter().zip(v).filter(|(t, _)| (from..to).contains(*t));
        inside.map(|(_, v)| *v).fold(0.0, f64::max)
    };
    assert_eq!(peak(0.0, 1e-6), 0.0);
    for from in [1e-6, 3e-6] {
        let p = peak(from, from + 1e-6);
        assert!((p - 2000.0).abs() < 10.0, "{p}");
    }
    assert!(peak(5e-6, 8e-6) < 1e-9, "a third pulse");
    let fall = t.at("v(a)", 1.1e-6) / t.at("v(a)", 1.16e-6);
    assert!((fall - std::f64::consts::E).abs() < 0.01, "{fall}");
}

/// A current source drives from p through the source to n.
#[test]
fn current_output_and_parameter() {
    let lib = Lib::new("current", &BURST.replace("{level}", "{level / 1000}"));
    let r = lib.run("level=2", ".tran 1m 1");
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let low = volts(&r.out).into_iter().fold(0.0, f64::min);
    assert!((low + 2.0).abs() < 1e-6, "{low}");
}

#[test]
fn operating_point_takes_the_value_at_time_0() {
    let ripple = "type = \"ripple\"\namplitude = 1\nfrequency = 50\noffset = 3";
    let out = csv(ripple, ".op");
    assert!(out.lines().any(|l| l.starts_with("v(a),3,")), "{out}");
}

/// The shipped burst source at 1 kOhm.
fn shipped(settings: &str, analysis: &str) -> Run {
    let library = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
    let mut s = Scratch::new();
    let part = format!("X1 a 0 generic_noise_burst amplitude=1 {settings}\nR1 a 0 1k");
    let path = s.write("t.cir", &format!("test\n{part}\n{analysis}\n.end\n"));
    cli(&["run", "--library", library, &path])
}

/// Part of the time above half of the height, and bursts per second.
fn duty_and_rate(csv: &str) -> (f64, f64) {
    let t = Table::parse(csv);
    let (time, v) = (t.col("time"), t.col("v(a)"));
    // Time of the crossing between two rows.
    let crossing = |k: usize| {
        let part = (0.5 - v[k - 1]) / (v[k] - v[k - 1]);
        time[k - 1] + part * (time[k] - time[k - 1])
    };
    let edges: Vec<f64> = (1..v.len())
        .filter(|&k| (v[k - 1] < 0.5) != (v[k] < 0.5))
        .map(crossing)
        .collect();
    let stop = time[time.len() - 1];
    // The last burst may go on at the end.
    let end = |e: &[f64]| e.get(1).copied().unwrap_or(stop);
    let high: f64 = edges.chunks(2).map(|e| end(e) - e[0]).sum();
    (high / stop, (edges.len() / 2) as f64 / stop)
}

/// LoHuWiKa#274 C1, C2: about 2000 bursts, random error of the means about 2 %.
#[test]
fn the_shipped_burst_source_keeps_rate_and_duty() {
    for (settings, duty) in [
        ("rate=100k duration=0.2u rise_time=1n", 0.02),
        ("rate=100k duration=1.5u", 0.15),
    ] {
        let r = shipped(settings, ".tran 1u 20m");
        assert_eq!((r.code, r.err.as_str()), (0, ""));
        let (got, rate) = duty_and_rate(&r.out);
        assert!((got / duty - 1.0).abs() < 0.1, "{settings}: duty {got}");
        assert!((rate / 1e5 - 1.0).abs() < 0.1, "{settings}: rate {rate}");
    }
}

/// LoHuWiKa#274 C1: no series with edges of 1 us has these means.
#[test]
fn the_shipped_burst_source_refuses_a_long_edge() {
    for (settings, limit) in [
        ("rate=100k duration=0.2u", "duration"),
        ("rate=100k duration=9.5u", "1 / rate - duration"),
    ] {
        let r = shipped(settings, ".tran 1u 1m");
        let want = format!("error[E0211]: x1.noise: rise_time must be shorter than {limit}\n");
        assert_eq!((r.code, r.out.as_str()), (1, ""));
        assert!(r.err.ends_with(&want), "{}\nwanted: {want}", r.err);
    }
}

/// LoHuWiKa#274: the default edge also fits into a short gap.
#[test]
fn the_default_edge_fits_into_a_short_gap() {
    let keys = "type = \"burst\"\namplitude = 1\nrate = 999.5\nduration = \"1 ms\"\nseed = 7";
    let (duty, _) = duty_and_rate(&csv(keys, ".tran 1m 1"));
    assert!((duty - 0.9995).abs() < 1e-4, "{duty}");
}

#[test]
fn values_the_engine_rejects() {
    for (keys, want) in [
        (
            BURST.replace("5 ms", "50 ms"),
            "error[E0211]: x1.noise: duration must be shorter than 1 / rate",
        ),
        (
            WHITE.replace("10 kHz", "1 GHz"),
            "error[E0211]: x1.noise: more than 1000000 noise points up to the stop time; \
             use a lower frequency or a shorter run",
        ),
        (
            PINK.replace("\"10 Hz\"", "\"20 kHz\""),
            "error[E0211]: x1.noise: f_min must be below f_max",
        ),
        (
            "type = \"esd\"\npeak = 1\nrise_time = 1e-9\ndecay_time = 6e-8\ncount = 2".to_owned(),
            "error[E0211]: x1: count above 1 needs interval",
        ),
        (
            "type = \"esd\"\npeak = 1\nrise_time = 1e-7\ndecay_time = 6e-8".to_owned(),
            "error[E0211]: x1.noise: invalid pulses parameters",
        ),
    ] {
        error(&keys, ".tran 1m 10m", want);
    }
}
