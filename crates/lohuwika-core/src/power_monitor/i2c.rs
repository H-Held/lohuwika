// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! I²C slave of a [`PowerMonitor`] (LoHuWiKa#238), compatible with INA228.
//!
//! Facts of the I²C bus: SDA changes while SCL is low. SDA falls while SCL is high: START. It
//! rises while SCL is high: STOP. A byte has 8 bits, MSB first; the receiver pulls SDA low in the
//! 9th clock to acknowledge. Facts, TI data sheet SLYS021A, sections 6.6 and 7.5.1: the pins A0
//! and A1 (GND, VS, SDA or SCL) give one of 16 addresses and are sampled in every transfer. The
//! first byte of a write is the register pointer, 2 data bytes follow. A read sends the register
//! of the pointer, MSB first; the pointer stays. The chip never stretches the clock.
//! What the data sheet leaves open is marked `assumed`. High-speed mode is not modelled.
//!
//! ```
//! use lohuwika_core::power_monitor::{i2c::{I2cSlave, I2cTiming, Line}, PowerMonitor};
//! let (mut m, mut bus) = (PowerMonitor::new(0x5449, 0x2281), I2cSlave::new(I2cTiming::FAST));
//! let (gnd, mut t) = ([false; 2], 0.0);
//! bus.edge(t, Line::Sda, false, gnd, &mut m); // START
//! for k in (0..8).rev() {
//!     bus.edge(t + 0.5e-6, Line::Scl, false, gnd, &mut m);
//!     bus.edge(t + 1.0e-6, Line::Sda, 0x80 >> k & 1 != 0, gnd, &mut m); // address 40h, write
//!     bus.edge(t + 2.5e-6, Line::Scl, true, gnd, &mut m);
//!     t += 3e-6;
//! }
//! bus.edge(t + 0.5e-6, Line::Scl, false, gnd, &mut m);
//! bus.advance(t + 1e-6);
//! assert!(bus.pulls_low()); // ACK
//! ```

use super::PowerMonitor;

/// Bits of a register that a write changes.
const WORD: u32 = 16;
/// The 7-bit address with A0 and A1 at GND.
const ADDRESS: u8 = 0x40;
/// A time this much too short is still long enough: rounding of the edge times.
const ROUNDING: f64 = 1e-3;

/// Limits of the bus, in s and Hz. A time counts between the points at which the inputs change
/// their level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct I2cTiming {
    /// Highest frequency of SCL.
    pub max_clock: f64,
    /// Shortest low and high time of SCL.
    pub low: f64,
    pub high: f64,
    /// SCL stays high after a START.
    pub start_hold: f64,
    /// SCL is high before a repeated START.
    pub start_setup: f64,
    /// SCL is high before a STOP.
    pub stop_setup: f64,
    /// Bus free between STOP and START.
    pub bus_free: f64,
    /// SDA stays after SCL fell.
    pub data_hold: f64,
    /// SDA is stable before SCL rises.
    pub data_setup: f64,
    /// The slave changes SDA this long after SCL fell. Not below `data_hold`.
    pub output_delay: f64,
}

impl I2cTiming {
    /// Fast mode as in section 6.6; also right for standard mode, which is slower. The output
    /// delay is assumed.
    pub const FAST: Self = Self {
        max_clock: 400e3,
        low: 1300e-9,
        high: 600e-9,
        start_hold: 100e-9,
        start_setup: 100e-9,
        stop_setup: 100e-9,
        bus_free: 600e-9,
        data_hold: 10e-9,
        data_setup: 100e-9,
        output_delay: 100e-9,
    };

    /// All times and the clock are positive and finite, and the slave keeps the hold time.
    pub(crate) fn valid(&self) -> bool {
        let all = [
            self.max_clock,
            self.low,
            self.high,
            self.start_hold,
            self.start_setup,
            self.stop_setup,
            self.bus_free,
            self.data_hold,
            self.data_setup,
            self.output_delay,
        ];
        all.iter().all(|v| *v > 0.0 && v.is_finite()) && self.output_delay >= self.data_hold
    }

