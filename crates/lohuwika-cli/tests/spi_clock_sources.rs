// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! LoHuWiKa#279: SPI clocks from sources without corners (`SIN`, B sources of the time). The
//! known answer is DEVICE_ID = 2291h, whatever the largest step.

use crate::part_file;
use crate::support;

use part_file::FewParts;
use support::{cli, Scratch, Table};

const LIBRARY: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library");
const DEVICE_ID: u64 = 0x2291;

/// Supply, shunt, part and the resistors at its outputs.
const PART: &str = "sine clock\nV1 bus 0 12\nVS vs 0 3.3\nRshunt bus load 0.5m\nI1 load 0 10\n\
                    XU1 bus load bus vs 0 cs sclk sdi sdo alert generic_power_monitor_20bit_spi\n\
                    R1 vs sdo 100k\nR2 sdo 0 100k\nR3 vs alert 10k\n";

/// Run `text`: standard error and the bits of SDO at `first + k * period`.
fn read(text: &str, first: f64, period: f64) -> (String, u64) {
    read_with(LIBRARY, text, first, period)
}

/// The same with the library folder `library`.
fn read_with(library: &str, text: &str, first: f64, period: f64) -> (String, u64) {
    let mut dir = Scratch::new();
    let file = dir.write("n.cir", text);
    let csv = dir.write("n.csv", "");
    let r = cli(&["run", &file, "--library", library, "-o", &csv]);
    assert_eq!(r.code, 0, "{}\n{text}", r.err);
    let csv = Table::parse(&std::fs::read_to_string(&csv).expect("result"));
    let word = (0..24).fold(0, |word, k| {
        let v = csv.at("v(sdo)", first + f64::from(k) * period);
        word << 1 | u64::from(v > 1.65)
    });
    (r.err, word)
}

/// Master that reads DEVICE_ID with a sine clock of `freq` Hz.
struct Master {
    freq: f64,
    /// Angle in degrees at which the sine starts, 1 us after the start.
    phase: f64,
}

impl Master {
    fn period(&self) -> f64 {
        1.0 / self.freq
    }

    /// The first lowest point of the clock.
    fn low(&self) -> f64 {
        1e-6 - (self.phase + 90.0) / 360.0 * self.period()
    }

    /// The clock net and the source that sets it, as `SIN` and as B source.
    fn clocks(&self) -> [String; 2] {
        let Self { freq, phase } = self;
        [
            format!("Vk sclk 0 SIN(1.65 1.65 {freq:e} 1u 0 {phase})\n"),
            format!(
                "Bk sclk 0 V=1.65+1.65*sin(6.283185307179586*({freq:e}*max(time-1u,0)+{phase}/360))\n"
            ),
        ]
    }

    /// The netlist with the lines `clock` and the largest step `step`.
    fn netlist(&self, clock: &str, step: f64) -> String {
        let (low, t) = (self.low(), self.period());
        let [a, b, c] = [6.01, 7.01, 8.01].map(|k| low + k * t);
        let stop = low + 25.0 * t;
        format!(
            "{PART}Vcs cs 0 PWL(0 3.3 0.9u 3.3 0.91u 0)\n{clock}\
             B2 sdi 0 V=(time<{a:e}||(time>{b:e}&&time<{c:e}))?3.3:0\n\
             .tran 1u {stop:e} 0 {step:e}\n.end\n"
        )
    }

    fn read(&self, clock: &str, step: f64) -> (String, u64) {
        self.read_with(LIBRARY, clock, step)
    }

    fn read_with(&self, library: &str, clock: &str, step: f64) -> (String, u64) {
        let first = self.low() + 0.7 * self.period();
        read_with(library, &self.netlist(clock, step), first, self.period())
    }
}

/// The netlist of the ticket.
#[test]
fn t279_c1_three_largest_steps() {
    let m = Master {
        freq: 1e6,
        phase: -90.0,
    };
    for clock in m.clocks() {
        for tran in [".tran 1u 26u", ".tran 1u 26u 0 300n", ".tran 10n 26u"] {
            let text = m.netlist(&clock, 1e-6);
            let start = text.find(".tran").expect("analysis");
            let text = format!("{}{tran}\n.end\n", &text[..start]);
            let got = read(&text, 1.7e-6, 1e-6);
            assert_eq!(got, (String::new(), DEVICE_ID), "{clock}{tran}");
        }
    }
}

