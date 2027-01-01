# ESP32-S3 demo board with real firmware

An ESP32-S3 runs its firmware in the emulator lohuwika-emu, LoHuWiKa simulates
the circuit around it ([co-simulation](../../docs/api/cosim.md)).

| Pin | Circuit | Firmware |
|---|---|---|
| GPIO2 | 330 Ω and a red LED to ground | toggles every 1 ms |
| GPIO43 (UART0 TX) | 10 kΩ to ground | 115200 baud 8N1: boot log of the chip, then `tick <n>` every 10 ms, `btn` after each rising edge on GPIO4 |
| GPIO4 | button line: step 0 V to 3.3 V at 58 ms behind 10 kΩ / 1 µF | input with interrupt |

Files: `circuit.cir` (circuit, measurements, limits), `cosim.toml` (pin map and
address of the emulator), `expected.json` (run report of a reference run).

## 1. Emulator and firmware

The emulator and the firmware (GPL) are in the repository
[lohuwika-emu](https://github.com/H-Held/lohuwika-emu), the firmware in
`examples/esp32s3/demo`. Linux or WSL. In a checkout of lohuwika-emu:

```sh
cargo build --release --locked
sh scripts/fetch-esp32.sh
sh scripts/build-examples-esp32.sh
```

`fetch-esp32.sh` downloads ESP-IDF and the toolchain and builds QEMU; the
first run takes a while. The result is the flash image
`downloads/examples/esp32s3/demo.bin`.

The emulator needs this flash image. The file `esp32s3-demo.elf` (next to it,
and the artifact `esp32s3-demo-elf` of the lohuwika-emu CI) holds only the
application, without boot loader and partition table. It is for
`lohuwika-emu mem`.

## 2. Start the emulator

In the checkout of lohuwika-emu:

```sh
target/release/lohuwika-emu serve --target esp32s3 --firmware downloads/examples/esp32s3/demo.bin --listen tcp:127.0.0.1:4000
```

It prints `listening on tcp:127.0.0.1:4000`, waits for one run and ends with it.
Start it again before each run. A missing firmware file, or the ELF instead of
the flash image, is an error of the emulator:

```text
error EMU018: firmware 'downloads/examples/esp32s3/demo.bin' is not a valid ESP32-S3 flash image
```

## 3. Run the circuit

In a second terminal, in the root of LoHuWiKa:

```sh
lohuwika run examples/esp32-demo/circuit.cir --cosim examples/esp32-demo/cosim.toml --events esp32-events.jsonl -o esp32.csv
```

Expected table, exit code 0:

```text
name   | value      | unit | min     | max     | result
iled   | 0.00426573 | A    | 0.004   | 0.006   | PASS
period | 0.002      | s    | 0.00196 | 0.00204 | PASS
tbtn   | 0.0138629  | s    | 0.0136  | 0.0142  | PASS
```

| Measurement | Expected | Simulated | `.check` |
|---|---|---|---|
| `iled`: LED current while on (`i(R1)`, max) | (3.3 V − 1.79 V) / (330 Ω + 25 Ω pin) = 4.25 mA | 4.266 mA | 4 mA to 6 mA |
| `period`: blink period at GPIO2 | 2 · 1 ms | 2.000 ms | 2 ms ± 2 % |
| `tbtn`: step until GPIO4 is high (0.75 · 3.3 V) | 10 ms · ln 4 = 13.86 ms | 13.863 ms | 13.6 ms to 14.2 ms |

`esp32-events.jsonl` holds every pin event. GPIO2 starts at about 53 ms (the
boot of the chip). From then on GPIO43 sends these lines:

```text
tick 0
tick 1
btn
tick 2
```

Without a running emulator the run stops with exit code 1:

```text
lohuwika: error E1020: endpoint u1: cannot connect to tcp:127.0.0.1:4000: Connection refused (os error 111)
```

On Windows and macOS the reason after the last colon has other words.

## Notes

- The button step comes 5 ms after the first GPIO2 edge. A step before the
  end of the boot is lost: the firmware only reports a rising edge, and GPIO4
  is already high when it starts to look.
- The LED is a diode model: 1.8 V at 5 mA, 2.0 V at 20 mA. The pin has 25 Ω
  (`r_out` in `cosim.toml`). 33 Ω instead of 330 Ω gives 22 mA: `iled`
  fails, exit code 3.
- The supply current of the chip is not simulated; V1 only feeds its bypass
  capacitor. The high level of the pins is `v_high` in `cosim.toml`.
- Compare your own run with `expected.json`: add `--report json report.json`.
  The measured values agree within 1 %.
- Run time: 2 s to 5 s, depending on the machine.
