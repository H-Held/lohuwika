// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Supply current per power state (LoHuWiKa#106): `run --power <file>`, `power` messages of a
//! scripted endpoint, `i_step` and `i_peak`, run report. Check numbers `cNN` follow the eval
//! of the ticket. Test parts in `tests/data/power/lib`: CPU active 10 mA + 0.5 mA/MHz
//! (80 MHz: 50 mA), light sleep 1 mA, radio TX 100 mA with bursts of 250 mA.
#![allow(clippy::unwrap_used)]

use crate::fake;
use crate::support;

use fake::{Fake, Script};
use serde_json::{json, Value};
use support::{cli, meas_row, meas_value, Run, Scratch, Table};

const LIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/power/lib");
const HEADER: &str = "time_s,part,domain,state,clock_hz\n";

/// 3.3 V supply, `cards`, 20 ms.
fn netlist(cards: &str) -> String {
    format!("* power\nV1 vdd 0 3.3\n{cards}\n.tran 100u 20m\n.end\n")
}

const MCU: &str = "XU1 vdd 0 generic_test_mcu";

/// Run with the stimulus `rows` (none: no `--power`), `extra` arguments.
fn run_in(s: &mut Scratch, cir: &str, rows: Option<&str>, extra: &[&str]) -> Run {
    let cir = s.write("p.cir", cir);
    let mut args = vec!["run", "--library", LIB, cir.as_str()];
    let file = rows.map(|r| s.write("p.csv", &format!("{HEADER}{r}")));
    if let Some(f) = &file {
        args.extend(["--power", f.as_str()]);
    }
    args.extend_from_slice(extra);
    cli(&args)
}

fn run(cards: &str, rows: Option<&str>) -> Run {
    run_in(&mut Scratch::new(), &netlist(cards), rows, &[])
}

fn near(got: f64, want: f64, rel: f64) {
    assert!((got - want).abs() <= want.abs() * rel, "{got} {want}");
}

fn quiet(r: &Run) -> Table {
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    Table::parse(&r.out)
}

// C3, C14: light sleep at 10 ms; known states give no notice.
#[test]
fn c03_c14_state_change() {
    let t = quiet(&run(MCU, Some("0.01,XU1,cpu,light_sleep,\n")));
    near(t.at("i(xu1)", 9.99e-3), 50e-3, 1e-3);
    near(t.at("i(xu1)", 10.01e-3), 1e-3, 1e-3);
    near(t.at("i(xu1)", 19e-3), 1e-3, 1e-3);
}

// C4: 80 to 240 MHz; a later state keeps the last clock given.
#[test]
fn c04_clock_scales_the_current() {
    let rows = "0.005,xu1,cpu,active,240e6\n0.01,xu1,cpu,light_sleep,\n0.015,xu1,cpu,active,\n";
    let t = quiet(&run(MCU, Some(rows)));
    near(t.at("i(xu1)", 4e-3), 50e-3, 1e-3);
    near(t.at("i(xu1)", 6e-3), 130e-3, 1e-3);
    near(t.at("i(xu1)", 16e-3), 130e-3, 1e-3);
}

// C5: unknown pairs, one notice each, current unchanged.
#[test]
fn c05_unknown_state() {
    let rows = "0.005,xu1,cpu,turbo,\n0.006,xu1,cpu,turbo,\n0.007,xu1,flash,on,\n";
    let r = run(MCU, Some(rows));
    assert_eq!(
        r.err,
        "lohuwika: notice: xu1: power state 'cpu/turbo' not in part data; current unchanged\n\
         lohuwika: notice: xu1: power state 'flash/on' not in part data; current unchanged\n"
    );
    assert_eq!(r.code, 0);
    let t = Table::parse(&r.out);
    assert!(t.col("i(xu1)")[1..]
        .iter()
        .all(|i| (i - 50e-3).abs() < 1e-5));
}

// C6, C15: peaks of 50 ns in a part without states are met with steps of 100 us; without
// `peaks` the peak is the DC value.
#[test]
fn c06_c15_peaks_of_any_part() {
    let meas = ".meas tran a i_peak i(V1)\n.meas tran q integ i(V1) from=1m to=2m";
    let r = run(&format!("XU2 vdd 0 generic_test_driver\n{meas}"), None);
    assert_eq!(r.code, 0, "{}", r.err);
    near(meas_value(&r.err, "a"), 2.0 + 3.3e-3, 1e-3);
    // 100 peaks of 2 A * 47.5 ns and 3.3 mA.
    near(meas_value(&r.err, "q"), -(100.0 * 95e-9 + 3.3e-6), 1e-3);
    let r = run(&format!("XU3 vdd 0 generic_test_plain\n{meas}"), None);
    near(meas_value(&r.err, "a"), 3.3e-3, 1e-3);
}

