// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! SPI slave of a [`PowerMonitor`] (LoHuWiKa#099), compatible with INA229.
//!
//! Facts, TI data sheet SLYS023A, section 7.5.1: a frame starts when CS falls and ends when it
//! rises. SDI is sampled on the falling edge of SCLK, SDO changes on the rising edge. The first
//! 8 bits are the address (6 bits), a 0 and the read bit (1: read). Data goes MSB first. A write
//! has 16 data bits and shifts the old value out. SDO is 0 during the first 8 bits.
//! What the data sheet leaves open is marked `assumed`.
//!
//! ```
//! use lohuwika_core::power_monitor::{spi::SpiSlave, PowerMonitor, DEVICE_ID};
//! let (mut m, mut bus) = (PowerMonitor::new(0x5449, 0x2291), SpiSlave::default());
//! assert_eq!(bus.output(), None); // CS is high
//! bus.select(true);
//! let sent = u32::from(DEVICE_ID << 2 | 1) << 16;
//! let mut got = 0_u32;
//! for k in (0..24).rev() {
//!     bus.rise();
//!     got = got << 1 | u32::from(bus.output() == Some(true));
//!     bus.fall(sent >> k & 1 != 0, &mut m);
//! }
//! assert_eq!(got, 0x2291);
//! ```

use super::{PowerMonitor, DIAG_ALRT};

/// Bits of address, reserved bit and read bit.
const COMMAND: u32 = 8;
/// Data bits of a write, and of a read of a reserved address (assumed).
const WORD: u32 = 16;

/// State of the bus side of the chip. The registers are in the [`PowerMonitor`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpiSlave {
    selected: bool,
    /// Falling edges of SCLK in this frame.
    count: u32,
    /// Bits sampled in this frame.
    input: u64,
    /// Content of the register when its address was complete.
    latched: u64,
    /// Register size and data bits of this frame.
    size: u32,
    length: u32,
    sdo: bool,
}

impl SpiSlave {
    /// CS fell (`true`) or rose (`false`). Both drop a frame that is not complete.
    pub fn select(&mut self, selected: bool) {
        *self = Self {
            selected,
            ..Self::default()
        };
    }

    /// CS is low.
    #[must_use]
    pub fn selected(&self) -> bool {
        self.selected
    }

    /// Level of SDO, `None`: high impedance.
    #[must_use]
    pub fn output(&self) -> Option<bool> {
        self.selected.then_some(self.sdo)
    }

    /// Rising edge of SCLK: the next bit appears at SDO.
    pub fn rise(&mut self) {
        // The register can be longer than a write: its first 16 bits (assumed).
        let bit = self.count.checked_sub(COMMAND).filter(|&k| k < self.size);
        self.sdo = bit.is_some_and(|k| self.latched >> (self.size - 1 - k) & 1 != 0);
    }

