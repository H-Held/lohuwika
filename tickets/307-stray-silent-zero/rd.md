# 307 - Bug: `layout stray` and `loops` give 0 or too small values without a message

- Status: in-progress
- Difficulty: hard
- Task: none
- Requested by: dennisclaude1
- Locked by: dennisclaude1
- Base: dev
- Branch: ticket/307-stray-silent-zero
- Merge into: dev
- Needs: none
- Related: 110, 109, 033, 304
- Decision: none
- Version impact: Z

## Goal

A part with an air gap but without `l_vs_current` loses its gap field without a message: the shipped
`generic_inductor_coupled` (outer gap 0.2 mm) gives 205.9 uV instead of 22147 uV. `--sim` with a CSV that has only a head line,
one row, or `nan` values gives 0 uV or score 0, exit 0.

## Requirements

- R1: `generic_inductor_coupled` has the data its gap field needs.
- R2: Every part with an air gap whose field cannot be calculated gives a finding or warning that names the part and the missing key.
- R3: `--sim` without a slope to use (no row, one row, value that is not finite) is E0712 with file and column.

## Edge cases and errors

- A gap of 0.
- Several inductors, only one without data.

## Affected areas

- `crates/lohuwika-layout/src/stray.rs`, `loops.rs`, `library/parts/generic_inductor_coupled.toml`, `docs/api/layout.md`.

## Out of scope

- Anything else in these files.

## Decisions and assumptions

- 2026-12-23: B2 and B5 of the cleanup 304. Exact inputs: `docs/reviews/2026-12-23-304-cleanup.md`.
