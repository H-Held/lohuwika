// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#321: runs with library parts hand their rows on one by one, as runs without them;
//! only parts with power states keep all rows. The results do not change.

mod support;

#[cfg(target_os = "linux")]
use support::binary;
use support::{cli, Run, Scratch, CLI_FIXTURES, ROOT};

const REPEATED: &str = "notice: a check failed: the run is repeated to record all its rows\n";
const NO_POWER: &str =
    "notice: --record none: no time and energy per power state (they need the rows)\n";

/// Arguments with the library of the project and the test libraries.
fn arguments(net: &str, more: &[&str]) -> Vec<String> {
    let mut args = vec!["run".to_owned()];
    let data = format!("{CLI_FIXTURES}/..");
    for library in [
        format!("{ROOT}/library"),
        format!("{data}/power/lib"),
        format!("{data}/loads/machines"),
    ] {
        args.extend(["--library".to_owned(), library]);
    }
    args.push(net.to_owned());
    args.extend(more.iter().map(|&a| a.to_owned()));
    args
}

fn run(net: &str, more: &[&str]) -> Run {
    let args = arguments(net, more);
    cli(&args.iter().map(String::as_str).collect::<Vec<_>>())
}

fn head(csv: &str) -> Vec<&str> {
    csv.lines().next().expect("head").split(',').collect()
}

/// The columns `names` of `csv`, only rows with `keep(time)`; the text of every cell stays.
fn picked(csv: &str, names: &[&str], keep: impl Fn(f64) -> bool) -> String {
    let head = head(csv);
    let at = |n: &str| head.iter().position(|h| *h == n).expect("column");
    let (time, at): (usize, Vec<usize>) = (at("time"), names.iter().map(|n| at(n)).collect());
    let mut out = names.join(",") + "\n";
    for line in csv.lines().skip(1) {
        let cells: Vec<&str> = line.split(',').collect();
        if keep(cells[time].parse().expect("time")) {
            let row: Vec<&str> = at.iter().map(|&k| cells[k]).collect();
            out += &(row.join(",") + "\n");
        }
    }
    out
}

/// Motor with `x1.t_rise` at ground.
const MOTOR: &str = "V1 a 0 sin(12 1 1k)\nX1 a 0 generic_motor_dc\n.tran 20u 10m\n\
                     .meas tran m max i(v1)\n.meas tran g max v(x1.t_rise)\n";
/// LDO above its largest input voltage: E1470.
const LDO: &str = "V1 a 0 pwl(0 0 5m 18)\nX1 a b 0 generic_ldo_regulator\nR1 b 0 100\n\
                   .tran 10u 10m\n.meas tran m max v(b)\n.check m max=1\n";
/// Part with a state machine.
const RECEIVER: &str = "V1 din 0 pulse(0 5 1m 1u 1u 1m 2m)\nV2 vdd 0 5\n\
                        X1 din vdd 0 generic_test_receiver\n.tran 10u 10m\n.meas tran m max v(din)\n";
/// Part with power states.
const MCU: &str = "V1 vdd 0 3.3\nXU1 vdd 0 generic_test_mcu\n.tran 100u 10m\n\
                   .meas tran m max v(vdd)\n";

/// C1: a window gives the cells of the whole run, with the same messages and exit code.
#[test]
fn t321_c1_streamed_rows_are_those_of_the_whole_run() {
    let mut s = Scratch::new();
    let inside = |t: f64| (1e-3..=6e-3).contains(&t);
    for (name, body, code) in [
        ("motor.cir", MOTOR, 0),
        ("ldo.cir", LDO, 3),
        ("receiver.cir", RECEIVER, 0),
        ("mcu.cir", MCU, 0),
    ] {
        let net = s.write(name, &format!("t\n{body}.end\n"));
        // Only the LDO has a violated limit.
        let all = ["strict", "warn", "off"];
        for ratings in &all[..if code == 3 { 3 } else { 1 }] {
            let full = run(&net, &["--ratings", ratings]);
            let r = run(&net, &["--ratings", ratings, "--window", "1m,6m"]);
            assert_eq!((r.code, &r.err), (full.code, &full.err), "{name}");
            assert!(r.out.lines().count() > 20, "{name}");
            assert!(
                r.out == picked(&full.out, &head(&full.out), inside),
                "{name}"
            );
            if *ratings == "strict" {
                assert_eq!(full.code, code, "{name}: {}", full.err);
                assert_eq!(full.err.contains("error E1470: x1"), name == "ldo.cir");
            }
        }
    }
}

