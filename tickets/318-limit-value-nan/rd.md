# 318 - Bug: a `[[limits]]` value that is NaN never violates the limit

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/318-limit-value-nan
- Merge into: dev
- Needs: none
- Related: 177, 294, 313
- Decision: none
- Version impact: Z

## Goal

A `[[limits]]` entry whose `value` is NaN, for example `sqrt(0 - V(p, n))`, never violates its limit: `lohuwika run` ends with
exit 0 and `lohuwika test` says PASS.

## Requirements

- R1: A limit whose value or bound is NaN gives a message with instance, limit and time, and the exit code of a violated limit of the same `effect`.
- R2: Infinite values count as before.

## Edge cases and errors

- `when` false: no message.
- `min_time`: decide and document how NaN counts.
- One message per limit, not one per step.

## Affected areas

- `crates/lohuwika-spice/src/parts/limits.rs`, `docs/api/library.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B4 of the cleanup 313. Exact inputs and outputs: `docs/reviews/2026-12-23-313-cleanup.md`.
