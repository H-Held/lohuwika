# 397 - `layout scenario`: a fuse above its melting point at the start ends in a wrong error

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/397-fuse-hot-at-start
- Merge into: dev
- Needs: none
- Related: 039, 392
- Decision: none
- Version impact: none

## Goal

`docs/api/layout.md` says: an element at `t_melt` opens. If an element starts more than about 0.25 K above `t_melt` and gets warmer, the run ends in an error that names the solver, not the reason. In `advance` (`crates/lohuwika-layout/src/scenario/mod.rs`) the part of the step up to the melting point, `(melt + MELT_K / 2 - before) / (after - before)`, is negative then, and so is the time step.

Measured with `t_melt` = 419.5 °C: at 80 A starts of 419.76 °C to 500 °C give E0902 (solver did not converge); at 0.001 A starts of 420.5 °C and 450 °C give `E0910: no time step fits the fuses at t = 0 s`. Starts of 419.5 °C and 419.7 °C blow correctly, hot elements that cool down too.

## Requirements

- R1: A fuse at or above `t_melt` at the start is blown at t = 0, at every current, also when it cools down.
- R2: The time step is never 0 or negative.
- R3: The text `no time step fits the fuses at t = <s> s` of E0910 is in the error table of `docs/api/layout.md`, or no longer in the program.

## Edge cases and errors

- All fuses above `t_melt` at the start: the run ends at t = 0 with all of them blown.
- Only one of two is above: the other one carries the current from t = 0.

## Affected areas

- `crates/lohuwika-layout/src/scenario/mod.rs`, `docs/api/layout.md`.

## Out of scope

- The model of the fuse and the step control below `t_melt`.

## Decisions and assumptions

- 2026-12-31: found by the unit tests of LoHuWiKa#392, confirmed by the review with runs. Not fixed there, because a fix changes behaviour.
- 2026-12-31: blown at t = 0 instead of an input error, because the docs say that an element at `t_melt` opens (assumed).
