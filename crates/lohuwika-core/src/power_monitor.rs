// SPDX-License-Identifier: LicenseRef-Apache-2.0-with-Commons-Clause
// Copyright 2026 The LoHuWiKa Authors
//! Measurement core and registers of a 20-bit power monitor (LoHuWiKa#098), compatible with
//! INA228 and INA229. Bus interfaces (I2C, SPI) read and write these registers.
//!
//! Facts: TI data sheets SLYS021A (sections 7.3.2 to 7.3.4, 7.6, 8.1.2) and SLYS023A. What they
//! leave open is marked `assumed`; the list is in `docs/api/power-monitor.md`.
//!
//! ```
//! use lohuwika_core::power_monitor::{Input, PowerMonitor, VSHUNT};
//! let mut m = PowerMonitor::new(0x5449, 0x2281);
//! let input = Input { shunt: 5e-3, bus: 12.0, temperature: 27.0 };
//! m.advance(0.0, input);
//! m.advance(10e-3, input);
//! assert_eq!(m.read(VSHUNT).unwrap() >> 4, 16000); // 5 mV / 312.5 nV
//! ```

pub mod i2c;
pub mod spi;

/// Register addresses.
pub const CONFIG: u8 = 0x00;
pub const ADC_CONFIG: u8 = 0x01;
pub const SHUNT_CAL: u8 = 0x02;
pub const SHUNT_TEMPCO: u8 = 0x03;
pub const VSHUNT: u8 = 0x04;
pub const VBUS: u8 = 0x05;
pub const DIETEMP: u8 = 0x06;
pub const CURRENT: u8 = 0x07;
pub const POWER: u8 = 0x08;
pub const ENERGY: u8 = 0x09;
pub const CHARGE: u8 = 0x0A;
pub const DIAG_ALRT: u8 = 0x0B;
pub const SOVL: u8 = 0x0C;
pub const SUVL: u8 = 0x0D;
pub const BOVL: u8 = 0x0E;
pub const BUVL: u8 = 0x0F;
pub const TEMP_LIMIT: u8 = 0x10;
pub const PWR_LIMIT: u8 = 0x11;
pub const MANUFACTURER_ID: u8 = 0x3E;
pub const DEVICE_ID: u8 = 0x3F;

/// Bits of [`DIAG_ALRT`].
pub const ALATCH: u16 = 1 << 15;
pub const CNVR: u16 = 1 << 14;
pub const SLOWALERT: u16 = 1 << 13;
pub const APOL: u16 = 1 << 12;
pub const ENERGYOF: u16 = 1 << 11;
pub const CHARGEOF: u16 = 1 << 10;
pub const MATHOF: u16 = 1 << 9;
pub const TMPOL: u16 = 1 << 7;
pub const SHNTOL: u16 = 1 << 6;
pub const SHNTUL: u16 = 1 << 5;
pub const BUSOL: u16 = 1 << 4;
pub const BUSUL: u16 = 1 << 3;
pub const POL: u16 = 1 << 2;
pub const CNVRF: u16 = 1 << 1;
pub const MEMSTAT: u16 = 1;

/// Bits of [`CONFIG`].
const RST: u16 = 1 << 15;
const RSTACC: u16 = 1 << 14;
const TEMPCOMP: u16 = 1 << 5;
const ADCRANGE: u16 = 1 << 4;

/// Flags of a limit, in [`DIAG_ALRT`].
const LIMIT_FLAGS: u16 = TMPOL | SHNTOL | SHNTUL | BUSOL | BUSUL | POL;
/// The bits of [`DIAG_ALRT`] that a write changes: ALATCH, CNVR, SLOWALERT, APOL.
const DIAG_WRITE: u16 = 0xF000;

/// Conversion times per code of VBUSCT, VSHCT and VTCT, in s.
const TIMES: [f64; 8] = [
    50e-6, 84e-6, 150e-6, 280e-6, 540e-6, 1052e-6, 2074e-6, 4120e-6,
];
/// Averages per code of AVG.
const AVERAGES: [u32; 8] = [1, 4, 16, 64, 128, 256, 512, 1024];

const SHUNT_LSB: f64 = 312.5e-9;
const BUS_LSB: f64 = 195.312_5e-6;
const TEMPERATURE_LSB: f64 = 7.812_5e-3;
/// Largest code of a signed 20-bit result.
const FULL_20: f64 = 524_287.0;
const FULL_24: f64 = 16_777_215.0;

