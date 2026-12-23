# 285 - A failed `.dc` sweep hides the errors of the points before

- Status: in-progress
- Difficulty: easy
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/285-dc-failed-sweep-hides-errors
- Merge into: dev
- Needs: none
- Related: 262, 064, 278
- Decision: none
- Version impact: Z

## Goal

A sweep that stops at a later point drops the "outside of its data" errors of the points before. With
`--library crates/lohuwika-cli/tests/data/loads/lib`:

```spice
t
V1 a 0 {v}
.param v=1
X1 a 0 generic_test_load +strict
R9 a 0 {7-v}
.dc param v 3 7 1
.end
```

Today: only `R9` at v = 7 (`resistor must be positive finite`), exit code 1; the rows for v = 5 and 6 look valid.
Expected: also `error E1470 ... curve 'iv_strict': 6 V above max 4 V, first at v = 5`, as with `.dc param v 3 6 1`.

## Requirements

- R1: The errors and warnings of the points before are printed, then the error of the point that failed. Exit code 1.
- R2: The same for checks of `[[limits]]` and ratings, as far as `.dc` has them.

## Edge cases and errors

- Failure at the first point: today's text only.

## Affected areas

- `crates/lohuwika-cli/src/dc_cmd.rs`, `docs/api/dc-sweep.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: found by the review of cleanup 278 (B7); a cleanup does not fix bugs.
