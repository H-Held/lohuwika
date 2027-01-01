// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#238: `generic_power_monitor_20bit_i2c`, read and written by an I²C master made of
//! voltage sources and open-drain switches. The transfers are built by hand from section 7.5.1 of
//! the data sheet SLYS021A.

use crate::support;

use lohuwika_core::power_monitor::i2c::I2cTiming;
use lohuwika_core::power_monitor::{
    ADC_CONFIG, BOVL, CNVR, CURRENT, DEVICE_ID, DIAG_ALRT, SHUNT_CAL,
};
use lohuwika_core::sim::circuit::{Circuit, I2cPins, Settings, SpiPins, Transient};
use lohuwika_spice::import::{ImportOptions, Simulation};
use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
use support::{cli, Scratch, Table, ROOT};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
const HIGH: f64 = 3.3;
const EDGE: f64 = 5e-9;

/// Controls of the open-drain switches of an I²C master, as corners of straight lines: 1 pulls
/// the line low.
#[derive(Clone)]
struct Master {
    /// SCL, SDA.
    lines: [Vec<(f64, f64)>; 2],
    /// Times: SCL falls to change of SDA, low phase, high phase.
    change: f64,
    low: f64,
    high: f64,
    /// SCL fell here.
    t: f64,
    /// The master samples SDA here, 9 per byte.
    samples: Vec<f64>,
}

impl Master {
    fn new(clock: f64) -> Self {
        Self {
            lines: [vec![(0.0, 0.0)], vec![(0.0, 0.0)]],
            change: 0.12 / clock,
            low: 0.6 / clock,
            high: 0.4 / clock,
            t: 0.0,
            samples: Vec::new(),
        }
    }

    /// Let `line` go (`true`) or pull it low.
    fn go(&mut self, line: usize, t: f64, high: bool) {
        let v = f64::from(u8::from(!high));
        let points = &mut self.lines[line];
        let old = points[points.len() - 1].1;
        if v != old {
            points.extend([(t, old), (t + EDGE, v)]);
        }
    }

    fn start(&mut self, t: f64) {
        self.go(1, t, false);
        self.go(0, t + self.high, false);
        self.t = t + self.high;
    }

    fn restart(&mut self) {
        self.go(1, self.t + self.change, true);
        self.go(0, self.t + self.low, true);
        self.start(self.t + self.low + self.high);
    }

    /// Returns the time of the STOP.
    fn stop(&mut self) -> f64 {
        self.go(1, self.t + self.change, false);
        self.go(0, self.t + self.low, true);
        let end = self.t + self.low + self.high;
        self.go(1, end, true);
        end
    }

    fn clock(&mut self, bit: bool) {
        self.go(1, self.t + self.change, bit);
        self.go(0, self.t + self.low, true);
        self.t += self.low + self.high;
        self.samples.push(self.t - 0.25 * self.high);
        self.go(0, self.t, false);
    }

    fn send(&mut self, byte: u8) {
        for k in (0..8).rev() {
            self.clock(byte >> k & 1 != 0);
        }
        self.clock(true);
    }

    fn write(&mut self, t: f64, register: u8, value: u16) -> f64 {
        self.start(t);
        let [msb, lsb] = value.to_be_bytes();
        for byte in [0x80, register, msb, lsb] {
            self.send(byte);
        }
        self.stop()
    }

    /// Pointer, repeated START and read of `count` bytes from the 7-bit address. Returns the
    /// sampling times of the 3 ACKs and of the data bits.
    fn read(&mut self, t: f64, address: u8, register: u8, count: u32) -> ([f64; 3], Vec<f64>) {
        let first = self.samples.len();
        self.start(t);
        self.send(address << 1);
        self.send(register);
        self.restart();
        self.send(address << 1 | 1);
        for k in 1..=count {
            (0..8).for_each(|_| self.clock(true));
            self.clock(k == count);
        }
        self.stop();
        let all = &self.samples[first..];
        let data = all[27..].iter().enumerate().filter(|(k, _)| k % 9 != 8);
        ([all[8], all[17], all[26]], data.map(|(_, &t)| t).collect())
    }

    /// The master: sources and switches.
    fn sources(&self) -> String {
        let names = ["scl", "sda"].iter().zip(&self.lines);
        let lines = names.map(|(n, points)| {
            let points = points.iter().map(|(t, v)| format!("+ {t:.12e} {v}\n"));
            let points = points.collect::<String>();
            format!("Vp{n} p{n} 0 pwl(\n{points}+ )\nS{n} {n} 0 p{n} 0 drain\n")
        });
        lines.collect::<String>() + ".model drain sw(ron=20 roff=1g vt=0.5 vh=0.1)\n"
    }

