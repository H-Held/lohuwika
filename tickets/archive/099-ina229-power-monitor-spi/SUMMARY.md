# 099 - Summary

- Result: `generic_power_monitor_20bit_spi` (compatible with INA229) is read and written by any SPI master:
  the part decodes mode 1 frames from its pin voltages, SDO has a high impedance while CS is high, ALERT
  works. Example `examples/ina229-shunt/`. Docs:
  [power-monitor.md](../../../docs/api/power-monitor.md#spi-and-alert).
- Merged into: dev
- Version impact: Y
- Last complete progress: `tickets/099-ina229-power-monitor-spi/PROGRESS.md` on the ticket branch, the
  commit before the archive commit

## Decisions

| When | What | Why |
|---|---|---|
| 2026-12-23 | the slave is a small decoder in the core, no state machine | 229 builds the general one |
| 2026-12-23 | SDO and ALERT are switches of the circuit that only the monitor changes; a step ends at each edge of CS and SCLK | equations of the solver stay as they are, circuits without such pins keep their steps |
| 2026-12-23 | optional tables `[registers.spi]` and `[registers.alert]` instead of a second model | the text of an existing test stays; 238 can use `[registers.alert]` |
| 2026-12-23 | ALERT works | R1 asks for the pin, a pin without a function would mislead |
| 2026-12-23 | merged with 229: a state machine as SPI master is tested in `core/tests/state_machine.rs` | both change something at one time point |
| 2026-12-23 | the core of 098 got only `CNVR`, `APOL` and `alert_pulls_low` | R2 |
| 2026-12-23 | a write counts and a read clears flags at the last falling edge of SCLK (assumed) | a frame that is cut changes nothing |
| 2026-12-23 | clock notice once per instance, with 0.1 % room for rounding | exactly 10 MHz gives none |
| 2026-12-23 | the notice names the instance as the other messages: `xu1`, not `U1` | one name everywhere |
| 2026-12-23 | `lohuwika run` and `lohuwika test` print `SimResult::notices` | nothing printed them before |

## Tests

| Command | Result (summary line) |
|---|---|
| `cargo test --release -p lohuwika-cli --test power_monitor_spi` (C3 to C9) | 12 passed; 0 failed |
| `cargo test --release -p lohuwika-libcheck --test registers` (C2, errors of the new tables) | 5 passed; 0 failed |
| `cargo test --release -p lohuwika-core --lib power_monitor` | 17 passed; 0 failed |
| `lohuwika-libcheck check --deny-warnings library/` (C1) | 44 files: 0 errors, 0 warnings |
| `lohuwika library-test library` (C1) | 55 passed, 0 failed, 4 parts skipped (229) |
| `cargo test -p lohuwika-core -p lohuwika-spice -p lohuwika-cli -p lohuwika-cosim`, without medium and slow | 1798 passed; 0 failed; 5 ignored |
| `cargo test -p lohuwika-libcheck -p lohuwika-libformat` | 0 failed |
| clippy, whole workspace | clean |
| full local run after the merge of `dev`, without 4 browser tests (no Chromium here, CI runs them) | 2577 passed 0 failed 17 ignored (batch of 099 019 229 266 275) |

## Test changes

None. The helpers in `crates/lohuwika-libcheck/tests/registers.rs` take the part id now, the old checks are
the same.

## Not verified, open points

- Bus facts were checked against the data sheet SLYS023A. What it leaves open is listed as assumed in the
  docs. Not compared with a real chip.
- C4: the 098 part has no I2C pins before 238. Its ID (2281h) is read through the Rust interface.
- No run with firmware as SPI master (`--cosim`).
- Delay and rise time of SDO, setup and hold times are not modelled and not checked.
- `lohuwika robust` does not print the notice.
- No test compares `spi_master.inc` with the output of `spi_master.py`; compared by hand, equal.
