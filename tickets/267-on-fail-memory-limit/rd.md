# 267 - `--record on-fail` does not keep `--max-ram`

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/267-on-fail-memory-limit
- Merge into: dev
- Needs: none
- Related: 197, 199, 264
- Decision: none
- Version impact: Z

## Goal

Every job of `--record on-fail` holds up to 4 MiB that nobody counts, and a passed run tells the budget the size 0. With `--max-ram 8M --jobs 32` the program takes about 100 MiB, three times as much as `--record all`.

## Requirements

- R1: the rows that `on-fail` holds in RAM count for `--max-ram`.
- R2: same output.

## Affected areas

- `crates/lohuwika-cli/src/record_cmd.rs`, `src/step_cmd.rs`, `src/room.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
