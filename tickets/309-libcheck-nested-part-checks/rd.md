# 309 - Bug: `lohuwika-libcheck` misses errors in nested parts, `[power]`, test elements and features

- Status: in-progress
- Difficulty: hard
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/309-libcheck-nested-part-checks
- Merge into: dev
- Needs: none
- Related: 294, 295, 304
- Decision: none
- Version impact: Z

## Goal

Five gaps. (a) `params` of a nested part are not checked: `volts = [7, 2]` counts as 0, `true` as 1, `"7 mA"` as 0.007 V.
(b) `I(X1)` of a nested part passes, the engine stops with E0209. (c) `[power] nodes = ["p", "p"]` passes. (d)
`[[tests.elements]]` with `params = { c = true }` passes and the test says PASS. (e) The feature list a->b->c->b, d->a gets a
second, wrong message "form a cycle: `a`".

## Requirements

- R1: (a) wrong type is E0006, wrong unit E0031, unknown name the existing code.
- R2: (b) is an error of libcheck with the text of the engine or an existing code.
- R3: (c) is E0042 or a fitting existing code.
- R4: (d) is E0006.
- R5: (e) gives one message, for the features of the cycle.
- R6: All parts of `library/` stay without an error.

## Edge cases and errors

- A nested part that is not found.
- Expressions as values stay allowed.

## Affected areas

- `crates/lohuwika-libformat/src/part/` (`model.rs`, `resolve.rs`, `power.rs`, `features.rs`), `partset.rs`, `library/SPEC.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B4, B7, B8, B9, B10 of the cleanup 304. Exact inputs: `docs/reviews/2026-12-23-304-cleanup.md`.