    /// Shortest pulses of SCL and of SDA that these limits allow. SDA: a START and the next bit.
    pub(crate) fn shortest(&self) -> [f64; 2] {
        let start = self.start_hold + self.data_hold;
        let stop = self.data_setup + self.stop_setup;
        let idle = self.data_setup + self.start_setup;
        [
            self.low
                .min(self.high)
                .min(self.start_setup + self.start_hold),
            start.min(stop).min(idle).min(self.bus_free),
        ]
    }
}

/// A line of the bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Line {
    Scl,
    Sda,
}

/// Limit of [`I2cTiming`] that a master broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Limit {
    Clock,
    Low,
    High,
    StartHold,
    StartSetup,
    StopSetup,
    BusFree,
    DataHold,
    DataSetup,
}

impl Limit {
    /// Name in a message.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Clock => "SCL clock",
            Self::Low => "SCL low time",
            Self::High => "SCL high time",
            Self::StartHold => "START hold time",
            Self::StartSetup => "START setup time",
            Self::StopSetup => "STOP setup time",
            Self::BusFree => "bus free time",
            Self::DataHold => "data hold time",
            Self::DataSetup => "data setup time",
        }
    }
}

/// The timing of the bus was violated: the slave ignores the bus up to the next START.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Violation {
    pub limit: Limit,
    /// Measured value and its limit in s, for [`Limit::Clock`] in Hz.
    pub value: f64,
    pub bound: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Not addressed: waits for a START.
    Idle,
    Address,
    Pointer,
    Write,
    Read,
}

/// State of the bus side of the chip. The registers are in the [`PowerMonitor`].
#[derive(Debug, Clone, PartialEq)]
pub struct I2cSlave {
    timing: I2cTiming,
    phase: Phase,
    /// Rising edges of SCL in this byte: 0 to 9.
    count: u32,
    /// Bits sampled; the last byte is in the lowest bits.
    input: u16,
    /// Data bits of this transfer before this byte.
    position: u32,
    /// Register pointer.
    pointer: u8,
    /// Content and size of the register when the read started.
    latched: u64,
    size: u32,
    /// Levels of A0 and A1 with SCL high and SDA low, then with SCL low and SDA high.
    straps: [[bool; 2]; 2],
    /// Levels of the lines.
    scl: bool,
    sda: bool,
    /// Last edges. `rise` and `start` only while nothing else came in between.
    rise: Option<f64>,
    fall: Option<f64>,
    data: Option<f64>,
    start: Option<f64>,
    stop: Option<f64>,
    /// The slave pulls SDA low, and its next change.
    low: bool,
    due: Option<(f64, bool)>,
}

impl I2cSlave {
    /// Slave after power-on on a free bus: both lines are high, the pointer is 0.
    #[must_use]
    pub fn new(timing: I2cTiming) -> Self {
        Self {
            timing,
            phase: Phase::Idle,
            count: 0,
            input: 0,
            position: 0,
            pointer: 0,
            latched: 0,
            size: 0,
            straps: [[false; 2]; 2],
            scl: true,
            sda: true,
            rise: None,
            fall: None,
            data: None,
            start: None,
            stop: None,
            low: false,
            due: None,
        }
    }

    /// Levels of SCL and SDA before the first edge.
    pub fn begin(&mut self, [scl, sda]: [bool; 2]) {
        (self.scl, self.sda) = (scl, sda);
    }

    /// The register pointer.
    #[must_use]
    pub fn pointer(&self) -> u8 {
        self.pointer
    }

    /// The open-drain output pulls SDA low.
    #[must_use]
    pub fn pulls_low(&self) -> bool {
        self.low
    }

    /// Time at which [`pulls_low`](Self::pulls_low) changes next. Call
    /// [`advance`](Self::advance) then.
    #[must_use]
    pub fn next_change(&self) -> Option<f64> {
        self.due.map(|(t, _)| t)
    }

