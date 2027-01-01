# Examples

Working circuits to start from. Each folder has `circuit.cir` and a
`README.md` with the command and the expected values. Every netlist has
`.meas` lines with `.check` limits (docs/api/measurements.md), so
`lohuwika run` ends with exit code 0 only when the circuit behaves as described.
`esp32-demo` also needs the emulator and the option `--cosim`, see its README.
Examples with library parts need `--library library`; `esp32s3-power` also
`--power`, see its README.

| Folder | Circuit | Shows |
|---|---|---|
| [rc-lowpass](rc-lowpass/README.md) | RC low-pass, τ = 1 ms | step response, rise time, exact values |
| [buck-12v-to-5v](buck-12v-to-5v/README.md) | buck converter 12 V → 5 V, 100 kHz, 1 A | switching, start-up, output ripple |
| [led-pwm](led-pwm/README.md) | LED dimmed by 1 kHz PWM through a MOSFET | diode and MOSFET models, average current, duty cycle |
| [opamp-inverting](opamp-inverting/README.md) | inverting amplifier, gain −10 | op-amp as controlled source, sine input |
| [emc-immunity](emc-immunity/README.md) | 5 V regulator, TVS diode, surge 1 kV line-line | interference sources (LoHuWiKa#104), protection check |
| [emi-buck](emi-buck/README.md) | buck converter with input filter on an artificial network | conducted emissions against CISPR 25 class 5, with and without filter (LoHuWiKa#105) |
| [ina228-shunt](ina228-shunt/README.md) | 10 A through a 0.5 mΩ shunt on 12 V, power monitor with I²C | I²C master made of sources and open-drain switches, current read from the registers (LoHuWiKa#238) |
| [ina229-shunt](ina229-shunt/README.md) | 10 A through a 0.5 mΩ shunt on 12 V, power monitor with SPI | SPI master made of sources, current read from the registers (LoHuWiKa#099) |
| [esp32-demo](esp32-demo/README.md) | ESP32-S3 with LED, UART and button line | real firmware in the emulator lohuwika-emu, co-simulation (LoHuWiKa#058) |
| [esp32s3-power](esp32s3-power/README.md) | ESP32-S3 supply current: light sleep, Wi-Fi TX, CPU clock | supply current per power state, from a stimulus file and from real firmware (LoHuWiKa#106) |
| [pcb-coil](pcb-coil/README.md) | step into a spiral in the copper of a KiCad board | inductance and resistance from the board file, `.board` and `coil=` (LoHuWiKa#178) |
| [fuse-cascade](fuse-cascade/README.md) | 200 A and 300 A by a screw into a row of 25 A fuses on a board | current and heat of a board, fuses that blow one after the other; no netlist, run with `lohuwika layout scenario` (LoHuWiKa#039) |
| [fan-board](fan-board/README.md) | fan and LED controller board, KiCad schematic; battery, fan and LED strip as devices on its connectors | project file `fan-board.lohuwika.toml`: devices on connector pins, stimulus, tests with a device probe (LoHuWiKa#335) |
| [ci](ci/README.md) | GitHub Action and GitLab CI | circuit tests in CI (LoHuWiKa#056) |

```sh
lohuwika run examples/rc-lowpass/circuit.cir -o rc.csv
```

The test `examples_run` (`crates/lohuwika-cli/tests/examples.rs`) runs every
`examples/*/circuit.cir` with the release build (with `--library library`, and
`--power power.csv` when the folder has one) and checks exit code 0, a
`README.md`, at least one `.check` and a run time under 10 s.
A folder with `cosim.toml` needs a running endpoint: there the test checks that
the run comes as far as the connection (E1020). Its own test is
`crates/lohuwika-cli/tests/esp32_demo.rs`.