// Bursts of the radio: 4 triangles in 100 us, 1000 per second, on top of both states.
#[test]
fn burst_of_a_state() {
    let meas = ".meas tran pk i_peak i(XU1)\n.meas tran before i_peak i(XU1) to=4.9m\n\
                .meas tran q integ i(XU1) from=6m to=7m";
    let cards = format!("{MCU}\n{meas}");
    // A change of the CPU inside a burst does not move the bursts.
    let rows = "0.005,xu1,radio,tx,\n0.00501,xu1,cpu,light_sleep,\n";
    let r = run(&cards, Some(rows));
    assert_eq!(r.code, 0, "{}", r.err);
    near(meas_value(&r.err, "before"), 50e-3, 1e-3);
    near(meas_value(&r.err, "pk"), 351e-3, 5e-3);
    near(meas_value(&r.err, "q"), 101e-6 + 0.125 * 100e-6, 2e-3);
}

// C7: `i_step` as a limit: a drop of 80 % passes when it happens and fails when not.
#[test]
fn c07_i_step_check() {
    let cards =
        format!("{MCU}\n.meas tran drop i_step i(XU1) at=10m window=1m\n.check drop max=-40m");
    let r = run(&cards, Some("0.01,xu1,cpu,light_sleep,\n"));
    assert_eq!(r.code, 0, "{}", r.err);
    near(meas_value(&r.err, "drop"), -49e-3, 1e-3);
    let r = run(&cards, None);
    assert_eq!(r.code, 3, "{}", r.err);
    assert_eq!(meas_row(&r.err, "drop")[5], "FAIL");
    assert!(meas_value(&r.err, "drop").abs() < 1e-9);
}

#[test]
fn i_step_and_i_peak_errors() {
    for (line, why) in [
        ("i_step i(V1) at=10m", "i_step needs at=<t> and window=<t>"),
        (
            "i_step v(vdd) at=10m window=1m",
            "i_step needs a current i(<element>)",
        ),
        ("i_step i(V1) at=0.5m window=1m", "empty window"),
        ("i_step i(V1) at=19.5m window=1m", "empty window"),
        ("i_step i(V1) at=10m window=0", "empty window"),
        ("i_peak v(vdd)", "i_peak needs a current i(<element>)"),
    ] {
        let r = run(&format!("{MCU}\n.meas tran m {line}"), None);
        assert_eq!(r.code, 1, "{line}");
        let want = format!("E1002: .meas m: {why} (line 4)\n");
        assert!(r.err.ends_with(&want), "{line}: {}", r.err);
    }
}

// C13 and other faults of the file.
#[test]
fn c13_stimulus_file_errors() {
    for (rows, want) in [
        (
            "0.01,xu1,cpu,active,\n0.005,xu1,cpu,light_sleep,\n",
            "E1400: power stimulus times must rise (line 3)",
        ),
        (
            "0.01,xu1,cpu\n",
            "E1401: power stimulus: expected 5 cells, found 3 (line 2)",
        ),
        (
            "x,xu1,cpu,active,\n",
            "E1401: power stimulus: time_s 'x' is no number from 0 on (line 2)",
        ),
        (
            "0,xu1,cpu,active,-1\n",
            "E1401: power stimulus: clock_hz '-1' is no number from 0 on (line 2)",
        ),
        (
            "0,xu1,,active,\n",
            "E1401: power stimulus: part, domain and state must not be empty (line 2)",
        ),
        (
            "0,xu9,cpu,active,\n",
            "E1401: power stimulus: no library part 'xu9' in the netlist (line 2)",
        ),
    ] {
        let r = run(MCU, Some(rows));
        assert_eq!(r.err, format!("lohuwika: error {want}\n"));
        assert_eq!((r.code, r.out.as_str()), (1, ""));
    }
    let mut s = Scratch::new();
    let r = run_in(
        &mut s,
        &netlist(MCU),
        None,
        &["--power", "/no/such/file.csv"],
    );
    assert!(r
        .err
        .starts_with("lohuwika: error E1401: power stimulus: cannot read /no/such"));
    let op = "* op\nV1 vdd 0 3.3\nXU1 vdd 0 generic_test_mcu\n.op\n.end\n";
    let r = run_in(&mut s, op, Some(""), &[]);
    assert!(
        r.err.ends_with(": --power needs a .tran analysis\n"),
        "{}",
        r.err
    );
    assert_eq!(cli(&["run", "--power"]).code, 2);
}

