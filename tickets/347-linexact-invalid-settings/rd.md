# 347 - Bug: exact linear steps skip the check of the solver settings (endless loop with `max_step` 0)

- Status: in-progress
- Difficulty: easy (one check, tests)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/347-linexact-invalid-settings
- Merge into: dev
- Needs: none
- Related: 081, 329
- Decision: none
- Version impact: Z

## Goal

`linexact.rs` `Plan::run` (and `table::solve` on that path) does not check `stop > 0`, `max_step > 0`, `abs_tol > 0` and `rel_tol > 0`, as `transient.rs` and the compiled solver do ("invalid solver settings"). Through the library API, `Settings { linexact: true, max_step: 0.0, .. }` on an eligible RC circuit gives h = 0, so `t` never moves and rows are pushed forever. `max_step` infinite gives wrong results; `stop <= 0` gives one row and Ok. Found by reading in cleanup 329 (finding 081-1). Check first whether a netlist can reach it; the API case is enough for the bug.

## Requirements

- R1: the linexact path refuses invalid settings with the same error as the other solvers.
- R2: valid settings: results unchanged (bit for bit).
- Positive and negative test for every requirement.

## Edge cases and errors

- The test needs a timeout, because the old code does not end.

## Affected areas

- `crates/lohuwika-core/src/sim/circuit/linexact.rs`, `crates/lohuwika-core/tests/linexact.rs`, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