    /// Go on to time `t` without an edge.
    pub fn advance(&mut self, t: f64) {
        if let Some((_, low)) = self.due.filter(|&(due, _)| due <= t) {
            self.low = low;
            self.due = None;
        }
    }

    /// `line` changes to `high` at time `t`. `pins`: levels of A0 and A1 just before.
    pub fn edge(
        &mut self,
        t: f64,
        line: Line,
        high: bool,
        pins: [bool; 2],
        monitor: &mut PowerMonitor,
    ) -> Option<Violation> {
        self.advance(t);
        let broken = match line {
            Line::Scl if high == self.scl => None,
            Line::Sda if high == self.sda => None,
            Line::Scl if high => self.scl_rises(t, pins, monitor),
            Line::Scl => self.scl_falls(t, pins),
            Line::Sda => self.sda_changes(t, high),
        };
        match line {
            Line::Scl => self.scl = high,
            Line::Sda => self.sda = high,
        }
        if broken.is_some() {
            self.phase = Phase::Idle;
            self.drive(t, false);
        }
        broken
    }

    /// Pull SDA low or not, after the delay of the output.
    fn drive(&mut self, t: f64, low: bool) {
        self.due = (low != self.low).then_some((t + self.timing.output_delay, low));
    }

    fn sda_changes(&mut self, t: f64, high: bool) -> Option<Violation> {
        self.data = Some(t);
        if !self.scl {
            return short(Limit::DataHold, t, self.fall, self.timing.data_hold)
                .filter(|_| self.phase != Phase::Idle);
        }
        // START or STOP: both end what ran before.
        (self.low, self.due) = (false, None);
        let rise = self.rise.take();
        if high {
            self.phase = Phase::Idle;
            (self.start, self.stop) = (None, Some(t));
            return short(Limit::StopSetup, t, rise, self.timing.stop_setup);
        }
        self.phase = Phase::Address;
        self.count = 0;
        self.start = Some(t);
        let free = short(Limit::BusFree, t, self.stop.take(), self.timing.bus_free);
        free.or_else(|| short(Limit::StartSetup, t, rise, self.timing.start_setup))
    }

    fn scl_rises(
        &mut self,
        t: f64,
        pins: [bool; 2],
        monitor: &mut PowerMonitor,
    ) -> Option<Violation> {
        let last = self.rise.replace(t);
        if self.phase == Phase::Idle {
            return None;
        }
        if self.phase == Phase::Address && self.count == 0 {
            // The first bit of every address is 1: SDA is high.
            self.straps[1] = pins;
        }
        self.count += 1;
        let reads = self.phase == Phase::Read;
        // The master sends the 8 bits of a byte that the slave receives, and the 9th bit else.
        let received = (self.count <= 8) != reads;
        let broken = short(Limit::Low, t, self.fall, self.timing.low)
            .or_else(|| {
                let setup = self.timing.data_setup;
                short(Limit::DataSetup, t, self.data, setup).filter(|_| received)
            })
            .or_else(|| {
                let clock = 1.0 / (t - last?);
                (clock > self.timing.max_clock * (1.0 + ROUNDING)).then_some(Violation {
                    limit: Limit::Clock,
                    value: clock,
                    bound: self.timing.max_clock,
                })
            });
        if broken.is_some() {
            return broken;
        }
        if self.count <= 8 {
            self.input = self.input << 1 | u16::from(self.sda);
        } else if reads {
            self.position = self.position.saturating_add(8);
            if self.position == self.size {
                monitor.finish_read(self.pointer, self.latched);
            }
            if self.sda {
                self.phase = Phase::Idle; // NACK
            }
        } else {
            self.byte(monitor);
        }
        None
    }