/// What the chip measures at one point in time.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Input {
    /// IN+ against IN-, in V.
    pub shunt: f64,
    /// VBUS against GND, in V.
    pub bus: f64,
    /// Die temperature in °C.
    pub temperature: f64,
}

impl Input {
    /// Channels in the order of conversion (assumed): shunt, bus, temperature.
    fn channels(self) -> [f64; 3] {
        [self.shunt, self.bus, self.temperature]
    }
}

/// The conversion that runs now.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Conversion {
    channel: usize,
    start: f64,
    /// Integral of the input since `start`.
    area: f64,
}

/// See the [module](self).
#[derive(Debug, Clone, PartialEq)]
pub struct PowerMonitor {
    ids: [u16; 2],
    config: u16,
    adc_config: u16,
    shunt_cal: u16,
    shunt_tempco: u16,
    diag: u16,
    /// SOVL, SUVL, BOVL, BUVL, TEMP_LIMIT, PWR_LIMIT.
    limits: [u16; 6],
    /// Codes of shunt, bus and temperature in the registers.
    codes: [f64; 3],
    current: f64,
    power: f64,
    /// Unit: 16 LSB of POWER times 1 s.
    energy: f64,
    /// Unit: 1 LSB of CURRENT times 1 s.
    charge: f64,
    /// Time and input of the last point.
    time: f64,
    input: Input,
    running: Option<Conversion>,
    /// Values of the running sequence, and their sums over the sequences of an average.
    values: [f64; 3],
    sums: [f64; 3],
    done: u32,
    sequence_start: f64,
}

impl PowerMonitor {
    /// Monitor after power-on at t = 0, with the values of its two ID registers.
    #[must_use]
    pub fn new(manufacturer_id: u16, device_id: u16) -> Self {
        let mut m = Self {
            ids: [manufacturer_id, device_id],
            config: 0,
            adc_config: 0,
            shunt_cal: 0,
            shunt_tempco: 0,
            diag: 0,
            limits: [0; 6],
            codes: [0.0; 3],
            current: 0.0,
            power: 0.0,
            energy: 0.0,
            charge: 0.0,
            time: 0.0,
            input: Input::default(),
            running: None,
            values: [0.0; 3],
            sums: [0.0; 3],
            done: 0,
            sequence_start: 0.0,
        };
        m.reset();
        m
    }

    /// Power-on reset: all registers to their reset values, conversions start again.
    fn reset(&mut self) {
        self.config = 0;
        self.adc_config = 0xFB68;
        self.shunt_cal = 0x1000;
        self.shunt_tempco = 0;
        self.diag = MEMSTAT;
        self.limits = [0x7FFF, 0x8000, 0x7FFF, 0, 0x7FFF, 0xFFFF];
        self.codes = [0.0; 3];
        (self.current, self.power) = (0.0, 0.0);
        (self.energy, self.charge) = (0.0, 0.0);
        self.restart();
    }

    /// Size in bits of register `address`, `None` for a reserved address.
    #[must_use]
    pub fn bits(address: u8) -> Option<u32> {
        match address {
            VSHUNT | VBUS | CURRENT | POWER => Some(24),
            ENERGY | CHARGE => Some(40),
            CONFIG..=PWR_LIMIT | MANUFACTURER_ID | DEVICE_ID => Some(16),
            _ => None,
        }
    }

    /// Content of a register as the bus sends it, without the effects of a read. `None`:
    /// reserved address.
    #[must_use]
    pub fn peek(&self, address: u8) -> Option<u64> {
        // Two's complement of `bits` bits; the codes are whole numbers inside their range.
        let signed = |code: f64, bits: u32| (code as i64 as u64) & ((1 << bits) - 1);
        Some(match address {
            CONFIG => self.config.into(),
            ADC_CONFIG => self.adc_config.into(),
            SHUNT_CAL => self.shunt_cal.into(),
            SHUNT_TEMPCO => self.shunt_tempco.into(),
            VSHUNT => signed(self.codes[0], 20) << 4,
            VBUS => signed(self.codes[1], 20) << 4,
            DIETEMP => signed(self.codes[2], 16),
            CURRENT => signed(self.current, 20) << 4,
            POWER => signed(self.power, 24),
            ENERGY => signed(self.energy.floor(), 40),
            CHARGE => signed(self.charge.round(), 40),
            DIAG_ALRT => self.diag.into(),
            SOVL..=PWR_LIMIT => self.limits[usize::from(address - SOVL)].into(),
            MANUFACTURER_ID => self.ids[0].into(),
            DEVICE_ID => self.ids[1].into(),
            _ => return None,
        })
    }

