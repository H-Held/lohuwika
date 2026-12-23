# 299 - Bug: `--shoot` writes a wrong source current in the first row

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/299-shoot-first-row-source-current
- Merge into: dev
- Needs: none
- Related: 030, 173
- Decision: none
- Version impact: Z

## Goal

With `--shoot <period>` the current of a voltage source can be wrong in the row at t = 0. `steady/pwm_rc.cir` with
`--shoot 5e-5` gives `i(vp)` = 1.86e-4 A, the run has 9.13e-4 A there. States and all later rows are right.

## Requirements

- R1: All columns of the first row, currents too, belong to the steady state at t = 0.
- R2: The states and all rows after the first keep their values.

## Edge cases and errors

- Rows of a run without `--shoot`.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient/shooting.rs`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by 173 in the code of 030.
