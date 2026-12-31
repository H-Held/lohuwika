// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#099: `generic_power_monitor_20bit_spi`, read and written by an SPI master made of
//! voltage sources. The frames are built by hand from section 7.5.1 of the data sheet SLYS023A.

use crate::support;

use lohuwika_core::power_monitor::{BOVL, CURRENT, DEVICE_ID, DIAG_ALRT, SHUNT_CAL};
use lohuwika_core::sim::circuit::{Circuit, Settings, SpiPins, Transient};
use lohuwika_spice::import::{ImportOptions, Simulation};
use lohuwika_spice::netlist::{flatten_with_parts, read_spice_text, FlattenOptions, ReadOptions};
use lohuwika_spice::parts::{build_simulation_with_parts, PartLibrary};
use support::{cli, Scratch, Table, ROOT};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
/// Level of a 1 and length of an edge.
const HIGH: f64 = 3.3;
const EDGE: f64 = 5e-9;
/// Frames: DEVICE_ID and CURRENT, read; SHUNT_CAL = 200, write.
const READ_ID: (u64, u32) = (0xFD << 16, 24);
const READ_CURRENT: (u64, u32) = (0x1D << 24, 32);
const WRITE_CAL: (u64, u32) = (0x08 << 16 | 200, 24);

/// Voltages of an SPI master in mode 1, as corners of straight lines.
struct Master {
    /// CS, SCLK, SDI.
    lines: [Vec<(f64, f64)>; 3],
    /// Falling edges of SCLK per frame: the master samples SDO there.
    samples: Vec<Vec<f64>>,
    clock: f64,
}

impl Master {
    fn new(clock: f64) -> Self {
        Self {
            lines: [HIGH, 0.0, 0.0].map(|v| vec![(0.0, v)]),
            samples: Vec::new(),
            clock,
        }
    }

    fn go(&mut self, line: usize, t: f64, v: f64) {
        let points = &mut self.lines[line];
        let old = points[points.len() - 1].1;
        if v != old {
            points.extend([(t, old), (t + EDGE, v)]);
        }
    }

    /// CS falls at `start`, `clocks` clocks of the frame `word` with `bits` bits follow. Returns
    /// the time at which CS rises.
    fn part(&mut self, start: f64, (word, bits): (u64, u32), clocks: u32) -> f64 {
        let period = 1.0 / self.clock;
        self.go(0, start, 0.0);
        let mut samples = Vec::new();
        for k in 0..clocks {
            let t = start + f64::from(k + 1) * period;
            self.go(1, t, HIGH);
            let bit = word >> (bits - 1 - k) & 1;
            self.go(2, t, HIGH * bit as f64);
            self.go(1, t + 0.5 * period, 0.0);
            samples.push(t + 0.5 * period);
        }
        self.samples.push(samples);
        let end = start + f64::from(clocks + 1) * period;
        self.go(0, end, HIGH);
        end
    }

    fn frame(&mut self, start: f64, frame: (u64, u32)) -> f64 {
        self.part(start, frame, frame.1)
    }

    /// The three voltage sources.
    fn sources(&self) -> String {
        let names = ["cs", "sclk", "sdi"].iter().zip(&self.lines);
        names
            .map(|(n, points)| {
                let points = points.iter().map(|(t, v)| format!("+ {t:.12e} {v}\n"));
                format!("V{n} {n} 0 pwl(\n{}+ )\n", points.collect::<String>())
            })
            .collect()
    }

    /// 10 A through 0.5 mOhm at 12 V, the master, and SDO at half the supply while nothing
    /// drives it.
    fn netlist(&self, stop: f64) -> String {
        format!(
            "spi\nV1 bus 0 12\nVS vs 0 {HIGH}\nRshunt bus load 0.5m\nI1 load 0 10\n\
             XU1 bus load bus vs 0 cs sclk sdi sdo alert generic_power_monitor_20bit_spi\n\
             R1 vs sdo 100k\nR2 sdo 0 100k\nR3 vs alert 10k\n{}.tran 1u {stop:e} 0 100u\n.end\n",
            self.sources()
        )
    }
}

/// The bits of SDO at `times`, MSB first.
fn sdo_bits(csv: &Table, times: &[f64]) -> u64 {
    times.iter().fold(0, |word, &t| {
        let v = csv.at("v(sdo)", t);
        assert!(!(0.1..HIGH - 0.1).contains(&v), "no level at {t}: {v} V");
        word << 1 | u64::from(v > 0.5 * HIGH)
    })
}

