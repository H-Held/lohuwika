// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#198: runs that share import and plan give the bytes of runs on their own.

use std::path::PathBuf;

struct Scratch(PathBuf);

impl Scratch {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("lhw198-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("folder");
        Self(dir)
    }
    fn file(&self, name: &str, text: &str) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, text).expect("file");
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn cli(args: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = args.iter().map(|a| (*a).to_owned()).collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = lohuwika_cli::run(&args, &mut out, &mut err);
    let text = |b: Vec<u8>| String::from_utf8(b).expect("UTF-8");
    (code, text(out), text(err))
}

/// Nonlinear, with a resistor current in a measurement.
fn netlist(r: &str, more: &str) -> String {
    format!(
        "t\n.param r={r}\nV1 in 0 PULSE(0 3 0 1n 1n 5u 10u)\nR1 in a {{r}}\nD1 a out dm\n\
         .model dm d(is=1e-14 cjo=2p)\nL1 out x 10u\nR2 x 0 {{r/2}}\nC1 x 0 {{1p*r}}\n\
         E1 y 0 VALUE={{v(x)*v(x)}}\nR3 y 0 1k\n.tran 1u 20u\n\
         .meas tran ip max i(R2)\n.meas tran vm max v(y)\n{more}"
    )
}

/// The rows of run `k` in the CSV of a sweep, without its two first columns.
fn rows(csv: &str, k: usize) -> Vec<&str> {
    let mine = |l: &&str| l.split(',').next() == Some(&k.to_string());
    csv.lines()
        .filter(mine)
        .filter_map(|l| l.splitn(3, ',').nth(2))
        .collect()
}

/// First different line.
fn compare(a: &[&str], b: &[&str]) -> Result<(), String> {
    match a.iter().zip(b).position(|(a, b)| a != b) {
        Some(k) => Err(format!("line {k}: {} and {}", a[k], b[k])),
        None if a.len() == b.len() => Ok(()),
        None => Err(format!("{} and {} lines", a.len(), b.len())),
    }
}

/// Large ratios also change the pivot order; 1 makes a coefficient 1.
const VALUES: [&str; 8] = ["1000", "1100", "2", "1", "5000000", "0.001", "1000", "330"];

#[test]
fn c1_c6_every_step_has_the_bytes_of_a_run_of_its_own() {
    let s = Scratch::new("step");
    let list = VALUES.join(" ");
    let sweep = s.file(
        "s.cir",
        &netlist("1", &format!(".step param r list {list}\n")),
    );
    for jobs in ["1", "4"] {
        let (code, csv, err) = cli(&["run", "--jobs", jobs, &sweep]);
        assert_eq!(code, 0, "{err}");
        for (k, v) in VALUES.iter().enumerate() {
            let single = s.file("o.cir", &netlist(v, ""));
            let (code, own, messages) = cli(&["run", &single]);
            assert_eq!(code, 0, "{messages}");
            let own: Vec<&str> = own.lines().skip(1).collect();
            let mut shared = rows(&csv, k + 1);
            assert!(own.len() > 20);
            assert_eq!(compare(&shared, &own), Ok(()), "r = {v}, --jobs {jobs}");
            // The measurements too: the current of R2 needs its new resistance.
            for line in messages
                .lines()
                .filter(|l| l.starts_with("ip") || l.starts_with("vm"))
            {
                let value = line.split_whitespace().nth(1).expect("value");
                assert!(err.contains(value), "{line} in\n{err}");
            }
            // C6: one changed value is found.
            shared[7] = "0,0";
            assert!(compare(&shared, &own)
                .expect_err("found")
                .starts_with("line 7: 0,0 and"));
        }
    }
}

/// Edge case of the ticket: a value that no element can have fails alone, the other runs keep
/// their bytes.
#[test]
fn a_value_of_zero_fails_only_its_own_step() {
    let s = Scratch::new("zero");
    let sweep = s.file("s.cir", &netlist("1", ".step param r list 1000 0 330\n"));
    let (code, csv, err) = cli(&["run", "--jobs", "1", &sweep]);
    assert_eq!(code, 1);
    assert!(
        err.contains("r1: resistor must be positive finite"),
        "{err}"
    );
    assert!(
        err.ends_with("lohuwika: error: .step: step 2 failed\n"),
        "{err}"
    );
    for (k, v) in [(1, "1000"), (3, "330")] {
        let (_, own, _) = cli(&["run", &s.file("o.cir", &netlist(v, ""))]);
        let own: Vec<&str> = own.lines().skip(1).collect();
        assert_eq!(compare(&rows(&csv, k), &own), Ok(()));
    }
}

#[test]
fn monte_carlo_gives_the_same_bytes_for_every_number_of_jobs() {
    let s = Scratch::new("mc");
    let path = s.file("m.cir", &netlist("1000", ""));
    let mc = |jobs: &str| cli(&["run", "--mc", "12", "--seed", "5", "--jobs", jobs, &path]);
    let one = mc("1");
    assert_eq!(one.0, 0, "{}", one.2);
    assert_eq!(one.1, mc("5").1);
    // Every run has other values.
    assert_ne!(rows(&one.1, 1), rows(&one.1, 2));
}
