// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#058: `examples/esp32-demo` (ESP32-S3 firmware and circuit). Check numbers
//! `cNN` follow `tickets/058-example-esp32-demo/eval.md`.
//!
//! Always run: the circuit against a scripted fake endpoint that plays the edges and the
//! UART text of the firmware, the E1020 run without endpoint, README and `expected.json`.
//! Module `speed_slow` (ignored, Linux): the real firmware in lohuwika-emu.
#![allow(clippy::unwrap_used)]

#[path = "../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
mod support;

use fake::{Fake, Record, Script};
use serde_json::{json, Value};
use support::{cli, closed_port, Run, Scratch, ROOT};

/// Address in `cosim.toml`.
const ADDRESS: &str = "tcp:127.0.0.1:4000";
/// Lines of the RC at GPIO4 in `circuit.cir`.
const RC: &str = "R3 btn_in btn 10k\nC3 btn 0 1u\n";
/// LED series resistor in `circuit.cir`.
const R_LED: &str = "R1 gpio2 led 330\n";
/// UART lines of one run: tick every 10 ms, the button between tick 1 and tick 2.
const UART_LINES: [&str; 4] = ["tick 0", "tick 1", "btn", "tick 2"];

fn example(name: &str) -> String {
    std::fs::read_to_string(format!("{ROOT}/examples/esp32-demo/{name}")).unwrap()
}

fn expected() -> Value {
    serde_json::from_str(&example("expected.json")).unwrap()
}

/// `text` with `from` (exactly one match) replaced.
fn edit(text: &str, from: &str, to: &str) -> String {
    assert_eq!(text.matches(from).count(), 1, "{from}");
    text.replace(from, to)
}

struct Demo {
    run: Run,
    report: Value,
    events: Vec<Value>,
}

/// Run `circuit` with the `cosim.toml` of the example, its address replaced (and its
/// target and encoding, for the fake).
fn run_demo(circuit: &str, address: &str, target: &str) -> Demo {
    let mut s = Scratch::new();
    let toml = edit(&example("cosim.toml"), ADDRESS, address);
    let toml = match target {
        "scripted" => edit(&toml, "\"esp32s3\"", "\"scripted\"\nencoding = \"json\""),
        _ => toml,
    };
    let net = s.write("circuit.cir", circuit);
    let cfg = s.write("cosim.toml", &toml);
    // Written first: `Scratch` removes the files it wrote.
    let events = s.write("events.jsonl", "");
    let report = s.write("report.json", "");
    let run = cli(&[
        "run", &net, "--cosim", &cfg, "--events", &events, "--report", "json", &report,
    ]);
    Demo {
        run,
        report: serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap(),
        events: std::fs::read_to_string(&events)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect(),
    }
}

/// Differences between a run report and `expected.json` (C5): the values within 1 %,
/// everything else of a measurement equal. `time` of `max` is the first sample with the
/// largest value, any of the equal LED pulses: not compared.
fn report_problems(report: &Value, expected: &Value) -> Vec<String> {
    let mut out = Vec::new();
    for key in ["report_version", "status", "errors"] {
        if report[key] != expected[key] {
            out.push(format!(
                "{key}: {}, expected {}",
                report[key], expected[key]
            ));
        }
    }
    let list = |v: &Value| v["measurements"].as_array().cloned().unwrap_or_default();
    let (got, want) = (list(report), list(expected));
    if got.len() != want.len() || want.is_empty() {
        out.push(format!(
            "{} measurements, expected {}",
            got.len(),
            want.len()
        ));
    }
    for (g, w) in got.iter().zip(&want) {
        let name = w["name"].as_str().unwrap_or("?");
        for key in ["name", "unit", "min", "max", "result"] {
            if g[key] != w[key] {
                out.push(format!("{name}: {key} {}, expected {}", g[key], w[key]));
            }
        }
        match (g["value"].as_f64(), w["value"].as_f64()) {
            (Some(a), Some(b)) if (a - b).abs() <= 0.01 * b.abs() => {}
            _ => out.push(format!(
                "{name}: value {}, expected {} +-1 %",
                g["value"], w["value"]
            )),
        }
    }
    out
}

