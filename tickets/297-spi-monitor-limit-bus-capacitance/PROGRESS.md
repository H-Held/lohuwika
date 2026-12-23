# 297 - Progress

Updated: 2026-12-23 09:00 UTC

## State

Done. Full run and merge are open.

## Next step

Batch merge.

## Decisions and assumptions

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

## Test changes

TC-297-1: [docs/TEST_CHANGES.md](../../docs/TEST_CHANGES.md).