    /// A byte from the master is complete, the 9th clock rose. Before, a STOP or START drops it
    /// (assumed).
    fn byte(&mut self, monitor: &mut PowerMonitor) {
        match self.phase {
            Phase::Address if self.input & 1 != 0 => {
                (self.size, self.latched) = monitor.latch(self.pointer);
                (self.phase, self.position) = (Phase::Read, 0);
            }
            Phase::Address => self.phase = Phase::Pointer,
            Phase::Pointer => {
                self.pointer = self.input as u8;
                (self.phase, self.position) = (Phase::Write, 0);
            }
            Phase::Write => {
                self.position += 8;
                if self.position == WORD {
                    monitor.write(self.pointer, self.input);
                }
            }
            Phase::Idle | Phase::Read => {}
        }
    }

    fn scl_falls(&mut self, t: f64, pins: [bool; 2]) -> Option<Violation> {
        self.fall = Some(t);
        let start = self.start.take();
        let broken = short(Limit::BusFree, t, self.stop.take(), self.timing.bus_free)
            .or_else(|| short(Limit::StartHold, t, start, self.timing.start_hold));
        if broken.is_some() || self.phase == Phase::Idle {
            return broken;
        }
        if start.is_some() {
            self.straps[0] = pins;
            return None;
        }
        let broken = short(Limit::High, t, self.rise, self.timing.high);
        if broken.is_some() {
            return broken;
        }
        if self.count == 9 {
            self.count = 0;
        }
        let low = match self.phase {
            Phase::Read if self.count < 8 => {
                // Behind the register SDA stays high (assumed).
                let bit = self.position.saturating_add(self.count);
                bit < self.size && self.latched >> (self.size - 1 - bit) & 1 == 0
            }
            Phase::Address if self.count == 8 => (self.input >> 1 & 0x7F) as u8 == self.address(),
            Phase::Pointer => self.count == 8,
            // Bytes behind the register get no ACK (assumed).
            Phase::Write if self.count == 8 => self.position < WORD,
            _ => false,
        };
        if self.count == 8 && !low && self.phase != Phase::Read {
            self.phase = Phase::Idle;
        }
        self.drive(t, low);
        None
    }

    /// Address from the levels of A1 and A0.
    fn address(&self) -> u8 {
        let code = |pin: usize| match [self.straps[0][pin], self.straps[1][pin]] {
            [false, false] => 0, // GND
            [true, true] => 1,   // VS
            [false, true] => 2,  // SDA
            [true, false] => 3,  // SCL
        };
        ADDRESS | code(1) << 2 | code(0)
    }
}

/// The time from `since` to `t` is below `bound`.
fn short(limit: Limit, t: f64, since: Option<f64>, bound: f64) -> Option<Violation> {
    let value = t - since?;
    (value < bound * (1.0 - ROUNDING)).then_some(Violation {
        limit,
        value,
        bound,
    })
}

#[cfg(test)]
mod tests {
    use super::super::{Input, CNVRF, CONFIG, DEVICE_ID, DIAG_ALRT, MEMSTAT, SHUNT_CAL, VSHUNT};
    use super::*;

    /// Master of a bus with one slave: period 2.5 us, SDA changes 0.3 us after SCL fell.
    struct Bus {
        slave: I2cSlave,
        monitor: PowerMonitor,
        t: f64,
        /// The master lets SDA go.
        master: bool,
        /// Wiring of A0 and A1: 0 GND, 1 VS, 2 SDA, 3 SCL.
        wires: [u8; 2],
        broken: Vec<(Limit, f64)>,
    }

    impl Bus {
        fn new() -> Self {
            let mut monitor = PowerMonitor::new(0x5449, 0x2281);
            let input = Input {
                shunt: 5e-3,
                bus: 12.0,
                temperature: 27.0,
            };
            monitor.advance(0.0, input);
            monitor.advance(10e-3, input);
            Self {
                slave: I2cSlave::new(I2cTiming::FAST),
                monitor,
                t: 10e-3,
                master: true,
                wires: [0; 2],
                broken: Vec::new(),
            }
        }