// A part without `[power]`: notice. Two domains at the same time are fine.
#[test]
fn part_without_states() {
    let r = run(
        "XU3 vdd 0 generic_test_plain",
        Some("0.01,xu3,cpu,active,\n"),
    );
    let want = "lohuwika: notice: xu3: no power_states in part data; power message ignored\n";
    assert_eq!((r.code, r.err.as_str()), (0, want));
    quiet(&run(
        MCU,
        Some("0.01,xu1,cpu,light_sleep,\n0.01,xu1,radio,tx,\n"),
    ));
}

fn report(s: &mut Scratch, cir: &str, rows: Option<&str>) -> Value {
    let path = s.path("r.json").to_string_lossy().into_owned();
    let r = run_in(s, cir, rows, &["--report", "json", &path]);
    assert_eq!(r.code, 0, "{}", r.err);
    let v = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    std::fs::remove_file(path).unwrap();
    let (schema, _) = support::repo_doc("docs/api/report.schema.json");
    let schema = serde_json::from_str(&schema).unwrap();
    assert_eq!(support::validate_schema(&schema, &v), Vec::<String>::new());
    v
}

// C11, C16: time and energy per state; no section without such a part.
#[test]
fn c11_c16_report() {
    let mut s = Scratch::new();
    let rows = "0.005,xu1,cpu,light_sleep,\n0.015,xu1,cpu,active,\n0.015,xu1,radio,tx,\n";
    let v = report(&mut s, &netlist(MCU), Some(rows));
    let list = v["power_states"].as_array().unwrap();
    let find = |domain: &str, state: &str| {
        let hit = |u: &&Value| u["domain"] == domain && u["state"] == state;
        let u = list.iter().find(hit).unwrap();
        assert_eq!(u["part"], "xu1");
        (
            u["time_s"].as_f64().unwrap(),
            u["energy_j"].as_f64().unwrap(),
        )
    };
    for (domain, state, seconds, joules) in [
        ("cpu", "active", 10e-3, 3.3 * 50e-3 * 10e-3),
        ("cpu", "light_sleep", 10e-3, 3.3 * 1e-3 * 10e-3),
        (
            "radio",
            "tx",
            5e-3,
            3.3 * (0.1 * 5e-3 + 5.0 * 0.125 * 100e-6),
        ),
        ("radio", "off", 15e-3, 0.0),
    ] {
        let (t, e) = find(domain, state);
        near(t, seconds, 1e-9);
        near(e, joules, 2e-3);
    }
    let v = report(&mut s, &netlist("R1 vdd 0 1k"), None);
    assert!(v.get("power_states").is_none());
    let v = report(&mut s, &netlist("XU3 vdd 0 generic_test_plain"), None);
    assert!(v.get("power_states").is_none());
}

fn message(t: u64, domain: &str, state: &str, clock: Option<u64>) -> Value {
    let mut m = json!({"type": "power", "t": t, "domain": domain, "state": state});
    if let Some(hz) = clock {
        m["clock_hz"] = hz.into();
    }
    m
}

/// Co-simulation with `outputs` of an endpoint tied to `part`; also the capabilities that
/// the engine offered.
fn cosim(
    cards: &str,
    part: &str,
    power: bool,
    outputs: Vec<Value>,
    rows: Option<&str>,
) -> (Run, Value, String) {
    let mut capabilities = vec!["pwm", "pulses", "uart", "sample"];
    if power {
        capabilities.push("power");
    }
    let fake = Fake::start(Script {
        capabilities,
        outputs,
        ..Script::default()
    });
    let mut s = Scratch::new();
    let toml = format!(
        "[[endpoint]]\nname = \"u1\"\naddress = \"{}\"\nencoding = \"json\"\n{part}\
         [[endpoint.pin]]\npin = \"LED\"\nnet = \"led\"\nmode = \"out\"\nv_high = 3.3\n\
         v_low = 0.0\nr_out = 25.0\n",
        fake.address()
    );
    let cfg = s.write("c.toml", &toml);
    let events = s.path("e.jsonl").to_string_lossy().into_owned();
    let cir = netlist(&format!("{cards}\nR1 led 0 1k"));
    let r = run_in(&mut s, &cir, rows, &["--cosim", &cfg, "--events", &events]);
    let log = std::fs::read_to_string(&events).unwrap_or_default();
    let _ = std::fs::remove_file(events);
    let hello = fake.finish().received.swap_remove(0);
    (r, hello["capabilities"].clone(), log)
}