    /// 10 A through 0.5 mOhm at 12 V, a monitor with the address pins `straps`, pull-up
    /// resistors and the master.
    fn netlist(&self, straps: &str, stop: f64) -> String {
        format!(
            "i2c\nV1 bus 0 12\nVS vs 0 {HIGH}\nRshunt bus load 0.5m\nI1 load 0 10\n\
             XU1 bus load bus vs 0 sda scl alert {straps} generic_power_monitor_20bit_i2c\n\
             R1 vs sda 2.2k\nR2 vs scl 2.2k\nR3 vs alert 10k\n{}.tran 1u {stop:e} 0 100u\n.end\n",
            self.sources()
        )
    }
}

/// The levels of SDA at `times`, MSB first.
fn sda_bits(csv: &Table, times: &[f64]) -> u64 {
    times.iter().fold(0, |word, &t| {
        let v = csv.at("v(sda)", t);
        assert!(!(0.2..HIGH - 0.2).contains(&v), "no level at {t}: {v} V");
        word << 1 | u64::from(v > 0.5 * HIGH)
    })
}

/// Run `text`: standard error and the CSV.
fn run(text: &str) -> (String, Table) {
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", text);
    let csv = dir.write("n.csv", "");
    let r = cli(&["run", &file, "--library", LIBRARY, "-o", &csv]);
    assert_eq!(r.code, 0, "{}", r.err);
    let table = std::fs::read_to_string(&csv).expect("result");
    (r.err, Table::parse(&table))
}

fn simulation(text: &str) -> Simulation {
    let deck = read_spice_text(text, ".", "n.cir", &ReadOptions::default());
    let net = flatten_with_parts(&deck, &FlattenOptions::default());
    let library = PartLibrary::load(&[LIBRARY]).expect("library");
    build_simulation_with_parts(&net, &library, &ImportOptions::default()).expect("simulation")
}

/// Content of `register` at the end of `text`.
fn register(text: &str, register: u8) -> Option<u64> {
    let sim = simulation(text);
    let mut t = Transient::new();
    t.start(&sim.circuit, &sim.settings).expect("start");
    t.advance_to(sim.settings.stop).expect("run");
    t.power_monitor("xu1").expect("monitor").peek(register)
}

#[test]
fn c6_current_with_shunt_cal() {
    let mut m = Master::new(400e3);
    m.write(1e-6, SHUNT_CAL, 200);
    let (acks, bits) = m.read(5e-3, 0x40, CURRENT, 3);
    let (err, csv) = run(&m.netlist("0 0", 5.2e-3));
    assert_eq!(err, "");
    assert_eq!(sda_bits(&csv, &acks), 0);
    // CURRENT_LSB = 2^-15 A, 20 of 24 bits.
    let amps = (sda_bits(&csv, &bits) >> 4) as f64 / 32_768.0;
    assert!((amps / 10.0 - 1.0).abs() <= 5e-3, "{amps} A");
}

#[test]
fn c11_acknowledge_and_bytes_of_the_right_address() {
    // Standard and fast mode.
    for clock in [100e3, 400e3] {
        let mut m = Master::new(clock);
        let (acks, bits) = m.read(1e-6, 0x40, DEVICE_ID, 2);
        let nack = m.samples[m.samples.len() - 1];
        let (err, csv) = run(&m.netlist("0 0", 1e-6 + 60.0 / clock));
        assert_eq!(err, "");
        assert_eq!(sda_bits(&csv, &acks), 0, "3 times ACK");
        assert_eq!(sda_bits(&csv, &bits), 0x2281);
        assert_eq!(sda_bits(&csv, &[nack]), 1, "the master gives no ACK");
    }
}

#[test]
fn c12_no_acknowledge_for_another_address() {
    let mut m = Master::new(400e3);
    let (acks, bits) = m.read(1e-6, 0x41, DEVICE_ID, 2);
    let text = m.netlist("0 0", 160e-6);
    let (err, csv) = run(&text);
    assert_eq!(err, "");
    assert_eq!(sda_bits(&csv, &acks), 0b111, "SDA stays high");
    assert_eq!(sda_bits(&csv, &bits), 0xFFFF);
}

