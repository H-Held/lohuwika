# 344 - Bug: `.pz ... zer` on a singular circuit gives E1184 instead of E1183

- Status: in-progress
- Difficulty: easy (one check, two tests)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/344-pz-zeros-singular-code
- Merge into: dev
- Needs: none
- Related: 067, 329
- Decision: none
- Version impact: Z

## Goal

`.pz in 0 out 0 vol zer` (zeros only) never runs the singularity check: `CircuitSim::zeros` maps a missing root list to `NoGain`, so a circuit without a unique solution (for example `V1 in a 0` and `V2 a 0 0` in a loop) gives E1184 "input has no influence". With `pz` or `pol`, `poles()` reports E1183 "no unique solution" first. Found by reading in cleanup 329 (finding 067-1 of the [report](../../docs/reviews/2026-12-28-329-cleanup.md)). Confirm with a test first.

## Requirements

- R1: `.pz ... zer` on a circuit without a unique solution gives E1183 with the same text as `.pz ... pz`.
- R2: `.pz ... zer` on a solvable circuit whose input has no influence still gives E1184.
- Positive and negative test for every requirement.

## Edge cases and errors

- `pol` and `pz`: unchanged.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/pole_zero.rs` or `crates/lohuwika-cli/src/pz_cmd.rs`, `crates/lohuwika-cli/tests/pole_zero.rs`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