// R2: the current follows the messages of the firmware.
#[test]
fn messages_of_the_firmware() {
    let outputs = vec![
        message(0, "cpu", "active", Some(240_000_000)),
        message(5_000_000_000, "cpu", "light_sleep", None),
        message(15_000_000_000, "cpu", "active", Some(80_000_000)),
        message(15_000_000_000, "cpu", "turbo", None),
        message(16_000_000_000, "cpu", "turbo", None),
    ];
    let (r, offered, log) = cosim(MCU, "part = \"XU1\"\n", true, outputs, None);
    let notice =
        "lohuwika: notice: xu1: power state 'cpu/turbo' not in part data; current unchanged\n";
    assert_eq!((r.code, r.err.as_str()), (0, notice));
    let all = json!(["pwm", "pulses", "uart", "sample", "checkpoint", "power"]);
    assert_eq!(offered, all);
    let t = Table::parse(&r.out);
    for (at, want) in [
        (1e-3, 130e-3),
        (6e-3, 1e-3),
        (14.9e-3, 1e-3),
        (17e-3, 50e-3),
    ] {
        near(t.at("i(xu1)", at), want, 1e-3);
    }
    assert!(log.contains("\"kind\":\"power\""), "{log}");
}

// The stimulus file rules its domains, the firmware the others.
#[test]
fn file_and_firmware_together() {
    let outputs = vec![
        message(5_000_000_000, "cpu", "light_sleep", None),
        message(6_000_000_000, "radio", "off", None),
    ];
    let rows = Some("0.01,xu1,radio,tx,\n");
    let (r, _, _) = cosim(MCU, "part = \"xu1\"\n", true, outputs, rows);
    let notice = "lohuwika: notice: xu1: power domain 'radio' follows the stimulus file; power \
                  messages ignored\n";
    assert_eq!((r.code, r.err.as_str()), (0, notice));
    let t = Table::parse(&r.out);
    near(t.at("i(xu1)", 9e-3), 1e-3, 1e-3);
    near(t.at("i(xu1)", 19.5e-3), 101e-3, 1e-3);
}

// C9: endpoint without `power`: notice once, default state.
#[test]
fn c09_endpoint_without_power() {
    let (r, _, _) = cosim(MCU, "part = \"xu1\"\n", false, Vec::new(), None);
    let notice = "lohuwika: notice: cosim: u1: endpoint sends no power messages; xu1 stays in its \
                  default power states\n";
    assert_eq!((r.code, r.err.as_str()), (0, notice));
    near(Table::parse(&r.out).at("i(xu1)", 10e-3), 50e-3, 1e-3);
}

// C12: messages for a part without data; unknown part; without `part` no `power` is offered.
#[test]
fn c12_part_without_data() {
    let outputs = vec![
        message(1_000_000, "cpu", "active", None),
        message(2_000_000, "cpu", "idle", None),
    ];
    let plain = "XU3 vdd 0 generic_test_plain";
    let (r, _, _) = cosim(plain, "part = \"xu3\"\n", true, outputs, None);
    let notice = "lohuwika: notice: xu3: no power_states in part data; power message ignored\n";
    assert_eq!((r.code, r.err.as_str()), (0, notice));
    let (r, _, _) = cosim(MCU, "part = \"xu7\"\n", true, Vec::new(), None);
    let error = "lohuwika: error E1402: endpoint u1: no library part 'xu7' in the netlist\n";
    assert_eq!((r.code, r.err.as_str()), (1, error));
    let (r, offered, _) = cosim(MCU, "", true, Vec::new(), None);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    assert_eq!(offered.as_array().unwrap().len(), 5);
}