#[test]
fn address_pins_at_gnd_vs_sda_and_scl() {
    let wires = ["0", "vs", "sda", "scl"];
    for (k, wire) in wires.iter().enumerate() {
        // A0 at `wire`; A1 at the next one.
        let other = (k + 1) % 4;
        let own = 0x40 | (other << 2 | k) as u8;
        let mut m = Master::new(400e3);
        let (good, bits) = m.read(1e-6, own, DEVICE_ID, 2);
        let (bad, _) = m.read(200e-6, own ^ 1, DEVICE_ID, 2);
        let straps = format!("{wire} {}", wires[other]);
        let (err, csv) = run(&m.netlist(&straps, 400e-6));
        assert_eq!(err, "", "{straps}");
        assert_eq!((sda_bits(&csv, &good), sda_bits(&csv, &bad)), (0, 7));
        assert_eq!(sda_bits(&csv, &bits), 0x2281, "{straps}");
    }
}

#[test]
fn two_monitors_on_one_bus() {
    let mut m = Master::new(400e3);
    let (first, low) = m.read(5e-3, 0x40, 0x05, 3);
    let (second, high) = m.read(5.3e-3, 0x4F, 0x05, 3);
    let more = "XU2 bus load five vs 0 sda scl alert scl scl generic_power_monitor_20bit_i2c\n\
                V5 five 0 5\n.end\n";
    let (err, csv) = run(&m.netlist("0 0", 5.6e-3).replace(".end\n", more));
    assert_eq!(err, "");
    assert_eq!((sda_bits(&csv, &first), sda_bits(&csv, &second)), (0, 0));
    // VBUS: 195.3125 uV per count.
    assert_eq!(sda_bits(&csv, &low) >> 4, 61_440);
    assert_eq!(sda_bits(&csv, &high) >> 4, 25_600);
}

#[test]
fn c13_hold_time_violated() {
    // SDA falls for the last bit of the pointer 02h, 5 ns or 50 ns after SCL fell.
    let read = |change: f64| {
        let mut m = Master::new(400e3);
        m.read(1e-6, 0x40, DEVICE_ID, 2);
        m.start(200e-6);
        m.send(0x80);
        (0..7).for_each(|k| m.clock(k == 6));
        let place = m.t;
        let usual = std::mem::replace(&mut m.change, change);
        m.clock(false);
        m.change = usual;
        m.clock(true);
        let ack = m.samples[m.samples.len() - 1];
        m.stop();
        // A read without a new pointer.
        m.start(300e-6);
        m.send(0x81);
        let first = m.samples.len();
        (0..2).for_each(|k| m.send(if k == 0 { 0xFF } else { 0 }));
        let bits = m.samples[first..first + 8].to_vec();
        m.stop();
        let (err, csv) = run(&m.netlist("0 0", 400e-6));
        (err, sda_bits(&csv, &[ack]), sda_bits(&csv, &bits), place)
    };
    // SHUNT_CAL is 1000h, DEVICE_ID is 2281h.
    let (err, nack, msb, _) = read(50e-9);
    assert_eq!((err.as_str(), nack, msb), ("", 0, 0x10));
    let (err, nack, msb, place) = read(5e-9);
    assert_eq!((nack, msb), (1, 0x22), "no ACK, pointer unchanged");
    let start = "notice: xu1: I2C timing violation at ";
    let rest = err.strip_prefix(start).expect("notice");
    let (t, what) = rest.split_once(" s (data hold time ").expect("time");
    let t: f64 = t.parse().expect("number");
    assert!((t - place).abs() < 20e-9, "{t} {place}");
    let value = what.strip_suffix(" s below minimum 1e-08 s)\n");
    let value: f64 = value.expect(what).parse().expect("number");
    assert!(value > 1e-9 && value < 9e-9, "{value}");
}

#[test]
fn clock_of_1_mhz_needs_fast_plus() {
    let mut m = Master::new(1e6);
    let (acks, bits) = m.read(1e-6, 0x40, DEVICE_ID, 2);
    m.read(100e-6, 0x40, DEVICE_ID, 2);
    let text = m.netlist("0 0", 200e-6);
    let (err, csv) = run(&text);
    let start = "notice: xu1: I2C timing violation at ";
    assert!(err.starts_with(start), "{err}");
    let (_, low) = err.split_once(" s (SCL low time ").expect("limit");
    let (low, _) = low.split_once(' ').expect("value");
    let low: f64 = low.parse().expect("number");
    assert!((low - 0.6e-6).abs() < 5e-9, "{low}");
    assert!(err.ends_with(" s below minimum 1.3e-06 s)\n"), "{err}");
    assert_eq!(err.lines().count(), 1, "once per limit");
    assert_eq!(sda_bits(&csv, &acks), 7);
    let (err, csv) = run(&text.replace("20bit_i2c\n", "20bit_i2c fast_plus=1\n"));
    assert_eq!(err, "");
    assert_eq!(sda_bits(&csv, &acks), 0);
    assert_eq!(sda_bits(&csv, &bits), 0x2281);
}

