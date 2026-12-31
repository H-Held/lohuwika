// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#098: `generic_power_monitor_20bit` in a circuit, registers through the Rust interface.

use crate::support;

use lohuwika_core::power_monitor::{
    ADC_CONFIG, CHARGE, CURRENT, DEVICE_ID, DIAG_ALRT, ENERGY, MANUFACTURER_ID, MEMSTAT, SHNTOL,
    SHUNT_CAL, VBUS, VSHUNT,
};
use lohuwika_core::sim::circuit::{Settings, Transient};
use lohuwika_spice::import::{ImportOptions, Simulation};
use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
use support::{broken_links, cli, repo_doc, Scratch};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");

/// 0.5 mOhm shunt on a 12 V bus, load current `load`.
fn netlist(load: &str) -> String {
    format!(
        "monitor\nV1 bus 0 12\nVS vs 0 3.3\nXU1 bus load bus vs 0 generic_power_monitor_20bit\n\
         Rshunt bus load 0.5m\nI1 load 0 {load}\n.tran 1m 1\n.end\n"
    )
}

fn simulation(load: &str) -> Simulation {
    let deck = read_spice_text(&netlist(load), ".", "n.cir", &ReadOptions::default());
    let net = flatten_with_parts(&deck, &FlattenOptions::default());
    let library = PartLibrary::load(&[LIBRARY]).expect("library");
    build_simulation_with_parts(&net, &library, &ImportOptions::default()).expect("simulation")
}

fn settings() -> Settings {
    Settings {
        stop: 1.0,
        max_step: 1e-3,
        operating_point: true,
        ..Settings::default()
    }
}

#[test]
fn c3_c5_c9_registers_of_the_part() {
    // 5 mV; from 10 ms on 15 mV, at once.
    let sim = simulation("pulse(10 30 10m 1n 1n 1 2)");
    let s = settings();
    let mut t = Transient::new();
    t.start(&sim.circuit, &s).expect("start");
    // Shunt only, continuous, 1052 us, no averaging.
    let m = t.power_monitor("xu1").expect("monitor");
    m.write(ADC_CONFIG, 0xA000 | 5 << 6);
    let end = |k: f64| k * 1052e-6;
    let mut shunt_at = |time: f64| {
        t.advance_to(time).expect("run");
        let raw = t.power_monitor("xu1").expect("monitor").read(VSHUNT);
        (raw.expect("register") >> 4) as i64
    };
    // C3: 5 mV / 312.5 nV
    assert!((shunt_at(9.9e-3) - 16_000).abs() <= 1);
    // C5: the step at 10 ms is inside the conversion that ends at 10 * 1052 us.
    assert!((shunt_at(end(10.0) - 1e-6) - 16_000).abs() <= 1);
    let between = shunt_at(end(10.0) + 1e-6);
    assert!((16_002..47_998).contains(&between), "{between}");
    assert!((shunt_at(end(11.0) + 1e-6) - 48_000).abs() <= 1);
    // C9: the values of the part file, "TI" and 228h, revision 1.
    let part = std::fs::read_to_string(format!("{LIBRARY}/parts/generic_power_monitor_20bit.toml"))
        .expect("part");
    let m = t.power_monitor("xu1").expect("monitor");
    for (address, key, want) in [
        (MANUFACTURER_ID, "manufacturer_id", 0x5449),
        (DEVICE_ID, "device_id", 0x2281),
    ] {
        assert!(part.contains(&format!("{key} = {want:#x}\n")));
        assert_eq!(m.read(address), Some(want));
        // C10
        m.write(address, 0xFFFF);
        assert_eq!(m.read(address), Some(want));
    }
}

