# Power monitor: registers and SPI of the library parts

Read current, power, energy and charge the way firmware sees them. Both parts convert like the chip
and fill its registers:

| Part | Compatible with | Registers through | Ticket |
|---|---|---|---|
| `generic_power_monitor_20bit` | INA228 | Rust interface | LoHuWiKa#098 |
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

The registers are read and written through the Rust interface. The pins for I²C come with
LoHuWiKa#238.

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
  conversion. An edge is found to 1e-6 of the largest step: 1 ns with 1 ms.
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
| Die temperature | 27 °C, no thermal model |

Not modelled: noise, offset and gain errors, the start-up time of 300 µs, reset at a low supply
voltage, the lower supply current in shutdown.