/// Differences of the events from the firmware: GPIO2 toggles every 1 ms +-1 %, first
/// edge rising; GPIO43 sends [`UART_LINES`] (R2) from then on (before it: the log of the
/// boot ROM).
fn event_problems(events: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    let edges: Vec<(f64, u64)> = events
        .iter()
        .filter(|e| e["pin"] == "GPIO2" && e["kind"] == "edge")
        .map(|e| (e["t"].as_f64().unwrap(), e["value"].as_u64().unwrap()))
        .collect();
    if edges.len() < 20 {
        out.push(format!("GPIO2: {} edges, expected 20 or more", edges.len()));
    }
    if edges.first().is_some_and(|e| e.1 != 1) {
        out.push("GPIO2: first edge falling".to_owned());
    }
    for w in edges.windows(2) {
        let dt = w[1].0 - w[0].0;
        if w[0].1 == w[1].1 || (dt - 1e-3).abs() > 1e-5 {
            out.push(format!("GPIO2: {:?} then {:?}", w[0], w[1]));
        }
    }
    let start = edges.first().map_or(0.0, |e| e.0);
    let bytes: Vec<u8> = events
        .iter()
        .filter(|e| e["pin"] == "GPIO43" && e["kind"] == "uart")
        .filter(|e| e["t"].as_f64().unwrap() >= start)
        .flat_map(|e| e["value"].as_array().unwrap().clone())
        .map(|b| u8::try_from(b.as_u64().unwrap()).unwrap())
        .collect();
    let text = String::from_utf8_lossy(&bytes).into_owned();
    for line in UART_LINES {
        if !text.lines().any(|l| l == line) {
            out.push(format!("GPIO43: no line '{line}'"));
        }
    }
    let want: String = UART_LINES.iter().map(|l| format!("{l}\r\n")).collect();
    if out.is_empty() && text != want {
        out.push(format!("GPIO43: text {text:?}, expected {want:?}"));
    }
    out
}

/// The whole example check: exit 0, report and events.
fn problems(d: &Demo) -> Vec<String> {
    let mut out = Vec::new();
    if d.run.code != 0 {
        out.push(format!("exit code {}, expected 0", d.run.code));
    }
    out.extend(report_problems(&d.report, &expected()));
    out.extend(event_problems(&d.events));
    out
}

/// Firmware script for the fake: boot text at 10 ms, GPIO2 toggles every 1 ms from
/// 53 ms, tick lines as the firmware sends them, `btn` at 71.9 ms when `btn`.
/// Test-Change TC-332-1: 10 ms later, as the real firmware since emu#052 and emu#053
/// (decisions/closed/2026-12-25-332-esp32-demo-boot-time.md).
fn firmware_script(btn: bool) -> Script {
    const US: u64 = 1_000_000;
    let uart = |t: u64, text: &str| {
        json!({"type": "uart", "t": t, "pin": "GPIO43", "baud": 115_200, "format": "8N1",
               "data": text.as_bytes()})
    };
    let mut outputs: Vec<Value> = (0..27_u64)
        .map(|k| json!({"type": "edge", "t": (53_000 + k * 1000) * US, "pin": "GPIO2", "level": (k + 1) % 2}))
        .collect();
    outputs.push(uart(10_000 * US, "ESP-ROM\r\n"));
    for k in 0..3_u64 {
        outputs.push(uart((53_050 + k * 10_000) * US, &format!("tick {k}\r\n")));
    }
    if btn {
        outputs.push(uart(71_900 * US, "btn\r\n"));
    }
    outputs.sort_by_key(|o| o["t"].as_u64().unwrap());
    Script {
        pins: vec![
            ("GPIO2", vec!["out"]),
            ("GPIO43", vec!["out"]),
            ("GPIO4", vec!["in"]),
        ],
        outputs,
        ..Script::default()
    }
}

fn run_with_fake(circuit: &str, btn: bool) -> (Demo, Record) {
    let fake = Fake::start(firmware_script(btn));
    let d = run_demo(circuit, &fake.address(), "scripted");
    (d, fake.finish())
}

// C5 without emulator: same circuit, scripted edges and text. The circuit sends one
// rising edge to GPIO4, 13.9 ms after the step at 58 ms.
#[test]
fn c05_circuit_with_a_scripted_endpoint() {
    let (d, rec) = run_with_fake(&example("circuit.cir"), true);
    assert_eq!(problems(&d), Vec::<String>::new(), "{}", d.run.err);
    let inputs: Vec<&Value> = rec.applied.iter().collect();
    assert_eq!(inputs.len(), 1, "{inputs:?}");
    assert_eq!(inputs[0]["pin"], "GPIO4");
    assert_eq!(inputs[0]["level"], 1);
    let t = inputs[0]["t"].as_u64().unwrap() as f64 * 1e-12;
    // 10 ms * ln 4 to 0.75 of the step.
    let want = 58e-3 + 10e-3 * 2.0 * std::f64::consts::LN_2;
    assert!((t - want).abs() <= 1e-4, "GPIO4 high at {t} s, not {want}");
}

// C2 without emulator: 33 Ohm instead of 330 Ohm.
#[test]
fn c02_wrong_led_resistor_fails_the_current_check() {
    let cir = edit(&example("circuit.cir"), R_LED, "R1 gpio2 led 33\n");
    let (d, _) = run_with_fake(&cir, true);
    assert_led_check_failed(&d);
}

