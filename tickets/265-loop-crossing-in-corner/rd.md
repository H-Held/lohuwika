# 265 - `layout loops`: loop that crosses itself in a corner gets area 0

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/265-loop-crossing-in-corner
- Merge into: dev
- Needs: none
- Related: 033, 264
- Decision: none
- Version impact: Z

## Goal

A crossing is found only inside of two track pieces. When the way crosses itself in a corner or in a pad, the signed parts cancel: area 0, no inductance, no warning, and the limit `max_area_mm2` passes with exit code 0. Silent wrong result.

## Requirements

- R1: the area is the sum of the parts, each positive, also when the crossing is a corner of the way, for the placement and the routed way.
- R2: the warning `crosses itself` comes in this case too.
- R3: a way that only touches itself or runs back on itself gives no wrong warning.

## Affected areas

- `crates/lohuwika-layout/src/loops.rs`, `tests/loops.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