        fn sda(&self) -> bool {
            self.master && !self.slave.pulls_low()
        }

        fn edge(&mut self, line: Line, high: bool) {
            let (scl, sda) = (self.slave.scl, self.slave.sda);
            let pins = self.wires.map(|w| [false, true, sda, scl][usize::from(w)]);
            let edge = self.slave.edge(self.t, line, high, pins, &mut self.monitor);
            self.broken.extend(edge.map(|v| (v.limit, v.value)));
        }

        /// Wait; the outputs of the slave reach the line.
        fn wait(&mut self, time: f64) {
            let end = self.t + time;
            while let Some(due) = self.slave.next_change().filter(|&due| due <= end) {
                self.t = due;
                self.slave.advance(due);
                self.edge(Line::Sda, self.sda());
            }
            self.t = end;
        }

        fn set(&mut self, high: bool) {
            self.master = high;
            self.edge(Line::Sda, self.sda());
        }

        fn scl(&mut self, high: bool) {
            self.edge(Line::Scl, high);
        }

        /// START, also repeated: SCL is high or low before.
        fn start(&mut self) {
            if !self.slave.scl {
                self.wait(0.3e-6);
                self.set(true);
                self.wait(1.3e-6);
                self.scl(true);
            }
            self.wait(0.7e-6);
            self.set(false);
            self.wait(0.7e-6);
            self.scl(false);
        }

        fn stop(&mut self) {
            self.wait(0.3e-6);
            self.set(false);
            self.wait(1.3e-6);
            self.scl(true);
            self.wait(0.7e-6);
            self.set(true);
            self.wait(0.7e-6);
        }

        /// One clock with SDA at `bit`; the level the master reads.
        fn clock(&mut self, bit: bool) -> bool {
            self.wait(0.3e-6);
            self.set(bit);
            self.wait(1.3e-6);
            self.scl(true);
            self.wait(0.9e-6);
            let read = self.slave.sda;
            self.scl(false);
            read
        }

        /// Send a byte, `true`: ACK.
        fn send(&mut self, byte: u8) -> bool {
            for k in (0..8).rev() {
                self.clock(byte >> k & 1 != 0);
            }
            !self.clock(true)
        }

        /// Read `count` bytes, NACK after the last one.
        fn receive(&mut self, count: u32) -> u64 {
            (1..=count).fold(0, |word, k| {
                let byte = (0..8).fold(0, |b, _| b << 1 | u64::from(self.clock(true)));
                self.clock(k == count);
                word << 8 | byte
            })
        }

        /// Pointer, repeated START, read.
        fn read(&mut self, register: u8, count: u32) -> u64 {
            self.start();
            assert!(self.send(0x80) && self.send(register));
            self.start();
            assert!(self.send(0x81));
            let word = self.receive(count);
            self.stop();
            word
        }
    }

    #[test]
    fn reads_of_2_3_and_5_bytes_and_a_write() {
        let mut bus = Bus::new();
        assert_eq!(bus.read(DEVICE_ID, 2), 0x2281);
        assert_eq!(bus.read(VSHUNT, 3), 16_000 << 4);
        let energy = bus.monitor.peek(super::super::ENERGY).expect("register");
        assert!(energy > 0);
        assert_eq!(bus.read(super::super::ENERGY, 5), energy);
        bus.start();
        assert!(bus.send(0x80) && bus.send(SHUNT_CAL) && bus.send(0x01));
        assert_eq!(bus.monitor.peek(SHUNT_CAL), Some(0x1000));
        assert!(bus.send(0xC8));
        assert_eq!(bus.monitor.peek(SHUNT_CAL), Some(0x01C8));
        // A third byte is refused, and the slave waits for a START.
        assert!(!bus.send(0xFF) && !bus.send(0x80));
        bus.stop();
        assert_eq!(bus.monitor.peek(SHUNT_CAL), Some(0x01C8));
        // The pointer stays: a read without a write before it.
        bus.start();
        assert!(bus.send(0x81));
        assert_eq!(bus.receive(3), 0x01C8FF, "FFh behind the register");
        bus.stop();
        assert_eq!(bus.broken, []);
    }

