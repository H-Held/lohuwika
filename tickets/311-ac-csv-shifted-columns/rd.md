# 311 - Bug: `.ac` table shifts its columns when a part shorts a net to ground

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/311-ac-csv-shifted-columns
- Merge into: dev
- Needs: none
- Related: 065, 301
- Decision: none
- Version impact: Z

## Goal

The CSV of `.ac` names a net that a part shorts to ground, for example `x1.t_rise` of `generic_motor_dc`, but has no value for
it. All later columns stand under the wrong name: the motor has 55 names and 53 values, `generic_battery_li_nmc` 59 and 57.
Exit 0, no message. The cause is the filter `k > 0` in `Table::row`.

## Requirements

- R1: Every row of the `.ac` table has as many values as the head line has names; a net at ground has the value 0 in every format.
- R2: `--save`, `.meas ac` and the HTML report give the value of the named signal, also behind such a net.

## Edge cases and errors

- The magnitude of 0 in dB and its phase: as for another signal that is exactly 0.
- A net that is `0` by its name stays without a column, as before.
- `--ac-format` (or the option with that meaning) with one and with two columns per signal.

## Affected areas

- `crates/lohuwika-cli/src/ac_cmd.rs`, `docs/api/ac-analysis.md`. 239, 066 and 067 change the same file.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: 
