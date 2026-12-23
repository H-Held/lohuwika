# 261 - Nested `round`, `asin`, `acos`, `atan2` in part files take exponential time

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/261-nested-functions-time
- Merge into: dev
- Needs: none
- Related: 011, 254
- Decision: none
- Version impact: Z

## Goal

Each level of these functions puts its argument several times into the expression tree, and later steps visit every copy. `round` nested 20 times takes 18 s. A part file can hang the program.

## Requirements

- R1: the time grows with the length of the expression, not exponentially with its depth.
- R2: same values.

## Affected areas

- `crates/lohuwika-spice/src/parts/expr.rs`, `src/expr/tree.rs`, users of the tree

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
