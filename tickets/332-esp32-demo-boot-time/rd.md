# 332 - ESP32-S3 demo: boot of the real firmware now ends at 53 ms

- Status: in-progress
- Difficulty: easy (four files, times only; the evidence is measured)
- Task: none
- Requested by: dennisclaude1 (emu `dev` red since 2026-12-25)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/332-esp32-demo-boot-time
- Merge into: dev
- Needs: none
- Related: 058, emu#053, emu#052, emu#020
- Decision: [2026-12-25-332-esp32-demo-boot-time](../../decisions/closed/2026-12-25-332-esp32-demo-boot-time.md)
- Version impact: Z

## Goal

`examples/esp32-demo` and its test `esp32_demo` fit the boot time of the
current emulator. The CI job "Emulators" of lohuwika-emu runs this test with
the real firmware. It fails on emu `dev` since 2026-12-25 (first failed run:
51711928636 at emu 0339da6; still on 40e3123 and 50108af).

## Cause (measured 2026-12-25)

Two emu merges changed when the firmware starts. Both make the emulator closer
to the chip, and Henry accepted their new boot times for the emu golden file
(emu `decisions/closed/2026-12-19-053-power-trace-golden.md`, answer A).

| emu state | first GPIO2 edge | GPIO2 edges up to 70 ms | text from the first edge |
|---|---|---|---|
| 35c496f (last green) | 43.0036 ms | 27 | `tick 0`, `tick 1`, `btn`, `tick 2` |
| 63a0462 (+ emu#053, CCOUNT at 240 MHz) | 33.0036 ms | 37 | `tick 0`, `tick 1`, `tick 2`, `btn`, `tick 3` |
| 4e4da3e (+ emu#052, UART TX at the line rate) | 52.0036 ms | 18 | `tick 0`, `btn`, `tick 1` |
| c7fd1e4 (`dev`) | 53.0036 ms | 17 | `tick 0`, `btn`, `tick 1` |

- emu#053: waits counted in CPU cycles got their real length: 10 ms earlier.
- emu#052: the 230 bytes of boot log before the first edge now take their wire
  time at 115200 baud 8N1 (230 · 86.8 us = 20.0 ms): 19 ms later.
- After 4e4da3e one more merge moved the start by less than 1 ms; the firmware
  starts at the next whole millisecond, so the edge moved from 52 to 53 ms.
  Not bisected further, the 1 ms is inside the new margin.
- The emulator is not wrong. A revert of emu#052 or emu#053 would make it wrong
  again.

## Requirements

Only with option A of the decision.

- R1: `circuit.cir`: button step at 58 ms instead of 48 ms (still 5 ms after
  the first GPIO2 edge), `.tran 10u 80m` instead of `70m`, comment "about 53 ms".
- R2: the scripted fake in `crates/lohuwika-cli/tests/esp32_demo.rs` plays the
  same times: edges from 53 ms, tick lines from 53.05 ms, `btn` at 71.9 ms.
- R3: `expected.json`: only the `time` fields (+10 ms) and `duration_ms` change.
  `value`, `min`, `max`, `result` stay. The `.check` limits stay. The test
  limits (20 edges or more, the four lines in this order) stay.
- R4: `README.md`: step at 58 ms, GPIO2 starts at about 53 ms.

## Edge cases and errors

- emu before 4e4da3e: the test fails (first edge at 33 or 43 ms, text order).
  That is expected; LoHuWiKa CI does not run the real firmware.

## Affected areas

- `examples/esp32-demo/circuit.cir`, `expected.json`, `README.md`
- `crates/lohuwika-cli/tests/esp32_demo.rs`: fake script times and comment only.

## Out of scope

- Measurement values, `.check` limits, the limits of `event_problems`.
- lohuwika-emu.

## Decisions and assumptions

- 2026-12-25: Local trial on LoHuWiKa 2300731c with emu c7fd1e4 and only R1
  applied: `c01_c03_c05_demo_firmware`, `c02_wrong_led_resistor_fails_the_current_check`,
  `c07_without_the_rc_no_btn_line` pass; 27 edges from 53.0036 ms, text
  `tick 0`, `tick 1`, `btn`, `tick 2`; table `iled 0.00426573`, `period 0.002`,
  `tbtn 0.0138629`, all PASS, the same values as `expected.json`.
  `c05_circuit_with_a_scripted_endpoint` then fails until R2 is done.
- 2026-12-30: decision A (Henry).
