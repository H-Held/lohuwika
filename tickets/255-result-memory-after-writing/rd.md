# 255 - Many runs: a result keeps its memory after its place is free

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 254
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/255-result-memory-after-writing
- Merge into: dev
- Needs: none
- Related: 199, 254
- Decision: none
- Version impact: Z

## Goal

With `--jobs` and `--max-ram` the next run starts before the memory of the written result is free. Under load the program takes up to one result more than the budget: 7 of 372 runs above 58 MB, with the fix 0 of 405. The test `c1_c5_the_budget_limits_the_runs_at_once` fails now and then because of this.

## Requirements

- R1: the memory of a written result is free before its place counts as free.
- R2: output unchanged.

## Affected areas

- `crates/lohuwika-cli/src/step_cmd.rs`, `src/room.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 254; a cleanup does not fix bugs.
