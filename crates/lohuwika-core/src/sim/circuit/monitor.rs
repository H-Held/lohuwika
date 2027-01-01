// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Power monitors of a circuit (LoHuWiKa#098): the registers of [`crate::power_monitor`] at nodes,
//! and the pins of SPI, ALERT (LoHuWiKa#099) and I²C (LoHuWiKa#238).
//!
//! The outputs are switches of the circuit whose state only this module changes. A change takes
//! effect at the end of the step that reaches its cause, as for a voltage switch.

mod i2c;

pub use i2c::I2cPins;

use super::describe::format_g;
use super::pulses::{self, Source, Watch};
use super::stepwise::not_started;
use super::transient::{v_at, Controls};
use super::{positive, Circuit, Transient};
use crate::error::{invalid, Result};
use crate::power_monitor::spi::SpiSlave;
use crate::power_monitor::{Input, PowerMonitor};

/// Resistance of an output that does not drive, in Ohm.
const OFF: f64 = 1e9;
/// A clock this much above the maximum is still the maximum: rounding of the edge times.
const CLOCK_ROUNDING: f64 = 1e-3;

/// SPI pins of a power monitor for [`Circuit::power_monitor_spi`]. Voltages are against the GND
/// node of the monitor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpiPins<'a> {
    pub cs: &'a str,
    pub sclk: &'a str,
    pub sdi: &'a str,
    pub sdo: &'a str,
    /// Supply: voltage of SDO for a 1.
    pub supply: &'a str,
    /// Highest input voltage of a 0 in V. Between `low` and `high` an input keeps its level.
    pub low: f64,
    /// Lowest input voltage of a 1 in V.
    pub high: f64,
    /// Highest frequency of SCLK in Hz.
    pub max_clock: f64,
    /// Output resistance of SDO in Ohm.
    pub ohms: f64,
}

/// Input levels of a bus: highest voltage of a 0 and lowest one of a 1. Between both an input
/// keeps its level.
#[derive(Debug, Clone, Copy)]
struct Levels {
    low: f64,
    high: f64,
}

impl Levels {
    fn new(low: f64, high: f64, bus: &str) -> Result<Self> {
        if !(low.is_finite() && high.is_finite() && low < high) {
            return invalid(format!(
                "{bus} input levels must be finite, the low one below the high one"
            ));
        }
        Ok(Self { low, high })
    }

    /// Level at the first point.
    fn start(self, v: f64) -> bool {
        v > 0.5 * (self.low + self.high)
    }

    /// Level of an input that had the level `was`.
    fn next(self, was: bool, v: f64) -> bool {
        if was {
            v >= self.low
        } else {
            v > self.high
        }
    }

    /// Part of the way from `v0` to `v1` where an input of the level `was` changes.
    fn crossing(self, was: bool, v0: f64, v1: f64) -> f64 {
        let limit = if was { self.low } else { self.high };
        if v1 == v0 {
            return 1.0;
        }
        ((limit - v0) / (v1 - v0)).clamp(0.0, 1.0)
    }
}

/// [`SpiPins`] in a circuit.
#[derive(Debug, Clone)]
pub(crate) struct SpiAt {
    /// CS, SCLK, SDI.
    inputs: [usize; 3],
    levels: Levels,
    max_clock: f64,
    /// Devices: switches from SDO to the supply and to GND.
    drivers: [usize; 2],
}

/// Bus side of one power monitor during a run.
#[derive(Debug, Clone, Default)]
pub(crate) struct Interface {
    slave: SpiSlave,
    /// Logic levels of CS, SCLK and SDI, `None` before the first point.
    levels: Option<[bool; 3]>,
    /// Time and input voltages of the last point.
    last: (f64, [f64; 3]),
    /// Last rising edge of SCLK in this selection.
    rise: Option<f64>,
    /// The notice about the clock was given.
    too_fast: bool,
    /// The notice about pulses that can be missed was given.
    lost: bool,
    /// I²C, only of a monitor with these pins.
    i2c: Option<i2c::State>,
}

/// Sources without corners at CS and SCLK, or at SCL and SDA, of one power monitor
/// (LoHuWiKa#279).
pub(super) type BusSources = [Vec<Source>; 2];

/// [`BusSources`] of all monitors.
pub(super) fn bus_sources(c: &Circuit) -> Vec<BusSources> {
    let of = |at: &MonitorAt| {
        let inputs = match (&at.spi, &at.i2c) {
            (Some(spi), _) => [spi.inputs[0], spi.inputs[1]],
            (None, Some(i2c)) => [i2c.inputs[0], i2c.inputs[1]],
            (None, None) => return BusSources::default(),
        };
        inputs.map(|n| pulses::sources(c, n, at.nodes[3]))
    };
    c.monitors.iter().map(of).collect()
}