#[test]
fn c14_c15_alert_of_the_bus_limit() {
    let mut m = Master::new(400e3);
    // 11 V: 3520 counts of 3.125 mV.
    let end = m.write(1e-6, BOVL, 3520);
    let text = m.netlist("0 0", 10e-3);
    let alert = |text: &str, t: f64| run(text).1.at("v(alert)", t);
    // One sequence of conversions: 3 times 1052 us.
    assert!(alert(&text, end) > 3.2);
    assert!(alert(&text, 3.2e-3) < 0.05, "12 V");
    let low = text.replace("V1 bus 0 12", "V1 bus 0 10");
    for t in [3.2e-3, 6.4e-3, 10e-3] {
        assert!(alert(&low, t) > 3.2, "10 V, {t}");
    }
}

#[test]
fn alert_latch_polarity_and_conversion_ready() {
    // Bus and shunt, 50 us each, continuous.
    let fast = |diag: u16, limit: u16| {
        let mut m = Master::new(400e3);
        m.write(1e-6, BOVL, limit);
        m.write(150e-6, DIAG_ALRT, diag);
        m.write(300e-6, ADC_CONFIG, 0xB000);
        m
    };
    let level = |csv: &Table, t: f64| csv.at("v(alert)", t) > 0.5 * HIGH;
    // APOL: high while the limit is broken, low else.
    for (limit, active) in [(3520, true), (4480, false)] {
        let (err, csv) = run(&fast(1 << 12, limit).netlist("0 0", 1e-3));
        assert_eq!(err, "");
        assert_eq!(level(&csv, 0.9e-3), active, "{limit}");
    }
    // CNVR: low from the end of the first sequence to the read of DIAG_ALRT.
    let mut m = fast(CNVR, 0x7FFF);
    // One more, triggered.
    m.write(500e-6, ADC_CONFIG, 0x3000);
    m.read(1e-3, 0x40, DIAG_ALRT, 2);
    let done = m.t + 5e-6;
    let (err, csv) = run(&m.netlist("0 0", 1.3e-3));
    assert_eq!(err, "");
    assert!(!level(&csv, 0.99e-3) && level(&csv, done));
    // ALATCH: the limit is broken no more, ALERT stays low up to the read.
    let mut m = fast(1 << 15, 3520);
    m.write(500e-6, BOVL, 4480);
    m.read(1e-3, 0x40, DIAG_ALRT, 2);
    let done = m.t + 5e-6;
    let text = m.netlist("0 0", 1.3e-3);
    let (err, csv) = run(&text);
    assert_eq!(err, "");
    assert!(!level(&csv, 0.99e-3) && level(&csv, done));
    // Without the latch it is high again before.
    let mut m = fast(0, 3520);
    m.write(500e-6, BOVL, 4480);
    let (_, csv) = run(&m.netlist("0 0", 1.3e-3));
    assert!(!level(&csv, 0.5e-3) && level(&csv, 0.99e-3));
}

#[test]
fn slow_edges_of_a_loaded_bus() {
    // 2.2 kOhm and 100 pF: 220 ns.
    let mut m = Master::new(400e3);
    m.write(1e-6, SHUNT_CAL, 200);
    let (acks, bits) = m.read(5e-3, 0x40, SHUNT_CAL, 2);
    let more = "C1 sda 0 100p\nC2 scl 0 100p\n.end\n";
    let (err, csv) = run(&m.netlist("0 0", 5.2e-3).replace(".end\n", more));
    assert_eq!(err, "");
    let late = |times: &[f64]| times.iter().map(|t| t + 0.2e-6).collect::<Vec<_>>();
    assert_eq!(sda_bits(&csv, &late(&acks)), 0);
    assert_eq!(sda_bits(&csv, &late(&bits)), 200);
}

