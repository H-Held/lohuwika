// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Power monitors of a circuit (LoHuWiKa#098): the registers of [`crate::power_monitor`] at nodes.

use super::stepwise::not_started;
use super::{Circuit, Transient};
use crate::error::{invalid, Result};
use crate::power_monitor::PowerMonitor;

/// A power monitor and its nodes: IN+, IN-, VBUS, GND.
#[derive(Debug, Clone)]
pub(crate) struct MonitorAt {
    pub name: String,
    pub nodes: [usize; 4],
    pub ids: [u16; 2],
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
        });
        Ok(())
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