fn assert_led_check_failed(d: &Demo) {
    assert_eq!(d.run.code, 3, "{}", d.run.err);
    let m = &d.report["measurements"];
    assert_eq!(
        (&m[0]["name"], &m[0]["result"]),
        (&json!("iled"), &json!("FAIL"))
    );
    assert_eq!(m[1]["result"], "PASS", "period");
    assert_eq!(m[2]["result"], "PASS", "tbtn");
    assert!(
        d.run.err.ends_with("error E1001: 1 of 3 checks failed\n"),
        "{}",
        d.run.err
    );
}

// C4: no endpoint on the address. The README names the line for its port.
#[test]
fn c04_without_endpoint_is_e1020() {
    let closed = closed_port();
    let address = format!("tcp:127.0.0.1:{}", closed.port);
    let d = run_demo(&example("circuit.cir"), &address, "esp32s3");
    assert_eq!(d.run.code, 1);
    assert_eq!(d.run.out, "", "no CSV");
    let line = format!("lohuwika: error E1020: endpoint u1: cannot connect to {address}: ");
    assert!(d.run.err.starts_with(&line), "{}", d.run.err);
    assert_eq!(d.run.err.lines().count(), 1, "{}", d.run.err);
    if cfg!(target_os = "linux") {
        assert_eq!(
            d.run.err,
            format!("{line}Connection refused (os error 111)\n")
        );
    }
    let readme = d.run.err.replace(&address, ADDRESS);
    if cfg!(target_os = "linux") {
        assert!(example("README.md").contains(&readme), "{readme}");
    }
    assert_eq!(d.report["status"], "error");
    assert_eq!(d.report["errors"][0]["code"], "E1020");
}

// C6: one value of `expected.json` changed by 5 % is found, 0.5 % is not.
#[test]
fn c06_changed_expected_value_is_found() {
    let want = expected();
    assert_eq!(report_problems(&want, &want), Vec::<String>::new());
    for k in 0..3 {
        let value = want["measurements"][k]["value"].as_f64().unwrap();
        let mut changed = want.clone();
        changed["measurements"][k]["value"] = json!(value * 1.05);
        let name = want["measurements"][k]["name"].as_str().unwrap();
        assert_eq!(
            report_problems(&want, &changed),
            [format!(
                "{name}: value {}, expected {} +-1 %",
                want["measurements"][k]["value"], changed["measurements"][k]["value"]
            )]
        );
        changed["measurements"][k]["value"] = json!(value * 1.005);
        assert_eq!(report_problems(&want, &changed), Vec::<String>::new());
    }
    let mut empty = want.clone();
    empty["measurements"] = json!([]);
    assert_eq!(
        report_problems(&empty, &empty),
        ["0 measurements, expected 0"]
    );
}

// C7 without emulator: no RC, the engine sends no edge to GPIO4; events without `btn`
// fail the example check. With the net gone too the run stops with E1025.
#[test]
fn c07_without_the_rc_no_button() {
    let cir = edit(&example("circuit.cir"), RC, "R3 btn 0 10k\n");
    let (d, rec) = run_with_fake(&cir, false);
    assert!(rec.applied.is_empty(), "{:?}", rec.applied);
    assert_eq!(event_problems(&d.events), ["GPIO43: no line 'btn'"]);

    let cir = edit(&example("circuit.cir"), RC, "");
    let cir = edit(&cir, ".check tbtn min=13.6m max=14.2m\n", "");
    let tbtn = cir
        .lines()
        .find(|l| l.starts_with(".meas tran tbtn"))
        .unwrap()
        .to_owned();
    let cir = edit(&cir, &format!("{tbtn}\n"), "");
    let closed = closed_port();
    let address = format!("tcp:127.0.0.1:{}", closed.port);
    let d = run_demo(&cir, &address, "esp32s3");
    assert_eq!(d.run.code, 1);
    assert_eq!(
        d.run.err,
        "lohuwika: error E1025: cosim pin GPIO4: unknown net 'btn'\n"
    );
}

// R4: `expected.json` is a valid run report of the example that passed.
#[test]
fn expected_json_is_a_report() {
    let schema: Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{ROOT}/docs/api/report.schema.json")).unwrap(),
    )
    .unwrap();
    let want = expected();
    assert_eq!(
        support::validate_schema(&schema, &want),
        Vec::<String>::new()
    );
    assert_eq!(want["status"], "ok");
    assert_eq!(want["netlist"], "examples/esp32-demo/circuit.cir");
    let mut broken = want;
    broken.as_object_mut().unwrap().remove("status");
    assert!(!support::validate_schema(&schema, &broken).is_empty());
}

