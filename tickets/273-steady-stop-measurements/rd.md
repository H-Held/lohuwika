# 273 - `--steady-stop`: measurements after the early end are invented, `.check` passes

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/273-steady-stop-measurements
- Merge into: dev
- Needs: none
- Related: 018, 264
- Decision: none
- Version impact: Z

## Goal

A run that ends early holds its last sample for all later times. `.meas tran late find v(b) at=90m` gives 0 and passes its check with exit code 0 although the run ended at 7 ms; the full run gives 5 and fails. With a `.tran` start time after the early end the CSV holds only the header. Silent wrong result.

## Requirements

- R1: a measurement whose time or window lies after the early end, in whole or in part, fails with a message that names the end of the run. Its check fails, exit code 3.
- R2: the run does not end before the start time of `.tran`.
- R3: the same with `--record none`, `--record checks`, `.step` and `--mc`.
- R4: `docs/api/steady.md` explains it.

## Affected areas

- `crates/lohuwika-spice/src/measure.rs`, `src/measure/stream.rs`, `crates/lohuwika-cli/src/steady_cmd.rs`, `docs/api/steady.md`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
