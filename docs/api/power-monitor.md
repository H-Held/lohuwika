# Power monitor: registers of the library part

Read current, power, energy and charge the way firmware sees them: `generic_power_monitor_20bit`
(compatible with INA228) converts like the chip and fills its registers. Ticket: LoHuWiKa#098.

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

The registers are read and written through the Rust interface. The pins for I²C and ALERT come with
LoHuWiKa#238, SPI with LoHuWiKa#099.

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
