# 099 - 20-bit power monitor with SPI (compatible INA229)

- Status: in-progress
- Difficulty: hard (reuses the core of 098; new SPI slave decoded from pin voltages)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/099-ina229-power-monitor-spi
- Merge into: dev
- Needs: 098 (measurement core module and register map on `dev`)
- Related: 041 (SPI timing tolerance), 057 (firmware drives the bus)
- Decision: none
- Version impact: Y

## Goal

Same measurement as 098, but over SPI, because the INA229 is the SPI
variant. Henry wants both.

## Requirements

- R1: Library part `generic_power_monitor_20bit_spi`, `compatible = ["INA229"]`.
  Pins: IN+, IN−, VBUS, VS, GND, CS, SCLK, SDI, SDO, ALERT. Reference tests.
- R2: Uses the measurement core and register map of 098 unchanged, except the
  device ID register value of the INA229 (from the datasheet).
- R3: SPI slave decoded from pin voltages: mode 1 (CPOL 0, CPHA 1), frame =
  6-bit address, 1 reserved bit, R/W bit, then data MSB first; SDO
  high-impedance while CS is high; clock up to the datasheet maximum.
- R4: Example `examples/ina229-shunt/` like 098 R7, over SPI.

## Edge cases and errors

- CS high in the middle of a frame: frame dropped, no register change.
- Wrong SPI mode used by the master: data read is shifted; no engine error (as the real chip).
- Clock above the maximum: notice `notice: <ref>: SPI clock <f> Hz above maximum <fmax> Hz at <t> s`, frame still decoded.

## Affected areas

- `library/`, engine part model (SPI decoder), `examples/ina229-shunt/`, docs, `CHANGELOG.md`.

## Out of scope

- Changes to the 098 core beyond the device ID.

## Decisions and assumptions

- 2026-12-11: Frame format and mode from the datasheet as facts, verified by a test against hand-built frames.
