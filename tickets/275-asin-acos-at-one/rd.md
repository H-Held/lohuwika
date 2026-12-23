# 275 - `asin` and `acos` in part files stop the run at 1 and -1

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/275-asin-acos-at-one
- Merge into: dev
- Needs: none
- Related: 010, 261, 264
- Decision: none
- Version impact: Z

## Goal

The value at 1 is right, but the derivative of the formula is not a number there. The run ends with `MNA has NaN or infinite coefficients`. The usual guard `asin(min(x, 1))` fails too.

## Requirements

- R1: `asin` and `acos` give a value and a finite derivative at 1 and -1.
- R2: the values elsewhere stay the same.

## Affected areas

- `crates/lohuwika-spice/src/parts/expr.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
