# 268 - `--live`: no statistics when the first run cannot be built

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: cleanup 264
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/268-live-first-run-fails
- Merge into: dev
- Needs: none
- Related: 112, 264
- Decision: none
- Version impact: Z

## Goal

The names of the measurements come only from run 1. When run 1 fails before the simulation, `mc_stats` has an empty `meas` and `yield` null although the other runs pass.

## Requirements

- R1: a run that cannot be built counts as failed in every check, as `docs/api/live.md` says.
- R2: statistics and yield contain the other runs.

## Affected areas

- `crates/lohuwika-cli/src/step_cmd.rs`, `src/live.rs`

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 264; a cleanup does not fix bugs.