/// Run `text` with `options`: standard error and the CSV.
fn run(text: &str, options: &[&str]) -> (String, Table) {
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", text);
    let csv = dir.write("n.csv", "");
    let mut args = vec!["run", &file, "--library", LIBRARY, "-o", &csv];
    args.extend(options);
    let r = cli(&args);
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

/// CURRENT of a frame in ampere, with 2^-15 A per count.
fn amps(frame: u64) -> f64 {
    let raw = (frame & 0xFF_FFFF) as i64;
    ((raw - (raw >> 23 << 24)) >> 4) as f64 / 32_768.0
}

#[test]
fn c3_c4_device_id_over_spi() {
    let mut m = Master::new(1e6);
    m.frame(1e-6, READ_ID);
    let (err, csv) = run(&m.netlist(30e-6), &[]);
    assert_eq!(err, "");
    assert_eq!(sdo_bits(&csv, &m.samples[0]), 0x2291);
    let id = |part: &str| {
        let text = std::fs::read_to_string(format!("{LIBRARY}/parts/{part}.toml")).expect("part");
        let line = text.lines().find(|l| l.starts_with("device_id = "));
        line.expect("device ID").to_owned()
    };
    assert_eq!(id("generic_power_monitor_20bit_spi"), "device_id = 0x2291");
    // C4: the part of 098 has no bus pins yet (238), so its register is read directly.
    let text = "id\nV1 a 0 1\nXU1 a a a a 0 generic_power_monitor_20bit\n.tran 1u 1m\n.end\n";
    let sim = simulation(text);
    let mut t = Transient::new();
    t.start(&sim.circuit, &sim.settings).expect("start");
    let monitor = t.power_monitor("xu1").expect("monitor");
    assert_eq!(monitor.read(DEVICE_ID), Some(0x2281));
}

#[test]
fn c5_current_of_the_example() {
    let example = format!("{ROOT}/examples/ina229-shunt/circuit.cir");
    let mut dir = Scratch::new();
    let csv = dir.write("n.csv", "");
    let r = cli(&["run", &example, "--library", LIBRARY, "-o", &csv]);
    assert_eq!(r.code, 0, "{}", r.err);
    let csv = Table::parse(&std::fs::read_to_string(&csv).expect("result"));
    for start in [10e-3, 20e-3, 30e-3] {
        // Falling edges of a 1 MHz clock that starts 1 us after CS.
        let times: Vec<f64> = (0..32)
            .map(|k| start + 1.5e-6 + f64::from(k) * 1e-6)
            .collect();
        let read = amps(sdo_bits(&csv, &times));
        assert!((read / 10.0 - 1.0).abs() <= 5e-3, "{read} A");
    }
}

#[test]
fn c6_frame_cut_after_12_clocks() {
    // 12 clocks of a write, then 23 clocks: one is missing.
    let mut m = Master::new(1e6);
    let end = m.part(1e-6, WRITE_CAL, 12);
    let second = m.part(20e-6, WRITE_CAL, 23);
    let text = m.netlist(60e-6);
    let (err, csv) = run(&text, &[]);
    assert_eq!(err, "");
    for (t, want) in [
        (0.5e-6, 0.5 * HIGH),
        // Bit 12 of the old value 1000h.
        (end - 10e-9, HIGH),
        (end + 10e-9, 0.5 * HIGH),
        (second + 10e-9, 0.5 * HIGH),
    ] {
        let v = csv.at("v(sdo)", t);
        assert!((v - want).abs() < 1e-2, "{t}: {v} V, not {want} V");
    }
    let register = |text: &str| {
        let sim = simulation(text);
        let mut t = Transient::new();
        t.start(&sim.circuit, &sim.settings).expect("start");
        t.advance_to(60e-6).expect("run");
        let monitor = t.power_monitor("xu1").expect("monitor");
        monitor.read(SHUNT_CAL)
    };
    assert_eq!(register(&text), Some(0x1000), "value after reset");
    // All 24 clocks: the register changes.
    let mut m = Master::new(1e6);
    m.frame(1e-6, WRITE_CAL);
    assert_eq!(register(&m.netlist(60e-6)), Some(200));
}

#[test]
fn c7_clock_above_the_maximum() {
    let read = |clock: f64, options: &[&str], extra: &str| {
        let mut m = Master::new(clock);
        let next = m.frame(1e-6, READ_ID) + 1e-6;
        m.frame(next, READ_ID);
        let text = m.netlist(10e-6).replace(".end\n", extra);
        let (err, csv) = run(&text, options);
        let ids = m
            .samples
            .iter()
            .map(|s| sdo_bits(&csv, s))
            .collect::<Vec<_>>();
        assert_eq!(ids, [0x2291, 0x2291], "{clock} Hz");
        err
    };
    assert_eq!(read(10e6, &[], ".end\n"), "");
    // 15 MHz: the second rising edge is 2 periods after CS, and passes 1.2 V after 1.8 ns.
    let notice = "notice: xu1: SPI clock 1.5e+07 Hz above maximum 1e+07 Hz at 1.13515e-06 s\n";
    assert_eq!(read(15e6, &[], ".end\n"), notice, "once, and decoded");
    // Slower than the maximum by a little, and faster by a little.
    assert_eq!(read(9.9e6, &[], ".end\n"), "");
    assert!(read(10.1e6, &[], ".end\n").starts_with("notice: xu1: SPI clock 1.01e+07 Hz above"));
}

#[test]
fn the_notice_also_comes_without_rows_with_steps_and_in_tests() {
    let mut m = Master::new(15e6);
    m.frame(1e-6, READ_ID);
    let checked = ".meas tran top max v(sdo)\n.end\n";
    let text = m.netlist(4e-6).replace(".end\n", checked);
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", &text);
    let count = |args: &[&str]| {
        let r = cli(args);
        assert_eq!(r.code, 0, "{}{}", r.out, r.err);
        r.err
            .matches("notice: xu1: SPI clock 1.5e+07 Hz above maximum")
            .count()
    };
    let none = ["run", &file, "--library", LIBRARY, "--record", "none"];
    assert_eq!(count(&none), 1);
    let steps = text.replace("R1 vs sdo 100k", "R1 vs sdo {r}\n.param r=100k");
    let steps = steps.replace(".end\n", ".step param r list 100k 200k\n.end\n");
    let file = dir.write("steps.cir", &steps);
    let none = ["run", &file, "--library", LIBRARY, "--record", "none"];
    assert_eq!(count(&none), 2);
    let project = "netlist = \"n.cir\"\n[[tests]]\nname = \"id\"\n\
                   run = { analysis = \"tran\", stop = \"4 us\" }\n\
                   expect = [{ probe = \"v(vs)\", at = \"1 us\", min = \"3 V\" }]\n";
    let project = dir.write("n.lohuwika.toml", project);
    assert_eq!(count(&["test", &project, "--library", LIBRARY]), 1);
    // At the maximum: none.
    let mut m = Master::new(10e6);
    m.frame(1e-6, READ_ID);
    let file = dir.write("slow.cir", &m.netlist(5e-6).replace(".end\n", checked));
    let none = ["run", &file, "--library", LIBRARY, "--record", "none"];
    assert_eq!(count(&none), 0);
}

#[test]
fn master_in_mode_0_reads_shifted_data() {
    // CPHA 0: SDI is valid before the rising edge and changes 20 ns after the falling one. The
    // master samples just before the slave shifts.
    let mut m = Master::new(1e6);
    let (word, bits) = READ_ID;
    m.go(0, 1e-6, 0.0);
    let mut samples = Vec::new();
    for k in 0..bits {
        let t = 2e-6 + f64::from(k) * 1e-6;
        m.go(2, t - 480e-9, HIGH * (word >> (bits - 1 - k) & 1) as f64);
        m.go(1, t, HIGH);
        m.go(1, t + 0.5e-6, 0.0);
        samples.push(t);
    }
    m.go(0, 27e-6, HIGH);
    let (err, csv) = run(&m.netlist(30e-6), &[]);
    assert_eq!(err, "");
    assert_eq!(sdo_bits(&csv, &samples), 0x2291 >> 1);
}

#[test]
fn clock_through_a_resistor_and_a_capacitor() {
    // The crossings are no corners of a source: 1 kOhm and 100 pF.
    let mut m = Master::new(1e6);
    m.frame(1e-6, WRITE_CAL);
    m.frame(5e-3, READ_CURRENT);
    let text = m
        .netlist(5.1e-3)
        .replace("Vsclk sclk 0", "Rc in sclk 1k\nCc sclk 0 100p\nVsclk in 0");
    let (err, csv) = run(&text, &[]);
    assert_eq!(err, "");
    // SDO changes late too: sample at the end of the low phase.
    let late: Vec<f64> = m.samples[1].iter().map(|t| t + 0.4e-6).collect();
    let read = amps(sdo_bits(&csv, &late));
    assert!((read / 10.0 - 1.0).abs() <= 5e-3, "{read} A");
}

#[test]
fn alert_falls_at_the_end_of_the_conversion() {
    // BOVL = 3520 (11 V), then ADC_CONFIG = B000h: shunt and bus, 50 us each.
    let mut m = Master::new(10e6);
    m.frame(1e-6, (u64::from(BOVL) << 18 | 3520, 24));
    let end = m.frame(5e-6, (0x04 << 16 | 0xB000, 24));
    // The conversions start with the last falling edge of SCLK; the bus is the second.
    let written = m.samples[1][23];
    m.frame(200e-6, (u64::from(BOVL) << 18 | 4480, 24)); // 14 V
    let (err, csv) = run(&m.netlist(400e-6), &[]);
    assert_eq!(err, "");
    let high = |t: f64| csv.at("v(alert)", t) > 3.0;
    assert!(high(end) && high(written + 99.9e-6));
    assert!(csv.at("v(alert)", written + 100.1e-6) < 0.05);
    // The new limit counts from the end of the next bus conversion on.
    assert!(csv.at("v(alert)", written + 199.9e-6) < 0.05);
    assert!(high(written + 200.1e-6));
}

#[test]
fn a_snapshot_inside_a_frame() {
    let mut m = Master::new(1e6);
    m.frame(1e-6, READ_ID);
    let sim = simulation(&m.netlist(30e-6));
    for adaptive in [true, false] {
        let settings = Settings {
            adaptive,
            ..sim.settings.clone()
        };
        let settings = if adaptive {
            settings
        } else {
            Settings {
                max_step: 50e-9,
                ..settings
            }
        };
        let mut t = Transient::new();
        t.start(&sim.circuit, &settings).expect("start");
        let read = |t: &mut Transient<'_>| {
            t.advance_to(30e-6).expect("run");
            let r = t.result().expect("result");
            let sdo = r.nodes.iter().position(|n| n == "sdo").expect("sdo");
            m.samples[0].iter().fold(0_u64, |word, &at| {
                let k = r.samples.partition_point(|s| s.time <= at);
                word << 1 | u64::from(r.samples[k - 1].volts[sdo] > 1.65)
            })
        };
        t.advance_to(14.2e-6).expect("run");
        let saved = t.snapshot().expect("snapshot");
        assert_eq!(read(&mut t), 0x2291, "adaptive: {adaptive}");
        t.restore(&saved).expect("restore");
        assert_eq!(read(&mut t), 0x2291, "adaptive: {adaptive}");
    }
}

