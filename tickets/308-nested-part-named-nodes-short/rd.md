# 308 - Bug: nested part with named nodes ignores `when_disabled = "short"`

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/308-nested-part-named-nodes-short
- Merge into: dev
- Needs: none
- Related: 304
- Decision: none
- Version impact: Z

## Goal

A nested part in a part file with `nodes = { p = "a", n = "b" }` and `when_disabled = "short"` stays open when its feature is
off: v(a) = 10 V instead of 0 V. With list nodes it is right. With 3 pins the error E0042 is missing.

## Requirements

- R1: Named nodes behave as list nodes.
- R2: A part with another number of pins than 2 is E0042 in both forms, in `lohuwika-libcheck` and in the engine.

## Edge cases and errors

- Order of the named nodes.

## Affected areas

- `crates/lohuwika-spice/src/parts/expand.rs`, `crates/lohuwika-libformat/src/part/model.rs`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B3 of the cleanup 304. Exact inputs: `docs/reviews/2026-12-23-304-cleanup.md`.
