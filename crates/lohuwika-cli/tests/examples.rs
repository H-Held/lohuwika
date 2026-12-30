// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#059: every example in `examples/` runs (eval C1 to C9). `examples_run` runs
//! each `examples/*/circuit.cir` with the `lohuwika` binary and lists every problem.

mod support;

use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use support::ROOT;

/// Run time limit of one example (R2, release build).
const LIMIT: Duration = Duration::from_secs(10);
/// The shipped part library.
const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");

/// Problems of the example folders below `dir`: one line per problem, starting with
/// the folder name. Empty when all is well.
fn check_examples(dir: &Path, limit: Duration) -> Vec<String> {
    let mut folders: Vec<PathBuf> = fs::read_dir(dir)
        .expect("examples directory")
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    folders.sort();
    let mut problems = Vec::new();
    for folder in folders {
        let name = folder
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        if !folder.join("README.md").is_file() {
            problems.push(format!("{name}: README.md missing"));
        }
        let netlist = folder.join("circuit.cir");
        if !netlist.is_file() {
            // Folders without a netlist (examples/ci) only need the README.
            continue;
        }
        let text = fs::read_to_string(&netlist).unwrap_or_default();
        if !text
            .lines()
            .any(|l| l.trim_start().to_ascii_lowercase().starts_with(".check"))
        {
            problems.push(format!("{name}: no .check in circuit.cir"));
        }
        let config = folder.join("cosim.toml");
        // LoHuWiKa#106: library parts, and the stimulus file of the folder.
        let power = folder.join("power.csv");
        let mut extra: Vec<&OsStr> = vec!["--library".as_ref(), LIBRARY.as_ref()];
        if power.is_file() {
            extra.extend(["--power".as_ref(), power.as_os_str()]);
        }
        let result = if config.is_file() {
            run_without_endpoint(&netlist, &config, &extra, limit)
        } else {
            run(&netlist, &extra, limit)
        };
        if let Err(e) = result {
            problems.push(format!("{name}: {e}"));
        }
    }
    problems
}

/// Example with firmware (`cosim.toml`, LoHuWiKa#058): the checks need a running
/// endpoint, `tests/esp32_demo.rs` runs them. Here the run must come as far as the
/// connection: netlist, pin map and nets are good (checked before it), then E1020,
/// exit 1. The copy of the config has a port with nothing listening.
// TC-058-1: such a folder cannot end with exit code 0 without an endpoint.
fn run_without_endpoint(
    netlist: &Path,
    config: &Path,
    extra: &[&OsStr],
    limit: Duration,
) -> Result<(), String> {
    let text = fs::read_to_string(config).map_err(|e| e.to_string())?;
    // Bound without listening for the whole run: a connection is refused, and no other
    // socket can take the port and listen on it (LoHuWiKa#341, TC-341-1 in
    // docs/TEST_CHANGES.md).
    let closed = support::closed_port();
    let port = closed.port;
    let lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("address = ") {
                format!("address = \"tcp:127.0.0.1:{port}\"")
            } else {
                l.to_owned()
            }
        })
        .collect();
    let dir = support::unique_temp_dir("lohuwika-examples-cosim");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let copy = dir.join("cosim.toml");
    fs::write(&copy, lines.join("\n")).map_err(|e| e.to_string())?;
    let mut args = extra.to_vec();
    args.extend(["--cosim".as_ref(), copy.as_os_str()]);
    let result = run(netlist, &args, limit);
    let _ = fs::remove_dir_all(&dir);
    match result {
        Err(e)
            if e.starts_with("exit code 1: lohuwika: error E1020: endpoint ")
                && e.contains(&format!(": cannot connect to tcp:127.0.0.1:{port}: ")) =>
        {
            Ok(())
        }
        Err(e) => Err(e),
        Ok(()) => Err("exit code 0 without its endpoint".to_owned()),
    }
}

/// Run `lohuwika run <netlist> <extra>` (CSV discarded): error text unless exit code 0
/// within `limit`.
fn run(netlist: &Path, extra: &[&OsStr], limit: Duration) -> Result<(), String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_lohuwika"))
        .arg("run")
        .arg(netlist)
        .args(extra)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot start lohuwika: {e}"))?;
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if status.success() {
                return Ok(());
            }
            let err = String::from_utf8_lossy(&out.stderr);
            let last = err.lines().last().unwrap_or("").to_owned();
            return Err(format!("exit code {}: {last}", status.code().unwrap_or(-1)));
        }
        if start.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("run took longer than {} s", limit.as_secs()));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn c1_the_four_examples_exist() {
    for name in ["rc-lowpass", "buck-12v-to-5v", "led-pwm", "opamp-inverting"] {
        let dir = Path::new(ROOT).join("examples").join(name);
        assert!(dir.join("circuit.cir").is_file(), "{name}");
        assert!(dir.join("README.md").is_file(), "{name}");
    }
}

/// Temporary examples directory with one folder `name` holding `files`.
struct TempExamples(PathBuf);

impl TempExamples {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = support::unique_temp_dir("lohuwika-examples");
        let folder = dir.join(name);
        fs::create_dir_all(&folder).expect("folder");
        for (file, text) in files {
            fs::write(folder.join(file), text).expect("file");
        }
        Self(dir)
    }

    fn check(&self, limit: Duration) -> Vec<String> {
        check_examples(&self.0, limit)
    }
}