/// The peak that empties a capacitor of the bus is no damage, a pull-up resistor that is too small is.
#[test]
fn current_of_sda_that_lasts() {
    let mut m = Master::new(100e3);
    m.read(1e-6, 0x40, DEVICE_ID, 2);
    let text = m.netlist("0 0", 200e-6);
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", &text.replace("R1 vs sda 2.2k", "R1 vs sda 200"));
    let r = cli(&["run", &file, "--library", LIBRARY, "--record", "none"]);
    assert_eq!(r.code, 3, "{}", r.err);
    let want = "xu1 (generic_power_monitor_20bit_i2c): damage: sda_current: 0.0132";
    assert!(r.err.contains(want), "{}", r.err);
    let more = "C1 sda 0 550p\n.end\n";
    assert_eq!(run(&text.replace(".end\n", more)).0, "");
}

#[test]
fn a_write_that_is_cut_changes_nothing() {
    let mut m = Master::new(400e3);
    m.start(1e-6);
    for byte in [0x80, SHUNT_CAL, 0x55] {
        m.send(byte);
    }
    m.stop();
    assert_eq!(register(&m.netlist("0 0", 120e-6), SHUNT_CAL), Some(0x1000));
    m.write(150e-6, SHUNT_CAL, 200);
    assert_eq!(register(&m.netlist("0 0", 300e-6), SHUNT_CAL), Some(200));
}

#[test]
fn a_snapshot_inside_a_read_and_fixed_steps() {
    let mut m = Master::new(400e3);
    let (_, bits) = m.read(1e-6, 0x40, DEVICE_ID, 2);
    let sim = simulation(&m.netlist("0 0", 130e-6));
    for adaptive in [true, false] {
        let max_step = if adaptive { 100e-6 } else { 50e-9 };
        let settings = Settings {
            adaptive,
            max_step,
            ..sim.settings.clone()
        };
        let mut t = Transient::new();
        t.start(&sim.circuit, &settings).expect("start");
        let read = |t: &mut Transient<'_>| {
            t.advance_to(130e-6).expect("run");
            let r = t.result().expect("result");
            let sda = r.nodes.iter().position(|n| n == "sda").expect("sda");
            bits.iter().fold(0_u64, |word, &at| {
                let k = r.samples.partition_point(|s| s.time <= at);
                word << 1 | u64::from(r.samples[k - 1].volts[sda] > 1.65)
            })
        };
        t.advance_to(bits[5] + 0.7e-6).expect("run");
        let saved = t.snapshot().expect("snapshot");
        assert_eq!(read(&mut t), 0x2281, "adaptive: {adaptive}");
        t.restore(&saved).expect("restore");
        assert_eq!(read(&mut t), 0x2281, "adaptive: {adaptive}");
    }
}

/// The clock comes from `SIN` or a B source, whatever the largest step (as LoHuWiKa#279).
#[test]
fn clocks_without_corners() {
    let clock = 200e3;
    let period = 1.0 / clock;
    // SCL is low in the second half of each period; the address 40h, read, from period 1 on.
    let sine = "Vk k 0 SIN(0 1 200k)\n";
    let behaviour = "Bk k 0 V=sin(6.283185307179586*200k*time)\n";
    // SDA of the master: START at 1.25 periods, SDA changes at 0.6 periods.
    let word = 0x81_u8;
    let mut points = vec![(0.0, 0.0), (1.25, 0.0), (1.251, 1.0)];
    for k in 0..8 {
        let pull = f64::from(u8::from(word >> (7 - k) & 1 == 0));
        let last = points[points.len() - 1].1;
        let t = f64::from(k) + 1.6;
        points.extend([(t, last), (t + 0.001, pull)]);
    }
    points.extend([(9.6, 0.0), (9.601, 0.0)]);
    let points = points.iter().map(|(t, v)| format!("{:e} {v} ", t * period));
    let points = points.collect::<String>();
    // Before the START and in the 9 bits that follow. CONFIG is 0: ACK, then zeros.
    let samples: Vec<f64> = (2..18).map(|k| (f64::from(k) + 0.25) * period).collect();
    for source in [sine, behaviour] {
        for step in [0.31, 1.0, 2.7, 30.0] {
            let text = format!(
                "sine\nVS vs 0 {HIGH}\nXU1 vs vs vs vs 0 sda scl alert 0 0 \
                 generic_power_monitor_20bit_i2c\nR1 vs sda 2.2k\nR2 vs scl 2.2k\n{source}\
                 Sc scl 0 0 k drain\nVd d 0 PWL({points})\nSd sda 0 d 0 drain\n\
                 .model drain sw(ron=20 roff=1g vt=0.1 vh=0.02)\n\
                 .tran 1u {:e} 0 {:e}\n.end\n",
                18.0 * period,
                step * period
            );
            let (err, csv) = run(&text);
            assert_eq!(err, "", "{source}{step}");
            let got = sda_bits(&csv, &samples);
            assert_eq!(got, 0x8100, "{source}{step} periods");
        }
    }
}

