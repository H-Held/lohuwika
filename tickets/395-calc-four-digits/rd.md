# 395 - `lohuwika calc` prints five and six digits for large values

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/395-calc-four-digits
- Merge into: dev
- Needs: none
- Related: 392
- Decision: none
- Version impact: none

## Goal

The text output of `lohuwika calc` has 4 significant digits, as [docs/api/calc.md](../../docs/api/calc.md) says. Today `digits4` in `crates/lohuwika-cli/src/calc_cmd.rs` prints all digits before the point from 10000 to 999999: 12345.6 gives `12346` in units without an SI prefix (`12346 mm`), 999949 gives `999949`.

## Requirements

- R1: Every value of the text output has 4 significant digits.

## Edge cases and errors

- The JSON output keeps all digits.
- Values that round up to the next power of ten: 9999.6 gives `1.000e4`.

## Affected areas

- `crates/lohuwika-cli/src/calc_cmd.rs`: `digits4`.

## Out of scope

- Values with an SI prefix: they are right today.

## Decisions and assumptions

- 2026-12-31: found by the review of the unit tests of LoHuWiKa#392. Not fixed there, because a fix changes behaviour.
- 2026-12-31: form `1.235e4`, as for 1e6 and above today (assumed).