impl Drop for TempExamples {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const GOOD: &str =
    "* ok\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 10u\n.meas tran v max v(a)\n.check v min=0.9\n.end\n";

#[test]
fn a_good_copy_passes() {
    let t = TempExamples::new("good", &[("circuit.cir", GOOD), ("README.md", "x\n")]);
    assert_eq!(t.check(LIMIT), Vec::<String>::new());
}

#[test]
fn c4_broken_netlist_fails_and_names_the_folder() {
    let bad =
        "* broken\nV1 a 0 1\nR1 a 0\n.tran 1u 10u\n.meas tran v max v(a)\n.check v min=0.9\n.end\n";
    let t = TempExamples::new("broken", &[("circuit.cir", bad), ("README.md", "x\n")]);
    let p = t.check(LIMIT);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].starts_with("broken: exit code 1: "), "{p:?}");
}

#[test]
fn c5_folder_without_readme_fails() {
    let t = TempExamples::new("bare", &[("circuit.cir", GOOD)]);
    assert_eq!(t.check(LIMIT), ["bare: README.md missing"]);
}

#[test]
fn c6_every_example_has_a_check() {
    for e in fs::read_dir(Path::new(ROOT).join("examples"))
        .expect("examples")
        .flatten()
    {
        let netlist = e.path().join("circuit.cir");
        if netlist.is_file() {
            let text = fs::read_to_string(&netlist).expect("netlist");
            let checks = text
                .lines()
                .filter(|l| l.to_ascii_lowercase().starts_with(".check"))
                .count();
            assert!(checks >= 1, "{}", netlist.display());
        }
    }
}

#[test]
fn c7_too_long_run_fails_with_folder_and_time() {
    // 100 s of transient at 1 us steps: far beyond any limit. The limit is 1 s here
    // instead of 10 s to keep the test fast; same code path.
    // TC-061-1: was one RC stage. The engine stops after 3e6 steps ("maximum step count
    // exceeded"); one stage got there in 1.7 s locally and in under 1 s on the Linux CI
    // runner. A 40-stage RC ladder needs 12 s locally for the same steps.
    let mut slow = String::from("* slow\nV1 n0 0 sin(0 1 1k)\n");
    for k in 0..40 {
        slow.push_str(&format!("R{k} n{k} n{} 1k\nC{k} n{} 0 1u\n", k + 1, k + 1));
    }
    slow.push_str(".tran 1u 100\n.meas tran v max v(n40)\n.check v max=2\n.end\n");
    let t = TempExamples::new("slow", &[("circuit.cir", &slow), ("README.md", "x\n")]);
    let started = Instant::now();
    assert_eq!(
        t.check(Duration::from_secs(1)),
        ["slow: run took longer than 1 s"]
    );
    assert!(started.elapsed() < Duration::from_secs(5), "child killed");
}

#[test]
fn c8_unknown_model_fails() {
    let unknown = "* unknown part\nV1 a 0 1\nD1 a 0 no_such_led\n.tran 1u 10u\n.meas tran v max v(a)\n.check v min=0.9\n.end\n";
    let t = TempExamples::new("unknown", &[("circuit.cir", unknown), ("README.md", "x\n")]);
    let p = t.check(LIMIT);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].starts_with("unknown: exit code 1: "), "{p:?}");
    assert!(p[0].ends_with("d1: model not defined"), "{p:?}");
}

#[test]
fn c9_missing_check_fails_and_names_the_folder() {
    let no_check = "* no check\nV1 a 0 1\nR1 a 0 1k\n.tran 1u 10u\n.meas tran v max v(a)\n.end\n";
    let t = TempExamples::new(
        "nocheck",
        &[("circuit.cir", no_check), ("README.md", "x\n")],
    );
    assert_eq!(t.check(LIMIT), ["nocheck: no .check in circuit.cir"]);
}

/// Pin map for the circuit [`GOOD`].
const PIN_MAP: &str = "[[endpoint]]\nname = \"u1\"\naddress = \"tcp:127.0.0.1:4000\"\n\
     [[endpoint.pin]]\npin = \"P\"\nnet = \"a\"\nmode = \"in\"\nthreshold_low = 1.0\nthreshold_high = 2.0\n";

mod speed_medium {
    use super::*;

    #[test]
    fn examples_run() {
        let problems = check_examples(&Path::new(ROOT).join("examples"), LIMIT);
        assert_eq!(problems, Vec::<String>::new());
    }

    // LoHuWiKa#058: an example with `cosim.toml` passes up to the connection; a wrong net, a
    // wrong key and a broken netlist in it are found.
    #[test]
    fn example_with_firmware_is_checked_up_to_the_connection() {
        let check = |cir: &str, toml: &str| {
            TempExamples::new(
                "fw",
                &[
                    ("circuit.cir", cir),
                    ("cosim.toml", toml),
                    ("README.md", "x\n"),
                ],
            )
            .check(LIMIT)
        };
        assert_eq!(check(GOOD, PIN_MAP), Vec::<String>::new());
        assert_eq!(
            check(GOOD, &PIN_MAP.replace("\"a\"", "\"nonet\"")),
            ["fw: exit code 1: lohuwika: error E1025: cosim pin P: unknown net 'nonet'"]
        );
        let p = check(GOOD, &PIN_MAP.replace("mode", "mood"));
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(
            p[0].ends_with("cosim.toml:7:1: unknown key 'mood' in [[endpoint.pin]]"),
            "{p:?}"
        );
        let p = check(&GOOD.replace("R1 a 0 1k", "R1 a 0"), PIN_MAP);
        assert_eq!(p.len(), 1, "{p:?}");
        assert!(p[0].starts_with("fw: exit code 1: "), "{p:?}");
        assert!(!p[0].contains("E1020"), "{p:?}");
    }
}