#[test]
fn c8_c9_example_with_its_check_and_a_wrong_one() {
    let folder = format!("{ROOT}/examples/ina229-shunt");
    let text = std::fs::read_to_string(format!("{folder}/circuit.cir")).expect("example");
    let master = std::fs::read_to_string(format!("{folder}/spi_master.inc")).expect("master");
    let mut dir = Scratch::new();
    dir.write("spi_master.inc", &master);
    let check = |dir: &mut Scratch, text: &str| {
        let file = dir.write("circuit.cir", text);
        cli(&["run", &file, "--library", LIBRARY, "--record", "none"])
    };
    let good = check(&mut dir, &text);
    assert_eq!(
        (good.code, good.err.matches("PASS").count()),
        (0, 3),
        "{}",
        good.err
    );
    // 9 A +- 0.5 %
    let wrong = text.replace("min=9.95 max=10.05", "min=8.955 max=9.045");
    let bad = check(&mut dir, &wrong);
    assert_eq!(
        (bad.code, bad.err.matches("FAIL").count()),
        (3, 3),
        "{}",
        bad.err
    );
    assert!(bad.err.ends_with("error E1001: 3 of 3 checks failed\n"));
}

#[test]
fn pins_the_engine_refuses() {
    let mut c = Circuit::new();
    let pins = SpiPins {
        cs: "cs",
        sclk: "sclk",
        sdi: "sdi",
        sdo: "sdo",
        supply: "vs",
        low: 0.4,
        high: 1.2,
        max_clock: 10e6,
        ohms: 30.0,
    };
    let e = c.power_monitor_spi("u1", &pins).expect_err("no monitor");
    assert_eq!(e.message(), "no power monitor 'u1'");
    let e = c
        .power_monitor_alert("u1", "alert", 100.0)
        .expect_err("no monitor");
    assert_eq!(e.message(), "no power monitor 'u1'");
    c.power_monitor("u1", ["a", "b"], ["a", "0"], [0, 0])
        .expect("monitor");
    let levels = SpiPins { low: 1.2, ..pins };
    let e = c.power_monitor_spi("u1", &levels).expect_err("levels");
    let want = "SPI input levels must be finite, the low one below the high one";
    assert_eq!(e.message(), want);
    for bad in [
        SpiPins { ohms: 0.0, ..pins },
        SpiPins {
            max_clock: f64::NAN,
            ..pins
        },
    ] {
        let e = c.power_monitor_spi("u1", &bad).expect_err("value");
        let want = "SPI clock and output resistance must be positive and finite";
        assert_eq!(e.message(), want);
    }
    let e = c.power_monitor_alert("u1", "alert", 0.0).expect_err("ohms");
    let want = "the resistance of ALERT must be positive and finite";
    assert_eq!(e.message(), want);
    assert_eq!(c.devices(), 0, "nothing added");
    c.power_monitor_spi("u1", &pins).expect("spi");
    c.power_monitor_alert("u1", "alert", 100.0).expect("alert");
    let e = c.power_monitor_spi("u1", &pins).expect_err("twice");
    assert_eq!(e.message(), "power monitor 'u1' has SPI already");
    let e = c
        .power_monitor_alert("u1", "alert", 100.0)
        .expect_err("twice");
    assert_eq!(e.message(), "power monitor 'u1' has ALERT already");
    // An instance with a value outside: error with the place of the instance.
    let m = Master::new(1e6);
    let text = m
        .netlist(1e-6)
        .replace("20bit_spi\n", "20bit_spi r_sdo=-1\n");
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", &text);
    let r = cli(&["run", &file, "--library", LIBRARY]);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("r_sdo"), "{}", r.err);
}