    /// Read a register over the bus. Reading ENERGY, CHARGE or DIAG_ALRT clears flags.
    pub fn read(&mut self, address: u8) -> Option<u64> {
        let value = self.peek(address)?;
        match address {
            ENERGY => self.diag &= !ENERGYOF,
            CHARGE => self.diag &= !CHARGEOF,
            DIAG_ALRT => {
                self.diag &= !CNVRF;
                if self.diag & ALATCH != 0 {
                    self.diag &= !LIMIT_FLAGS;
                }
            }
            _ => {}
        }
        Some(value)
    }

    /// Size and content of a register for a bus transfer. A reserved address reads 0, 16 bits
    /// (assumed).
    fn latch(&self, address: u8) -> (u32, u64) {
        (
            Self::bits(address).unwrap_or(16),
            self.peek(address).unwrap_or(0),
        )
    }

    /// The master has the whole register with the content `latched`: clear its flags. A flag of
    /// DIAG_ALRT that it did not see stays (assumed).
    fn finish_read(&mut self, address: u8, latched: u64) {
        if address != DIAG_ALRT || self.peek(address) == Some(latched) {
            self.read(address);
        }
    }

    /// Write a 16-bit register over the bus, at the time of the last [`advance`](Self::advance).
    /// Read-only and reserved registers and bits keep their value, as in the chip.
    pub fn write(&mut self, address: u8, value: u16) {
        match address {
            CONFIG if value & RST != 0 => self.reset(),
            CONFIG => {
                if value & RSTACC != 0 {
                    (self.energy, self.charge) = (0.0, 0.0);
                    self.diag &= !(MATHOF | ENERGYOF | CHARGEOF);
                }
                self.config = value & 0x3FF0;
            }
            ADC_CONFIG => {
                self.adc_config = value;
                if self.enabled() != 0 {
                    self.diag &= !(CNVRF | MATHOF);
                }
                self.restart();
            }
            SHUNT_CAL => self.shunt_cal = value & 0x7FFF,
            SHUNT_TEMPCO => self.shunt_tempco = value & 0x3FFF,
            DIAG_ALRT => self.diag = (value & DIAG_WRITE) | (self.diag & !DIAG_WRITE),
            BOVL | BUVL => self.limits[usize::from(address - SOVL)] = value & 0x7FFF,
            SOVL..=PWR_LIMIT => self.limits[usize::from(address - SOVL)] = value,
            _ => {}
        }
    }

    /// Mode bits: bit 0 bus, bit 1 shunt, bit 2 temperature; 0: shutdown.
    fn enabled(&self) -> u16 {
        self.adc_config >> 12 & 7
    }

    fn continuous(&self) -> bool {
        self.adc_config >> 15 != 0
    }

    /// The first enabled channel from `from` on.
    fn channel(&self, from: usize) -> Option<usize> {
        const MODE_BIT: [u16; 3] = [1, 0, 2];
        (from..3).find(|&k| self.enabled() >> MODE_BIT[k] & 1 != 0)
    }

    /// Conversion time of `channel` in s.
    fn duration(&self, channel: usize) -> f64 {
        const SHIFT: [u16; 3] = [6, 9, 3];
        TIMES[usize::from(self.adc_config >> SHIFT[channel] & 7)]
    }

    /// Start the conversions again, after the delay CONVDLY.
    fn restart(&mut self) {
        let start = self.time + f64::from(self.config >> 6 & 0xFF) * 2e-3;
        self.sums = [0.0; 3];
        self.done = 0;
        self.begin(start);
    }

    /// Start a sequence of conversions.
    fn begin(&mut self, start: f64) {
        self.sequence_start = start;
        self.running = self.channel(0).map(|channel| Conversion {
            channel,
            start,
            area: 0.0,
        });
    }

    /// End of the running conversion in s; `None` in shutdown.
    #[must_use]
    pub fn next_conversion_end(&self) -> Option<f64> {
        self.running.map(|c| c.start + self.duration(c.channel))
    }

    /// The open-drain pin ALERT pulls low: a limit flag is set, or a conversion is ready and CNVR
    /// is set. APOL inverts it.
    #[must_use]
    pub fn alert_pulls_low(&self) -> bool {
        let ready = self.diag & CNVR != 0 && self.diag & CNVRF != 0;
        let active = self.diag & LIMIT_FLAGS != 0 || ready;
        active != (self.diag & APOL != 0)
    }

