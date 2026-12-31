# 398 - `lohuwika live` once did not see the second save of a board

- Status: in-progress
- Difficulty: medium (rare, seen once in CI on Windows)
- Task: none
- Requested by: Henry
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/398-live-second-save-missed
- Merge into: dev
- Needs: none
- Related: 113, 392
- Decision: none
- Version impact: none

## Goal

`speed_medium::c6_a_second_move_cancels_the_first_analysis` (`crates/lohuwika-cli/tests/live_board.rs`) failed once in CI on Windows (run 52990849416, `dacce87e`, only tests changed against `dev`). The board was saved twice, 500 ms apart. The program calculated all 3000 runs of the first save (`board_rev` 1) and still ran, but gave nothing for the second save within the 60 s limit. Either the program can miss a save, then a user sees old results, or the test saves in a way that no user does.

## Requirements

- R1: The reason is found and written down, with a run or a small program that shows it.
- R2: Every save that changes the board gets its own `board_rev`, or the last one of several quick saves does. The last state is never missed.
- R3: The test passes in 200 runs on Windows under load.

## Edge cases and errors

- Second save while the program reads the first one; same file size; same time stamp within the resolution of the file system.
- A longer limit of the test is not a solution.

## Affected areas

- `crates/lohuwika-cli/src/live_cmd/` (`watch.rs`), `crates/lohuwika-cli/tests/live_board.rs`.

## Out of scope

- Speed of the analysis.

## Decisions and assumptions

- 2026-12-31: seen in the CI of LoHuWiKa#392. Alone the test passed 6 of 6 times on Windows, about 3 s each.