/// Rows `(name, value)` of the measurement table in the README.
fn readme_rows(readme: &str) -> Vec<(String, f64)> {
    readme
        .lines()
        .filter(|l| !l.starts_with('|') && l.ends_with("| PASS"))
        .map(|l| {
            let cells: Vec<&str> = l.split('|').map(str::trim).collect();
            (cells[0].to_owned(), cells[1].parse().unwrap())
        })
        .collect()
}

// R3: links resolve, the table of the README is the one of `expected.json`.
#[test]
fn readme_matches_expected_json() {
    let (readme, base) = support::repo_doc("examples/esp32-demo/README.md");
    assert_eq!(support::broken_links(&readme, &base), Vec::<String>::new());
    let rows = readme_rows(&readme);
    let want = expected();
    let want: Vec<(String, f64)> = want["measurements"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| {
            (
                m["name"].as_str().unwrap().to_owned(),
                m["value"].as_f64().unwrap(),
            )
        })
        .collect();
    assert_eq!(rows.len(), want.len(), "{rows:?}");
    for (r, w) in rows.iter().zip(&want) {
        assert_eq!(r.0, w.0);
        // The table shows 6 significant digits.
        assert!((r.1 - w.1).abs() <= 1e-5 * w.1.abs(), "{r:?} {w:?}");
    }
    let broken = format!("{readme}\nSee [nothing](no-such-file.md).\n");
    assert_eq!(support::broken_links(&broken, &base), ["no-such-file.md"]);
}

// C1, C2, C3, C5, C7 with the real firmware. Needs env LOHUWIKA_EMU (binary) and
// LOHUWIKA_EMU_ROOT (lohuwika-emu checkout with `downloads/`: QEMU from
// scripts/fetch-esp32.sh, firmware from scripts/build-examples-esp32.sh):
// `cargo test --release -p lohuwika-cli --test esp32_demo -- --ignored`.
// Without them the tests show as `ignored` with the reason; with `--ignored` and a
// missing variable they fail.
#[cfg(target_os = "linux")]
mod speed_slow {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    /// Running `lohuwika-emu serve`; killed when the test fails before its end.
    struct Emu(Child);

    impl Drop for Emu {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Measurement table of standard error (without notices and the E1001 line).
    fn check_table(err: &str) -> String {
        err.lines()
            .filter(|l| l.contains(" | "))
            .map(|l| format!("{l}\n"))
            .collect()
    }

    /// Run `circuit` against the demo firmware on a free port.
    fn run_with_firmware(circuit: &str) -> Demo {
        let emu = std::env::var("LOHUWIKA_EMU").expect("LOHUWIKA_EMU");
        let root = std::env::var("LOHUWIKA_EMU_ROOT").expect("LOHUWIKA_EMU_ROOT");
        let mut child = Emu(Command::new(emu)
            .current_dir(root)
            .args(["serve", "--target", "esp32s3"])
            .args(["--firmware", "downloads/examples/esp32s3/demo.bin"])
            .args(["--listen", "tcp:127.0.0.1:0"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap());
        let mut line = String::new();
        BufReader::new(child.0.stdout.take().unwrap())
            .read_line(&mut line)
            .unwrap();
        let address = line
            .trim()
            .strip_prefix("listening on ")
            .expect("lohuwika-emu did not start, see its error above")
            .to_owned();
        let d = run_demo(circuit, &address, "esp32s3");
        let status = child.0.wait().unwrap();
        assert!(status.success(), "{status:?}: {}", d.run.err);
        d
    }

    #[test]
    #[ignore = "needs lohuwika-emu with ESP32-S3 QEMU: env LOHUWIKA_EMU, LOHUWIKA_EMU_ROOT"]
    fn c01_c03_c05_demo_firmware() {
        let d = run_with_firmware(&example("circuit.cir"));
        assert_eq!(problems(&d), Vec::<String>::new(), "{}", d.run.err);
        let table = check_table(&d.run.err);
        assert_eq!(table.lines().count(), 4, "{table}");
        assert!(example("README.md").contains(&table), "{table}");
    }

    #[test]
    #[ignore = "needs lohuwika-emu with ESP32-S3 QEMU: env LOHUWIKA_EMU, LOHUWIKA_EMU_ROOT"]
    fn c02_wrong_led_resistor_fails_the_current_check() {
        let cir = edit(&example("circuit.cir"), R_LED, "R1 gpio2 led 33\n");
        assert_led_check_failed(&run_with_firmware(&cir));
    }

    #[test]
    #[ignore = "needs lohuwika-emu with ESP32-S3 QEMU: env LOHUWIKA_EMU, LOHUWIKA_EMU_ROOT"]
    fn c07_without_the_rc_no_btn_line() {
        let cir = edit(&example("circuit.cir"), RC, "R3 btn 0 10k\n");
        let d = run_with_firmware(&cir);
        assert_eq!(event_problems(&d.events), ["GPIO43: no line 'btn'"]);
    }
}