    #[test]
    fn sixteen_addresses() {
        for own in 0..16_u8 {
            for asked in 0..128_u8 {
                let mut bus = Bus::new();
                bus.wires = [own & 3, own >> 2];
                bus.start();
                let ack = bus.send(asked << 1);
                assert_eq!(ack, asked == 0x40 | own, "{own:X} {asked:X}");
                assert_eq!(bus.send(DEVICE_ID), ack);
                assert_eq!(bus.slave.pointer(), if ack { DEVICE_ID } else { 0 });
                assert_eq!(bus.broken, []);
            }
        }
    }

    #[test]
    fn transfers_that_are_cut_change_nothing() {
        let mut bus = Bus::new();
        let before = bus.monitor.clone();
        // STOP inside of the pointer, after its 8th bit, and after one data byte.
        for bits in 0..8 {
            bus.start();
            assert!(bus.send(0x80));
            for _ in 0..bits {
                bus.clock(true);
            }
            bus.stop();
            assert_eq!(bus.slave.pointer(), 0, "{bits} bits");
        }
        bus.start();
        assert!(bus.send(0x80) && bus.send(SHUNT_CAL) && bus.send(0x55));
        bus.start();
        bus.stop();
        assert_eq!(bus.monitor, before);
        assert_eq!(bus.slave.pointer(), SHUNT_CAL);
        // One of two bytes of DIAG_ALRT: the flag stays, and is cleared by the whole read.
        assert_eq!(bus.read(DIAG_ALRT, 1), 0);
        assert_eq!(bus.monitor, before);
        assert_eq!(bus.read(DIAG_ALRT, 2), u64::from(CNVRF | MEMSTAT));
        assert_eq!(bus.read(DIAG_ALRT, 2), u64::from(MEMSTAT));
        // Reserved and read-only registers.
        assert_eq!(bus.read(0x20, 2), 0);
        bus.start();
        assert!(bus.send(0x80) && bus.send(DEVICE_ID) && bus.send(0) && bus.send(0));
        bus.stop();
        assert_eq!(bus.monitor.peek(DEVICE_ID), Some(0x2281));
        assert_eq!(bus.monitor.peek(CONFIG), Some(0));
        assert_eq!(bus.broken, []);
    }

    /// A pointer byte with one time too short: the limit, no ACK, and the pointer stays.
    fn violated(break_it: impl Fn(&mut Bus)) -> Vec<Limit> {
        let mut bus = Bus::new();
        break_it(&mut bus);
        assert!(!bus.send(0x55), "no ACK");
        assert_eq!(bus.slave.pointer(), 0);
        bus.stop();
        let broken = bus.broken.iter().map(|b| b.0).collect();
        bus.broken.clear();
        assert_eq!(bus.read(DEVICE_ID, 2), 0x2281, "the next transfer is good");
        assert_eq!(bus.broken, []);
        broken
    }