/// R1: a long run with a failed check is repeated, so its rows were not kept; the net at ground
/// stays 0 there.
#[test]
fn t321_long_runs_are_repeated_instead_of_kept() {
    let mut s = Scratch::new();
    let body = "V1 a 0 {q}\nX1 a 0 generic_motor_dc\n.param q=1\n.step param q 1 2 1\n\
                .tran 1u 20m 0 1u\n.meas tran m max v(a)\n.check m max=1.5\n";
    let net = s.write("long.cir", &format!("t\n{body}.end\n"));
    let save = ["--save", "v(a),v(x1.t_rise)"];
    let all = run(&net, &save);
    let r = run(&net, &[&save[..], &["--record", "on-fail"]].concat());
    // 2 saved columns are few bytes: no repetition.
    assert_eq!((r.code, r.err.contains(REPEATED)), (3, false), "{}", r.err);
    let r = run(&net, &["--record", "on-fail"]);
    assert_eq!(
        (r.code, r.err.matches(REPEATED).count()),
        (3, 1),
        "{}",
        r.err
    );
    let names = ["step", "q", "time", "v(a)", "v(x1.t_rise)"];
    let mut want = String::new();
    for line in all.out.lines().filter(|l| !l.starts_with("1,")) {
        assert!(line.ends_with(",0") || line.starts_with("step"), "{line}");
        want += &format!("{line}\n");
    }
    assert!(picked(&r.out, &names, |_| true) == want);
}

/// Peak memory of a run in bytes.
#[cfg(target_os = "linux")]
fn peak(net: &str, more: &[&str]) -> u64 {
    let args = arguments(net, &[&["--timing"], more].concat());
    let (code, _, err) = binary(".", &args.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(code, 0, "{err}");
    let line = err.lines().find(|l| l.starts_with('{')).expect("timing");
    let v: serde_json::Value = serde_json::from_str(line).expect("json");
    v["peak_rss_bytes"].as_u64().expect("bytes")
}

/// C1: the rows of a run with a library part need as little memory as without one.
#[test]
#[cfg(target_os = "linux")]
fn t321_c1_a_library_part_needs_no_memory_for_rows() {
    let mut s = Scratch::new();
    let mut net = |name: &str, part: &str| {
        let text = format!(
            "t\nV1 a 0 sin(0 5 1k)\n{part}\nC1 b 0 100n\n.tran 1u 400m 0 1u\n\
             .meas tran m max v(b)\n.end\n"
        );
        s.write(name, &text)
    };
    let part = net("part.cir", "X1 a b generic_resistor r=1k");
    let plain = net("plain.cir", "R1 a b 1k");
    let part = peak(&part, &["--window", "1m,2m"]);
    let plain = peak(&plain, &["--window", "1m,2m"]);
    // 400 000 rows of samples are more than 50 MB.
    assert!(part < plain + (16 << 20), "{part} {plain}");
}

/// C2, negative: a part with power states keeps all rows and says what `--record none` leaves out.
#[test]
fn t321_c2_power_states_behave_as_before() {
    let mut s = Scratch::new();
    let long = MCU.replace("100u 10m", "1u 60m 0 1u");
    let text = format!("t\n{long}.param q=1\n.step param q 1 2 1\n.check m max=1\n.end\n");
    let net = s.write("long.cir", &text);
    let (all, r) = (run(&net, &[]), run(&net, &["--record", "on-fail"]));
    assert_eq!((r.code, r.err.contains(REPEATED)), (3, false), "{}", r.err);
    assert!(all.out.len() > 4 << 20 && r.out == all.out);
    let net = s.write("mcu.cir", &format!("t\n{MCU}.end\n"));
    assert!(run(&net, &["--record", "none"]).err.starts_with(NO_POWER));
    // Without power states nothing is left out.
    let net = s.write("motor.cir", &format!("t\n{MOTOR}.end\n"));
    let r = run(&net, &["--record", "none"]);
    assert_eq!((r.code, &r.err), (0, &run(&net, &[]).err));
}

/// C3: `--record checks` has a column for a measured net at ground.
#[test]
fn t321_c3_checks_have_a_net_at_ground() {
    let mut s = Scratch::new();
    let base = "V1 a 0 12\nX1 a 0 generic_motor_dc\n.tran 1m 10m\n";
    for (name, meas, names) in [
        ("one.cir", "max v(x1.t_rise)", &["time", "v(x1.t_rise)"][..]),
        (
            "two.cir",
            "max v(a,X1.T_RISE)",
            &["time", "v(a)", "v(x1.t_rise)"],
        ),
        (
            "sum.cir",
            "avg {v(a)+v(x1.t_rise)}",
            &["time", "v(a)", "v(x1.t_rise)"],
        ),
        // Negative: not measured, so no column; ground itself never has one.
        ("a.cir", "max v(a)", &["time", "v(a)"]),
        ("ground.cir", "max v(a,0)", &["time", "v(a)"]),
    ] {
        let net = s.write(name, &format!("t\n{base}.meas tran m {meas}\n.end\n"));
        let (full, r) = (run(&net, &[]), run(&net, &["--record", "checks"]));
        assert_eq!((r.code, &r.err), (0, &full.err), "{name}");
        assert_eq!(r.out, picked(&full.out, names, |_| true), "{name}");
        if names.contains(&"v(x1.t_rise)") {
            assert!(
                r.out.lines().skip(1).all(|l| l.ends_with(",0")),
                "{}",
                r.out
            );
        }
    }
}