    /// Go on to time `t` (s) with `input` there; between two points the input is a straight
    /// line. Every result is the mean of its input over the conversion (assumed), and appears at
    /// the end of the conversion. A `t` not after the last one replaces the input only: a jump.
    pub fn advance(&mut self, t: f64, input: Input) {
        if t > self.time {
            let (t0, from, to) = (self.time, self.input.channels(), input.channels());
            let mut now = t0;
            while let Some(c) = self.running.filter(|c| c.start < t) {
                let end = c.start + self.duration(c.channel);
                let (a, b) = (now.max(c.start), end.min(t));
                let middle = (0.5 * (a + b) - t0) / (t - t0);
                let mean = from[c.channel] + (to[c.channel] - from[c.channel]) * middle;
                let area = c.area + mean * (b - a).max(0.0);
                if end > t {
                    self.running = Some(Conversion { area, ..c });
                    break;
                }
                self.finish(c.channel, area / (end - c.start), end);
                now = end;
            }
            self.time = t;
        }
        self.input = input;
    }

    /// The conversion of `channel` ended at `t` with the mean `value`.
    fn finish(&mut self, channel: usize, value: f64, t: f64) {
        self.values[channel] = value;
        self.sums[channel] += value;
        let averages = AVERAGES[usize::from(self.adc_config & 7)];
        if averages == 1 {
            self.codes[channel] = self.code(channel, value);
            self.calculate();
        }
        if self.diag & SLOWALERT == 0 || averages == 1 {
            self.compare(channel, self.code(channel, value));
        }
        if let Some(next) = self.channel(channel + 1) {
            self.running = Some(Conversion {
                channel: next,
                start: t,
                area: 0.0,
            });
            return;
        }
        // End of the sequence.
        if self.continuous() {
            self.accumulate(t - self.sequence_start);
        }
        self.done += 1;
        if self.done >= averages {
            for k in (0..3).filter(|_| averages > 1) {
                if self.channel(k) == Some(k) {
                    self.codes[k] = self.code(k, self.sums[k] / f64::from(averages));
                    if self.diag & SLOWALERT != 0 {
                        self.compare(k, self.codes[k]);
                    }
                }
            }
            self.calculate();
            self.compare_power();
            self.diag |= CNVRF;
            self.sums = [0.0; 3];
            self.done = 0;
            if !self.continuous() {
                self.running = None;
                return;
            }
        }
        self.begin(t);
    }

    /// Result code of `value`, at most full scale.
    fn code(&self, channel: usize, value: f64) -> f64 {
        match channel {
            0 if self.config & ADCRANGE != 0 => rounded(value / (SHUNT_LSB / 4.0), FULL_20),
            0 => rounded(value / SHUNT_LSB, FULL_20),
            1 => rounded(value / BUS_LSB, FULL_20).max(0.0),
            _ => rounded(value / TEMPERATURE_LSB, 32_767.0),
        }
    }

    /// Current of a shunt code, not limited. SHUNT_CAL = 0 gives 0, as in the chip.
    fn current_of(&self, shunt: f64) -> f64 {
        if self.shunt_cal == 0 {
            return 0.0;
        }
        let mut current = shunt * 4096.0 / f64::from(self.shunt_cal);
        if self.config & TEMPCOMP != 0 {
            let warmer = self.codes[2] * TEMPERATURE_LSB - 25.0;
            current /= 1.0 + warmer * f64::from(self.shunt_tempco) * 1e-6;
        }
        current
    }

    /// CURRENT and POWER from the registers VSHUNT and VBUS.
    fn calculate(&mut self) {
        let current = self.current_of(self.codes[0]);
        // POWER counts 3.2 LSB of CURRENT times 1 V; one LSB of VBUS is 3.2 V / 16384.
        let power = current.abs() * self.codes[1] / 16_384.0;
        if current.round().abs() > FULL_20 || power.round() > FULL_24 {
            self.diag |= MATHOF;
        }
        self.current = rounded(current, FULL_20);
        self.power = rounded(power, FULL_24);
    }

    /// Add one sequence of `seconds` to ENERGY and CHARGE, with its own values: not averaged.
    fn accumulate(&mut self, seconds: f64) {
        let of = |k: usize| {
            if self.channel(k) == Some(k) {
                self.code(k, self.values[k])
            } else {
                self.codes[k]
            }
        };
        let current = rounded(self.current_of(of(0)), FULL_20);
        let power = (current.abs() * of(1) / 16_384.0).min(FULL_24);
        self.energy += power * seconds / 16.0;
        self.charge += current * seconds;
        // Both start again from 0 after an overflow.
        const ENERGY_END: f64 = (1_u64 << 40) as f64;
        const CHARGE_END: f64 = (1_u64 << 39) as f64;
        if self.energy >= ENERGY_END {
            self.energy -= ENERGY_END;
            self.diag |= ENERGYOF;
        }
        if self.charge.round().abs() >= CHARGE_END {
            self.charge -= CHARGE_END.copysign(self.charge);
            self.diag |= CHARGEOF;
        }
    }