#[test]
fn notice_for_a_clock_that_is_too_fast_to_follow() {
    let text = "fast\nVS vs 0 3.3\nXU1 vs vs vs vs 0 sda scl alert 0 0 \
                generic_power_monitor_20bit_i2c\nR1 vs sda 2.2k\nR2 vs scl 2.2k\n\
                Vk k 0 SIN(0 1 5meg)\nSc scl 0 0 k drain\n\
                .model drain sw(ron=20 roff=1g vt=0.1 vh=0.02)\n.tran 1u 10u\n.end\n";
    let want = "notice: xu1: I2C pulses can be missed: a source at SCL changes faster than \
                8e+05 Hz at 0 s\n";
    assert_eq!(run(text).0, want);
}

#[test]
fn c16_c17_example_with_its_check_and_a_wrong_one() {
    let folder = format!("{ROOT}/examples/ina228-shunt");
    let text = std::fs::read_to_string(format!("{folder}/circuit.cir")).expect("example");
    let master = std::fs::read_to_string(format!("{folder}/i2c_master.inc")).expect("master");
    let mut dir = Scratch::new();
    dir.write("i2c_master.inc", &master);
    let check = |dir: &mut Scratch, text: &str| {
        let file = dir.write("circuit.cir", text);
        let r = cli(&["run", &file, "--library", LIBRARY, "--record", "none"]);
        let count = |what: &str| r.err.matches(what).count();
        (r.code, count("PASS"), count("FAIL"), r.err)
    };
    let (code, pass, _, err) = check(&mut dir, &text);
    assert_eq!((code, pass), (0, 3), "{err}");
    // 9 A +- 0.5 %
    let wrong = text.replace("min=9.95 max=10.05", "min=8.955 max=9.045");
    let (code, _, fail, err) = check(&mut dir, &wrong);
    assert_eq!((code, fail), (3, 3), "{err}");
    assert!(err.ends_with("error E1001: 3 of 3 checks failed\n"));
    // Another address: nobody answers.
    let other = text.replace("alert 0 0 generic", "alert vs 0 generic");
    assert_ne!(other, text);
    let (code, _, fail, err) = check(&mut dir, &other);
    assert_eq!((code, fail), (3, 3), "{err}");
}

#[test]
fn pins_the_engine_refuses() {
    let mut c = Circuit::new();
    let pins = I2cPins {
        scl: "scl",
        sda: "sda",
        address: ["0", "0"],
        low: 0.4,
        high: 1.2,
        timing: I2cTiming::FAST,
        ohms: 50.0,
    };
    let e = c.power_monitor_i2c("u1", &pins).expect_err("no monitor");
    assert_eq!(e.message(), "no power monitor 'u1'");
    c.power_monitor("u1", ["a", "b"], ["a", "0"], [0, 0])
        .expect("monitor");
    let levels = I2cPins { low: 1.2, ..pins };
    let e = c.power_monitor_i2c("u1", &levels).expect_err("levels");
    let want = "I2C input levels must be finite, the low one below the high one";
    assert_eq!(e.message(), want);
    let hold = I2cTiming {
        data_hold: 200e-9,
        ..I2cTiming::FAST
    };
    for bad in [
        I2cPins { ohms: 0.0, ..pins },
        I2cPins {
            timing: hold,
            ..pins
        },
    ] {
        let e = c.power_monitor_i2c("u1", &bad).expect_err("value");
        let want = "I2C times, clock and output resistance must be positive and finite, the \
                    output delay not below the data hold time";
        assert_eq!(e.message(), want);
    }
    assert_eq!(c.devices(), 0, "nothing added");
    c.power_monitor_i2c("u1", &pins).expect("i2c");
    let e = c.power_monitor_i2c("u1", &pins).expect_err("twice");
    assert_eq!(e.message(), "power monitor 'u1' has I2C already");
    let spi = SpiPins {
        cs: "cs",
        sclk: "sclk",
        sdi: "sdi",
        sdo: "sdo",
        supply: "a",
        low: 0.4,
        high: 1.2,
        max_clock: 10e6,
        ohms: 30.0,
    };
    let e = c.power_monitor_spi("u1", &spi).expect_err("two buses");
    assert_eq!(e.message(), "power monitor 'u1' has I2C already");
}
