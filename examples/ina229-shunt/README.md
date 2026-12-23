# Current over SPI: INA229 at a 0.5 mΩ shunt

10 A flow through 0.5 mΩ on a 12 V bus. The library part `generic_power_monitor_20bit_spi`
(compatible with INA229) measures them, an SPI master reads the register CURRENT
([docs/api/power-monitor.md](../../docs/api/power-monitor.md), LoHuWiKa#099).

| File | Content |
|---|---|
| `circuit.cir` | supply, shunt, load, monitor, receiver and checks |
| `spi_master.inc` | the master as voltage sources: CS, SCLK, SDI and the weights of the receiver |
| `spi_master.py` | writes `spi_master.inc` |

```sh
lohuwika run --library library examples/ina229-shunt/circuit.cir -o spi.csv
```

Expected: `i_10ms`, `i_20ms` and `i_30ms` are 10 (limits ± 0.5 %), exit code 0.

- **Frames:** at 0.1 ms the master writes SHUNT_CAL = 200. That makes CURRENT_LSB 2⁻¹⁵ A
  (30.5 µA). At 10, 20 and 30 ms it reads CURRENT. The clock is 1 MHz.
- **Receiver:** `v(weight)` has the value of each bit in ampere while the master samples it.
  `v(bits)` keeps the bits that are 1. Its average over one read is the current: 1 V is 1 A.
- **Other frames:** change the calls of `frame` in `spi_master.py` and run
  `python3 examples/ina229-shunt/spi_master.py`.
