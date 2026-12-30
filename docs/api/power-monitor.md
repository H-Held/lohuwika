# Power monitor: registers, I²C and SPI of the library parts

Read current, power, energy and charge the way firmware sees them. The parts convert like the chip
and fill its registers:

| Part | Compatible with | Registers through | Ticket |
|---|---|---|---|
| `generic_power_monitor_20bit` | INA228 | Rust interface | LoHuWiKa#098 |
| `generic_power_monitor_20bit_i2c` | INA228 | [I²C](#i2c), Rust interface | LoHuWiKa#238 |
| `generic_power_monitor_20bit_spi` | INA229 | [SPI](#spi-and-alert), Rust interface | LoHuWiKa#099 |

```spice
10 A through 0.5 mOhm on a 12 V bus
V1 bus 0 12
VS vs 0 3.3
XU1 bus load bus vs 0 generic_power_monitor_20bit
Rshunt bus load 0.5m
I1 load 0 10
.tran 1m 1
.end
```

This part has no bus pins: its registers are read and written through the Rust interface. The other
two have pins for a master too.

```rust
let mut run = Transient::new();
run.start(&circuit, &settings)?;
run.power_monitor("xu1")?.write(SHUNT_CAL, 164);   // CURRENT_LSB 25 uA
run.advance_to(1.0)?;
let energy = run.power_monitor("xu1")?.read(ENERGY); // 16 * 3.2 * CURRENT_LSB per count
```

- `write` acts from the time reached on. `read` clears flags as the chip does, `peek` does not.
  A reserved address reads `None`.
- Errors: `E0352: power_monitor called before start`,
  `E0358: power_monitor: no power monitor '<name>'`.
- Without a part of the library: `Circuit::power_monitor`. The core alone:
  `lohuwika_core::power_monitor::PowerMonitor`.
- A circuit with a power monitor runs on the general solver, not on the compiled one.
- Part format: [SPEC.md, section 9.6](../../library/SPEC.md#96-register-models-registers).

## I2C

```spice
XU1 inp inn vbus vs gnd sda scl alert a0 a1 generic_power_monitor_20bit_i2c
```

The part decodes the voltages at its pins, so any master works: sources and switches, other parts, a
co-simulated controller. SDA, SCL and ALERT need pull-up resistors. Example with a master made of
sources and switches: [ina228-shunt](../../examples/ina228-shunt/README.md). ALERT works as
[with SPI](#spi-and-alert).

Facts from the data sheet SLYS021A:

| Fact | Section |
|---|---|
| The address is 40h + 4 · A1 + A0. A pin counts 0 at GND, 1 at VS, 2 at SDA, 3 at SCL. It is sampled in every transfer. | 7.5.1 |
| Write: address, register pointer, 2 data bytes. Each byte gets an ACK. | 7.5.1.1 |
| Read: the register of the pointer, 2, 3 or 5 bytes, MSB first. The pointer stays up to the next write. | 7.5.1.1 |
| The part never stretches the clock and has no error check byte (PEC). | 7.5.1.1 |
| The clock has at most 400 kHz in standard and fast mode. | 6.6 |
| Shortest times: SCL low 1300 ns, SCL high 600 ns, START hold, START setup and STOP setup 100 ns, bus free 600 ns, data hold 10 ns, data setup 100 ns. | 6.6 |
| SDA and SCL are high above 1.2 V and low below 0.4 V. | 6.5 |
| DEVICE_ID is 2281h. | 7.6.1 |

- Another address: no ACK, SDA stays high.
- A time that is too short: `notice: <ref>: I2C timing violation at <t> s (<what>)`, once per instance and
  limit. `<what>` names the limit, the value and the minimum, for example
  `data hold time 5e-09 s below minimum 1e-08 s`. The part gives no ACK and ignores the bus up to the
  next START. What was complete before stays.
- Fast-mode plus (1 MHz): the data sheet does not have it. `fast_plus=1` takes the times of the I²C bus
  specification (UM10204, table of the bus timing) for it. Without it a clock of 1 MHz gives the notice.
- The run gets a point at every edge of SCL and SDA. [Pulses inside of a step](#pulses-inside-of-a-step)
  are not lost for the sources named there.
- Without a part of the library: `Circuit::power_monitor_i2c`. The slave alone:
  `lohuwika_core::power_monitor::i2c::I2cSlave`.

Assumptions, not in the data sheet:

| Point | Model |
|---|---|
| Input between 0.4 V and 1.2 V | keeps its level. All times count between changes of the level |
| Levels of A0 and A1 | as SDA and SCL |
| When SDA changes | 100 ns after SCL fell |
| When the pointer or a write counts | at the 9th rising edge of SCL after its last byte. A START or STOP before drops it |
| Value of a read | taken at the 9th rising edge after the address |
| When a read clears flags | at the 9th rising edge after its last byte. A flag of DIAG_ALRT that comes in between stays |
| Read behind the last byte | ones |
| Write behind the second data byte | no ACK, no effect |
| Reserved register | reads 0, 16 bits; a write has no effect |
| Output resistance | SDA and ALERT 50 Ω (parameters `r_sda`, `r_alert`). The data sheet allows 0.4 V at 3 mA |
| Input resistance | 10 MΩ (parameter `r_in`). The data sheet allows 1 µA |

Not modelled: high-speed mode (its master code gets no ACK, faster transfers give the notice), the SMBus
alert response address, spike filters, the lowest clock of 1 kHz, longest rise, fall and hold times, the
100 ns more hold time that an address pin at SDA needs.

## SPI and ALERT

```spice
XU1 inp inn vbus vs gnd cs sclk sdi sdo alert generic_power_monitor_20bit_spi
```

The part decodes the voltages at its pins. The master can be anything that drives them: sources, other
parts, a co-simulated controller. Example with a master made of sources:
[ina229-shunt](../../examples/ina229-shunt/README.md).

Facts from the data sheet SLYS023A:

| Fact | Section |
|---|---|
| A frame starts when CS falls and ends when CS rises. | 7.5.1 |
| SDI is sampled on the falling edge of SCLK. SDO changes on the rising edge. This is SPI mode 1. | 7.5.1 |
| The first 8 bits are the address (6 bits), a 0 and the read bit. 1 is a read, 0 a write. | 7.5.1.1 |
| Data goes MSB first. A read has as many data bits as the register (16, 24 or 40), a write has 16. | 7.5.1, 7.5.1.1 |
| During a write SDO shows the old value. During the first 8 bits it is 0. | 7.5.1, 7.5.1.1 |
| SDO has a high impedance while CS is high. CS may stay low all the time. | 7.5.1, 6.6 |
| The clock has at most 10 MHz. | 6.6 |
| An input is high above 1.2 V and low below 0.4 V. | 6.5 |
| ALERT is an open drain. The bits ALATCH, CNVR, SLOWALERT and APOL of DIAG_ALRT set what it shows. | 7.3.7, 7.6.1.12 |
| DEVICE_ID is 2291h. | 7.6.1.20 |

- CS rises before the last bit: the frame is dropped, no register changes and no flag is cleared.
- A master in another mode reads shifted data. This is no error.
- Clock above the maximum: `notice: <ref>: SPI clock <f> Hz above maximum <fmax> Hz at <t> s`, once per
  instance. The frame is decoded all the same. `<f>` is the frequency between two rising edges.
- The run gets a point at every edge of CS and SCLK while the part is selected, and at every end of a
  conversion. An edge is found to 1e-6 of the largest step: 1 ns with 1 ms. See
  [pulses inside of a step](#pulses-inside-of-a-step).
- Without a part of the library: `Circuit::power_monitor_spi`, `Circuit::power_monitor_alert`. The slave
  alone: `lohuwika_core::power_monitor::spi::SpiSlave`.

Assumptions, not in the data sheet:

| Point | Model |
|---|---|
| Input between 0.4 V and 1.2 V | keeps its level |
| When a write counts | at its last falling edge of SCLK |
| When a read clears flags | at its last falling edge. The value is taken after the 8th bit. A flag of DIAG_ALRT that comes in between stays |
| Clocks after a complete frame, CS still low | start a new frame |
| Reserved address | reads 0, 16 bits; a write has no effect |
| Reserved bit of the command is 1 | no effect |
| SDO during a write to a register with 24 or 40 bits | its first 16 bits |
| CS low at t = 0 | the first frame starts at t = 0 |
| Output resistance | SDO 30 Ω, ALERT 100 Ω (parameters `r_sdo`, `r_alert`). The data sheet allows 0.4 V at 1 mA |
| Input resistance | 10 MΩ (parameter `r_in`). The data sheet allows 1 µA |

Not modelled: delay and rise time of SDO (at most 25 ns and 15 ns in section 6.6), setup and hold times,
shortest high and low times of SCLK.

### Pulses inside of a step

An edge is seen from the two ends of a step, so no step may hide a whole pulse of CS or SCLK
(LoHuWiKa#279), or of SCL or SDA (LoHuWiKa#238). The largest step of `.tran` does not matter for these sources:

| Source at the pin | How |
|---|---|
| `PULSE`, `PWL`, a pin of `--cosim` | the run has a point at every corner |
| `SIN` | a point at every highest and lowest value |
| B source of the time | looked at in steps of at most 19 ns; a point where it turns from rising to falling or back |
| `SIN` or B source behind other parts (filter, comparator, E source) | the same, and more points before each turn, because the parts can delay it |

Before CS falls only the sources of CS count, and B sources are looked at every 0.6 µs or closer. Only circuits
with such a part take these points, and only when such a source acts on one of these pins. The look at a B source costs
time also when it is quiet: about 7 s for each simulated second with CS low.

With I²C both lines always count. B sources are looked at in steps of a quarter of the shortest legal pulse,
at most half more: SCL 50 ns, SDA 27.5 ns.

A source that is too fast for this gives, once per instance,
`notice: <ref>: SPI pulses can be missed: a source at <CS|SCLK> changes faster than <f> Hz at <t> s`.
`<f>` is twice the highest clock of the part: 20 MHz. With I²C the text has `I2C`, `SCL` or `SDA`, and 800 kHz. A `SIN` directly at the pin has no such limit.

Still possible, without a notice. Set the largest step below half of the shortest pulse then:

- a single pulse of a B source that is shorter than 19 ns, or shorter than 0.6 µs at CS while CS is high
- a clock that no source of the time drives (an oscillator of LC, RC or logic): its pulses are only as sure as the
  error control of the step, and with a fixed step as the step
- a part that makes more pulses than its source has (a frequency multiplier), or that delays by a time that changes
- a clock that a state machine makes from such a source: see
  [state machines](library.md#state-machines)

## What the data sheet leaves open

These points are assumptions. The facts are from SLYS021A, sections 7.3, 7.6 and 8.1.

| Point | Model |
|---|---|
| Order in a sequence | shunt, bus, temperature |
| Filter of the converter | mean of the input over the conversion time |
| Rounding | nearest code; ENERGY rounds down |
| Shunt voltage above the range | full scale, `SHNTOL` in DIAG_ALRT |
| VBUS below 0 V, above 102.4 V | 0, full scale |
| ENERGY and CHARGE | added at the end of every sequence from its values without averaging; not in triggered mode |
| CURRENT or POWER too large | full scale, `MATHOF` in DIAG_ALRT |
| MODE after a triggered conversion | reads as written |
| Die temperature | [circuit temperature](temperature.md), default 27 °C; no self-heating |

Not modelled: noise, offset and gain errors, the start-up time of 300 µs, reset at a low supply
voltage, the lower supply current in shutdown.
