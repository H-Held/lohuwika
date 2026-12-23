# Current over I²C: INA228 at a 0.5 mΩ shunt

10 A flow through 0.5 mΩ on a 12 V bus. The library part `generic_power_monitor_20bit_i2c`
(compatible with INA228) measures them, an I²C master reads the register CURRENT every 10 ms
([docs/api/power-monitor.md](../../docs/api/power-monitor.md), LoHuWiKa#238).

| File | Content |
|---|---|
| `circuit.cir` | supply, shunt, load, monitor, pull-up resistors, receiver and checks |
| `i2c_master.inc` | the master as voltage sources: controls of its open-drain switches at SDA and SCL, and the weights of the receiver |
| `i2c_master.py` | writes `i2c_master.inc` |

```sh
lohuwika run --library library examples/ina228-shunt/circuit.cir -o i2c.csv
```

Expected: `i_10ms`, `i_20ms` and `i_30ms` are 10 (limits ± 0.5 %), exit code 0.

- **Transfers:** at 0.1 ms the master writes SHUNT_CAL = 200. That makes CURRENT_LSB 2⁻¹⁵ A
  (30.5 µA). At 10, 20 and 30 ms it sets the register pointer to CURRENT, sends a repeated START
  and reads 3 bytes. The clock is 400 kHz, the address is 40h.
- **Receiver:** `v(weight)` has the value of each bit in ampere while SCL is high.
  `v(bits)` keeps the bits that are 1. Its average over one read is the current: 1 V is 1 A.
- **No answer:** when the monitor does not answer, SDA stays high and the result is the value of a
  word of ones, about 0 A. The checks fail then.
- **Other transfers:** change the calls at the end of `i2c_master.py` and run
  `python3 examples/ina228-shunt/i2c_master.py`.
