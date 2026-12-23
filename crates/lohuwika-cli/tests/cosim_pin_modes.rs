// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#243: pin modes `dac` and `touch` of `lohuwika run --cosim` against the scripted fake
//! endpoint. Check numbers `cNN` follow `eval.md` of the ticket.
#![allow(clippy::unwrap_used)]

#[path = "../../lohuwika-cosim/tests/support/fake.rs"]
mod fake;
mod support;

use fake::{Fake, Record, Script};
use serde_json::{json, Value};
use support::{cli, Run, Scratch, Table};

const DAC: &str =
    "[[endpoint.pin]]\npin = \"DAC1\"\nnet = \"vout\"\nmode = \"dac\"\nr_out = 100.0\n";
const TOUCH: &str = "[[endpoint.pin]]\npin = \"T1\"\nnet = \"finger\"\nmode = \"touch\"\nthreshold_low = 1.0\nthreshold_high = 1.5\n";
const OUT: &str = "[[endpoint.pin]]\npin = \"LED\"\nnet = \"led\"\nmode = \"out\"\nv_high = 3.3\nv_low = 0.0\nr_out = 25.0\n";
const ALL: [&str; 7] = [
    "pwm",
    "pulses",
    "uart",
    "sample",
    "checkpoint",
    "dac",
    "touch",
];

