# 319 - Bug: `[[tests]]` of parts accept wrong units, an empty `expect` and tests that can only fail

- Status: in-progress
- Difficulty: medium
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/319-library-test-checks
- Merge into: dev
- Needs: none
- Related: 010, 292, 309, 313
- Decision: none
- Version impact: Z

## Goal

(B5) Units in `[[tests.expect]]` are not checked: `V(p, n)` = `"5 A"` passes, also `at = "1 A"` in a voltage sweep. (B7)
`expect = []` is accepted and `library-test` says PASS without a check. (B10) libcheck accepts tests that can only fail: `min` above
`max`, a sweep downwards, `at` off the grid, a parameter out of its range.

## Requirements

- R1: E0031 for a probe that is a single `V(...)` or `I(...)`, and for `at`, as SPEC 5.2 says.
- R2: An empty `expect` is an error.
- R3: The four cases of B10 are errors with place (E0034, E0112, E0033 where they fit).
- R4: All parts of `library/` stay valid; a real fault found there is fixed or listed.

## Edge cases and errors

- Expressions as probe have no unit: no check.
- `I(...)` of a pin and of an element.
- Sweeps that are valid downwards in the engine stay valid.

## Affected areas

- `crates/lohuwika-libformat/src/part/bench.rs`, `library/SPEC.md`, `library/docs/errors/`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B5, B7, B10 of the cleanup 313. Exact inputs and outputs: `docs/reviews/2026-12-23-313-cleanup.md`.
