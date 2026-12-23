# 098 - Summary

- Result: `generic_power_monitor_20bit` converts and calculates like an INA228 and keeps all its
  registers. The core is `lohuwika_core::power_monitor`; I²C (238) and SPI (099) use it.
  Docs: [power-monitor.md](../../../docs/api/power-monitor.md).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/098-ina228-power-monitor-i2c/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-22 | own part without bus pins; 238 adds the complete part | the eval reads IDs and the flag from the part data, and pins without a function would mislead |
| 2026-12-22 | shunt voltage above the range sets `SHNTOL` | SLYS021A: SOVL has 16 bits, so full scale (524287) is above its largest value (524272); `MATHOF` is for calculations only |
| 2026-12-22 | each result is the mean over its conversion; order shunt, bus, temperature | the data sheet names neither filter nor order in detail (assumed) |
| 2026-12-22 | ENERGY and CHARGE are added per sequence with values that are not averaged | R3 "per conversion"; the average gives the same sum |
| 2026-12-22 | the monitor only observes accepted points and does not limit the step | registers do not feed back into the circuit yet; 238 has `next_conversion_end` for ALERT |
| 2026-12-22 | die temperature 27 °C | nominal temperature of the engine; there is no thermal model |
| 2026-12-22 | faults of `[registers]` tested on copies of the part, no new fixtures | the share of fixtures left out of the comparison with the old C++ program is at its limit of a quarter |
| 2026-12-22 | new code E0358 | unknown name in `Transient::power_monitor` |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test power_monitor` (C3 to C5, C7 to C10) | 5 passed; 0 failed |
| `cargo test --release -p lohuwika-core --lib power_monitor` | 12 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test registers` | 2 passed; 0 failed |
| `lohuwika-libcheck check library` | 0 errors, 0 warnings |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2386 passed 0 failed 16 ignored (batch of 098 105 112) |

## Test changes

None.

## Open points

- Not compared with a real chip.
- `many_runs::c1_c5_the_budget_limits_the_runs_at_once` went 0.6 % over its memory limit once while
  another full test run used the machine. Alone it needs 44 to 54 MB of 67 MB, before and after
  this ticket.
- INA229 has the device ID 2291h (SLYS023A); 099 sets it in its own part.
