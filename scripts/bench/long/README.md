# Long runs

LoHuWiKa#364. Runs of 2 s simulated time and where their wall time goes. In runs this long the start hardly counts.

| Netlist | Circuit | Firmware |
|---|---|---|
| `linear.cir` | square wave through a filter of R, L and C | - |
| `converter.cir` | buck converter with switch and diode, 50 kHz | - |
| `cosim_small.cir` | MOSFET and load at a pin with PWM | yes |
| `cosim_board.cir` | the converter, and the MOSFET at a pin with PWM on its output | yes |

```sh
python scripts/bench/long/bench.py <lohuwika> [<other lohuwika>] --same \
    --emulator <lohuwika-emu> --firmware <pwm.hex> --folder <checkout of lohuwika-emu>
```

- Emulator and firmware come from [lohuwika-emu](https://github.com/H-Held/lohuwika-emu): target `atmega328p`, example
  `downloads/examples/avr/pwm.hex` of its build. The script starts and ends the emulator.
- Without the emulator: `--only linear --only converter`. A missing emulator is an error before the first run.
- `--stop 0.1` simulates 0.1 s for a quick look. `--same` compares the CSV files of the binaries.
- Parts: `start` (read, parse, plan), `solver`, `exchange`, `emulator`, `output`, from `--timing`
  ([timing.md](../../../docs/api/timing.md)). They must add up to the measured wall time within 5 %.
- Nothing else may run on the machine.
