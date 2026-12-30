# 368 - Bug: `.step dec` with very many points runs for minutes before E1050

- Status: in-progress
- Difficulty: easy (one check before a loop)
- Task: none
- Requested by: Henry (standing order; found by cleanup LoHuWiKa#365)
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/368-step-log-many-points
- Merge into: dev
- Needs: none
- Related: 206, 365
- Decision: none
- Version impact: Z

## Goal

`.step dec param r 1 10 1000000000` should give E1050 at once. The program computes the root of the step first, with 200 times 1e9 multiplications: no answer after 10 s, and 2e7 points take 6.6 s (measured 2026-12-30, finding 206-1). Cause: `logarithmic` in `crates/lohuwika-spice/src/netlist/step.rs` calls `nth_root` before it counts the runs.

## Requirements

- R1: `.step dec` and `.step oct` with far too many runs give E1050 with the same text in less than 1 s.
- R2: Sweeps inside the limit give the same values, bit by bit. Also the count in the text of E1050 stays.
- R3: A tiny range with very many points also ends in less than 1 s, with values or an error.
- Positive and negative test for every requirement.

## Edge cases and errors

- See the requirements.

## Affected areas

- `crates/lohuwika-spice/src/netlist/step.rs`, tests, `CHANGELOG.md`.

## Out of scope

- Other findings of cleanup 365 (own tickets 366 to 373).

## Decisions and assumptions

- 2026-12-30: created by cleanup 365. Report: `docs/reviews/2026-12-30-365-cleanup.md` (on `dev` when 365 is merged).