    #[test]
    fn every_time_that_is_too_short_is_named() {
        /// A clock with its low time before and after the change of SDA, and its high time.
        fn clock(bus: &mut Bus, bit: bool, times: [f64; 3]) {
            bus.wait(times[0]);
            bus.set(bit);
            bus.wait(times[1]);
            bus.scl(true);
            bus.wait(times[2]);
            bus.scl(false);
        }
        fn addressed(bus: &mut Bus) {
            bus.start();
            assert!(bus.send(0x80));
        }
        let with = |times: [f64; 3]| {
            violated(|bus| {
                addressed(bus);
                clock(bus, true, [0.3e-6, 1.3e-6, 0.9e-6]);
                clock(bus, false, times);
            })
        };
        // The same clocks with good times: bits 1 and 0, then 0Bh & 3Fh.
        let mut bus = Bus::new();
        addressed(&mut bus);
        for k in (0..8).rev() {
            clock(&mut bus, 0x8B >> k & 1 != 0, [0.3e-6, 1.3e-6, 0.9e-6]);
        }
        assert!(!bus.clock(true), "ACK");
        assert_eq!((bus.slave.pointer(), bus.broken.len()), (0x8B, 0));
        assert_eq!(with([5e-9, 1.6e-6, 0.9e-6]), [Limit::DataHold]);
        assert_eq!(with([1.55e-6, 0.05e-6, 0.9e-6]), [Limit::DataSetup]);
        assert_eq!(with([0.3e-6, 0.9e-6, 0.9e-6]), [Limit::Low]);
        assert_eq!(with([0.3e-6, 1.3e-6, 0.5e-6]), [Limit::High]);
        assert_eq!(with([0.3e-6, 1.1e-6, 0.9e-6]), [Limit::Clock]);
        let short_start = |bus: &mut Bus| {
            bus.wait(1e-6);
            bus.set(false);
            bus.wait(50e-9);
            bus.scl(false);
        };
        assert_eq!(violated(short_start), [Limit::StartHold]);
        let short_repeat = |bus: &mut Bus| {
            addressed(bus);
            bus.wait(0.3e-6);
            bus.set(true);
            bus.wait(1.3e-6);
            bus.scl(true);
            bus.wait(50e-9);
            bus.set(false);
            bus.wait(1e-6);
            bus.scl(false);
        };
        assert_eq!(violated(short_repeat), [Limit::StartSetup]);
        let short_stop = |bus: &mut Bus| {
            addressed(bus);
            bus.wait(0.3e-6);
            bus.set(false);
            bus.wait(1.3e-6);
            bus.scl(true);
            bus.wait(50e-9);
            bus.set(true);
            bus.wait(1e-6);
            bus.scl(false);
        };
        assert_eq!(violated(short_stop), [Limit::StopSetup]);
        let short_free = |bus: &mut Bus| {
            addressed(bus);
            bus.stop();
            bus.t -= 0.2e-6;
            bus.set(false);
            bus.wait(1e-6);
            bus.scl(false);
        };
        assert_eq!(violated(short_free), [Limit::BusFree]);
        // SDA rises just before SCL falls: a STOP and no free bus.
        let early = |bus: &mut Bus| {
            addressed(bus);
            clock(bus, true, [0.3e-6, 1.3e-6, 0.9e-6]);
            bus.wait(0.3e-6);
            bus.set(false);
            bus.wait(1.3e-6);
            bus.scl(true);
            bus.wait(0.9e-6);
            bus.set(true);
            bus.wait(3e-9);
            bus.scl(false);
        };
        assert_eq!(violated(early), [Limit::BusFree]);
    }

    #[test]
    fn hold_after_the_last_bit_of_the_pointer() {
        let mut bus = Bus::new();
        bus.start();
        assert!(bus.send(0x80));
        for k in (0..8).rev() {
            bus.clock(SHUNT_CAL >> k & 1 != 0);
        }
        bus.wait(5e-9);
        bus.set(true);
        assert_eq!(bus.broken.len(), 1);
        assert_eq!(bus.broken[0].0, Limit::DataHold);
        assert!(bus.clock(true), "no ACK");
        assert_eq!(bus.slave.pointer(), 0);
    }

    #[test]
    fn limits_that_are_refused() {
        assert!(I2cTiming::FAST.valid());
        let [scl, sda] = I2cTiming::FAST.shortest();
        assert!((scl - 200e-9).abs() < 1e-15 && (sda - 110e-9).abs() < 1e-15);
        for bad in [
            I2cTiming {
                low: 0.0,
                ..I2cTiming::FAST
            },
            I2cTiming {
                bus_free: f64::NAN,
                ..I2cTiming::FAST
            },
            I2cTiming {
                output_delay: 9e-9,
                ..I2cTiming::FAST
            },
        ] {
            assert!(!bad.valid());
        }
    }
}