#[test]
fn c4_shunt_voltage_beyond_the_range() {
    let sim = simulation("400");
    let s = settings();
    let mut t = Transient::new();
    t.start(&sim.circuit, &s).expect("start");
    t.advance_to(10e-3).expect("run");
    let m = t.power_monitor("xu1").expect("monitor");
    assert_eq!(m.read(VSHUNT), Some(0x7_FFFF << 4));
    let flags = m.read(DIAG_ALRT).expect("register") as u16;
    assert_eq!(flags & (SHNTOL | MEMSTAT), SHNTOL | MEMSTAT);
    // The same circuit in range: no flag. The run itself has no error.
    let sim = simulation("10");
    let mut t = Transient::new();
    t.start(&sim.circuit, &s).expect("start");
    t.advance_to(10e-3).expect("run");
    let m = t.power_monitor("xu1").expect("monitor");
    assert_eq!(m.read(DIAG_ALRT).expect("register") as u16 & SHNTOL, 0);
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", &netlist("400"));
    let csv = dir.write("n.csv", "");
    let r = cli(&["run", &file, "--library", LIBRARY, "-o", &csv]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
}

#[test]
fn c8_energy_and_charge_of_one_second() {
    let sim = simulation("10");
    let s = settings();
    let mut t = Transient::new();
    t.start(&sim.circuit, &s).expect("start");
    // CURRENT_LSB 25 uA: 13107.2e6 * 25e-6 * 0.5e-3 = 163.84
    let lsb = 25e-6;
    t.power_monitor("xu1")
        .expect("monitor")
        .write(SHUNT_CAL, 164);
    t.advance_to(0.5).expect("run");
    let saved = t.snapshot().expect("snapshot");
    t.advance_to(1.0).expect("run");
    let m = t.power_monitor("xu1").expect("monitor");
    let near = |v: f64, want: f64| assert!((v / want - 1.0).abs() < 0.01, "{v} {want}");
    let energy = m.read(ENERGY).expect("register");
    near(energy as f64 * 16.0 * 3.2 * lsb, 120.0);
    near(m.read(CHARGE).expect("register") as f64 * lsb, 10.0);
    near((m.read(CURRENT).expect("register") >> 4) as f64 * lsb, 10.0);
    near(
        (m.read(VBUS).expect("register") >> 4) as f64 * 195.3125e-6,
        12.0,
    );
    // Going back to a snapshot also takes the registers back.
    t.restore(&saved).expect("restore");
    let half = t.power_monitor("xu1").expect("monitor").read(ENERGY);
    near(half.expect("register") as f64 * 16.0 * 3.2 * lsb, 60.0);
    t.advance_to(1.0).expect("run");
    let again = t.power_monitor("xu1").expect("monitor").read(ENERGY);
    assert_eq!(again, Some(energy));
    // C7
    let m = t.power_monitor("xu1").expect("monitor");
    m.write(SHUNT_CAL, 0);
    let mut later = m.clone();
    let input = lohuwika_core::power_monitor::Input {
        shunt: 5e-3,
        bus: 12.0,
        temperature: 27.0,
    };
    later.advance(1.01, input);
    assert_eq!(later.read(CURRENT), Some(0));
}

#[test]
fn unknown_monitor_and_not_started() {
    let mut t = Transient::new();
    let e = t.power_monitor("xu1").expect_err("not started");
    assert_eq!(e.message(), "E0352: power_monitor called before start");
    let (mut sim, s) = (simulation("10"), settings());
    let e = sim
        .circuit
        .power_monitor("xu1", ["a", "b"], ["a", "0"], [0, 0])
        .expect_err("twice");
    assert_eq!(e.message(), "power monitor 'xu1' exists already");
    t.start(&sim.circuit, &s).expect("start");
    let e = t.power_monitor("u1").expect_err("name");
    assert_eq!(e.message(), "E0358: power_monitor: no power monitor 'u1'");
}

#[test]
fn page_has_valid_links() {
    let (doc, base) = repo_doc("docs/api/power-monitor.md");
    assert_eq!(broken_links(&doc, &base), Vec::<String>::new());
    let bad = doc.replacen("library/SPEC.md#", "library/NO.md#", 1);
    assert_eq!(broken_links(&bad, &base).len(), 1);
}
