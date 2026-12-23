# 302 - Bug: `V1 a 0 ac 1 ac 2` adds both values

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/302-source-two-ac-values
- Merge into: dev
- Needs: none
- Related: 065, 298
- Decision: none
- Version impact: Z

## Goal

A source line with two `ac` values gives the sum, 3 V. With `dc 1 dc 2` the last value counts.

## Requirements

- R1: Two `ac` values in one source line follow the rule of two `dc` values: the last one counts.

## Edge cases and errors

- Values with phase.
- `I` sources.

## Affected areas

- `crates/lohuwika-spice/src/import/sources.rs`, `ac.rs`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B4 of the cleanup 298.
