# 297 - Bug: SPI power monitor ends the run with E1470 because of the bus capacitance

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/297-spi-monitor-limit-bus-capacitance
- Merge into: dev
- Needs: none
- Related: 099, 177, 238
- Decision: none
- Version impact: Z

## Goal

A capacitor of 100 pF at SDO of `generic_power_monitor_20bit_spi` ends the run with E1470. The peak current that charges the
capacitance is above the 10 mA limit of the pin for some nanoseconds. A real bus has this capacitance. 238 solved the same for
its part with `min_time`.

## Requirements

- R1: The current limits of the outputs of the SPI part count only from 1 µs on, as in `generic_power_monitor_20bit_i2c`.
- R2: A lasting current above the limit still gives E1470.

## Edge cases and errors

- ALERT of the SPI part too.

## Affected areas

- `library/parts/generic_power_monitor_20bit_spi.toml`, its docs.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by 238, reproduced there.
