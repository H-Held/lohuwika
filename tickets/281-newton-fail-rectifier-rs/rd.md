# 281 - Bug: Newton fails in the mains rectifier with `rs=10m` or `--fixed-step`

- Status: in-progress
- Difficulty: expert (Newton, rounding, all results must stay)
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/281-newton-fail-rectifier-rs
- Merge into: dev
- Needs: none
- Related: 252, 170, 223
- Decision: none
- Version impact: Z

## Goal

The bridge rectifier of 252 runs now with default diodes. Two variants of its table still stop with
`Newton iteration failed`: diodes with `rs=10m`, and `--fixed-step`. Measured in 252 for `rs=10m`: the voltage of the
blocked nodes has a rounding error of about 4.5 V, the limit of the last attempt (170) is 0.1 mV.

## Requirements

- R1: Both netlists of 252 run to 30 ms with `rs=10m`.
- R2: Both run with `--fixed-step`.
- R3: Cause and way in `SUMMARY.md`. No looser tolerance: that needs a decision by Henry. A better conditioned matrix (for example another elimination of the series resistance) is allowed.
- R4: Runs that work today keep their results.

## Edge cases and errors

- A circuit without a solution still stops with the same message.

## Affected areas

- `crates/lohuwika-core/src/sim/`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: split from 252, which asks only for the default diodes.