fn script(capabilities: &[&'static str], outputs: Vec<Value>) -> Script {
    Script {
        capabilities: capabilities.to_vec(),
        pins: vec![
            ("LED", vec!["out"]),
            ("IN", vec!["in"]),
            ("PC0", vec!["adc"]),
            ("DAC1", vec!["dac"]),
            ("T1", vec!["touch"]),
        ],
        outputs,
        ..Script::default()
    }
}

fn on(t: u64, volts: f64) -> Value {
    json!({"type": "analog", "t": t, "pin": "DAC1", "on": true, "volts": volts})
}

fn off(t: u64) -> Value {
    json!({"type": "analog", "t": t, "pin": "DAC1", "on": false})
}

struct Done {
    r: Run,
    events: String,
    recs: Vec<Record>,
}

/// Run `cir` with one endpoint per entry of `parts`: name, script, pins.
fn run(cir: &str, parts: &[(&str, Script, String)]) -> Done {
    let mut s = Scratch::new();
    let mut toml = String::new();
    let mut fakes = Vec::new();
    for (name, script, pins) in parts {
        let fake = Fake::start(script.clone());
        toml += &format!(
            "[[endpoint]]\nname = \"{name}\"\naddress = \"{}\"\nencoding = \"json\"\ntimeout_ms = 5000\n{pins}",
            fake.address()
        );
        fakes.push(fake);
    }
    let (net, cfg) = (s.write("c.cir", cir), s.write("c.toml", &toml));
    let ev = s.write("ev.jsonl", "");
    let r = cli(&["run", &net, "--cosim", &cfg, "--events", &ev]);
    let events = std::fs::read_to_string(&ev).expect("valid test data");
    let recs = fakes.into_iter().map(Fake::finish).collect();
    Done { r, events, recs }
}

fn one(cir: &str, script: Script, pins: &str) -> Done {
    run(cir, &[("u1", script, pins.to_owned())])
}

fn load(ohms: &str, tran: &str) -> String {
    format!("* dac\nR1 vout 0 {ohms}\n.tran {tran}\n.end\n")
}

/// Values of `v(vout)` with `from < time <= to` in seconds; at least one.
fn between(r: &Run, from: f64, to: f64) -> Vec<f64> {
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let t = Table::parse(&r.out);
    let rows = t.col("time").iter().zip(t.col("v(vout)"));
    let v: Vec<f64> = rows
        .filter(|(&t, _)| t > from && t <= to)
        .map(|(_, &v)| v)
        .collect();
    assert!(!v.is_empty(), "no sample in {from} to {to}");
    v
}

fn edges(rec: &Record) -> Vec<(u64, u64)> {
    let of = |m: &Value| {
        (
            m["t"].as_u64().expect("valid test data"),
            m["level"].as_u64().expect("valid test data"),
        )
    };
    rec.applied
        .iter()
        .filter(|m| m["type"] == "edge")
        .map(of)
        .collect()
}

#[test]
fn c1_c9_dac_drives_the_net() {
    let d = one(
        &load("1meg", "1u 30u"),
        script(&ALL, vec![on(10_000_000, 1.65)]),
        DAC,
    );
    let want = 1.65 * 1e6 / (1e6 + 100.0);
    for v in between(&d.r, 10e-6 + 1.0001e-9, 30e-6) {
        assert!((v / want - 1.0).abs() < 1e-6, "{v}");
    }
    assert_eq!(
        d.events,
        "{\"endpoint\":\"u1\",\"kind\":\"analog\",\"pin\":\"DAC1\",\"t\":0.00001,\"value\":{\"on\":true,\"volts\":1.65}}\n"
    );
}

#[test]
fn c2_dac_that_is_off_drives_nothing() {
    let outputs = vec![on(10_000_000, 1.65), off(20_000_000)];
    let d = one(&load("10k", "1u 30u"), script(&ALL, outputs), DAC);
    let off_values = [
        between(&d.r, -1.0, 10e-6),
        between(&d.r, 20e-6 + 1.0001e-9, 30e-6),
    ];
    for v in off_values.concat() {
        assert!(v.abs() < 1e-9, "{v}");
    }
    let want = 1.65 * 1e4 / (1e4 + 100.0);
    for v in between(&d.r, 10e-6 + 1.0001e-9, 20e-6) {
        assert!((v / want - 1.0).abs() < 1e-6, "{v}");
    }
    let last = d.events.lines().last().expect("valid test data");
    assert_eq!(
        last,
        "{\"endpoint\":\"u1\",\"kind\":\"analog\",\"pin\":\"DAC1\",\"t\":0.00002,\"value\":{\"on\":false}}"
    );
}

// Off is no source of 0 V: another source sets the net.
#[test]
fn c2_an_off_dac_leaves_the_net_to_others() {
    let cir = "* free\nV1 src 0 2\nR1 src vout 1k\n.tran 1u 30u\n.end\n";
    let outputs = vec![on(10_000_000, 0.0), off(20_000_000)];
    let d = one(cir, script(&ALL, outputs), DAC);
    for (from, to, want) in [
        (0.0, 10e-6, 2.0),
        (10.01e-6, 20e-6, 2.0 * 100.0 / 1100.0),
        (20.01e-6, 30e-6, 2.0),
    ] {
        for v in between(&d.r, from, to) {
            assert!((v - want).abs() < 1e-6, "{v}, want {want}");
        }
    }
}

// A DAC at a net with high resistance next to nonlinear parts, with the default `t_edge`: a
// follower and a diode clamp.
#[test]
fn dac_in_a_nonlinear_circuit() {
    let cir = "* follower\nVdd vdd 0 5\nQ1 vdd vout e npn1\nR1 e 0 10k\nD1 vout vdd d1\n\
               .model npn1 npn(is=1e-15 bf=100)\n.model d1 d(is=1e-14)\n.tran 1u 30u\n.end\n";
    let outputs = vec![on(5_000_000, 3.0), on(12_300_000, 1.5), off(20_000_000)];
    let d = one(cir, script(&ALL, outputs), DAC);
    for (from, to, want) in [(5.01e-6, 12.3e-6, 3.0), (12.31e-6, 20e-6, 1.5)] {
        for v in between(&d.r, from, to) {
            // Below by the base current through 100 Ohm.
            assert!((want - 1e-3..want).contains(&v), "{v}, want {want}");
        }
    }
    for v in between(&d.r, 20.1e-6, 30e-6) {
        assert!(v < 1.0, "{v}");
    }
}

// The change is a ramp of `t_edge`, also from one voltage to the next one, and starts at an
// `analog` inside a window (max step 1 us).
#[test]
fn dac_ramp_starts_inside_a_window() {
    let pins = format!("{DAC}t_edge = 2e-6\n");
    let outputs = vec![on(3_300_000, 1.0), on(10_700_000, 3.0)];
    let d = one(&load("100", "1u 20u"), script(&ALL, outputs), &pins);
    assert_eq!((d.r.code, d.r.err.as_str()), (0, ""));
    let t = Table::parse(&d.r.out);
    for (time, want) in [
        (3.3e-6, 0.0),
        (5.3e-6, 0.5),
        (10.7e-6, 0.5),
        (11.7e-6, 1.0),
        (12.7e-6, 1.5),
        (19e-6, 1.5),
    ] {
        let v = t.at("v(vout)", time);
        assert!((v - want).abs() < 1e-6, "{time}: {v}, want {want}");
    }
}

// The last one of several `analog` at one time counts; all of them are in the events file.
#[test]
fn several_analog_at_one_time() {
    let cir = load("10k", "1u 30u");
    let t = 10_000_000;
    let many = vec![on(t, 5.0), off(t), on(t, 1.0)];
    let a = one(&cir, script(&ALL, many), DAC);
    let b = one(&cir, script(&ALL, vec![on(t, 1.0)]), DAC);
    assert_eq!((a.r.code, a.r.err.as_str()), (0, ""));
    assert_eq!(a.r.out, b.r.out);
    assert_eq!(a.events.lines().count(), 3);
    // Negative: the other order is another circuit.
    let c = one(&cir, script(&ALL, vec![on(t, 1.0), off(t)]), DAC);
    assert!(between(&c.r, 0.0, 30e-6).iter().all(|v| v.abs() < 1e-9));
}

/// Finger: over 1.5 V at 5 us, under 1.0 V at 9 us.
const FINGER: &str = "* touch\nV1 finger 0 pwl(0 0 4u 0 6u 3 8u 3 9.5u 0)\n.tran 0.3u 12u\n.end\n";

#[test]
fn c3_touch_sends_the_crossings() {
    let d = one(FINGER, script(&ALL, Vec::new()), TOUCH);
    assert_eq!((d.r.code, d.r.err.as_str()), (0, ""));
    let e = edges(&d.recs[0]);
    assert_eq!(e.iter().map(|e| e.1).collect::<Vec<_>>(), [1, 0]);
    for (got, want) in e.iter().zip([5_000_000_u64, 9_000_000]) {
        assert!(got.0.abs_diff(want) <= 10, "{e:?}");
    }
    let kinds: Vec<Value> = d
        .events
        .lines()
        .map(|l| serde_json::from_str(l).expect("valid test data"))
        .collect();
    assert_eq!(kinds.len(), 2);
    assert!(kinds
        .iter()
        .all(|k| k["kind"] == "edge" && k["pin"] == "T1"));
}

#[test]
fn c4_touch_between_the_thresholds_sends_nothing() {
    let cir = "* noise\nV1 finger 0 sin(1.25 0.2 200k)\n.tran 0.3u 20u\n.end\n";
    let d = one(cir, script(&ALL, Vec::new()), TOUCH);
    assert_eq!((d.r.code, d.r.err.as_str()), (0, ""));
    assert!(d.recs[0].of_type("edge").is_empty());
    assert_eq!(d.events, "");
    // The same signal with a larger amplitude does send.
    let d = one(&cir.replace("0.2", "0.4"), script(&ALL, Vec::new()), TOUCH);
    assert!(edges(&d.recs[0]).len() >= 6);
}

/// Error line of a run of `cir` that ends before it connects; `pin`: the pins of the config.
fn config_error(cir: &str, pin: &str) -> String {
    let mut s = Scratch::new();
    let net = s.write("c.cir", cir);
    let cfg = s.write(
        "c.toml",
        &format!("[[endpoint]]\nname = \"u1\"\naddress = \"tcp:127.0.0.1:9\"\n{pin}"),
    );
    let r = cli(&["run", &net, "--cosim", &cfg]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    r.err.replace(&cfg, "c.toml")
}

#[test]
fn c5_wrong_keys_name_the_place() {
    let dac = DAC.replace("r_out = 100.0\n", "");
    for (pin, want) in [
        (dac.clone(), "4:1: missing key 'r_out' in [[endpoint.pin]]"),
        (
            format!("{dac}r_out = 0\n"),
            "8:9: 'r_out' must be greater than 0",
        ),
        (
            format!("{DAC}v_high = 3.3\n"),
            "9:1: key 'v_high' is not allowed for mode 'dac'",
        ),
        (
            format!("{DAC}threshold_low = 1.0\n"),
            "9:1: key 'threshold_low' is not allowed for mode 'dac'",
        ),
        (
            format!("{DAC}t_edge = -1.0\n"),
            "9:10: 't_edge' must be at least 0",
        ),
        (
            format!("{TOUCH}r_out = 100.0\n"),
            "10:1: key 'r_out' is not allowed for mode 'touch'",
        ),
        (
            format!("{TOUCH}uart_baud = 9600\n"),
            "10:1: key 'uart_baud' is not allowed for mode 'touch'",
        ),
        (
            TOUCH.replace("threshold_high = 1.5\n", ""),
            "4:1: missing key 'threshold_high' in [[endpoint.pin]]",
        ),
        (
            TOUCH.replace("1.5", "0.5"),
            "9:18: 'threshold_low' must be less than 'threshold_high'",
        ),
    ] {
        assert_eq!(
            config_error(FINGER, &pin),
            format!("lohuwika: error E1027: c.toml:{want}\n")
        );
    }
}

#[test]
fn c6_one_pin_of_each_mode() {
    let cir = "* all\nV1 finger 0 0\nR1 led 0 1k\nR2 vout 0 1k\n.tran 1u 5u\n.end\n";
    let input = "[[endpoint.pin]]\npin = \"IN\"\nnet = \"led\"\nmode = \"in\"\nthreshold_low = 1.0\nthreshold_high = 2.0\n";
    let adc = "[[endpoint.pin]]\npin = \"PC0\"\nnet = \"vout\"\nmode = \"adc\"\n";
    let pins = format!("{OUT}{input}{adc}{DAC}{TOUCH}");
    let d = one(cir, script(&ALL, Vec::new()), &pins);
    assert_eq!((d.r.code, d.r.err.as_str()), (0, ""));
    let received = &d.recs[0].received;
    assert_eq!(received[0]["capabilities"], json!(ALL));
    assert_eq!(
        received[1]["pins"],
        json!([
            {"pin": "LED", "node": "led", "mode": "out"},
            {"pin": "IN", "node": "led", "mode": "in", "v_il": 1.0, "v_ih": 2.0},
            {"pin": "PC0", "node": "vout", "mode": "adc"},
            {"pin": "DAC1", "node": "vout", "mode": "dac"},
            {"pin": "T1", "node": "finger", "mode": "touch", "v_il": 1.0, "v_ih": 1.5},
        ])
    );
}

// An endpoint that offers both, with a config that uses neither: messages as before.
#[test]
fn c7_not_offered_without_such_a_pin() {
    let cir = "* old\nR1 led 0 1k\n.tran 1u 5u\n.end\n";
    let d = one(cir, script(&ALL, Vec::new()), OUT);
    assert_eq!((d.r.code, d.r.err.as_str()), (0, ""));
    assert_eq!(d.recs[0].received[0]["capabilities"], json!(ALL[..5]));
}

/// The run ends with the protocol error `want`, which the endpoint gets too.
fn refused(script: Script, pins: &str, want: &str) {
    let cir = "* bad\nR1 led 0 1k\nR2 vout 0 1k\nV1 finger 0 0\n.tran 1u 30u\n.end\n";
    let d = one(cir, script, pins);
    assert_eq!(d.r.code, 1);
    let (code, text) = want.split_once(": ").expect("valid test data");
    assert_eq!(
        d.r.err,
        format!("lohuwika: error E1028: endpoint u1: error {want}\n")
    );
    let bye = d.recs[0].of_type("bye");
    assert_eq!(bye.len(), 1);
    assert_eq!(
        (&bye[0]["code"], &bye[0]["text"]),
        (&json!(code), &json!(text))
    );
}

#[test]
fn c8_analog_without_the_capability() {
    refused(
        script(&ALL[..5], vec![on(10_000_000, 1.0)]),
        OUT,
        "P0009: message 'analog' needs capability 'dac', which was not agreed",
    );
}

#[test]
fn c10_faulty_analog() {
    let t = 10_000_000_u64;
    let both = format!("{OUT}{DAC}{TOUCH}");
    let msg = |more: Value| {
        let mut m = json!({"type": "analog", "t": t, "pin": "DAC1"});
        let fields = more.as_object().expect("valid test data").clone();
        m.as_object_mut().expect("valid test data").extend(fields);
        m
    };
    let mapped = |ty: &str, pin: &str, mode: &str| {
        format!("P0010: invalid value for 'pin' in '{ty}': pin '{pin}' is mapped as '{mode}'")
    };
    for (m, want) in [
        (
            msg(json!({"on": true})),
            "P0004: malformed frame: missing field 'volts' in 'analog'".to_owned(),
        ),
        (
            msg(json!({"on": false, "volts": 1.0})),
            "P0004: malformed frame: unknown field 'volts' in 'analog'".to_owned(),
        ),
        (
            msg(json!({"on": true, "volts": 1.0, "pin": "LED"})),
            mapped("analog", "LED", "out"),
        ),
        (
            msg(json!({"on": true, "volts": 1.0, "pin": "T1"})),
            mapped("analog", "T1", "touch"),
        ),
        (
            json!({"type": "edge", "t": t, "pin": "DAC1", "level": 1}),
            mapped("edge", "DAC1", "dac"),
        ),
        (
            json!({"type": "edge", "t": t, "pin": "T1", "level": 1}),
            mapped("edge", "T1", "touch"),
        ),
    ] {
        refused(script(&ALL, vec![m]), &both, &want);
    }
}

// A finite voltage that gives no finite current ends the run without a panic.
#[test]
fn a_voltage_beyond_the_engine_is_an_error() {
    let pins = DAC.replace("100.0", "1e-3");
    let d = one(
        &load("1k", "1u 30u"),
        script(&ALL, vec![on(10_000_000, 1e306)]),
        &pins,
    );
    assert_eq!(d.r.code, 1);
    let want = "simulation failed: E0357: analog: voltage divided by the resistance must be finite";
    assert!(d.r.err.contains(want), "{}", d.r.err);
}

#[test]
fn c12_pin_without_the_capability() {
    let cir = "* no\nR1 vout 0 1k\nV1 finger 0 0\n.tran 1u 30u\n.end\n";
    for (pins, pin, mode) in [(DAC, "DAC1", "dac"), (TOUCH, "T1", "touch")] {
        let d = one(cir, script(&ALL[..5], Vec::new()), pins);
        assert_eq!((d.r.code, d.r.out.as_str()), (1, ""));
        assert_eq!(
            d.r.err,
            format!("lohuwika: error E1029: endpoint u1: pin '{pin}' needs capability '{mode}', which the endpoint does not offer\n")
        );
        assert!(d.recs[0].of_type("advance").is_empty());
        assert!(d.recs[0].of_type("pinmap").is_empty());
    }
}

#[test]
fn a_dac_and_an_out_pin_on_one_net_are_refused() {
    let both = format!("{}{DAC}", OUT.replace("\"led\"", "\"vout\""));
    // Refused before the connection: no endpoint.
    assert_eq!(
        config_error(&load("1k", "1u 30u"), &both),
        "lohuwika: error E1026: net 'vout' driven by two endpoint pins (u1.LED, u1.DAC1)\n"
    );
}

// Endpoint `b` drives the touch net of `a` in the middle of a window; `a` answers each touch
// with an edge. The engine and `a` go back, and the order of the endpoints does not matter.
#[test]
fn dac_of_one_endpoint_touches_another_one() {
    let cir = "* two\nR1 vout 0 1meg\nR2 led 0 1k\n.tran 1u 30u\n.end\n";
    let mut a = script(&ALL, Vec::new());
    a.on_edge = Some((100_000, "LED"));
    a.samples = vec![(10_800_000, "PC0")];
    let adc = "[[endpoint.pin]]\npin = \"PC0\"\nnet = \"vout\"\nmode = \"adc\"\n";
    let a_pins = format!("{OUT}{adc}{}", TOUCH.replace("finger", "vout"));
    let b = script(
        &ALL,
        vec![on(10_300_000, 3.0), on(15_400_000, 2.0), off(20_700_000)],
    );
    let a = ("a", a, a_pins);
    let b = ("b", b, DAC.to_owned());
    let ab = run(cir, &[a.clone(), b.clone()]);
    let ba = run(cir, &[b, a]);
    for (d, k) in [(&ab, 0), (&ba, 1)] {
        assert_eq!((d.r.code, d.r.err.as_str()), (0, ""));
        let e = edges(&d.recs[k]);
        assert_eq!(e.iter().map(|e| e.1).collect::<Vec<_>>(), [1, 0], "{e:?}");
        // The ramp takes 1 ns.
        assert!((10_300_000..=10_301_000).contains(&e[0].0), "{e:?}");
        assert!((20_700_000..=20_701_000).contains(&e[1].0), "{e:?}");
        let v = d.recs[k].kept_values.last().expect("valid test data")["volts"].as_f64();
        assert!((v.expect("valid test data") - 3.0 * 1e6 / (1e6 + 100.0)).abs() < 1e-6);
    }
    assert_eq!(ab.r.out, ba.r.out);
    let sorted = |d: &Done| {
        let mut l: Vec<String> = d.events.lines().map(str::to_owned).collect();
        l.sort();
        l
    };
    assert_eq!(sorted(&ab), sorted(&ba));
}

// A run with a touch pin and `checkpoint` restores the engine after each `analog`: the same CSV
// as without `checkpoint` and touch pin, where nothing is restored in the endpoint.
#[test]
fn restore_keeps_the_dac_output() {
    let cir = "* rc\nR1 vout a 1k\nC1 a 0 1n\nV1 finger 0 0\n.tran 1u 30u\n.end\n";
    let outputs = vec![on(4_250_000, 3.0), on(9_500_000, 1.0), off(20_125_000)];
    let plain = one(cir, script(&["dac"], outputs.clone()), DAC);
    let both = one(cir, script(&ALL, outputs), &format!("{DAC}{TOUCH}"));
    assert_eq!((plain.r.code, plain.r.err.as_str()), (0, ""));
    assert_eq!(plain.r.out, both.r.out);
    assert!(plain.recs[0].of_type("checkpoint").is_empty());
    assert!(!both.recs[0].of_type("checkpoint").is_empty());
    // Off leaves the charge on the capacitor.
    let t = Table::parse(&plain.r.out);
    assert!((t.at("v(a)", 29e-6) - t.at("v(a)", 20.2e-6)).abs() < 1e-3);
    assert!(t.at("v(a)", 29e-6) > 0.99);
}
