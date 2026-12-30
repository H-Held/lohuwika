# 345 - Bug: `--period-cache --progress=json` says `cache.enabled: false` in progress lines of the general solver

- Status: in-progress
- Difficulty: easy (one value, two tests)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/345-progress-period-cache-general-solver
- Merge into: dev
- Needs: none
- Related: 031, 019, 329
- Decision: none
- Version impact: Z

## Goal

On a circuit that the general solver runs, every `progress` line has `patterns.cache.enabled: false`, and the `done` line has `enabled: true`. 031 R5 says `enabled` is false only when the option is off. Cause: only the compiled solver sets `Counts.cache`; the general solver hands out `Counts::of` with `cache: None`. Found by reading in cleanup 329 (finding 031-1). Confirm with a test first.

## Requirements

- R1: with `--period-cache`, every `progress` line has `patterns.cache.enabled: true`, also on the general solver.
- R2: without `--period-cache`, `enabled` stays false in every line.
- Positive and negative test for every requirement.

## Edge cases and errors

- Compiled solver: unchanged.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/transient.rs` (`Counts::of`) or `table.rs`, `crates/lohuwika-cli/src/progress.rs`, `crates/lohuwika-cli/tests/period_cache.rs`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
