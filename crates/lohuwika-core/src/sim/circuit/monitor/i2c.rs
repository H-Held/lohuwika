// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Pins SCL, SDA, A0 and A1 of a power monitor (LoHuWiKa#238).

use super::super::describe::format_g;
use super::super::transient::v_at;
use super::super::{positive, Circuit};
use super::Levels;
use crate::error::{invalid, Result};
use crate::power_monitor::i2c::{I2cSlave, I2cTiming, Limit, Line, Violation};
use crate::power_monitor::PowerMonitor;

/// I²C pins of a power monitor for [`Circuit::power_monitor_i2c`]. Voltages are against the GND
/// node of the monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I2cPins<'a> {
    pub scl: &'a str,
    pub sda: &'a str,
    /// A0 and A1.
    pub address: [&'a str; 2],
    /// Highest input voltage of a 0 in V. Between `low` and `high` an input keeps its level.
    pub low: f64,
    /// Lowest input voltage of a 1 in V.
    pub high: f64,
    pub timing: I2cTiming,
    /// Resistance from SDA to GND in Ohm while the monitor pulls it low.
    pub ohms: f64,
}

/// [`I2cPins`] in a circuit.
#[derive(Debug, Clone)]
pub(crate) struct I2cAt {
    /// SCL, SDA, A0, A1.
    pub(super) inputs: [usize; 4],
    pub(super) levels: Levels,
    pub(super) timing: I2cTiming,
    /// Device: switch from SDA to GND.
    pub(super) driver: usize,
}

/// I²C side of one power monitor during a run.
#[derive(Debug, Clone)]
pub(crate) struct State {
    pub(super) slave: I2cSlave,
    /// Logic levels of the inputs, `None` before the first point.
    pub(super) levels: Option<[bool; 4]>,
    /// Time and voltages of SCL and SDA at the last point.
    last: (f64, [f64; 2]),
    /// Limits with a notice, one bit each.
    told: u16,
}

impl State {
    pub(super) fn new(at: &I2cAt) -> Self {
        Self {
            slave: I2cSlave::new(at.timing),
            levels: None,
            last: (0.0, [0.0; 2]),
            told: 0,
        }
    }

    /// The accepted point at `t` with the solution `x`.
    pub(super) fn input(
        &mut self,
        (name, ground, at): (&str, usize, &I2cAt),
        monitor: &mut PowerMonitor,
        (t, x): (f64, &[f64]),
        notices: &mut Vec<String>,
    ) {
        let v = at.inputs.map(|n| v_at(x, n) - v_at(x, ground));
        let (t0, v0) = std::mem::replace(&mut self.last, (t, [v[0], v[1]]));
        let Some(was) = self.levels else {
            // A line that is low from the start on is no START.
            let now = v.map(|v| at.levels.start(v));
            self.levels = Some(now);
            self.slave.begin([now[0], now[1]]);
            return;
        };
        let now = [0, 1, 2, 3].map(|k| at.levels.next(was[k], v[k]));
        self.levels = Some(now);
        let edge = |k: usize| {
            let part = at.levels.crossing(was[k], v0[k], v[k]);
            (now[k] != was[k]).then_some(t0 + part * (t - t0))
        };
        let (scl, sda) = (edge(0), edge(1));
        // Both at the same time: SDA changes while SCL is low.
        let clock_first = match (scl, sda) {
            (Some(clock), Some(data)) if clock == data => !now[0],
            (Some(clock), Some(data)) => clock < data,
            _ => true,
        };
        let mut edges = [(scl, Line::Scl, now[0]), (sda, Line::Sda, now[1])];
        if !clock_first {
            edges.reverse();
        }
        for (time, line, high) in edges {
            let Some(time) = time else { continue };
            let pins = [was[2], was[3]];
            if let Some(broken) = self.slave.edge(time, line, high, pins, monitor) {
                notices.extend(self.notice(name, time, &broken));
            }
        }
        self.slave.advance(t);
    }

    /// Text for `broken`, once per limit.
    fn notice(&mut self, name: &str, t: f64, broken: &Violation) -> Option<String> {
        let bit = 1_u16 << broken.limit as u8;
        if self.told & bit != 0 {
            return None;
        }
        self.told |= bit;
        let (side, unit) = match broken.limit {
            Limit::Clock => ("above maximum", "Hz"),
            _ => ("below minimum", "s"),
        };
        Some(format!(
            "{name}: I2C timing violation at {} s ({} {} {unit} {side} {} {unit})",
            format_g(t, 6),
            broken.limit.name(),
            format_g(broken.value, 4),
            format_g(broken.bound, 4),
        ))
    }
}

impl Circuit {
    /// Give the power monitor `name` an I²C slave (LoHuWiKa#238, [`crate::power_monitor::i2c`])
    /// at `pins`. It reads the pin voltages, so any part of the circuit can be the master. SDA is
    /// an open drain: both lines need a pull-up resistor. The inputs take no current. Adds one
    /// device: the switch from SDA to GND.
    ///
    /// ```
    /// use lohuwika_core::power_monitor::i2c::I2cTiming;
    /// use lohuwika_core::sim::circuit::{Circuit, I2cPins, Settings, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("vs", "0", Waveform { high: 3.3, ..Waveform::default() }, "").unwrap();
    /// c.resistor("vs", "scl", 4.7e3).unwrap();
    /// c.resistor("vs", "sda", 4.7e3).unwrap();
    /// c.power_monitor("u1", ["vs", "vs"], ["vs", "0"], [0x5449, 0x2281]).unwrap();
    /// let pins = I2cPins {
    ///     scl: "scl", sda: "sda", address: ["0", "vs"], // address 44h
    ///     low: 0.4, high: 1.2, timing: I2cTiming::FAST, ohms: 50.0,
    /// };
    /// c.power_monitor_i2c("u1", &pins).unwrap();
    /// let settings = Settings { stop: 1e-6, max_step: 1e-7, ..Settings::default() };
    /// let r = c.run(&settings).unwrap();
    /// let sda = r.nodes.iter().position(|n| n == "sda").unwrap();
    /// assert!(r.samples.last().unwrap().volts[sda] > 3.2); // nobody pulls SDA low
    /// ```
    ///
    /// # Errors
    /// No power monitor `name`, it has a bus already, `low` not below `high`, or a time, the
    /// clock or the resistance that is not positive and finite, or an output delay below the
    /// hold time of SDA.
    pub fn power_monitor_i2c(&mut self, name: &str, pins: &I2cPins<'_>) -> Result<()> {
        let k = self.monitor_index(name)?;
        self.monitors[k].no_bus()?;
        let levels = Levels::new(pins.low, pins.high, "I2C")?;
        if !(pins.timing.valid() && positive(pins.ohms)) {
            return invalid(
                "I2C times, clock and output resistance must be positive and finite, the output \
                 delay not below the data hold time",
            );
        }
        let ground = self.names[self.monitors[k].nodes[3]].clone();
        let inputs = [pins.scl, pins.sda, pins.address[0], pins.address[1]];
        let inputs = inputs.map(|n| self.node(n));
        let driver = self.output_switch(pins.sda, &ground, pins.ohms)?;
        self.monitors[k].i2c = Some(I2cAt {
            inputs,
            levels,
            timing: pins.timing,
            driver,
        });
        Ok(())
    }
}