#[test]
fn flags_are_read_and_cleared_over_spi() {
    // DIAG_ALRT is read twice: CNVRF and MEMSTAT, then MEMSTAT only.
    let mut m = Master::new(10e6);
    let read = (u64::from(DIAG_ALRT) << 18 | 1 << 16, 24);
    m.frame(4e-3, read);
    m.frame(4.01e-3, read);
    let (err, csv) = run(&m.netlist(4.1e-3), &[]);
    assert_eq!(err, "");
    let words = [sdo_bits(&csv, &m.samples[0]), sdo_bits(&csv, &m.samples[1])];
    assert_eq!(words, [3, 1]);
    assert_eq!(CURRENT << 2 | 1, 0x1D, "command of READ_CURRENT");
}

/// LoHuWiKa#297: the capacitance of the bus takes more than 10 mA for some nanoseconds.
#[test]
fn bus_capacitance_is_no_damage() {
    let mut m = Master::new(1e6);
    m.frame(1e-6, READ_ID);
    let load = "VC sdo c 0\nC1 c 0 100p\nC2 alert 0 100p\n.tran";
    let (err, csv) = run(&m.netlist(30e-6).replace(".tran", load), &[]);
    assert_eq!(err, "");
    assert_eq!(sdo_bits(&csv, &m.samples[0]), 0x2291);
    let peak = csv.cols["i(vc)"]
        .iter()
        .fold(0.0_f64, |m, i| m.max(i.abs()));
    assert!(peak > 10e-3, "no peak above the limit: {peak} A");
}

/// LoHuWiKa#297, negative: a lasting current is still damage, in both directions.
#[test]
fn a_lasting_output_current_is_damage() {
    let mut m = Master::new(1e6);
    m.frame(1e-6, READ_ID);
    // 3.3 V over the load of 100 Ohm and the output resistance of 30 Ohm: 25.4 mA.
    for load in ["RL sdo 0 100", "RL vs sdo 100"] {
        let mut dir = Scratch::new();
        let text = m.netlist(30e-6).replace(".tran", &format!("{load}\n.tran"));
        let file = dir.write("n.cir", &text);
        let r = cli(&["run", &file, "--library", LIBRARY]);
        let want = "error E1470: xu1 (generic_power_monitor_20bit_spi): damage: sdo_current: 0.025";
        assert!(
            r.code == 3 && r.err.starts_with(want),
            "{load}: {} {}",
            r.code,
            r.err
        );
        assert!(
            r.err.contains(" A above max 0.01 A, first at "),
            "{}",
            r.err
        );
    }
}