/// What [`pulse_step`] has to know of a bus.
struct Watched {
    bus: &'static str,
    /// Name of a pin, and the time between two looks at its sources.
    pins: [(&'static str, f64); 2],
    /// Pins that count now.
    count: usize,
    max_clock: f64,
    levels: Levels,
}

impl MonitorAt {
    fn watched(&self, interface: &Interface) -> Option<Watched> {
        if let Some(spi) = &self.spi {
            let selected = interface.slave.selected();
            let period = 1.0 / spi.max_clock;
            // CS stays low for at least 24 clocks.
            let spacing = if selected { 0.125 } else { 4.0 } * period;
            return Some(Watched {
                bus: "SPI",
                pins: [("CS", spacing), ("SCLK", spacing)],
                count: 1 + usize::from(selected),
                max_clock: spi.max_clock,
                levels: spi.levels,
            });
        }
        let i2c = self.i2c.as_ref()?;
        // Four looks in the shortest pulse, as for a clock with SPI.
        let [scl, sda] = i2c.timing.shortest().map(|pulse| 0.25 * pulse);
        Some(Watched {
            bus: "I2C",
            pins: [("SCL", scl), ("SDA", sda)],
            count: 2,
            max_clock: i2c.timing.max_clock,
            levels: i2c.levels,
        })
    }
}

/// Longest step from the point (`t`, solution `x`) that hides no pulse at CS, at SCLK of a
/// selected monitor, or at SCL and SDA; infinity: a step of the length `window` hides none.
pub(super) fn pulse_step(
    c: &Circuit,
    (interfaces, sources): (&mut [Interface], &[BusSources]),
    ctl: &Controls<'_>,
    (t, x): (f64, &[f64]),
    window: f64,
    notices: &mut Vec<String>,
) -> f64 {
    let mut step = f64::INFINITY;
    let all = c.monitors.iter().zip(interfaces).zip(sources);
    for ((at, interface), sources) in all {
        let Some(watched) = at.watched(interface) else {
            continue;
        };
        for (&(pin, spacing), sources) in watched.pins.iter().zip(sources).take(watched.count) {
            let watch = Watch {
                window,
                spacing,
                swing: watched.levels.high - watched.levels.low,
                shortest: 0.25 / watched.max_clock,
            };
            for source in sources {
                let demand = source.demand(c, ctl, (t, x), &watch);
                step = step.min(demand.step);
                if demand.lost && !std::mem::replace(&mut interface.lost, true) {
                    notices.push(format!(
                        "{}: {} pulses can be missed: a source at {pin} changes faster than {} Hz \
                         at {} s",
                        at.name,
                        watched.bus,
                        format_g(2.0 * watched.max_clock, 4),
                        format_g(t, 6)
                    ));
                }
            }
        }
    }
    // An event at the end of the step stays the event.
    if step < window * (1.0 - 1e-6) {
        step
    } else {
        f64::INFINITY
    }
}

impl Interface {
    /// Bus side of `at` before the run.
    pub(super) fn new(at: &MonitorAt) -> Self {
        Self {
            i2c: at.i2c.as_ref().map(i2c::State::new),
            ..Self::default()
        }
    }

    /// The accepted point at `t` with the solution `x`. Returns a notice.
    fn input(
        &mut self,
        (name, ground, at): (&str, usize, &SpiAt),
        monitor: &mut PowerMonitor,
        t: f64,
        x: &[f64],
    ) -> Option<String> {
        let v = at.inputs.map(|n| v_at(x, n) - v_at(x, ground));
        let (t0, v0) = std::mem::replace(&mut self.last, (t, v));
        let Some(was) = self.levels else {
            // CS may be low from the start on: section 6.6, note 1.
            let now = v.map(|v| at.levels.start(v));
            self.levels = Some(now);
            self.slave.select(!now[0]);
            return None;
        };
        let now = [0, 1, 2].map(|k| at.levels.next(was[k], v[k]));
        self.levels = Some(now);
        if now[0] != was[0] {
            self.slave.select(!now[0]);
            self.rise = None;
        }
        if now[1] == was[1] || !self.slave.selected() {
            return None;
        }
        if !now[1] {
            self.slave.fall(now[2], monitor);
            return None;
        }
        self.slave.rise();
        let edge = t0 + at.levels.crossing(false, v0[1], v[1]) * (t - t0);
        let clock = 1.0 / (edge - self.rise.replace(edge)?);
        if self.too_fast || clock <= at.max_clock * (1.0 + CLOCK_ROUNDING) {
            return None;
        }
        self.too_fast = true;
        Some(format!(
            "{name}: SPI clock {} Hz above maximum {} Hz at {} s",
            format_g(clock, 4),
            format_g(at.max_clock, 4),
            format_g(edge, 6)
        ))
    }
}

/// Give the accepted point (`t`, solution `x`) to the bus pins of all monitors and set their
/// outputs in `on` (per device). Returns whether an output changed.
pub(super) fn serve(
    circuit: &Circuit,
    monitors: &mut [PowerMonitor],
    interfaces: &mut [Interface],
    (t, x): (f64, &[f64]),
    on: &mut [bool],
    notices: &mut Vec<String>,
) -> bool {
    let mut changed = false;
    let mut set = |device: usize, closed: bool| {
        changed |= on[device] != closed;
        on[device] = closed;
    };
    let all = circuit.monitors.iter().zip(monitors).zip(interfaces);
    for ((at, monitor), interface) in all {
        if let Some(spi) = &at.spi {
            let place = (at.name.as_str(), at.nodes[3], spi);
            notices.extend(interface.input(place, monitor, t, x));
            let sdo = interface.slave.output();
            set(spi.drivers[0], sdo == Some(true));
            set(spi.drivers[1], sdo == Some(false));
        }
        if let (Some(i2c), Some(state)) = (&at.i2c, &mut interface.i2c) {
            state.input((&at.name, at.nodes[3], i2c), monitor, (t, x), notices);
            set(i2c.driver, state.slave.pulls_low());
        }
        if let Some(switch) = at.alert {
            set(switch, monitor.alert_pulls_low());
        }
    }
    changed
}

/// Earliest time in a step where CS, SCLK of a selected monitor, SCL or SDA changes its level;
/// infinity if none. `before` and `after`: time and solution at its ends.
pub(super) fn first_edge(
    circuit: &Circuit,
    interfaces: &[Interface],
    before: (f64, &[f64]),
    after: (f64, &[f64]),
) -> f64 {
    let mut first = f64::INFINITY;
    for (at, interface) in circuit.monitors.iter().zip(interfaces) {
        let mut look = |input: usize, was: bool, levels: Levels| {
            let [v0, v1] = [before, after].map(|(_, x)| v_at(x, input) - v_at(x, at.nodes[3]));
            if levels.next(was, v1) != was {
                let part = levels.crossing(was, v0, v1);
                first = first.min(before.0 + part * (after.0 - before.0));
            }
        };
        if let (Some(spi), Some(was)) = (&at.spi, interface.levels) {
            for k in 0..=usize::from(interface.slave.selected()) {
                look(spi.inputs[k], was[k], spi.levels);
            }
        }
        let was = interface.i2c.as_ref().and_then(|i| i.levels);
        if let (Some(i2c), Some(was)) = (&at.i2c, was) {
            for k in 0..2 {
                look(i2c.inputs[k], was[k], i2c.levels);
            }
        }
    }
    first
}

/// Next time after `t` at which an output of a monitor can change without an edge: a conversion
/// ends (ALERT), or the delay of SDA is over.
pub(super) fn next_output(
    circuit: &Circuit,
    (monitors, interfaces): (&[PowerMonitor], &[Interface]),
    t: f64,
) -> f64 {
    let with_pin = circuit.monitors.iter().zip(monitors);
    let ends = with_pin
        .filter(|(at, _)| at.alert.is_some())
        .filter_map(|(_, m)| m.next_conversion_end());
    let buses = interfaces.iter().filter_map(|i| i.i2c.as_ref());
    let ends = ends.chain(buses.filter_map(|i| i.slave.next_change()));
    // Just after the end: a point before it does not finish the conversion.
    ends.map(|end| end.max(t) + 1e-15 + t.abs() * 1e-12)
        .fold(f64::INFINITY, f64::min)
}

/// What a monitor measures at the solution `x`.
pub(super) fn measured(at: &MonitorAt, x: &[f64], temperature: f64) -> Input {
    let [plus, minus, bus, ground] = at.nodes.map(|n| v_at(x, n));
    Input {
        shunt: plus - minus,
        bus: bus - ground,
        temperature,
    }
}

/// A power monitor and its nodes: IN+, IN-, VBUS, GND.
#[derive(Debug, Clone)]
pub(crate) struct MonitorAt {
    pub name: String,
    pub nodes: [usize; 4],
    pub ids: [u16; 2],
    pub spi: Option<SpiAt>,
    pub i2c: Option<i2c::I2cAt>,
    /// Device: switch from ALERT to GND.
    pub alert: Option<usize>,
}

impl MonitorAt {
    /// Error if the monitor has a bus: one is enough for a chip.
    fn no_bus(&self) -> Result<()> {
        let bus = match (&self.spi, &self.i2c) {
            (Some(_), _) => "SPI",
            (None, Some(_)) => "I2C",
            (None, None) => return Ok(()),
        };
        invalid(format!("power monitor '{}' has {bus} already", self.name))
    }
}

impl Circuit {
    /// Power monitor `name` (LoHuWiKa#098): measures `shunt` (IN+, IN-) and `bus` (VBUS, GND)
    /// and does not load them. Its registers: [`Transient::power_monitor`]. `ids`: content of
    /// MANUFACTURER_ID and DEVICE_ID.
    ///
    /// ```
    /// use lohuwika_core::power_monitor::VBUS;
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, Transient, Waveform};
    /// let mut c = Circuit::new();
    /// c.voltage("bus", "0", Waveform { high: 12.0, ..Waveform::default() }, "").unwrap();
    /// c.resistor("bus", "0", 100.0).unwrap();
    /// c.power_monitor("u1", ["bus", "bus"], ["bus", "0"], [0x5449, 0x2281]).unwrap();
    /// let settings = Settings { stop: 0.01, max_step: 1e-3, ..Settings::default() };
    /// let mut t = Transient::new();
    /// t.start(&c, &settings).unwrap();
    /// t.advance_to(0.01).unwrap();
    /// let monitor = t.power_monitor("u1").unwrap();
    /// assert_eq!(monitor.read(VBUS).unwrap() >> 4, 61440); // 12 V / 195.3125 uV
    /// ```
    ///
    /// # Errors
    /// A name that is already a power monitor.
    pub fn power_monitor(
        &mut self,
        name: &str,
        shunt: [&str; 2],
        bus: [&str; 2],
        ids: [u16; 2],
    ) -> Result<()> {
        if self.monitors.iter().any(|m| m.name == name) {
            return invalid(format!("power monitor '{name}' exists already"));
        }
        let nodes = [shunt[0], shunt[1], bus[0], bus[1]].map(|n| self.node(n));
        self.monitors.push(MonitorAt {
            name: name.to_owned(),
            nodes,
            ids,
            spi: None,
            i2c: None,
            alert: None,
        });
        Ok(())
    }

    /// Give the power monitor `name` an SPI slave (LoHuWiKa#099, [`crate::power_monitor::spi`])
    /// at `pins`. It reads the pin voltages, so any part of the circuit can be the master. SDO
    /// has a high impedance while CS is high. The inputs take no current. Adds two devices: the
    /// switches from SDO to the supply and from SDO to GND.
    ///
    /// ```
    /// use lohuwika_core::sim::circuit::{Circuit, Settings, SpiPins, Waveform};
    /// let mut c = Circuit::new();
    /// for (net, high) in [("vs", 3.3), ("cs", 0.0), ("clk", 0.0), ("sdi", 0.0)] {
    ///     c.voltage(net, "0", Waveform { high, ..Waveform::default() }, "").unwrap();
    /// }
    /// c.power_monitor("u1", ["vs", "vs"], ["vs", "0"], [0x5449, 0x2291]).unwrap();
    /// let pins = SpiPins {
    ///     cs: "cs", sclk: "clk", sdi: "sdi", sdo: "sdo", supply: "vs",
    ///     low: 0.4, high: 1.2, max_clock: 10e6, ohms: 30.0,
    /// };
    /// c.power_monitor_spi("u1", &pins).unwrap();
    /// c.resistor("sdo", "vs", 1e4).unwrap();
    /// let settings = Settings { stop: 1e-6, max_step: 1e-7, ..Settings::default() };
    /// let r = c.run(&settings).unwrap();
    /// let sdo = r.nodes.iter().position(|n| n == "sdo").unwrap();
    /// assert!(r.samples.last().unwrap().volts[sdo] < 0.02); // CS is low: SDO drives 0
    /// ```
    ///
    /// # Errors
    /// No power monitor `name`, it has a bus already, `low` not below `high`, or a clock or
    /// resistance that is not positive and finite.
    pub fn power_monitor_spi(&mut self, name: &str, pins: &SpiPins<'_>) -> Result<()> {
        let k = self.monitor_index(name)?;
        self.monitors[k].no_bus()?;
        let levels = Levels::new(pins.low, pins.high, "SPI")?;
        if !(positive(pins.max_clock) && positive(pins.ohms)) {
            return invalid("SPI clock and output resistance must be positive and finite");
        }
        let ground = self.names[self.monitors[k].nodes[3]].clone();
        let inputs = [pins.cs, pins.sclk, pins.sdi].map(|n| self.node(n));
        let drivers = [
            self.output_switch(pins.sdo, pins.supply, pins.ohms)?,
            self.output_switch(pins.sdo, &ground, pins.ohms)?,
        ];
        self.monitors[k].spi = Some(SpiAt {
            inputs,
            levels,
            max_clock: pins.max_clock,
            drivers,
        });
        Ok(())
    }

    /// Give the power monitor `name` the open-drain pin ALERT (LoHuWiKa#099) with `ohms` to GND
    /// while it pulls low. The run gets a point at the end of every conversion. Adds one
    /// device: the switch from `pin` to GND.
    ///
    /// # Errors
    /// No power monitor `name`, it has the pin already, or `ohms` is not positive and finite.
    pub fn power_monitor_alert(&mut self, name: &str, pin: &str, ohms: f64) -> Result<()> {
        let k = self.monitor_index(name)?;
        if self.monitors[k].alert.is_some() {
            return invalid(format!("power monitor '{name}' has ALERT already"));
        }
        if !positive(ohms) {
            return invalid("the resistance of ALERT must be positive and finite");
        }
        let ground = self.names[self.monitors[k].nodes[3]].clone();
        self.monitors[k].alert = Some(self.output_switch(pin, &ground, ohms)?);
        Ok(())
    }

    fn monitor_index(&self, name: &str) -> Result<usize> {
        match self.monitors.iter().position(|m| m.name == name) {
            Some(k) => Ok(k),
            None => invalid(format!("no power monitor '{name}'")),
        }
    }

    /// Open switch that keeps its state: its control voltage is 0 V, always inside of the
    /// hysteresis from -1 V to 3 V. Returns its device index.
    fn output_switch(&mut self, a: &str, b: &str, ohms: f64) -> Result<usize> {
        self.voltage_switch(a, b, "0", "0", ohms, OFF, 1.0, 2.0, false)?;
        Ok(self.devices.len() - 1)
    }
}

impl Transient<'_> {
    /// Registers of the power monitor `name` ([`Circuit::power_monitor`]) at the time reached.
    /// A write acts from this time on. [`restore`](Self::restore) also takes the registers back.
    ///
    /// # Errors
    /// - `E0352: power_monitor called before start`
    /// - `E0358: power_monitor: no power monitor '<name>'`
    pub fn power_monitor(&mut self, name: &str) -> Result<&mut PowerMonitor> {
        let Some(run) = self.run.as_mut() else {
            return not_started("power_monitor");
        };
        match run.power_monitor(name) {
            Some(m) => Ok(m),
            None => invalid(format!("E0358: power_monitor: no power monitor '{name}'")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVELS: Levels = Levels {
        low: 1.0,
        high: 2.0,
    };

    #[test]
    fn an_input_keeps_its_level_between_and_on_the_limits() {
        // A 1 stays down to `low`, a 0 stays up to `high`.
        assert!(LEVELS.next(true, 1.0));
        assert!(!LEVELS.next(true, 0.999));
        assert!(!LEVELS.next(false, 2.0));
        assert!(LEVELS.next(false, 2.001));
        // The first point is decided at the middle.
        assert!(!LEVELS.start(1.5));
        assert!(LEVELS.start(1.501));
    }

    #[test]
    fn an_edge_is_placed_where_the_limit_is_crossed() {
        // Rising 0 to 4 V crosses `high` halfway, falling crosses `low` at 3/4.
        assert_eq!(LEVELS.crossing(false, 0.0, 4.0), 0.5);
        assert_eq!(LEVELS.crossing(true, 4.0, 0.0), 0.75);
        // No slope: at the end; a limit outside the step: clamped.
        assert_eq!(LEVELS.crossing(false, 3.0, 3.0), 1.0);
        assert_eq!(LEVELS.crossing(false, 3.0, 4.0), 0.0);
    }

    #[test]
    fn input_levels_need_a_low_one_below_the_high_one() {
        assert!(Levels::new(1.0, 2.0, "SPI").is_ok());
        for (low, high) in [
            (2.0, 2.0),
            (3.0, 2.0),
            (f64::NAN, 2.0),
            (1.0, f64::INFINITY),
        ] {
            let err = Levels::new(low, high, "SPI").expect_err("refused");
            assert_eq!(
                err.message(),
                "SPI input levels must be finite, the low one below the high one",
                "{low} {high}"
            );
        }
    }
}
