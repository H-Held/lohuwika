# 098 - Power monitor core (INA228, INA229): ADC, registers, energy and charge

- Status: in-progress
- Difficulty: hard (ADC timing, register map, accumulation of energy and charge)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/098-ina228-power-monitor-i2c
- Merge into: dev
- Needs: none (010 done)
- Related: 238 (I²C part), 099 (SPI part), 085/086 (Kelvin sense of the shunt), 041 (I2C timing tolerance), 057 (firmware drives the bus)
- Decision: none
- Version impact: Y

## Goal

Measurement core and register map of an INA228-type monitor: sees the real
shunt and bus voltage and converts like the real chip. Shared by the I²C part
(238) and the SPI part (099). Tests read registers through the Rust API.

## Requirements

- R2: Measurement core as its own module, reusable by 099: shunt voltage
  (differential IN+ − IN−), bus voltage (VBUS to GND), die temperature
  (from the engine's temperature, fixed value if no thermal model), with
  ADCRANGE ±163.84 mV (312.5 nV/LSB) and ±40.96 mV (78.125 nV/LSB), bus
  195.3125 µV/LSB, conversion times and averaging from ADC_CONFIG, results
  updated only at the end of each conversion (no instant values).
- R3: Derived registers CURRENT, POWER, ENERGY, CHARGE from SHUNT_CAL and
  CURRENT_LSB per the datasheet formulas (SHUNT_CAL = 13107.2·10⁶ ·
  CURRENT_LSB · R_SHUNT, ×4 with ADCRANGE = 1). ENERGY and CHARGE
  accumulate per conversion, reset by the reset bit.
- R4: Full register map with addresses, widths, reset values, read-only bits
  and manufacturer and device ID registers, taken from the datasheet as
  facts. No copied datasheet text or figures (AGENTS.md).

## Edge cases and errors

- Shunt voltage beyond the range: register saturates at full scale, no engine
  error; DIAG_ALRT sets the flag the datasheet defines for this case (verify
  against the INA228 datasheet, record the flag in the part data).
- Write to a read-only register: ignored, like the real chip.

## Affected areas

- engine part model module;
  `library/SPEC.md` and `library/schema/`: additive way for a part to name a
  built-in model with registers;
  `CHANGELOG.md`.

## Out of scope

- I²C, ALERT, example (238). SPI variant (099). Thermal self-heating of the shunt.

## Decisions and assumptions

- 2026-12-21: split (Henry: his AI decides which tickets to split). I²C, ALERT and example: 238. Reason: 099 needs only the core, and the core needs no state machine.
- 2026-12-11: Henry wants both INA228 (I²C) and INA229 (SPI); shared core here, SPI in 099.
- 2026-12-11: Values from the TI datasheet are used as facts with section reference in the part data; no text copied.
- 2026-12-21: the part format has no kind for a register model; extended additively (assumed).
