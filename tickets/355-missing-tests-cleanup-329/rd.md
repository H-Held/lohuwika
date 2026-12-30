# 355 - Tests: missing tests found by cleanup 329 (engine, CLI, library, route, KiCad import)

- Status: in-progress
- Difficulty: medium (many small tests)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#329)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/355-missing-tests-cleanup-329
- Merge into: dev
- Needs: none
- Related: 067, 031, 081, 216, 222, 240, 242, 318, 319, 329
- Decision: none
- Version impact: none

## Goal

Code paths and messages without any test, found by cleanup 329. List with file and line: the [report](../../docs/reviews/2026-12-28-329-cleanup.md), section "Missing tests". New tests only; a test that fails shows a bug: new ticket, the test stays out until the fix.

## Requirements

- R1: every listed path has a positive and a negative test, or a recorded reason why it cannot be reached.
- R2: no existing test, expected value or tolerance changes.
- Positive and negative test for every requirement.

## Edge cases and errors

- Hard-to-reach defensive paths (E0902 singular PEEC matrix, period cache `MOST_DROPS`): reason only.

## Affected areas

- Test files of the listed crates, `docs/TEST_PAIRS.md`.

## Out of scope

- Other findings of cleanup 329 (own tickets 344 to 356).

## Decisions and assumptions

- 2026-12-28: created by cleanup 329 ([report](../../docs/reviews/2026-12-28-329-cleanup.md)).
