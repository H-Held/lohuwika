# 297 - Summary

- Result: a bus capacitance at `sdo` or `alert` of `generic_power_monitor_20bit_spi` no longer ends the run with E1470. A
  current above 10 mA for over 1 µs still does.
- Merged into: dev
- Version impact: Z
- Last complete progress: `tickets/297-spi-monitor-limit-bus-capacitance/PROGRESS.md` on the ticket branch, the commit before
  the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | `[[limits]]` with `min_time` 1 us instead of `abs_max_current` for `sdo` and `alert` | same as `generic_power_monitor_20bit_i2c` (238) |
| 2026-12-23 | the limits count in both directions | a pin that pulls low takes the current of the load |
| 2026-12-23 | the message names `sdo_current` instead of `sdo.abs_max_current` | name of the limit |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test power_monitor_spi` (C1, C2) | 14 passed; 0 failed |
| the same with the old part file | 12 passed; 2 failed: both new tests, C1 with `sdo.abs_max_current: 0.109963 A above max 0.01 A` |
| full local run | 3143 passed 0 failed 17 ignored (batch of 238 293 294 295 297) |

## Test changes

TC-297-1: [docs/TEST_CHANGES.md](../../../docs/TEST_CHANGES.md), text of the pin `sdo` in a test of 099.

## Not verified, open points

- 1 µs is an assumed value. The data sheet gives no time for the limit.