/// CS is low for 30 us in the middle of one largest step. SDI is always 1: address 3Fh, read.
#[test]
fn t279_c1_chip_select_without_corners() {
    let text = format!(
        "{PART}Bcs cs 0 V=abs(time-95.02u)<15u?0:3.3\nVk sclk 0 SIN(1.65 1.65 1meg 0 0 -90)\n\
         Rd vs sdi 1\n.tran 1u 200u 0 200u\n.end\n"
    );
    assert_eq!(read(&text, 80.7e-6, 1e-6), (String::new(), DEVICE_ID));
}

/// Sources that cannot be followed: one notice, with the pin and the limit.
#[test]
fn t279_c2_notice_for_a_source_that_is_too_fast() {
    let m = Master {
        freq: 1e6,
        phase: -90.0,
    };
    let sine = "Vk osc 0 SIN(1.65 1.65 30meg 1u 0 -90)\nRk osc sclk 1k\n";
    let (err, _) = m.read(sine, 1e-6);
    let want = "notice: xu1: SPI pulses can be missed: a source at SCLK changes faster than \
                2e+07 Hz at 1e-06 s\n";
    assert_eq!(err, want);
    // B sources, also with the frequency of the looks at them.
    for freq in ["30meg", "80meg", "1g"] {
        let b = format!("Bk sclk 0 V=1.65+1.65*sin(6.283185307179586*{freq}*time)\n");
        let (err, _) = m.read(&b, 1e-6);
        let text = "notice: xu1: SPI pulses can be missed: a source at SCLK changes faster than";
        assert_eq!(err.matches(text).count(), 1, "{err}");
    }
}

/// A `SIN` at the pin itself is followed at any frequency and keeps the notice of 099.
#[test]
fn t279_c2_clock_above_the_maximum_is_decoded() {
    let m = Master {
        freq: 25e6,
        phase: -90.0,
    };
    let (err, id) = m.read(&m.clocks()[0], 1e-6);
    assert_eq!(id, DEVICE_ID);
    let clock = "notice: xu1: SPI clock 2.5e+07 Hz above maximum 1e+07 Hz at ";
    assert!(err.starts_with(clock), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
}

/// Sweeps.
mod speed_medium {
    use super::*;

    /// The library of the sweeps, after a run that gives the same with the shipped one.
    fn only_the_monitor() -> FewParts {
        let library = FewParts::new(&["generic_power_monitor_20bit_spi.toml"]);
        let m = Master {
            freq: 1e6,
            phase: -90.0,
        };
        let text = m.netlist(&m.clocks()[0], 0.31 * m.period());
        // `run` adds a title and the end.
        let body = text.strip_prefix("sine clock\n");
        let body = body.and_then(|b| b.strip_suffix(".end\n"));
        assert_eq!(library.run(body.expect("netlist")).code, 0);
        library
    }

    #[test]
    fn t279_c1_frequencies_steps_and_phases() {
        let monitor = only_the_monitor();
        let library = monitor.folder();
        for freq in [1e5, 1e6, 1e7] {
            for phase in [-90.0, -125.0, -60.0] {
                let m = Master { freq, phase };
                for clock in m.clocks() {
                    for part in [0.03, 0.31, 0.5, 1.0, 2.7, 30.0] {
                        let got = m.read_with(&library, &clock, part * m.period());
                        assert_eq!(got, (String::new(), DEVICE_ID), "{part} periods, {clock}");
                    }
                }
            }
        }
    }

    /// The source is not at the pin: a filter that delays it by an eighth of a period and a
    /// comparator, a current source, a transformed copy.
    #[test]
    fn t279_c1_clock_behind_other_parts() {
        let monitor = only_the_monitor();
        let library = monitor.folder();
        for freq in [1e5, 1e6, 5e6] {
            let m = Master { freq, phase: -90.0 };
            let farad = 1.0 / (std::f64::consts::TAU * freq * 1e3);
            for source in m.clocks() {
                let source = source.replace("sclk", "osc");
                let clocks = [
                    format!("{source}Rf osc f 1k\nCf f 0 {farad:e}\nBc sclk 0 V=V(f)>1.65?3.3:0\n"),
                    format!("{source}G1 0 sclk osc 0 1m\nRg sclk 0 1k\n"),
                    format!("{source}E1 inv 0 osc 0 -1\nE2 sclk 0 inv 0 -1\n"),
                ];
                for clock in clocks {
                    for part in [0.31, 1.0, 2.7, 30.0] {
                        let got = m.read_with(&library, &clock, part * m.period());
                        assert_eq!(got, (String::new(), DEVICE_ID), "{part} periods, {clock}");
                    }
                }
            }
        }
    }
}