    /// Set or clear the flags of the limits of `channel`. The limits have 16 bits, the results
    /// up to 20: a shunt voltage at full scale is above the largest SOVL, so SHNTOL is set.
    fn compare(&mut self, channel: usize, code: f64) {
        let signed = |k: usize| f64::from(self.limits[k] as i16);
        match channel {
            0 => {
                let (over, under) = (signed(0) * 16.0, signed(1) * 16.0);
                self.flag(SHNTOL, code > over);
                self.flag(SHNTUL, code < under);
            }
            1 => {
                let (over, under) = (signed(2) * 16.0, signed(3) * 16.0);
                self.flag(BUSOL, code > over);
                self.flag(BUSUL, code < under);
            }
            _ => self.flag(TMPOL, code > signed(4)),
        }
    }

    fn compare_power(&mut self) {
        self.flag(POL, self.power > f64::from(self.limits[5]) * 256.0);
    }

    fn flag(&mut self, bit: u16, on: bool) {
        if on {
            self.diag |= bit;
        } else if self.diag & ALATCH == 0 {
            self.diag &= !bit;
        }
    }
}

/// Nearest whole number, at most `full` and at least `-full - 1`.
fn rounded(v: f64, full: f64) -> f64 {
    v.round().clamp(-full - 1.0, full)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn signed(raw: Option<u64>, bits: u32) -> i64 {
        let raw = raw.expect("register") as i64;
        raw - (raw >> (bits - 1) << bits)
    }

    fn input(shunt: f64, bus: f64) -> Input {
        Input {
            shunt,
            bus,
            temperature: 27.0,
        }
    }

    /// Monitor that saw `i` from 0 s to `t`.
    fn after(t: f64, i: Input) -> PowerMonitor {
        let mut m = PowerMonitor::new(0x5449, 0x2281);
        m.advance(0.0, i);
        m.advance(t, i);
        m
    }

    #[test]
    fn reset_values_and_sizes() {
        let mut m = PowerMonitor::new(0x5449, 0x2281);
        let want = [
            (CONFIG, 0, 16),
            (ADC_CONFIG, 0xFB68, 16),
            (SHUNT_CAL, 0x1000, 16),
            (SHUNT_TEMPCO, 0, 16),
            (VSHUNT, 0, 24),
            (VBUS, 0, 24),
            (DIETEMP, 0, 16),
            (CURRENT, 0, 24),
            (POWER, 0, 24),
            (ENERGY, 0, 40),
            (CHARGE, 0, 40),
            (DIAG_ALRT, 1, 16),
            (SOVL, 0x7FFF, 16),
            (SUVL, 0x8000, 16),
            (BOVL, 0x7FFF, 16),
            (BUVL, 0, 16),
            (TEMP_LIMIT, 0x7FFF, 16),
            (PWR_LIMIT, 0xFFFF, 16),
            (MANUFACTURER_ID, 0x5449, 16),
            (DEVICE_ID, 0x2281, 16),
        ];
        for (address, value, bits) in want {
            assert_eq!(m.read(address), Some(value), "{address:#x}");
            assert_eq!(PowerMonitor::bits(address), Some(bits), "{address:#x}");
        }
        for address in [0x12, 0x3D, 0x40, 0xFF] {
            assert_eq!((m.read(address), PowerMonitor::bits(address)), (None, None));
            m.write(address, 0xFFFF);
        }
        assert_eq!(m, PowerMonitor::new(0x5449, 0x2281));
    }

    #[test]
    fn writes_keep_read_only_registers_and_bits() {
        let mut m = after(10e-3, input(5e-3, 12.0));
        for address in [
            VSHUNT,
            VBUS,
            DIETEMP,
            CURRENT,
            POWER,
            ENERGY,
            CHARGE,
            MANUFACTURER_ID,
            DEVICE_ID,
        ] {
            let before = m.clone();
            m.write(address, 0xFFFF);
            assert_eq!(m, before, "{address:#x}");
        }
        for (address, want) in [
            (CONFIG, 0x3FF0),
            (SHUNT_CAL, 0x7FFF),
            (SHUNT_TEMPCO, 0x3FFF),
            (SOVL, 0xFFFF),
            (BOVL, 0x7FFF),
            (BUVL, 0x7FFF),
            (PWR_LIMIT, 0xFFFF),
        ] {
            m.write(address, if address == CONFIG { 0x3FFF } else { 0xFFFF });
            assert_eq!(m.read(address), Some(want), "{address:#x}");
        }
        // The flags are not writable, the four settings are.
        let mut m = PowerMonitor::new(0, 0);
        m.write(DIAG_ALRT, 0xFFFF);
        assert_eq!(m.read(DIAG_ALRT), Some(0xF001));
    }

    #[test]
    fn codes_of_both_ranges_and_full_scale() {
        for (config, shunt, want) in [
            (0, 5e-3, 16_000),
            (ADCRANGE, 5e-3, 64_000),
            (0, -5e-3, -16_000),
            (0, 0.2, 524_287),
            (0, -0.2, -524_288),
            (ADCRANGE, 0.05, 524_287),
        ] {
            let mut m = PowerMonitor::new(0, 0);
            m.write(CONFIG, config);
            m.advance(0.0, input(shunt, 12.0));
            m.advance(10e-3, input(shunt, 12.0));
            assert_eq!(signed(m.read(VSHUNT), 24) >> 4, want, "{shunt}");
            let over = m.read(DIAG_ALRT).expect("register") & u64::from(SHNTOL);
            assert_eq!(over != 0, want == 524_287, "{shunt}");
        }
        let mut m = after(10e-3, input(0.0, 12.0));
        assert_eq!(m.read(VBUS), Some(61_440 << 4));
        assert_eq!(m.read(DIETEMP), Some(3456));
        // VBUS is never negative.
        assert_eq!(after(10e-3, input(0.0, -1.0)).read(VBUS), Some(0));
    }

    #[test]
    fn result_only_at_the_end_of_a_conversion() {
        let mut m = PowerMonitor::new(0, 0);
        m.write(ADC_CONFIG, 0xA000 | 5 << 6); // shunt only, continuous, 1052 us
        m.advance(0.0, input(1e-3, 0.0));
        m.advance(1.5e-3, input(1e-3, 0.0));
        let old = Some(3200 << 4);
        assert_eq!(m.read(VSHUNT), old);
        // Step at 1.5 ms: inside the second conversion, which ends at 2.104 ms.
        m.advance(1.5e-3, input(5e-3, 0.0));
        m.advance(2.103e-3, input(5e-3, 0.0));
        assert_eq!(m.read(VSHUNT), old);
        assert_eq!(m.next_conversion_end(), Some(2.0 * 1052e-6));
        m.advance(2.105e-3, input(5e-3, 0.0));
        let between = m.read(VSHUNT).expect("register") >> 4;
        // Mean: 1 mV for 448 us, 5 mV for 604 us.
        assert!((between as f64 - 10_549.0).abs() <= 1.0, "{between}");
        m.advance(3.157e-3, input(5e-3, 0.0));
        assert_eq!(m.read(VSHUNT), Some(16_000 << 4));
    }

    #[test]
    fn one_large_step_equals_many_small_ones() {
        let at = |t: f64| input(t * 0.4, 5.0 + 20.0 * t);
        let (mut one, mut many) = (PowerMonitor::new(0, 0), PowerMonitor::new(0, 0));
        one.advance(0.1, at(0.1));
        for k in 0..=1000 {
            let t = f64::from(k) * 1e-4;
            many.advance(t, at(t));
        }
        // The first point of `one` is 0 V at t = 0, that of `many` 5 V: only the bus differs.
        assert_eq!(one.read(VSHUNT), many.read(VSHUNT));
        assert_eq!(one.read(CHARGE), many.read(CHARGE));
        assert_ne!(one.read(ENERGY), many.read(ENERGY));
    }

    #[test]
    fn averages_and_triggered_mode() {
        let mut m = PowerMonitor::new(0, 0);
        // Triggered shunt and bus, 50 us each, 4 averages.
        m.write(ADC_CONFIG, 0x3001);
        m.advance(0.0, input(0.0, 10.0));
        m.advance(200e-6, input(4e-3, 10.0));
        assert_eq!(m.read(VSHUNT), Some(0));
        assert_eq!(m.read(DIAG_ALRT), Some(1));
        m.advance(200e-6, input(4e-3, 10.0));
        m.advance(410e-6, input(4e-3, 10.0));
        // Shunt conversions 0-50, 100-150 us on the ramp, then twice 4 mV: 0.5, 2.5, 4, 4 mV.
        assert_eq!(m.read(VSHUNT), Some(8800 << 4));
        assert_eq!(m.read(DIAG_ALRT), Some(3));
        assert_eq!(m.read(DIAG_ALRT), Some(1), "read clears CNVRF");
        assert_eq!(m.next_conversion_end(), None);
        assert_eq!((m.read(ENERGY), m.read(CHARGE)), (Some(0), Some(0)));
        m.advance(1.0, input(0.0, 0.0));
        assert_eq!(m.read(VSHUNT), Some(8800 << 4), "single shot");
        // A new trigger measures again.
        m.write(ADC_CONFIG, 0x3000);
        m.advance(1.001, input(0.0, 0.0));
        assert_eq!(m.read(VSHUNT), Some(0));
    }

    #[test]
    fn conversion_delay() {
        let mut m = PowerMonitor::new(0, 0);
        m.write(CONFIG, 3 << 6);
        m.write(ADC_CONFIG, 0xA000);
        m.advance(0.0, input(5e-3, 0.0));
        m.advance(6.04e-3, input(5e-3, 0.0));
        assert_eq!(m.read(VSHUNT), Some(0));
        m.advance(6.06e-3, input(5e-3, 0.0));
        assert_eq!(m.read(VSHUNT), Some(16_000 << 4));
    }

    #[test]
    fn current_power_energy_charge() {
        // 10 A through 0.5 mOhm at 12 V, CURRENT_LSB 25 uA: SHUNT_CAL = 163.84.
        let (lsb, cal) = (25e-6, 164);
        for (config, cal) in [(0, cal), (ADCRANGE, 4 * cal)] {
            let mut m = PowerMonitor::new(0, 0);
            m.write(CONFIG, config);
            m.write(SHUNT_CAL, cal);
            m.write(ADC_CONFIG, 0xB000); // 50 us each: 1 s is a whole number of sequences
            m.advance(0.0, input(5e-3, 12.0));
            m.advance(1.0, input(5e-3, 12.0));
            let near = |v: f64, want: f64| assert!((v / want - 1.0).abs() < 5e-3, "{v} {want}");
            near((signed(m.read(CURRENT), 24) >> 4) as f64 * lsb, 10.0);
            near(m.read(POWER).expect("register") as f64 * 3.2 * lsb, 120.0);
            near(m.read(ENERGY).expect("register") as f64 * 51.2 * lsb, 120.0);
            near(signed(m.read(CHARGE), 40) as f64 * lsb, 10.0);
            m.write(CONFIG, config | RSTACC);
            assert_eq!((m.read(ENERGY), m.read(CHARGE)), (Some(0), Some(0)));
            assert_eq!(m.read(CONFIG), Some(config.into()), "clears itself");
            // Current the other way: charge below 0, power and energy above.
            m.advance(1.0, input(-5e-3, 12.0));
            m.advance(2.0, input(-5e-3, 12.0));
            near(signed(m.read(CHARGE), 40) as f64 * lsb, -10.0);
            near(m.read(ENERGY).expect("register") as f64 * 51.2 * lsb, 120.0);
            // SHUNT_CAL = 0
            m.write(SHUNT_CAL, 0);
            m.advance(2.1, input(5e-3, 12.0));
            assert_eq!((m.read(CURRENT), m.read(POWER)), (Some(0), Some(0)));
            m.write(CONFIG, RST);
            assert_eq!(m.read(SHUNT_CAL), Some(0x1000));
        }
    }

    #[test]
    fn data_sheet_example_and_temperature_compensation() {
        // Section 8.2.2.3: 10 A, 16.2 mOhm, SHUNT_CAL 4050: CURRENT 524288 is just above full.
        let mut m = PowerMonitor::new(0, 0);
        m.write(SHUNT_CAL, 4050);
        m.advance(0.0, input(0.081, 48.0));
        m.advance(0.01, input(0.081, 48.0));
        assert_eq!(m.read(CURRENT), Some(262_144 << 4));
        // 1000 ppm/K at 125 °C: 10 % more resistance.
        m.write(SHUNT_TEMPCO, 1000);
        m.write(CONFIG, TEMPCOMP);
        let hot = Input {
            temperature: 125.0,
            ..input(0.081, 48.0)
        };
        m.advance(0.01, hot);
        m.advance(0.03, hot);
        assert_eq!(m.read(CURRENT), Some(238_313 << 4));
    }

    #[test]
    fn overflow_of_current_energy_and_charge() {
        let mut m = PowerMonitor::new(0, 0);
        m.write(SHUNT_CAL, 1);
        m.advance(0.0, input(0.1, 80.0));
        m.advance(0.01, input(0.1, 80.0));
        assert_eq!(m.read(CURRENT), Some(524_287 << 4));
        assert_ne!(m.read(DIAG_ALRT).expect("register") as u16 & MATHOF, 0);
        m.write(CONFIG, RSTACC);
        assert_eq!(m.read(DIAG_ALRT).expect("register") as u16 & MATHOF, 0);
        m.energy = (1_u64 << 40) as f64 - 1.0;
        m.charge = (1_u64 << 39) as f64 - 1.0;
        m.advance(0.02, input(0.1, 80.0));
        let of = ENERGYOF | CHARGEOF;
        assert_eq!(m.peek(DIAG_ALRT).expect("register") as u16 & of, of);
        assert!(m.read(ENERGY).expect("register") < 1 << 20);
        assert_eq!(m.peek(DIAG_ALRT).expect("register") as u16 & of, CHARGEOF);
        assert!(signed(m.read(CHARGE), 40) >= 0);
        assert_eq!(m.peek(DIAG_ALRT).expect("register") as u16 & of, 0);
    }

    #[test]
    fn limits_and_latch() {
        let flags = |m: &PowerMonitor| m.peek(DIAG_ALRT).expect("register") as u16 & LIMIT_FLAGS;
        let mut m = PowerMonitor::new(0, 0);
        m.write(BOVL, 3520); // 11 V
        m.write(BUVL, 1600); // 5 V
        m.write(SOVL, 1000); // 5 mV
        m.write(SUVL, (-1000_i16) as u16);
        m.write(TEMP_LIMIT, 12_800); // 100 °C
        m.write(PWR_LIMIT, 1);
        let mut t = 0.0;
        let mut see = |m: &mut PowerMonitor, i: Input| {
            m.advance(t, i);
            t += 10e-3;
            m.advance(t, i);
            flags(m)
        };
        assert_eq!(see(&mut m, input(0.0, 10.0)), 0);
        assert_eq!(see(&mut m, input(0.0, 12.0)), BUSOL);
        assert_eq!(see(&mut m, input(0.0, 4.0)), BUSUL);
        assert_eq!(see(&mut m, input(6e-3, 10.0)), SHNTOL | POL);
        assert_eq!(see(&mut m, input(-6e-3, 0.0)), SHNTUL | BUSUL);
        let hot = Input {
            temperature: 101.0,
            ..input(0.0, 10.0)
        };
        assert_eq!(see(&mut m, hot), TMPOL);
        // Transparent: a read does not clear, the next result does. Latched: the other way.
        m.read(DIAG_ALRT);
        assert_eq!(flags(&m), TMPOL);
        m.write(DIAG_ALRT, ALATCH);
        assert_eq!(see(&mut m, input(0.0, 10.0)), TMPOL);
        m.read(DIAG_ALRT);
        assert_eq!(flags(&m), 0);
    }

    #[test]
    fn alert_pin_follows_flags_and_polarity() {
        let mut m = after(10e-3, input(5e-3, 12.0));
        assert!(!m.alert_pulls_low(), "conversion ready alone is no alert");
        m.write(DIAG_ALRT, CNVR);
        assert!(m.alert_pulls_low());
        m.read(DIAG_ALRT);
        assert!(!m.alert_pulls_low());
        m.write(DIAG_ALRT, APOL);
        assert!(m.alert_pulls_low());
        m.write(BOVL, 3520); // 11 V
        m.advance(20e-3, input(5e-3, 12.0));
        assert!(!m.alert_pulls_low());
        m.write(DIAG_ALRT, 0);
        assert!(m.alert_pulls_low());
    }

    #[test]
    fn slow_alert_compares_the_average() {
        for (slow, want) in [(0, SHNTOL), (SLOWALERT, 0)] {
            let mut m = PowerMonitor::new(0, 0);
            m.write(SOVL, 1000); // 5 mV
            m.write(ADC_CONFIG, 0xA001); // shunt, 50 us, 4 averages
            m.write(DIAG_ALRT, slow | ALATCH);
            // 8 mV in the first of four conversions: mean 2 mV.
            for (t, v) in [(0.0, 8e-3), (50e-6, 8e-3), (50e-6, 0.0), (210e-6, 0.0)] {
                m.advance(t, input(v, 0.0));
            }
            let flags = m.read(DIAG_ALRT).expect("register") as u16;
            assert_eq!(flags & SHNTOL, want);
            assert_eq!(m.read(VSHUNT), Some(6400 << 4));
        }
    }
}