    /// Falling edge of SCLK: sample `sdi`. The last bit of a frame reads or writes `monitor`.
    /// While CS stays low the next bit starts a new frame (assumed).
    pub fn fall(&mut self, sdi: bool, monitor: &mut PowerMonitor) {
        if !self.selected {
            return;
        }
        self.input = self.input << 1 | u64::from(sdi);
        self.count += 1;
        if self.count < COMMAND {
            return;
        }
        // The reserved bit has no effect (assumed).
        let command = self.input >> (self.count - COMMAND) & 0xFF;
        let (address, read) = ((command >> 2) as u8, command & 1 != 0);
        if self.count == COMMAND {
            self.size = PowerMonitor::bits(address).unwrap_or(WORD);
            self.length = if read { self.size } else { WORD };
            // A reserved address reads 0 (assumed).
            self.latched = monitor.peek(address).unwrap_or(0);
        }
        if self.count < COMMAND + self.length {
            return;
        }
        if !read {
            monitor.write(address, self.input as u16);
        } else if address != DIAG_ALRT || monitor.peek(address) == Some(self.latched) {
            // Clears flags. A flag of DIAG_ALRT that the master did not see stays (assumed).
            monitor.read(address);
        }
        (self.count, self.input, self.size) = (0, 0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        Input, CNVRF, CONFIG, CURRENT, DEVICE_ID, ENERGY, MEMSTAT, SHUNT_CAL, SOVL, VSHUNT,
    };
    use super::*;

    /// Clock the `bits` lowest bits of `sent`, MSB first; the bits seen at the falling edges.
    fn clock(bus: &mut SpiSlave, m: &mut PowerMonitor, sent: u64, bits: u32) -> u64 {
        (0..bits).rev().fold(0, |got, k| {
            bus.rise();
            let bit = bus.output().expect("driven");
            bus.fall(sent >> k & 1 != 0, m);
            got << 1 | u64::from(bit)
        })
    }

    /// One frame with CS.
    fn frame(m: &mut PowerMonitor, sent: u64, bits: u32) -> u64 {
        let mut bus = SpiSlave::default();
        bus.select(true);
        let got = clock(&mut bus, m, sent, bits);
        bus.select(false);
        assert_eq!(bus.output(), None);
        got
    }

    /// A monitor after 10 ms with 5 mV at the shunt and 12 V.
    fn measured() -> PowerMonitor {
        let input = Input {
            shunt: 5e-3,
            bus: 12.0,
            temperature: 27.0,
        };
        let mut m = PowerMonitor::new(0x5449, 0x2291);
        m.advance(0.0, input);
        m.advance(10e-3, input);
        m
    }

    #[test]
    fn hand_built_frames() {
        let mut m = measured();
        // 3Fh, read: 1111_1101. DEVICE_ID has 16 bits.
        assert_eq!(frame(&mut m, 0xFD_0000, 24), 0x00_2291);
        // 04h, read: 0001_0001. VSHUNT has 24 bits: 16000 << 4.
        assert_eq!(frame(&mut m, 0x1100_0000, 32), 0x0003_E800);
        // 02h, write: 0000_1000. The old value goes out at the same time.
        assert_eq!(frame(&mut m, 0x08_00C8, 24), 0x00_1000);
        assert_eq!(m.peek(SHUNT_CAL), Some(200));
        assert_eq!(frame(&mut m, 0x09_0000, 24), 0x00_00C8);
        // 09h, read: 0010_0101. ENERGY has 40 bits.
        let energy = m.peek(ENERGY).expect("register");
        assert_eq!(frame(&mut m, 0x25 << 40, 48), energy);
    }

    #[test]
    fn incomplete_frames_change_nothing() {
        let mut m = measured();
        let before = m.clone();
        for bits in 0..24 {
            frame(&mut m, 0x08_00C8 >> (24 - bits), bits); // SHUNT_CAL = 200
            frame(&mut m, 0x2D_0000 >> (24 - bits), bits); // read DIAG_ALRT, clears CNVRF
        }
        assert_eq!(m, before);
        // Without CS nothing is sampled.
        let mut bus = SpiSlave::default();
        for k in (0..24).rev() {
            bus.rise();
            assert_eq!(bus.output(), None);
            bus.fall(0x08_00C8 >> k & 1 != 0, &mut m);
        }
        assert_eq!(m, before);
        // The complete frames do change it.
        let flags = u64::from(CNVRF | MEMSTAT);
        assert_eq!(frame(&mut m, 0x2D_0000, 24), flags);
        assert_eq!(m.peek(DIAG_ALRT), Some(u64::from(MEMSTAT)));
    }

    #[test]
    fn a_flag_set_during_the_read_is_not_lost() {
        let mut m = measured();
        m.read(DIAG_ALRT);
        let mut bus = SpiSlave::default();
        bus.select(true);
        assert_eq!(clock(&mut bus, &mut m, 0x2D, 8), 0);
        let input = Input::default();
        m.advance(20e-3, input);
        assert_eq!(clock(&mut bus, &mut m, 0, 16), u64::from(MEMSTAT));
        assert_eq!(frame(&mut m, 0x2D_0000, 24), u64::from(CNVRF | MEMSTAT));
        assert_eq!(frame(&mut m, 0x2D_0000, 24), u64::from(MEMSTAT));
    }

    #[test]
    fn reserved_read_only_and_repeated_frames() {
        let mut m = measured();
        let before = m.clone();
        // Reserved address 20h, read and write; writes to VSHUNT and DEVICE_ID.
        assert_eq!(frame(&mut m, 0x81_FFFF, 24), 0);
        assert_eq!(frame(&mut m, 0x80_FFFF, 24), 0);
        assert_eq!(frame(&mut m, 0x10_FFFF, 24), 0x03E8, "first 16 of 24 bits");
        assert_eq!(frame(&mut m, 0xFC_FFFF, 24), 0x2291);
        assert_eq!(m, before);
        // CS stays low: two frames one after the other.
        let mut bus = SpiSlave::default();
        bus.select(true);
        assert_eq!(clock(&mut bus, &mut m, 0x30_1234, 24), 0x7FFF); // SOVL
        assert_eq!(clock(&mut bus, &mut m, 0x31_0000, 24), 0x1234);
        assert_eq!(m.peek(SOVL), Some(0x1234));
        assert_eq!(m.peek(VSHUNT), Some(16_000 << 4));
        assert_eq!(m.peek(CONFIG), Some(0));
        assert_ne!(m.peek(CURRENT), m.peek(DEVICE_ID));
    }
}
