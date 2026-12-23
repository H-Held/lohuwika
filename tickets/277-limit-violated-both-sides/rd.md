# 277 - Limit violated on both sides: time and value do not belong together

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/277-limit-violated-both-sides
- Merge into: dev
- Needs: none
- Related: 177, 260, 264
- Decision: none
- Version impact: Z

## Goal

The message names the largest violation but the time of the first one, even when they are on different sides: `6 V above max 4 V, first at v1 = -1`, where the value is below the minimum.

## Requirements

- R1: the first time or sweep point belongs to the side that the message names.
- R2: messages of limits violated on one side stay the same.

## Affected areas

- `crates/lohuwika-spice/src/parts/limits.rs`, `crates/lohuwika-cli/src/dc_cmd.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
